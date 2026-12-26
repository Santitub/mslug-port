//! Post-processing filters: they imitate how the Neo Geo looked on a tube
//! monitor (CRT).
//!
//! The Neo Geo outputs 320×224 pixels (304 visible in Metal Slug) at 15.6 kHz
//! and 59.19 Hz, with a 6 MHz pixel clock. On a 4:3 screen that gives pixels
//! slightly wider than tall (45:44, see [`PIXEL_ASPECT`]). The MVS went in
//! cabinets with low-resolution RGB arcade monitors, with very marked scan
//! lines and a slot mask. The AES was connected to the TV at home (RGB over
//! SCART, or composite video), with a softer picture, a dot mask and a curved
//! screen.
//!
//! Everything is computed on the CPU, in linear space (gamma 2.4 of the tube →
//! 2.2 of the screen), spread over several threads:
//!
//! - Each line is a Gaussian beam whose thickness grows with the brightness, so
//!   dark areas show more of the gap between lines.
//! - Horizontally it interpolates between pixels with the preset's sharpness.
//! - Then the phosphor mask, a little glow, the curvature and the vignette are
//!   applied.
//!
//! The same presets are used in `mslug-sdl` and in the Android app.

use std::sync::OnceLock;

/// Aspect ratio of the original pixel: 6 MHz clock against the 6.136 MHz of a
/// square pixel on a 4:3 NTSC screen.
pub const PIXEL_ASPECT: f32 = 45.0 / 44.0;

/// Filter presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Preset {
    /// No filter: sharp pixels.
    #[default]
    None,
    /// Only the scan lines.
    Scanlines,
    /// Arcade monitor of an MVS cabinet: marked lines, slot mask and some
    /// curvature.
    Arcade,
    /// Home TV with an AES: soft picture, dot mask and more curvature and
    /// vignette.
    Tv,
    /// Professional monitor (PVM): very sharp, fine aperture grille and flat
    /// screen.
    Pvm,
    /// Tube with a frame: the arcade monitor inside a plastic bezel generated
    /// by code, with the glow of the tube and its reflection on the bezel by
    /// the [`Quality`].
    Cabinet,
    /// No tube: the pixels enlarged with a gradient (bilinear). Nothing is
    /// computed here: the GPU does it on enlarging the game's picture.
    Smooth,
}

/// Quality of the [`Preset::Cabinet`] filter (the others do not use it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Quality {
    /// Tube and bezel.
    Low,
    /// Also the diffuse glow of the tube.
    #[default]
    Medium,
    /// Also the reflection of the picture on the bezel and the shine of the
    /// glass.
    High,
}

impl Quality {
    pub const ALL: [Quality; 3] = [Quality::Low, Quality::Medium, Quality::High];

    pub fn id(self) -> &'static str {
        match self {
            Quality::Low => "low",
            Quality::Medium => "medium",
            Quality::High => "high",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Quality::Low => crate::lang::tr("Baja", "Low"),
            Quality::Medium => crate::lang::tr("Media", "Medium"),
            Quality::High => crate::lang::tr("Alta", "High"),
        }
    }

    pub fn from_id(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|q| q.id() == s)
    }

    pub fn from_index(i: i32) -> Self {
        Self::ALL.get(i.max(0) as usize).copied().unwrap_or_default()
    }

    pub fn index(self) -> i32 {
        Self::ALL.iter().position(|&q| q == self).unwrap_or(1) as i32
    }

    /// Strength of the diffuse glow, of the reflection on the bezel and of the
    /// shine of the glass.
    fn strengths(self) -> (f32, f32, f32) {
        match self {
            Quality::Low => (0.0, 0.0, 0.0),
            Quality::Medium => (CAB_GLOW, CAB_REFLECT * 0.5, 0.0),
            Quality::High => (CAB_GLOW, CAB_REFLECT, 1.0),
        }
    }
}

impl Preset {
    /// All of them; Android saves the index, so new ones go at the end.
    pub const ALL: [Preset; 7] = [Preset::None, Preset::Scanlines, Preset::Arcade, Preset::Tv, Preset::Pvm, Preset::Cabinet, Preset::Smooth];
    /// The same ones, in the order of the menus.
    pub const MENU: [Preset; 7] = [Preset::None, Preset::Smooth, Preset::Scanlines, Preset::Arcade, Preset::Tv, Preset::Pvm, Preset::Cabinet];

    /// Must the picture be computed (on the GPU or with [`Post`])? The others
    /// only enlarge it.
    pub fn computes(self) -> bool {
        !matches!(self, Preset::None | Preset::Smooth)
    }

    /// Short name for menus and command line options.
    pub fn id(self) -> &'static str {
        match self {
            Preset::None => "none",
            Preset::Scanlines => "scanlines",
            Preset::Arcade => "arcade",
            Preset::Tv => "tv",
            Preset::Pvm => "pvm",
            Preset::Cabinet => "cabinet",
            Preset::Smooth => "smooth",
        }
    }

    /// Name for the interface.
    pub fn label(self) -> &'static str {
        match self {
            Preset::None => crate::lang::tr("Ninguno (píxeles nítidos)", "None (sharp pixels)"),
            Preset::Scanlines => crate::lang::tr("Líneas de barrido", "Scanlines"),
            Preset::Arcade => crate::lang::tr("Monitor arcade (MVS)", "Arcade monitor (MVS)"),
            Preset::Tv => crate::lang::tr("Tele de casa (AES)", "Home TV (AES)"),
            Preset::Pvm => crate::lang::tr("Monitor PVM", "PVM monitor"),
            Preset::Cabinet => crate::lang::tr("Tubo con marco", "Tube with bezel"),
            Preset::Smooth => crate::lang::tr("Suavizado", "Smooth"),
        }
    }

    pub fn from_id(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.id() == s)
    }

    pub fn from_index(i: i32) -> Self {
        Self::ALL.get(i.max(0) as usize).copied().unwrap_or_default()
    }

    pub fn index(self) -> i32 {
        Self::ALL.iter().position(|&p| p == self).unwrap_or(0) as i32
    }

    /// Parameters for the GPU shader (Android), in the order it expects: lines,
    /// minimum and maximum beam, sharpness, mask (0 none, 1 aperture, 2 slots,
    /// 3 dots), mask strength, curvature, vignette, glow, gain and mean
    /// brightness of the mask.
    pub fn gpu_params(self) -> Option<[f32; 11]> {
        let p = self.params()?;
        let mask = match p.mask {
            Mask::None => 0.0,
            Mask::Aperture => 1.0,
            Mask::Slot => 2.0,
            Mask::Dot => 3.0,
        };
        Some([
            p.scan,
            p.beam_min,
            p.beam_max,
            p.sharp,
            mask,
            p.mask_strength,
            p.curvature,
            p.vignette,
            p.glow,
            p.gain,
            mask_average(&p),
        ])
    }

    /// Frame parameters for the GPU shader: whether it is the tube with a frame
    /// (0/1), diffuse glow, reflection on the bezel, shine of the glass, bezel
    /// thickness and corner radius.
    pub fn gpu_cabinet(self, q: Quality) -> [f32; 6] {
        if self != Preset::Cabinet {
            return [0.0; 6];
        }
        let (g, r, c) = q.strengths();
        [1.0, g, r, c, CAB_BEZEL, CAB_CORNER]
    }

    fn params(self) -> Option<Params> {
        let base = Params {
            scan: 1.0,
            beam_min: 0.26,
            beam_max: 0.46,
            sharp: 4.0,
            mask: Mask::None,
            mask_strength: 0.0,
            curvature: 0.0,
            vignette: 0.0,
            glow: 0.0,
            gain: 1.3,
        };
        Some(match self {
            Preset::None | Preset::Smooth => return None,
            Preset::Scanlines => Params { sharp: 6.0, gain: 1.25, ..base },
            Preset::Arcade => Params {
                beam_min: 0.27,
                beam_max: 0.50,
                mask: Mask::Slot,
                mask_strength: 0.35,
                curvature: 0.025,
                vignette: 0.15,
                glow: 0.08,
                gain: 1.45,
                ..base
            },
            Preset::Tv => Params {
                scan: 0.65,
                beam_min: 0.36,
                beam_max: 0.56,
                sharp: 1.4,
                mask: Mask::Dot,
                mask_strength: 0.30,
                curvature: 0.045,
                vignette: 0.30,
                glow: 0.12,
                gain: 1.4,
            },
            Preset::Pvm => Params {
                beam_min: 0.22,
                beam_max: 0.42,
                sharp: 8.0,
                mask: Mask::Aperture,
                mask_strength: 0.25,
                glow: 0.04,
                gain: 1.45,
                ..base
            },
            Preset::Cabinet => Params {
                scan: 0.75,
                beam_min: 0.30,
                beam_max: 0.55,
                sharp: 1.3,
                mask: Mask::Slot,
                mask_strength: 0.08,
                curvature: 0.015,
                vignette: 0.06,
                glow: 0.06,
                gain: 1.15,
            },
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mask {
    None,
    /// Aperture grille: vertical R, G, B stripes.
    Aperture,
    /// Slot mask: R, G, B stripes with offset cuts.
    Slot,
    /// Dot mask (triads offset on alternate rows).
    Dot,
}

#[derive(Clone, Copy, Debug)]
struct Params {
    /// Strength of the lines (0 = no lines, 1 = separate beams).
    scan: f32,
    /// Beam thickness (deviation, in lines) for black and for white.
    beam_min: f32,
    beam_max: f32,
    /// Horizontal sharpness (1 = linear interpolation; more = harder).
    sharp: f32,
    mask: Mask,
    mask_strength: f32,
    /// Curvature of the screen (0 = flat).
    curvature: f32,
    vignette: f32,
    /// Glow: part of the colour without lines that is added.
    glow: f32,
    /// Gain to make up for what lines and mask darken.
    gain: f32,
}

/// Levels of distance to the line in the beam table.
const LEVELS: usize = 64;
/// Scale of the linear value in the tables (1.0 = `ONE`).
const ONE: f32 = 4095.0;
/// Entries of the linear value → output byte table.
const OUT_LUT: usize = 4096;

/// Linear [0, 1] → byte (gamma 2.2 of the screen).
fn out_lut() -> &'static [u8; OUT_LUT] {
    static L: OnceLock<[u8; OUT_LUT]> = OnceLock::new();
    L.get_or_init(|| {
        let mut t = [0u8; OUT_LUT];
        for (i, v) in t.iter_mut().enumerate() {
            *v = ((i as f32 / (OUT_LUT - 1) as f32).powf(1.0 / 2.2) * 255.0 + 0.5) as u8;
        }
        t
    })
}

/// Sampling of an output pixel: source columns and rows, horizontal weight
/// (0-256) and distance level to the line above.
#[derive(Clone, Copy, Debug, Default)]
struct Tap {
    xa: u16,
    xb: u16,
    t: u16,
    ya: u16,
    yb: u16,
    level: u8,
    /// Outside the screen (curvature).
    off: bool,
}

impl Tap {
    fn new(u: f32, v: f32, sw: usize, sh: usize, sharp: f32) -> Self {
        let fu = u - 0.5;
        let x0 = fu.floor();
        let t = ((fu - x0 - 0.5) * sharp + 0.5).clamp(0.0, 1.0);
        let fv = v - 0.5;
        let y0 = fv.floor();
        let d = fv - y0;
        let (sw, sh) = (sw as isize, sh as isize);
        Tap {
            xa: (x0 as isize).clamp(0, sw - 1) as u16,
            xb: (x0 as isize + 1).clamp(0, sw - 1) as u16,
            t: (t * 256.0 + 0.5) as u16,
            ya: (y0 as isize).clamp(0, sh - 1) as u16,
            yb: (y0 as isize + 1).clamp(0, sh - 1) as u16,
            level: (d * (LEVELS - 1) as f32 + 0.5) as u8,
            off: false,
        }
    }
}

/// Weights of the phosphor mask by even/odd row, column (period 6) and channel.
fn mask_table(p: &Params) -> [[[f32; 3]; 6]; 2] {
    let mut mask = [[[1f32; 3]; 6]; 2];
    let lo = 1.0 - p.mask_strength;
    for (row, m) in mask.iter_mut().enumerate() {
        for (x, w) in m.iter_mut().enumerate() {
            let ch = match p.mask {
                Mask::None => continue,
                Mask::Aperture | Mask::Slot => x % 3,
                // Requests the coin sound on the next vblank (requested by the
                // BIOS through vector `COIN_SOUND` of the header).
                Mask::Dot => (x + row * 2) % 3,
            };
            *w = [lo; 3];
            w[ch] = 1.0;
            // Slots: a darker cut on alternate rows, on alternate triads.
            if p.mask == Mask::Slot && row == 1 && (x / 3) % 2 == 0 {
                w.iter_mut().for_each(|c| *c *= 1.0 - p.mask_strength * 0.5);
            }
        }
    }
    mask
}

/// Mean brightness of the mask (to make up for it).
fn mask_average(p: &Params) -> f32 {
    mask_table(p).iter().flatten().flatten().sum::<f32>() / 36.0
}

// --- Tube with a frame ------------------------------------------------------
//
// Geometry in units of the output height (`oh`): the screen takes everything
// but `CAB_BEZEL` on each side. Its outline is a rectangle with rounded corners
// (`CAB_CORNER`) measured *after* the curvature, so the edges bulge as on a
// real tube and the picture fills it completely. The edge of the picture
// darkens softly; around it, an almost black bezel that gets lighter outwards
// and on which, by quality, the diffuse glow of the picture and its reflection
// are seen. The Android shader repeats the same computation
// (`GameView.CRT_AGSL`).

/// Bezel thickness (fraction of the height).
pub const CAB_BEZEL: f32 = 0.07;
/// Corner radius of the screen (fraction of the height).
pub const CAB_CORNER: f32 = 0.02;
/// Diffuse glow of the tube and reflection on the bezel (linear).
const CAB_GLOW: f32 = 0.10;
const CAB_REFLECT: f32 = 0.22;
/// Black gap between the picture and the frame (fraction of the bezel).
const CAB_GAP: f32 = 0.10;
/// Inner walls of the frame up to this fraction of the bezel; then, the flat
/// front.
const CAB_WALL: f32 = 0.78;
/// Grey of the frame (linear) and light of each wall: top, sides and bottom.
const CAB_PLASTIC: f32 = 0.030;
const CAB_LIGHT: [f32; 3] = [0.55, 0.95, 1.45];
/// Width of the darkening at the picture's edge (fraction of the height).
const CAB_EDGE: f32 = 0.006;
/// Saturation of the picture (1 = the game's).
pub const CAB_SATURATION: f32 = 0.88;
/// Reduction of the brightness map relative to the game.
pub const GLOW_DIV: usize = 4;

/// What is at a pixel of the output of the tube with a frame.
enum CabCell {
    /// Picture: coordinates in the game, shine of the glass (linear) and edge
    /// darkening (0-1).
    Screen { u: f32, v: f32, glass: f32, edge: f32 },
    /// Bezel: linear colour, point of the picture reflected (0-1), its weight
    /// (0-1, quality included) and how blurred it is (0 = sharp, 1 = the
    /// brightness map).
    Bezel { color: [f32; 3], ru: f32, rv: f32, w: f32, blur: f32 },
}

/// Deterministic texture noise (0-1).
fn hash(x: usize, y: usize) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8DA6_B343) ^ (y as u32).wrapping_mul(0xD816_3841);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5BD1_E995);
    h ^= h >> 15;
    (h & 0xFFFF) as f32 / 65535.0
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn cab_cell(x: usize, y: usize, ow: usize, oh: usize, p: &Params, q: Quality) -> CabCell {
    let unit = oh as f32;
    let (bz, rc) = (CAB_BEZEL * unit, CAB_CORNER * unit);
    let (hw, hh) = (ow as f32 * 0.5, oh as f32 * 0.5);
    let (px, py) = (x as f32 + 0.5 - hw, y as f32 + 0.5 - hh);
    let (bx, by) = ((hw - bz).max(1.0), (hh - bz).max(1.0));
    // Point of the picture (-1..1) after the curvature, in screen pixels.
    let (mut nx, mut ny) = (px / bx, py / by);
    if p.curvature > 0.0 {
        let k = p.curvature * 4.0;
        let s = 1.0 / (1.0 + k * 0.25);
        (nx, ny) = (nx * (1.0 + ny * ny * k * 0.5 + nx * nx * k * 0.25) * s, ny * (1.0 + nx * nx * k * 0.5 + ny * ny * k * 0.25) * s);
    }
    let (wx, wy) = (nx * bx, ny * by);
    // Signed distance to the screen's rounded rectangle.
    let (qx, qy) = (wx.abs() - bx + rc, wy.abs() - by + rc);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let sd = outside + qx.max(qy).min(0.0) - rc;
    let (_, reflect, glass) = q.strengths();
    if sd < 0.0 {
        // Shine of the glass: a soft spot at the top left.
        let (gx, gy) = (px / bx + 0.55, py / by + 0.65);
        let g = (1.0 - (gx * gx + gy * gy).sqrt() / 0.8).max(0.0);
        let edge = smoothstep(0.0, CAB_EDGE * unit, -sd);
        return CabCell::Screen { u: ((nx + 1.0) * 0.5).clamp(0.0, 1.0), v: ((ny + 1.0) * 0.5).clamp(0.0, 1.0), glass: glass * 0.03 * g * g, edge };
    }
    // Outward normal of the screen's edge.
    let (sx, sy) = (if wx < 0.0 { -1.0 } else { 1.0 }, if wy < 0.0 { -1.0 } else { 1.0 });
    let (gx, gy) = if qx > 0.0 && qy > 0.0 {
        (qx / outside * sx, qy / outside * sy)
    } else if qx > qy {
        (sx, 0.0)
    } else {
        (0.0, sy)
    };
    // Black gap, inner walls going in towards the screen (darker at the top and
    // lighter at the bottom, as with light from above) and the flat front with
    // a light edge on the ridge, plus a little grain.
    let t = (sd / bz).min(1.0);
    let light = if gy < -0.5 {
        CAB_LIGHT[0]
    } else if gy > 0.5 {
        CAB_LIGHT[2]
    } else {
        CAB_LIGHT[1]
    };
    let level = if t < CAB_GAP {
        0.003
    } else if t < CAB_WALL {
        // The wall gets lighter towards the front.
        let k = (t - CAB_GAP) / (CAB_WALL - CAB_GAP);
        CAB_PLASTIC * light * (0.35 + 0.65 * k)
    } else {
        let edge = (1.0 - (t - CAB_WALL) / 0.05).max(0.0);
        CAB_PLASTIC * (1.0 + 1.2 * edge)
    };
    let grain = 1.0 + 0.10 * (hash(x, y) - 0.5);
    let c = [level * grain, level * grain, level * grain * 1.08];
    // The reflection: the inner walls mirror the picture, like the glass of a
    // tube. The point symmetric about the edge is reflected (slightly
    // stretched, because the wall is at an angle), sharp next to the screen and
    // more blurred and weaker towards the front. On the front, nothing.
    let (w, blur) = if t < CAB_WALL {
        let k = ((t - CAB_GAP) / (CAB_WALL - CAB_GAP)).max(0.0);
        // Stronger at the bottom than at the top, like the light on the walls.
        let side = if gy < -0.5 { 0.6 } else if gy > 0.5 { 1.0 } else { 0.85 };
        (reflect * side * (1.0 - 0.5 * k), (0.8 + 0.2 * k * 1.5).min(1.0))
    } else {
        (0.0, 1.0)
    };
    let d = sd * 1.6;
    let (mx, my) = (wx - 2.0 * gx * d, wy - 2.0 * gy * d);
    CabCell::Bezel { color: c, ru: ((mx / bx + 1.0) * 0.5).clamp(0.0, 1.0), rv: ((my / by + 1.0) * 0.5).clamp(0.0, 1.0), w, blur }
}

/// Linear value of a byte (gamma 2.4 of the tube) in the `ONE` scale.
fn lin_lut() -> &'static [u16; 256] {
    static L: OnceLock<[u16; 256]> = OnceLock::new();
    L.get_or_init(|| {
        let mut t = [0u16; 256];
        for (i, v) in t.iter_mut().enumerate() {
            *v = ((i as f32 / 255.0).powf(2.4) * ONE).round() as u16;
        }
        t
    })
}

/// Brightness map: the picture (bytes R, G, B) reduced `GLOW_DIV` times in
/// linear space and blurred (binomial of 5, twice per axis). Returns the size;
/// `out` is in the `ONE` scale.
fn glow_map(src: &[[u8; 3]], sw: usize, sh: usize, out: &mut Vec<[u32; 3]>) -> (usize, usize) {
    let lut = lin_lut();
    let (gw, gh) = (sw.div_ceil(GLOW_DIV), sh.div_ceil(GLOW_DIV));
    out.clear();
    out.resize(gw * gh, [0; 3]);
    for gy in 0..gh {
        for gx in 0..gw {
            let (mut acc, mut n) = ([0u32; 3], 0);
            for y in gy * GLOW_DIV..((gy + 1) * GLOW_DIV).min(sh) {
                for x in gx * GLOW_DIV..((gx + 1) * GLOW_DIV).min(sw) {
                    let px = src[y * sw + x];
                    for c in 0..3 {
                        acc[c] += u32::from(lut[px[c] as usize]);
                    }
                    n += 1;
                }
            }
            out[gy * gw + gx] = acc.map(|a| a / n.max(1));
        }
    }
    // Binomial blur (1 4 6 4 1) by rows and by columns, twice.
    let mut tmp = vec![[0u32; 3]; gw * gh];
    for _ in 0..2 {
        blur_pass(out, &mut tmp, gw, gh, true);
        blur_pass(&tmp, out, gw, gh, false);
    }
    (gw, gh)
}

fn blur_pass(from: &[[u32; 3]], to: &mut [[u32; 3]], gw: usize, gh: usize, horizontal: bool) {
    for y in 0..gh {
        for x in 0..gw {
            let mut acc = [0u32; 3];
            for (i, w) in [1u32, 4, 6, 4, 1].into_iter().enumerate() {
                let d = i as isize - 2;
                let (sx, sy) = if horizontal {
                    ((x as isize + d).clamp(0, gw as isize - 1) as usize, y)
                } else {
                    (x, (y as isize + d).clamp(0, gh as isize - 1) as usize)
                };
                let v = from[sy * gw + sx];
                for c in 0..3 {
                    acc[c] += v[c] * w;
                }
            }
            to[y * gw + x] = acc.map(|v| v / 16);
        }
    }
}

/// Brightness map of an ARGB picture (`0xAARRGGBB`) for the GPU shader, in ARGB
/// with the gamma of the screen (2.2).
pub fn glow_argb(src: &[u32], sw: usize, sh: usize, out: &mut Vec<u32>) -> (usize, usize) {
    let bytes: Vec<[u8; 3]> = src[..sw * sh].iter().map(|&p| [(p >> 16) as u8, (p >> 8) as u8, p as u8]).collect();
    let mut lin = Vec::new();
    let (gw, gh) = glow_map(&bytes, sw, sh, &mut lin);
    let lut = out_lut();
    out.clear();
    out.extend(lin.iter().map(|v| {
        let b = |c: u32| u32::from(lut[(c as usize).min(OUT_LUT - 1)]);
        0xFF00_0000 | b(v[0]) << 16 | b(v[1]) << 8 | b(v[2])
    }));
    (gw, gh)
}

/// Prepared pixel of the tube with a frame.
#[derive(Clone, Copy, Default)]
struct Cab {
    /// 0 = picture, 2 = bezel.
    kind: u8,
    /// Linear colour that is added (bezel, tube or shine of the glass), `ONE`
    /// scale.
    base: [u16; 3],
    /// Point of the brightness map (in its pixels) and weight (0-256).
    gx: f32,
    gy: f32,
    w: u16,
    /// Darkening of the picture's edge (0-256; 256 = none).
    edge: u16,
    /// Mix between the sharp picture (0) and the brightness map (256).
    blur: u16,
}

/// Filter prepared for an input and an output size.
///
/// The contribution of each line to a pixel only depends on its distance and on
/// the (8-bit) value of the source pixel, so it is fully tabulated:
/// `beam[level][value]` already includes the gamma of the tube, the beam
/// thickness by brightness, the strength of the lines and the glow. Each output
/// pixel is a horizontal interpolation, two lookups per channel and a product
/// by the mask and the vignette.
pub struct Post {
    preset: Preset,
    sw: usize,
    sh: usize,
    ow: usize,
    oh: usize,
    /// Sampling by column and row (flat screen) or by pixel (curved).
    cols: Vec<Tap>,
    rows: Vec<Tap>,
    warp: Vec<Tap>,
    /// Contribution of a line by distance level and value.
    beam: Vec<[u16; 256]>,
    /// Mask × horizontal vignette × gain, by even/odd row, column and channel
    /// (8.8).
    colw: [Vec<[u16; 3]>; 2],
    /// Vertical vignette by row (0-256).
    rowv: Vec<u16>,
    /// Source in bytes R, G, B.
    src: Vec<[u8; 3]>,
    threads: usize,
    quality: Quality,
    /// Tube with a frame: one `Cab` per pixel (empty with the other presets).
    cab: Vec<Cab>,
    /// Brightness map of the frame (tube with a frame) and its size.
    glow: Vec<[u32; 3]>,
    gw: usize,
    gh: usize,
    /// Fixed helper threads: creating them on each frame causes stutters of
    /// several milliseconds on Android.
    pool: Option<Pool>,
}

/// Work of a frame for the helper threads.
#[derive(Clone, Copy)]
struct Job {
    post: *const Post,
    out: *mut u32,
    rows_per: usize,
}

// SAFETY: the main thread waits in `Pool::run` for all of them to finish
// before returning, so `post` and `out` stay alive and each thread writes
// only its own rows.
unsafe impl Send for Job {}

#[derive(Default)]
struct PoolState {
    generation: u64,
    job: Option<Job>,
    pending: usize,
    quit: bool,
}

#[derive(Default)]
struct PoolShared {
    state: std::sync::Mutex<PoolState>,
    go: std::sync::Condvar,
    done: std::sync::Condvar,
}

/// Group of `n` threads; thread `i` filters chunk `i + 1` (chunk 0 is done by
/// the caller).
struct Pool {
    shared: std::sync::Arc<PoolShared>,
    handles: Vec<std::thread::JoinHandle<()>>,
}

impl Pool {
    fn new(n: usize) -> Self {
        let shared = std::sync::Arc::new(PoolShared::default());
        let handles = (0..n)
            .map(|i| {
                let sh = shared.clone();
                std::thread::Builder::new()
                    .name(format!("post{}", i + 1))
                    .spawn(move || {
                        let mut seen = 0;
                        loop {
                            let job = {
                                let mut st = sh.state.lock().unwrap();
                                while !st.quit && st.generation == seen {
                                    st = sh.go.wait(st).unwrap();
                                }
                                if st.quit {
                                    return;
                                }
                                seen = st.generation;
                                st.job
                            };
                            if let Some(j) = job {
                                // SAFETY: see `Job`.
                                let post = unsafe { &*j.post };
                                let y0 = (i + 1) * j.rows_per;
                                if y0 < post.oh {
                                    let n = j.rows_per.min(post.oh - y0);
                                    let out = unsafe { std::slice::from_raw_parts_mut(j.out.add(y0 * post.ow), n * post.ow) };
                                    post.rows(y0, out);
                                }
                            }
                            let mut st = sh.state.lock().unwrap();
                            st.pending -= 1;
                            if st.pending == 0 {
                                sh.done.notify_one();
                            }
                        }
                    })
                    .expect("filter thread")
            })
            .collect();
        Self { shared, handles }
    }

    fn run(&self, post: &Post, out: &mut [u32], rows_per: usize) {
        let job = Job { post, out: out.as_mut_ptr(), rows_per };
        {
            let mut st = self.shared.state.lock().unwrap();
            st.job = Some(job);
            st.pending = self.handles.len();
            st.generation += 1;
        }
        self.shared.go.notify_all();
        let first = rows_per.min(post.oh);
        // SAFETY: chunk 0 does not overlap those of the threads.
        post.rows(0, unsafe { std::slice::from_raw_parts_mut(job.out, first * post.ow) });
        let mut st = self.shared.state.lock().unwrap();
        while st.pending > 0 {
            st = self.shared.done.wait(st).unwrap();
        }
        st.job = None;
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        self.shared.state.lock().unwrap().quit = true;
        self.shared.go.notify_all();
        for h in self.handles.drain(..) {
            let _ = h.join();
        }
    }
}

impl Post {
    /// Prepares the filter; `None` if the preset does not filter.
    pub fn new(preset: Preset, src_w: usize, src_h: usize, out_w: usize, out_h: usize) -> Option<Self> {
        Self::with_quality(preset, Quality::default(), src_w, src_h, out_w, out_h)
    }

    /// Like [`Post::new`], with the quality of the tube with a frame.
    pub fn with_quality(preset: Preset, quality: Quality, src_w: usize, src_h: usize, out_w: usize, out_h: usize) -> Option<Self> {
        let p = preset.params()?;
        if src_w == 0 || src_h == 0 || out_w == 0 || out_h == 0 {
            return None;
        }
        let (sw, sh, ow, oh) = (src_w, src_h, out_w, out_h);
        let sx = |x: usize| (x as f32 + 0.5) * sw as f32 / ow as f32;
        let sy = |y: usize| (y as f32 + 0.5) * sh as f32 / oh as f32;
        let (mut cols, mut rows, mut warp, mut cab) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        if preset == Preset::Cabinet {
            warp.reserve(ow * oh);
            cab.reserve(ow * oh);
            let to16 = |c: [f32; 3]| c.map(|v| (v * ONE).round().min(u16::MAX as f32) as u16);
            let (glow, _, _) = quality.strengths();
            let g = GLOW_DIV as f32;
            for y in 0..oh {
                for x in 0..ow {
                    match cab_cell(x, y, ow, oh, &p, quality) {
                        CabCell::Screen { u, v, glass, edge } => {
                            let (su, sv) = (u * sw as f32, v * sh as f32);
                            warp.push(Tap::new(su, sv, sw, sh, p.sharp));
                            let edge = (edge * 256.0) as u16;
                            cab.push(Cab { kind: 0, base: to16([glass; 3]), gx: su / g - 0.5, gy: sv / g - 0.5, w: (glow * 256.0) as u16, edge, blur: 256 });
                        }
                        CabCell::Bezel { color, ru, rv, w, blur } => {
                            warp.push(Tap { off: true, ..Tap::default() });
                            let (gx, gy) = (ru * sw as f32 / g - 0.5, rv * sh as f32 / g - 0.5);
                            cab.push(Cab { kind: 2, base: to16(color), gx, gy, w: (w * 256.0) as u16, edge: 0, blur: (blur * 256.0) as u16 });
                        }
                    }
                }
            }
        } else if p.curvature > 0.0 {
            warp.reserve(ow * oh);
            let k = p.curvature * 4.0;
            // Rescaled so that the corners do not go so far out.
            let s = 1.0 / (1.0 + k * 0.25);
            for y in 0..oh {
                let ny = (y as f32 + 0.5) / oh as f32 * 2.0 - 1.0;
                for x in 0..ow {
                    let nx = (x as f32 + 0.5) / ow as f32 * 2.0 - 1.0;
                    // Barrel distortion (like crt-geom): each axis is stretched
                    // by the distance on the other one.
                    let ux = nx * (1.0 + ny * ny * k * 0.5 + nx * nx * k * 0.25) * s;
                    let vy = ny * (1.0 + nx * nx * k * 0.5 + ny * ny * k * 0.25) * s;
                    warp.push(if ux.abs() > 1.0 || vy.abs() > 1.0 {
                        Tap { off: true, ..Tap::default() }
                    } else {
                        Tap::new((ux + 1.0) * 0.5 * sw as f32, (vy + 1.0) * 0.5 * sh as f32, sw, sh, p.sharp)
                    });
                }
            }
        } else {
            cols = (0..ow).map(|x| Tap::new(sx(x), 0.5, sw, sh, p.sharp)).collect();
            rows = (0..oh).map(|y| Tap::new(0.5, sy(y), sw, sh, p.sharp)).collect();
        }
        // Contribution of a line at distance `d` with value `v`.
        let beam = (0..LEVELS)
            .map(|level| {
                let d = level as f32 / (LEVELS - 1) as f32;
                let near = if level < LEVELS / 2 { 1.0 } else { 0.0 };
                let mut row = [0u16; 256];
                for (v, w) in row.iter_mut().enumerate() {
                    let c = (v as f32 / 255.0).powf(2.4);
                    let width = p.beam_min + (p.beam_max - p.beam_min) * c.sqrt();
                    let g = (-0.5 * (d / width) * (d / width)).exp();
                    let val = c * (near * (1.0 - p.scan) + g * p.scan + p.glow * (1.0 - d));
                    *w = (val * ONE).round().min(u16::MAX as f32) as u16;
                }
                row
            })
            .collect();
        let mask = mask_table(&p);
        let avg = mask_average(&p);
        let vig = |n: usize, i: usize| {
            let t = (i as f32 + 0.5) / n as f32;
            // 1 at the centre, drops towards the edges.
            (4.0 * t * (1.0 - t)).powf(p.vignette * 0.6)
        };
        let colw = [0, 1].map(|row| {
            (0..ow)
                .map(|x| mask[row][x % 6].map(|m| (m / avg * vig(ow, x) * p.gain * 256.0).round() as u16))
                .collect()
        });
        let rowv = (0..oh).map(|y| (vig(oh, y) * 256.0).round() as u16).collect();
        let threads = std::env::var("MSLUG_POST_THREADS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 4))
            .max(1);
        Some(Self { preset, sw, sh, ow, oh, cols, rows, warp, beam, colw, rowv, src: vec![[0; 3]; sw * sh], threads, quality, cab, glow: Vec::new(), gw: 0, gh: 0, pool: (threads > 1).then(|| Pool::new(threads - 1)) })
    }

    pub fn preset(&self) -> Preset {
        self.preset
    }

    pub fn quality(&self) -> Quality {
        self.quality
    }

    pub fn out_size(&self) -> (usize, usize) {
        (self.ow, self.oh)
    }

    /// Filters a frame. `src` is the game's picture in `0xRRGGBBAA` with
    /// `stride` pixels per row, starting at column `x0`; `out` receives
    /// `out_w × out_h` pixels in `0xAARRGGBB`.
    pub fn apply(&mut self, src: &[u32], stride: usize, x0: usize, out: &mut [u32]) {
        for y in 0..self.sh {
            for x in 0..self.sw {
                let px = src[y * stride + x0 + x];
                self.src[y * self.sw + x] = [(px >> 24) as u8, (px >> 16) as u8, (px >> 8) as u8];
            }
        }
        if !self.cab.is_empty() {
            let mut glow = std::mem::take(&mut self.glow);
            (self.gw, self.gh) = glow_map(&self.src, self.sw, self.sh, &mut glow);
            self.glow = glow;
        }
        let rows_per = self.oh.div_ceil(self.threads);
        let out = &mut out[..self.ow * self.oh];
        match &self.pool {
            Some(pool) => pool.run(self, out, rows_per),
            None => self.rows(0, out),
        }
    }

    fn rows(&self, y0: usize, out: &mut [u32]) {
        let lut = out_lut();
        for (dy, row) in out.chunks_mut(self.ow).enumerate() {
            let y = y0 + dy;
            let colw = &self.colw[y & 1];
            let rv = u32::from(self.rowv[y]);
            if !self.cab.is_empty() {
                for (x, o) in row.iter_mut().enumerate() {
                    *o = self.cab_pixel(lut, y * self.ow + x, &colw[x], rv);
                }
            } else if self.warp.is_empty() {
                let ty = self.rows[y];
                let (ra, rb) = (&self.src[ty.ya as usize * self.sw..][..self.sw], &self.src[ty.yb as usize * self.sw..][..self.sw]);
                let (ba, bb) = (&self.beam[ty.level as usize], &self.beam[LEVELS - 1 - ty.level as usize]);
                for ((o, tx), w) in row.iter_mut().zip(&self.cols).zip(colw) {
                    *o = self.pixel(lut, ra, rb, ba, bb, *tx, w, rv);
                }
            } else {
                for (x, o) in row.iter_mut().enumerate() {
                    let tp = self.warp[y * self.ow + x];
                    *o = if tp.off {
                        0xFF00_0000
                    } else {
                        let (ra, rb) = (&self.src[tp.ya as usize * self.sw..][..self.sw], &self.src[tp.yb as usize * self.sw..][..self.sw]);
                        let (ba, bb) = (&self.beam[tp.level as usize], &self.beam[LEVELS - 1 - tp.level as usize]);
                        self.pixel(lut, ra, rb, ba, bb, tp, &colw[x], rv)
                    };
                }
            }
        }
    }

    /// Brightness map at `(gx, gy)` (bilinear), `ONE` scale. The game's picture
    /// at point (`x`, `y`) of its pixels, bilinear and linear (`ONE` scale).
    fn lin_at(&self, x: f32, y: f32) -> [u32; 3] {
        let lut = lin_lut();
        let (sw, sh) = (self.sw as isize, self.sh as isize);
        let (x0, y0) = (x.floor(), y.floor());
        let (tx, ty) = (((x - x0) * 256.0) as u32, ((y - y0) * 256.0) as u32);
        let at = |x: isize, y: isize| self.src[(y.clamp(0, sh - 1) * sw + x.clamp(0, sw - 1)) as usize];
        let (x0, y0) = (x0 as isize, y0 as isize);
        let (a, b, c, d) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
        std::array::from_fn(|i| {
            let l = |p: [u8; 3]| u32::from(lut[p[i] as usize]);
            let top = (l(a) * (256 - tx) + l(b) * tx) >> 8;
            let bot = (l(c) * (256 - tx) + l(d) * tx) >> 8;
            (top * (256 - ty) + bot * ty) >> 8
        })
    }

    fn glow_at(&self, gx: f32, gy: f32) -> [u32; 3] {
        let (gw, gh) = (self.gw as isize, self.gh as isize);
        let (x0, y0) = (gx.floor(), gy.floor());
        let (tx, ty) = (((gx - x0) * 256.0) as u32, ((gy - y0) * 256.0) as u32);
        let at = |x: isize, y: isize| self.glow[(y.clamp(0, gh - 1) * gw + x.clamp(0, gw - 1)) as usize];
        let (x0, y0) = (x0 as isize, y0 as isize);
        let (a, b, c, d) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
        std::array::from_fn(|i| {
            let top = (a[i] * (256 - tx) + b[i] * tx) >> 8;
            let bot = (c[i] * (256 - tx) + d[i] * tx) >> 8;
            (top * (256 - ty) + bot * ty) >> 8
        })
    }

    /// Pixel of the tube with a frame.
    fn cab_pixel(&self, lut: &[u8; OUT_LUT], i: usize, w: &[u16; 3], rv: u32) -> u32 {
        let c = self.cab[i];
        let mut val = c.base.map(u32::from);
        if c.kind == 0 {
            let tp = self.warp[i];
            let (ra, rb) = (&self.src[tp.ya as usize * self.sw..][..self.sw], &self.src[tp.yb as usize * self.sw..][..self.sw]);
            let (ba, bb) = (&self.beam[tp.level as usize], &self.beam[LEVELS - 1 - tp.level as usize]);
            let (xa, xb) = (tp.xa as usize, tp.xb as usize);
            let t = u32::from(tp.t);
            for ch in 0..3 {
                let a = (u32::from(ra[xa][ch]) * (256 - t) + u32::from(ra[xb][ch]) * t) >> 8;
                let b = (u32::from(rb[xa][ch]) * (256 - t) + u32::from(rb[xb][ch]) * t) >> 8;
                let v = u32::from(ba[a as usize & 255]) + u32::from(bb[b as usize & 255]);
                val[ch] += ((((v * u32::from(w[ch])) >> 8) * rv >> 8) * u32::from(c.edge)) >> 8;
            }
        }
        if c.kind == 0 {
            // Slightly less colour, around the luminance.
            let l = (val[0] * 54 + val[1] * 183 + val[2] * 19) >> 8;
            let k = (CAB_SATURATION * 256.0) as i32;
            val = val.map(|v| (l as i32 + (((v as i32 - l as i32) * k) >> 8)).max(0) as u32);
        }
        if c.w > 0 && !self.glow.is_empty() {
            let mut g = self.glow_at(c.gx, c.gy);
            if c.blur < 256 {
                let s = self.lin_at((c.gx + 0.5) * GLOW_DIV as f32 - 0.5, (c.gy + 0.5) * GLOW_DIV as f32 - 0.5);
                let b = u32::from(c.blur);
                g = std::array::from_fn(|i| (s[i] * (256 - b) + g[i] * b) >> 8);
            }
            for ch in 0..3 {
                val[ch] += (g[ch] * u32::from(c.w)) >> 8;
            }
        }
        let mut out = 0xFF00_0000u32;
        for ch in 0..3 {
            out |= u32::from(lut[(val[ch] as usize).min(OUT_LUT - 1)]) << (16 - 8 * ch);
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    fn pixel(&self, lut: &[u8; OUT_LUT], ra: &[[u8; 3]], rb: &[[u8; 3]], ba: &[u16; 256], bb: &[u16; 256], tx: Tap, w: &[u16; 3], rv: u32) -> u32 {
        let (xa, xb) = (tx.xa as usize, tx.xb as usize);
        let t = u32::from(tx.t);
        let (a0, a1, b0, b1) = (ra[xa], ra[xb], rb[xa], rb[xb]);
        let mut out = 0xFF00_0000u32;
        for c in 0..3 {
            let a = (u32::from(a0[c]) * (256 - t) + u32::from(a1[c]) * t) >> 8;
            let b = (u32::from(b0[c]) * (256 - t) + u32::from(b1[c]) * t) >> 8;
            let val = u32::from(ba[a as usize & 255]) + u32::from(bb[b as usize & 255]);
            let val = ((val * u32::from(w[c])) >> 8) * rv >> 8;
            out |= u32::from(lut[(val as usize).min(OUT_LUT - 1)]) << (16 - 8 * c);
        }
        out
    }
}

/// Rectangle where the picture fits (`w × h` game pixels, with `pixel_aspect`)
/// within `out_w × out_h`, centred and undistorted.
pub fn fit(w: usize, h: usize, pixel_aspect: f32, out_w: u32, out_h: u32) -> (u32, u32, u32, u32) {
    let ar = w as f32 * pixel_aspect / h as f32;
    let (ow, oh) = (out_w as f32, out_h as f32);
    let (fw, fh) = if ow / oh > ar { (oh * ar, oh) } else { (ow, ow / ar) };
    let (fw, fh) = (fw.round().max(1.0) as u32, fh.round().max(1.0) as u32);
    ((out_w - fw.min(out_w)) / 2, (out_h - fh.min(out_h)) / 2, fw.min(out_w), fh.min(out_h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_round_trip() {
        for p in Preset::ALL {
            assert_eq!(Preset::from_id(p.id()), Some(p));
            assert_eq!(Preset::from_index(p.index()), p);
            assert!(Preset::MENU.contains(&p));
            assert_eq!(p.gpu_params().is_some(), p.computes());
        }
        assert!(Post::new(Preset::None, 304, 224, 100, 100).is_none());
    }

    #[test]
    fn qualities_round_trip() {
        for q in Quality::ALL {
            assert_eq!(Quality::from_id(q.id()), Some(q));
            assert_eq!(Quality::from_index(q.index()), q);
        }
        // The other filters have no frame.
        assert_eq!(Preset::Arcade.gpu_cabinet(Quality::High)[0], 0.0);
        assert_eq!(Preset::Cabinet.gpu_cabinet(Quality::Low)[..4], [1.0, 0.0, 0.0, 0.0]);
    }

    /// Tube with a frame: the bezel is dark, the centre is visible and the high
    /// quality reflects the picture on the bezel.
    #[test]
    fn cabinet_bezel_and_reflection() {
        let (sw, sh, ow, oh) = (32, 24, 160, 120);
        let lum = |px: u32| (px >> 16 & 0xFF) + (px >> 8 & 0xFF) + (px & 0xFF);
        let white = vec![0xFFFF_FFFF; sw * sh];
        let mut run = |q| {
            let mut post = Post::with_quality(Preset::Cabinet, q, sw, sh, ow, oh).unwrap();
            let mut out = vec![0; ow * oh];
            post.apply(&white, sw, 0, &mut out);
            out
        };
        let (low, high) = (run(Quality::Low), run(Quality::High));
        assert!(lum(low[(oh / 2) * ow + ow / 2]) > 3 * 100, "dark centre");
        // Bezel at mid height, next to the left edge of the screen.
        let edge = (oh / 2) * ow + (CAB_BEZEL * oh as f32) as usize - 1;
        assert!(lum(low[edge]) < 3 * 80, "light bezel ({})", lum(low[edge]));
        assert!(lum(high[edge]) > lum(low[edge]), "no reflection at high quality");
    }

    /// White stays light, black stays black and the lines are noticeable.
    #[test]
    fn white_black_and_scanlines() {
        let (sw, sh) = (16, 8);
        for preset in [Preset::Scanlines, Preset::Arcade, Preset::Tv, Preset::Pvm] {
            let (ow, oh) = (sw * 5, sh * 5);
            let mut post = Post::new(preset, sw, sh, ow, oh).unwrap();
            let mut out = vec![0; ow * oh];
            post.apply(&vec![0xFFFF_FFFF; sw * sh], sw, 0, &mut out);
            let lum = |px: u32| (px >> 16 & 0xFF) + (px >> 8 & 0xFF) + (px & 0xFF);
            let center = out[(oh / 2) * ow + ow / 2 - 2..(oh / 2) * ow + ow / 2 + 1].iter().map(|&p| lum(p)).sum::<u32>();
            assert!(center > 3 * 3 * 150, "{preset:?}: dark centre ({center})");
            post.apply(&vec![0x0000_00FF; sw * sh], sw, 0, &mut out);
            assert!(out.iter().all(|&p| p & 0xFF_FFFF == 0), "{preset:?}: black is not black");
            // Mid grey: the row at the centre of a line is lighter than that of
            // the gap between lines.
            post.apply(&vec![0x6060_60FF; sw * sh], sw, 0, &mut out);
            let row = |y: usize| out[y * ow + ow / 2 - 3..y * ow + ow / 2 + 3].iter().map(|&p| lum(p)).sum::<u32>();
            if preset != Preset::Tv {
                assert!(row(oh / 2 + 2) > row(oh / 2) + 30, "{preset:?}: no lines");
            }
        }
    }

    #[test]
    fn fit_keeps_aspect() {
        let (x, y, w, h) = fit(304, 224, 1.0, 2400, 1080);
        assert_eq!((w, h), (1466, 1080));
        assert_eq!((x, y), (467, 0));
        let (_, _, w2, _) = fit(304, 224, PIXEL_ASPECT, 2400, 1080);
        assert!(w2 > w);
    }
}

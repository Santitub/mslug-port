//! Frames for the black bars: what is painted around the game's picture when
//! the screen does not have its aspect (4:3).
//!
//! There is a frame only where there is a bar: it is computed from the window
//! and the game's rectangle. It is pixel art at the game's pixel size, dark so
//! as not to distract; the soldiers come from the player's ROM
//! ([`crate::skins`]). The ambient picture (the blurred game behind) is drawn
//! by each frontend.

use crate::skins;
use neogeo_hw::System;

/// Frames to choose from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Bezel {
    /// Franjas negras.
    Off,
    /// Camouflaged plate.
    Plate,
    /// Like the plate, with Marco and Tarma at the sides.
    #[default]
    Soldiers,
    /// The game blurred.
    Ambient,
}

impl Bezel {
    pub const ALL: [Bezel; 4] = [Bezel::Off, Bezel::Plate, Bezel::Soldiers, Bezel::Ambient];

    pub fn id(self) -> &'static str {
        match self {
            Bezel::Off => "none",
            Bezel::Plate => "plate",
            Bezel::Soldiers => "soldiers",
            Bezel::Ambient => "ambient",
        }
    }

    pub fn from_id(s: &str) -> Option<Bezel> {
        Bezel::ALL.into_iter().find(|b| b.id() == s)
    }

    pub fn from_index(i: i32) -> Bezel {
        usize::try_from(i).ok().and_then(|i| Bezel::ALL.get(i).copied()).unwrap_or_default()
    }
}

/// Rectangle of the game's picture on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

/// Minimum bar (in screen pixels) to put a frame.
const MIN_BAND: usize = 6;

/// Are there bars left around the game?
pub fn has_bands(w: usize, h: usize, game: Area) -> bool {
    game.x.max(w.saturating_sub(game.x + game.w)) >= MIN_BAND || game.y.max(h.saturating_sub(game.y + game.h)) >= MIN_BAND
}

type Rgb = [u8; 3];
/// Camouflage greens, from darkest to lightest.
const CAMO: [Rgb; 4] = [[19, 22, 15], [27, 31, 20], [36, 39, 25], [44, 42, 28]];
const EDGE_LIGHT: Rgb = [112, 102, 64];
const EDGE_DARK: Rgb = [10, 11, 7];
const YELLOW: Rgb = [176, 136, 30];
const INK: Rgb = [20, 18, 11];

/// Noise of `s`-pixel cells, smoothed (0..1).
fn noise(x: f32, y: f32, s: f32, seed: u32) -> f32 {
    let hash = |x: i32, y: i32| {
        let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed;
        h ^= h >> 15;
        h = h.wrapping_mul(0x2C1B_3C6D);
        h ^= h >> 12;
        (h & 0xFFFF) as f32 / 65535.0
    };
    let (x, y) = (x / s, y / s);
    let (ix, iy) = (x.floor(), y.floor());
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let (fx, fy) = (smooth(x - ix), smooth(y - iy));
    let (ix, iy) = (ix as i32, iy as i32);
    let a = hash(ix, iy) * (1.0 - fx) + hash(ix + 1, iy) * fx;
    let b = hash(ix, iy + 1) * (1.0 - fx) + hash(ix + 1, iy + 1) * fx;
    a * (1.0 - fy) + b * fy
}

/// Canvas of fat pixels.
struct Canvas {
    w: i32,
    h: i32,
    px: Vec<Rgb>,
}

impl Canvas {
    fn put(&mut self, x: i32, y: i32, c: Rgb) {
        if (0..self.w).contains(&x) && (0..self.h).contains(&y) {
            self.px[(y * self.w + x) as usize] = c;
        }
    }
    /// Multiplies the brightness (in 1/16).
    fn shade(&mut self, x: i32, y: i32, k: u16) {
        if (0..self.w).contains(&x) && (0..self.h).contains(&y) {
            let p = &mut self.px[(y * self.w + x) as usize];
            *p = p.map(|v| (u16::from(v) * k / 16) as u8);
        }
    }
    fn rivet(&mut self, x: i32, y: i32) {
        for (dx, dy, c) in [(0, 0, EDGE_LIGHT), (1, 0, [84, 77, 50]), (0, 1, [84, 77, 50]), (1, 1, EDGE_DARK), (2, 1, EDGE_DARK), (1, 2, EDGE_DARK)] {
            self.put(x + dx, y + dy, c);
        }
    }
}

/// Frame (RGBA, `w`×`h`) for the game's picture at `game`; the game's hole is
/// transparent. `None` if not due (no bars, off or ambient). `sys` = machine
/// with the ROM, for the soldiers.
pub fn render(style: Bezel, skin: skins::Style, sys: Option<&System>, w: usize, h: usize, game: Area) -> Option<Vec<u8>> {
    if matches!(style, Bezel::Off | Bezel::Ambient) || !has_bands(w, h, game) || w == 0 || h == 0 {
        return None;
    }
    // One pixel of the frame = one of the game.
    let cell = (game.h / crate::SCREEN_H).max(1);
    let (cw, ch) = (w.div_ceil(cell) as i32, h.div_ceil(cell) as i32);
    let mut c = Canvas { w: cw, h: ch, px: vec![CAMO[0]; (cw * ch) as usize] };
    for y in 0..ch {
        for x in 0..cw {
            let (fx, fy) = (x as f32, y as f32);
            let n = noise(fx, fy * 1.6, 22.0, 7) * 0.65 + noise(fx, fy * 1.6, 9.0, 99) * 0.35;
            let i = if n < 0.40 { 0 } else if n < 0.54 { 1 } else if n < 0.66 { 2 } else { 3 };
            c.put(x, y, CAMO[i]);
        }
    }
    // The game's hole in cells (from outside).
    let (gx, gy) = ((game.x / cell) as i32, (game.y / cell) as i32);
    let (gr, gb) = ((game.x + game.w).div_ceil(cell) as i32, (game.y + game.h).div_ceil(cell) as i32);
    let left = gx;
    let right = cw - gr;
    let (side_l, side_r) = (left * cell as i32 >= MIN_BAND as i32, right * cell as i32 >= MIN_BAND as i32);
    // Plate joints and rivets on the side bars.
    let seam = 56;
    for (x0, x1, on) in [(0, gx, side_l), (gr, cw, side_r)] {
        if !on || x1 - x0 < 12 {
            continue;
        }
        let mut y = ch / 2 % seam;
        while y < ch {
            for x in x0..x1 {
                c.shade(x, y, 8);
                c.shade(x, y + 1, 22);
            }
            // The game's bezel covers 4 pixels inside.
            for x in if x0 == 0 { [4, x1 - 9] } else { [x0 + 7, x1 - 6] } {
                c.rivet(x, y - 6);
                c.rivet(x, y + 5);
            }
            y += seam;
        }
    }
    if style == Bezel::Soldiers {
        if let Some(sys) = sys {
            for (who, x0, x1, on) in [(0u8, 0, gx, side_l), (1, gr, cw, side_r)] {
                let band = x1 - x0 - 4;
                // They fit at the game's size or larger (double, if there is
                // room).
                let k = (band / (skins::W as i32 + 2)).min(3);
                if !on || k < 1 {
                    continue;
                }
                let Some(img) = skins::render_style(sys, who, 0, skin) else { continue };
                let (sw, sh) = (skins::W as i32 * k, skins::H as i32 * k);
                let ground = ch - (ch / 9).max(10);
                let (sx, sy) = (x0 + (x1 - x0 - 2 - sw) / 2, ground - sh);
                // Ground: hazard strip and shadow at the feet.
                for x in x0..x1 {
                    for y in 0..5 {
                        c.put(x, ground + 1 + y, if (x + y).rem_euclid(10) < 5 { YELLOW } else { INK });
                    }
                    c.put(x, ground, EDGE_LIGHT);
                    c.put(x, ground + 6, EDGE_DARK);
                }
                // Light behind the soldier.
                let (lx, ly, r) = (sx + sw / 2, sy + sh / 2, sh);
                for y in ly - r..ground {
                    for x in x0..x1 {
                        let d = (((x - lx).pow(2) + (y - ly).pow(2)) as f32).sqrt() / r as f32;
                        // Three steps, like a pixel art spotlight.
                        let k = if d < 0.45 { 30 } else if d < 0.7 { 25 } else if d < 0.95 { 20 } else { 16 };
                        c.shade(x, y, k);
                    }
                }
                for y in 0..sh {
                    for x in 0..sw {
                        // Both face the game: Tarma is mirrored.
                        let tx = if who == 0 { x / k } else { skins::W as i32 - 1 - x / k };
                        let p = &img[((y / k * skins::W as i32 + tx) * 4) as usize..][..4];
                        if p[3] != 0 {
                            c.put(sx + x, sy + y, [p[0], p[1], p[2]]);
                        }
                    }
                }
            }
        }
    }
    // Bezel around the game.
    for (d, col) in [(0, EDGE_DARK), (1, EDGE_LIGHT), (2, [66, 62, 40]), (3, EDGE_DARK)] {
        for y in gy - 1 - d..=gb + d {
            c.put(gx - 1 - d, y, col);
            c.put(gr + d, y, col);
        }
        for x in gx - 1 - d..=gr + d {
            c.put(x, gy - 1 - d, col);
            c.put(x, gb + d, col);
        }
    }
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            if (game.x..game.x + game.w).contains(&x) && (game.y..game.y + game.h).contains(&y) {
                continue;
            }
            let [r, g, b] = c.px[(y / cell) * cw as usize + x / cell];
            out[(y * w + x) * 4..][..4].copy_from_slice(&[r, g, b, 255]);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_on_bands() {
        let full = Area { x: 0, y: 0, w: 304, h: 224 };
        assert!(render(Bezel::Plate, skins::Style::Classic, None, 304, 224, full).is_none());
        let g = Area { x: 40, y: 0, w: 304, h: 224 };
        let px = render(Bezel::Plate, skins::Style::Classic, None, 384, 224, g).unwrap();
        // The hole is transparent and the bars opaque.
        assert_eq!(px[(100 * 384 + 200) * 4 + 3], 0);
        assert!([0usize, 39, 344, 383].iter().all(|x| px[(100 * 384 + x) * 4 + 3] == 255));
        assert!(render(Bezel::Off, skins::Style::Classic, None, 384, 224, g).is_none());
        for b in Bezel::ALL {
            assert_eq!(Bezel::from_id(b.id()), Some(b));
        }
    }
}

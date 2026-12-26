//! Drawing of the interface (start screen, settings and controls menu) at the
//! real resolution of the window, with a military look: steel plates with
//! rivets, hazard strips and stencil letters.
//!
//! Fonts (in `assets/`, OFL licence): Barlow Condensed Medium and SemiBold for
//! the text and Black Ops One (stencil) for the titles.

use fontdue::{Font, FontSettings};
use sdl2::pixels::{Color, PixelFormatEnum};
use sdl2::rect::{Point, Rect};
use sdl2::render::{BlendMode, Texture, TextureCreator, WindowCanvas};
use sdl2::video::WindowContext;
use std::collections::HashMap;

const FONT: &[u8] = include_bytes!("../assets/BarlowCondensed-Medium.ttf");
const FONT_BOLD: &[u8] = include_bytes!("../assets/BarlowCondensed-SemiBold.ttf");
const FONT_STENCIL: &[u8] = include_bytes!("../assets/BlackOpsOne-Regular.ttf");

/// Font.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Face {
    /// Normal text.
    Regular,
    /// Options, labels and tabs.
    Bold,
    /// Titles (stencil letters).
    Stencil,
}

/// Colours of the interface: olive green, khaki, sand and ammo-box yellow.
pub mod theme {
    use sdl2::pixels::Color;
    pub const BORDER: Color = Color::RGB(112, 102, 64);
    pub const TEXT: Color = Color::RGB(234, 226, 200);
    pub const HINT: Color = Color::RGB(162, 154, 122);
    pub const DISABLED: Color = Color::RGB(98, 96, 78);
    pub const ACCENT: Color = Color::RGB(242, 190, 44);
    /// Text on yellow.
    pub const INK: Color = Color::RGB(22, 20, 12);
    /// Khaki of the section titles.
    pub const KHAKI: Color = Color::RGB(176, 160, 104);
    /// Stamp red.
    pub const RED: Color = Color::RGB(168, 52, 34);
    /// "Correct" green.
    pub const OK: Color = Color::RGB(132, 178, 74);
}

struct Glyph<'a> {
    tex: Option<Texture<'a>>,
    w: u32,
    h: u32,
    xmin: i32,
    ymin: i32,
    advance: f32,
}

pub struct Ui<'a> {
    tc: &'a TextureCreator<WindowContext>,
    fonts: [Font; 3],
    /// Scale factor (HiDPI screens: real pixels per point).
    scale: f32,
    glyphs: HashMap<(Face, char, u32), Glyph<'a>>,
    /// Illustrations already painted (name → size and texture).
    images: HashMap<String, (u32, u32, Texture<'a>)>,
    /// Video texture (filter preview) and its size.
    video: Option<(u32, u32, Texture<'a>)>,
}

impl<'a> Ui<'a> {
    pub fn new(tc: &'a TextureCreator<WindowContext>) -> Self {
        let load = |b| Font::from_bytes(b, FontSettings::default()).expect("bundled font");
        Ui { tc, fonts: [load(FONT), load(FONT_BOLD), load(FONT_STENCIL)], scale: 1.0, glyphs: HashMap::new(), images: HashMap::new(), video: None }
    }

    /// Sets the scale (real pixels / window points).
    pub fn set_scale(&mut self, s: f32) {
        if (s - self.scale).abs() > 0.01 {
            self.scale = s;
            self.glyphs.clear();
        }
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// `v` points in real pixels.
    pub fn px(&self, v: f32) -> i32 {
        (v * self.scale).round() as i32
    }

    fn size(&self) -> u32 {
        self.px(17.0) as u32
    }

    fn font(&self, face: Face) -> &Font {
        &self.fonts[face as usize]
    }

    /// Height of a line of text and position of the baseline.
    pub fn line(&self) -> (i32, i32) {
        self.line_at(Face::Regular, self.size())
    }

    /// Like [`Ui::line`], with another font and size (in real pixels).
    pub fn line_at(&self, face: Face, size: u32) -> (i32, i32) {
        let m = self.font(face).horizontal_line_metrics(size as f32).expect("metrics");
        ((m.ascent - m.descent).ceil() as i32, m.ascent.round() as i32)
    }

    fn glyph(&mut self, face: Face, c: char, size: u32) -> &Glyph<'a> {
        // On changing the window size the letter sizes change: the cache must
        // not grow without limit.
        if self.glyphs.len() > 4000 && !self.glyphs.contains_key(&(face, c, size)) {
            self.glyphs.clear();
        }
        let tc = self.tc;
        let font = &self.fonts[face as usize];
        self.glyphs.entry((face, c, size)).or_insert_with(|| {
            let (m, cov) = font.rasterize(c, size as f32);
            let tex = (m.width > 0 && m.height > 0)
                .then(|| {
                    let mut px = Vec::with_capacity(cov.len() * 4);
                    for a in cov {
                        px.extend_from_slice(&[255, 255, 255, a]);
                    }
                    let mut t = tc
                        .create_texture_static(PixelFormatEnum::ABGR8888, m.width as u32, m.height as u32)
                        .ok()?;
                    t.update(None, &px, m.width * 4).ok()?;
                    t.set_blend_mode(BlendMode::Blend);
                    Some(t)
                })
                .flatten();
            Glyph { tex, w: m.width as u32, h: m.height as u32, xmin: m.xmin, ymin: m.ymin, advance: m.advance_width }
        })
    }

    /// Width of `s` in pixels.
    pub fn width(&mut self, s: &str) -> i32 {
        self.width_at(Face::Regular, self.size(), s)
    }

    /// Width of `s` with another font and size.
    pub fn width_at(&mut self, face: Face, size: u32, s: &str) -> i32 {
        s.chars().map(|c| self.glyph(face, c, size).advance).sum::<f32>().round() as i32
    }

    /// Writes `s` with the top of the line at `y`.
    pub fn text(&mut self, canvas: &mut WindowCanvas, x: i32, y: i32, s: &str, color: Color) {
        self.text_at(canvas, Face::Regular, self.size(), x, y, s, color);
    }

    /// Like [`Ui::text`], with another font and size (in real pixels).
    #[allow(clippy::too_many_arguments)]
    pub fn text_at(&mut self, canvas: &mut WindowCanvas, face: Face, size: u32, x: i32, y: i32, s: &str, color: Color) {
        let (_, base) = self.line_at(face, size);
        let mut pen = x as f32;
        for c in s.chars() {
            self.glyph(face, c, size);
            let g = self.glyphs.get_mut(&(face, c, size)).expect("glyph just created");
            let adv = g.advance;
            let (gx, gy) = (pen.round() as i32 + g.xmin, y + base - g.ymin - g.h as i32);
            let (w, h) = (g.w, g.h);
            if let Some(t) = &mut g.tex {
                // The textures are white: the colour goes by modulation.
                t.set_color_mod(color.r, color.g, color.b);
                t.set_alpha_mod(color.a);
                let _ = canvas.copy(t, None, Rect::new(gx, gy, w, h));
            }
            pen += adv;
        }
    }

    /// Draws illustration `name` in `dst`. It is painted with `make` (RGBA) the
    /// first time and each time the size of `dst` changes.
    pub fn image(&mut self, canvas: &mut WindowCanvas, name: &str, dst: Rect, alpha: u8, make: impl FnOnce() -> (u32, u32, Vec<u8>)) {
        let fresh = self.images.get(name).is_some_and(|(w, h, _)| (*w, *h) == (dst.width(), dst.height()));
        if !fresh {
            self.images.remove(name);
            let (w, h, px) = make();
            let Ok(mut t) = self.tc.create_texture_static(PixelFormatEnum::ABGR8888, w, h) else { return };
            if t.update(None, &px, w as usize * 4).is_err() {
                return;
            }
            t.set_blend_mode(BlendMode::Blend);
            self.images.insert(name.to_string(), (dst.width(), dst.height(), t));
        }
        if let Some((_, _, t)) = self.images.get_mut(name) {
            t.set_alpha_mod(alpha);
            let _ = canvas.copy(t, None, dst);
        }
    }

    /// Draws a picture that changes every time (`w`×`h` pixels `0xAARRGGBB`)
    /// scaled to `dst`.
    pub fn video(&mut self, canvas: &mut WindowCanvas, w: u32, h: u32, px: &[u32], dst: Rect, smooth: bool) {
        if !self.video.as_ref().is_some_and(|(vw, vh, _)| (*vw, *vh) == (w, h)) {
            self.video = self.tc.create_texture_streaming(PixelFormatEnum::ARGB8888, w, h).ok().map(|t| (w, h, t));
        }
        let Some((_, _, t)) = &mut self.video else { return };
        let bytes: Vec<u8> = px.iter().flat_map(|p| p.to_ne_bytes()).collect();
        if t.update(None, &bytes, w as usize * 4).is_ok() {
            t.set_scale_mode(if smooth { sdl2::render::ScaleMode::Linear } else { sdl2::render::ScaleMode::Nearest });
            let _ = canvas.copy(t, None, dst);
        }
    }

    /// Filled rectangle with rounded (smoothed) corners of radius `r`.
    pub fn round_rect(&self, canvas: &mut WindowCanvas, rc: Rect, r: i32, color: Color) {
        canvas.set_blend_mode(BlendMode::Blend);
        let r = r.min(rc.width() as i32 / 2).min(rc.height() as i32 / 2).max(0);
        let (x, y, w, h) = (rc.x(), rc.y(), rc.width() as i32, rc.height() as i32);
        canvas.set_draw_color(color);
        if h > 2 * r {
            let _ = canvas.fill_rect(Rect::new(x, y + r, w as u32, (h - 2 * r) as u32));
        }
        if r == 0 {
            return;
        }
        // Rows of the corners: opaque middle stretch and edges with the
        // coverage of each pixel.
        for i in 0..r {
            let dy = r as f32 - i as f32 - 0.5;
            let mut solid = 0;
            let mut edge = Vec::new();
            for j in 0..r {
                let dx = r as f32 - j as f32 - 0.5;
                let d = (dx * dx + dy * dy).sqrt();
                let cov = (r as f32 - d + 0.5).clamp(0.0, 1.0);
                if cov >= 1.0 {
                    solid = r - j;
                    break;
                }
                if cov > 0.0 {
                    edge.push((j, cov));
                }
            }
            for yy in [y + i, y + h - 1 - i] {
                                let inner = w - 2 * (r - solid);
                canvas.set_draw_color(color);
                if inner > 0 {
                    let _ = canvas.fill_rect(Rect::new(x + r - solid, yy, inner as u32, 1));
                }
                for &(j, cov) in &edge {
                    canvas.set_draw_color(Color::RGBA(color.r, color.g, color.b, (color.a as f32 * cov) as u8));
                    let _ = canvas.draw_point(Point::new(x + j, yy));
                    let _ = canvas.draw_point(Point::new(x + w - 1 - j, yy));
                }
            }
        }
    }

    /// Steel plate: shadow, border of `b` pixels, background and rivets in the
    /// corners.
    pub fn plate(&self, canvas: &mut WindowCanvas, rc: Rect, b: i32, border: Color, fill: Color) {
        canvas.set_blend_mode(BlendMode::Blend);
        let sh = (b * 3).max(3);
        canvas.set_draw_color(Color::RGBA(0, 0, 0, 90));
        let _ = canvas.fill_rect(Rect::new(rc.x() + sh, rc.y() + sh, rc.width(), rc.height()));
        canvas.set_draw_color(border);
        let _ = canvas.fill_rect(rc);
        canvas.set_draw_color(fill);
        let _ = canvas.fill_rect(Rect::new(rc.x() + b, rc.y() + b, rc.width() - 2 * b as u32, rc.height() - 2 * b as u32));
        let r = (b * 2).max(2);
        let o = b + r + b.max(2);
        for (x, y) in [(rc.x() + o, rc.y() + o), (rc.right() - o, rc.y() + o), (rc.x() + o, rc.bottom() - o), (rc.right() - o, rc.bottom() - o)] {
            self.rivet(canvas, x, y, r);
        }
    }

    /// Rivet of radius `r` centred on (`x`, `y`).
    pub fn rivet(&self, canvas: &mut WindowCanvas, x: i32, y: i32, r: i32) {
        let d = (2 * r) as u32;
        self.round_rect(canvas, Rect::new(x - r + 1, y - r + 1, d, d), r, Color::RGBA(0, 0, 0, 140));
        self.round_rect(canvas, Rect::new(x - r, y - r, d, d), r, Color::RGB(132, 122, 86));
        let h = (r / 2).max(1);
        self.round_rect(canvas, Rect::new(x - r / 2, y - r / 2, h as u32, h as u32), h, Color::RGB(206, 196, 150));
    }

    /// Diagonal hazard stripes (alternating `a` and `b`, each `period` wide).
    pub fn hazard(&self, canvas: &mut WindowCanvas, rc: Rect, period: i32, a: Color, b: Color) {
        self.hazard_shift(canvas, rc, period, a, b, 0);
    }

    /// Like [`Ui::hazard`], with the stripes shifted `shift` pixels to the
    /// right (to make them move).
    pub fn hazard_shift(&self, canvas: &mut WindowCanvas, rc: Rect, period: i32, a: Color, b: Color, shift: i32) {
        canvas.set_blend_mode(BlendMode::Blend);
        canvas.set_draw_color(b);
        let _ = canvas.fill_rect(rc);
        canvas.set_draw_color(a);
        let p = period.max(2);
        for row in 0..rc.height() as i32 {
            let y = rc.y() + row;
            // The stripes go down to the left.
            let mut x = -((row - shift).rem_euclid(2 * p));
            while x < rc.width() as i32 {
                let x0 = x.max(0);
                let x1 = (x + p).min(rc.width() as i32);
                if x1 > x0 {
                    let _ = canvas.fill_rect(Rect::new(rc.x() + x0, y, (x1 - x0) as u32, 1));
                }
                x += 2 * p;
            }
        }
    }

    /// Frame of `b` pixels (without fill).
    pub fn outline(&self, canvas: &mut WindowCanvas, rc: Rect, b: i32, color: Color) {
        canvas.set_blend_mode(BlendMode::Blend);
        canvas.set_draw_color(color);
        let (w, h) = (rc.width() as i32, rc.height() as i32);
        let b = b.max(1).min(w / 2).min(h / 2);
        for r in [
            Rect::new(rc.x(), rc.y(), w as u32, b as u32),
            Rect::new(rc.x(), rc.bottom() - b, w as u32, b as u32),
            Rect::new(rc.x(), rc.y() + b, b as u32, (h - 2 * b).max(0) as u32),
            Rect::new(rc.right() - b, rc.y() + b, b as u32, (h - 2 * b).max(0) as u32),
        ] {
            let _ = canvas.fill_rect(r);
        }
    }

    /// Filled triangle pointing right, of height `h`. `x` is in fractions of a
    /// pixel (the edges are smoothed), to move it without jumps.
    pub fn arrow(&self, canvas: &mut WindowCanvas, x: f32, y: i32, h: i32, color: Color) {
        canvas.set_blend_mode(BlendMode::Blend);
        let (x0, part) = (x.floor() as i32, x - x.floor());
        for i in 0..h {
            let d = (h / 2 - (i - h / 2).abs()).max(0) + 1;
            canvas.set_draw_color(fade(color, 1.0 - part));
            let _ = canvas.draw_point(Point::new(x0, y + i));
            canvas.set_draw_color(color);
            if d > 1 {
                let _ = canvas.fill_rect(Rect::new(x0 + 1, y + i, (d - 1) as u32, 1));
            }
            canvas.set_draw_color(fade(color, part));
            let _ = canvas.draw_point(Point::new(x0 + d, y + i));
        }
    }

    /// Splits `text` into lines at most `max` pixels wide.
    pub fn wrap(&mut self, face: Face, size: u32, text: &str, max: i32) -> Vec<String> {
        let mut out = Vec::new();
        for para in text.split('\n') {
            let mut line = String::new();
            for word in para.split(' ') {
                let cand = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
                if !line.is_empty() && self.width_at(face, size, &cand) > max {
                    out.push(std::mem::replace(&mut line, word.to_string()));
                } else {
                    line = cand;
                }
            }
            out.push(line);
        }
        out
    }
}

/// Curve of the animations: fast at the start and slowing down at the end (`t`
/// in seconds, `dur` = duration).
pub fn ease(t: f32, dur: f32) -> f32 {
    let x = (t / dur).clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(3)
}

/// `c` with its opacity multiplied by `k` (0..1).
pub fn fade(c: Color, k: f32) -> Color {
    Color::RGBA(c.r, c.g, c.b, (c.a as f32 * k.clamp(0.0, 1.0)) as u8)
}

/// Filled circle (smoothed edge) with centre `(cx, cy)` and radius `r`.
pub fn disc(canvas: &mut WindowCanvas, cx: i32, cy: i32, r: i32, color: Color) {
    canvas.set_blend_mode(BlendMode::Blend);
    let rf = r as f32;
    for dy in -r..r {
        let y = dy as f32 + 0.5;
        let half = (rf * rf - y * y).max(0.0).sqrt();
        let solid = half.floor() as i32;
        canvas.set_draw_color(color);
        if solid > 0 {
            let _ = canvas.fill_rect(Rect::new(cx - solid, cy + dy, (2 * solid) as u32, 1));
        }
        let cov = half - solid as f32;
        if cov > 0.05 {
            canvas.set_draw_color(fade(color, cov));
            let _ = canvas.draw_point(Point::new(cx - solid - 1, cy + dy));
            let _ = canvas.draw_point(Point::new(cx + solid, cy + dy));
        }
    }
}

/// Ring of thickness `t` (with outer radius `r`).
pub fn ring(canvas: &mut WindowCanvas, cx: i32, cy: i32, r: i32, t: i32, color: Color) {
    canvas.set_blend_mode(BlendMode::Blend);
    let (ro, ri) = (r as f32, (r - t).max(0) as f32);
    for dy in -r..=r {
        for dx in -r..=r {
            let d = ((dx as f32 + 0.5).powi(2) + (dy as f32 + 0.5).powi(2)).sqrt();
            let cov = (ro - d).clamp(0.0, 1.0).min((d - ri).clamp(0.0, 1.0));
            if cov > 0.0 {
                canvas.set_draw_color(fade(color, cov));
                let _ = canvas.draw_point(Point::new(cx + dx, cy + dy));
            }
        }
    }
}


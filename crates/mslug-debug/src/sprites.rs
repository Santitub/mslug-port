//! Sprites in video memory: groups of attached strips.
//!
//! The background is single strips in a row: consecutive ones of equal height
//! are joined.

use neogeo_hw::System;

const TILES_PER_STRIP: usize = 0x40;
const SHRINK: usize = 0x8000;
const VERTICAL: usize = 0x8200;
const HORIZONTAL: usize = 0x8400;
const STRIPS: usize = 381;
/// Part of the attributes that chooses the drawing, and flips.
const CODE_HIGH: u16 = 0xF0;
const FLIP_X: u16 = 1;
const FLIP_Y: u16 = 2;

/// A sprite: the leading strip and those attached to its right.
#[derive(Clone, PartialEq)]
pub struct Sprite {
    pub first: usize,
    pub strips: usize,
    /// In the 320×224 picture.
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// Height in tiles, and palette and drawing of the first one.
    pub tiles: usize,
    pub palette: u8,
    pub code: u32,
    pub shrunk: bool,
}

fn tile(v: &[u16], strip: usize, row: usize) -> (u32, u16) {
    let at = strip * TILES_PER_STRIP + row * 2;
    (u32::from(v[at]) | u32::from(v[at + 1] & CODE_HIGH) << 12, v[at + 1])
}

/// Those touching the screen, in painting order.
pub fn list(s: &System) -> Vec<Sprite> {
    let v = &s.bus.lspc.vram[..];
    let mut out: Vec<Sprite> = Vec::new();
    // Is the previous one part of a sprite of the list?
    let mut open = false;
    // Was the previous one a single strip?
    let mut row = false;
    for n in 0..STRIPS {
        let (vertical, shrink) = (v[VERTICAL + n], v[SHRINK + n]);
        let width = i32::from(shrink >> 8 & 0xF) + 1;
        if vertical & 0x40 != 0 {
            if let (true, Some(p)) = (open, out.last_mut()) {
                p.strips += 1;
                p.w += width;
                p.shrunk |= width != 16;
            }
            continue;
        }
        let tiles = usize::from(vertical & 0x3F);
        open = tiles != 0;
        if !open {
            continue;
        }
        let x = i32::from(v[HORIZONTAL + n] >> 7);
        let y = (0x200 - i32::from(vertical >> 7) - 0x10) & 0x1FF;
        let (full, kept) = (tiles.min(32) as i32 * 16, i32::from(shrink & 0xFF) + 1);
        let (code, attrs) = tile(v, n, 0);
        let new = Sprite {
            first: n,
            strips: 1,
            x: if x >= 0x1E0 { x - 0x200 } else { x },
            y: if y >= 0x180 { y - 0x200 } else { y },
            w: width,
            h: if tiles <= 16 { full.min(kept) } else { full },
            tiles: tiles.min(32),
            palette: (attrs >> 8) as u8,
            code,
            shrunk: width != 16 || kept != 256,
        };
        let loose = v.get(VERTICAL + n + 1).is_none_or(|&next| n + 1 == STRIPS || next & 0x40 == 0);
        match out.last_mut() {
            Some(p) if loose && row && p.first + p.strips == n && p.x + p.w == new.x && (p.y, p.h, p.tiles) == (new.y, new.h, new.tiles) => {
                p.strips += 1;
                p.w += width;
                p.shrunk |= new.shrunk;
            }
            _ => out.push(new),
        }
        row = loose;
    }
    out.retain(|p| p.x < 320 && p.x + p.w > 0 && p.y < 224 && p.y + p.h > 0);
    out
}

/// The whole drawing, not shrunk: width, height and RGBA colours (0 = nothing).
pub fn picture(s: &System, p: &Sprite, colors: &[u32]) -> (usize, usize, Vec<u32>) {
    let v = &s.bus.lspc.vram[..];
    let gfx = &s.sprite_gfx_decoded;
    let (w, h) = (p.strips * 16, p.tiles * 16);
    let mut out = vec![0; w * h];
    for strip in 0..p.strips {
        for row in 0..p.tiles {
            let (code, attrs) = tile(v, p.first + strip, row);
            let base = (code as usize) << 8 & (gfx.len() - 1);
            for y in 0..16 {
                for x in 0..16 {
                    let sx = if attrs & FLIP_X != 0 { 15 - x } else { x };
                    let sy = if attrs & FLIP_Y != 0 { 15 - y } else { y };
                    let c = usize::from(gfx[base + sy * 16 + sx] & 0xF);
                    if c != 0 {
                        out[(row * 16 + y) * w + strip * 16 + x] = colors[usize::from(attrs >> 8) * 16 + c];
                    }
                }
            }
        }
    }
    (w, h, out)
}

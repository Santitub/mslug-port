//! Sprites: vertical strips of 16×16 tiles.
//!
//! A strip may be joined to the right of the previous one; then it takes the
//! height and the vertical shrink from it. Those with a higher number cover the
//! others, and only 96 fit on a line.

use std::ops::Range;

use neogeo_hw::graphics::Picture;
use neogeo_hw::video::{SCREEN_H, SCREEN_W};

use crate::palette::COLORS;
use crate::shrink;
use crate::tables::{self, attr};

/// The coordinates wrap around at 512 dots.
const WRAP: i32 = 0x200;
/// Line on which the picture starts.
const TOP: i32 = 0x10;
/// A whole tile reversed and the other half of the strip (16 more tiles).
const MIRROR: u16 = 0x1FF;

/// Group of joined strips: what they share.
struct Group {
    /// Line of the strip (tile × 16 + line) on each line of the picture.
    source: [Option<u16>; SCREEN_H],
}

impl Group {
    fn new(vertical: u16, shrink: u8) -> Self {
        let top = WRAP - i32::from(vertical >> 7);
        let tiles = i32::from(vertical & 0x3F);
        let lines = shrink::lines(shrink);
        let mut source = [None; SCREEN_H];
        if tiles != 0 {
            for (row, s) in source.iter_mut().enumerate() {
                let line = (row as i32 + TOP - top) & (WRAP - 1);
                if tiles >= 0x20 || line < tiles * 16 {
                    *s = Some(source_line(line, tiles, i32::from(shrink), &lines));
                }
            }
        }
        Group { source }
    }
}

/// Line of the drawing that goes on line `line` of the strip.
fn source_line(line: i32, tiles: i32, shrink: i32, lines: &[u8; 256]) -> u16 {
    // The second half of the strip shrinks from the bottom.
    let mut mirrored = line >= 0x100;
    let mut line = if mirrored { line ^ 0x1FF } else { line };
    if tiles > 0x20 {
        // Taller than the table: it repeats, forwards and backwards.
        let height = shrink + 1;
        line %= 2 * height;
        if line >= height {
            line = 2 * height - 1 - line;
            mirrored = !mirrored;
        }
    }
    let v = u16::from(lines[line as usize]);
    if mirrored { v ^ MIRROR } else { v }
}

/// Paints all the strips on lines `rows`.
pub fn paint(p: &Picture, colors: &[u32; COLORS], rows: Range<usize>, frame: &mut [u32]) {
    if p.sprites.is_empty() {
        return;
    }
    let mut used = [0u8; SCREEN_H];
    let mut group = Group { source: [None; SCREEN_H] };
    let mut x = 0;
    let mut width = 0;
    for n in 0..tables::STRIPS {
        let vertical = p.vram[tables::VERTICAL + n];
        let shrink = p.vram[tables::SHRINK + n];
        if vertical & 0x40 == 0 {
            group = Group::new(vertical, shrink as u8);
            x = i32::from(p.vram[tables::HORIZONTAL + n] >> 7);
        } else {
            x = (x + width) & (WRAP - 1);
        }
        let column = usize::from(shrink >> 8 & 0xF);
        width = column as i32 + 1;
        let left = if x >= WRAP - 0x20 { x - WRAP } else { x };
        strip(p, colors, &group, n, left, column, rows.clone(), &mut used, frame);
    }
}

/// Paints a strip with its left edge at `left`.
#[allow(clippy::too_many_arguments)]
fn strip(
    p: &Picture,
    colors: &[u32; COLORS],
    group: &Group,
    n: usize,
    left: i32,
    shrink: usize,
    rows: Range<usize>,
    used: &mut [u8; SCREEN_H],
    frame: &mut [u32],
) {
    // Outside the picture it also counts towards the 96 of each line.
    let visible = left > -16 && left < SCREEN_W as i32;
    let mut columns = [(0usize, 0usize); 16];
    let mut count = 0;
    if visible {
        for (i, c) in shrink::columns(shrink).enumerate() {
            let at = left + i as i32;
            if (0..SCREEN_W as i32).contains(&at) {
                columns[count] = (at as usize, c);
                count += 1;
            }
        }
    }
    let columns = &columns[..count];
    let tiles = &p.vram[tables::TILES + n * tables::TILES_PER_STRIP..][..tables::TILES_PER_STRIP];
    for row in rows {
        let Some(source) = group.source[row] else { continue };
        if used[row] == tables::STRIPS_PER_LINE {
            continue;
        }
        used[row] += 1;
        if columns.is_empty() {
            continue;
        }
        let tile = usize::from(source >> 4) * 2;
        let (number, attrs) = (tiles[tile], tiles[tile + 1]);
        let mut code = u32::from(number) | u32::from(attrs & 0xF0) << 12;
        if let Some(step) = p.animation {
            if attrs & attr::CYCLE_8 != 0 {
                code = code & !7 | step & 7;
            } else if attrs & attr::CYCLE_4 != 0 {
                code = code & !3 | step & 3;
            }
        }
        let mut line = usize::from(source & 0xF);
        if attrs & attr::FLIP_Y != 0 {
            line ^= 0xF;
        }
        let flip = if attrs & attr::FLIP_X != 0 { 0xF } else { 0 };
        // The size of the graphics is a power of two.
        let at = ((code as usize) << 8 | line << 4) & (p.sprites.len() - 1);
        let pixels: &[u8; 16] = p.sprites[at..at + 16].try_into().unwrap();
        if u128::from_ne_bytes(*pixels) == 0 {
            continue;
        }
        let first = usize::from(attrs >> 8) * 16;
        let palette: &[u32; 16] = colors[first..first + 16].try_into().unwrap();
        let out: &mut [u32; SCREEN_W] =
            (&mut frame[row * SCREEN_W..(row + 1) * SCREEN_W]).try_into().unwrap();
        for &(x, c) in columns {
            let color = pixels[c ^ flip];
            if color != 0 {
                out[x] = palette[usize::from(color & 0xF)];
            }
        }
    }
}

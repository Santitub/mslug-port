//! Texts and counters: fixed grid of 8×8 tiles on top of everything.

use std::ops::Range;

use neogeo_hw::graphics::Picture;
use neogeo_hw::video::SCREEN_W;

use crate::palette::COLORS;
use crate::tables;

/// Bytes of a tile: two dots per byte.
const TILE: usize = 32;
/// Where each pair of columns starts in the tile.
const PAIRS: [usize; 4] = [16, 24, 0, 8];

/// Paints lines `rows` of the grid.
pub fn paint(p: &Picture, colors: &[u32; COLORS], rows: Range<usize>, frame: &mut [u32]) {
    for (column, cells) in p.vram[tables::TEXT..].chunks_exact(tables::TEXT_COLUMN).take(SCREEN_W / 8).enumerate() {
        for row in rows.clone() {
            let cell = cells[row / 8 + tables::TEXT_FIRST_ROW];
            let at = usize::from(cell & 0xFFF) * TILE;
            // A cell of zero is empty, not tile 0.
            let (false, Some(tile)) = (cell == 0, p.text.get(at..at + TILE)) else { continue };
            let first = usize::from(cell >> 12) * 16;
            let out = &mut frame[row * SCREEN_W + column * 8..][..8];
            for (pair, out) in PAIRS.iter().zip(out.chunks_exact_mut(2)) {
                let byte = usize::from(tile[pair + row % 8]);
                for (color, out) in [byte & 0xF, byte >> 4].into_iter().zip(out) {
                    if color != 0 {
                        *out = colors[first + color];
                    }
                }
            }
        }
    }
}

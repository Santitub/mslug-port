//! Drawing of Metal Slug.
//!
//! On each frame the game leaves three things: a list of sprite strips (with
//! their tiles, position and shrink), a text grid and the palette. Here they
//! are turned into a picture **by objects**: first the list of strips is read
//! ([`sprites`]), each one is painted whole, from back to front, and the texts
//! go on top ([`text`]). The original video chip did it line by line.
//!
//! - [`tables`]: where each thing is in video memory.
//! - [`palette`]: the game's colours to RGBA.
//! - [`shrink`]: which lines and columns are left on shrinking a sprite.
//! - [`check`]: comparison with the emulated chip.

pub mod check;
mod palette;
mod shrink;
mod sprites;
mod tables;
mod text;

use std::ops::Range;
use std::sync::Arc;

use neogeo_hw::graphics::{ChipPainter, Painter, Picture};
use neogeo_hw::video::SCREEN_W;

/// Paints the picture with the code of this crate.
pub struct Native;

impl Painter for Native {
    fn paint(&self, p: &Picture, rows: Range<usize>, frame: &mut [u32]) {
        let colors = palette::decode(p.palette, p.shadow);
        frame[rows.start * SCREEN_W..rows.end * SCREEN_W].fill(colors[tables::BACKDROP]);
        sprites::paint(p, &colors, rows.clone(), frame);
        text::paint(p, &colors, rows, frame);
    }
}

/// RGBA colours of a palette bank (256 of 16).
pub fn colors(bank: &[u8]) -> Box<[u32; palette::COLORS]> {
    palette::decode(bank, false)
}

/// Drawing used by the game. `MSLUG_VIDEO=chip` keeps the emulated chip and
/// `MSLUG_CHECK_VIDEO=1` compares the two on each picture.
pub fn painter() -> Arc<dyn Painter> {
    if std::env::var_os("MSLUG_CHECK_VIDEO").is_some() {
        Arc::new(check::Checked)
    } else if std::env::var("MSLUG_VIDEO").is_ok_and(|v| v == "chip") {
        Arc::new(ChipPainter)
    } else {
        Arc::new(Native)
    }
}

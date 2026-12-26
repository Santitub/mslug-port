//! Neo Geo graphics subsystem.
//!
//! - `lspc`: Line Sprite Processor — 68 KiB VRAM, VBlank/position IRQs,
//!   auto-animation, registers mapped at `$3C0000-$3C000F`.
//! - `palette_lut`: palette table of MAME (5-bit with shadow/dark).
//! - `video`: scanline-accurate renderer (fix layer + sprites + zoom + shadow +
//!   backdrop) + minimal PNG encoder.
//!
//! From
//! `neogeo-rs v31 / crates/neogeo-core/src/{lspc.rs,palette_lut.rs,video.rs}`.

pub mod lspc;
pub mod palette_lut;
pub mod video;

use std::ops::Range;

/// What has to be painted: the game's tables and the ROM's graphics.
pub struct Picture<'a> {
    /// Video memory: sprite strips and text grid.
    pub vram: &'a [u16],
    /// Palette bank on view, as the game writes it.
    pub palette: &'a [u8],
    /// Darkened screen.
    pub shadow: bool,
    /// Sprite tiles, one byte per dot (size a power of two).
    pub sprites: &'a [u8],
    /// Text tiles of the ROM in use (cartridge or BIOS).
    pub text: &'a [u8],
    /// Step of the self-animated tiles (`None`: stopped).
    pub animation: Option<u32>,
    /// Only for [`ChipPainter`].
    pub chip: Chip<'a>,
}

/// What the emulated chip needs besides.
pub struct Chip<'a> {
    pub lspc: &'a lspc::Lspc,
    /// Vertical shrink table (`000-lo.lo`).
    pub lo_rom: &'a [u8],
    pub fix_bank: video::FixBankType,
}

/// Whoever paints the picture from the tables.
pub trait Painter: Send + Sync {
    /// Paints lines `rows` in `frame` (320×224, `0xRRGGBBAA`).
    fn paint(&self, picture: &Picture, rows: Range<usize>, frame: &mut [u32]);
}

/// Emulated video chip, line by line.
pub struct ChipPainter;

impl Painter for ChipPainter {
    fn paint(&self, p: &Picture, rows: Range<usize>, frame: &mut [u32]) {
        for row in rows {
            video::render_scanline(
                p.chip.lspc, p.palette, p.text, &[], p.sprites, p.chip.lo_rom,
                frame, row, 0, p.shadow, None, p.chip.fix_bank,
            );
        }
    }
}

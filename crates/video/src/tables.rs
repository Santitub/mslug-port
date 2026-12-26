//! Tables the game leaves in video memory (in words).

/// Tiles of each strip: 32 pairs (number, attributes) per strip.
pub const TILES: usize = 0x0000;
pub const TILES_PER_STRIP: usize = 0x40;
/// Text grid: 40 columns of 32 cells.
pub const TEXT: usize = 0x7000;
pub const TEXT_COLUMN: usize = 32;
/// The first visible row of the grid.
pub const TEXT_FIRST_ROW: usize = 2;
/// Shrink of each strip: width (bits 8-11) and height (0-7).
pub const SHRINK: usize = 0x8000;
/// Vertical (bits 7-15), joined to the previous one (6) and height in tiles
/// (0-5).
pub const VERTICAL: usize = 0x8200;
/// Horizontal (bits 7-15).
pub const HORIZONTAL: usize = 0x8400;

/// Number of sprite strips.
pub const STRIPS: usize = 381;
/// Strips that fit on a line; the following ones are not seen.
pub const STRIPS_PER_LINE: u8 = 96;

/// Background colour.
pub const BACKDROP: usize = 0xFFF;

/// Attributes of a tile.
pub mod attr {
    pub const FLIP_X: u16 = 0x01;
    pub const FLIP_Y: u16 = 0x02;
    /// It cycles through 4 or 8 consecutive tiles by itself.
    pub const CYCLE_4: u16 = 0x04;
    pub const CYCLE_8: u16 = 0x08;
}

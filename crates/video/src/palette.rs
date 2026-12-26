//! The game's colours to RGBA.
//!
//! Each colour is 5 bits per component and one darkening bit, common to all
//! three.

use neogeo_hw::graphics::palette_lut::MAME_PALETTE_LOOKUP as LEVELS;

/// Colours of a palette bank.
pub const COLORS: usize = 0x1000;

/// Converts a whole bank to RGBA (`0xRRGGBBAA`). `shadow` darkens the screen.
pub fn decode(bank: &[u8], shadow: bool) -> Box<[u32; COLORS]> {
    let mut out = Box::new([0; COLORS]);
    for (o, w) in out.iter_mut().zip(bank.chunks_exact(2)) {
        *o = rgba(u16::from_be_bytes([w[0], w[1]]), shadow);
    }
    out
}

fn rgba(word: u16, shadow: bool) -> u32 {
    let column = usize::from(word >> 15) + 2 * usize::from(shadow);
    // Four high bits together and the low one apart, in bits 14 to 12.
    let level = |high: u32, low: u32| {
        let v = (word >> high & 0xF) << 1 | word >> low & 1;
        u32::from(LEVELS[usize::from(v)][column])
    };
    level(8, 14) << 24 | level(4, 13) << 16 | level(0, 12) << 8 | 0xFF
}

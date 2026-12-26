//! Comparison with the emulated video chip, dot by dot.

use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

use neogeo_hw::graphics::{ChipPainter, Painter, Picture};
use neogeo_hw::video::SCREEN_W;

use crate::Native;

static LINES: AtomicU64 = AtomicU64::new(0);
static FAILURES: AtomicU64 = AtomicU64::new(0);

/// Differences reported per screen.
const SHOWN: u64 = 10;

/// Lines compared and different lines in this process.
pub fn totals() -> (u64, u64) {
    (LINES.load(Ordering::Relaxed), FAILURES.load(Ordering::Relaxed))
}

/// Paints with the emulated chip and checks that the port's drawing gives the
/// same.
pub struct Checked;

impl Painter for Checked {
    fn paint(&self, p: &Picture, rows: Range<usize>, frame: &mut [u32]) {
        let mut native = vec![0; frame.len()];
        Native.paint(p, rows.clone(), &mut native);
        ChipPainter.paint(p, rows.clone(), frame);
        for row in rows {
            LINES.fetch_add(1, Ordering::Relaxed);
            let line = row * SCREEN_W..(row + 1) * SCREEN_W;
            let mut pairs = native[line.clone()].iter().zip(&frame[line]).enumerate();
            if let Some((x, (got, want))) = pairs.find(|(_, (a, b))| a != b) {
                if FAILURES.fetch_add(1, Ordering::Relaxed) < SHOWN {
                    eprintln!("video: DIFFERENCE at ({x}, {row}): port {got:08X}, chip {want:08X}");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use neogeo_hw::graphics::lspc::Lspc;
    use neogeo_hw::graphics::Chip;
    use neogeo_hw::video::SCREEN_H;

    use super::*;
    use crate::{shrink, tables};

    /// Random tables: loose and joined strips, shrunk, taller than the table,
    /// too many on a line, with animation and flips.
    #[test]
    fn same_as_chip() {
        let mut x = 0x9E37_79B9_7F4A_7C15u64;
        let mut random = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u32
        };
        let lo_rom: Vec<u8> = (0..=255).flat_map(shrink::lines).collect();
        // With empty tiles and transparent dots.
        let sprites: Vec<u8> = (0..0x400 * 256)
            .map(|i| if i / 256 % 5 == 0 || random() % 3 == 0 { 0 } else { random() as u8 & 0xF })
            .collect();
        let text: Vec<u8> = (0..0x1_0000).map(|_| (random() & random()) as u8).collect();
        for round in 0..300 {
            let mut lspc = Lspc::new();
            for w in &mut lspc.vram[..0x7000] {
                *w = random() as u16;
            }
            for w in &mut lspc.vram[tables::TEXT..0x7500] {
                *w = if random() % 4 == 0 { random() as u16 } else { 0 };
            }
            for n in 0..tables::STRIPS {
                // Sometimes, short strips; other times, of any height.
                let tiles = if round % 3 == 0 { random() % 0x40 } else { random() % 6 };
                let joined = if random() % 3 != 0 { 0x40 } else { 0 };
                let shrink = if random() % 3 == 0 { random() as u16 } else { 0x0FFF };
                lspc.vram[tables::VERTICAL + n] = (random() << 7 | joined | tiles) as u16;
                lspc.vram[tables::SHRINK + n] = shrink;
                lspc.vram[tables::HORIZONTAL + n] = random() as u16;
            }
            let palette: Vec<u8> = (0..0x2000).map(|_| random() as u8).collect();
            lspc.auto_animation_disabled = round % 4 == 0;
            lspc.auto_animation_counter = random();
            let picture = Picture {
                vram: &lspc.vram[..],
                palette: &palette,
                shadow: round % 2 == 0,
                sprites: &sprites,
                text: &text,
                animation: (!lspc.auto_animation_disabled).then_some(lspc.auto_animation_counter),
                chip: Chip { lspc: &lspc, lo_rom: &lo_rom, fix_bank: Default::default() },
            };
            let mut native = vec![0; SCREEN_W * SCREEN_H];
            let mut chip = native.clone();
            // In two parts, as with an interrupt halfway through the picture.
            let cut = random() as usize % SCREEN_H;
            Native.paint(&picture, 0..cut, &mut native);
            Native.paint(&picture, cut..SCREEN_H, &mut native);
            ChipPainter.paint(&picture, 0..SCREEN_H, &mut chip);
            assert!(native == chip, "picture {round} differs");
        }
    }
}

//! Common operations: product by tables, percentages, pitches, banks and
//! writing to the YM2610. Original: `YM_Write_RST8_0008`,
//! `Util_TableLookup_1F54`, `Bank_ResolvePtr24_1FA6` (`mrom/asm/core/`).

use crate::flow::Sound;
use crate::layout::{ram, table};

/// Approximate product of two volumes (0-255), adding logarithms.
///
/// In the original it is copied in each place; `end` is where the copy ends.
pub fn scale(s: &mut Sound, a: u8, b: u8, end: u16) -> u8 {
    if s.branch(end - 23, a == 0) {
        return 0;
    }
    if s.branch(end - 20, b == 0xFF) {
        return a;
    }
    if s.branch(end - 15, b == 0) {
        return 0;
    }
    let (sum, carry) = log(s, a).overflowing_add(log(s, b));
    if s.branch(end - 4, !carry) {
        return 0;
    }
    s.to(end);
    exp(s, sum)
}

pub fn log(s: &Sound, v: u8) -> u8 {
    s.b(table::LOG + v as u16)
}

pub fn exp(s: &Sound, v: u8) -> u8 {
    s.b(table::EXP + v as u16)
}

/// Turns a 7-bit percentage into an 8-bit volume (`$7F` → `$FF`).
pub fn percent(v: u8) -> u8 {
    let (w, carry) = v.wrapping_mul(2).overflowing_add(0x80);
    w.wrapping_add(0x80).wrapping_add(carry as u8)
}

/// Approximate product of `factor` and a word (high part). Original:
/// `Util_TableLookup_1F54`.
pub fn scale_word(s: &mut Sound, factor: u8, v: u16) -> u16 {
    if s.ret_if(0x1F59, factor == 0) {
        return 0;
    }
    let [lo, hi] = v.to_le_bytes();
    let (sum, carry) = log(s, factor).overflowing_add(log(s, lo));
    let low = if s.branch(0x1F62, !carry) { 0 } else { exp(s, sum) as u16 };
    let (sum, carry) = log(s, factor).overflowing_add(log(s, hi));
    let high = if s.branch(0x1F70, carry) {
        s.ret(0x1F7C);
        u16::from_be_bytes([exp(s, sum), s.b(table::EXP_LO + sum as u16)])
    } else {
        s.ret(0x1F76);
        exp(s, sum) as u16
    };
    high.wrapping_add(low)
}

/// Pitch of a note.
pub fn semitone(s: &Sound, note: u8) -> u16 {
    u16::from_le_bytes([
        s.b(table::SEMITONE + note as u16),
        s.b(table::SEMITONE + (note | 0x80) as u16),
    ])
}

/// Writes `value` to register `reg` of the YM2610 (`port` 4 or 6). Called at
/// `at` (`rst 8`).
pub fn ym(s: &mut Sound, at: u16, port: u8, reg: u8, value: u8) {
    s.call(at);
    ym_write(s, port, reg, value);
}

/// Waits for the YM2610 to be free and writes. Original: `YM_Write_RST8_0008`.
pub fn ym_write(s: &mut Sound, port: u8, reg: u8, value: u8) {
    loop {
        s.to(0x000A);
        let busy = s.ym_busy();
        if !s.branch(0x000B, busy) {
            break;
        }
    }
    // It is noted in case the interrupt comes in between the two writes.
    s.to(0x0014);
    s.set_w(ram::YM_LATCH, u16::from_le_bytes([port, reg]));
    s.to(0x0016);
    s.out(port, reg);
    s.to(0x001C);
    s.out(port + 1, value);
    s.ret(0x001D);
}

/// Puts a bank in the four windows of the ROM. `at` is where the copy of this
/// piece starts in the original.
pub fn map_bank(s: &mut Sound, bank: u8, at: u16) {
    s.set(ram::BANK, bank);
    let mut b = bank;
    for i in 0..4 {
        s.to(at + 8 + 6 * i);
        s.select_bank(3 - i as u8, b);
        b = b.wrapping_add(1).wrapping_mul(2);
    }
}

/// Reads a 24-bit address from the ROM, puts its bank in place and returns
/// where it is seen and the bank. Original: `Bank_ResolvePtr24_1FA6`.
pub fn resolve(s: &mut Sound, at: u16) -> (u16, u8) {
    let addr = s.w(at);
    let bank = s.b(at.wrapping_add(2)) << 2 | (addr >> 14) as u8;
    let same = s.b(ram::BANK) == bank;
    if !s.branch(0x1FB7, same) {
        map_bank(s, bank, 0x1FBA);
    }
    s.ret(0x1FDD);
    (0x8000 + (addr & 0x3FFF), bank)
}

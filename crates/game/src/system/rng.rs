//! Random numbers: a table of values generated from a seed with a congruential
//! generator. Original: `Rng_Seed_05e998`.

use crate::layout::rng as R;
use crate::mem::{Machine, Memory};

/// Fills the table from `seed` and goes back to the start.
pub fn seed(m: &mut impl Memory, seed: u16) {
    m.spend(24 + R::LEN * 86 + crate::cycles::dbra(R::LEN) + 32);
    let mut v = seed;
    for i in 0..R::LEN {
        m.write_u16(R::TABLE + i * 2, v);
        v = v.wrapping_mul(R::MUL).wrapping_add(R::ADD);
    }
    m.write_u16(R::INDEX, 0);
}

/// Advances the index (two at a time, within 64 bytes) and mixes.
fn step(m: &mut impl Memory, rotate: bool) -> (u32, u16) {
    let i = (m.read_u16(R::INDEX).wrapping_add(2)) & R::INDEX_MASK;
    m.write_u16(R::INDEX, i);
    let mut v = m.read_u16(R::TABLE + u32::from(i));
    if rotate {
        v = v.rotate_left(1);
    }
    let j = i.wrapping_sub(R::LAG) & R::INDEX_MASK;
    let a = R::TABLE + u32::from(j);
    let w = m.read_u16(a) ^ v;
    m.write_u16(a, w);
    (u32::from(j), w)
}

/// Next random number (16 bits). Original: `$05E9B6`. Also returns the mixed
/// position (the original leaves it in a4/d7).
pub fn next(m: &mut impl Memory) -> (u16, u16) {
    m.spend(20 + 16 + 8 + 4 + 4 + 16 + 14 + 8 + 4 + 8 + 8 + 8 + crate::cycles::RTS);
    let (j, w) = step(m, false);
    (w, j as u16)
}

/// Like [`next`], leaving the registers like the original (`d0` = value, `d6` =
/// `$3E`, `d7` and `a4` = mixed position): some later routines read what is
/// left in `d7`. Original: `$05E9B6`.
pub fn next_regs(m: &mut impl Machine) -> u16 {
    let (v, j) = next(m);
    let mut r = m.regs();
    r.d[0] = (r.d[0] & 0xFFFF_0000) | u32::from(v);
    r.d[6] = (r.d[6] & 0xFFFF_0000) | u32::from(R::INDEX_MASK);
    r.d[7] = (r.d[7] & 0xFFFF_0000) | u32::from(j);
    r.a[4] = R::TABLE + u32::from(j);
    m.set_regs(r);
    v
}

/// Random number in `0..n`. Original: `$05E9E4`.
pub fn below(m: &mut impl Memory, n: u16) -> (u16, u16) {
    m.spend(4 + 20 + 16 + 8 + 4 + 4 + 16 + 14 + 8 + 8 + 4 + 14 + 14 + 70 + 4 + crate::cycles::RTS);
    let (j, w) = step(m, true);
    (((u32::from(w) * u32::from(n)) >> 16) as u16, j as u16)
}

/// Random number with a bit mask (`mask` = 2^k − 1 gives `0..=mask`). Original:
/// `$05EA1C`.
pub fn masked(m: &mut impl Memory, mask: u16) -> (u16, u16) {
    m.spend(138 + crate::cycles::RTS);
    let (j, w) = step(m, true);
    (w & mask, j as u16)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestMachine;

    #[test]
    fn table_follows_lcg() {
        let mut m = TestMachine::default();
        seed(&mut m, 1);
        assert_eq!(m.read_u16(R::TABLE), 1);
        assert_eq!(m.read_u16(R::TABLE + 2), 0xB7C7u16.wrapping_add(0x81F5));
    }
}

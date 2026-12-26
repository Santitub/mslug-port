//! Sine and cosine with the ROM tables. Original: `$013C0E`.

use crate::cycles::RTS;
use crate::layout::trig as L;
use crate::mem::Memory;

/// Vector of length `r` at angle `angle` (1/256 of a turn): (`r`·cos, `r`·sin)
/// in 1/256, like the original's `d1` and `d2`.
pub fn polar(m: &mut impl Memory, angle: u16, r: i16) -> (i32, i32) {
    // Two `muls` (70), two `asr.l #8` (24) and both tables.
    m.spend(4 + 4 + 12 + 74 + 24 + 12 + 74 + 24 + 24 + RTS);
    let i = u32::from(angle.wrapping_mul(2));
    let c = m.read_u16(L::COS.wrapping_add(i as i16 as u32)) as i16;
    let s = m.read_u16(L::SIN.wrapping_add(i as i16 as u32)) as i16;
    ((i32::from(r) * i32::from(c)) >> 8, (i32::from(r) * i32::from(s)) >> 8)
}

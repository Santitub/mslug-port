//! Mission lists renewed every frame before the entities fill them: platforms
//! (two copies that alternate by frame parity), rings of three positions, a
//! trail and one byte per parity. The scroll script's frame calls them at its
//! start.
//!
//! Also the fixed ledge, which registers itself every frame in the platform
//! list (soldiers use it to jump off).
//!
//! Original: `Platform_ClearListByScroll_077092` (and `$0770B0`, `$076FEA`),
//! `MovingPlatform_Tmpl143_077224`, `MovingPlatform_Init_077228`,
//! `MovingPlatform_Run_07726a`, `Rings_CompactAll_08f172` (with
//! `Ring_Compact_08f148`), `Trail_RingAdvance_0997cc`,
//! `PlayerSlot_ClearP3Cur_08f8e2`.

use crate::cycles::{branch, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BSR, RTS};
use crate::layout::lists as L;
use crate::mem::{Flow, Machine, Memory};
use crate::layout::task as T;

fn odd_frame(m: &mut impl Memory) -> bool {
    m.read_u8(L::FRAME) & 1 != 0
}

/// Empties this frame's platform list. Original:
/// `Platform_ClearListByScroll_077092`.
pub fn clear_platforms(m: &mut impl Memory) {
    let odd = odd_frame(m);
    m.spend(20 + 20 + if odd { BN + 20 } else { BT } + 12 + RTS);
    let list = L::PLATFORMS[usize::from(odd)];
    m.write_u16(list + L::PLATFORM_COUNT, 0);
}

/// Each ring moves current to previous and new to current. Original:
/// `Rings_CompactAll_08f172`.
pub fn advance_rings(m: &mut impl Memory) {
    m.spend(3 * (20 + BSR) + RTS);
    for r in L::RINGS {
        advance_ring(m, r);
    }
}

/// Original: `Ring_Compact_08f148`.
pub fn advance_ring(m: &mut impl Memory, r: u32) {
    m.spend(16 + 20 + 12 + RTS);
    let current = m.read_u16(r + 4);
    m.write_u16(r, current);
    let new = m.read_u16(r + 2);
    m.write_u16(r + 4, new);
    m.write_u16(r + 6, 0);
}

/// The trail advances one position. Original: `Trail_RingAdvance_0997cc`.
pub fn advance_trail(m: &mut impl Memory) {
    m.spend(2 * 28 + RTS);
    for i in 0..2 {
        let v = m.read_u16(L::TRAIL[i + 1]);
        m.write_u16(L::TRAIL[i], v);
    }
}

/// Clears the byte of the other parity. Original:
/// `PlayerSlot_ClearP3Cur_08f8e2`.
pub fn clear_parity_byte(m: &mut impl Memory) {
    m.spend(16 + 4 + 8 + 8 + 20 + 14 + RTS);
    let i = u32::from(!odd_frame(m));
    m.write_u8(L::PARITY_TASK + L::PARITY_BYTE + i, 0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestRam;

    #[test]
    fn rings_and_trail_shift() {
        let mut m = TestRam::default();
        let r = L::RINGS[0];
        for (i, v) in [1u16, 2, 3, 4].iter().enumerate() {
            m.write_u16(r + 2 * i as u32, *v);
        }
        advance_rings(&mut m);
        assert_eq!([m.read_u16(r), m.read_u16(r + 2), m.read_u16(r + 4), m.read_u16(r + 6)], [3, 2, 2, 0]);
        for (i, a) in L::TRAIL.iter().enumerate() {
            m.write_u16(*a, i as u16 + 10);
        }
        advance_trail(&mut m);
        assert_eq!(L::TRAIL.map(|a| m.read_u16(a)), [11, 12, 12]);
    }

    #[test]
    fn parity_picks_the_list() {
        let mut m = TestRam::default();
        m.write_u8(L::FRAME, 1);
        m.write_u16(L::PLATFORMS[1] + L::PLATFORM_COUNT, 5);
        m.write_u16(L::PLATFORMS[0] + L::PLATFORM_COUNT, 5);
        clear_platforms(&mut m);
        assert_eq!(m.read_u16(L::PLATFORMS[1] + L::PLATFORM_COUNT), 0);
        assert_eq!(m.read_u16(L::PLATFORMS[0] + L::PLATFORM_COUNT), 5);
        m.write_u8(L::PARITY_TASK + L::PARITY_BYTE, 9);
        clear_parity_byte(&mut m);
        assert_eq!(m.read_u8(L::PARITY_TASK + L::PARITY_BYTE), 0);
    }
}

/// Adds `t`'s record (`LEDGE`, 6 bytes) to this frame's platform list if it
/// fits. Original: `$0770B0` (with `$076FEA`).
pub fn push_ledge(m: &mut impl Memory, t: u32) {
    let odd = odd_frame(m);
    m.spend(40 + if odd { BN + 20 } else { BT } + 10 + 20 + RTS);
    let list = L::PLATFORMS[usize::from(odd)];
    let n = m.read_u16(list + L::PLATFORM_COUNT);
    if branch(m, n >= L::PLATFORM_CAP) {
        return;
    }
    m.spend(86);
    for k in 0..3 {
        let v = m.read_u16(t + L::LEDGE + 2 * k);
        m.write_u16(list + u32::from(n) + 2 * k, v);
    }
    m.write_u16(list + L::PLATFORM_COUNT, n + L::LEDGE_LEN);
}

/// Setup of the ledge without an owner. Original:
/// `MovingPlatform_Tmpl143_077224`.
pub fn ledge_template(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    m.write_u8(t + L::LEDGE_OWNER_FLAG, 0);
    ledge_start(m)
}

/// Ledge setup: its world position, width and number; registers itself from the
/// next frame. Original: `MovingPlatform_Init_077228`.
pub fn ledge_start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(212);
    let x = m.read_u16(t + 0x22).wrapping_add(m.read_u16(L::CAMERA[0]));
    m.write_u16(t + L::LEDGE, x);
    let y = L::WORLD_Y0.wrapping_sub(m.read_u16(t + 0x24)).wrapping_add(m.read_u16(L::CAMERA[1]));
    m.write_u16(t + L::LEDGE + 2, y);
    let w = m.read_u8(t + L::LEDGE_WIDTH);
    m.write_u8(t + L::LEDGE + 4, w);
    let n = m.read_u8(L::LEDGE_COUNTER).wrapping_add(1);
    m.write_u8(L::LEDGE_COUNTER, n);
    m.write_u8(t + L::LEDGE + 5, n);
    // Unlike nearly every setup, it does not run the loop this frame.
    m.write_u32(t + T::HANDLER, L::LEDGE_RUN);
    Flow::Return
}

/// Every frame: withdraws when out of view or if its owner marks it; otherwise
/// registers itself in the list. Original: `MovingPlatform_Run_07726a`.
pub fn ledge_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let rel = m.read_u16(t + L::LEDGE).wrapping_sub(m.read_u16(L::CAMERA[0])).wrapping_add(L::VIEW_LEFT);
    m.spend(44);
    if !branch(m, rel < L::VIEW_SPAN) {
        m.spend(8);
        return super::tasks::finish(m);
    }
    let flag = m.read_u8(t + L::LEDGE_OWNER_FLAG);
    m.spend(16);
    if !branch(m, flag == 0) {
        m.spend(30);
        let o = m.read_u32(t + T::OWNER);
        let gone = m.read_u8(o + u32::from(flag)) != 0;
        if !branch(m, !gone) {
            m.spend(8);
            return super::tasks::finish(m);
        }
    }
    m.spend(34);
    push_ledge(m, t);
    Flow::Return
}

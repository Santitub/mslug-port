//! Moving platforms: entities that can be stood on (crates, wagons...) record
//! their position every frame in a ring of 16 samples; whoever stands on them
//! finds it by identifier to move along.
//!
//! Each entity's `ID` byte holds two identifiers: the high nibble is its own as
//! a platform and the low one that of the platform it stands on (`NONE` =
//! none).
//! Original: `Entity_TrailRecord_099812`, `Trail_FindNearest_09993c`,
//! `Clipping_Test_0999DE`, `Handler_ApplyCameraSelf_0440E4`, `$02783A`.

use super::anim;
use crate::cycles::{branch, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, JSR, RTS};
use crate::layout::{platforms as L, task as T};
use crate::mem::{Machine, Memory};

/// Samples from oldest to newest.
fn samples(m: &mut impl Memory) -> impl Iterator<Item = u32> {
    let wrap = m.read_u16(L::WRAP);
    let mut i = m.read_u16(L::TAIL);
    std::iter::from_fn(move || {
        if i == wrap {
            return None;
        }
        let at = L::RING + u32::from(i);
        i += L::SAMPLE_LEN;
        if i >= L::RING_LEN {
            i = 0;
        }
        Some(at)
    })
}

fn next_head(m: &mut impl Memory) -> u32 {
    let h = m.read_u16(L::HEAD);
    // `$099896`: with the write of the sample.
    m.spend(116 + 32);
    let fits = branch(m, h + L::SAMPLE_LEN < L::RING_LEN);
    m.spend(if fits { 0 } else { 4 });
    m.write_u16(L::HEAD, if fits { h + L::SAMPLE_LEN } else { 0 });
    L::RING + u32::from(h)
}

/// How much platform `id` has moved since its sample (0 if there is none).
/// Original: `Entity_TrailRecord_099812+$48`.
fn moved_since(m: &mut impl Memory, id: u8, x: u16, y: u16) -> (u16, u16) {
    m.spend(16);
    let wrap = m.read_u16(L::WRAP);
    let mut i = m.read_u16(L::TAIL);
    loop {
        m.spend(16);
        if !branch(m, i != wrap) {
            m.spend(18);
            return (0, 0);
        }
        let s = L::RING + u32::from(i);
        let same = m.read_u8(s) == id;
        m.spend(14);
        if branch(m, same) {
            m.spend(36);
            return (x.wrapping_sub(m.read_u16(s + L::S_X)), y.wrapping_sub(m.read_u16(s + L::S_Y)));
        }
        i += L::SAMPLE_LEN;
        m.spend(16 + BRA);
        if !branch(m, i < L::RING_LEN) {
            m.spend(4);
            i = 0;
        }
    }
}

/// Records the position (`x`, `y`) and width `w` of platform `t` (giving it an
/// identifier if it has none) with how much it has moved since its previous
/// sample. Original: `Entity_TrailRecord_099812`.
pub fn record(m: &mut impl Memory, t: u32, x: u16, y: u16, w: u16) {
    let mut id = m.read_u8(t + L::ID) >> 4;
    let (mut dx, mut dy) = (0u16, 0u16);
    m.spend(54);
    if !branch(m, id != L::NONE) {
        m.spend(28 + 88);
        id = m.read_u8(L::NEXT_ID) + 1;
        if !branch(m, id < L::IDS) {
            m.spend(4);
            id = 0;
        }
        m.write_u8(L::NEXT_ID, id);
        let low = m.read_u8(t + L::ID) & 0x0F;
        m.write_u8(t + L::ID, (id << 4) | low);
    } else {
        (dx, dy) = moved_since(m, id, x, y);
    }
    let s = next_head(m);
    m.write_u8(s, id);
    for (off, v) in [(L::S_X, x), (L::S_Y, y), (L::S_W, w), (L::S_DX, dx), (L::S_DY, dy)] {
        m.write_u16(s + off, v);
    }
}

/// Like [`record`], but with the fixed identifier `ALT_ID`: the first time sets
/// it and records the sample (without movement) with the identifier it had
/// before (quirk of the original: it does not use the new one). Original:
/// `Entity_TrailRecord_Alt_0997e2`.
pub fn record_alt(m: &mut impl Memory, t: u32, x: u16, y: u16, w: u16) {
    let id = m.read_u8(t + L::ID) >> 4;
    let (mut dx, mut dy) = (0u16, 0u16);
    m.spend(54);
    if !branch(m, id == L::ALT_ID) {
        m.spend(58);
        let low = m.read_u8(t + L::ID) & 0x0F;
        m.write_u8(t + L::ID, (L::ALT_ID << 4) | low);
    } else {
        m.spend(BRA);
        (dx, dy) = moved_since(m, id, x, y);
    }
    let s = next_head(m);
    m.write_u8(s, id);
    for (off, v) in [(L::S_X, x), (L::S_Y, y), (L::S_W, w), (L::S_DX, dx), (L::S_DY, dy)] {
        m.write_u16(s + off, v);
    }
}

/// Platform under point (`x`, `y`) of entity `t` (not counting its own):
/// returns how far it is below its upper edge and its identifier. If there is
/// none and it was "leaving" one, lets go of it. Original:
/// `Trail_FindNearest_09993c` (C, d5, d6).
pub fn find_under(m: &mut impl Memory, t: u32, x: u16, y: u16) -> Option<(u16, u8)> {
    find_under_d5(m, t, x, y).0
}

/// [`find_under`] and what the original leaves in `d5`: the X looked up if
/// there are no samples and, otherwise, the last subtraction done. Below the
/// map it decides whether it is on ground (see
/// [`crate::system::collision::test_masks`]).
pub fn find_under_d5(m: &mut impl Memory, t: u32, x: u16, y: u16) -> (Option<(u16, u8)>, u16) {
    let mut d5 = x;
    let own = m.read_u8(t + L::ID) >> 4;
    let list: Vec<u32> = samples(m).collect();
    let mut i = m.read_u16(L::TAIL);
    m.spend(20 + 20 + 16);
    for s in list {
        m.spend(16 + BT + 14 + 4);
        let top = m.read_u16(s + L::S_Y);
        d5 = if (y as i16) > (top as i16) {
            top
        } else if (y as i16) <= (top.wrapping_sub(L::DEPTH) as i16) {
            top.wrapping_sub(L::DEPTH)
        } else {
            x.wrapping_sub(m.read_u16(s + L::S_X))
        };
        let skip = if (y as i16) > (top as i16) {
            m.spend(BT);
            true
        } else if (y as i16) <= (top.wrapping_sub(L::DEPTH) as i16) {
            m.spend(BN + 8 + 4 + BT);
            true
        } else if x.wrapping_sub(m.read_u16(s + L::S_X)) >= m.read_u16(s + L::S_W) {
            m.spend(BN + 8 + 4 + BN + 4 + 14 + 14 + BT);
            true
        } else {
            m.spend(BN + 8 + 4 + BN + 4 + 14 + 14 + BN + 12 + 14 + 14);
            m.read_u8(s) == own && {
                m.spend(BT);
                true
            }
        };
        if !skip {
            m.spend(BN + 14 + 4 + 14 + 20 + 20 + RTS);
            let id = m.read_u8(s);
            return (Some((top.wrapping_sub(y), id)), top.wrapping_sub(y));
        }
        i += L::SAMPLE_LEN;
        m.spend(8 + 8 + if i < L::RING_LEN { BT } else { BN + 4 } + BRA);
        if i >= L::RING_LEN {
            i = 0;
        }
    }
    let v = m.read_u8(t + L::ID);
    m.spend(16 + BN + 12 + 8 + 8 + if v & 0x0F == L::LEAVING { BN + 16 } else { BT } + 4 + 20 + RTS);
    if v & 0x0F == L::LEAVING {
        m.write_u8(t + L::ID, v | L::NONE);
    }
    (None, d5)
}

/// Is (`x`, `y`) on the upper edge of some platform (not counting its own)?
/// Searches from the newest sample to the oldest; if found, gets on it.
/// Original: `Trail_FindByKeyRange_0998ca` (C).
pub fn step_onto(m: &mut impl Memory, t: u32, x: u16, y: u16) -> bool {
    let own = m.read_u8(t + L::ID) >> 4;
    let tail = m.read_u16(L::TAIL);
    let mut i = m.read_u16(L::WRAP);
    m.spend(20 + 20 + 16);
    loop {
        m.spend(16);
        if i == tail {
            m.spend(BN + 20 + 20 + RTS);
            break;
        }
        m.spend(BT + 8 + if i >= L::SAMPLE_LEN { BT } else { BN + 8 } + 14);
        i = if i < L::SAMPLE_LEN { i + L::RING_LEN - L::SAMPLE_LEN } else { i - L::SAMPLE_LEN };
        let s = L::RING + u32::from(i);
        if m.read_u16(s + L::S_Y) != y {
            m.spend(BT + BRA);
            continue;
        }
        m.spend(BN + 4 + 14 + 14);
        if x.wrapping_sub(m.read_u16(s + L::S_X)) >= m.read_u16(s + L::S_W) {
            m.spend(BT + BRA);
            continue;
        }
        m.spend(BN + 12 + 14 + 14);
        let id = m.read_u8(s);
        if id == own {
            m.spend(BT + BRA);
            continue;
        }
        m.spend(BN + 16 + 14 + 8 + 12 + 20 + 20 + RTS);
        let v = m.read_u8(t + L::ID);
        m.write_u8(t + L::ID, (v & 0xF0) | (id & 0x0F));
        return true;
    }
    false
}

/// How much the platform `t` stands on has moved this frame; if it no longer
/// exists, lets go of it. Original: `Clipping_Test_0999DE` (C, d2, d3).
pub fn follow(m: &mut impl Memory, t: u32) -> Option<(u16, u16)> {
    let on = m.read_u8(t + L::ID) & 0x0F;
    m.spend(12 + 4 + 8 + 8);
    if on == L::NONE {
        m.spend(BN + 20 + RTS);
        return None;
    }
    // A high nibble equal to the low one would be a data error (`trap #15`).
    m.spend(BT + 14 + 4 + BT + 20 + 16);
    let list: Vec<u32> = samples(m).collect();
    let mut i = m.read_u16(L::TAIL);
    for &s in &list {
        m.spend(16 + BT + 14);
        if m.read_u8(s) == on {
            m.spend(BT + 8 + 12 + 12 + 20 + RTS);
            return Some((m.read_u16(s + L::S_DX), m.read_u16(s + L::S_DY)));
        }
        i += L::SAMPLE_LEN;
        m.spend(BN + 8 + 8 + if i < L::RING_LEN { BT } else { BN + 4 } + BRA);
        if i >= L::RING_LEN {
            i = 0;
        }
    }
    m.spend(16 + BN + 16 + 20 + RTS);
    let v = m.read_u8(t + L::ID);
    m.write_u8(t + L::ID, v | L::NONE);
    None
}

/// One frame's displacement for point (`x0`, `y0`) of entity `t`: that of the
/// platform it stands on or, if on none, that of the scene's moving layer.
/// Returns `None` if it has already moved this frame (and marks it as moved).
/// `rw` = cycles of reading or writing the position (12 for the entity's, 16
/// for the work one, which is absolute). `at` = leftovers of `d3`/`d4`: on a
/// platform `d3` ends with its Y displacement and, against a wall, the low byte
/// of `d4` with the side (`sgt`).
fn shift(m: &mut impl Memory, t: u32, x0: u16, y0: u16, rw: u32, at: &mut (u16, u16)) -> Option<(u16, u16)> {
    let f = m.read_u8(t + T::FLAGS2);
    m.spend(16);
    if f & L::MOVED != 0 {
        m.spend(BT + RTS);
        return None;
    }
    m.spend(BN + rw + rw + 16 + JSR);
    let (mut x, mut y) = (x0, y0);
    m.write_u8(t + T::FLAGS2, f | L::MOVED);
    match follow(m, t) {
        None => {
            m.spend(BN + 16 + 16 + BRA);
            x = x.wrapping_sub(m.read_u16(L::LAYER_POS[0]));
            y = y.wrapping_add(m.read_u16(L::LAYER_POS[1]));
        }
        Some((dx, dy)) => {
            at.0 = dy;
            m.note_d3_d4(Some((u32::from(dy), 0xFFFF)), None);
            let st = m.read_u8(t + L::STATE);
            let free = f & L::RIDE_ALWAYS != 0 || st & L::WALL_BITS == 0;
            // Against a wall it is only dragged to the free side (the X looked
            // at is the entity's, not the point's).
            let ex = m.read_u16(t + L::X);
            let push = free || ((ex as i16) > L::EDGE) != ((dx as i16) >= 0);
            m.spend(BT + 16);
            if f & L::RIDE_ALWAYS != 0 {
                m.spend(BN + 4 + 4 + BRA);
            } else {
                m.spend(BT);
                // Bits 6, 1 and 0 of `+$6B`, in that order.
                let mut wall = false;
                for (i, b) in [6u8, 1, 0].into_iter().enumerate() {
                    m.spend(16);
                    if st & (1 << b) != 0 {
                        m.spend(BT);
                        wall = true;
                        break;
                    }
                    m.spend(BN);
                    let _ = i;
                }
                if wall {
                    let side = if (ex as i16) > L::EDGE { 0xFF } else { 0 };
                    at.1 = (at.1 & 0xFF00) | side;
                    m.note_d3_d4(None, Some((u32::from(side), 0xFF)));
                    m.spend(16 + 4 + 4 + 4 + 4 + if push { BN + 4 } else { BT } + 4);
                } else {
                    m.spend(BRA + 4 + 4 + BRA);
                }
            }
            if push {
                x = x.wrapping_add(dx);
            }
            y = y.wrapping_add(dy);
        }
    }
    let locked = m.read_u8(L::SCENE) == L::LOCKED_X_SCENE;
    m.spend(20);
    if locked {
        let lock = m.read_u16(L::LOCK_X) != 0;
        m.spend(BN + 16 + if lock { BN + rw } else { BT });
    } else {
        m.spend(BT);
    }
    m.spend(rw + rw + RTS);
    if locked && m.read_u16(L::LOCK_X) != 0 {
        x = x0;
    }
    Some((x, y))
}

/// Once per frame: moves the entity with the platform it stands on or, if on
/// none, with the scene's moving layer. Original:
/// `Handler_ApplyCameraSelf_0440E4`.
pub fn apply_camera(m: &mut impl Memory, t: u32) {
    let (x0, y0) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    if let Some((x, y)) = shift(m, t, x0, y0, 12, &mut (0, 0)) {
        m.write_u16(t + L::X, x);
        m.write_u16(t + L::Y, y);
    }
}

/// Like [`apply_camera`] but on the collision work position (`WORK_POS`).
/// Original: `Handler_ApplyCameraGlobals_044182`.
pub fn apply_camera_work(m: &mut impl Memory, t: u32) {
    apply_camera_work_at(m, t, (0, 0));
}

/// [`apply_camera_work`] with the leftovers of `d3`/`d4`: takes the previous
/// ones (`at`) and returns the remaining ones (see [`shift`]).
pub fn apply_camera_work_at(m: &mut impl Memory, t: u32, mut at: (u16, u16)) -> (u16, u16) {
    let (x0, y0) = (m.read_u16(L::WORK_POS[0]), m.read_u16(L::WORK_POS[1]));
    if let Some((x, y)) = shift(m, t, x0, y0, 16, &mut at) {
        m.write_u16(L::WORK_POS[0], x);
        m.write_u16(L::WORK_POS[1], y);
    }
    at
}

/// Per-frame movement of an entity: platform / layer and depth. Original:
/// `$02783A`.
pub fn move_with_scene(m: &mut impl Memory, t: u32) {
    m.spend(4 + JSR);
    apply_camera(m, t);
    // Saves `d5`/`d6` around the depth.
    m.spend(20 + 20 + JSR);
    anim::apply_depth(m, t);
    m.extend_d5();
    m.spend(20 + 20 + RTS);
}

/// Like [`move_with_scene`] but on the base Y (`BASE_Y`, kept to 10 bits).
/// Original: `$02785C`.
pub fn move_base_with_scene(m: &mut impl Memory, t: u32) {
    m.spend(148);
    let x = m.read_u16(t + L::X);
    m.write_u16(L::WORK_POS[0], x);
    let y = m.read_u16(t + L::BASE_Y);
    m.write_u16(L::WORK_POS[1], y);
    apply_camera_work(m, t);
    let x = m.read_u16(L::WORK_POS[0]);
    m.write_u16(t + L::X, x);
    let y = m.read_u16(L::WORK_POS[1]) & L::BASE_Y_MASK;
    m.write_u16(t + L::BASE_Y, y);
    anim::apply_depth(m, t);
}

/// Physics of a loose object: moves with the scene and, if not held (`HELD` = 0
/// or `0xFF`) and off the ground, falls. Original: `Item_PhysAndProbe_09b8c0`
/// (always C = 0).
pub fn item_physics(m: &mut impl Machine, t: u32) {
    m.spend(28 + 36);
    move_with_scene(m, t);
    // The original's collision routines use `a5` as the base of their work area
    // (set by `$02783A`).
    let mut r = m.regs();
    r.a[5] = L::SCRATCH_BASE;
    m.set_regs(r);
    let held = m.read_u8(t + L::HELD);
    if !branch(m, held == 0) {
        m.spend(16);
        if branch(m, held != 0xFF) {
            return;
        }
    }
    m.spend(16);
    let falls = super::collision::probe_floor_here(m);
    if !branch(m, !falls) {
        m.spend(16);
        super::collision::fall(m, t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestMachine;

    #[test]
    fn record_then_follow() {
        let mut m = TestMachine::default();
        let (p, rider) = (0x10_0A80, 0x10_0B20);
        m.write_u8(p + L::ID, 0xFF);
        record(&mut m, p, 100, 50, 32);
        // Valid samples go up to the head.
        let h = m.read_u16(L::HEAD);
        m.write_u16(L::WRAP, h);
        record(&mut m, p, 104, 50, 32);
        let h = m.read_u16(L::HEAD);
        m.write_u16(L::WRAP, h);
        let id = m.read_u8(p + L::ID) >> 4;
        m.write_u8(rider + L::ID, 0xF0 | id);
        assert_eq!(follow(&mut m, rider), Some((0, 0)));
        assert_eq!(find_under(&mut m, rider, 110, 45), Some((5, id)));
    }
}

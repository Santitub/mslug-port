//! Contact between entities by their boxes: one entity against the three player
//! slots (both soldiers and the Slug).
//!
//! Original: `Player_Dispatch3Slots_028998`, `Entity_HitboxCollide_028A96` and
//! `Hitbox_OverlapTestXY_028B14`.

use crate::cycles::{branch, BRA, JSR, RTS};
use crate::layout::contact as L;
use crate::mem::Memory;

/// Ends `(min, max)` of the box at `b`, mirrored if entity `e` has `mirror` set
/// in its flags.
fn span(m: &mut impl Memory, e: u32, b: u32, mirror: u8) -> (i16, i16) {
    let (lo, hi) = (m.read_u16(b) as i16, m.read_u16(b + 2) as i16);
    let flip = m.read_u8(e + L::FLAGS_3A) & mirror != 0;
    m.spend(12 + 16);
    let (lo, hi) = if !branch(m, !flip) {
        m.spend(4 + 4 + 6);
        (hi.wrapping_neg(), lo.wrapping_neg())
    } else {
        (lo, hi)
    };
    // Empty or reversed box: the original runs a `trap #15`.
    m.spend(4);
    if !branch(m, lo < hi) {
        m.spend(4 + 4 + 4 + 4 + 34);
    }
    (lo, hi)
}

/// Do the intervals overlap (already in world coordinates)?
fn overlaps(m: &mut impl Memory, a: (i16, i16), b: (i16, i16)) -> bool {
    m.spend(4 * 12 + 4);
    let on = !branch(m, b.0 > a.1) && {
        m.spend(4);
        branch(m, a.0 <= b.1)
    };
    if !on {
        m.spend(20 + RTS);
    }
    on
}

/// Do boxes `ab` (of `t`) and `vb` (of `v`) touch? Boxes are {min X, max X, min
/// Y, max Y} relative to the entity. Also returns whether `t` is to the left of
/// `v` (comparing X plus the header offset). Original:
/// `Hitbox_OverlapTestXY_028B14`.
fn overlap(m: &mut impl Memory, t: u32, ab: u32, v: u32, vb: u32) -> (bool, bool) {
    let (tx, ty) = (m.read_u16(t + L::X) as i16, m.read_u16(t + L::Y) as i16);
    let (vx, vy) = (m.read_u16(v + L::X) as i16, m.read_u16(v + L::Y) as i16);
    m.spend(8);
    let a = span(m, t, ab + L::BOX_X, L::MIRROR_X);
    m.spend(8);
    let b = span(m, v, vb + L::BOX_X, L::MIRROR_X);
    let a = (a.0.wrapping_add(tx), a.1.wrapping_add(tx));
    let b = (b.0.wrapping_add(vx), b.1.wrapping_add(vx));
    m.note_d3_d4(Some((u32::from(b.1 as u16), 0xFFFF)), None);
    if !overlaps(m, a, b) {
        return (false, false);
    }
    let vc = vx.wrapping_add(m.read_u16(vb - L::HEADER + L::HEADER_X) as i16);
    let tc = tx.wrapping_add(m.read_u16(ab - L::HEADER + L::HEADER_X) as i16);
    let left = tc < vc;
    m.note_d3_d4(None, Some((u32::from(vc as u16), 0xFFFF)));
    // Clipping of the intersection (unsigned; not used).
    m.spend(4);
    if !branch(m, a.0 as u16 >= b.0 as u16) {
        m.spend(4);
    }
    m.spend(4);
    if !branch(m, (a.1 as u16) < b.1 as u16) {
        m.spend(4);
    }
    m.spend(4 * 12 + 4 + 4 + 4);
    m.spend(12);
    let a = span(m, t, ab + L::BOX_Y, L::MIRROR_Y);
    m.spend(12);
    let b = span(m, v, vb + L::BOX_Y, L::MIRROR_Y);
    let a = (a.0.wrapping_add(ty), a.1.wrapping_add(ty));
    let b = (b.0.wrapping_add(vy), b.1.wrapping_add(vy));
    m.note_d3_d4(Some((u32::from(b.1 as u16), 0xFFFF)), None);
    let on = overlaps(m, a, b);
    if on {
        m.spend(20 + RTS);
    }
    (on, left)
}

/// Tests `t`'s box `desc` against `v`'s box and, if they touch, flags in each
/// one's contact bits which side it was on (and in `v` whether the contact is
/// of the "strong" type). Original: `Entity_HitboxCollide_028A96`.
pub fn collide(m: &mut impl Memory, t: u32, desc: u32, v: u32) -> bool {
    let miss = |m: &mut _| {
        Memory::spend(m, 20 + RTS);
        false
    };
    m.spend(6);
    if branch(m, v == t) {
        return miss(m);
    }
    let vdesc = m.read_u32(v + L::HITBOX);
    m.spend(16 + 6);
    if branch(m, vdesc == L::NIL) {
        return miss(m);
    }
    let active = m.read_u8(vdesc) == L::ACTIVE;
    m.spend(12);
    if branch(m, !active) {
        return miss(m);
    }
    let immune = m.read_u8(v + L::CONTACT) & L::IMMUNE != 0;
    m.spend(16);
    if branch(m, immune) {
        return miss(m);
    }
    m.spend(4 + 8 + 4 + 8 + JSR);
    let (hit, left) = overlap(m, t, desc + L::HEADER, v, vdesc + L::HEADER);
    if !branch(m, hit) {
        m.spend(BRA);
        return miss(m);
    }
    // The original derives the bits from `slt`/`sge` + 1: 0 or 1.
    let (tb, vb) = if left { (0, 1) } else { (1, 0) };
    let marks = m.read_u8(v + L::FLAGS_6B) & L::NO_MARK_ATTACKER == 0;
    m.spend(4 + 16);
    if !branch(m, !marks) {
        let c = m.read_u8(t + L::CONTACT);
        m.write_u8(t + L::CONTACT, c | (1 << tb));
        m.spend(16);
    }
    let mut c = m.read_u8(v + L::CONTACT) | (1 << vb);
    c &= !L::STRONG;
    let strong = m.read_u8(desc + 1) == L::KIND_STRONG;
    m.spend(4 + 16 + 16 + 16);
    if !branch(m, !strong) {
        c |= L::STRONG;
        m.spend(16);
    }
    m.write_u8(v + L::CONTACT, c);
    m.spend(BRA + 20 + RTS);
    true
}

/// Tests `t`'s active box against the Slug and both players. Returns whether it
/// touched any player. Original: `Player_Dispatch3Slots_028998`.
pub fn touch_players(m: &mut impl Memory, t: u32) -> bool {
    let none = m.read_u16(t + L::HITBOX) == 0xFFFF;
    m.spend(16);
    if branch(m, none) {
        m.spend(20 + RTS);
        return false;
    }
    let desc = m.read_u32(t + L::HITBOX);
    let active = m.read_u8(desc) == L::ACTIVE;
    m.spend(16 + 12);
    if branch(m, !active) {
        m.spend(20 + RTS);
        return false;
    }
    m.spend(20 + JSR);
    collide(m, t, desc, L::SLOTS[2]);
    m.spend(20 + JSR);
    let first = collide(m, t, desc, L::SLOTS[0]);
    if branch(m, first) {
        m.spend(20 + 20 + JSR);
        collide(m, t, desc, L::SLOTS[1]);
        m.spend(20 + 20 + RTS);
        return true;
    }
    m.spend(20 + JSR);
    let second = collide(m, t, desc, L::SLOTS[1]);
    if !branch(m, !second) {
        m.spend(BRA);
    }
    m.spend(20 + RTS);
    second
}

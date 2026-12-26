//! Rebel soldier (infantry): setup by variant, traits published in his flags,
//! difficulty, perception of the nearest player and the initial dispatch
//! (walking or falling).
//!
//! Original: `asm/enemies/soldiers/helpers_056acc.s`
//! (`Soldier_InitCommon_0570a8`, `Soldier_Think_056b92`,
//! `Soldier_FindNearestPlayer_056b38`, `Soldier_ApproxDist_056b12`,
//! `Soldier_SpawnVariants_057226`, `Soldier_SpawnDispatch_05752c`),
//! `asm/entity/state_publishers_057044.s` (`$05717A` … `$05721E`), `$027F60`,
//! `$0799A4`/`$0799DE` and `PosRing_FindNear_08f344`.

use crate::cycles::branch;
use super::{anim, collision, fort, hits, items, motion, platforms, player_ground, rng, slug, slug_arm, tasks, turret, video};
use crate::cycles::taken;
use super::tasks::when;
use crate::layout::{bios_ram, soldier as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_bits(m: &mut impl Memory, a: u32, bits: u8, on: bool) {
    let v = m.read_u8(a);
    m.write_u8(a, if on { v | bits } else { v & !bits });
}

/// Trait of the variant published in the soldier's flags. Original: the
/// publishers `$05717A` … `$05721E`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trait {
    /// Random side (`$05717A`, without touching the substate).
    RandomSide,
    /// Random side and substate 0 (`$05719C`).
    Random,
    /// Fixed substate 1, 2 or 3 (`$0571D8`, `$0571C4`, `$0571EC`).
    Sub(u8),
    /// Can flee (`$057200`).
    Flees,
    /// Allowed grab anchors: 0, 1 or 2 (`$05720E`, `$05721E`, `$057216`).
    Anchor(u8),
}

/// Original: `$05717A` … `$05721E`.
pub fn publish(m: &mut impl Memory, t: u32, tr: Trait) {
    match tr {
        Trait::RandomSide | Trait::Random => {
            m.spend(16);
            let (r, _) = rng::next(m);
            let active = (r as i16) >= 0;
            let c = if branch(m, active) { 16 } else { 26 };
            m.spend(c + if tr == Trait::Random { 44 } else { 32 });
            set_bits(m, t + L::FLAGS_72, L::ACTIVE, active);
            set_bits(m, t + L::FLAGS_74, L::CAN_SURRENDER, true);
            if tr == Trait::Random {
                m.write_u8(t + L::SUBSTATE, 0);
            }
        }
        Trait::Sub(s) => {
            m.spend(60);
            set_bits(m, t + L::FLAGS_72, L::ACTIVE, true);
            set_bits(m, t + L::FLAGS_74, L::CAN_SURRENDER, true);
            m.write_u8(t + L::SUBSTATE, s);
        }
        Trait::Flees => {
            m.spend(48);
            set_bits(m, t + L::FLAGS_72, L::ACTIVE, true);
            set_bits(m, t + L::FLAGS_74, L::FLEES, true);
        }
        Trait::Anchor(k) => {
            m.spend(32);
            set_bits(m, t + L::FLAGS_74, 1 << k, true)
        }
    }
}

/// Difficulty level 0–7: the setting's (4 in the demo), one more if the Slug is
/// being driven. Original: `$0799A4` (which also copies byte `+$68` of `a0` to
/// the task if that setting is on).
pub fn level(m: &mut impl Memory, t: u32, a0: u32) -> u8 {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, RTS};
    let mut d = crate::tweaks::difficulty(m);
    m.spend(36);
    let playing = m.read_u8(bios_ram::USER_MODE) != bios_ram::USER_MODE_ATTRACT;
    if !branch(m, playing) {
        m.spend(4);
        d = 4;
    }
    m.spend(94);
    if slug_arm::take_pilot(m, t, a0) {
        d = d.wrapping_add(1);
    }
    m.spend(if d < 8 { BT } else { BN + 4 } + RTS);
    d.min(7)
}

/// Value from a ROM table by difficulty, the task's variant (`+$11` & 3) and
/// the active players. Tables of type 2 also pick one of 8 entries at random.
/// Original: `$0799DE`.
pub fn by_difficulty(m: &mut impl Memory, t: u32, table: u32) -> u16 {
    let a0 = table + 2;
    m.spend(12);
    let v = u16::from(m.read_u8(t + L::VARIANT_11) & 3);
    let players = u16::from(m.read_u8(L::ACTIVE_PLAYERS));
    let random = m.read_u16(table) == L::TABLE_RANDOM;
    if !branch(m, random) {
        m.spend(130);
        let k = v * 4 + (players & 2) + (u16::from(level(m, t, a0) & 7) << 4);
        return m.read_u16(a0 + u32::from(k));
    }
    m.spend(204);
    let k = v * 2 + (players.wrapping_sub(1) & 1) + (u16::from(level(m, t, a0) & 7) << 3);
    let row = u32::from(m.read_u8(a0 + u32::from(k)));
    let base = a0 + L::RANDOM_ROWS + row * 16;
    let (r, _) = rng::next(m);
    m.read_u16(base + u32::from(r & 0xE))
}

/// Is he on the ground? Tries going down one pixel with collision and leaves
/// position and speed as they were. Original: `$027F60` (leaves the result in
/// `d3`; the final `move.w`s that restore the fields always clear the C flag,
/// so whoever checks C sees "on the ground").
pub fn on_ground(m: &mut impl Machine, t: u32) -> bool {
    let fields = [L::VEL_X, L::VEL_Y, L::X, L::Y];
    let saved = fields.map(|f| m.read_u16(t + f));
    let y = m.read_u16(t + L::Y).wrapping_add(1);
    m.write_u16(t + L::Y, y);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::VEL_Y, L::PROBE_VEL_Y);
    m.spend(128);
    let row = m.regs().d[4] as u16;
    let hit = motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row));
    for (f, v) in fields.into_iter().zip(saved) {
        m.write_u16(t + f, v);
    }
    // Clears or sets the carry, and restores the four fields.
    m.spend(if hit { crate::cycles::BRANCH_TAKEN + 24 } else { crate::cycles::BRANCH_NOT_TAKEN + 34 } + 80);
    hit
}

/// Common setup: ground, timers and aggressiveness by difficulty, sprite,
/// layer, the child task and the first perception. Original:
/// `Soldier_InitCommon_0570a8`.
pub fn init_common(m: &mut impl Machine, t: u32) {
    // The original does `scc` after `$027F60`, which always exits with C = 0:
    // the mark is always set (the test only leaves its effects).
    m.spend(96 + 156 + 100 + 28 + 304);
    on_ground(m, t);
    m.write_u8(t + L::GROUNDED, 0xFF);
    set_bits(m, t + L::FLAGS_6B, L::FLAGS_6B_SET, true);
    let d = u32::from(by_difficulty(m, t, L::SURRENDER_TABLE));
    // With `+$99` = 0 the original multiplies by 0 (its `-1` goes to the other
    // register): the timer stays at 0.
    let k = u32::from(m.read_u8(t + L::P_SURRENDER));
    taken(m, k == 0, 4);
    m.write_u16(t + L::TIMER_SURRENDER, ((d * k) >> 8) as u16);
    let d = u32::from(by_difficulty(m, t, L::AGGRO_TABLE));
    let k = match m.read_u8(t + L::P_AGGRO) {
        0 => L::DEFAULT_AGGRO,
        k => k,
    };
    let given = m.read_u8(t + L::P_AGGRO) != 0;
    taken(m, !given, 4);
    let a = (d * u32::from(k)) >> 8;
    taken(m, a & 0xFFFF >= 0x100, 4);
    m.write_u8(t + L::P_AGGRO, if a & 0xFFFF >= 0x100 { 0xFF } else { a as u8 });
    let leave = match m.read_u8(t + L::P_LEAVE) {
        0 => L::DEFAULT_LEAVE,
        k => u16::from(k),
    };
    let given = m.read_u8(t + L::P_LEAVE) != 0;
    taken(m, !given, 4);
    m.write_u16(t + L::TIMER_LEAVE, leave << 6);
    video::release_task_entries(m, t);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u16(t + L::ACC_X, 0);
    m.write_u16(t + L::ACC_Y, 0);
    anim::set_attr(m, t, L::ATTR);
    let a = m.read_u16(t + L::ATTR_38);
    m.write_u16(t + L::ATTR_38, (a & L::LAYER_KEEP) | L::LAYER);
    tasks::spawn(m, L::CHILD, t);
    m.write_u16(t + L::PREF_A, 0);
    m.write_u16(t + L::PREF_B, 0);
    think(m, t);
    m.write_u8(t + L::FLAGS_74, 0);
    let (r, _) = rng::next(m);
    m.write_u16(t + L::SEED, r);
    let (r, _) = rng::next(m);
    m.write_u16(t + L::RADIUS, r);
}

/// Approximate distance (larger + smaller / 2, with the original's rounded-down
/// absolute value). Original: `Soldier_ApproxDist_056b12`.
pub fn approx_dist(dx: u16, dy: u16) -> u16 {
    let abs = |v: u16| if (v as i16) < 0 { !v } else { v };
    let (a, b) = (abs(dx), abs(dy));
    if b > a {
        (a >> 1).wrapping_add(b)
    } else {
        a.wrapping_add(b >> 1)
    }
}

/// The nearest player and their distance (`0xFFFF` and `None` if there is
/// none). As in the original, the distance to 1P only looks at X. Original:
/// `Soldier_FindNearestPlayer_056b38`.
pub fn nearest_player(m: &mut impl Memory, t: u32) -> (u16, Option<u32>) {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BSR, JSR, RTS};
    let mut best = (0xFFFF, None);
    m.spend(14 + 10 + 4 + JSR);
    if let Some(p) = tasks::player_task_if_alive(m, 0) {
        let dx = m.read_u16(t + L::X).wrapping_sub(m.read_u16(p + L::X));
        m.spend(BN + 4 * 12 + BSR + approx_dist_cycles(dx, 0) + 16 + 8);
        best = (approx_dist(dx, 0), Some(p));
    } else {
        m.spend(BT);
    }
    m.spend(4 + JSR);
    if let Some(p) = tasks::player_task_if_alive(m, 1) {
        let dx = m.read_u16(t + L::X).wrapping_sub(m.read_u16(p + L::X));
        let dy = m.read_u16(t + L::Y).wrapping_sub(m.read_u16(p + L::Y));
        let d = approx_dist(dx, dy);
        m.spend(BN + 4 * 12 + BSR + approx_dist_cycles(dx, dy) + 8 + if d <= best.0 { BN + 8 + 16 } else { BT });
        if d <= best.0 {
            best = (d, Some(p));
        }
    } else {
        m.spend(BT);
    }
    m.spend(8 + 12 + RTS);
    best
}

/// Cycles of `Soldier_ApproxDist_056b12` / [`approx_dist`] (body and `rts`).
/// Original: `$056B12`.
pub fn approx_dist_cycles(dx: u16, dy: u16) -> u32 {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, RTS};
    let abs = |v: u16| if (v as i16) < 0 { !v } else { v };
    32 + 4 + if abs(dy) > abs(dx) { BN } else { BT } + 8 + 4 + RTS
}

/// Is there any recent position of the ring near the soldier? Returns whether
/// it is "behind him" (bit 7). Original: `PosRing_FindNear_08f344`.
pub fn ring_near(m: &mut impl Memory, t: u32) -> Option<u8> {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, RTS};
    let mut k = m.read_u16(L::RING);
    let end = m.read_u16(L::RING + 4);
    m.spend(20 + 16 + 8);
    loop {
        m.spend(12);
        if k == end {
            m.spend(BT + 20 + RTS);
            return None;
        }
        let e = L::RING + 8 + u32::from(k);
        let dx = m.read_u16(e).wrapping_sub(m.read_u16(t + L::X));
        let behind: u8 = if (dx as i16) < 0 { 0xFF } else { 0 };
        let dy = m.read_u16(e + 2).wrapping_sub(m.read_u16(t + L::Y));
        m.spend(BN + 14 + 14 + 12 + 4 + 12 + 8 + 8 + 8);
        if dx.wrapping_add(0x40) < 0x80 {
            m.spend(BN + 8);
            if dy.wrapping_add(0x30) < 0x60 {
                m.spend(BN + 16 + 4 + 4 + 20 + RTS);
                let facing: u8 = if m.read_u8(t + L::FACING) & 1 == 0 { 0xFF } else { 0 };
                return Some(facing ^ behind);
            }
        }
        m.spend(BT + 4 + 8);
        k += 4;
        if k >= L::RING_SIZE {
            m.spend(BN + 4);
            k = 0;
        } else {
            m.spend(BT);
        }
        m.spend(10);
    }
}

/// Distance margin given by the radius (`+$90`: two 5-bit fields).
fn reach(m: &mut impl Memory, t: u32) -> u16 {
    let r = m.read_u16(t + L::RADIUS);
    (r & 0x1F) + ((r >> 8) & 0x1F) + 0x10
}

/// Per-frame perception: timers, platform edges, the target player and which
/// side they are on, movement preferences and the approach / retreat
/// thresholds. Original: `Soldier_Think_056b92`.
pub fn think(m: &mut impl Memory, t: u32) {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, BSR, JSR, RTS};
    for f in [L::TIMER_SURRENDER, L::TIMER_LEAVE] {
        let v = m.read_u16(t + f);
        m.spend(12);
        if v != 0 {
            m.spend(BN + 4 + 12);
            m.write_u16(t + f, v - 1);
        } else {
            m.spend(BT);
        }
    }
    m.spend(16 + 16 + 16);
    set_bits(m, t + L::FLAGS_72, L::EDGE_SOLID | L::EDGE_GAP, false);
    if m.read_u8(t + L::FLAGS_5A) & L::PROBE_EDGE != 0 {
        let x = m.read_u16(t + L::X);
        let right = m.read_u8(t + L::FACING) & 1 != 0;
        m.spend(BN + 12 + 12 + 16 + if right { BT + 4 } else { BN + 4 + BRA } + 8 + JSR);
        let x = if right { x.wrapping_add(3) } else { x.wrapping_sub(3) };
        let y = m.read_u16(t + L::Y).wrapping_add(0x18);
        let solid = turret::kind_at(m, t, x, y) != 0;
        m.spend(if solid { BN + 16 + BRA } else { BT + 16 });
        set_bits(m, t + L::FLAGS_72, if solid { L::EDGE_SOLID } else { L::EDGE_GAP }, true);
    } else {
        m.spend(BT);
    }
    m.spend(BSR);
    let (dist, target) = nearest_player(m, t);
    m.write_u16(t + L::DISTANCE, dist);
    m.spend(12 + 4);
    let Some(p) = target else {
        m.spend(BT + 16 + 16 + 16 + 4 + 6 * 12 + RTS);
        set_bits(m, t + L::FLAGS_73, L::NO_TARGET, true);
        m.write_u32(t + L::TARGET, 0);
        set_bits(m, t + L::FLAGS_72, L::SIDE, true);
        for f in [L::NEAR, L::FAR, L::PREF_B, L::PREF_A, L::PREF_C, L::PREF_D] {
            m.write_u16(t + f, L::NO_TARGET_PREF);
        }
        return;
    };
    set_bits(m, t + L::FLAGS_73, L::NO_TARGET, false);
    m.write_u32(t + L::TARGET, p);
    let dx = m.read_u16(t + L::X).wrapping_sub(m.read_u16(p + L::X));
    let facing = m.read_u8(t + L::FACING) & 1 != 0;
    let behind = (dx as i16) < 0;
    m.spend(BN + 16 + 16 + 12 + 12 + 16 + 16 + if behind {
        BT + if facing { BT + 16 } else { BN + 16 + BRA }
    } else {
        BN + if facing { BT + 16 + BRA } else { BN + 16 + BRA + BRA }
    });
    set_bits(m, t + L::FLAGS_72, L::BEHIND, behind);
    set_bits(m, t + L::FLAGS_72, L::SIDE, facing == behind);
    for f in [L::PREF_C, L::PREF_A] {
        m.write_u32(t + f, 0);
    }
    m.spend(16 + 16 + JSR);
    match ring_near(m, t) {
        Some(d) => {
            m.spend(BN + 4);
            if d & 0x80 != 0 {
                m.spend(BN + 12 + 16 + 16 + BRA);
                m.write_u16(t + L::PREF_A, L::PREF_FULL);
                set_bits(m, t + L::FLAGS_73, L::PREF_FWD, true);
                set_bits(m, t + L::FLAGS_73, L::PREF_BACK, false);
            } else {
                m.spend(BT + JSR);
                let (r, _) = rng::next(m);
                m.spend(4);
                if (r as u8 as i8) >= 0 {
                    m.spend(BN + 12 + 16 + 16 + BRA);
                    m.write_u16(t + L::PREF_B, L::PREF_FULL);
                    set_bits(m, t + L::FLAGS_73, L::PREF_FWD, false);
                    set_bits(m, t + L::FLAGS_73, L::PREF_BACK, true);
                } else {
                    m.spend(BT + 8 + 12 + JSR);
                    m.write_u16(t + L::PREF_A, r & 0x3FF);
                    let (r, _) = rng::next(m);
                    m.spend(8 + 12 + 12 + 12);
                    m.write_u16(t + L::PREF_B, r & 0x3FF);
                    m.write_u16(t + L::PREF_C, L::PREF_HALF);
                    m.write_u16(t + L::PREF_D, L::PREF_HALF);
                }
            }
            m.spend(16 + BRA);
            set_bits(m, t + L::FLAGS_73, L::PREF_SET, true);
        }
        None => {
            m.spend(BT + 16);
            let f = m.read_u8(t + L::FLAGS_73);
            m.write_u8(t + L::FLAGS_73, f & !(L::PREF_SET | L::PREF_FWD | L::PREF_BACK));
        }
    }
    m.spend(12);
    match m.read_u8(t + L::P_KIND) {
        0 => {
            m.spend(BT + 16 + BRA);
            set_bits(m, t + L::FLAGS2, L::FLAGS2_UP | L::FLAGS2_DOWN, false)
        }
        1 => {
            m.spend(BN + 8 + BT + 16 + BRA);
            set_bits(m, t + L::FLAGS2, L::FLAGS2_UP | L::FLAGS2_DOWN, true)
        }
        2 => {
            let up = (m.read_u8(t + L::SEED) as i8) >= 0;
            m.spend(BN + 8 + BN + 8 + BT + 12 + if up { BN + 16 + 16 + BRA } else { BT + 16 + 16 });
            set_bits(m, t + L::FLAGS2, L::FLAGS2_UP, up);
            set_bits(m, t + L::FLAGS2, L::FLAGS2_DOWN, !up);
        }
        _ => {
            m.spend(BN + 8 + BN + 8 + BN + JSR);
            let both = rng::next(m).0 & 1 != 0;
            m.spend(8 + if both { BN + 16 + BRA } else { BT + 16 + BRA });
            set_bits(m, t + L::FLAGS2, L::FLAGS2_UP | L::FLAGS2_DOWN, both);
        }
    }
    thresholds(m, t);
}

/// Approach (`NEAR`) and retreat (`FAR`) thresholds by the distance minus the
/// radius; outside the active area, always retreat.
fn thresholds(m: &mut impl Memory, t: u32) {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, RTS};
    // Inline at the end of `think` (`$056D44`); its `rts` is that of `think`.
    let dist = m.read_u16(t + L::DISTANCE);
    let r = reach(m, t);
    let v = dist.wrapping_sub(r);
    let neg = (v as i16) < 0;
    m.spend(12 + 4 + 12 + 12 + 8 + 8 + 4 + 8 + 4 + if neg { BN + 4 } else { BT });
    let v = if neg { 0 } else { v };
    let big = (v << 2) >= 0x100;
    m.spend(10 + 8 + if big { BN + 4 } else { BT } + 4 + 8 + 12);
    let v = (v << 2).min(0x100);
    m.write_u16(t + L::NEAR, 0x100u16.wrapping_sub(v));
    let v = dist.wrapping_sub(r);
    let neg = (v as i16) < 0;
    m.spend(4 + 4 + 12 + 12 + 8 + 8 + 4 + 8 + 4 + if neg { BN + 4 } else { BT });
    let mut v = if neg { 0u32 } else { u32::from(v) };
    let k = m.read_u8(t + L::P_SHIFT) & 7;
    m.spend(12 + 8 + if k == 0 { BT } else { BN + 6 + 2 * u32::from(k) });
    v <<= k;
    v <<= 1;
    m.spend(8 + 8 + if v >= 0x100 { BN + 4 } else { BT } + 12);
    m.write_u16(t + L::FAR, if v >= 0x100 { 0x100 } else { v as u16 });
    let x = m.read_u16(t + L::X);
    m.spend(12 + 8);
    let out = if (x.wrapping_sub(L::ACTIVE_X.0) as i16) < 0 {
        m.spend(BT);
        true
    } else {
        m.spend(BN + 8);
        let o = (x.wrapping_sub(L::ACTIVE_X.1) as i16) >= 0;
        m.spend(if o { BT } else { BN });
        o
    };
    m.spend(if out { 4 * 12 } else { 0 } + RTS);
    if out {
        m.write_u16(t + L::FAR, 0x100);
        m.write_u16(t + L::NEAR, 0);
        m.write_u16(t + L::PREF_A, 0);
        m.write_u16(t + L::PREF_B, 0);
    }
}

/// At the end of the setup: faces the centre and walks (on the ground) or
/// falls. Original: `Soldier_SpawnDispatch_05752c`.
pub fn dispatch(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20 + 12 + 16);
    let left = (m.read_u16(t + L::X).wrapping_sub(L::CENTER_X) as i16) < 0;
    if taken(m, left, 16) {
        set_bits(m, t + L::FACING, 1, true);
    }
    let ground = m.read_u8(t + L::GROUNDED) != 0;
    m.spend(if ground { 38 } else { 28 });
    branch(m, !ground);
    m.write_u32(t + T::HANDLER, if ground { L::WALK_START } else { L::FALL_START });
    Flow::Return
}

/// Setup of a variant: the common setup, its traits and the dispatch. Original:
/// the stubs of `Soldier_SpawnVariants_057226` (`$057276` … `$0573A2`).
pub fn spawn(m: &mut impl Machine, traits: &[Trait]) -> Flow {
    let t = m.task_register();
    m.spend(18 * (1 + traits.len() as u32) + 10);
    init_common(m, t);
    for &tr in traits {
        publish(m, t, tr);
    }
    dispatch(m)
}

/// Variants with fixed parameters (type 2, surrender 10, aggressiveness `$1E`,
/// retreat 10). Original: `Soldier_SpawnVariants_057226` y `$05724E`.
pub fn spawn_preset(m: &mut impl Machine, traits: &[Trait]) -> Flow {
    let t = m.task_register();
    m.spend(90);
    video::release_task_entries(m, t);
    set_bits(m, t + T::FLAGS, L::FLAGS_PRESET, true);
    for (f, v) in L::PRESET {
        m.write_u8(t + f, v);
    }
    spawn(m, traits)
}

/// Variants that start falling, facing one side (`left`), without the dispatch.
/// Original: `$05736A` / `$057374`.
pub fn spawn_facing(m: &mut impl Machine, left: bool) -> Flow {
    let t = m.task_register();
    m.spend(if left { 16 } else { 26 } + 46);
    set_bits(m, t + L::FACING, 1, left);
    init_common(m, t);
    publish(m, t, Trait::Random);
    Flow::Goto(L::FACE_FALL)
}

// --- Walking (`Soldier_WalkStart_057558` and its loop) ------------------

/// Registers left by the ground probe (the leftovers later looked at by the
/// movement on the ground and the fall).
fn probe_regs(m: &mut impl Machine, f: &collision::Floor, ground: bool) {
    let mut r = m.regs();
    let col = if f.platform.is_some() { 0 } else { f.at.0 & 0xFF00 };
    r.d[3] = (r.d[3] & 0xFFFF_0000) | u32::from(col) | if ground { 0xFF } else { 0 };
    r.d[4] = (r.d[4] & 0xFFFF_0000) | u32::from(f.at.1);
    m.set_regs(r);
}

/// Follows the scene and checks whether he is on ground (C = in the air; leaves
/// `$FF` in `d3` if on ground). Original: `$027F08`.
pub fn probe(m: &mut impl Machine, t: u32) -> collision::Floor {
    // Like `probe_floor` plus the `jsr $02783A` and the write of `d3`.
    m.spend(crate::cycles::JSR + 4);
    platforms::move_with_scene(m, t);
    let r = m.regs();
    let f = collision::probe_floor(m, t, (r.d[3] as u16, r.d[4] as u16));
    probe_regs(m, &f, !f.in_air);
    f
}

/// Runs `step` with the spare gravity (`+$62`) and stores it afterwards.
/// Original: the wrapper of `$028292` / `$028364`.
fn with_alt_gravity<M: Machine>(m: &mut M, t: u32, step: impl FnOnce(&mut M) -> bool) -> bool {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, JSR, RTS};
    let saved = m.read_u16(t + L::GRAVITY_SAVE) == 0xFFFF;
    m.spend(16 + if saved { BT } else { BN + 16 } + 18 + 20 + JSR);
    if !saved {
        m.write_u32(t + L::GRAVITY_SAVE, 0xFFFF_FFFF);
    }
    let g = m.read_u16(t + L::GRAVITY);
    let alt = m.read_u16(t + L::GRAVITY_ALT);
    m.write_u16(t + L::GRAVITY, alt);
    let c = step(m);
    m.spend(if c { BN + 20 + 16 + 20 + BRA } else { BT + 20 + 16 + 20 } + RTS);
    let alt = m.read_u16(t + L::GRAVITY);
    m.write_u16(t + L::GRAVITY_ALT, alt);
    m.write_u16(t + L::GRAVITY, g);
    c
}

/// Step on the ground with the spare gravity. Original: `$028292`.
pub fn move_ground(m: &mut impl Machine, t: u32) -> bool {
    with_alt_gravity(m, t, |m| player_ground::move_ground(m, t))
}

/// Falling step with the spare gravity. Original: `$028364`.
pub fn fall(m: &mut impl Machine, t: u32) -> bool {
    with_alt_gravity(m, t, |m| collision::fall(m, t))
}

/// One frame's physics: on ground walks along it; otherwise, falls (and stays
/// on it on touching ground). Maintains `GROUNDED`. Original:
/// `Soldier_PhysicsStep_056acc`.
pub fn physics(m: &mut impl Machine, t: u32) {
    physics_flag(m, t, L::GROUNDED);
}

/// Like [`physics`], with the "on ground" mark in field `flag`.
pub fn physics_flag(m: &mut impl Machine, t: u32, flag: u32) {
    physics_body(m, t, flag, false);
    m.spend(crate::cycles::RTS);
}

/// Like [`physics_flag`] in the copy that branches with `bne` to the step on
/// the ground (the POW, the Charger). Original: `Pow_Physics_03fece`,
/// `Charger_TrackTarget_0428C6`.
pub fn physics_flag_bne(m: &mut impl Machine, t: u32, flag: u32) {
    physics_body(m, t, flag, true);
    m.spend(crate::cycles::RTS);
}

/// Cost of leaving the on-ground mark after probe `f` (`old` = the previous
/// one). On the ground the original compares the tile type (`d0`) with the
/// mark, but in both cases leaves it at `$FF`.
pub fn latch_cycles(m: &mut impl Memory, f: &collision::Floor, old: u8) {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA};
    let kind = if f.platform.is_some() { crate::layout::slope::PLATFORM_KIND } else { f.tile.kind };
    m.spend(if f.in_air { BN + 12 + BRA } else { BT + 12 + if kind == old { BN + 12 + BRA } else { BT + 12 } });
}

/// Body of the physics (without the `rts`): `bne` = the copy that branches with
/// `bne` to the step on the ground instead of with `beq` to the fall.
pub fn physics_body(m: &mut impl Machine, t: u32, flag: u32, bne: bool) {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, JSR};
    let old = m.read_u8(t + flag);
    m.spend(JSR);
    let f = probe(m, t);
    latch_cycles(m, &f, old);
    m.spend(12);
    m.write_u8(t + flag, if f.in_air { 0 } else { 0xFF });
    if !f.in_air {
        m.spend(if bne { BT } else { BN } + JSR);
        move_ground(m, t);
        if !bne {
            m.spend(BRA);
        }
    } else {
        m.spend(if bne { BN } else { BT } + JSR);
        let landed = fall(m, t);
        m.spend(12 + if bne { BRA } else { 0 });
        m.write_u8(t + flag, if landed { 0xFF } else { 0 });
    }
}

/// X speed in his facing. Original: `Soldier_SetVelXByFacing_056f8a`.
pub fn set_speed(m: &mut impl Memory, t: u32) {
    m.spend(28 + 28);
    let v = m.read_u16(t + L::SPEED);
    let right = m.read_u8(t + L::FACING) & 1 != 0;
    let v = if taken(m, !right, 4) { v.wrapping_neg() } else { v };
    m.write_u16(t + L::VEL_X, v);
}

/// Has his time to leave run out? Original: `Soldier_LeaveTimerExpired_056e36`.
pub fn leave_expired(m: &mut impl Memory, t: u32) -> bool {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, RTS};
    let expired = m.read_u16(t + L::TIMER_LEAVE) == 0;
    m.spend(12 + if expired { BT } else { BN } + 20 + RTS);
    expired
}

/// Position of the entity in world coordinates (Y upwards).
fn world_pos(m: &mut impl Memory, t: u32) -> (u16, u16) {
    let x = m.read_u16(t + L::X).wrapping_add(m.read_u16(L::CAMERA_X));
    let y = L::WORLD_Y.wrapping_sub(m.read_u16(t + L::Y)).wrapping_add(m.read_u16(L::CAMERA_Y));
    (x, y)
}

/// The platform edge of list `list` nearest to (`x`, `y`) (in world
/// coordinates): its entry and the X of its edge. Original: `$07700C`.
pub fn nearest_edge(m: &mut impl Memory, list: u32, x: u16, y: u16) -> Option<(u32, u16)> {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, RTS};
    let mut best: Option<(u32, u16)> = None;
    let mut best_d = 0xFFFFu16;
    let n = m.read_u16(list + L::EDGE_COUNT);
    let mut k = 0u16;
    m.spend(4 + 4 + 4 + 12);
    loop {
        m.spend(12);
        if k >= n {
            m.spend(BT + RTS);
            break;
        }
        let e = list + u32::from(k);
        let dy = m.read_u16(e + 2).wrapping_sub(y);
        m.spend(BN + 14 + 4 + 4 + 14 + 4);
        if dy <= u16::from(m.read_u8(e + 4)) {
            let ex = m.read_u16(e).wrapping_sub(dy >> 3);
            let d = (ex.wrapping_sub(x) as i16).unsigned_abs();
            m.spend(BN + 12 + 4 + 14 + 4 * 7);
            if d < best_d {
                m.spend(BN + 4 + 4 + 18);
                best_d = d;
                best = Some((e, ex));
            } else {
                m.spend(BT);
            }
        } else {
            m.spend(BT);
        }
        m.spend(4 + 10);
        k += L::EDGE_LEN;
    }
    best
}

/// The edge of list `list` with column `col` (the first), if any. Original:
/// `Platform_FindNearestX_07700c__L077056`.
pub fn edge_by_col(m: &mut impl Memory, list: u32, col: u8) -> Option<u32> {
    let e = find_edge(m, list, col);
    // Turns taken before stopping (on the one with the edge, it exits from
    // inside).
    let n = u32::from(m.read_u16(list + L::EDGE_COUNT)).div_ceil(u32::from(L::EDGE_LEN));
    let past = e.map_or(n, |e| (e - list) / u32::from(L::EDGE_LEN));
    m.spend(24 + past * (12 + 8 + 14 + 10 + 14) + 12 + if e.is_some() { 8 + 14 + 8 + 28 } else { 10 } + 16);
    e
}

/// [`edge_by_col`] without counting cycles (for those who only ask whether
/// there is one).
pub fn find_edge(m: &mut impl Memory, list: u32, col: u8) -> Option<u32> {
    let n = m.read_u16(list + L::EDGE_COUNT);
    let mut k = 0u16;
    while k < n {
        let e = list + u32::from(k);
        if m.read_u8(e + 5) == col {
            return Some(e);
        }
        k += L::EDGE_LEN;
    }
    None
}

/// Takes the entity towards the edge of column `col` (from this frame's list)
/// with one step of movement with collision, and leaves the X speed at 0.
/// Returns the screen Y of the foot of the edge + 1 (or `$FFFF` if there is no
/// edge or the entity is more than 8 px above it) and the cell left by the
/// movement (`d3`/`d4`). Original: `Platform_SnapToId_077190`.
pub fn snap_to_edge(m: &mut impl Memory, t: u32, col: u8, at: (u16, u16)) -> (u16, (u16, u16)) {
    let odd = m.read_u8(L::FRAME) & 1;
    let list = L::EDGES[usize::from(odd)];
    m.spend(40);
    taken(m, odd == 0, 20);
    m.spend(22);
    let mut cell = at;
    let edge = edge_by_col(m, list, col);
    branch(m, edge.is_none());
    let Some(e) = edge else {
        m.spend(36);
        motion::on_entity_pos(m, t, |m| {
            let (c, a) = motion::move_e_at(m, t, at);
            cell = a;
            c
        });
        return (0xFFFF, cell);
    };
    // Y of the edge on screen.
    let top = L::WORLD_Y.wrapping_sub(m.read_u16(e + 2).wrapping_sub(m.read_u16(L::CAMERA_Y)));
    let mut foot = u16::from(m.read_u8(e + 4)).wrapping_add(top).wrapping_add(1);
    // Y of the next frame (subpixel of `+$27` + speed + acceleration).
    let next = u16::from(m.read_u8(t + L::SUB_X + 1))
        .wrapping_add(m.read_u16(t + L::VEL_Y))
        .wrapping_add(m.read_u16(t + L::ACC_Y));
    let dy = ((next as i16) >> 8) as u16;
    let dy = dy.wrapping_add(m.read_u16(t + L::Y)).wrapping_sub(top);
    m.spend(168 + 150);
    if taken(m, (dy as i16) < -8, 8) {
        foot = 0xFFFF;
    }
    // X of the edge at the entity's height, on screen.
    let ex = ((dy.wrapping_neg() as i16) >> 3) as u16;
    let ex = ex
        .wrapping_add(m.read_u16(e))
        .wrapping_sub(m.read_u16(L::CAMERA_X))
        .wrapping_sub(m.read_u16(t + L::X));
    m.write_u16(t + L::VEL_X, ex << 8);
    m.write_u16(t + L::ACC_X, 0);
    motion::on_entity_pos(m, t, |m| {
        let (c, a) = motion::move_e_at(m, t, at);
        cell = a;
        c
    });
    m.write_u16(t + L::VEL_X, 0);
    (foot, cell)
}

/// Platform edge crossed this frame: its column and where (1 = below its half,
/// 2 = above). Original: `$0770CC`.
pub fn edge_ahead(m: &mut impl Memory, t: u32) -> Option<(u8, u8)> {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BSR, RTS};
    let odd = m.read_u8(L::FRAME) & 1;
    let list = L::EDGES[usize::from(odd)];
    m.spend(20 + 20 + if odd != 0 { BT } else { BN + 20 } + 12 + 12 + 16 + 8 + 4 + 16 + BSR);
    let (x, y) = world_pos(m, t);
    let near = nearest_edge(m, list, x, y);
    m.spend(4);
    let Some((e, ex)) = near else {
        m.spend(BT + 4 + RTS);
        return None;
    };
    let step = (u16::from(m.read_u8(t + L::SUB_X)).wrapping_add(m.read_u16(t + L::VEL_X)) as i16) >> 8;
    let after = (step as u16).wrapping_add(x).wrapping_sub(ex) as i16 >= 0;
    let before = x.wrapping_sub(ex) as i16 >= 0;
    m.spend(BN + 4 + 12 + 12 + 22 + 4 * 6);
    if after == before {
        m.spend(BT + 4 + RTS);
        return None;
    }
    m.spend(BN + 4 + 4 + 12 + 8 + 4 + 12 + 4 + 4 + 8 + 4 + 12 + RTS);
    let mid = m.read_u16(e + 2).wrapping_sub(u16::from(m.read_u8(e + 4)) >> 1);
    let side = if (y.wrapping_sub(mid) as i16) >= 0 { 1 } else { 2 };
    Some((m.read_u8(e + 5), side))
}

/// If walking forwards and crossing an edge, throws the grenade (from above or
/// below as allowed by `+$13` bits 4/5). Original:
/// `Soldier_ProbeWalkEdge_056fec` / `_Bit5_05702a`.
pub fn walk_edge(m: &mut impl Memory, t: u32) {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JSR, RTS};
    let facing = m.read_u8(t + L::FACING) & 1 != 0;
    let back = (m.read_u16(t + L::VEL_X) as i16) < 0;
    m.spend(16 + 4 + 12 + 4 + 4);
    if facing == back {
        m.spend(BT + RTS);
        return;
    }
    m.spend(BN + JSR);
    let edge = edge_ahead(m, t);
    m.spend(4);
    let Some((col, side)) = edge else {
        m.spend(BT + RTS);
        return;
    };
    m.write_u8(t + L::EDGE_COL, col);
    let f = m.read_u8(t + L::FLAGS2);
    m.spend(BN + 12 + 16 + 4 + 4 + 8);
    if f & L::FLAGS2_UP != 0 && side & 1 != 0 {
        m.spend(BN + 16 + 12 + RTS);
        m.write_u32(t + T::HANDLER, L::GRENADE_HIGH);
    } else {
        let low = f & L::FLAGS2_DOWN != 0 && side & 2 != 0;
        m.spend(BT + 16 + 4 + 4 + 8 + if low { BN + 16 + 12 } else { BT } + RTS);
        if low {
            m.write_u32(t + T::HANDLER, L::GRENADE_LOW);
        }
    }
}

/// Splinter of variant `k`: thrown upwards with random values and falls on
/// reaching the grandparent's Y. Original: `ZoneRing_HitTest_08f2a0`.
pub fn in_zone(m: &mut impl Memory, t: u32) -> bool {
    let (x, y) = world_pos(m, t);
    let end = m.read_u16(L::ZONES + 4);
    let mut k = m.read_u16(L::ZONES);
    m.spend(112);
    loop {
        m.spend(12);
        if branch(m, k == end) {
            m.spend(36);
            return false;
        }
        let z = L::ZONES + 8 + u32::from(k);
        let [x0, y0, x1, y1] = [0, 2, 4, 6].map(|o| m.read_u16(z + o));
        // The four comparisons, up to the first that fails.
        let inside = [x < x0, x > x1, y < y0, y > y1].into_iter().all(|out| {
            m.spend(14);
            !branch(m, out)
        });
        if inside {
            m.spend(36);
            return true;
        }
        k += L::ZONE_LEN;
        m.spend(12 + 10);
        if taken(m, k >= L::ZONES_SIZE, 4) {
            k = 0;
        }
    }
}

/// Does he surrender? If he can, is in the active area, has run out of time,
/// faces the player and is not in a forbidden area; then reloads the timer with
/// the aggressiveness. Original: `Soldier_TestSurrender_056fa0`.
pub fn surrenders(m: &mut impl Memory, t: u32) -> bool {
    // All the exits: `andi`/`ori` of CCR + `rts`.
    const EXIT: u32 = 36;
    let can = m.read_u8(t + L::FLAGS_74) & L::CAN_SURRENDER != 0;
    let x = m.read_u16(t + L::X);
    let timer = m.read_u16(t + L::TIMER_SURRENDER);
    let side = m.read_u8(t + L::FLAGS_72) & L::SIDE != 0;
    m.spend(16);
    for (out, next) in [
        (!can, 20),
        ((x.wrapping_sub(L::ACTIVE_X.0) as i16) < 0, 8),
        ((x.wrapping_sub(L::ACTIVE_X.1) as i16) >= 0, 12),
        (timer != 0, 16),
        (!side, 16),
    ] {
        if branch(m, out) {
            m.spend(EXIT);
            return false;
        }
        m.spend(next);
    }
    let zone = in_zone(m, t);
    if branch(m, zone) {
        m.spend(EXIT);
        return false;
    }
    m.spend(56);
    let a = m.read_u8(t + L::P_AGGRO);
    m.write_u8(t + L::TIMER_SURRENDER + 1, a);
    true
}

/// Does he reach someone in close combat? Tests his attack boxes. Original:
/// `Soldier_TestMeleeRange_0574e8`.
pub fn melee(m: &mut impl Memory, t: u32) -> bool {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JSR, RTS};
    // `andi`/`ori` of CCR + `rts`.
    const EXIT: u32 = 20 + RTS;
    let x = m.read_u16(t + L::X);
    m.spend(12 + 8);
    if (x.wrapping_sub(L::MELEE_X.0) as i16) < 0 {
        m.spend(BT + EXIT);
        return false;
    }
    m.spend(BN + 8);
    if (x.wrapping_sub(L::MELEE_X.1) as i16) >= 0 {
        m.spend(BT + EXIT);
        return false;
    }
    m.spend(BN + 16 + 16 + JSR);
    m.write_u32(t + L::ATTACKS, L::MELEE_ATTACKS);
    slug::clear_flags13(m, t);
    m.spend(JSR);
    slug::clear_flags13(m, t);
    m.spend(JSR);
    hits::run_attack_list(m, t);
    let hit = m.read_u8(t + L::FLAGS2) & L::MELEE_HIT != 0;
    m.spend(16 + if hit { BN } else { BT } + EXIT);
    hit
}

/// If hit (or without a scene), goes to die on the ground or in the air.
/// Original: `HumanProbe_InstallHandler_049fd0`.
pub fn check_death(m: &mut impl Machine, t: u32) {
    check_death_to(m, t, L::DEATH_GROUND);
}

/// Common body of `check_death` and `check_death_b`; `ground` is the death on
/// the ground.
fn check_death_to(m: &mut impl Machine, t: u32, ground: u32) {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, BSR, JSR, RTS};
    let live = m.read_u8(L::HITS_LIVE) != 0;
    // `bsr $049FBA`: without a scene, C = 1; otherwise, `jmp $02870A`.
    m.spend(BSR + 16);
    if live {
        m.spend(BT + 8);
        if fort::hit_side(m, t).is_none() {
            m.spend(BT + RTS);
            return;
        }
    } else {
        m.spend(BN + 20 + RTS);
    }
    m.spend(BN + JSR);
    let r = m.regs();
    let f = collision::probe_floor(m, t, (r.d[3] as u16, r.d[4] as u16));
    m.spend(if f.in_air { BN + 16 + 12 + BRA } else { BT + 16 + 12 } + RTS);
    m.write_u32(t + T::HANDLER, if f.in_air { L::DEATH_AIR } else { ground });
}

/// If he has left the screen, he is removed. Original:
/// `Soldier_DespawnIfOffscreen_056e1e`.
pub fn despawn(m: &mut impl Machine, t: u32) -> Flow {
    despawn_from(m, t, None)
}

/// Like [`despawn`] called with `bsr` from a state: if removed, leaves the
/// return `ret` on the stack like the original.
pub fn despawn_from(m: &mut impl Machine, t: u32, ret: Option<u32>) -> Flow {
    m.spend(36);
    if !items::out_of_view_seen(m, t, Some(L::DESPAWN_MARGINS)) {
        m.spend(crate::cycles::BRANCH_TAKEN + crate::cycles::RTS);
        return Flow::Return;
    }
    m.spend(crate::cycles::BRANCH_NOT_TAKEN + crate::cycles::JMP_ABS);
    match ret {
        Some(then) => Flow::Call { routine: L::TASK_FINISH, then },
        None => tasks::finish(m),
    }
}

/// Is player `target` in the Slug? (and then copies their driver).
fn rides_slug(m: &mut impl Memory, t: u32, target: u32) -> bool {
    // `$02AC0E`: `cmpa.l` with each player and the jump to the common part.
    let p = L::PLAYERS.iter().position(|&p| p == target);
    m.spend(6);
    branch(m, p != Some(0));
    if p != Some(0) {
        m.spend(6);
        branch(m, p != Some(1));
    }
    match p {
        Some(p) => {
            m.spend(14);
            slug_arm::ridden_by(m, t, p)
        }
        None => {
            m.spend(10 + 36);
            false
        }
    }
}

/// Position of anchor `k` of entity `e` (if it has it). Original:
/// `PlayerSlot_AnchorPos_08f738`.
pub fn anchor_pos(m: &mut impl Memory, e: u32, k: u8) -> Option<(u16, u16)> {
    let table = m.read_u32(e + L::SLUG_ANCHORS);
    m.spend(16);
    if branch(m, (table as i32) < 0) {
        m.spend(36);
        return None;
    }
    let a = m.read_u32(table) + u32::from(k) * 4;
    let (dx, dy) = (m.read_u16(a), m.read_u16(a + 2));
    m.spend(78);
    if branch(m, dx | dy == 0) {
        m.spend(36);
        return None;
    }
    let x = dx.wrapping_add(m.read_u16(e + L::X)).wrapping_add(m.read_u16(table + 4));
    let y = dy.wrapping_add(m.read_u16(e + L::Y)).wrapping_add(m.read_u16(table + 6));
    m.spend(84);
    Some((x, y))
}

/// Slug anchors taken or missing (bits 0–2), if player `target` is in it.
/// Original: `PlayerSlot_FindFreeAnchor_08f7ce`.
pub fn taken_anchors(m: &mut impl Memory, t: u32, target: u32) -> Option<u8> {
    m.spend(22);
    let slug = resolve_slug(m, t, target);
    if branch(m, slug.is_none()) {
        m.spend(20);
        return None;
    }
    let s = L::SLUG;
    m.spend(30);
    let mut d = folded_mask(m, s);
    for k in 0..3 {
        m.spend(if k == 0 { 0 } else { 8 });
        let used = d & (1 << k) != 0;
        if !branch(m, used) {
            m.spend(22);
            let missing = anchor_pos(m, s, k).is_none();
            if taken(m, missing, 8) {
                d |= 1 << k;
            }
        }
    }
    m.spend(20);
    Some(d)
}

/// If the target is in the Slug and any of his allowed anchors is free, picks
/// one at random. Original: `Soldier_PickGrabAnchor_056e4a`.
pub fn pick_anchor(m: &mut impl Memory, t: u32) -> Option<u16> {
    // Exit without an anchor: `andi` of CCR + `rts`.
    const EXIT: u32 = 36;
    let allowed = m.read_u8(t + L::FLAGS_74) & L::ANCHOR_MASK;
    let side = m.read_u8(t + L::FLAGS_72) & L::SIDE != 0;
    let target = m.read_u32(t + L::TARGET);
    m.spend(20);
    for (out, next) in [(allowed == 0, 16), (!side, 16), (target == 0, 48)] {
        if branch(m, out) {
            m.spend(EXIT);
            return None;
        }
        m.spend(next);
    }
    let used = taken_anchors(m, t, target).unwrap_or(0xFF);
    let free = !used & allowed;
    if branch(m, free == 0) {
        m.spend(EXIT);
        return None;
    }
    m.spend(12 + 8 + 8);
    for k in 0..3 {
        taken(m, free & (1 << k) != 0, 14);
    }
    m.spend(126);
    // The original stacks them: the last one pushed comes first.
    let list: std::vec::Vec<u16> = (0..3u16).rev().filter(|&k| free & (1 << k) != 0).collect();
    let (i, _) = rng::below(m, list.len() as u16);
    Some(list[usize::from(i)])
}

/// Can he go after the player on foot (not in the Slug)? Original:
/// `Soldier_TestPlayerInSlug_056eda`.
pub fn player_on_foot(m: &mut impl Memory, t: u32) -> bool {
    let allowed = m.read_u8(t + L::FLAGS_74) & L::ANCHOR_MASK;
    let side = m.read_u8(t + L::FLAGS_72) & L::SIDE != 0;
    let target = m.read_u32(t + L::TARGET);
    // Both exits cost 36; each test, whatever leads to the next one.
    m.spend(20 + 36);
    for (out, next) in [(allowed == 0, 16), (!side, 16), (target == 0, 20)] {
        if branch(m, out) {
            return false;
        }
        m.spend(next);
    }
    let rides = rides_slug(m, t, target);
    !branch(m, rides)
}

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Picks between two loops like the original (`beq`; the first ends with an
/// extra `bra`).
fn two_way(m: &mut impl Memory, first: bool, a: u32, b: u32) -> u32 {
    branch(m, !first);
    m.spend(if first { 38 } else { 28 });
    if first { a } else { b }
}

/// The larger of two preferences (`move.w`, `cmp.w`, `bcc`, `move.w`).
fn max_of(m: &mut impl Memory, a: u32, b: u32) -> u16 {
    let (a, b) = (m.read_u16(a), m.read_u16(b));
    m.spend(24);
    taken(m, a < b, 12);
    a.max(b)
}

/// Starts walking the way it faces. Original: `Soldier_WalkStart_057558`.
pub fn walk_start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(142);
    anim::start(m, t, L::WALK_ANIM);
    let v = by_difficulty(m, t, L::WALK_SPEED_TABLE);
    m.write_u16(t + L::SPEED, v);
    set_speed(m, t);
    m.write_u16(t + L::VEL_Y, 0);
    set_handler(m, t, L::WALK_LOOP);
    walk(m)
}

/// Walking: physics and perception; if he can, goes after the Slug or the
/// player; otherwise, rolls to run, flee, brake or jump, and the edges, the
/// retreat, the surrender, the fall and close combat. Original:
/// `Soldier_Walk_Loop_057582`.
pub fn walk(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(54);
    physics(m, t);
    think(m, t);
    let anchor = pick_anchor(m, t).is_some();
    if taken(m, anchor, 38) {
        set_handler(m, t, L::APPROACH_SLUG);
        return approach_slug(m);
    }
    m.spend(18);
    let on_foot = player_on_foot(m, t);
    if taken(m, on_foot, 38) {
        set_handler(m, t, L::APPROACH_PLAYER);
        return approach_player(m);
    }
    m.spend(50);
    anim::step(m, t);
    walk_edge(m, t);
    let side = m.read_u8(t + L::FLAGS_72) & L::SIDE != 0;
    if !branch(m, !side) {
        let a = max_of(m, t + L::FAR, t + L::PREF_A);
        m.spend(12);
        let go = roll_reg(m, 0x100u16.wrapping_sub(a));
        when(m, t, go, L::RUN_TOWARD);
        let n = m.read_u16(t + L::PREF_D);
        let go = roll(m, n);
        when(m, t, go, L::FLEE);
        let n = max_of(m, t + L::PREF_B, t + L::NEAR);
        let go = roll_reg(m, n);
        when(m, t, go, L::BRAKE);
        let n = m.read_u16(t + L::PREF_C);
        let go = roll(m, n);
        when(m, t, go, L::JUMP);
        m.spend(10);
    } else {
        m.spend(12);
        let n = m.read_u16(t + L::FAR);
        let go = roll_reg(m, n);
        when(m, t, go, L::RUN_TOWARD);
    }
    // The `btst`, `jsr` and `tst` before each branch.
    m.spend(16 + 16 + 16 + 16 + 12 + 16);
    let f = m.read_u8(t + L::FLAGS_72);
    let go = f & L::EDGE_SOLID != 0;
    when(m, t, go, L::BRAKE);
    let go = f & L::EDGE_GAP != 0;
    when(m, t, go, L::EDGE_FLEE);
    let go = leave_expired(m, t);
    when(m, t, go, L::LEAVE);
    let go = surrenders(m, t);
    when(m, t, go, L::SURRENDER);
    let go = m.read_u8(t + L::GROUNDED) == 0;
    when(m, t, go, L::AIRBORNE);
    let go = melee(m, t);
    when(m, t, go, L::MELEE);
    tail(m, t, Some(L::AFTER_DESPAWN_WALK))
}

/// Roll to jump by closeness (`NEAR`² / 256), and the other conditions common
/// to both approaches.
fn approach_tail(m: &mut impl Machine, t: u32, leap: u32) {
    m.spend(104 + 16 + 12 + 16 + 16);
    let n = m.read_u16(t + L::NEAR);
    let go = roll_reg(m, square(n));
    when(m, t, go, leap);
    let f = m.read_u8(t + L::FLAGS_72);
    let go = f & L::SIDE == 0;
    when(m, t, go, L::BRAKE);
    let go = m.read_u8(t + L::GROUNDED) == 0;
    when(m, t, go, leap);
    let go = f & L::EDGE_GAP != 0;
    when(m, t, go, L::EDGE_FLEE);
    let go = f & L::EDGE_SOLID != 0;
    when(m, t, go, L::RUN_TOWARD);
}

/// Goes to a free anchor of the Slug and jumps onto it; if there is none left,
/// walks again. Original: `Soldier_GrabApproach_057728`.
pub fn approach_slug(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(70);
    physics(m, t);
    think(m, t);
    anim::step(m, t);
    let anchor = pick_anchor(m, t).is_some();
    if !branch(m, !anchor) {
        approach_tail(m, t, L::LEAP_SLUG);
        m.spend(10);
    } else {
        m.spend(28);
        set_handler(m, t, L::WALK_LOOP);
    }
    tail_jsr(m, t, L::AFTER_DESPAWN_APPROACH_SLUG)
}

/// Goes to the player on foot and jumps on them. Original:
/// `Soldier_SlugApproach_0577bc`.
pub fn approach_player(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    physics(m, t);
    think(m, t);
    anim::step(m, t);
    approach_tail(m, t, L::LEAP_PLAYER);
    tail_jsr(m, t, L::AFTER_DESPAWN_APPROACH_PLAYER)
}

/// No ground under his feet: one of four states at random. Original:
/// `Soldier_AirborneDispatch_057706`.
pub fn airborne(m: &mut impl Machine) -> Flow {
    // With the table's `bra`.
    m.spend(48 + 10);
    let (r, _) = rng::next(m);
    Flow::Goto(L::AIRBORNE_NEXT[usize::from((r & 0xC) >> 2)])
}

// --- States of the soldier (`asm/enemies/soldiers/states_057d04.s`) -----

/// `VEL_X` −= `VEL_X` >> `k` (frenada gradual).
fn damp(m: &mut impl Memory, t: u32, k: u32) {
    let v = m.read_u16(t + L::VEL_X);
    m.write_u16(t + L::VEL_X, v.wrapping_sub(((v as i16) >> k) as u16));
}

/// `n`² / 256 (the original's chained rolls).
fn square(n: u16) -> u16 {
    ((u32::from(n) * u32::from(n)) >> 8) as u16
}

/// Like [`check_death`], with the ground death variant of the fleeing states.
/// Original: `$049FF2`.
pub fn check_death_b(m: &mut impl Machine, t: u32) {
    check_death_to(m, t, L::DEATH_GROUND_B);
}

/// Common end: death and disappearing off screen.
fn tail(m: &mut impl Machine, t: u32, ret: Option<u32>) -> Flow {
    m.spend(16);
    check_death(m, t);
    leave(m, t, ret)
}

/// The `bsr $056E1E` + `rts` (or `bra`, without `ret`) that ends the loops.
fn leave(m: &mut impl Machine, t: u32, ret: Option<u32>) -> Flow {
    m.spend(if ret.is_some() { 18 } else { 10 });
    let flow = despawn_from(m, t, ret);
    if ret.is_some() && matches!(flow, Flow::Return) {
        m.spend(16);
    }
    flow
}

/// Like [`tail`] with `jsr` instead of `bsr`.
fn tail_jsr(m: &mut impl Machine, t: u32, ret: u32) -> Flow {
    m.spend(16 + 16);
    check_death(m, t);
    let flow = despawn_from(m, t, Some(ret));
    if matches!(flow, Flow::Return) {
        m.spend(16);
    }
    flow
}

fn tail_b(m: &mut impl Machine, t: u32, ret: Option<u32>) -> Flow {
    m.spend(16);
    check_death_b(m, t);
    leave(m, t, ret)
}

/// Step without leaving the slope (engine "C") with the spare gravity; `true`
/// if he could not advance. Original: `Entity_ProbeSwapGravity_A_0282d8`.
pub fn move_keep_slope(m: &mut impl Machine, t: u32) -> bool {
    with_alt_gravity(m, t, |m| super::slope::move_c_entity(m, t))
}

/// Step with collision "A" with the spare gravity. Original: `$02831E`.
pub fn move_stop(m: &mut impl Machine, t: u32) -> bool {
    let row = m.regs().d[4] as u16;
    with_alt_gravity(m, t, |m| motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row)))
}

/// Surrender pose by his facing and the target's side. Original:
/// `EntityFrame_FrameSelectByGate3A_057044`.
pub fn pose(m: &mut impl Memory, t: u32, target: u32) {
    let right = m.read_u8(t + L::FACING) & 1;
    let [mid, above, below] = L::POSES[usize::from(right)];
    let y = m.read_u16(t + L::Y);
    // All the exits end in `move.b` + `rts` (28).
    m.spend(16 + 16 + 28);
    branch(m, right != 0);
    m.spend(if right != 0 { 12 } else { 22 });
    let high = y < L::POSE_LOW_Y;
    let p = if !branch(m, high) {
        below
    } else {
        m.spend(4);
        if branch(m, target == 0) {
            mid
        } else {
            m.spend(36);
            let dy = m.read_u16(target + L::Y).wrapping_sub(y) as i16;
            if taken(m, dy > L::POSE_ABOVE, 14) {
                above
            } else {
                m.spend(8);
                if taken(m, dy < L::POSE_BELOW, 4) {
                    below
                } else {
                    mid
                }
            }
        }
    };
    m.write_u8(t + L::POSE, p);
}

/// Running to the player (or fleeing in hops, if he flees). Original:
/// `Soldier_RunToward_05804c`.
pub fn run_toward(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let flees = m.read_u8(t + L::FLAGS_74) & L::FLEES != 0;
    if branch(m, flees) {
        return hop_flee(m);
    }
    m.spend(104);
    anim::start(m, t, L::ANIM_RUN);
    m.write_u16(t + L::SPEED, L::RUN_SPEED);
    set_speed(m, t);
    set_handler(m, t, L::RUN_LOOP);
    run(m)
}

/// Running backwards at the difficulty's speed. Original:
/// `Soldier_RunByTable_058076`.
pub fn run_by_table(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(134);
    anim::start(m, t, L::ANIM_RUN_TABLE);
    let v = by_difficulty(m, t, L::WALK_SPEED_TABLE);
    m.write_u16(t + L::SPEED, v.wrapping_neg());
    set_speed(m, t);
    set_handler(m, t, L::RUN_LOOP);
    run(m)
}

/// Original: `Soldier_Run_Loop_05809e`.
pub fn run(m: &mut impl Machine) -> Flow {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, BSR, JMP_ABS, JSR, RTS};
    // `lea`+`move.l a1,(a6)` of each change of loop.
    const SET: u32 = 16 + 12;
    let t = m.task_register();
    m.spend(BSR);
    physics(m, t);
    m.spend(BSR);
    think(m, t);
    m.spend(12 + 14 + 12 + JSR);
    damp(m, t, 4);
    let done = anim::step(m, t);
    m.spend(if done { BN + SET } else { BT } + BSR);
    if done {
        set_handler(m, t, L::IDLE);
    }
    walk_edge(m, t);
    let n = m.read_u16(t + L::PREF_D);
    let flee = roll(m, n);
    m.spend(if flee { BN + SET } else { BT } + JSR);
    if flee {
        set_handler(m, t, L::FLEE);
    }
    let leave = leave_expired(m, t);
    m.spend(if leave { BN + SET } else { BT } + 12);
    if leave {
        set_handler(m, t, L::LEAVE);
    }
    let air = m.read_u8(t + L::GROUNDED) == 0;
    m.spend(if air { BN + SET } else { BT });
    if air {
        set_handler(m, t, L::FALL_START);
    }
    let n = m.read_u16(t + L::PREF_C);
    let jump = roll(m, n);
    m.spend(if jump { BN + SET } else { BT } + JSR);
    if jump {
        set_handler(m, t, L::JUMP);
    }
    let hit = melee(m, t);
    m.spend(if hit { BN + SET } else { BT } + JSR);
    if hit {
        set_handler(m, t, L::MELEE);
    }
    check_death(m, t);
    // `bra $056E1E`: `lea` + `jsr $05DD56`, and `jmp $518` or `rts`.
    m.spend(BRA + 20 + JSR);
    let gone = items::out_of_view_seen(m, t, Some(L::DESPAWN_MARGINS));
    if !gone {
        m.spend(BT + RTS);
        return Flow::Return;
    }
    m.spend(BN + JMP_ABS);
    tasks::finish(m)
}

/// Does the roll succeed? Both bytes of a random number below `n` (in memory).
/// Counts `jsr $05E9B6`, both comparisons and the stack adjustment, without the
/// final `bcc`.
fn roll(m: &mut impl Memory, n: u16) -> bool {
    roll_cost(m, n, 12)
}

/// [`roll`] with `n` in a register.
fn roll_reg(m: &mut impl Memory, n: u16) -> bool {
    roll_cost(m, n, 4)
}

fn roll_cost(m: &mut impl Memory, n: u16, cmp: u32) -> bool {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JSR};
    m.spend(JSR);
    let (r, _) = rng::next(m);
    let first = (r & 0xFF) < n;
    let both = first && (r >> 8) < n;
    m.spend(10 + 8 + cmp + if first { BN + 8 + cmp } else { BT } + 8);
    both
}

/// Still. Original: `Soldier_Idle_058144`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    // Both of the original's gravity branches use the same animation.
    let g = m.read_u16(t + L::GRAVITY);
    let a = if g == 0 { L::ANIM_IDLE } else { L::ANIM_IDLE_ALT };
    m.spend(12);
    if !branch(m, g != 0) {
        m.spend(46);
    } else {
        // It means to compare the sign of gravity with the side, but `btst`
        // does not touch N and both `spl` give the same: with the `eor.w` only
        // the high bytes the registers came with count.
        let r = m.regs();
        let differ = (r.d[0] ^ r.d[1]) & 0xFF00 != 0;
        m.spend(28);
        let c = if branch(m, differ) { 36 } else { 46 };
        m.spend(c);
    }
    m.spend(52);
    anim::start(m, t, a);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::VEL_Y, 0);
    set_handler(m, t, L::IDLE_LOOP);
    idle_loop(m)
}

/// Chained rolls: each with the square / 256 of the previous one.
fn roll_chain(m: &mut impl Memory, t: u32, mut n: u16, next: &[u32]) {
    for (i, &h) in next.iter().enumerate() {
        if i > 0 {
            m.spend(70 + 22);
            n = square(n);
        }
        let go = roll_reg(m, n);
        when(m, t, go, h);
    }
}

/// Still: rolls to take a step, run, brake, walk, fidget, flee, jump…; the
/// retreat, the surrender, the taunt without a target, close combat and the
/// fall. Original: `Soldier_Idle_058144__L058196`.
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(86);
    physics(m, t);
    think(m, t);
    anim::step(m, t);
    walk_edge(m, t);
    let side = m.read_u8(t + L::FLAGS_72) & L::SIDE != 0;
    if !branch(m, !side) {
        let n = max_of(m, t + L::NEAR, t + L::PREF_B);
        roll_chain(m, t, n, &[L::STEP_LEFT, L::RUN_BY_TABLE, L::BRAKE]);
        let n = max_of(m, t + L::FAR, t + L::PREF_A);
        roll_chain(m, t, n, &[L::STEP_RIGHT, L::WALK_START]);
        m.spend(10);
    } else {
        let n = m.read_u16(t + L::NEAR);
        let go = roll(m, n);
        when(m, t, go, L::WALK_START);
        let n = m.read_u16(t + L::FAR);
        let go = roll(m, n);
        when(m, t, go, L::FIDGET);
    }
    let n = m.read_u16(t + L::PREF_B);
    let go = roll(m, n);
    when(m, t, go, L::BRAKE);
    let n = m.read_u16(t + L::PREF_A);
    let go = roll(m, n);
    when(m, t, go, L::WALK_START);
    m.spend(12);
    let grounded = m.read_u16(t + L::GRAVITY) == 0;
    if !branch(m, !grounded) {
        let n = m.read_u16(t + L::PREF_D);
        let go = roll(m, n);
        when(m, t, go, L::FLEE);
    }
    m.spend(16 + 16 + 16 + 16 + 12);
    let go = leave_expired(m, t);
    when(m, t, go, L::LEAVE);
    let go = surrenders(m, t);
    when(m, t, go, L::SURRENDER);
    let go = m.read_u8(t + L::FLAGS_73) & L::NO_TARGET != 0;
    when(m, t, go, L::TAUNT);
    let n = m.read_u16(t + L::PREF_C);
    let go = roll(m, n);
    when(m, t, go, L::JUMP);
    let go = melee(m, t);
    when(m, t, go, L::MELEE);
    let go = m.read_u8(t + L::GROUNDED) == 0;
    when(m, t, go, L::FALL_START);
    tail(m, t, Some(L::AFTER_DESPAWN_IDLE))
}

/// Fidgets (one time in 16; otherwise, brakes). Original:
/// `Soldier_IdleFidget_0583cc`.
pub fn fidget(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    let (r, _) = rng::next(m);
    if branch(m, r & 0xF != 0) {
        return brake(m);
    }
    m.spend(64);
    anim::start(m, t, L::ANIM_FIDGET);
    set_handler(m, t, L::FIDGET_LOOP);
    fidget_loop(m)
}

/// Original: `Soldier_IdleFidget_0583cc__L0583ec`.
pub fn fidget_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(50);
    platforms::move_with_scene(m, t);
    think(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::IDLE);
    tail(m, t, Some(L::AFTER_DESPAWN_FIDGET))
}

/// Cayendo. Original: `Soldier_Hurt_058412`.
pub fn hurt(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::ANIM_HURT);
    set_handler(m, t, L::HURT_LOOP);
    hurt_loop(m)
}

/// Original: `Soldier_Hurt_Loop_058424`.
pub fn hurt_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(86);
    damp(m, t, 6);
    let landed = fall(m, t);
    m.write_u8(t + L::GROUNDED, if landed { 0xFF } else { 0 });
    let go = landed;
    when(m, t, go, L::LAND);
    anim::step(m, t);
    tail(m, t, Some(L::AFTER_DESPAWN_HURT))
}

/// Hard landing. Original: `Soldier_Hurt_Loop_058424__L058454`.
pub fn land_hard(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(46);
    anim::start(m, t, L::ANIM_LAND_HARD);
    settle(m, t)
}

/// Lands: if arriving faster horizontally than vertically, keeps running.
/// Original: `Soldier_Land_058464`.
pub fn land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let vx = (m.read_u16(t + L::VEL_X) as i16).wrapping_abs() as u16;
    let vy = (m.read_u16(t + L::VEL_Y) as i16).wrapping_abs() as u16;
    let neg = [L::VEL_X, L::VEL_Y].map(|f| (m.read_u16(t + f) as i16) < 0);
    for neg in neg {
        m.spend(12);
        taken(m, neg, 4);
    }
    m.spend(4);
    if branch(m, vy < vx) {
        return run_toward(m);
    }
    m.spend(36);
    anim::start(m, t, L::ANIM_LAND);
    settle(m, t)
}

fn settle(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(40);
    m.write_u16(t + L::VEL_X, 0);
    set_handler(m, t, L::LAND_LOOP);
    land_loop(m)
}

/// Original: `Soldier_Land_058464__L058494`.
pub fn land_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(34);
    physics(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 12) {
        let ground = m.read_u8(t + L::GROUNDED) != 0;
        let h = two_way(m, ground, L::WALK_START, L::FALL_START);
        set_handler(m, t, h);
    }
    tail(m, t, None)
}

/// A step forwards (`back` = backwards). Original: `Soldier_StepRight_0584c4` /
/// `Soldier_StepLeft_058500`.
pub fn step(m: &mut impl Machine, back: bool) -> Flow {
    let t = m.task_register();
    let anims = if back { L::ANIM_STEP_LEFT } else { L::ANIM_STEP_RIGHT };
    let alt = m.read_u16(t + L::GRAVITY) != 0;
    m.spend(12);
    branch(m, alt);
    m.spend(if alt { 36 } else { 46 } + if back { 70 } else { 80 });
    anim::start(m, t, anims[usize::from(alt)]);
    let v = if back { L::STEP_SPEED.wrapping_neg() } else { L::STEP_SPEED };
    m.write_u16(t + L::SPEED, v);
    set_speed(m, t);
    m.write_u16(t + L::VEL_Y, 0);
    set_handler(m, t, L::STEP_LOOP);
    step_loop(m)
}

/// Original: `Soldier_Step_Loop_058538`.
pub fn step_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52 + 18 + 12 + 16 + 16);
    physics(m, t);
    think(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::IDLE);
    walk_edge(m, t);
    let n = m.read_u16(t + L::PREF_C);
    let go = roll(m, n);
    when(m, t, go, L::JUMP);
    let go = m.read_u8(t + L::GROUNDED) == 0;
    when(m, t, go, L::FALL_START);
    let go = surrenders(m, t);
    when(m, t, go, L::SURRENDER);
    let go = melee(m, t);
    when(m, t, go, L::MELEE);
    tail(m, t, None)
}

/// Melee hit. Original: `Soldier_MeleeAttack_0585ae`.
pub fn melee_attack(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(140);
    m.write_u16(t + L::VEL_X, 0);
    anim::start(m, t, L::ANIM_MELEE);
    m.write_u32(t + L::ATTACKS, L::MELEE_BOXES);
    slug::clear_flags13(m, t);
    slug::clear_flags13(m, t);
    set_handler(m, t, L::MELEE_LOOP);
    melee_loop(m)
}

/// Original: `Soldier_MeleeAttack_0585ae__L0585d8`.
pub fn melee_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(34);
    physics(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::IDLE);
    tail(m, t, None)
}

/// Brakes; at the end runs to the player or walks again. Original:
/// `Soldier_Brake_0585f6`.
pub fn brake(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::ANIM_BRAKE);
    set_handler(m, t, L::BRAKE_LOOP);
    brake_loop(m)
}

/// Original: `Soldier_Brake_0585f6__L058608`.
pub fn brake_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(90 + 12);
    think(m, t);
    damp(m, t, 4);
    physics(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 16) {
        let side = m.read_u8(t + L::FLAGS_72) & L::SIDE != 0;
        let h = two_way(m, side, L::RUN_TOWARD, L::WALK_START);
        set_handler(m, t, h);
    }
    let go = m.read_u8(t + L::GROUNDED) == 0;
    when(m, t, go, L::FALL_START);
    tail(m, t, Some(L::AFTER_DESPAWN_BRAKE))
}

/// Stops to taunt. Original: `Soldier_TauntInit_058e08`.
pub fn taunt_init(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36);
    m.write_u16(t + L::TAUNT_LOST, 0);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::VEL_Y, 0);
    taunt(m)
}

/// A random taunt. Original: `Soldier_Taunt_058e14`.
pub fn taunt(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(102);
    let (r, _) = rng::next(m);
    let script = m.read_u32(L::TAUNT_ANIMS + u32::from(r & L::TAUNT_ANIM_MASK));
    anim::start(m, t, script);
    set_handler(m, t, L::TAUNT_LOOP_RUN);
    taunt_loop(m)
}

/// Repeats taunts until he loses the target, has it near or its preference
/// changes: then ends the taunt or brakes. Original:
/// `Soldier_Taunt_058e14+$1E`.
pub fn taunt_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    physics(m, t);
    think(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::TAUNT_LOOP);
    let f73 = m.read_u8(t + L::FLAGS_73);
    m.spend(16);
    if taken(m, f73 & L::NO_TARGET != 0, 22) {
        m.write_u8(t + L::TAUNT_LOST, 1);
    } else {
        m.spend(12 + 12 + 16 + 16);
        let go = m.read_u8(t + L::TAUNT_LOST) != 0;
        when(m, t, go, L::TAUNT_END);
        let n = m.read_u16(t + L::NEAR);
        let near = roll_reg(m, n);
        if taken(m, near, 16) {
            let side = m.read_u8(t + L::FLAGS_72) & L::SIDE != 0;
            let h = two_way(m, side, L::TAUNT_END, L::BRAKE);
            set_handler(m, t, h);
        }
        let go = f73 & L::PREF_BACK != 0;
        when(m, t, go, L::TAUNT_END);
        let go = f73 & L::PREF_FWD != 0;
        when(m, t, go, L::BRAKE);
    }
    tail(m, t, Some(L::AFTER_DESPAWN_TAUNT))
}

/// End of the taunt; then brakes or walks again. Original:
/// `Soldier_TauntEnd_058ed2`.
pub fn taunt_end(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::ANIM_TAUNT_END);
    set_handler(m, t, L::TAUNT_END_LOOP);
    taunt_end_loop(m)
}

/// Original: `Soldier_TauntEnd_058ed2+$12`.
pub fn taunt_end_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(50);
    platforms::move_with_scene(m, t);
    think(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 16) {
        let side = m.read_u8(t + L::FLAGS_72) & L::SIDE != 0;
        let h = two_way(m, side, L::BRAKE, L::WALK_START);
        set_handler(m, t, h);
    }
    tail(m, t, Some(L::AFTER_DESPAWN_TAUNT_END))
}

/// Flees (or in hops, if he is one of the fleeing ones). Original:
/// `Soldier_Flee_058658`.
pub fn flee(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let flees = m.read_u8(t + L::FLAGS_74) & L::FLEES != 0;
    if branch(m, flees) {
        return hop_flee(m);
    }
    m.spend(104);
    anim::start(m, t, L::ANIM_FLEE);
    let v = m.read_u16(t + L::VEL_X);
    m.write_u16(t + L::VEL_X, v.wrapping_add(v));
    m.write_u16(t + L::VEL_Y, 0);
    set_handler(m, t, L::FLEE_LOOP);
    flee_loop(m)
}

/// Original: `Soldier_Flee_058658__L058682`.
pub fn flee_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    damp(m, t, 5);
    physics(m, t);
    think(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 12) {
        let ground = m.read_u8(t + L::GROUNDED) != 0;
        when(m, t, ground, L::FLEE_STOP);
    }
    tail(m, t, Some(L::AFTER_DESPAWN_FLEE))
}

/// Stops fleeing. Original: `Soldier_FleeStop_0586b8`.
pub fn flee_stop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    anim::start(m, t, L::ANIM_FLEE_STOP);
    m.write_u16(t + L::VEL_X, 0);
    set_handler(m, t, L::FLEE_STOP_LOOP);
    flee_stop_loop(m)
}

/// Original: `Soldier_FleeStop_0586b8__L0586ce`.
pub fn flee_stop_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76 + 16);
    physics(m, t);
    think(m, t);
    anim::step(m, t);
    let n = 0x100u16.wrapping_sub(m.read_u16(t + L::PREF_D));
    let go = roll_reg(m, n);
    when(m, t, go, L::STAND);
    let side = m.read_u8(t + L::FLAGS_72) & L::SIDE != 0;
    if !branch(m, !side) {
        let n = m.read_u16(t + L::FAR);
        let go = roll(m, n);
        when(m, t, go, L::RETREAT_TURN);
        m.spend(12);
        let n = m.read_u16(t + L::NEAR);
        let go = roll_reg(m, n);
        when(m, t, go, L::RETREAT);
        m.spend(10);
    } else {
        m.spend(28);
        set_handler(m, t, L::RETREAT);
    }
    m.spend(16 + 16 + 12);
    let go = leave_expired(m, t);
    when(m, t, go, L::SPAWN_STAND);
    let go = surrenders(m, t);
    when(m, t, go, L::SURRENDER_FLEE);
    let go = m.read_u8(t + L::GROUNDED) == 0;
    when(m, t, go, L::FALL_START);
    tail_b(m, t, Some(L::AFTER_DESPAWN_FLEE_STOP))
}

/// Retreat from the turn: the opposite of [`retreat`] (backwards if on the
/// other side). Original: `Soldier_RetreatJmp_05879e`.
pub fn retreat_turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let side = m.read_u8(t + L::FLAGS_72) & L::SIDE != 0;
    m.spend(16);
    branch(m, side);
    m.spend(if side { 0 } else { 10 });
    retreat_start(m, t, side)
}

/// Retreat: forwards (faster if not on the player's side) or backing away.
/// Original: `Soldier_Retreat_0587ac`.
pub fn retreat(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let side = m.read_u8(t + L::FLAGS_72) & L::SIDE != 0;
    m.spend(16);
    branch(m, side);
    retreat_start(m, t, !side)
}

fn retreat_start(m: &mut impl Machine, t: u32, forward: bool) -> Flow {
    anim::start(m, t, L::ANIM_RETREAT);
    let speed = if !forward {
        m.spend(94);
        L::RETREAT_BACK_SPEED
    } else {
        m.spend(56 + 68);
        let side = m.read_u8(t + L::FLAGS_72) & L::SIDE != 0;
        if taken(m, !side, 4) {
            L::RETREAT_SPEED * 2
        } else {
            L::RETREAT_SPEED
        }
    };
    m.write_u16(t + L::SPEED, speed);
    set_speed(m, t);
    set_handler(m, t, L::RETREAT_LOOP);
    retreat_loop(m)
}

/// Retreats without leaving the slope; stops (standing) on a collision, on a
/// change of slope, at random or against a wall; when the animation ends, stops
/// fleeing. Original: `Soldier_Retreat_Loop_058800`.
pub fn retreat_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 58 + 16 + 24 + 16 + 16 + 16 + 12);
    let go = move_keep_slope(m, t);
    when(m, t, go, L::STAND);
    let r = m.regs();
    let f = collision::probe_floor(m, t, (r.d[3] as u16, r.d[4] as u16));
    m.write_u8(t + L::GROUNDED, if f.in_air { 0 } else { 0xFF });
    think(m, t);
    let go = m.read_u16(t + L::GRAVITY) != 0;
    when(m, t, go, L::STAND);
    let go = anim::step(m, t);
    when(m, t, go, L::FLEE_STOP);
    let n = 0x100u16.wrapping_sub(m.read_u16(t + L::PREF_D));
    let go = roll_reg(m, n);
    when(m, t, go, L::STAND);
    let go = m.read_u8(t + L::FLAGS_5A) & L::PROBE_EDGE != 0;
    when(m, t, go, L::STAND);
    let go = leave_expired(m, t);
    when(m, t, go, L::SPAWN_STAND);
    let go = surrenders(m, t);
    when(m, t, go, L::SURRENDER_FLEE);
    let go = m.read_u8(t + L::GROUNDED) == 0;
    when(m, t, go, L::FALL_START);
    tail_b(m, t, Some(L::AFTER_DESPAWN_RETREAT))
}

/// Standing; when the animation ends, walks. Original: `Soldier_Stand_0588ae`.
pub fn stand(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    anim::start(m, t, L::ANIM_STAND);
    m.write_u16(t + L::VEL_X, 0);
    set_handler(m, t, L::STAND_LOOP);
    stand_loop(m)
}

/// Original: `Soldier_Stand_0588ae__L0588c4`.
pub fn stand_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(50 + 12);
    physics(m, t);
    think(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::WALK_START);
    let go = m.read_u8(t + L::GROUNDED) == 0;
    when(m, t, go, L::FALL_START);
    tail(m, t, Some(L::AFTER_DESPAWN_STAND))
}

/// Jumps forwards or backwards by his preferences. Original:
/// `Soldier_Jump_0588f6`.
pub fn jump(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let r = |m: &mut _, f| Memory::read_u16(m, t + f);
    let d = r(m, L::PREF_A).wrapping_add(r(m, L::FAR)).wrapping_sub(r(m, L::PREF_B)).wrapping_sub(r(m, L::NEAR));
    let d = ((d as i16) >> 1) as u16;
    let mask = if m.read_u8(t + L::FACING) & 1 == 0 { 0xFFFF } else { 0 };
    m.write_u16(t + L::VEL_X, d ^ mask);
    let vy = m.read_u16(t + L::PREF_C) << 3;
    m.spend(100);
    let back = (d as i16) < 0;
    let c = if branch(m, back) { 140 } else { 110 };
    m.spend(c);
    if !back {
        anim::start(m, t, L::ANIM_JUMP_FWD);
        m.write_u16(t + L::VEL_Y, vy);
    } else {
        anim::start(m, t, L::ANIM_JUMP_BACK);
        m.write_u16(t + L::VEL_Y, vy);
        m.write_u16(t + L::SPEED, L::BACK_SPEED);
        set_speed(m, t);
    }
    set_handler(m, t, L::HURT_LOOP);
    hurt_loop(m)
}

/// Surrenders (with his substate's animation). Original:
/// `Soldier_Surrender_058968`.
pub fn surrender(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let k = m.read_u8(t + L::SUBSTATE);
    m.spend(40 + 90);
    if !branch(m, k != 3) {
        m.spend(36 + 10);
    } else {
        for v in [1, 2] {
            m.spend(8);
            taken(m, k == v, 20);
        }
    }
    let a = match k {
        3 => {
            let (r, _) = rng::next(m);
            let neg = (r as i16) < 0;
            taken(m, !neg, 20);
            L::ANIM_SURRENDER[if neg { 1 } else { 2 }]
        }
        1 => L::ANIM_SURRENDER[1],
        2 => L::ANIM_SURRENDER[2],
        _ => L::ANIM_SURRENDER[0],
    };
    anim::start(m, t, a);
    let target = m.read_u32(t + L::TARGET);
    pose(m, t, target);
    m.write_u16(t + L::VEL_X, 0);
    set_handler(m, t, L::SURRENDER_LOOP);
    surrender_loop(m)
}

/// Original: `Soldier_Surrender_058968__L0589c8`.
pub fn surrender_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52 + 12);
    surrenders(m, t);
    physics(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::IDLE);
    let go = m.read_u8(t + L::GROUNDED) == 0;
    when(m, t, go, L::FALL_START);
    tail(m, t, None)
}

/// Surrender while fleeing (only substate 0; the others retreat). Original:
/// `Soldier_SurrenderFlee_0589f8`.
pub fn surrender_flee(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    let other = m.read_u8(t + L::SUBSTATE) != 0;
    if branch(m, other) {
        return Flow::Goto(L::RETREAT);
    }
    m.spend(88);
    anim::start(m, t, L::ANIM_SURRENDER_FLEE);
    m.write_u8(t + L::POSE, L::POSE_SURRENDER_FLEE);
    m.write_u16(t + L::VEL_X, 0);
    set_handler(m, t, L::SURRENDER_FLEE_LOOP);
    surrender_flee_loop(m)
}

/// Original: `Soldier_SurrenderFlee_0589f8__L058a20`.
pub fn surrender_flee_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52 + 12);
    surrenders(m, t);
    physics(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::FLEE_STOP);
    let go = m.read_u8(t + L::GROUNDED) == 0;
    when(m, t, go, L::FALL_START);
    tail_b(m, t, None)
}

/// Jumps back on seeing a gap ahead. Original:
/// `Soldier_SurrenderFlee_0589f8__L058a50`.
pub fn edge_flee(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(132);
    anim::start(m, t, L::ANIM_JUMP_FWD);
    let (vx, vy, ay) = L::EDGE_JUMP;
    super::player_death::set_vx_facing(m, t, vx);
    m.write_u16(t + L::VEL_Y, vy);
    m.write_u16(t + L::ACC_Y, ay);
    m.write_u16(t + L::ACC_X, 0);
    set_handler(m, t, L::EDGE_FLEE_LOOP);
    edge_flee_loop(m)
}

/// Original: `Soldier_SurrenderFlee_0589f8__L058a82`.
pub fn edge_flee_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    let landed = move_stop(m, t);
    m.write_u8(t + L::GROUNDED, if landed { 0xFF } else { 0 });
    let go = landed;
    when(m, t, go, L::LAND);
    anim::step(m, t);
    tail(m, t, Some(L::AFTER_DESPAWN_EDGE_FLEE))
}

/// Flees in little hops (if he sees the player; otherwise, brakes). Original:
/// `Soldier_SurrenderFlee_0589f8__L058aa8`.
pub fn hop_flee(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(34);
    think(m, t);
    let side = m.read_u8(t + L::FLAGS_72) & L::SIDE != 0;
    if branch(m, !side) {
        return brake(m);
    }
    m.spend(94);
    m.write_u16(t + L::SPEED, L::HOP_SPEED);
    set_speed(m, t);
    anim::start(m, t, L::ANIM_HOP_FLEE);
    set_handler(m, t, L::HOP_FLEE_LOOP);
    hop_flee_loop(m)
}

/// Original: `Soldier_SurrenderFlee_0589f8__L058ad2`.
pub fn hop_flee_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12 + 34);
    let v = m.read_u16(t + L::VEL_X);
    if taken(m, v != 0, 14 + 12) {
        let d = ((v as i16) >> 4) as u16;
        let d = if taken(m, d == 0, 4) { 1 } else { d };
        m.write_u16(t + L::VEL_X, v.wrapping_sub(d));
    }
    physics(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 20) {
        let grabs = m.read_u8(t + L::FLAGS_74) & L::ANCHOR_MASK != 0;
        let h = two_way(m, grabs, L::STAND, L::SPAWN_STAND);
        set_handler(m, t, h);
    }
    tail(m, t, Some(L::AFTER_DESPAWN_HOP_FLEE))
}

/// Setup of a soldier spawned by the mission: marks, type, ground and (with
/// `active`) the active mode. Original: the prologue of the entries of
/// `Soldier_SpawnVariantTbl_058f1e`.
fn spawn_common(m: &mut impl Machine, t: u32, active: bool) {
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f | L::SPAWNED);
    let f = m.read_u8(t + L::FLAGS_72);
    m.write_u8(t + L::FLAGS_72, if active { f | L::ACTIVE } else { f & !L::ACTIVE });
    m.write_u8(t + L::P_KIND, L::SPAWN_KIND);
    // `scc` after `$027F60`, which always returns with C = 0.
    on_ground(m, t);
    m.write_u8(t + L::GROUNDED, 0xFF);
}

fn set_facing_bit(m: &mut impl Memory, t: u32, on: bool) {
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::FACING, if on { f | 1 } else { f & !1 });
}

/// Spawn variants (`k` = table entry): with or without active mode and in which
/// state they start. Original: `Soldier_SpawnVariantTbl_058f1e` (`$058F1E`,
/// `$058F58`, `$058F82`, `$058FA2`, `$058FC2`, `$058FE2`, `$059002`, `$059022`,
/// `$059042`).
pub fn spawn_variant(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(match k { 0 => 88 + 10, 1 => 102, _ => 82 });
    spawn_common(m, t, k < 5);
    match k {
        0 => {
            // The original only compares the high byte of X.
            let hi = m.read_u8(t + L::X);
            let left = (hi.wrapping_sub(L::CENTER_X as u8) as i8) < 0;
            let c = if branch(m, left) { 16 } else { 26 };
            m.spend(c);
            set_facing_bit(m, t, left);
            spawn_enter(m)
        }
        1 => {
            anim::alloc_entry(m, t, L::GFX);
            spawn_face_target(m)
        }
        2 | 5 => spawn_face_target(m),
        3 | 6 => spawn_stand(m),
        4 | 7 => spawn_stand_still(m),
        _ => spawn_brake(m),
    }
}

/// Faces the centre of the screen and enters. Original:
/// `Soldier_SpawnFaceTarget_059062`.
pub fn spawn_face_target(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36);
    super::sound::play(m, L::SPAWN_SOUND);
    let x = m.read_u16(t + L::X);
    let left = (x.wrapping_sub(L::CENTER_X) as i16) < 0;
    let c = if branch(m, left) { 16 } else { 26 };
    m.spend(c);
    set_facing_bit(m, t, !left);
    spawn_enter(m)
}

/// Entra andando. Original: `Soldier_SpawnEnter_059086`.
pub fn spawn_enter(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let active = m.read_u8(t + L::FLAGS_72) & L::ACTIVE != 0;
    m.spend(16 + 106);
    branch(m, active);
    m.spend(if active { 36 } else { 46 });
    anim::start(m, t, L::ANIM_SPAWN_ENTER[usize::from(active)]);
    let v = by_difficulty(m, t, L::SPAWN_SPEED_TABLE);
    m.write_u16(t + L::SPEED, v);
    set_speed(m, t);
    m.write_u16(t + L::VEL_Y, 0);
    set_handler(m, t, L::SPAWN_ENTER_LOOP);
    spawn_enter_loop(m)
}

/// Original: `Soldier_SpawnEnter_059086+$44`.
pub fn spawn_enter_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(66 + 16 + 12);
    physics(m, t);
    think(m, t);
    anim::step(m, t);
    let f = m.read_u8(t + L::FLAGS_72);
    if !branch(m, f & L::SIDE == 0) {
        let n = m.read_u16(t + L::NEAR);
        let go = roll(m, n);
        when(m, t, go, L::SPAWN_BRAKE);
        m.spend(10);
    } else {
        m.spend(16);
        when(m, t, f & L::EDGE_GAP != 0, L::SPAWN_LEAP);
    }
    let go = f & L::EDGE_SOLID != 0;
    when(m, t, go, L::SPAWN_WAIT);
    let go = m.read_u8(t + L::GROUNDED) == 0;
    when(m, t, go, L::SPAWN_LEAP);
    tail(m, t, Some(L::AFTER_DESPAWN_SPAWN_ENTER))
}

/// Waits before an edge. Original: `Soldier_SpawnWait_059146`.
pub fn spawn_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let side = m.read_u8(t + L::FLAGS_72) & L::SIDE != 0;
    if branch(m, side) {
        return spawn_brake(m);
    }
    m.spend(76);
    m.write_u8(t + L::COUNTER, L::SPAWN_WAIT_FRAMES);
    anim::start(m, t, L::ANIM_SPAWN_WAIT);
    set_handler(m, t, L::SPAWN_WAIT_LOOP);
    spawn_wait_loop(m)
}

/// Original: `Soldier_SpawnWait_059146+$22`.
pub fn spawn_wait_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(66 + 16 + 12 + 12);
    physics(m, t);
    think(m, t);
    anim::step(m, t);
    let f = m.read_u8(t + L::FLAGS_72);
    if taken(m, f & L::SIDE != 0, 16) {
        let seen = m.read_u8(t + L::FLAGS_73) & L::NO_TARGET == 0;
        when(m, t, seen, L::SPAWN_BRAKE);
    }
    let go = f & L::EDGE_SOLID == 0;
    when(m, t, go, L::SPAWN_ENTER);
    let go = m.read_u8(t + L::GROUNDED) == 0;
    when(m, t, go, L::SPAWN_HURT);
    let n = m.read_u8(t + L::COUNTER).wrapping_sub(1);
    m.write_u8(t + L::COUNTER, n);
    let go = n == 0;
    when(m, t, go, L::SPAWN_BRAKE);
    tail(m, t, Some(L::AFTER_DESPAWN_SPAWN_WAIT))
}

/// Standing on appearing. Original: `Soldier_SpawnStand_0591c8`.
pub fn spawn_stand(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(74);
    anim::start(m, t, L::ANIM_SPAWN_STAND[0]);
    set_handler(m, t, L::SPAWN_STAND_LOOP);
    spawn_stand_loop(m)
}

/// Still on appearing. Original: `Soldier_SpawnStand_0591c8__L0591de`.
pub fn spawn_stand_still(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    anim::start(m, t, L::ANIM_SPAWN_STAND[1]);
    m.write_u16(t + L::VEL_X, 0);
    set_handler(m, t, L::SPAWN_STAND_LOOP);
    spawn_stand_loop(m)
}

/// Original: `Soldier_SpawnStand_Loop_0591f4`.
pub fn spawn_stand_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 12);
    physics(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 44) {
        set_handler(m, t, L::SPAWN_BRAKE);
        super::human_death::ring_push(m, t);
    }
    let go = m.read_u8(t + L::GROUNDED) == 0;
    when(m, t, go, L::SPAWN_HURT);
    tail(m, t, Some(L::AFTER_DESPAWN_SPAWN_STAND))
}

/// Brakes and enters again. Original: `Soldier_SpawnBrake_059228`.
pub fn spawn_brake(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::ANIM_SPAWN_BRAKE);
    set_handler(m, t, L::SPAWN_BRAKE_LOOP);
    spawn_brake_loop(m)
}

/// Original: `Soldier_SpawnBrake_059228+$12`.
pub fn spawn_brake_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    physics(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::SPAWN_ENTER);
    tail(m, t, Some(L::AFTER_DESPAWN_SPAWN_BRAKE))
}

/// Jumps forward. Original: `Soldier_SpawnLeap_05925a`.
pub fn spawn_leap(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(132);
    anim::start(m, t, L::ANIM_SPAWN_LEAP);
    let (vx, vy, ay) = L::LEAP_VEL;
    super::player_death::set_vx_facing(m, t, vx);
    m.write_u16(t + L::VEL_Y, vy);
    m.write_u16(t + L::ACC_Y, ay);
    m.write_u16(t + L::ACC_X, 0);
    set_handler(m, t, L::SPAWN_LEAP_LOOP);
    spawn_leap_loop(m)
}

/// Original: `Soldier_SpawnLeap_05925a+$32`.
pub fn spawn_leap_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    let landed = move_stop(m, t);
    m.write_u8(t + L::GROUNDED, if landed { 0xFF } else { 0 });
    let go = landed;
    when(m, t, go, L::SPAWN_RECOVER);
    anim::step(m, t);
    tail(m, t, Some(L::AFTER_DESPAWN_SPAWN_LEAP))
}

/// Falls while braking. Original: `Soldier_SpawnHurt_0592b2`.
pub fn spawn_hurt(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    anim::start(m, t, L::ANIM_SPAWN_HURT);
    m.write_u16(t + L::VEL_Y, 0);
    set_handler(m, t, L::SPAWN_HURT_LOOP);
    spawn_hurt_loop(m)
}

/// Original: `Soldier_SpawnHurt_0592b2+$16`.
pub fn spawn_hurt_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    damp(m, t, 6);
    physics(m, t);
    let go = m.read_u8(t + L::GROUNDED) != 0;
    when(m, t, go, L::SPAWN_RECOVER);
    anim::step(m, t);
    tail(m, t, Some(L::AFTER_DESPAWN_SPAWN_HURT))
}

/// Falling animation by whether he moves faster in X or in Y. Original:
/// `Soldier_PickFallAnim_05740e`.
pub fn pick_fall_anim(m: &mut impl Memory, t: u32) {
    let [vx, vy] = [L::VEL_X, L::VEL_Y].map(|f| {
        let v = m.read_u16(t + f);
        m.spend(12);
        if taken(m, (v as i16) < 0, 4) { v.wrapping_neg() } else { v }
    });
    m.spend(4 + 32);
    let fast_y = vx < vy;
    branch(m, !fast_y);
    m.spend(if fast_y { 30 } else { 20 });
    anim::start(m, t, if fast_y { L::ANIM_FALL_FAST_Y } else { L::ANIM_FALL_FAST_X });
}

/// Recovers on landing. Original: `Soldier_SpawnRecover_0592f6`.
pub fn spawn_recover(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(58);
    pick_fall_anim(m, t);
    m.write_u16(t + L::VEL_X, 0);
    set_handler(m, t, L::SPAWN_RECOVER_LOOP);
    spawn_recover_loop(m)
}

/// Original: `Soldier_SpawnRecover_0592f6+$0E`.
pub fn spawn_recover_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 12);
    physics(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::SPAWN_ENTER);
    let go = m.read_u8(t + L::GROUNDED) == 0;
    when(m, t, go, L::SPAWN_HURT);
    tail(m, t, Some(L::AFTER_DESPAWN_SPAWN_RECOVER))
}

// --- Jumps on the Slug or the player (`helpers_056acc.s`) ---------------

/// X speed in his facing, Y and Y acceleration; no X acceleration.
fn launch(m: &mut impl Machine, t: u32, (vx, vy, ay): (u16, u16, u16)) {
    let v = super::player_death::set_vx_facing(m, t, vx);
    let mut r = m.regs();
    r.d[0] = (r.d[0] & 0xFFFF_0000) | u32::from(v);
    m.set_regs(r);
    m.write_u16(t + L::VEL_X, v);
    m.write_u16(t + L::VEL_Y, vy);
    m.write_u16(t + L::ACC_Y, ay);
    m.write_u16(t + L::ACC_X, 0);
}

/// Step with collision "E" (`$027D50`); `true` if he has touched ground.
fn move_e(m: &mut impl Machine, t: u32) -> bool {
    let mut r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    r.a[5] = crate::layout::collision::SCRATCH_BASE;
    m.set_regs(r);
    motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at))
}

/// Soldier who enters jumping: if the target is on foot jumps to them; if in
/// the Slug, looks for a free anchor. Original: `Soldier_Leap_057880`.
pub fn leap(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(224);
    init_common(m, t);
    for k in [0, 1, 2] {
        publish(m, t, Trait::Anchor(k));
    }
    anim::start(m, t, L::ANIM_HOP);
    launch(m, t, L::HOP_VEL);
    m.write_u16(t + L::VEL_Y, 0);
    think(m, t);
    let on_foot = player_on_foot(m, t);
    if taken(m, on_foot, 46 + 28) {
        anim::start(m, t, L::ANIM_HOP_ON_FOOT);
        set_handler(m, t, L::LEAP_PLAYER_LOOP);
        return leap_player_loop(m);
    }
    leap_arm(m, t)
}

/// Jumps to an anchor of the Slug. Original: `Soldier_Leap_057880__L0578dc`.
pub fn leap_slug(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    anim::start(m, t, L::ANIM_LEAP_SLUG);
    launch(m, t, L::LEAP_SLUG_VEL);
    leap_arm(m, t)
}

/// Prepares the attacks by the target and goes to the jump loop.
fn leap_arm(m: &mut impl Machine, t: u32) -> Flow {
    let target = m.read_u32(t + L::TARGET);
    m.spend(16 + 28);
    if taken(m, target != 0, 8) {
        let second = target != L::PLAYERS[0];
        branch(m, second);
        m.spend(if second { 52 } else { 62 });
        let a = L::LEAP_ATTACKS[usize::from(target != L::PLAYERS[0])];
        m.write_u32(t + L::ATTACKS, a);
        let mut r = m.regs();
        r.a[0] = a;
        m.set_regs(r);
        slug::clear_flags13(m, t);
    }
    set_handler(m, t, L::LEAP_LOOP);
    leap_loop(m)
}

/// In the air; on coming down on the target with a free anchor, grabs on.
/// Original: `Soldier_Leap_057880+$C4`.
pub fn leap_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 34);
    let go = move_e(m, t);
    when(m, t, go, L::LAND);
    anim::step(m, t);
    let anchor = pick_anchor(m, t);
    branch(m, anchor.is_none());
    if let Some(k) = anchor {
        let mut r = m.regs();
        r.d[0] = (r.d[0] & 0xFFFF_0000) | u32::from(k);
        m.set_regs(r);
        m.spend(12);
        let down = (m.read_u16(t + L::VEL_Y) as i16) < 0;
        if taken(m, down, 32) {
            hits::run_attack_list(m, t);
            let hit = m.read_u8(t + L::FLAGS2) & L::ATTACK_HIT != 0;
            if taken(m, hit, 48) {
                let target = m.read_u32(t + L::TARGET);
                let mut r = m.regs();
                r.a[0] = target;
                m.set_regs(r);
                let y = m.read_u16(target + L::Y).wrapping_add(L::GRAB_DY);
                let go = (y.wrapping_sub(m.read_u16(t + L::Y)) as i16) < 0;
                when(m, t, go, L::LEAP_GRAB);
            }
        }
    }
    tail(m, t, None)
}

/// Jumps on the player (on foot) with the momentum set by `+$9D`. Original:
/// `Soldier_Leap_057880__L05799e`.
pub fn leap_player(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52 + 16 + 28);
    anim::start(m, t, L::ANIM_LEAP_PLAYER);
    let k = match m.read_u8(t + L::LEAP_KIND) {
        0xFF => 0,
        1 => 1,
        2 => 2,
        _ => 3,
    };
    // The three chained comparisons.
    for i in 0..3.min(k + 1) {
        m.spend(if i == 0 { 0 } else { 16 });
        branch(m, i != k);
    }
    m.spend(if k == 3 { 68 } else { 78 });
    launch(m, t, L::LEAP_PLAYER_VEL[k]);
    slug::clear_flags13(m, t);
    set_handler(m, t, L::LEAP_PLAYER_LOOP);
    leap_player_loop(m)
}

/// Original: `Soldier_Leap_057880+$1E0`.
pub fn leap_player_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 28 + 16);
    let go = move_e(m, t);
    when(m, t, go, L::LEAP_LAND_HARD);
    anim::step(m, t);
    let down = (m.read_u16(t + L::VEL_Y) as i16) < 0;
    if taken(m, down, 16) {
        hits::run_attack_list(m, t);
    }
    let go = m.read_u8(t + L::FLAGS2) & L::ATTACK_HIT != 0;
    when(m, t, go, L::LEAP_LAND);
    tail(m, t, None)
}

/// Has hit the player: bounces and falls. Original: `Soldier_LeapLand_057a9e`.
pub fn leap_land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    anim::start(m, t, L::ANIM_LEAP_LAND);
    slug::clear_flags13(m, t);
    set_handler(m, t, L::LEAP_LAND_LOOP);
    leap_land_loop(m)
}

/// Original: `Soldier_LeapLand_057a9e+$18`.
pub fn leap_land_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    let landed = move_e(m, t);
    m.write_u8(t + L::GROUNDED, if landed { 0xFF } else { 0 });
    anim::step(m, t);
    let d1 = m.regs().d[1] as u8;
    let (o, a, d1) = hits::run_attack_list_sound(m, t, d1);
    let mut r = m.regs();
    r.d[7] = o as i32 as u32;
    r.a[0] = a;
    r.d[1] = (r.d[1] & 0xFFFF_FF00) | u32::from(d1);
    m.set_regs(r);
    let go = m.read_u8(t + L::GROUNDED) != 0;
    when(m, t, go, L::LEAP_LAND_HARD);
    tail(m, t, None)
}

/// Soldier who enters in one jump and flees over the edge. Original:
/// `Soldier_SpawnJumpIn_05783e`.
pub fn spawn_jump_in(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(190);
    init_common(m, t);
    publish(m, t, Trait::Random);
    anim::start(m, t, L::ANIM_JUMP_IN);
    launch(m, t, L::HOP_VEL);
    m.write_u16(t + L::VEL_Y, 0);
    set_handler(m, t, L::EDGE_FLEE_LOOP);
    edge_flee_loop(m)
}

// ---------------------------------------------------------------------------
// Grabbing the player: grabs on, slides to an anchor of the Slug and holds them
// until the player shakes free or he is thrown off.
// ---------------------------------------------------------------------------

/// If the target is in the Slug, the Slug (what it leaves in `a0`). Original:
/// `PlayerSlot_Resolve_08f7ac`.
pub fn resolve_slug(m: &mut impl Memory, t: u32, target: u32) -> Option<u32> {
    m.spend(4 + 16);
    if branch(m, target == 0) {
        return None;
    }
    m.spend(16);
    let rides = rides_slug(m, t, target);
    branch(m, !rides);
    m.spend(if rides { 30 } else { 4 });
    rides.then_some(L::SLUG)
}

/// What [`resolve_slug`] leaves in `a0`, without counting cycles or copying the
/// driver: for the bridge adapters that also return it.
pub fn resolved(m: &mut impl Memory, target: u32) -> Option<u32> {
    let p = L::PLAYERS.iter().position(|&p| p == target)?;
    slug_arm::is_ridden_by(m, p).then_some(L::SLUG)
}

/// Taken anchors of `e` in both frames, folded into bits 0–3. Original:
/// `PlayerSlot_FoldMask_08f79c`.
pub fn folded_mask(m: &mut impl Memory, e: u32) -> u8 {
    m.spend(62);
    let d = m.read_u8(e + L::SLUG_TAKEN[0]) | m.read_u8(e + L::SLUG_TAKEN[1]);
    d | (d >> 4)
}

/// Position of anchor `k` (0, offset). Original:
/// `Anchor_GetWorldPosOrDefault_08f77a`.
pub fn anchor_or_default(m: &mut impl Memory, e: u32, k: u8) -> Option<(u16, u16)> {
    m.spend(22 + 16);
    let p = anchor_pos(m, e, k);
    branch(m, p.is_none());
    let (x, y) = p?;
    m.spend(4 + 20);
    if !taken(m, k == 0, 16) {
        return Some((x, y));
    }
    Some((x.wrapping_add(L::ANCHOR0_SHIFT.0), y.wrapping_add(L::ANCHOR0_SHIFT.1)))
}

/// Anchor byte of the next frame (`+$96`/`+$97` by parity).
fn next_taken(m: &mut impl Memory, e: u32) -> u32 {
    let p = !m.read_u8(L::FRAME) & 1;
    e + L::SLUG_TAKEN[usize::from(p)]
}

fn set_bit(m: &mut impl Memory, a: u32, bit: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v | (1 << (bit & 7)));
}

/// If the target is in the Slug and anchor `k` is free, its position. Original:
/// `PlayerSlot_TryAnchor_08f82a`.
pub fn try_anchor(m: &mut impl Memory, t: u32, target: u32, k: u8) -> Option<(u16, u16)> {
    m.spend(42);
    let e = resolve_slug(m, t, target);
    branch(m, e.is_some());
    let Some(e) = e else {
        m.spend(30 + 36);
        return None;
    };
    m.spend(46);
    let used = folded_mask(m, e) & (1 << (k & 31)) != 0;
    if branch(m, used) {
        m.spend(36);
        return None;
    }
    m.spend(38);
    anchor_or_default(m, e, k)
}

/// Like [`try_anchor`], also marking it as taken for the next frame. Original:
/// `PlayerSlot_ClaimAnchor_08f85c`.
pub fn claim_anchor(m: &mut impl Memory, t: u32, target: u32, k: u8) -> Option<(u16, u16)> {
    m.spend(58 + 16);
    let p = try_anchor(m, t, target, k);
    branch(m, p.is_none());
    let p = p?;
    m.spend(74);
    let a = next_taken(m, L::SLUG);
    set_bit(m, a, k);
    Some(p)
}

/// If nobody from the other frame has it (bits 4–7), marks anchor `k` and gives
/// its position. Original: `PlayerSlot_ClaimAnchorIfFree_08f884`.
pub fn claim_if_free(m: &mut impl Memory, t: u32, target: u32, k: u8) -> Option<(u16, u16)> {
    m.spend(40);
    let e = resolve_slug(m, t, target);
    branch(m, e.is_none());
    let Some(e) = e else {
        m.spend(36);
        return None;
    };
    m.spend(46);
    let d = (m.read_u8(e + L::SLUG_TAKEN[0]) | m.read_u8(e + L::SLUG_TAKEN[1])) >> 4;
    if branch(m, u32::from(d) & (1 << (k & 31)) != 0) {
        m.spend(36);
        return None;
    }
    m.spend(88);
    let a = next_taken(m, e);
    set_bit(m, a, k);
    anchor_or_default(m, e, k)
}

/// Marks in the Slug that someone is holding the driver (bit 3). Original:
/// `PlayerSlot_SetBit3Cur_08f8c2`.
pub fn mark_held(m: &mut impl Memory, t: u32, target: u32) {
    m.spend(22);
    let e = resolve_slug(m, t, target);
    branch(m, e.is_none());
    if let Some(e) = e {
        m.spend(54 + 16);
        let a = next_taken(m, e);
        set_bit(m, a, L::ANCHOR_BIT_HELD);
    } else {
        m.spend(36);
    }
}

/// The strength of the grab relaxes (1/64 per frame) and rises $100 with each
/// press of the target; `true` if it reaches $B00 (shakes free). Original:
/// `Soldier_GrabStruggleProgress_056f10`.
pub fn grip_struggle(m: &mut impl Memory, t: u32) -> bool {
    // The exit (`andi`/`ori` of CCR + `rts`), always the same.
    m.spend(24 + 16 + 36);
    let g = m.read_u16(t + L::GRIP);
    m.write_u16(t + L::GRIP_PREV, g);
    if taken(m, g != 0, 18 + 12) {
        let d = ((g as i16) >> 6) as u16;
        let d = if taken(m, d == 0, 4) { 1 } else { d };
        m.write_u16(t + L::GRIP, g.wrapping_sub(d));
    }
    let target = m.read_u32(t + L::TARGET);
    if branch(m, target == 0) {
        return false;
    }
    m.spend(48);
    let ctl = m.read_u32(target + L::TARGET_PAD);
    let pad = m.read_u32(ctl + L::PAD_STATE);
    let idle = m.read_u8(pad + L::PAD_PRESSED) == 0;
    if branch(m, idle) {
        return false;
    }
    m.spend(44);
    let g = m.read_u16(t + L::GRIP).wrapping_add(L::GRIP_STEP);
    m.write_u16(t + L::GRIP, g);
    !branch(m, g < L::GRIP_ESCAPE)
}

/// Does he let go? With a strength of $300 or more, or if it has not dropped
/// from a non-zero one. Original: `Soldier_TestGrabBreak_056f64`.
pub fn grip_breaks(m: &mut impl Memory, t: u32) -> bool {
    m.spend(20 + 36);
    let g = m.read_u16(t + L::GRIP);
    if branch(m, g >= L::GRIP_LOOSE) {
        return true;
    }
    m.spend(4);
    if branch(m, g == 0) {
        return false;
    }
    m.spend(12);
    let still = m.read_u16(t + L::GRIP_PREV) == 0;
    branch(m, still)
}

fn copy_layer(m: &mut impl Memory, t: u32, from: u32) {
    let a = (m.read_u16(from + L::ATTR_38) & L::LAYER_KEEP) | L::LAYER;
    m.write_u16(t + L::ATTR_38, a);
}

fn clear_flags2(m: &mut impl Memory, t: u32, bits: u8) {
    let f = m.read_u8(t + L::FLAGS2);
    m.write_u8(t + L::FLAGS2, f & !bits);
}

fn set_flags2(m: &mut impl Memory, t: u32, bits: u8) {
    let f = m.read_u8(t + L::FLAGS2);
    m.write_u8(t + L::FLAGS2, f | bits);
}

fn face_right(m: &mut impl Memory, t: u32, right: bool) {
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::FACING, if right { f | 1 } else { f & !1 });
}

/// End of the grabbing states: if hit by a fatal blow he dies; and is no longer
/// let go. Original: `Soldier_HitCheckTail_057ae4`.
pub fn grab_hit_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16 + 16);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 16 + 16) {
        let death = m.read_u8(t + L::HIT_KIND) == L::HIT_KIND_DEATH;
        if taken(m, death, 16) {
            check_death(m, t);
        }
        clear_flags2(m, t, L::FLAGS2_FREE);
    }
    Flow::Return
}

/// Grabs onto the target: script, box, no attacks; with no free anchor, is
/// thrown off. Original: `Soldier_GrabLatch_057b06`.
pub fn grab_latch(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(166);
    anim::start(m, t, L::ANIM_LATCH);
    m.write_u32(t + L::GRAB_BOX, L::GRAB_BOX_SCRIPT);
    clear_flags2(m, t, L::FLAGS2_FREE);
    m.write_u32(t + L::ATTACKS, L::NO_ATTACKS);
    slug::clear_flags13(m, t);
    m.write_u16(t + L::GRIP, 0);
    let anchor = pick_anchor(m, t).is_some();
    if !branch(m, anchor) {
        m.spend(10);
        return thrown_b(m);
    }
    m.spend(116);
    let target = m.read_u32(t + L::TARGET);
    for (k, &o) in L::GRAB_OFS.iter().enumerate() {
        let off = [L::X, L::Y][k];
        let d = m.read_u16(t + off).wrapping_sub(m.read_u16(target + off));
        m.write_u16(t + o, d);
    }
    set_handler(m, t, L::LATCH_LOOP);
    grab_latch_loop(m)
}

/// Stuck to the target (picks an anchor again every frame, like the original);
/// when the script ends, slides to the anchor. Original:
/// `Soldier_GrabLatch_057b06+$60`.
pub fn grab_latch_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(18 + 144 + 8);
    let go = pick_anchor(m, t).is_none();
    when(m, t, go, L::THROWN_B);
    let target = m.read_u32(t + L::TARGET);
    copy_layer(m, t, target);
    for (k, &o) in L::GRAB_OFS.iter().enumerate() {
        let off = [L::X, L::Y][k];
        let v = m.read_u16(target + off).wrapping_add(m.read_u16(t + o));
        m.write_u16(t + off, v);
    }
    let go = anim::step(m, t);
    when(m, t, go, L::SLIDE);
    grab_hit_tail(m, t)
}

/// Picks an anchor and slides to it. Original:
/// `Soldier_GrabSlideToAnchor_057bb4`.
pub fn grab_slide(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(70);
    anim::start(m, t, L::ANIM_SLIDE);
    face_right(m, t, false);
    let k = pick_anchor(m, t);
    branch(m, k.is_none());
    let Some(k) = k else {
        return thrown_b(m);
    };
    m.spend(44);
    m.write_u8(t + L::GRAB_ANCHOR, k as u8);
    let target = m.read_u32(t + L::TARGET);
    let at = try_anchor(m, t, target, k as u8);
    branch(m, at.is_none());
    let Some((ax, ay)) = at else {
        return thrown_b(m);
    };
    m.spend(84);
    let dx = m.read_u16(t + L::X).wrapping_sub(ax);
    let dy = m.read_u16(t + L::Y).wrapping_sub(ay);
    m.write_u16(t + L::GRAB_OFS[0], dx);
    m.write_u16(t + L::GRAB_OFS[1], dy);
    set_handler(m, t, L::SLIDE_LOOP);
    grab_slide_loop(m)
}

/// Brings the offset closer to 0 (1/32 per frame, at least 1) and on arrival
/// holds from that anchor. Original: `Soldier_GrabSlideToAnchor_057bb4+$46`.
pub fn grab_slide_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    for &o in &L::GRAB_OFS {
        let v = m.read_u16(t + o);
        m.spend(12);
        if taken(m, v != 0, 16 + 12) {
            let d = ((v as i16) >> 5) as u16;
            let d = if taken(m, d == 0, 4) { 1 } else { d };
            m.write_u16(t + o, v.wrapping_sub(d));
        }
    }
    let k = m.read_u8(t + L::GRAB_ANCHOR);
    let target = m.read_u32(t + L::TARGET);
    m.spend(44 + 40 + 8);
    let at = try_anchor(m, t, target, k);
    branch(m, at.is_some());
    m.spend(if at.is_some() { 88 } else { 38 });
    match at {
        None => set_handler(m, t, L::THROWN_B),
        Some((x, y)) => {
            let x = x.wrapping_add(m.read_u16(t + L::GRAB_OFS[0]));
            let y = y.wrapping_add(m.read_u16(t + L::GRAB_OFS[1]));
            m.write_u16(t + L::X, x);
            m.write_u16(t + L::Y, y);
            // `a0` is already the Slug (left so by `$08F7AC`).
            copy_layer(m, t, L::SLUG);
        }
    }
    anim::step(m, t);
    let there = m.read_u16(t + L::GRAB_OFS[0]) | m.read_u16(t + L::GRAB_OFS[1]) == 0;
    if taken(m, there, 48 + 8 + 8) {
        set_handler(m, t, L::THROWN_B);
        let k = m.read_u8(t + L::GRAB_ANCHOR);
        for (i, h) in L::GRAB.into_iter().enumerate() {
            when(m, t, usize::from(k) == i, h);
        }
    }
    grab_hit_tail(m, t)
}

/// Still aiming? Only if it tracks the target and the angle is between 1 and
/// 12. Original: `Bazooka_AimDone_06b6cc` (C = yes).
fn grab_hold(m: &mut impl Machine, t: u32) {
    m.spend(16);
    let live = m.read_u8(L::HITS_LIVE) != 0;
    if !branch(m, live) {
        m.spend(60);
        set_flags2(m, t, L::FLAGS2_FREE);
        set_handler(m, t, L::THROWN_A);
        return;
    }
    let k = m.read_u8(t + L::GRAB_ANCHOR);
    let target = m.read_u32(t + L::TARGET);
    m.spend(44 + 18 + 16);
    let at = claim_if_free(m, t, target, k);
    branch(m, at.is_none());
    m.spend(if at.is_some() { 74 } else { 28 });
    match at {
        Some((x, y)) => {
            m.write_u16(t + L::X, x);
            m.write_u16(t + L::Y, y);
            copy_layer(m, t, L::SLUG);
        }
        None => set_handler(m, t, L::THROWN_B),
    }
    let go = grip_struggle(m, t);
    when(m, t, go, L::THROWN_A);
}

/// Holds from anchor `k` (0, 1 or 2) if he can take it. Original:
/// `Soldier_GrabPlayer_057d04` (and its entries `$6A`, `$106`).
pub fn grab_player(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    face_right(m, t, false);
    let target = m.read_u32(t + L::TARGET);
    m.spend(52);
    let none = claim_anchor(m, t, target, k as u8).is_none();
    if branch(m, none) {
        return thrown_b(m);
    }
    if k == 2 {
        m.spend(12);
        m.write_u8(t + L::PULLS, 0);
    }
    grab_start(m, k)
}

/// Script and loop of the grab from anchor `k` (comes back here after shaking
/// free). Original: `Soldier_GrabPlayer_057d04+$18`, `+$82`,
/// `Soldier_GrabStruggle_057e26`.
pub fn grab_start(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    match k {
        0 => {
            m.spend(76);
            anim::start(m, t, L::ANIM_GRAB[0]);
            m.write_u8(t + L::GRAB_MARK, 0);
        }
        1 => {
            video::release_task_entries(m, t);
            anim::start(m, t, L::ANIM_GRAB[1]);
            let i = usize::from(m.read_u32(t + L::TARGET) != L::PLAYERS[0]);
            let (gfx, attacks) = L::GRAB1_BY_PLAYER[i];
            m.spend(76 + if i == 0 { 82 } else { 72 } + 28);
            branch(m, i != 0);
            anim::alloc_entry(m, t, gfx);
            m.write_u32(t + L::ATTACKS, attacks);
            slug::clear_flags13(m, t);
        }
        _ => {
            m.spend(96);
            anim::start(m, t, L::ANIM_GRAB[2]);
            clear_flags2(m, t, L::FLAGS2_FREE | L::FLAGS2_BIT0);
        }
    }
    set_handler(m, t, L::GRAB_LOOP[k]);
    grab_loop(m, k)
}

/// Loop of the grab from anchor `k`. Original: `Soldier_GrabPlayer_057d04+$2E`,
/// `+$E0`, `Soldier_GrabStruggle_057e26+$1E`.
pub fn grab_loop(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    // With the `jmp` to the end.
    m.spend(8);
    if k == 2 {
        m.spend(50 + 16);
        grab_hold(m, t);
        anim::step(m, t);
        let go = grip_breaks(m, t);
        when(m, t, go, L::BREAK[2]);
        let hit = fort::hit_side(m, t).is_some();
        if taken(m, hit, 16) {
            let pull = m.read_u8(t + L::HIT_KIND) == L::HIT_KIND_PULL;
            when(m, t, pull, L::PULL);
        }
        return grab_hit_tail(m, t);
    }
    m.spend(34 + 16);
    grab_hold(m, t);
    let go = grip_breaks(m, t);
    when(m, t, go, L::BREAK[k]);
    let done = anim::step(m, t);
    when(m, t, done, L::THROWN_B);
    if k == 0 {
        m.spend(12);
        let mark = m.read_u8(t + L::GRAB_MARK) != 0;
        if taken(m, mark, 36) {
            let target = m.read_u32(t + L::TARGET);
            mark_held(m, t, target);
        }
    }
    grab_hit_tail(m, t)
}

/// A tug by the player: on the third lets go and is thrown off. Original:
/// `Soldier_GrabStruggleNext_057e7a`.
pub fn grab_pull(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let n = m.read_u8(t + L::PULLS).wrapping_add(1);
    m.write_u8(t + L::PULLS, n);
    m.spend(40);
    if taken(m, n >= L::PULLS_MAX, 26) {
        set_flags2(m, t, L::FLAGS2_FREE);
        return thrown_a(m);
    }
    m.spend(96);
    clear_flags2(m, t, L::FLAGS2_FREE | L::FLAGS2_BIT0);
    anim::start(m, t, L::ANIM_PULL);
    set_handler(m, t, L::PULL_LOOP);
    grab_pull_loop(m)
}

/// Original: `Soldier_GrabStruggleNext_057e7a+$3C`.
pub fn grab_pull_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(34 + 8);
    grab_hold(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::GRAB_HOLD[2]);
    grab_hit_tail(m, t)
}

/// The player shakes free from anchor `k`: records where to go back to, and the
/// script. Original: `Soldier_GrabBreakA_057ece`, `Soldier_GrabBreakB_057ee2`,
/// `Soldier_GrabBreakC_057ef6`.
pub fn grab_break(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 2 { 32 } else { 42 });
    m.write_u32(t + L::BREAK_RESUME, L::GRAB_HOLD[k]);
    m.write_u32(t + L::BREAK_SCRIPT, L::ANIM_BREAK[k]);
    grab_break_run(m)
}

/// Original: `Soldier_GrabBreak_057f06`.
pub fn grab_break_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    let s = m.read_u32(t + L::BREAK_SCRIPT);
    anim::start(m, t, s);
    set_handler(m, t, L::BREAK_LOOP);
    grab_break_loop(m)
}

/// When the script ends: if still loose, again; otherwise, holds again. A tug
/// takes him to the tug state. Original: `Soldier_GrabBreak_057f06+$10`.
pub fn grab_break_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(34 + 16 + 8);
    grab_hold(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 18) {
        let loose = grip_breaks(m, t);
        branch(m, !loose);
        if loose {
            m.spend(38);
            set_handler(m, t, L::BREAK_RUN);
        } else {
            m.spend(24);
            let h = m.read_u32(t + L::BREAK_RESUME);
            set_handler(m, t, h);
        }
    }
    let go = fort::hit_side(m, t).is_some();
    when(m, t, go, L::PULL);
    grab_hit_tail(m, t)
}

/// Faces the target (right if it is to his right or on top).
fn face_target(m: &mut impl Memory, t: u32) {
    let target = m.read_u32(t + L::TARGET);
    let d = m.read_u16(target + L::X).wrapping_sub(m.read_u16(t + L::X));
    let right = (d as i16) >= 0;
    let c = if branch(m, right) { 16 } else { 26 };
    m.spend(c);
    face_right(m, t, right);
}

fn launch_from(m: &mut impl Memory, t: u32, (vx, vy, ay): (u16, u16, u16)) {
    super::player_death::set_vx_facing(m, t, vx);
    m.write_u16(t + L::VEL_Y, vy);
    m.write_u16(t + L::ACC_Y, ay);
    m.write_u16(t + L::ACC_X, 0);
}

/// He is shaken off (or beaten): thrown backwards, and on landing stays
/// standing. Original: `Soldier_GrabThrownA_057f4e`.
pub fn thrown_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76 + 96);
    anim::start(m, t, L::ANIM_THROWN_A);
    face_target(m, t);
    launch_from(m, t, L::THROWN_A_VEL);
    set_handler(m, t, L::THROWN_A_LOOP);
    thrown_a_loop(m)
}

/// Original: `Soldier_GrabThrownA_057f4e+$52`.
pub fn thrown_a_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    let landed = move_stop(m, t);
    m.write_u8(t + L::GROUNDED, if landed { 0xFF } else { 0 });
    let go = landed;
    when(m, t, go, L::STAND);
    anim::step(m, t);
    tail(m, t, Some(L::AFTER_DESPAWN_THROWN_A))
}

/// Cannot grab on: no attacks, is thrown off, and lands. Original:
/// `Soldier_GrabThrownB_057fc6`.
pub fn thrown_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88 + 132);
    m.write_u32(t + L::ATTACKS, L::NO_ATTACKS);
    slug::clear_flags13(m, t);
    face_target(m, t);
    anim::start(m, t, L::ANIM_THROWN_B);
    launch_from(m, t, L::THROWN_B_VEL);
    set_handler(m, t, L::THROWN_B_LOOP);
    thrown_b_loop(m)
}

/// Original: `Soldier_GrabThrownB_057fc6+$60`.
pub fn thrown_b_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    let landed = move_stop(m, t);
    m.write_u8(t + L::GROUNDED, if landed { 0xFF } else { 0 });
    let go = landed;
    when(m, t, go, L::LAND);
    anim::step(m, t);
    tail(m, t, Some(L::AFTER_DESPAWN_THROWN_B))
}

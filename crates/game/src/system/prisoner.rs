//! Rescuable prisoner (POW), the tied bearded man who gives an item when
//! rescued. Three families: the one who wanders (looks for the player, turns,
//! steps aside or waits; when touched he turns to them, salutes, gives the item
//! and goes), the one already free (comes out walking or jumping, says thanks
//! and leaves) and the one tied to a post or hanging (swings, struggles and
//! gets free when the rope is hit). Plus their effects: the spark when hit, the
//! sprite that goes with the salute and the thrown item.
//!
//! Original: `asm/pow/prisoner_0478fc.s` ($0478FC–$048A3C) and
//! `asm/pow/helpers_048a44.s` ($048A44–$049470).
//!
//! Many helpers of the original leave in `a0` the player they looked at and the
//! following ones use it without loading it again; here `a0` is kept in the
//! machine's registers just like in the original.

use crate::cycles::branch;
use super::{anim, banner, collision, explosion, fort, hits, human_death, items, manual_icons, motion, pickup, platforms};
use super::{player_death, player_ground, rng, slug, soldier, sound, tasks, trig, video};
use crate::layout::{collision as C, prisoner as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// `jsr` to the check (already done: `go`), branch and, if due, change of
/// routine to `h`.
fn when(m: &mut impl Memory, t: u32, go: bool, h: u32) {
    m.spend(16);
    if !branch(m, !go) {
        m.spend(28);
        set_handler(m, t, h);
    }
}

fn a0(m: &mut impl Machine) -> u32 {
    m.regs().a[0]
}

fn set_a0(m: &mut impl Machine, v: u32) {
    let mut r = m.regs();
    r.a[0] = v;
    m.set_regs(r);
}

fn at(m: &mut impl Machine) -> (u16, u16) {
    let r = m.regs();
    (r.d[3] as u16, r.d[4] as u16)
}

fn x(m: &mut impl Memory, t: u32) -> i16 {
    m.read_u16(t + L::X) as i16
}

fn facing_right(m: &mut impl Memory, t: u32) -> bool {
    m.read_u8(t + L::FACING) & 1 != 0
}

fn add8(m: &mut impl Memory, a: u32, v: u8) -> u8 {
    let n = m.read_u8(a).wrapping_add(v);
    m.write_u8(a, n);
    n
}

fn add16(m: &mut impl Memory, a: u32, v: u16) -> u16 {
    let n = m.read_u16(a).wrapping_add(v);
    m.write_u16(a, n);
    n
}

/// Sprite priority: `ATTR` = (`ATTR` & `$FFE3`) | `p`.
fn set_priority(m: &mut impl Memory, t: u32, p: u16) {
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | p);
}

fn difficulty(m: &mut impl Memory, t: u32, table: u32) -> u16 {
    soldier::by_difficulty(m, t, table)
}

// ---------------------------------------------------------------------------
// ROM routines only used by the prisoner.
// ---------------------------------------------------------------------------

/// Angle (1/256 of a turn) from `t` to `p`. Like the original, leaves the
/// exponent table in `a0` if it had to use it. Original: `$05E070` (with
/// `Atan2_Angle256_05e018`).
fn angle_to(m: &mut impl Machine, t: u32, p: u32) -> u8 {
    m.spend(80);
    let dx = m.read_u16(p + L::X).wrapping_sub(m.read_u16(t + L::X));
    let dy = m.read_u16(p + L::Y).wrapping_sub(m.read_u16(t + L::Y));
    let fold = |v: u16| {
        let h = (v as i16) >> 1;
        (h as u8) ^ if h < 0 { 0xFF } else { 0 }
    };
    if fold(dx).min(fold(dy)) != 0 {
        set_a0(m, L::ATAN_EXP);
    }
    banner::atan2(m, dx, dy)
}

/// Has it lost player `p` (no longer playing, or not a player)? Leaves their
/// task in `a0` (or `NIL`). Original: `$05E338` (C = lost).
fn target_lost(m: &mut impl Machine, p: u32) -> bool {
    m.spend(16);
    let k = if branch(m, p == L::PLAYER_ENTITIES[0]) {
        0
    } else {
        m.spend(12);
        if branch(m, p != L::PLAYER_ENTITIES[1]) {
            m.spend(36);
            return true;
        }
        1
    };
    m.spend(16);
    let task = tasks::player_task_if_alive(m, k);
    // `$05E42A`: with an active player it also checks bit 0 of `+$6B` (only
    // changes `d0`, unused here).
    m.spend(16 + 36);
    if !branch(m, task.is_none()) {
        m.spend(16);
        let t = m.task_register();
        let clear = m.read_u8(t + L::FLAGS6B) & 1 == 0;
        let skip = branch(m, clear);
        m.spend(if skip { 4 } else { 14 });
    }
    branch(m, task.is_none());
    m.spend(36);
    set_a0(m, task.unwrap_or(L::NIL));
    task.is_none()
}

/// Is player `p` to the left of `t` facing left, or to the right facing right?
/// Original: `$05E618` (C = yes).
fn facing_target(m: &mut impl Memory, t: u32, p: u32) -> bool {
    let d = m.read_u16(t + L::X).wrapping_sub(m.read_u16(p + L::X)) as i16;
    m.spend(40 + 8 + 36);
    let right = facing_right(m, t);
    branch(m, right);
    branch(m, if right { d > 0 } else { d < 0 })
}

/// Is `p` a riding / ready player (bit 6 of `+$8D`)? Original:
/// `Player_IsSlotRidingReady_032de0`.
fn player_ready(m: &mut impl Memory, p: u32) -> bool {
    m.spend(6 + 36);
    if !branch(m, p == L::PLAYER_ENTITIES[0]) {
        m.spend(6);
        if branch(m, p != L::PLAYER_ENTITIES[1]) {
            return false;
        }
    }
    let ready = m.read_u8(p + L::PLAYER_FLAGS) & L::PLAYER_READY != 0;
    m.spend(16);
    !branch(m, !ready)
}

/// Has the parent task died? Original: `$05E45A` (C = yes).
pub fn parent_dead(m: &mut impl Memory, t: u32) -> bool {
    let p = m.read_u32(t + T::OWNER);
    let h = m.read_u32(p);
    m.spend(16 + 36);
    L::DEAD_HANDLERS.into_iter().any(|d| {
        m.spend(16);
        branch(m, h == d)
    })
}

/// Placed where the parent is: position, depth, flip and attributes. Original:
/// `$05E506`.
pub fn follow_parent(m: &mut impl Machine, t: u32) -> u32 {
    m.spend(152);
    let p = m.read_u32(t + T::OWNER);
    for f in [L::X, L::Y] {
        let v = m.read_u16(p + f);
        m.write_u16(t + f, v);
    }
    for f in L::SPRITE_Z.into_iter().chain([L::FACING]) {
        let v = m.read_u8(p + f);
        m.write_u8(t + f, v);
    }
    let v = m.read_u16(p + L::ATTR);
    m.write_u16(t + L::ATTR, v);
    set_a0(m, p);
    p
}

/// Nearest player in X (in `a0`; if none, 2). Original: `$05E0D4` (C =
/// none).
fn nearest(m: &mut impl Machine, t: u32) -> Option<u32> {
    let p = pickup::nearest_player_x(m, t);
    set_a0(m, p.unwrap_or(L::PLAYER_ENTITIES[1]));
    p
}

/// Player inside box `bbox` (in `a0`; if none, 2). Original: `$05E086` (C =
/// none).
fn player_in_box(m: &mut impl Machine, t: u32, bbox: u32) -> Option<u32> {
    let p = pickup::player_in_box(m, t, bbox);
    set_a0(m, p.unwrap_or(L::PLAYER_ENTITIES[1]));
    p
}

/// A random active player as target. Original: `$05E1EA`.
fn retarget_random(m: &mut impl Machine, t: u32) {
    m.spend(32);
    let p = tasks::pick_random_alive(m).1;
    set_a0(m, p);
    m.write_u32(t + L::TARGET, p);
}

/// Target = the nearest player. `$05E0D4` and `move.l a0,+$94`.
fn target_nearest(m: &mut impl Machine, t: u32) {
    nearest(m, t);
    let p = a0(m);
    m.write_u32(t + L::TARGET, p);
}

// ---------------------------------------------------------------------------
// Movement and ground probing.
// ---------------------------------------------------------------------------

/// Ground probe leaving the registers like the original (`$027EBA`). Returns
/// whether it is airborne.
pub(crate) fn probe(m: &mut impl Machine, t: u32) -> bool {
    let mut r = m.regs();
    let f = collision::probe_floor(m, t, (r.d[3] as u16, r.d[4] as u16));
    r.a[1] = f.hit.unwrap_or(f.record);
    r.d[3] = (r.d[3] & 0xFFFF_0000) | u32::from(f.at.0);
    r.d[4] = (r.d[4] & 0xFFFF_0000) | u32::from(f.at.1);
    m.set_regs(r);
    f.in_air
}

pub(crate) fn move_ground(m: &mut impl Machine, t: u32) {
    let mut r = m.regs();
    r.a[5] = C::SCRATCH_BASE;
    m.set_regs(r);
    player_ground::move_ground(m, t);
}

/// Follows the scene and, off the ground, falls. Original:
/// `Pow_ScrollAndProbe_048fb0`.
fn scroll_and_probe(m: &mut impl Machine, t: u32) {
    m.spend(32 + 36);
    platforms::move_with_scene(m, t);
    let air = probe(m, t);
    if !branch(m, !air) {
        m.spend(16);
        collision::fall(m, t);
    }
}

/// Follows the scene and walks on the ground or falls. Original:
/// `Pow_ScrollProbeOrFall_048f2e`.
fn scroll_walk(m: &mut impl Machine, t: u32) {
    m.spend(32 + 36);
    platforms::move_with_scene(m, t);
    let air = probe(m, t);
    if branch(m, !air) {
        m.spend(16);
        move_ground(m, t);
    } else {
        m.spend(26);
        collision::fall(m, t);
    }
}

/// Step with collision (`$027CEE`).
fn move_probe(m: &mut impl Machine, t: u32) -> bool {
    let at = at(m);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at))
}

/// Step that stops on touching ground (`$027BC8`).
fn move_stop(m: &mut impl Machine, t: u32) -> bool {
    let row = at(m).1;
    motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row))
}

/// "Hit taken": it actually checks whether he is in the air (and if not, clears
/// `+$75`). Original: `Pow_HitReceivedCheck_04932c`.
fn hit_received(m: &mut impl Machine, t: u32) -> bool {
    m.spend(16);
    let air = probe(m, t);
    if !branch(m, !air) {
        m.spend(36);
        return true;
    }
    m.spend(48);
    m.write_u8(t + L::AIR, 0);
    false
}

/// Running speed in his facing, and its sprite. Original:
/// `Pow_SetRunVelAndSprite_048f04`.
fn set_run_vel(m: &mut impl Memory, t: u32) {
    let s = m.read_u16(t + L::SPEED);
    m.spend(32 + 106);
    let right = facing_right(m, t);
    if !branch(m, right) {
        m.spend(4);
    }
    let v = if right { s } else { s.wrapping_neg() };
    m.write_u16(t + L::VEL_X, v);
    let k = u32::from((s >> 7) & 0xC);
    let sp = m.read_u32(L::RUN_SPRITES + k);
    m.write_u32(t + L::SPRITE_DATA, sp);
}

/// Preparation of the loose prisoner: still, facing the centre, graphics, box,
/// sprite, wait and priority. Original: `Pow_FreeInit_048ea6`.
fn free_init(m: &mut impl Machine, t: u32) {
    manual_icons::stop_motion(m, t);
    m.spend(32 + 180);
    let x = x(m, t);
    if !branch(m, x > L::LEFT_HALF) {
        m.spend(16);
        let f = m.read_u8(t + L::FACING);
        m.write_u8(t + L::FACING, f | 1);
    }
    human_death::alloc_regs(m, t, L::GFX);
    m.write_u16(t + L::HP, 1);
    m.write_u32(t + L::HITBOX, L::BODY);
    m.write_u32(t + L::SPRITE_DATA, L::STILL_SPRITE);
    let w = difficulty(m, t, L::WAIT_TIME);
    m.write_u16(t + L::TIMER, w);
    anim::set_attr(m, t, L::ATTR_BASE);
    set_priority(m, t, L::PRIORITY);
}

// ---------------------------------------------------------------------------
// Decisions (they all return what the original leaves in C).
// ---------------------------------------------------------------------------

/// Original: `Pow_AbsDistX_049388`.
fn abs_dx(m: &mut impl Memory, t: u32, p: u32) -> i16 {
    let d = m.read_u16(t + L::X).wrapping_sub(m.read_u16(p + L::X)) as i16;
    m.spend(32 + 16);
    if !branch(m, d >= 0) {
        m.spend(4);
    }
    d.wrapping_abs()
}

/// Is `p` far vertically (more than $18 below or $10 above)? Original:
/// `Pow_TargetYNear_04939c` / `Pow_TargetYNearB_0493c0`.
fn y_far(m: &mut impl Memory, t: u32, p: u32) -> bool {
    let d = m.read_u16(p + L::Y).wrapping_sub(m.read_u16(t + L::Y)) as i16;
    m.spend(32 + 36);
    branch(m, d > L::NEAR_Y.1) || {
        m.spend(8);
        branch(m, d < L::NEAR_Y.0)
    }
}

/// Is the target in the variant's box (`+$99`)? Original:
/// `Pow_TargetInBox_049128`.
fn target_in_box(m: &mut impl Machine, t: u32) -> bool {
    m.spend(136);
    let k = u32::from(m.read_u8(t + L::BOX) & 3);
    let bbox = m.read_u32(L::BOXES + k * 4);
    let p = m.read_u32(t + L::TARGET);
    let mut r = m.regs();
    r.a[0] = p;
    r.a[1] = bbox;
    m.set_regs(r);
    pickup::in_box(m, t, p, bbox)
}

/// Is the angle to the target exactly a multiple of the mask? Original:
/// `Pow_TargetAngleInMask_04914c`.
fn angle_in_mask(m: &mut impl Machine, t: u32) -> bool {
    let p = m.read_u32(t + L::TARGET);
    set_a0(m, p);
    let a = angle_to(m, t, p);
    let d1 = a.wrapping_add(m.read_u8(t + L::ITEM_STEP)) & m.read_u8(t + L::ITEM_MASK);
    m.spend(64 + 36);
    !branch(m, d1 != a)
}

/// Is the target within reach? Original: `Pow_TargetInReach_0490fa`.
fn target_in_reach(m: &mut impl Machine, t: u32) -> bool {
    m.spend(16 + 36);
    let none = nearest(m, t).is_none();
    if branch(m, none) {
        return true;
    }
    m.spend(16);
    let inside = target_in_box(m, t);
    if branch(m, !inside) {
        return false;
    }
    m.spend(16);
    let p = a0(m);
    let far = y_far(m, t, p);
    if branch(m, !far) {
        return true;
    }
    m.spend(16);
    let hit = angle_in_mask(m, t);
    !branch(m, !hit)
}

/// Is the target outside the box and more than $C0 away in X? Original:
/// `Pow_TargetFarX_049172`.
fn target_far_x(m: &mut impl Machine, t: u32) -> bool {
    m.spend(16 + 36);
    let inside = target_in_box(m, t);
    if branch(m, inside) {
        return false;
    }
    let p = m.read_u32(t + L::TARGET);
    set_a0(m, p);
    m.spend(40);
    let d = abs_dx(m, t, p);
    branch(m, d > L::FAR_X)
}

/// Distance `k` from the variant's table (`+$9A`).
fn range(m: &mut impl Memory, t: u32, k: u32) -> i16 {
    let v = u32::from(m.read_u8(t + L::RANGE_SET) & 3) * 8;
    m.read_u16(L::RANGES + v + k * 2) as i16
}

/// Player near (box, height and distance `k` from the table).
fn player_close(m: &mut impl Machine, t: u32, k: u32, check_y: bool) -> bool {
    m.spend(36 + 36);
    let p = player_in_box(m, t, L::BOX_NEAR);
    branch(m, p.is_none());
    let Some(p) = p else {
        return false;
    };
    if check_y {
        m.spend(16);
        let far = y_far(m, t, p);
        if branch(m, far) {
            return false;
        }
    }
    m.spend(82);
    let d = abs_dx(m, t, p);
    let r = range(m, t, k);
    !branch(m, d >= r)
}

/// Original: `Pow_ShouldRunAway_049196`.
fn should_run_away(m: &mut impl Machine, t: u32) -> bool {
    m.spend(16);
    let edge = at_screen_edge(m, t);
    if branch(m, edge) {
        m.spend(36);
        return false;
    }
    player_close(m, t, 0, true)
}

/// Original: `Pow_ShouldWait_0491de`.
fn should_wait(m: &mut impl Machine, t: u32) -> bool {
    player_close(m, t, 1, true)
}

/// Original: `Pow_TargetNearX_04921e`.
fn target_near_x(m: &mut impl Machine, t: u32) -> bool {
    player_close(m, t, 2, false)
}

/// Counts until he may turn and then checks whether he must. Original:
/// `Pow_TurnTimerAndCheck_049256`.
fn turn_timer(m: &mut impl Machine, t: u32) -> bool {
    m.spend(28);
    let n = add8(m, t + L::TURN_WAIT, 1) as i8;
    if branch(m, n < L::TURN_DELAY) {
        m.spend(36);
        return false;
    }
    m.write_u8(t + L::TURN_WAIT, L::TURN_DELAY as u8);
    m.spend(12);
    should_turn(m, t)
}

/// Original: `Pow_ShouldTurn_04926a`.
fn should_turn(m: &mut impl Machine, t: u32) -> bool {
    // With a player in box A he does not turn; in B, he does.
    m.spend(36 + 36);
    let a = player_in_box(m, t, L::BOX_TURN_A).is_some();
    if branch(m, a) {
        return false;
    }
    m.spend(36);
    let b = player_in_box(m, t, L::BOX_TURN_B).is_some();
    if branch(m, b) {
        return true;
    }
    let p = m.read_u32(t + L::TARGET);
    set_a0(m, p);
    m.spend(32);
    let facing = facing_target(m, t, p);
    !branch(m, !facing)
}

/// Is there a player at his height within `d` in X? Original:
/// `Pow_TargetWithin30_0492a4` / `Pow_TargetWithin60_0492ce`.
fn target_within(m: &mut impl Machine, t: u32, d: i16) -> bool {
    m.spend(16 + 36);
    let p = nearest(m, t);
    branch(m, p.is_none());
    let Some(p) = p else {
        return false;
    };
    m.spend(16);
    let far = y_far(m, t, p);
    if branch(m, far) {
        return false;
    }
    m.spend(24);
    let dx = abs_dx(m, t, p);
    !branch(m, dx > d)
}

/// Is he at an edge of the screen facing outwards? Original:
/// `Pow_AtScreenEdge_0492f8`.
fn at_screen_edge(m: &mut impl Memory, t: u32) -> bool {
    let x = x(m, t);
    let right = m.read_u8(t + L::LOOK) & 1 != 0;
    m.spend(16 + 36);
    if !branch(m, x > L::EDGE_X.0) {
        m.spend(16);
        if branch(m, !right) {
            return true;
        }
    }
    m.spend(16);
    if branch(m, x < L::EDGE_X.1) {
        return false;
    }
    m.spend(16);
    branch(m, right)
}

/// Has he been stuck against a wall? Original: `Pow_BlockedTimer_049346`.
fn blocked(m: &mut impl Memory, t: u32) -> bool {
    let wall = m.read_u8(t + L::FLAGS3) & L::BLOCKED_BIT != 0;
    m.spend(16);
    if !branch(m, !wall) {
        m.spend(28);
        let n = add8(m, t + L::BLOCKED, 1) as i8;
        if !branch(m, n < L::BLOCK_DELAY) {
            m.spend(36);
            return true;
        }
    }
    m.spend(48);
    m.write_u8(t + L::BLOCKED, 0);
    false
}

/// If he has lost the target, picks another. Original:
/// `Pow_RetargetIfLost_04936e`.
fn retarget_if_lost(m: &mut impl Machine, t: u32) {
    let p = m.read_u32(t + L::TARGET);
    set_a0(m, p);
    m.spend(32 + 16);
    let lost = target_lost(m, p);
    if !branch(m, !lost) {
        retarget_random(m, t);
    }
}

/// Waiting animation (0 = none, 1, 2). Original:
/// `Pow_PickIdleSpriteIdx_048fcc`.
fn pick_idle(m: &mut impl Machine, t: u32) -> u16 {
    m.spend(16 + 20);
    let reach = target_in_reach(m, t);
    if branch(m, reach) {
        return 0;
    }
    m.spend(16);
    let round = m.read_u8(t + L::ITEM_MASK) == L::ROUND_MASK;
    if branch(m, round) {
        return 1;
    }
    m.spend(16);
    let inside = target_in_box(m, t);
    if branch(m, !inside) {
        return 1;
    }
    m.spend(56);
    angle_in_mask(m, t);
    let even = rng::next(m).0 & 1 == 0;
    if branch(m, even) {
        1
    } else {
        m.spend(10);
        2
    }
}

/// Can he be rescued yet? Original: `Pow_CanBeRescued_049010`.
fn can_be_rescued(m: &mut impl Machine, t: u32) -> bool {
    m.spend(16 + 36);
    let turns = m.read_u8(t + L::TURNS) as i8;
    if !branch(m, turns > L::MAX_TURNS) {
        let up = timer_up(m, t);
        if !up {
            return false;
        }
        m.write_u16(t + L::TIMER, 0);
        m.spend(28);
        let inside = target_in_box(m, t);
        if branch(m, !inside) {
            return false;
        }
    }
    m.spend(12);
    let walks = m.read_u8(t + L::WALKS) != 0;
    if branch(m, !walks) {
        return true;
    }
    let p = a0(m);
    m.spend(16);
    let far = y_far(m, t, p);
    if branch(m, !far) {
        return true;
    }
    m.spend(16);
    let hit = angle_in_mask(m, t);
    !branch(m, !hit)
}

/// Tied: turns little by little to the target; C once facing it and the wait is
/// over. Original: `Pow_TiedTurnTowardTarget_049054` y
/// `Pow_TiedTurnStep_0490e2`.
fn tied_turn(m: &mut impl Machine, t: u32) -> bool {
    let p = m.read_u32(t + L::TARGET);
    set_a0(m, p);
    let a = angle_to(m, t, p);
    let d0 = ((u16::from(a) + 8) >> 4) & 0xF;
    let steps = m.read_u16(t + L::STEPS);
    m.spend(62 + 36);
    let goal = if branch(m, d0 == 0) {
        m.spend(4);
        Err(16)
    } else {
        m.spend(8);
        if !branch(m, d0 >= 4) {
            m.spend(16);
            Ok(1)
        } else {
            m.spend(8);
            if !branch(m, d0 >= 8) {
                m.spend(12);
                Ok(-1)
            } else {
                Err((d0 - 8) * 2)
            }
        }
    };
    let dir: i16 = goal.unwrap_or_else(|goal| {
        let dir = cmp_steps(goal, steps);
        m.spend(16);
        if !branch(m, dir == 0) {
            let up = branch(m, dir > 0);
            m.spend(if up { 20 } else { 16 });
        }
        dir
    });
    match dir {
        0 => {
            let up = timer_up(m, t);
            if !up {
                return false;
            }
            m.spend(48 - 36);
            m.write_u16(t + L::TIMER, 0);
            true
        }
        d => {
            // Already at the limit on that side.
            if branch(m, steps == if d > 0 { L::TURN_FULL } else { 0 }) {
                return false;
            }
            m.spend(10 + 24);
            let n = m.read_u8(L::FRAME_COUNTER);
            if !branch(m, n & 3 != 0) {
                m.spend(12);
                add16(m, t + L::STEPS, d as u16);
            }
            false
        }
    }
}

/// Step towards `goal` from `steps`: 0 = already there, 1 = up, -1 = down.
fn cmp_steps(goal: u16, steps: u16) -> i16 {
    match (goal as i16).cmp(&(steps as i16)) {
        core::cmp::Ordering::Equal => 0,
        core::cmp::Ordering::Greater => 1,
        core::cmp::Ordering::Less => -1,
    }
}

/// Swing of the tied one: angle `+$7F` (2 at a time), pendulum speed, step with
/// collision and, on the post, whether on firm ground (otherwise, whether on
/// ground). Original: `Pow_TiedSwingStep_048f54` (C = pisa).
fn swing(m: &mut impl Machine, t: u32) -> bool {
    let a = m.read_u8(t + L::SWING).wrapping_sub(L::SWING_STEP);
    m.write_u8(t + L::SWING, a);
    let (d1, d2) = trig::polar(m, u16::from(a), L::SWING_RADIUS);
    let vx = (d1 as u16).wrapping_add(m.read_u16(t + L::SWING_X));
    m.write_u16(t + L::VEL_X, vx);
    let mut d2 = (d2 as u16 as i16) >> 1;
    m.spend(92 + 60);
    if !branch(m, d2 <= 0) {
        m.spend(4);
        d2 = -d2;
    }
    let vy = (d2 as u16).wrapping_add(L::SWING_LIFT).wrapping_sub(m.read_u16(t + L::SWING_Y));
    m.write_u16(t + L::VEL_Y, vy);
    move_probe(m, t);
    let pole = m.read_u8(t + L::ON_POLE) != 0;
    m.spend(52);
    if !branch(m, !pole) {
        let at = at(m);
        ground_fx_on(m, t, at)
    } else {
        !probe(m, t)
    }
}

fn ground_fx_on(m: &mut impl Machine, t: u32, at: (u16, u16)) -> bool {
    super::ground_fx::solid_at_feet(m, t, at).0
}

// ---------------------------------------------------------------------------
// Common ends of every frame.
// ---------------------------------------------------------------------------

/// Spark of the hit above the prisoner (at `dy` pixels).
fn spawn_burst(m: &mut impl Machine, t: u32, dy: u16) -> u32 {
    let c = tasks::spawn(m, L::BURST, t);
    anim::copy_sprite_pos(m, t, c);
    add16(m, c + L::Y, dy);
    c
}

/// Common end: target, wait, hit (spark and death) and removal out of view.
/// Original: `Pow_TiedFreed_0489c6__L0489f8` (`free` =
/// `Pow_FreeStateTail_048a44`, with the spark lower and the other death).
fn tail_with(m: &mut impl Machine, t: u32, free: bool) -> Flow {
    // With the `bra` of whoever arrives.
    m.spend(10 + 44);
    retarget_if_lost(m, t);
    add16(m, t + L::TIMER, 0xFFFF);
    let hit = fort::hit_side(m, t).is_some();
    if !branch(m, !hit) {
        m.spend(80);
        if free {
            spawn_burst(m, t, L::BURST_DY_FREE);
            soldier::check_death_b(m, t);
        } else {
            spawn_burst(m, t, L::BURST_DY);
            soldier::check_death(m, t);
        }
    }
    m.spend(24);
    let go = items::out_of_view(m, t, Some(L::MARGINS));
    when(m, t, go, L::GONE);
    m.spend(16);
    Flow::Return
}

fn tail(m: &mut impl Machine, t: u32) -> Flow {
    tail_with(m, t, false)
}

fn free_tail(m: &mut impl Machine, t: u32) -> Flow {
    tail_with(m, t, true)
}

/// End of the tied states: the spark leaves with part of the attacker's speed;
/// goes if it leaves by its side or out of view. Original:
/// `Pow_TiedStateTail_048a90`.
fn tied_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(10 + 44);
    retarget_if_lost(m, t);
    add16(m, t + L::TIMER, 0xFFFF);
    let hit = fort::hit_side(m, t).is_some();
    if !branch(m, !hit) {
        m.spend(146);
        let c = spawn_burst(m, t, L::BURST_DY);
        let by = m.read_u32(t + L::ATTACKER);
        let v = (m.read_u16(by + L::VEL_X) as i16) >> 4;
        m.write_u16(c + L::VEL_X, v as u16);
        soldier::check_death(m, t);
        m.write_u8(t + L::TIED_PHASE, 2);
    }
    let x = x(m, t);
    let right = m.read_u8(t + L::SIDE) as i8 >= 0;
    m.spend(16);
    if branch(m, right) {
        when(m, t, x >= L::TIED_EDGE.1, L::GONE);
    } else {
        when(m, t, x <= L::TIED_EDGE.0, L::GONE);
        m.spend(10);
    }
    m.spend(24);
    let go = items::out_of_view(m, t, Some(L::TIED_MARGINS));
    when(m, t, go, L::GONE);
    m.spend(16);
    Flow::Return
}

/// Original: `JmpToScheduler_048b1e`.
pub fn gone(m: &mut impl Machine) -> Flow {
    m.spend(8);
    tasks::finish(m)
}

/// Removes its children and itself. Original: `Jsr5B6ThenJmpScheduler_048b26`.
pub fn gone_all(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

// ---------------------------------------------------------------------------
// States of the wandering one.
// ---------------------------------------------------------------------------

/// Starts a state: script and loop routine.
fn enter(m: &mut impl Memory, t: u32, script: u32, lp: u32) {
    anim::start(m, t, script);
    set_handler(m, t, lp);
}

fn vel0(m: &mut impl Memory, t: u32) {
    m.write_u16(t + L::VEL_X, 0);
}

fn halve_vel(m: &mut impl Memory, t: u32) {
    let v = (m.read_u16(t + L::VEL_X) as i16) >> 1;
    m.write_u16(t + L::VEL_X, v as u16);
}

fn in_rescue_x(m: &mut impl Memory, t: u32) -> bool {
    let x = x(m, t);
    m.spend(16);
    !branch(m, x < L::RESCUE_X.0) && {
        m.spend(16);
        !branch(m, x > L::RESCUE_X.1)
    }
}

fn timer_up(m: &mut impl Memory, t: u32) -> bool {
    let n = m.read_u16(t + L::TIMER) as i16;
    m.spend(16);
    !branch(m, n > 0)
}

/// Subtracts one repetition; `true` if none are left.
fn last_repeat(m: &mut impl Memory, t: u32) -> bool {
    // With the change of routine before it.
    m.spend(56);
    let n = add8(m, t + L::REPEATS, 0xFF) as i8;
    !branch(m, n > 0)
}

/// If in the air goes to `h` (the original's "hit").
fn hurt_to(m: &mut impl Machine, t: u32, h: u32) {
    let go = hit_received(m, t);
    when(m, t, go, h);
}

fn set_speed(m: &mut impl Machine, t: u32, table: u32) {
    let v = difficulty(m, t, table);
    m.write_u16(t + L::SPEED, v);
    set_run_vel(m, t);
}

fn set_look(m: &mut impl Memory, t: u32, flip: bool) {
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::LOOK, if flip { f ^ 1 } else { f });
}

// --- Appearance -----------------------------------------------------------

/// Spawn entries by template (`k` = 0..7): mask and step of the item and how he
/// starts. Original: `Pow_SpawnVariantTbl_0478fc` + `k`·$10.
pub fn spawn(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(34 + if k == 6 { 100 } else if k < 3 { 16 } else { 0 });
    let (mask, step) = L::ITEM_SETS[k];
    m.write_u8(t + L::ITEM_MASK, mask);
    m.write_u8(t + L::ITEM_STEP, step);
    match k {
        0..=2 => {
            collision::snap_to_ground(m, t);
            start_roaming(m, t)
        }
        3..=5 => {
            m.spend(22);
            spawn_intro(m, t, 0)
        }
        6 => {
            m.write_u8(t + L::HURTABLE, 0);
            m.write_u8(t + L::FREED, 1);
            collision::snap_to_ground(m, t);
            free_init(m, t);
            target_nearest(m, t);
            first_state(m, t)
        }
        _ => {
            m.spend(12);
            spawn_intro(m, t, 1)
        }
    }
}

/// Starts over (after getting free from the post). Original:
/// `Pow_SpawnInit_04797c`.
pub fn spawn_init(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(50);
    video::release_task_entries(m, t);
    m.write_u8(t + L::ITEM_MASK, L::DEFAULT_ITEM.0);
    m.write_u8(t + L::ITEM_STEP, L::DEFAULT_ITEM.1);
    start_roaming(m, t)
}

/// Original: `Pow_SpawnInit_04797c__L047998`.
fn start_roaming(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(84);
    m.write_u8(t + L::HURTABLE, 0);
    m.write_u8(t + L::FREED, 0);
    free_init(m, t);
    target_nearest(m, t);
    first_state(m, t)
}

fn first_state(m: &mut impl Machine, t: u32) -> Flow {
    let walks = m.read_u8(t + L::WALKS) != 0;
    if branch(m, !walks) {
        idle(m)
    } else {
        m.spend(10);
        walk(m)
    }
}

/// With an entrance animation. Original: `Pow_SpawnInit_04797c__L0479e4` /
/// `__L0479ec`.
fn spawn_intro(m: &mut impl Machine, t: u32, freed: u8) -> Flow {
    m.spend(140);
    m.write_u8(t + L::FREED, freed);
    m.write_u8(t + L::HURTABLE, 0);
    collision::snap_to_ground(m, t);
    free_init(m, t);
    target_nearest(m, t);
    enter(m, t, L::S_SPAWN, L::SPAWN_LOOP);
    spawn_loop(m)
}

/// Original: `Pow_SpawnInit_04797c+$A0`.
pub fn spawn_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    scroll_and_probe(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::IDLE);
    hurt_to(m, t, L::HURT);
    tail(m, t)
}

// --- Wandering -------------------------------------------------------------

/// Another random target, and waits. Original: `Pow_RetargetPlayer_047a42`.
pub fn retarget(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    retarget_random(m, t);
    idle(m)
}

/// Original: `Pow_Idle_047a4c`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    vel0(m, t);
    set_look(m, t, true);
    enter(m, t, L::S_IDLE, L::IDLE_LOOP);
    idle_loop(m)
}

/// Original: `Pow_Idle_047a4c+$22`.
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    scroll_and_probe(m, t);
    anim::step(m, t);
    let walks = m.read_u8(t + L::WALKS) != 0;
    if !branch(m, !walks) {
        m.spend(32);
        let p = m.read_u32(t + L::TARGET);
        set_a0(m, p);
        let lost = target_lost(m, p);
        if branch(m, lost) {
            retarget_random(m, t);
        } else {
            m.spend(56 + 10);
            let k = pick_idle(m, t);
            tasks::goto_by_table(m, t, L::IDLE_CHOICES, k, None);
            let go = target_far_x(m, t);
            when(m, t, go, L::WALK);
            let go = turn_timer(m, t);
            when(m, t, go, L::TURN);
            let go = should_run_away(m, t);
            when(m, t, go, L::RUN_AWAY);
            let go = should_wait(m, t);
            when(m, t, go, L::WAIT);
        }
    }
    if in_rescue_x(m, t) {
        let go = can_be_rescued(m, t);
        when(m, t, go, L::RESCUE);
    }
    hurt_to(m, t, L::HURT);
    tail(m, t)
}

/// Original: `Pow_WalkToward_047b1e`.
pub fn walk(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(148);
    set_look(m, t, false);
    set_speed(m, t, L::WALK_SPEED);
    enter(m, t, L::S_WALK, L::WALK_LOOP);
    walk_loop(m)
}

/// Original: `Pow_WalkToward_047b1e+$2C`.
pub fn walk_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scroll_walk(m, t);
    anim::step(m, t);
    let go = blocked(m, t);
    when(m, t, go, L::STOP);
    let go = target_in_reach(m, t);
    when(m, t, go, L::STOP);
    let go = turn_timer(m, t);
    when(m, t, go, L::STOP);
    let go = should_run_away(m, t);
    when(m, t, go, L::STOP);
    let go = should_wait(m, t);
    when(m, t, go, L::STOP);
    hurt_to(m, t, L::HURT);
    tail(m, t)
}

/// Run to one side (`left`) and its loop. Original: `Pow_RunRight_047bac` /
/// `Pow_RunLeft_047c50`.
fn run_side(m: &mut impl Machine, left: bool) -> Flow {
    let t = m.task_register();
    m.spend(if left { 48 } else { 36 });
    set_look(m, t, left);
    let edge = at_screen_edge(m, t);
    if branch(m, edge) {
        return run_side(m, !left);
    }
    m.spend(if left { 140 } else { 128 });
    set_speed(m, t, L::RUN_SPEED);
    if left {
        let v = m.read_u16(t + L::VEL_X).wrapping_neg();
        m.write_u16(t + L::VEL_X, v);
        enter(m, t, L::S_RUN_LEFT, L::RUN_LEFT_LOOP);
    } else {
        enter(m, t, L::S_RUN_RIGHT, L::RUN_RIGHT_LOOP);
    }
    run_side_loop(m, left)
}

fn run_side_loop(m: &mut impl Machine, left: bool) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let other = if left { L::RUN_RIGHT } else { L::RUN_LEFT };
    scroll_walk(m, t);
    anim::step(m, t);
    let go = blocked(m, t);
    when(m, t, go, other);
    let go = target_in_reach(m, t);
    when(m, t, go, L::IDLE);
    let go = turn_timer(m, t);
    when(m, t, go, L::TURN);
    let go = should_run_away(m, t);
    when(m, t, go, L::RUN_AWAY);
    let go = at_screen_edge(m, t);
    when(m, t, go, other);
    let go = should_wait(m, t);
    when(m, t, go, L::WAIT);
    hurt_to(m, t, L::HURT);
    tail(m, t)
}

/// Original: `Pow_RunRight_047bac`.
pub fn run_right(m: &mut impl Machine) -> Flow {
    run_side(m, false)
}

/// Original: `Pow_RunRight_047bac+$34`.
pub fn run_right_loop(m: &mut impl Machine) -> Flow {
    run_side_loop(m, false)
}

/// Original: `Pow_RunLeft_047c50`.
pub fn run_left(m: &mut impl Machine) -> Flow {
    run_side(m, true)
}

/// Original: `Pow_RunLeft_047c50+$3E`.
pub fn run_left_loop(m: &mut impl Machine) -> Flow {
    run_side_loop(m, true)
}

/// Steps away from the player near him. Original: `Pow_RunAway_047cfe`.
pub fn run_away(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    set_look(m, t, true);
    let edge = at_screen_edge(m, t);
    if branch(m, edge) {
        return idle(m);
    }
    m.spend(192);
    player_in_box(m, t, L::BOX_NEAR);
    let p = a0(m);
    m.write_u32(t + L::TARGET, p);
    set_speed(m, t, L::RUN_SPEED);
    let v = m.read_u16(t + L::VEL_X).wrapping_neg();
    m.write_u16(t + L::VEL_X, v);
    enter(m, t, L::S_RUN_LEFT, L::RUN_AWAY_LOOP);
    run_away_loop(m)
}

/// Original: `Pow_RunAway_047cfe+$4E`.
pub fn run_away_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scroll_walk(m, t);
    anim::step(m, t);
    let go = blocked(m, t);
    when(m, t, go, L::RESCUE);
    let go = can_be_rescued(m, t);
    when(m, t, go, L::IDLE);
    let go = turn_timer(m, t);
    when(m, t, go, L::TURN);
    let go = !should_run_away(m, t);
    when(m, t, go, L::IDLE);
    let go = at_screen_edge(m, t);
    when(m, t, go, L::IDLE);
    let go = should_wait(m, t);
    when(m, t, go, L::WAIT);
    hurt_to(m, t, L::HURT);
    tail(m, t)
}

/// Original: `Pow_Wait_047dbc`.
pub fn wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    vel0(m, t);
    let f = m.read_u8(t + L::FACING) & 1;
    m.write_u8(t + L::LOOK, f);
    let edge = at_screen_edge(m, t);
    if branch(m, edge) {
        return turn(m);
    }
    m.spend(16);
    let turn = should_turn(m, t);
    if branch(m, turn) {
        return walk_free(m);
    }
    m.spend(116);
    player_in_box(m, t, L::BOX_NEAR);
    let p = a0(m);
    m.write_u32(t + L::TARGET, p);
    enter(m, t, L::S_WAIT, L::WAIT_LOOP);
    wait_loop(m)
}

/// Original: `Pow_Wait_047dbc+$42`.
pub fn wait_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    scroll_and_probe(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::WALK_FREE);
    hurt_to(m, t, L::HURT);
    tail(m, t)
}

/// Original: `Pow_WalkFree_047e24`.
pub fn walk_free(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(148);
    set_look(m, t, false);
    set_speed(m, t, L::WALK_SPEED);
    enter(m, t, L::S_WALK, L::WALK_FREE_LOOP);
    walk_free_loop(m)
}

/// Original: `Pow_WalkFree_047e24+$2C`.
pub fn walk_free_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scroll_walk(m, t);
    anim::step(m, t);
    let go = !target_near_x(m, t);
    when(m, t, go, L::STOP);
    let go = at_screen_edge(m, t);
    when(m, t, go, L::STOP);
    hurt_to(m, t, L::HURT);
    tail(m, t)
}

/// Original: `Pow_Stop_047e88`.
pub fn stop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let p = m.read_u32(t + L::TARGET);
    set_a0(m, p);
    let lost = target_lost(m, p);
    if branch(m, lost) {
        return retarget(m);
    }
    m.spend(76);
    vel0(m, t);
    enter(m, t, L::S_STOP, L::STOP_LOOP);
    simple_loop(m, L::IDLE, L::HURT)
}

/// Typical loop: follows the scene, animates; at the end goes to `next`; if in
/// the air, to `hurt`; and the common end.
fn simple_loop(m: &mut impl Machine, next: u32, hurt: u32) -> Flow {
    let t = m.task_register();
    m.spend(16);
    scroll_and_probe(m, t);
    let go = anim::step(m, t);
    when(m, t, go, next);
    hurt_to(m, t, hurt);
    tail(m, t)
}

/// Original: `Pow_Stop_047e88+$24`.
pub fn stop_loop(m: &mut impl Machine) -> Flow {
    simple_loop(m, L::IDLE, L::HURT)
}

/// Original: `Pow_Turn_047ed2`.
pub fn turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    add8(m, t + L::TURNS, 1);
    vel0(m, t);
    enter(m, t, L::S_TURN, L::TURN_LOOP);
    turn_loop(m)
}

/// Original: `Pow_Turn_047ed2+$1A`.
pub fn turn_loop(m: &mut impl Machine) -> Flow {
    simple_loop(m, L::IDLE, L::HURT)
}

/// Original: `Pow_Hurt_047f12` (and `Pow_FreeHurt_048420` with `free`).
fn hurt_with(m: &mut impl Machine, free: bool) -> Flow {
    let t = m.task_register();
    m.spend(96);
    halve_vel(m, t);
    enter(m, t, L::S_HURT, if free { L::FREE_HURT_LOOP } else { L::HURT_LOOP });
    hurt_loop_with(m, free)
}

fn hurt_loop_with(m: &mut impl Machine, free: bool) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = collision::fall(m, t);
    when(m, t, go, if free { L::FREE_GET_UP } else { L::GET_UP });
    anim::step(m, t);
    tail(m, t)
}

pub fn hurt(m: &mut impl Machine) -> Flow {
    hurt_with(m, false)
}

/// Original: `Pow_Hurt_047f12+$1C`.
pub fn hurt_loop(m: &mut impl Machine) -> Flow {
    hurt_loop_with(m, false)
}

/// Original: `Pow_GetUp_047f48`.
pub fn get_up(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    vel0(m, t);
    enter(m, t, L::S_GET_UP, L::GET_UP_LOOP);
    get_up_loop(m)
}

/// Original: `Pow_GetUp_047f48+$16`.
pub fn get_up_loop(m: &mut impl Machine) -> Flow {
    simple_loop(m, L::IDLE, L::HURT)
}

// --- Rescue ---------------------------------------------------------------

/// Touched: picks the item by the angle to the player. Original:
/// `Pow_RescueStart_047f84`.
pub fn rescue(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let freed = m.read_u8(t + L::FREED) != 0;
    if !branch(m, !freed) {
        m.spend(32);
        let p = m.read_u32(t + L::TARGET);
        set_a0(m, p);
        let ready = player_ready(m, p);
        if !branch(m, !ready) {
            m.spend(40);
            let level = m.read_u16(p + L::Y) == m.read_u16(t + L::Y);
            if branch(m, level) {
                return hand_over(m);
            }
        }
    }
    m.spend(108 + 142 + 28);
    m.write_u8(t + L::TURNS, 0);
    vel0(m, t);
    let p = m.read_u32(t + L::TARGET);
    set_a0(m, p);
    let a = angle_to(m, t, p).wrapping_add(m.read_u8(t + L::ITEM_STEP));
    m.write_u8(t + L::ITEM, a);
    let q = a0(m);
    let own = m.read_u8(t + L::ITEM_MASK);
    let far = y_far(m, t, q);
    let mask = if branch(m, far) {
        own
    } else {
        m.spend(4);
        L::NEAR_Y_MASK
    };
    m.write_u8(t + L::ITEM, (a & mask) >> 4);
    m.write_u8(t + L::SPRITE_SET, 0);
    anim::start(m, t, L::S_RESCUE[0]);
    let item = m.read_u8(t + L::ITEM) & 0xF;
    m.write_u8(t + L::ITEM, item);
    m.write_u8(t + L::ITEM_DIR, item);
    if !branch(m, item as i8 <= 8) {
        m.spend(48);
        m.write_u8(t + L::SPRITE_SET, 1);
        anim::start(m, t, L::S_RESCUE[1]);
    }
    set_handler(m, t, L::RESCUE_LOOP);
    rescue_loop(m)
}

/// Original: `Pow_RescueStart_047f84+$9A`.
pub fn rescue_loop(m: &mut impl Machine) -> Flow {
    simple_loop(m, L::FACE, L::HURT)
}

/// Turns to the player counting steps. Original: `Pow_RescueFaceCount_048044`.
pub fn face(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40 + 52);
    vel0(m, t);
    let mut item = m.read_u8(t + L::ITEM) & 0xF;
    let set = m.read_u8(t + L::SPRITE_SET) != 0;
    anim::start(m, t, L::S_FACE[usize::from(set)]);
    m.write_u16(t + L::STEPS, 0);
    let right = facing_right(m, t);
    if !branch(m, set) {
        m.spend(64);
        if !branch(m, right) {
            m.spend(38);
            item = 8u8.wrapping_sub(item);
        }
    } else {
        m.spend(80);
        item = item.wrapping_sub(9);
        if !branch(m, !right) {
            m.spend(28);
            item = 6u8.wrapping_sub(item);
        }
    }
    m.write_u8(t + L::ITEM, item.wrapping_add(item));
    set_handler(m, t, L::FACE_LOOP);
    face_loop(m)
}

/// Original: `Pow_RescueFaceCount_048044+$76`.
pub fn face_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64 + 12);
    scroll_and_probe(m, t);
    anim::step(m, t);
    let done = u16::from(m.read_u8(t + L::ITEM) & 0x1F) == m.read_u16(t + L::STEPS);
    if !branch(m, !done) {
        m.spend(28);
        set_handler(m, t, L::SALUTE_START);
    }
    add16(m, t + L::STEPS, 1);
    hurt_to(m, t, L::HURT);
    tail(m, t)
}

/// Original: `Pow_RescueStartSalute_0480f0`.
pub fn salute_start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    vel0(m, t);
    add16(m, t + L::STEPS, 0xFFFF);
    let n = difficulty(m, t, L::REPEAT_COUNT);
    m.write_u8(t + L::REPEATS, n as u8);
    salute(m)
}

/// Salutes (by the item) with his effect. Original: `Pow_RescueSalute_048108`.
pub fn salute(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36 + 38 + 92);
    let k = u32::from(m.read_u8(t + L::ITEM_DIR) & 0xF);
    let right = facing_right(m, t);
    let table = if branch(m, right) {
        L::SALUTE_RIGHT
    } else {
        m.spend(10);
        L::SALUTE_LEFT
    };
    let s = m.read_u32(table + k * 4);
    if !branch(m, s == L::NIL) {
        m.spend(16);
        anim::start(m, t, s);
    }
    fx_by_dir(m, t);
    let w = difficulty(m, t, L::PAUSE_TIME);
    m.write_u16(t + L::TIMER, w);
    set_handler(m, t, L::SALUTE_LOOP);
    salute_loop(m)
}

/// Original: `Pow_RescueSalute_048108+$68`.
pub fn salute_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scroll_and_probe(m, t);
    let done = anim::step(m, t);
    let more = branch(m, done) || {
        m.spend(16);
        let n = m.read_u8(t + L::REPEATS) as i8;
        !branch(m, n <= 1)
    };
    if more && timer_up(m, t) {
        set_handler(m, t, L::SALUTE);
        if last_repeat(m, t) {
            m.spend(28);
            set_handler(m, t, L::TURN_BACK);
        }
    }
    hurt_to(m, t, L::HURT);
    tail(m, t)
}

/// Undoes the turn. Original: `Pow_RescueTurnBack_0481be`.
pub fn turn_back(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24 + 52 + 28);
    vel0(m, t);
    let set = m.read_u8(t + L::SPRITE_SET) != 0;
    anim::start(m, t, L::S_FACE[usize::from(set)]);
    let half: u16 = if set { 6 } else { 8 };
    branch(m, set);
    let steps = m.read_u16(t + L::STEPS);
    if !branch(m, (steps as i16) < half as i16) {
        m.spend(if set { 44 } else { 54 });
        m.write_u16(t + L::STEPS, (half * 2).wrapping_sub(steps));
        let f = m.read_u8(t + L::FACING);
        m.write_u8(t + L::FACING, f ^ 1);
    }
    set_handler(m, t, L::TURN_BACK_LOOP);
    turn_back_loop(m)
}

/// Original: `Pow_RescueTurnBack_0481be+$66`.
pub fn turn_back_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44 + 24);
    scroll_and_probe(m, t);
    anim::step(m, t);
    let left = m.read_u16(t + L::STEPS);
    if !branch(m, left != 0) {
        m.spend(28);
        set_handler(m, t, L::GIVE);
    }
    let n = m.read_u8(L::FRAME_COUNTER);
    if !branch(m, n & 1 != 0) {
        m.spend(12);
        add16(m, t + L::STEPS, 0xFFFF);
    }
    hurt_to(m, t, L::HURT);
    tail(m, t)
}

/// Original: `Pow_RescueGiveItem_048260`.
pub fn give(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108 + 28);
    vel0(m, t);
    let w = difficulty(m, t, L::WAIT_TIME);
    m.write_u16(t + L::TIMER, w);
    anim::start(m, t, L::S_GIVE[0]);
    let set = m.read_u8(t + L::SPRITE_SET) != 0;
    if !branch(m, !set) {
        m.spend(36);
        anim::start(m, t, L::S_GIVE[1]);
    }
    set_handler(m, t, L::GIVE_LOOP);
    give_loop(m)
}

/// Original: `Pow_RescueGiveItem_048260+$3A`.
pub fn give_loop(m: &mut impl Machine) -> Flow {
    simple_loop(m, L::RETARGET, L::HURT)
}

/// The riding player touches him at his height: gives them the item directly.
/// Original: `Pow_RescueGiveItem_048260__L0482c0`.
pub fn hand_over(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    m.write_u32(t + L::HITBOX, L::TOUCH_BOX);
    enter(m, t, L::S_HAND_OVER, L::HAND_OVER_LOOP);
    hand_over_loop(m)
}

/// Original: `Pow_RescueGiveItem_048260+$7A`.
pub fn hand_over_loop(m: &mut impl Machine) -> Flow {
    simple_loop(m, L::THANKS_START, L::HURT)
}

/// Original: `Pow_RescueThanksInit_048300` (`free`: `Pow_FreeThanksInit_0485e8`).
fn thanks_start_with(m: &mut impl Machine, free: bool) -> Flow {
    let t = m.task_register();
    m.spend(60);
    vel0(m, t);
    let n = difficulty(m, t, L::REPEAT_COUNT);
    m.write_u8(t + L::REPEATS, n as u8);
    thanks_with(m, free)
}

/// Original: `Pow_RescueThanks_048314` / `Pow_FreeThanks_0485fc`.
fn thanks_with(m: &mut impl Machine, free: bool) -> Flow {
    let t = m.task_register();
    m.spend(128);
    let w = difficulty(m, t, L::PAUSE_TIME);
    m.write_u16(t + L::TIMER, w);
    m.write_u32(t + L::HITBOX, L::THANKS_BOX);
    enter(m, t, L::S_THANKS, if free { L::FREE_THANKS_LOOP } else { L::THANKS_LOOP });
    thanks_loop_with(m, free)
}

fn thanks_loop_with(m: &mut impl Machine, free: bool) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scroll_and_probe(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) && timer_up(m, t) {
        set_handler(m, t, if free { L::FREE_THANKS } else { L::THANKS });
        if last_repeat(m, t) {
            m.spend(76);
            set_handler(m, t, if free { L::FREE_WAIT } else { L::LEAVE });
            let w = difficulty(m, t, L::WAIT_TIME);
            m.write_u16(t + L::TIMER, w);
        }
    }
    hurt_to(m, t, if free { L::FREE_HURT } else { L::HURT });
    free_tail(m, t)
}

pub fn thanks_start(m: &mut impl Machine) -> Flow {
    thanks_start_with(m, false)
}

pub fn thanks(m: &mut impl Machine) -> Flow {
    thanks_with(m, false)
}

/// Original: `Pow_RescueThanks_048314+$2A`.
pub fn thanks_loop(m: &mut impl Machine) -> Flow {
    thanks_loop_with(m, false)
}

/// Original: `Pow_RescueLeave_048392`.
pub fn leave(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    enter(m, t, L::S_LEAVE, L::LEAVE_LOOP);
    leave_loop(m)
}

/// Original: `Pow_RescueLeave_048392+$12`.
pub fn leave_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scroll_and_probe(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(44);
        m.write_u32(t + L::HITBOX, L::BODY);
        set_handler(m, t, L::RETARGET);
    }
    hurt_to(m, t, L::HURT);
    free_tail(m, t)
}

// --- Already free --------------------------------------------------------------

/// Original: `Pow_SpawnFreeVariantA_0483d2` (grateful and vulnerable).
pub fn free_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(34);
    m.write_u8(t + L::GRATEFUL, 1);
    m.write_u8(t + L::HURTABLE, 1);
    free_common(m, t)
}

/// Original: `Pow_SpawnFreeVariantB_0483e2`.
pub fn free_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    m.write_u8(t + L::HURTABLE, 0);
    free_common(m, t)
}

fn free_common(m: &mut impl Machine, t: u32) -> Flow {
    collision::snap_to_ground(m, t);
    free_init(m, t);
    m.spend(44 + 12);
    let walks = m.read_u8(t + L::WALKS) != 0;
    if !branch(m, walks) {
        let grateful = m.read_u8(t + L::GRATEFUL) != 0;
        if branch(m, grateful) {
            return free_wait(m);
        }
        m.spend(10);
        return free_stand(m);
    }
    let d = m.read_u8(t + L::DELAY);
    if !branch(m, d == 0) {
        m.spend(32);
        m.write_u16(t + L::TIMER, u16::from(d));
    }
    m.spend(16);
    let air = hit_received(m, t);
    if !branch(m, !air) {
        free_hurt(m)
    } else {
        free_walk_out(m)
    }
}

pub fn free_hurt(m: &mut impl Machine) -> Flow {
    hurt_with(m, true)
}

/// Original: `Pow_FreeHurt_048420+$1C`.
pub fn free_hurt_loop(m: &mut impl Machine) -> Flow {
    hurt_loop_with(m, true)
}

/// Original: `Pow_FreeGetUp_048456`.
pub fn free_get_up(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    vel0(m, t);
    enter(m, t, L::S_GET_UP, L::FREE_GET_UP_LOOP);
    free_get_up_loop(m)
}

/// Original: `Pow_FreeGetUp_048456+$16`.
pub fn free_get_up_loop(m: &mut impl Machine) -> Flow {
    simple_loop(m, L::FREE_WALK_OUT, L::FREE_HURT)
}

/// Walks out to X `+$98`·16. Original: `Pow_FreeWalkOut_048492`.
pub fn free_walk_out(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    set_speed(m, t, L::WALK_SPEED);
    enter(m, t, L::S_WALK, L::FREE_WALK_OUT_LOOP);
    free_walk_out_loop(m)
}

/// Original: `Pow_FreeWalkOut_048492+$26`.
pub fn free_walk_out_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(82 + 12);
    scroll_walk(m, t);
    anim::step(m, t);
    let goal = (u16::from(m.read_u8(t + L::WALKS)) << 4) as i16;
    let beyond = goal > x(m, t);
    let right = facing_right(m, t);
    branch(m, right);
    branch(m, beyond);
    if !right && !beyond {
        m.spend(10);
    }
    if beyond != right {
        m.spend(28);
        set_handler(m, t, L::FREE_JUMP);
    }
    hurt_to(m, t, L::FREE_HURT);
    tail(m, t)
}

/// Jumps forwards (or, if he does not say thanks, goes back). Original:
/// `Pow_FreeJumpOut_048502`.
pub fn free_jump(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let grateful = m.read_u8(t + L::GRATEFUL) != 0;
    if branch(m, !grateful) {
        return free_step_back(m);
    }
    m.spend(132);
    player_death::set_vx_facing(m, t, L::JUMP_VX);
    m.write_u16(t + L::VEL_Y, L::JUMP_VY);
    m.write_u16(t + L::ACC_Y, L::JUMP_G);
    m.write_u16(t + L::ACC_X, 0);
    enter(m, t, L::S_HAND_OVER, L::FREE_JUMP_LOOP);
    free_jump_loop(m)
}

/// Original: `Pow_FreeJumpOut_048502+$3A`.
pub fn free_jump_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 16 + 12);
    let landed = move_stop(m, t);
    if !branch(m, !landed) {
        m.spend(12);
        vel0(m, t);
    }
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(12);
        let vx = m.read_u16(t + L::VEL_X);
        if !branch(m, vx != 0) {
            m.spend(28);
            set_handler(m, t, L::FREE_WAIT);
        }
    }
    let hurtable = m.read_u8(t + L::HURTABLE) != 0;
    if !branch(m, !hurtable) {
        hurt_to(m, t, L::FREE_HURT);
    }
    tail(m, t)
}

/// Waits for a player to come near. Original: `Pow_FreeThanksLoop_04857c`.
pub fn free_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    vel0(m, t);
    m.write_u32(t + L::HITBOX, L::TOUCH_BOX);
    enter(m, t, L::S_FREE_WAIT, L::FREE_WAIT_LOOP);
    free_wait_loop(m)
}

/// Original: `Pow_FreeThanksLoop_04857c+$1E`.
pub fn free_wait_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scroll_and_probe(m, t);
    anim::step(m, t);
    let go = target_within(m, t, L::CLOSE[0]);
    when(m, t, go, L::FREE_LEAVE);
    if in_rescue_x(m, t) && timer_up(m, t) {
        m.spend(28);
        set_handler(m, t, L::FREE_THANKS_START);
    }
    hurt_to(m, t, L::FREE_HURT);
    free_tail(m, t)
}

pub fn free_thanks_start(m: &mut impl Machine) -> Flow {
    thanks_start_with(m, true)
}

pub fn free_thanks(m: &mut impl Machine) -> Flow {
    thanks_with(m, true)
}

/// Original: `Pow_FreeThanks_0485fc+$2A`.
pub fn free_thanks_loop(m: &mut impl Machine) -> Flow {
    thanks_loop_with(m, true)
}

/// When the animation ends the soldier appears (the prisoner was fake) with a
/// spark. Original: the end of `Pow_FreeLeave_04867a` and
/// `Pow_FreeExit_04883e`.
fn unmask(m: &mut impl Machine, t: u32) {
    m.spend(80);
    let mut r = m.regs();
    r.a[5] = C::SCRATCH_BASE;
    m.set_regs(r);
    soldier::spawn_variant(m, L::SOLDIER_VARIANT);
    spawn_burst(m, t, L::BURST_DY);
}

/// Original: `Pow_FreeLeave_04867a`.
pub fn free_leave(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    vel0(m, t);
    m.write_u32(t + L::HITBOX, L::BODY);
    enter(m, t, L::S_LEAVE, L::FREE_LEAVE_LOOP);
    free_leave_loop(m)
}

/// Original: `Pow_FreeLeave_04867a+$1E`.
pub fn free_leave_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scroll_and_probe(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        unmask(m, t);
    }
    hurt_to(m, t, L::FREE_HURT);
    free_tail(m, t)
}

/// Original: `Pow_FreeLeave_04867a__L0486d4`.
pub fn free_step_back(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    vel0(m, t);
    enter(m, t, L::S_STEP_BACK, L::FREE_STEP_BACK_LOOP);
    free_step_back_loop(m)
}

/// Original: `Pow_FreeLeave_04867a+$70`.
pub fn free_step_back_loop(m: &mut impl Machine) -> Flow {
    simple_loop(m, L::FREE_STAND, L::FREE_HURT)
}

/// Original: `Pow_FreeStand_048710`.
pub fn free_stand(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    vel0(m, t);
    m.write_u32(t + L::HITBOX, L::STAND_BOX);
    enter(m, t, L::S_STAND, L::FREE_STAND_LOOP);
    free_stand_loop(m)
}

/// Original: `Pow_FreeStand_048710+$1E`.
pub fn free_stand_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scroll_and_probe(m, t);
    anim::step(m, t);
    let go = target_within(m, t, L::CLOSE[0]);
    when(m, t, go, L::FREE_EXIT);
    if timer_up(m, t) {
        m.spend(28);
        set_handler(m, t, L::FREE_SALUTE_START);
    }
    hurt_to(m, t, L::FREE_HURT);
    tail(m, t)
}

/// Original: `Pow_FreeSaluteInit_048768`.
pub fn free_salute_start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(122 + 28);
    vel0(m, t);
    m.write_u32(t + L::HITBOX, L::BODY);
    let n = difficulty(m, t, L::REPEAT_COUNT);
    m.write_u8(t + L::REPEATS, n as u8);
    enter(m, t, L::S_SALUTE_FIRST, L::FREE_SALUTE_LOOP);
    free_salute_loop(m)
}

/// Original: `Pow_FreeSalute_048794`.
pub fn free_salute(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36 + 28);
    enter(m, t, L::S_SALUTE_AGAIN, L::FREE_SALUTE_LOOP);
    free_salute_loop(m)
}

/// Original: `Pow_FreeSalute_048794+$12`.
pub fn free_salute_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scroll_and_probe(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) && timer_up(m, t) {
        set_handler(m, t, L::FREE_SALUTE);
        if last_repeat(m, t) {
            m.spend(76);
            set_handler(m, t, L::FREE_IDLE);
            let w = difficulty(m, t, L::WAIT_TIME);
            m.write_u16(t + L::TIMER, w);
        }
    }
    hurt_to(m, t, L::FREE_HURT);
    tail(m, t)
}

/// Original: `Pow_FreeIdle_0487fa`.
pub fn free_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    vel0(m, t);
    m.write_u32(t + L::HITBOX, L::STAND_BOX);
    enter(m, t, L::S_FREE_IDLE, L::FREE_IDLE_LOOP);
    free_idle_loop(m)
}

/// Original: `Pow_FreeIdle_0487fa+$1E`.
pub fn free_idle_loop(m: &mut impl Machine) -> Flow {
    simple_loop(m, L::FREE_STAND, L::FREE_HURT)
}

/// Original: `Pow_FreeExit_04883e`.
pub fn free_exit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    vel0(m, t);
    m.write_u32(t + L::HITBOX, L::BODY);
    enter(m, t, L::S_EXIT, L::FREE_EXIT_LOOP);
    free_exit_loop(m)
}

/// Original: `Pow_FreeExit_04883e+$1E`.
pub fn free_exit_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scroll_and_probe(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        unmask(m, t);
    }
    hurt_to(m, t, L::FREE_HURT);
    tail(m, t)
}

// --- Tied -----------------------------------------------------------------

/// Tied and hanging (`pole` = on a post). Original:
/// `Pow_SpawnTiedVariant_048898` (and its entry `+$8`).
pub fn tied(m: &mut impl Machine, pole: bool) -> Flow {
    let t = m.task_register();
    m.spend(if pole { 12 } else { 22 } + 306);
    m.write_u8(t + L::ON_POLE, u8::from(pole));
    human_death::alloc_regs(m, t, L::GFX);
    m.write_u16(t + L::HP, 1);
    anim::set_attr(m, t, L::ATTR_BASE);
    set_priority(m, t, L::PRIORITY);
    m.write_u32(t + L::HITBOX, L::TIED_BOX);
    let side = m.read_u8(t + L::SIDE) as i8 as i16;
    m.write_u16(t + L::SWING_X, (side << 4) as u16);
    let lift = difficulty(m, t, L::TIED_LIFT);
    m.write_u16(t + L::SWING_Y, lift);
    target_nearest(m, t);
    m.write_u16(t + L::STEPS, 0);
    m.write_u8(t + L::ITEM_STEP, L::DEFAULT_ITEM.1);
    m.write_u8(t + L::ITEM_MASK, L::DEFAULT_ITEM.0);
    let c = tasks::spawn(m, L::ROPE, t);
    anim::copy_sprite_pos(m, t, c);
    tied_idle(m)
}

/// Original: `Pow_TiedIdle_04891a`.
pub fn tied_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(124);
    let w = difficulty(m, t, L::TIED_WAIT);
    m.write_u16(t + L::TIMER, w);
    m.write_u8(t + L::TIED_PHASE, 0);
    enter(m, t, L::S_TIED, L::TIED_IDLE_LOOP);
    tied_idle_loop(m)
}

/// Original: `Pow_TiedIdle_04891a+$28`.
pub fn tied_idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = swing(m, t);
    when(m, t, go, L::TIED_FREED);
    anim::step(m, t);
    m.spend(16);
    let ready = tied_turn(m, t);
    if !branch(m, !ready) {
        m.spend(40);
        m.write_u8(t + L::TIED_PHASE, 1);
        set_handler(m, t, L::TIED_STRUGGLE);
    }
    tied_tail(m, t)
}

/// Struggles by his facing. Original: `Pow_TiedStruggle_04896e`.
pub fn tied_struggle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(94 + 28);
    m.write_u8(t + L::TIED_PHASE, 1);
    fx_from_turn(m, t);
    let k = u32::from((m.read_u16(t + L::STEPS) >> 1) & 0xF);
    let s = m.read_u32(L::STRUGGLE + k * 4);
    if !branch(m, s == L::NIL) {
        m.spend(16);
        anim::start(m, t, s);
    }
    set_handler(m, t, L::TIED_STRUGGLE_LOOP);
    tied_struggle_loop(m)
}

/// Original: `Pow_TiedStruggle_04896e+$36`.
pub fn tied_struggle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let go = swing(m, t);
    when(m, t, go, L::TIED_FREED);
    let go = anim::step(m, t);
    when(m, t, go, L::TIED_IDLE);
    tied_tail(m, t)
}

/// Gets free and starts over as a loose prisoner. Original:
/// `Pow_TiedFreed_0489c6`.
pub fn tied_freed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u8(t + L::TIED_PHASE, 3);
    enter(m, t, L::S_FREED, L::TIED_FREED_LOOP);
    tied_freed_loop(m)
}

/// Original: `Pow_TiedFreed_0489c6+$18`.
pub fn tied_freed_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::SPAWN_INIT);
    tied_tail(m, t)
}

// --- Efectos ---------------------------------------------------------------

/// Salute effect and thrown item, offset by `table` and direction `dir`.
/// Original: `Pow_SpawnFxByDir_04940e__L049418`.
fn fx_spawn(m: &mut impl Machine, t: u32, table: u32, dir: u32) {
    m.spend(290);
    let at = table.wrapping_add((dir & 0xF) * 4);
    m.write_u32(t + L::SPRITE_DATA, at);
    for h in [L::DIR_FX, L::TOSS_DIR] {
        let c = tasks::spawn(m, h, t);
        anim::copy_sprite_pos(m, t, c);
        let (dx, dy) = (m.read_u16(at), m.read_u16(at + 2));
        add16(m, c + L::X, dx);
        add16(m, c + L::Y, dy);
        if h == L::TOSS_DIR {
            let d = m.read_u8(t + L::ITEM_DIR);
            m.write_u8(c + L::ITEM_DIR, d);
        }
    }
}

/// Original: `Pow_SpawnFxByDir_04940e`.
pub fn fx_by_dir(m: &mut impl Machine, t: u32) {
    m.spend(32);
    let d = u32::from(m.read_u8(t + L::ITEM_DIR));
    fx_spawn(m, t, L::FX_OFFSETS, d);
}

/// Original: `Pow_SpawnFxFromTurnAngle_0493e4`.
pub fn fx_from_turn(m: &mut impl Machine, t: u32) {
    m.spend(66);
    let d = (m.read_u16(t + L::STEPS) >> 1).wrapping_add(8);
    m.write_u8(t + L::ITEM_DIR, d as u8);
    fx_spawn(m, t, L::FX_TURN_OFFSETS, u32::from(d));
}

/// Effect and item in the default direction (8, or 0 if facing right). Called
/// by script `S_SALUTE_AGAIN` (command `$08`). Original:
/// `Pow_SpawnFxFromTurnAngle_0493e4+$16`.
pub fn fx_default(m: &mut impl Machine, t: u32) {
    m.spend(28);
    let right = facing_right(m, t);
    if !branch(m, !right) {
        m.spend(12);
    }
    let d = if right { 0 } else { 8 };
    m.write_u8(t + L::ITEM_DIR, d);
    fx_by_dir(m, t);
}

/// Pause by difficulty; then falls into "any children left?" (`$04952E`).
/// Called by script `S_SALUTE_AGAIN` (command `$08`). Original:
/// `PowHang_LoadTimerAndSlotCheck_04951e`.
pub fn load_pause(m: &mut impl Memory, t: u32) -> u16 {
    m.spend(48);
    let w = difficulty(m, t, L::PAUSE_TIME);
    m.write_u16(t + L::TIMER, w);
    w
}

/// The thrown item stays: explodes in place. Original: `PowItem_Settle_048b34`.
pub fn settle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    anim::set_attr(m, t, L::ATTR_SETTLED);
    set_priority(m, t, L::PRIORITY_ITEM);
    video::release_task_entries(m, t);
    explosion::start(m, L::EXPLOSION)
}

/// Sprite that goes with the salute. Original: `PowFx_DirSprite_048b56`.
pub fn dir_fx(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    human_death::alloc_regs(m, t, L::DIR_FX_GFX);
    enter(m, t, L::S_DIR_FX, L::DIR_FX_LOOP);
    dir_fx_loop(m)
}

/// Original: `PowFx_DirSprite_048b56+$1C`.
pub fn dir_fx_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 4);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::GONE_ALL);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::GONE_ALL);
    m.spend(16);
    Flow::Return
}

/// Item tossed forward. Original: `PowItem_Toss_048ba0`.
pub fn toss(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52 + 34);
    let v = difficulty(m, t, L::TOSS_SPEED);
    let right = facing_right(m, t);
    if !branch(m, right) {
        m.spend(4);
    }
    let v = if right { v } else { v.wrapping_neg() };
    m.write_u16(t + L::VEL_X, v);
    m.write_u16(t + L::VEL_Y, 0);
    toss_common(m, t)
}

/// Original: `PowItem_Toss_048ba0+$24`.
pub fn toss_from_walks(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    let d = m.read_u8(t + L::WALKS);
    m.write_u8(t + L::ITEM_DIR, d);
    toss_dir(m)
}

/// Thrown in direction `+$7B` (1/16 of a turn). Original:
/// `PowItem_Toss_048ba0__L048bca`.
pub fn toss_dir(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(348);
    let v = difficulty(m, t, L::TOSS_SPEED) as i16 as i32;
    let k = u32::from(m.read_u8(t + L::ITEM_DIR) & 0xF) << 5;
    let c = m.read_u16(L::COS_TABLE + k) as i16 as i32;
    let s = m.read_u16(L::SIN_TABLE + k) as i16 as i32;
    m.write_u16(t + L::VEL_X, ((c * v) >> 8) as u16);
    m.write_u16(t + L::VEL_Y, ((s * v) >> 8) as u16);
    toss_common(m, t)
}

fn toss_common(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(184);
    m.write_u16(t + L::TOSS_TIMER, L::TOSS_TIME);
    human_death::alloc_regs(m, t, L::TOSS_GFX);
    anim::set_attr(m, t, L::ATTR_ITEM);
    set_priority(m, t, L::PRIORITY_ITEM);
    let f = m.read_u8(t + L::FLAGS6B);
    m.write_u8(t + L::FLAGS6B, f | L::TOSS_FLAG);
    sound::play(m, L::TOSS_SOUND);
    enter(m, t, L::S_TOSS, L::TOSS_LOOP);
    toss_loop(m)
}

/// Original: `PowItem_Toss_048ba0+$AC`.
pub fn toss_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44 + 32 + 4);
    let go = move_probe(m, t);
    when(m, t, go, L::SETTLE);
    anim::step(m, t);
    let n = add16(m, t + L::TOSS_TIMER, 0xFFFF) as i16;
    if !branch(m, n > 0) {
        m.spend(28);
        set_handler(m, t, L::SETTLE);
    }
    hits::run_attack_list(m, t);
    let spent = m.read_u8(t + L::FLAGS2) & L::SPENT != 0;
    if !branch(m, !spent) {
        m.spend(28);
        set_handler(m, t, L::SETTLE);
    }
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::GONE_ALL);
    m.spend(16);
    Flow::Return
}

/// Spark released by a hit. Original: `PowFx_HitBurst_048ca4`.
pub fn burst(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(152);
    player_death::set_vx_facing(m, t, L::BURST_VX);
    m.write_u16(t + L::VEL_Y, L::BURST_VY);
    m.write_u16(t + L::ACC_Y, L::BURST_G);
    m.write_u16(t + L::ACC_X, 0);
    human_death::alloc_regs(m, t, L::GFX);
    enter(m, t, L::S_BURST, L::BURST_LOOP);
    burst_loop(m)
}

/// Original: `PowFx_HitBurst_048ca4+$3C`.
pub fn burst_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    let go = move_stop(m, t);
    when(m, t, go, L::GONE_ALL);
    anim::step(m, t);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::GONE_ALL);
    m.spend(16);
    Flow::Return
}

// --- Rope ----------------------------------------------------------------

/// Rope of the tied one (child task). Original: `PowRope_Spawn_048d0e`.
pub fn rope(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    human_death::alloc_regs(m, t, L::ROPE_GFX);
    m.write_u32(t + L::HITBOX, L::ROPE_BOX);
    let hp = difficulty(m, t, L::ROPE_HP);
    m.write_u16(t + L::HP, hp);
    rope_idle(m)
}

/// Original: `PowRope_Idle_048d30`.
pub fn rope_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    enter(m, t, L::S_ROPE, L::ROPE_IDLE_LOOP);
    rope_idle_loop(m)
}

/// Follows the parent right behind it; `idle` also copies its flip.
fn rope_follow(m: &mut impl Machine, t: u32, idle: bool) -> Option<u32> {
    m.spend(16);
    let dead = parent_dead(m, t);
    if branch(m, dead) {
        return None;
    }
    m.spend(if idle { 96 } else { 76 });
    let p = follow_parent(m, t);
    if idle {
        let s = m.read_u16(p + L::STEPS);
        m.write_u16(t + L::STEPS, s);
    }
    add16(m, t + L::ATTR, 0xFFFF);
    anim::step(m, t);
    Some(p)
}

/// Original: `PowRope_Idle_048d30+$12`.
pub fn rope_idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let Some(p) = rope_follow(m, t, true) else {
        return gone_all(m);
    };
    let phase = m.read_u8(p + L::TIED_PHASE);
    if !branch(m, phase != 1) {
        m.spend(28);
        set_handler(m, t, L::ROPE_STRUGGLE_START);
    }
    rope_check(m, t)
}

/// Original: `PowRope_Struggle_048d7a`.
pub fn rope_struggle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(82 + 28);
    let p = m.read_u32(t + T::OWNER);
    let k = u32::from((m.read_u16(p + L::STEPS) >> 1) & 0xF);
    let s = m.read_u32(L::ROPE_STRUGGLE + k * 4);
    if !branch(m, s == L::NIL) {
        m.spend(16);
        anim::start(m, t, s);
    }
    set_handler(m, t, L::ROPE_STRUGGLE_LOOP);
    rope_struggle_loop(m)
}

/// Original: `PowRope_Struggle_048d7a+$30`.
pub fn rope_struggle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let Some(p) = rope_follow(m, t, false) else {
        return gone_all(m);
    };
    let phase = m.read_u8(p + L::TIED_PHASE);
    if !branch(m, phase != 0) {
        m.spend(28);
        set_handler(m, t, L::ROPE_IDLE);
    }
    rope_check(m, t)
}

/// Phase of the parent (free or hit: the rope breaks) and hits on the rope: if
/// it breaks, the hit goes to the parent. Original:
/// `PowRope_CheckPhase3_048e2c` … `PowRope_HitCheck_048e54`.
fn rope_check(m: &mut impl Machine, t: u32) -> Flow {
    let p = m.read_u32(t + T::OWNER);
    set_a0(m, p);
    let phase = m.read_u8(p + L::TIED_PHASE);
    m.spend(10 + 32);
    if !branch(m, phase != 3) {
        m.spend(44);
        set_handler(m, t, L::ROPE_BROKEN_A);
        return Flow::Return;
    }
    m.spend(16);
    if !branch(m, phase != 2) {
        m.spend(44);
        set_handler(m, t, L::ROPE_BROKEN_B);
        return Flow::Return;
    }
    m.spend(16);
    let hit = fort::hit_side(m, t).is_some();
    if !branch(m, !hit) {
        m.spend(16);
        let f = m.read_u8(t + L::FLAGS2);
        m.write_u8(t + L::FLAGS2, f & !L::HIT);
    }
    m.spend(16);
    let dead = fort::dead(m, t);
    if !branch(m, !dead) {
        m.spend(136);
        let p = m.read_u32(t + T::OWNER);
        set_a0(m, p);
        m.write_u32(p + L::ATTACKER, p);
        let k = m.read_u8(t + L::ATTACK_KIND);
        m.write_u8(p + L::ATTACK_KIND, k);
        let (px, py) = (m.read_u16(p + L::X), m.read_u16(p + L::Y));
        m.write_u16(p + L::IMPACT, px);
        m.write_u16(p + L::IMPACT + 2, py);
        let f = m.read_u8(p + L::FLAGS2);
        m.write_u8(p + L::FLAGS2, f | L::HIT);
        set_handler(m, t, L::ROPE_BROKEN_B);
    }
    let go = parent_dead(m, t);
    when(m, t, go, L::GONE_ALL);
    m.spend(16);
    Flow::Return
}

/// Broken rope (coming loose / cut). Original: `PowRope_BrokenA_048ddc` y
/// `PowRope_BrokenB_048dec`.
fn rope_broken(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend([46, 36][k] + 44);
    anim::start(m, t, L::S_ROPE_BROKEN[k]);
    m.write_u32(t + L::HITBOX, L::NIL);
    set_handler(m, t, L::ROPE_BROKEN_LOOP);
    rope_broken_loop(m)
}

pub fn rope_broken_a(m: &mut impl Machine) -> Flow {
    rope_broken(m, 0)
}

pub fn rope_broken_b(m: &mut impl Machine) -> Flow {
    rope_broken(m, 1)
}

/// Original: `PowRope_BrokenB_048dec+$1A` (animates at half speed).
pub fn rope_broken_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    platforms::move_with_scene(m, t);
    let odd = m.read_u8(L::FRAME_COUNTER) & 1 != 0;
    if !branch(m, !odd) {
        let done = anim::step(m, t);
        when(m, t, done, L::GONE_ALL);
    }
    m.spend(16);
    Flow::Return
}

/// Hanging prisoner: creates the effect and the item beside him (in front by
/// his facing), with offset `HANG_A` or `HANG_B`. Original:
/// `PowHang_SpawnFxAndItemA_049472` / `PowHang_SpawnFxAndItemB_0494c8`.
pub fn hang_spawn(m: &mut impl Machine, t: u32, second: bool) {
    use crate::layout::anim as A;
    let (dx, dy) = if second { L::HANG_B } else { L::HANG_A };
    m.spend(68 + 96 + 44);
    let mut c = 0;
    for h in [L::HANG_FX, L::HANG_ITEM] {
        c = tasks::spawn(m, h, t);
        anim::copy_sprite_pos(m, t, c);
        let right = m.read_u8(t + A::FLIP) & 1 != 0;
        if !branch(m, right) {
            m.spend(4);
        }
        let d = if right { dx } else { dx.wrapping_neg() };
        let x = m.read_u16(c + A::X).wrapping_add(d);
        m.write_u16(c + A::X, x);
        let y = m.read_u16(c + A::Y).wrapping_add(dy);
        m.write_u16(c + A::Y, y);
    }
    let mut r = m.regs();
    r.a[0] = c;
    r.a[1] = L::HANG_ITEM;
    m.set_regs(r);
}

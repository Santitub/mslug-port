//! Shield soldier (templates $6C and $6D) and his shield.
//!
//! The soldier carries a shield in front (another task, his child) that copies
//! his position and posture. While the shield holds, the hits it takes do not
//! reach the soldier (unless `+$81` allows it). The soldier advances or
//! retreats by the distance to the player, crouches to bash with the shield or
//! aims his weapon, and falls on losing the ground. When the shield breaks, it
//! flies off, bounces, blinks and disappears; the soldier drops an item and
//! flees.
//!
//! Template $6D (variant "B", index 1 of the `[_; 2]` tables) is the same state
//! machine without the advancing and retreating: it either waits in place or
//! runs to a fixed X (`+$99` × 16) and stops.
//! Original: `asm/enemies/soldiers/barrel_paratrooper_shield_tank_066000.s`
//! (`ShieldSoldier_Tmpl6C_0670d2` … `ShieldSoldier_DropItemB_068286`).

use super::{anim, collision, contact, fort, hits, items, manual_icons, pickup, platforms, player_death, prisoner, rng, slug, soldier, sound, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{collision as C, platforms as P, shield as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn handler(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::HANDLER)
}

fn x(m: &mut impl Memory, t: u32) -> i16 {
    m.read_u16(t + L::X) as i16
}

fn facing_right(m: &mut impl Memory, t: u32) -> bool {
    m.read_u8(t + L::FACING) & 1 != 0
}

/// Starts script `script` and goes to state `h`.
fn enter(m: &mut impl Machine, t: u32, script: u32, h: u32) {
    anim::start(m, t, script);
    set_handler(m, t, h);
}

// ---------------------------------------------------------------------------
// Helpers of the soldier ($067E7E…$068286).
// ---------------------------------------------------------------------------

/// Common setup of both templates: facing the centre, to the ground, random
/// mode if `+$98` = 2, graphic by type, boxes, and the shield as a child task.
/// Original: `ShieldSoldier_Setup_067e7e`.
fn setup(m: &mut impl Machine, t: u32) {
    m.spend(28 + 32 + 252);
    m.write_u8(t + L::DROPPED, 0);
    let left = x(m, t) <= L::TURN_X;
    if taken(m, left, 16) {
        let f = m.read_u8(t + L::FACING) ^ 1;
        m.write_u8(t + L::FACING, f);
    }
    collision::snap_to_ground(m, t);
    let random = m.read_u8(t + L::MODE) == 2;
    if taken(m, random, 36) {
        let (v, _) = rng::next(m);
        m.write_u8(t + L::MODE, v as u8 & 1);
    }
    m.spend(12);
    let alt = m.read_u8(t + L::KIND) != 0;
    gfx_by_kind(m, t, alt);
    anim::set_attr(m, t, L::ATTR_SOLDIER);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | L::PRIO_SOLDIER);
    m.write_u8(t + L::SHIELD_IMMUNE, 0);
    m.write_u16(t + L::HP, 1);
    m.write_u32(t + L::HITBOX, L::HITBOX_STAND);
    m.write_u32(t + L::HITBOX2, L::HITBOX2_INIT);
    m.write_u32(t + L::ATTACKS, L::ATTACKS_INIT);
    let s = tasks::spawn(m, L::SHIELD_INIT, t);
    anim::copy_sprite_pos(m, t, s);
    m.write_u32(t + L::SHIELD, s);
    let v = soldier::by_difficulty(m, t, L::D_RISE);
    m.write_u16(t + L::TIMER, v);
}

/// Graphic and animation delay by type (soldier or shield).
fn gfx_by_kind(m: &mut impl Memory, t: u32, alt: bool) {
    m.spend(if alt { 10 + 48 } else { 8 + 58 });
    let k = usize::from(alt);
    anim::alloc_entry(m, t, L::GFX[k]);
    m.write_u16(t + L::TIMER_1C, L::TIMER_1C_INIT[k]);
    slug::add_timer(m, t);
}

/// Follows the scene and, off the ground, falls. Original:
/// `ShieldSoldier_ScrollProbe_067f46`.
fn scroll_probe(m: &mut impl Machine, t: u32) {
    m.spend(32 + 36);
    scene(m, t);
    let air = prisoner::probe(m, t);
    if taken(m, air, 16) {
        collision::fall(m, t);
    }
}

/// Follows the scene and walks on the ground, or falls if off it. Original:
/// `ShieldSoldier_ScrollProbeB_067f62` / `_ProbeRevert_067f7a`.
fn scroll_probe_walk(m: &mut impl Machine, t: u32) {
    m.spend(32);
    scene(m, t);
    let air = prisoner::probe(m, t);
    if taken(m, air, 32) {
        collision::fall(m, t);
    } else {
        m.spend(52);
        prisoner::move_ground(m, t);
    }
}

fn scene(m: &mut impl Machine, t: u32) {
    platforms::move_with_scene(m, t);
    let mut r = m.regs();
    r.a[5] = P::SCRATCH_BASE;
    m.set_regs(r);
}

/// Random running speed (by difficulty) in his facing, and the matching attack
/// list. Original: `ShieldSoldier_RngRunSpeed_067f86`.
fn run_speed(m: &mut impl Memory, t: u32) {
    m.spend(56 + 106);
    let v = soldier::by_difficulty(m, t, L::D_RUN);
    let left = !facing_right(m, t);
    let vx = if taken(m, left, 4) { v.wrapping_neg() } else { v };
    m.write_u16(t + L::VEL_X, vx);
    let i = u32::from((v >> 7) & 0xC);
    let a = m.read_u32(L::RUN_ATTACKS + i);
    m.write_u32(t + L::ATTACKS, a);
}

/// Hits on the shield count as hits on the soldier (with their class).
/// Original: `ShieldSoldier_TakeShieldHit_067fb8`.
fn take_shield_hit(m: &mut impl Memory, t: u32) {
    m.spend(12);
    let immune = m.read_u8(t + L::SHIELD_IMMUNE) != 0;
    if branch(m, immune) {
        m.spend(36);
        return;
    }
    let s = m.read_u32(t + L::SHIELD);
    m.spend(32);
    let quiet = m.read_u8(s + L::HIT_FLAGS) & 1 == 0;
    if branch(m, quiet) {
        m.spend(36);
        return;
    }
    m.spend(88);
    let f = m.read_u8(t + L::FLAGS_13);
    m.write_u8(t + L::FLAGS_13, f | L::HIT);
    let h = m.read_u8(t + L::HIT_FLAGS);
    m.write_u8(t + L::HIT_FLAGS, h | 1);
    let c = m.read_u8(s + L::ATTACK_CLASS);
    m.write_u8(t + L::ATTACK_CLASS, c);
}

/// With the shield still active, the soldier damages players on touching them.
/// Original: `ShieldSoldier_ShieldAlive_0681ee`.
fn shield_contact(m: &mut impl Memory, t: u32) {
    m.spend(36 + 16);
    let s = m.read_u32(t + L::SHIELD);
    let active = m.read_u32(s + L::HITBOX) != L::NO_HITBOX;
    if taken(m, active, 16) {
        contact::touch_players(m, t);
    }
}

/// Is he at the edge of the screen facing outwards? Original:
/// `ShieldSoldier_AtScreenEdge_067fec`.
fn at_edge(m: &mut impl Memory, t: u32) -> bool {
    let (x, right) = (x(m, t), facing_right(m, t));
    // Both exits cost the same.
    m.spend(16 + 36);
    if !branch(m, x > L::EDGE.0) {
        m.spend(16);
        if branch(m, right) {
            return true;
        }
    }
    m.spend(16);
    if branch(m, x < L::EDGE.1) {
        return false;
    }
    m.spend(16);
    branch(m, !right)
}

fn in_zone(m: &mut impl Memory, t: u32) -> bool {
    let x = x(m, t);
    m.spend(16);
    if branch(m, x > L::ZONE.1) {
        return false;
    }
    m.spend(16);
    !branch(m, x < L::ZONE.0)
}

/// The common checks of the attacks: area, mode and timer.
fn ready(m: &mut impl Memory, t: u32, zone: bool, mode: u8) -> bool {
    if zone && !in_zone(m, t) {
        return false;
    }
    m.spend(16);
    let other = m.read_u8(t + L::MODE) != mode;
    if branch(m, other) {
        return false;
    }
    m.spend(16);
    let wait = !timer_up(m, t);
    !branch(m, wait)
}

/// Horizontal distance (16-bit signed) to player `p`. Original:
/// `ShieldSoldier_AbsDX_06824c`.
fn abs_dx(m: &mut impl Memory, t: u32, p: u32) -> i16 {
    let d = m.read_u16(t + L::X).wrapping_sub(m.read_u16(p + L::X)) as i16;
    m.spend(32 + 16);
    taken(m, d < 0, 4);
    d.wrapping_abs()
}

fn range(m: &mut impl Memory, t: u32) -> i16 {
    m.read_u16(t + L::RANGE) as i16
}

fn timer_up(m: &mut impl Memory, t: u32) -> bool {
    (m.read_u16(t + L::TIMER) as i16) <= 0
}

/// Looks for a player in box `bbox` leaving a0 like the original.
fn in_box(m: &mut impl Machine, t: u32, bbox: u32) -> Option<u32> {
    let p = pickup::player_in_box(m, t, bbox);
    player_regs(m, p);
    let mut r = m.regs();
    r.a[1] = bbox;
    m.set_regs(r);
    p
}

fn nearest(m: &mut impl Machine, t: u32) -> Option<u32> {
    let p = pickup::nearest_player_x(m, t);
    player_regs(m, p);
    p
}

fn player_regs(m: &mut impl Machine, p: Option<u32>) {
    let mut r = m.regs();
    r.a[0] = p.unwrap_or(crate::layout::PLAYER_ENTITY[1]);
    m.set_regs(r);
}

/// Can he bash with the shield (mode 0, player low and near)? `zone`: also
/// requires being on screen. Original: `ShieldSoldier_CanAttackA_068020` (and
/// `+$14`).
fn can_bash(m: &mut impl Machine, t: u32, zone: bool) -> bool {
    m.spend(36);
    if !ready(m, t, zone, 0) {
        return false;
    }
    m.spend(36);
    let p = in_box(m, t, L::BOX_LOW);
    branch(m, p.is_none());
    let Some(p) = p else { return false };
    m.spend(28);
    let far = abs_dx(m, t, p) > range(m, t);
    !branch(m, far)
}

/// Like [`can_bash`] without checking the distance. Original:
/// `ShieldSoldier_CanAttackB_068070`.
fn can_bash_b(m: &mut impl Machine, t: u32) -> bool {
    m.spend(36);
    if !ready(m, t, true, 0) {
        return false;
    }
    m.spend(36);
    let none = in_box(m, t, L::BOX_LOW).is_none();
    !branch(m, none)
}

/// Can he fire (mode 1, player in the high box)? Original:
/// `ShieldSoldier_CanAttackC_0680a4` (and `+$14`).
fn can_shoot(m: &mut impl Machine, t: u32, zone: bool) -> bool {
    m.spend(36);
    if !ready(m, t, zone, 1) {
        return false;
    }
    m.spend(36);
    let none = in_box(m, t, L::BOX_HIGH).is_none();
    !branch(m, none)
}

/// The nearest player, with the `bcs` that checks whether there is one and the
/// cycles of leaving the queries that start with it.
fn nearest_or_out(m: &mut impl Machine, t: u32) -> Option<u32> {
    m.spend(16 + 36);
    let p = nearest(m, t);
    branch(m, p.is_none());
    p
}

/// Is there no player, or are they within reach? Original:
/// `ShieldSoldier_PlayerFar_0680e8`.
fn player_in_range(m: &mut impl Machine, t: u32) -> bool {
    let Some(p) = nearest_or_out(m, t) else { return true };
    m.spend(28);
    let near = abs_dx(m, t, p) <= range(m, t);
    branch(m, near)
}

/// Is the player beyond reach (+16)? Original:
/// `ShieldSoldier_PlayerNear_06810a`.
fn player_beyond(m: &mut impl Machine, t: u32) -> bool {
    let Some(p) = nearest_or_out(m, t) else { return false };
    m.spend(36);
    let far = abs_dx(m, t, p).wrapping_sub(L::FAR_SLACK as i16) > range(m, t);
    branch(m, far)
}

/// Is there no player, are they out of reach, or is the soldier at the edge?
/// Original: `ShieldSoldier_PlayerFarOrEdge_068130`.
fn stop_backing(m: &mut impl Machine, t: u32) -> bool {
    let Some(p) = nearest_or_out(m, t) else { return true };
    m.spend(28);
    let far = abs_dx(m, t, p) > range(m, t);
    if branch(m, far) {
        return true;
    }
    m.spend(16);
    let edge = at_edge(m, t);
    branch(m, edge)
}

/// Is the player too close (and there is room to retreat)? Original:
/// `ShieldSoldier_PlayerNearEdge_06815a`.
fn too_close(m: &mut impl Machine, t: u32) -> bool {
    let Some(p) = nearest_or_out(m, t) else { return false };
    m.spend(16);
    let edge = at_edge(m, t);
    if branch(m, edge) {
        return false;
    }
    m.spend(32);
    let far = abs_dx(m, t, p).wrapping_add(L::EDGE_SLACK as i16) > range(m, t);
    !branch(m, far)
}

/// After 15 frames, is there a player in the near box and not in the far one?
/// Original: `ShieldSoldier_GuardTick_068186`.
fn guard_tick(m: &mut impl Machine, t: u32) -> bool {
    m.spend(28 + 36);
    let g = m.read_u16(t + L::GUARD).wrapping_add(1);
    m.write_u16(t + L::GUARD, g);
    if branch(m, (g as i16) < L::GUARD_MAX) {
        return false;
    }
    m.spend(48);
    m.write_u16(t + L::GUARD, L::GUARD_MAX as u16);
    let far = in_box(m, t, L::BOX_FAR).is_some();
    if branch(m, far) {
        return false;
    }
    m.spend(36);
    let none = in_box(m, t, L::BOX_NEAR).is_none();
    !branch(m, none)
}

/// Has he been off the ground for several frames? (as in the original, the
/// counter goes to zero if it does not reach 3). Original:
/// `ShieldSoldier_FallCheck_0681c6`.
fn fall_check(m: &mut impl Machine, t: u32) -> bool {
    m.spend(16);
    let air = prisoner::probe(m, t);
    if taken(m, air, 28) {
        let n = m.read_u8(t + L::AIR).wrapping_add(1);
        m.write_u8(t + L::AIR, n);
        if taken(m, n as i8 >= L::AIR_FRAMES, 36) {
            return true;
        }
    }
    m.spend(48);
    m.write_u8(t + L::AIR, 0);
    false
}

/// Drops his item (once). Original: `ShieldSoldier_DropItem_068260`.
fn drop_item(m: &mut impl Machine, t: u32, launch: bool) {
    m.spend(12 + 16);
    let done = m.read_u8(t + L::DROPPED) != 0;
    if branch(m, done) {
        return;
    }
    let k = m.read_u8(t + L::KIND);
    m.spend(32);
    let o = items::spawn_here(m, t, k, L::ITEM_FIELD);
    taken(m, o.is_some(), if launch { 40 } else { 24 });
    let Some(o) = o else { return };
    let mut r = m.regs();
    r.a[0] = o;
    m.set_regs(r);
    let dy = if launch { L::DROP_B_DY } else { L::DROP_DY };
    let y = m.read_u16(o + L::Y).wrapping_add(dy);
    m.write_u16(o + L::Y, y);
    if launch {
        m.write_u16(o + L::VEL_Y, L::DROP_B_VY);
    }
    m.write_u8(t + L::DROPPED, 1);
}

/// The shield breaks: smoke and a piece. Called by the shield's script.
/// Original: `Shield_Break_068206`.
pub fn shield_break(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(152 + 28);
    sound::play(m, L::SND_BREAK);
    let s = tasks::spawn(m, L::SMOKE, t);
    anim::copy_sprite_pos(m, t, s);
    let d = tasks::spawn(m, L::DEBRIS, t);
    anim::copy_sprite_pos(m, t, d);
    let y = m.read_u16(d + L::Y).wrapping_add(L::BREAK_DY);
    m.write_u16(d + L::Y, y);
    let right = facing_right(m, t);
    let dx = if taken(m, right, 4) { L::BREAK_DX.wrapping_neg() } else { L::BREAK_DX };
    let nx = m.read_u16(d + L::X).wrapping_add(dx);
    m.write_u16(d + L::X, nx);
    let mut r = m.regs();
    r.a[0] = d;
    m.set_regs(r);
    Flow::Return
}

// ---------------------------------------------------------------------------
// Common ends of the soldier's states.
// ---------------------------------------------------------------------------

/// Hit on the shield, contact, follows the scene and animates: the start of
/// nearly all the loops. Returns whether the script has ended.
fn pre(m: &mut impl Machine, t: u32) -> bool {
    m.spend(64);
    take_shield_hit(m, t);
    shield_contact(m, t);
    scroll_probe(m, t);
    anim::step(m, t)
}

/// If off the ground for several frames, starts falling (`fall` = state).
fn check_fall(m: &mut impl Machine, t: u32, fall: u32) {
    m.spend(16);
    let go = fall_check(m, t);
    when(m, t, go, fall);
}

/// End: timer, hit sound, death and removal out of view. With `hurt` (only in
/// the main loop) the hit pushes him back. Original:
/// `ShieldSoldier_Tail_0675e4__L06760e` /
/// `ShieldSoldierB_Tail_067b0a__L067b34`.
fn tail(m: &mut impl Machine, t: u32, hurt: Option<usize>) -> Flow {
    m.spend(28);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    let side = fort::hit_side(m, t);
    let mut r = m.regs();
    r.d[0] = (r.d[0] & 0xFFFF_0000) | u32::from(side.unwrap_or(0));
    m.set_regs(r);
    if taken(m, side.is_some(), if hurt.is_some() { 96 } else { 52 }) {
        let f = m.read_u8(t + L::FLAGS_13);
        m.write_u8(t + L::FLAGS_13, f & !L::HIT);
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        if let Some(v) = hurt {
            let light = m.read_u8(t + L::ATTACK_CLASS) != 1;
            let h = if taken(m, light, 28) { L::HURT_B[v] } else { L::HURT_A[v] };
            set_handler(m, t, h);
        }
    }
    m.spend(16);
    let dead = fort::dead(m, t);
    if branch(m, dead) {
        return die(m, t);
    }
    m.spend(40 + 16);
    let mut r = m.regs();
    r.a[0] = L::MARGINS;
    m.set_regs(r);
    let out = items::out_of_view(m, t, Some(L::MARGINS));
    when(m, t, out, L::GONE);
    Flow::Return
}

/// Dies: drops the item and goes to the soldier's death (or that of the
/// alternative type). Original: `ShieldSoldier_Die_067692`.
fn die(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(56);
    m.write_u8(t + L::ALIVE, 0);
    let f = m.read_u8(t + L::FLAGS_13);
    m.write_u8(t + L::FLAGS_13, f | L::HIT);
    drop_item(m, t, false);
    let normal = m.read_u8(t + L::KIND) == 0;
    if branch(m, normal) {
        m.spend(32);
        soldier::check_death(m, t);
    } else {
        m.spend(48);
        set_handler(m, t, L::DEAD_HANDLER);
    }
    Flow::Return
}

/// State that waits for the script to end and goes back to `next`.
fn wait_script(m: &mut impl Machine, v: usize, next: u32) -> Flow {
    let t = m.task_register();
    let done = pre(m, t);
    when(m, t, done, next);
    check_fall(m, t, L::FALL[v]);
    m.spend(10);
    tail(m, t, None)
}

// ---------------------------------------------------------------------------
// Altas.
// ---------------------------------------------------------------------------

/// Template $6C: shield soldier who advances and retreats. Original:
/// `ShieldSoldier_Tmpl6C_0670d2`.
pub fn init(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80 + 12);
    setup(m, t);
    let r = soldier::by_difficulty(m, t, L::D_RANGE);
    m.write_u16(t + L::RANGE, r);
    let high = m.read_u8(t + L::MODE) != 0;
    if taken(m, high, 12) {
        m.write_u16(t + L::RANGE, L::RANGE_HIGH);
    }
    let go = m.read_u8(t + L::RUN) == 0;
    if branch(m, go) {
        return run(m, 0);
    }
    main(m, 0)
}

/// Template $6D: shield soldier standing still or running to his place.
/// Original: `ShieldSoldier_Tmpl6D_0676ba`.
pub fn init_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    setup(m, t);
    let go = m.read_u8(t + L::RUN) != 0;
    if branch(m, go) {
        return run(m, 1);
    }
    main(m, 1)
}

// ---------------------------------------------------------------------------
// States of the soldier (`v` = 0 template $6C, 1 template $6D).
// ---------------------------------------------------------------------------

/// On guard, deciding what to do. Original:
/// `ShieldSoldier_Tmpl6C_0670d2__L0670fe` /
/// `ShieldSoldier_Tmpl6D_0676ba__L0676c6`.
pub fn main(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(64);
    enter(m, t, L::S_MAIN, L::MAIN_LOOP[v]);
    main_loop(m, v)
}

pub fn main_loop(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    pre(m, t);
    if v == 0 {
        m.spend(12);
        let still = m.read_u8(t + L::RUN) == 0;
        if taken(m, still, 0) {
            m.spend(16);
            let go = too_close(m, t);
            when(m, t, go, L::BACK);
            m.spend(16);
            let go = player_beyond(m, t);
            when(m, t, go, L::RUN_ST[0]);
        }
        m.spend(16);
        let go = guard_tick(m, t);
        when(m, t, go, L::GUARD_ST[0]);
        m.spend(16);
        let go = can_bash(m, t, true);
        when(m, t, go, L::CROUCH[0]);
    } else {
        m.spend(16);
        let go = guard_tick(m, t);
        when(m, t, go, L::GUARD_ST[1]);
        m.spend(16);
        let go = can_bash_b(m, t);
        when(m, t, go, L::CROUCH[1]);
    }
    m.spend(16);
    let go = can_shoot(m, t, true);
    when(m, t, go, L::AIM[v]);
    check_fall(m, t, L::FALL[v]);
    tail(m, t, Some(v))
}

/// Covers with the shield until the script ends. Original:
/// `ShieldSoldier_Guard_0671dc` / `ShieldSoldierB_Guard_067780`.
pub fn guard(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::GUARD, 0);
    enter(m, t, L::S_GUARD, L::GUARD_LOOP[v]);
    guard_loop(m, v)
}

pub fn guard_loop(m: &mut impl Machine, v: usize) -> Flow {
    wait_script(m, v, L::MAIN[v])
}

/// Falls until touching ground. Original: `ShieldSoldier_Fall_067220` /
/// `ShieldSoldierB_Fall_067aae`.
pub fn fall(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(64);
    enter(m, t, L::S_FALL, L::FALL_LOOP[v]);
    fall_loop(m, v)
}

pub fn fall_loop(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(48 + 26);
    take_shield_hit(m, t);
    shield_contact(m, t);
    let down = collision::fall(m, t);
    when(m, t, down, if v == 0 { L::MAIN[0] } else { L::RUN_ST[1] });
    anim::step(m, t);
    tail(m, t, None)
}

/// Runs: $6C towards the player, $6D to his destination X. Original:
/// `ShieldSoldier_Fall_067220__L067254` / `ShieldSoldierB_Run_0677c4`.
pub fn run(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(96);
    run_speed(m, t);
    m.write_u32(t + L::HITBOX, L::HITBOX_RUN);
    enter(m, t, L::S_RUN, L::RUN_LOOP[v]);
    run_loop(m, v)
}

pub fn run_loop(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(64 + 10);
    take_shield_hit(m, t);
    shield_contact(m, t);
    scroll_probe_walk(m, t);
    anim::step(m, t);
    if v == 0 {
        m.spend(16);
        let go = can_bash(m, t, false);
        when(m, t, go, L::LAND[0]);
        m.spend(16);
        let go = can_shoot(m, t, false);
        when(m, t, go, L::LAND[0]);
        m.spend(16);
        let go = guard_tick(m, t);
        when(m, t, go, L::LAND[0]);
        m.spend(16);
        let go = player_in_range(m, t);
        when(m, t, go, L::LAND[0]);
        check_fall(m, t, L::FALL[0]);
        stand_hitbox_unless_running(m, t, 0);
    } else {
        let goal = (u16::from(m.read_u8(t + L::RUN)) << 4) as i16;
        let x = x(m, t);
        let right = facing_right(m, t);
        m.spend(50 + 12);
        branch(m, right);
        if !branch(m, goal > x) && !right {
            m.spend(10);
        }
        if (goal > x) != right {
            m.spend(28);
            set_handler(m, t, L::LAND[1]);
        }
        stand_hitbox_unless_running(m, t, 1);
        check_fall(m, t, L::FALL[1]);
    }
    tail(m, t, None)
}

fn stand_hitbox_unless_running(m: &mut impl Memory, t: u32, v: usize) {
    m.spend(16);
    let stopped = handler(m, t) != L::RUN_LOOP[v];
    if taken(m, stopped, 16) {
        m.write_u32(t + L::HITBOX, L::HITBOX_STAND);
    }
}

/// Brakes on stopping running. Original: `ShieldSoldier_Land_0672e0` /
/// `ShieldSoldierB_Land_067846`.
pub fn land(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(80);
    manual_icons::stop_motion(m, t);
    enter(m, t, L::S_LAND, L::LAND_LOOP[v]);
    land_loop(m, v)
}

pub fn land_loop(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(32 + 10);
    if v == 0 {
        scroll_probe(m, t);
    } else {
        scene(m, t);
    }
    let go = anim::step(m, t);
    when(m, t, go, L::MAIN[v]);
    check_fall(m, t, L::FALL[v]);
    tail(m, t, None)
}

/// Retreats ($6C only) while the player is too close. Original:
/// `ShieldSoldier_Land_0672e0__L06731e`.
pub fn back(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    run_speed(m, t);
    let v = m.read_u16(t + L::VEL_X).wrapping_neg();
    m.write_u16(t + L::VEL_X, v);
    enter(m, t, L::S_BACK, L::BACK_LOOP);
    back_loop(m)
}

pub fn back_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64 + 10);
    take_shield_hit(m, t);
    shield_contact(m, t);
    scroll_probe_walk(m, t);
    anim::step(m, t);
    m.spend(16);
    let go = stop_backing(m, t);
    when(m, t, go, L::MAIN[0]);
    m.spend(16);
    let go = can_bash(m, t, true);
    when(m, t, go, L::CROUCH[0]);
    m.spend(16);
    let go = can_shoot(m, t, true);
    when(m, t, go, L::AIM[0]);
    m.spend(16);
    let go = guard_tick(m, t);
    when(m, t, go, L::GUARD_ST[0]);
    check_fall(m, t, L::FALL[0]);
    tail(m, t, None)
}

/// Crouches to bash with the shield (`+$82` times). Original:
/// `ShieldSoldier_Crouch_067394` / `ShieldSoldierB_Land_067846__L067886`.
pub fn crouch(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(112);
    let n = soldier::by_difficulty(m, t, L::D_CROUCH);
    m.write_u8(t + L::COUNT, n as u8);
    enter(m, t, L::S_CROUCH, L::CROUCH_LOOP[v]);
    crouch_loop(m, v)
}

pub fn crouch_loop(m: &mut impl Machine, v: usize) -> Flow {
    wait_script(m, v, L::HOLD[v])
}

/// Repeats the crouched bash until `+$82` runs out. Original:
/// `ShieldSoldier_CrouchHold_0673e4` / `ShieldSoldierB_CrouchHold_0678d6`.
pub fn hold(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(112);
    let n = soldier::by_difficulty(m, t, L::D_HOLD);
    m.write_u16(t + L::TIMER, n);
    enter(m, t, L::S_HOLD, L::HOLD_LOOP[v]);
    hold_loop(m, v)
}

pub fn hold_loop(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(10);
    let fall = repeat(m, t, v, L::HOLD[v], L::RISE[v]);
    check_fall(m, t, L::FALL[fall]);
    tail(m, t, None)
}

/// When the script (and the timer) ends, repeats state `again` or, with `+$82`
/// used up, goes to `next`. Returns which fall table it uses: $6D, with the
/// script finished but the timer still running, jumps to $6C's code (and falls
/// with its state).
fn repeat(m: &mut impl Machine, t: u32, v: usize, again: u32, next: u32) -> usize {
    let done = pre(m, t);
    if !taken(m, done, 16) {
        return v;
    }
    let wait = !timer_up(m, t);
    if branch(m, wait) {
        return 0;
    }
    m.spend(56);
    set_handler(m, t, again);
    let n = m.read_u8(t + L::COUNT).wrapping_sub(1);
    m.write_u8(t + L::COUNT, n);
    when(m, t, n as i8 <= 0, next);
    v
}

/// Stands up. Original: `ShieldSoldier_Rise_067452` /
/// `ShieldSoldierB_Rise_067944`.
pub fn rise(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(112);
    let n = soldier::by_difficulty(m, t, L::D_RISE);
    m.write_u16(t + L::TIMER, n);
    enter(m, t, L::S_RISE, L::RISE_LOOP[v]);
    rise_loop(m, v)
}

pub fn rise_loop(m: &mut impl Machine, v: usize) -> Flow {
    wait_script(m, v, L::MAIN[v])
}

/// Apunta (`+$82` disparos). Original: `ShieldSoldier_Aim_0674a2` /
/// `ShieldSoldierB_Rise_067944__L067994`.
pub fn aim(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(112);
    let n = soldier::by_difficulty(m, t, L::D_AIM);
    m.write_u8(t + L::COUNT, n as u8);
    enter(m, t, L::S_AIM, L::AIM_LOOP[v]);
    aim_loop(m, v)
}

pub fn aim_loop(m: &mut impl Machine, v: usize) -> Flow {
    wait_script(m, v, L::ATTACK[v])
}

/// Shoots until `+$82` runs out. Original: `ShieldSoldier_Attack_0674f2` /
/// `ShieldSoldierB_Attack_0679e4`.
pub fn attack(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(112);
    let n = soldier::by_difficulty(m, t, L::D_ATTACK);
    m.write_u16(t + L::TIMER, n);
    enter(m, t, L::S_ATTACK, L::ATTACK_LOOP[v]);
    attack_loop(m, v)
}

pub fn attack_loop(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(32 + 10);
    let fall = repeat(m, t, v, L::ATTACK[v], L::RECOVER[v]);
    slug::clear_flags13(m, t);
    let d1 = m.regs().d[1] as u8;
    let (o, a, d1) = hits::run_attack_list_d1(m, t, d1);
    let mut r = m.regs();
    r.d[7] = o as i32 as u32;
    r.a[0] = a;
    r.d[1] = (r.d[1] & 0xFFFF_FF00) | u32::from(d1);
    m.set_regs(r);
    check_fall(m, t, L::FALL[fall]);
    tail(m, t, None)
}

/// Goes back on guard after firing. Original: `ShieldSoldier_Recover_06756c` /
/// `ShieldSoldierB_Recover_067a5e`.
pub fn recover(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(112);
    let n = soldier::by_difficulty(m, t, L::D_RECOVER);
    m.write_u16(t + L::TIMER, n);
    enter(m, t, L::S_RECOVER, L::RECOVER_LOOP[v]);
    recover_loop(m, v)
}

pub fn recover_loop(m: &mut impl Machine, v: usize) -> Flow {
    wait_script(m, v, L::MAIN[v])
}

/// Pushed back by a hit (`heavy`: attack class 1). Original:
/// `ShieldSoldier_Recover_06756c__L0675bc` / `__L0675d2` y
/// `ShieldSoldierB_Fall_067aae__L067ae2` / `__L067af8`.
pub fn hurt(m: &mut impl Machine, v: usize, heavy: bool) -> Flow {
    let t = m.task_register();
    m.spend(if heavy { 74 } else { 64 });
    enter(m, t, if heavy { L::S_HURT_A } else { L::S_HURT_B }, L::TAIL[v]);
    after_hurt(m, v)
}

/// Original: `ShieldSoldier_Tail_0675e4` / `ShieldSoldierB_Tail_067b0a`.
pub fn after_hurt(m: &mut impl Machine, v: usize) -> Flow {
    // Like `wait_script`, but falls into the end without jumping.
    let t = m.task_register();
    let done = pre(m, t);
    when(m, t, done, L::MAIN[v]);
    check_fall(m, t, L::FALL[v]);
    tail(m, t, None)
}

/// Has lost the shield: drops the item and, when the script ends, flees.
/// Original: `ShieldSoldier_ShieldLost_067656`.
pub fn lost(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    drop_item(m, t, true);
    enter(m, t, L::S_LOST, L::LOST_LOOP);
    lost_loop(m)
}

pub fn lost_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 26);
    scroll_probe(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::FLEE);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    tail(m, t, None)
}

/// Flees like a normal soldier. Original: `ShieldSoldier_ToFlee_06768c`.
pub fn flee(m: &mut impl Machine) -> Flow {
    m.spend(8);
    let mut r = m.regs();
    r.a[5] = C::SCRATCH_BASE;
    m.set_regs(r);
    soldier::spawn_variant(m, 2)
}

/// End of the task (`$067B7C`).
pub fn gone(m: &mut impl Machine) -> Flow {
    m.spend(8);
    tasks::finish(m)
}

/// End of the task and its children (`$067B84`, `Shield_Free_067e7a`).
pub fn free(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

/// [`free`] through the `bra` at `$067E7A` (`Shield_Free_067e7a`).
pub fn free_far(m: &mut impl Machine) -> Flow {
    m.spend(10);
    free(m)
}

// ---------------------------------------------------------------------------
// The shield and its pieces.
// ---------------------------------------------------------------------------

/// The shield: copies the soldier's position, posture and attacks; if it is
/// smashed, the soldier flees and the shield flies off. Original:
/// `Shield_Init_067b92`.
pub fn shield_init(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28 + 92);
    let o = m.read_u32(t + T::OWNER);
    let alt = m.read_u8(o + L::KIND) != 0;
    gfx_by_kind(m, t, alt);
    let hp = soldier::by_difficulty(m, t, L::D_SHIELD_HP);
    m.write_u16(t + L::HP, hp);
    m.write_u32(t + L::HITBOX, L::SHIELD_HITBOX);
    set_handler(m, t, L::SHIELD_LOOP);
    shield_loop(m)
}

pub fn shield_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68 + 32 + 16 + 28 + 16 + 16 + 152);
    let o = m.read_u32(t + T::OWNER);
    for off in [L::X, L::Y] {
        let v = m.read_u16(o + off);
        m.write_u16(t + off, v);
    }
    for off in [L::POS_BYTES[0], L::POS_BYTES[1], L::FACING] {
        let v = m.read_u8(o + off);
        m.write_u8(t + off, v);
    }
    let a = m.read_u16(o + L::ATTR);
    m.write_u16(t + L::ATTR, a);
    let atk = m.read_u32(o + L::ATTACKS);
    m.write_u32(t + L::ATTACKS, atk);
    let pose = m.read_u8(o + L::POSE);
    let mut a0 = o;
    let changed = pose != m.read_u8(t + L::POSE);
    if taken(m, changed, 58) {
        m.write_u8(t + L::POSE, pose);
        a0 = m.read_u32(L::SHIELD_POSES + (u32::from(pose & 7) << 2));
        if taken(m, a0 != L::NO_SCRIPT, 16) {
            anim::start(m, t, a0);
        }
    }
    let mut r = m.regs();
    r.a[0] = a0;
    m.set_regs(r);
    anim::step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 16) {
        let f = m.read_u8(t + L::FLAGS_13);
        m.write_u8(t + L::FLAGS_13, f & !L::HIT);
    }
    let dead = fort::dead(m, t);
    if taken(m, dead, 56) {
        set_handler(m, o, L::LOST);
        set_handler(m, t, L::FLY);
    }
    let orphan = m.read_u8(o + L::ALIVE) == 0;
    when(m, t, orphan, L::FLY);
    let h = m.read_u32(o + T::HANDLER);
    let mut r = m.regs();
    r.a[0] = o;
    m.set_regs(r);
    // `$05E45A`: the three comparisons, until one matches.
    m.spend(16 + 36);
    for i in L::INACTIVE {
        m.spend(16);
        if branch(m, h == i) {
            break;
        }
    }
    when(m, t, L::INACTIVE.contains(&h), L::FREE);
    Flow::Return
}

/// End of the loose shield's states: removed out of view.
fn piece_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(20 + 16);
    let out = items::out_of_view_seen(m, t, None);
    when(m, t, out, L::FREE);
    let mut r = m.regs();
    r.a[0] = crate::layout::items::DEFAULT_MARGINS;
    m.set_regs(r);
    Flow::Return
}

fn launch(m: &mut impl Machine, t: u32, vy: u16, ay: u16, h: u32) {
    let vx = player_death::set_vx_facing(m, t, L::SHIELD_VX);
    let mut r = m.regs();
    r.d[0] = (r.d[0] & 0xFFFF_0000) | u32::from(vx);
    m.set_regs(r);
    m.write_u16(t + L::VEL_Y, vy);
    m.write_u16(t + L::ACC_Y, ay);
    m.write_u16(t + L::ACC_X, 0);
    enter(m, t, L::S_FLY, h);
}

/// The shield is thrown off. Original: `Shield_FlyOff_067c7c`.
pub fn fly(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(164);
    let nx = m.read_u16(t + L::X).wrapping_add(L::FLY_DX);
    m.write_u16(t + L::X, nx);
    let ny = m.read_u16(t + L::Y).wrapping_add(L::FLY_DY);
    m.write_u16(t + L::Y, ny);
    launch(m, t, L::FLY_VY, L::FLY_AY, L::FLY_LOOP);
    fly_loop(m)
}

pub fn fly_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let go = collision::fall(m, t);
    when(m, t, go, L::BOUNCE);
    anim::step(m, t);
    piece_tail(m, t)
}

/// Bounces once. Original: `Shield_Bounce_067ce8`.
pub fn bounce(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(132);
    launch(m, t, L::BOUNCE_VY, L::BOUNCE_AY, L::BOUNCE_LOOP);
    bounce_loop(m)
}

pub fn bounce_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 26);
    let go = collision::fall(m, t);
    when(m, t, go, L::BLINK_ST);
    anim::step(m, t);
    piece_tail(m, t)
}

/// Blinks on the ground and disappears. Original: `Shield_Blink_067d32`.
pub fn blink(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + L::BLINK, L::BLINK_FRAMES);
    set_handler(m, t, L::BLINK_LOOP);
    blink_loop(m)
}

pub fn blink_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36 + 28 + 10);
    scene(m, t);
    let odd = m.read_u8(L::FRAME_COUNTER) & 1 != 0;
    if taken(m, odd, 16) {
        anim::step(m, t);
    }
    let n = m.read_u16(t + L::BLINK).wrapping_sub(1);
    m.write_u16(t + L::BLINK, n);
    let go = n as i16 <= 0;
    when(m, t, go, L::FREE);
    piece_tail(m, t)
}

/// Piece of the broken shield, thrown off and causing damage. Original:
/// `Shield_Debris_067d6e`.
pub fn debris(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120 + 136);
    let f = m.read_u8(t + L::FLAGS_6B);
    m.write_u8(t + L::FLAGS_6B, f | L::FLAGS_6B_DEBRIS);
    piece_attr(m, t, L::ATTR_DEBRIS);
    let v = soldier::by_difficulty(m, t, L::D_DEBRIS_VX);
    let left = !facing_right(m, t);
    let vx = if taken(m, left, 4) { v.wrapping_neg() } else { v };
    m.write_u16(t + L::VEL_X, vx);
    for g in L::GFX_DEBRIS {
        anim::alloc_entry(m, t, g);
    }
    enter(m, t, L::S_DEBRIS, L::DEBRIS_LOOP);
    debris_loop(m)
}

fn piece_attr(m: &mut impl Memory, t: u32, attr: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | L::PRIO_PIECE);
}

pub fn debris_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 48);
    let mut r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    r.a[5] = C::SCRATCH_BASE;
    m.set_regs(r);
    let go = super::motion::on_entity_pos(m, t, |m| super::motion::move_e_probe(m, t, at));
    when(m, t, go, L::FREE2);
    anim::step(m, t);
    let d1 = m.regs().d[1] as u8;
    let (o, a, d1) = hits::run_attack_list_d1(m, t, d1);
    let mut r = m.regs();
    r.d[7] = o as i32 as u32;
    r.a[0] = a;
    r.d[1] = (r.d[1] & 0xFFFF_FF00) | u32::from(d1);
    m.set_regs(r);
    let go = m.read_u8(t + L::FLAGS_13) & L::SPENT != 0;
    when(m, t, go, L::FREE2);
    piece_tail(m, t)
}

/// Smoke of the shield on breaking. Original: `Shield_Smoke_067e1a`.
pub fn smoke(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    piece_attr(m, t, L::ATTR_SMOKE);
    anim::alloc_entry(m, t, L::GFX_SMOKE);
    enter(m, t, L::S_SMOKE, L::SMOKE_LOOP);
    smoke_loop(m)
}

pub fn smoke_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::FREE);
    piece_tail(m, t)
}

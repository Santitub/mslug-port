//! Flying squad: a leader who flies in, stays in formation swaying and launches
//! attacks (swoops, turns, regrouping) while publishing orders to its eight
//! members in slots `+$80`…`+$87`. Members follow the leader with their offset,
//! change script with each order and report arrival in the leader's `+$21`
//! mask. If the leader falls (between X `$90`–`$120`, with some player active)
//! it crashes and explodes, and order `$8A` finishes all the members.
//!
//! Original: `SquadLeader_*` (`asm/pow/results_squadleader_03daa8.s`,
//! `$0403E4`–`$040EF0`), `SquadMember_*`
//! (`asm/enemies/squad/member_states_040f00.s`) and the common movement
//! `Squad_*` / `SquadAnim_*` (`asm/enemies/squad/wave_motion_041c1a.s` and
//! `spawn_states_041fb4.s` up to `Squad_PollSharedState_041FF6`). The islands
//! of the routines (`SetHandlerRts_*`, `JsrPcThunk_*`, `SetXN_*`...) come from
//! disassembling the ROM.

use super::{anim, banner, boss_part, explosion, fort, hits, human_death, items, m5_boss, manual_icons, motion, path_script, pickup, platforms,
            rng, slug, sound, soldier, spawner, squad, tank, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{flying_squad as L, task as T};
use crate::mem::{Flow, Machine, Memory};

// --- Field helpers ----------------------------------------------------------

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn add16(m: &mut impl Memory, a: u32, v: u16) {
    let x = m.read_u16(a).wrapping_add(v);
    m.write_u16(a, x);
}

fn set_bit(m: &mut impl Memory, a: u32, b: u8) {
    let v = m.read_u8(a) | (1 << (b & 7));
    m.write_u8(a, v);
}

fn clear_bit(m: &mut impl Memory, a: u32, b: u8) {
    let v = m.read_u8(a) & !(1 << (b & 7));
    m.write_u8(a, v);
}

fn bit(m: &mut impl Memory, a: u32, b: u8) -> bool {
    m.read_u8(a) & (1 << b) != 0
}

/// `subq.w #1` and `> 0` (signed).
fn count_down(m: &mut impl Memory, t: u32) -> bool {
    add16(m, t + L::TIMER, 0xFFFF);
    m.read_u16(t + L::TIMER) as i16 > 0
}

/// Sprite attribute and layer (bits 2–4 of `+$38`).
fn layer(m: &mut impl Memory, t: u32, attr: u16, bits: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::LAYER_KEEP) | bits);
}

/// Table value by difficulty: the first column, or the second if the leader is
/// already hurt (`+$7C` = `$FF`).
fn by_hurt(m: &mut impl Memory, t: u32, tables: [u32; 2]) -> u16 {
    m.spend(36);
    let k = usize::from(m.read_u8(t + L::MIRROR) == L::MIRRORED);
    taken(m, k == 1, 20);
    soldier::by_difficulty(m, t, tables[k])
}

/// Sets the eight order slots to `v`.
fn fill_slots(m: &mut impl Memory, t: u32, v: u8) {
    for i in 0..L::SLOT_COUNT {
        m.write_u8(t + L::SLOTS + i, v);
    }
}

/// Cell the original leaves in `d3`/`d4` for the movement with collision.
fn cell(m: &mut impl Machine) -> (u16, u16) {
    let r = m.regs();
    (r.d[3] as u16, r.d[4] as u16)
}

/// Movement without resting on the ground (`$027CEE`).
fn move_probe(m: &mut impl Machine, t: u32) -> bool {
    let at = cell(m);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at))
}

/// Movement with gravity that rests on the ground (`$027D50`).
fn move_fall(m: &mut impl Machine, t: u32) -> bool {
    let at = cell(m);
    motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at))
}

/// Angle (0–255) of vector (dx, dy). Original: `Atan2_Angle256_05e018`.
fn atan2(m: &mut impl Memory, dx: u16, dy: u16) -> u16 {
    u16::from(banner::atan2(m, dx, dy))
}

// --- Common movement (`wave_motion_041c1a.s`) -------------------------------

/// Sets the screen point of formation slot `+$89` (X at most `$110`) as the
/// destination. Original: `Squad_ComputeTargetPos_041C1A`.
pub fn target_pos(m: &mut impl Memory, t: u32) {
    m.spend(150);
    let k = u32::from(m.read_u8(t + L::FORMATION_SLOT) & 0xF) * 4;
    let wx = m.read_u16(L::FORMATION + k);
    let wy = m.read_u16(L::FORMATION + k + 2).wrapping_sub(L::FORMATION_Y_BIAS);
    let (mut x, y) = anim::world_to_screen(m, wx, wy);
    if taken(m, x as i16 > L::FORMATION_X_MAX as i16, 4) {
        x = L::FORMATION_X_MAX;
    }
    m.write_u16(t + L::TARGET_X, x);
    m.write_u16(t + L::TARGET_Y, y);
}

/// Picks one of the first four formation slots and a turning speed at random,
/// and heads for it. Original: `Squad_InitFormationSlot_041C52` (with
/// `SetTaskB_041c96`).
pub fn init_slot(m: &mut impl Memory, t: u32) {
    m.spend(226);
    let (r, _) = rng::next(m);
    m.write_u8(t + L::FORMATION_SLOT, (r & 3) as u8);
    target_pos(m, t);
    let (r, _) = rng::next(m);
    let rate = m.read_u16(L::TURN_RATES + u32::from(r & 3) * 2);
    m.write_u16(t + L::SPEED, rate);
    let dx = m.read_u16(t + L::TARGET_X).wrapping_sub(m.read_u16(t + L::X));
    let dy = m.read_u16(t + L::TARGET_Y).wrapping_sub(m.read_u16(t + L::Y));
    let a = atan2(m, dx, dy);
    m.write_u8(t + L::HEADING, a as u8);
}

/// Swoop destination: slot 8 (the target is below) or `$A`, plus a random
/// variant. Original: `Squad_PickSwoopState_041C9C` (with `JsrPcThunk_041cda`).
pub fn pick_swoop(m: &mut impl Memory, t: u32) {
    m.spend(192);
    let (_, target) = tasks::pick_random_alive(m);
    m.write_u8(t + L::FORMATION_SLOT, 4);
    target_pos(m, t);
    let below = m.read_u16(t + L::TARGET_Y) as i16 >= m.read_u16(target + L::Y) as i16;
    let slot = if taken(m, below, 4) { 0xA } else { 8 };
    m.write_u8(t + L::FORMATION_SLOT, slot);
    let (r, _) = rng::next(m);
    let s = m.read_u8(t + L::FORMATION_SLOT).wrapping_add((r & 1) as u8);
    m.write_u8(t + L::FORMATION_SLOT, s);
    target_pos(m, t);
}

/// Flies to the destination turning its heading; `true` (and stopped) if
/// already closer than `near` (distance |dx| + |dy|, unsigned). Original:
/// `Squad_SteerTowardTarget_041CE0` (C = arrived).
pub fn steer(m: &mut impl Memory, t: u32, near: u16) -> bool {
    m.spend(76);
    let dx = m.read_u16(t + L::TARGET_X).wrapping_sub(m.read_u16(t + L::X));
    let dy = m.read_u16(t + L::TARGET_Y).wrapping_sub(m.read_u16(t + L::Y));
    let dist = (dx as i16).unsigned_abs().wrapping_add((dy as i16).unsigned_abs());
    taken(m, (dx as i16) < 0, 4);
    taken(m, (dy as i16) < 0, 8);
    if branch(m, dist < near) {
        halt(m, t);
        return true;
    }
    m.spend(64 + 12 + 52);
    let mut a = atan2(m, dx, dy);
    if taken(m, dy as i16 <= L::STEER_NEAR_DY as i16, 12) {
        m.write_u8(t + L::HEADING, a as u8);
    }
    let h = m.read_u8(t + L::HEADING);
    if taken(m, a as u8 != h, 44 + 32) {
        let step = m.read_u16(t + L::SPEED) << 1;
        let ahead = (a as u8).wrapping_sub(h) as i8 >= 0;
        let turn = if taken(m, ahead, 4) { step } else { step.wrapping_neg() };
        add16(m, t + L::HEADING, turn);
        a = u16::from(m.read_u8(t + L::HEADING));
    }
    squad::sincos_velocity(m, t, a);
    false
}

/// Zeroes the speed. Original: `Squad_HaltVelocity_041D5E` (C = yes).
pub fn halt(m: &mut impl Memory, t: u32) {
    m.spend(60);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::VEL_Y, 0);
}

/// Adds `step` to speed `+$36`, capped at `limit`; `true` on reaching it. The
/// original has an assertion (`trap #15`) for `step` = 0, which the game's
/// tables never give. Original: `Squad_TurnRateStepClamp_041D6C` (C = arrived).
pub fn turn_clamp(m: &mut impl Memory, t: u32, limit: u16, step: u16) -> bool {
    m.spend(38);
    add16(m, t + L::SPEED, step);
    if branch(m, step as i16 > 0) {
        return clamp_hi(m, t, limit);
    }
    m.spend(12);
    let above = (limit as i16) < m.read_u16(t + L::SPEED) as i16;
    if branch(m, above) {
        m.spend(36);
        return false;
    }
    m.spend(48);
    m.write_u16(t + L::SPEED, limit);
    true
}

/// Upper limit of [`turn_clamp`]. Original: `Squad_TurnRateClampHi_041D9E`.
pub fn clamp_hi(m: &mut impl Memory, t: u32, limit: u16) -> bool {
    m.spend(12);
    let below = limit as i16 > m.read_u16(t + L::SPEED) as i16;
    if branch(m, below) {
        m.spend(36);
        return false;
    }
    m.spend(48);
    m.write_u16(t + L::SPEED, limit);
    true
}

/// Vertical sway: stores in `+$8E` this frame's offset (sine of phase `+$7A`,
/// which advances by `phase`, divided by 2^`shift`) and runs a script step with
/// Y shifted; Y always goes back to what it was (members add `+$8E`). Returns
/// what the script says. Original: `Squad_BobYFast_041DB6` /
/// `Squad_BobYWide_041DDC` / `Squad_BobYNarrow_041E02`.
pub fn bob(m: &mut impl Machine, t: u32, phase: u8, shift: u32) -> bool {
    m.spend(match shift { 8 => 128, 6 => 124, _ => 116 });
    let y = m.read_u16(t + L::Y);
    let p = m.read_u8(t + L::BOB_PHASE);
    m.write_u8(t + L::BOB_PHASE, p.wrapping_add(phase));
    let s = (m.read_u16(L::SIN + u32::from(p) * 2) as i16) >> shift;
    bob_apply(m, t, s as u16, y)
}

/// Original: `Squad_BobYApply_041E24` (with `Squad_BobYRestore_041E42`; the
/// saved Y is on the stack).
pub fn bob_apply(m: &mut impl Machine, t: u32, delta: u16, y: u16) -> bool {
    m.spend(96);
    m.write_u16(t + L::BOB, delta);
    add16(m, t + L::Y, delta);
    let c = anim::step(m, t);
    branch(m, c);
    m.write_u16(t + L::Y, y);
    c
}

fn bob_fast(m: &mut impl Machine, t: u32) -> bool {
    bob(m, t, 0x80, 8)
}

fn bob_wide(m: &mut impl Machine, t: u32) -> bool {
    bob(m, t, 0x10, 6)
}

fn bob_narrow(m: &mut impl Machine, t: u32) -> bool {
    bob(m, t, 0x10, 7)
}

/// Goes to attack state `k` (0–5). Original: `Squad_StateDispatch_041E4E` (with
/// its `trap #15` assertion for `k` >= 6, which does not happen).
pub fn dispatch(m: &mut impl Memory, t: u32, k: u16) {
    m.spend(90);
    let h = m.read_u32(L::STATES + u32::from(k) * 4);
    set_handler(m, t, h);
}

/// Attack state by where a random player is relative to slots 4 and 5.
/// Original: `SquadAnim_State4Select_041E70`.
pub fn state_high(m: &mut impl Memory, t: u32) -> u16 {
    m.spend(108);
    let (_, target) = tasks::pick_random_alive(m);
    m.write_u8(t + L::FORMATION_SLOT, 4);
    target_pos(m, t);
    let above = m.read_u16(t + L::TARGET_Y) as i16 > m.read_u16(target + L::Y) as i16;
    if branch(m, above) {
        return state_higher(m, t, target);
    }
    m.spend(32);
    by_hurt(m, t, L::STATE_HIGH)
}

/// Original: `SquadAnim_State5Select_041EB2`.
pub fn state_higher(m: &mut impl Memory, t: u32, target: u32) -> u16 {
    m.spend(92);
    m.write_u8(t + L::FORMATION_SLOT, 5);
    target_pos(m, t);
    let above = m.read_u16(t + L::TARGET_Y) as i16 > m.read_u16(target + L::Y) as i16;
    if branch(m, above) {
        return state_approach(m, t, target);
    }
    m.spend(32);
    by_hurt(m, t, L::STATE_HIGHER)
}

/// Original: `SquadAnim_ApproachSelect_041EEE`.
pub fn state_approach(m: &mut impl Memory, t: u32, target: u32) -> u16 {
    m.spend(32);
    let x = m.read_u16(t + L::X).wrapping_sub(L::CHASE_GAP);
    let near = (x as i16) < m.read_u16(target + L::X) as i16;
    if branch(m, near) {
        return state_arrive(m, t);
    }
    m.spend(32);
    by_hurt(m, t, L::STATE_APPROACH)
}

/// Original: `SquadAnim_ArriveSelect_041F1C`.
pub fn state_arrive(m: &mut impl Memory, t: u32) -> u16 {
    m.spend(32);
    by_hurt(m, t, L::STATE_ARRIVE)
}

/// The member tells the leader it has arrived (bit of its index in `+$21`).
/// Original: `Squad_TagSharedBit_041F3A`.
pub fn tag_arrived(m: &mut impl Memory, t: u32) {
    m.spend(60);
    let leader = m.read_u32(t + L::OWNER);
    let b = m.read_u8(t + L::MEMBER);
    set_bit(m, leader + L::ARRIVED, b);
}

/// Moves heading `+$76` towards `+$78` by `step` (modulo 256); `true` if they
/// already match. Also returns the heading (what is left in `d0`). Original:
/// `Squad_PhaseStepToTarget_041F48` (4) / `Squad_PhaseStepByOne_041F50` (1).
pub fn phase_step(m: &mut impl Memory, t: u32, step: u16) -> (bool, u16) {
    m.spend((if step == 4 { 14 } else { 4 }) + 24);
    let h = m.read_u16(t + L::HEADING);
    let goal = m.read_u16(t + L::HEADING_TARGET);
    if branch(m, h == goal) {
        m.spend(36);
        return (true, h);
    }
    let d = if taken(m, h as i16 >= goal as i16, 4) { step.wrapping_neg() } else { step };
    let h = h.wrapping_add(d) & 0xFF;
    m.write_u16(t + L::HEADING, h);
    m.spend(36 + 36);
    (branch(m, h == goal), h)
}

/// The member follows the leader: its position, priority and mirroring plus its
/// own offset and the leader's sway. Returns the leader. Original:
/// `Squad_ApplyLeaderDelta_041F84`.
pub fn follow<M: Memory>(m: &mut M, t: u32) -> u32 {
    m.spend(148);
    let leader = m5_boss::copy_parent(m, t);
    let off = |m: &mut M, f: u32| m.read_u8(t + f) as i8 as i16 as u16;
    let (da, dx, dy) = (off(m, L::OFFSET_ATTR), off(m, L::OFFSET_X), off(m, L::OFFSET_Y));
    add16(m, t + L::ATTR, da);
    add16(m, t + L::X, dx);
    let b = m.read_u16(leader + L::BOB);
    add16(m, t + L::Y, dy.wrapping_add(b));
    let mirror = m.read_u8(leader + L::MIRROR);
    m.write_u8(t + L::MIRROR, mirror);
    leader
}

/// Creates the eight members at the leader's position with their offset,
/// attribute and index. Returns the last one (what is left in `a0`). Original:
/// `Squad_SpawnEight_041FB4`.
pub fn spawn_members(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(24 + 8 * 184 + 7 * 10 + 8 + 16);
    let mut c = 0;
    for i in 0..L::SLOT_COUNT {
        c = tasks::spawn(m, L::MEMBER_HANDLER, t);
        anim::copy_sprite_pos(m, t, c);
        for (k, f) in [L::OFFSET_X, L::OFFSET_Y, L::OFFSET_ATTR, L::MEMBER].into_iter().enumerate() {
            let v = m.read_u8(L::MEMBER_SETUP + i * 4 + k as u32);
            m.write_u8(c + f, v);
        }
    }
    c
}

/// Reads the order in its slot of the leader; if new, stores it and changes
/// state (those with bit 7 pick a routine from `ORDER_HANDLERS`). Original:
/// `Squad_PollSharedState_041FF6`.
pub fn poll(m: &mut impl Memory, t: u32) {
    m.spend(70);
    let leader = m.read_u32(t + L::OWNER);
    let slot = u32::from(m.read_u8(t + L::MEMBER) & 7);
    let v = m.read_u8(leader + L::SLOTS + slot);
    let same = v == m.read_u8(t + L::ORDER);
    if branch(m, same) {
        m.spend(16);
        return;
    }
    m.spend(68 + 16);
    m.write_u8(t + L::ORDER, v);
    m.write_u8(t + L::ORDER_SEEN, v);
    set_handler(m, t, L::ON_STATE);
    if taken(m, v & 0x80 != 0, 76) {
        let h = m.read_u32(L::ORDER_HANDLERS + u32::from(v & 0x7F) * 4);
        set_handler(m, t, h);
    }
}

/// Shadow and layer by depth `+$34`. Original: `Entity_ShadeBySine_042282`.
pub fn shade(m: &mut impl Memory, t: u32) {
    m.spend(116);
    let mut d = u16::from(m.read_u8(t + L::ANGLE));
    if taken(m, d >= 0x80, 12) {
        d = 0xFF - d;
    }
    if taken(m, d >= 0x40, 12) {
        d = 0x7F - d;
    }
    if taken(m, d < 0x18, 4) {
        d = 0;
    }
    let v = (d << 1).wrapping_add(0x80);
    for f in L::SHADE {
        m.write_u8(t + f, v as u8);
    }
    add16(m, t + L::ATTR, d);
}

/// Animation step by depth `+$34`. Original: `Entity_SineToStep_0422CA`.
pub fn depth_step(m: &mut impl Memory, t: u32) {
    m.spend(68);
    let mut d = u16::from(m.read_u8(t + L::ANGLE));
    if taken(m, d >= 0x80, 12) {
        d = 0xFF - d;
    }
    m.write_u16(t + L::HEADING, d >> 3);
}

// --- Leader -----------------------------------------------------------------

/// Common end of the leader's states: checks the hits and, if it can fall here
/// and there are players, crashes; otherwise recovers with 1 health. Original:
/// `SquadLeader_HitCheck_040b40` (`.L040b68`).
fn hits(m: &mut impl Memory, t: u32) -> Flow {
    m.spend(12);
    m.write_u8(t + L::HEARTBEAT, 0);
    hits_tail(m, t, true)
}

/// Like [`hits`], but unable to fall (`.L040bc4`).
fn hits_safe(m: &mut impl Memory, t: u32) -> Flow {
    hits_tail(m, t, false)
}

fn hits_tail(m: &mut impl Memory, t: u32, can_die: bool) -> Flow {
    m.spend(84);
    fort::hit_side(m, t);
    clear_bit(m, t + L::FLAGS_13, 3);
    fort::hit_sound(m, t, L::HIT_SOUNDS);
    let dead = fort::dead(m, t);
    if branch(m, !dead) {
        m.spend(16);
        return Flow::Return;
    }
    let x = m.read_u16(t + L::X) as i16;
    if can_die && can_fall(m, x) {
        m.spend(38 + 16);
        set_handler(m, t, L::DEATH);
        return Flow::Return;
    }
    m.spend(if can_die { 0 } else { 10 } + 28 + 16);
    m.write_u16(t + L::HP, 1);
    clear_bit(m, t + L::FLAGS_13, 0);
    Flow::Return
}

/// Would it fall in view and with some player active?
fn can_fall(m: &mut impl Memory, x: i16) -> bool {
    m.spend(16);
    if branch(m, x < L::DIE_X.0 as i16) {
        return false;
    }
    m.spend(16);
    if branch(m, x > L::DIE_X.1 as i16) {
        return false;
    }
    m.spend(16);
    let ready = any_player_ready(m);
    !branch(m, !ready)
}

/// Is there an active player who is not falling (bit 0 of `+$13`)? Original:
/// `$05E366` (C = none).
pub fn any_player_ready(m: &mut impl Memory) -> bool {
    m.spend(36);
    (0..2).any(|p| {
        m.spend(20);
        let e = tasks::player_task_if_alive(m, p);
        if branch(m, e.is_none()) {
            return false;
        }
        m.spend(16);
        let falling = e.is_some_and(|e| m.read_u8(e + L::FLAGS_13) & 1 != 0);
        !branch(m, falling)
    })
}

/// Leader setup: graphics, health, the hanging part, the eight members (all
/// without orders) and a one-second wait. Original: `SquadLeader_Spawn_0403e4`.
pub fn spawn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(412);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u16(t + L::TIMER_KIND, L::KIND);
    slug::add_timer(m, t);
    m.write_u8(t + L::MIRROR, 0);
    layer(m, t, L::GONE_ATTR, L::LAYER);
    let hp = soldier::by_difficulty(m, t, L::HP_TABLE);
    m.write_u16(t + L::HP, hp);
    let c = tasks::spawn(m, L::PART, t);
    anim::copy_sprite_pos(m, t, c);
    m.write_u16(c + L::CHILD_98, 0);
    spawn_members(m, t);
    fill_slots(m, t, L::ORDER_IDLE);
    anim::start(m, t, L::SCRIPT);
    m.write_u16(t + L::TIMER, L::SPAWN_WAIT);
    set_handler(m, t, L::SPAWN_WAIT_LOOP);
    spawn_wait(m)
}

/// Original: `$040486`.
pub fn spawn_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let waiting = count_down(m, t);
    if branch(m, waiting) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(28 + 16);
    set_handler(m, t, L::ENTER);
    Flow::Return
}

/// Enters from the right to the waiting point. Original:
/// `SquadLeader_Enter_04049c`.
pub fn enter(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    sound::play(m, L::ENTER_SOUND);
    m.write_u16(t + L::ANGLE, L::ENTER_ANGLE);
    m.write_u16(t + L::SPEED, L::ENTER_SPEED);
    m.write_u16(t + L::X, L::ENTER_POS.0);
    m.write_u16(t + L::Y, L::ENTER_POS.1);
    m.write_u16(t + L::TARGET_X, L::ENTER_TARGET.0);
    m.write_u16(t + L::TARGET_Y, L::ENTER_TARGET.1);
    set_handler(m, t, L::ENTER_LOOP);
    enter_loop(m)
}

/// Original: `$0404D0`.
pub fn enter_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    let go = steer(m, t, L::ENTER_NEAR);
    when(m, t, go, L::TURN);
    m.spend(48);
    move_probe(m, t);
    bob_narrow(m, t);
    Flow::Return
}

/// Slows its turn to a stop. Original: `SquadLeader_Turn_0404ee`.
pub fn turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + L::SPEED, L::TURN_SPEED);
    set_handler(m, t, L::TURN_LOOP);
    turn_loop(m)
}

/// Original: `$0404FA`.
pub fn turn_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    let go = turn_clamp(m, t, 0, L::TURN_STEP);
    when(m, t, go, L::HOVER);
    m.spend(20);
    let go = steer(m, t, 8);
    when(m, t, go, L::HOVER);
    m.spend(48);
    move_probe(m, t);
    bob_narrow(m, t);
    Flow::Return
}

/// Stays in place swaying; after `$2D` frames gives the first orders and, when
/// the members arrive, goes to the formation. Original:
/// `SquadLeader_Hover_04052c`.
pub fn hover(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::SPEED, L::HOVER_SPEED);
    m.write_u8(t + L::ARRIVED, 0);
    m.write_u16(t + L::HEADING, 0);
    m.write_u16(t + L::TIMER, L::HOVER_TIME);
    set_handler(m, t, L::HOVER_LOOP);
    hover_loop(m)
}

/// Original: `$040546`.
pub fn hover_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let near_edge = m.read_u16(t + L::X) as i16 <= L::HOVER_X as i16;
    if !branch(m, near_edge) {
        m.spend(20 + 26);
        // The original puts the threshold in `d0`, not `d5`: `steer` uses
        // whatever `d5` holds (from the routine's entry).
        let near = m.regs().d[5] as u16;
        let there = steer(m, t, near);
        if taken(m, there, 16) {
            let y = m.read_u16(t + L::TARGET_Y) ^ L::HOVER_FLIP;
            m.write_u16(t + L::TARGET_Y, y);
        }
        move_probe(m, t);
    } else {
        m.spend(16);
        platforms::move_with_scene(m, t);
    }
    m.spend(44);
    bob_wide(m, t);
    add16(m, t + L::TIMER, 0xFFFF);
    let over = m.read_u16(t + L::TIMER) == 0;
    if taken(m, over, 24) {
        m.write_u8(t + L::SLOT_ENTER.0, L::SLOT_ENTER.1);
        m.write_u8(t + L::SLOT_ENTER_B.0, L::SLOT_ENTER_B.1);
    }
    m.spend(16);
    let ready = bit(m, t + L::ARRIVED, 4);
    if taken(m, ready, 56) {
        m.write_u8(t + L::SLOTS + 4, 0x82);
        m.write_u32(t + L::BOX, L::HOVER_BOX);
        set_handler(m, t, L::FORMATION_STATE);
    }
    m.spend(10);
    hits(m, t)
}

/// Flies between random formation slots; when the time is up (and if left of
/// `$110` and not held back by the children) picks an attack. Original:
/// `SquadLeader_Formation_0405b2`.
pub fn formation(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    let time = by_hurt(m, t, L::FORMATION_TIME);
    m.write_u16(t + L::TIMER, time);
    init_slot(m, t);
    m.write_u8(t + L::ARRIVED, 0);
    set_handler(m, t, L::FORMATION_LOOP);
    formation_loop(m)
}

/// Original: `$0405E0`.
pub fn formation_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    let there = steer(m, t, 8);
    if taken(m, there, 16) {
        init_slot(m, t);
    }
    m.spend(60);
    move_probe(m, t);
    bob_wide(m, t);
    let over = !count_down(m, t);
    if taken(m, over, 16) {
        let inside = m.read_u16(t + L::X) as i16 <= L::HOVER_X as i16;
        if taken(m, inside, 12) {
            let calm = m.read_u8(t + L::HEARTBEAT) == 0;
            if taken(m, calm, 32) {
                let k = state_high(m, t);
                dispatch(m, t, k);
            }
        }
    }
    m.spend(48);
    let hurt = soldier::by_difficulty(m, t, L::HURT_HP);
    let low = hurt as i16 >= m.read_u16(t + L::HP) as i16;
    if taken(m, low, 12) {
        m.write_u8(t + L::MIRROR, L::MIRRORED);
    }
    m.spend(10);
    hits(m, t)
}

/// Attack state 0 (entry `$040640`): turns to the swoop point.
pub fn swoop_in(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    let v = by_hurt(m, t, L::SWOOP_TABLE);
    m.write_u16(t + L::SWOOP_RATE, v);
    m.write_u16(t + L::HEADING, L::SWOOP_ANGLE);
    pick_swoop(m, t);
    m.write_u16(t + L::SPEED, 0);
    m.write_u8(t + L::ARRIVED, 0);
    m.write_u8(t + L::SLOTS + 4, 0x85);
    set_handler(m, t, L::SWOOP_IN_LOOP);
    swoop_in_loop(m)
}

/// Original: `$04067E`.
pub fn swoop_in_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    let v = m.read_u16(t + L::SWOOP_RATE);
    turn_clamp(m, t, v, v >> 5);
    target_pos(m, t);
    let go = steer(m, t, L::SWOOP_NEAR);
    when(m, t, go, L::SWOOP);
    swoop_tail(m, t)
}

fn swoop_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(54);
    move_probe(m, t);
    anim::step(m, t);
    m.write_u16(t + L::BOB, 0);
    hits(m, t)
}

/// Swoop: slows the turn and, on arriving with the members, attacks. Original:
/// `SquadLeader_Swoop_0406b4`.
pub fn swoop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::SWOOP_LOOP);
    swoop_loop(m)
}

/// Original: `$0406BA`.
pub fn swoop_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    let v = m.read_u16(t + L::SWOOP_RATE);
    turn_clamp(m, t, 0, (v >> 5).wrapping_neg());
    target_pos(m, t);
    let there = steer(m, t, L::SWOOP_BACK_NEAR);
    if taken(m, there, 16) {
        let go = bit(m, t + L::ARRIVED, 4);
        when(m, t, go, L::PICK_ATTACK);
    }
    swoop_tail(m, t)
}

/// Prepares the burst: time, period and number of attacks. Original:
/// `SquadLeader_PickAttack_0406fe`.
pub fn pick_attack(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(138);
    let time = by_hurt(m, t, L::ATTACK_TIME);
    m.write_u16(t + L::TIMER, time);
    let period = by_hurt(m, t, L::ATTACK_PERIOD);
    m.write_u16(t + L::PERIOD, period);
    let n = by_hurt(m, t, L::ATTACK_COUNT);
    m.write_u8(t + L::COUNT, n as u8);
    set_bit(m, t + L::ARRIVED, 4);
    set_handler(m, t, L::ATTACK_LOOP);
    attack_loop(m)
}

/// Original: `$040782` (with the return `$040768`).
pub fn attack_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let over = !count_down(m, t);
    if taken(m, over, 16) && {
        let ready = bit(m, t + L::ARRIVED, 4);
        taken(m, ready, 16)
    } {
        let left = m.read_u8(t + L::COUNT) as i8 > 0;
        if branch(m, left) {
            m.spend(56 + 28);
            m.write_u8(t + L::ARRIVED, 0);
            let n = m.read_u8(t + L::COUNT).wrapping_sub(1);
            m.write_u8(t + L::COUNT, n);
            m.write_u8(t + L::SLOTS + 4, 0x86);
            let p = m.read_u16(t + L::PERIOD);
            m.write_u16(t + L::TIMER, p);
            set_handler(m, t, L::ATTACK_LOOP);
            return attack_loop(m);
        }
        m.spend(28);
        set_handler(m, t, L::DIVE);
    }
    m.spend(42);
    platforms::move_with_scene(m, t);
    bob_narrow(m, t);
    hits(m, t)
}

/// Original: `SquadLeader_Dive_0407b6`.
pub fn dive(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::HEADING, L::SWOOP_ANGLE);
    m.write_u16(t + L::TARGET_X, L::DIVE_TARGET.0);
    m.write_u16(t + L::TARGET_Y, L::DIVE_TARGET.1);
    m.write_u8(t + L::SLOTS + 4, 0x84);
    set_handler(m, t, L::DIVE_LOOP);
    dive_loop(m)
}

/// Original: `$0407D4`.
pub fn dive_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    turn_clamp(m, t, L::DIVE_LIMIT, L::DIVE_STEP);
    target_pos(m, t);
    let go = steer(m, t, 8);
    when(m, t, go, L::FORMATION_STATE);
    swoop_tail(m, t)
}

/// Attack state 1 (entry `$04080A`): releases two members and waits.
pub fn drop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    m.write_u8(t + L::SLOTS + 2, 4);
    m.write_u8(t + L::SLOTS + 5, 9);
    m.write_u8(t + L::ARRIVED, 0);
    set_handler(m, t, L::DROP_LOOP_LEADER);
    drop_loop(m)
}

/// Original: `$040820`.
pub fn drop_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = bit(m, t + L::ARRIVED, 2);
    when(m, t, go, L::DIVE_TURN);
    m.spend(42);
    platforms::move_with_scene(m, t);
    bob_narrow(m, t);
    hits(m, t)
}

/// Turns down and to the right. Original: `SquadLeader_DiveTurn_04083e`.
pub fn dive_turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    m.write_u16(t + L::HEADING, L::SWOOP_ANGLE);
    m.write_u16(t + L::TARGET_X, L::DIVE_TURN_TARGET.0);
    m.write_u16(t + L::TARGET_Y, L::DIVE_TURN_TARGET.1);
    set_handler(m, t, L::DIVE_TURN_LOOP);
    dive_turn_loop(m)
}

/// Original: `$040856`.
pub fn dive_turn_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    turn_clamp(m, t, L::DIVE_LIMIT, L::DIVE_STEP);
    let go = steer(m, t, 0x10);
    when(m, t, go, L::REGROUP);
    m.spend(54);
    move_probe(m, t);
    m.write_u16(t + L::BOB, 0);
    bob_narrow(m, t);
    hits_safe(m, t)
}

/// Crosses the screen to the left giving orders at intervals. Original:
/// `SquadLeader_Regroup_040886`.
pub fn regroup(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(170);
    let k = u32::from(by_hurt(m, t, L::REGROUP_TABLE)) * 4;
    let time = m.read_u16(L::REGROUP_PAIRS + k);
    m.write_u16(t + L::REGROUP_TIME, time);
    let speed = m.read_u16(L::REGROUP_PAIRS + k + 2);
    m.write_u16(t + L::SPEED, speed);
    m.write_u16(t + L::VEL_X, speed.wrapping_neg());
    m.write_u16(t + L::TIMER, 0);
    set_bit(m, t + L::ARRIVED, 5);
    set_handler(m, t, L::REGROUP_LOOP);
    regroup_loop(m)
}

/// Original: `$0408D0`.
pub fn regroup_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let over = !count_down(m, t);
    if taken(m, over, 16) && {
        let ready = bit(m, t + L::ARRIVED, 5);
        taken(m, ready, 36 + 12)
    } {
        let time = m.read_u16(t + L::REGROUP_TIME);
        m.write_u16(t + L::TIMER, time);
        if taken(m, time as i16 > L::REGROUP_SPLIT as i16, 12 + 8) {
            // `move.b #$D` leaves Z at 0: the `beq` after it never branches and
            // the order ends up being `$E` anyway.
            m.write_u8(t + L::SLOTS + 5, 0xD);
        }
        m.write_u8(t + L::SLOTS + 5, 0xE);
    }
    m.spend(48);
    move_probe(m, t);
    bob_narrow(m, t);
    let go = m.read_u16(t + L::X) as i16 <= L::REGROUP_LEFT as i16;
    when(m, t, go, L::REFORM);
    m.spend(10);
    hits_safe(m, t)
}

/// Reappears from the right and returns to the formation. Original:
/// `SquadLeader_Reform_040926`.
pub fn reform(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    m.write_u8(t + L::SLOTS + 2, L::ORDER_IDLE);
    m.write_u16(t + L::X, L::REFORM_X);
    m.write_u16(t + L::TARGET_X, L::REFORM_X);
    let y = m.read_u16(t + L::Y);
    m.write_u16(t + L::TARGET_Y, y);
    m.write_u16(t + L::TIMER, L::REFORM_TIME);
    set_handler(m, t, L::REFORM_WAIT);
    reform_wait(m)
}

/// Original: `$04094A`.
pub fn reform_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let settle = m.read_u16(t + L::TIMER) as i16 <= L::REFORM_SETTLE as i16;
    if taken(m, settle, 44) {
        init_slot(m, t);
        set_handler(m, t, L::REFORM_LOOP);
    }
    reform_loop(m)
}

/// Original: `$04095E`.
pub fn reform_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    steer(m, t, 8);
    m.write_u8(t + L::SLOTS + 5, L::ORDER_IDLE);
    move_probe(m, t);
    bob_wide(m, t);
    let over = !count_down(m, t);
    if taken(m, over, 32) {
        let k = by_hurt(m, t, L::REFORM_STATE);
        dispatch(m, t, k);
    }
    m.spend(10);
    hits_safe(m, t)
}

/// Attack state 2 (entry `$0409A8`): chases a player until they are ahead and
/// waits for the members to aim.
pub fn chase(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    let (_, target) = tasks::pick_random_alive(m);
    m.write_u32(t + L::TARGET, target);
    m.write_u8(t + L::SLOTS + 4, 0x84);
    set_handler(m, t, L::CHASE_LOOP);
    chase_loop(m)
}

/// Original: `$0409BE`.
pub fn chase_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    platforms::move_with_scene(m, t);
    let target = m.read_u32(t + L::TARGET);
    let x = m.read_u16(t + L::X).wrapping_sub(L::CHASE_GAP);
    let far = x as i16 > m.read_u16(target + L::X) as i16;
    if !branch(m, far) {
        m.spend(38);
        add16(m, t + L::X, 1);
        bob_wide(m, t);
        return hits(m, t);
    }
    m.spend(32);
    bob_wide(m, t);
    let go = m.read_u8(t + L::AIMED) == 1;
    when(m, t, go, L::ORDER86);
    m.spend(10);
    hits(m, t)
}

/// Order `$86` to slot 4 until it arrives. Original:
/// `SquadLeader_Order86_0409fc`.
pub fn order86(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    m.write_u8(t + L::ARRIVED, 0);
    m.write_u8(t + L::SLOTS + 4, 0x86);
    set_handler(m, t, L::ORDER86_LOOP);
    order86_loop(m)
}

/// Original: `$040A0C`.
pub fn order86_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = bit(m, t + L::ARRIVED, 4);
    when(m, t, go, L::ORDER84);
    m.spend(42);
    platforms::move_with_scene(m, t);
    bob_wide(m, t);
    hits(m, t)
}

/// Order `$84` and back to the formation. Original:
/// `SquadLeader_Order84_040a2a`.
pub fn order84(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(34);
    m.write_u8(t + L::ARRIVED, 0);
    m.write_u8(t + L::SLOTS + 4, 0x84);
    formation(m)
}

/// Attack state 3 (entry `$040A38`): order 0 to slot 0 and wait.
pub fn circle_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    m.write_u8(t + L::SLOTS, 0);
    m.write_u8(t + L::ARRIVED, 0);
    set_handler(m, t, L::CIRCLE_WAIT_LOOP);
    circle_wait_loop(m)
}

/// Original: `$040A48`.
pub fn circle_wait_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = bit(m, t + L::ARRIVED, 0);
    when(m, t, go, L::PICK_ORDER);
    m.spend(42);
    platforms::move_with_scene(m, t);
    bob_narrow(m, t);
    hits(m, t)
}

/// Number of rounds and period. Original: `SquadLeader_PickOrder_040a66`.
pub fn pick_order(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    let n = by_hurt(m, t, L::CIRCLE_COUNT);
    m.write_u8(t + L::COUNT, n as u8);
    let p = by_hurt(m, t, L::CIRCLE_PERIOD);
    m.write_u16(t + L::PERIOD, p);
    circle(m)
}

/// Gives order `$B` to slot 0 every period while rounds remain; then `1` and,
/// on arrival, back to the formation. Original: `SquadLeader_Circle_040aa6`.
pub fn circle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let done = m.read_u8(t + L::COUNT) as i8 <= 0;
    if !branch(m, done) {
        m.spend(72);
        let n = m.read_u8(t + L::COUNT).wrapping_sub(1);
        m.write_u8(t + L::COUNT, n);
        let p = m.read_u16(t + L::PERIOD);
        m.write_u16(t + L::TIMER, p);
        m.write_u8(t + L::SLOTS, 0xB);
        set_handler(m, t, L::CIRCLE_LOOP);
        return circle_loop(m);
    }
    m.spend(40);
    m.write_u8(t + L::SLOTS, 1);
    set_handler(m, t, L::CIRCLE_END_LOOP);
    circle_end_loop(m)
}

/// Original: `$040AC6`.
pub fn circle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    platforms::move_with_scene(m, t);
    bob_narrow(m, t);
    let go = !count_down(m, t);
    when(m, t, go, L::CIRCLE);
    m.spend(10);
    hits(m, t)
}

/// Original: `$040AF4`.
pub fn circle_end_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    bob_narrow(m, t);
    let go = bit(m, t + L::ARRIVED, 0);
    when(m, t, go, L::FORMATION_STATE);
    m.spend(10);
    hits(m, t)
}

/// Attack state 4 (entry `$040B12`): order 6 to slot 3.
pub fn guard(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    m.write_u8(t + L::ARRIVED, 0);
    m.write_u8(t + L::SLOTS + 3, 6);
    set_handler(m, t, L::GUARD_LOOP);
    guard_loop(m)
}

/// Original: `$040B22`.
pub fn guard_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = bit(m, t + L::ARRIVED, 3);
    when(m, t, go, L::GUARD_END);
    hover_tail(m, t)
}

/// `.L040b32`: follows the scenery and sways.
fn hover_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(42);
    platforms::move_with_scene(m, t);
    bob_wide(m, t);
    hits(m, t)
}

/// Order `$81` to slot 3 and, on arrival, `$80` and to the formation. Original:
/// `SquadLeader_HitCheck_040b40`.
pub fn guard_end(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    m.write_u8(t + L::ARRIVED, 0);
    m.write_u8(t + L::SLOTS + 3, 0x81);
    set_handler(m, t, L::GUARD_END_LOOP);
    guard_end_loop(m)
}

/// Original: `$040B50`.
pub fn guard_end_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let ready = bit(m, t + L::ARRIVED, 3);
    if taken(m, ready, 40) {
        m.write_u8(t + L::SLOTS + 3, L::ORDER_IDLE);
        set_handler(m, t, L::FORMATION_STATE);
    }
    m.spend(10);
    hover_tail(m, t)
}

/// Falls: stops the boss music, releases the remains (the pilot who jumps, the
/// explosion and four pieces) and crashes. Original:
/// `SquadLeader_Death_040be6`.
pub fn death(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(484);
    m.write_u8(L::BOSS_FLAG, 0);
    m.write_u8(L::MUSIC[0], 0);
    m.write_u8(L::MUSIC[1], 0);
    m.write_u32(t + L::BOX, L::NIL);
    m.write_u8(t + L::SLOTS + 4, L::ORDER_IDLE);
    for h in [L::SWOOP_CHILD, L::DIE_CHILD] {
        let c = tasks::spawn(m, h, t);
        anim::copy_sprite_pos(m, t, c);
    }
    for h in L::SHARDS {
        let c = tasks::spawn(m, h, t);
        anim::copy_sprite_pos(m, t, c);
        m.write_u16(c + L::ATTR, L::SHARD_ATTR);
    }
    m.write_u16(t + L::TIMER, L::DEATH_TIME);
    manual_icons::stop_motion(m, t);
    set_handler(m, t, L::DEATH_LOOP);
    death_loop(m)
}

/// Original: `$040C9C` (silences the engine out of view).
pub fn death_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    // The original loads `a0` = -1 and overwrites it with the margin.
    let out = items::out_of_view(m, t, Some(L::DEATH_MARGINS));
    if taken(m, out, 48) {
        sound::stop(m, L::ENTER_SOUND);
        set_handler(m, t, L::DEATH_FALL);
    }
    death_fall(m)
}

/// Original: `$040CC2`.
pub fn death_fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = move_fall(m, t);
    when(m, t, go, L::DEATH_DONE);
    m.spend(44);
    bob_fast(m, t);
    add16(m, t + L::TIMER, 0xFFFF);
    let boom = m.read_u16(t + L::TIMER) == 0;
    if taken(m, boom, 80) {
        m.write_u16(t + L::VEL_X, L::DEATH_VEL.0);
        m.write_u16(t + L::VEL_Y, L::DEATH_VEL.1);
        sound::play(m, L::DEATH_SOUND);
        spawner::install(m, t, L::DEATH_SMOKE);
    }
    m.spend(16);
    let go = m.read_u16(t + L::X) as i16 >= L::DEATH_X as i16;
    when(m, t, go, L::DEATH_DONE);
    m.spend(16);
    Flow::Return
}

/// Explodes: after-boss music, explosion and smoke at the edge (`$120`), and
/// order `$8A` finishes the members. Original: `SquadLeader_DeathDone_040d18`
/// (`$0434CE` is an `rts`).
pub fn death_done(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(230);
    m.write_u8(L::BOSS_FLAG_2, 0);
    let x = m.read_u16(t + L::X);
    m.write_u16(t + L::SAVED_X, x);
    m.write_u16(t + L::X, L::DEATH_X);
    sound::play(m, L::BOOM_SOUND);
    m.write_u8(L::MUSIC[0], L::MUSIC_AFTER);
    m.write_u8(L::MUSIC[1], 0);
    let c = tasks::spawn(m, L::BOOM, t);
    anim::copy_sprite_pos(m, t, c);
    tank::smoke_burst(m);
    let x = m.read_u16(t + L::SAVED_X);
    m.write_u16(t + L::X, x);
    order8a(m)
}

/// Return of the leader (from the level script): no new graphics, enters along
/// a path. Original: `SquadLeader_Respawn_040d6c`.
pub fn respawn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(336);
    anim::alloc_entry(m, t, L::GFX);
    layer(m, t, L::GONE_ATTR, L::LAYER);
    spawn_members(m, t);
    fill_slots(m, t, L::ORDER_IDLE);
    m.write_u16(t + L::SPEED, L::RESPAWN_SPEED);
    anim::start(m, t, L::SCRIPT);
    m.write_u16(t + L::BOB, 0);
    m.write_u16(t + L::X, L::RESPAWN_POS.0);
    m.write_u16(t + L::Y, L::RESPAWN_POS.1);
    m.write_u32(t + L::PATH, L::RESPAWN_PATH);
    m.write_u16(t + L::PATH_PHASE, 0);
    m.write_u8(t + L::PATH_STEP, 0);
    set_handler(m, t, L::RESPAWN_LOOP);
    respawn_loop(m)
}

/// Original: `$040DF8` (with `JsrPcThunk_040e08`).
pub fn respawn_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = path_script::step_ctx(m, t);
    when(m, t, go, L::RESPAWN_WAIT);
    m.spend(32);
    bob_wide(m, t);
    Flow::Return
}

/// Original: `SquadLeader_RespawnWait_040e0e`.
pub fn respawn_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u8(t + L::ARRIVED, 0);
    m.write_u16(t + L::TIMER, L::HOVER_TIME);
    m.write_u8(t + L::SLOT_ENTER.0, L::SLOT_ENTER.1);
    m.write_u8(t + L::SLOT_ENTER_B.0, L::SLOT_ENTER_B.1);
    set_handler(m, t, L::RESPAWN_WAIT_LOOP);
    respawn_wait_loop(m)
}

/// Original: `$040E2A`.
pub fn respawn_wait_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    platforms::move_with_scene(m, t);
    bob_wide(m, t);
    let over = !count_down(m, t);
    if taken(m, over, 16) {
        let go = bit(m, t + L::ARRIVED, 4);
        when(m, t, go, L::ORDER88);
    }
    m.spend(16);
    Flow::Return
}

/// Orders `$88` and `$89` to slot 4; goes when out of view. Original:
/// `SquadLeader_Order88_040e54`.
pub fn order88(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    m.write_u16(t + L::TIMER, L::ORDER88_TIME);
    m.write_u8(t + L::ARRIVED, 0);
    m.write_u8(t + L::SLOTS + 4, 0x88);
    set_handler(m, t, L::ORDER88_LOOP);
    order88_loop(m)
}

/// Original: `$040E6A`.
pub fn order88_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let ready = bit(m, t + L::ARRIVED, 4);
    if taken(m, ready, 28) && {
        let over = !count_down(m, t);
        taken(m, over, 52)
    } {
        m.write_u8(t + L::ARRIVED, 0);
        m.write_u8(t + L::SLOTS + 4, 0x89);
        set_handler(m, t, L::ORDER88_TAIL);
    }
    order88_tail(m)
}

/// Original: `$040E92`.
pub fn order88_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    platforms::move_with_scene(m, t);
    bob_wide(m, t);
    // The original loads `a0` = -1 and overwrites it with the margin.
    let go = items::out_of_view_seen(m, t, Some(L::DEATH_MARGINS));
    when(m, t, go, L::KILL_AND_FINISH);
    m.spend(16);
    Flow::Return
}

/// Order `$8A` (finish) to all the members, and ends. Original:
/// `SquadLeader_Order8A_040eba`.
pub fn order8a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    fill_slots(m, t, L::ORDER_DIE);
    tasks::finish(m)
}

// --- Miembros ---------------------------------------------------------------

/// Common end of the members: if hit, they recoil (`+$87`++). Original:
/// `SquadMember_FrameTail_0412FC`.
pub fn member_tail(m: &mut impl Memory, t: u32) -> Flow {
    m.spend(16);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 52) {
        let n = m.read_u8(t + L::HITS).wrapping_add(1);
        m.write_u8(t + L::HITS, n);
        m.write_u8(t + L::INVULNERABLE, L::HIT_INVULNERABLE);
        set_handler(m, t, L::RECOIL);
    }
    member_tail_full(m, t)
}

/// Without a leader they die. Original: `SquadMember_FrameTailFull_041316`
/// (with `SetTaskHandler_041320`).
pub fn member_tail_full(m: &mut impl Memory, t: u32) -> Flow {
    m.spend(16);
    let go = boss_part::parent_gone(m, t);
    when(m, t, go, L::KILL_AND_FINISH);
    m.spend(16);
    Flow::Return
}

/// Copies bit 7 of the leader's `+$5A` to its own bit 0.
fn copy_phase(m: &mut impl Memory, t: u32, leader: u32) {
    let on = bit(m, leader + L::FLAGS_5A, 7);
    if taken(m, on, 16) {
        set_bit(m, t + L::FLAGS_5A, 0);
    }
}

/// Script at position `k` of `table` (`$FFFFFFFF` = none).
fn script_from(m: &mut impl Memory, t: u32, table: u32, k: u32) {
    let s = m.read_u32(table + k * 4);
    if taken(m, s != L::NIL, 16) {
        anim::start(m, t, s);
    }
}

/// Member setup: graphics by index, no order. Original:
/// `SquadMember_Handler_040F00`.
pub fn member(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(102);
    let k = u32::from(m.read_u8(t + L::MEMBER) & 7);
    let gfx = m.read_u16(L::MEMBER_GFX + k * 2);
    anim::alloc_entry(m, t, gfx);
    m.write_u16(t + L::TIMER_KIND, L::MEMBER_KIND);
    slug::add_timer(m, t);
    member_reset(m)
}

/// Order `$80`: back to the member's script (entry `$040F26`).
pub fn member_reset(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(110);
    m.write_u8(t + L::ORDER, L::ORDER_IDLE);
    m.write_u8(t + L::ORDER_SEEN, L::ORDER_IDLE);
    let k = u32::from(m.read_u8(t + L::MEMBER) & 7);
    script_from(m, t, L::MEMBER_SCRIPTS, k);
    set_handler(m, t, L::MEMBER_LOOP);
    member_loop(m)
}

/// Original: `$040F5C`.
pub fn member_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let leader = follow(m, t);
    copy_phase(m, t, leader);
    m.spend(42);
    anim::step(m, t);
    poll(m, t);
    member_tail_full(m, t)
}

/// New order without its own routine: its script and loop B. Original:
/// `SquadMember_OnStateChange_040F82`.
pub fn on_state(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(98);
    m.write_u8(t + L::LATCH, 0);
    let k = u32::from(m.read_u8(t + L::ORDER) & 0xF);
    script_from(m, t, L::ORDER_SCRIPTS, k);
    set_handler(m, t, L::STATE_B);
    state_b(m)
}

/// Follows the leader and reports once when the script ends. Original:
/// `SquadMember_RunStateB_040FB0`.
pub fn state_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let leader = follow(m, t);
    copy_phase(m, t, leader);
    m.spend(16);
    let ended = anim::step(m, t);
    if taken(m, ended, 32) {
        poll(m, t);
        let first = m.read_u8(t + L::LATCH) == 0;
        if taken(m, first, 28) {
            m.write_u8(t + L::LATCH, 0xFF);
            tag_arrived(m, t);
        }
    }
    m.spend(10);
    member_tail_full(m, t)
}

/// Order `$81`: waiting animation in cycles; after more than 10, the tired one.
/// Original: `SquadMember_AnimCycleIdle_040FEE`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(184);
    m.write_u16(t + L::HEADING, 0);
    m.write_u8(t + L::LATCH, 0);
    let n = by_hurt(m, t, L::IDLE_COUNT);
    m.write_u8(t + L::COUNT, n as u8);
    let p = by_hurt(m, t, L::IDLE_PERIOD);
    m.write_u16(t + L::PERIOD, p);
    m.write_u16(t + L::TIMER, p);
    m.write_u8(t + L::CYCLE, n as u8);
    anim::start(m, t, L::IDLE_SCRIPT);
    set_handler(m, t, L::IDLE_LOOP);
    idle_loop(m)
}

/// Original: `$041054`.
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let leader = m.read_u32(t + L::OWNER);
    let fallen = bit(m, leader + L::FLAGS_13, 0);
    if branch(m, fallen) {
        m.spend(28 + 10);
        set_handler(m, t, L::STATE_B);
        return state_b(m);
    }
    m.spend(28);
    let over = !count_down(m, t);
    if taken(m, over, 84) {
        let p = m.read_u16(t + L::PERIOD);
        m.write_u16(t + L::TIMER, p);
        anim::start(m, t, L::IDLE_SCRIPT);
        let c = m.read_u8(t + L::CYCLE).wrapping_sub(1);
        m.write_u8(t + L::CYCLE, c);
        if taken(m, c as i8 <= 0, 48) {
            let n = m.read_u8(t + L::COUNT);
            m.write_u8(t + L::CYCLE, n);
            add16(m, t + L::HEADING, 1);
            let tired = m.read_u16(t + L::HEADING) as i16 > L::TIRED_CYCLES as i16;
            if taken(m, tired, 36 + 28) {
                anim::start(m, t, L::TIRED_SCRIPT);
                set_handler(m, t, L::STATE_B);
            }
        }
    }
    m.spend(10);
    state_b(m)
}

/// Order `$82`: aims from pose 2. Original: `SquadMember_SetPose2_0410BA`.
pub fn aim2(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(22);
    m.write_u16(t + L::HEADING, L::ALIGN_POSE);
    aim(m)
}

/// Order `$83`: waits in place. Original: `SquadMember_HoldPose_0410C4`.
pub fn hold(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    clear_bit(m, t + L::FLAGS_13, 3);
    anim::start(m, t, L::WAIT_SCRIPT);
    set_handler(m, t, L::HOLD_LOOP);
    hold_loop(m)
}

/// Original: `$0410DC`.
pub fn hold_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(58);
    follow(m, t);
    anim::step(m, t);
    poll(m, t);
    member_tail(m, t)
}

/// Order `$84`: aims at the nearest player turning one step at a time (on
/// alternate frames) and tells the leader (`+$7D`) when on target. Original:
/// `SquadMember_AimTrackTarget_0410EE`.
pub fn aim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(156);
    m.write_u16(t + L::HEADING_TARGET, L::AIM_POSE);
    anim::start(m, t, L::WAIT_SCRIPT);
    let target = pickup::nearest_player_x(m, t).unwrap_or(crate::layout::PLAYER_ENTITY[1]);
    let leader = m.read_u32(t + L::OWNER);
    m.write_u32(leader + L::TARGET, target);
    m.write_u32(t + L::TARGET, target);
    clear_bit(m, t + L::FLAGS_13, 3);
    set_handler(m, t, L::AIM_LOOP);
    aim_loop(m)
}

/// Original: `$04111E`.
pub fn aim_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    let leader = follow(m, t);
    m.write_u8(leader + L::AIMED, 0);
    let f = m.read_u16(t + L::TIMER).wrapping_add(1) & 1;
    m.write_u16(t + L::TIMER, f);
    if taken(m, f == 0, 144) {
        let target = m.read_u32(t + L::TARGET);
        let dx = m.read_u16(target + L::X).wrapping_sub(m.read_u16(t + L::X)).wrapping_add(L::AIM_BIAS);
        let dy = m.read_u16(target + L::Y).wrapping_sub(m.read_u16(t + L::Y));
        let a = atan2(m, dx, dy);
        m.spend(m5_boss::scale_index_cycles(a));
        let pose = m5_boss::scale_index(a);
        m.write_u16(t + L::HEADING_TARGET, pose);
        let cur = m.read_u16(t + L::HEADING);
        if branch(m, pose == cur) {
            m.spend(28);
            let leader = m.read_u32(t + L::OWNER);
            m.write_u8(leader + L::AIMED, 1);
        } else {
            m.spend(22);
            let d = if taken(m, pose >= cur, 4) { 1 } else { 0xFFFF };
            add16(m, t + L::HEADING, d);
        }
    }
    m.spend(42);
    anim::step(m, t);
    poll(m, t);
    member_tail(m, t)
}

/// Order `$85`: turns to pose 2 and reports once. Original:
/// `SquadMember_AlignHeading_041196`.
pub fn align(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    clear_bit(m, t + L::FLAGS_13, 3);
    m.write_u16(t + L::TIMER, 0);
    m.write_u8(t + L::LATCH, 0);
    m.write_u16(t + L::HEADING_TARGET, L::ALIGN_POSE);
    anim::start(m, t, L::WAIT_SCRIPT);
    set_handler(m, t, L::ALIGN_LOOP);
    align_loop(m)
}

/// Original: `$0411BC`.
pub fn align_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(26);
    align_step(m, t);
    poll(m, t);
    member_tail(m, t)
}

/// Follows the leader and, on alternate frames, turns a step; reports once on
/// arrival.
fn align_step(m: &mut impl Machine, t: u32) {
    m.spend(60);
    follow(m, t);
    anim::step(m, t);
    let f = m.read_u16(t + L::TIMER).wrapping_add(1) & 1;
    m.write_u16(t + L::TIMER, f);
    if taken(m, f == 0, 16) {
        let (there, _) = phase_step(m, t, 1);
        if taken(m, there, 16) {
            let first = m.read_u8(t + L::LATCH) == 0;
            if taken(m, first, 28) {
                m.write_u8(t + L::LATCH, 0xFF);
                tag_arrived(m, t);
            }
        }
    }
}

/// Order `$86`: releases the box, sets the pose of the heading and, when the
/// script ends, reports and waits. Original:
/// `SquadMember_PoseFromHeading_0411F8`.
pub fn pose(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(100);
    clear_bit(m, t + L::FLAGS_13, 3);
    m.write_u8(t + L::LATCH, 0);
    m.write_u32(t + L::BOX, L::NIL);
    pose_script(m, t, L::POSE_SCRIPTS);
    set_handler(m, t, L::POSE_LOOP);
    pose_loop(m)
}

fn pose_script(m: &mut impl Memory, t: u32, table: u32) {
    m.spend(38);
    let k = m.read_u16(t + L::HEADING) >> 1;
    taken(m, k > L::POSE_MAX, 4);
    let k = k.min(L::POSE_MAX);
    script_from(m, t, table, u32::from(k));
}

/// Original: `$04123E`.
pub fn pose_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    follow(m, t);
    m.write_u8(t + L::INVULNERABLE, L::POSE_INVULNERABLE);
    let ended = anim::step(m, t);
    if taken(m, ended, 16) && {
        let first = m.read_u8(t + L::LATCH) == 0;
        taken(m, first, 84)
    } {
        m.write_u8(t + L::LATCH, 0xFF);
        tag_arrived(m, t);
        m.write_u8(t + L::ORDER, L::ORDER_HOLD);
        squad::write_back(m, t);
        set_handler(m, t, L::HOLD);
    }
    m.spend(26);
    poll(m, t);
    member_tail(m, t)
}

/// Order `$87`: reports, publishes `$83` and waits (without a flag). Original:
/// `SquadMember_AckAndHold_04127E`.
pub fn ack(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    clear_bit(m, t + L::FLAGS_13, 3);
    anim::start(m, t, L::WAIT_SCRIPT);
    set_handler(m, t, L::ACK_LOOP);
    ack_loop(m)
}

/// Original: `$041296`.
pub fn ack_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(130);
    follow(m, t);
    anim::step(m, t);
    tag_arrived(m, t);
    m.write_u8(t + L::ORDER, L::ORDER_HOLD);
    squad::write_back(m, t);
    set_handler(m, t, L::HOLD);
    poll(m, t);
    member_tail(m, t)
}

/// Recoil when hit; at the end, order 0 (the leader repeats it). Original:
/// `SquadMember_HitRecoil_0412BC`.
pub fn recoil(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::HP, 1);
    anim::start(m, t, L::RECOIL_SCRIPT);
    set_handler(m, t, L::RECOIL_LOOP);
    recoil_loop(m)
}

/// Original: `$0412D4`.
pub fn recoil_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    follow(m, t);
    let ended = anim::step(m, t);
    if taken(m, ended, 40) {
        clear_bit(m, t + L::FLAGS_13, 3);
        m.write_u16(t + L::HP, 1);
        m.write_u8(t + L::ORDER, 0);
    }
    m.spend(26);
    poll(m, t);
    member_tail_full(m, t)
}

/// Order `$88`: turns from pose 2 to pose 8. Original:
/// `SquadMember_AlignHeadingB_041328`.
pub fn align_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    m.write_u16(t + L::HEADING, L::ALIGN_POSE);
    align_b_keep(m)
}

/// Original: `SquadMember_AlignHeadingB_KeepPose_04132E`.
pub fn align_b_keep(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    m.write_u32(t + L::BOX, L::NIL);
    m.write_u16(t + L::TIMER, 0);
    m.write_u8(t + L::LATCH, 0);
    m.write_u16(t + L::HEADING_TARGET, L::ALIGN_POSE_B);
    anim::start(m, t, L::WAIT_SCRIPT_B);
    set_handler(m, t, L::ALIGN_B_LOOP);
    align_b_loop(m)
}

/// Original: `$041356` (with `JsrPcThunk_04138a`).
pub fn align_b_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    align_step(m, t);
    poll(m, t);
    Flow::Return
}

/// Order `$89`: pose of the heading (second table) and, at the end, publishes
/// `$83` and turns again. Original: `SquadMember_PoseFromHeadingB_041390`.
pub fn pose_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    m.write_u8(t + L::LATCH, 0);
    m.write_u32(t + L::BOX, L::NIL);
    pose_script(m, t, L::POSE_SCRIPTS_B);
    set_handler(m, t, L::POSE_B_LOOP);
    pose_b_loop(m)
}

/// Original: `$0413D0` (with `JsrPcThunk_041402`).
pub fn pose_b_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    follow(m, t);
    let ended = anim::step(m, t);
    if taken(m, ended, 16) && {
        let first = m.read_u8(t + L::LATCH) == 0;
        taken(m, first, 84)
    } {
        m.write_u8(t + L::LATCH, 0xFF);
        tag_arrived(m, t);
        m.write_u8(t + L::ORDER, L::ORDER_HOLD);
        squad::write_back(m, t);
        set_handler(m, t, L::ALIGN_B_KEEP);
    }
    m.spend(32);
    poll(m, t);
    Flow::Return
}

// --- Children of the squad (`children_handlers_041408.s`) -------------------

/// Death of a child: scream and explosion. Original:
/// `SquadChild_DeathCry_0419BE` and its copy `$041BB8`.
pub fn child_cry(m: &mut impl Machine) -> Flow {
    m.spend(30);
    sound::play(m, L::CRY);
    squad::despawn(m)
}

/// The pilot who jumps from the fallen leader: thrown to the left. Original:
/// `SquadChild_Handler_041408`.
pub fn pilot(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(196);
    layer(m, t, L::CHILD_ATTR, L::SWOOP_LAYER);
    m.write_u16(t + L::VEL_X, L::SWOOP_VEL.0);
    m.write_u16(t + L::DRAG, L::SWOOP_DRAG);
    m.write_u16(t + L::VEL_Y, L::SWOOP_VEL.1);
    m.write_u16(t + L::ACC_Y, L::SWOOP_GRAVITY);
    m.write_u8(t + L::ARRIVED, 0);
    anim::alloc_entry(m, t, L::SWOOP_GFX);
    anim::start(m, t, L::SWOOP_SCRIPT);
    set_handler(m, t, L::SWOOP_CHILD_LOOP);
    pilot_loop(m)
}

/// Original: `$041456`.
pub fn pilot_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = move_fall(m, t);
    when(m, t, go, L::FLIP);
    m.spend(32);
    anim::step(m, t);
    let slow = m.read_u16(t + L::VEL_X) as i16 >= L::SWOOP_DRAG_END as i16;
    if taken(m, slow, 12) {
        m.write_u16(t + L::DRAG, 0);
    }
    m.spend(12);
    let go = m.read_u8(t + L::ARRIVED) != 0;
    when(m, t, go, L::TOUCHDOWN);
    m.spend(16);
    Flow::Return
}

/// Blood on both sides with the position shifted (`.L04148A`).
fn pilot_blood(m: &mut impl Memory, t: u32, k: usize) {
    add16(m, t + L::X, L::FLIP_OFFSET.0);
    add16(m, t + L::Y, L::FLIP_OFFSET.1);
    human_death::spawn_blood(m, t, k);
}

fn pilot_unblood(m: &mut impl Memory, t: u32) {
    add16(m, t + L::X, L::FLIP_OFFSET.0.wrapping_neg());
    add16(m, t + L::Y, L::FLIP_OFFSET.1.wrapping_neg());
}

/// Hits the ground: bleeds on both sides and bounces. Original:
/// `SquadChild_Flip_04148A`.
pub fn pilot_flip(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(232);
    add16(m, t + L::X, L::FLIP_OFFSET.0);
    add16(m, t + L::Y, L::FLIP_OFFSET.1);
    let f = m.read_u8(t + L::FACING) ^ 1;
    m.write_u8(t + L::FACING, f);
    human_death::spawn_blood(m, t, 0);
    let f = m.read_u8(t + L::FACING) ^ 1;
    m.write_u8(t + L::FACING, f);
    human_death::spawn_blood(m, t, 0);
    pilot_unblood(m, t);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::VEL_Y, L::FLIP_VEL_Y);
    m.write_u16(t + L::ACC_Y, L::FLIP_GRAVITY);
    anim::start(m, t, L::FLIP_SCRIPT);
    set_handler(m, t, L::FLIP_LOOP);
    pilot_flip_loop(m)
}

/// Original: `$0414DE`.
pub fn pilot_flip_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let landed = move_fall(m, t);
    if taken(m, landed, 96) {
        set_bit(m, t + L::FLAGS_12, 1);
        m.write_u32(t + L::BOX, L::FLIP_BOX);
        anim::start(m, t, L::GROUND_SCRIPT);
        set_handler(m, t, L::FLIP_GROUND);
        return pilot_ground(m);
    }
    pilot_tail(m, t)
}

/// On the ground, follows the scenery. Original: `$041508`.
pub fn pilot_ground(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    platforms::move_with_scene(m, t);
    pilot_tail(m, t)
}

/// `.L04150E`: if shot, screams and bleeds.
fn pilot_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(32);
    anim::step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 152) {
        clear_bit(m, t + L::FLAGS_13, 3);
        sound::play(m, L::FLIP_HIT_SOUND);
        pilot_blood(m, t, 1);
        pilot_unblood(m, t);
        anim::start(m, t, L::FLIP_HIT_SCRIPT);
    }
    m.spend(16);
    Flow::Return
}

/// Original: `SquadChild_Touchdown_04155A`.
pub fn touchdown(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    manual_icons::stop_motion(m, t);
    set_handler(m, t, L::TOUCHDOWN_LOOP);
    touchdown_loop(m)
}

/// Original: `$041566`.
pub fn touchdown_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = m.read_u8(t + L::ARRIVED) != 1;
    when(m, t, go, L::TOUCHDOWN_END);
    m.spend(16);
    Flow::Return
}

/// Leader's big explosion. Original: `SquadChild_Explode_041586`.
pub fn blast(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    layer(m, t, L::CHILD_ATTR, L::DIE_LAYER);
    explosion::start(m, 8)
}

/// Bomb dropped by a member: falls to the scenery's ground level. Original:
/// `SquadChild_DropA_0417AC`.
pub fn bomb(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(156);
    set_bit(m, t + L::FLAGS_6B, 4);
    anim::start(m, t, L::DROP_SCRIPT);
    let (r, _) = rng::next(m);
    add16(m, t + L::X, (r & 7).wrapping_sub(4));
    let (_, y) = anim::world_to_screen(m, L::DROP_ORIGIN.0, L::DROP_ORIGIN.1);
    m.write_u16(t + L::Y, y);
    let out = items::out_of_view_seen(m, t, None);
    if branch(m, out) {
        return squad::kill_and_finish(m);
    }
    m.spend(116);
    layer(m, t, L::CHILD_ATTR, L::LAYER);
    anim::alloc_entry(m, t, L::DROP_GFX);
    set_handler(m, t, L::DROP_LOOP);
    Flow::Return
}

/// Original: `$04181C`.
pub fn bomb_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::KILL_AND_FINISH);
    m.spend(36);
    hits::run_attack_list(m, t);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::KILL_AND_FINISH);
    m.spend(16);
    Flow::Return
}

/// Zigzagging spark with one of four patterns by `+$34`. Original:
/// `SquadChild_DropB_041850`.
pub fn zigzag(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(324);
    let (r, _) = rng::next(m);
    let pattern = m.read_u32(L::ZIGZAG_PATTERNS + u32::from(r & 3) * 4);
    let row = pattern + u32::from(m.read_u16(t + L::ANGLE) & 0xF) * 6;
    let vx = m.read_u16(row);
    m.write_u16(t + L::VEL_X, vx);
    let g = m.read_u16(row + 2);
    m.write_u16(t + L::ACC_Y, g.wrapping_add(g));
    m.write_u16(t + L::VEL_Y, 0);
    m.write_u16(t + L::TIMER, 0);
    anim::alloc_entry(m, t, L::ZIGZAG_GFX);
    layer(m, t, L::GONE_ATTR, L::DIE_LAYER);
    anim::start(m, t, L::ZIGZAG_SCRIPT);
    set_handler(m, t, L::ZIGZAG_LOOP);
    zigzag_loop(m)
}

/// Original: `$0418C2` (animates every frame for the first 8, then on odd
/// frames; ends at 15).
pub fn zigzag_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = move_fall(m, t);
    when(m, t, go, L::KILL_AND_FINISH);
    m.spend(28);
    add16(m, t + L::TIMER, 1);
    let n = m.read_u16(t + L::TIMER);
    if branch(m, (n as i16) < L::ZIGZAG_ALWAYS as i16) {
        m.spend(16);
        anim::step(m, t);
    } else {
        m.spend(16);
        let go = n as i16 >= L::ZIGZAG_END as i16;
        when(m, t, go, L::KILL_AND_FINISH);
        m.spend(20);
        if taken(m, n & 1 != 0, 16) {
            anim::step(m, t);
        }
    }
    m.spend(20);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::KILL_AND_FINISH);
    m.spend(16);
    Flow::Return
}

/// Glider that is launched upwards and falls. Original:
/// `SquadChild_Glide_04191A`.
pub fn glider(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(200);
    set_bit(m, t + L::FLAGS_6B, 4);
    anim::alloc_entry(m, t, L::GLIDE_GFX);
    m.write_u16(t + L::TIMER_KIND, L::GLIDE_KIND);
    slug::add_timer(m, t);
    m.write_u16(t + L::VEL_Y, L::GLIDE_VEL_Y);
    m.write_u16(t + L::ACC_Y, L::GLIDE_GRAVITY);
    let hp = soldier::by_difficulty(m, t, L::GLIDE_HP);
    m.write_u16(t + L::HP, hp);
    anim::start(m, t, L::GLIDE_SCRIPT);
    set_handler(m, t, L::GLIDE_LOOP);
    glider_loop(m)
}

/// Original: `$041964`.
pub fn glider_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = move_fall(m, t);
    when(m, t, go, L::GLIDE_DEATH);
    m.spend(48);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let go = bit(m, t + L::FLAGS_13, 1);
    when(m, t, go, L::DESPAWN);
    m.spend(32);
    clear_bit(m, t + L::FLAGS_13, 3);
    let go = fort::dead(m, t);
    when(m, t, go, L::GLIDE_DEATH);
    m.spend(20);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::KILL_AND_FINISH);
    m.spend(16);
    Flow::Return
}

/// Flash of the trio. Original: `SquadChild_TrioA_0419CC`.
pub fn trio_flash(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(118);
    layer(m, t, L::CHILD_ATTR, L::DIE_LAYER);
    anim::alloc_entry(m, t, L::TRIO_A_GFX);
    anim::start(m, t, L::TRIO_A_SCRIPT);
    squad::pair_a_install(m)
}

/// Orb of the trio: leaves along a path (one of four by `+$9A`) with shadow and
/// step by depth, then chases a player. Original: `SquadChild_TrioB_0419FC`.
pub fn orb(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(280);
    set_bit(m, t + L::FLAGS_6B, 4);
    m.write_u16(t + L::ANGLE, 0);
    m.write_u16(t + L::SPEED, L::TRIO_B_SPEED);
    layer(m, t, L::CHILD_ATTR, L::LAYER);
    anim::alloc_entry(m, t, L::TRIO_B_GFX);
    anim::start(m, t, L::TRIO_B_SCRIPT);
    let k = u32::from(m.read_u16(t + L::ORBIT_SELECT) & 3) * 4;
    let path = m.read_u32(L::TRIO_B_PATHS + k);
    m.write_u32(t + L::PATH, path);
    m.write_u16(t + L::PATH_PHASE, 0);
    m.write_u8(t + L::PATH_STEP, 0);
    set_handler(m, t, L::TRIO_B_LOOP);
    orb_path(m)
}

/// Original: `$041A5C`.
pub fn orb_path(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = path_script::step_ctx(m, t);
    when(m, t, go, L::ORBIT);
    m.spend(48);
    shade(m, t);
    depth_step(m, t);
    anim::step(m, t);
    orb_tail(m, t)
}

/// Pulses in the leader (`+$92`, which holds back its attacks); disappears if
/// the leader falls or the orb leaves the view. Original:
/// `SquadChild_RunTail_041A7A`.
pub fn orb_tail(m: &mut impl Memory, t: u32) -> Flow {
    m.spend(60);
    let owner = m.read_u32(t + L::OWNER);
    let leader = m.read_u32(owner + L::OWNER);
    let n = m.read_u8(leader + L::HEARTBEAT).wrapping_add(1);
    m.write_u8(leader + L::HEARTBEAT, n);
    let go = bit(m, leader + L::FLAGS_13, 0);
    when(m, t, go, L::DESPAWN);
    m.spend(40);
    let go = items::out_of_view_seen(m, t, Some(L::TRIO_MARGINS));
    when(m, t, go, L::KILL_AND_FINISH);
    m.spend(16);
    Flow::Return
}

/// Chases a player turning by 4 every period, for `$B4` frames. Original:
/// `SquadChild_Orbit_041AB4`.
pub fn orbit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(148);
    m.write_u16(t + L::TIMER, 0);
    m.write_u16(t + L::HEADING, L::ORBIT_PHASE);
    for f in L::SHADE {
        m.write_u8(t + f, 0xFF);
    }
    let hp = soldier::by_difficulty(m, t, L::ORBIT_HP);
    m.write_u16(t + L::HP, hp);
    // Picks the table by the `+$7C` of its owner (the orb's parent).
    let owner = m.read_u32(t + L::OWNER);
    let k = usize::from(m.read_u8(owner + L::MIRROR) == L::MIRRORED);
    taken(m, k == 1, 20);
    m.spend(198);
    let k = u32::from(soldier::by_difficulty(m, t, L::ORBIT_INDEX[k]) << 2);
    let rate = m.read_u16(L::ORBIT_TABLE + k);
    m.write_u16(t + L::SPEED, rate);
    let period = m.read_u16(L::ORBIT_TABLE + k + 2);
    m.write_u16(t + L::PERIOD, period);
    let (_, target) = tasks::pick_random_alive(m);
    m.write_u32(t + L::TARGET, target);
    m.write_u16(t + L::ORBIT_TIMEOUT, 0);
    anim::start(m, t, L::ORBIT_SCRIPT);
    set_handler(m, t, L::ORBIT_LOOP);
    orbit_loop(m)
}

/// Original: `$041B30`.
pub fn orbit_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    add16(m, t + L::ORBIT_TIMEOUT, 1);
    let on_time = m.read_u16(t + L::ORBIT_TIMEOUT) as i16 <= L::ORBIT_TIMEOUT_MAX as i16;
    if taken(m, on_time, 28) && {
        let over = !count_down(m, t);
        taken(m, over, 96 + 80)
    } {
        let p = m.read_u16(t + L::PERIOD);
        m.write_u16(t + L::TIMER, p);
        let target = m.read_u32(t + L::TARGET);
        let dx = m.read_u16(target + L::X).wrapping_sub(m.read_u16(t + L::X));
        let dy = m.read_u16(target + L::Y).wrapping_sub(m.read_u16(t + L::Y));
        let a = atan2(m, dx, dy);
        m.write_u16(t + L::HEADING_TARGET, a);
        let (_, h) = phase_step(m, t, 4);
        squad::sincos_velocity(m, t, h);
    }
    m.spend(16);
    let go = move_probe(m, t);
    when(m, t, go, L::ORBIT_DEATH);
    m.spend(84);
    let h = m.read_u16(t + L::HEADING) >> 3;
    m.write_u16(t + L::ANGLE, h);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let go = bit(m, t + L::FLAGS_13, 1);
    when(m, t, go, L::DESPAWN);
    m.spend(32);
    clear_bit(m, t + L::FLAGS_13, 3);
    let go = fort::dead(m, t);
    when(m, t, go, L::ORBIT_DEATH);
    m.spend(10);
    orb_tail(m, t)
}

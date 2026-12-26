//! Player on the ground: landing (standing, crouching, reloading or waiting),
//! waiting with the pistol (which drops any weapon carried) and the common end
//! of the standing states, which picks the next state from the pad: walk, turn,
//! crouch, fire, throw, jump or fall.
//!
//! Original: `Player_SpawnLand_Reset_033ede` (and its loop `$033FAE`),
//! `Player_Stand_034704` (and its loop `$034806`), the standing shot
//! (`Player_ShootStand_0342c4`, `Player_ShootStandUp_03437e`), the turn
//! (`Player_TurnRight_035aba`, `Player_TurnLeft_035bf8` and their loops), the
//! end of walking (`Player_Walk_Tail_03548c`), the waiting poses
//! (`Player_Crouch_033a5e`, `Player_CrouchB_033afc`), throwing a grenade
//! standing (`Player_ThrowGrenade_Stand_0360bc`), walking
//! (`Player_WalkRight_034b38`, `Player_WalkLeft_034d32`, and once under way
//! `Player_WalkLoopRight_0351d8`, `Player_WalkLoopLeft_0354f2`), stopping
//! (`Player_Idle_StateCheck_034046`), crouching down
//! (`Player_CrouchEnter_037c74`) and still while crouching
//! (`Player_CrouchIdle_03827a`, `$0381A2`, `$03820E`), the crouching shot
//! (`Player_CrouchShoot_03873c`), standing up (`Player_CrouchExit_037ec2`,
//! `asm/player/air_death_crouch_036632.s`), `Player_Idle_033d64` (and its loop
//! `$033E2E`), `Player_Idle_Tail_0341a4` (`asm/player/core_032aa8.s`),
//! `Player_PlayWeaponMusicIfFlag_032d32`, `$0267E6`,
//! `Entity_ProbeRevertCcr_027a92` and `Entity_MoveAndCollide_A_026b56` (twin of
//! `$027036`).

use super::{anim, collision, player, player_air, rng, slope, slug, tasks};
use crate::cycles::{branch, BRA, JMP_ABS, JSR, RTS};
use crate::entity::Entity;
use crate::input::{self, Buttons, Edge};
use crate::layout::{player_ground as L, task as T};
use crate::mem::{Machine, Memory};
use crate::player::controls;
use crate::Flow;

fn set_bits(m: &mut impl Memory, a: u32, bits: u8, on: bool) {
    // One `bset`/`bclr` per bit.
    m.spend(16 * bits.count_ones());
    let v = m.read_u8(a);
    m.write_u8(a, if on { v | bits } else { v & !bits });
}

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.spend(16 + 12);
    m.write_u32(t + T::HANDLER, h);
}

fn held(m: &mut impl Memory, t: u32, b: Buttons) -> bool {
    m.spend(JSR + JMP_ABS);
    input::pressed(m, Entity::from_raw(t), b, Edge::Held)
}

/// Body pose: state and the pose just before the script.
fn set_pose(m: &mut impl Memory, t: u32, state: u8, script: u32) {
    put8(m, t + L::STATE, state);
    m.spend(20 + 28);
    let p = m.read_u32(script - 4);
    m.write_u32(t + L::POSE, p);
}

/// Pose, and also the script from the start.
fn restart(m: &mut impl Memory, t: u32, state: u8, script: u32) {
    set_pose(m, t, state, script);
    put8(m, t + L::BYTE_21, 0xFF);
    m.spend(20 + JSR);
    anim::start(m, t, script);
}

/// The shotgun needs reloading (after every shot).
fn shotgun_needs_reload(m: &mut impl Memory, t: u32) -> bool {
    let ready = m.read_u8(t + L::RELOADED) != 0;
    m.spend(16);
    !branch(m, ready) && {
        let other = m.read_u8(t + L::WEAPON) != L::WEAPON_SHOTGUN;
        m.spend(16);
        !branch(m, other)
    }
}

fn wants_crouch(m: &mut impl Memory, t: u32) -> bool {
    let wants = m.read_u8(t + L::FLAGS_88) & L::WANTS_CROUCH != 0;
    m.spend(16);
    !branch(m, !wants)
}

/// Write of a word / byte of the entity, with its time.
fn put(m: &mut impl Memory, a: u32, v: u16) {
    m.spend(12);
    m.write_u16(a, v);
}

fn put8(m: &mut impl Memory, a: u32, v: u8) {
    m.spend(12);
    m.write_u8(a, v);
}

fn set_hitbox(m: &mut impl Memory, t: u32, cb: u32) {
    m.spend(16 + 16);
    m.write_u32(t + L::HITBOX_CB, cb);
}

/// Hit-taking routine.
fn set_hit(m: &mut impl Memory, t: u32, h: u32) {
    m.spend(16);
    m.write_u32(t + L::HIT_HANDLER, h);
}

/// Without movement ([`clear_motion`] and the speed once more).
fn stand_still(m: &mut impl Memory, t: u32) {
    m.spend(JSR);
    clear_motion(m, t);
    put(m, t + L::VEL_X, 0);
}

/// Query of `$02ABCC` (pose variant), which always says no.
fn pose_variant(m: &mut impl Memory) {
    m.spend(JSR + 20 + RTS);
    branch(m, false);
}

/// [`restart`] on its pose-variant branch (it ends in a jump).
fn restart_plain(m: &mut impl Memory, t: u32, state: u8, script: u32) {
    pose_variant(m);
    restart(m, t, state, script);
    m.spend(BRA);
}

/// Per-frame part: flags and aiming, and the voice of the new weapon.
fn frame(m: &mut impl Machine, t: u32) -> bool {
    m.spend(JSR);
    player::frame_common(m, t);
    m.spend(JSR);
    announce_weapon(m, t)
}

/// [`frame`]; with a new weapon goes to state `h`.
fn frame_or(m: &mut impl Machine, t: u32, h: u32) {
    let new = frame(m, t);
    when(m, t, new, h);
}

/// One step on the ground.
fn step(m: &mut impl Machine, t: u32) {
    m.spend(JSR);
    move_ground(m, t);
}

/// Advances the animation.
fn animate(m: &mut impl Machine, t: u32) -> bool {
    m.spend(JSR);
    player::anim_done(m, t)
}

/// Advances the animation: has it ended?
fn finished(m: &mut impl Machine, t: u32) -> bool {
    let end = animate(m, t);
    !branch(m, !end)
}

/// If `on`, goes to state `h`.
fn when(m: &mut impl Memory, t: u32, on: bool, h: u32) {
    if !branch(m, !on) {
        set_handler(m, t, h);
    }
}

fn when_held(m: &mut impl Memory, t: u32, b: Buttons, h: u32) {
    let on = held(m, t, b);
    when(m, t, on, h);
}

fn unless_held(m: &mut impl Memory, t: u32, b: Buttons, h: u32) {
    let on = held(m, t, b);
    when(m, t, !on, h);
}

fn when_down(m: &mut impl Memory, t: u32, h: u32) {
    m.spend(JSR);
    let on = controls::down_held(m, Entity::from_raw(t));
    when(m, t, on, h);
}

fn unless_down(m: &mut impl Memory, t: u32, h: u32) {
    m.spend(JSR);
    let on = input::pressed(m, Entity::from_raw(t), Buttons::DOWN, Edge::Held);
    when(m, t, !on, h);
}

fn when_jump(m: &mut impl Memory, t: u32) {
    m.spend(JSR);
    let jump = controls::jump_held(m, Entity::from_raw(t));
    when(m, t, jump.is_some(), L::JUMP_START);
}

fn in_air(m: &mut impl Machine, t: u32) -> bool {
    let r = m.regs();
    m.spend(JSR);
    collision::probe_floor(m, t, (r.d[3] as u16, r.d[4] as u16)).in_air
}

/// Without ground under the feet goes to state `h`.
fn when_in_air(m: &mut impl Machine, t: u32, h: u32) {
    let air = in_air(m, t);
    when(m, t, air, h);
}

fn publish(m: &mut impl Machine, t: u32) {
    m.spend(JSR);
    player_air::publish_state(m, t);
}

/// `rts` of the state routine.
fn done(m: &mut impl Memory) -> Flow {
    m.spend(RTS);
    Flow::Return
}

fn arm_busy(m: &mut impl Memory, t: u32) -> bool {
    let busy = m.read_u8(t + L::STATUS) & L::ARM_BUSY != 0;
    m.spend(16);
    branch(m, busy)
}

fn no_ammo(m: &mut impl Memory, t: u32) -> bool {
    let ammo = m.read_u16(t + L::AMMO) != 0;
    m.spend(16);
    !branch(m, ammo)
}

/// Is it in one of the arm poses that are kept?
fn keeps_anim(m: &mut impl Memory, t: u32) -> bool {
    let s = m.read_u8(t + L::STATE);
    m.spend(16);
    !branch(m, s < L::KEEP_ANIM.start) && {
        m.spend(16);
        !branch(m, s >= L::KEEP_ANIM.end)
    }
}

/// Is it aiming in direction `aim`? (Branches if not.)
fn aims(m: &mut impl Memory, t: u32, aim: u8) -> bool {
    let on = m.read_u8(t + L::AIM) == aim;
    m.spend(16);
    !branch(m, !on)
}

fn faces_left(m: &mut impl Memory, t: u32) -> bool {
    let left = m.read_u8(t + L::FACING) & L::FACING_LEFT != 0;
    m.spend(16);
    branch(m, left)
}

/// Random number the original asks for and does not use.
fn random(m: &mut impl Memory) {
    m.spend(JSR + 8 + 4);
    rng::next(m);
}

/// After the random number: with `CROUCH_AMMO` bullets, pose B.
fn when_pose_b(m: &mut impl Memory, t: u32) {
    let on = m.read_u16(t + L::AMMO) == L::CROUCH_AMMO;
    m.spend(12);
    when(m, t, on, L::CROUCH_B);
}

/// Walking if moving (to the side of the speed).
fn by_speed(m: &mut impl Memory, t: u32) {
    let vx = m.read_u16(t + L::VEL_X) as i16;
    m.spend(12);
    if branch(m, vx == 0) {
        return;
    }
    if !branch(m, vx < 0) {
        set_handler(m, t, L::WALK_RIGHT);
        m.spend(BRA);
    } else {
        set_handler(m, t, L::WALK_LEFT);
    }
}

/// Walks to the pressed side, or turns if facing the other.
fn move_input(m: &mut impl Memory, t: u32) {
    let left = faces_left(m, t);
    let (to_right, to_left) = if left { (L::TURN_TO_RIGHT, L::WALK_LEFT) } else { (L::WALK_RIGHT, L::TURN_TO_LEFT) };
    when_held(m, t, Buttons::RIGHT, to_right);
    when_held(m, t, Buttons::LEFT, to_left);
    if !left {
        m.spend(BRA);
    }
}

/// Action requested with the pad, if any.
fn wanted_action(m: &mut impl Memory, t: u32) -> Option<u8> {
    m.spend(JSR);
    let a = player_air::action_select(m, t);
    if branch(m, a.is_none()) { None } else { a }
}

/// Goes to the state of action `a`: the matching one of `cases` (compared in
/// order) or `other`.
fn go_action(m: &mut impl Memory, t: u32, a: u8, cases: &[(u8, u32)], other: u32) {
    let mut h = other;
    for &(k, to) in cases {
        m.spend(8);
        if !branch(m, a != k) {
            h = to;
            break;
        }
    }
    set_handler(m, t, h);
    m.spend(BRA);
}

/// Knife, grenade, crouching shot or shot.
fn stand_actions(m: &mut impl Memory, t: u32) {
    if let Some(a) = wanted_action(m, t) {
        go_action(m, t, a, &STAND_ACTIONS, L::SHOOT);
    }
}

const STAND_ACTIONS: [(u8, u32); 4] = [(0xFF, L::MELEE), (3, L::THROW), (4, L::SHOOT_DOWN), (1, L::SHOOT_UP)];

/// The same, crouching.
fn crouch_actions(m: &mut impl Memory, t: u32) {
    if let Some(a) = wanted_action(m, t) {
        go_action(m, t, a, &[(0xFF, L::CROUCH_MELEE), (3, L::CROUCH_THROW)], L::SHOOT_DOWN);
    }
}

/// Horizontal speeds, accelerations and fractions to 0. Original: `$0267E6`.
pub fn clear_motion(m: &mut impl Memory, t: u32) {
    put(m, t + L::ACC_X, 0);
    m.spend(16 + RTS);
    m.write_u32(t + L::VEL_X, 0);
    put(m, t + L::SUB_X, 0);
}

/// If they have just picked up a weapon, announces it with its voice. Original:
/// `Player_PlayWeaponMusicIfFlag_032d32` (C = there was a new weapon; it is the
/// same routine used by the air states).
pub fn announce_weapon(m: &mut impl Machine, t: u32) -> bool {
    player_air::landing_sound(m, t)
}

/// One step on the ground with the entity's position (slopes, ramps, walls) and
/// the depth shading. Returns whether it probed the ground again. Original:
/// `Entity_ProbeRevertCcr_027a92`.
pub fn move_ground(m: &mut impl Machine, t: u32) -> bool {
    let r = m.regs();
    slope::move_a_entity(m, t, (r.d[3] as u16, r.d[4] as u16))
}

/// Landing after getting off the Slug: invulnerable for a while (if the scene
/// is loaded, to hits too) and the normal landing. Original:
/// `Player_SpawnLand_SetInvuln1E_033ec2`.
pub fn land_invuln(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let loaded = m.read_u8(L::LAND_SCENE_LOADED) != 0;
    m.spend(20);
    if !branch(m, !loaded) {
        put8(m, t + L::LAND_TIMER_45, L::LAND_INVULN_FRAMES);
    }
    put8(m, t + L::LAND_TIMER_59, L::LAND_INVULN_FRAMES);
    m.spend(JMP_ABS);
    land(m)
}

/// Landing: resets the arm, landing pose and animation and, by the pad and the
/// weapon, crouches, goes to waiting, reloads or stands. Original:
/// `Player_SpawnLand_Reset_033ede`.
pub fn land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    set_bits(m, t + L::STATUS, L::RIDING, false);
    let forward = m.read_u16(t + L::MODE) == L::MODE_FORWARD;
    m.spend(16);
    if !branch(m, !forward) {
        put(m, t + L::MODE, 0);
    }
    put(m, t + L::OFFSET_X, 0);
    put(m, t + L::OFFSET_Y, 0);
    set_bits(m, t + L::STATUS, L::ARM_BUSY | L::ARM_FIRING | L::STATUS_BIT3, false);
    restart(m, t, L::STATE_LANDED, L::LAND_SCRIPT);
    set_bits(m, t + L::FLAGS_5B, L::GROUNDED, true);
    m.spend(JSR);
    let down = controls::down_held(m, Entity::from_raw(t));
    if !branch(m, !down) {
        m.spend(JMP_ABS);
        return Flow::Goto(L::CROUCH_IDLE);
    }
    if no_ammo(m, t) {
        set_handler(m, t, L::IDLE);
        m.spend(BRA);
        return idle(m);
    }
    if shotgun_needs_reload(m, t) {
        set_handler(m, t, L::RELOAD);
        m.spend(BRA);
        return Flow::Goto(L::RELOAD);
    }
    if wants_crouch(m, t) {
        set_handler(m, t, L::CROUCH);
        m.spend(BRA);
        return Flow::Goto(L::CROUCH);
    }
    set_hit(m, t, L::HIT_ROUTINE);
    stand_still(m, t);
    set_hitbox(m, t, L::HITBOX_STAND);
    set_handler(m, t, L::LAND_LOOP);
    land_loop(m)
}

/// Landing loop: when the animation ends, standing (or crouching, reloading or
/// waiting). Original: `Player_SpawnLand_Reset_033ede__L033fae`.
pub fn land_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    frame_or(m, t, L::REENTER);
    step(m, t);
    if finished(m, t) {
        set_handler(m, t, L::STAND);
        stand_aim(m, t);
        if wants_crouch(m, t) {
            set_handler(m, t, L::CROUCH);
        }
        if shotgun_needs_reload(m, t) {
            set_handler(m, t, L::RELOAD);
        }
        // The original asks for a random number and does not use it.
        random(m);
        let landed = m.read_u8(t + L::STATE) == L::STATE_LANDED;
        m.spend(16);
        if !branch(m, !landed) {
            when_pose_b(m, t);
        }
        if no_ammo(m, t) {
            set_handler(m, t, L::IDLE);
        }
    }
    m.spend(JMP_ABS);
    idle_tail(m, t);
    Flow::Return
}

/// Aims forwards; the history's high nibble holds the flags of the last piece
/// drawn (register leftover of the original).
fn stand_aim(m: &mut impl Memory, t: u32) {
    put8(m, t + L::AIM, L::AIM_FORWARD);
    m.spend(14 + 12);
    let prev = anim::last_part_flags(m, t);
    put8(m, t + L::AIM_HISTORY, (prev << 4) | L::AIM_FORWARD);
}

/// Reloading while standing (the shotgun after every shot): no offset, arm
/// busy, reload pose (with `MODE_RELOAD_ALT`, the other script), standing box
/// and no movement. Original: `Player_Reload_033b9a` (the variant is
/// `$033C8E`).
pub fn reload(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let alt = m.read_u16(t + L::MODE) == L::MODE_RELOAD_ALT;
    m.spend(16);
    if !branch(m, !alt) {
        m.spend(JMP_ABS);
    }
    put(m, t + L::OFFSET_X, 0);
    put(m, t + L::OFFSET_Y, 0);
    set_bits(m, t + L::STATUS, L::ARM_BUSY, true);
    set_bits(m, t + L::STATUS, L::ARM_FIRING | L::STATUS_BIT3, false);
    let script = if alt { L::RELOAD_ALT_SCRIPT } else { L::RELOAD_SCRIPT };
    restart(m, t, L::STATE_CROUCH_RELOAD, script);
    set_hitbox(m, t, L::HITBOX_STAND);
    set_hit(m, t, L::HIT_ROUTINE);
    stand_still(m, t);
    set_handler(m, t, if alt { L::RELOAD_ALT_LOOP } else { L::RELOAD_LOOP });
    reload_loop(m, alt)
}

/// Loop of the standing reload: when the animation ends, standing or walking by
/// the speed, pose B with 4 bullets and (except the variant) the wait without
/// ammo; when the arm is freed marks the shotgun as reloaded; on picking up a
/// weapon enters again; and the end of the waiting states. Original:
/// `Player_Reload_033b9a+$70` / `+$156`.
pub fn reload_loop(m: &mut impl Machine, alt: bool) -> Flow {
    let t = m.task_register();
    frame(m, t);
    step(m, t);
    if finished(m, t) {
        set_handler(m, t, L::STAND);
        by_speed(m, t);
        // The original asks for a random number and does not use it.
        random(m);
        when_pose_b(m, t);
        if !alt && no_ammo(m, t) {
            set_handler(m, t, L::IDLE);
        }
    }
    if !arm_busy(m, t) {
        put8(m, t + L::RELOADED, 1);
    }
    // Second call to the new weapon announcement (the first already handled it:
    // it only enters again if another arrived in between).
    m.spend(JSR);
    let new = announce_weapon(m, t);
    when(m, t, new, L::REENTER);
    m.spend(BRA);
    idle_tail(m, t);
    Flow::Return
}

/// Waiting with the pistol: drops any weapon carried (its ammo becomes the
/// pistol's) and stays still with the waiting animation. Original:
/// `Player_Idle_033d64`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    put(m, t + L::OFFSET_X, 0);
    put(m, t + L::OFFSET_Y, 0);
    set_bits(m, t + L::STATUS, L::ARM_BUSY, true);
    set_bits(m, t + L::STATUS, L::ARM_FIRING | L::STATUS_BIT3, false);
    let armed = m.read_u8(t + L::WEAPON) != L::WEAPON_PISTOL;
    let keep = keeps_anim(m, t) && {
        m.spend(16);
        !branch(m, !armed)
    };
    if keep {
        set_pose(m, t, L::STATE_IDLE, L::IDLE_SCRIPT);
        m.spend(BRA);
    } else {
        restart(m, t, L::STATE_IDLE, L::IDLE_SCRIPT);
    }
    set_hitbox(m, t, L::HITBOX_STAND);
    m.spend(16);
    if !branch(m, !armed) {
        set_hitbox(m, t, L::NO_HITBOX);
        m.spend(16 + JSR + JSR);
        let drop = tasks::spawn(m, L::DROPPED_WEAPON, t);
        anim::copy_sprite_pos(m, t, drop);
    }
    put8(m, t + L::WEAPON, L::WEAPON_PISTOL);
    put(m, t + L::AMMO, L::PISTOL_AMMO);
    set_bits(m, t + L::FLAGS_5B, L::GROUNDED, true);
    set_hit(m, t, L::HIT_ROUTINE);
    stand_still(m, t);
    set_handler(m, t, L::IDLE_LOOP);
    idle_loop(m)
}

/// Waiting loop: on picking up a weapon enters again; when the animation ends,
/// standing or walking by the speed. Original: `Player_Idle_033d64__L033e2e`.
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let new = m.read_u8(t + L::STATUS) & L::NEW_WEAPON != 0;
    m.spend(16);
    if !branch(m, !new) {
        m.spend(JSR);
        announce_weapon(m, t);
        set_handler(m, t, L::REENTER);
        m.spend(BRA);
        return Flow::Goto(L::REENTER);
    }
    m.spend(JSR);
    player::frame_common(m, t);
    step(m, t);
    if finished(m, t) {
        set_handler(m, t, L::STAND);
        by_speed(m, t);
    }
    // Checks whether the arm is busy, but goes on the same.
    arm_busy(m, t);
    m.spend(BRA);
    idle_tail(m, t);
    Flow::Return
}

/// Common end when standing: with the arm free, walk or turn by the direction,
/// crouch and the action (knife, grenade, shot); without ground, the hit; jump;
/// publishing the state and falling into the void. Original:
/// `Player_Idle_Tail_0341a4`.
pub fn idle_tail(m: &mut impl Machine, t: u32) {
    if !arm_busy(m, t) {
        move_input(m, t);
        when_down(m, t, L::CROUCH_ENTER);
        stand_actions(m, t);
    }
    let air = in_air(m, t);
    if !branch(m, !air) {
        // The original sets the hit and, right after (the Z flag of the pointer
        // copy is never 1), the hit's wait without a time limit.
        m.spend(16 + 12);
        branch(m, false);
        set_handler(m, t, L::KNOCK_HOLD);
    }
    when_jump(m, t);
    publish(m, t);
    check_pit(m, t);
    m.spend(RTS);
}

/// Standing pose by where they aim (up or forwards); `restart_fwd` also starts
/// the forward script. Returns whether aiming up.
fn stand_pose(m: &mut impl Memory, t: u32, restart_fwd: bool) -> bool {
    let up = aims(m, t, L::AIM_UP);
    let mode = if up { L::MODE_UP } else { 0 };
    stand_pose_as(m, t, up, mode, restart_fwd);
    up
}

/// Standing mode and pose, aiming up or forwards.
fn stand_pose_as(m: &mut impl Memory, t: u32, up: bool, mode: u16, restart_fwd: bool) {
    put(m, t + L::MODE, mode);
    pose_variant(m);
    if up {
        set_pose(m, t, L::STATE_STAND, L::STAND_UP_SCRIPT);
    } else if restart_fwd {
        restart(m, t, L::STATE_STAND, L::STAND_SCRIPT);
    } else {
        set_pose(m, t, L::STATE_STAND, L::STAND_SCRIPT);
    }
    m.spend(BRA);
}

/// Standing: with one of the arm poses that are kept only restarts the script;
/// otherwise, resets the arm and sets the standing pose. Then, without movement
/// and with the standing hit box, goes on in the loop. Original:
/// `Player_Stand_034704` (and `Player_Stand_Setup_0347e0`).
pub fn stand(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.write_u16(t + L::OFFSET_X, 0);
    m.write_u16(t + L::OFFSET_Y, 0);
    if keeps_anim(m, t) {
        pose_variant(m);
        m.spend(24 + 20 + JSR + BRA);
        anim::start(m, t, L::STAND_SCRIPT);
        set_bits(m, t + L::FLAGS_69, L::WANTS_POSE, false);
        m.spend(BRA);
    } else {
        set_bits(m, t + L::STATUS, L::ARM_BUSY | L::ARM_FIRING | L::STATUS_BIT3, false);
        m.spend(24);
        restart_plain(m, t, L::STATE_STAND, L::STAND_SCRIPT);
    }
    stand_setup(m, t)
}

/// Second half of the standing entry: on the ground, without movement, standing
/// hit box and the standing loop. Original: `Player_Stand_Setup_0347e0`.
fn stand_setup(m: &mut impl Machine, t: u32) -> Flow {
    set_bits(m, t + L::FLAGS_5B, L::GROUNDED, true);
    set_hit(m, t, L::HIT_ROUTINE);
    stand_still(m, t);
    set_hitbox(m, t, L::HITBOX_STAND);
    set_handler(m, t, L::STAND_LOOP);
    stand_loop(m)
}

/// Standing loop: when the animation ends redoes the pose (and may crouch,
/// reload or wait); follows the arm pose if the aim changes; with the arm free
/// walks, turns or crouches; the action; and the end: hit without ground, jump,
/// state and falling into the void. Original: `Player_Stand_034704__L034806`
/// (with `Player_Stand_InputMove_034a00` and `Player_Stand_Tail_034ada`).
pub fn stand_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    frame_or(m, t, L::REENTER);
    step(m, t);
    if finished(m, t) {
        put(m, t + L::OFFSET_X, 0);
        put(m, t + L::OFFSET_Y, 0);
        set_bits(m, t + L::STATUS, L::ARM_BUSY | L::ARM_FIRING | L::STATUS_BIT3, false);
        if stand_pose(m, t, true) {
            set_bits(m, t + L::FLAGS_69, L::WANTS_POSE, true);
        }
        m.spend(BRA);
        if wants_crouch(m, t) {
            set_handler(m, t, L::CROUCH);
        }
        if shotgun_needs_reload(m, t) {
            set_handler(m, t, L::RELOAD);
        }
        // The original asks for a random number and does not use it.
        random(m);
        when_pose_b(m, t);
        if no_ammo(m, t) {
            set_handler(m, t, L::IDLE);
        }
    }
    let standing = m.read_u8(t + L::STATE) == L::STATE_STAND;
    m.spend(16);
    if !branch(m, !standing) {
        let up = aims(m, t, L::AIM_UP);
        follow_aim(m, t, up, |m, mode| stand_pose_as(m, t, up, mode, false));
        if up {
            m.spend(BRA);
        }
    }
    stand_input(m, t)
}

/// If the arm's mode is not that of the aim, changes it with `pose` and, if the
/// change has just been made, asks for the arm pose to be redone.
fn follow_aim<M: Memory>(m: &mut M, t: u32, up: bool, pose: impl FnOnce(&mut M, u16)) {
    let mode = if up { L::MODE_UP } else { 0 };
    let same = m.read_u16(t + L::MODE) == mode;
    m.spend(16);
    if !branch(m, same) {
        pose(m, mode);
        let want = if up { L::AIM_HISTORY_TO_UP } else { L::AIM_HISTORY_TO_FORWARD };
        let fresh = m.read_u8(t + L::AIM_HISTORY) == want;
        m.spend(16);
        if !branch(m, !fresh) {
            set_bits(m, t + L::FLAGS_69, L::WANTS_POSE, true);
        }
    }
}

/// Standing pad handling: with the arm free walks, turns or crouches; the
/// action; and the end: hit without ground, jump, state and falling into the
/// void. Original: `Player_Stand_InputMove_034a00` (and
/// `Player_Stand_Tail_034ada`).
fn stand_input(m: &mut impl Machine, t: u32) -> Flow {
    if !arm_busy(m, t) {
        move_input(m, t);
        when_down(m, t, L::CROUCH_ENTER);
    }
    let heavy = m.read_u8(t + L::WEAPON) == L::WEAPON_HEAVY_MG;
    m.spend(16);
    let can_act = if !branch(m, !heavy) {
        m.spend(BRA);
        true
    } else {
        !arm_busy(m, t)
    };
    if can_act {
        if let Some(a) = wanted_action(m, t) {
            // With bit 3 it only tells up from normal.
            let bit3 = m.read_u8(t + L::STATUS) & L::STATUS_BIT3 != 0;
            m.spend(16);
            let skip = if branch(m, bit3) { 3 } else { 0 };
            go_action(m, t, a, &STAND_ACTIONS[skip..], L::SHOOT);
        }
    }
    stand_tail(m, t);
    Flow::Return
}

/// Enters the standing state again by the pad (after announcing a new weapon):
/// in the facing direction walks, the other way turns and, without a side
/// pressed, stands. Original: `Player_ReenterByInput_0345b8`.
pub fn reenter(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let left = faces_left(m, t);
    let (ahead, back) = if left { (Buttons::LEFT, Buttons::RIGHT) } else { (Buttons::RIGHT, Buttons::LEFT) };
    let on = held(m, t, ahead);
    if !branch(m, !on) {
        m.spend(JMP_ABS);
        return walk(m, left);
    }
    let on = held(m, t, back);
    if !branch(m, !on) {
        m.spend(JMP_ABS);
        return turn(m, !left);
    }
    m.spend(JMP_ABS + if left { 0 } else { BRA });
    stand(m)
}

/// Stop after walking: without horizontal offset (and the vertical one at -1),
/// arm free, on the ground and without movement, with the standing hit box, and
/// the loop. Original: `Player_StandFromWalk_0345fa`.
pub fn stand_from_walk(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    put(m, t + L::OFFSET_X, 0);
    put(m, t + L::OFFSET_Y, 0xFFFF);
    set_bits(m, t + L::STATUS, L::ARM_BUSY | L::ARM_FIRING | L::STATUS_BIT3, false);
    set_bits(m, t + L::FLAGS_5B, L::GROUNDED, true);
    set_hit(m, t, L::HIT_ROUTINE);
    stand_still(m, t);
    set_hitbox(m, t, L::HITBOX_STAND);
    set_handler(m, t, L::STAND_FROM_WALK_LOOP);
    stand_from_walk_loop(m)
}

/// Loop of the stop: when the animation ends goes to standing; if the pose is
/// still the stopped walking one changes it to the standing one (forwards or up
/// by the aim) and, aiming forwards, may crouch; and the standing pad handling.
/// Original: `Player_StandFromWalk_0345fa__L03463e`.
pub fn stand_from_walk_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
        // The original does not check whether the weapon needs announcing.
    frame(m, t);
    step(m, t);
    if finished(m, t) {
        set_handler(m, t, L::STAND);
    }
    let up = aims(m, t, L::AIM_UP);
    let walking = m.read_u32(t + L::POSE) == L::STAND_FROM_WALK_POSE;
    m.spend(20);
    if !branch(m, !walking) {
        stand_pose_as(m, t, up, if up { L::MODE_UP } else { 0 }, false);
    }
    if up {
        m.spend(BRA);
    } else if wants_crouch(m, t) {
        set_handler(m, t, L::CROUCH);
    }
    m.spend(BRA);
    stand_input(m, t)
}

/// Standing shot, forwards (`up = false`) or upwards: marks the arm as firing;
/// on a change of mode, sets the firing pose from the start, and goes on as
/// standing. Original: `Player_ShootStand_0342c4` /
/// `Player_ShootStandUp_03437e`.
pub fn shoot_stand(m: &mut impl Machine, up: bool) -> Flow {
    let t = m.task_register();
    set_bits(m, t + L::STATUS, L::ARM_FIRING, true);
    let mode = if up { L::MODE_UP } else { 0 };
    // The original only looks at the exact opposite mode (1 when firing
    // forwards, 0 when firing up): with another value (e.g. 3) it leaves the
    // mode alone and uses the normal script.
    let other = if up { 0 } else { L::MODE_UP };
    let changed = m.read_u16(t + L::MODE) == other;
    m.spend(16);
    branch(m, !changed);
    let script = match (up, changed) {
        (false, true) => L::SHOOT_SCRIPT_FROM_UP,
        (false, false) => L::SHOOT_SCRIPT,
        (true, true) => L::SHOOT_UP_SCRIPT_FROM_FWD,
        (true, false) => L::SHOOT_UP_SCRIPT,
    };
    if changed {
        put(m, t + L::MODE, mode);
    }
    put(m, t + L::OFFSET_X, 0);
    put(m, t + L::OFFSET_Y, 0);
    restart_plain(m, t, L::STATE_IDLE, script);
    m.spend(BRA + if changed { BRA } else { 0 });
    stand_setup(m, t)
}

/// Turn to the right (`left = false`) or the left: turning pose (aiming up if
/// due), speed to that side and the loop. Original: `Player_TurnRight_035aba` /
/// `Player_TurnLeft_035bf8`.
pub fn turn(m: &mut impl Machine, left: bool) -> Flow {
    let t = m.task_register();
    put(m, t + L::OFFSET_X, 0);
    put(m, t + L::OFFSET_Y, 0);
    set_bits(m, t + L::STATUS, L::ARM_BUSY | L::ARM_FIRING | L::STATUS_BIT3, false);
    let up = m.read_u16(t + L::MODE) == L::MODE_UP;
    m.spend(16);
    if !branch(m, !up) {
        if left {
            // Only to the left does it ask for the variant (and ignores it).
            m.spend(JSR + 20 + RTS);
        }
        restart(m, t, L::STATE_TURN, L::TURN_UP_SCRIPT);
        m.spend(BRA);
    } else {
        restart(m, t, L::STATE_TURN, L::TURN_SCRIPT);
    }
    put(m, t + L::VEL_X, turn_speed(left));
    put(m, t + L::ACC_X, 0);
    set_hit(m, t, L::HIT_ROUTINE);
    set_hitbox(m, t, L::HITBOX_STAND);
    let lp = if left { L::TURN_LEFT_LOOP } else { L::TURN_RIGHT_LOOP };
    set_handler(m, t, lp);
    set_bits(m, t + L::FACING, L::FACING_LEFT, left);
    turn_loop(m, left)
}

fn turn_speed(left: bool) -> u16 {
    if left { L::TURN_SPEED.wrapping_neg() } else { L::TURN_SPEED }
}

/// Turning loop: when the animation ends, standing (or crouching); with the arm
/// free, the action; and the end of walking. Original:
/// `Player_TurnRight_035aba__L035b54` / `Player_TurnLeft_Run_035c98` (with
/// `Player_Turn_Actions_035b90`).
pub fn turn_loop(m: &mut impl Machine, left: bool) -> Flow {
    let t = m.task_register();
    frame_or(m, t, L::REENTER);
    put(m, t + L::VEL_X, turn_speed(left));
    step(m, t);
    if finished(m, t) {
        set_handler(m, t, L::STAND);
        if wants_crouch(m, t) {
            set_handler(m, t, L::CROUCH);
        }
    }
    if left {
        m.spend(BRA);
    }
    if !arm_busy(m, t) {
        stand_actions(m, t);
    }
    m.spend(JMP_ABS);
    walk_tail(m, t);
    Flow::Return
}

/// End of walking: crouch, reload, the wait without ammo, the hit without
/// ground, the jump and publishing the state. Original:
/// `Player_Walk_Tail_03548c`.
pub fn walk_tail(m: &mut impl Machine, t: u32) {
    when_down(m, t, L::CROUCH_ENTER);
    if shotgun_needs_reload(m, t) {
        set_handler(m, t, L::RELOAD);
    }
    if weapon_empty(m, t) {
        set_handler(m, t, L::IDLE);
    }
    when_in_air(m, t, L::KNOCKBACK);
    when_jump(m, t);
    publish(m, t);
    m.spend(RTS);
}

/// Out of ammo with a weapon other than the pistol.
fn weapon_empty(m: &mut impl Memory, t: u32) -> bool {
    no_ammo(m, t) && {
        let pistol = m.read_u8(t + L::WEAPON) == L::WEAPON_PISTOL;
        m.spend(16);
        !branch(m, pistol)
    }
}

/// Speed when crouching by the pressed side (left wins).
fn crawl_speed(m: &mut impl Memory, t: u32) -> u16 {
    m.spend(12);
    let mut v = 0;
    for (b, speed) in [(Buttons::RIGHT, L::CRAWL_SPEED), (Buttons::LEFT, L::CRAWL_SPEED.wrapping_neg())] {
        let on = held(m, t, b);
        if !branch(m, !on) {
            m.spend(12);
            v = speed;
        }
    }
    v
}

/// Crouching down: resets the arm, crouching pose and script, hit routine and
/// crouching hit box, and the loop. Original: `Player_CrouchEnter_037c74`.
pub fn crouch_enter(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    put(m, t + L::OFFSET_X, 0);
    put(m, t + L::OFFSET_Y, 0);
    set_bits(m, t + L::STATUS, L::ARM_BUSY | L::ARM_FIRING | L::STATUS_BIT3, false);
    restart(m, t, L::STATE_CROUCH, L::CROUCH_SCRIPT);
    set_hit(m, t, L::CROUCH_HIT_ROUTINE);
    put(m, t + L::ACC_X, 0);
    set_hitbox(m, t, L::HITBOX_CROUCH);
    set_handler(m, t, L::CROUCH_ENTER_LOOP);
    crouch_enter_loop(m)
}

/// Crouching-down loop: slides to the pressed side; when the animation ends,
/// crouched (or crawling); the action, reload, empty weapon, hit without
/// ground, jump and state. Original: `Player_CrouchEnter_037c74__L037cd0`.
pub fn crouch_enter_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    frame(m, t);
    let v = crawl_speed(m, t);
    m.write_u16(t + L::VEL_X, v);
    step(m, t);
    put(m, t + L::VEL_X, 0);
    if finished(m, t) {
        set_handler(m, t, L::CROUCH_IDLE);
        when_held(m, t, Buttons::RIGHT, L::CRAWL_RIGHT);
        when_held(m, t, Buttons::LEFT, L::CRAWL_LEFT);
    }
    crouch_actions(m, t);
    if shotgun_needs_reload(m, t) {
        set_handler(m, t, L::RELOAD);
    }
    if weapon_empty(m, t) {
        set_handler(m, t, L::CROUCH_EMPTY);
    }
    when_in_air(m, t, L::KNOCKBACK);
    when_jump(m, t);
    publish(m, t);
    done(m)
}

/// Crouched and still: resets the arm, crouched pose from the start, without
/// movement, hit routine and crouching hit box, and the loop. Original:
/// `Player_CrouchIdle_03827a` (with `Player_CrouchIdle_Setup_0382e2`; the other
/// pose, `$279A82`, belongs to the `$02ABCC` branch that is never taken).
pub fn crouch_idle(m: &mut impl Machine) -> Flow {
    crouch_idle_with(m, L::CROUCH_IDLE_SCRIPT)
}

/// Crouched and still with another script: after firing (`$279850`) or throwing
/// (`$27985A`). Original: `Player_CrouchIdleB_0381a2` /
/// `Player_CrouchIdleC_03820e`.
pub fn crouch_idle_with(m: &mut impl Machine, script: u32) -> Flow {
    let t = m.task_register();
    set_bits(m, t + L::STATUS, L::ARM_BUSY | L::ARM_FIRING | L::STATUS_BIT3, false);
    restart_plain(m, t, L::STATE_CROUCH, script);
    if script != L::CROUCH_IDLE_SCRIPT {
        m.spend(BRA);
    }
    set_hit(m, t, L::CROUCH_HIT_ROUTINE);
    stand_still(m, t);
    put(m, t + L::ACC_X, 0);
    set_hitbox(m, t, L::HITBOX_CROUCH);
    set_handler(m, t, L::CROUCH_IDLE_LOOP);
    crouch_idle_loop(m)
}

/// Crouched loop: crawls to the pressed side (backwards with another routine),
/// stands up on releasing down, the action, empty weapon, hit without ground,
/// jump, state and falling into the void. Original:
/// `Player_CrouchIdle_03827a__L038306`.
pub fn crouch_idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    set_bits(m, t + L::FLAGS_8D, L::CROUCHED, true);
    frame_or(m, t, L::CROUCH_REENTER);
    step(m, t);
    animate(m, t);
    let left = faces_left(m, t);
    let (to_right, to_left) =
        if left { (L::CRAWL_RIGHT_BACK, L::CRAWL_LEFT) } else { (L::CRAWL_RIGHT, L::CRAWL_LEFT_BACK) };
    when_held(m, t, Buttons::RIGHT, to_right);
    when_held(m, t, Buttons::LEFT, to_left);
    if !left {
        m.spend(BRA);
    }
    unless_down(m, t, L::CROUCH_EXIT);
    crouch_actions(m, t);
    if weapon_empty(m, t) {
        set_handler(m, t, L::CROUCH_EMPTY);
    }
    when_in_air(m, t, L::KNOCKBACK_DELAY);
    when_jump(m, t);
    publish(m, t);
    check_pit(m, t);
    done(m)
}

/// Crouched with the weapon empty: drops the weapon (back to the pistol with 10
/// bullets) with its animation; without a weapon, crouched and still. Original:
/// `Player_CrouchWeaponEmpty_038086`.
pub fn crouch_empty(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let pistol = m.read_u8(t + L::WEAPON) == L::WEAPON_PISTOL;
    m.spend(16);
    if !branch(m, !pistol) {
        m.spend(JMP_ABS);
        return crouch_idle_with(m, L::CROUCH_IDLE_B_SCRIPT);
    }
    set_bits(m, t + L::STATUS, L::ARM_BUSY, true);
    set_bits(m, t + L::STATUS, L::ARM_FIRING | L::STATUS_BIT3, false);
    restart(m, t, L::STATE_CROUCH_EMPTY, L::CROUCH_EMPTY_SCRIPT);
    set_hitbox(m, t, L::NO_HITBOX);
    m.spend(16 + JSR + JSR);
    let drop = tasks::spawn(m, L::DROPPED_WEAPON, t);
    anim::copy_sprite_pos(m, t, drop);
    put8(m, t + L::WEAPON, L::WEAPON_PISTOL);
    put(m, t + L::AMMO, L::CROUCH_EMPTY_AMMO);
    set_bits(m, t + L::FLAGS_5B, L::GROUNDED, true);
    set_hit(m, t, L::HIT_ROUTINE);
    stand_still(m, t);
    set_handler(m, t, L::CROUCH_EMPTY_LOOP);
    crouch_empty_loop(m)
}

/// Loop: when the animation ends, crouched and still; stands up on releasing
/// down; with the arm free, the action; hit without ground, jump and state
/// (without the falling into the void of the normal crouched loop). Original:
/// `Player_CrouchWeaponEmpty_038086+$86`.
pub fn crouch_empty_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    set_bits(m, t + L::FLAGS_8D, L::CROUCHED, true);
    frame(m, t);
    step(m, t);
    if finished(m, t) {
        set_handler(m, t, L::CROUCH_IDLE_B);
    }
    unless_down(m, t, L::CROUCH_EXIT);
    if !arm_busy(m, t) {
        crouch_actions(m, t);
    }
    when_in_air(m, t, L::KNOCKBACK);
    when_jump(m, t);
    publish(m, t);
    done(m)
}

/// Crouches again by the pad: in the facing direction, crawls; the other way,
/// crawls backwards; without a direction, crouched and still. Original:
/// `Player_CrouchReenterByInput_038044`.
pub fn crouch_reenter(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let left = faces_left(m, t);
    let (ahead, behind) = if left { (Buttons::LEFT, Buttons::RIGHT) } else { (Buttons::RIGHT, Buttons::LEFT) };
    let on = held(m, t, ahead);
    if !branch(m, !on) {
        m.spend(JMP_ABS);
        return crawl(m, left, false);
    }
    let on = held(m, t, behind);
    if !branch(m, !on) {
        m.spend(JMP_ABS);
        return crawl(m, !left, true);
    }
    m.spend(JMP_ABS + if left { 0 } else { BRA });
    crouch_idle(m)
}

/// Crawling to the right (`left = false`) or the left, forwards or backwards
/// (`back`, another script): crawling pose, arm free, hit routine and crouching
/// hit box, crawling speed, faces that side and the loop. Original:
/// `Player_CrawlRight_03842c` / `Player_CrawlLeft_03855a` (with their
/// `_Setup`), `Player_CrawlRight_Alt_038688` / `Player_CrawlLeft_Alt_0386e2`
/// (both branches of `$02ABCC` use the same script).
pub fn crawl(m: &mut impl Machine, left: bool, back: bool) -> Flow {
    let t = m.task_register();
    let script = if back { L::CRAWL_BACK_SCRIPT } else { L::CRAWL_SCRIPT };
    restart_plain(m, t, L::STATE_CROUCH, script);
    if back {
        m.spend(BRA);
    }
    set_bits(m, t + L::STATUS, L::ARM_BUSY | L::ARM_FIRING | L::STATUS_BIT3, false);
    set_hit(m, t, L::CROUCH_HIT_ROUTINE);
    put(m, t + L::VEL_X, crawl_velocity(left));
    put(m, t + L::ACC_X, 0);
    set_hitbox(m, t, L::HITBOX_CROUCH);
    set_bits(m, t + L::FACING, L::FACING_LEFT, left);
    set_handler(m, t, if left { L::CRAWL_LEFT_LOOP } else { L::CRAWL_RIGHT_LOOP });
    crawl_loop(m, left)
}

fn crawl_velocity(left: bool) -> u16 {
    if left { L::CRAWL_MOVE_SPEED.wrapping_neg() } else { L::CRAWL_MOVE_SPEED }
}

/// Crawling loop: advances; on releasing the side, crouched and still; on
/// releasing down, stands up; the crouching action, hit without ground, jump
/// and state. Original: `Player_CrawlRight_03842c__L0384ba` /
/// `Player_CrawlLeft_03855a__L0385e8`.
pub fn crawl_loop(m: &mut impl Machine, left: bool) -> Flow {
    let t = m.task_register();
    set_bits(m, t + L::FLAGS_8D, L::CROUCHED, true);
    frame_or(m, t, L::CROUCH_REENTER);
    put(m, t + L::VEL_X, crawl_velocity(left));
    step(m, t);
    animate(m, t);
    unless_held(m, t, if left { Buttons::LEFT } else { Buttons::RIGHT }, L::CROUCH_IDLE);
    unless_down(m, t, L::CROUCH_EXIT);
    crouch_actions(m, t);
    when_in_air(m, t, L::KNOCKBACK_DELAY);
    when_jump(m, t);
    publish(m, t);
    done(m)
}

/// Throwing a grenade while crouching: the arm does not fire, crouching hit
/// routine, no movement, pose and script of the crouching throw (both branches
/// of `$02ABCC` use the same), crouching hit box and the loop. Original:
/// `Player_CrouchThrowGrenade_0388f0`.
pub fn crouch_throw(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    // The original sets and clears the bit in a row.
    m.spend(16);
    set_bits(m, t + L::STATUS, L::ARM_FIRING, false);
    set_hit(m, t, L::CROUCH_HIT_ROUTINE);
    stand_still(m, t);
    put(m, t + L::ACC_X, 0);
    restart_plain(m, t, L::STATE_CROUCH, L::CROUCH_THROW_SCRIPT);
    set_hitbox(m, t, L::HITBOX_CROUCH);
    set_handler(m, t, L::CROUCH_THROW_LOOP);
    crouch_throw_loop(m)
}

/// Loop of the crouching throw: at the end, crouched and still (script C); with
/// the arm free crawls backwards and the action; stands up on releasing down,
/// hit without ground and state. Original:
/// `Player_CrouchThrowGrenade_0388f0__L038976` (with `JsrPcThunk_038a22`).
pub fn crouch_throw_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    set_bits(m, t + L::FLAGS_8D, L::CROUCHED, true);
    frame(m, t);
    step(m, t);
    if finished(m, t) {
        set_handler(m, t, L::CROUCH_IDLE_C);
    }
    if !arm_busy(m, t) {
        if faces_left(m, t) {
            when_held(m, t, Buttons::RIGHT, L::CRAWL_RIGHT_BACK);
        } else {
            when_held(m, t, Buttons::LEFT, L::CRAWL_LEFT_BACK);
            m.spend(BRA);
        }
        crouch_actions(m, t);
    }
    unless_down(m, t, L::CROUCH_EXIT);
    when_in_air(m, t, L::KNOCKBACK_DELAY);
    publish(m, t);
    done(m)
}

/// Knife while crouching: the arm does not fire, the knife's attack list, no
/// movement, pose (both branches of `$02ABCC` use the same script) and hit box
/// of the crouching knife. Original: `Player_CrouchMelee_038a28`.
pub fn crouch_melee(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    // The original sets and clears the bit in a row.
    m.spend(16);
    set_bits(m, t + L::STATUS, L::ARM_FIRING, false);
    m.spend(16 + 16 + JSR);
    m.write_u32(t + L::ATTACKS, L::MELEE_ATTACKS);
    slug::clear_flags13(m, t);
    for f in [L::VEL_X, L::ACC_X, L::VEL_Y, L::ACC_Y] {
        put(m, t + f, 0);
    }
    set_hit(m, t, L::HIT_ROUTINE);
    restart_plain(m, t, 0, L::CROUCH_MELEE_SCRIPT);
    set_hitbox(m, t, L::HITBOX_CROUCH_MELEE);
    set_handler(m, t, L::CROUCH_MELEE_LOOP);
    crouch_melee_loop(m)
}

/// When the script ends, crouched and still (script C). Original:
/// `Player_CrouchMelee_038a28+$96` (with `JsrPcThunk_038ae0`).
pub fn crouch_melee_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    set_bits(m, t + L::FLAGS_8D, L::CROUCHED, true);
    frame(m, t);
    step(m, t);
    if finished(m, t) {
        set_handler(m, t, L::CROUCH_IDLE_C);
    }
    publish(m, t);
    done(m)
}

/// Reloading while crouching: no offset, arm busy, reload pose, crouching box
/// and no movement. Original: `Player_CrouchReload_038ae6`.
pub fn crouch_reload(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    put(m, t + L::OFFSET_X, 0);
    put(m, t + L::OFFSET_Y, 0);
    set_bits(m, t + L::STATUS, L::ARM_BUSY, true);
    set_bits(m, t + L::STATUS, L::ARM_FIRING | L::STATUS_BIT3, false);
    restart(m, t, L::STATE_CROUCH_RELOAD, L::CROUCH_RELOAD_SCRIPT);
    set_hitbox(m, t, L::HITBOX_CROUCH);
    set_hit(m, t, L::HIT_ROUTINE);
    stand_still(m, t);
    set_handler(m, t, L::CROUCH_RELOAD_LOOP);
    crouch_reload_loop(m)
}

/// At the end, crouched and still (script B); when the arm is freed marks the
/// weapon as reloaded; standing up, action, jump, hit without ground and state.
/// Original: `Player_CrouchReload_038ae6+$62` (with `JsrPcThunk_038bde`).
pub fn crouch_reload_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    set_bits(m, t + L::FLAGS_8D, L::CROUCHED, true);
    frame(m, t);
    step(m, t);
    if finished(m, t) {
        set_handler(m, t, L::CROUCH_IDLE_B);
    }
    if !arm_busy(m, t) {
        put8(m, t + L::RELOADED, 1);
    }
    unless_down(m, t, L::CROUCH_EXIT);
    crouch_actions(m, t);
    when_jump(m, t);
    when_in_air(m, t, L::KNOCKBACK_DELAY);
    publish(m, t);
    done(m)
}

/// Falling into the void with the scene's margins.
pub fn check_pit(m: &mut impl Machine, t: u32) {
    player_air::pit_check(m, t);
}

/// Crouching shot: the arm does not fire, no movement, pose and script of the
/// crouching shot, crouching hit box and the loop. Original:
/// `Player_CrouchShoot_03873c` (both branches of `$02ABCC` use the same
/// script).
pub fn crouch_shoot(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    set_bits(m, t + L::STATUS, L::ARM_FIRING, false);
    set_hit(m, t, L::CROUCH_HIT_ROUTINE);
    stand_still(m, t);
    put(m, t + L::ACC_X, 0);
    restart_plain(m, t, L::STATE_CROUCH, L::CROUCH_SHOOT_SCRIPT);
    set_hitbox(m, t, L::HITBOX_CROUCH);
    set_handler(m, t, L::CROUCH_SHOOT_LOOP);
    crouch_shoot_loop(m)
}

/// Loop of the crouching shot: at the end, crouched and still; with the arm
/// free crawls backwards, the action, reload or empty weapon; stands up on
/// releasing down, jump, hit without ground, state and falling into the void.
/// Original: `Player_CrouchShoot_03873c__L0387c2`.
pub fn crouch_shoot_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    set_bits(m, t + L::FLAGS_8D, L::CROUCHED, true);
    frame(m, t);
    step(m, t);
    if finished(m, t) {
        set_handler(m, t, L::CROUCH_IDLE_B);
    }
    if !arm_busy(m, t) {
        if faces_left(m, t) {
            when_held(m, t, Buttons::RIGHT, L::CRAWL_RIGHT_BACK);
        } else {
            when_held(m, t, Buttons::LEFT, L::CRAWL_LEFT_BACK);
            m.spend(BRA);
        }
        crouch_actions(m, t);
        if shotgun_needs_reload(m, t) {
            set_handler(m, t, L::CROUCH_RELOAD);
        }
        if weapon_empty(m, t) {
            set_handler(m, t, L::CROUCH_EMPTY);
        }
    }
    unless_down(m, t, L::CROUCH_EXIT);
    when_jump(m, t);
    when_in_air(m, t, L::KNOCKBACK_DELAY);
    publish(m, t);
    check_pit(m, t);
    done(m)
}

/// Standing up: resets the arm, standing-up pose and script, crouching hit box
/// and the loop. Original: `Player_CrouchExit_037ec2`.
pub fn crouch_exit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    put(m, t + L::OFFSET_X, 0);
    put(m, t + L::OFFSET_Y, 0);
    set_bits(m, t + L::STATUS, L::ARM_BUSY | L::ARM_FIRING | L::STATUS_BIT3, false);
    restart(m, t, L::STATE_CROUCH, L::CROUCH_EXIT_SCRIPT);
    put(m, t + L::ACC_X, 0);
    set_hitbox(m, t, L::HITBOX_CROUCH);
    set_handler(m, t, L::CROUCH_EXIT_LOOP);
    crouch_exit_loop(m)
}

/// Standing-up loop: slides to the pressed side; when the animation ends,
/// standing (or crouching, reloading, waiting or walking); the action, hit
/// without ground, jump and state. Original:
/// `Player_CrouchExit_037ec2__L037f16`.
pub fn crouch_exit_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    frame(m, t);
    let v = crawl_speed(m, t);
    m.write_u16(t + L::VEL_X, v);
    step(m, t);
    put(m, t + L::VEL_X, 0);
    if finished(m, t) {
        set_handler(m, t, L::STAND);
        if wants_crouch(m, t) {
            set_handler(m, t, L::CROUCH);
        }
        if shotgun_needs_reload(m, t) {
            set_handler(m, t, L::RELOAD);
        }
        // The original asks for a random number and does not use it.
        random(m);
        when_pose_b(m, t);
        if no_ammo(m, t) {
            set_handler(m, t, L::IDLE);
        }
        when_held(m, t, Buttons::RIGHT, L::WALK_LOOP_RIGHT);
        when_held(m, t, Buttons::LEFT, L::WALK_LOOP_LEFT);
    }
    stand_actions(m, t);
    when_in_air(m, t, L::KNOCKBACK);
    when_jump(m, t);
    publish(m, t);
    done(m)
}

/// Standing waiting pose (`b` = the second): resets the arm, pose and script,
/// standing hit box, no movement and the loop. The original calls it "Crouch",
/// but the state (5) and the hit box are the standing ones. Original:
/// `Player_Crouch_033a5e` / `Player_CrouchB_033afc`.
pub fn idle_pose(m: &mut impl Machine, b: bool) -> Flow {
    let t = m.task_register();
    put(m, t + L::OFFSET_X, 0);
    put(m, t + L::OFFSET_Y, 0);
    set_bits(m, t + L::STATUS, L::ARM_BUSY | L::ARM_FIRING | L::STATUS_BIT3, false);
    let script = if b { L::POSE_B_SCRIPT } else { L::POSE_A_SCRIPT };
    restart(m, t, L::STATE_POSE, script);
    set_hitbox(m, t, L::HITBOX_STAND);
    set_hit(m, t, L::HIT_ROUTINE);
    stand_still(m, t);
    set_handler(m, t, if b { L::POSE_B_LOOP } else { L::POSE_A_LOOP });
    idle_pose_loop(m, b)
}

/// Loop of the waiting pose: at the end, standing (or walking if moving); and
/// the end of the waiting states. Original: `$033AC0` / `$033B5E`.
pub fn idle_pose_loop(m: &mut impl Machine, b: bool) -> Flow {
    let t = m.task_register();
    frame(m, t);
    step(m, t);
    if finished(m, t) {
        set_handler(m, t, L::STAND);
        by_speed(m, t);
    }
    m.spend(if b { BRA } else { JMP_ABS });
    idle_tail(m, t);
    Flow::Return
}

/// End of the standing states: hit without ground, jump, state and falling into
/// the void. Original: `Player_Stand_Tail_034ada`.
fn stand_tail(m: &mut impl Machine, t: u32) {
    when_in_air(m, t, L::KNOCKBACK);
    when_jump(m, t);
    publish(m, t);
    check_pit(m, t);
    m.spend(RTS);
}

/// Common entry of the knife: offset, arm free, the knife's attack list and
/// bits 1-2 of `+$13` (both following branches of `$02ABCC` use the same
/// script).
fn melee_setup(m: &mut impl Machine, t: u32, offset_y: u16) {
    put(m, t + L::OFFSET_X, 0);
    put(m, t + L::OFFSET_Y, offset_y);
    set_bits(m, t + L::STATUS, L::ARM_BUSY | L::ARM_FIRING | L::STATUS_BIT3, false);
    m.spend(16 + 16 + JSR);
    m.write_u32(t + L::ATTACKS, L::MELEE_ATTACKS);
    slug::clear_flags13(m, t);
}

/// Knife while standing: no movement, knife pose and goes on in the frame (the
/// first frame does not look at the pad). Original: `Player_Melee_035d34`.
pub fn melee(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    melee_setup(m, t, 0);
    for f in [L::VEL_X, L::ACC_X, L::VEL_Y, L::ACC_Y] {
        put(m, t + f, 0);
    }
    set_hit(m, t, L::HIT_ROUTINE);
    restart_plain(m, t, L::STATE_MELEE, L::MELEE_SCRIPT);
    set_hitbox(m, t, L::HITBOX_MELEE);
    set_handler(m, t, L::MELEE_RUN);
    m.spend(BRA);
    melee_frame(m, t)
}

/// Knife loop: the speed follows the pad (right, left or still) and on a change
/// starts the still, forward or backward script. Original:
/// `Player_Melee_Run_035de0`.
pub fn melee_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(4);
    let mut vel = 0u16;
    for (b, speed) in [(Buttons::RIGHT, L::MELEE_SPEED), (Buttons::LEFT, L::MELEE_SPEED.wrapping_neg())] {
        let on = held(m, t, b);
        if !branch(m, !on) {
            m.spend(4);
            vel = speed;
        }
    }
    let cur = m.read_u16(t + L::VEL_X);
    m.spend(12);
    if !branch(m, vel == cur) {
        m.spend(8);
        let (script, jump) = if !branch(m, vel != 0) {
            (L::MELEE_SCRIPT, BRA)
        } else {
            m.spend(12);
            if !branch(m, (vel as i16) <= (cur as i16)) {
                (L::MELEE_FWD_SCRIPT, BRA)
            } else {
                (L::MELEE_BACK_SCRIPT, 0)
            }
        };
        m.spend(20 + JSR);
        anim::start(m, t, script);
        set_bits(m, t + L::FLAGS_69, L::WANTS_POSE, false);
        m.spend(jump);
    }
    put(m, t + L::VEL_X, vel);
    melee_frame(m, t)
}

/// Knife frame: at the end, standing aiming forwards (or the waiting pose or
/// the wait without ammo); the action and the end of the standing states.
/// Original: `Player_Melee_Frame_035e54` (with `Player_ActionDispatch_035cd8`).
fn melee_frame(m: &mut impl Machine, t: u32) -> Flow {
    frame(m, t);
    step(m, t);
    if finished(m, t) {
        set_handler(m, t, L::STAND);
        stand_aim(m, t);
        if wants_crouch(m, t) {
            set_handler(m, t, L::CROUCH);
        }
        if no_ammo(m, t) {
            set_handler(m, t, L::IDLE);
        }
    }
    m.spend(JSR);
    stand_actions(m, t);
    m.spend(RTS + JMP_ABS);
    stand_tail(m, t);
    Flow::Return
}

/// Knife without stopping the movement: pose of the other knife and the loop.
/// Original: `Player_MeleeAlt_035ea8`.
pub fn melee_alt(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    melee_setup(m, t, 0);
    set_hit(m, t, L::HIT_ROUTINE);
    restart_plain(m, t, L::STATE_MELEE, L::MELEE_ALT_SCRIPT);
    set_hitbox(m, t, L::HITBOX_MELEE);
    set_handler(m, t, L::MELEE_ALT_LOOP);
    melee_alt_loop(m)
}

/// Loop of the other knife: at the end, standing aiming forwards; and the end
/// of walking. Original: `Player_MeleeAlt_035ea8__L035f40`.
pub fn melee_alt_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    frame(m, t);
    step(m, t);
    if finished(m, t) {
        set_handler(m, t, L::STAND);
        stand_aim(m, t);
    }
    m.spend(JMP_ABS);
    walk_tail(m, t);
    Flow::Return
}

/// Throwing a grenade while standing: resets the arm, no movement, throwing
/// pose and script (both branches of `$02ABCC` use the same) and the loop.
/// Original: `Player_ThrowGrenade_Stand_0360bc`.
pub fn throw_stand(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    put(m, t + L::OFFSET_X, 0);
    put(m, t + L::OFFSET_Y, 0);
    set_bits(m, t + L::STATUS, L::ARM_BUSY | L::ARM_FIRING | L::STATUS_BIT3, false);
    for f in [L::VEL_X, L::ACC_X, L::VEL_Y, L::ACC_Y] {
        put(m, t + f, 0);
    }
    set_hit(m, t, L::HIT_ROUTINE);
    restart_plain(m, t, L::STATE_THROW, L::THROW_SCRIPT);
    put8(m, t + L::BYTE_3B, 0);
    set_handler(m, t, L::THROW_LOOP);
    throw_stand_loop(m)
}

/// Loop of the standing throw: at the end, standing aiming forwards (or the
/// waiting pose or the wait without ammo); with the arm free walks, turns,
/// crouches or jumps; the action and the end of the standing states. Original:
/// `Player_ThrowGrenade_Stand_0360bc__L036152`.
pub fn throw_stand_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    frame(m, t);
    step(m, t);
    if finished(m, t) {
        set_handler(m, t, L::STAND);
        stand_aim(m, t);
        if wants_crouch(m, t) {
            set_handler(m, t, L::CROUCH);
        }
        if no_ammo(m, t) {
            set_handler(m, t, L::IDLE);
        }
    }
    if !arm_busy(m, t) {
        move_input(m, t);
        when_down(m, t, L::CROUCH_ENTER);
        when_jump(m, t);
    }
    m.spend(JSR);
    stand_actions(m, t);
    m.spend(RTS + JMP_ABS);
    stand_tail(m, t);
    Flow::Return
}

fn walk_speed(left: bool) -> u16 {
    if left { L::WALK_SPEED.wrapping_neg() } else { L::WALK_SPEED }
}

/// Walking to the right (`left = false`) or the left: from one of the arm poses
/// that are kept only restarts the script; otherwise, resets the arm and sets
/// the walking pose. Then the speed, the standing hit box, the facing and the
/// loop. Original: `Player_WalkRight_034b38` / `Player_WalkLeft_034d32` (with
/// their `_Setup`).
pub fn walk(m: &mut impl Machine, left: bool) -> Flow {
    let t = m.task_register();
    put(m, t + L::OFFSET_X, 0);
    put(m, t + L::OFFSET_Y, 0xFFFF);
    if keeps_anim(m, t) {
        m.spend(20 + JSR);
        anim::start(m, t, L::WALK_SCRIPT);
        set_bits(m, t + L::FLAGS_69, L::WANTS_POSE, false);
        m.spend(BRA);
    } else {
        set_bits(m, t + L::STATUS, L::ARM_BUSY | L::ARM_FIRING | L::STATUS_BIT3, false);
        restart(m, t, L::STATE_WALK, L::WALK_SCRIPT);
    }
    walk_setup(m, t, left)
}

/// Second half of the walking entry. Original: `Player_WalkRight_Setup_034ba4`
/// / `Player_WalkLeft_Setup_034d9e`.
pub fn walk_setup(m: &mut impl Machine, t: u32, left: bool) -> Flow {
    put(m, t + L::VEL_X, walk_speed(left));
    put(m, t + L::ACC_X, 0);
    set_hit(m, t, L::HIT_ROUTINE);
    set_hitbox(m, t, L::HITBOX_STAND);
    set_bits(m, t + L::FACING, L::FACING_LEFT, left);
    set_handler(m, t, if left { L::WALK_LEFT_LOOP } else { L::WALK_RIGHT_LOOP });
    walk_loop(m, left)
}

/// Walking loop: when the animation ends, the long walking loop; follows the
/// arm pose if the aim changes; with the arm free stops on release, turns and
/// the action; and the end of walking. Original: `$034BCA` / `$034DC4` (with
/// `Player_WalkRight_Tail_034ccc`, the same as `Player_Walk_Tail_03548c`).
pub fn walk_loop(m: &mut impl Machine, left: bool) -> Flow {
    let t = m.task_register();
    frame_or(m, t, L::REENTER);
    put(m, t + L::VEL_X, walk_speed(left));
    step(m, t);
    if finished(m, t) {
        set_handler(m, t, if left { L::WALK_LOOP_LEFT } else { L::WALK_LOOP_RIGHT });
    }
    let up = aims(m, t, L::AIM_UP);
    let walking = m.read_u32(t + L::POSE) == L::WALK_AIM_POSE;
    m.spend(20);
    if !branch(m, !walking) {
        put(m, t + L::MODE, if up { L::MODE_UP } else { 0 });
        set_pose(m, t, L::STATE_WALK, if up { L::WALK_UP_SCRIPT } else { L::WALK_SCRIPT });
    }
    if up {
        m.spend(BRA);
    }
    // To the left the end is behind one more jump.
    let mut jump = left;
    if !arm_busy(m, t) {
        let (fwd, back, turn) = if left {
            (Buttons::LEFT, Buttons::RIGHT, L::TURN_TO_RIGHT)
        } else {
            (Buttons::RIGHT, Buttons::LEFT, L::TURN_TO_LEFT)
        };
        unless_held(m, t, fwd, L::STAND_FROM_WALK);
        when_held(m, t, back, turn);
        if let Some(a) = wanted_action(m, t) {
            jump &= a != 4;
            let side = usize::from(left);
            let cases = [(0xFF, L::MELEE), (3, L::THROW), (4, L::SHOOT_DOWN), (1, L::WALK_SHOOT_UP[side])];
            go_action(m, t, a, &cases, L::WALK_SHOOT[side]);
        }
    }
    if jump {
        m.spend(BRA);
    }
    walk_tail(m, t);
    Flow::Return
}

/// Walking once under way, to the right (`left = false`) or the left: from one
/// of the arm poses that are kept only restarts the script (with the arm
/// slightly lower); otherwise, resets the arm and sets the pose. Original:
/// `Player_WalkLoopRight_0351d8` / `Player_WalkLoopLeft_0354f2`.
pub fn walk_long(m: &mut impl Machine, left: bool) -> Flow {
    let t = m.task_register();
    m.write_u16(t + L::OFFSET_X, 0);
    if keeps_anim(m, t) {
        m.spend(20 + JSR);
        anim::start(m, t, L::WALK_LONG_SCRIPT);
        put(m, t + L::OFFSET_Y, 3);
        set_bits(m, t + L::FLAGS_69, L::WANTS_POSE, false);
        m.spend(12 + BRA);
    } else {
        put(m, t + L::OFFSET_Y, 0xFFFF);
        m.spend(12);
        set_bits(m, t + L::STATUS, L::ARM_BUSY | L::ARM_FIRING | L::STATUS_BIT3, false);
        restart(m, t, L::STATE_WALK_LONG, L::WALK_LONG_SCRIPT);
    }
    walk_long_setup(m, t, left)
}

/// Second half. Original: `Player_WalkLoopRight_Setup_035250` /
/// `Player_WalkLoopLeft_Setup_03556a`.
pub fn walk_long_setup(m: &mut impl Machine, t: u32, left: bool) -> Flow {
    put(m, t + L::VEL_X, walk_speed(left));
    put(m, t + L::ACC_X, 0);
    set_hit(m, t, L::HIT_ROUTINE);
    set_hitbox(m, t, L::HITBOX_STAND);
    set_bits(m, t + L::FACING, L::FACING_LEFT, left);
    set_handler(m, t, if left { L::WALK_LONG_LEFT_RUN } else { L::WALK_LONG_RIGHT_RUN });
    walk_long_run(m, left)
}

/// Loop of walking under way: when the animation ends redoes the pose; follows
/// the arm pose if the aim changes; with the arm busy stops on release or turns
/// without changing state; free, goes to waiting on release, turns and the
/// action; and the end of walking. Original: `$035276` /
/// `Player_WalkLoopLeft_Run_035590`.
pub fn walk_long_run(m: &mut impl Machine, left: bool) -> Flow {
    let t = m.task_register();
    frame_or(m, t, L::REENTER);
    put(m, t + L::VEL_X, walk_speed(left));
    step(m, t);
    if finished(m, t) {
        put(m, t + L::OFFSET_X, 0);
        put(m, t + L::OFFSET_Y, 0xFFFF);
        set_bits(m, t + L::STATUS, L::ARM_BUSY | L::ARM_FIRING | L::STATUS_BIT3, false);
        if keeps_anim(m, t) {
            set_pose(m, t, L::STATE_WALK_LONG, L::WALK_LONG_SCRIPT);
            m.spend(BRA);
        } else {
            restart(m, t, L::STATE_WALK_LONG, L::WALK_LONG_SCRIPT);
        }
    }
    let long = m.read_u8(t + L::STATE) == L::STATE_WALK_LONG;
    m.spend(16);
    if !branch(m, !long) {
        let up = aims(m, t, L::AIM_UP);
        follow_aim(m, t, up, |m, mode| {
            put(m, t + L::MODE, mode);
            pose_variant(m);
            let script = if up { L::WALK_LONG_UP_SCRIPT } else { L::WALK_LONG_SCRIPT };
            set_pose(m, t, L::STATE_WALK_LONG, script);
            m.spend(BRA);
        });
        if up {
            m.spend(BRA);
        }
    }
    let (fwd, back, turn) = if left {
        (Buttons::LEFT, Buttons::RIGHT, L::TURN_TO_RIGHT)
    } else {
        (Buttons::RIGHT, Buttons::LEFT, L::TURN_TO_LEFT)
    };
    let busy = m.read_u8(t + L::STATUS) & L::ARM_BUSY != 0;
    m.spend(16);
    let free = branch(m, !busy);
    unless_held(m, t, fwd, if free { L::IDLE_STATE_CHECK } else { L::STAND });
    let turning = held(m, t, back);
    if !branch(m, !turning) {
        // Looks at the arm again: busy, just turns around.
        m.spend(16);
        if branch(m, free) {
            set_handler(m, t, turn);
        } else {
            let f = m.read_u8(t + L::FACING) ^ L::FACING_LEFT;
            m.write_u8(t + L::FACING, f);
            m.spend(16 + BRA);
        }
    }
    if !free {
        m.spend(BRA);
    } else {
        if let Some(a) = wanted_action(m, t) {
            let side = usize::from(left);
            let cases = [(0xFF, L::MELEE), (3, L::THROW), (4, L::SHOOT_DOWN), (1, L::WALK_LONG_SHOOT_UP[side])];
            go_action(m, t, a, &cases, L::WALK_LONG_SHOOT[side]);
        }
    }
    if left {
        m.spend(BRA);
    }
    walk_tail(m, t);
    Flow::Return
}

/// Stopping: with one of the arm poses that are kept or aiming up, standing;
/// otherwise, the stopping pose, no movement, on the ground, and by the weapon
/// waiting, reloading, the waiting pose or the loop. Original:
/// `Player_Idle_StateCheck_034046`.
pub fn stop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let keep = keeps_anim(m, t) || {
        let up = m.read_u16(t + L::MODE) == L::MODE_UP;
        m.spend(16);
        !branch(m, !up)
    };
    if keep {
        m.spend(JMP_ABS);
        return stand(m);
    }
    put(m, t + L::OFFSET_X, 0);
    put(m, t + L::OFFSET_Y, 0);
    restart(m, t, L::STATE_POSE, L::STOP_SCRIPT);
    set_bits(m, t + L::STATUS, L::ARM_BUSY | L::ARM_FIRING | L::STATUS_BIT3, false);
    set_bits(m, t + L::FLAGS_5B, L::GROUNDED, true);
    set_hit(m, t, L::HIT_ROUTINE);
    stand_still(m, t);
    set_hitbox(m, t, L::HITBOX_STAND);
    if no_ammo(m, t) {
        set_handler(m, t, L::IDLE);
        m.spend(BRA);
        return idle(m);
    }
    if shotgun_needs_reload(m, t) {
        set_handler(m, t, L::RELOAD);
        m.spend(BRA);
        return Flow::Goto(L::RELOAD);
    }
    if wants_crouch(m, t) {
        set_handler(m, t, L::CROUCH);
        m.spend(BRA);
        return idle_pose(m, false);
    }
    set_handler(m, t, L::STOP_LOOP);
    stop_loop(m)
}

/// Stopping loop: when the animation ends, standing aiming forwards (or the
/// waiting pose, reloading or waiting); and the end of the waiting states.
/// Original: `$03411A`.
pub fn stop_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    frame(m, t);
    step(m, t);
    if finished(m, t) {
        set_handler(m, t, L::STAND);
        stand_aim(m, t);
        if wants_crouch(m, t) {
            set_handler(m, t, L::CROUCH);
        }
        if shotgun_needs_reload(m, t) {
            set_handler(m, t, L::RELOAD);
        }
        // The original asks for a random number and does not use it.
        random(m);
        let landed = m.read_u8(t + L::STATE) == L::STATE_LANDED;
        m.spend(16);
        if !branch(m, !landed) {
            when_pose_b(m, t);
        }
        if no_ammo(m, t) {
            set_handler(m, t, L::IDLE);
        }
    }
    idle_tail(m, t);
    Flow::Return
}

// --- Walking while shooting ----------------------------------------------------

/// Pose of walking while firing (forwards or upwards): `state` is the walking
/// state (normal or under way) and `same` the script if the aim does not
/// change; if it does, the transition one. If the current state is one of the
/// "low" ones it only changes the pose and asks for it to be redone; otherwise,
/// the animation restarts. Original: `Player_WalkShootPose_034ede`,
/// `Player_WalkShootUpPose_035052`, `Player_WalkLoopShootPose_0357fa`,
/// `_Alt_0358aa`, `Player_WalkLoopShootUpPose_03595a` y `_Alt_035a0a`.
pub fn walk_shoot_pose(m: &mut impl Memory, t: u32, up: bool, state: u8, same: u32) {
    set_bits(m, t + L::STATUS, L::ARM_FIRING, true);
    let mode = if up { L::MODE_UP } else { 0 };
    // Comes from the other aim (the original only looks at that exact value).
    let other = if up { 0 } else { L::MODE_UP };
    let changed = m.read_u16(t + L::MODE) == other;
    m.spend(16);
    branch(m, !changed);
    let script = match (changed, up) {
        (true, false) => L::WALK_SHOOT_FROM_UP,
        (true, true) => L::WALK_SHOOT_UP_FROM_FWD,
        (false, _) => same,
    };
    let high = m.read_u8(t + L::STATE) >= L::STATE_SHOOT_KEEP;
    m.spend(16);
    if !branch(m, high) {
        set_bits(m, t + L::FLAGS_69, L::WANTS_POSE, true);
        set_pose(m, t, state, script);
        m.spend(BRA);
    } else {
        restart(m, t, state, script);
    }
    if changed {
        m.spend(BRA);
    }
    put(m, t + L::MODE, mode);
    m.spend(RTS);
}

/// Starts walking while shooting. `long` = walk already under way.
/// Original: `Player_WalkRight_Shoot_034eca`, `_ShootUp_03503e`,
/// `Player_WalkLeft_Shoot_0351b0`, `_ShootUp_0351c4`,
/// `Player_WalkLoopRight_Shoot_0357aa`, `_ShootUp_0357be`,
/// `Player_WalkLoopLeft_Shoot_0357d2` y `_ShootUp_0357e6`.
pub fn walk_shoot(m: &mut impl Machine, left: bool, up: bool, long: bool) -> Flow {
    let t = m.task_register();
    let (off, state, same) = match (long, up) {
        (false, false) => (L::WALK_SHOOT_OFFSET, L::STATE_WALK_SHOOT, L::WALK_SHOOT_SCRIPT),
        (false, true) => (L::WALK_SHOOT_OFFSET, L::STATE_WALK_SHOOT, L::WALK_SHOOT_UP_SCRIPT),
        (true, false) => (L::WALK_LONG_SHOOT_OFFSET, L::STATE_WALK_LONG_SHOOT, L::WALK_SHOOT_SCRIPT),
        (true, true) => (L::WALK_LONG_SHOOT_UP_OFFSET, L::STATE_WALK_LONG_SHOOT, L::WALK_SHOOT_UP_SCRIPT),
    };
    put(m, t + L::OFFSET_X, off.0);
    put(m, t + L::OFFSET_Y, off.1);
    m.spend(JSR + BRA);
    walk_shoot_pose(m, t, up, state, same);
    if long {
        walk_long_setup(m, t, left)
    } else {
        walk_setup(m, t, left)
    }
}

//! Firing the Slug's cannon: the entry (stopped or on the flat), the loop while
//! the shot lasts and the recoil when the script ends.
//!
//! On firing it creates the projectile (and the muzzle smoke) or, if the player
//! does not have bit 2 in their mask this frame, only the falling smoke; uses
//! up one round of ammo and sets the wait.
//!
//! Original: `Slug_FireIdle_02c190`, `Slug_FireFlat_02c24a` (loop `$02C33A`),
//! `Slug_FireRecoil_02c432` (loop `$02C46E`), `Slug_FireFlatResume_02c554`,
//! `Slug_FireMoveRight_02c572` and `Slug_FireMoveLeft_02c648`,
//! `Slug_FireSlope_02c71e` (`asm/slug/states_02ae3e.s`) and
//! `Slug_GaugeTick_02aab0`.

use super::{anim, hits, player_ground, slug, slug_drive, slug_hunker, slug_jump, tasks, turret};
use crate::cycles::{branch, BRA, JSR, RTS};
use crate::entity::Entity;
use crate::input::{self, Buttons, Edge};
use crate::layout::{slug_drive as D, slug_fire as L, slug_idle as I, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Child behind its siblings, at the Slug's position.
fn spawn_here(m: &mut impl Memory, t: u32, handler: u32) -> u32 {
    let (c, _) = tasks::spawn_last(m, handler, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

/// Script by slope (if any) and hit box; returns the index.
fn start_script(m: &mut impl Memory, t: u32, scripts: u32) -> u16 {
    let b = m.read_u8(t + I::FLAGS_8C);
    m.write_u8(t + I::FLAGS_8C, b & !I::BIT_8C_5);
    let idx = slug::slope_anim_idx(m, t);
    let off = u32::from(idx.wrapping_mul(4)) as u16 as i16 as u32;
    let script = m.read_u32(scripts.wrapping_add(off));
    slug::start_script(m, t, script);
    idx
}

/// Uses up one round of ammo (if any is left). Original:
/// `Slug_GaugeTick_02aab0`.
pub fn gauge_tick(m: &mut impl Memory, t: u32) {
    m.spend(36 + RTS);
    let a = m.read_u8(t + D::AMMO);
    m.write_u8(t + D::AMMO, a.saturating_sub(1));
}

/// The projectile and smoke `smoke` (or only the falling smoke `drop`), ammo
/// and wait.
pub(super) fn shoot(m: &mut impl Memory, t: u32, shell: u32, smoke: u32, drop: u32) {
    let blocked = turret::player_mask_hit(m, t, L::MASK_BIT);
    if branch(m, blocked) {
        m.spend(20 + 3 * JSR);
        let c = spawn_here(m, t, drop);
        turret::copy_pilot(m, t, c);
    } else {
        let left = m.read_u8(t + L::SIDE) == 0xFF;
        m.spend(16);
        let h = if branch(m, left) {
            m.spend(20 + 2 * JSR);
            L::SHELL_LEFT
        } else {
            m.spend(20 + 2 * JSR + BRA);
            shell
        };
        let c = spawn_here(m, t, h);
        turret::copy_pilot(m, t, c);
        m.spend(20 + 3 * JSR + BRA);
        spawn_here(m, t, smoke);
    }
    let empty = m.read_u8(t + D::AMMO) == 0;
    m.spend(16);
    if !branch(m, empty) {
        m.spend(JSR);
        gauge_tick(m, t);
    }
    m.write_u8(t + D::COOLDOWN, L::COOLDOWN);
}

/// Common entry: script, box, `+$20`, the projectile and the smoke, ammo, wait,
/// and on to the loop. `shell` = projectile to the right; `base` = base of
/// `+$20`.
fn fire(m: &mut impl Machine, shell: u32, base: u8) -> Flow {
    let t = m.task_register();
    m.spend(70 + 112 + 60 + 28);
    let idx = start_script(m, t, L::SCRIPTS);
    let off = u32::from(idx.wrapping_mul(4)) as u16 as i16 as u32;
    let attack = m.read_u32(D::FLAT_ATTACKS.wrapping_add(off));
    m.write_u32(t + D::HITBOX_CB, attack);
    m.write_u8(t + D::BYTE_20, base.wrapping_add((idx.wrapping_mul(4) & 0xFF) as u8 >> 2));
    shoot(m, t, shell, L::SMOKE, L::SMOKE_DROP);
    let b = m.read_u8(t + L::FLAGS_8D);
    m.write_u8(t + L::FLAGS_8D, b | L::FIRED);
    m.write_u32(t + D::HANDLER_60, D::FLAT_HANDLER_60);
    let moving = input::pressed(m, Entity::from_raw(t), Buttons(L::MOVE_BUTTONS), Edge::Held);
    if !branch(m, moving) {
        m.spend(24);
        m.write_u16(t + I::VEL_X, 0);
        m.write_u16(t + I::ACC_X, 0);
    }
    set_handler(m, t, L::LOOP);
    fire_loop(m)
}

/// Shoots while standing. Original: `Slug_FireIdle_02c190`.
pub fn fire_idle(m: &mut impl Machine) -> Flow {
    // Jumps to the end of the other variant.
    m.spend(BRA);
    fire(m, L::SHELL_IDLE, L::IDLE_BYTE_20)
}

/// Fires on the flat. Original: `Slug_FireFlat_02c24a`.
pub fn fire_flat(m: &mut impl Machine) -> Flow {
    fire(m, L::SHELL_FLAT, L::FLAT_BYTE_20)
}

/// X speed limited to ±`MAX_VEL`.
fn clamp_vel(m: &mut impl Memory, t: u32) {
    let v = slug::clamp(m, t + I::VEL_X, L::MAX_VEL);
    m.write_u16(t + I::VEL_X, v);
}

/// No driver, getting off and the hits.
fn tail(m: &mut impl Memory, t: u32) -> Flow {
    slug_drive::go_alone(m, t, D::IDLE_ENTER_B);
    slug_drive::go_eject(m, t, D::EJECT);
    slug::damage_tail(m, t);
    Flow::Return
}

/// While firing: another shot, moving, physics, when the script ends the
/// recoil; with little wait left, crouching or jumping; falling. Original:
/// `Slug_FireFlat_02c24a__L02c33a`.
pub fn fire_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    slug_drive::go_fire(m, t, L::FIRE_FLAT);
    m.spend(JSR + slug_drive::PUSH_GATE);
    slug_drive::go_push(m, t, true, L::MOVE_RIGHT);
    slug_drive::go_push(m, t, false, L::MOVE_LEFT);
    m.spend(76 + slug::CLEAR_CARRY);
    slug::update_anim(m, t);
    clamp_vel(m, t);
    // `jsr $02ABC0` always says no: it does not stop.
    branch(m, true);
    m.spend(JSR);
    let stopped = slug_jump::physics_g(m, t);
    slug::go_if(m, t, stopped, D::IDLE_SLOPE);
    m.spend(2 * JSR);
    slug::update_steering(m, t);
    let done = anim::step(m, t);
    slug::go_if(m, t, done, L::RECOIL);
    let busy = m.read_u8(t + D::COOLDOWN) >= L::COOLDOWN_FREE;
    m.spend(16);
    if !branch(m, busy) {
        slug_drive::go_crouch(m, t, D::CROUCH_BY_SLOPE);
        slug_drive::go_jump(m, t);
    }
    slug_drive::go_air(m, t, D::FALL);
    tail(m, t)
}

/// Recoil after the shot. Original: `Slug_FireRecoil_02c432`.
pub fn recoil(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(70 + 70);
    let idx = start_script(m, t, L::RECOIL_SCRIPTS);
    m.write_u8(t + D::BYTE_20, D::FLAT_BYTE_20.wrapping_add((idx.wrapping_mul(4) & 0xFF) as u8 >> 2));
    set_handler(m, t, L::RECOIL_LOOP);
    recoil_loop(m)
}

/// Original: `Slug_FireRecoil_02c432__L02c46e`.
pub fn recoil_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56 + slug_drive::PUSH_GATE);
    m.write_u16(t + I::VEL_X, 0);
    m.write_u16(t + I::ACC_X, 0);
    slug::update_anim(m, t);
    slug_drive::go_push(m, t, true, D::ACCEL_RIGHT);
    slug_drive::go_push(m, t, false, D::ACCEL_LEFT);
    m.spend(60);
    clamp_vel(m, t);
    let level = slug_hunker::physics(m, t);
    slug::go_if(m, t, !level, D::IDLE_SLOPE);
    m.spend(2 * JSR);
    slug::update_steering(m, t);
    let done = anim::step(m, t);
    slug::go_if(m, t, done, D::IDLE_FLAT);
    slug_drive::go_crouch(m, t, D::CROUCH_BY_SLOPE);
    slug_drive::go_air(m, t, D::FALL);
    slug_drive::go_jump(m, t);
    slug_drive::go_fire(m, t, L::FIRE_FLAT);
    tail(m, t)
}

/// Back to the stopped firing loop after releasing the direction. Original:
/// `Slug_FireFlatResume_02c554`.
pub fn resume(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    player_ground::clear_motion(m, t);
    m.write_u16(t + I::VEL_X, 0);
    m.write_u32(t + D::HANDLER_60, D::FLAT_HANDLER_60);
    set_handler(m, t, L::LOOP);
    fire_loop(m)
}

/// Fires while advancing to `right` at the thrust speed. Original:
/// `Slug_FireMoveRight_02c572` / `Slug_FireMoveLeft_02c648`.
pub fn move_enter(m: &mut impl Machine, right: bool) -> Flow {
    let t = m.task_register();
    let v = if right { D::PUSH_RIGHT } else { D::PUSH_LEFT };
    m.spend(52);
    m.write_u16(t + I::VEL_X, v);
    m.write_u16(t + I::ACC_X, 0);
    set_handler(m, t, if right { L::MOVE_RIGHT_LOOP } else { L::MOVE_LEFT_LOOP });
    move_loop(m, right)
}

/// Moving while firing: on a slope goes to the slope states; on release, back
/// to the stopped shot (or changes direction); when the script ends, cruise.
/// Original: `Slug_FireMoveRight_02c572+$10` / `Slug_FireMoveLeft_02c648+$10`.
pub fn move_loop(m: &mut impl Machine, right: bool) -> Flow {
    let t = m.task_register();
    let (slope, cruise, other) = if right {
        (D::SLOPE_FROM_RIGHT, D::CRUISE_RIGHT, L::MOVE_LEFT)
    } else {
        (D::SLOPE_FROM_LEFT, D::CRUISE_LEFT, L::MOVE_RIGHT)
    };
    slug_drive::rolling(m, t, slope);
    // The original checks both directions in this order: first its own (on
    // release, resumes) and then the opposite one.
    slug_drive::keep_pushing(m, t, right, L::RESUME, other);
    m.spend(JSR);
    let done = anim::step(m, t);
    slug::go_if(m, t, done, cruise);
    m.spend(JSR);
    hits::run_attack_list(m, t);
    slug_drive::go_crouch(m, t, D::CROUCH_BY_SLOPE);
    slug_drive::go_air(m, t, D::FALL);
    slug_drive::go_jump(m, t);
    tail(m, t)
}

/// Fires on a slope. Original: `Slug_FireSlope_02c71e`.
pub fn fire_slope(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36 + 40 + 60);
    let b = m.read_u8(t + I::FLAGS_8C);
    m.write_u8(t + I::FLAGS_8C, b & !I::BIT_8C_5);
    shoot(m, t, L::SHELL_FLAT, L::SMOKE, L::SMOKE_DROP_SLOPE);
    slug_drive::follow_tilt(m, t);
    let b = m.read_u8(t + L::FLAGS_8D);
    m.write_u8(t + L::FLAGS_8D, b | L::FIRED);
    m.write_u32(t + D::HANDLER_60, D::FLAT_HANDLER_60);
    set_handler(m, t, L::SLOPE_LOOP);
    fire_slope_loop(m)
}

/// A single frame: physics and pose, and back to waiting on the slope (unless
/// falling, jumping, another shot, no driver or hits). The original checks
/// neither the physics nor the end of the script, nor whether the player gets
/// off. Original: `Slug_FireSlope_02c71e+$100`.
pub fn fire_slope_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(152 + 28);
    let b = m.read_u8(t + D::FLAGS_8D);
    m.write_u8(t + D::FLAGS_8D, b | D::BIT_8D_2);
    slug::update_anim_keep_idx(m, t);
    let vy = slug::clamp(m, t + I::VEL_Y, L::MAX_VEL_Y);
    m.write_u16(t + I::VEL_Y, vy);
    slug_jump::physics_g(m, t);
    slug::update_steering(m, t);
    anim::step(m, t);
    slug_drive::follow_tilt(m, t);
    set_handler(m, t, D::IDLE_SLOPE);
    slug_drive::go_air(m, t, D::FALL);
    slug_drive::go_jump(m, t);
    slug_drive::go_fire(m, t, D::FIRE_SLOPE);
    slug_drive::go_alone(m, t, D::IDLE_ENTER_B);
    slug::damage_tail(m, t);
    Flow::Return
}

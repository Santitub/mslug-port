//! Slug when hit: on the ground it shakes (with a script by slope) and goes
//! back to waiting on the flat at the end; in the air it is thrown upwards and,
//! on falling, follows the landing with the shake.
//!
//! Original: `Slug_HitReact_02d63e` (both entries, `$02D63E` and `$02D67C`, and
//! its loop `$02D6CE`), `Slug_HitLaunchA_02d736` (loop `$02D78C`),
//! `Slug_HitLaunchB_02d802` (loop `$02D852`), `Slug_HitLandA_02d8c8` (loop
//! `$02D908`) and `Slug_HitLandB_02d980` (loop `$02D9C0`)
//! (`asm/slug/states_02ae3e.s`) and `$05E722`.

use super::{anim, manual_icons, slug, slug_drive, slug_hunker, slug_idle};
use crate::cycles::{branch, JSR, RTS};
use crate::layout::{slug_hit as L, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

fn set_bits(m: &mut impl Memory, a: u32, bits: u8, on: bool) {
    let v = m.read_u8(a);
    m.write_u8(a, if on { v | bits } else { v & !bits });
}

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Common entry: script from table `scripts` by slope (if any) and fixed
/// `+$20`.
fn pose(m: &mut impl Memory, t: u32, scripts: u32) {
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    let idx = slug::slope_anim_idx(m, t);
    let script = m.read_u32(scripts + u32::from(idx) * 4);
    slug::start_script(m, t, script);
    m.write_u8(t + L::BYTE_20, L::BYTE_20_HIT);
}

/// Timers `+$45` and `+$59` (the latter is `$05E722`), and invulnerable.
fn keep_timers(m: &mut impl Memory, t: u32) {
    m.write_u8(t + L::TIMER_45, L::TIMER_FRAMES);
    m.write_u8(t + L::TIMER_59, L::TIMER_FRAMES);
    set_bits(m, t + L::FLAGS_13, L::BIT_13_3, false);
}

const SET_TIMER_59: u32 = 12 + RTS;

/// Shake on the ground (variant `k`: 0 = `$02D63E`, 1 = `$02D67C`).
pub fn react(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(70 + 56 + 60);
    pose(m, t, L::REACT_SCRIPTS[k]);
    manual_icons::stop_motion(m, t);
    m.write_u32(t + L::HANDLER_60, L::REACT_HANDLER_60);
    set_handler(m, t, L::REACT_LOOP);
    react_loop(m)
}

/// Shake loop. Original: `Slug_HitReact_02d63e__L02d6ce`.
pub fn react_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u8(t + L::TIMER_45, L::TIMER_FRAMES);
    set_bits(m, t + L::FLAGS_13, L::BIT_13_3, false);
    slug::update_anim(m, t);
    slug_idle::leave_chassis_regs(m, t);
    slug_hunker::physics(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(92 + SET_TIMER_59);
        set_handler(m, t, L::IDLE_FLAT);
        m.write_u8(t + L::TIMER_45, L::TIMER_FRAMES);
        m.write_u8(t + L::TIMER_59, L::TIMER_FRAMES);
        m.write_u32(t + L::HITBOX_CB, L::DRIVE_HITBOX);
    }
    slug_drive::go_air(m, t, L::FALL);
    slug_drive::go_alone(m, t, L::IDLE_ENTER_B);
    go_destroyed(m, t, L::DEATH_EXPLODE);
    m.spend(RTS);
    Flow::Return
}

/// Thrown into the air (variant `k`: 0 = A, 1 = B). Original:
/// `Slug_HitLaunchA_02d736` / `Slug_HitLaunchB_02d802`.
pub fn launch(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(70 + [126, 110][k]);
    pose(m, t, L::LAUNCH_SCRIPTS[k]);
    m.write_u16(t + L::VEL_Y, L::LAUNCH_VEL_Y);
    m.write_u16(t + L::ACC_Y, L::LAUNCH_GRAVITY);
    m.write_u16(t + L::ACC_X, 0);
    set_handler(m, t, L::LAUNCH_LOOP[k]);
    launch_loop(m, k)
}

/// Flight after the hit. Original: `$02D78C` / `$02D852`.
pub fn launch_loop(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(140 + SET_TIMER_59);
    set_bits(m, t + L::FLAGS_8D, L::IN_AIR, true);
    keep_timers(m, t);
    slug::update_anim_keep_idx(m, t);
    slug_idle::leave_chassis_regs(m, t);
    clamp_vel_y(m, t);
    let row = m.regs().d[4] as u16;
    let landed = slug::physics_air(m, t, row);
    if !branch(m, !landed) {
        m.spend(44);
        set_handler(m, t, L::LAND[k]);
        manual_icons::stop_motion(m, t);
    }
    m.spend(JSR);
    anim::step(m, t);
    go_destroyed(m, t, L::DEATH_LAUNCH);
    slug::view_tail(m, t, L::MARGINS)
}

/// Landing after the flight (variant `k`). Original: `Slug_HitLandA_02d8c8` /
/// `Slug_HitLandB_02d980`.
pub fn land(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(70 + 74);
    pose(m, t, L::LAND_SCRIPTS[k]);
    set_handler(m, t, L::LAND_LOOP[k]);
    land_loop(m)
}

/// Original: `$02D908` / `$02D9C0`.
pub fn land_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(140 + SET_TIMER_59);
    keep_timers(m, t);
    slug::update_anim_keep_idx(m, t);
    slug_idle::leave_chassis_regs(m, t);
    clamp_vel_y(m, t);
    slug_hunker::physics(m, t);
    let done = anim::step(m, t);
    slug::go_if(m, t, done, L::REACT_LOOP);
    slug_drive::go_alone(m, t, L::IDLE_ENTER_B);
    go_destroyed(m, t, L::DEATH_EXPLODE);
    slug::view_tail(m, t, L::MARGINS)
}

fn clamp_vel_y(m: &mut impl Memory, t: u32) {
    let v = slug::clamp(m, t + L::VEL_Y, L::MAX_VEL_Y);
    m.write_u16(t + L::VEL_Y, v);
}

/// Goes to `h` if a hit destroys it.
fn go_destroyed(m: &mut impl Memory, t: u32, h: u32) {
    m.spend(JSR);
    let gone = slug_idle::try_destroy(m, t);
    slug::go_if(m, t, gone, h);
}

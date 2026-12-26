//! Crouched Slug (down pressed): advances crouched driven by the arrows, turns
//! to that posture, brakes, accelerates, decelerates and cruises; on a slope it
//! gets stuck (with its own thrust), stays still or rises; jumps from a crouch
//! and, when the driver gets off, rams. On releasing down goes back to normal
//! driving (`slug_drive`).
//!
//! Original: `Slug_Drive_02e6c2` … `Slug_SetSpeed_02f5d6`
//! (`asm/slug/vehicle_02dd20.s`) and `Slug_SlopeIdleEnter_02b6f4` /
//! `Slug_SlopeMount_02b7da` (`asm/slug/states_02ae3e.s`).

use super::{anim, debris, hits, player_ground, slug, slug_attack, slug_death, slug_drive, slug_idle, slug_jump, sound};
use crate::cycles::{branch, BRA, BRANCH_TAKEN as BT, JSR};
use crate::entity::Entity;
use crate::input::{self, Buttons, Edge};
use crate::layout::{slug_crouch as L, slug_drive as D, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn set_bits(m: &mut impl Memory, a: u32, bits: u8, on: bool) {
    let v = m.read_u8(a);
    m.write_u8(a, if on { v | bits } else { v & !bits });
}

fn side(right: bool) -> usize {
    usize::from(!right)
}

/// Is down still pressed? Original: `InputEvtThunk_05cef8` (C = yes).
fn down(m: &mut impl Memory, t: u32) -> bool {
    input::pressed(m, Entity::from_raw(t), Buttons(L::DOWN), Edge::Held)
}

/// Script by slope from `scripts` (if any); returns the index.
fn pose(m: &mut impl Memory, t: u32, scripts: u32) -> u16 {
    let idx = slug::slope_anim_idx(m, t);
    let script = m.read_u32(scripts.wrapping_add(u32::from(idx.wrapping_mul(4)) & 0xFFFF));
    slug::start_script(m, t, script);
    idx
}

/// Goes to `h` if down is released (`jsr $05CEF8`, `bcs`).
fn go_release(m: &mut impl Memory, t: u32, h: u32) {
    m.spend(JSR);
    let down = down(m, t);
    slug::go_if(m, t, !down, h);
}

/// Thrust on the slope: left only if not pushing right.
fn push_exclusive(m: &mut impl Memory, t: u32) {
    m.spend(JSR);
    let right = slug_drive::push_right(m, t);
    if !branch(m, !right) {
        m.spend(12 + BRA);
        m.write_u16(t + L::VEL_X, D::PUSH_RIGHT);
        return;
    }
    m.spend(JSR);
    let left = slug_drive::push_left(m, t);
    if !branch(m, !left) {
        m.spend(12);
        m.write_u16(t + L::VEL_X, D::PUSH_LEFT);
    }
}

/// Common part of the end: without a driver, getting off (to `eject`) and the
/// hits.
fn tail(m: &mut impl Memory, t: u32, eject: u32) -> Flow {
    slug_drive::go_alone(m, t, L::IDLE_ENTER_B);
    slug_drive::go_eject(m, t, eject);
    slug::damage_tail(m, t);
    Flow::Return
}

/// Start of the moving loops: animates, sets `+$8D` bit 4, and the physics;
/// with uneven wheels or on a slope goes to `stall`.
fn moving_frame(m: &mut impl Machine, t: u32, stall: u32) {
    m.spend(64 + slug::CLEAR_CARRY);
    slug::update_anim(m, t);
    set_bits(m, t + L::FLAGS_8D, L::BIT_8D_4, true);
    slug_idle::leave_chassis_regs(m, t);
    let level = slug_idle::physics(m, t);
    slug::go_if(m, t, !level, stall);
    m.spend(JSR);
    let hill = slug_drive::slope_changed_to_hill(m, t);
    slug::go_if(m, t, hill, stall);
}

// --- Moving while crouched (`$02E6C2`…`$02EBB0`) ------------------------

/// Starts crouched: script, attack, `+$8B` and `+$20` by slope. Original:
/// `Slug_Drive_02e6c2`.
pub fn drive(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(86 + 104);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_1, true);
    let idx = pose(m, t, L::DRIVE_SCRIPTS);
    let attack = m.read_u32(L::DRIVE_ATTACKS + u32::from(idx) * 4);
    m.write_u32(t + L::HITBOX_CB, attack);
    m.write_u8(t + L::BYTE_8B, L::BYTE_8B_DRIVE);
    m.write_u8(t + L::BYTE_20, L::DRIVE_BYTE_20.wrapping_add(idx as u8));
    drive_resume(m)
}

/// Original: `Slug_Drive_02e6c2__L02e710`.
pub fn drive_resume(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    m.write_u32(t + L::HANDLER_60, L::DRIVE_HANDLER_60);
    m.write_u16(t + L::ACC_X, 0);
    set_handler(m, t, L::DRIVE_LOOP);
    drive_loop(m)
}

/// One frame moving crouched (`alt_jump` = the jump of the second control
/// layout, without checking down).
fn drive_frame(m: &mut impl Machine, alt_jump: bool) -> Flow {
    let t = m.task_register();
    m.spend(60 + slug_drive::PUSH_GATE);
    slug::update_anim(m, t);
    slug_idle::leave_chassis_regs(m, t);
    set_bits(m, t + L::FLAGS_8D, L::BIT_8D_4, true);
    m.write_u16(t + L::VEL_X, 0);
    slug_drive::push_vel(m, t);
    m.spend(slug::CLEAR_CARRY + 32);
    let level = slug_idle::physics(m, t);
    slug::go_if(m, t, !level, L::STALL_ENTER);
    m.spend(44);
    m.write_u16(t + L::VEL_X, 0);
    slug::update_steering(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(28);
        set_handler(m, t, L::BRAKE);
        slug_drive::go_push(m, t, true, L::CRUISE[0]);
        slug_drive::go_push(m, t, false, L::CRUISE[1]);
    }
    if !alt_jump {
        go_release(m, t, L::TURN_ALT);
    }
    slug_drive::go_air(m, t, L::FALL);
    m.spend(JSR);
    let jump = if alt_jump { slug_jump::jump_pressed_dir(m, t) } else { slug_drive::jump_dir(m, t) };
    slug::go_if(m, t, jump.is_some(), L::JUMP);
    tail(m, t, L::KNOCK)
}

/// Crouched: thrusts, when the script ends brakes or cruises, on releasing down
/// rises. Original: `Slug_Drive_02e6c2+$60`.
pub fn drive_loop(m: &mut impl Machine) -> Flow {
    drive_frame(m, false)
}

/// Crouched entry with the fixed attack (`+$5B` bit 7). Original:
/// `Slug_DriveB_02e7fa`.
pub fn drive_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(146 + 98);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    set_bits(m, t + L::FLAGS_5B, L::BIT_5B_7, true);
    m.write_u32(t + L::HITBOX_CB, L::TURN_ATTACK);
    m.write_u8(t + L::BYTE_8B, L::BYTE_8B_DRIVE);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_1, true);
    let idx = pose(m, t, L::DRIVE_B_SCRIPTS);
    m.write_u8(t + L::BYTE_20, L::DRIVE_B_BYTE_20.wrapping_add(idx as u8));
    m.write_u32(t + L::HANDLER_60, L::DRIVE_HANDLER_60);
    m.write_u16(t + L::ACC_X, 0);
    set_handler(m, t, L::DRIVE_B_LOOP);
    drive_b_loop(m)
}

/// Original: `Slug_DriveB_02e7fa+$62`.
pub fn drive_b_loop(m: &mut impl Machine) -> Flow {
    drive_frame(m, true)
}

/// Pose of the turn: script by steps (`+$3B`) and slope, and `+$20`. Returns
/// `false` if all the steps are done.
fn turn_pose(m: &mut impl Memory, t: u32, scripts: u32, base: u8) -> bool {
    let steps = m.read_u8(t + L::STEPS);
    m.spend(72);
    if branch(m, steps >= L::TURN_STEPS) {
        return false;
    }
    m.spend(142 + 38 + 98 + 2 * BT);
    let idx = slug::slope_anim_idx(m, t);
    let table = m.read_u32(scripts.wrapping_add(u32::from(idx.wrapping_mul(4)) as u16 as i16 as u32));
    let script = m.read_u32(table.wrapping_add(u32::from(steps) * 4));
    slug::start_script(m, t, script);
    // With 8 steps or more, or an index of 5 or more, the original runs
    // `trap #15` (debug stop); it does not happen.
    let v = base.wrapping_add(steps.wrapping_mul(5)).wrapping_add(idx as u8);
    m.write_u8(t + L::BYTE_20, v);
    true
}

/// Crouches while turning; after the 8 steps, moving crouched. Original:
/// `Slug_TurnToDrive_02e924`.
pub fn turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    m.write_u8(t + L::BYTE_8B, 0);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_1, false);
    if !turn_pose(m, t, L::TURN_SCRIPTS, L::TURN_BYTE_20) {
        return drive(m);
    }
    m.spend(54);
    m.write_u32(t + L::HITBOX_CB, L::TURN_ATTACK);
    drive_resume(m)
}

/// Rises while turning; after the 8 steps, normal driving. Original:
/// `Slug_TurnToDriveAlt_02eb14`.
pub fn turn_alt(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_1, false);
    m.write_u8(t + L::BYTE_8B, 0);
    if !turn_pose(m, t, L::TURN_ALT_SCRIPTS, L::TURN_ALT_BYTE_20) {
        return slug_drive::enter(m);
    }
    m.spend(22);
    slug_drive::resume(m)
}

// --- Braking and stuck on a slope (`$02EBB0`…`$02EE78`) -----------------

/// Brakes to a stop. Original: `Slug_Brake_02ebb0`.
pub fn brake(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(94 + 90);
    player_ground::clear_motion(m, t);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::ACC_X, 0);
    pose(m, t, L::BRAKE_SCRIPTS);
    m.write_u8(t + L::BYTE_20, L::MOVE_BYTE_20);
    m.write_u32(t + L::HANDLER_60, L::DRIVE_HANDLER_60);
    set_handler(m, t, L::BRAKE_LOOP);
    brake_loop(m)
}

/// Stopped crouched: on a slope gets stuck, with the arrows accelerates, on
/// releasing down rises. Original: `Slug_Brake_02ebb0+$50`.
pub fn brake_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    moving_frame(m, t, L::STALL_ENTER);
    m.spend(JSR + slug_drive::PUSH_GATE);
    slug_drive::go_push(m, t, true, L::ACCEL_ENTER[0]);
    slug_drive::go_push(m, t, false, L::ACCEL_ENTER[1]);
    m.spend(JSR);
    anim::step(m, t);
    go_release(m, t, L::DRIVE_ALT);
    slug_drive::go_air(m, t, L::FALL);
    tail(m, t, L::KNOCK)
}

/// Stuck on a slope after going right / left (sounds). Original:
/// `Slug_Stall_02eca6` y `$02ECB4`.
pub fn stall(m: &mut impl Machine, right: bool) -> Flow {
    m.spend(30);
    sound::play(m, L::STALL_SOUNDS[side(right)]);
    stall_enter(m)
}

fn stall_pose(m: &mut impl Memory, t: u32, angle: u16) {
    m.write_u16(t + L::SLOPE, angle);
    slug::tilt_script(m, t, angle, L::STALL_TILT);
    m.write_u8(t + L::BYTE_20, L::STALL_BYTE_20);
}

/// Original: `Slug_Stall_02eca6__L02ecc2`.
pub fn stall_enter(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72 + 64);
    m.write_u16(t + L::ACC_X, 0);
    let angle = slug::terrain_slope(m, t).2;
    stall_pose(m, t, angle);
    set_handler(m, t, L::STALL_LOOP);
    stall_loop(m)
}

/// Stuck on a slope: thrusts (with setting `LAYOUT_BOOST`, more downhill),
/// follows the slope; on the flat brakes or cruises; on releasing down rises.
/// Original: `Slug_Stall_02eca6+$76`.
pub fn stall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76 + slug_drive::PUSH_GATE);
    set_bits(m, t + L::FLAGS_8D, L::BIT_8D_2, true);
    slug::update_anim(m, t);
    slug_idle::leave_chassis_regs(m, t);
    m.write_u16(t + L::VEL_X, 0);
    set_bits(m, t + L::FLAGS_8D, L::BIT_8D_4, true);
    push_exclusive(m, t);
    m.spend(20);
    if m.read_u8(D::CONTROL_LAYOUT) == D::LAYOUT_BOOST {
        m.spend(12 + 12);
    }
    let v = m.read_u16(t + L::VEL_X);
    let v = slug::boost(m, t, v);
    m.write_u16(t + L::VEL_X, v);
    m.spend(76 + slug::CLEAR_CARRY);
    slug::update_steering(m, t);
    slug_attack::physics_c(m, t);
    let angle = slug::terrain_slope(m, t).2;
    let old = m.read_u16(t + L::SLOPE);
    if !branch(m, angle == old) {
        m.spend(44 + 36);
        stall_pose(m, t, angle);
    }
    m.spend(32);
    anim::step(m, t);
    let hill = slug_jump::stored_slope_is_hill(m, t);
    if !branch(m, hill) {
        m.spend(BRA + 28);
        set_handler(m, t, L::BRAKE);
        slug_drive::go_push(m, t, true, L::CRUISE[0]);
        slug_drive::go_push(m, t, false, L::CRUISE[1]);
    }
    let attacks = m.read_u8(t + L::STEPS) == 0;
    m.spend(12);
    if !branch(m, !attacks) {
        m.spend(JSR);
        hits::run_attack_list(m, t);
    }
    m.spend(JSR);
    let down = slug_drive::down_held(m, t);
    slug::go_if(m, t, !down, L::SLOPE_MOUNT);
    slug_drive::go_air(m, t, L::FALL_START);
    tail(m, t, L::DESTROYED)
}

// --- Acceleration, deceleration and cruise (`$02EE78`…`$02F5D6`) --------

/// Accelerates raising dust. Original: `Slug_AccelRight_02ee78` /
/// `Slug_AccelLeft_02efaa`.
pub fn accel_dust(m: &mut impl Machine, right: bool) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    debris::dust_pair(m, t, side(right));
    accel_enter(m, right)
}

/// The missing speed up to the cruising one in 8 frames, script and sound.
/// Original: `Slug_AccelRight_02ee78__L02ee7e` /
/// `Slug_AccelLeft_02efaa__L02efb0`.
pub fn accel_enter(m: &mut impl Machine, right: bool) -> Flow {
    let t = m.task_register();
    m.spend(106 + 46 + 74);
    let k = side(right);
    let v = if right { D::PUSH_RIGHT } else { D::PUSH_LEFT };
    let acc = (v.wrapping_sub(m.read_u16(t + L::VEL_X)) as i16) >> 3;
    m.write_u16(t + L::ACC_X, acc as u16);
    m.write_u8(t + L::TIMER, L::TIMER_FRAMES);
    let idx = pose(m, t, L::ACCEL_SCRIPTS[k]);
    let code = m.read_u16(L::ACCEL_SOUNDS[k] + u32::from(idx.wrapping_mul(2)));
    if !branch(m, code == L::NO_SOUND) {
        m.spend(JSR);
        sound::play(m, code);
    }
    m.write_u8(t + L::BYTE_20, L::MOVE_BYTE_20);
    set_handler(m, t, L::ACCEL_COUNT[k]);
    accel_count(m, right)
}

/// Countdown of `+$91`; at 0 sets speed `v` and goes to `run`.
fn count(m: &mut impl Memory, t: u32, v: u16, run: u32) {
    let n = m.read_u8(t + L::TIMER).wrapping_sub(1);
    m.write_u8(t + L::TIMER, n);
    m.spend(12);
    if !branch(m, n != 0) {
        m.spend(52);
        m.write_u16(t + L::VEL_X, v);
        m.write_u16(t + L::ACC_X, 0);
        set_handler(m, t, run);
    }
}

/// Original: `Slug_AccelRight_02ee78+$6C` / `Slug_AccelLeft_02efaa+$6C`.
pub fn accel_count(m: &mut impl Machine, right: bool) -> Flow {
    let t = m.task_register();
    let v = if right { D::PUSH_RIGHT } else { D::PUSH_LEFT };
    count(m, t, v, L::ACCEL_RUN[side(right)]);
    accel_run(m, right)
}

/// The slope and down checks of the moving loops.
fn slope_and_down(m: &mut impl Machine, t: u32, stall: u32) {
    moving_frame(m, t, stall);
    go_release(m, t, L::DRIVE_ALT);
}

/// Accelerating: when the script ends, cruise; on release, decelerates.
/// Original: `Slug_AccelRight_02ee78+$84` / `Slug_AccelLeft_02efaa+$84`.
pub fn accel_run(m: &mut impl Machine, right: bool) -> Flow {
    let t = m.task_register();
    let k = side(right);
    slope_and_down(m, t, L::STALL[k]);
    m.spend(JSR);
    let done = anim::step(m, t);
    slug::go_if(m, t, done, L::CRUISE[k]);
    m.spend(JSR);
    hits::run_attack_list(m, t);
    slug_drive::keep_pushing(m, t, right, L::DECEL[k], L::CRUISE[1 - k]);
    slug_drive::go_air(m, t, L::FALL);
    tail(m, t, L::KNOCK)
}

/// Decelerates to a stop in 8 frames. Original: `Slug_DecelA_02f202` /
/// `Slug_DecelB_02f312`.
pub fn decel(m: &mut impl Machine, right: bool) -> Flow {
    let t = m.task_register();
    m.spend(106 + 74);
    let k = side(right);
    let acc = (0u16.wrapping_sub(m.read_u16(t + L::VEL_X)) as i16) >> 3;
    m.write_u16(t + L::ACC_X, acc as u16);
    m.write_u8(t + L::TIMER, L::TIMER_FRAMES);
    pose(m, t, L::DECEL_SCRIPTS[k]);
    m.write_u8(t + L::BYTE_20, L::MOVE_BYTE_20);
    set_handler(m, t, L::DECEL_COUNT[k]);
    decel_count(m, right)
}

/// Original: `Slug_DecelA_02f202+$4C` / `Slug_DecelB_02f312+$4C`.
pub fn decel_count(m: &mut impl Machine, right: bool) -> Flow {
    let t = m.task_register();
    count(m, t, 0, L::DECEL_RUN[side(right)]);
    decel_run(m, right)
}

/// Decelerating: when the script ends brakes; with the arrows, cruise.
/// Original: `Slug_DecelA_02f202+$62` / `Slug_DecelB_02f312+$62`.
pub fn decel_run(m: &mut impl Machine, right: bool) -> Flow {
    let t = m.task_register();
    slope_and_down(m, t, L::STALL[side(right)]);
    m.spend(JSR);
    let done = anim::step(m, t);
    slug::go_if(m, t, done, L::BRAKE);
    m.spend(JSR);
    hits::run_attack_list(m, t);
    slug_drive::go_push(m, t, true, L::CRUISE[0]);
    slug_drive::go_push(m, t, false, L::CRUISE[1]);
    slug_drive::go_air(m, t, L::FALL);
    tail(m, t, L::KNOCK)
}

/// Crouched cruise. Original: `Slug_CruiseRight_02f422` / `Slug_CruiseLeft_02f4fc`.
pub fn cruise(m: &mut impl Machine, right: bool) -> Flow {
    let t = m.task_register();
    m.spend(78 + 74);
    let k = side(right);
    m.write_u16(t + L::VEL_X, if right { D::PUSH_RIGHT } else { D::PUSH_LEFT });
    m.write_u16(t + L::ACC_X, 0);
    pose(m, t, L::CRUISE_SCRIPTS[k]);
    m.write_u8(t + L::BYTE_20, L::MOVE_BYTE_20);
    set_handler(m, t, L::CRUISE_LOOP[k]);
    cruise_loop(m, right)
}

/// On releasing the arrow, decelerates. Original: `Slug_CruiseRight_02f422+$44`
/// / `Slug_CruiseLeft_02f4fc+$44`.
pub fn cruise_loop(m: &mut impl Machine, right: bool) -> Flow {
    let t = m.task_register();
    let k = side(right);
    slope_and_down(m, t, L::STALL[k]);
    m.spend(JSR);
    let keep = if right { slug_drive::push_right(m, t) } else { slug_drive::push_left(m, t) };
    slug::go_if(m, t, !keep, L::DECEL[k]);
    m.spend(2 * JSR);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    slug_drive::go_air(m, t, L::FALL);
    tail(m, t, L::KNOCK)
}

// --- Ramming and jump (`$02F0DC`, `$02F5D6`) ----------------------------

/// Rams without the music or the fuse. Original: `Slug_Knocked_02f0dc`.
pub fn knocked(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12 + BRA);
    m.write_u16(t + L::VEL_X, L::KNOCK_VEL_X);
    knock_pose(m)
}

/// When the driver gets off: music, destroyed, speed and fuse. Original:
/// `Slug_Knocked_02f0dc__L02f0e6`.
pub fn knock(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    sound::play(m, L::KNOCK_MUSIC);
    slug_death::kill_init(m, t);
    m.write_u16(t + L::VEL_X, L::KNOCK_VEL_X);
    m.write_u8(t + L::FUSE, L::FUSE_FRAMES);
    knock_pose(m)
}

fn knock_pose(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(54 + 46 + 74);
    let idx = pose(m, t, L::KNOCK_SCRIPTS);
    let code = m.read_u16(L::KNOCK_SOUNDS + u32::from(idx.wrapping_mul(2)));
    if !branch(m, code == L::NO_SOUND) {
        m.spend(JSR);
        sound::play(m, code);
    }
    m.write_u8(t + L::BYTE_20, L::MOVE_BYTE_20);
    set_handler(m, t, L::KNOCK_START);
    knock_start(m)
}

/// When the fuse goes below `FUSE_RESET`, goes back to the exit speed.
/// Original: `Slug_Knocked_02f0dc+$78`.
pub fn knock_start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let early = m.read_u8(t + L::FUSE) > L::FUSE_RESET;
    m.spend(16);
    if !branch(m, early) {
        m.spend(52);
        m.write_u16(t + L::VEL_X, L::KNOCK_VEL_X);
        m.write_u16(t + L::ACC_X, 0);
        set_handler(m, t, L::KNOCK_LOOP);
    }
    knock_loop(m)
}

/// Rams like the slide of `slug_attack`. Original: `Slug_Knocked_02f0dc+$92`.
pub fn knock_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    slug_attack::slide_frame(m, t, true)
}

/// Jump from a crouch with the X speed of entry `i`: script and on to the
/// take-off loop. Original: `Slug_SetSpeed_02f5d6` (and `+$3E + 8·i`).
pub fn jump(m: &mut impl Machine, i: Option<usize>) -> Flow {
    let t = m.task_register();
    if let Some(i) = i {
        m.spend(12 + BRA);
        m.write_u16(t + L::VEL_X, L::JUMP_VEL_X[i]);
    }
    m.spend(54 + 84);
    pose(m, t, L::JUMP_SCRIPTS);
    m.write_u8(t + L::BYTE_20, L::MOVE_BYTE_20);
    set_handler(m, t, L::JUMP_CROUCH_LOOP);
    slug_jump::crouch_loop(m)
}

// --- On a slope (`$02B6F4`, `$02B7DA`) -----------------------------------

fn slope_rest(m: &mut impl Machine, scripts: u32, base: u8, run: u32) {
    let t = m.task_register();
    m.spend(100 + 102);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::ACC_X, 0);
    slug::terrain_slope(m, t);
    // Uses the stored slope, not the one it has just measured.
    let angle = m.read_u16(t + L::SLOPE);
    let k = slug::tilt_script(m, t, angle, scripts);
    m.write_u8(t + L::BYTE_20, base.wrapping_add((k >> 2) as u8));
    m.write_u8(t + L::BYTE_8B, L::BYTE_8B_SLOPE);
    set_handler(m, t, run);
}

fn slope_rest_frame(m: &mut impl Machine, t: u32) -> bool {
    m.spend(80);
    set_bits(m, t + L::FLAGS_8D, L::BIT_8D_2, true);
    slug::update_anim(m, t);
    slug_idle::leave_chassis_regs(m, t);
    slug::update_steering(m, t);
    slug_attack::physics_b(m, t);
    anim::step(m, t)
}

fn slope_jump(m: &mut impl Memory, t: u32) {
    slug_drive::go_jump(m, t);
}

/// Crouches, still, on a slope. Original: `Slug_SlopeIdleEnter_02b6f4`.
pub fn slope_idle(m: &mut impl Machine) -> Flow {
    slope_rest(m, L::SLOPE_IDLE_TILT, L::SLOPE_IDLE_BYTE_20, L::SLOPE_IDLE_LOOP);
    slope_idle_loop(m)
}

/// When the script ends, stuck. Original: `Slug_SlopeIdleEnter_02b6f4+$70`.
pub fn slope_idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let done = slope_rest_frame(m, t);
    slug::go_if(m, t, done, L::STALL_ENTER);
    slug_drive::go_air(m, t, L::FALL_START);
    slope_jump(m, t);
    tail(m, t, L::DESTROYED)
}

/// Rises on a slope. Original: `Slug_SlopeMount_02b7da`.
pub fn slope_mount(m: &mut impl Machine) -> Flow {
    slope_rest(m, L::SLOPE_MOUNT_TILT, L::SLOPE_MOUNT_BYTE_20, L::SLOPE_MOUNT_LOOP);
    slope_mount_loop(m)
}

/// When the script ends, stopped on a slope. Original:
/// `Slug_SlopeMount_02b7da+$70`.
pub fn slope_mount_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let done = slope_rest_frame(m, t);
    slug::go_if(m, t, done, L::IDLE_SLOPE);
    slug_drive::go_air(m, t, L::FALL_START);
    slope_jump(m, t);
    slug_drive::go_fire(m, t, L::FIRE_SLOPE);
    tail(m, t, L::DESTROYED)
}

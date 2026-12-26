//! Driven Slug: the main loop while the player is riding. Thrusts with the
//! arrows, jumps, fires the cannon, crouches (down) or is left without a driver
//! if the player has got off.
//!
//! Original: `Slug_DriveAlt_02e9c8` (with the entry `$02EA1C` and the loop
//! `$02EA26`, `asm/slug/vehicle_02dd20.s`), `Slug_CallGroundProbeA_02a328`,
//! `Slug_CallGroundProbeB_02a34e`, `Slug_CheckFreeThenC_02a59a`,
//! `Slug_InputDirByLayoutA_02aaf0`, `Slug_CanFire_02aac0`, `$02AB86`,
//! `Slug_ConsumeField89_02ac80`, `ClearXN_02abc0`, `$02ABC6`,
//! `Slug_UpdateAngleIsSlope_02a4f0` and the Slug stopped on the flat
//! (`Slug_IdleFlat_02b38c`, loop `$02B3E0`, `asm/slug/states_02ae3e.s`),
//! stopped on a slope (`Slug_IdleSlope_02b4d2`, loop `$02B544`), the cruise
//! (`Slug_CruiseRightB_02bf64`, `Slug_CruiseLeftB_02c07a`) and the acceleration
//! (`Slug_AccelRightB_02b8d8`, `Slug_AccelLeftB_02ba3e`) and the braking
//! (`Slug_BrakeRight_02bd00`, `Slug_BrakeLeft_02be32`)
//! (`asm/slug/helpers_0295a6.s`).

use super::{anim, collision, debris, hits, player_ground, slug, slug_attack, slug_hunker, slug_idle, slug_jump, sound, tasks};
use crate::cycles::{branch, BRA, BRANCH_NOT_TAKEN as BN, JMP_ABS, JSR, RTS};
use crate::entity::Entity;
use crate::input::{self, Buttons, Edge};
use crate::layout::{slug_drive as L, slug_idle as I, task as T};
use crate::mem::{Machine, Memory};
use crate::player::controls;
use crate::Flow;

fn set_bits(m: &mut impl Memory, a: u32, bits: u8, on: bool) {
    let v = m.read_u8(a);
    m.write_u8(a, if on { v | bits } else { v & !bits });
}

fn held(m: &mut impl Memory, t: u32, b: Buttons) -> bool {
    input::pressed(m, Entity::from_raw(t), b, Edge::Held)
}

/// Entry: script by slope, attack, `+$8B`, `+$20` and the loop. Original:
/// `Slug_DriveAlt_02e9c8`.
pub fn enter(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    set_bits(m, t + I::FLAGS_6B, I::BIT_6B_0, true);
    set_bits(m, t + I::FLAGS_8C, I::BIT_8C_5 | I::BIT_8C_1, false);
    m.spend(102 + 104);
    let idx = slug::slope_anim_idx(m, t);
    let script = m.read_u32(L::SCRIPTS + u32::from(idx) * 4);
    slug::start_script(m, t, script);
    let attack = m.read_u32(L::ATTACKS + u32::from(idx) * 4);
    m.write_u32(t + L::HITBOX_CB, attack);
    m.write_u8(t + L::BYTE_8B, L::BYTE_8B_DRIVE);
    m.write_u8(t + L::BYTE_20, L::BYTE_20_BASE.wrapping_add(idx as u8));
    resume(m)
}

/// Without acceleration, and on to the loop. Original:
/// `Slug_DriveAlt_02e9c8__L02ea1c`.
pub fn resume(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + I::ACC_X, 0);
    m.write_u32(t + T::HANDLER, L::LOOP);
    drive(m)
}

/// Driven loop. Original: `Slug_DriveAlt_02e9c8__L02ea26`.
pub fn drive(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44 + PUSH_GATE);
    slug::update_anim(m, t);
    slug_idle::leave_chassis_regs(m, t);
    m.write_u16(t + I::VEL_X, 0);
    push_vel(m, t);
    m.spend(slug::CLEAR_CARRY + 32);
    let level = slug_hunker::physics(m, t);
    slug::go_if(m, t, !level, L::IDLE_SLOPE);
    m.spend(44);
    m.write_u16(t + I::VEL_X, 0);
    slug::update_steering(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(92 - JSR);
        m.write_u32(t + L::HITBOX_CB, L::DONE_HITBOX);
        m.write_u32(t + L::HANDLER_60, L::DONE_HANDLER_60);
        m.write_u32(t + T::HANDLER, L::IDLE_FLAT);
        go_push(m, t, true, L::CRUISE_RIGHT);
        go_push(m, t, false, L::CRUISE_LEFT);
    }
    go_down(m, t, L::TURN);
    go_air(m, t, L::FALL);
    m.spend(JSR);
    let jump = jump_dir(m, t).is_some();
    slug::go_if(m, t, jump, L::JUMP);
    go_fire(m, t, L::FIRE);
    go_alone(m, t, L::IDLE_ENTER_B);
    go_eject(m, t, L::EJECT);
    slug::damage_tail(m, t);
    Flow::Return
}

/// `jsr $02ABC0` (which only clears C) and the `bcs` that is never taken.
pub(super) const PUSH_GATE: u32 = slug::CLEAR_CARRY + BN;

/// X speed of the thrust by the held directions.
pub(super) fn push_vel(m: &mut impl Memory, t: u32) {
    for (right, v) in [(true, L::PUSH_RIGHT), (false, L::PUSH_LEFT)] {
        m.spend(JSR);
        let on = if right { push_right(m, t) } else { push_left(m, t) };
        if !branch(m, !on) {
            m.spend(12);
            m.write_u16(t + I::VEL_X, v);
        }
    }
}

/// Goes to `h` if pushing to that side (`jsr`, `bcc`, `lea`, `move.l`).
pub(super) fn go_push(m: &mut impl Memory, t: u32, right: bool, h: u32) {
    m.spend(JSR);
    let on = if right { push_right(m, t) } else { push_left(m, t) };
    slug::go_if(m, t, on, h);
}

/// Goes to `h` if down is held.
pub(super) fn go_down(m: &mut impl Memory, t: u32, h: u32) {
    m.spend(JSR);
    let down = down_held(m, t);
    slug::go_if(m, t, down, h);
}

/// Goes to `h` if it loses the ground.
pub(super) fn go_air(m: &mut impl Machine, t: u32, h: u32) {
    m.spend(JSR);
    let air = slug::ground_contact(m, t).in_air;
    slug::go_if(m, t, air, h);
}

/// Goes to `h` if it fires the cannon.
pub(super) fn go_fire(m: &mut impl Memory, t: u32, h: u32) {
    m.spend(JSR);
    let fire = can_fire(m, t);
    slug::go_if(m, t, fire, h);
}

/// Goes to `h` if left without a driver.
pub(super) fn go_alone(m: &mut impl Memory, t: u32, h: u32) {
    m.spend(JSR);
    let alone = left_alone(m, t);
    slug::go_if(m, t, alone, h);
}

/// Goes to `h` if the driver presses A and B.
pub(super) fn go_eject(m: &mut impl Memory, t: u32, h: u32) {
    m.spend(JSR);
    let eject = slug_hunker::eject_pressed(m, t);
    slug::go_if(m, t, eject, h);
}

/// Crouches by slope (table `table`) if down is held.
pub(super) fn go_crouch(m: &mut impl Memory, t: u32, table: u32) {
    m.spend(JSR);
    let down = down_held(m, t);
    crouch_if(m, t, down, table);
}

/// With `down` (already checked), crouches by slope.
pub(super) fn crouch_if(m: &mut impl Memory, t: u32, down: bool, table: u32) {
    if !branch(m, !down) {
        m.spend(60);
        let idx = slug::slope_anim_idx(m, t) & 0xFF;
        tasks::goto_by_table(m, t, table, idx, None);
    }
}

/// Jumps by the held direction.
pub(super) fn go_jump(m: &mut impl Memory, t: u32) {
    m.spend(JSR);
    let dir = jump_dir(m, t).unwrap_or(0);
    slug::go_table(m, t, L::JUMP_BY_DIR, u16::from(dir));
}

/// Jumps by the direction, only on the press.
pub(super) fn go_jump_pressed(m: &mut impl Memory, t: u32) {
    m.spend(JSR);
    let dir = slug_jump::jump_pressed_dir(m, t).unwrap_or(0);
    slug::go_table(m, t, L::JUMP_BY_DIR, u16::from(dir));
}

/// Pushing right? (the original's table by `+$94` has the same test in every
/// entry). Original: `Slug_CallGroundProbeA_02a328`.
pub fn push_right(m: &mut impl Memory, t: u32) -> bool {
    // Table by `+$94`, `jsr (a0)` and `rts`.
    m.spend(88);
    held(m, t, Buttons::RIGHT)
}

/// Pushing left? Original: `Slug_CallGroundProbeB_02a34e`.
pub fn push_left(m: &mut impl Memory, t: u32) -> bool {
    // Table by `+$94`, `jsr (a0)` and `rts`.
    m.spend(88);
    held(m, t, Buttons::LEFT)
}

/// Original: `Slug_CheckFreeThenC_02a59a`.
pub fn down_held(m: &mut impl Memory, t: u32) -> bool {
    m.spend(JSR);
    let down = down_jmp(m, t);
    branch(m, !down);
    m.spend(20 + RTS);
    down
}

/// Original: `$02ABC6` (`jmp $05CEF8`).
pub fn down_jmp(m: &mut impl Memory, t: u32) -> bool {
    m.spend(JMP_ABS);
    down_direct(m, t)
}

/// Down held?, directly. Original: `$05CEF8`.
pub(super) fn down_direct(m: &mut impl Memory, t: u32) -> bool {
    held(m, t, Buttons::DOWN)
}

/// Jump by the control layout: the horizontal direction +1 (1 vertical, 2 left,
/// 3 right). Original: `Slug_InputDirByLayoutA_02aaf0` (C = jumps, value in
/// `d0`).
pub fn jump_dir(m: &mut impl Memory, t: u32) -> Option<u8> {
    controls::jump_held(m, Entity::from_raw(t)).map(|d| d + 1)
}

/// Can it fire the cannon (ammo, fewer than two shots and no wait) and has its
/// button been pressed? Original: `Slug_CanFire_02aac0`.
pub fn can_fire(m: &mut impl Memory, t: u32) -> bool {
    const NO: u32 = 20 + RTS;
    let empty = m.read_u8(t + L::AMMO) == 0;
    m.spend(16);
    if branch(m, empty) {
        m.spend(NO);
        return false;
    }
    let busy = m.read_u8(t + L::SHOTS) >= L::MAX_SHOTS;
    m.spend(4 + 12);
    if branch(m, busy) {
        m.spend(NO);
        return false;
    }
    let ready = m.read_u8(t + L::COOLDOWN) == 0;
    m.spend(12);
    if !branch(m, ready) {
        m.spend(NO);
        return false;
    }
    m.spend(JSR + RTS);
    fire_pressed(m, t)
}

/// Cannon button by layout: A (4), C (0) or any of A–D. Original: `$02AB86`.
pub fn fire_pressed(m: &mut impl Memory, t: u32) -> bool {
    let layout = m.read_u8(L::CONTROL_LAYOUT);
    m.spend(20);
    let b = if !branch(m, layout != 4) {
        m.spend(JSR + BRA);
        Buttons::A
    } else {
        m.spend(20);
        if !branch(m, layout != 0) {
            m.spend(JSR + BRA);
            Buttons::C
        } else {
            m.spend(JSR);
            Buttons(0xF0)
        }
    };
    let fire = input::pressed(m, Entity::from_raw(t), b, Edge::Pressed);
    m.spend(RTS);
    fire
}

/// Without a riding signal this frame, it is left without a driver (and returns
/// yes); with one, uses it up. Original: `Slug_ConsumeField89_02ac80`.
pub fn left_alone(m: &mut impl Memory, t: u32) -> bool {
    let aboard = m.read_u8(t + L::BOARDED) != 0;
    m.spend(16);
    if !branch(m, aboard) {
        m.spend(12 + 20 + BRA + RTS);
        m.write_u8(t + L::CONTROLLER, L::NO_CONTROLLER);
        return true;
    }
    m.spend(12 + 20 + RTS);
    m.write_u8(t + L::BOARDED, 0);
    false
}

/// Script call: if pending (`+$8B`), requests sound `code` once. Original:
/// `Slug_StopMusic108F_02a2f8` / `Slug_StopMusic1092_02a310`.
pub fn engine_sound(m: &mut impl Memory, t: u32, code: u16) {
    let pending = m.read_u8(t + L::BYTE_8B) != 0;
    m.spend(12);
    if !branch(m, !pending) {
        m.spend(32);
        sound::play(m, code);
        m.write_u8(t + L::BYTE_8B, 0);
    }
    m.spend(RTS);
}

/// Has the slope changed and is the new one a hill? Stores the new one in
/// `+$80`. Original: `Slug_UpdateAngleIsSlope_02a4f0` (C = yes).
pub fn slope_changed_to_hill(m: &mut impl Memory, t: u32) -> bool {
    slope_changed(m, t).0
}

/// [`slope_changed_to_hill`] with what the original leaves in the registers:
/// the slope (`d0`, `d1`, `d2`) and whether it has changed.
pub fn slope_changed(m: &mut impl Memory, t: u32) -> (bool, (u16, u32, u16), bool) {
    m.spend(JSR + 12);
    let regs = slug::terrain_slope(m, t);
    let dy = regs.2;
    let old = m.read_u16(t + L::SLOPE);
    if !branch(m, dy != old) {
        m.spend(20 + RTS);
        return (false, regs, false);
    }
    m.spend(12 + 66);
    m.write_u16(t + L::SLOPE, dy);
    (m.read_u8(L::FLAT_BY_SLOPE.wrapping_add(dy as i16 as u32)) == 0, regs, true)
}

/// Entry stopped on the flat: still, script and attack by slope, `+$20`, `+$60`
/// and the loop. Original: `Slug_IdleFlat_02b38c`.
pub fn flat_enter(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(82 + 136);
    player_ground::clear_motion(m, t);
    m.write_u16(t + I::VEL_X, 0);
    let idx = slug::slope_anim_idx(m, t);
    let script = m.read_u32(L::FLAT_SCRIPTS + u32::from(idx) * 4);
    slug::start_script(m, t, script);
    let attack = m.read_u32(L::FLAT_ATTACKS + u32::from(idx) * 4);
    m.write_u32(t + L::HITBOX_CB, attack);
    m.write_u8(t + L::BYTE_20, L::FLAT_BYTE_20.wrapping_add(idx as u8));
    m.write_u32(t + L::HANDLER_60, L::FLAT_HANDLER_60);
    m.write_u32(t + T::HANDLER, L::FLAT_LOOP);
    flat(m)
}

/// Loop stopped on the flat: goes to slope, accelerating, crouching, falling,
/// jumping, firing, no driver, getting off or the hits; off screen it is
/// removed. Original: `Slug_IdleFlat_02b38c__L02b3e0`.
pub fn flat(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    m.write_u32(t + L::DAMAGE_BOX, L::FLAT_DAMAGE_BOX);
    slug::clear_flags13(m, t);
    slug::update_anim(m, t);
    slug_idle::leave_chassis_regs(m, t);
    slug_hunker::physics(m, t);
    let hill = slope_changed_to_hill(m, t);
    slug::go_if(m, t, hill, L::IDLE_SLOPE);
    m.spend(JSR + PUSH_GATE);
    go_push(m, t, true, L::ACCEL_RIGHT);
    go_push(m, t, false, L::ACCEL_LEFT);
    go_crouch(m, t, L::CROUCH_BY_SLOPE);
    m.spend(JSR);
    anim::step(m, t);
    go_air(m, t, L::FALL);
    go_jump(m, t);
    go_fire(m, t, L::FIRE);
    go_alone(m, t, L::IDLE_ENTER_B);
    go_eject(m, t, L::EJECT);
    slug::damage_table(m, t, L::HIT_HANDLERS);
    slug::view_tail(m, t, L::MARGINS)
}

/// Script call: sound by the terrain under the Slug. The original checks bits
/// `$C0` of the ground type left by the probe, which never has them (it is the
/// type already masked with `$3F`, or `$11` on a platform), so the first one
/// always sounds. Returns the code. Original: `Slug_MusicByTerrainA_02a5d4` /
/// `Slug_MusicByTerrainB_02a606`.
pub fn land_sound(m: &mut impl Memory, t: u32, sounds: [u16; 2], frac: (u16, u16)) -> u16 {
    m.spend(JSR + 8 + 8);
    let f = collision::probe_floor(m, t, frac);
    let kind = if f.platform.is_some() { 0x11 } else { f.tile.kind };
    let mut second = branch(m, kind & 0xC0 == 0x40);
    if !second {
        m.spend(8);
        second = branch(m, kind & 0xC0 == 0x80);
    }
    m.spend(4 + JSR + RTS);
    let code = if second { sounds[1] } else { sounds[0] };
    sound::play(m, code);
    code
}

/// Tilts the sprite by slope `angle` (storing it in `+$80`): script by the tilt
/// index and `+$20` = index / 4.
pub fn slope_pose(m: &mut impl Memory, t: u32, angle: u16) {
    m.write_u16(t + L::SLOPE, angle);
    let k = slug::tilt_script(m, t, angle, L::TILT_SCRIPTS);
    m.write_u8(t + L::BYTE_20, (k >> 2) as u8);
}

/// If the slope has changed, tilts the sprite (`cmp` counted by the caller).
pub(super) fn follow_tilt(m: &mut impl Memory, t: u32) {
    let angle = slug::terrain_slope(m, t).2;
    let old = m.read_u16(t + L::SLOPE);
    if !branch(m, angle == old) {
        m.spend(44 + 62);
        slope_pose(m, t, angle);
    }
}

/// Entry stopped on a slope: no requested speed or acceleration, the tilted
/// sprite and `+$60`. Original: `Slug_IdleSlope_02b4d2` (and both entries of
/// `Slug_IdleSlopeJmp_02b4ca`).
pub fn slope_enter(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(100 + 106);
    m.write_u16(t + L::SPEED, 0);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    m.write_u16(t + L::ACC_X, 0);
    let angle = slug::terrain_slope(m, t).2;
    slope_pose(m, t, angle);
    m.write_u32(t + L::HANDLER_60, L::FLAT_HANDLER_60);
    m.write_u32(t + T::HANDLER, L::SLOPE_LOOP);
    slope(m)
}

/// Loop stopped on a slope: thrusts when pressed (with setting `LAYOUT_BOOST`,
/// more downhill), follows the slope and goes to flat, rolling, crouching,
/// falling, jumping, firing, no driver, destroyed or the hits. Original:
/// `Slug_IdleSlope_02b4d2+$72`.
pub fn slope(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108 + PUSH_GATE);
    m.write_u32(t + L::DAMAGE_BOX, L::FLAT_DAMAGE_BOX);
    slug::clear_flags13(m, t);
    set_bits(m, t + L::FLAGS_8D, L::BIT_8D_2, true);
    slug::update_anim(m, t);
    slug_idle::leave_chassis_regs(m, t);
    let v = slope_push(m, t);
    m.spend(20);
    let v = slug::boost(m, t, v);
    m.spend(72);
    m.write_u16(t + I::VEL_X, v);
    slug::update_steering(m, t);
    slug_attack::physics_b(m, t);
    follow_tilt(m, t);
    m.spend(32);
    anim::step(m, t);
    let hill = slug_jump::stored_slope_is_hill(m, t);
    if !branch(m, hill) {
        m.spend(BRA + 28);
        m.write_u32(t + T::HANDLER, L::IDLE_FLAT);
        go_push(m, t, true, L::CRUISE_RIGHT);
        go_push(m, t, false, L::CRUISE_LEFT);
    }
    let attacks = m.read_u8(t + L::NO_ATTACKS) == 0;
    m.spend(12);
    if !branch(m, !attacks) {
        m.spend(JSR);
        hits::run_attack_list(m, t);
    }
    go_down(m, t, L::SLOPE_CROUCH);
    go_air(m, t, L::FALL_START);
    go_jump_pressed(m, t);
    go_fire(m, t, L::FIRE_SLOPE);
    go_alone(m, t, L::IDLE_ENTER_B);
    go_eject(m, t, L::DESTROYED);
    slug::damage_table(m, t, L::HIT_HANDLERS);
    slug::view_tail(m, t, L::MARGINS)
}

/// Requested speed on a slope: `+$36`, or that of the thrust if it is 0.
fn slope_push(m: &mut impl Memory, t: u32) -> u16 {
    let v = m.read_u16(t + L::SPEED);
    let locked = m.read_u8(t + L::PUSH_LOCK) != 0;
    m.spend(12);
    if branch(m, locked) {
        return v;
    }
    m.spend(JSR);
    let right = push_right(m, t);
    if branch(m, !right) {
        m.spend(JSR);
        let left = push_left(m, t);
        if branch(m, !left) {
            return v;
        }
    }
    m.spend(12);
    let push = if branch(m, v != 0) {
        v
    } else {
        m.spend(4);
        if right { L::PUSH_RIGHT } else { L::PUSH_LEFT }
    };
    if right {
        m.spend(BRA);
    }
    push
}

/// Cruise to the right (`right`) or the left: fixed speed, script and attack by
/// slope, and `+$20`. Original: `Slug_CruiseRightB_02bf64`,
/// `Slug_CruiseLeftB_02c07a`.
pub fn cruise_enter(m: &mut impl Machine, right: bool) -> Flow {
    let t = m.task_register();
    let (vel, scripts, byte_20, run) = if right {
        (L::PUSH_RIGHT, L::CRUISE_RIGHT_SCRIPTS, L::CRUISE_RIGHT_BYTE_20, L::CRUISE_RIGHT_LOOP)
    } else {
        (L::PUSH_LEFT, L::CRUISE_LEFT_SCRIPTS, L::CRUISE_LEFT_BYTE_20, L::CRUISE_LEFT_LOOP)
    };
    m.spend(78 + 120);
    m.write_u16(t + I::VEL_X, vel);
    m.write_u16(t + L::ACC_X, 0);
    let idx = slug::slope_anim_idx(m, t);
    let script = m.read_u32(scripts + u32::from(idx) * 4);
    slug::start_script(m, t, script);
    let attack = m.read_u32(L::FLAT_ATTACKS + u32::from(idx) * 4);
    m.write_u32(t + L::HITBOX_CB, attack);
    m.write_u8(t + L::BYTE_20, byte_20.wrapping_add(idx as u8));
    m.write_u32(t + T::HANDLER, run);
    cruise(m, right)
}

/// Cruise loop: to slope, braking on release, the opposite cruise, crouching,
/// falling, jumping, firing, no driver, getting off or the hits. Original:
/// `Slug_CruiseRightB_02bf64+$4C`, `Slug_CruiseLeftB_02c07a+$4C`.
pub fn cruise(m: &mut impl Machine, right: bool) -> Flow {
    let t = m.task_register();
    let (slope, brake, turn) = if right {
        (L::SLOPE_FROM_RIGHT, L::BRAKE_RIGHT, L::CRUISE_LEFT)
    } else {
        (L::SLOPE_FROM_LEFT, L::BRAKE_LEFT, L::CRUISE_RIGHT)
    };
    rolling(m, t, slope);
    keep_pushing(m, t, right, brake, turn);
    m.spend(2 * JSR);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    drive_tail(m, t)
}

/// Acceleration to the right (`right`) or the left, raising dust. Original:
/// `Slug_AccelRightB_02b8d8`, `Slug_AccelLeftB_02ba3e`.
pub fn accel_dust(m: &mut impl Machine, right: bool) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    debris::dust_pair(m, t, if right { 0 } else { 1 });
    accel_enter(m, right)
}

/// Acceleration (without dust): the missing speed up to the cruising one in
/// `ACCEL_FRAMES` frames, script and sound by slope, and `+$20`. Original:
/// `Slug_AccelRightB_02b8d8__L02b8de`, `Slug_AccelLeftB_02ba3e__L02ba44`.
pub fn accel_enter(m: &mut impl Machine, right: bool) -> Flow {
    let t = m.task_register();
    let (vel, scripts, sounds, byte_20, run) = if right {
        (L::PUSH_RIGHT, L::ACCEL_RIGHT_SCRIPTS, L::ACCEL_RIGHT_SOUNDS, L::ACCEL_RIGHT_BYTE_20, L::ACCEL_RIGHT_LOOP)
    } else {
        (L::PUSH_LEFT, L::ACCEL_LEFT_SCRIPTS, L::ACCEL_LEFT_SOUNDS, L::ACCEL_LEFT_BYTE_20, L::ACCEL_LEFT_LOOP)
    };
    m.spend(106 + 66 + 90);
    let acc = (vel.wrapping_sub(m.read_u16(t + I::VEL_X)) as i16) >> 3;
    m.write_u16(t + L::ACC_X, acc as u16);
    m.write_u8(t + L::ACCEL_TIMER, L::ACCEL_FRAMES);
    let idx = slug::slope_anim_idx(m, t);
    let script = m.read_u32(scripts.wrapping_add(u32::from(idx.wrapping_mul(4)) & 0xFFFF));
    slug::start_script(m, t, script);
    let code = m.read_u16(sounds + u32::from(idx.wrapping_mul(2)) & 0xFF_FFFF);
    if !branch(m, code == L::NO_SOUND) {
        m.spend(JSR);
        sound::play(m, code);
    }
    m.write_u8(t + L::BYTE_20, byte_20.wrapping_add(idx as u8));
    m.write_u32(t + T::HANDLER, run);
    accel(m, right)
}

/// Counts the acceleration frames; at the end sets the cruising speed and goes
/// on in [`accel_run`]. Original: `Slug_AccelRightB_02b8d8+$70`,
/// `Slug_AccelLeftB_02ba3e+$70`.
pub fn accel(m: &mut impl Machine, right: bool) -> Flow {
    let t = m.task_register();
    let n = m.read_u8(t + L::ACCEL_TIMER).wrapping_sub(1);
    m.write_u8(t + L::ACCEL_TIMER, n);
    m.spend(12);
    if !branch(m, n != 0) {
        m.spend(52);
        let (vel, run) = if right { (L::PUSH_RIGHT, L::ACCEL_RIGHT_RUN) } else { (L::PUSH_LEFT, L::ACCEL_LEFT_RUN) };
        m.write_u16(t + I::VEL_X, vel);
        m.write_u16(t + L::ACC_X, 0);
        m.write_u32(t + T::HANDLER, run);
    }
    accel_run(m, right)
}

/// Accelerating: like the cruise, but when the script ends it cruises.
/// Original: `Slug_AccelRightB_02b8d8+$88`, `Slug_AccelLeftB_02ba3e+$88`.
pub fn accel_run(m: &mut impl Machine, right: bool) -> Flow {
    let t = m.task_register();
    let (slope, brake, same, turn) = if right {
        (L::SLOPE_FROM_RIGHT, L::BRAKE_RIGHT, L::CRUISE_RIGHT, L::CRUISE_LEFT)
    } else {
        (L::SLOPE_FROM_LEFT, L::BRAKE_LEFT, L::CRUISE_LEFT, L::CRUISE_RIGHT)
    };
    rolling(m, t, slope);
    m.spend(JSR);
    let done = anim::step(m, t);
    slug::go_if(m, t, done, same);
    m.spend(JSR);
    hits::run_attack_list(m, t);
    keep_pushing(m, t, right, brake, turn);
    drive_tail(m, t)
}

/// Braking after going right (`right`) or left: the deceleration to a stop in
/// `ACCEL_FRAMES` frames, script by slope and `+$20`. Original:
/// `Slug_BrakeRight_02bd00`, `Slug_BrakeLeft_02be32`.
pub fn brake_enter(m: &mut impl Machine, right: bool) -> Flow {
    let t = m.task_register();
    let (scripts, byte_20, run) = if right {
        (L::BRAKE_RIGHT_SCRIPTS, L::BRAKE_RIGHT_BYTE_20, L::BRAKE_RIGHT_LOOP)
    } else {
        (L::BRAKE_LEFT_SCRIPTS, L::BRAKE_LEFT_BYTE_20, L::BRAKE_LEFT_LOOP)
    };
    m.spend(106 + 70);
    let acc = (0u16.wrapping_sub(m.read_u16(t + I::VEL_X)) as i16) >> 3;
    m.write_u16(t + L::ACC_X, acc as u16);
    m.write_u8(t + L::ACCEL_TIMER, L::ACCEL_FRAMES);
    let idx = slug::slope_anim_idx(m, t);
    let script = m.read_u32(scripts.wrapping_add(u32::from(idx.wrapping_mul(4)) & 0xFFFF));
    slug::start_script(m, t, script);
    m.write_u8(t + L::BYTE_20, byte_20.wrapping_add(idx as u8));
    m.write_u32(t + T::HANDLER, run);
    brake(m, right)
}

/// Counts the braking frames; at the end it stops and goes on in [`brake_run`].
/// Original: `Slug_BrakeRight_02bd00+$48`, `Slug_BrakeLeft_02be32+$48`.
pub fn brake(m: &mut impl Machine, right: bool) -> Flow {
    let t = m.task_register();
    let n = m.read_u8(t + L::ACCEL_TIMER).wrapping_sub(1);
    m.write_u8(t + L::ACCEL_TIMER, n);
    m.spend(12);
    if !branch(m, n != 0) {
        m.spend(52);
        m.write_u16(t + I::VEL_X, 0);
        m.write_u16(t + L::ACC_X, 0);
        m.write_u32(t + T::HANDLER, if right { L::BRAKE_RIGHT_RUN } else { L::BRAKE_LEFT_RUN });
    }
    brake_run(m, right)
}

/// Braking: to slope, stopped when the script ends, cruising again if pushed,
/// and the common part. Original: `Slug_BrakeRight_02bd00+$5E`,
/// `Slug_BrakeLeft_02be32+$5E`.
pub fn brake_run(m: &mut impl Machine, right: bool) -> Flow {
    let t = m.task_register();
    let slope = if right { L::SLOPE_FROM_RIGHT } else { L::SLOPE_FROM_LEFT };
    rolling(m, t, slope);
    m.spend(JSR);
    let done = anim::step(m, t);
    slug::go_if(m, t, done, L::IDLE_FLAT);
    m.spend(JSR);
    hits::run_attack_list(m, t);
    go_push(m, t, true, L::CRUISE_RIGHT);
    go_push(m, t, false, L::CRUISE_LEFT);
    drive_tail(m, t)
}

/// Common end of cruise, acceleration and braking: crouching, falling, jumping,
/// firing, no driver, getting off and the hits.
fn drive_tail(m: &mut impl Machine, t: u32) -> Flow {
    go_crouch(m, t, L::CROUCH_BY_SLOPE);
    go_air(m, t, L::FALL);
    go_jump(m, t);
    go_fire(m, t, L::FIRE);
    go_alone(m, t, L::IDLE_ENTER_B);
    go_eject(m, t, L::EJECT);
    slug::damage_tail(m, t);
    Flow::Return
}

/// Common start of cruise, acceleration and braking: animation, physics and
/// going to `slope` when no longer level or on reaching a slope.
pub(super) fn rolling(m: &mut impl Machine, t: u32, slope: u32) {
    m.spend(2 * JSR);
    slug::update_anim(m, t);
    slug_idle::leave_chassis_regs(m, t);
    let level = slug_hunker::physics(m, t);
    slug::go_if(m, t, !level, slope);
    m.spend(JSR);
    let hill = slope_changed_to_hill(m, t);
    slug::go_if(m, t, hill, slope);
}

/// On releasing direction `right` goes to `release`; on pushing the opposite
/// one, to `turn`.
pub(super) fn keep_pushing(m: &mut impl Memory, t: u32, right: bool, release: u32, turn: u32) {
    m.spend(JSR);
    let keep = if right { push_right(m, t) } else { push_left(m, t) };
    if !branch(m, keep) {
        m.spend(16 + 12);
        m.write_u32(t + T::HANDLER, release);
    }
    go_push(m, t, !right, turn);
}

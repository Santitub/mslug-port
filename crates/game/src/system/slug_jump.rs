//! Jump of the Slug: crouches (with the horizontal speed that matches the
//! direction), takes off, flies with some air control and lands (on the flat
//! brakes for a while; on a slope goes to the tilted landing).
//!
//! Original: `Slug_JumpNeutral_02c9c4`, `Slug_JumpRight_02c9d4`,
//! `Slug_JumpLeft_02c9f0`, `Slug_JumpCrouch_02c908` (and its loop `$02C95C`),
//! `Slug_JumpLaunch_02ca0c`, `Slug_JumpAir_02ca8a` (and `$02CA98`),
//! `Slug_JumpAirFire_02cc02`, `Slug_FireAir_02d394` (with its entries
//! `$02D380`/`$02D38A` and the loop `$02D49E`), `Slug_JumpLand_02cc1a` (and its
//! loop `$02CCB0`), `Slug_JumpLandSlope_02ce1c` (and `$02CE7E`)
//! (`asm/slug/states_02ae3e.s`), `Slug_PhysicsG_02a85a`,
//! `Slug_TerrainIsSlope_02a4ec`, `Slug_InputDirByLayoutB_02ab3c` and `$02A374`
//! (`asm/slug/helpers_0295a6.s`).

use super::{anim, hits, slug, slug_drive, slug_fire, slug_hunker, slug_idle};
use crate::cycles::{branch, BRA, BRANCH_TAKEN as BT, JMP_ABS, JSR, RTS};
use crate::entity::Entity;
use crate::input;
use crate::layout::{slug_drive as D, slug_fire as F, slug_jump as L, task as T};
use crate::mem::{Machine, Memory};
use crate::player::controls;
use crate::Flow;

fn set_bits(m: &mut impl Memory, a: u32, bits: u8, on: bool) {
    let v = m.read_u8(a);
    m.write_u8(a, if on { v | bits } else { v & !bits });
}

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Script, attack and `+$20` from a table by slope index.
fn slope_pose(m: &mut impl Memory, t: u32, scripts: u32, attacks: u32, base: u8) {
    let idx = slug::slope_anim_idx(m, t);
    let script = m.read_u32(scripts + u32::from(idx) * 4);
    slug::start_script(m, t, script);
    let attack = m.read_u32(attacks + u32::from(idx) * 4);
    m.write_u32(t + L::HITBOX_CB, attack);
    m.write_u8(t + L::BYTE_20, base.wrapping_add(idx as u8));
}

/// Vertical jump. Original: `Slug_JumpNeutral_02c9c4`.
pub fn neutral(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    start_with(m, t, 0)
}

/// Jump to the right. Original: `Slug_JumpRight_02c9d4`.
pub fn right(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let blocked = m.read_u16(t + L::DIR_MODE) == L::DIR_BLOCK_RIGHT;
    m.spend(16);
    let v = if branch(m, !blocked) {
        L::VEL_RIGHT
    } else {
        m.spend(BRA);
        0
    };
    start_with(m, t, v)
}

/// Jump to the left. Original: `Slug_JumpLeft_02c9f0`.
pub fn left(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let blocked = m.read_u16(t + L::DIR_MODE) == L::DIR_BLOCK_LEFT;
    m.spend(16);
    let v = if branch(m, !blocked) {
        L::VEL_LEFT
    } else {
        m.spend(BRA);
        0
    };
    start_with(m, t, v)
}

fn start_with(m: &mut impl Machine, t: u32, vel_x: u16) -> Flow {
    m.spend(38);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    m.write_u16(t + L::VEL_X, vel_x);
    crouch(m)
}

/// Crouches to jump. Original: `Slug_JumpCrouch_02c908`.
pub fn crouch(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(82 + 136);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    m.write_u16(t + L::ACC_X, 0);
    slope_pose(m, t, L::CROUCH_SCRIPTS, L::CROUCH_ATTACKS, L::CROUCH_BYTE_20);
    m.write_u32(t + L::HANDLER_60, L::CROUCH_HANDLER_60);
    set_handler(m, t, L::CROUCH_LOOP);
    crouch_loop(m)
}

/// Crouched: when the script ends takes off. Original:
/// `Slug_JumpCrouch_Loop_02c95c`.
pub fn crouch_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    slug::update_anim(m, t);
    slug_idle::leave_chassis_regs(m, t);
    physics_g(m, t);
    slug::update_steering(m, t);
    let done = anim::step(m, t);
    slug::go_if(m, t, done, L::LAUNCH);
    m.spend(JSR);
    hits::run_attack_list(m, t);
    slug_drive::go_fire(m, t, L::FIRE_CROUCH);
    slug_drive::go_alone(m, t, L::IDLE_ENTER_B);
    slug::damage_tail(m, t);
    Flow::Return
}

/// Physics G: stop against walls and the step with the base Y. Original:
/// `Slug_PhysicsG_02a85a`.
pub fn physics_g(m: &mut impl Machine, t: u32) -> bool {
    m.spend(JSR + slug::CLEAR_CARRY);
    slug::block_walls(m, t);
    m.spend(JSR + RTS);
    slug_idle::step_on_base(m, t)
}

/// Is the slope stored in `+$80` a hill? Original: `Slug_TerrainIsSlope_02a4ec`
/// (C = yes).
pub fn stored_slope_is_hill(m: &mut impl Memory, t: u32) -> bool {
    // Both exits cost the same counting the branch.
    m.spend(BT + 66);
    let s = m.read_u16(t + L::SLOPE);
    m.read_u8(D::FLAT_BY_SLOPE.wrapping_add(s as i16 as u32)) == 0
}

/// Jump pressed (by layout): the horizontal direction + 1. Original:
/// `Slug_InputDirByLayoutB_02ab3c` (with `$02A374`).
pub fn jump_pressed_dir(m: &mut impl Memory, t: u32) -> Option<u8> {
    controls::jump_pressed(m, Entity::from_raw(t)).map(|d| d + 1)
}

/// Take-off: speed, gravity, the base Y does not go below the sprite's, script,
/// the slope, and goes on in the air. Original: `Slug_JumpLaunch_02ca0c`.
pub fn launch(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80 + 54 + 148 + JSR);
    set_bits(m, t + L::FLAGS_5B, L::BIT_5B_3, false);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    m.write_u16(t + L::VEL_Y, L::LAUNCH_VEL_Y);
    m.write_u16(t + L::ACC_Y, L::LAUNCH_ACC_Y);
    let y = m.read_u16(t + L::Y);
    let base = m.read_u16(t + L::BASE_Y);
    if !branch(m, (y as i16) <= (base as i16)) {
        m.spend(12);
        m.write_u16(t + L::BASE_Y, y);
    }
    slope_pose(m, t, L::LAUNCH_SCRIPTS, L::LAUNCH_ATTACKS, L::LAUNCH_BYTE_20);
    set_handler(m, t, L::AIR);
    let (_, _, d2) = slug::terrain_slope(m, t);
    let old = m.read_u16(t + L::SLOPE);
    if !branch(m, d2 == old) {
        m.spend(12);
        m.write_u16(t + L::SLOPE, d2);
    }
    slug::update_steering(m, t);
    air(m)
}

/// In the air: can fire. Original: `Slug_JumpAir_02ca8a`.
pub fn air(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    slug_drive::go_fire(m, t, L::FIRE_CROUCH_AIR);
    air_step(m)
}

/// In the air, already firing. Original: `Slug_JumpAirFire_02cc02`.
pub fn air_fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + BRA);
    set_bits(m, t + L::FLAGS_8D, L::TILTED, true);
    slug_drive::go_fire(m, t, L::FIRE_AIR_B);
    air_step(m)
}

/// Horizontal acceleration by the pad, and speed limit.
fn steer(m: &mut impl Memory, t: u32) -> u16 {
    let k = u32::from(input::horizontal_held(m, Entity::from_raw(t)));
    let acc = m.read_u16(L::STEER_ACC + k * 2);
    m.write_u16(t + L::ACC_X, acc);
    acc
}

fn clamp_vel_x(m: &mut impl Memory, t: u32) {
    let v = slug::clamp(m, t + L::VEL_X, L::MAX_VEL_X);
    m.write_u16(t + L::VEL_X, v);
}

/// If the slope has changed, stores it and tilts the sprite (`tail` = time from
/// the script until going on). Returns whether it has changed.
fn tilt_to_slope(m: &mut impl Memory, t: u32, tail: u32) -> bool {
    let (_, _, d2) = slug::terrain_slope(m, t);
    let old = m.read_u16(t + L::SLOPE);
    if branch(m, d2 == old) {
        return false;
    }
    m.spend(44 + tail);
    tilt_to(m, t, d2);
    true
}

/// [`tilt_to_slope`] and, if still in `from`, goes to the tilted variant.
fn tilt_and_swap(m: &mut impl Memory, t: u32, from: u32, to: u32) {
    if tilt_to_slope(m, t, 108) {
        let same = m.read_u32(t + T::HANDLER) == from;
        slug::go_if(m, t, same, to);
    }
}

/// Going down and with some wheel in contact.
fn touching(m: &mut impl Machine, t: u32) -> bool {
    let up = (m.read_u16(t + L::VEL_Y) as i16) > 0;
    if branch(m, up) {
        return false;
    }
    m.spend(24);
    let none = slug::ground_contact(m, t).wheels == 0;
    !branch(m, none)
}

/// On landing: crouched by slope if down is held.
fn go_crouch_direct(m: &mut impl Memory, t: u32) {
    m.spend(JSR);
    let down = slug_drive::down_direct(m, t);
    slug_drive::crouch_if(m, t, down, L::CROUCH_LAND);
}

/// Jumps again with layouts 3 and 2 (the original checks them separately).
fn rejump(m: &mut impl Memory, t: u32) {
    for layout in L::REJUMP_LAYOUTS {
        let on = m.read_u8(L::CONTROL_LAYOUT) == layout;
        m.spend(20);
        if !branch(m, !on) {
            slug_drive::go_jump_pressed(m, t);
        }
    }
}

/// End of the air states: hits and off screen.
fn air_tail(m: &mut impl Memory, t: u32) -> Flow {
    let air = m.read_u8(t + L::FLAGS_8D) & L::IN_AIR != 0;
    m.spend(16);
    if !branch(m, !air) {
        m.spend(BRA);
        slug::damage_table(m, t, L::HIT_HANDLERS_AIR);
    } else {
        slug::damage_table(m, t, L::HIT_HANDLERS);
    }
    slug::view_tail(m, t, L::MARGINS)
}

/// Flight: air control, physics, landing (crouched if down, or firing), tilt on
/// touching a slope, hits and off screen. Original:
/// `Slug_JumpAir_02ca8a__L02ca98`.
pub fn air_step(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(118 + 48);
    steer(m, t);
    clamp_vel_x(m, t);
    let vy = m.read_u16(t + L::VEL_Y);
    if !branch(m, (vy as i16) > 0) {
        m.spend(32);
        let vy = slug::clamp(m, t + L::VEL_Y, L::MAX_VEL_Y);
        m.write_u16(t + L::VEL_Y, vy);
    }
    set_bits(m, t + L::FLAGS_8D, L::IN_AIR, true);
    slug::update_anim_keep_idx(m, t);
    slug_idle::leave_chassis_regs(m, t);
    let row = m.regs().d[4] as u16;
    let landed = slug::physics_air(m, t, row);
    if !branch(m, !landed) {
        m.spend(28);
        set_handler(m, t, L::LAND);
        go_crouch_direct(m, t);
        slug_drive::go_fire(m, t, L::FIRE_FLAT);
    }
    m.spend(28);
    anim::step(m, t);
    if touching(m, t) {
        m.spend(52);
        m.write_u16(t + L::VEL_X, 0);
        m.write_u16(t + L::ACC_X, 0);
        tilt_and_swap(m, t, L::AIR, L::AIR_FIRE);
    }
    air_tail(m, t)
}

/// Landing: stays on the ground, the horizontal speed drops to ±`LAND_VEL_X`;
/// on a slope goes to the tilted landing and on the flat brakes. Original:
/// `Slug_JumpLand_02cc1a`.
pub fn land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68 + 44);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    set_bits(m, t + L::FLAGS_5B, L::LANDED, true);
    m.write_u16(t + L::ACC_Y, 0);
    m.write_u16(t + L::VEL_Y, 0);
    let vx = m.read_u16(t + L::VEL_X);
    if !branch(m, vx == 0) {
        m.spend(44);
        let v = if (vx as i16) < 0 { L::LAND_VEL_X.wrapping_neg() } else { L::LAND_VEL_X };
        m.write_u16(t + L::VEL_X, v);
    }
    let (_, _, d2) = slug::terrain_slope(m, t);
    m.write_u16(t + L::SLOPE, d2);
    let hill = stored_slope_is_hill(m, t);
    if branch(m, hill) {
        m.spend(38);
        set_handler(m, t, L::LAND_SLOPE);
        return Flow::Goto(L::LAND_SLOPE);
    }
    m.spend(BRA + 66 + 120);
    m.write_u8(t + L::LAND_TIMER, L::LAND_FRAMES);
    slope_pose(m, t, L::LAND_SCRIPTS, L::LAND_ATTACKS, L::LAND_BYTE_20);
    set_handler(m, t, L::LAND_LOOP);
    land_loop(m)
}

/// Stops and stays on the slope if `stop`.
fn stop_if(m: &mut impl Memory, t: u32, stop: bool) {
    if !branch(m, !stop) {
        m.spend(52);
        m.write_u16(t + L::VEL_X, 0);
        m.write_u16(t + L::ACC_X, 0);
        set_handler(m, t, L::IDLE_SLOPE);
    }
}

/// Braking after landing on the flat. Original:
/// `Slug_JumpLand_02cc1a__L02ccb0`.
pub fn land_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    slug::update_anim(m, t);
    slug_idle::leave_chassis_regs(m, t);
    go_crouch_direct(m, t);
    m.spend(74);
    let acc = steer(m, t);
    if !branch(m, acc != 0) {
        m.spend(40);
        let v = ((m.read_u16(t + L::VEL_X).wrapping_neg() as i16) >> 3) as u16;
        m.write_u16(t + L::ACC_X, v);
    }
    m.spend(108);
    clamp_vel_x(m, t);
    slug_hunker::physics(m, t);
    slug::update_steering(m, t);
    let n = m.read_u8(t + L::LAND_TIMER).wrapping_sub(1);
    m.write_u8(t + L::LAND_TIMER, n);
    let done = anim::step(m, t);
    stop_if(m, t, done);
    m.spend(12);
    stop_if(m, t, n == 0);
    m.spend(28);
    if tilt_to_slope(m, t, 106) {
        set_handler(m, t, L::LAND_SLOPE_LOOP);
    }
    m.spend(JSR);
    hits::run_attack_list(m, t);
    slug_drive::go_air(m, t, L::FALL);
    slug_drive::go_jump_pressed(m, t);
    slug_drive::go_fire(m, t, L::FIRE_FLAT);
    slug_drive::go_alone(m, t, L::IDLE_ENTER_B);
    slug_drive::go_eject(m, t, L::EJECT);
    slug::damage_tail(m, t);
    Flow::Return
}

/// Landing on a slope: tilts the sprite to the slope and brakes until all three
/// wheels rest (or time runs out). Original: `Slug_JumpLandSlope_02ce1c`.
pub fn land_slope(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72 + 90);
    m.write_u8(t + L::LAND_TIMER, L::LAND_FRAMES);
    let (_, _, d2) = slug::terrain_slope(m, t);
    // The original does not set `TILTED` here but on entering the loop.
    tilt_to(m, t, d2);
    set_handler(m, t, L::LAND_SLOPE_LOOP);
    land_slope_loop(m)
}

/// Braking on a slope; the jump is only attended with layouts 3 and 2 (the
/// original checks them separately). Original:
/// `Slug_JumpLandSlope_02ce1c__L02ce7e`.
pub fn land_slope_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    set_bits(m, t + L::FLAGS_8D, L::TILTED, true);
    let n = m.read_u8(t + L::LAND_TIMER).wrapping_sub(1);
    m.write_u8(t + L::LAND_TIMER, n);
    slug::update_anim(m, t);
    slug_idle::leave_chassis_regs(m, t);
    slug_drive::go_down(m, t, L::SLOPE_IDLE);
    m.spend(74);
    let acc = steer(m, t);
    if !branch(m, acc != 0) {
        m.spend(40);
        let v = ((m.read_u16(t + L::VEL_X).wrapping_neg() as i16) >> 3) as u16;
        m.write_u16(t + L::ACC_X, v);
    }
    m.spend(120);
    clamp_vel_x(m, t);
    slug_hunker::physics(m, t);
    slug::update_steering(m, t);
    anim::step(m, t);
    let c = slug::ground_contact(m, t);
    let expired = m.read_u8(t + L::LAND_TIMER) == 0;
    let mut stop = branch(m, expired);
    if !stop {
        m.spend(8);
        stop = branch(m, c.wheels >= L::LAND_SLOPE_WHEELS);
    }
    if stop {
        m.spend(52);
        m.write_u16(t + L::VEL_X, 0);
        m.write_u16(t + L::ACC_X, 0);
        set_handler(m, t, L::IDLE_SLOPE);
    } else {
        m.spend(BRA);
    }
    m.spend(28);
    tilt_to_slope(m, t, 62);
    m.spend(JSR);
    hits::run_attack_list(m, t);
    slug_drive::go_air(m, t, L::FALL);
    rejump(m, t);
    slug_drive::go_fire(m, t, L::FIRE_FLAT);
    slug_drive::go_alone(m, t, L::IDLE_ENTER_B);
    slug_drive::go_eject(m, t, L::DESTROYED);
    slug::damage_tail(m, t);
    Flow::Return
}

/// Common preparation of the fall: without bit 5 of `+$8C`, gravity, no
/// acceleration, and the base Y goes down (without ending above the sprite).
fn fall_setup(m: &mut impl Memory, t: u32) {
    m.spend(76);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    m.write_u16(t + L::ACC_Y, L::FALL_ACC_Y);
    m.write_u16(t + L::ACC_X, 0);
    let base = m.read_u16(t + L::BASE_Y).wrapping_add(L::FALL_BASE_STEP);
    m.write_u16(t + L::BASE_Y, base);
    let y = m.read_u16(t + L::Y);
    if !branch(m, (y as i16) <= (base as i16)) {
        m.spend(12);
        m.write_u16(t + L::BASE_Y, y);
    }
}

/// Tilts the sprite to slope `d2` (storing it) and sets `TILTED`.
fn tilt_to(m: &mut impl Memory, t: u32, d2: u16) {
    m.write_u16(t + L::SLOPE, d2);
    let k = slug::tilt_script(m, t, d2, L::TILT_SCRIPTS);
    m.write_u8(t + L::BYTE_20, (k >> 2) as u8);
    set_bits(m, t + L::FLAGS_8D, L::TILTED, true);
}

/// Starts falling without changing the sprite. Original:
/// `Slug_FallStart_02cffa`.
pub fn fall_start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    fall_setup(m, t);
    m.spend(28);
    set_handler(m, t, L::FALL_START_LOOP);
    fall_start_loop(m)
}

/// Original: `Slug_FallStart_02cffa+$2A`.
pub fn fall_start_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + JMP_ABS);
    set_bits(m, t + L::FLAGS_8D, L::TILTED, true);
    fall_loop(m)
}

/// Starts falling with the sprite tilted to the slope. Original:
/// `Slug_Fall_02d02e`.
pub fn fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    fall_setup(m, t);
    m.spend(60 + 108 + 28);
    let (_, _, d2) = slug::terrain_slope(m, t);
    tilt_to(m, t, d2);
    // The original checks whether it was already falling, but afterwards always
    // sets the normal loop.
    let falling = m.read_u32(t + T::HANDLER) == L::FALL_LOOP;
    slug::go_if(m, t, falling, L::FALL_FIRE);
    set_handler(m, t, L::FALL_LOOP);
    fall_loop(m)
}

/// Fall, already firing. Original: `Slug_FallFire_02d26e`.
pub fn fall_fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + BRA);
    set_bits(m, t + L::FLAGS_8D, L::TILTED, true);
    slug_drive::go_fire(m, t, L::FIRE_AIR_B);
    fall_loop(m)
}

/// Falling: air control, speed limits, shot, landing (crouched if down and,
/// with some layouts, jumping again), tilt on touching a slope, hits and off
/// screen. Original: `Slug_Fall_Loop_02d0c4`.
pub fn fall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    // `go_fire` counts the `jsr` to `can_fire`; the physics one goes here.
    m.spend(198);
    steer(m, t);
    clamp_vel_x(m, t);
    let vy = slug::clamp(m, t + L::VEL_Y, L::MAX_VEL_Y);
    m.write_u16(t + L::VEL_Y, vy);
    set_bits(m, t + L::FLAGS_8D, L::IN_AIR, true);
    slug::update_anim_keep_idx(m, t);
    slug_idle::leave_chassis_regs(m, t);
    slug_drive::go_fire(m, t, L::FIRE_AIR);
    let row = m.regs().d[4] as u16;
    let landed = slug::physics_air(m, t, row);
    if !branch(m, !landed) {
        m.spend(28);
        set_handler(m, t, L::LAND);
        go_crouch_direct(m, t);
        rejump(m, t);
    }
    m.spend(44);
    slug::update_steering(m, t);
    anim::step(m, t);
    let up = (m.read_u16(t + L::VEL_Y) as i16) > 0;
    if !branch(m, up) {
        m.spend(24 + 28);
        let none = slug::ground_contact(m, t).wheels == 0;
        if !branch(m, none) {
            m.spend(24);
            m.write_u16(t + L::VEL_X, 0);
            m.write_u16(t + L::ACC_X, 0);
        }
        tilt_and_swap(m, t, L::FALL_LOOP, L::FALL_FIRE);
    }
    air_tail(m, t)
}

/// Fires in the air, already tilted. Original: `$02D380`.
pub fn fire_air_tilted(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + BRA);
    set_bits(m, t + L::FLAGS_8D, L::TILTED, true);
    fire_air(m)
}

/// Fires in the air: projectile and smoke (or only falling smoke), tilts the
/// sprite to the slope and keeps flying. As it sets `TILTED` right before
/// checking it, the original always picks `$02D38A` as handler. Original:
/// `Slug_FireAir_02d394`.
pub fn fire_air(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36 + 72 + 110 + BT + 28);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    slug_fire::shoot(m, t, F::SHELL_FLAT, L::FIRE_AIR_SMOKE, F::SMOKE_DROP_SLOPE);
    let (_, _, d2) = slug::terrain_slope(m, t);
    tilt_to(m, t, d2);
    set_bits(m, t + F::FLAGS_8D, F::FIRED, true);
    set_handler(m, t, L::FIRE_AIR_RESUME);
    fire_air_loop(m)
}

/// Jumps firing from a crouch: take-off speed and gravity, take-off script by
/// slope (`+$20` with the crouched base), the shot as in the air, and keeps
/// flying. Original: `Slug_FireJumpCrouch_02d286`.
pub fn fire_jump(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    set_bits(m, t + L::FLAGS_5B, L::BIT_5B_3, false);
    m.write_u16(t + L::VEL_Y, L::LAUNCH_VEL_Y);
    m.write_u16(t + L::ACC_Y, L::LAUNCH_ACC_Y);
    fire_jump_air(m)
}

/// Fires already in the air (without touching the speed): like [`fire_jump`]
/// from the script on. Original: `Slug_FireJumpCrouch_02d286+$12`.
pub fn fire_jump_air(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    m.spend(70 + 78 + 44 + BRA);
    let off = slug::slope_anim_idx(m, t).wrapping_mul(4);
    let script = m.read_u32(L::LAUNCH_SCRIPTS.wrapping_add(off as i16 as u32));
    slug::start_script(m, t, script);
    // The original adds to `+$20` the index already multiplied by 4 and then
    // divided: `((idx·4) & $FF) >> 2`.
    m.write_u8(t + L::BYTE_20, L::CROUCH_BYTE_20.wrapping_add(((off & 0xFF) >> 2) as u8));
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    slug_fire::shoot(m, t, F::SHELL_FLAT, L::FIRE_AIR_SMOKE, F::SMOKE_DROP_SLOPE);
    set_bits(m, t + F::FLAGS_8D, F::FIRED, true);
    let tilted = m.read_u8(t + L::FLAGS_8D) & L::TILTED != 0;
    m.spend(28);
    let h = if branch(m, tilted) {
        L::FIRE_AIR_RESUME
    } else {
        m.spend(BRA);
        L::FIRE_AIR_LOOP
    };
    set_handler(m, t, h);
    fire_air_loop(m)
}

/// Original: `Slug_FireAirResume_02d38a`.
pub fn fire_air_resume(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + BRA);
    set_bits(m, t + L::FLAGS_8D, L::TILTED, true);
    fire_air_loop(m)
}

/// Flight while firing: like [`fall_loop`] but unable to fire again and with
/// the vertical limit only on the way up. Original: `Slug_FireAir_Loop_02d49e`.
pub fn fire_air_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(118 + 48);
    steer(m, t);
    clamp_vel_x(m, t);
    let vy = m.read_u16(t + L::VEL_Y);
    if !branch(m, (vy as i16) > 0) {
        m.spend(32);
        let vy = slug::clamp(m, t + L::VEL_Y, L::MAX_VEL_Y);
        m.write_u16(t + L::VEL_Y, vy);
    }
    set_bits(m, t + L::FLAGS_8D, L::IN_AIR, true);
    slug::update_anim_keep_idx(m, t);
    slug_idle::leave_chassis_regs(m, t);
    let row = m.regs().d[4] as u16;
    let landed = slug::physics_air(m, t, row);
    if !branch(m, !landed) {
        m.spend(28);
        set_handler(m, t, L::LAND);
        go_crouch_direct(m, t);
        rejump(m, t);
    }
    m.spend(44);
    slug::update_steering(m, t);
    anim::step(m, t);
    if touching(m, t) {
        m.spend(52);
        m.write_u16(t + L::VEL_X, 0);
        m.write_u16(t + L::ACC_X, 0);
        tilt_and_swap(m, t, L::FIRE_AIR_LOOP, L::FIRE_AIR_RESUME);
    }
    air_tail(m, t)
}

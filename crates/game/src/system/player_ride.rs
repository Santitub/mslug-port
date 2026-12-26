//! Player riding the Slug: sticks to it (one pixel lower), passes it their
//! driver and, by the pad, gets off by jumping (B, A+B or down), goes to the
//! other pose (down + C) or dies if the Slug falls into the void.
//!
//! Original: `Player_RideSlug_0364a2`, its loop `$036508` and
//! `Player_RideSlug_Frame_03652e` (`asm/player/states_0342c4.s`),
//! `Player_RideSlug_Pose2_0366fe` (`asm/player/air_death_crouch_036632.s`),
//! `Slug_IsInAir_02abf0`, `Slug_IsReady_02abd2` and `Scene_NotLoaded_02a25c`
//! (`asm/slug/helpers_0295a6.s`).

use super::{anim, platforms, player, player_air, player_ground, slug_idle};
use crate::entity::Entity;
use crate::input::{self, Buttons, Edge};
use crate::cycles::{branch, BRA, JSR, RTS};
use crate::layout::{player_ride as L, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

fn set_bits(m: &mut impl Memory, a: u32, bits: u8, on: bool) {
    m.spend(16 * bits.count_ones());
    let v = m.read_u8(a);
    m.write_u8(a, if on { v | bits } else { v & !bits });
}

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.spend(16 + 12);
    m.write_u32(t + T::HANDLER, h);
}

fn button(m: &mut impl Memory, t: u32, b: Buttons, edge: Edge) -> bool {
    m.spend(JSR);
    input::pressed(m, Entity::from_raw(t), b, edge)
}

/// Is the Slug in the air? Original: `Slug_IsInAir_02abf0`.
pub fn slug_in_air(m: &mut impl Memory) -> bool {
    m.spend(36);
    let air = m.read_u8(L::SLUG + L::SLUG_8D) & L::SLUG_IN_AIR != 0;
    let c = if branch(m, air) { 0 } else { BRA };
    m.spend(20 + c + RTS);
    air
}

/// Is the Slug ready (bit 4 of `+$8D`)? Original: `Slug_IsReady_02abd2`.
pub fn slug_ready(m: &mut impl Memory) -> bool {
    m.spend(20 + 16);
    let ready = m.read_u8(L::SLUG + L::SLUG_8D) & L::SLUG_READY != 0;
    // Carry to 1, or to 0 and `bra` to the `rts`.
    let c = if crate::cycles::branch(m, ready) { 20 } else { 20 + crate::cycles::BRA };
    m.spend(c + crate::cycles::RTS);
    ready
}

fn slug_destroyed(m: &mut impl Memory) -> bool {
    m.read_u8(L::SLUG + L::SLUG_13) & L::SLUG_DESTROYED != 0
}

/// No scene loaded? Original: `$02A25C` (C = yes).
pub fn scene_not_loaded(m: &mut impl Memory) -> bool {
    m.spend(20);
    let loaded = m.read_u8(L::SCENE_LOADED) != 0;
    let c = if branch(m, loaded) { 0 } else { BRA };
    m.spend(20 + c + RTS);
    !loaded
}

/// Entry: no arm or turn, hit box, offset, riding pose and script, still, and
/// goes on in the loop. Original: `Player_RideSlug_0364a2`.
pub fn enter(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    set_bits(m, t + L::FLAGS_8C, L::CLEAR_8C, false);
    set_bits(m, t + L::FACING, L::FACING_LEFT, false);
    m.spend(16 + 16 + 2 * 12 + 108 + 4 * 12);
    m.write_u32(t + L::HITBOX_CB, L::HITBOX);
    m.write_u16(t + L::OFFSET_X, 0);
    m.write_u16(t + L::OFFSET_Y, L::RIDE_OFFSET_Y);
    m.write_u8(t + L::STATE, L::STATE_RIDE);
    let pose = m.read_u32(L::SCRIPT - 4);
    m.write_u32(t + L::POSE, pose);
    m.write_u8(t + L::BYTE_21, 0xFF);
    anim::start(m, t, L::SCRIPT);
    for a in L::SPEEDS {
        m.write_u16(t + a, 0);
    }
    set_handler(m, t, L::LOOP);
    ride(m)
}

/// Loop: common step, with the scene, stuck to the Slug, and the animation.
/// Original: `Player_RideSlug_0364a2__L036508`.
pub fn ride(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    player::frame_common_no_prio(m, t);
    m.spend(JSR);
    platforms::move_with_scene(m, t);
    let x = m.read_u16(L::SLUG + L::X);
    let y = m.read_u16(L::SLUG + L::Y).wrapping_add(1);
    m.spend(20 + 4 * 12 + 4);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    m.spend(JSR);
    player::anim_done(m, t);
    ride_frame(m, t);
    Flow::Return
}

fn jump_off(m: &mut impl Memory, t: u32) {
    set_handler(m, t, L::JUMP_OFF);
    m.spend(16);
    let y = m.read_u16(t + L::Y).wrapping_add(L::JUMP_OFF_DY);
    m.write_u16(t + L::Y, y);
}

/// Rest of the riding frame: tells the Slug, passes it the driver and checks
/// the pad and the fall into the void. Original:
/// `Player_RideSlug_Frame_03652e`.
pub fn ride_frame(m: &mut impl Machine, t: u32) {
    m.spend(JSR);
    slug_idle::mark_boarded(m);
    m.spend(20 + 12 + 12);
    let pilot = m.read_u8(t + L::PILOT);
    m.write_u8(L::SLUG + L::PILOT, pilot);
    if !(want_down(m, t) && down_actions(m, t)) {
        if !in_air(m) {
            m.spend(JSR);
            let ab = Buttons::A.or(Buttons::B);
            let eject = input::all_pressed(m, Entity::from_raw(t), ab, Edge::Pressed);
            if !branch(m, !eject) {
                jump_off(m, t);
                m.spend(12 + 12);
                m.write_u8(t + L::INVULN, L::EJECT_INVULN);
                m.write_u8(t + L::BYTE_59, L::EJECT_INVULN);
            }
        }
        m.spend(JSR);
        let gone = scene_not_loaded(m);
        if !branch(m, !gone) {
            set_handler(m, t, L::JUMP_OFF);
        }
    }
    player_ground::check_pit(m, t);
    m.spend(JSR);
    player_air::publish_state(m, t);
    m.spend(RTS);
}

/// [`slug_in_air`] with its call and the branch if it is.
fn in_air(m: &mut impl Machine) -> bool {
    m.spend(JSR);
    let air = slug_in_air(m);
    branch(m, air)
}

/// Check the down actions? On the ground, with down pressed or the Slug
/// destroyed.
fn want_down(m: &mut impl Machine, t: u32) -> bool {
    if in_air(m) {
        return false;
    }
    let down = button(m, t, Buttons::DOWN, Edge::Held);
    if branch(m, down) {
        return true;
    }
    m.spend(20 + 16);
    let destroyed = slug_destroyed(m);
    if branch(m, destroyed) {
        return true;
    }
    m.spend(BRA);
    false
}

/// Is the Slug ready? With its call and the branch if not.
fn ready(m: &mut impl Machine) -> bool {
    m.spend(JSR);
    let ready = slug_ready(m);
    !branch(m, !ready)
}

/// Down + C (the other pose) and down + B (gets off: `true`).
fn down_actions(m: &mut impl Machine, t: u32) -> bool {
    m.spend(16);
    let busy = m.read_u8(t + L::FLAGS_8C) & L::BUSY != 0;
    if !branch(m, busy) {
        let c = button(m, t, Buttons::C, Edge::Pressed);
        if !branch(m, !c) && ready(m) {
            m.spend(16);
            let destroyed = slug_destroyed(m);
            if !branch(m, destroyed) {
                set_handler(m, t, L::POSE2);
            }
        }
    }
    let b = button(m, t, Buttons::B, Edge::Pressed);
    if branch(m, !b) || !ready(m) {
        return false;
    }
    jump_off(m, t);
    m.spend(BRA);
    true
}

/// Second riding pose (down + C): no offset or arm, `+$2C` by direction, box
/// and script of pose 2. Original: `Player_RideSlug_Pose2_0366fe`.
pub fn pose2(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(2 * 12 + JSR + 8 + 16 + 26 + 32 + 108 + 8);
    m.write_u16(t + L::OFFSET_X, 0);
    m.write_u16(t + L::OFFSET_Y, 0);
    set_bits(m, t + L::FLAGS_8C, L::CLEAR_8C, false);
    let h = u32::from(input::horizontal_held(m, Entity::from_raw(t)));
    let v = m.read_u16(L::POSE2_TABLE + h * 2);
    m.write_u16(t + L::POSE2_FIELD, v);
    m.write_u32(t + L::HITBOX_CB, L::POSE2_HITBOX);
    m.write_u8(t + L::STATE, L::POSE2_STATE);
    let pose = m.read_u32(L::POSE2_SCRIPT - 4);
    m.write_u32(t + L::POSE, pose);
    m.write_u8(t + L::BYTE_21, 0xFF);
    anim::start(m, t, L::POSE2_SCRIPT);
    m.write_u8(t + L::BYTE_3B, 0);
    set_handler(m, t, L::POSE2_LOOP);
    pose2_loop(m)
}

/// Loop of the second pose: stuck to the Slug (without the normal pose's extra
/// pixel); when the script ends rides again; and the rest of the riding frame.
/// Original: `Player_RideSlug_Pose2_0366fe+$66`.
pub fn pose2_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    player::frame_common_no_prio(m, t);
    m.spend(JSR);
    platforms::move_with_scene(m, t);
    let x = m.read_u16(L::SLUG + L::X);
    let y = m.read_u16(L::SLUG + L::Y);
    m.spend(20 + 4 * 12);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    m.spend(JSR);
    let done = player::anim_done(m, t);
    if !branch(m, !done) {
        set_handler(m, t, L::ENTER);
    }
    m.spend(8);
    ride_frame(m, t);
    Flow::Return
}

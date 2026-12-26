//! Slug when a player gets in: crouches (script by slope), creates the riding
//! player's arm and waits for the script to end before being driven. Meanwhile
//! it can fall, the player can get off (A+B) or it can take hits.
//!
//! Also getting in with the Slug on a slope.
//!
//! Original: `Slug_Hunker_02e3b0` and its loop `$02E42A`,
//! `Slug_PlayerMount_02e496` and its loop `$02E52E`
//! (`asm/slug/vehicle_02dd20.s`), `Slug_PhysicsE_02a7d8`,
//! `Slug_TryStartDestroyedB_02a690`, `Slug_DamageTick_02a6be`,
//! `Slug_ResetHP_02a712`, `JsrAbsThunk_02a5cc` (→ `$05D00E`) and
//! `ClearXN_028992` (`asm/slug/helpers_0295a6.s`).

use super::{anim, fort, player, slug, slug_attack, slug_idle, sound, tasks};
use crate::cycles::{branch, JSR, RTS};
use crate::entity::Entity;
use crate::input::{self, Buttons, Edge};
use crate::layout::{slug_idle as L, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

fn set_bits(m: &mut impl Memory, a: u32, bits: u8, on: bool) {
    let v = m.read_u8(a);
    m.write_u8(a, if on { v | bits } else { v & !bits });
}

/// Entry: crouching script by slope, `+$20`, the riding player's arm (stuck to
/// the Slug), waiting hit box, and goes on in the loop. Original:
/// `Slug_Hunker_02e3b0`.
///
/// The original first writes to `+$48` the attack from table `HUNKER_ATTACKS`,
/// but overwrites it at once with the hit box.
pub fn enter(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(102 + 232);
    set_bits(m, t + L::FLAGS_6B, L::BIT_6B_0, true);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5 | L::BIT_8C_1, false);
    let idx = slug::slope_anim_idx(m, t);
    let script = m.read_u32(L::HUNKER_SCRIPTS + u32::from(idx) * 4);
    slug::start_script(m, t, script);
    m.write_u8(t + L::BYTE_20, L::HUNKER_BYTE_20.wrapping_add(idx as u8));
    let arm = tasks::spawn(m, L::ARM_OVERLAY, t);
    anim::copy_sprite_pos(m, t, arm);
    m.write_u32(t + L::HANDLER_60, L::NO_HANDLER);
    m.write_u32(t + L::HITBOX_CB, L::IDLE_HITBOX);
    m.write_u16(t + L::ACC_X, 0);
    m.write_u32(t + T::HANDLER, L::HUNKER_LOOP);
    hunker(m)
}

/// Crouched loop. Original: `Slug_Hunker_02e3b0__L02e42a`.
pub fn hunker(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104 + slug::CLEAR_CARRY);
    slug::update_anim(m, t);
    slug_idle::leave_chassis_regs(m, t);
    m.write_u16(t + L::VEL_X, 0);
    physics(m, t);
    m.write_u16(t + L::VEL_X, 0);
    slug::update_steering(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(76);
        m.write_u32(t + L::HITBOX_CB, L::DRIVE_HITBOX);
        m.write_u32(t + L::HANDLER_60, L::DRIVE_HANDLER_60);
        m.write_u32(t + T::HANDLER, L::DRIVE);
    }
    m.spend(JSR);
    let air = slug::ground_contact(m, t).in_air;
    slug::go_if(m, t, air, L::FALL);
    m.spend(JSR);
    let eject = eject_pressed(m, t);
    slug::go_if(m, t, eject, L::EJECT);
    slug::damage_tail(m, t);
    Flow::Return
}

/// A player gets in with the Slug on a slope: the riding player's arm, no extra
/// routine, script by the tilt stored in `+$80`, `+$20` and `+$8B`, waiting
/// box, and goes on in the loop. Original: `Slug_PlayerMount_02e496`.
///
/// The original calls `Slug_TerrainSlope_02a958` but does not use what it
/// returns: it overwrites `d2` with the stored slope.
pub fn mount(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(184 + 134);
    set_bits(m, t + L::FLAGS_6B, L::BIT_6B_0, true);
    let arm = tasks::spawn(m, L::ARM_OVERLAY, t);
    anim::copy_sprite_pos(m, t, arm);
    m.write_u32(t + L::HANDLER_60, L::NO_HANDLER);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::ACC_X, 0);
    slug::terrain_slope(m, t);
    let slope = m.read_u16(t + L::SLOPE);
    let k = slug::tilt_script(m, t, slope, L::MOUNT_SCRIPTS);
    m.write_u8(t + L::BYTE_20, L::MOUNT_BYTE_20.wrapping_add((k >> 2) as u8));
    m.write_u8(t + L::BYTE_8B, L::MOUNT_BYTE_8B);
    m.write_u32(t + L::HITBOX_CB, L::IDLE_HITBOX);
    m.write_u32(t + T::HANDLER, L::MOUNT_LOOP);
    mount_loop(m)
}

/// Loop of getting in on a slope: when the script ends rises on the slope; it
/// can fall, be destroyed (A+B: the original jumps here to
/// `Slug_Destroyed_02fc70`, not to getting off) or take hits. Original:
/// `Slug_PlayerMount_02e496+$98`.
pub fn mount_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    set_bits(m, t + L::FLAGS_8D, L::BIT_8D_2, true);
    slug::update_anim(m, t);
    slug::update_steering(m, t);
    slug_attack::physics_b(m, t);
    let done = anim::step(m, t);
    slug::go_if(m, t, done, L::MOUNT_DONE);
    m.spend(JSR);
    let air = slug::ground_contact(m, t).in_air;
    slug::go_if(m, t, air, L::MOUNT_FALL);
    m.spend(JSR);
    let eject = eject_pressed(m, t);
    slug::go_if(m, t, eject, L::MOUNT_EJECT);
    slug::damage_tail(m, t);
    Flow::Return
}

/// Physics with the base Y: stop against walls, level bits, step, arrows and,
/// with bit 5 of `+$5A`, the base Y goes down a little. Returns whether the
/// wheels are still level (the original leaves C = no). Original:
/// `Slug_PhysicsE_02a7d8`.
pub fn physics(m: &mut impl Machine, t: u32) -> bool {
    m.spend(JSR + slug::CLEAR_CARRY);
    slug::block_walls(m, t);
    m.spend(64);
    slug_idle::update_level_bits(m, t);
    slug_idle::step_on_base(m, t);
    player::dir_flags(m, t);
    let soft = m.read_u8(t + L::FLAGS_5A) & L::BIT_5A_5 != 0;
    if !branch(m, !soft) {
        m.spend(16);
        let y = m.read_u16(t + L::BASE_Y);
        m.write_u16(t + L::BASE_Y, y.wrapping_add(L::BASE_Y_DROP));
    }
    m.spend(JSR);
    slug_idle::level_result(m, t)
}

/// Has the driver pressed A and B at once? Original: `JsrAbsThunk_02a5cc` (→
/// `$05D00E`).
pub fn eject_pressed(m: &mut impl Memory, t: u32) -> bool {
    m.spend(JSR + RTS);
    input::all_pressed(m, Entity::from_raw(t), Buttons(L::EJECT_BUTTONS), Edge::Pressed)
}

/// Without a driver and without the range timer the destruction starts (hit and
/// destroyed) and there is no hit; otherwise, the damage tick. Returns the side
/// of the hit (1 or 2) if it was hit this frame. Original:
/// `Slug_TryStartDestroyedB_02a690` (C = hit, side in `d0`).
pub fn damage_check(m: &mut impl Memory, t: u32) -> Option<u16> {
    if slug_idle::start_destroyed(m, t, L::HIT | L::DESTROYED) {
        m.spend(2 * 16 + 28 + 4 + 20 + RTS);
        return None;
    }
    damage_tick(m, t)
}

/// Damage tick: while invulnerable it blocks the players this frame; with
/// debugging the health stays fixed; when hit the hit sounds. Original:
/// `Slug_DamageTick_02a6be` / `Slug_ResetHP_02a712`.
pub fn damage_tick(m: &mut impl Memory, t: u32) -> Option<u16> {
    let invulnerable = m.read_u8(t + L::INVULNERABLE) != 0;
    m.spend(12);
    if !branch(m, !invulnerable) {
        m.spend(JSR);
        block_players(m, t);
    }
    let debug = m.read_u8(L::DEBUG);
    m.spend(20);
    if branch(m, debug & L::DEBUG_HP_RESET != 0) {
        m.spend(12 + 4 + 20 + RTS);
        m.write_u16(t + L::HP, L::HP_RESET);
        return None;
    }
    m.spend(20);
    if !branch(m, debug & L::DEBUG_HP_BIG == 0) {
        m.spend(12);
        m.write_u16(t + L::HP, L::HP_DEBUG);
    }
    m.spend(JSR);
    let side = fort::hit_side(m, t);
    if branch(m, side.is_none()) {
        m.spend(20 + RTS);
        return None;
    }
    m.spend(96);
    sound::play(m, L::HIT_SOUND);
    side
}

/// Blocks the players in the frame's mask byte (`+$96` on odd ones, `+$97` on
/// even ones). Original: `$08F6DA`.
pub fn block_players(m: &mut impl Memory, t: u32) {
    m.spend(50 + RTS);
    let k = u32::from(!m.read_u8(L::FRAME_COUNTER) & 1);
    m.write_u8(t + L::PLAYER_MASK + k, L::MASK_BLOCKED);
}

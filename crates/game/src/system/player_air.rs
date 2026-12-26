//! Player in the air: the hit that throws them, horizontal control while
//! falling, the common fall physics (landing, getting on the Slug, grabbing a
//! ring, sliding down a wall), the animation and the actions in the air (shot,
//! grenade, knife), the common end (falling into the void) and publishing the
//! state (death by time or drowned).
//!
//! Original: `Player_Knockback_036d64` (+`_Setup_036d72`),
//! `Player_Knockback_AirCtrl_036dca`, `Player_Fall_Physics_036e42`,
//! `Player_KnockbackDelay_036fc2`, `Player_KnockbackHold_037018`,
//! `PlayerAnimState_03705A`, `Player_AirActionSelect_037168`,
//! `Player_Air_Tail_036c3a`, the jump (`Player_JumpStart_036914`, its wait
//! `$036A36` and `Player_JumpAir_036a70`)
//! (`asm/player/air_death_crouch_036632.s`), `Player_ActionSelect_0330d0` /
//! `_B_0331ae` / `_B_Fire_0331ce`, `PlayerRoute_PublishState_033522`, `$0334A2`
//! / `Player_DeathGate_0334c6` (`asm/player/core_032aa8.s`), `TargetRing_*`
//! (`$08F470`, `$08F520`) and `$0267F4`.

use super::{anim, collision, hits, items, motion, player, slug, sound, tasks};
use crate::cycles::{branch, BRA, JMP_ABS, JSR, RTS};
use crate::entity::Entity;
use crate::input::{self, Buttons, Edge};
use crate::layout::{player_air as L, task as T};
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

/// The hit's two waiting states pick neither pose nor action.
fn waiting(m: &mut impl Memory, t: u32) -> bool {
    let h = m.read_u32(t + T::HANDLER);
    m.spend(16);
    let wait = branch(m, h == L::KNOCK_DELAY_WAIT) || {
        m.spend(16);
        !branch(m, h != L::KNOCK_HOLD_WAIT)
    };
    if wait {
        m.spend(BRA);
    }
    wait
}

fn falling(m: &mut impl Memory, t: u32) -> bool {
    let fall = m.read_u8(t + L::STATE) == L::STATE_FALL;
    m.spend(16);
    branch(m, fall)
}

fn clear_arm(m: &mut impl Memory, t: u32) {
    set_bits(m, t + L::STATUS, L::ARM_BUSY | L::ARM_FIRING | L::STATUS_BIT3, false);
}

/// Arm pose: offset, body state and the script (the pose is the pointer just
/// before the script).
fn pose(m: &mut impl Memory, t: u32, off: (u16, u16), state: u8, script: u32) {
    m.spend(3 * 12 + 20 + 28);
    m.write_u16(t + L::OFFSET_X, off.0);
    m.write_u16(t + L::OFFSET_Y, off.1);
    m.write_u8(t + L::STATE, state);
    let p = m.read_u32(script - 4);
    m.write_u32(t + L::POSE, p);
}

fn set_attr_bit0(m: &mut impl Memory, t: u32, on: bool) {
    m.spend(16);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, if on { a | L::ATTR_BIT0 } else { a & !L::ATTR_BIT0 });
}

fn a_or_c_pressed(m: &mut impl Memory, t: u32) -> bool {
    m.spend(JSR);
    input::pressed(m, Entity::from_raw(t), Buttons::A.or(Buttons::C), Edge::Pressed)
}

/// Limits `v` to ±`max` (signed). Original: `$0267F4`.
pub fn clamp(v: u16, max: u16) -> u16 {
    collision::clamp_velocity(v, max).0
}

/// [`clamp`] of a player speed, with its time.
fn clamp_field(m: &mut impl Memory, at: u32, max: u16) {
    let v = m.read_u16(at);
    m.spend(4 + JSR + BRA);
    collision::spend_clamp(m, v, max);
    m.write_u16(at, clamp(v, max));
    m.spend(12);
}

/// Limit of the vertical speed, only when falling.
fn clamp_fall(m: &mut impl Memory, t: u32, max: u16) {
    let vy = m.read_u16(t + L::VEL_Y);
    m.spend(12);
    if !branch(m, (vy as i16) > 0) {
        clamp_field(m, t + L::VEL_Y, max);
    }
}

/// Horizontal acceleration by the held direction; pressing A or C also turns to
/// it, and without a direction it slows down.
fn steer(m: &mut impl Memory, t: u32) {
    let turn = a_or_c_pressed(m, t);
    let turn = !branch(m, !turn);
    m.spend(JSR);
    let h = input::horizontal_held(m, Entity::from_raw(t));
    let acc = m.read_u16(L::VEL_TABLE + u32::from(h) * 2);
    m.write_u16(t + L::ACC_X, acc);
    m.spend(8 + 16 + 22);
    if turn {
        if !branch(m, acc == 0) {
            let left = (acc as i16) < 0;
            branch(m, left);
            set_bits(m, t + L::FACING, L::FACING_LEFT, left);
            if !left {
                m.spend(BRA);
            }
        }
        m.spend(BRA);
    }
    m.spend(16);
    if branch(m, acc != 0) {
        return;
    }
    let vx = m.read_u16(t + L::VEL_X);
    m.spend(16);
    if branch(m, vx == 0) {
        return;
    }
    m.spend(16);
    let brake = if branch(m, (vx as i16) < 0) {
        m.spend(12);
        L::BRAKE
    } else {
        m.spend(12 + BRA);
        L::BRAKE.wrapping_neg()
    };
    m.write_u16(t + L::ACC_X, brake);
}

/// If they leave the screen at the bottom, they fall into the void.
pub fn pit_check(m: &mut impl Machine, t: u32) {
    let pit = m.read_u8(L::SCENE) == L::PIT_SCENE;
    m.spend(20);
    branch(m, pit);
    m.spend(4 + 16 + JSR);
    let out = items::out_of_view_seen(m, t, Some(L::PIT_MARGINS[usize::from(pit)]));
    if !pit {
        m.spend(BRA);
    }
    if !branch(m, !out) {
        set_handler(m, t, L::DEATH_PIT);
    }
}

/// Indicator of the appearing player (`$032112` / `$032142`).
fn spawn_marker(m: &mut impl Machine, t: u32) {
    let p1 = t == L::P1_ENTITY;
    m.spend(6);
    branch(m, !p1);
    m.spend(20 + JSR);
    tasks::spawn(m, L::MARKER_TASKS[usize::from(!p1)], t);
    if p1 {
        m.spend(BRA);
    }
}

/// Hit taken: no horizontal speed or acceleration, with the hit's gravity.
/// Original: `Player_Knockback_036d64`.
pub fn knockback(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12 + 12 + 12);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::ACC_X, 0);
    m.write_u16(t + L::ACC_Y, L::KNOCK_GRAVITY);
    knock_setup(m)
}

/// Pose and animation of the hit, air hit box and on to air control. Original:
/// `Player_Knockback_Setup_036d72`.
pub fn knock_setup(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    clear_arm(m, t);
    m.write_u32(t + L::HIT_HANDLER, L::HIT_ROUTINE);
    restart_pose(m, t, (0, 0), L::STATE_FALL, L::KNOCK_SCRIPT);
    m.write_u32(t + L::HITBOX_CB, L::HITBOX_AIR);
    m.spend(16 + 16 + 16);
    set_handler(m, t, L::KNOCK_AIR_CTRL);
    air_ctrl(m)
}

/// Horizontal control in the air: the acceleration comes from the held
/// direction (pressing A or C also turns to it); without a direction, slows
/// what speed is left. Then, the fall. Original:
/// `Player_Knockback_AirCtrl_036dca`.
pub fn air_ctrl(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    steer(m, t);
    fall_physics(m)
}

/// One frame of the fall: limits the speeds, moves with collision and lands,
/// animates, and on the way down checks for getting on the Slug, grabbing a
/// ring or sliding down a wall; otherwise, the action in the air. At the end,
/// the common end. Original: `Player_Fall_Physics_036e42`.
pub fn fall_physics(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12 + 4);
    clamp_field(m, t + L::VEL_X, L::MAX_VEL_X);
    let vy = m.read_u16(t + L::VEL_Y);
    m.spend(12);
    if !branch(m, (vy as i16) > 0) {
        m.spend(12);
        clamp_field(m, t + L::VEL_Y, L::MAX_VEL_Y);
    }
    set_bits(m, t + L::AIR, L::IN_AIR, true);
    set_bits(m, t + L::AIR, L::DESCENDING, false);
    m.spend(JSR);
    player::frame_common_no_prio(m, t);
    let row = m.regs().d[4] as u16;
    m.spend(JSR);
    let landed = motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row));
    if !branch(m, !landed) {
        set_handler(m, t, L::LAND);
        set_bits(m, t + L::AIR, L::IN_AIR | L::DESCENDING, false);
    }
    m.spend(JSR);
    let done = player::anim_done(m, t);
    if !branch(m, !done) {
        set_bits(m, t + L::STATUS, L::ARM_FIRING, false);
    }
    if !waiting(m, t) {
        m.spend(JSR);
        anim_state(m, t);
    }
    let rising = (m.read_u16(t + L::VEL_Y) as i16) > 0;
    m.spend(12);
    if (branch(m, rising) || !descend_checks(m, t)) && !waiting(m, t) {
        m.spend(JSR);
        air_action_select(m, t);
    }
    air_tail(m, t);
    Flow::Return
}

/// On the way down: getting on the Slug, grabbing a ring or sliding down a
/// wall; `false` if none of them (the action in the air is due).
fn descend_checks(m: &mut impl Machine, t: u32) -> bool {
    set_bits(m, t + L::AIR, L::DESCENDING, true);
    let riding = m.read_u8(t + L::STATUS) & L::RIDING != 0;
    m.spend(16);
    if !branch(m, !riding) {
        set_handler(m, t, L::RIDE_SLUG);
        m.spend(JMP_ABS);
        return true;
    }
    let in_air = m.read_u8(t + L::AIR) & L::IN_AIR != 0;
    m.spend(16);
    if !branch(m, !in_air) {
        m.spend(JSR);
        let ring = ring_near(m, t);
        if !branch(m, ring.is_none()) {
            let (id, reach) = ring.unwrap_or_default();
            m.spend(8);
            if !branch(m, !reach) {
                m.write_u8(t + L::RING_ID, id);
                m.spend(12);
                set_handler(m, t, L::HANG_RING);
                m.spend(JSR);
                take_ring(m, t, id);
                set_bits(m, t + L::AIR, L::DESCENDING, false);
                m.spend(JMP_ABS);
                return true;
            }
        }
    }
    if !wall_ahead(m, t) {
        return false;
    }
    let f = m.read_u8(t + L::FLAGS_69);
    set_handler(m, t, L::WALL_DROP);
    let right = f & L::WALL_RIGHT != 0;
    m.write_u16(t + L::VEL_X, if right { L::WALL_DROP_VEL } else { L::WALL_DROP_VEL.wrapping_neg() });
    m.write_u16(t + L::ACC_X, 0);
    m.spend(12 + 12 + 16);
    if !branch(m, right) {
        m.spend(12);
    }
    m.spend(JMP_ABS);
    true
}

/// Touching a wall to slide down?
fn wall_ahead(m: &mut impl Memory, t: u32) -> bool {
    let f = m.read_u8(t + L::FLAGS_69);
    m.spend(4 + 12);
    !branch(m, f & L::WALL_MASK == 0) && {
        m.spend(16);
        !branch(m, f & L::WALL_GRAB == 0)
    }
}

/// Wait of the hit: up to 12 frames (or until A or C is pressed) controlling
/// the fall before going back to the hit pose. Original:
/// `Player_KnockbackDelay_036fc2`.
pub fn knock_delay(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    knock_wait_init(m, t);
    m.write_u8(t + L::DELAY, L::DELAY_FRAMES);
    m.spend(12);
    set_handler(m, t, L::KNOCK_DELAY_WAIT);
    knock_delay_wait(m)
}

/// Loop of [`knock_delay`]. Original: `Player_KnockbackDelay_036fc2__L036ff6`.
pub fn knock_delay_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let left = (m.read_u8(t + L::DELAY) as i8) > 0;
    m.spend(16);
    if !branch(m, left) {
        m.spend(JMP_ABS);
        return knock_setup(m);
    }
    knock_hold_wait(m)
}

/// Like [`knock_delay`] without a time limit. Original:
/// `Player_KnockbackHold_037018`.
pub fn knock_hold(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    knock_wait_init(m, t);
    set_handler(m, t, L::KNOCK_HOLD_WAIT);
    knock_hold_wait(m)
}

/// Loop of [`knock_hold`]: on pressing A or C, the hit pose; otherwise, air
/// control. Original: `Player_KnockbackHold_037018__L037046`.
pub fn knock_hold_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let pressed = a_or_c_pressed(m, t);
    if !branch(m, !pressed) {
        m.spend(JMP_ABS);
        return knock_setup(m);
    }
    m.spend(JSR);
    air_ctrl(m);
    m.spend(RTS);
    Flow::Return
}

fn knock_wait_init(m: &mut impl Memory, t: u32) {
    m.spend(12 + 12 + 16 + 12);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::ACC_X, 0);
    clear_arm(m, t);
    m.write_u32(t + L::HIT_HANDLER, L::HIT_ROUTINE);
    m.write_u16(t + L::ACC_Y, L::KNOCK_GRAVITY);
}

/// Arm pose in the air by whether they aim down (if the arm is not busy), only
/// when the mode changes; on a change of direction the arm takes it at once.
/// Original: `PlayerAnimState_03705A`.
pub fn anim_state(m: &mut impl Memory, t: u32) {
    let status = m.read_u8(t + L::STATUS);
    for bit in [L::ARM_BUSY, L::ARM_FIRING] {
        m.spend(16);
        if branch(m, status & bit != 0) {
            m.spend(RTS);
            return;
        }
    }
    let history = m.read_u8(t + L::AIM_HISTORY);
    let mode = m.read_u16(t + L::MODE);
    let down = m.read_u8(t + L::AIM) == L::AIM_DOWN;
    m.spend(16);
    if !branch(m, !down) {
        m.spend(16);
        if !branch(m, mode == 3) {
            set_attr_bit0(m, t, false);
            m.write_u16(t + L::MODE, 3);
            m.spend(12);
            if falling(m, t) {
                pose(m, t, (0, 7), L::STATE_FALL, L::POSE_DOWN[1]);
            } else {
                pose(m, t, (2, 2), L::STATE_JUMP, L::POSE_DOWN[0]);
                m.spend(BRA);
            }
            m.spend(16);
            if !branch(m, history != (L::AIM_FORWARD << 4) | L::AIM_DOWN) {
                set_bits(m, t + L::FLAGS_69, L::WANTS_POSE, true);
            }
        }
        m.spend(BRA);
    } else {
        m.spend(16);
        if !branch(m, mode == 0) {
            m.write_u16(t + L::MODE, 0);
            m.spend(12);
            if falling(m, t) {
                pose(m, t, (0, 7), L::STATE_FALL, L::POSE_FORWARD[1]);
            } else {
                pose(m, t, (0, 2), L::STATE_JUMP, L::POSE_FORWARD[0]);
                pistol_attr(m, t);
                m.spend(BRA);
            }
            m.spend(16);
            if !branch(m, history != (L::AIM_DOWN << 4) | L::AIM_FORWARD) {
                set_bits(m, t + L::FLAGS_69, L::WANTS_POSE, true);
            }
        }
    }
    m.spend(RTS);
}

/// With the pistol, bit 0 of the sprite attributes set to 1.
fn pistol_attr(m: &mut impl Memory, t: u32) {
    let armed = m.read_u8(t + L::WEAPON) != 0;
    m.spend(16);
    if !branch(m, armed) {
        set_attr_bit0(m, t, true);
    }
}

/// Exit of the action queries (`andi`/`ori` of the carry and `rts`).
fn action(m: &mut impl Memory, a: Option<u8>) -> Option<u8> {
    m.spend(20 + RTS);
    a
}

/// Is the arm busy? (with the branch to the exit if so).
fn arm_busy(m: &mut impl Memory, t: u32) -> bool {
    let busy = m.read_u8(t + L::STATUS) & L::ARM_BUSY != 0;
    m.spend(16);
    let busy = !branch(m, !busy);
    if busy {
        m.spend(JMP_ABS + 4);
    }
    busy
}

fn button(m: &mut impl Memory, e: Entity, b: Buttons, edge: Edge) -> bool {
    m.spend(JSR);
    input::pressed(m, e, b, edge)
}

/// Firing? (without too many shots on screen and with A just pressed).
fn trigger(m: &mut impl Memory, e: Entity) -> bool {
    m.spend(JSR);
    let limit = controls::shot_limit_reached(m, e);
    !branch(m, limit) && {
        let a = button(m, e, Buttons::A, Edge::Pressed);
        !branch(m, !a)
    }
}

/// Action requested this frame: knife ($FF), grenade (3), shot upwards (1),
/// down (4), forwards (2) or normal (0); `None` if none. Original:
/// `Player_ActionSelect_0330d0` (C = there is an action, d1 = which).
pub fn action_select(m: &mut impl Memory, t: u32) -> Option<u8> {
    if arm_busy(m, t) {
        return action(m, None);
    }
    let e = Entity::from_raw(t);
    let down = button(m, e, Buttons::DOWN, Edge::Held);
    if branch(m, down) {
        return action_fire_down(m, t);
    }
    if trigger(m, e) {
        let a = match melee_or_shot(m, t) {
            Some(true) => {
                m.spend(4 + BRA);
                Some(0xFF)
            }
            Some(false) => {
                m.spend(JSR);
                let a = controls::shot_action_for_aim(m, e);
                m.spend(BRA);
                Some(a)
            }
            None => {
                m.spend(BRA + 4);
                None
            }
        };
        return action(m, a);
    }
    let g = grenade(m, e);
    m.spend(4 + if g.is_some() { JMP_ABS } else { 0 });
    action(m, g)
}

/// Like [`action_select`] but only with down held. Original:
/// `Player_ActionSelect_B_0331ae`.
pub fn action_select_b(m: &mut impl Memory, t: u32) -> Option<u8> {
    if arm_busy(m, t) {
        return action(m, None);
    }
    let down = button(m, Entity::from_raw(t), Buttons::DOWN, Edge::Held);
    if !branch(m, down) {
        m.spend(4);
        return action(m, None);
    }
    action_fire_down(m, t)
}

/// With down held: grenade or, otherwise, knife or downward shot. Original:
/// `Player_ActionSelect_B_Fire_0331ce`.
pub fn action_fire_down(m: &mut impl Memory, t: u32) -> Option<u8> {
    let e = Entity::from_raw(t);
    if let Some(g) = grenade(m, e) {
        m.spend(4 + BRA);
        return action(m, Some(g));
    }
    let a = if trigger(m, e) {
        let a = match melee_or_shot(m, t) {
            Some(true) => Some(0xFF),
            Some(false) => Some(4),
            None => None,
        };
        m.spend(BRA + 4);
        a
    } else {
        m.spend(4);
        None
    };
    action(m, a)
}

fn grenade(m: &mut impl Memory, e: Entity) -> Option<u8> {
    m.spend(JSR);
    let limit = controls::grenade_limit_reached(m, e);
    if branch(m, limit) {
        return None;
    }
    let c = button(m, e, Buttons::C, Edge::Pressed);
    (!branch(m, !c)).then_some(3)
}

/// Tries the knife: `Some(true)` if it touches someone, `Some(false)` if there
/// is something to fire (ammo or the pistol) and `None` if not.
fn melee_or_shot(m: &mut impl Memory, t: u32) -> Option<bool> {
    m.write_u32(t + L::ATTACKS, L::MELEE_ATTACKS);
    m.spend(16 + 16 + JSR);
    slug::clear_flags13(m, t);
    m.spend(JSR);
    slug::clear_flags13(m, t);
    m.spend(JSR);
    hits::run_attack_list(m, t);
    let hit = m.read_u8(t + L::FLAGS_13) & L::MELEE_HIT != 0;
    m.spend(16);
    if !branch(m, !hit) {
        return Some(true);
    }
    let ammo = m.read_u16(t + L::AMMO) != 0;
    m.spend(16);
    let armed = branch(m, ammo) || {
        let weapon = m.read_u8(t + L::WEAPON) != 0;
        m.spend(16);
        !branch(m, weapon)
    };
    armed.then_some(false)
}

/// Is the facing direction held? With `aim_fix`, without a direction the stored
/// one counts (1: never, 2: yes).
fn ahead(m: &mut impl Memory, t: u32, aim_fix: bool) -> bool {
    m.spend(JSR);
    let h = input::horizontal_held(m, Entity::from_raw(t));
    let left = m.read_u8(t + L::FACING) & L::FACING_LEFT != 0;
    m.spend(16);
    let mut side: u8 = if branch(m, left) {
        m.spend(4);
        2
    } else {
        m.spend(4 + BRA);
        1
    };
    if aim_fix {
        m.spend(8);
        if !branch(m, h != 0) {
            let aim = m.read_u8(t + L::AIM);
            for (a, s) in [(1, 0xFF), (2, 0)] {
                m.spend(16);
                if !branch(m, aim != a) {
                    m.spend(4);
                    side = s;
                }
            }
        }
    }
    // Here the original checks a debug mode that changes nothing.
    let debug = m.read_u8(L::DEBUG) & L::DEBUG_AIM != 0;
    m.spend(20);
    branch(m, debug);
    m.spend(4);
    !branch(m, h != side)
}

/// Action in the air: arm pose by the action and by whether jumping or falling.
/// Original: `Player_AirActionSelect_037168`.
pub fn air_action_select(m: &mut impl Memory, t: u32) {
    m.spend(JSR);
    let action = action_select(m, t);
    if branch(m, action.is_none()) {
        m.spend(RTS);
        return;
    }
    let action = action.unwrap_or(0);
    set_bits(m, t + L::STATUS, L::ARM_BUSY, true);
    m.spend(8);
    let melee = !branch(m, action != 0xFF);
    set_bits(m, t + L::FLAGS_69, L::WANTS_POSE, true);
    if melee {
        if falling(m, t) {
            pose(m, t, (0, 7), L::STATE_FALL, L::POSE_MELEE);
        } else {
            pose(m, t, (0, 2), L::STATE_JUMP, L::POSE_MELEE);
            m.spend(BRA);
        }
        return arm_mode(m, t, 0, false);
    }
    m.spend(8);
    if !branch(m, action != 3) {
        let fall = falling(m, t);
        m.spend(12 + 12);
        // Falling, without correcting by the stored direction.
        let fwd = ahead(m, t, !fall);
        match (fall, fwd) {
            (false, true) => pose(m, t, (3, 0xFFFA), L::STATE_JUMP, L::POSE_THROW_FWD),
            (false, false) => pose(m, t, (0, 2), L::STATE_JUMP, L::POSE_THROW),
            (true, true) => pose(m, t, (0, 0), L::STATE_FALL, L::POSE_THROW_FWD),
            (true, false) => pose(m, t, (0, 7), L::STATE_FALL, L::POSE_THROW),
        }
        m.spend(if fwd { BRA } else { 0 } + if fall { 0 } else { BRA });
        return arm_mode(m, t, if fwd { 2 } else { 0 }, false);
    }
    m.spend(8);
    if !branch(m, action != 4) {
        set_attr_bit0(m, t, false);
        shot_pose(m, t, (2, 2), (0, 7), L::POSE_SHOOT_DOWN);
        return arm_mode(m, t, 3, true);
    }
    m.spend(8);
    if !branch(m, action != 1) {
        shot_pose(m, t, (0, 2), (0, 6), L::POSE_SHOOT_UP);
        return arm_mode(m, t, 1, true);
    }
    let debug = m.read_u8(L::DEBUG) & L::DEBUG_AIM != 0;
    m.spend(20);
    branch(m, debug);
    m.spend(8);
    if !branch(m, action != 2) {
        shot_pose(m, t, (6, 0xFFFD), (0, 0), L::POSE_SHOOT_FWD);
        m.spend(12);
        return arm_mode(m, t, 2, true);
    }
    let fall = falling(m, t);
    let fwd = ahead(m, t, true);
    match (fall, fwd) {
        (false, true) => pose(m, t, (6, 0xFFFD), L::STATE_JUMP, L::POSE_SHOOT_FWD[0]),
        (true, true) => pose(m, t, (0, 0), L::STATE_FALL, L::POSE_SHOOT_FWD[1]),
        (true, false) => pose(m, t, (0, 7), L::STATE_FALL, L::POSE_SHOOT[1]),
        (false, false) => {
            pose(m, t, (0, 2), L::STATE_JUMP, L::POSE_SHOOT[0]);
            pistol_attr(m, t);
        }
    }
    m.spend(if fwd { BRA } else { 0 } + if fall { 0 } else { BRA });
    arm_mode(m, t, if fwd { 2 } else { 0 }, true);
}

/// Pose of a shot, jumping or falling.
fn shot_pose(m: &mut impl Memory, t: u32, jump: (u16, u16), fall: (u16, u16), scripts: [u32; 2]) {
    if falling(m, t) {
        pose(m, t, fall, L::STATE_FALL, scripts[1]);
    } else {
        pose(m, t, jump, L::STATE_JUMP, scripts[0]);
        m.spend(BRA);
    }
}

/// End of [`air_action_select`]: arm mode and, if firing, its bit.
fn arm_mode(m: &mut impl Memory, t: u32, mode: u16, firing: bool) {
    m.write_u16(t + L::MODE, mode);
    m.spend(12);
    if firing {
        set_bits(m, t + L::STATUS, L::ARM_FIRING, true);
    }
    m.spend(BRA + RTS);
}

/// Common end in the air: if they leave the screen at the bottom, they fall
/// into the void; then, publishing the state. Original:
/// `Player_Air_Tail_036c3a`.
pub fn air_tail(m: &mut impl Machine, t: u32) {
    let in_air = m.read_u8(t + L::AIR) & L::IN_AIR != 0;
    m.spend(16);
    if !branch(m, !in_air) {
        pit_check(m, t);
        m.spend(BRA);
    }
    m.spend(JSR);
    publish_state(m, t);
    m.spend(RTS);
}

// --- Coming down by parachute --------------------------------------------

/// Starts coming down by parachute (creates the parachute, state 4, the
/// animation and a slow fall speed). Original: `Player_SpawnParachute_033956`.
pub fn parachute(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + JSR);
    let p = super::tasks::spawn(m, L::PARACHUTE_TASK, t);
    m.spend(JSR);
    super::anim::copy_sprite_pos(m, t, p);
    restart_pose(m, t, (0, 0), L::STATE_PARACHUTE, L::PARACHUTE_SCRIPT);
    m.spend(12 + 16 + 16);
    m.write_u16(t + L::VEL_Y, L::PARACHUTE_VEL_Y);
    m.write_u32(t + L::HITBOX_CB, L::NO_HITBOX);
    set_handler(m, t, L::PARACHUTE_RUN);
    parachute_run(m)
}

/// Every frame on the way down: slows the fall, lands on touching ground (or on
/// reaching `PARACHUTE_FLOOR_Y`), jumps if asked, and the common end. Original:
/// `$0339AA`.
pub fn parachute_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    set_bits(m, t + L::FLAGS_13, L::FRESH, true);
    set_bits(m, t + L::AIR, L::IN_AIR, true);
    m.spend(JSR);
    player::frame_common(m, t);
    m.spend(JSR);
    landing_sound(m, t);
    m.spend(12);
    clamp_field(m, t + L::VEL_Y, L::PARACHUTE_MAX_VEL);
    let row = m.regs().d[4] as u16;
    m.spend(JSR);
    let landed = motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row));
    if !branch(m, !landed) {
        set_handler(m, t, L::PARACHUTE_LANDED);
        set_bits(m, t + L::AIR, L::IN_AIR, false);
    }
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | L::ATTR_AIR);
    m.spend(12 + 4 + 8 + 8 + 4 + 12 + JSR);
    player::anim_done(m, t);
    m.spend(JSR);
    let jump = controls::jump_held(m, Entity::from_raw(t));
    if !branch(m, jump.is_none()) {
        set_handler(m, t, L::PARACHUTE_DROP);
    }
    let high = (m.read_u16(t + L::Y) as i16) > L::PARACHUTE_FLOOR_Y;
    m.spend(16);
    if !branch(m, high) {
        set_handler(m, t, L::PARACHUTE_DROP);
    }
    pit_check(m, t);
    m.spend(JSR);
    death_check(m, t);
    m.spend(RTS);
    Flow::Return
}

/// If the soldier has just touched ground, the bump of their weapon sounds.
/// Original: `$032D32` (C = it sounded).
pub fn landing_sound(m: &mut impl Machine, t: u32) -> bool {
    let landed = m.read_u8(t + L::STATUS) & L::LANDED != 0;
    m.spend(16);
    let landed = !branch(m, !landed);
    if landed {
        set_bits(m, t + L::STATUS, L::LANDED, false);
        let w = u32::from(m.read_u8(t + L::WEAPON));
        let code = m.read_u16(L::LANDING_SOUNDS + w * 2);
        m.spend(4 + 12 + 8 + 16 + 14 + 8);
        if !branch(m, code == 0xFFFF) {
            m.spend(JSR);
            super::sound::play(m, code);
        }
    }
    m.spend(20 + RTS);
    landed
}

/// If the player has died, goes to the death state (in the air or on the
/// ground) and, unless drowned, the scream sounds. Original:
/// `PlayerRoute_PublishState_033522`.
pub fn publish_state(m: &mut impl Machine, t: u32) {
    m.spend(JSR);
    let dead = death_check(m, t);
    if branch(m, !dead) {
        m.spend(RTS);
        return;
    }
    let r = m.regs();
    m.spend(JSR);
    let in_air = collision::probe_floor(m, t, (r.d[3] as u16, r.d[4] as u16)).in_air;
    set_handler(m, t, if in_air { L::DEATH_AIR } else { L::DEATH_GROUND });
    if !branch(m, in_air) {
        m.spend(BRA);
    }
    let drowned = m.read_u8(t + L::DEATH_KIND) == L::DEATH_DROWN;
    m.spend(16);
    if !branch(m, drowned) {
        let p2 = t != L::P1;
        m.spend(6);
        branch(m, p2);
        m.spend(4 + JSR);
        sound::play(m, L::DEATH_SOUNDS[usize::from(p2)]);
        if !p2 {
            m.spend(BRA);
        }
    }
    m.spend(RTS);
}

/// Dead? With the debug immortal mode, never. Original: `$0334A2` (C = dead).
pub fn death_check(m: &mut impl Memory, t: u32) -> bool {
    let immortal = m.read_u8(L::DEBUG) & L::DEBUG_IMMORTAL != 0;
    m.spend(20);
    if !branch(m, !immortal) {
        set_bits(m, t + L::FLAGS_13, L::DROWNED | L::DEAD, false);
        m.write_u16(t + L::FIELD_66, 1);
        m.spend(12 + 20 + RTS);
        return false;
    }
    death_gate(m, t)
}

/// Out of time, they die; in the water scene, above a certain height, the water
/// drowns them. Returns whether they are dead. Original:
/// `Player_DeathGate_0334c6`.
pub fn death_gate(m: &mut impl Memory, t: u32) -> bool {
    let time = m.read_u16(L::RANK_TIMER) != 0;
    m.spend(16);
    if !branch(m, time) {
        set_bits(m, t + L::FLAGS_13, L::DEAD, true);
        m.write_u16(t + L::FIELD_66, 0);
        m.spend(12);
    }
    let water = m.read_u8(L::SCENE) == L::WATER_SCENE;
    m.spend(20);
    if !branch(m, !water) {
        let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
        m.spend(12 + 12 + 8);
        if !branch(m, (y as i16) >= L::WATER_Y) {
            m.spend(JSR);
            let raw = collision::lookup_tile(m, t, x, y).raw;
            m.spend(8);
            if !branch(m, raw != L::WATER_TILE) {
                set_bits(m, t + L::FLAGS_13, L::DROWNED | L::DEAD, true);
                m.write_u16(t + L::FIELD_66, 0);
                m.write_u8(t + L::DEATH_KIND, L::DEATH_DROWN);
                m.spend(12 + 4 + 12);
            }
        }
    }
    m.spend(JMP_ABS);
    super::fort::dead(m, t)
}

fn ring_entry(i: u16) -> u32 {
    L::RINGS + L::RING_ENTRIES + u32::from(i)
}

/// Step to the next entry, with its time.
fn ring_step(m: &mut impl Memory, i: u16) -> u16 {
    m.spend(4 + 8);
    if !branch(m, i + L::RING_LEN < L::RING_SIZE) {
        m.spend(4);
    }
    ring_next(i)
}

/// Is this the entry where the search ends?
fn ring_end(m: &mut impl Memory, i: u16, end: u16) -> bool {
    m.spend(12);
    branch(m, i == end)
}

/// Player number of `t` (2 if it is not one), marked on the grabbed ring.
fn ring_owner(m: &mut impl Memory, t: u32) -> u8 {
    m.spend(4);
    for (k, p) in L::PLAYERS.into_iter().enumerate() {
        m.spend(6);
        if branch(m, t == p) {
            return k as u8;
        }
        m.spend(4);
    }
    2
}

/// Counts the entry added at `tail`, if it fits.
fn ring_commit(m: &mut impl Memory, tail: u16) {
    let n = m.read_u16(L::RINGS + L::RING_COUNT);
    m.spend(16);
    if !branch(m, n >= L::RING_MAX) {
        m.spend(12);
        let next = ring_step(m, tail);
        m.write_u16(L::RINGS + L::RING_TAIL, next);
        m.write_u16(L::RINGS + L::RING_COUNT, n + 1);
        m.spend(12 + 12);
    }
}

/// Records ring `id` among the grabbed ones in `who`'s name; if it was not
/// there, adds it with owner `new`.
fn ring_take(m: &mut impl Memory, id: u8, who: u8, new: u8) {
    let tail = m.read_u16(L::RINGS + L::RING_TAIL);
    let mut i = m.read_u16(L::RINGS + L::RING_SPLIT);
    m.spend(12);
    while !ring_end(m, i, tail) {
        let e = ring_entry(i);
        let same = m.read_u8(e + 4) == id;
        m.spend(14);
        if !branch(m, !same) {
            m.write_u8(e + 5, who);
            m.spend(14 + 20 + RTS);
            return;
        }
        i = ring_step(m, i);
        m.spend(BRA);
    }
    let e = ring_entry(tail);
    m.write_u8(e + 4, id);
    m.write_u8(e + 5, new);
    m.spend(14 + 14);
    ring_commit(m, tail);
    m.spend(20 + RTS);
}

fn ring_next(i: u16) -> u16 {
    let n = i + L::RING_LEN;
    if n >= L::RING_SIZE { 0 } else { n }
}

/// First free ring on offer (players see them all; the rest, only those with a
/// negative id): its id and whether it is in reach. Original: `$08F470` (C =
/// found, d2 = id or negative if far).
pub fn ring_near(m: &mut impl Memory, t: u32) -> Option<(u8, bool)> {
    m.spend(20 + 16 + 8);
    let player = L::PLAYERS.iter().any(|&p| {
        m.spend(6);
        branch(m, t == p)
    });
    let split = m.read_u16(L::RINGS + L::RING_SPLIT);
    let mut i = m.read_u16(L::RINGS + L::RING_HEAD);
    while !ring_end(m, i, split) {
        let e = ring_entry(i);
        let id = m.read_u8(e + 4);
        let mine = player || {
            m.spend(14);
            !branch(m, (id as i8) >= 0)
        };
        if mine {
            let free = m.read_u8(e + 5) == L::RING_FREE;
            m.spend(18);
            if branch(m, free) {
                let dx = m.read_u16(t + L::X).wrapping_sub(m.read_u16(e)).wrapping_add(L::RING_REACH.0);
                let dy = m.read_u16(t + L::Y).wrapping_sub(m.read_u16(e + 2)).wrapping_add(L::RING_REACH.1);
                m.spend(18 + 8 + 12 + 4 + 12 + 12 + 4 + 8 + 8);
                let reach = !branch(m, dx >= 2 * L::RING_REACH.0) && {
                    m.spend(12 + 4 + 8 + 8);
                    !branch(m, dy >= 2 * L::RING_REACH.1)
                };
                m.spend(if reach { 8 } else { 0 } + 20 + RTS);
                return Some((id, reach));
            }
        }
        i = ring_step(m, i);
        m.spend(BRA);
    }
    m.spend(if player { 0 } else { BRA } + 20 + RTS);
    None
}

/// Grabs ring `id`: marks it as grabbed among those on offer and records it
/// (with who has it) among the grabbed ones. Original: `$08F520`.
pub fn take_ring(m: &mut impl Memory, t: u32, id: u8) -> bool {
    m.spend(20 + 16 + 8);
    let who = ring_owner(m, t);
    let split = m.read_u16(L::RINGS + L::RING_SPLIT);
    let mut i = m.read_u16(L::RINGS + L::RING_HEAD);
    loop {
        if ring_end(m, i, split) {
            m.spend(20 + RTS);
            return false;
        }
        let e = ring_entry(i);
        let same = m.read_u8(e + 4) == id;
        m.spend(14);
        if !branch(m, !same) {
            let free = m.read_u8(e + 5) == L::RING_FREE;
            m.spend(18);
            if branch(m, free) {
                m.write_u8(e + 5, L::RING_TAKEN);
                m.spend(14);
                break;
            }
        }
        i = ring_step(m, i);
        m.spend(BRA);
    }
    ring_take(m, id, who, who);
    true
}

/// New ring identifier (`$40`–`$7F`, rotating). Original:
/// `TargetRing_NewId_08f3a6` (in `d0`).
pub fn new_ring_id(m: &mut impl Memory) -> u8 {
    let v = (m.read_u8(L::RING_ID_COUNTER).wrapping_add(1) & 0x3F) + 0x40;
    m.write_u8(L::RING_ID_COUNTER, v);
    m.spend(16 + 4 + 8 + 8 + 16 + RTS);
    v
}

/// Offers `t`'s ring `id` at (`x`, `y`) for the next frame. Returns the owner
/// it had among those on offer (the original's `d4`; `None` if it was not
/// there, and then the original leaves `d4` as it came). If someone has it, the
/// new one comes out grabbed (`RING_TAKEN`); otherwise, free. If it was already
/// among the new ones: with an owner it is left alone; without one it is moved
/// and given that owner. Off screen it is not offered. Original:
/// `TargetRing_Register_08f3be`.
pub fn register_ring(m: &mut impl Memory, t: u32, x: u16, y: u16, id: u8) -> Option<u8> {
    let mut owner: Option<u8> = None;
    let mut state = L::RING_FREE;
    let split = m.read_u16(L::RINGS + L::RING_SPLIT);
    let mut i = m.read_u16(L::RINGS + L::RING_HEAD);
    m.spend(20 + 16 + 4 + 8);
    while !ring_end(m, i, split) {
        let e = ring_entry(i);
        let same = m.read_u8(e + 4) == id;
        m.spend(14);
        if !branch(m, !same) {
            let o = m.read_u8(e + 5);
            owner = Some(o);
            m.spend(14);
            if !branch(m, (o as i8) < 0) {
                state = L::RING_TAKEN;
                m.spend(4);
            }
        }
        i = ring_step(m, i);
        m.spend(BRA);
    }
    let off = m.read_u16(t + L::X).wrapping_sub(0x10) >= L::RING_VISIBLE_W;
    m.spend(12 + 8 + 8);
    if branch(m, off) {
        m.spend(RTS);
        return owner;
    }
    let tail = m.read_u16(L::RINGS + L::RING_TAIL);
    while !ring_end(m, i, tail) {
        let e = ring_entry(i);
        let same = m.read_u8(e + 4) == id;
        m.spend(14);
        if !branch(m, !same) {
            let taken = (m.read_u8(e + 5) as i8) >= 0;
            m.spend(14);
            if !branch(m, taken) {
                m.write_u16(e, x);
                m.write_u16(e + 2, y);
                // Raw `d4`: the owner found or what the caller brought.
                if let Some(o) = owner {
                    m.write_u8(e + 5, o);
                }
                m.spend(3 * 14);
            }
            m.spend(RTS);
            return owner;
        }
        i = ring_step(m, i);
        m.spend(BRA);
    }
    let e = ring_entry(tail);
    m.write_u16(e, x);
    m.write_u16(e + 2, y);
    m.write_u8(e + 4, id);
    m.write_u8(e + 5, state);
    m.spend(8 + 8 + 12 + 12 + 12);
    ring_commit(m, tail);
    m.spend(RTS);
    owner
}

/// Looks for ring `id` among those on offer with an owner (positive owner byte)
/// and records it among the grabbed ones in `t`'s name; if it was not there,
/// adds it as grabbed (`$FF`, not with the owner: quirk of the original).
/// Returns its position. Original: `TargetRing_ClaimByKey_08f5dc` (C).
pub fn claim_ring(m: &mut impl Memory, t: u32, id: u8) -> Option<(u16, u16)> {
    let split = m.read_u16(L::RINGS + L::RING_SPLIT);
    let mut i = m.read_u16(L::RINGS + L::RING_HEAD);
    m.spend(20 + 16 + 8);
    let pos = loop {
        if ring_end(m, i, split) {
            m.spend(20 + RTS);
            return None;
        }
        let e = ring_entry(i);
        let same = m.read_u8(e + 4) == id;
        m.spend(14);
        if !branch(m, !same) {
            let owned = (m.read_u8(e + 5) as i8) >= 0;
            m.spend(14);
            if branch(m, owned) {
                break (m.read_u16(e), m.read_u16(e + 2));
            }
        }
        i = ring_step(m, i);
        m.spend(BRA);
    };
    m.spend(4 + 14 + 14);
    let who = ring_owner(m, t);
    ring_take(m, id, who, L::RING_TAKEN);
    Some(pos)
}

/// Hanging from the ring: arm free, facing right, its hit box and pose, still,
/// and the loop. Original: `Player_HangRing_036638`.
pub fn hang_ring(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    clear_arm(m, t);
    set_bits(m, t + L::FACING, L::FACING_LEFT, false);
    m.write_u32(t + L::HITBOX_CB, L::HANG_HITBOX);
    m.spend(16 + 16);
    restart_pose(m, t, L::HANG_OFFSET, L::STATE_HANG, L::HANG_SCRIPT);
    m.spend(4 * 12);
    for a in [L::VEL_X, L::ACC_X, L::VEL_Y, L::ACC_Y] {
        m.write_u16(t + a, 0);
    }
    set_handler(m, t, L::HANG_LOOP);
    hang_ring_loop(m)
}

fn let_go(m: &mut impl Memory, t: u32, h: u32) {
    set_handler(m, t, h);
    m.spend(16 + 12);
    let y = m.read_u16(t + L::Y).wrapping_add(L::HANG_DROP_DY);
    m.write_u16(t + L::Y, y);
    m.write_u8(t + L::HANG_INVULN, L::HANG_INVULN_FRAMES);
}

/// Loop: follows the ring (if it is gone, jumps); B lets go. Original:
/// `Player_HangRing_036638+$66`.
pub fn hang_ring_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    player::frame_common_no_prio(m, t);
    m.spend(JSR);
    super::platforms::move_with_scene(m, t);
    let id = m.read_u8(t + L::RING_ID);
    m.spend(12 + JSR);
    let at = claim_ring(m, t, id);
    branch(m, at.is_none());
    match at {
        Some((x, y)) => {
            m.write_u16(t + L::X, x);
            m.write_u16(t + L::Y, y);
            m.spend(12 + 12 + BRA);
        }
        None => let_go(m, t, L::HANG_JUMP),
    }
    m.spend(JSR);
    player::anim_done(m, t);
    let b = button(m, Entity::from_raw(t), Buttons::B, Edge::Pressed);
    if !branch(m, !b) {
        let_go(m, t, L::HANG_JUMP_OFF);
        m.spend(BRA);
    }
    m.spend(JSR);
    publish_state(m, t);
    m.spend(RTS);
    Flow::Return
}

/// Jump: resets the arm, jump pose (running or standing; aiming down, another),
/// upward speed, jump gravity, the long jump counter, air hit box and the wait.
/// Original: `Player_JumpStart_036914`.
pub fn jump_start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    clear_arm(m, t);
    m.write_u32(t + L::HIT_HANDLER, L::HIT_ROUTINE);
    let running = m.read_u16(t + L::VEL_X) != 0;
    m.spend(16 + 12);
    let (state, script) = if !branch(m, !running) {
        m.spend(BRA);
        (L::STATE_JUMP, L::JUMP_RUN_SCRIPT)
    } else {
        (L::STATE_FALL, L::KNOCK_SCRIPT)
    };
    restart_pose(m, t, (0, 0), state, script);
    m.spend(JSR);
    player::dir_nibble(m, t);
    let down = m.read_u8(t + L::AIM) == L::AIM_DOWN;
    m.spend(16);
    if !branch(m, !down) {
        set_attr_bit0(m, t, false);
        m.write_u16(t + L::MODE, L::MODE_DOWN);
        m.spend(12);
        if falling(m, t) {
            restart_pose(m, t, (0, 7), L::STATE_FALL, L::FALL_DOWN_SCRIPT);
        } else {
            restart_pose(m, t, (2, 2), L::STATE_JUMP, L::JUMP_DOWN_SCRIPT);
            m.spend(BRA);
        }
    }
    m.write_u16(t + L::VEL_Y, L::JUMP_VEL);
    m.write_u16(t + L::ACC_Y, L::JUMP_GRAVITY);
    m.write_u8(t + L::JUMP_TIMER, L::JUMP_TIMER_FRAMES);
    m.write_u32(t + L::HITBOX_CB, L::HITBOX_AIR);
    m.spend(12 + 12 + 12 + 16 + 16);
    set_handler(m, t, L::JUMP_WAIT);
    jump_wait(m)
}

/// On hitting a wall while getting off the Slug with the weapon empty, drops it
/// (back to the pistol); then jumps. Original:
/// `Player_JumpDropEmptyWeapon_0368e0`.
pub fn drop_empty_weapon(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let ammo = m.read_u16(t + L::AMMO) != 0;
    m.spend(16);
    let empty = !branch(m, ammo) && {
        let pistol = m.read_u8(t + L::WEAPON) == 0;
        m.spend(16);
        !branch(m, pistol)
    };
    if empty {
        m.spend(16 + JSR);
        let w = tasks::spawn(m, L::DROPPED_WEAPON, t);
        m.spend(JSR);
        anim::copy_sprite_pos(m, t, w);
        m.spend(12 + 12);
        m.write_u8(t + L::WEAPON, 0);
        m.write_u16(t + L::AMMO, L::PISTOL_AMMO);
    }
    m.spend(BRA);
    jump_start(m)
}

fn restart_pose(m: &mut impl Memory, t: u32, off: (u16, u16), state: u8, script: u32) {
    pose(m, t, off, state, script);
    m.spend(12 + 20 + JSR);
    m.write_u8(t + L::BYTE_21, 0xFF);
    anim::start(m, t, script);
}

/// Wait of the jump: if B is still held on frame 4, long jump; if the counter
/// reaches 0, short jump (a quarter of the speed). Every frame, too, the jump
/// in the air. Original: `Player_JumpStart_036914__L036a36`.
pub fn jump_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let n = m.read_u8(t + L::JUMP_TIMER).wrapping_sub(1);
    m.write_u8(t + L::JUMP_TIMER, n);
    m.spend(16 + 16);
    if !branch(m, n != L::JUMP_HOLD_FRAME) {
        let b = button(m, Entity::from_raw(t), Buttons::B, Edge::Held);
        if !branch(m, !b) {
            set_handler(m, t, L::JUMP_AIR);
        }
    }
    m.spend(16);
    if !branch(m, n != 0) {
        m.spend(12 + 10 + 12);
        let vy = m.read_u16(t + L::VEL_Y) as i16 >> 2;
        m.write_u16(t + L::VEL_Y, vy as u16);
        set_handler(m, t, L::JUMP_AIR);
    }
    jump_air(m)
}

/// One frame of the jump: horizontal control (pressing A or C turns), slowing,
/// limits, movement with fall and landing, animation, and on the way down
/// getting on the Slug, ring or wall; otherwise, the action in the air. With
/// debug mode `DEBUG_FREEZE` they do not move. Original:
/// `Player_JumpAir_036a70`.
pub fn jump_air(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    steer(m, t);
    m.spend(12 + 4);
    clamp_field(m, t + L::VEL_X, L::MAX_VEL_X);
    clamp_fall(m, t, L::MAX_JUMP_VEL_Y);
    m.spend(JSR);
    player::frame_common_no_prio(m, t);
    set_bits(m, t + L::AIR, L::IN_AIR, true);
    set_bits(m, t + L::AIR, L::DESCENDING, false);
    let frozen = m.read_u8(L::DEBUG) & L::DEBUG_FREEZE != 0;
    let saved = [L::ACC_Y, L::VEL_X, L::VEL_Y].map(|f| m.read_u16(t + f));
    m.spend(20);
    if !branch(m, !frozen) {
        m.spend(3 * (12 + 20) + 3 * 12);
        for f in [L::VEL_X, L::VEL_Y, L::ACC_Y] {
            m.write_u16(t + f, 0);
        }
    }
    let row = m.regs().d[4] as u16;
    m.spend(JSR);
    let landed = motion::on_entity_pos(m, t, |m| motion::move_fall(m, t, row));
    if !branch(m, !landed) {
        set_handler(m, t, L::LAND);
        set_bits(m, t + L::AIR, L::IN_AIR | L::DESCENDING, false);
    }
    m.spend(JSR);
    let done = player::anim_done(m, t);
    if !branch(m, !done) {
        set_bits(m, t + L::STATUS, L::ARM_FIRING, false);
    }
    m.spend(JSR);
    anim_state(m, t);
    m.spend(20);
    if !branch(m, !frozen) {
        m.spend(3 * (20 + 12));
        for (f, v) in [L::ACC_Y, L::VEL_X, L::VEL_Y].into_iter().zip(saved) {
            m.write_u16(t + f, v);
        }
    }
    let rising = (m.read_u16(t + L::VEL_Y) as i16) > 0;
    m.spend(12);
    if branch(m, rising) || !descend_checks(m, t) {
        m.spend(JSR);
        air_action_select(m, t);
    }
    air_tail(m, t);
    Flow::Return
}

/// Touches ground with the parachute: player indicator, invulnerable for a
/// while, and lands. Original: `Player_Idle_033d64+$128` (`$033E8C`).
pub fn parachute_landed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    spawn_marker(m, t);
    m.spend(12 + 12 + JMP_ABS);
    for f in L::SPAWN_SHIELD {
        m.write_u8(t + f, L::SPAWN_SHIELD_TIME);
    }
    super::player_ground::land(m)
}

// --- Free fall on appearing ----------------------------------------------

/// Appears falling (without a parachute): creates the player indicator above
/// and falls with air control, invulnerable while it lasts. Original:
/// `Player_SpawnFreeFall_036c8c`.
pub fn free_fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    spawn_marker(m, t);
    m.spend(12 + 12);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::ACC_X, 0);
    clear_arm(m, t);
    m.write_u32(t + L::HIT_HANDLER, L::HIT_ROUTINE);
    m.spend(16);
    restart_pose(m, t, (0, 0), L::STATE_FALL, L::KNOCK_SCRIPT);
    m.spend(12 + 16 + 16 + 12 + 12);
    m.write_u16(t + L::ACC_Y, L::KNOCK_GRAVITY);
    m.write_u32(t + L::HITBOX_CB, L::NO_HITBOX);
    for w in L::FREE_FALL_SHIELD {
        m.write_u8(t + w, 0);
    }
    set_handler(m, t, L::FREE_FALL_RUN);
    free_fall_run(m)
}

/// Every frame of the fall: renews the invulnerability and falls; on touching
/// ground (or sliding down a wall) leaves it on a while longer. Original:
/// `$036D20`.
pub fn free_fall_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    for w in L::FREE_FALL_SHIELD {
        let v = m.read_u8(t + w);
        m.write_u8(t + w, v | L::FREE_FALL_SHIELD_BITS);
    }
    m.spend(16 + 16);
    set_bits(m, t + L::FLAGS_13, L::FRESH, true);
    m.spend(JSR);
    fall_physics(m);
    let h = m.read_u32(t + T::HANDLER);
    for end in [L::LAND, L::WALL_DROP] {
        m.spend(16 + 14);
        if !branch(m, h != end) {
            m.spend(12 + 12);
            for w in L::FREE_FALL_SHIELD {
                m.write_u8(t + w, L::FREE_FALL_LANDED);
            }
        }
    }
    m.spend(RTS);
    Flow::Return
}

// --- Jump on getting off the Slug ----------------------------------------

/// Thrown off the Slug (when it is destroyed or on getting off): fall pose,
/// upward push, X speed by the held direction and the hit's box. Original:
/// `Player_SlugJumpOff_036796`.
pub fn slug_jump_off(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    set_bits(m, t + L::STATUS, L::RIDING, false);
    clear_arm(m, t);
    m.write_u32(t + L::HIT_HANDLER, L::HIT_ROUTINE);
    m.spend(16);
    restart_pose(m, t, (0, 0), L::STATE_FALL, L::JUMP_OFF_SCRIPT);
    m.write_u16(t + L::VEL_Y, L::JUMP_OFF_VEL);
    m.write_u16(t + L::ACC_Y, L::JUMP_OFF_GRAVITY);
    m.write_u32(t + L::HITBOX_CB, L::HITBOX_KNOCK);
    m.spend(12 + 12 + 16 + 16 + JSR);
    let h = u32::from(input::horizontal_held(m, Entity::from_raw(t)));
    let vx = m.read_u16(L::JUMP_OFF_VEL_X + h * 2);
    m.write_u16(t + L::VEL_X, vx);
    m.spend(16 + 8 + 14 + 12);
    set_handler(m, t, L::JUMP_OFF_AIR);
    slug_jump_off_air(m)
}

/// Flight after getting off: control with the direction, limits, fall with
/// landing, wall on the way down, animation and falling into the void.
/// Original: `$036814`.
pub fn slug_jump_off_air(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    let h = u32::from(input::horizontal_held(m, Entity::from_raw(t)));
    let acc = m.read_u16(L::JUMP_OFF_ACC_X + h * 2);
    m.write_u16(t + L::ACC_X, acc);
    m.spend(8 + 16 + 22 + 12);
    clamp_field(m, t + L::VEL_X, L::JUMP_OFF_MAX_VX);
    clamp_fall(m, t, L::MAX_JUMP_VEL_Y);
    m.spend(JSR);
    player::frame_common_no_prio(m, t);
    set_bits(m, t + L::AIR, L::IN_AIR, true);
    let row = m.regs().d[4] as u16;
    m.spend(JSR);
    let landed = motion::on_entity_pos(m, t, |m| motion::move_fall(m, t, row));
    if !branch(m, !landed) {
        set_handler(m, t, L::LAND_INVULN);
        set_bits(m, t + L::AIR, L::IN_AIR, false);
    }
    let rising = (m.read_u16(t + L::VEL_Y) as i16) > 0;
    m.spend(12);
    if !branch(m, rising) && wall_ahead(m, t) {
        set_handler(m, t, L::WALL_DROP);
    }
    m.spend(JSR);
    player::anim_done(m, t);
    let in_air = m.read_u8(t + L::AIR) & L::IN_AIR != 0;
    m.spend(16);
    if !branch(m, !in_air) {
        pit_check(m, t);
    }
    m.spend(JSR);
    publish_state(m, t);
    m.spend(RTS);
    Flow::Return
}

// --- Fall on entering the scene ------------------------------------------

/// The player enters the scene falling from above. Original:
/// `Player_SpawnFall_0337a8`.
pub fn spawn_fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let y = m.read_u16(t + L::Y).wrapping_add(L::SPAWN_DY);
    m.write_u16(t + L::Y, y);
    m.spend(12 + 12 + 20 + 28 + 12 + 20 + JSR);
    m.write_u8(t + L::STATE, L::STATE_SPAWN);
    let pose = m.read_u32(L::SPAWN_SCRIPT - 4);
    m.write_u32(t + L::POSE, pose);
    m.write_u8(t + L::BYTE_21, 0xFF);
    anim::start(m, t, L::SPAWN_SCRIPT);
    m.write_u16(t + L::VEL_Y, L::SPAWN_VEL_Y);
    m.write_u32(t + L::HITBOX_CB, L::NO_HITBOX);
    m.spend(12 + 16 + 16);
    set_bits(m, t + L::FLAGS_5B, L::ACTIVE_5B, true);
    set_handler(m, t, L::SPAWN_RUN);
    spawn_fall_run(m)
}

/// Falls two steps per frame until touching ground. Original:
/// `Player_SpawnFall_0337a8+$42`.
pub fn spawn_fall_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    set_bits(m, t + L::FLAGS_13, L::FRESH, true);
    set_bits(m, t + L::AIR, L::IN_AIR, true);
    m.spend(JSR);
    player::frame_common(m, t);
    m.spend(JSR);
    landing_sound(m, t);
    set_handler(m, t, L::SPAWN_LAND);
    set_bits(m, t + L::AIR, L::IN_AIR, false);
    let landed = (0..2).any(|_| {
        let c = land(m, t);
        branch(m, c)
    });
    if !landed {
        set_handler(m, t, L::SPAWN_LAND_B);
        set_bits(m, t + L::AIR, L::IN_AIR, true);
    }
    m.spend(JSR);
    player::anim_done(m, t);
    pit_check(m, t);
    m.spend(JSR);
    death_check(m, t);
    m.spend(RTS);
    Flow::Return
}

/// Landed? (`$027BC8`).
fn land(m: &mut impl Machine, t: u32) -> bool {
    m.spend(JSR);
    let row = m.regs().d[4] as u16;
    motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row))
}

/// Has touched ground: finishes the animation and stands up (with a while of
/// invulnerability and their indicator). Original: `Player_SpawnLand_03386e`.
pub fn spawn_land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.write_u16(t + L::OFFSET_X, 0);
    m.write_u16(t + L::OFFSET_Y, 0);
    m.spend(12 + 12 + 16 + 12 + 12);
    set_bits(m, t + L::FLAGS_5B, L::ACTIVE_5B, true);
    m.write_u32(t + L::HIT_HANDLER, L::HIT_ROUTINE);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::ACC_X, 0);
    set_handler(m, t, L::SPAWN_LAND_RUN);
    spawn_land_run(m)
}

/// Original: `Player_SpawnLand_03386e+$28`.
pub fn spawn_land_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    player::frame_common(m, t);
    m.spend(JSR);
    landing_sound(m, t);
    m.spend(JSR);
    super::player_ground::move_ground(m, t);
    m.spend(JSR);
    let done = player::anim_done(m, t);
    if !branch(m, !done) {
        set_handler(m, t, L::STAND);
        spawn_marker(m, t);
        m.spend(12 + 12);
        for f in L::SPAWN_SHIELD {
            m.write_u8(t + f, L::SPAWN_SHIELD_TIME);
        }
    }
    let r = m.regs();
    m.spend(JSR);
    let floor = collision::probe_floor(m, t, (r.d[3] as u16, r.d[4] as u16));
    let mut r = m.regs();
    r.d[3] = (r.d[3] & 0xFFFF_0000) | u32::from(floor.at.0);
    r.d[4] = (r.d[4] & 0xFFFF_0000) | u32::from(floor.at.1);
    m.set_regs(r);
    if !branch(m, !floor.in_air) {
        set_handler(m, t, L::FREE_FALL);
    }
    m.spend(JSR);
    publish_state(m, t);
    m.spend(RTS);
    Flow::Return
}

/// Has not touched ground at the end of the fall: stops and, when the animation
/// ends, falls freely. Original: `Player_SpawnLandB_0338fa`.
pub fn spawn_land_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.write_u16(t + L::OFFSET_X, 0);
    m.write_u16(t + L::OFFSET_Y, 0);
    m.spend(12 + 12 + 16 + 4 * 12);
    set_bits(m, t + L::FLAGS_5B, L::ACTIVE_5B, true);
    m.write_u32(t + L::HIT_HANDLER, L::HIT_ROUTINE);
    for f in [L::VEL_X, L::VEL_Y, L::ACC_X, L::ACC_Y] {
        m.write_u16(t + f, 0);
    }
    set_handler(m, t, L::SPAWN_LAND_B_RUN);
    spawn_land_b_run(m)
}

/// Original: `Player_SpawnLandB_0338fa+$30`.
pub fn spawn_land_b_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    set_bits(m, t + L::AIR, L::IN_AIR, true);
    m.spend(JSR);
    player::frame_common(m, t);
    m.spend(JSR);
    landing_sound(m, t);
    land(m, t);
    m.spend(JSR);
    let done = player::anim_done(m, t);
    if !branch(m, !done) {
        set_handler(m, t, L::FREE_FALL);
    }
    m.spend(JSR);
    publish_state(m, t);
    m.spend(RTS);
    Flow::Return
}

//! Hut occupant and the door. The occupant waits inside until a player comes
//! near (or the door is broken); then comes out, peeks and goes back in while
//! the door still stands. If the door breaks while outside, becomes a soldier.
//! The door opens when the occupant comes out and breaks with one hit, leaving
//! an explosion.
//!
//! Original: `HutOccupant_*` and `HutDoor_*` (`$05FA00`–`$05FD5A`,
//! `asm/props/late_props_turrets_05e000.s`), with
//! `HutOccupant_PlayersNear_05fd08` and `Offworld_Box2C168E_05fd40`.

use super::{anim, fort, items, manual_icons, platforms, soldier, sound, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{hut as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

/// Moves with the scene and animates; returns the script's C flag.
fn scene_step(m: &mut impl Machine, t: u32) -> bool {
    platforms::move_with_scene(m, t);
    anim::step(m, t)
}

/// Out of view with the hut's margins. Original: `Offworld_Box2C168E_05fd40` (C
/// = outside).
pub fn off_view(m: &mut impl Memory, t: u32) -> bool {
    m.spend(72);
    let out = items::out_of_view(m, t, Some(L::MARGINS));
    branch(m, !out);
    out
}

/// Some player is within `NEAR_DX` on the left (or on the right). Original:
/// `HutOccupant_PlayersNear_05fd08` (C = yes).
pub fn players_near(m: &mut impl Memory, t: u32) -> bool {
    m.spend(36);
    let x = m.read_u16(t + L::X);
    L::PLAYERS.iter().any(|&p| {
        m.spend(52);
        let near = (x.wrapping_sub(m.read_u16(p + L::X)) as i16) < L::NEAR_DX;
        branch(m, near)
    })
}

/// If hit, marks it (and with `stop_sound` cuts its sound).
fn mark_hit(m: &mut impl Memory, t: u32, stop_sound: bool) {
    m.spend(16);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, if stop_sound { 32 } else { 12 }) {
        m.write_u8(t + L::STATE, L::STATE_HIT);
        if stop_sound {
            sound::stop(m, L::SND_LOOP);
        }
    }
}

/// End of the occupant's states: death and, out of view, waits for the hut.
fn occupant_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(32 + 16);
    soldier::check_death(m, t);
    let go = off_view(m, t);
    when(m, t, go, L::OCC_WAIT);
    Flow::Return
}

fn door_gone(m: &mut impl Memory, t: u32) -> bool {
    m.read_u8(t + L::DOOR_GONE) == L::GONE
}

/// Setup of the occupant (and the door). Original: `HutOccupant_Init_05fa00`.
pub fn occupant(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(236);
    anim::alloc_entry(m, t, L::OCC_GFX);
    m.write_u8(t + L::SHRINK_Y, 0xFF);
    m.write_u8(t + L::SHRINK_X, 0xFF);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, a.wrapping_add(L::OCC_ATTR_UP));
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::DOOR_GONE, 0);
    m.write_u16(t + L::HP, L::HP_INIT);
    manual_icons::stop_motion(m, t);
    anim::start(m, t, L::S_OCC_IDLE);
    let d = tasks::spawn(m, L::DOOR, t);
    anim::copy_sprite_pos(m, t, d);
    set_handler(m, t, L::OCC_IDLE);
    Flow::Return
}

/// Inside: comes out if the door is broken or a player comes near. Original:
/// `HutOccupant_Idle_05fa56`.
pub fn occupant_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 16);
    scene_step(m, t);
    let go = door_gone(m, t);
    when(m, t, go, L::OCC_EMERGE);
    let go = players_near(m, t);
    when(m, t, go, L::OCC_EMERGE);
    mark_hit(m, t, false);
    occupant_tail(m, t)
}

/// Comes out of the hut. Original: `HutOccupant_Emerge_05faa6`.
pub fn occupant_emerge(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    manual_icons::stop_motion(m, t);
    anim::start(m, t, L::S_OCC_EMERGE);
    set_handler(m, t, L::OCC_EMERGE_LOOP);
    occupant_emerge_loop(m)
}

/// Once out tells the door; if there is no door left, becomes a soldier (with a
/// ground effect). Original: `HutOccupant_Emerge_05faa6+$18`.
pub fn occupant_emerge_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let done = scene_step(m, t);
    if taken(m, done, 56) {
        m.write_u8(t + L::STATE, L::STATE_OUT);
        set_handler(m, t, L::OCC_OUT);
        let gone = door_gone(m, t);
        if taken(m, gone, 84) {
            set_handler(m, t, L::SOLDIER);
            let c = tasks::spawn(m, L::GROUND_FX, t);
            anim::copy_sprite_pos(m, t, c);
        }
    }
    mark_hit(m, t, false);
    occupant_tail(m, t)
}

/// Outside, peeking; if the door breaks, comes out again (and becomes a
/// soldier). Original: `HutOccupant_Out_05fb24`.
pub fn occupant_out(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    manual_icons::stop_motion(m, t);
    anim::start(m, t, L::S_OCC_OUT);
    set_handler(m, t, L::OCC_OUT_LOOP);
    occupant_out_loop(m)
}

/// Original: `HutOccupant_Out_05fb24+$18`.
pub fn occupant_out_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene_step(m, t);
    let go = door_gone(m, t);
    when(m, t, go, L::OCC_EMERGE);
    mark_hit(m, t, true);
    occupant_tail(m, t)
}

/// Out of view: waits for the door to disappear before being removed. Original:
/// `HutOccupant_WaitParent_05fb88`.
pub fn occupant_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::OCC_WAIT_LOOP);
    occupant_wait_loop(m)
}

/// Original: `HutOccupant_WaitParent_05fb88+$6`.
pub fn occupant_wait_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let gone = door_gone(m, t);
    if taken(m, gone, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// End of the door's states: breaks with one hit and disappears out of view.
fn door_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16 + 16 + 16);
    let go = fort::hit_side(m, t).is_some();
    when(m, t, go, L::DOOR_BREAK);
    let go = off_view(m, t);
    when(m, t, go, L::DOOR_FREE);
    Flow::Return
}

/// Door setup. Original: `HutDoor_Init_05fba0`.
pub fn door(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(188);
    anim::alloc_entry(m, t, L::DOOR_GFX);
    m.write_u8(t + L::WAIT, 0);
    m.write_u8(t + L::SHRINK_Y, 0xFF);
    m.write_u8(t + L::SHRINK_X, 0xFF);
    m.write_u8(t + L::SCRIPT_FLAG, 0);
    m.write_u16(t + L::HP, L::HP_INIT);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, a.wrapping_sub(1));
    manual_icons::stop_motion(m, t);
    anim::start(m, t, L::S_DOOR);
    set_handler(m, t, L::DOOR_IDLE);
    Flow::Return
}

/// Closed; opens when the occupant comes out. Original: `HutDoor_Idle_05fbe6`.
pub fn door_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    scene_step(m, t);
    let o = owner(m, t);
    let go = m.read_u8(o + L::STATE) == L::STATE_OUT;
    when(m, t, go, L::DOOR_OPEN);
    door_tail(m, t)
}

/// Open. Original: `HutDoor_Open_05fc26`.
pub fn door_open(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_DOOR_OPEN);
    set_handler(m, t, L::DOOR_OPEN_LOOP);
    door_open_loop(m)
}

/// If the occupant is hit, lengthens the script's wait. Original:
/// `HutDoor_Open_05fc26+$12`.
pub fn door_open_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 16);
    platforms::move_with_scene(m, t);
    let o = owner(m, t);
    let hit = m.read_u8(o + L::STATE) == L::STATE_HIT;
    if taken(m, hit, 12) {
        m.write_u8(t + L::WAIT, L::WAIT_OPEN);
    }
    anim::step(m, t);
    door_tail(m, t)
}

/// Breaks: tells the occupant, sounds and, when the script ends, leaves an
/// explosion. Original: `HutDoor_Break_05fc78`.
pub fn door_break(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(132);
    sound::stop(m, L::SND_LOOP);
    let o = owner(m, t);
    m.write_u8(o + L::DOOR_GONE, L::GONE);
    sound::play(m, L::SND_BREAK);
    anim::start(m, t, L::S_DOOR_BREAK);
    set_handler(m, t, L::DOOR_BREAK_LOOP);
    door_break_loop(m)
}

/// Original: `HutDoor_Break_05fc78+$30`.
pub fn door_break_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16);
    let done = scene_step(m, t);
    if taken(m, done, 96) {
        let (c, _) = tasks::spawn_last(m, L::EXPLOSION, t);
        anim::copy_sprite_pos(m, t, c);
        let x = m.read_u16(c + L::X);
        m.write_u16(c + L::X, x.wrapping_sub(L::BREAK_DX));
        set_handler(m, t, L::DOOR_FREE);
    }
    let go = off_view(m, t);
    when(m, t, go, L::DOOR_FREE);
    m.spend(16);
    Flow::Return
}

/// Disappears telling the occupant. Original: `HutDoor_Free_05fce6`.
pub fn door_free(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76 + 8);
    sound::stop(m, L::SND_LOOP);
    let o = owner(m, t);
    m.write_u8(o + L::DOOR_GONE, L::GONE);
    set_handler(m, t, L::DOOR_FREE_LOOP);
    tasks::finish(m)
}

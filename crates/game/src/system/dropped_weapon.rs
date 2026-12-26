//! Weapon dropped by the player on losing it: thrown back and up; on touching
//! ground leaves a small explosion, bounces blinking and disappears when it
//! falls again or leaves the screen.
//!
//! Original: `DroppedWeapon_Spawn_038be4`, `DroppedWeapon_Bounce_038c70` and
//! `DroppedWeapon_Free_038cee` (`asm/player/arm_weapon_fx_0388f0.s`).

use super::{anim, explosion, items, motion, player_death, slug, tasks};
use crate::cycles::branch;
use crate::layout::{dropped_weapon as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Has it touched ground? (`$027BC8`, with the row the original leaves in
/// `d4`).
fn land(m: &mut impl Machine, t: u32) -> bool {
    let row = m.regs().d[4] as u16;
    motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row))
}

/// Launch with X speed `vx` (forwards), Y `vy` and gravity `ay`.
fn throw(m: &mut impl Memory, t: u32, vx: u16, vy: u16, ay: u16) {
    player_death::set_vx_facing(m, t, vx);
    m.write_u16(t + L::VEL_Y, vy);
    m.write_u16(t + L::ACC_Y, ay);
    m.write_u16(t + L::ACC_X, 0);
}

/// Setup: the graphic depends on the owner's weapon. Original:
/// `DroppedWeapon_Spawn_038be4`.
pub fn spawn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let owner = m.read_u32(t + T::OWNER);
    m.spend(32 + 180);
    let w = m.read_u8(owner + L::OWNER_WEAPON);
    let normal = branch(m, w != L::WEAPON_ALT);
    m.spend(if normal { 4 } else { 14 });
    let gfx = if normal { L::GFX.1 } else { L::GFX.0 };
    anim::alloc_entry(m, t, gfx);
    throw(m, t, L::SPAWN_VEL.0, L::SPAWN_VEL.1, L::SPAWN_ACC_Y);
    anim::start(m, t, L::SCRIPT);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | L::ATTR_SET);
    set_handler(m, t, L::FLY);
    fly(m)
}

/// Flight until it touches the ground. Original: `DroppedWeapon_Spawn_038be4+$5E`.
pub fn fly(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let down = land(m, t);
    if !branch(m, !down) {
        m.spend(28);
        set_handler(m, t, L::BOUNCE);
    }
    tail(m, t)
}

fn tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(36 + 16);
    anim::step(m, t);
    let gone = items::out_of_view_seen(m, t, None);
    if !branch(m, !gone) {
        m.spend(28);
        set_handler(m, t, L::FREE);
    }
    Flow::Return
}

/// Touches ground: small explosion in place, and bounce. Original:
/// `DroppedWeapon_Bounce_038c70`.
pub fn bounce(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(176);
    // The explosion appears at the destination, but is moved to where the
    // weapon is.
    let (e, _) = explosion::spawn_at_goal(m, t);
    let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    m.write_u16(e + L::X, x);
    m.write_u16(e + L::Y, y);
    throw(m, t, L::BOUNCE_VEL.0, L::BOUNCE_VEL.1, L::BOUNCE_ACC_Y);
    for f in L::BOUNCE_TIMERS {
        m.write_u8(t + f, L::BOUNCE_TIME);
    }
    set_handler(m, t, L::BOUNCE_RUN);
    bounce_run(m)
}

/// Blinking bounce until it falls again. Original:
/// `DroppedWeapon_Bounce_038c70+$44`.
pub fn bounce_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let b = m.read_u8(t + L::BLINK);
    m.write_u8(t + L::BLINK, b ^ L::BLINK_BIT);
    let f = m.read_u8(t + L::FLAGS_46);
    m.write_u8(t + L::FLAGS_46, f & !L::FLAG_46_CLEAR);
    let down = land(m, t);
    if !branch(m, !down) {
        m.spend(28);
        set_handler(m, t, L::FREE);
    }
    tail(m, t)
}

/// Goes down. Original: `DroppedWeapon_Free_038cee`.
pub fn free(m: &mut impl Machine) -> Flow {
    m.spend(8);
    tasks::finish(m)
}

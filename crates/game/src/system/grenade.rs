//! Player hand grenade: thrown in an arc, bounces once and explodes the second
//! time (or earlier on hitting something); on water or another blast it bursts
//! without an explosion. The explosion does damage for one frame and fades with
//! its animation.
//!
//! Original (task in the script area, `$28D6BC` … `$28D9DA`): throw `$28D876`
//! (also through `JmpAbsThunk_033346`), flight `$28D91E`, explosion `$28D6BC`,
//! burst `$28D706`, its two states `$28D74E` and `$28D76E`, and removal
//! `$28D794`.

use crate::cycles::{branch, BRA, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JMP_ABS, JSR, RTS};
use super::{anim, hits, motion, platforms, slug, sound, tasks, video};
use crate::entity::Entity;
use crate::layout::{grenade as L, task as T};
use crate::mem::{Machine, Memory};
use crate::player::controls;
use crate::Flow;

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a).wrapping_add(d);
    m.write_u16(a, v);
}

/// Horizontal speed in its facing. Original: `$05DCA4`.
fn set_vel_x(m: &mut impl Memory, t: u32, v: u16) {
    let left = m.read_u8(t + L::FACING) & L::FACING_LEFT != 0;
    m.spend(16 + if left { BN + 4 } else { BT } + 28);
    m.write_u16(t + L::VEL_X, if left { v.wrapping_neg() } else { v });
}

fn arc(m: &mut impl Memory, t: u32, vel: (u16, u16), gravity: u16) {
    set_vel_x(m, t, vel.0);
    m.write_u16(t + L::VEL_Y, vel.1);
    m.write_u16(t + L::ACC_Y, gravity);
    m.write_u16(t + L::ACC_X, 0);
}

/// Throw: arc, attributes and script, no hit box, flight attacks, graphics and
/// the launch height; then the flight. Original: `$28D876`.
pub fn throw(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(306);
    arc(m, t, L::THROW_VEL, L::THROW_GRAVITY);
    let f = m.read_u8(t + L::FLAGS_6B) | L::FLAGS_6B_BIT4;
    m.write_u8(t + L::FLAGS_6B, f);
    m.write_u16(t + L::ATTR, L::ATTR_THROWN);
    anim::start(m, t, L::SCRIPT);
    m.write_u32(t + L::HITBOX_CB, L::NONE);
    m.write_u32(t + L::ATTACKS, L::ATTACKS_FLY);
    slug::clear_flags13(m, t);
    slug::clear_flags13(m, t);
    for g in L::GFX {
        anim::alloc_entry(m, t, g);
    }
    let parent = m.read_u32(t + L::PARENT);
    if !branch(m, parent != L::POOL) {
        m.spend(26);
        add16(m, t + L::Y, L::RAISE);
    } else {
        m.spend(64);
        let x = m.read_u16(parent + L::X);
        m.write_u16(t + L::X, x);
        let y = m.read_u16(parent + L::Y).wrapping_add(L::RAISE);
        m.write_u16(t + L::START_Y, y);
        m.write_u16(t + L::Y, y);
    }
    m.spend(40);
    m.write_u16(t + L::BOUNCES, 0);
    m.write_u32(t + T::HANDLER, L::FLY);
    fly(m)
}

/// Flight: slows horizontally when falling fast, moves and bounces on the
/// ground (explodes the second time); animates, damages if armed, bursts, is
/// lost at the top or right and counts as a live grenade. Original: `$28D91E`.
pub fn fly(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let slow = m.read_u16(t + L::VEL_Y) as i16 >= L::DRAG_BELOW;
    m.spend(20);
    if !branch(m, slow) {
        m.spend(38);
        let vx = m.read_u16(t + L::VEL_X);
        m.write_u16(t + L::VEL_X, vx.wrapping_sub(((vx as i16) >> 4) as u16));
    }
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    let stop = m.read_u8(L::STOP_MODE) != 0;
    m.spend(20);
    let landed = if !branch(m, stop) {
        m.spend(JSR + BRA);
        motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at))
    } else {
        m.spend(JSR);
        motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, at.1))
    };
    if !branch(m, !landed) {
        let first = m.read_u16(t + L::BOUNCES) < 1;
        m.spend(16);
        if !branch(m, first) {
            m.spend(BRA);
            return explode(m);
        }
        m.spend(124);
        arc(m, t, L::BOUNCE_VEL, L::BOUNCE_GRAVITY);
        add16(m, t + L::Y, L::BOUNCE_DROP);
        add16(m, t + L::BOUNCES, 1);
        m.write_u32(t + T::HANDLER, L::FLY);
    }
    m.spend(JSR + 16);
    anim::step(m, t);
    let harmless = m.read_u8(t + L::ARMED) < 1;
    if !branch(m, harmless) {
        m.spend(JSR + 16);
        hits::run_attack_list(m, t);
        let hit = m.read_u8(t + L::FLAGS_13) & L::HIT != 0;
        if branch(m, hit) {
            return explode(m);
        }
    }
    let wet = m.read_u8(t + L::FLAGS_13) & L::BURST != 0;
    m.spend(16);
    if branch(m, wet) {
        return burst(m);
    }
    let low = (m.read_u16(t + L::Y) as i16) < L::MIN_Y;
    m.spend(16);
    let mut out = branch(m, low);
    if !out {
        let right = m.read_u16(t + L::X) >= L::MAX_X;
        m.spend(16);
        out = branch(m, right);
    }
    if out {
        m.spend(JMP_ABS);
        return tasks::finish(m);
    }
    // The count (`$032AFA`) goes here too; it does not count its own time.
    let grenade = Entity::from_raw(t);
    let own = if grenade.controller(m) == 1 { BN + 30 } else { BT + 20 };
    m.spend(JSR + RTS + 16 + own + 32);
    controls::count_live_grenade(m, grenade);
    Flow::Return
}

/// Turns into a blast: sound, new graphics, script, attacks and the explosion
/// state.
fn blast_with(m: &mut impl Machine, gfx: u16, script: u32, attacks: u32) -> Flow {
    let t = m.task_register();
    sound::play(m, L::SOUND);
    video::release_task_entries(m, t);
    anim::alloc_entry(m, t, gfx);
    anim::start(m, t, script);
    m.write_u32(t + L::ATTACKS, attacks);
    slug::clear_flags13(m, t);
    m.write_u32(t + T::HANDLER, L::BLAST);
    Flow::Return
}

/// Original: `$28D6BC`.
pub fn explode(m: &mut impl Machine) -> Flow {
    m.spend(184);
    blast_with(m, L::EXPLODE_GFX, L::EXPLODE_SCRIPT, L::EXPLODE_ATTACKS)
}

/// Burst without an explosion. Original: `$28D706`.
pub fn burst(m: &mut impl Machine) -> Flow {
    m.spend(30 + 160);
    blast_with(m, L::BURST_GFX, L::BURST_SCRIPT, L::BURST_ATTACKS)
}

/// First frame of the explosion: does damage, then fades. Original: `$28D74E`.
pub fn blast(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    m.write_u32(t + T::HANDLER, L::FADE);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    Flow::Return
}

/// Fades without damage until the script ends. Original: `$28D76E`.
pub fn fade(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    m.write_u32(t + L::ATTACKS, L::NONE);
    slug::clear_flags13(m, t);
    platforms::move_with_scene(m, t);
    if anim::step(m, t) {
        m.spend(BN + JMP_ABS);
        return tasks::finish(m);
    }
    m.spend(BT + RTS);
    Flow::Return
}

//! Rolling bomb: leaves its launcher attached to the enemy layer, rolls in its
//! facing accelerating, falls to the ground and follows the slopes with two
//! probes ahead (wall above = bounces the slope, ground ahead = flat); its pose
//! depends on whether it goes up or down. Bursts on a hit, on dying or on the
//! signal in `FLAGS3`; each hit makes it jump.
//!
//! Original: `SpriteMap_Roller_056670+$1D4` (`$056844`, code after the tables),
//! `Roller_Task_056870` and `Roller_Explode_056a0c`
//! (`asm/enemies/projectiles_grenade_mortar_055b96.s`).

use super::{anim, explosion, fort, hits, items, motion, slug, sound, tasks, turret, video};
use crate::cycles::{branch, taken};
use crate::layout::{roller as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a);
    m.write_u16(a, v.wrapping_add(d));
}

fn set_attr(m: &mut impl Memory, t: u32, attr: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_MASK) | L::ATTR_BITS);
}

fn right(m: &mut impl Memory, t: u32) -> bool {
    m.read_u8(t + L::FACING) & L::FACING_RIGHT != 0
}

/// Releases a bomb from `t` (attached to the enemy layer, at its place and with
/// its facing) and clears `t`'s pose. Returns the bomb. Original: `$056844`.
pub fn launch(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(166);
    let c = tasks::spawn(m, L::TASK, L::PARENT);
    for f in [L::X, L::Y] {
        let v = m.read_u16(t + f);
        m.write_u16(c + f, v);
    }
    let f = m.read_u8(t + L::FACING);
    m.write_u8(c + L::FACING, f);
    m.write_u16(t + L::POSE, 0);
    c
}

/// Setup: graphics, script, initial fall, health, boxes and attacks. Original:
/// `Roller_Task_056870`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(320);
    let f = m.read_u8(t + L::FLAGS_6B);
    m.write_u8(t + L::FLAGS_6B, f | L::FLAG_6B_4);
    set_attr(m, t, L::ATTR_INIT);
    anim::alloc_entry(m, t, L::GFX);
    anim::start(m, t, L::SCRIPT);
    m.write_u16(t + L::VEL_Y, L::VEL_Y_INIT);
    m.write_u16(t + L::ACC_Y, L::ACC_Y_INIT);
    m.write_u16(t + L::VEL_X, 0);
    add16(m, t + L::Y, L::DY);
    m.write_u16(t + L::HP, L::HP_INIT);
    m.write_u32(t + L::HITBOX, L::HITBOXES);
    m.write_u32(t + L::ATTACKS, L::ATTACK_LIST);
    slug::clear_flags13(m, t);
    slug::clear_flags13(m, t);
    m.write_u16(t + L::POSE, 0);
    set_handler(m, t, L::RUN);
    run(m)
}

/// Follows the slope: with a wall ahead (above), reverses the climb and climbs
/// no more; with ground ahead (below), goes flat. The vertical acceleration
/// moves 1/32 towards that goal.
fn follow_slope(m: &mut impl Memory, t: u32) {
    m.spend(12);
    let vx = m.read_u16(t + L::VEL_X);
    let target = if (vx as i16) < 0 { vx } else { vx.wrapping_neg() };
    taken(m, (vx as i16) >= 0, 4);
    m.spend(32);
    m.write_u16(t + L::TARGET_VY, target);
    let dx = if right(m, t) { L::PROBE_DX } else { L::PROBE_DX.wrapping_neg() };
    let east = right(m, t);
    taken(m, !east, 4);
    m.spend(84);
    let x = dx.wrapping_add(m.read_u16(t + L::X));
    let y = m.read_u16(t + L::Y);
    let wall = turret::kind_at(m, t, x, y.wrapping_sub(L::PROBE_DY)) != 0;
    if taken(m, wall, 12) {
        let rising = (m.read_u16(t + L::VEL_Y) as i16) < 0;
        if taken(m, rising, 12) {
            m.write_u16(t + L::VEL_Y, 0);
        }
        m.spend(22);
        let v = m.read_u16(t + L::TARGET_VY);
        m.write_u16(t + L::TARGET_VY, v.wrapping_neg());
    } else {
        m.spend(20);
        let floor = turret::kind_at(m, t, x, y) != 0;
        if taken(m, floor, 12) {
            m.write_u16(t + L::TARGET_VY, 0);
        }
    }
    m.spend(52);
    let d = m.read_u16(t + L::TARGET_VY).wrapping_sub(m.read_u16(t + L::VEL_Y));
    m.write_u16(t + L::ACC_Y, ((d as i16) >> 5) as u16);
}

/// Pose by the high byte of the vertical speed (with a margin of ±1): 0 = flat,
/// 1 = up, 2 = down.
fn pose(m: &mut impl Memory, t: u32) -> u16 {
    let hi = m.read_u8(t + L::VEL_Y).wrapping_add(1) & 0xFC;
    m.spend(36);
    if branch(m, hi == 0) {
        0
    } else if branch(m, hi & 0x80 != 0) {
        m.spend(12);
        2
    } else {
        m.spend(22);
        1
    }
}

/// Every frame: accelerates, moves (resting on touching ground), follows the
/// slope, animates, damages and bursts or jumps by the hits. Original:
/// `Roller_Task_056870+$72`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    let a = if right(m, t) { L::ACCEL } else { L::ACCEL.wrapping_neg() };
    let east = right(m, t);
    taken(m, !east, 4);
    m.spend(28);
    add16(m, t + L::VEL_X, a);
    let row = m.regs().d[4] as u16;
    let floor = motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row));
    if taken(m, floor, 50) {
        add16(m, t + L::Y, 1);
        m.write_u16(t + L::VEL_Y, 0);
        m.write_u16(t + L::ACC_Y, L::LAND_ACC_Y);
    } else {
        follow_slope(m, t);
    }
    let p = pose(m, t);
    m.write_u16(t + L::POSE, p);
    anim::step(m, t);
    m.spend(52);
    let out = items::out_of_view_seen(m, t, Some(L::MARGINS));
    if branch(m, out) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(32);
    hits::run_attack_list(m, t);
    let spent = m.read_u8(t + L::FLAGS2) & L::SPENT != 0;
    if branch(m, spent) {
        return explode(m);
    }
    m.spend(16);
    let dead = fort::dead(m, t);
    if branch(m, dead) {
        return explode(m);
    }
    m.spend(16);
    let blown = m.read_u8(t + L::FLAGS3) & L::BLOWN != 0;
    if branch(m, blown) {
        return explode(m);
    }
    m.spend(16);
    let go = fort::hit_side(m, t).is_some();
    if taken(m, go, 52) {
        sound::play(m, L::SND_HIT);
        let f = m.read_u8(t + L::FLAGS2);
        m.write_u8(t + L::FLAGS2, f & !L::HIT);
        add16(m, t + L::VEL_Y, L::HIT_PUSH);
    }
    m.spend(16);
    Flow::Return
}

/// Bursts: sounds, releases its sprites and becomes a fire explosion. Original:
/// `Roller_Explode_056a0c`.
pub fn explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    sound::play(m, L::SND_BLAST);
    video::release_task_entries(m, t);
    set_attr(m, t, L::BLAST_ATTR);
    // `Explosion_Fire_077f6a` (variant 5 of `layout::explosion::KINDS`).
    explosion::start(m, 5)
}

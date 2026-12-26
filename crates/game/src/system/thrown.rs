//! Thrown object: thrown off (horizontally or vertically, mirrored by the
//! variant and the thrower's side), slows towards a falling speed, damages with
//! its attack list and, on touching ground or hitting, goes to the landing
//! animation. While alive it counts as a shot of its player, and it is lost on
//! leaving the screen. It has a shadow that follows it with a delay. Original:
//! `Thrown_*` (`$09C234`–`$09C4B6`, `asm/props/items_score_crates_09a0bc.s`).

use super::{anim, hits, items, motion, slug, tasks, turret};
use crate::cycles::branch;
use crate::entity::Entity;
use crate::layout::{task as T, thrown as L};
use crate::mem::{Flow, Machine, Memory};
use crate::player::controls;

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn vertical(m: &mut impl Memory, t: u32) -> bool {
    m.read_u8(t + L::KIND) & L::KIND_VERTICAL != 0
}

fn neg16(m: &mut impl Memory, a: u32) {
    let v = m.read_u16(a);
    m.write_u16(a, v.wrapping_neg());
}

fn set_bit(m: &mut impl Memory, a: u32, b: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v | b);
}

/// Removed with its children (the shadow).
fn vanish(m: &mut impl Machine) -> Flow {
    m.spend(24);
    let t = m.task_register();
    tasks::kill_children(m, t);
    tasks::finish(m)
}

/// Probing movement with collision "E"; if it does not touch, a second pass
/// (with the cell left by the first). Returns whether it has touched ground.
fn probe_twice(m: &mut impl Machine, t: u32) -> bool {
    let r = m.regs();
    let mut at = (r.d[3] as u16, r.d[4] as u16);
    for pass in 0..2 {
        let mut next = at;
        let hit = motion::on_entity_pos(m, t, |m| {
            let (hit, s) = motion::move_e_probe_surface(m, t, at);
            next = s.at;
            hit
        });
        if pass == 0 && !branch(m, hit) {
            m.spend(16);
        }
        if hit {
            return true;
        }
        at = next;
    }
    false
}

/// Common end: counts as a live shot of its player and is lost if it leaves the
/// screen. Original: `Thrown_GroundTail_09c23c`.
pub fn ground_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    controls::count_live_shot(m, Entity::from_raw(t));
    let gone = items::out_of_view_seen(m, t, Some(L::MARGINS));
    if !branch(m, !gone) {
        return vanish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Setup: attributes, script and speeds by variant, mirroring, attacks and the
/// shadow. Original: `Thrown_Init_09c25e`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92 + 20 + 112);
    anim::set_attr(m, t, L::ATTR_INIT);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_PRIO_KEEP) | L::ATTR_PRIO);
    anim::alloc_entry(m, t, L::GFX);
    let up = vertical(m, t);
    if !branch(m, !up) {
        m.spend(58);
        anim::start(m, t, L::SCRIPT_V);
        m.write_u16(t + L::VEL_Y, L::SPEED);
    } else {
        m.spend(60);
        anim::start(m, t, L::SCRIPT_H);
        m.write_u16(t + L::VEL_X, L::SPEED);
        m.write_u16(t + L::VEL_Y, L::VEL_Y_H);
    }
    let kind = m.read_u8(t + L::KIND);
    if !branch(m, kind != L::KIND_UPSIDE) {
        m.spend(38);
        set_bit(m, t + L::FACING, L::FLIP_Y);
        neg16(m, t + L::VEL_Y);
    } else {
        let side = m.read_u8(t + L::SIDE);
        m.spend(24);
        if !branch(m, (kind ^ side) & L::SIDE_MASK == 0) {
            m.spend(28);
            set_bit(m, t + L::FACING, L::FLIP_X);
            neg16(m, t + L::VEL_X);
        }
    }
    m.write_u32(t + L::ATTACKS, L::ATTACKS_FLY);
    slug::clear_flags13(m, t);
    tasks::spawn(m, L::SHADOW, t);
    set_handler(m, t, L::FLY);
    fly(m)
}

/// Original: `Thrown_Init_09c25e+$AC`.
pub fn fly(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20 + 32 + 16);
    let up = vertical(m, t);
    branch(m, !up);
    m.spend(if up { 94 } else { 80 });
    let (sx, sy) = if up { (4, 6) } else { (5, 3) };
    let vx = m.read_u16(t + L::VEL_X);
    m.write_u16(t + L::VEL_X, vx.wrapping_sub(((vx as i16) >> sx) as u16));
    let vy = m.read_u16(t + L::VEL_Y);
    let d = (L::TERMINAL_Y.wrapping_sub(vy) as i16) >> sy;
    m.write_u16(t + L::VEL_Y, vy.wrapping_add(d as u16));
    slug::clear_flags13(m, t);
    let hit = probe_twice(m, t);
    if !branch(m, !hit) {
        m.spend(28);
        set_handler(m, t, L::LANDED);
    }
    let done = anim::step(m, t);
    if !branch(m, !done) {
        return vanish(m);
    }
    m.spend(32 + 10);
    hits::run_attack_list(m, t);
    let struck = m.read_u8(t + L::FLAGS_13) & L::ATTACK_HIT != 0;
    if !branch(m, !struck) {
        m.spend(28);
        set_handler(m, t, L::LANDED);
    }
    ground_tail(m)
}

/// Lands: stops along the axis of flight and goes to the landing script.
/// Original: `Thrown_Landed_09c39a`.
pub fn landed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20 + 28);
    let up = vertical(m, t);
    if !branch(m, !up) {
        m.spend(58);
        m.write_u16(t + L::VEL_Y, 0);
        anim::start(m, t, L::LANDED_V);
    } else {
        m.spend(48);
        m.write_u16(t + L::VEL_X, 0);
        anim::start(m, t, L::LANDED_H);
    }
    set_handler(m, t, L::LANDED_LOOP);
    landed_loop(m)
}

/// Keeps moving with the probe until the script ends. Original:
/// `Thrown_Landed_09c39a+$36`.
pub fn landed_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    let done = anim::step(m, t);
    if !branch(m, !done) {
        return vanish(m);
    }
    m.spend(10);
    ground_tail(m)
}

/// Setup of the shadow at the owner's position. `slow` = the one that closes in
/// by 3/8 per frame (otherwise, 3/4). Original: `Thrown_Shadow_09c3f0` /
/// `Thrown_ShadowB_09c454`.
pub fn shadow(m: &mut impl Machine, slow: bool) -> Flow {
    let t = m.task_register();
    m.spend(104);
    anim::alloc_entry(m, t, L::GFX);
    let o = m.read_u32(t + L::OWNER);
    for f in [L::X, L::Y] {
        let v = m.read_u16(o + f);
        m.write_u16(t + f, v);
    }
    set_handler(m, t, if slow { L::SHADOW_LOOP } else { L::SHADOW_B_LOOP });
    shadow_loop(m, slow)
}

/// Follows the owner from behind, with its sprite. Original:
/// `Thrown_Shadow_09c3f0+$20` / `Thrown_ShadowB_09c454+$20`.
pub fn shadow_loop(m: &mut impl Machine, slow: bool) -> Flow {
    let t = m.task_register();
    m.spend(if slow { 224 } else { 220 });
    let o = m.read_u32(t + L::OWNER);
    let a = m.read_u16(o + L::ATTR).wrapping_sub(1);
    m.write_u16(t + L::ATTR, a);
    let shift = if slow { 3 } else { 2 };
    for f in [L::X, L::Y] {
        let cur = m.read_u16(t + f);
        let d = ((m.read_u16(o + f).wrapping_sub(cur) as i16) >> shift) as u16;
        m.write_u16(t + f, cur.wrapping_add(d.wrapping_mul(3)));
    }
    let s = m.read_u32(o + L::OWNER_SPRITE);
    m.write_u32(t + L::SPRITE, s);
    turret::draw(m, t);
    Flow::Return
}

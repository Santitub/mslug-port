//! Explosions and other single-animation scene effects: each variant picks its
//! script, its off-screen margins and its graphic; nearly all come out randomly
//! mirrored, at full size, follow the camera layer and disappear when the
//! animation ends or they leave.
//!
//! Original: `Explosion_Small_077e10` … `Explosion_FireFront_0780ae` and the
//! common body `$0780DE` (`asm/props/fx_explosions_platforms_crew_076000.s`),
//! `$077E00` and `$044048`.

use super::{anim, hits, items, motion, platforms, rng, slug, spawner, tasks};
use crate::cycles::branch;
use crate::layout::{explosion as L, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

/// Random horizontal mirroring. Original: `$077E00`.
pub fn random_flip(m: &mut impl Memory, t: u32) {
    m.spend(52);
    let (r, _) = rng::next(m);
    let f = m.read_u8(t + L::FLIP);
    m.write_u8(t + L::FLIP, f | (r as u8 & 1));
}

/// Follows the camera layer. Original: `$044048`.
pub fn follow_layer(m: &mut impl Memory, t: u32) {
    m.spend(72);
    let x = m.read_u16(t + L::X).wrapping_sub(m.read_u16(L::LAYER_POS[0]));
    m.write_u16(t + L::X, x);
    let y = m.read_u16(t + L::Y).wrapping_add(m.read_u16(L::LAYER_POS[1]));
    m.write_u16(t + L::Y, y);
}

/// Setup of variant `k`. Original: the `Explosion_*` entries.
pub fn start(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    let kind = L::KINDS[k];
    let head = if !kind.4 { 148 } else { 102 + if k == L::FRONT { 32 } else { 0 } + if kind.3 { 72 } else { 56 } };
    m.spend(head);
    anim::start(m, t, kind.0);
    m.write_u32(t + L::MARGINS, kind.1);
    anim::alloc_entry(m, t, kind.2);
    if k == L::FRONT {
        let a = m.read_u16(t + L::ATTR);
        m.write_u16(t + L::ATTR, (a & L::FRONT_KEEP) | L::FRONT_ATTR);
    }
    if kind.3 {
        random_flip(m, t);
    }
    m.write_u8(t + L::SCALE[0], 0xFF);
    m.write_u8(t + L::SCALE[1], 0xFF);
    let gone = out(m, t);
    if branch(m, gone) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(if kind.4 { 60 } else { 28 });
    if kind.4 {
        m.write_u32(t + L::HITBOX, T::NIL);
    }
    m.write_u32(t + T::HANDLER, if kind.4 { L::RUN } else { L::RUN_BIG });
    run(m)
}

fn out(m: &mut impl Memory, t: u32) -> bool {
    let mg = m.read_u32(t + L::MARGINS);
    items::out_of_view_seen(m, t, (mg != T::NIL).then_some(mg))
}

/// Loop: follows the layer, animates and disappears at the end or off screen.
/// Original: `$07810A` (and `$077EB4`).
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    follow_layer(m, t);
    let done = anim::step(m, t);
    if branch(m, done) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(32);
    let gone = out(m, t);
    if !branch(m, !gone) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Explosion that does damage, variant `k` of `ATTACK_KINDS`: like the others,
/// but with an attack list and no hit box. Original:
/// `Explosion_StdAttack_078130`, `Explosion_FireAttack_07815a` and `$078184`
/// (common body `$0781AA`).
pub fn attack(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    let (script, margins, attacks) = L::ATTACK_KINDS[k];
    m.spend(if k == 2 { 124 + 92 } else { 134 + 92 });
    anim::start(m, t, script);
    m.write_u32(t + L::MARGINS, margins);
    m.write_u32(t + L::ATTACKS, attacks);
    slug::clear_flags13(m, t);
    anim::alloc_entry(m, t, L::ATTACK_GFX);
    m.write_u8(t + L::SCALE[0], 0xFF);
    m.write_u8(t + L::SCALE[1], 0xFF);
    random_flip(m, t);
    let gone = out(m, t);
    if branch(m, gone) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(76);
    slug::clear_flags13(m, t);
    m.write_u32(t + L::HITBOX, T::NIL);
    m.write_u32(t + T::HANDLER, L::ATTACK_RUN);
    attack_run(m)
}

/// Loop: follows the layer, animates, disappears at the end or off screen and,
/// otherwise, tests its attack list. Original: `$0781E6`.
pub fn attack_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    follow_layer(m, t);
    slug::clear_flags13(m, t);
    let done = anim::step(m, t);
    if branch(m, done) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(32);
    let gone = out(m, t);
    if !branch(m, !gone) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(32);
    hits::run_attack_list(m, t);
    Flow::Return
}

/// Arcing piece `k` (one of `ARCS`): goes upwards at a random speed, randomly
/// mirrored, without a box. Original: `Explosion_VarTbl_078218` …
/// `Debris_ArcB_07875e` and its body `$078778`.
pub fn arc(m: &mut impl Machine, k: usize, at: (u16, u16)) -> Flow {
    let t = m.task_register();
    let (script, margins, gfx) = L::ARCS[k];
    m.spend(if k == L::ARCS.len() - 1 { 76 + 152 } else { 86 + 152 });
    anim::start(m, t, script);
    m.write_u32(t + L::MARGINS, margins);
    anim::alloc_entry(m, t, gfx);
    m.write_u8(t + L::SCALE[0], 0xFF);
    m.write_u8(t + L::SCALE[1], 0xFF);
    random_flip(m, t);
    m.write_u16(t + L::VEL_Y, L::ARC_VEL_Y);
    m.write_u16(t + L::ACC_Y, L::ARC_GRAVITY);
    m.write_u16(t + L::ACC_X, 0);
    // The initial X speed is 0, but the original still orients it (`$05DCA4`).
    let left = m.read_u8(t + L::FLIP) & 1 != 0;
    m.spend(if left { 16 + 8 + 4 + 28 } else { 16 + 10 + 28 });
    let (r, _) = rng::below(m, L::ARC_RAND_X);
    if !branch(m, r & 1 == 0) {
        m.spend(4);
    }
    m.spend(96);
    m.write_u16(t + L::VEL_X, if r & 1 != 0 { r.wrapping_neg() } else { r });
    let (r, _) = rng::below(m, L::ARC_RAND_Y);
    let vy = m.read_u16(t + L::VEL_Y).wrapping_sub(r);
    m.write_u16(t + L::VEL_Y, vy);
    let f = m.read_u8(t + L::FLIP);
    m.write_u8(t + L::FLIP, f | (r as u8 & 1));
    let gone = out(m, t);
    if branch(m, gone) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(60);
    m.write_u32(t + L::HITBOX, T::NIL);
    m.write_u32(t + T::HANDLER, L::ARC_RUN);
    arc_run(m, at)
}

/// Flight of the piece: falls (with a limit), animates if there is room in the
/// video queue and disappears at the end or off screen. Original: `$0787F8`.
pub fn arc_run(m: &mut impl Machine, at: (u16, u16)) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let vy = m.read_u16(t + L::VEL_Y) as i16;
    if !branch(m, vy > L::ARC_MIN_VEL_Y) {
        m.spend(12);
        m.write_u16(t + L::VEL_Y, (L::ARC_MIN_VEL_Y + 1) as u16);
    }
    m.spend(32);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    let busy = spawner::video_busy(m);
    let done = if branch(m, !busy) {
        m.spend(16);
        anim::step(m, t)
    } else {
        m.spend(30);
        false
    };
    if branch(m, done) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(32);
    let gone = out(m, t);
    if !branch(m, !gone) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Small explosion: graphic 4, randomly mirrored, at full size; follows the
/// camera layer and disappears at the end or off screen. Original:
/// `Explosion_Small_077e10`.
pub fn small(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(132);
    anim::alloc_entry(m, t, L::SMALL_GFX);
    m.write_u8(t + L::SCALE[0], 0xFF);
    m.write_u8(t + L::SCALE[1], 0xFF);
    random_flip(m, t);
    anim::start(m, t, L::SMALL_SCRIPT);
    let gone = items::out_of_view_seen(m, t, Some(L::SMALL_MARGINS));
    if branch(m, gone) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(28);
    m.write_u32(t + T::HANDLER, L::SMALL_RUN);
    small_run(m)
}

/// Original: `Explosion_Small_077e10+$3C`.
pub fn small_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    follow_layer(m, t);
    let done = anim::step(m, t);
    if branch(m, done) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(36);
    let gone = items::out_of_view_seen(m, t, Some(L::SMALL_MARGINS));
    if !branch(m, !gone) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Leaves a small explosion (after `t`'s children) at `t`'s destination point.
/// Returns the created task and the one behind it. Original:
/// `Spawner_SpawnAtGoal_077d88`.
pub fn spawn_at_goal(m: &mut impl Memory, t: u32) -> (u32, u32) {
    m.spend(104);
    let (e, after) = tasks::spawn_last(m, L::SMALL, t);
    anim::copy_sprite_pos(m, t, e);
    let (x, y) = (m.read_u16(t + L::GOAL[0]), m.read_u16(t + L::GOAL[1]));
    m.write_u16(e + L::X, x);
    m.write_u16(e + L::Y, y);
    (e, after)
}

/// Drops flash `k` (normal, fire or flare) at `t`'s relative point
/// (`FLASH_OFFSET`, with its mirroring). Returns the flash. Original:
/// `Chute_SpawnByKind_09bdc6` (+$0E, +$1C).
pub fn spawn_flash(m: &mut impl Memory, t: u32, k: usize) -> u32 {
    m.spend(if k == 2 { 32 } else { 42 } + 28 + 52 + 40);
    let c = tasks::spawn(m, L::FLASH_ROUTINES[k], t);
    let flip = m.read_u8(t + L::FLIP);
    for (i, (pos, bit)) in [(L::X, 1u8 << 0), (L::Y, 1 << 1)].into_iter().enumerate() {
        let mut d = m.read_u16(t + L::FLASH_OFFSET[i]);
        if !branch(m, flip & bit == 0) {
            m.spend(4);
            d = d.wrapping_neg();
        }
        let v = d.wrapping_add(m.read_u16(t + pos));
        m.write_u16(c + pos, v);
    }
    c
}

/// Setup of flash `k`. Original: `Chute_A_09be1e`, `Chute_B_09be2e`,
/// `Chute_C_09be3e` and their body `Chute_Common_09be4a`.
pub fn flash(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 2 { 36 } else { 46 } + 100);
    anim::start(m, t, L::FLASH_SCRIPTS[k]);
    anim::alloc_entry(m, t, L::FLASH_GFX);
    anim::set_attr(m, t, L::FLASH_ATTR);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::FLASH_ATTR_MASK) | L::FLASH_ATTR_BITS);
    m.write_u32(t + T::HANDLER, L::FLASH_LOOP);
    flash_loop(m)
}

/// Moves with the scene; disappears at the end or out of view. Original:
/// `Chute_Common_09be4a+$26`.
pub fn flash_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(20);
    let gone = items::out_of_view_seen(m, t, None);
    if !branch(m, !gone) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

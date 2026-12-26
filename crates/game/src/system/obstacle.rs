//! Breakable obstacles and the crate: scenery that stamps its cells on the map,
//! takes hits (with its animation) and on breaking changes cells, releases
//! flames or stays as debris.
//!
//! Original (`asm/props/late_props_turrets_05e000.s`):
//! `Obstacle_CommonInit_06071c`, `Obstacle_Tmpl110_060764` …
//! `Obstacle_Wreck_06099c`, `Obstacle_SpawnChild_0609c2`,
//! `Obstacle_Smoke_0609d4`, `Obstacle_Tmpl111_060a0e`,
//! `Obstacle_Tmpl094_060a4c`, `Obstacle094_Register_060b12`,
//! `Obstacle_Flames_060b40`, `Crate_Tmpl07C_060cd4` … `Crate_Register3_060e36`
//! and the margins `Offworld_Box2C21BC_06037c`, `Offworld_Box2C21C6_060398`,
//! `Offworld_Box2C2C60_060df0`.

use super::{anim, fort, human_death, items, manual_icons, platforms, props, scroll, soldier, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{obstacle as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_bits(m: &mut impl Memory, a: u32, bits: u8, on: bool) {
    let v = m.read_u8(a);
    m.write_u8(a, if on { v | bits } else { v & !bits });
}

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn state(m: &mut impl Memory, t: u32) -> usize {
    usize::from(m.read_u8(t + L::STATE))
}

/// Attribute `0x8000` with priority 3 (`+$38` &= `$FFE3`, |= `$C`).
fn set_priority(m: &mut impl Memory, t: u32) {
    anim::set_attr(m, t, L::ATTR_110);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | L::PRIORITY);
}

/// Common setup of template 110: graphic, attributes, hit box, health by
/// difficulty and cells. Original: `Obstacle_CommonInit_06071c`.
pub fn common_init(m: &mut impl Machine, t: u32) {
    m.spend(208);
    anim::alloc_entry(m, t, L::GFX_110);
    set_priority(m, t);
    m.write_u32(t + L::HITBOX, L::HITBOX_110);
    let hp = soldier::by_difficulty(m, t, L::HP_110);
    m.write_u16(t + L::HP, hp);
    scroll::blit_cells(m, t, L::CELLS_110);
}

/// Template 110 with state `s` (2, 1 or 0): common setup, waiting script and
/// the wait. Original: `Obstacle_Tmpl110_060764` (+$0, +$A, +$14).
pub fn tmpl110(m: &mut impl Machine, s: u8) -> Flow {
    let t = m.task_register();
    m.spend(if s == 0 { 12 } else { 22 } + 52);
    m.write_u8(t + L::STATE, s);
    common_init(m, t);
    anim::start(m, t, L::S_IDLE);
    idle(m)
}

/// `bsr $060706; rts` at the end of a routine (the `rts` is not reached if the
/// task is removed).
fn cull_tail(m: &mut impl Machine) -> Flow {
    let f = props::item_prop_cull(m);
    if f == Flow::Return {
        m.spend(16);
    }
    f
}

/// Original: `Obstacle_Idle_06078c`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    set_bits(m, t + L::FLAGS13, L::STRUCK, false);
    set_handler(m, t, L::IDLE_LOOP);
    idle_loop(m)
}

/// Wait: when hit, its animation; when dead, breaks. Original:
/// `Obstacle_Idle_06078c+$C` (and `Obstacle_IdleB_0608a2+$6`).
fn wait(m: &mut impl Machine, damaged: u32, destroyed: u32) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    when(m, t, hit, damaged);
    m.spend(32);
    set_bits(m, t + L::FLAGS13, L::STRUCK, false);
    let dead = fort::dead(m, t);
    when(m, t, dead, destroyed);
    m.spend(18);
    cull_tail(m)
}

/// Original: `Obstacle_Idle_06078c+$C`.
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    wait(m, L::DAMAGED, L::DESTROYED)
}

/// Hit: when the animation ends waits again; when dead breaks.
fn hurt_loop(m: &mut impl Machine, back: u32, destroyed: u32) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    when(m, t, done, back);
    m.spend(32);
    set_bits(m, t + L::FLAGS13, L::STRUCK, false);
    let dead = fort::dead(m, t);
    when(m, t, dead, destroyed);
    m.spend(18);
    cull_tail(m)
}

/// Original: `Obstacle_Damaged_0607d0`.
pub fn damaged(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_DAMAGED);
    set_handler(m, t, L::DAMAGED_LOOP);
    damaged_loop(m)
}

/// Original: `Obstacle_Damaged_0607d0+$12`.
pub fn damaged_loop(m: &mut impl Machine) -> Flow {
    hurt_loop(m, L::IDLE, L::DESTROYED)
}

/// When the animation ends goes to `next`.
fn play_then(m: &mut impl Machine, next: u32) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    when(m, t, done, next);
    m.spend(18);
    cull_tail(m)
}

/// Choice of cells by state (chained `tst`/`cmpi`).
fn state_cycles(m: &mut impl Memory, s: usize) {
    if taken(m, s == 0, 30) {
        return;
    }
    m.spend(8);
    if taken(m, s == 1, 30) {
        return;
    }
    m.spend(8);
    taken(m, s == 2, 20);
}

/// First break: broken cells by state, no longer alive, and its animation; then
/// it rearms. Original: `Obstacle_Destroyed_060814`.
pub fn destroyed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28 + 96);
    platforms::move_with_scene(m, t);
    // With a state outside 0–2 the original stamps whatever was in `a1`;
    // obstacles are only created with 0, 1 or 2.
    let s = state(m, t);
    state_cycles(m, s);
    if let Some(&cells) = L::CELLS_DESTROYED.get(s) {
        scroll::blit_cells(m, t, cells);
    }
    set_bits(m, t + L::FLAGS13, L::ALIVE, false);
    anim::start(m, t, L::S_DESTROYED);
    set_handler(m, t, L::DESTROYED_LOOP);
    destroyed_loop(m)
}

/// Original: `Obstacle_Destroyed_060814+$56`.
pub fn destroyed_loop(m: &mut impl Machine) -> Flow {
    play_then(m, L::REARM)
}

/// Rearms with the second health and waits again. Original:
/// `Obstacle_Rearm_060886`.
pub fn rearm(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    set_bits(m, t + L::FLAGS13, L::STRUCK, false);
    platforms::move_with_scene(m, t);
    let hp = soldier::by_difficulty(m, t, L::HP_110_REARM);
    m.write_u16(t + L::HP, hp);
    idle_b(m)
}

/// Original: `Obstacle_IdleB_0608a2`.
pub fn idle_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::IDLE_B_LOOP);
    idle_b_loop(m)
}

/// Original: `Obstacle_IdleB_0608a2+$6`.
pub fn idle_b_loop(m: &mut impl Machine) -> Flow {
    wait(m, L::DAMAGED_B, L::DESTROYED_B)
}

/// Original: `Obstacle_DamagedB_0608e0`.
pub fn damaged_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_DAMAGED_B);
    set_handler(m, t, L::DAMAGED_B_LOOP);
    damaged_b_loop(m)
}

/// Original: `Obstacle_DamagedB_0608e0+$12`.
pub fn damaged_b_loop(m: &mut impl Machine) -> Flow {
    hurt_loop(m, L::IDLE_B, L::DESTROYED_B)
}

/// Final break: animation, cells by state, and stores the position in the ring
/// of the fallen; then, debris. Original: `Obstacle_DestroyedB_060924`.
pub fn destroyed_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80 + 60);
    set_bits(m, t + L::FLAGS13, L::ALIVE, false);
    platforms::move_with_scene(m, t);
    anim::start(m, t, L::S_DESTROYED_B);
    let s = state(m, t);
    state_cycles(m, s);
    if let Some(&cells) = L::CELLS_DESTROYED_B.get(s) {
        scroll::blit_cells(m, t, cells);
    }
    human_death::ring_push(m, t);
    set_handler(m, t, L::DESTROYED_B_LOOP);
    destroyed_b_loop(m)
}

/// Original: `Obstacle_DestroyedB_060924+$5C`.
pub fn destroyed_b_loop(m: &mut impl Machine) -> Flow {
    play_then(m, L::WRECK)
}

/// Debris: no hit box. Original: `Obstacle_Wreck_06099c`.
pub fn wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    set_bits(m, t + L::FLAGS13, L::STRUCK, false);
    set_handler(m, t, L::WRECK_LOOP);
    wreck_loop(m)
}

/// Original: `Obstacle_Wreck_06099c+$14`.
pub fn wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(50);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    cull_tail(m)
}

/// Creates the child smoke at its position. Original:
/// `Obstacle_SpawnChild_0609c2`.
pub fn spawn_smoke(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(64);
    let c = tasks::spawn(m, L::SMOKE, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

/// Smoke: one animation and it ends. Original: `Obstacle_Smoke_0609d4`.
pub fn smoke(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    anim::alloc_entry(m, t, L::SMOKE_GFX);
    anim::start(m, t, L::SMOKE_SCRIPT);
    m.write_u16(t + L::ATTR, L::SMOKE_ATTR);
    set_handler(m, t, L::SMOKE_LOOP);
    smoke_loop(m)
}

/// Original: `Obstacle_Smoke_0609d4+$22`.
pub fn smoke_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Template 111: scenery that cannot be hit. Original:
/// `Obstacle_Tmpl111_060a0e`.
pub fn tmpl111(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    anim::alloc_entry(m, t, L::GFX_111);
    m.write_u16(t + L::ATTR, L::ATTR_111);
    anim::start(m, t, L::S_111);
    set_handler(m, t, L::LOOP_111);
    tmpl111_loop(m)
}

/// Original: `Obstacle_Tmpl111_060a0e+$22`.
pub fn tmpl111_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(74);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    set_bits(m, t + L::FLAGS13, L::STRUCK, false);
    set_bits(m, t + L::FLAGS13, L::ALIVE, false);
    props::item_prop_cull(m)
}

/// Template 094 with state `s`: cells by state, health, attributes and its
/// wait. Original: `Obstacle_Tmpl094_060a4c` (+$0, +$A, +$14).
pub fn tmpl094(m: &mut impl Machine, s: u8) -> Flow {
    let t = m.task_register();
    m.spend(if s == 0 { 12 } else { 22 } + 56 + 180);
    m.write_u8(t + L::STATE, s);
    anim::alloc_entry(m, t, L::GFX_111);
    let s = state(m, t);
    // Two `cmpi` in a row: 1 and, if not, 2.
    if !taken(m, s == 1, 30) {
        m.spend(16);
        taken(m, s == 2, 20);
    }
    let cells = if s == 1 || s == 2 { L::CELLS_094[s] } else { L::CELLS_094[0] };
    scroll::blit_cells(m, t, cells);
    let hp = soldier::by_difficulty(m, t, L::HP_094);
    m.write_u16(t + L::HP, hp);
    set_priority(m, t);
    anim::start(m, t, L::S_111);
    set_handler(m, t, L::LOOP_094);
    tmpl094_loop(m)
}

/// On dying it burns; if only hit, the hit animation. Original:
/// `Obstacle_Tmpl094_060a4c+$8A`.
pub fn tmpl094_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let dead = fort::dead(m, t);
    if taken(m, dead, 38) {
        set_handler(m, t, L::FLAMES);
    } else {
        m.spend(16);
        let hit = fort::hit_side(m, t).is_some();
        if taken(m, hit, 36) {
            anim::start(m, t, L::S_094_HIT);
        }
    }
    m.spend(34);
    anim::step(m, t);
    cull_tail(m)
}

/// On registering stamps the other cells by state. Original:
/// `Obstacle094_Register_060b12`.
pub fn tmpl094_register(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36 + 16 + 8);
    let s = state(m, t);
    taken(m, s == 1, 20);
    taken(m, s == 2, 20);
    let cells = if s == 1 || s == 2 { L::REG_CELLS_094[s] } else { L::REG_CELLS_094[0] };
    scroll::blit_cells(m, t, cells);
    Flow::Return
}

/// Flames: at the end, removed with its children. Original:
/// `Obstacle_Flames_060b40`.
pub fn flames(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_FLAMES);
    set_handler(m, t, L::FLAMES_LOOP);
    flames_loop(m)
}

/// Original: `Obstacle_Flames_060b40+$12`.
pub fn flames_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 24) {
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(18);
    cull_tail(m)
}

/// Cells of crate `k` (0–3). Original: `Crate_Register0_060e0c` …
/// `Crate_Register3_060e36`.
pub fn crate_cells(m: &mut impl Memory, t: u32, k: usize) {
    m.spend(52);
    scroll::blit_cells(m, t, L::CRATE_CELLS[k]);
}

fn crate_variant(m: &mut impl Memory, t: u32) -> usize {
    usize::from(m.read_u16(t + L::CRATE_VARIANT))
}

/// Crate of variant `v`: graphic, cells, health, and still. Original:
/// `Crate_Tmpl07C_060cd4` (+$0, +$A, +$14).
pub fn crate_new(m: &mut impl Machine, v: u16) -> Flow {
    let t = m.task_register();
    m.spend(if v == 2 { 12 } else { 22 } + 246);
    m.write_u16(t + L::CRATE_VARIANT, v);
    anim::alloc_entry(m, t, L::CRATE_GFX);
    m.write_u8(t + L::BYTE_20, 0);
    m.write_u8(t + L::BYTE_21, 0);
    if let Some(k) = L::CRATE_ON_SPAWN[crate_variant(m, t)] {
        crate_cells(m, t, k);
    } else {
        // Variant 2 calls a lone `rts`.
        m.spend(16);
    }
    let hp = soldier::by_difficulty(m, t, L::CRATE_HP);
    m.write_u16(t + L::HP, hp);
    set_bits(m, t + L::FLAGS12, L::FLAGS12_BIT1, false);
    manual_icons::stop_motion(m, t);
    set_handler(m, t, L::CRATE_IDLE);
    Flow::Return
}

/// Out of view with the crate's margins? Original: `Offworld_Box2C2C60_060df0`
/// (C).
pub fn crate_gone(m: &mut impl Memory, t: u32) -> bool {
    m.spend(36 + 36);
    let out = items::out_of_view(m, t, Some(L::CRATE_MARGINS));
    branch(m, !out);
    out
}

/// Crate at rest: one more attribute step and its script. Original:
/// `Crate_Idle_060d3a`.
pub fn crate_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    let a = m.read_u16(t + L::ATTR).wrapping_add(1);
    anim::set_attr(m, t, a);
    anim::start(m, t, L::S_CRATE);
    set_handler(m, t, L::CRATE_IDLE_LOOP);
    crate_idle_loop(m)
}

/// Sounds when hit; breaks on dying; goes when out of view. Original:
/// `Crate_Idle_060d3a+$1E`.
pub fn crate_idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 52) {
        fort::hit_sound(m, t, L::CRATE_HIT_SOUNDS);
        set_bits(m, t + L::FLAGS13, L::STRUCK, false);
    }
    m.spend(16);
    let dead = fort::dead(m, t);
    when(m, t, dead, L::CRATE_BROKEN);
    m.spend(16);
    let gone = crate_gone(m, t);
    when(m, t, gone, L::CRATE_GONE);
    m.spend(16);
    Flow::Return
}

/// Broken crate: broken cells and its script. Original:
/// `Crate_Destroyed_060da0`.
pub fn crate_broken(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(154);
    set_bits(m, t + L::FLAGS12, L::FLAGS12_BIT1, false);
    if let Some(k) = L::CRATE_ON_BREAK[crate_variant(m, t)] {
        crate_cells(m, t, k);
    } else {
        // Variant 2 calls a lone `rts`.
        m.spend(16);
    }
    anim::start(m, t, L::S_CRATE_BROKEN);
    set_handler(m, t, L::CRATE_BROKEN_LOOP);
    crate_broken_loop(m)
}

/// Original: `Crate_Destroyed_060da0+$2C`.
pub fn crate_broken_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let gone = crate_gone(m, t);
    when(m, t, gone, L::CRATE_GONE);
    m.spend(16);
    Flow::Return
}

/// Out of view (once seen) with the margins at `$2C21BC`? Original:
/// `Offworld_Box2C21BC_06037c` (C).
pub fn offworld_seen(m: &mut impl Memory, t: u32) -> bool {
    m.spend(36);
    let out = items::out_of_view_seen(m, t, Some(L::OFFWORLD_SEEN));
    crate::cycles::branch(m, !out);
    m.spend(20 + crate::cycles::RTS);
    out
}

/// Out of view with the margins at `$2C21C6`? Original:
/// `Offworld_Box2C21C6_060398` (C).
pub fn offworld(m: &mut impl Memory, t: u32) -> bool {
    m.spend(36 + 36);
    let out = items::out_of_view(m, t, Some(L::OFFWORLD));
    branch(m, !out);
    out
}

//! Watchtower, bunker and bridge of mission 1: scenery painted on the scroll
//! layer that breaks piece by piece. Each piece has its own health; on dying it
//! releases rubble and an explosion, gives points to whoever broke it, repaints
//! its part of the map as a ruin and tells the parent piece (bits in its
//! `STATE`), which repaints the whole by the missing pieces. Those with an
//! event list cut it on breaking.
//!
//! Original: `Prop_Tower_04dad2` … `Prop_BridgePillar_04e12c`, the nest
//! `Prop_Nest_04e248` … `Prop_NestWreck_04e32c` and the shed `Prop_Shed_04e38a`
//! / `Prop_ShedDamaged_04e450`
//! (`asm/enemies/vehicles/turret_car_props_04cbd4.s`) and the painting ones
//! `Prop_TowerBlitState10_04fa8a`, `Prop_BunkerBlitState10_04faf8`,
//! `Prop_NestBlitByFacing_04fb3c` and `Prop_NestBlitPair_04fb74`
//! (`asm/enemies/bosses/allen_oneil_04fa58.s`).

use super::{anim, events, fort, layer, platforms, score, sound, spawner, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken, BRA, JMP_ABS, JSR, RTS};
use crate::layout::{task as T, tower as L};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn add16(m: &mut impl Memory, a: u32, v: u16) {
    let x = m.read_u16(a).wrapping_add(v);
    m.write_u16(a, x);
}

fn add8(m: &mut impl Memory, a: u32, v: u8) {
    let x = m.read_u8(a).wrapping_add(v);
    m.write_u8(a, x);
}

fn or8(m: &mut impl Memory, a: u32, v: u8) {
    let x = m.read_u8(a) | v;
    m.write_u8(a, x);
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + L::OWNER)
}

fn faces_left(m: &mut impl Memory, t: u32) -> bool {
    m.read_u8(t + L::FACING) & 1 != 0
}

/// Child `handler` placed at the task, with an offset (`dx`, `dy`).
fn piece(m: &mut impl Memory, t: u32, handler: u32, dx: u16, dy: u16) -> u32 {
    let c = tasks::spawn(m, handler, t);
    fort::place_child(m, t, c);
    add16(m, c + L::X, dx);
    add16(m, c + L::Y, dy);
    c
}

/// Piece launcher `desc` offset by (`dx`, `dy`).
fn debris(m: &mut impl Memory, t: u32, desc: u32, dx: u16, dy: u16) -> u32 {
    let c = spawner::install(m, t, desc);
    add16(m, c + L::X, dx);
    add16(m, c + L::Y, dy);
    c
}

/// Event list of the piece (cut by setting `WATCH_FLAG` to `$FF`).
fn watch(m: &mut impl Machine, t: u32, list: u32) {
    m.write_u8(t + u32::from(L::WATCH_FLAG), 0);
    events::spawn_watch(m, list, L::WATCH_FLAG);
}

fn stop_watch(m: &mut impl Memory, t: u32) {
    m.write_u8(t + u32::from(L::WATCH_FLAG), L::GONE);
}

/// Piece with health: margin, health and script.
fn breakable(m: &mut impl Memory, t: u32, margin: u16, script: u32) {
    m.write_u16(t + L::MARGIN, margin);
    m.write_u16(t + L::HP, L::HP_INIT);
    anim::start(m, t, script);
}

/// `jsr $04FA70; bcc; jmp $518`: removed on leaving by the left.
fn leave(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16);
    let off = fort::off_left(m, t);
    if taken(m, off, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Scene, script and hit sound. Returns whether it is dead.
fn take_hits(m: &mut impl Machine, t: u32) -> bool {
    m.spend(32 + 16);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    hit_flash(m, t);
    fort::dead(m, t)
}

fn hit_flash(m: &mut impl Memory, t: u32) {
    m.spend(16);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 52) {
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        let f = m.read_u8(t + L::FLAGS_13);
        m.write_u8(t + L::FLAGS_13, f & !L::HIT_FLASH);
    }
}

/// Broken: points, no hit box, and its sound.
fn wrecked(m: &mut impl Memory, t: u32, points: u32, snd: u16) {
    m.spend(4 + JSR);
    score::award_attacker(m, t, points);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    m.spend(16 + 16 + 4 + JSR);
    sound::play(m, snd);
}

/// Paints the part of `table` that matches the state.
fn blit_state(m: &mut impl Memory, t: u32, table: &[(u8, u32)]) {
    let s = m.read_u8(t + L::STATE);
    for &(state, cmd) in table {
        m.spend(16);
        if taken(m, state == s, 36) {
            layer::blit(m, cmd);
            m.spend(RTS);
            return;
        }
    }
    m.spend(RTS);
}

/// Repaints the tower by its broken pieces. Original:
/// `Prop_TowerBlitState10_04fa8a`.
pub fn tower_blit(m: &mut impl Memory, t: u32) {
    blit_state(m, t, &L::TOWER_BLITS);
}

/// Repaints the bunker. Original: `Prop_BunkerBlitState10_04faf8`.
pub fn bunker_blit(m: &mut impl Memory, t: u32) {
    blit_state(m, t, &L::BUNKER_BLITS);
}

/// [`tower_blit`] from entry `k` of the chain of checks (the intermediate entry
/// points). Original: `Prop_TowerBlitState11_04faa0`, `…State12_04fab6`,
/// `…State01_04facc`, `…State02_04fae2`.
pub fn tower_blit_from(m: &mut impl Memory, t: u32, k: usize) {
    blit_state(m, t, &L::TOWER_BLITS[k..]);
}

/// [`bunker_blit`] from entry `k`. Original: `Prop_BunkerBlitState01_04fb0e`,
/// `Prop_BunkerBlitState11_04fb24`.
pub fn bunker_blit_from(m: &mut impl Memory, t: u32, k: usize) {
    blit_state(m, t, &L::BUNKER_BLITS[k..]);
}

/// Ruin of the pillar by side. Original: `Prop_NestBlitByFacing_04fb3c`.
pub fn nest_blit(m: &mut impl Memory, t: u32) {
    let left = faces_left(m, t);
    m.spend(16);
    branch(m, !left);
    let side = usize::from(left);
    for cmd in L::NEST_BLITS[side] {
        m.spend(20 + JSR);
        layer::blit(m, cmd);
    }
    m.spend(if left { BRA } else { 0 } + RTS);
}

/// Script call: paints the fixed pair. Original: `Prop_NestBlitPair_04fb74`.
pub fn nest_blit_pair(m: &mut impl Memory) {
    for cmd in L::NEST_PAIR {
        m.spend(36);
        layer::blit(m, cmd);
    }
    m.spend(RTS);
}

/// Tower: its place, the roof, the upper part and the base. Original:
/// `Prop_Tower_04dad2`.
pub fn tower(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(292);
    let rec = m.read_u32(t + L::RECORD);
    fort::place_from_record(m, t, rec);
    let (roof, dx, dy) = L::ROOF;
    piece(m, t, roof, dx, dy);
    piece(m, t, L::TOP, 0, 0);
    let (base, dx, dy) = L::BASE;
    piece(m, t, base, dx, dy);
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::DRAWN, 0);
    set_handler(m, t, L::TOWER_LOOP);
    tower_loop(m)
}

/// Repaints on a change of state; ends when the pieces are gone or the tower is
/// fully broken. Original: `Prop_Tower_04dad2+$64`.
pub fn tower_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let s = m.read_u8(t + L::STATE);
    if taken(m, s == L::GONE, 8) {
        return tasks::finish(m);
    }
    m.spend(24);
    let changed = m.read_u8(t + L::DRAWN) != s;
    if taken(m, changed, 16) {
        tower_blit(m, t);
    }
    m.spend(16);
    let done = m.read_u8(t + L::STATE) == L::TOWER_DONE;
    if taken(m, done, 8) {
        return tasks::finish(m);
    }
    m.spend(40);
    let s = m.read_u8(t + L::STATE);
    m.write_u8(t + L::DRAWN, s);
    Flow::Return
}

/// Upper part of the tower. Original: `Prop_TowerTop_04db72`.
pub fn top(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(152);
    watch(m, t, L::TOP_WATCH);
    breakable(m, t, L::TOP_MARGIN, L::TOP_SCRIPT);
    m.write_u8(t + L::DRAWN, 0);
    set_handler(m, t, L::TOP_LOOP);
    top_loop(m)
}

/// Original: `Prop_TowerTop_04db72+$3A`.
pub fn top_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let dead = take_hits(m, t);
    if taken(m, dead, 228) {
        add16(m, t + L::X, L::TOP_DX);
        debris(m, t, L::DEBRIS_A, 0, 0);
        debris(m, t, L::DEBRIS_B, 0, 0);
        let (dx, dy) = L::TOP_BLAST;
        debris(m, t, L::BLAST, dx, dy);
        let o = owner(m, t);
        add8(m, o + L::STATE, L::TOP_BIT);
        m.write_u8(t + L::DRAWN, L::GONE);
        set_handler(m, t, L::TOP_WRECK);
    }
    m.spend(16);
    let off = fort::off_left(m, t);
    if taken(m, off, 72) {
        m.write_u8(t + L::DRAWN, L::GONE);
        let o = owner(m, t);
        or8(m, o + L::STATE, L::TOP_GONE);
        set_handler(m, t, L::TOP_WRECK_LOOP);
    }
    m.spend(16);
    Flow::Return
}

/// Broken: points, cuts its events and paints the ruin. Original:
/// `Prop_TowerTopWreck_04dc4a`.
pub fn top_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(4 + JSR);
    score::award_attacker(m, t, L::POINTS);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    stop_watch(m, t);
    m.spend(16 + 16 + 12 + 4 + JSR);
    sound::play(m, L::SND_BREAK);
    for cmd in L::TOP_WRECK_BLITS {
        m.spend(20 + JSR);
        layer::blit(m, cmd);
    }
    m.spend(16 + 12);
    set_handler(m, t, L::TOP_WRECK_LOOP);
    wreck_loop(m)
}

/// With the scene, waiting for its children. Original:
/// `Prop_TowerTopWreckLoop_04dc88` / `Prop_TowerBaseWreckLoop_04de32`.
pub fn wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    platforms::move_with_scene(m, t);
    m.spend(16 + 12 + RTS);
    set_handler(m, t, L::WAIT_CHILDREN);
    Flow::Return
}

/// Flag: follows the scene until the upper part breaks. Original:
/// `Prop_TowerFlag_04dc96`.
pub fn flag(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    anim::alloc_entry(m, t, L::FLAG_GFX);
    for a in L::SCALE {
        m.write_u8(t + a, 0xFF);
    }
    m.write_u8(t + L::FACING, 0);
    anim::start(m, t, L::FLAG_SCRIPT);
    set_handler(m, t, L::FLAG_LOOP);
    flag_loop(m)
}

/// Original: `Prop_TowerFlag_04dc96+$2E`.
pub fn flag_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let o = owner(m, t);
    let broken = m.read_u8(o + L::DRAWN) == L::GONE;
    if taken(m, broken, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Base of the tower, with its soldier. Original: `Prop_TowerBase_04dce6`.
pub fn base(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(196);
    let (soldier, dx, dy) = L::BASE_SOLDIER;
    piece(m, t, soldier, dx, dy);
    breakable(m, t, L::TOP_MARGIN, L::BASE_SCRIPT);
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::DRAWN, 0);
    set_handler(m, t, L::BASE_LOOP);
    base_loop(m)
}

/// At half health it cracks; on dying it breaks. Original:
/// `Prop_TowerBase_04dce6+$48`.
pub fn base_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let whole = (m.read_u8(t + L::DRAWN) as i8) < 1;
    let weak = m.read_u16(t + L::HP) as i16 <= L::HP_DAMAGED;
    if taken(m, whole, 16) && taken(m, weak, 20) {
        sound::play(m, L::SND_CRUMBLE);
        m.spend(20 + JSR);
        debris(m, t, L::BASE_DEBRIS, 0, 0);
        m.spend(20 + JSR);
        layer::blit(m, L::BASE_CRACK_BLIT);
        m.spend(12 + 16 + 16 + 12);
        m.write_u8(t + L::STATE, L::GONE);
        let o = owner(m, t);
        add8(m, o + L::STATE, 1);
        m.write_u8(t + L::DRAWN, 1);
    }
    hit_flash(m, t);
    m.spend(16);
    let dead = fort::dead(m, t);
    if taken(m, dead, 132) {
        debris(m, t, L::BASE_DEBRIS, 0, 0);
        debris(m, t, L::BASE_DEBRIS_B, 0, 0);
        let o = owner(m, t);
        add8(m, o + L::STATE, 1);
        set_handler(m, t, L::BASE_WRECK);
    }
    m.spend(16);
    let off = fort::off_left(m, t);
    if taken(m, off, 60) {
        let o = owner(m, t);
        or8(m, o + L::STATE, L::BASE_GONE);
        set_handler(m, t, L::BASE_WRECK_LOOP);
    }
    m.spend(16);
    Flow::Return
}

/// Original: `Prop_TowerBaseWreck_04ddec`.
pub fn base_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    wrecked(m, t, L::POINTS, L::SND_CRUMBLE);
    m.spend(20 + JSR);
    layer::blit(m, L::BASE_WRECK_BLIT);
    let (dx, dy) = L::BASE_BLAST;
    m.spend(20 + JSR);
    debris(m, t, L::BLAST, dx, dy);
    m.spend(16 + 16 + 16 + 12);
    set_handler(m, t, L::BASE_WRECK_LOOP);
    wreck_loop(m)
}

/// Bunker. Original: `Prop_Bunker_04de40`.
pub fn bunker(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(196);
    let rec = m.read_u32(t + L::RECORD);
    fort::place_from_record(m, t, rec);
    watch(m, t, L::BUNKER_WATCH);
    breakable(m, t, L::BUNKER_MARGIN, L::BUNKER_SCRIPT);
    m.write_u8(t + L::DRAWN, 0);
    m.write_u8(t + L::STATE, 0);
    set_handler(m, t, L::BUNKER_LOOP);
    bunker_loop(m)
}

/// Repaints if the state is not the painted one.
fn bunker_redraw(m: &mut impl Memory, t: u32) {
    m.spend(12 + 12);
    let changed = m.read_u8(t + L::WANTED) != m.read_u8(t + L::STATE);
    if taken(m, changed, 16) {
        bunker_blit(m, t);
    }
    m.spend(RTS);
}

/// Original: `Prop_Bunker_04de40+$4A`.
pub fn bunker_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let dead = take_hits(m, t);
    if taken(m, dead, 224) {
        stop_watch(m, t);
        add8(m, t + L::STATE, L::TOP_BIT);
        m.write_u8(t + L::DRAWN, L::GONE);
        add16(m, t + L::X, L::TOP_DX);
        debris(m, t, L::DEBRIS_A, 0, 0);
        debris(m, t, L::DEBRIS_B, 0, 0);
        let (dx, dy) = L::BUNKER_BLAST;
        debris(m, t, L::BLAST, dx, dy);
        set_handler(m, t, L::BUNKER_WRECK);
    }
    m.spend(16);
    let off = fort::off_left(m, t);
    if taken(m, off, 40) {
        m.write_u8(t + L::DRAWN, L::GONE);
        set_handler(m, t, L::BUNKER_WRECK_LOOP);
    }
    bunker_redraw(m, t);
    Flow::Return
}

/// Ruin of the bunker (by which half of the screen it is in). Original:
/// `Prop_BunkerWreck_04df30`.
pub fn bunker_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    wrecked(m, t, L::POINTS, L::SND_BREAK);
    let (right, left) = L::BUNKER_WRECK_BLITS;
    m.spend(16);
    let off = (m.read_u16(t + L::X) as i16) < 0;
    m.spend(if off { 10 + 20 } else { 8 + 30 });
    let cmd = if off { left } else { right };
    m.spend(JSR);
    layer::blit(m, cmd);
    m.spend(16 + 12);
    set_handler(m, t, L::BUNKER_WRECK_LOOP);
    bunker_wreck_loop(m)
}

/// Original: `Prop_BunkerWreck_04df30__L04df72`.
pub fn bunker_wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    platforms::move_with_scene(m, t);
    m.spend(JSR);
    let go = fort::off_left(m, t);
    when(m, t, go, L::WAIT_CHILDREN);
    bunker_redraw(m, t);
    Flow::Return
}

/// Bridge with its two pillars. Original: `Prop_Bridge_04df98`.
pub fn bridge(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(264);
    let rec = m.read_u32(t + L::RECORD);
    fort::place_from_record(m, t, rec);
    piece(m, t, L::PILLAR, 0, 0);
    let c = piece(m, t, L::PILLAR, L::PILLAR_DX, 0);
    or8(m, c + L::FACING, 1);
    m.write_u16(t + L::MARGIN, L::BRIDGE_MARGIN);
    m.write_u8(t + L::STATE, 0);
    watch(m, t, L::BRIDGE_WATCH);
    set_handler(m, t, L::BRIDGE_LOOP);
    bridge_loop(m)
}

/// With both pillars broken it comes down. Original: `Prop_Bridge_04df98+$5E`.
pub fn bridge_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let fall = m.read_u8(t + L::STATE) == L::BRIDGE_FALL;
    if taken(m, fall, 20) {
        sound::play(m, L::SND_BREAK);
        for d in L::BRIDGE_DEBRIS {
            m.spend(20 + JSR);
            debris(m, t, d, 0, 0);
        }
        for cmd in L::BRIDGE_FALL_BLITS {
            m.spend(20 + JSR);
            layer::blit(m, cmd);
        }
        m.spend(16 + 12);
        set_handler(m, t, L::COLLAPSE);
    }
    leave(m, t)
}

/// Fallen deck: it can still be broken completely. Original:
/// `Prop_BridgeCollapse_04e05e`.
pub fn collapse(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::HP, L::HP_INIT);
    anim::start(m, t, L::COLLAPSE_SCRIPT);
    set_handler(m, t, L::COLLAPSE_LOOP);
    collapse_loop(m)
}

/// Original: `Prop_BridgeCollapse_04e05e+$18`.
pub fn collapse_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let dead = take_hits(m, t);
    if taken(m, dead, 180) {
        m.write_u32(t + L::HITBOX, L::NO_HITBOX);
        score::award_attacker(m, t, L::BRIDGE_POINTS);
        sound::play(m, L::SND_CRUMBLE);
        for d in L::COLLAPSE_DEBRIS {
            debris(m, t, d, 0, 0);
        }
        for cmd in L::COLLAPSE_BLITS {
            m.spend(36);
            layer::blit(m, cmd);
        }
        m.spend(BRA);
    } else {
        m.spend(16);
        let inside = !fort::off_left(m, t);
        if branch(m, inside) {
            m.spend(16);
            return Flow::Return;
        }
    }
    m.spend(20);
    stop_watch(m, t);
    tasks::finish(m)
}

/// Bridge pillar, with its soldier. Original: `Prop_BridgePillar_04e12c`.
pub fn pillar(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68 + 100);
    let left = faces_left(m, t);
    m.spend(if left { 10 + 32 } else { 8 + 42 });
    let (dx, dy) = L::PILLAR_SOLDIER_AT[usize::from(left)];
    piece(m, t, L::PILLAR_SOLDIER, dx, dy);
    m.write_u8(t + L::STATE, 0);
    breakable(m, t, L::PILLAR_MARGIN, L::PILLAR_SCRIPT);
    set_handler(m, t, L::PILLAR_LOOP);
    pillar_loop(m)
}

/// On breaking tells the bridge with its bit. Original:
/// `Prop_BridgePillar_04e12c+$5C`.
pub fn pillar_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let dead = take_hits(m, t);
    if taken(m, dead, 20) {
        sound::play(m, L::SND_PILLAR);
        m.spend(16 + 16);
        m.write_u32(t + L::HITBOX, L::NO_HITBOX);
        for d in L::PILLAR_DEBRIS {
            m.spend(20 + JSR);
            debris(m, t, d, 0, L::PILLAR_DEBRIS_DY);
            m.spend(16);
        }
        let left = faces_left(m, t);
        let dx = if left { L::PILLAR_BLAST_DX.wrapping_neg() } else { L::PILLAR_BLAST_DX };
        m.spend(20 + JSR);
        debris(m, t, L::BLAST, dx, 0);
        m.spend(4 + 16);
        taken(m, left, 4);
        m.spend(12 + JSR);
        nest_blit(m, t);
        m.spend(16 + 4 + 16);
        taken(m, left, 4);
        m.spend(12 + 12 + BRA + JMP_ABS);
        let o = owner(m, t);
        or8(m, o + L::STATE, L::PILLAR_BITS[usize::from(left)]);
        m.write_u8(t + L::STATE, L::GONE);
        return tasks::finish(m);
    }
    leave(m, t)
}

/// Swarm nest: its place, graphic, health, script and the critter generator
/// above. Original: `Prop_Nest_04e248`.
pub fn nest_prop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(224);
    let rec = m.read_u32(t + L::RECORD);
    fort::place_from_record(m, t, rec);
    anim::alloc_entry(m, t, L::NEST_GFX);
    m.write_u16(t + L::MARGIN, L::NEST_MARGIN);
    m.write_u16(t + L::HP, L::NEST_HP);
    anim::start(m, t, L::NEST_SCRIPT);
    let (h, dx, dy) = L::NEST_SWARM;
    piece(m, t, h, dx, dy);
    set_handler(m, t, L::NEST_WAIT);
    nest_prop_wait(m)
}

/// Still, with the scene, until it comes on screen. Original:
/// `Prop_Nest_04e248+$50`.
pub fn nest_prop_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let near = (m.read_u16(t + L::X) as i16) < L::NEST_WAKE_X;
    if branch(m, near) {
        return nest_prop_active(m);
    }
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    Flow::Return
}

/// It can now be hit. Original: `Prop_NestActive_04e2b0`.
pub fn nest_prop_active(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::NEST_LOOP);
    nest_prop_loop(m)
}

/// Takes hits; on breaking releases its pieces and becomes a ruin. Original:
/// `Prop_NestActive_04e2b0+$6`.
pub fn nest_prop_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let dead = take_hits(m, t);
    if taken(m, dead, 156) {
        sound::play(m, L::SND_PILLAR);
        for d in L::NEST_DEBRIS {
            spawner::install(m, t, d);
        }
        set_handler(m, t, L::NEST_WRECK);
    }
    leave(m, t)
}

/// Ruin of the nest: points, no hit box, its painted part, sound and script.
/// Original: `Prop_NestWreck_04e32c`.
pub fn nest_prop_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(188);
    score::award_attacker(m, t, L::NEST_POINTS);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    platforms::move_with_scene(m, t);
    super::scroll::blit_cells(m, t, L::NEST_WRECK_CELLS);
    sound::play(m, L::SND_BREAK);
    anim::start(m, t, L::NEST_WRECK_SCRIPT);
    set_handler(m, t, L::NEST_WRECK_LOOP);
    nest_prop_wreck_loop(m)
}

/// Original: `Prop_NestWreck_04e32c+$42`.
pub fn nest_prop_wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    leave(m, t)
}

/// The two launchers of the shed on breaking.
fn shed_debris(m: &mut impl Memory, t: u32) {
    let (dx, dy) = L::SHED_DEBRIS_AT;
    for d in L::SHED_DEBRIS {
        debris(m, t, d, dx, dy);
    }
}

/// Shed with its roof. Original: `Prop_Shed_04e38a`.
pub fn shed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(212);
    let rec = m.read_u32(t + L::RECORD);
    fort::place_from_record(m, t, rec);
    let (h, dx, dy) = L::SHED_ROOF;
    piece(m, t, h, dx, dy);
    m.write_u16(t + L::MARGIN, L::SHED_MARGIN);
    m.write_u16(t + L::HP, L::SHED_HP);
    anim::start(m, t, L::SHED_SCRIPT);
    set_handler(m, t, L::SHED_LOOP);
    shed_loop(m)
}

/// First round of hits: at the end it revives and goes to damaged. Original:
/// `Prop_Shed_04e38a+$48`.
pub fn shed_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let dead = take_hits(m, t);
    if taken(m, dead, 180) {
        let f = m.read_u8(t + L::FLAGS_13);
        m.write_u8(t + L::FLAGS_13, f & !L::DEAD);
        shed_debris(m, t);
        set_handler(m, t, L::SHED_DAMAGED);
    }
    leave(m, t)
}

/// Damaged shed: a part collapses and it has health again. Original:
/// `Prop_ShedDamaged_04e450`.
pub fn shed_damaged(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(4 + JSR);
    sound::play(m, L::SND_CRUMBLE);
    m.spend(20 + JSR);
    layer::blit(m, L::SHED_DAMAGED_BLIT);
    m.spend(4 + 8 + 12 + 16 + 12);
    m.write_u16(t + L::HP, L::SHED_HP);
    set_handler(m, t, L::SHED_DAMAGED_LOOP);
    shed_damaged_loop(m)
}

/// Second round: on breaking gives points, releases pieces, paints the ruin and
/// is removed. Original: `Prop_ShedDamaged_04e450+$24`.
///
/// It is removed like in the ROM: it *calls* `Prop_FreeOrRts_04e50a` (which
/// jumps to `$518` and never returns), so it leaves one more return address on
/// the stack before going to the scheduler.
pub fn shed_damaged_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let dead = take_hits(m, t);
    if taken(m, dead, 208) {
        score::award_attacker(m, t, L::POINTS);
        sound::play(m, L::SND_BREAK);
        m.write_u32(t + L::HITBOX, L::NO_HITBOX);
        shed_debris(m, t);
        m.spend(20 + JSR);
        layer::blit(m, L::SHED_WRECK_BLIT);
        m.spend(JSR);
        return Flow::Call { routine: L::FREE_OR_RTS, then: L::SHED_DAMAGED_AFTER_FREE };
    }
    leave(m, t)
}

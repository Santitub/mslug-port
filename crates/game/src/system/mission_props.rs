//! Buildings, signs and breakable props of the missions (second batch).
//!
//! They all follow the same pattern: placed by their spawn record, they move
//! with the scene, each hit sounds and, when out of health (or below a
//! threshold), they sound, drop debris and go to their next phase; removed on
//! leaving by the left.
//!
//! - Building, column, stall, fragile, breakable, by hits, small, health by
//!   difficulty and by phases (the last creates the campers' tent,
//!   [`super::camper`]).
//! - Compound: parent of the wall, the neon sign and a trigger; the sign
//!   animates the fix palettes by the compound's phase.
//! - Two-phase gate with its painted rubble, blocker, fortress crate and the
//!   intermediate states of repainting tower and bunker.
//!
//! Original: `asm/props/mission_053f96.s` (`Prop_Building_053f96` …
//! `NeonSign_FixBlink_055122`), `asm/props/destructible_0527ba.s`
//! (`Prop_Gate_0534d8`, `Prop_GateStage2_05359e`, `Prop_GateWreck_053652`),
//! `asm/props/helpers_0539f0.s` (`Prop_SpawnBonusOnce_053d2c`,
//! `Prop_ToggleSpriteByTimer_053d50`, `Prop_GateDebrisA_053ee2` …
//! `Prop_GateDebrisD_053f54`) and `asm/props/fortress_04e580.s`
//! (`Prop_Crate_04f4ee`).

use super::{anim, contact, fort, hits, layer, manual_icons, motion, platforms, props, score, scroll, slug, soldier, sound, spawner, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{mission_props as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn clear13(m: &mut impl Memory, t: u32, bit: u8) {
    let f = m.read_u8(t + L::FLAGS13);
    m.write_u8(t + L::FLAGS13, f & !bit);
}

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a).wrapping_add(d);
    m.write_u16(a, v);
}

fn hp(m: &mut impl Memory, t: u32) -> i16 {
    m.read_u16(t + L::HP) as i16
}

/// Common setup: spawn record, graphics, margin, no scale or orientation, and
/// health.
fn init(m: &mut impl Memory, t: u32, gfx: u16, margin: u16, life: u16) {
    let rec = m.read_u32(t + L::REC_PTR);
    fort::place_from_record(m, t, rec);
    anim::alloc_entry(m, t, gfx);
    m.write_u16(t + L::MARGIN, margin);
    m.write_u8(t + L::SHRINK_Y, 0xFF);
    m.write_u8(t + L::SHRINK_X, 0xFF);
    m.write_u8(t + L::FACING, 0);
    m.write_u16(t + L::HP, life);
}

fn place(m: &mut impl Memory, t: u32) {
    let rec = m.read_u32(t + L::REC_PTR);
    fort::place_from_record(m, t, rec);
}

/// A hit: its sound, and clears the mark (without counting the `jsr` of the
/// check).
fn hit(m: &mut impl Memory, t: u32) {
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 52) {
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        clear13(m, t, L::HIT);
    }
}

/// Out of health? Then it stops colliding. Counts the call and the branch, not
/// the `bclr`.
fn dead(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16);
    let dead = fort::dead(m, t);
    if !branch(m, !dead) {
        clear13(m, t, L::ALIVE);
        return true;
    }
    false
}

/// Has it more health left than `limit`? (`cmpi` and `bgt`.)
fn above(m: &mut impl Memory, t: u32, limit: i16) -> bool {
    m.spend(16);
    let more = hp(m, t) > limit;
    branch(m, more)
}

fn debris(m: &mut impl Memory, t: u32, lists: &[u32]) -> u32 {
    let mut c = 0;
    for &d in lists {
        c = spawner::install(m, t, d);
    }
    c
}

/// With the scene and animating (has the script ended?).
fn scene_step(m: &mut impl Machine, t: u32) -> bool {
    platforms::move_with_scene(m, t);
    anim::step(m, t)
}

/// Out on the left: removed.
fn tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16);
    let out = fort::off_left(m, t);
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Paint order `cmd` (with `a2` like the original).
fn blit(m: &mut impl Machine, cmd: u32) {
    let mut r = m.regs();
    r.a[2] = cmd;
    m.set_regs(r);
    layer::blit(m, cmd);
}

/// Scene stamp `k` (`$055258 + 14·k`, with `a2` like the original).
fn stage_blit(m: &mut impl Machine, k: usize) {
    let mut r = m.regs();
    r.a[2] = crate::layout::stage_blits::COMMANDS[k];
    m.set_regs(r);
    layer::stage_blit(m, k);
}

fn enter(m: &mut impl Machine, t: u32, script: u32, lp: u32) {
    anim::start(m, t, script);
    set_handler(m, t, lp);
}

// --- Building (`$053F96`…`$05415E`) -------------------------------------

/// Original: `Prop_Building_053f96`.
pub fn building(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(176);
    init(m, t, L::BUILDING_GFX, L::BUILDING_MARGIN, L::BUILDING_HP);
    enter(m, t, L::S_BUILDING[0], L::BUILDING_LOOP);
    building_loop(m)
}

/// With an attack of type 5 (or low health) becomes damaged. Original:
/// `Prop_Building_053f96+$44`.
pub fn building_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    m.write_u8(L::FRAME_FLAG, 0);
    scene_step(m, t);
    let crushed = m.read_u8(t + L::ATTACK_KIND) == L::BUILDING_KIND;
    if !branch(m, crushed) {
        m.spend(16);
        hit(m, t);
    }
    let go = crushed || !above(m, t, L::BUILDING_DAMAGE_HP);
    if go {
        m.spend(136);
        sound::play(m, L::BUILDING_SND[0]);
        clear13(m, t, L::HIT);
        debris(m, t, &L::BUILDING_DEBRIS[..2]);
        set_handler(m, t, L::BUILDING_DAMAGED);
    }
    tail(m, t)
}

/// Original: `Prop_BuildingDamaged_05405c`.
pub fn building_damaged(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    platforms::move_with_scene(m, t);
    scroll::blit_cells(m, t, L::BUILDING_CELLS[0]);
    enter(m, t, L::S_BUILDING[1], L::BUILDING_DAMAGED_LOOP);
    building_damaged_loop(m)
}

/// Original: `Prop_BuildingDamaged_05405c+$24`.
pub fn building_damaged_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    m.write_u8(L::FRAME_FLAG, 0);
    scene_step(m, t);
    hit(m, t);
    if dead(m, t) {
        m.spend(184);
        sound::play(m, L::BUILDING_SND[1]);
        let c = debris(m, t, &L::BUILDING_DEBRIS);
        m.write_u16(c + L::PRIO, L::WRECK_PRIO);
        set_handler(m, t, L::BUILDING_WRECK);
    }
    tail(m, t)
}

/// Wreck: points, no hit box. Original: `Prop_BuildingWreck_05410a`.
pub fn building_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(168);
    score::award_attacker(m, t, L::BUILDING_POINTS);
    platforms::move_with_scene(m, t);
    scroll::blit_cells(m, t, L::BUILDING_CELLS[1]);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    enter(m, t, L::S_BUILDING[2], L::BUILDING_WRECK_LOOP);
    wreck_loop(m)
}

/// Wreck that moves with the scene until it leaves on the left. Original:
/// `Prop_BuildingWreck_05410a+$38` (and the identical loops of the other
/// wrecks).
pub fn wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scene_step(m, t);
    tail(m, t)
}

// --- Column (`$054160`…`$054252`) --------------------------------------

/// Original: `Prop_Column_054160`.
pub fn column(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(220);
    init(m, t, L::COLUMN_GFX, L::COLUMN_MARGIN, L::COLUMN_HP);
    m.write_u16(t + L::PRIO, L::COLUMN_PRIO);
    manual_icons::stop_motion(m, t);
    // `$027CEE` with the column and row left in the registers.
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    enter(m, t, L::S_COLUMN, L::COLUMN_LOOP);
    column_loop(m)
}

/// Original: `Prop_Column_054160+$56`.
pub fn column_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    platforms::move_with_scene(m, t);
    anim::apply_depth(m, t);
    anim::step(m, t);
    hit(m, t);
    if dead(m, t) {
        m.spend(92);
        score::award_attacker(m, t, L::COLUMN_POINTS);
        sound::play(m, L::COLUMN_SND);
        scroll::blit_cells(m, t, L::COLUMN_CELLS);
        m.spend(124);
        debris(m, t, &L::COLUMN_DEBRIS);
        stage_blit(m, L::COLUMN_STAGE_BLIT);
        m.spend(10 + 8);
        return tasks::finish(m);
    }
    tail(m, t)
}

// --- Compound wall (`$054254`…`$05447A`) --------------------------------

/// Wall variant `k` (0 is created by the compound; 1 comes from its own spawn
/// record). Original: `Prop_CompoundWall_054254` (and `+$2E`).
pub fn wall(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 1 { 144 } else { 122 } + 40);
    if k == 1 {
        place(m, t);
    }
    m.write_u8(t + L::VARIANT, k as u8);
    m.write_u16(t + L::HP, L::WALL_HP[k]);
    anim::start(m, t, L::S_WALL[k]);
    platforms::move_with_scene(m, t);
    scroll::blit_cells(m, t, L::WALL_CELLS[k]);
    m.write_u16(t + L::MARGIN, L::WALL_MARGIN);
    set_handler(m, t, L::WALL_LOOP);
    wall_loop(m)
}

fn wall_variant(m: &mut impl Memory, t: u32) -> usize {
    usize::from(m.read_u8(t + L::VARIANT) != 0)
}

/// Original: `Prop_CompoundWall_054254+$6E`.
pub fn wall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    m.write_u8(L::FRAME_FLAG, 0);
    scene_step(m, t);
    hit(m, t);
    if !above(m, t, L::WALL_DAMAGE_HP) {
        m.spend(72 + 28);
        sound::play(m, L::WALL_SND[0]);
        let c = spawner::install(m, t, L::WALL_DEBRIS);
        let k = wall_variant(m, t);
        if taken(m, k != 0, 16) {
            add16(m, c + L::X, L::WALL_SHIFT.wrapping_neg());
        }
        set_handler(m, t, L::WALL_DAMAGED);
    }
    tail(m, t)
}

/// Original: `Prop_CompoundWallDamaged_054338`.
pub fn wall_damaged(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let k = wall_variant(m, t);
    let cost = if branch(m, k != 0) { 36 } else { 46 };
    m.spend(cost + 28);
    enter(m, t, L::S_WALL_DAMAGED[k], L::WALL_DAMAGED_LOOP);
    wall_damaged_loop(m)
}

/// Original: `Prop_CompoundWallDamaged_054338+$2C`.
pub fn wall_damaged_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    m.write_u8(L::FRAME_FLAG, 0);
    scene_step(m, t);
    hit(m, t);
    if dead(m, t) {
        m.spend(52 + 124);
        sound::play(m, L::WALL_SND[1]);
        let k = wall_variant(m, t);
        if taken(m, k != 0, 16) {
            add16(m, t + L::X, L::WALL_SHIFT.wrapping_neg());
        }
        for d in L::WALL_WRECK_DEBRIS {
            let c = spawner::install(m, t, d);
            m.write_u16(c + L::PRIO, L::WALL_WRECK_PRIO);
        }
        set_handler(m, t, L::WALL_WRECK);
    }
    tail(m, t)
}

/// Wreck: points; variant 0 tells the compound (`+$20` = `$FF`) and 1 goes back
/// to its place. Removed on the next frame. Original:
/// `Prop_CompoundWallWreck_0543f8`.
pub fn wall_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let k = wall_variant(m, t);
    let cost = if branch(m, k != 0) { 108 } else { 130 };
    m.spend(cost + 28);
    score::award_attacker(m, t, L::WALL_POINTS[k]);
    if k == 0 {
        let p = m.read_u32(t + L::PARENT);
        m.write_u8(p + L::VARIANT, L::SHARED_DEAD);
    } else {
        add16(m, t + L::X, L::WALL_SHIFT);
    }
    anim::start(m, t, L::S_WALL_WRECK[k]);
    scroll::blit_cells(m, t, L::WALL_WRECK_CELLS[k]);
    set_handler(m, t, L::WALL_WRECK_LOOP);
    finish_loop(m)
}

/// One last frame, then removed. Original: `Prop_CompoundWallWreck_0543f8+$72`
/// (and `Prop_StallWreck_0547ca+$38`).
pub fn finish_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    scene_step(m, t);
    tasks::finish(m)
}

// --- Enclosure (`$05447E`…`$0545BE`) --------------------------------------

/// Creates the wall, the neon sign and the trigger, and waits. Original:
/// `Prop_Compound_Spawn_05447e`.
pub fn compound(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(212);
    place(m, t);
    m.write_u16(t + L::MARGIN, L::COMPOUND_MARGIN);
    for h in [L::WALL, L::NEON, L::TRIGGER] {
        let c = tasks::spawn(m, h, t);
        fort::place_child(m, t, c);
    }
    m.write_u8(t + L::VARIANT, 0);
    m.write_u8(t + L::SHARED, 0);
    compound_a(m)
}

/// Phase A (`+$21` = 0): goes to B when a child sets 1. Original:
/// `Prop_Compound_PhaseA_0544ca`.
pub fn compound_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u8(t + L::PHASE, L::PHASE_A);
    set_handler(m, t, L::COMPOUND_A_LOOP);
    compound_a_loop(m)
}

/// Original: `Prop_Compound_PhaseA_0544ca+$0C`.
pub fn compound_a_loop(m: &mut impl Machine) -> Flow {
    compound_phase(m, 1, L::COMPOUND_B)
}

/// Phase B (`+$21` = `$FF`): goes back to A when a child sets 2. Original:
/// `Prop_Compound_PhaseB_054518`.
pub fn compound_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u8(t + L::PHASE, L::PHASE_IDLE);
    set_handler(m, t, L::COMPOUND_B_LOOP);
    compound_b_loop(m)
}

/// Original: `Prop_Compound_PhaseB_054518+$0C`.
pub fn compound_b_loop(m: &mut impl Machine) -> Flow {
    compound_phase(m, 2, L::COMPOUND_A)
}

fn compound_phase(m: &mut impl Machine, next: u8, to: u32) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = m.read_u8(t + L::PHASE) == next;
    when(m, t, go, to);
    m.spend(16);
    let go = m.read_u8(t + L::SHARED) == L::SHARED_DEAD;
    when(m, t, go, L::COMPOUND_DONE);
    m.spend(16 + 56);
    let busy = tasks::has_children(m, t);
    if !branch(m, busy) {
        return tail(m, t);
    }
    m.spend(16);
    Flow::Return
}

/// Finished: waits until no children are left. Original:
/// `Prop_Compound_Done_054566`.
pub fn compound_done(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u8(t + L::PHASE, L::PHASE_IDLE);
    set_handler(m, t, L::COMPOUND_DONE_LOOP);
    compound_done_loop(m)
}

/// Original: `Prop_Compound_Done_054566+$0C`.
pub fn compound_done_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 56);
    let busy = tasks::has_children(m, t);
    if !branch(m, busy) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// On reaching its X, creates the group of soldiers with an offset and goes.
/// Original: `Prop_Compound_TriggerSpawn_054584`.
pub fn trigger(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::TRIGGER_LOOP);
    trigger_loop(m)
}

/// Original: `Prop_Compound_TriggerSpawn_054584+$06`.
pub fn trigger_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let far = (m.read_u16(t + L::X) as i16) > L::TRIGGER_X;
    if branch(m, far) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(92);
    let c = tasks::spawn(m, L::TRIGGER_SPAWN, t);
    fort::place_child(m, t, c);
    add16(m, c + L::X, L::TRIGGER_OFFSET.0);
    add16(m, c + L::Y, L::TRIGGER_OFFSET.1);
    tasks::finish(m)
}

// --- Neon sign (`$0545C0`…`$0546F2`, `$05509C`…`$055146`) ---------------

/// Waits to come on screen and is set up with an offset. Original:
/// `Prop_NeonSign_0545c0`.
pub fn neon(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let near = (m.read_u16(t + L::X) as i16) <= L::NEON_X;
    if !branch(m, near) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(224);
    anim::alloc_entry(m, t, L::NEON_GFX);
    m.write_u16(t + L::MARGIN, L::NEON_MARGIN);
    add16(m, t + L::X, L::NEON_OFFSET.0);
    add16(m, t + L::Y, L::NEON_OFFSET.1);
    m.write_u8(t + L::SHRINK_Y, 0xFF);
    m.write_u8(t + L::SHRINK_X, 0xFF);
    anim::set_attr_at(m, t, L::DEPTH_ATTR, L::NEON_DEPTH_Y);
    m.write_u8(t + L::FACING, 0);
    m.write_u16(t + L::HP, L::NEON_HP);
    anim::start(m, t, L::S_NEON[0]);
    m.write_u16(t + L::COUNT, 0);
    m.write_u8(t + L::FIX_DONE, 0);
    set_handler(m, t, L::NEON_LOOP);
    neon_loop(m)
}

/// Original: `Prop_NeonSign_0545c0+$72`.
pub fn neon_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    platforms::move_with_scene(m, t);
    anim::apply_depth(m, t);
    neon_fix(m, t);
    anim::step(m, t);
    hit(m, t);
    if dead(m, t) {
        m.spend(172);
        sound::play(m, L::NEON_SND);
        debris(m, t, &L::NEON_DEBRIS);
        set_handler(m, t, L::NEON_WRECK);
    }
    tail(m, t)
}

/// Original: `Prop_NeonSignWreck_0546ba`.
pub fn neon_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    enter(m, t, L::S_NEON[1], L::NEON_WRECK_LOOP);
    neon_wreck_loop(m)
}

/// Original: `Prop_NeonSignWreck_0546ba+$12`.
pub fn neon_wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    platforms::move_with_scene(m, t);
    anim::apply_depth(m, t);
    neon_fix(m, t);
    anim::step(m, t);
    tail(m, t)
}

/// Sign palettes: with the mission flag, dark once; otherwise, by the compound.
/// Original: `NeonSign_FixUpdate_05509c`.
pub fn neon_fix(m: &mut impl Memory, t: u32) {
    m.spend(16);
    let done = m.read_u8(t + L::FIX_DONE) != 0;
    if branch(m, done) {
        m.spend(16);
        return;
    }
    m.spend(24);
    let dark = m.read_u8(L::NEON_DARK_FLAG) != 0;
    if taken(m, dark, 60) {
        props::neon_tiles(m, t, L::NEON_DARKEN);
        let f = m.read_u8(L::NEON_DARK_FLAG);
        m.write_u8(t + L::FIX_DONE, f);
        return;
    }
    neon_fix_by_parent(m, t);
}

/// Compound finished: dark once (marked with `$7F`); in phase 1, steadily lit;
/// in the following ones, [`neon_phase2`]. Original:
/// `NeonSign_FixByParentPhase_0550c4`.
pub fn neon_fix_by_parent(m: &mut impl Memory, t: u32) {
    let p = m.read_u32(t + L::PARENT);
    let shared = m.read_u8(p + L::SHARED);
    m.spend(32);
    if branch(m, shared == L::SHARED_DARK) {
        m.spend(16);
        return;
    }
    m.spend(16);
    if !branch(m, shared != L::SHARED_DEAD) {
        m.spend(28 + 16);
        props::neon_tiles(m, t, L::NEON_DARKEN);
        m.write_u8(p + L::SHARED, L::SHARED_DARK);
        return;
    }
    m.spend(32);
    let idle = m.read_u8(p + L::PHASE) == L::PHASE_IDLE;
    if branch(m, idle) {
        m.spend(16);
        return;
    }
    add16(m, t + L::COUNT, 1);
    m.spend(44);
    let lit = m.read_u8(p + L::PHASE) == 1;
    if taken(m, lit, 32) {
        props::neon_tiles(m, t, L::NEON_LIT);
        return;
    }
    neon_phase2(m, t);
}

/// In the compound's phase 2, off; in the others, blinks. Original:
/// `NeonSign_FixPhase2_05510e`.
pub fn neon_phase2(m: &mut impl Memory, t: u32) {
    let p = m.read_u32(t + L::PARENT);
    m.spend(32);
    let off = m.read_u8(p + L::PHASE) == 2;
    if taken(m, off, 32) {
        props::neon_tiles(m, t, L::NEON_OFF);
        return;
    }
    neon_blink(m, t);
}

/// Every four frames, on or off by bit 2 of the counter. Original:
/// `NeonSign_FixBlink_055122`.
pub fn neon_blink(m: &mut impl Memory, t: u32) {
    let n = m.read_u16(t + L::COUNT);
    m.spend(20);
    if branch(m, n & 3 != 0) {
        m.spend(16);
        return;
    }
    m.spend(20);
    let cost = if branch(m, n & 4 != 0) { 16 } else { 26 };
    m.spend(cost + 16);
    props::neon_tiles(m, t, if n & 4 != 0 { L::NEON_OFF } else { L::NEON_ON });
}

// --- Stand (`$0546F4`…`$054818`) ---------------------------------------

/// Original: `Prop_Stall_0546f4`.
pub fn stall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(200);
    init(m, t, L::STALL_GFX, L::STALL_MARGIN, L::STALL_HP);
    anim::set_attr_at(m, t, L::DEPTH_ATTR, L::STALL_DEPTH_Y);
    enter(m, t, L::S_STALL[0], L::STALL_LOOP);
    stall_loop(m)
}

/// Original: `Prop_Stall_0546f4+$52`.
pub fn stall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    platforms::move_with_scene(m, t);
    anim::apply_depth(m, t);
    anim::step(m, t);
    hit(m, t);
    if dead(m, t) {
        m.spend(172);
        sound::play(m, L::STALL_SND);
        debris(m, t, &L::STALL_DEBRIS);
        set_handler(m, t, L::STALL_WRECK);
    }
    tail(m, t)
}

/// Wreck; if the camera has not passed `$390`, stamps the scene and its cells.
/// Removed on the next frame. Original: `Prop_StallWreck_0547ca`.
pub fn stall_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    platforms::move_with_scene(m, t);
    anim::start(m, t, L::S_STALL[1]);
    let near = (m.read_u16(L::CAMERA_X) as i16) < L::STALL_CAMERA_X;
    if taken(m, near, 16) {
        stage_blit(m, L::STALL_STAGE_BLIT);
        m.spend(36);
        scroll::blit_cells(m, t, L::STALL_CELLS);
    }
    m.spend(28);
    set_handler(m, t, L::STALL_WRECK_LOOP);
    stall_wreck_loop(m)
}

/// Original: `Prop_StallWreck_0547ca+$38`.
pub fn stall_wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    platforms::move_with_scene(m, t);
    anim::apply_depth(m, t);
    anim::step(m, t);
    tasks::finish(m)
}

// --- Fragile and breakable (`$05481C`…`$054A18`) ------------------------

/// Original: `Prop_Fragile_05481c`.
pub fn fragile(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(176);
    init(m, t, L::FRAGILE_GFX, L::FRAGILE_MARGIN, 1);
    enter(m, t, L::S_FRAGILE[0], L::FRAGILE_LOOP);
    fragile_loop(m)
}

/// Original: `Prop_Fragile_05481c+$44`.
pub fn fragile_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene_step(m, t);
    hit(m, t);
    if dead(m, t) {
        m.spend(116);
        debris(m, t, &L::FRAGILE_DEBRIS);
        set_handler(m, t, L::FRAGILE_BREAKING);
    }
    tail(m, t)
}

/// Original: `Prop_FragileBreaking_0548c8`.
pub fn fragile_breaking(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    sound::play(m, L::FRAGILE_SND);
    enter(m, t, L::S_FRAGILE[1], L::FRAGILE_BREAKING_LOOP);
    fragile_breaking_loop(m)
}

/// Original: `Prop_FragileBreaking_0548c8+$1C`.
pub fn fragile_breaking_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let go = scene_step(m, t);
    when(m, t, go, L::FRAGILE_WRECK);
    tail(m, t)
}

/// Original: `Prop_FragileWreck_05490c`.
pub fn fragile_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    platforms::move_with_scene(m, t);
    score::award_attacker(m, t, L::FRAGILE_POINTS);
    scroll::blit_cells(m, t, L::FRAGILE_CELLS);
    enter(m, t, L::S_FRAGILE[2], L::FRAGILE_WRECK_LOOP);
    wreck_loop(m)
}

/// Original: `Prop_Breakable_05495a`.
pub fn breakable(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(176);
    init(m, t, L::BREAKABLE_GFX, L::BREAKABLE_MARGIN, 1);
    enter(m, t, L::S_BREAKABLE, L::BREAKABLE_LOOP);
    breakable_loop(m)
}

/// The hits do not sound. Original: `Prop_Breakable_05495a+$44`.
pub fn breakable_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene_step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 16) {
        clear13(m, t, L::HIT);
    }
    if dead(m, t) {
        m.spend(190 + 8);
        sound::play(m, L::BREAKABLE_SND);
        scroll::blit_cells(m, t, L::BREAKABLE_CELLS);
        debris(m, t, &L::BREAKABLE_DEBRIS);
        return tasks::finish(m);
    }
    tail(m, t)
}

// --- By hits and small (`$054A1A`…`$054C0C`) -----------------------------

/// Original: `Prop_HitStages_054a1a`.
pub fn hit_stages(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(188);
    init(m, t, L::STAGES_GFX, L::STAGES_MARGIN, L::STAGES_HP);
    m.write_u8(t + L::BYTE_44, L::STAGES_44);
    enter(m, t, L::S_STAGES, L::STAGES_LOOP);
    hit_stages_loop(m)
}

/// Each hit changes the drawing to that of `+$72` (which nobody sets: whatever
/// the spawn record leaves). Original: `Prop_HitStages_054a1a+$4A`.
pub fn hit_stages_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let go = scene_step(m, t);
    if taken(m, go, 36) {
        anim::start(m, t, L::S_STAGES);
    }
    m.spend(16);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 102) {
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        clear13(m, t, L::HIT);
        let k = m.read_u16(t + L::COUNT).wrapping_shl(2) as i16 as u32;
        let s = m.read_u32(L::STAGES_SCRIPTS.wrapping_add(k));
        if taken(m, s != L::NO_SCRIPT, 16) {
            anim::start(m, t, s);
        }
    }
    m.spend(16);
    let dead = fort::dead(m, t);
    if taken(m, dead, 174 + 8) {
        score::award_attacker(m, t, L::STAGES_POINTS);
        clear13(m, t, L::ALIVE);
        sound::play(m, L::STAGES_SND);
        debris(m, t, &L::STAGES_DEBRIS);
        return tasks::finish(m);
    }
    tail(m, t)
}

/// Original: `Prop_Small_054b1c`.
pub fn small(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(176);
    init(m, t, L::SMALL_GFX, L::SMALL_MARGIN, L::SMALL_HP);
    enter(m, t, L::S_SMALL[0], L::SMALL_LOOP);
    small_loop(m)
}

/// Original: `Prop_Small_054b1c+$44`.
pub fn small_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene_step(m, t);
    hit(m, t);
    if dead(m, t) {
        m.spend(172);
        sound::play(m, L::SMALL_SND);
        debris(m, t, &L::SMALL_DEBRIS);
        set_handler(m, t, L::SMALL_WRECK);
    }
    tail(m, t)
}

/// Original: `Prop_SmallWreck_054bde`.
pub fn small_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    enter(m, t, L::S_SMALL[1], L::SMALL_WRECK_LOOP);
    wreck_loop(m)
}

// --- Health by difficulty (`$054C0E`…`$054CF0`) --------------------------

/// Original: `Prop_ScaledHP_054c0e`.
pub fn scaled(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(208);
    place(m, t);
    platforms::move_with_scene(m, t);
    scroll::blit_cells(m, t, L::SCALED_CELLS[0]);
    m.write_u16(t + L::MARGIN, L::SCALED_MARGIN);
    let v = soldier::by_difficulty(m, t, L::SCALED_HP);
    m.write_u16(t + L::HP, v);
    enter(m, t, L::S_SCALED, L::SCALED_LOOP);
    scaled_loop(m)
}

/// On bursting it does not turn off its collision (it is removed at once).
/// Original: `Prop_ScaledHP_054c0e+$44`.
pub fn scaled_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    m.write_u8(L::FRAME_FLAG, 0);
    scene_step(m, t);
    hit(m, t);
    m.spend(16);
    let dead = fort::dead(m, t);
    if taken(m, dead, 76) {
        score::award_attacker(m, t, L::SCALED_POINTS);
        sound::play(m, L::SCALED_SND);
        scroll::blit_cells(m, t, L::SCALED_CELLS[1]);
        m.spend(36);
        blit(m, L::SCALED_BLIT);
        m.spend(126);
        debris(m, t, &L::SCALED_DEBRIS);
        return tasks::finish(m);
    }
    tail(m, t)
}

// --- By phases (`$054CF2`…`$054FB8`) ------------------------------------

/// Variant `k` (0–3 create the campers' tent on their right; 4 does not
/// collide). Original: `Prop_MultiStage_054cf2` (+`$20`·k).
pub fn multi(m: &mut impl Machine, k: u16) -> Flow {
    let t = m.task_register();
    place(m, t);
    m.write_u16(t + L::COUNT, k);
    let plain = k == L::MULTI_PLAIN;
    m.spend(if plain { 80 } else { 90 } + 36 + 152 + 28);
    anim::start(m, t, L::S_MULTI[usize::from(plain)]);
    anim::alloc_entry(m, t, L::MULTI_GFX);
    if taken(m, !plain, 92) {
        let c = tasks::spawn(m, L::MULTI_CHILD, t);
        fort::place_child(m, t, c);
        let k = m.read_u16(t + L::COUNT) as u8;
        m.write_u8(c + L::CHILD_VARIANT, k);
        add16(m, c + L::X, L::MULTI_CHILD_DX);
    }
    m.write_u16(t + L::MARGIN, L::MULTI_MARGIN);
    m.write_u8(t + L::SHRINK_Y, 0xFF);
    m.write_u8(t + L::SHRINK_X, 0xFF);
    m.write_u8(t + L::FACING, 0);
    let v = soldier::by_difficulty(m, t, L::MULTI_HP).wrapping_add(L::MULTI_HP_EXTRA);
    m.write_u16(t + L::HP, v);
    m.write_u8(t + L::VARIANT, 0);
    let plain = multi_plain(m, t);
    if taken(m, plain, 32) {
        m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    }
    set_handler(m, t, L::MULTI_LOOP);
    multi_loop(m)
}

fn multi_plain(m: &mut impl Memory, t: u32) -> bool {
    m.read_u16(t + L::COUNT) == L::MULTI_PLAIN
}

/// Script of `table` for the variant (if any).
fn multi_script(m: &mut impl Memory, t: u32, table: u32) {
    let k = m.read_u16(t + L::COUNT).wrapping_shl(2) as i16 as u32;
    let s = m.read_u32(table.wrapping_add(k));
    if taken(m, s != L::NO_SCRIPT, 16) {
        anim::start(m, t, s);
    }
}

/// Original: `Prop_MultiStage_054cf2+$120`.
pub fn multi_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene_step(m, t);
    let plain = multi_plain(m, t);
    if !branch(m, plain) {
        m.spend(16);
        hit(m, t);
        if !above(m, t, L::MULTI_DAMAGE_HP[0]) {
            m.spend(48);
            sound::play(m, L::MULTI_SND[0]);
            set_handler(m, t, L::MULTI_DAMAGED);
        }
    }
    tail(m, t)
}

/// Original: `Prop_MultiStageDamaged_054e70`.
pub fn multi_damaged(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(50 + 28);
    multi_script(m, t, L::MULTI_SCRIPTS[0]);
    set_handler(m, t, L::MULTI_DAMAGED_LOOP);
    multi_damaged_loop(m)
}

/// Original: `Prop_MultiStageDamaged_054e70+$26`.
pub fn multi_damaged_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene_step(m, t);
    hit(m, t);
    if !above(m, t, L::MULTI_DAMAGE_HP[1]) {
        m.spend(48);
        sound::play(m, L::MULTI_SND[0]);
        set_handler(m, t, L::MULTI_CRITICAL);
    }
    tail(m, t)
}

/// Original: `Prop_MultiStageCritical_054eea`.
pub fn multi_critical(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(50 + 28);
    multi_script(m, t, L::MULTI_SCRIPTS[1]);
    set_handler(m, t, L::MULTI_CRITICAL_LOOP);
    multi_critical_loop(m)
}

/// Original: `Prop_MultiStageCritical_054eea+$26`.
pub fn multi_critical_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene_step(m, t);
    hit(m, t);
    if dead(m, t) {
        m.spend(64);
        sound::play(m, L::MULTI_SND[1]);
        set_handler(m, t, L::MULTI_WRECK);
    }
    tail(m, t)
}

/// Original: `Prop_MultiStageWreck_054f6a`.
pub fn multi_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(70 + 28);
    score::award_attacker(m, t, L::MULTI_POINTS);
    multi_script(m, t, L::MULTI_SCRIPTS[2]);
    set_handler(m, t, L::MULTI_WRECK_LOOP);
    wreck_loop(m)
}

// --- Blocker (`$05504A`…`$05509A`) -----------------------------------

/// Only pushes the players. Original: `Prop_Blocker_05504a`.
pub fn blocker(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    place(m, t);
    anim::alloc_entry(m, t, L::BLOCKER_GFX);
    let f = m.read_u8(t + L::FLAGS12);
    m.write_u8(t + L::FLAGS12, f | L::BLOCKS);
    m.write_u16(t + L::PRIO, L::BLOCKER_PRIO);
    m.write_u16(t + L::MARGIN, L::BLOCKER_MARGIN);
    m.write_u32(t + L::CONTACT_BOX, L::BLOCKER_BOX);
    set_handler(m, t, L::BLOCKER_LOOP);
    blocker_loop(m)
}

/// Original: `Prop_Blocker_05504a+$34`.
pub fn blocker_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    tail(m, t)
}

// --- Door (`$0534D8`…`$0536AA`) ---------------------------------------

/// Original: `Prop_Gate_0534d8`.
pub fn gate(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(140);
    place(m, t);
    anim::alloc_entry(m, t, L::GATE_GFX);
    m.write_u16(t + L::MARGIN, L::GATE_MARGIN);
    m.write_u16(t + L::HP, L::GATE_HP);
    enter(m, t, L::S_GATE[0], L::GATE_LOOP);
    gate_loop(m)
}

fn gate_x(m: &mut impl Memory, t: u32) -> i16 {
    m.read_u16(t + L::X) as i16
}

/// Far away (on the right) it cannot be hit. Original: `Prop_Gate_0534d8+$32`.
pub fn gate_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene_step(m, t);
    let far = gate_x(m, t) > L::GATE_X_MAX;
    if branch(m, far) {
        m.spend(48);
        clear13(m, t, L::HIT);
        clear13(m, t, L::ALIVE);
        return Flow::Return;
    }
    m.spend(16);
    let near = gate_x(m, t) >= L::GATE_X_MIN;
    if taken(m, near, 16) {
        hit(m, t);
        if dead(m, t) {
            m.spend(136);
            sound::play(m, L::GATE_SND[0]);
            debris(m, t, &L::GATE_DEBRIS[..2]);
            set_handler(m, t, L::GATE_STAGE2);
        }
    }
    tail(m, t)
}

fn gate_side(m: &mut impl Memory, t: u32) -> usize {
    usize::from(m.read_u16(t + L::PRIO) != 0)
}

/// Original: `Prop_GateStage2_05359e`.
pub fn gate_stage2(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let k = gate_side(m, t) * 2;
    let side = branch(m, k < 2);
    m.spend(16);
    gate_debris(m, k);
    m.spend(if side { 0 } else { 10 } + 76);
    m.write_u16(t + L::HP, L::GATE_HP);
    enter(m, t, L::S_GATE[1], L::GATE_STAGE2_LOOP);
    gate_stage2_loop(m)
}

/// Original: `Prop_GateStage2_05359e+$2E`.
pub fn gate_stage2_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene_step(m, t);
    let near = gate_x(m, t) >= L::GATE_X_MIN;
    if taken(m, near, 16) {
        hit(m, t);
        if dead(m, t) {
            m.spend(172);
            sound::play(m, L::GATE_SND[1]);
            debris(m, t, &L::GATE_DEBRIS);
            set_handler(m, t, L::GATE_WRECK);
        }
    }
    tail(m, t)
}

/// Original: `Prop_GateWreck_053652`.
pub fn gate_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36);
    score::award_attacker(m, t, L::GATE_POINTS);
    let k = gate_side(m, t) * 2 + 1;
    let side = branch(m, k < 2);
    m.spend(16);
    gate_debris(m, k);
    m.spend(if side { 0 } else { 10 } + 96);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    enter(m, t, L::S_GATE[2], L::GATE_WRECK_LOOP);
    wreck_loop(m)
}

/// Paints rubble `k` (A, B, C or D) of the gate. Original:
/// `Prop_GateDebrisA_053ee2` … `Prop_GateDebrisD_053f54`.
pub fn gate_debris(m: &mut impl Machine, k: usize) {
    for cmd in L::GATE_BLITS[k] {
        m.spend(36);
        blit(m, cmd);
    }
    m.spend(16);
}

// --- Auxiliares (`helpers_0539f0.s`) ------------------------------------

/// The first time (`+$21` = 0), bonus marker with an offset. Original:
/// `Prop_SpawnBonusOnce_053d2c` (leaves the marker in `a0`).
pub fn bonus_once(m: &mut impl Memory, t: u32) -> Option<u32> {
    m.spend(16 + 16);
    let done = m.read_u8(t + L::PHASE) != 0;
    if branch(m, done) {
        return None;
    }
    m.spend(60);
    m.write_u8(t + L::PHASE, L::BONUS_DONE);
    let c = score::bonus_popup(m, t);
    add16(m, c + L::X, L::BONUS_OFFSET.0.wrapping_neg());
    add16(m, c + L::Y, L::BONUS_OFFSET.1);
    Some(c)
}

/// While `+$72` is positive, alternates the drawing between `+$16` and `+$18`;
/// otherwise, `+$16`. Original: `Prop_ToggleSpriteByTimer_053d50`.
pub fn toggle_sprite(m: &mut impl Memory, t: u32) {
    let n = m.read_u16(t + L::COUNT);
    m.spend(16 + 36);
    if !branch(m, n as i16 <= 0) {
        m.spend(24);
        branch(m, n & 1 == 0);
    }
    let from = if (n as i16) > 0 && n & 1 == 0 { L::SPRITE_B } else { L::SPRITE_A };
    let v = m.read_u16(t + from);
    m.write_u16(t + L::SPRITE_ENTRY, v);
}

// --- Fortress crate (`$04F4EE`…`$04F5B4`) --------------------------------

/// Original: `Prop_Crate_04f4ee`.
pub fn crate_prop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(156);
    place(m, t);
    m.write_u16(t + L::MARGIN, L::CRATE_MARGIN);
    m.write_u8(t + L::SHRINK_Y, 0xFF);
    m.write_u8(t + L::SHRINK_X, 0xFF);
    m.write_u8(t + L::FACING, 0);
    m.write_u16(t + L::HP, L::CRATE_HP);
    m.write_u32(t + L::HITBOX, L::CRATE_HITBOX);
    set_handler(m, t, L::CRATE_LOOP);
    crate_loop(m)
}

/// On bursting: explosion on its right, repaint, its attack list (one pass) and
/// removed on the next frame. Original: `Prop_Crate_04f4ee+$38`.
pub fn crate_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    hit(m, t);
    m.spend(16);
    let dead = fort::dead(m, t);
    if taken(m, dead, 104) {
        let c = tasks::spawn(m, L::CRATE_EXPLOSION, t);
        fort::place_child(m, t, c);
        add16(m, c + L::X, L::CRATE_EXPLOSION_DX);
        blit(m, L::CRATE_BLIT);
        m.spend(36);
        scroll::blit_cells(m, t, L::CRATE_CELLS);
        m.spend(138);
        m.write_u32(t + L::ATTACKS, L::CRATE_ATTACKS);
        slug::clear_flags13(m, t);
        slug::clear_flags13(m, t);
        hits::run_attack_list(m, t);
        set_handler(m, t, L::CRATE_DONE);
        return Flow::Return;
    }
    tail(m, t)
}

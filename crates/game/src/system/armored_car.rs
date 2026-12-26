//! Armored car of scene 4: waits off screen until it enters, takes hits through
//! two damage states (each with its smoke and script) and, when it blows up,
//! paints its wreck, drops an explosion box and leaves debris. It carries a
//! child turret that copies its position and changes script with the parent's
//! state. Original: `asm/enemies/bosses/fort_scene4_0865be.s`
//! (`ArmoredCar_Init_0877d4` … `ArmoredCar_Turret_087aa0`).

use super::{anim, contact, fort, hits, platforms, scroll, score, slug, soldier, sound, spawner, tasks};
use crate::cycles::{branch, taken};
use crate::layout::{armored_car as L, fort as F, task as T};
use crate::mem::{Flow, Machine};

/// Setup: placed from its record, creates the turret and waits to enter.
/// Original: `ArmoredCar_Init_0877d4`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(224);
    let rec = m.read_u32(t + F::REC_PTR);
    fort::place_from_record(m, t, rec);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u8(t + F::SHRINK_Y, F::FULL_SIZE);
    m.write_u8(t + F::SHRINK_X, F::FULL_SIZE);
    m.write_u8(t + F::FLIP, 0);
    m.write_u16(t + F::MARGIN, L::MARGIN);
    m.write_u16(t + F::ATTR, 0);
    anim::start(m, t, L::SCRIPT);
    let c = tasks::spawn(m, L::TURRET, t);
    fort::place_child(m, t, c);
    m.write_u32(t + T::HANDLER, L::WAIT);
    wait(m)
}

/// To the right of `ENGAGE_X` it only moves with the scene. Original:
/// `ArmoredCar_Init_0877d4` (from `$087828`).
pub fn wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let near = (m.read_u16(t + F::X) as i16) < L::ENGAGE_X;
    if branch(m, near) {
        return engage(m);
    }
    m.spend(64);
    m.write_u8(L::EDGE_ENABLE, 0);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    Flow::Return
}

/// Starts fighting: health by difficulty and contact box. Original:
/// `ArmoredCar_Engage_087846`.
pub fn engage(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(140);
    let f = m.read_u8(t + F::FLAGS2) & !(F::HIT | F::DEAD);
    m.write_u8(t + F::FLAGS2, f);
    let hp = soldier::by_difficulty(m, t, L::HP_TABLE).wrapping_add(L::HP_BASE);
    m.write_u16(t + F::HP, hp);
    m.write_u32(t + L::CONTACT_BOX, L::CONTACT);
    m.write_u32(t + T::HANDLER, L::RUN);
    run(m)
}

/// Common part of every frame: moves, pushes the players, animates and sounds
/// when hit.
fn frame(m: &mut impl Machine, t: u32) {
    m.spend(80);
    m.write_u8(L::EDGE_ENABLE, 0);
    platforms::move_with_scene(m, t);
    contact::touch_players(m, t);
    anim::step(m, t);
    let hit = fort::take_hit(m, t, Some(F::HIT_SOUNDS));
    if taken(m, hit, 52) {
        fort::clear_hit(m, t);
    }
}

/// When health drops below `hp`, puffs `smoke` and goes to `next`.
fn damage_stage(m: &mut impl Machine, t: u32, hp: i16, smoke: u32, next: u32) -> Flow {
    frame(m, t);
    m.spend(16);
    let go = m.read_u16(t + F::HP) as i16 <= hp;
    if taken(m, go, 64) {
        spawner::install(m, t, smoke);
        m.write_u32(t + T::HANDLER, next);
    }
    m.spend(16);
    leave_if_off(m, t)
}

fn leave_if_off(m: &mut impl Machine, t: u32) -> Flow {
    let off = fort::off_left(m, t);
    if !branch(m, !off) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Original: `ArmoredCar_Engage_087846` (from `$087876`).
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    damage_stage(m, t, L::DAMAGED1_HP, L::DAMAGED1_SMOKE, L::DAMAGED1)
}

fn damaged(m: &mut impl Machine, script: u32, next: u32) -> u32 {
    let t = m.task_register();
    m.spend(84);
    sound::play(m, L::SND_DAMAGED);
    anim::start(m, t, script);
    m.write_u32(t + T::HANDLER, next);
    t
}

/// Original: `ArmoredCar_Damaged1_0878d8`.
pub fn damaged1(m: &mut impl Machine) -> Flow {
    damaged(m, L::DAMAGED1_SCRIPT, L::DAMAGED1_RUN);
    damaged1_run(m)
}

pub fn damaged1_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    damage_stage(m, t, L::DAMAGED2_HP, L::DAMAGED2_SMOKE, L::DAMAGED2)
}

/// Original: `ArmoredCar_Damaged2_087956`.
pub fn damaged2(m: &mut impl Machine) -> Flow {
    damaged(m, L::DAMAGED2_SCRIPT, L::DAMAGED2_RUN);
    damaged2_run(m)
}

/// Blows up when it dies: sound, smoke, wreck on the layer, explosion box, and
/// turns into debris. Original: `ArmoredCar_Damaged2_087956` (from `$087972`).
pub fn damaged2_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    frame(m, t);
    m.spend(16);
    let go = fort::dead(m, t);
    // With the 16 of the `rts` at `$0434DC`, which does nothing.
    if taken(m, go, 256 + 16) {
        sound::play(m, L::SND_BLAST);
        for &s in L::BLAST_SMOKE.iter() {
            spawner::install(m, t, s);
        }
        for &cells in L::WRECK_CELLS.iter() {
            scroll::blit_cells(m, t, cells);
        }
        let c = tasks::spawn(m, L::BLAST_BOX, t);
        anim::copy_sprite_pos(m, t, c);
        m.write_u32(t + T::HANDLER, L::WRECK);
    }
    m.spend(16);
    leave_if_off(m, t)
}

/// Debris: points for whoever destroyed it, no hit box. Original:
/// `ArmoredCar_Wreck_087a18`.
pub fn wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    score::award_attacker(m, t, L::WRECK_POINTS);
    m.write_u32(t + F::HITBOX, F::NO_HITBOX);
    anim::start(m, t, L::WRECK_SCRIPT);
    m.write_u32(t + T::HANDLER, L::WRECK_RUN);
    wreck_run(m)
}

pub fn wreck_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    leave_if_off(m, t)
}

/// Explosion box: attacks for 17 frames and is removed. Original:
/// `ArmoredCar_BlastBox_087a62`.
pub fn blast_box(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + L::TIMER, L::BLAST_FRAMES);
    m.write_u32(t + T::HANDLER, L::BLAST_RUN);
    blast_box_run(m)
}

pub fn blast_box_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    platforms::move_with_scene(m, t);
    m.write_u32(t + L::ATTACKS, L::BLAST_ATTACKS);
    slug::clear_flags13(m, t);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if !branch(m, (n as i16) >= 0) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Turret: fixed depth, follows its parent. Original:
/// `ArmoredCar_Turret_087aa0`.
pub fn turret(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u8(t + F::SHRINK_Y, F::FULL_SIZE);
    m.write_u8(t + F::SHRINK_X, F::FULL_SIZE);
    m.write_u8(t + F::FLIP, 0);
    anim::set_attr_at(m, t, L::TURRET_ATTR, L::TURRET_Y);
    m.write_u32(t + T::HANDLER, L::TURRET_RUN);
    turret_run(m)
}

/// Copies the parent's position and sets the script for its state; leaves with
/// the parent.
pub fn turret_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    let owner = m.read_u32(t + T::OWNER);
    for off in [F::X, F::Y] {
        let v = m.read_u16(owner + off);
        m.write_u16(t + off, v);
    }
    let state = m.read_u8(owner + F::VARIANT);
    if branch(m, state == L::TURRET_GONE) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(38);
    let script = m.read_u32(L::TURRET_SCRIPTS + u32::from(state) * 4);
    if taken(m, script != F::NO_ANIM, 16) {
        anim::start(m, t, script);
    }
    m.spend(42);
    anim::step(m, t);
    Flow::Return
}

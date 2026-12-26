//! Helicopter of scene 4: enters from the right with fixed health (it cannot be
//! damaged while arriving), approaches, hovers watching its event list and, as
//! its health drops, goes through two damage states until it crashes (points,
//! explosion, wreck painted on the layer and smoke). The rotor alternates its
//! pair of tiles; faster after a hit. It carries a child dropper that leaves a
//! ledge with a soldier and explodes when the helicopter dies. Original:
//! `asm/enemies/bosses/fort_scene4_0865be.s` (`Heli_Init_087b1c` …
//! `Heli_Dropper_087eae`, `Heli_RotorAnim_0883ec`).

use super::{anim, contact, events, fort, platforms, scroll, score, soldier, sound, spawner, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{fort as F, heli as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn clear_bits(m: &mut impl Memory, a: u32, bits: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v & !bits);
}

/// Rotor: alternates the pair of tiles every 16 frames, or every 4 while the
/// flash of a hit lasts (which it counts down). Original:
/// `Heli_RotorAnim_0883ec`.
pub fn rotor(m: &mut impl Memory, t: u32) {
    let frame = m.read_u8(L::FRAME);
    let blinking = m.read_u16(t + L::BLINK) as i16 > 0;
    m.spend(32 + 8 + 16);
    let mask = if branch(m, !blinking) { 0xF } else { 3 };
    if !taken(m, frame & mask == 0, 56) {
        return;
    }
    let [cur, a, b] = L::ROTOR;
    let old_b = m.read_u16(t + b);
    let old_a = m.read_u16(t + a);
    m.write_u16(t + b, old_a);
    m.write_u16(t + a, old_b);
    m.write_u16(t + cur, old_b);
    if blinking {
        m.spend(12);
        let n = m.read_u16(t + L::BLINK).wrapping_sub(1);
        m.write_u16(t + L::BLINK, n);
    }
}

/// Common part of every frame in flight: pushes the players, moves with the
/// scene, rotor, script (returns whether it ended) and hits (with their sound
/// and the rotor's fast blink).
fn frame(m: &mut impl Machine, t: u32) -> bool {
    m.spend(80);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    rotor(m, t);
    let done = anim::step(m, t);
    let hit = fort::take_hit(m, t, Some(L::HIT_SOUNDS));
    if taken(m, hit, 64) {
        clear_bits(m, t + L::FLAGS2, L::HIT);
        m.write_u16(t + L::BLINK, L::BLINK_FRAMES);
    }
    done
}

/// While entering, neither dies nor loses health.
fn invulnerable(m: &mut impl Memory, t: u32) {
    m.spend(28);
    clear_bits(m, t + L::FLAGS2, L::DEAD_BIT);
    m.write_u16(t + L::HP, L::HP_BASE);
}

/// If it leaves on the left is removed, telling its children (and, once it
/// watches its events, the watcher too).
fn leave_if_off(m: &mut impl Machine, t: u32, watching: bool) -> Flow {
    m.spend(16);
    let off = fort::off_left(m, t);
    if taken(m, off, if watching { 32 } else { 20 }) {
        if watching {
            m.write_u8(t + u32::from(L::WATCH_FLAG), 0xFF);
        }
        m.write_u8(t + L::STATE, L::DEAD);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Setup from a scene record. Original: `Heli_Init_087b1c`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let rec = m.read_u32(t + F::REC_PTR);
    fort::place_from_record(m, t, rec);
    start_template(m)
}

/// Setup: graphics, health, script, dropper, its silhouette on the layer and
/// contact box. Original: `Heli_InitTmpl_087b26`.
pub fn start_template(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(368);
    platforms::move_with_scene(m, t);
    for g in L::GFX {
        anim::alloc_entry(m, t, g);
    }
    for s in L::SHRINK {
        m.write_u8(t + s, 0xFF);
    }
    m.write_u8(t + L::FLIP, 0);
    m.write_u16(t + L::MARGIN, L::MARGIN_INIT);
    let hp = soldier::by_difficulty(m, t, L::HP_TABLE).wrapping_add(L::HP_BASE);
    m.write_u16(t + L::HP, hp);
    m.write_u16(t + L::BLINK, 0);
    m.write_u8(t + L::STATE, 0);
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    anim::start(m, t, L::SCRIPT);
    let c = tasks::spawn(m, L::DROPPER, t);
    fort::place_child(m, t, c);
    scroll::blit_cells(m, t, L::CELLS);
    m.write_u32(t + L::CONTACT_BOX, L::CONTACT);
    set_handler(m, t, L::RUN);
    run(m)
}

/// Comes in until past `APPROACH_X`. Original: `Heli_InitTmpl_087b26+$90`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    frame(m, t);
    invulnerable(m, t);
    let go = m.read_u16(t + L::X) as i16 <= L::APPROACH_X;
    when(m, t, go, L::APPROACH);
    leave_if_off(m, t, false)
}

/// Approaches until its script ends. Original: `Heli_Approach_087c22`.
pub fn approach(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::APPROACH_SCRIPT);
    set_handler(m, t, L::APPROACH_RUN);
    approach_run(m)
}

/// Original: `Heli_Approach_087c22+$12`.
pub fn approach_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let go = frame(m, t);
    when(m, t, go, L::HOVER);
    invulnerable(m, t);
    leave_if_off(m, t, false)
}

/// In flight: starts watching its events. Original: `Heli_Hover_087c9a`.
pub fn hover(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    m.write_u8(t + u32::from(L::WATCH_FLAG), 0);
    events::spawn_watch(m, L::WATCH_LIST, L::WATCH_FLAG);
    set_handler(m, t, L::HOVER_RUN);
    hover_run(m)
}

/// A state in flight: goes to `next` when the health drops from `hp`.
fn stage(m: &mut impl Machine, hp: i16, next: u32) -> Flow {
    let t = m.task_register();
    m.spend(16);
    frame(m, t);
    let go = m.read_u16(t + L::HP) as i16 <= hp;
    when(m, t, go, next);
    leave_if_off(m, t, true)
}

/// Original: `Heli_Hover_087c9a+$1C`.
pub fn hover_run(m: &mut impl Machine) -> Flow {
    stage(m, L::DAMAGED1_HP, L::DAMAGED1)
}

fn damaged(m: &mut impl Machine, script: u32, next: u32) {
    let t = m.task_register();
    m.spend(84);
    sound::play(m, L::SND_DAMAGED);
    anim::start(m, t, script);
    set_handler(m, t, next);
}

/// Original: `Heli_Damaged1_087d1c`.
pub fn damaged1(m: &mut impl Machine) -> Flow {
    damaged(m, L::DAMAGED1_SCRIPT, L::DAMAGED1_RUN);
    damaged1_run(m)
}

/// Original: `Heli_Damaged1_087d1c+$1C`.
pub fn damaged1_run(m: &mut impl Machine) -> Flow {
    stage(m, L::DAMAGED2_HP, L::DAMAGED2)
}

/// Original: `Heli_Damaged2_087d9e`.
pub fn damaged2(m: &mut impl Machine) -> Flow {
    damaged(m, L::DAMAGED2_SCRIPT, L::DAMAGED2_RUN);
    damaged2_run(m)
}

/// Crashes on dying. Original: `Heli_Damaged2_087d9e+$1C`.
pub fn damaged2_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    frame(m, t);
    let go = fort::dead(m, t);
    when(m, t, go, L::CRASH);
    leave_if_off(m, t, true)
}

/// Original: `Heli_Crash_087e20`.
pub fn crash(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(304);
    score::award_attacker(m, t, L::CRASH_POINTS);
    sound::play(m, L::SND_CRASH);
    platforms::move_with_scene(m, t);
    m.write_u8(t + u32::from(L::WATCH_FLAG), 0xFF);
    m.write_u8(t + L::STATE, L::DEAD);
    let c = tasks::spawn(m, L::CRASH_BLAST, t);
    fort::place_child(m, t, c);
    scroll::blit_cells(m, t, L::CRASH_CELLS);
    for s in L::CRASH_SMOKE {
        spawner::install(m, t, s);
    }
    anim::start(m, t, L::CRASH_SCRIPT);
    set_handler(m, t, L::CRASH_RUN);
    crash_run(m)
}

/// Falls with the scene until it leaves on the left. Original:
/// `Heli_Crash_087e20+$70`.
pub fn crash_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let out = fort::off_left(m, t);
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

fn spawn_ahead(m: &mut impl Machine, t: u32, routine: u32) -> u32 {
    let c = tasks::spawn(m, routine, t);
    fort::place_child(m, t, c);
    let x = m.read_u16(c + L::X).wrapping_add(L::LEDGE_DX);
    m.write_u16(c + L::X, x);
    c
}

/// Dropper: leaves the ledge (which withdraws when it sets `DROPPED`).
/// Original: `Heli_Dropper_087eae`.
pub fn dropper(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(236);
    anim::alloc_entry(m, t, L::DROPPER_GFX);
    for s in L::SHRINK {
        m.write_u8(t + s, 0xFF);
    }
    m.write_u8(t + L::FLIP, 0);
    m.write_u16(t + L::ATTR, L::DROPPER_ATTR);
    anim::start(m, t, L::DROPPER_SCRIPT);
    m.write_u8(t + L::DROPPED, 0);
    let c = spawn_ahead(m, t, L::LEDGE);
    m.write_u8(c + L::C_WIDTH, L::LEDGE_WIDTH);
    m.write_u8(c + L::C_FLAG, L::LEDGE_FLAG);
    set_handler(m, t, L::DROPPER_RUN);
    dropper_run(m)
}

/// Follows the helicopter; when that dies, withdraws the ledge and explodes.
/// Original: `Heli_Dropper_087eae+$5E`.
pub fn dropper_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let o = m.read_u32(t + T::OWNER);
    let dead = m.read_u8(o + L::STATE) == L::DEAD;
    if taken(m, dead, 88) {
        m.write_u8(t + L::DROPPED, 0xFF);
        spawn_ahead(m, t, L::DROPPER_BLAST);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

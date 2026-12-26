//! Mission 3 barricade: invulnerable until it enters the screen (X ≤ `$50`);
//! then it arms itself and changes script in stages as it loses health. In the
//! last one it drops the debris and disappears once it has no children left.
//! Original: `Barricade_Init_088114` … `Barricade_Stage5_088390`
//! (`$088114`–`$0883EC`).

use super::{anim, events, fort, manual_icons, motion, platforms, spawner, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{barricade as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Hit: sound, and clears the flag.
fn hit(m: &mut impl Memory, t: u32) {
    let go = fort::hit_side(m, t).is_some();
    if taken(m, go, 52) {
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        let f = m.read_u8(t + L::FLAGS_13);
        m.write_u8(t + L::FLAGS_13, f & !(1 << 3));
    }
}

/// Full health and cannot die while not armed.
fn immortal(m: &mut impl Memory, t: u32) {
    m.write_u16(t + L::HP, L::FULL_HP);
    let f = m.read_u8(t + L::FLAGS_13);
    m.write_u8(t + L::FLAGS_13, f & !1);
}

fn off_left_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let off = fort::off_left(m, t);
    if !branch(m, !off) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Original: `Barricade_Init_088114`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(172);
    let rec = m.read_u32(t + L::RECORD);
    fort::place_from_record(m, t, rec);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u8(t + 0x32, 0xFF);
    m.write_u8(t + 0x33, 0xFF);
    m.write_u16(t + L::TIMER, 0x40);
    m.write_u16(t + L::HP, L::FULL_HP);
    m.write_u16(t + L::ATTR, 0x8000);
    manual_icons::stop_motion(m, t);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    set_handler(m, t, L::LOOP);
    wait_loop(m)
}

/// Original: `Barricade_Init_088114` (`$088158`).
pub fn wait_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    hit(m, t);
    m.spend(44);
    immortal(m, t);
    let go = m.read_u16(t + L::X) as i16 <= L::ARM_X;
    when(m, t, go, L::ARM);
    m.spend(16);
    off_left_tail(m)
}

/// Original: `Barricade_Arm_0881a8`.
pub fn arm(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::ANIM_ARM);
    set_handler(m, t, L::ARM_LOOP);
    arm_loop(m)
}

/// Original: `Barricade_Arm_0881a8` (`$0881BA`).
pub fn arm_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::STAGE1);
    m.spend(16);
    hit(m, t);
    m.spend(44);
    immortal(m, t);
    off_left_tail(m)
}

/// Armed: watches the mission. Original: `Barricade_Stage1_08820a`.
pub fn stage1(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    m.write_u8(t + L::WATCH, 0);
    events::spawn_watch(m, L::WATCH_LIST, L::WATCH_FLAG);
    set_handler(m, t, L::STAGE1_LOOP);
    stage1_loop(m)
}

/// Original: `Barricade_Stage1_08820a` (`$088226`).
pub fn stage1_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    hit(m, t);
    m.spend(16);
    let go = m.read_u16(t + L::HP) as i16 <= L::STAGE1_HP;
    when(m, t, go, L::STAGE[0]);
    m.spend(16);
    off_left_tail(m)
}

/// Stage `k + 2` (0..4). Original: `Barricade_Stage2_088270` …
/// `Barricade_Stage5_088390`.
pub fn stage(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::STAGES[k].0);
    set_handler(m, t, L::STAGE_LOOP[k]);
    stage_loop(m, k)
}

/// Loop of stage `k + 2`.
pub fn stage_loop(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    if k == 3 {
        m.spend(16);
        let kids = fort::has_children(m, t);
        if branch(m, kids) {
            m.spend(16);
            return off_left_tail(m);
        }
        m.spend(48);
        platforms::move_with_scene(m, t);
        anim::step(m, t);
        hit(m, t);
        // Quirk of the original: it checks whether it is dead but always jumps
        // to the end, so it finishes as soon as it has no children.
        m.spend(26 + 8);
        fort::dead(m, t);
        return tasks::finish(m);
    }
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    hit(m, t);
    m.spend(16);
    let low = m.read_u16(t + L::HP) as i16 <= L::STAGES[k].1;
    if taken(m, low, if k == 2 { 64 } else { 28 }) {
        if k == 2 {
            spawner::install(m, t, L::BREAK_SPAWN);
        }
        set_handler(m, t, L::STAGE[k + 1]);
    }
    m.spend(16);
    off_left_tail(m)
}

/// Only the end of the stage 4 loop (stage 5 jumps here with children).
/// Original: `Barricade_Stage4_088328` (`$08837E`).
pub fn off_left_check(m: &mut impl Machine) -> Flow {
    m.spend(16);
    off_left_tail(m)
}

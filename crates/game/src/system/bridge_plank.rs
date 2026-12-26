//! Bridge planks (templates): each one takes its platform record, is placed in
//! its cell and moves with the scene until it leaves on the left.
//!
//! Original: `BridgePlank_PosFromRecord_07749e` and `BridgePlank_Spawn0_0774ec`
//! … `BridgePlank_Spawn6_07756a`
//! (`asm/props/fx_explosions_platforms_crew_076000.s`).

use super::{fortress, platforms, tasks};
use crate::cycles::branch;
use crate::layout::{bridge_plank as L, task as T};
use crate::mem::{Flow, Machine, Memory};

/// Screen position of the record's cell (`+$70`). Original:
/// `BridgePlank_PosFromRecord_07749e`.
pub fn pos_from_record(m: &mut impl Memory, t: u32) {
    m.spend(124);
    let r = m.read_u32(t + L::RECORD);
    let x = m.read_u16(r + L::RECORD_X) << 4;
    let y = m.read_u16(r + L::RECORD_Y) << 4;
    let (x, y) = fortress::from_screen(m, x, y);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
}

/// Plank `k`. Original: `BridgePlank_Spawn0_0774ec` …
/// `BridgePlank_Spawn6_07756a`.
pub fn plank(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 6 { 50 } else { 60 } + 72);
    let (record, dy) = L::PLANKS[k];
    m.write_u32(t + L::RECORD, record);
    pos_from_record(m, t);
    let y = m.read_u16(t + L::Y);
    m.write_u16(t + L::Y, y.wrapping_sub(dy));
    m.write_u32(t + L::ANIM_BASE, T::NIL);
    m.write_u16(t + L::HP, L::PLANK_HP);
    m.write_u32(t + T::HANDLER, L::LOOP);
    plank_loop(m)
}

/// Original: `BridgePlank_Spawn6_07756a+$26`.
pub fn plank_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    platforms::move_with_scene(m, t);
    let gone = (m.read_u16(t + L::X) as i16) < 0;
    if !branch(m, gone) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

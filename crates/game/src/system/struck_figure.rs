//! Extras who fall when hit (templates 125 and 126): standing on the ground
//! following the scene; when hit they run their falling script, blink and
//! disappear. 126 also splashes blood if allowed. Removed out of view.
//!
//! Original: `Crew_Tmpl125_079a6c` … `Crew_FreeIfOffWorldB_079d7e` in
//! `asm/props/fx_explosions_platforms_crew_076000.s`.

use super::{anim, collision, fort, items, manual_icons, platforms, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{struck_figure as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// End of the loops: out of view (margins of variant `k`) is removed on the
/// next frame. Original: `Crew_FreeIfOffWorld_079b4a` /
/// `Crew_FreeIfOffWorldB_079d7e`.
fn tail(m: &mut impl Machine, t: u32, k: usize) -> Flow {
    m.spend(16 + if k == 0 { 32 } else { 36 });
    let mut r = m.regs();
    r.a[0] = L::MARGINS[k];
    m.set_regs(r);
    let out = items::out_of_view(m, t, Some(L::MARGINS[k]));
    branch(m, !out);
    m.spend(36);
    when(m, t, out, L::GONE[k]);
    m.spend(16);
    Flow::Return
}

/// Templates 125 (`k` = 0) and 126 (1). Original: `Crew_Tmpl125_079a6c` /
/// `Crew_Tmpl126_079c8c`.
pub fn init(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(92);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u16(t + L::HP, 1);
    manual_icons::stop_motion(m, t);
    set_handler(m, t, L::STAND[k]);
    Flow::Return
}

/// To the ground, standing. Original: `Crew_Jump_Run_079a8a` /
/// `Crew_JumpB_Run_079caa`.
pub fn stand(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(132);
    collision::snap_to_ground(m, t);
    anim::set_attr(m, t, L::ATTR);
    let a = m.read_u16(t + L::ATTR_FIELD);
    m.write_u16(t + L::ATTR_FIELD, (a & L::ATTR_KEEP) | L::PRIORITY);
    anim::start(m, t, L::A_STAND[k]);
    set_handler(m, t, L::STAND_LOOP[k]);
    stand_loop(m, k)
}

/// Original: `Crew_Jump_Run_079a8a+$2E` / `Crew_JumpB_Run_079caa+$2E`.
pub fn stand_loop(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let side = fort::hit_side(m, t);
    let mut r = m.regs();
    r.d[0] = (r.d[0] & 0xFFFF_0000) | u32::from(side.unwrap_or(0));
    m.set_regs(r);
    let go = side.is_some();
    when(m, t, go, L::FALL[k]);
    tail(m, t, k)
}

/// Hit: falling script (126 also requests the blood graphic). Original:
/// `Crew_Land_079ae4` / `Crew_LandB_079d04`.
pub fn fall(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    if k == 1 {
        m.spend(16);
        let blood = m.read_u8(L::BLOOD) == 0;
        if taken(m, blood, 20) {
            anim::alloc_entry(m, t, L::BLOOD_GFX);
        }
    }
    m.spend(80);
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f & !L::SPAWNING);
    anim::start(m, t, L::A_FALL[k]);
    set_handler(m, t, L::FALL_LOOP[k]);
    fall_loop(m, k)
}

/// Original: `Crew_Land_079ae4+$18` / `Crew_LandB_079d04+$2C`.
pub fn fall_loop(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::FADE[k]);
    tail(m, t, k)
}

/// Blinks (`+$59`, counted down by the scheduler) and is removed. Original:
/// `Crew_Flee_079b22` / `Crew_FleeB_079d56`.
pub fn fade(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u8(t + L::FADE_TIMER, L::FADE_FRAMES);
    set_handler(m, t, L::FADE_LOOP[k]);
    fade_loop(m)
}

/// Original: `Crew_Flee_079b22+$C` / `Crew_FleeB_079d56+$C`.
pub fn fade_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let out = m.read_u8(t + L::FADE_TIMER) == 0;
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

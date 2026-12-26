//! Screen sweep: a task that, on its first frame, is placed at the screen
//! origin, applies an attack list that covers it and sets the global signal
//! `NUKE_ACTIVE` (which makes enemy grenades burst). On the next frame it
//! clears the signal and ends.
//!
//! Original: `ScreenNuke_Init_08656e`
//! (`asm/enemies/bosses/m4_carrier_boss_helpers_085134.s`) and its loop
//! `$0865BE`.

use super::{hits, slug, tasks};
use crate::layout::{screen_nuke as L, task as T};
use crate::mem::{Flow, Machine};

/// With the large list. Original: `ScreenNuke_Init_08656e`.
pub fn start_wide(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(62);
    m.write_u32(t + L::ATTACKS, L::ATTACKS_WIDE);
    slug::clear_flags13(m, t);
    strike(m, t)
}

/// With the list it already has. Original: `ScreenNuke_Init_08656e+$14`.
pub fn start_keep(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(10);
    strike(m, t)
}

/// With the normal list. Original: `ScreenNuke_Init_08656e+$18`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    m.write_u32(t + L::ATTACKS, L::ATTACKS_FULL);
    slug::clear_flags13(m, t);
    strike(m, t)
}

/// Placed at the screen origin, and hits. Original:
/// `ScreenNuke_Init_08656e+$28`.
fn strike(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(116);
    m.write_u16(t + L::X, 0);
    m.write_u16(t + L::Y, L::Y_ORIGIN);
    slug::clear_flags13(m, t);
    let d1 = m.regs().d[1] as u8;
    hits::run_attack_list_d1(m, t, d1);
    m.write_u8(L::NUKE_ACTIVE, 1);
    m.write_u32(t + T::HANDLER, L::RUN);
    Flow::Return
}

/// Clears the signal, removes the list and ends. Original:
/// `ScreenNuke_Init_08656e+$50`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    m.write_u8(L::NUKE_ACTIVE, 0);
    m.write_u32(t + L::ATTACKS, L::NONE);
    slug::clear_flags13(m, t);
    tasks::finish(m)
}

//! Flash of the shots of turrets and bosses: appears 20 px from the cannon in
//! the firing direction, follows the scene and is removed when its animation
//! ends.
//!
//! Original: `EnemyShot_Straight_030c14` (`asm/player/tables_fx_030696.s`;
//! despite the name it neither moves nor does damage).

use super::{anim, platforms, tasks, trig};
use crate::cycles::branch;
use crate::layout::{muzzle_flash as L, task as T};
use crate::mem::{Flow, Machine};

/// Angle of parameter `+$98` (in 1/32 of a turn). Original:
/// `EnemyShot_Straight_030c14`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(192);
    let a = m.read_u8(t + L::PARAM);
    m.write_u8(t + L::ANGLE, a);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    let (dx, dy) = trig::polar(m, u16::from(a) << 3, L::DISTANCE);
    let x = m.read_u16(t + L::X);
    m.write_u16(t + L::X, x.wrapping_add(dx as u16));
    let y = m.read_u16(t + L::Y);
    m.write_u16(t + L::Y, y.wrapping_add(dy as u16));
    anim::start(m, t, L::SCRIPT);
    m.write_u32(t + T::HANDLER, L::RUN);
    run(m)
}

/// Original: `EnemyShot_Straight_030c14+$44`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

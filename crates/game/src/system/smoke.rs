//! Smokes and splashes: an animation fixed to the scenery (follows the camera
//! layer), removed when it ends or leaves the screen. There are several script
//! variants; some go behind, at full scale and flipped at random, and two also
//! release a ring of large smokes around. Original: `Smoke_*`
//! (`$078840`–`$078A66`, `asm/props/fx_explosions_platforms_crew_076000.s`).

use super::{anim, explosion, items, tasks};
use crate::cycles::branch;
use crate::layout::{smoke as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Behind and at full scale.
fn behind(m: &mut impl Memory, t: u32) {
    for a in L::SCALE {
        m.write_u8(t + a, 0xFF);
    }
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f | L::BEHIND);
}

fn out(m: &mut impl Memory, t: u32) -> bool {
    let margins = m.read_u32(t + L::MARGINS);
    items::out_of_view_seen(m, t, Some(margins))
}

/// No hit box; if already off screen it is removed.
fn arm(m: &mut impl Machine, t: u32, h: u32) -> Flow {
    m.spend(32);
    let gone = out(m, t);
    if branch(m, gone) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(60);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    set_handler(m, t, h);
    step(m)
}

/// Setup of variant `k` (see `KINDS`). Original: `$078840`, `Smoke_Std_0788c0`,
/// `$0788E4`, `Smoke_Big_078908`, `$07892C`, `$078950` y `$078974`.
pub fn start(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    let (gfx, script, margins, decorate) = L::KINDS[k];
    m.spend(102 + if decorate { 56 } else { 0 });
    anim::alloc_entry(m, t, gfx);
    anim::start(m, t, script);
    m.write_u32(t + L::MARGINS, margins);
    if decorate {
        for a in L::SCALE {
            m.write_u8(t + a, 0xFF);
        }
        explosion::random_flip(m, t);
        let f = m.read_u8(t + L::FLAGS_12);
        m.write_u8(t + L::FLAGS_12, f | L::BEHIND);
    }
    arm(m, t, L::LOOP)
}

/// Large smoke with siblings offset by `offsets` in X. Original: `$078864`
/// (four) and `$078890` (two).
pub fn ring(m: &mut impl Machine, offsets: &[u16]) -> Flow {
    let t = m.task_register();
    m.spend(offsets.len() as u32 * 64 + 10);
    for &dx in offsets {
        let c = tasks::spawn(m, L::BIG_ENTRY, t);
        anim::copy_sprite_pos(m, t, c);
        let x = m.read_u16(c + L::X).wrapping_add(dx);
        m.write_u16(c + L::X, x);
    }
    start(m, L::BIG)
}

/// Column of smoke. Original: `Smoke_Column_0789f0`.
pub fn column(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let (gfx, script, margins) = L::COLUMN;
    m.spend(82 + 92 - 32);
    anim::start(m, t, script);
    m.write_u32(t + L::MARGINS, margins);
    anim::alloc_entry(m, t, gfx);
    behind(m, t);
    arm(m, t, L::COLUMN_LOOP)
}

/// Every frame: with the layer, the script, and out at the end or on leaving.
/// Original: `$0789CA` / `$078A42`.
pub fn step(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    explosion::follow_layer(m, t);
    let done = anim::step(m, t);
    if branch(m, done) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(32);
    let gone = out(m, t);
    if !branch(m, !gone) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

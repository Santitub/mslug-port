//! Scene 3 debris: pieces that come off when firing or hitting (launched by the
//! animation scripts) and stay with the scenery until their animation ends.
//!
//! Original: `Scene3Debris_Spawn_03d616`, `Scene3Debris_SpawnLow8_03d640`,
//! `Scene3Debris_SpawnUpD_03d66e`, `Scene3Debris_SpawnUpC_03d6b4`,
//! `Scene3Debris_SpawnUpB_03d6e4`, `Scene3Debris_SpawnPrio4_03d72a` and
//! `Scene3Debris_Task_03d76e` (`asm/player/fire_shells_03c62a.s`).

use super::{anim, platforms, tasks};
use crate::layout::{debris as L, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

/// Placement relative to whoever launches it: Y offset, X offset in its facing
/// (positive = ahead) and layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offset {
    pub dy: i16,
    pub dx_forward: i16,
    pub layer: u16,
}

/// The original's six variants, in order.
pub const VARIANTS: [Offset; 6] = [
    Offset { dy: 0, dx_forward: 0, layer: L::LAYER_FRONT },
    Offset { dy: 8, dx_forward: 0, layer: L::LAYER_FRONT },
    Offset { dy: -0xD, dx_forward: 3, layer: L::LAYER_FRONT },
    Offset { dy: -0xC, dx_forward: 0, layer: L::LAYER_FRONT },
    Offset { dy: -0xB, dx_forward: -4, layer: L::LAYER_FRONT },
    Offset { dy: -6, dx_forward: -3, layer: L::LAYER_BACK },
];

/// In scene 3, launches a piece from task `t` with placement `o`. Returns the
/// new task.
pub fn spawn(m: &mut impl Memory, t: u32, o: Offset) -> Option<u32> {
    let other = m.read_u8(L::SCENE) != L::ONLY_SCENE;
    m.spend(20);
    if crate::cycles::branch(m, other) {
        m.spend(crate::cycles::RTS);
        return None;
    }
    // `addq`/`subq` up to 8; beyond that, `addi`/`subi`.
    m.spend(80 + match o.dy.unsigned_abs() { 0 => 0, 1..=8 => 12, _ => 16 } + crate::cycles::RTS);
    let d = tasks::spawn(m, L::TASK, t);
    anim::copy_sprite_pos(m, t, d);
    let a = m.read_u16(d + L::ATTR);
    m.write_u16(d + L::ATTR, (a & L::ATTR_KEEP) | o.layer);
    let y = m.read_u16(d + L::Y).wrapping_add(o.dy as u16);
    m.write_u16(d + L::Y, y);
    if o.dx_forward != 0 {
        let left = m.read_u8(t + L::FACING) & L::FACING_LEFT != 0;
        m.spend(16);
        let left = crate::cycles::branch(m, left);
        m.spend(if left { 12 } else { 22 });
        let dx = if left { -o.dx_forward } else { o.dx_forward };
        let x = m.read_u16(d + L::X).wrapping_add(dx as u16);
        m.write_u16(d + L::X, x);
    }
    Some(d)
}

/// Piece task: sprite and script, and on to the loop. Original:
/// `Scene3Debris_Task_03d76e`.
pub fn task(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    anim::alloc_entry(m, t, L::GFX);
    anim::start(m, t, L::SCRIPT);
    m.write_u32(t + T::HANDLER, L::RUN);
    run(m)
}

/// Loop: moves with the scenery and is removed when the script ends. Original:
/// `Scene3Debris_Task_03d76e__L03d788` (and `$03D92C`, the dust's).
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(crate::cycles::JSR);
    platforms::move_with_scene(m, t);
    m.spend(crate::cycles::JSR);
    let done = anim::step(m, t);
    if !crate::cycles::branch(m, !done) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(crate::cycles::RTS);
    Flow::Return
}

/// Dust when jumping off the Slug, at the player's position. Original:
/// `Player_SpawnTask3D8FA_033376`.
pub fn spawn_jump_dust(m: &mut impl Memory, t: u32) {
    m.spend(20 + 2 * crate::cycles::JSR + crate::cycles::RTS);
    let c = tasks::spawn(m, L::DUST_TASK, t);
    anim::copy_sprite_pos(m, t, c);
}

/// Time of each [`dust_pair`] variant, without its `rts`.
const DUST_PAIR_CYCLES: [u32; 10] = [64, 90, 90, 106, 86, 102, 90, 106, 90, 106];

/// Slug dust cloud `k` (0–9), offset and possibly mirrored relative to the
/// task. Returns the child. Original: `Fx_SpawnDustPair_031e5e` (and its 9
/// following variants).
pub fn dust_pair(m: &mut impl Memory, t: u32, k: usize) -> u32 {
    m.spend(DUST_PAIR_CYCLES[k] + crate::cycles::RTS);
    let c = tasks::spawn(m, L::DUST_PAIR_TASK, t);
    anim::copy_sprite_pos(m, t, c);
    let (dx, dy, flip) = L::DUST_PAIR[k];
    let x = m.read_u16(c + L::X);
    m.write_u16(c + L::X, x.wrapping_add(dx as u16));
    if dy != 0 {
        let y = m.read_u16(c + L::Y);
        m.write_u16(c + L::Y, y.wrapping_add(dy as u16));
    }
    if flip {
        let f = m.read_u8(c + L::FLIP);
        m.write_u8(c + L::FLIP, f ^ 1);
    }
    c
}

/// The dust: sprite, attributes behind, script and the same loop as the pieces.
/// Original: `Player_SpawnFx3D8FA_03d8fa`.
pub fn dust(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    anim::alloc_entry(m, t, L::DUST_GFX);
    anim::set_attr(m, t, L::DUST_ATTR);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::DUST_ATTR_KEEP) | L::DUST_ATTR_SET);
    anim::start(m, t, L::DUST_SCRIPT);
    m.write_u32(t + T::HANDLER, L::DUST_RUN);
    run(m)
}

//! Scene 4: the rubble that jumps at random and the four-piece prop (each piece
//! takes some hits and, on breaking, releases its smoke and disappears).
//!
//! Original: `Debris_Scatter_087f4c`, `Prop_Quad_Spawn_087fbc`,
//! `Prop_Quad_A_08800e` … `Prop_Quad_D_08805c` and `Prop_Quad_Common_088076`
//! (`asm/enemies/bosses/fort_scene4_0865be.s`).

use super::{anim, fort, items, manual_icons, motion, platforms, rng, sound, spawner, tasks};
use crate::cycles::branch;
use crate::layout::{fort as F, quad_prop as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// "E" ground probe on the entity's position (without resting).
fn probe(m: &mut impl Machine, t: u32) {
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
}

/// Rubble: leaves at a random X speed, which also slows its rise. Original:
/// `Debris_Scatter_087f4c`.
pub fn scatter(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64 + 96);
    anim::alloc_entry(m, t, L::SCATTER_GFX);
    manual_icons::stop_motion(m, t);
    let (mut v, _) = rng::masked(m, L::SCATTER_MASK);
    if !branch(m, v & 1 == 0) {
        m.spend(4);
        v = v.wrapping_neg();
    }
    m.write_u16(t + L::VEL_X, v);
    // The original subtracts the already signed and masked value (not |v|).
    let vy = m.read_u16(t + L::VEL_Y).wrapping_sub(v & L::SCATTER_MASK);
    m.write_u16(t + L::VEL_Y, vy);
    anim::start(m, t, L::SCATTER_SCRIPT);
    set_handler(m, t, L::SCATTER_LOOP);
    scatter_loop(m)
}

/// Original: `Debris_Scatter_087f4c+$42`.
pub fn scatter_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    probe(m, t);
    let done = anim::step(m, t);
    let gone = branch(m, done) || {
        m.spend(40);
        let out = items::out_of_view_seen(m, t, Some(L::SCATTER_MARGINS));
        !branch(m, !out)
    };
    if gone {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Placed by its record, creates the four pieces and is removed. Original:
/// `Prop_Quad_Spawn_087fbc`.
pub fn spawn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(232);
    let rec = m.read_u32(t + F::REC_PTR);
    fort::place_from_record(m, t, rec);
    for r in L::PIECES {
        let c = tasks::spawn(m, r, t);
        fort::place_child(m, t, c);
    }
    tasks::finish(m)
}

/// Piece `k` (0..4): its script and smoke, and the common preparation.
/// Original: `Prop_Quad_A_08800e` … `Prop_Quad_D_08805c` y
/// `Prop_Quad_Common_088076`.
pub fn piece(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(82 + 140);
    anim::start(m, t, L::PIECE_SCRIPTS[k]);
    m.write_u32(t + L::SMOKE, L::PIECE_SMOKE[k]);
    anim::alloc_entry(m, t, L::PIECE_GFX);
    for s in L::SHRINK {
        m.write_u8(t + s, 0xFF);
    }
    m.write_u16(t + L::MARGIN, L::PIECE_MARGIN);
    m.write_u16(t + L::HP, L::PIECE_HP);
    m.write_u16(t + L::ATTR, L::PIECE_ATTR);
    manual_icons::stop_motion(m, t);
    probe(m, t);
    set_handler(m, t, L::PIECE_LOOP);
    piece_loop(m)
}

/// Moves with the scene and sounds when hit; on breaking, releases its smoke
/// and disappears; also on leaving by the left. Original:
/// `Prop_Quad_Common_088076+$3A`.
pub fn piece_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 16);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let hit = fort::take_hit(m, t, Some(L::HIT_SOUNDS));
    if !branch(m, !hit) {
        m.spend(52);
        fort::clear_hit(m, t);
    }
    let dead = fort::dead(m, t);
    if !branch(m, !dead) {
        m.spend(94 + 8);
        sound::play(m, L::SND_BREAK);
        m.write_u32(t + L::HITBOX, L::NO_HITBOX);
        let smoke = m.read_u32(t + L::SMOKE);
        spawner::install(m, t, smoke);
        return tasks::finish(m);
    }
    m.spend(16);
    let off = fort::off_left(m, t);
    if !branch(m, !off) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

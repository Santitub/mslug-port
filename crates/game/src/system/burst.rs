//! Short-lived bursts and smoke: bullet impact on the ground or in the air,
//! another ground impact, a spark and the Slug's exhaust smoke (or the one that
//! falls off it). All end in the same loop: they move with the scenery and are
//! removed when the script ends.
//!
//! Original: `SlugFx_ExhaustOrDrop_0319f0` (with `$031A86` and the loop
//! `$031A9C`), `SlugFx_Exhaust_031af6`, `Fx_GroundBurst_031c72`,
//! `Fx_AirBurst_031cca`, `Fx_DustCloud_031c20`, `Fx_GroundBurstB_031d26` and
//! `Fx_SparkAnim_031d70` (`asm/player/tables_fx_030696.s`).

use crate::cycles::{branch, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JSR, RTS};
use super::{anim, platforms, rng, tasks, trig};
use crate::layout::{burst as L, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a).wrapping_add(d);
    m.write_u16(a, v);
}

/// Inherited graphics if they are the shared ones; otherwise `own`.
fn burst_gfx(m: &mut impl Memory, t: u32, own: u16) -> u16 {
    let shared = m.read_u16(t + L::GFX_FIELD) == L::GFX_SHARED;
    m.spend(20 + if shared { BN + 14 } else { BT + 4 });
    if shared { L::GFX_SHARED } else { own }
}

/// Random offset from -8 to +7 (or up to +23 with `mask = 0x1F`).
fn jitter(m: &mut impl Memory, mask: u16) -> u16 {
    (rng::next(m).0 & mask).wrapping_sub(8)
}

fn enter_run(m: &mut impl Machine, t: u32) -> Flow {
    m.write_u32(t + T::HANDLER, L::RUN);
    run(m)
}

/// Dust cloud at a random X offset. Original: `Fx_DustCloud_031c20`.
pub fn dust(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(124);
    anim::alloc_entry(m, t, L::DUST_GFX);
    let d = jitter(m, 0xF);
    add16(m, t + L::X, d);
    anim::start(m, t, L::DUST_SCRIPT);
    m.write_u32(t + T::HANDLER, L::DUST_RUN);
    run(m)
}

/// Ground burst: random X offset, one of two scripts. Original:
/// `Fx_GroundBurst_031c72` / `Fx_GroundBurstB_031d26` (`b`, without inherited
/// graphics).
pub fn ground(m: &mut impl Machine, b: bool) -> Flow {
    let t = m.task_register();
    let gfx = if b { L::GFX_GROUND } else { burst_gfx(m, t, L::GFX_GROUND) };
    m.spend(102 + if b { 4 } else { 0 });
    anim::alloc_entry(m, t, gfx);
    let d = jitter(m, 0xF);
    add16(m, t + L::X, d);
    let scripts = if b { L::GROUND_B_SCRIPTS } else { L::GROUND_SCRIPTS };
    // No script in the table is null, but the original checks.
    m.spend(BN + JSR + 38);
    anim::start(m, t, scripts[usize::from(d & 1)]);
    enter_run(m, t)
}

/// Air burst: random X and Y offset. Original: `Fx_AirBurst_031cca`.
pub fn air(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let gfx = burst_gfx(m, t, L::GFX_AIR);
    m.spend(170);
    anim::alloc_entry(m, t, gfx);
    let dx = jitter(m, 0x1F);
    add16(m, t + L::X, dx);
    let dy = jitter(m, 0x1F);
    add16(m, t + L::Y, dy);
    anim::start(m, t, L::AIR_SCRIPT);
    enter_run(m, t)
}

/// Spark. Original: `Fx_SparkAnim_031d70`.
pub fn spark(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(94);
    anim::alloc_entry(m, t, L::GFX_GROUND);
    anim::start(m, t, L::SPARK_SCRIPT);
    enter_run(m, t)
}

/// Exhaust smoke: at the tip of the pipe, by the owner's pose and cannon angle.
/// Original: `SlugFx_Exhaust_031af6`.
pub fn exhaust(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let owner = m.read_u32(t + L::PARENT);
    m.spend(16);
    exhaust_at_pipe(m, t, owner);
    smoke(m, t)
}

/// Slug smoke: from the pipe if the owner's exhaust is active; otherwise the
/// falling one, with the layer and script the owner says. Original:
/// `SlugFx_ExhaustOrDrop_0319f0`.
pub fn exhaust_or_drop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let owner = m.read_u32(t + L::PARENT);
    let on = m.read_u8(owner + L::OWNER_FLAGS) & L::OWNER_EXHAUST != 0;
    m.spend(32);
    if !branch(m, !on) {
        exhaust_at_pipe(m, t, owner);
    } else {
        let k = m.read_u16(owner + L::OWNER_DROP);
        m.write_u16(t + L::LAYER_A, k);
        m.write_u16(t + L::LAYER_B, k);
        let script = m.read_u32(L::DROP_SCRIPTS + u32::from(k.wrapping_mul(4)));
        m.spend(106);
        if !branch(m, script == T::NIL) {
            m.spend(JSR);
            anim::start(m, t, script);
        }
    }
    smoke(m, t)
}

fn exhaust_at_pipe(m: &mut impl Memory, t: u32, owner: u32) {
    m.spend(96);
    let pp = m.read_u32(owner + L::OWNER_POSE);
    let pose = m.read_u32(pp);
    let (px, py) = (m.read_u16(pose + 8), m.read_u16(pose + 0xA));
    add16(m, t + L::X, px);
    add16(m, t + L::Y, py);
    let mut a = m.read_u16(owner + L::OWNER_ANGLE);
    if !branch(m, (a as i16) <= L::ANGLE_MAX) {
        m.spend(4);
        a = L::ANGLE_OVER;
    }
    m.spend(8);
    if !branch(m, (a as i16) >= L::ANGLE_MIN) {
        m.spend(4);
        a = L::ANGLE_MIN as u16;
    }
    m.spend(98);
    let (dx, dy) = trig::polar(m, a & 0xFF, L::EXHAUST_RADIUS);
    add16(m, t + L::X, dx as u16);
    add16(m, t + L::Y, dy as u16);
    anim::start(m, t, L::EXHAUST_SCRIPT);
}

/// Smoke graphics, slightly to the left, and the loop. Original:
/// `SlugFx_ExhaustOrDrop_0319f0__L031a86`.
fn smoke(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(64);
    anim::alloc_entry(m, t, L::GFX_SMOKE);
    add16(m, t + L::X, L::SMOKE_SHIFT.wrapping_neg());
    enter_run(m, t)
}

/// Common loop: moves with the scenery and, when the script ends, is removed
/// (with its children). Original: `SlugFx_ExhaustOrDrop_0319f0__L031a9c`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    platforms::move_with_scene(m, t);
    m.spend(32);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(24);
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(RTS);
    Flow::Return
}

/// If `t`'s script asked for a spark (bit 1 of `+$8C`), clears it and creates
/// the spark task in place, with offset `off`. The carry out is always 0, so it
/// is not returned. Original: `Entity_SpawnSparkIfBit1_031d90` (no offset),
/// `Entity_SpawnSparkLeftIfBit1_031dc2` and
/// `Entity_SpawnSparkRightIfBit1_031dfe`.
pub fn spark_if_requested(m: &mut impl Memory, t: u32, off: Option<(u16, u16)>) {
    let f = m.read_u8(t + L::SPARK_FLAGS);
    m.spend(16);
    if branch(m, f & L::SPARK_REQUEST == 0) {
        m.spend(20 + BT + RTS);
        return;
    }
    m.write_u8(t + L::SPARK_FLAGS, f & !L::SPARK_REQUEST);
    // With an offset, the two `addi` (or an `addq` to the right) and `bra`.
    m.spend(46 + BN + 48 + RTS + match off {
        None => 0,
        Some((1, _)) => 38,
        Some(_) => 42,
    });
    // The original creates the task with `Fx_Spark_031d6a` (`jmp $518`), not
    // with the animation at `$031D70`: the spark is never seen.
    let c = tasks::spawn(m, L::SPARK_TASK, t);
    anim::copy_sprite_pos(m, t, c);
    if let Some((dx, dy)) = off {
        for (f, d) in [(L::X, dx), (L::Y, dy)] {
            let v = m.read_u16(c + f);
            m.write_u16(c + f, v.wrapping_add(d));
        }
    }
}

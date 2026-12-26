//! Simple critters of the scenes: the one that bobs (template 182), the one
//! that waits, jumps and falls (183) and the one that runs in a straight line
//! (184). They share the physics of the plain soldiers (`system::grunt`).
//!
//! Original: `asm/enemies/critters_rings_08e4e6.s` (`Bobber_*`, `Leaper_*`,
//! `Runner_*`) and `Screen_InBoundsX_Latched_08d184`.

use super::{anim, grunt, motion, platforms, rng, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{critters as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Has it left by one side of the screen? Never true until it has been inside
/// (flagged on entering). Original: `Screen_InBoundsX_Latched_08d184` (C =
/// outside).
pub fn out_x(m: &mut impl Memory, t: u32) -> bool {
    let x = m.read_u16(t + L::X) as i16;
    let f = m.read_u8(t + L::FLAGS2);
    m.spend(16 + 36);
    if !branch(m, f & L::SEEN == 0) {
        return outside(m, x, L::VIEW_X.0);
    }
    let y = m.read_u16(t + L::Y) as i16;
    for out in [x >= L::VIEW_X.1, x <= L::VIEW_X.0, y >= L::VIEW_Y.1, y <= L::VIEW_Y.0] {
        m.spend(16);
        if branch(m, out) {
            return false;
        }
    }
    m.spend(16);
    m.write_u8(t + L::FLAGS2, f | L::SEEN);
    false
}

/// Is `x` off the screen, with the left edge at `left`?
fn outside(m: &mut impl Memory, x: i16, left: i16) -> bool {
    for out in [x < left, x > L::VIEW_X.1] {
        m.spend(16);
        if branch(m, out) {
            return true;
        }
    }
    false
}

/// Like [`out_x`] with the left edge 32 pixels off screen. Original:
/// `Screen_InBoundsXWide_Latched_08d1e8` (C = outside).
pub fn out_x_wide(m: &mut impl Memory, t: u32) -> bool {
    let x = m.read_u16(t + L::X) as i16;
    if m.read_u8(t + L::FLAGS2) & L::SEEN != 0 {
        m.spend(16 + 8 + 36);
        return outside(m, x, L::VIEW_X_WIDE);
    }
    out_x(m, t)
}

/// Template 182: bobs up and down. Original: `Bobber_Tmpl182_08e4e6`.
pub fn bobber(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    m.write_u16(t + L::ATTR, L::ATTR_BOBBER);
    grunt::facing_from_param(m, t);
    grunt::vel_x_from_param(m, t);
    anim::alloc_entry(m, t, L::BOBBER_GFX);
    bobber_down(m)
}

/// Original: `Bobber_Descend_08e4fe`.
pub fn bobber_down(m: &mut impl Machine) -> Flow {
    grunt::hop_for(m, L::BOBBER_ACC, L::BOBBER_FRAMES, L::BOBBER_ANIM, L::BOBBER_DOWN_RUN);
    bobber_down_run(m)
}

/// Original: `Bobber_Descend_08e4fe__L08e52a`.
pub fn bobber_down_run(m: &mut impl Machine) -> Flow {
    grunt::hop_run(m, |y| y >= L::BOBBER_BOTTOM, L::BOBBER_UP)
}

/// Original: `Bobber_Ascend_08e566`.
pub fn bobber_up(m: &mut impl Machine) -> Flow {
    grunt::hop_for(m, L::BOBBER_ACC.wrapping_neg(), L::BOBBER_FRAMES, L::BOBBER_ANIM, L::BOBBER_UP_RUN);
    bobber_up_run(m)
}

/// Original: `Bobber_Ascend_08e566__L08e592`.
pub fn bobber_up_run(m: &mut impl Machine) -> Flow {
    grunt::hop_run(m, |y| y < L::BOBBER_TOP, L::BOBBER_DOWN)
}

/// Common setup of those that walk on the ground: attributes, orientation and
/// speed.
fn ground_init(m: &mut impl Machine, t: u32) {
    grunt::set_attr(m, t);
    grunt::facing_from_param(m, t);
    grunt::vel_x_from_param(m, t);
}

/// Graphic, animation and a first step with collision.
fn first_step(m: &mut impl Machine, t: u32, gfx: u16, script: u32) {
    anim::alloc_entry(m, t, gfx);
    anim::start(m, t, script);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    anim::step(m, t);
}

/// Template 183: waits, jumps and falls. Original: `Leaper_Tmpl183_08e5ce`.
pub fn leaper(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(244);
    ground_init(m, t);
    m.write_u16(t + L::VEL_Y, L::LEAPER_WAIT_VEL);
    m.write_u16(t + L::ACC_Y, L::LEAPER_WAIT_ACC);
    first_step(m, t, L::LEAPER_GFX, L::LEAPER_ANIM[0]);
    let (r, _) = rng::masked(m, L::LEAPER_WAIT.1);
    m.write_u16(t + L::TIMER, r.wrapping_add(L::LEAPER_WAIT.0));
    set_handler(m, t, L::LEAPER_WAIT_RUN);
    Flow::Return
}

/// One movement frame: integrates (with or without acceleration), follows the
/// scene, is removed out of view and animates.
fn leaper_step(m: &mut impl Machine, t: u32, accel: bool) -> Flow {
    m.spend(48);
    if accel {
        grunt::integrate_accel(m, t);
    } else {
        grunt::integrate(m, t);
    }
    platforms::move_with_scene(m, t);
    if let f @ Flow::Goto(_) = grunt::cull_sub(m) {
        return f;
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Original: `Leaper_Jump_08e622` (the waiting state).
pub fn leaper_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28 + 16);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    when(m, t, (n as i16) <= 0, L::LEAPER_HOP);
    let falling = (m.read_u16(t + L::VEL_Y) as i16) >= L::LEAPER_RISE as i16;
    when(m, t, falling, L::LEAPER_HOP);
    leaper_step(m, t, true)
}

/// Salta. Original: `Leaper_Hop_08e65c`.
pub fn leaper_hop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(132);
    let (base, mask, acc) = L::LEAPER_JUMP;
    let (r, _) = rng::masked(m, mask);
    m.write_u16(t + L::VEL_Y, r.wrapping_add(base).wrapping_neg());
    m.write_u16(t + L::ACC_Y, acc);
    m.write_u16(t + L::TIMER, L::LEAPER_JUMP_FRAMES);
    anim::start(m, t, L::LEAPER_ANIM[1]);
    set_handler(m, t, L::LEAPER_HOP_RUN);
    leaper_hop_run(m)
}

/// Original: `Leaper_Hop_08e65c__L08e68e`.
pub fn leaper_hop_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    let go = (n as i16) <= 0;
    when(m, t, go, L::LEAPER_FALL);
    leaper_step(m, t, true)
}

/// Original: `Leaper_Fall_08e6b8`.
pub fn leaper_fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::LEAPER_ANIM[2]);
    set_handler(m, t, L::LEAPER_FALL_RUN);
    leaper_fall_run(m)
}

/// Original: `Leaper_Fall_08e6b8__L08e6ca`.
pub fn leaper_fall_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    leaper_step(m, t, false)
}

/// Template 184: runs in a straight line. Original: `Runner_Tmpl184_08e6e0`.
pub fn runner(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(180);
    ground_init(m, t);
    first_step(m, t, L::RUNNER_GFX, L::RUNNER_ANIM);
    set_handler(m, t, L::RUNNER_RUN);
    Flow::Return
}

/// Original: `Runner_Run_08e716`.
pub fn runner_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    grunt::integrate_axis(m, t, 0);
    platforms::move_with_scene(m, t);
    let out = out_x(m, t);
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

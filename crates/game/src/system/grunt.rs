//! Rebel army privates (the "grunts" of the scenes): the common physics (8.8
//! position, facing and speed from the spawn parameters, waiting for the
//! scroll, removal out of view), the soldier who jumps up and down (template
//! 162), the one who waits and picks at random between staying, looking or
//! walking, and the jump they make when hit.
//!
//! Original: `asm/enemies/soldiers/grunts_capsule_08d184.s`
//! (`Pos_Integrate*_08d2b0…08d34e`, `Grunt_Tmpl162_08db50`, `Grunt_Hop*`,
//! `Grunt_Rand_*`, `Grunt_Hit_*`, `Grunt_Tmpl_Standing_08de64`) and the helpers
//! `$08EFB0…$08F108`.

use super::{anim, human_death, items, motion, platforms, rng, tasks, trig};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::collision as C;
use crate::layout::{grunt as L, task as T};
use crate::mem::{Flow, Machine, Memory};

/// Adds `vel` (in 1/256 of a pixel) to coordinate `pos` with its fraction
/// `sub`. Returns the new position and fraction.
pub fn integrate_88(pos: u16, sub: u8, vel: u16) -> (u16, u8) {
    let v = ((u32::from(pos) << 16) | (u32::from(sub) << 8)).wrapping_add(((vel as i16 as i32) << 8) as u32);
    ((v >> 16) as u16, (v >> 8) as u8)
}

/// One axis: X (`k` = 0) or Y (`k` = 1); stores position and fraction.
/// Original: `Pos_IntegrateX88_08d2b0` / `Pos_IntegrateY88_08d2d4`.
pub fn integrate_axis(m: &mut impl Memory, t: u32, k: usize) -> u16 {
    m.spend(AXIS_CYCLES[k] + 16);
    move_axis(m, t, k)
}

/// Cycles of integrating each axis (without the `rts`).
const AXIS_CYCLES: [u32; 2] = [124, 142];

/// [`integrate_axis`] without counting its time.
pub(super) fn move_axis(m: &mut impl Memory, t: u32, k: usize) -> u16 {
    let (pos, sub) = (m.read_u16(t + L::POS[k]), m.read_u8(t + L::SUB[k]));
    let (p, s) = integrate_88(pos, sub, m.read_u16(t + L::VEL[k]));
    m.write_u8(t + L::SUB[k], s);
    m.write_u16(t + L::POS[k], p);
    p
}

/// Moves on the axes that have speed. Original: `Pos_IntegrateXY88_08d2f8`.
pub fn integrate(m: &mut impl Memory, t: u32) {
    move_axes(m, t);
    m.spend(16);
}

fn move_axes(m: &mut impl Memory, t: u32) {
    for k in 0..2 {
        m.spend(12);
        let moving = m.read_u16(t + L::VEL[k]) != 0;
        if taken(m, moving, AXIS_CYCLES[k]) {
            move_axis(m, t, k);
        }
    }
}

/// Like [`integrate`], then speed += acceleration. Original:
/// `Pos_IntegrateXY88_Accel_08d34e`.
pub fn integrate_accel(m: &mut impl Memory, t: u32) {
    move_axes(m, t);
    m.spend(64);
    for k in 0..2 {
        let v = m.read_u16(t + L::VEL[k]).wrapping_add(m.read_u16(t + L::ACC[k]));
        m.write_u16(t + L::VEL[k], v);
    }
}

/// Out of view, removed with its children. Original: `$08EFB0`.
pub fn cull(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if gone(m, t) {
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    Flow::Return
}

/// The check of `$08EFB0`, with its cycles (including both branches of the
/// removal, or the `rts`).
pub(super) fn gone(m: &mut impl Memory, t: u32) -> bool {
    m.spend(20);
    let out = items::out_of_view(m, t, None);
    if !taken(m, out, 24) {
        m.spend(16);
    }
    out
}

/// `jsr $08EFB0; rts` at the end of a routine.
pub fn cull_tail(m: &mut impl Machine) -> Flow {
    m.spend(16);
    let f = cull_sub(m);
    if f == Flow::Return {
        m.spend(16);
    }
    f
}

/// Is any player within `d` pixels on its left (or on its right)? Original:
/// `$08EFCE`.
pub fn player_near_x(m: &mut impl Memory, t: u32, d: u16) -> bool {
    let x = m.read_u16(t + L::POS[0]);
    let mut near = false;
    for p in crate::layout::PLAYER_ENTITY {
        m.spend(48);
        near = (x.wrapping_sub(m.read_u16(p + L::POS[0])) as i16) < d as i16;
        if branch(m, near) {
            break;
        }
    }
    m.spend(36);
    near
}

/// Facing from parameter `+$98` (bit 0). Original: `$08F002`.
pub fn facing_from_param(m: &mut impl Memory, t: u32) {
    m.spend(52);
    let f = m.read_u8(t + L::PARAM_A) & 1;
    m.write_u8(t + L::PARAM_A, f);
    m.write_u8(t + L::FACING, f);
}

/// X speed = `+$99` × 32 in its facing. Original: `$08F010`.
pub fn vel_x_from_param(m: &mut impl Memory, t: u32) {
    let v = u16::from(m.read_u8(t + L::PARAM_B)) << 5;
    m.spend(60 + 16);
    let left = m.read_u8(t + L::FACING) == 0;
    let v = if taken(m, left, 12) { v.wrapping_neg() } else { v };
    m.write_u16(t + L::VEL[0], v);
}

/// Stores in `+$72` the scroll position at which it must act (the current one +
/// `+$99`). Original: `$08F02C`.
pub fn set_trigger(m: &mut impl Memory, t: u32) {
    m.spend(68);
    let v = m.read_u16(L::SCROLL).wrapping_add(u16::from(m.read_u8(t + L::PARAM_B)));
    m.write_u16(t + L::TRIGGER, v);
}

/// Has the scroll reached `+$72`? (never if `+$99` is 0). Original: `$08F040`.
pub fn triggered(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16 + 36);
    let set = m.read_u8(t + L::PARAM_B) != 0;
    if !branch(m, set) {
        return false;
    }
    m.spend(28);
    let before = m.read_u16(L::SCROLL) < m.read_u16(t + L::TRIGGER);
    !branch(m, before)
}

/// Graphic by type `+$9A`. Original: `$08F070`.
pub fn alloc_by_kind(m: &mut impl Memory, t: u32) {
    m.spend(60);
    let g = u16::from(m.read_u8(t + L::KIND)) + L::KIND_GFX_BASE;
    anim::alloc_entry(m, t, g);
}

/// Graphics by type `+$9A`, requested exactly as the original does (type 0
/// requests its own twice and type 1 requests two). Original: `$08F084`.
pub fn alloc_a(m: &mut impl Memory, t: u32) {
    let k = m.read_u8(t + L::KIND);
    m.spend(16);
    if taken(m, k == 0, 20) {
        anim::alloc_entry(m, t, L::GFX_A[0]);
    }
    m.spend(16);
    if !branch(m, k != 1) {
        m.spend(20 + 16 + 8 + 30);
        anim::alloc_entry(m, t, L::GFX_A[1]);
        anim::alloc_entry(m, t, L::GFX_A[2]);
    } else {
        m.spend(16 + 10 + 20);
        anim::alloc_entry(m, t, L::GFX_A[0]);
    }
    m.spend(16);
}

/// Like [`alloc_a`] with other graphics. Original: `$08F0D0`.
pub fn alloc_b(m: &mut impl Memory, t: u32) {
    let k = m.read_u8(t + L::KIND);
    m.spend(16);
    if taken(m, k == 0, 20) {
        anim::alloc_entry(m, t, L::GFX_B[0]);
    }
    m.spend(16);
    if !branch(m, k != 1) {
        m.spend(30 + 16);
        anim::alloc_entry(m, t, L::GFX_B[1]);
    } else {
        m.spend(36);
        anim::alloc_entry(m, t, L::GFX_B[0]);
    }
}

/// Drawing attributes of the soldiers. Original: `$08F108`.
pub fn set_attr(m: &mut impl Memory, t: u32) {
    m.spend(60);
    m.write_u16(t + L::ATTR, L::ATTR_SOLDIER);
}

/// Template 162: soldier who jumps up and down. Original:
/// `Grunt_Tmpl162_08db50`.
pub fn hopper(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    m.write_u16(t + L::ATTR, L::ATTR_HOPPER);
    facing_from_param(m, t);
    vel_x_from_param(m, t);
    anim::alloc_entry(m, t, L::HOPPER_GFX);
    anim::start(m, t, L::HOP_DOWN_ANIM);
    m.write_u32(t + T::HANDLER, L::HOP_DOWN);
    hop_down(m)
}

/// Starts a jump: acceleration, random duration and animation.
fn hop(m: &mut impl Machine, acc: u16, anim_script: u32, run: u32) {
    hop_for(m, acc, L::HOP_FRAMES, anim_script, run);
}

/// Like [`hop`] with `frames` + 0..7 frames.
pub(crate) fn hop_for(m: &mut impl Machine, acc: u16, frames: u16, anim_script: u32, run: u32) {
    let t = m.task_register();
    m.spend(120);
    m.write_u16(t + L::ACC[1], acc);
    m.write_u16(t + L::TIMER, frames);
    let (r, _) = rng::masked(m, L::HOP_RANDOM);
    let n = m.read_u16(t + L::TIMER).wrapping_add(r);
    m.write_u16(t + L::TIMER, n);
    anim::start(m, t, anim_script);
    m.write_u32(t + T::HANDLER, run);
}

/// One frame of the jump: on passing its limit (`past`) or running out of time
/// changes to `next`.
pub(crate) fn hop_run(m: &mut impl Machine, past: fn(i16) -> bool, next: u32) -> Flow {
    let t = m.task_register();
    m.spend(64);
    platforms::move_with_scene(m, t);
    integrate_accel(m, t);
    anim::step(m, t);
    let past = past(m.read_u16(t + L::POS[1]) as i16);
    if taken(m, past, 44) {
        m.write_u32(t + T::HANDLER, next);
        return Flow::Return;
    }
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    m.spend(28);
    when(m, t, n == 0, next);
    cull_tail(m)
}

/// [`cull`] called as a subroutine: if it removes the task, the original leaves
/// with the return address still on the stack (the scheduler restores it
/// later); reproduced so that the stack matches.
pub(crate) fn cull_sub(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if gone(m, t) {
        let sp = m.stack_pointer().wrapping_sub(4);
        m.set_stack_pointer(sp);
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    Flow::Return
}

/// Like [`cull_sub`], leaving on the stack the return address `ret` of the
/// `jsr $08EFB0` (the original removes itself inside the subroutine).
pub(crate) fn cull_jsr(m: &mut impl Machine, ret: u32) -> Flow {
    let t = m.task_register();
    if gone(m, t) {
        let sp = m.stack_pointer().wrapping_sub(4);
        m.set_stack_pointer(sp);
        m.write_u32(sp, ret);
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    Flow::Return
}

/// Original: `Grunt_HopDown_08db7a`.
pub fn hop_down(m: &mut impl Machine) -> Flow {
    hop(m, L::HOP_DOWN_ACC, L::HOP_DOWN_ANIM, L::HOP_DOWN_RUN);
    hop_down_run(m)
}

/// Original: `$08DBA6`.
pub fn hop_down_run(m: &mut impl Machine) -> Flow {
    hop_run(m, |y| y >= L::HOP_BOTTOM, L::HOP_UP)
}

/// Original: `Grunt_HopUp_08dbe2`.
pub fn hop_up(m: &mut impl Machine) -> Flow {
    hop(m, L::HOP_UP_ACC, L::HOP_UP_ANIM, L::HOP_UP_RUN);
    hop_up_run(m)
}

/// Original: `$08DC0E`.
pub fn hop_up_run(m: &mut impl Machine) -> Flow {
    hop_run(m, |y| y < L::HOP_TOP, L::HOP_DOWN)
}

// ---------------------------------------------------------------------------
// The one who waits and picks at random, and the jump when hit.
// ---------------------------------------------------------------------------

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Follows the scene (`$02783A`, leaves `a5` at the work area).
fn scene(m: &mut impl Machine, t: u32) {
    platforms::move_with_scene(m, t);
    let mut r = m.regs();
    r.a[5] = crate::layout::platforms::SCRATCH_BASE;
    m.set_regs(r);
}

/// Step with collision from the position in `d3`/`d4` (`$027CEE`).
fn move_probe(m: &mut impl Machine, t: u32) {
    let mut r = m.regs();
    r.a[5] = C::SCRATCH_BASE;
    m.set_regs(r);
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
}

/// Picks the next state at random (stay, look or walk). Original:
/// `Grunt_PickRand_2f3712_08dec2`.
fn pick_random(m: &mut impl Machine, t: u32) {
    m.spend(76);
    let (r, _) = rng::masked(m, 3);
    tasks::goto_by_table(m, t, L::RAND_STATES, r, None);
}

/// Appears at a fixed position and waits for the scroll to arrive. Original:
/// `Grunt_Rand_Idle_08dc4a`.
pub fn rand_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36);
    m.write_u16(t + L::POS[0], L::RAND_START.0);
    m.write_u16(t + L::POS[1], L::RAND_START.1);
    m.write_u16(t + L::SUB[0], 0);
    rand_idle_placed(m)
}

/// Like [`rand_idle`] but already placed by its spawn record (the templates
/// enter halfway through the routine). Original: `Grunt_Rand_Idle_08dc4a+$10`.
pub fn rand_idle_placed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(164);
    set_attr(m, t);
    facing_from_param(m, t);
    set_trigger(m, t);
    human_death::alloc_regs(m, t, L::HOPPER_GFX);
    anim::start(m, t, L::A_STAND);
    move_probe(m, t);
    anim::step(m, t);
    set_handler(m, t, L::RAND_STAND);
    cull_tail(m)
}

/// Still; when the animation ends, if the player is near (or, with a delay, if
/// the scroll has arrived) jumps, otherwise picks another state. Original:
/// `Grunt_Rand_Stand_08dc94`.
pub fn rand_stand(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::A_STAND);
    set_handler(m, t, L::RAND_STAND_LOOP);
    rand_stand_loop(m)
}

/// Original: `Grunt_Rand_Stand_08dc94__L08dca6`.
pub fn rand_stand_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scene(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 16) {
        let scroll = m.read_u8(t + L::PARAM_B) != 0;
        let jump = if branch(m, scroll) {
            m.spend(16);
            triggered(m, t)
        } else {
            m.spend(20 + 10);
            player_near_x(m, t, L::NEAR_X)
        };
        if taken(m, jump, 38) {
            set_handler(m, t, L::HIT);
        } else {
            m.spend(16);
            pick_random(m, t);
        }
    }
    cull_tail(m)
}

/// Looks to one side and picks another state. Original:
/// `Grunt_Rand_Stand2_08dcfa`.
pub fn rand_stand2(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::A_STAND2);
    set_handler(m, t, L::RAND_STAND2_LOOP);
    rand_stand2_loop(m)
}

/// Original: `Grunt_Rand_Stand2_08dcfa__L08dd0c`.
pub fn rand_stand2_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scene(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 16) {
        pick_random(m, t);
    }
    cull_tail(m)
}

/// Walks one animation cycle to a random side. Original:
/// `Grunt_Rand_Walk_08dd26`.
pub fn rand_walk(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 80);
    let (r, _) = rng::masked(m, 1);
    m.write_u8(t + L::PARAM_A, r as u8);
    m.spend(if r == 0 { 8 + 22 } else { 10 + 12 });
    let v = if r == 0 { L::WALK_VEL.wrapping_neg() } else { L::WALK_VEL };
    m.write_u16(t + L::VEL[0], v);
    facing_from_param(m, t);
    anim::start(m, t, L::A_WALK);
    set_handler(m, t, L::RAND_WALK_LOOP);
    rand_walk_loop(m)
}

/// Original: `Grunt_Rand_Walk_08dd26__L08dd5e`.
pub fn rand_walk_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene(m, t);
    integrate(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::RAND_STAND);
    cull_tail(m)
}

/// Template of the standing one: jumps as soon as the player comes near.
/// Original: `Grunt_Tmpl_Standing_08de64`.
pub fn standing(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    m.write_u8(t + L::PARAM_B, L::STANDING_PARAMS.0);
    m.write_u8(t + L::PARAM_A, L::STANDING_PARAMS.1);
    standing_placed(m)
}

/// Template table entry that respects `+$98`/`+$99`. Original:
/// `Grunt_Tmpl_Standing_08de64` (`$08DE70`).
pub fn standing_placed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    set_attr(m, t);
    facing_from_param(m, t);
    vel_x_from_param(m, t);
    human_death::alloc_regs(m, t, L::HOPPER_GFX);
    set_handler(m, t, L::STANDING_WAIT);
    standing_wait(m)
}

/// Original: `Grunt_Tmpl_Standing_08de64__L08de8c`.
pub fn standing_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::A_STAND);
    set_handler(m, t, L::STANDING_LOOP);
    standing_loop(m)
}

/// Original: `Grunt_Tmpl_Standing_08de64__L08de9e`.
pub fn standing_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    scene(m, t);
    anim::step(m, t);
    let go = player_near_x(m, t, L::NEAR_X);
    when(m, t, go, L::HIT);
    cull_tail(m)
}

/// Hit: drops a little and decides how long it will fly. Original:
/// `Grunt_Hit_08dd7e`.
pub fn hit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    let y = m.read_u16(t + L::POS[1]).wrapping_add(L::HIT_DROP);
    m.write_u16(t + L::POS[1], y);
    m.write_u16(t + L::TIMER, L::HIT_FRAMES.0);
    let (r, _) = rng::masked(m, L::HIT_FRAMES.1);
    let n = m.read_u16(t + L::TIMER).wrapping_add(r);
    m.write_u16(t + L::TIMER, n);
    scene(m, t);
    anim::step(m, t);
    set_handler(m, t, L::HIT_ANGLE_STATE);
    cull_tail(m)
}

/// Random launch angle. Original: `Grunt_Hit_Angle_08ddb0`.
pub fn hit_angle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(100);
    let (r, _) = rng::masked(m, L::HIT_ANGLE.1);
    m.write_u16(t + L::ANGLE, r.wrapping_add(L::HIT_ANGLE.0));
    scene(m, t);
    anim::step(m, t);
    set_handler(m, t, L::HIT_LAUNCH);
    cull_tail(m)
}

/// Thrown at a random speed. Original: `Grunt_Hit_Launch_08ddda`.
pub fn hit_launch(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(200);
    let (r, _) = rng::masked(m, L::HIT_SPEED.1);
    let speed = L::HIT_SPEED.0.wrapping_add(r);
    m.write_u16(t + L::SPEED, speed);
    let angle = m.read_u16(t + L::ANGLE);
    let (vx, vy) = trig::polar(m, angle, speed as i16);
    m.write_u16(t + L::VEL[0], vx as u16);
    m.write_u16(t + L::VEL[1], vy as u16);
    m.write_u8(t + L::FACING, 1);
    anim::start(m, t, L::HOP_DOWN_ANIM);
    scene(m, t);
    anim::step(m, t);
    set_handler(m, t, L::HIT_FLY);
    cull_tail(m)
}

/// Flies; when the time runs out goes on to fall in hops. Original:
/// `Grunt_Hit_Fly_08de2a`.
pub fn hit_fly(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    scene(m, t);
    integrate(m, t);
    anim::step(m, t);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if taken(m, n == 0, 72) {
        m.write_u16(t + L::ATTR, L::ATTR_HOPPER);
        let v = m.read_u16(t + L::SPEED);
        m.write_u16(t + L::VEL[0], v);
        m.write_u16(t + L::VEL[1], 0);
        set_handler(m, t, L::HOP_DOWN);
    }
    cull_tail(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integrate_carries() {
        assert_eq!(integrate_88(10, 0x80, 0x80), (11, 0));
        assert_eq!(integrate_88(10, 0x00, 0xFF80), (9, 0x80));
        assert_eq!(integrate_88(10, 0x40, 0x0200), (12, 0x40));
    }
}

// ---------------------------------------------------------------------------
// Templates 158 and 153, and the splinters.
// ---------------------------------------------------------------------------

/// Common step: follows the scene, is removed out of view and animates. Returns
/// the removal's `Flow`, if any.
fn scene_cull_step(m: &mut impl Machine) -> (Flow, bool) {
    let t = m.task_register();
    m.spend(32);
    scene(m, t);
    let f = cull_sub(m);
    if f != Flow::Return {
        return (f, false);
    }
    m.spend(16);
    (Flow::Return, anim::step(m, t))
}

fn scene_cull(m: &mut impl Machine) -> Flow {
    let (f, _) = scene_cull_step(m);
    if f == Flow::Return {
        m.spend(16);
    }
    f
}

/// Template 157: like 158 with other scripts. Original: `Grunt_Tmpl157_08d994`.
pub fn t157(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    set_attr(m, t);
    facing_from_param(m, t);
    set_trigger(m, t);
    alloc_a(m, t);
    anim::start(m, t, L::T157_ANIMS[0]);
    set_handler(m, t, L::T157_WAIT);
    t157_wait(m)
}

/// Original: `Grunt_Tmpl157_08d994+$22`.
pub fn t157_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let now = triggered(m, t);
    if taken(m, now, 64) {
        anim::start(m, t, L::T157_ANIMS[1]);
        set_handler(m, t, L::T157_LOOP);
    }
    scene_cull(m)
}

/// Carrier of a soldier: waits for the scroll (with `+$99` at 0 it never
/// arrives, as in the original) and then releases the soldier when someone sets
/// `+$5C`. Original: `Grunt_Carrier_08da30`.
pub fn carrier(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    m.write_u8(t + L::PARAM_A, 0);
    m.write_u8(t + L::PARAM_B, 0);
    m.write_u16(t + L::POS[0], L::RAND_START.0);
    m.write_u16(t + L::POS[1], L::RAND_START.1);
    m.write_u16(t + L::SUB[0], 0);
    carrier_placed(m)
}

/// Template 159: the same carrier, but with the position and parameters given
/// by its creator (the template table enters halfway through [`carrier`]).
/// Original: `Grunt_Carrier_08da30+$1C`.
pub fn carrier_placed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(140);
    set_attr(m, t);
    facing_from_param(m, t);
    set_trigger(m, t);
    alloc_b(m, t);
    m.write_u16(t + L::CARRIER_DROP_FLAG, 0);
    anim::start(m, t, L::CARRIER_ANIMS[0]);
    set_handler(m, t, L::CARRIER_WAIT);
    carrier_wait(m)
}

/// Original: `Grunt_Carrier_08da30+$42`.
pub fn carrier_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let now = triggered(m, t);
    if taken(m, now, 64) {
        anim::start(m, t, L::CARRIER_ANIMS[1]);
        set_handler(m, t, L::CARRIER_DROP);
    }
    scene_cull(m)
}

/// On signal `+$5C`, creates the released soldier at its position (same facing
/// and type) and stops checking the signal. Original:
/// `Grunt_Carrier_Drop_08da9e`.
pub fn carrier_drop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let drop = m.read_u16(t + L::CARRIER_DROP_FLAG) != 0;
    if taken(m, drop, 128) {
        let c = tasks::spawn(m, L::DROPPED, t);
        anim::copy_sprite_pos(m, t, c);
        let f = m.read_u8(t + L::FACING);
        m.write_u8(c + L::PARAM_A, f);
        m.write_u8(c + L::PARAM_B, L::DROPPED_PARAM_B);
        let k = m.read_u8(t + L::KIND);
        m.write_u8(c + L::KIND, k);
        set_handler(m, t, L::CARRIER_LOOP);
    }
    scene_cull(m)
}

/// Original: `Grunt_Carrier_Drop_08da9e+$32`.
pub fn carrier_loop(m: &mut impl Machine) -> Flow {
    scene_cull(m)
}

/// Released soldier: goes backwards and falls until out of view. Original:
/// `Grunt_Dropped_08dae2`.
pub fn dropped(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(196);
    m.write_u16(t + L::ATTR, L::DROPPED_ATTR);
    let a = m.read_u16(t + L::ATTR) & L::DROPPED_ATTR_MASK;
    m.write_u16(t + L::ATTR, a);
    m.write_u16(t + L::ATTR, a | L::DROPPED_ATTR_BITS);
    facing_from_param(m, t);
    vel_x_from_param(m, t);
    let v = m.read_u16(t + L::VEL[0]).wrapping_neg();
    m.write_u16(t + L::VEL[0], v);
    m.write_u16(t + L::ACC[1], L::DROPPED_ACC_Y);
    let y = m.read_u16(t + L::POS[1]).wrapping_add(L::DROPPED_DY);
    m.write_u16(t + L::POS[1], y);
    alloc_b(m, t);
    anim::start(m, t, L::DROPPED_ANIM);
    set_handler(m, t, L::DROPPED_LOOP);
    dropped_loop(m)
}

/// Original: `Grunt_Dropped_08dae2+$40`.
pub fn dropped_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    scene(m, t);
    integrate_accel(m, t);
    let out = items::out_of_view_seen(m, t, None);
    if taken(m, out, 24) {
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Template 158: still until the scroll reaches its point, then changes script.
/// Original: `Grunt_Tmpl158_08d9e2`.
pub fn t158(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    set_attr(m, t);
    facing_from_param(m, t);
    set_trigger(m, t);
    alloc_a(m, t);
    anim::start(m, t, L::T158_ANIMS[0]);
    set_handler(m, t, L::T158_WAIT);
    t158_wait(m)
}

/// Original: `Grunt_Tmpl158_08d9e2+$22`.
pub fn t158_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let now = triggered(m, t);
    if taken(m, now, 64) {
        anim::start(m, t, L::T158_ANIMS[1]);
        set_handler(m, t, L::T158_LOOP);
    }
    t158_loop(m)
}

/// Original: `Grunt_Tmpl158_08d9e2+$3C`.
pub fn t158_loop(m: &mut impl Machine) -> Flow {
    scene_cull(m)
}

/// Script by direction (`+$99` bits 4–6), if the table has one. Original:
/// `Grunt_LoadMapByDir_08e172`.
pub fn anim_by_dir(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(76 + 16);
    let k = u32::from((m.read_u8(t + L::PARAM_B) >> 4) & 7);
    let a = m.read_u32(L::DIR_ANIMS + k * 4);
    if taken(m, a != L::NO_ANIM, 16) {
        anim::start(m, t, a);
    }
    a
}

/// Template 153: runs straight until it leaves by one side. Original:
/// `Grunt_Tmpl153_08df4a`.
pub fn t153(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(156);
    set_attr(m, t);
    facing_from_param(m, t);
    vel_x_from_param(m, t);
    alloc_by_kind(m, t);
    anim_by_dir(m, t);
    move_probe(m, t);
    anim::step(m, t);
    set_handler(m, t, L::T153_RUN);
    Flow::Return
}

/// Original: `Grunt_Run_08df72`.
pub fn t153_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    integrate_axis(m, t, 0);
    scene(m, t);
    let out = super::critters::out_x(m, t);
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Splinter of variant `k`: thrown upwards with random values and falls on
/// reaching the grandparent's Y. Original: `Shard_V0_08ee96`,
/// `Shard_V1_08eeac`, `Shard_V2_08eec2`.
pub fn shard(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend([58, 58, 48][k] + 192);
    anim::start(m, t, L::SHARD_ANIMS[k]);
    m.write_u8(t + L::SHARD_KIND, k as u8);
    let r = rng::masked(m, L::SHARD_RAND).0;
    m.write_u16(t + L::VEL[1], r.wrapping_neg());
    let r = rng::masked(m, L::SHARD_RAND).0;
    m.write_u16(t + L::ACC[1], r.wrapping_sub(L::SHARD_ACC_BASE));
    facing_from_param(m, t);
    anim::alloc_entry(m, t, L::SHARD_GFX);
    let o = m.read_u32(t + T::OWNER);
    let g = m.read_u32(o + T::OWNER);
    let y = m.read_u16(g + L::POS[1]);
    m.write_u16(t + L::SHARD_FLOOR, y);
    set_handler(m, t, L::SHARD_FLY);
    shard_fly(m)
}

/// Original: `Shard_V0_08ee96+$82`.
pub fn shard_fly(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    integrate_accel(m, t);
    let go = m.read_u16(t + L::SHARD_FLOOR) as i16 >= m.read_u16(t + L::POS[1]) as i16;
    when(m, t, go, L::SHARD_LAND);
    scene_cull(m)
}

/// On falling. The original compares with variant 0 all three times, so only 0
/// changes script. Original: `Shard_Land_08ef40`.
pub fn shard_land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let first = m.read_u8(t + L::SHARD_KIND) == 0;
    m.spend(if first { 16 + 8 + 46 } else { 3 * (16 + 10) });
    if first {
        anim::start(m, t, L::SHARD_LAND_ANIMS[0]);
    }
    set_handler(m, t, L::SHARD_LAND_LOOP);
    shard_land_loop(m)
}

/// Ends with the script. Original: `Shard_Land_08ef40+$54`.
pub fn shard_land_loop(m: &mut impl Machine) -> Flow {
    let (f, done) = scene_cull_step(m);
    if f != Flow::Return {
        return f;
    }
    if taken(m, done, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Sentry: fixed soldier who advances in steps of `SENTRY_STEP` pixels,
/// stopping `+$9A` frames between them. Original: `Sentry_Init_08e1fa`.
pub fn sentry(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    let (a, b, k) = L::SENTRY_PARAMS;
    m.write_u8(t + L::PARAM_A, a);
    m.write_u8(t + L::PARAM_B, b);
    m.write_u8(t + L::KIND, k);
    m.write_u16(t + L::POS[0], L::SENTRY_POS.0);
    m.write_u16(t + L::POS[1], L::SENTRY_POS.1);
    m.write_u16(t + L::SUB[0], 0);
    sentry_placed(m)
}

/// Template table entry that respects parameters and position. Original:
/// `Sentry_Init_08e1fa` (`$08E21C`).
pub fn sentry_placed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(160);
    facing_from_param(m, t);
    vel_x_from_param(m, t);
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::FACING, f ^ 1);
    anim::alloc_entry(m, t, L::SENTRY_GFX);
    anim::start(m, t, L::SENTRY_ANIM);
    m.write_u16(t + L::ATTR, 0xFFFF);
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f | 1 << 6);
    m.write_u32(t + T::HANDLER, L::SENTRY_RUN);
    sentry_run(m)
}

/// When the script ends takes the step and waits. Original:
/// `Sentry_Init_08e1fa` (`$08E252`).
pub fn sentry_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    if let f @ Flow::Goto(_) = cull(m) {
        return f;
    }
    m.spend(16);
    let done = anim::step(m, t);
    if taken(m, done, 16 + 48) {
        let x = m.read_u16(t + L::POS[0]);
        let left = m.read_u8(t + L::PARAM_A) == 0;
        let x = if taken(m, left, 26) {
            x.wrapping_sub(L::SENTRY_STEP)
        } else {
            m.spend(16);
            x.wrapping_add(L::SENTRY_STEP)
        };
        m.write_u16(t + L::POS[0], x);
        let w = m.read_u8(t + L::KIND);
        m.write_u8(t + L::TIMER, w);
        m.write_u32(t + T::HANDLER, L::SENTRY_WAIT);
    }
    m.spend(16);
    Flow::Return
}

/// Original: `Sentry_Wait_08e288`.
pub fn sentry_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12 + 32);
    let n = m.read_u8(t + L::TIMER).wrapping_sub(1);
    m.write_u8(t + L::TIMER, n);
    if taken(m, n == 0, 64) {
        anim::start(m, t, L::SENTRY_ANIM);
        m.write_u32(t + T::HANDLER, L::SENTRY_RUN);
    }
    integrate(m, t);
    let f = cull(m);
    if f == Flow::Return {
        m.spend(16);
    }
    f
}

// ---------------------------------------------------------------------------
// Second variant of the one who picks at random, runner and templates
// 154/160/180.
// ---------------------------------------------------------------------------

/// `jsr out_x; bcc; jmp $518`: removed on leaving by one side.
fn out_or_finish(m: &mut impl Machine, t: u32) -> Option<Flow> {
    m.spend(16);
    let out = super::critters::out_x(m, t);
    taken(m, out, 8).then(|| tasks::finish(m))
}

fn out_tail(m: &mut impl Machine, t: u32) -> Flow {
    if let Some(f) = out_or_finish(m, t) {
        return f;
    }
    m.spend(16);
    Flow::Return
}

/// Runs off to the right at speed $20 + 0..15 (state of template 153).
fn flee(m: &mut impl Machine, t: u32) {
    m.spend(142);
    let (r, _) = rng::masked(m, L::FLEE_SPEED.1);
    m.write_u8(t + L::PARAM_B, L::FLEE_SPEED.0);
    let b = m.read_u8(t + L::PARAM_B).wrapping_add(r as u8);
    m.write_u8(t + L::PARAM_B, b);
    m.write_u8(t + L::PARAM_A, 1);
    facing_from_param(m, t);
    vel_x_from_param(m, t);
    anim_by_dir(m, t);
    set_handler(m, t, L::T153_RUN);
}

/// Picks at random the next state of the second variant. Original:
/// `Grunt_PickRand_2f3722_08e09c`.
fn pick_random2(m: &mut impl Machine, t: u32) {
    m.spend(76);
    let (r, _) = rng::masked(m, 3);
    tasks::goto_by_table(m, t, L::RAND2_STATES, r, None);
}

/// Runner: appears at a fixed position with speed $10. Original:
/// `Grunt_Runner_08dee0`.
pub fn runner(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    m.write_u16(t + L::POS[0], L::RUNNER_START.0);
    m.write_u16(t + L::POS[1], L::RUNNER_START.1);
    m.write_u16(t + L::SUB[0], 0);
    m.write_u8(t + L::PARAM_B, L::RUNNER_PARAMS.1);
    m.write_u8(t + L::PARAM_A, L::RUNNER_PARAMS.0);
    runner_placed(m)
}

/// Template 165: placed by its record; without a speed takes the default one.
/// Original: `Grunt_Runner_08dee0+$1C`.
pub fn runner_placed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let none = m.read_u8(t + L::PARAM_B) == 0;
    if taken(m, none, 12) {
        m.write_u8(t + L::PARAM_B, L::RUNNER_PARAMS.1);
    }
    runner_go(m)
}

/// Template 166: also respects a speed of 0. Original:
/// `Grunt_Runner_08dee0+$2C`.
pub fn runner_go(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(132);
    set_attr(m, t);
    facing_from_param(m, t);
    vel_x_from_param(m, t);
    anim::alloc_entry(m, t, L::RUNNER_GFX);
    anim::start(m, t, L::RUNNER_ANIM);
    set_handler(m, t, L::RUNNER_LOOP);
    runner_loop(m)
}

/// Original: `Grunt_Runner_08dee0+$54`.
pub fn runner_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene(m, t);
    integrate_axis(m, t, 0);
    let f = cull_jsr(m, L::RUNNER_CULL_RET);
    if f != Flow::Return {
        return f;
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Template 154: like 153 but starts still (second variant). Original:
/// `Grunt_Tmpl154_08df94`.
pub fn t154(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(140);
    set_attr(m, t);
    facing_from_param(m, t);
    vel_x_from_param(m, t);
    alloc_by_kind(m, t);
    move_probe(m, t);
    anim::step(m, t);
    set_handler(m, t, L::RAND2_STAND);
    Flow::Return
}

/// Still; when the script ends runs off if the player is near, or picks another
/// state. Original: `Grunt2_Rand_Stand_08dfb8`.
pub fn rand2_stand(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::A2_STAND);
    set_handler(m, t, L::RAND2_STAND_LOOP);
    rand2_stand_loop(m)
}

/// Original: `Grunt2_Rand_Stand_08dfb8+$12`.
pub fn rand2_stand_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scene(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 20) {
        let near = player_near_x(m, t, L::NEAR_X);
        if !branch(m, !near) {
            flee(m, t);
        } else {
            m.spend(16);
            pick_random2(m, t);
        }
    }
    out_tail(m, t)
}

/// Looks to one side and picks another state. Original:
/// `Grunt2_Rand_Stand2_08e02a`.
pub fn rand2_stand2(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::A2_STAND2);
    set_handler(m, t, L::RAND2_STAND2_LOOP);
    rand2_stand2_loop(m)
}

/// Original: `Grunt2_Rand_Stand2_08e02a+$12`.
pub fn rand2_stand2_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scene(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 16) {
        pick_random2(m, t);
    }
    out_tail(m, t)
}

/// Walks one script cycle and stands still again. Original:
/// `Grunt2_Rand_Walk_08e060`.
pub fn rand2_walk(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::A2_WALK);
    set_handler(m, t, L::RAND2_WALK_LOOP);
    rand2_walk_loop(m)
}

/// Original: `Grunt2_Rand_Walk_08e060+$12`.
pub fn rand2_walk_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene(m, t);
    integrate_axis(m, t, 0);
    let go = anim::step(m, t);
    when(m, t, go, L::RAND2_STAND);
    out_tail(m, t)
}

/// Appears at a fixed position walking. Original: `Grunt2_Spawn_08e0ba`.
pub fn rand2_spawn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    m.write_u16(t + L::POS[0], L::RAND2_START.0);
    m.write_u16(t + L::POS[1], L::RAND2_START.1);
    m.write_u16(t + L::SUB[0], 0);
    let (a, b, k) = L::RAND2_PARAMS;
    m.write_u8(t + L::PARAM_A, a);
    m.write_u8(t + L::KIND, k);
    m.write_u8(t + L::PARAM_B, b);
    rand2_placed(m)
}

/// Template 155: placed by its record. Original: `Grunt2_Spawn_08e0ba+$22`.
pub fn rand2_placed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(176);
    set_attr(m, t);
    facing_from_param(m, t);
    vel_x_from_param(m, t);
    alloc_by_kind(m, t);
    move_probe(m, t);
    anim::step(m, t);
    set_handler(m, t, L::RAND2_RUN);
    anim::start(m, t, L::A2_WALK);
    Flow::Return
}

/// Walks; at the end of each cycle runs off if the player is near. Original:
/// `Grunt2_Run_08e10c`.
pub fn rand2_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    integrate_axis(m, t, 0);
    let done = anim::step(m, t);
    if taken(m, done, 20) {
        let near = player_near_x(m, t, L::NEAR_X);
        if !branch(m, !near) {
            flee(m, t);
        } else {
            m.spend(36);
            anim::start(m, t, L::A2_WALK);
        }
    }
    out_tail(m, t)
}

/// Template 160: waits for the scroll, changes script and follows the scene.
/// Original: `Grunt_Tmpl160_08e19c`.
pub fn t160(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(132);
    set_attr(m, t);
    facing_from_param(m, t);
    set_trigger(m, t);
    anim::alloc_entry(m, t, L::T160_GFX);
    anim::start(m, t, L::T160_ANIMS[0]);
    set_handler(m, t, L::T160_LOOP);
    t160_loop(m)
}

/// Original: `Grunt_Tmpl160_08e19c+$28`.
pub fn t160_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let now = triggered(m, t);
    if taken(m, now, 64) {
        anim::start(m, t, L::T160_ANIMS[1]);
        set_handler(m, t, L::T160_RUN);
    }
    t160_run(m)
}

/// Original: `Grunt_Tmpl160_08e19c+$42`.
pub fn t160_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let out = super::critters::out_x_wide(m, t);
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Template 180: a fixed script, removed when it ends. Checks the scroll
/// trigger but sets the same state in both cases (like the original). Original:
/// `Grunt_Tmpl180_08e2ac`.
pub fn t180(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(176 + 16);
    set_attr(m, t);
    facing_from_param(m, t);
    set_trigger(m, t);
    anim::alloc_entry(m, t, L::T180_GFX);
    anim::start(m, t, L::T180_ANIM);
    m.write_u16(t + L::ATTR, L::ATTR_NONE);
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f | L::FLAGS_12_BIT);
    set_handler(m, t, L::T180_RUN);
    let go = triggered(m, t);
    when(m, t, go, L::T180_RUN);
    Flow::Return
}

/// Original: `Grunt_Tmpl180_Run_08e2f0`.
pub fn t180_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scene(m, t);
    let f = cull_jsr(m, L::T180_CULL_RET);
    if f != Flow::Return {
        return f;
    }
    m.spend(16);
    let done = anim::step(m, t);
    if taken(m, done, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Template 181: swing that goes back and forth accelerating to the speed in
/// its record (half of `+$99` × 32). Original: `Swinger_Tmpl181_08e30c`.
pub fn swinger(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    facing_from_param(m, t);
    vel_x_from_param(m, t);
    let v = (m.read_u16(t + L::VEL[0]) as i16) >> 1;
    m.write_u16(t + L::VEL[0], v as u16);
    anim::alloc_entry(m, t, L::SWING_GFX);
    m.write_u16(t + L::ATTR, L::ATTR_NONE);
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f | L::FLAGS_12_BIT);
    m.write_u16(t + L::SWING_TOP, v as u16);
    swing(m)
}

/// Starts a swing from rest. Original: `Swinger_Tmpl181_08e30c+$28`.
pub fn swing(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64 + 44);
    anim::start(m, t, L::SWING_ANIMS[0]);
    m.write_u16(t + L::VEL[0], 0);
    let left = m.read_u8(t + L::PARAM_A) == 0;
    m.spend(if left { 8 + 22 } else { 10 + 12 });
    let a = if left { L::SWING_ACC.wrapping_neg() } else { L::SWING_ACC };
    m.write_u16(t + L::ACC[0], a);
    facing_from_param(m, t);
    set_handler(m, t, L::SWING_LOOP);
    swing_loop(m)
}

/// Original: `Swinger_Tmpl181_08e30c+$5C`.
pub fn swing_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    integrate_axis(m, t, 0);
    scene(m, t);
    let v = m.read_u16(t + L::VEL[0]).wrapping_add(m.read_u16(t + L::ACC[0]));
    m.write_u16(t + L::VEL[0], v);
    let top = m.read_u16(t + L::SWING_TOP) as i16;
    let left = m.read_u8(t + L::PARAM_A) == 0;
    m.spend(if left { 8 + 24 + 10 } else { 10 + 24 });
    let reached = if left { v as i16 <= top } else { v as i16 >= top };
    when(m, t, reached, L::SWING_PAUSE);
    swing_tail(m, t)
}

/// `jsr out_x; bcc; jmp $518; ... jsr anim_step; rts`.
fn swing_tail(m: &mut impl Machine, t: u32) -> Flow {
    if let Some(f) = out_or_finish(m, t) {
        return f;
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Keeps the speed for some frames (those left + 0..7). Original:
/// `Swinger_Pause_08e3c4`.
pub fn swing_pause(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    let (r, _) = rng::masked(m, L::SWING_PAUSE_RAND);
    let n = m.read_u16(t + L::TIMER).wrapping_add(r);
    m.write_u16(t + L::TIMER, n);
    set_handler(m, t, L::SWING_PAUSE_LOOP);
    swing_pause_loop(m)
}

/// Original: `Swinger_Pause_08e3c4+$14`.
pub fn swing_pause_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28 + 32);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    when(m, t, n as i16 <= 0, L::SWING_BACK);
    integrate_axis(m, t, 0);
    scene(m, t);
    swing_tail(m, t)
}

/// Brakes (opposite acceleration) for 12 + 0..7 frames or until it stops.
/// Original: `Swinger_Back_08e40e`.
pub fn swing_back(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    let (r, _) = rng::masked(m, L::SWING_PAUSE_RAND);
    m.write_u16(t + L::TIMER, r.wrapping_add(L::SWING_BACK_FRAMES));
    let a = m.read_u16(t + L::ACC[0]).wrapping_neg();
    m.write_u16(t + L::ACC[0], a);
    anim::start(m, t, L::SWING_ANIMS[1]);
    set_handler(m, t, L::SWING_BACK_LOOP);
    swing_back_loop(m)
}

/// Original: `Swinger_Back_08e40e+$28`.
pub fn swing_back_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84 + 16);
    integrate_axis(m, t, 0);
    scene(m, t);
    let v = m.read_u16(t + L::VEL[0]).wrapping_add(m.read_u16(t + L::ACC[0]));
    m.write_u16(t + L::VEL[0], v);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    when(m, t, n as i16 <= 0, L::SWING_TURN);
    let left = m.read_u8(t + L::PARAM_A) == 0;
    m.spend(if left { 8 + 16 + 10 } else { 10 + 16 });
    let stopped = if left { v as i16 >= 0 } else { v as i16 <= 0 };
    when(m, t, stopped, L::SWING_TURN);
    swing_tail(m, t)
}

/// Turns around and swings back to the other side. Original:
/// `Swinger_Turn_08e4a2`.
pub fn swing_turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::SWING_ANIMS[2]);
    set_handler(m, t, L::SWING_TURN_LOOP);
    swing_turn_loop(m)
}

/// Original: `Swinger_Turn_08e4a2+$12`.
pub fn swing_turn_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scene(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 56) {
        let top = m.read_u16(t + L::SWING_TOP).wrapping_neg();
        m.write_u16(t + L::SWING_TOP, top);
        let a = m.read_u8(t + L::PARAM_A) ^ 1;
        m.write_u8(t + L::PARAM_A, a);
        set_handler(m, t, L::SWING);
    }
    out_tail(m, t)
}

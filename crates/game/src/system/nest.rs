//! Critter nest: releases its swarm on appearing and takes several hits (each
//! with its animation) until wrecked. If its owner loses the hit box, the nest
//! falls. The critters flutter around the nest (sometimes aiming at it,
//! sometimes at random) and flee from it when the nest warns them.
//!
//! Original: `Nest_Spawn3_08e738` … `Nest_DestroyedWait_08e9d4`, `$08E9FC`,
//! `$08EA16`, `$08EA50` and `Swarmer_*` (`$08EB56`–`$08ECD8`,
//! `asm/enemies/critters_rings_08e4e6.s`). Also the invisible nest (`Nest2_*`,
//! `$08EA74`), which scares the swarm with every hit, and the loose critter
//! without a nest (`$08ECDA`).

use super::{anim, banner, collision, critters, fort, grunt, platforms, rng, tasks, trig};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{nest as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Takes hits again (clears bit 3 of `FLAGS2`) with its health.
fn arm(m: &mut impl Memory, t: u32) {
    let f = m.read_u8(t + T::FLAGS2);
    m.write_u8(t + T::FLAGS2, f & !L::NO_HIT);
    m.write_u16(t + L::HEALTH, L::HEALTH_INIT);
}

/// Setup with 3 critters and no owner to watch. Original: `Nest_Spawn3_08e738`.
pub fn spawn3(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(34);
    m.write_u8(t + L::SWARM, L::SWARM_DEFAULT);
    m.write_u16(t + L::FREE_STANDING, 0);
    setup(m, t)
}

/// Setup of template 185 (watches its owner; the swarm is given by the
/// parameters). Original: `Nest_Tmpl185_08e746`.
pub fn tmpl185(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    grunt::set_attr(m, t);
    m.write_u16(t + L::FREE_STANDING, 1);
    setup(m, t)
}

/// Graphic, script, hit box and the swarm. Original: `Nest_Tmpl185_08e746+$A`.
fn setup(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(136 + 28);
    grunt::facing_from_param(m, t);
    anim::alloc_entry(m, t, L::GFX);
    anim::start(m, t, L::S_IDLE);
    m.write_u32(t + L::HITBOX, L::HITBOX_BOX);
    arm(m, t);
    loop {
        let n = m.read_u8(t + L::SWARM).wrapping_sub(1);
        m.write_u8(t + L::SWARM, n);
        m.spend(28);
        if branch(m, (n as i8) < 0) {
            break;
        }
        m.spend(58);
        let c = tasks::spawn(m, L::SWARMER, t);
        anim::copy_sprite_pos(m, t, c);
    }
    set_handler(m, t, L::STAGE[0]);
    stage_run(m)
}

/// End of every state: out of view, removed with its children; if it watches
/// the owner and that has no box left, falls. Original: the end of each state
/// (`$08E7C2`…) with `$08EA50`.
fn tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16);
    let out = critters::out_x(m, t);
    if taken(m, out, 24) {
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(32 + 16 + 16);
    let watch = m.read_u16(t + L::FREE_STANDING) == 0;
    if branch(m, watch) {
        m.spend(36);
        let owner = m.read_u32(t + T::OWNER);
        let gone = m.read_u32(owner + L::HITBOX) == L::NO_HITBOX;
        when(m, t, gone, L::FALL_RUN);
    }
    Flow::Return
}

/// Index of the waiting state by the current routine.
fn stage_of(m: &mut impl Memory, t: u32, table: &[u32]) -> usize {
    let h = m.read_u32(t + T::HANDLER);
    table.iter().position(|&x| x == h).unwrap_or(0)
}

/// Waiting while whole: when hit goes to its hit animation. Original: the loops
/// of `Nest_Tmpl185_08e746`, `Nest_Stage2_08e822`, `Nest_Stage3_08e8b0` and
/// `Nest_Stage4_08e93e`.
pub fn stage_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let k = stage_of(m, t, &L::STAGE_RUN);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let go = fort::hit_side(m, t).is_some();
    when(m, t, go, L::HIT[k]);
    tail(m, t)
}

/// Original: `Nest_Stage2_08e822` / `Nest_Stage3_08e8b0` / `Nest_Stage4_08e93e`
/// (`k` = 1, 2, 3).
pub fn stage(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(56);
    arm(m, t);
    set_handler(m, t, L::STAGE_RUN[k]);
    stage_run(m)
}

/// Hit `k`: its animation and, at the end, the next state. Original:
/// `Nest_Stage1_Hit_08e7de`, `Nest_Stage2_Hit_08e86c`,
/// `Nest_Stage3_Hit_08e8fa`.
pub fn hit(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_HIT[k]);
    set_handler(m, t, L::HIT_RUN[k]);
    hit_run(m)
}

/// Original: the loops of the hits (`+$12`).
pub fn hit_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let k = stage_of(m, t, &L::HIT_RUN);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::AFTER_HIT[k]);
    tail(m, t)
}

/// Wrecked: no hit box, its animation, and stays still. Original:
/// `Nest_Destroyed_08e988`.
pub fn destroyed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    anim::start(m, t, L::S_DESTROYED);
    set_handler(m, t, L::DESTROYED_RUN);
    destroyed_run(m)
}

/// Original: `Nest_Destroyed_08e988+$1A`.
pub fn destroyed_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::DESTROYED_WAIT);
    tail(m, t)
}

/// Original: `Nest_DestroyedWait_08e9d4`.
pub fn destroyed_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    tail(m, t)
}

/// Starts to fall (no hit box). Original: `$08E9FC`.
pub fn fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    m.write_u16(t + L::VEL_Y, L::FALL_VEL_Y);
    m.write_u16(t + L::ACC_Y, L::FALL_ACC_Y);
    set_handler(m, t, L::FALL_RUN);
    fall_run(m)
}

/// Falls; on touching ground or leaving the view is removed with its children.
/// Original: `$08EA16`.
pub fn fall_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let landed = collision::fall(m, t);
    if taken(m, landed, 24) {
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let out = critters::out_x(m, t);
    if taken(m, out, 24) {
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Flight speed with the stored angle and rate `r`; faces where it goes.
fn fly_towards(m: &mut impl Memory, t: u32, r: u16) {
    let a = m.read_u16(t + L::ANGLE);
    let (vx, vy) = trig::polar(m, a, r as i16);
    m.write_u16(t + L::VEL_X, vx as u16);
    m.write_u16(t + L::VEL_Y, vy as u16);
    let cost = if branch(m, (vx as i16) >= 0) { 12 } else { 22 };
    m.spend(cost);
    m.write_u8(t + L::FACING, u8::from((vx as i16) >= 0));
}

/// Angle towards (`dx`, `dy`).
fn aim(m: &mut impl Memory, t: u32, dx: u16, dy: u16) {
    let a = banner::atan2(m, dx, dy);
    m.write_u16(t + L::ANGLE, u16::from(a));
}

/// Critter of the swarm: graphic, script and first flight towards the nest.
/// Original: `Swarmer_Init_08eb56`.
pub fn swarmer(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    anim::alloc_entry(m, t, L::GFX);
    anim::start(m, t, L::S_SWARMER);
    swarmer_aim_parent(m)
}

/// Aims at the nest. Original: `Swarmer_AimParent_08eb6c`.
pub fn swarmer_aim_parent(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(118);
    let o = m.read_u32(t + T::OWNER);
    let dx = m.read_u16(o + L::X).wrapping_sub(L::NEST_CENTER.0).wrapping_sub(m.read_u16(t + L::X));
    let dy = m.read_u16(o + L::Y).wrapping_sub(L::NEST_CENTER.1).wrapping_sub(m.read_u16(t + L::Y));
    aim(m, t, dx, dy);
    swarmer_go(m, t)
}

/// Aims at random. Original: `Swarmer_AimRandom_08eb96`.
pub fn swarmer_aim_random(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let (a, _) = rng::masked(m, 0xFF);
    m.write_u16(t + L::ANGLE, a);
    swarmer_go(m, t)
}

/// Random speed and a few frames of flight. Original:
/// `Swarmer_AimRandom_08eb96+$E`.
fn swarmer_go(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(100 + 68);
    let (r, _) = rng::masked(m, 0xFF);
    fly_towards(m, t, r.wrapping_add(L::SWARM_SPEED));
    let (n, _) = rng::masked(m, 3);
    m.write_u16(t + L::TIMER, n + 1);
    set_handler(m, t, L::SWARMER_RUN);
    swarmer_run(m)
}

/// Flight: at the end picks another heading (1 time in 4 towards the nest); if
/// the nest warns, flees. Original: `Swarmer_AimRandom_08eb96+$60`.
pub fn swarmer_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    grunt::integrate(m, t);
    platforms::move_with_scene(m, t);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if taken(m, n as i16 <= 0, 28) {
        let (r, _) = rng::masked(m, 3);
        let cost = if branch(m, r != 0) { 28 } else { 38 };
        m.spend(cost);
        set_handler(m, t, if r == 0 { L::SWARMER_AIM_PARENT } else { L::SWARMER_AIM_RANDOM });
    }
    let o = m.read_u32(t + T::OWNER);
    m.spend(32 + 16);
    let alarm = m.read_u8(o + L::ALARM) != 0;
    when(m, t, alarm, L::SWARMER_FLEE);
    anim::step(m, t);
    grunt::cull_tail(m)
}

/// Flees from the nest for a few frames and aims at it again. Original:
/// `Swarmer_Flee_08ec50`.
pub fn swarmer_flee(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(180 + 40);
    let o = m.read_u32(t + T::OWNER);
    let dx = m.read_u16(t + L::X).wrapping_add(L::NEST_CENTER.0).wrapping_sub(m.read_u16(o + L::X));
    let dy = m.read_u16(t + L::Y).wrapping_add(L::NEST_CENTER.1).wrapping_sub(m.read_u16(o + L::Y));
    aim(m, t, dx, dy);
    fly_towards(m, t, L::FLEE_SPEED);
    m.write_u16(t + L::TIMER, L::FLEE_FRAMES);
    set_handler(m, t, L::SWARMER_FLEE_RUN);
    swarmer_flee_run(m)
}

/// Original: `Swarmer_Flee_08ec50+$60`.
pub fn swarmer_flee_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60 + 16);
    grunt::integrate(m, t);
    platforms::move_with_scene(m, t);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    let go = n as i16 <= 0;
    when(m, t, go, L::SWARMER_AIM_PARENT);
    anim::step(m, t);
    grunt::cull_tail(m)
}

// --- Invisible nest and loose critter
// ------------------------------------------

/// Nest without a drawing (template 187): only its hit box and the swarm.
/// Original: `Nest2_Tmpl187_08ea74`.
pub fn hidden(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    grunt::set_attr(m, t);
    m.write_u32(t + L::HITBOX, L::HIDDEN_BOX);
    arm(m, t);
    m.write_u8(t + L::ALARM, 0);
    loop {
        let n = m.read_u8(t + L::HIDDEN_SWARM).wrapping_sub(1);
        m.write_u8(t + L::HIDDEN_SWARM, n);
        m.spend(28);
        if branch(m, (n as i8) < 0) {
            break;
        }
        m.spend(58);
        let c = tasks::spawn(m, L::SWARMER, t);
        anim::copy_sprite_pos(m, t, c);
    }
    m.spend(28);
    set_handler(m, t, L::HIDDEN_RUN);
    hidden_run(m)
}

/// Original: `Nest2_Tmpl187_08ea74+$44`.
pub fn hidden_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = fort::hit_side(m, t).is_some();
    when(m, t, go, L::HIDDEN_HIT);
    hidden_tail(m, t)
}

/// Out of view loses its box and is removed with the swarm.
fn hidden_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16);
    let out = critters::out_x(m, t);
    if taken(m, out, 56) {
        m.write_u32(t + L::HITBOX, L::NO_HITBOX);
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Hit: one frame of alarm (the swarm flees). Original: `Nest2_Hit_08eaee`.
pub fn hidden_hit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    m.write_u8(t + L::ALARM, 1);
    m.write_u16(t + L::TIMER, L::ALARM_FRAMES);
    set_handler(m, t, L::HIDDEN_WAIT);
    Flow::Return
}

/// For a while takes no hits. Original: `Nest2_HitWait_08eb02`.
pub fn hidden_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u8(t + L::ALARM, 0);
    set_handler(m, t, L::HIDDEN_WAIT_RUN);
    hidden_wait_run(m)
}

/// Original: `Nest2_HitWait_08eb02+$A`.
pub fn hidden_wait_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    platforms::move_with_scene(m, t);
    let over = tick(m, t);
    if taken(m, over, 68) {
        arm(m, t);
        m.write_u8(t + L::ALARM, 0);
        set_handler(m, t, L::HIDDEN_RUN);
    }
    hidden_tail(m, t)
}

/// Subtracts 1 from the timer; is it over?
fn tick(m: &mut impl Memory, t: u32) -> bool {
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    n as i16 <= 0
}

/// Loose creature (template 186). Original: `Swarmer_Tmpl186_08ecda`.
pub fn loose(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    grunt::set_attr(m, t);
    grunt::facing_from_param(m, t);
    anim::alloc_entry(m, t, L::GFX);
    anim::start(m, t, L::S_SWARMER);
    wander(m)
}

/// Another random heading for 2 to 5 frames. Original: `Swarmer_Wander_08ecf8`.
pub fn wander(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(172 + 28);
    let (a, _) = rng::masked(m, 0xFF);
    m.write_u16(t + L::ANGLE, a);
    let (r, _) = rng::masked(m, 0xFF);
    fly_towards(m, t, r.wrapping_add(L::WANDER_SPEED));
    let (n, _) = rng::masked(m, 3);
    m.write_u16(t + L::TIMER, n + 2);
    set_handler(m, t, L::WANDER_RUN);
    wander_run(m)
}

/// Original: `Swarmer_Wander_08ecf8+$60`.
pub fn wander_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60 + 16);
    grunt::integrate(m, t);
    platforms::move_with_scene(m, t);
    let go = tick(m, t);
    when(m, t, go, L::WANDER);
    anim::step(m, t);
    grunt::cull_tail(m)
}

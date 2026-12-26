//! Heavy weapon projectiles: the machine gun bullet and the rocket launcher's
//! rocket (the shotgun's is in [`super::thrown`]).
//!
//! The bullet appears in front of the player by the firing direction, advances
//! with its script and damages with its attack list. The rocket accelerates in
//! the firing direction, leaves a trail every three frames and carries a
//! "seeker" task that follows it with a damage-free box against the enemies: on
//! touching one, it corrects the rocket's acceleration towards it. On hitting
//! the ground it explodes; on hitting a target, it bursts.
//!
//! Original: `Flag_Init_09c4d4` (bullet) and `Crate_Init_09bea6` …
//! `Crate_ChuteFollowX_09c1ac` (rocket), in
//! `asm/props/items_score_crates_09a0bc.s`. The decompilation names them flag
//! and crate; they are the projectiles of `PlayerFire_HMG_*` and
//! `PlayerFire_Rocket_*` (`layout::player_fire::HEAVY_SHOT`).

use super::{anim, boss_part, explosion, hits, items, motion, platforms, slug, sound, tasks, trig, video};
use crate::cycles::branch;
use crate::entity::Entity;
use crate::layout::{task as T, heavy_shot as L};
use crate::mem::{Flow, Machine, Memory};
use crate::player::controls;

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn set_bit(m: &mut impl Memory, a: u32, b: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v | b);
}

fn neg16(m: &mut impl Memory, a: u32) {
    let v = m.read_u16(a);
    m.write_u16(a, v.wrapping_neg());
}

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a);
    m.write_u16(a, v.wrapping_add(d));
}

/// Common sprite attributes: base `attr` and projectile priority.
fn set_shot_attr(m: &mut impl Memory, t: u32, attr: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_MASK) | L::ATTR_BITS);
}

fn vertical(m: &mut impl Memory, t: u32) -> bool {
    m.read_u8(t + L::DIR) & L::DIR_VERTICAL != 0
}

/// Mirroring by direction: the diagonal is flipped vertically and, otherwise,
/// it is flipped horizontally when the player faces the other way. Returns the
/// flipped axis (`Some(true)` = vertical).
fn mirror(m: &mut impl Memory, t: u32) -> Option<bool> {
    let dir = m.read_u8(t + L::DIR);
    m.spend(20);
    if !branch(m, dir != L::DIR_DIAGONAL) {
        set_bit(m, t + L::FACING, L::FLIP_Y);
        return Some(true);
    }
    let side = m.read_u8(t + L::SIDE);
    m.spend(24);
    if branch(m, (dir ^ side) & L::SIDE_MASK == 0) {
        return None;
    }
    set_bit(m, t + L::FACING, L::FLIP_X);
    Some(false)
}

// --- Machine gun bullet -----------------------------------------------------

/// Bullet setup: attributes, script by whether it goes vertical or horizontal,
/// direction on each axis, mirroring and start from the player. Original:
/// `Flag_Init_09c4d4`.
pub fn hmg_start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    m.write_u8(L::HMG_FIRED, 1);
    set_shot_attr(m, t, L::HMG_ATTR);
    anim::alloc_entry(m, t, L::HMG_GFX);
    let up = vertical(m, t);
    let (ax, ay) = if !branch(m, !up) {
        m.spend(70);
        anim::start(m, t, L::HMG_SCRIPT_V);
        (0xFFFF, 0)
    } else {
        m.spend(60);
        anim::start(m, t, L::HMG_SCRIPT_H);
        (0, 0xFFFF)
    };
    m.write_u16(t + L::HMG_AIM_X, ax);
    m.write_u16(t + L::HMG_AIM_Y, ay);
    // The flipped axis goes from "still" to +1 (and leaves -1 as it is).
    if let Some(v) = mirror(m, t) {
        let f = if v { L::HMG_AIM_Y } else { L::HMG_AIM_X };
        let aim = m.read_u16(t + f);
        m.spend(if v { 32 + 10 } else { 32 });
        if !branch(m, aim != 0) {
            m.spend(12);
            m.write_u16(t + f, 1);
        }
    }
    let dir = m.read_u8(t + L::DIR);
    m.spend(20 + 28);
    if branch(m, dir != L::DIR_UP) {
        m.spend(8);
        let side = branch(m, dir != L::DIR_DIAGONAL);
        m.spend(if side { 20 + 40 } else { 10 });
    }
    match dir {
        L::DIR_UP => {
            m.spend(38);
            add16(m, t + L::X, L::HMG_UP_DX);
            add16(m, t + L::Y, L::HMG_UP_DY);
        }
        L::DIR_DIAGONAL => {}
        _ => {
            let left = m.read_u8(t + L::FACING) & L::FLIP_X != 0;
            if !branch(m, !left) {
                m.spend(4);
            }
            let d = if left { L::HMG_SPEED.wrapping_neg() } else { L::HMG_SPEED };
            add16(m, t + L::X, d);
            m.write_u16(t + L::VEL_X, d);
            add16(m, t + L::Y, L::HMG_DY);
        }
    }
    set_handler(m, t, L::HMG_FLY);
    hmg_fly(m)
}

/// Flight: moves with the scene until its script ends, damages and sounds on a
/// hit; counts as a live shot of its player. Original: `Flag_Init_09c4d4+$FC`
/// (with `JsrAbsThunk_09c600`).
pub fn hmg_fly(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(32 + 32);
    hits::run_attack_list(m, t);
    let hit = m.read_u8(t + T::FLAGS3) & crate::layout::hits::SPENT != 0;
    if !branch(m, !hit) {
        m.spend(20);
        sound::play(m, L::HMG_SND_HIT);
    }
    controls::count_live_shot(m, Entity::from_raw(t));
    Flow::Return
}

// --- Rocket ------------------------------------------------------------------

/// Common end of the rocket: counts as a live shot of its player and is lost
/// off screen. Original: `Crate_Init_09bea6`.
pub fn rocket_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    controls::count_live_shot(m, Entity::from_raw(t));
    let gone = items::out_of_view_seen(m, t, Some(L::ROCKET_MARGINS));
    if !branch(m, !gone) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Rocket setup: attributes, script, acceleration and attacks by whether it
/// goes up or sideways, its seeker, mirroring and trail. Original:
/// `Crate_Init_09bea6+$1C`.
pub fn rocket_start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92 + 40);
    set_shot_attr(m, t, L::ROCKET_ATTR);
    anim::alloc_entry(m, t, L::ROCKET_GFX);
    let up = vertical(m, t);
    let seeker = if !branch(m, !up) {
        m.spend(154);
        anim::start(m, t, L::ROCKET_SCRIPT_UP);
        m.write_u16(t + L::ACC_Y, L::ROCKET_ACCEL);
        m.write_u16(t + L::ACC_X, 0);
        m.write_u32(t + L::ATTACKS, L::ROCKET_ATTACKS_UP);
        L::SEEKER_UP
    } else {
        let v = m.read_u8(t + L::ROCKET_VARIANT) != 0;
        m.spend(12 + 108);
        let variant = usize::from(branch(m, v));
        m.spend(if v { 36 } else { 46 });
        anim::start(m, t, L::ROCKET_SCRIPT_SIDE[variant]);
        m.write_u16(t + L::ACC_X, L::ROCKET_ACCEL);
        m.write_u16(t + L::ACC_Y, 0);
        m.write_u32(t + L::ATTACKS, L::ROCKET_ATTACKS_SIDE);
        L::SEEKER_SIDE
    };
    slug::clear_flags13(m, t);
    tasks::spawn(m, seeker, t);
    match mirror(m, t) {
        Some(true) => {
            m.spend(38);
            neg16(m, t + L::ACC_Y);
        }
        Some(false) => {
            m.spend(28);
            neg16(m, t + L::ACC_X);
        }
        None => {}
    }
    m.write_u16(t + L::TRAIL_TIMER, 0);
    set_handler(m, t, L::ROCKET_FLY);
    rocket_fly(m)
}

/// "E" collision movement in two passes (the second with the cell left by the
/// first). Returns whether it hit something.
fn move_twice(m: &mut impl Machine, t: u32) -> bool {
    let r = m.regs();
    let mut at = (r.d[3] as u16, r.d[4] as u16);
    for pass in 0..2 {
        m.spend(16);
        let mut next = at;
        let hit = motion::on_entity_pos(m, t, |m| {
            let (hit, left) = motion::move_e_at(m, t, at);
            next = left;
            hit
        });
        if pass == 0 {
            branch(m, hit);
        }
        if hit {
            return true;
        }
        at = next;
    }
    false
}

/// Flight every frame: moves (explodes on a collision), leaves the trail,
/// advances its script and damages (bursts on a hit). Original:
/// `Crate_Init_09bea6+$100`.
pub fn rocket_fly(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let hit = move_twice(m, t);
    if !branch(m, !hit) {
        m.spend(28);
        set_handler(m, t, L::ROCKET_DESTROYED);
    }
    let n = m.read_u16(t + L::TRAIL_TIMER);
    m.spend(12);
    if !branch(m, n != 0) {
        m.spend(60);
        m.write_u16(t + L::TRAIL_TIMER, L::TRAIL_EVERY);
        let c = tasks::spawn(m, L::TRAIL, t);
        anim::copy_sprite_pos(m, t, c);
    } else {
        m.write_u16(t + L::TRAIL_TIMER, n - 1);
    }
    m.spend(48 + 10);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let spent = m.read_u8(t + T::FLAGS2) & crate::layout::hits::SPENT != 0;
    if !branch(m, !spent) {
        m.spend(28);
        set_handler(m, t, L::ROCKET_BURST);
    }
    rocket_tail(m)
}

/// Hits the ground: releases its sprites and becomes a normal explosion.
/// Original: `Crate_Destroyed_09bffe`.
pub fn rocket_destroyed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    video::release_task_entries(m, t);
    // `Explosion_Std_077efe` (variant 2 of `layout::explosion::KINDS`).
    explosion::start(m, 2)
}

/// Hit: sounds and goes on to the burst script. Original:
/// `Crate_Opened_09c00a`.
pub fn rocket_burst(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76 + 28);
    sound::play(m, L::BURST_SND);
    video::release_task_entries(m, t);
    anim::alloc_entry(m, t, L::BURST_GFX);
    let up = vertical(m, t);
    branch(m, !up);
    m.spend(if up { 46 } else { 36 });
    let s = if up { L::BURST_SCRIPT_V } else { L::BURST_SCRIPT_H };
    anim::start(m, t, s);
    set_handler(m, t, L::ROCKET_BURST_LOOP);
    rocket_burst_loop(m)
}

/// Moves with the scene until the burst ends. Original:
/// `Crate_Opened_09c00a+$48`.
pub fn rocket_burst_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    slug::clear_flags13(m, t);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(10);
    rocket_tail(m)
}

/// Fine step: adds the 8.8 speed to the position with subpixel carry. Original:
/// `Entity_IntegrateVelFrac_09c072`.
pub fn integrate_frac(m: &mut impl Memory, t: u32) {
    m.spend(152);
    for (pos, vel, sub) in [(L::X, L::VEL_X, L::SUB_X), (L::Y, L::VEL_Y, L::SUB_Y)] {
        let whole = m.read_u8(t + vel) as i8 as i16 as u16;
        let frac = m.read_u8(t + vel + 1);
        let (s, carry) = m.read_u8(t + sub).overflowing_add(frac);
        m.write_u8(t + sub, s);
        let p = m.read_u16(t + pos).wrapping_add(whole).wrapping_add(u16::from(carry));
        m.write_u16(t + pos, p);
    }
}

/// Setup of a puff of trail: leaves behind the rocket (by its angle) at twice
/// its speed. Original: `Crate_Debris_09c0a4`.
pub fn trail_start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(172 + 92);
    anim::alloc_entry(m, t, L::TRAIL_GFX);
    set_shot_attr(m, t, L::TRAIL_ATTR);
    anim::start(m, t, L::TRAIL_SCRIPT);
    let o = m.read_u32(t + L::OWNER);
    let angle = m.read_u16(o + L::ANGLE);
    let (x, y) = trig::polar(m, angle, L::TRAIL_PUSH);
    let mut vx = x as u16;
    let left = m.read_u8(o + L::FACING) & L::FLIP_X != 0;
    if !branch(m, !left) {
        m.spend(4);
        vx = vx.wrapping_neg();
    }
    // The original adds the rocket's X speed, but the Y of the puff itself
    // (just created).
    let vx = vx.wrapping_add(m.read_u16(o + L::VEL_X).wrapping_mul(2));
    let vy = (y as u16).wrapping_add(m.read_u16(t + L::VEL_Y).wrapping_mul(2));
    m.write_u16(t + L::VEL_X, vx);
    m.write_u16(t + L::VEL_Y, vy);
    set_handler(m, t, L::TRAIL_LOOP);
    trail_loop(m)
}

/// Slows by 1/16 per frame until its script ends. Original:
/// `Crate_Debris_09c0a4+$68`.
pub fn trail_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(124);
    platforms::move_with_scene(m, t);
    integrate_frac(m, t);
    for f in [L::VEL_X, L::VEL_Y] {
        let v = m.read_u16(t + f);
        m.write_u16(t + f, v.wrapping_sub(((v as i16) >> 4) as u16));
    }
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Setup of the seeker (`up` = that of the upward rocket). Original:
/// `Crate_ChuteFollow_09c13c` / `Crate_ChuteFollowX_09c1ac`.
pub fn seeker_start(m: &mut impl Machine, up: bool) -> Flow {
    let t = m.task_register();
    m.spend(80);
    let list = if up { L::SEEKER_ATTACKS_UP } else { L::SEEKER_ATTACKS_SIDE };
    m.write_u32(t + L::ATTACKS, list);
    slug::clear_flags13(m, t);
    set_handler(m, t, if up { L::SEEKER_UP_LOOP } else { L::SEEKER_SIDE_LOOP });
    seeker_loop(m, up)
}

/// Follows the rocket and, if its box touches an enemy, corrects the rocket's
/// acceleration towards it (1/8 of the distance minus the speed). Removed with
/// the rocket. Original: `Crate_ChuteFollow_09c13c+$16` /
/// `Crate_ChuteFollowX_09c1ac+$16` (with `$0007B2`).
pub fn seeker_loop(m: &mut impl Machine, up: bool) -> Flow {
    let t = m.task_register();
    let o = m.read_u32(t + L::OWNER);
    m.spend(16);
    let gone = boss_part::parent_finishing(m, t);
    if !branch(m, !gone) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(124 + 16);
    for f in [L::X, L::Y] {
        let v = m.read_u16(o + f);
        m.write_u16(t + f, v);
    }
    let facing = m.read_u8(o + L::FACING);
    m.write_u8(t + L::FACING, facing);
    slug::clear_flags13(m, t);
    let a1 = m.regs().a[1];
    let (_, _, _, target) = hits::run_attack_list_a1(m, t, 0xFF, a1);
    let spent = m.read_u8(t + T::FLAGS2) & crate::layout::hits::SPENT != 0;
    if !branch(m, !spent) {
        m.spend(if up { 88 } else { 96 });
        let (pos, vel, acc) = if up { (L::X, L::VEL_X, L::ACC_X) } else { (L::Y, L::VEL_Y, L::ACC_Y) };
        let mut d = m.read_u16(target + pos);
        if !up {
            d = d.wrapping_add(L::SEEK_DY);
        }
        let d = d.wrapping_sub(m.read_u16(o + pos)).wrapping_shl(3).wrapping_sub(m.read_u16(o + vel));
        m.write_u16(o + acc, ((d as i16) >> 3) as u16);
    }
    Flow::Return
}

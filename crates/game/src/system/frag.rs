//! Explosion fragments: each one launches an animated child that stays attached
//! to it with the next sprite in the cycle.
//!
//! Also the grenade thrown by scripted scenery: aims at the player in a box and
//! flies in a parabola until out of view.
//!
//! Original: `Frag_SpawnChildAnim_076dd4`, `Frag_Child_Run_076f42`,
//! `Frag_Launch_076e10`, `Frag_Fly_076f00` and `Frag_VelFromScale_076f9e`
//! (`asm/props/fx_explosions_platforms_crew_076000.s`).

use super::{anim, heavy_shot, hits, pickup, platforms, rng, soldier, sound, tasks};
use crate::cycles::branch;
use crate::layout::{frag as L, task as T};
use crate::mem::{Flow, Machine, Memory};

/// Launches the animated child of fragment `t` (right behind it) and advances
/// the sprite cycle. Original: `Frag_SpawnChildAnim_076dd4`.
pub fn spawn_child(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(92 + 66);
    let (c, _) = tasks::spawn_last(m, L::CHILD_RUN, t);
    anim::copy_sprite_pos(m, t, c);
    let a = m.read_u16(c + L::ATTR).wrapping_sub(1);
    m.write_u16(c + L::ATTR, a);
    let mut k = m.read_u8(t + L::CYCLE).wrapping_add(1) & 3;
    if !branch(m, k < L::CYCLE_LEN) {
        m.spend(4);
        k = 0;
    }
    m.write_u8(t + L::CYCLE, k);
    let s = m.read_u16(t + L::SPRITES + u32::from(k) * 2);
    m.write_u16(t + L::SPRITE, s);
    c
}

/// Original: `Frag_Child_Run_076f42+$36`.
pub fn child_gfx(m: &mut impl Memory, t: u32) {
    m.spend(96);
    for g in L::CHILD_GFX {
        anim::alloc_entry(m, t, g);
    }
    let s = m.read_u16(t + L::SPRITES);
    m.write_u16(t + L::SPRITE, s);
}

/// Original: `Frag_Child_Run_076f42`.
pub fn child(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    child_gfx(m, t);
    anim::start(m, t, L::CHILD_SCRIPT);
    m.write_u32(t + T::HANDLER, L::CHILD_LOOP);
    child_loop(m)
}

/// Follows its fragment's sprite until the animation ends. Original:
/// `Frag_Child_Run_076f42+$14`.
pub fn child_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    platforms::move_with_scene(m, t);
    let o = m.read_u32(t + T::OWNER);
    let s = m.read_u16(o + L::SPRITE);
    m.write_u16(t + L::SPRITE, s);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Speed to reach `(dx, dy)` in `time` frames with the gravity it returns.
/// Reproduces the original's arithmetic: the quotient `$10000 / time` is used
/// signed for X (with `time = 2` it is `$8000`, negative). Original:
/// `Frag_VelFromScale_076f9e`.
pub fn vel_from_scale(dx: u16, dy: u16, time: u16) -> (u16, u16, u16) {
    let time = time.max(L::MIN_FLIGHT_TIME);
    let q = (0x1_0000u32 / u32::from(time)) as u16;
    let vx = ((i32::from(dx as i16) * i32::from(q as i16)) >> 8) as u16;
    let g = ((u32::from(L::GRAVITY_BASE) * u32::from(q)) >> 8) as u16;
    let acc = ((u32::from(g) * u32::from(q)) >> 16) as u16;
    let vy = ((u32::from(dy.wrapping_add(L::VEL_Y_BIAS)) * u32::from(q)) >> 8) as u16;
    (vx, vy, acc.wrapping_neg())
}

/// Launch: sounds, aims at the player in its box (or a random point if none)
/// and flies off. Original: `Frag_Launch_076e10`.
pub fn launch(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    sound::play(m, L::LAUNCH_SOUND);
    let f = m.read_u8(t + L::FLAGS_6B) | L::FLAGS_6B_LAUNCHED;
    m.write_u8(t + L::FLAGS_6B, f);
    child_gfx(m, t);
    let bbox = m.read_u32(t + L::TARGET_BOX);
    let (dx, dy) = {
        let p = pickup::player_in_box(m, t, bbox);
        branch(m, p.is_some());
        match p {
        None => {
            m.spend(80);
            let dx = rng::below(m, L::RANDOM_DX).0;
            let dy = rng::below(m, L::RANDOM_DY).0.wrapping_add(L::RANDOM_DY);
            (dx, dy)
        }
        Some(p) => {
            m.spend(100 + 28);
            let dx = m.read_u16(p + L::X).wrapping_sub(m.read_u16(t + L::X));
            let dy = m.read_u16(p + L::Y).wrapping_add(L::AIM_DY).wrapping_sub(m.read_u16(t + L::Y));
            let (sx, sy) = {
                let r = rng::next(m).0 & 3;
                if !branch(m, r != 0) {
                    m.spend(18);
                (0, 0)
                } else {
                    m.spend(78);
                let sx = (rng::next(m).0 & L::SPREAD_X_MASK).wrapping_sub(L::SPREAD_X_BIAS);
                (sx, rng::next(m).0 & L::SPREAD_Y_MASK)
                }
            };
            let dy = dy.wrapping_add(sy);
            // `bpl`: a negative height becomes 0.
            let up = branch(m, dy as i16 >= 0);
            m.spend(if up { 0 } else { 4 });
            (dx.wrapping_add(sx), if up { dy } else { 0 })
        }
        }
    };
    m.spend(246);
    let time = soldier::by_difficulty(m, t, L::FLIGHT_TIME);
    m.spend(8 + 386 + 140);
    if !branch(m, time >= L::MIN_FLIGHT_TIME) {
        m.spend(4);
    }
    let (vx, vy, acc) = vel_from_scale(dx, dy, time);
    m.write_u16(t + L::VEL_X, vx);
    m.write_u16(t + L::VEL_Y, vy);
    m.write_u16(t + L::ACC_Y, acc);
    anim::set_attr(m, t, L::LAUNCH_ATTR);
    let a = (m.read_u16(t + L::ATTR) & L::LAUNCH_ATTR_KEEP) | L::LAUNCH_ATTR_SET;
    m.write_u16(t + L::ATTR, a);
    anim::start(m, t, L::LAUNCH_SCRIPT);
    m.write_u32(t + T::HANDLER, L::LAUNCH_LOOP);
    launch_loop(m)
}

/// Flight with gravity; removed out of view. Original: `Frag_Launch_076e10+$EA`
/// y `Frag_Fly_076f00`.
pub fn launch_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    platforms::move_with_scene(m, t);
    fly(m)
}

/// Original: `Frag_Fly_076f00`.
pub fn fly(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    let vy = m.read_u16(t + L::VEL_Y).wrapping_add(m.read_u16(t + L::ACC_Y));
    m.write_u16(t + L::VEL_Y, vy);
    heavy_shot::integrate_frac(m, t);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let x = m.read_u16(t + L::X);
    if !branch(m, x < L::VIEW) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(28);
    let y = m.read_u16(t + L::Y).wrapping_sub(L::VIEW_Y0);
    if !branch(m, y < L::VIEW) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

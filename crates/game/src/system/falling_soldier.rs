//! Soldier who falls from above (from a rope or a ledge): leaves in the
//! direction set by his spawn at a speed by difficulty (sometimes faster if the
//! camera is low), falls, dies on the first hit and has a hit box beside him
//! that follows him as he falls.
//!
//! Original: `PowFall_Spawn_049baa`, `PowFall_Shadow_049ca4`
//! (`asm/pow/hang_049430.s`; despite the name, he is not a prisoner).

use super::{anim, collision, fort, hits, items, manual_icons, player_ground, rng, slug, soldier, tasks};
use crate::cycles::{branch, taken};
use crate::layout::{falling_soldier as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Setup: graphics, speed and the hit box. Original: `PowFall_Spawn_049baa`.
pub fn spawn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(184);
    collision::snap_to_ground(m, t);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::HP, 1);
    anim::start(m, t, L::SCRIPT);
    let mut v = soldier::by_difficulty(m, t, L::SPEED);
    let f = m.read_u8(t + L::SPAWN_FACING);
    m.write_u8(t + L::FACING, f);
    if taken(m, f & 1 == 0, 4) {
        v = v.wrapping_neg();
    }
    m.spend(56);
    m.write_u16(t + L::VEL_X, v);
    m.write_u16(t + L::ACC_Y, L::GRAVITY);
    let high = m.read_u16(L::CAMERA_Y) as i16 >= L::FAST_FROM_Y;
    if !branch(m, !high) && {
        m.spend(24);
        let other = rng::next(m).0 & 7 != 0;
        !branch(m, other)
    } {
        m.spend(52);
        // +50 % and then +25 % of the original speed.
        let half = (v as i16) >> 1;
        let quarter = half >> 1;
        let v = v.wrapping_add(half as u16).wrapping_add(quarter as u16);
        m.write_u16(t + L::VEL_X, v);
    }
    m.spend(148);
    m.write_u8(t + L::STATE, 0);
    let c = tasks::spawn(m, L::BOX, t);
    anim::copy_sprite_pos(m, t, c);
    for f in [L::VEL_X, L::VEL_Y] {
        let v = m.read_u16(t + f);
        m.write_u16(c + f, v);
    }
    let f = m.read_u8(t + L::FACING);
    m.write_u8(c + L::FACING, f);
    set_handler(m, t, L::LOOP);
    fall(m)
}

/// Falls; dies when hit (`+$20` = `$FF` tells the box). Original:
/// `PowFall_Spawn_049baa+$B4`.
pub fn fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    player_ground::move_ground(m, t);
    anim::step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 28) {
        m.write_u8(t + L::STATE, 0xFF);
        soldier::check_death(m, t);
    }
    m.spend(40);
    let out = items::out_of_view(m, t, Some(L::MARGINS));
    if taken(m, out, 20) {
        m.write_u8(t + L::STATE, 0xFF);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Hit box. Original: `PowFall_Shadow_049ca4`.
pub fn hurt_box(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(200);
    collision::snap_to_ground(m, t);
    anim::alloc_entry(m, t, L::BOX_GFX);
    let a = m.read_u16(t + L::ATTR).wrapping_sub(1);
    m.write_u16(t + L::ATTR, a);
    anim::start(m, t, L::BOX_SCRIPT);
    m.write_u32(t + L::ATTACKS, L::BOX_ATTACKS);
    slug::clear_flags13(m, t);
    m.write_u32(t + L::HITBOX, L::BOX_HITBOX);
    set_handler(m, t, L::BOX_LOOP);
    hurt_box_loop(m)
}

/// Follows the soldier 32 pixels ahead (on the ground, without moving by
/// itself) or, if he is dead, moves by itself. Original:
/// `PowFall_Shadow_049ca4+$40`.
pub fn hurt_box_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let o = m.read_u32(t + T::OWNER);
    let dead = m.read_u8(o + L::STATE) == 0xFF;
    if taken(m, dead, 26) {
        player_ground::move_ground(m, t);
    } else {
        let mut dx = L::BOX_DX;
        m.spend(40);
        let left = m.read_u8(t + L::FACING) & 1 == 0;
        if taken(m, left, 4) {
            dx = dx.wrapping_neg();
        }
        m.spend(104);
        let x = m.read_u16(o + L::X).wrapping_add(dx);
        m.write_u16(t + L::X, x);
        let vx = m.read_u16(t + L::VEL_X);
        m.write_u16(t + L::VEL_X, 0);
        collision::snap_to_ground(m, t);
        m.write_u16(t + L::VEL_X, vx);
    }
    m.spend(116);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    // The side of the hit is computed and not used.
    fort::hit_side(m, t);
    m.write_u16(t + L::HP, L::BOX_HP);
    let f = m.read_u8(t + L::FLAGS_13) & !(1 << 3);
    m.write_u8(t + L::FLAGS_13, f);
    let out = items::out_of_view(m, t, Some(L::BOX_MARGINS));
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

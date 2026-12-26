//! Tank sniper: comes out of the hatch following his parent, aims, fires
//! (casing) and jumps out as a foot soldier; if hit, dies right there (points,
//! and a casing if he was about to fire). Includes his grenade, the casings and
//! the cannon's flash.
//!
//! Original: `Sniper_Init_06212a`, `Sniper_Aim_0621a8`, `Sniper_Fire_0621d8`,
//! `Sniper_Flee_062234`, `Sniper_Die_06228e`, `Sniper_HitCheck_062326`,
//! `Sniper_Grenade_06235a`, `Sniper_GrenadeBurst_06241c`,
//! `Sniper_Shell_062446`, `Sniper_Muzzle_0624d6`, `Sniper_ChildPos_062684` and
//! `Facing_SignDelta_0626b8`
//! (`asm/enemies/soldiers/sniper_camper_mortar_062008.s`).

use super::{anim, boss_part, collision, explosion, fort, hits, items, motion, pickup, platforms, player_death, rng, soldier, tasks, video};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{sniper as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn facing_bit(m: &mut impl Memory, t: u32) -> bool {
    m.read_u8(t + L::FACING) & 1 != 0
}

/// Layer: `+$38` with bits 2–4 set to `bits`.
fn layer(m: &mut impl Memory, t: u32, attr: u16, bits: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | bits);
}

/// Child task `handler` at `t`'s sprite position.
fn spawn_here(m: &mut impl Memory, t: u32, handler: u32) -> u32 {
    let c = tasks::spawn(m, handler, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

/// Stuck to his parent (4 px in his facing, `$28` lower) and one layer above.
/// Original: `Sniper_ChildPos_062684`.
pub fn child_pos(m: &mut impl Memory, t: u32) {
    m.spend(136);
    let p = m.read_u32(t + T::OWNER);
    let right = facing_bit(m, p);
    taken(m, right, 4);
    let dx = if right { L::CHILD_DX.wrapping_neg() } else { L::CHILD_DX };
    let x = m.read_u16(p + L::X).wrapping_add(dx);
    m.write_u16(t + L::X, x);
    let y = m.read_u16(p + L::Y).wrapping_add(L::CHILD_DY);
    m.write_u16(t + L::Y, y);
    let a = m.read_u16(p + L::ATTR).wrapping_sub(1);
    m.write_u16(t + L::ATTR, a);
}

/// If hit: hit sound, death and points. If his parent is gone, goes. Original:
/// `Sniper_HitCheck_062326`.
fn hit_check(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(26);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 80) {
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        set_handler(m, t, L::DIE);
        hits::award_own_points(m, t);
    }
    m.spend(16);
    let go = boss_part::parent_gone(m, t);
    when(m, t, go, L::GONE);
    m.spend(16);
    Flow::Return
}

/// Faces the nearest player and leans out; with `+$9A` = 2 decides at random.
/// If he does not lean out, stays (`+$9A` = 1) without firing. Original:
/// `Sniper_Init_06212a`.
pub fn init(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36);
    anim::alloc_entry(m, t, L::GFX);
    let near = pickup::nearest_player_x(m, t);
    if !branch(m, near.is_none()) {
        let p = near.unwrap_or_default();
        m.spend(40);
        let f = m.read_u8(t + L::FACING) & !1;
        m.write_u8(t + L::FACING, f);
        let right = m.read_u16(p + L::X) >= m.read_u16(t + L::X);
        if taken(m, right, 16) {
            m.write_u8(t + L::FACING, f | 1);
        }
    }
    let mut k = m.read_u8(t + L::KIND);
    m.spend(20);
    if taken(m, k == 2, 24) {
        k = (rng::next_regs(m) as u8) & 1;
    }
    m.spend(4);
    if branch(m, k == 0) {
        return stay(m, t);
    }
    m.spend(88);
    m.write_u8(t + L::KIND, 0);
    m.write_u8(t + L::STAGE, 1);
    anim::start(m, t, L::S_RISE);
    set_handler(m, t, L::RISE_LOOP);
    rise_loop(m)
}

/// Original: `Sniper_Init_06212a+$66`.
pub fn rise_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    child_pos(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::AIM);
    hit_check(m, t)
}

/// Apunta. Original: `Sniper_Aim_0621a8`.
pub fn aim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u8(t + L::STAGE, 2);
    anim::start(m, t, L::S_AIM);
    set_handler(m, t, L::AIM_LOOP);
    aim_loop(m)
}

/// Original: `Sniper_Aim_0621a8+$18`.
pub fn aim_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    child_pos(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::FIRE);
    hit_check(m, t)
}

/// Fires (dropping a casing). Original: `Sniper_Fire_0621d8`.
pub fn fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(106);
    spawn_here(m, t, L::SHELL_B);
    m.write_u8(t + L::STAGE, 0);
    anim::start(m, t, L::S_FIRE);
    shoot_wait(m, t)
}

/// Does not lean out: waits crouched. Original: `Sniper_Fire_0621d8__L0621fe`.
pub fn stay_task(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    stay(m, t)
}

fn stay(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(60);
    m.write_u8(t + L::KIND, 1);
    m.write_u8(t + L::STAGE, 0);
    anim::start(m, t, L::S_STAY);
    shoot_wait(m, t)
}

fn shoot_wait(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(28);
    set_handler(m, t, L::FIRE_LOOP);
    fire_loop(m)
}

/// When the animation ends, jumps out. Original: `Sniper_Fire_0621d8+$44`.
pub fn fire_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    child_pos(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::FLEE);
    hit_check(m, t)
}

/// Jumps backwards, comes off the parent and goes on as a foot soldier (the
/// running one or, if he did not lean out, the other). Original:
/// `Sniper_Flee_062234`.
pub fn flee(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(180);
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::FACING, f ^ 1);
    let (vx, vy, ay) = L::FLEE_VEL;
    let vx = player_death::set_vx_facing(m, t, vx);
    m.write_u16(t + L::VEL_X, vx);
    m.write_u16(t + L::VEL_Y, vy);
    m.write_u16(t + L::ACC_Y, ay);
    m.write_u16(t + L::ACC_X, 0);
    layer(m, t, L::ATTR_SPRITE, L::FLEE_LAYER);
    let p = m.read_u32(t + T::OWNER);
    m.write_u8(p + L::PARENT_RIDER, 0);
    m.spend(8);
    let stayed = m.read_u8(t + L::KIND) == 1;
    if branch(m, stayed) {
        soldier::spawn_variant(m, 5)
    } else {
        soldier::spawn_variant(m, 2)
    }
}

/// Dies in the hatch: animation by his facing, and a casing if he was aiming or
/// leaning out. Original: `Sniper_Die_06228e`.
pub fn die(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    m.write_u8(t + L::BYTE_44, 0);
    // `Facing_SignDelta_0626b8`: C = 1 if facing left (bit 0 at 0).
    let right = facing_bit(m, t);
    let cost = if branch(m, right) { 36 } else { 40 };
    m.spend(cost);
    let cost = if branch(m, !right) { 36 } else { 46 };
    m.spend(cost);
    let s = if right { L::S_DIE_R } else { L::S_DIE_L };
    anim::start(m, t, s);
    let stage = m.read_u8(t + L::STAGE);
    m.spend(16);
    if !branch(m, stage == 0) {
        m.spend(16);
        let cost = if branch(m, stage == 2) { 48 } else { 58 };
        m.spend(cost);
    }
    match stage {
        0 => {}
        2 => {
            spawn_here(m, t, L::SHELL_B);
        }
        _ => {
            spawn_here(m, t, L::SHELL);
        }
    }
    m.spend(28);
    set_handler(m, t, L::DIE_LOOP);
    die_loop(m)
}

/// Original: `Sniper_Die_06228e+$66`.
pub fn die_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    child_pos(m, t);
    let a = m.read_u16(t + L::ATTR).wrapping_add(1);
    m.write_u16(t + L::ATTR, a);
    let end = anim::step(m, t);
    if taken(m, end, 56) {
        let p = m.read_u32(t + T::OWNER);
        m.write_u8(p + L::PARENT_RIDER, 0);
        set_handler(m, t, L::GONE);
    }
    m.spend(16);
    let gone = boss_part::parent_gone(m, t);
    when(m, t, gone, L::GONE);
    m.spend(16);
    Flow::Return
}

/// Grenade that rolls on the ground and bursts on a collision or on touching
/// something. Original: `Sniper_Grenade_06235a`.
pub fn grenade(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    let f = m.read_u8(t + L::FLAGS_6B);
    m.write_u8(t + L::FLAGS_6B, f | L::FLAGS_6B_GRENADE);
    m.write_u16(t + L::ATTR, L::GRENADE_ATTR);
    // Requests three entries in a row (only the last one counts).
    for g in L::GRENADE_GFX {
        anim::alloc_entry(m, t, g);
    }
    let right = facing_bit(m, t);
    let cost = if branch(m, right) { 0 } else { 4 } + 116;
    m.spend(cost);
    let v = if right { L::GRENADE_VX } else { L::GRENADE_VX.wrapping_neg() };
    m.write_u16(t + L::VEL_X, v);
    m.write_u16(t + L::ACC_X, ((v as i16) >> 5) as u16);
    m.write_u16(t + L::BYTE_66, 1);
    anim::start(m, t, L::S_GRENADE);
    set_handler(m, t, L::GRENADE_LOOP);
    grenade_loop(m)
}

/// Original: `Sniper_Grenade_06235a+$5C`.
pub fn grenade_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(148);
    // `+$14` = one of four words of the task itself by the frame.
    let i = u32::from(m.read_u8(L::FRAME) & 3) * 2;
    let off = m.read_u16(L::GRENADE_SPIN + i);
    let w = m.read_u16(t.wrapping_add(off as i16 as i32 as u32));
    m.write_u16(t + L::SPIN, w);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let go = m.read_u8(t + L::FLAGS_13) & L::FLAGS_13_BURST != 0;
    when(m, t, go, L::GRENADE_BURST);
    m.spend(16 + 20);
    let go = fort::hit_side(m, t).is_some();
    when(m, t, go, L::GRENADE_BURST);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::GONE_KILL);
    m.spend(16);
    Flow::Return
}

/// Estalla. Original: `Sniper_GrenadeBurst_06241c`.
pub fn grenade_burst(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    video::release_task_entries(m, t);
    layer(m, t, L::ATTR_FX, 0);
    m.write_u32(t + L::ANIM_BASE, T::NIL);
    explosion::start(m, 5)
}

/// Casing thrown off (two scripts). Original: `Sniper_Shell_062446`.
pub fn shell(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(46);
    anim::start(m, t, L::S_SHELL);
    shell_fly(m, t)
}

/// Original: `Sniper_Shell_062446__L062456`.
pub fn shell_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36);
    anim::start(m, t, L::S_SHELL_B);
    shell_fly(m, t)
}

fn shell_fly(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(168);
    anim::alloc_entry(m, t, L::GFX);
    let (vx, vy, ay) = L::SHELL_VEL;
    let vx = player_death::set_vx_facing(m, t, vx);
    m.write_u16(t + L::VEL_X, vx);
    m.write_u16(t + L::VEL_Y, vy);
    m.write_u16(t + L::ACC_Y, ay);
    m.write_u16(t + L::ACC_X, 0);
    layer(m, t, L::ATTR_SPRITE, 0);
    set_handler(m, t, L::SHELL_LOOP);
    shell_loop(m)
}

/// Original: `Sniper_Shell_062446+$62`.
pub fn shell_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = collision::fall(m, t);
    when(m, t, go, L::GONE_KILL);
    m.spend(36);
    anim::step(m, t);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::GONE_KILL);
    m.spend(16);
    Flow::Return
}

/// Cannon flash. Original: `Sniper_Muzzle_0624d6`.
pub fn muzzle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    layer(m, t, L::ATTR_FX, L::MUZZLE_LAYER);
    anim::alloc_entry(m, t, L::MUZZLE_GFX);
    anim::start(m, t, L::S_MUZZLE);
    set_handler(m, t, L::MUZZLE_LOOP);
    muzzle_loop(m)
}

/// Original: `Sniper_Muzzle_0624d6+$32`.
pub fn muzzle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::GONE_KILL);
    m.spend(20);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::GONE_KILL);
    m.spend(16);
    Flow::Return
}

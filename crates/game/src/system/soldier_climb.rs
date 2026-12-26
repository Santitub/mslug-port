//! Soldiers who climb up or down the edge of a platform, stuck to it
//! (`Platform_SnapToId`): at the top they pull themselves up and jump in; at
//! the bottom, they stay still. If left without an edge they fall wounded and,
//! if they surrender while hanging, raise their hands.
//!
//! Original: `Soldier_SpawnAtGroundA_0573ae` / `B_0573de`,
//! `Platform_ProbeNearest_077148` and `Soldier_ThrowGrenadeA_058b1e` …
//! `Soldier_ThrowGrenadeAim_058d78`
//! (`asm/enemies/soldiers/soldier_ai_056a08.s`). The decompilation's
//! `ThrowGrenade*` names are wrong: they are the climb up (`A`), the climb down
//! (`B`) and hands up (`Aim`).

use super::{anim, collision, platforms, player_death, soldier, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{soldier_climb as L, task as T};
use crate::mem::{Flow, Machine, Memory};
use soldier::Trait;

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Common end: death and removal off screen (`bsr` with return `ret`).
fn tail(m: &mut impl Machine, t: u32, ret: u32) -> Flow {
    m.spend(16);
    soldier::check_death(m, t);
    m.spend(18);
    let flow = soldier::despawn_from(m, t, Some(ret));
    if matches!(flow, Flow::Return) {
        m.spend(16);
    }
    flow
}

/// Stuck to his edge; leaves `d0`/`d3`/`d4` like the original and returns the Y
/// of the foot of the edge (negative if there is none).
fn snap(m: &mut impl Machine, t: u32) -> u16 {
    let col = m.read_u8(t + L::EDGE);
    let list = L::EDGES[usize::from(m.read_u8(L::FRAME) & 1)];
    let found = soldier::find_edge(m, list, col).is_some();
    let mut r = m.regs();
    let (foot, at) = soldier::snap_to_edge(m, t, col, (r.d[3] as u16, r.d[4] as u16));
    r = m.regs();
    r.d[0] = if found { (r.d[0] & 0xFFFF_0000) | u32::from(foot) } else { 0xFFFF_FFFF };
    r.d[3] = (r.d[3] & 0xFFFF_0000) | u32::from(at.0);
    r.d[4] = (r.d[4] & 0xFFFF_0000) | u32::from(at.1);
    m.set_regs(r);
    if found { foot } else { 0xFFFF }
}

/// The edge nearest to the entity in this frame's list: its column and the X of
/// the edge on screen. Original: `Platform_ProbeNearest_077148` (`d0` = −1 if
/// there is none).
pub fn probe_nearest(m: &mut impl Memory, t: u32) -> Option<(u8, u16)> {
    let list = L::EDGES[usize::from(m.read_u8(L::FRAME) & 1)];
    m.spend(40);
    let odd = m.read_u8(L::FRAME) & 1 != 0;
    taken(m, !odd, 20);
    m.spend(90);
    let cx = m.read_u16(L::CAMERA_X);
    let x = m.read_u16(t + L::X).wrapping_add(cx);
    let y = L::SCREEN_H.wrapping_sub(m.read_u16(t + L::Y)).wrapping_add(m.read_u16(L::CAMERA_Y));
    let edge = soldier::nearest_edge(m, list, x, y);
    let cost = if branch(m, edge.is_none()) { 20 } else { 48 };
    m.spend(cost);
    let (e, ex) = edge?;
    Some((m.read_u8(e + 5), ex.wrapping_sub(cx)))
}

/// Setup next to the nearest edge to climb up (`down` = false) or down it;
/// without an edge, removed. Original: `Soldier_SpawnAtGroundA_0573ae` /
/// `Soldier_SpawnAtGroundB_0573de`.
pub fn spawn(m: &mut impl Machine, down: bool) -> Flow {
    let t = m.task_register();
    m.spend(56);
    soldier::init_common(m, t);
    soldier::publish(m, t, Trait::Random);
    let near = probe_nearest(m, t);
    branch(m, near.is_some());
    let Some((col, x)) = near else {
        m.spend(24);
        tasks::kill_children(m, t);
        return tasks::finish(m);
    };
    m.spend(68);
    m.write_u16(t + L::X, x);
    m.write_u8(t + L::EDGE, col);
    set_handler(m, t, if down { L::DOWN } else { L::UP_GRAB });
    Flow::Return
}

fn stop_y(m: &mut impl Memory, t: u32) {
    m.write_u16(t + L::ACC_Y, 0);
    m.write_u16(t + L::VEL_Y, 0);
}

/// Grabs on to climb up. Original: `Soldier_ThrowGrenadeA_058b1e`.
pub fn up_grab(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_UP_GRAB);
    set_handler(m, t, L::UP_GRAB_LOOP);
    up_grab_loop(m)
}

/// Original: `Soldier_ThrowGrenadeA_058b1e+$12`.
pub fn up_grab_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    stop_y(m, t);
    snap(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::UP);
    tail(m, t, L::RET_UP_GRAB)
}

/// Sube. Original: `Soldier_ThrowGrenadeA_Loop_058b5e`.
pub fn up(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    anim::start(m, t, L::S_UP);
    m.write_u16(t + L::ACC_Y, 0);
    m.write_u16(t + L::VEL_Y, L::CLIMB_UP);
    set_handler(m, t, L::UP_LOOP);
    up_loop(m)
}

/// Original: `Soldier_ThrowGrenadeA_Loop_058b5e+$1C`.
pub fn up_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(70);
    soldier::think(m, t);
    let foot = snap(m, t);
    let go = anim::step(m, t);
    if taken(m, go, 44) {
        set_handler(m, t, L::UP);
        let go = soldier::surrenders(m, t);
        when(m, t, go, L::HANDS_UP);
    }
    m.spend(8);
    if !branch(m, (foot as i16) >= 0) {
        m.spend(38);
        set_handler(m, t, L::HURT);
    } else {
        m.spend(20);
        let go = foot.wrapping_sub(L::TOP_DY) < m.read_u16(t + L::Y);
        when(m, t, go, L::TOP);
    }
    tail(m, t, L::RET_UP)
}

/// Pulls himself up at the top. Original: `Soldier_ThrowGrenadeRecover_058bd6`.
pub fn top(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_TOP);
    set_handler(m, t, L::TOP_LOOP);
    top_loop(m)
}

/// Original: `Soldier_ThrowGrenadeRecover_058bd6+$12`.
pub fn top_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(50);
    platforms::move_with_scene(m, t);
    soldier::think(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::HOP);
    tail(m, t, L::RET_TOP)
}

/// Jumps onto the platform, braking in X. Original: `Soldier_HopBack_058c0e`.
pub fn hop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(144);
    m.write_u8(t + L::LANDED, 0);
    anim::start(m, t, L::S_HOP);
    let (vx, vy, ay) = L::HOP_VEL;
    let vx = player_death::set_vx_facing(m, t, vx);
    m.write_u16(t + L::VEL_X, vx);
    m.write_u16(t + L::VEL_Y, vy);
    m.write_u16(t + L::ACC_Y, ay);
    m.write_u16(t + L::ACC_X, 0);
    set_handler(m, t, L::HOP_LOOP);
    hop_loop(m)
}

/// Original: `Soldier_HopBack_058c0e+$36`.
pub fn hop_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    // Brakes by `v >> 4` (signed) per frame; if that gives 0, subtracts 1.
    let v = m.read_u16(t + L::VEL_X);
    if taken(m, v != 0, 38) {
        let d = ((v as i16) >> 4) as u16;
        let d = if d == 0 { 1 } else { d };
        m.write_u16(t + L::VEL_X, v.wrapping_sub(d));
    }
    m.spend(50);
    soldier::physics(m, t);
    soldier::think(m, t);
    let go = anim::step(m, t);
    if taken(m, go, 12) {
        let landed = m.read_u8(t + L::LANDED) != 0;
        let (next, cost) = if branch(m, landed) { (L::IDLE, 28) } else { (L::HURT, 38) };
        m.spend(cost);
        set_handler(m, t, next);
    }
    tail(m, t, L::RET_HOP)
}

/// Grabs on to climb down. Original: `Soldier_ThrowGrenadeB_058c8e`.
pub fn down_grab(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    anim::start(m, t, L::S_DOWN_GRAB);
    m.write_u16(t + L::VEL_Y, 0);
    m.write_u16(t + L::ACC_Y, 0);
    set_handler(m, t, L::DOWN_GRAB_LOOP);
    down_grab_loop(m)
}

/// Original: `Soldier_ThrowGrenadeB_058c8e+$1A`.
pub fn down_grab_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    snap(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::DOWN);
    tail(m, t, L::RET_DOWN_GRAB)
}

/// Climbs down; on touching the ground, lets go. Original:
/// `Soldier_ThrowGrenadeB_Loop_058cce`.
pub fn down(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    anim::start(m, t, L::S_DOWN);
    m.write_u16(t + L::ACC_Y, 0);
    m.write_u16(t + L::VEL_Y, L::CLIMB_DOWN);
    set_handler(m, t, L::DOWN_LOOP);
    down_loop(m)
}

/// Original: `Soldier_ThrowGrenadeB_Loop_058cce+$1C`.
pub fn down_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(70);
    soldier::think(m, t);
    let foot = snap(m, t);
    let go = anim::step(m, t);
    if taken(m, go, 44) {
        set_handler(m, t, L::DOWN);
        let go = soldier::surrenders(m, t);
        when(m, t, go, L::HANDS_UP);
    }
    m.spend(8);
    when(m, t, (foot as i16) < 0, L::HURT);
    m.spend(28);
    let r = m.regs();
    let f = collision::probe_floor(m, t, (r.d[3] as u16, r.d[4] as u16));
    let mut r = m.regs();
    r.a[1] = f.hit.unwrap_or(f.record);
    r.d[3] = (r.d[3] & 0xFFFF_0000) | u32::from(f.at.0);
    r.d[4] = (r.d[4] & 0xFFFF_0000) | u32::from(f.at.1);
    m.set_regs(r);
    m.write_u8(t + L::LANDED, if f.in_air { 0 } else { 0xFF });
    when(m, t, !f.in_air, L::BOTTOM);
    tail(m, t, L::RET_DOWN)
}

/// At the bottom: lets go and stays still. Original:
/// `Soldier_ThrowGrenadeBRecover_058d44`.
pub fn bottom(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_BOTTOM);
    set_handler(m, t, L::BOTTOM_LOOP);
    bottom_loop(m)
}

/// Original: `Soldier_ThrowGrenadeBRecover_058d44+$12`.
pub fn bottom_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::IDLE);
    tail(m, t, L::RET_BOTTOM)
}

/// Hanging with his hands up; then goes on climbing up or down by his speed.
/// Original: `Soldier_ThrowGrenadeAim_058d78`.
pub fn hands_up(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let k = usize::from(m.read_u8(t + L::FLAGS_72) & 1);
    let cost = if branch(m, k == 0) { 48 } else { 58 };
    m.spend(cost + 28);
    anim::start(m, t, L::S_HANDS_UP[k]);
    m.write_u8(t + L::SHOT_KIND, L::SHOT_KINDS[k]);
    set_handler(m, t, L::HANDS_UP_LOOP);
    hands_up_loop(m)
}

/// Original: `Soldier_ThrowGrenadeAim_058d78+$38`.
pub fn hands_up_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(102);
    let vy = m.read_u16(t + L::VEL_Y);
    stop_y(m, t);
    snap(m, t);
    m.write_u16(t + L::VEL_Y, vy);
    let go = anim::step(m, t);
    if taken(m, go, 12) {
        let (next, cost) = if branch(m, (vy as i16) < 0) { (L::DOWN, 28) } else { (L::UP, 38) };
        m.spend(cost);
        set_handler(m, t, next);
    }
    tail(m, t, L::RET_HANDS_UP)
}

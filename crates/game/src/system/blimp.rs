//! Airship that comes down when the camera reaches the bottom, lands (pushing
//! the camera), sways with its deck as a platform while the players climb to
//! the mountable cannon, hovers and, on touching the take-off ground, leaves in
//! a spiral. It carries a mooring, its shadow on the ground and two lookouts
//! that raise smoke next to each player on landing.
//!
//! Original: `Airship_Wait_0893ac` … `Airship_GroundB_08983a` and
//! `Airship_Steer_08b6a8` … `Camera_PublishLockX_08b8e4`.

use super::{anim, fort, hits, manual_icons, motion, platforms, slug, sound, tasks, trig};
use super::tasks::when;
use crate::cycles::{branch, taken, RTS};
use crate::layout::{blimp as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a);
    m.write_u16(a, v.wrapping_add(d));
}

fn landed_scene(m: &mut impl Memory) -> bool {
    m.read_u8(L::SCENE) == L::SCENE_LANDED
}

fn camera_x(m: &mut impl Memory) -> i16 {
    m.read_u16(L::CAMERA_X) as i16
}

fn frame_odd(m: &mut impl Memory) -> bool {
    m.read_u8(crate::layout::system::FRAME_COUNTER) & 1 != 0
}

fn move_probe(m: &mut impl Machine, t: u32) {
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
}

fn hide(m: &mut impl Memory, t: u32) {
    m.write_u8(t + L::SHRINK[0], 0xFF);
    m.write_u8(t + L::SHRINK[1], 0xFF);
    m.write_u8(t + L::FACING, 0);
}

fn set_bit(m: &mut impl Memory, a: u32, bit: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v | 1 << bit);
}

/// Placed; waits for the camera to come down. Original: `Airship_Wait_0893ac`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    let rec = m.read_u32(t + L::RECORD);
    fort::place_from_record(m, t, rec);
    let landed = landed_scene(m);
    taken(m, landed, 24);
    m.spend(28);
    let (x, y) = L::START_POS[usize::from(landed)];
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    set_handler(m, t, L::WAIT_LOOP);
    wait_loop(m)
}

/// Original: `Airship_Wait_0893ac` (`$0893E4`).
pub fn wait_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36);
    deck(m, t);
    let arrived = (m.read_u16(L::CAMERA_Y) as i16) >= L::ARRIVE_CAMERA_Y;
    if !branch(m, arrived) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(232);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u16(t + L::TIMER, L::START_TIMER);
    m.write_u16(t + L::RECOIL, 0);
    m.write_u8(t + L::PROBE, 0);
    hide(m, t);
    m.write_u8(t + L::STATE, 0);
    m.write_u16(t + L::ATTR, 0);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::VEL_Y, L::START_VY);
    anim::start(m, t, L::ANIM);
    tasks::spawn(m, L::ATTACH, t);
    let landed_here = landed_scene(m);
    if taken(m, !landed_here, 120) {
        tasks::spawn(m, L::GROUND, t);
        for side in 0..2 {
            let c = tasks::spawn(m, L::TRACKER, t);
            m.write_u8(c + L::SIDE, side);
        }
    }
    m.spend(156);
    let g = tasks::spawn(m, L::GUN, t);
    m.write_u16(g + L::X, L::GUN_AT.0);
    m.write_u16(g + L::Y, L::GUN_AT.1);
    let cx = m.read_u16(L::CAMERA_X);
    m.write_u16(t + L::SCROLL_AT_START, cx);
    for s in L::SND_ARRIVE {
        sound::play(m, s);
    }
    if branch(m, landed_here) {
        return landed(m);
    }
    m.spend(28);
    set_handler(m, t, L::DESCEND);
    descend(m)
}

/// Goes down until it settles. Original: `Airship_Wait_0893ac` (`$0894D2`).
pub fn descend(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    m.write_u8(L::LAND_FLAG, 0);
    set_bit(m, t + L::FLAGS_13, 6);
    move_probe(m, t);
    deck(m, t);
    publish_lock_x(m, t);
    anim::step(m, t);
    let go = (m.read_u16(t + L::Y) as i16) >= L::LAND_Y;
    when(m, t, go, L::LANDED);
    m.spend(16);
    Flow::Return
}

/// Landed: crouch zone, camera push and swaying. Original:
/// `Airship_Landed_089504`.
pub fn landed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    let c = tasks::spawn(m, L::CROUCH_ZONE, t);
    anim::copy_sprite_pos(m, t, c);
    add16(m, c + L::X, L::ZONE_AT.0);
    add16(m, c + L::Y, L::ZONE_AT.1);
    m.write_u8(c + L::PARAM, 1);
    let flying = !landed_scene(m);
    if taken(m, flying, 72) {
        m.write_u8(L::LEVEL_FLAG, 0);
        m.write_u16(L::PUSH, 0xFFFF);
        m.write_u32(L::PUSH_SPEED, L::PUSH_SPEED_V);
        m.write_u32(L::PUSH_POS, 0);
    }
    m.spend(156);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::ANGLE, L::LANDED_SWAY.0);
    m.write_u16(t + L::RADIUS, L::LANDED_SWAY.1);
    m.write_u16(t + L::GOAL.0, L::LANDED_GOAL.0);
    m.write_u16(t + L::GOAL.1, L::LANDED_GOAL.1);
    m.write_u32(t + L::ATTACKS_B, L::LANDED_ATTACKS);
    slug::clear_flags13(m, t);
    m.write_u8(t + L::STATE, 0xFF);
    set_handler(m, t, L::LANDED_LOOP);
    landed_loop(m)
}

fn sway_frame(m: &mut impl Machine, t: u32) {
    set_bit(m, t + L::FLAGS_13, 6);
    steer(m);
    deck(m, t);
    publish_lock_x(m, t);
    anim::step(m, t);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
}

/// Original: `Airship_Landed_089504` (`$089590`).
pub fn landed_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(144);
    sway_frame(m, t);
    let go = camera_x(m) >= L::HOVER_CAMERA_X;
    when(m, t, go, L::HOVER);
    m.spend(16);
    Flow::Return
}

/// Rises a little and goes on swaying. Original: `Airship_Hover_0895cc`.
pub fn hover(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + L::GOAL.1, L::HOVER_Y);
    set_handler(m, t, L::HOVER_LOOP);
    hover_loop(m)
}

/// Original: `Airship_Hover_0895cc` (`$0895D8`).
pub fn hover_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    sway_frame(m, t);
    Flow::Return
}

/// Leaves in a spiral. Original: `Airship_Depart_0895fe`.
pub fn depart(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    sound::play(m, L::SND_DEPART);
    let flying = !landed_scene(m);
    if taken(m, flying, 16) {
        m.write_u16(L::PUSH, 0);
    }
    m.spend(88);
    m.write_u16(t + L::RADIUS, L::DEPART_RADIUS);
    m.write_u32(t + L::ATTACKS_B, 0xFFFF_FFFF);
    slug::clear_flags13(m, t);
    set_handler(m, t, L::DEPART_LOOP);
    depart_loop(m)
}

/// Original: `Airship_Depart_0895fe` (`$089634`).
pub fn depart_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    platforms::move_with_scene(m, t);
    spiral(m, t);
    let landed = landed_scene(m);
    let call = if branch(m, !landed) { 16 } else { 26 };
    m.spend(call);
    if landed {
        deck(m, t);
    } else {
        deck_alt(m, t);
    }
    m.spend(32);
    anim::step(m, t);
    let small = m.read_u16(t + L::RADIUS) <= 3;
    if taken(m, small, 20) {
        sound::play(m, L::SND_FALL);
    }
    m.spend(16);
    let out = fort::off_left(m, t);
    if taken(m, out, 24) {
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Mooring: copies the airship's position and attributes. Original:
/// `Airship_Attach_089688`.
pub fn attach(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    anim::alloc_entry(m, t, L::GFX);
    hide(m, t);
    anim::start(m, t, L::ANIM_ATTACH);
    set_handler(m, t, L::ATTACH_LOOP);
    attach_loop(m)
}

fn copy_parent(m: &mut impl Memory, t: u32) -> bool {
    m.spend(92);
    let p = owner(m, t);
    for f in [L::X, L::Y, L::ATTR] {
        let v = m.read_u16(p + f);
        m.write_u16(t + f, v);
    }
    (m.read_u16(t + L::X) as i16) >= 0
}

/// Original: `Airship_Attach_089688` (`$0896B6`).
pub fn attach_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let go = copy_parent(m, t);
    if taken(m, go, 16) {
        anim::step(m, t);
    }
    m.spend(16);
    Flow::Return
}

/// Lookout of player `+$21`: on landing, smoke and a spark at their feet.
/// Original: `Airship_PlayerTracker_0896de`.
pub fn tracker(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    let side = m.read_u8(t + L::SIDE) != 0;
    taken(m, side, 40);
    m.spend(16);
    m.write_u32(t + L::PLAYER, crate::layout::PLAYER_ENTITY[usize::from(side)]);
    let alive = tasks::player_task_if_alive(m, u32::from(side)).is_some();
    if !branch(m, alive) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(28);
    set_handler(m, t, L::TRACKER_LOOP);
    tracker_loop(m)
}

/// Original: `Airship_PlayerTracker_0896de` (`$08971C`).
pub fn tracker_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let late = camera_x(m) > L::TRACKER_CAMERA_X;
    if branch(m, late) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(32);
    let soon = (m.read_u16(L::CAMERA_Y) as i16) < L::ARRIVE_CAMERA_Y;
    if branch(m, soon) {
        m.spend(16);
        return Flow::Return;
    }
    let p = m.read_u32(t + L::PLAYER);
    m.spend(32);
    let above = m.read_u16(p + L::Y) as i16 > L::TRACKER_MAX_Y;
    if branch(m, above) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(372 + 8);
    sound::play(m, L::SND_TRACKER);
    for dx in [L::TRACKER_SMOKE_DX.wrapping_neg(), L::TRACKER_SMOKE_DX] {
        let c = tasks::spawn(m, L::SMOKE, t);
        let p = m.read_u32(t + L::PLAYER);
        let x = m.read_u16(p + L::X).wrapping_add(dx);
        m.write_u16(c + L::X, x);
        let y = m.read_u16(p + L::Y);
        m.write_u16(c + L::Y, y);
        m.write_u16(c + L::ATTR, 0xC000);
    }
    let c = tasks::spawn(m, L::SPARK, t);
    let p = m.read_u32(t + L::PLAYER);
    for f in [L::X, L::Y] {
        let v = m.read_u16(p + f);
        m.write_u16(c + f, v);
    }
    m.write_u16(c + L::ATTR, 0xC000);
    m.write_u16(c + crate::layout::tower_port::DELAY, 0);
    tasks::finish(m)
}

/// Shadow on the ground. Original: `Airship_Ground_0897d2`.
pub fn ground(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(192);
    anim::alloc_entry(m, t, L::GFX_GROUND);
    hide(m, t);
    m.write_u16(t + L::Y, L::GROUND_Y);
    set_bit(m, t + L::FLAGS_12, 6);
    m.write_u16(t + L::ATTR, 0xF000);
    anim::start(m, t, L::ANIM_GROUND);
    tasks::spawn(m, L::GROUND_B, t);
    set_handler(m, t, L::GROUND_LOOP);
    ground_loop(m)
}

/// Original: `Airship_Ground_0897d2` (`$08981C`).
pub fn ground_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    platforms::move_with_scene(m, t);
    let p = owner(m, t);
    let x = m.read_u16(p + L::X).wrapping_sub(L::GROUND_DX);
    m.write_u16(t + L::X, x);
    anim::step(m, t);
    Flow::Return
}

/// Second half of the shadow. Original: `Airship_GroundB_08983a`.
pub fn ground_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(148);
    anim::alloc_entry(m, t, L::GFX_GROUND);
    hide(m, t);
    set_bit(m, t + L::FLAGS_12, 6);
    m.write_u16(t + L::ATTR, 0xF000);
    anim::start(m, t, L::ANIM_GROUND_B);
    set_handler(m, t, L::GROUND_B_LOOP);
    ground_b_loop(m)
}

/// Original: `Airship_GroundB_08983a` (`$089874`).
pub fn ground_b_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let go = copy_parent(m, t);
    if taken(m, go, 16) {
        anim::step(m, t);
    }
    m.spend(16);
    Flow::Return
}

// --- Auxiliares -------------------------------------------------------------

/// Sways towards `GOAL`; leaves on touching the take-off ground. Shake and
/// soldier when the belly touches new ground. Original: `Airship_Steer_08b6a8`.
pub fn steer(m: &mut impl Machine) {
    let t = m.task_register();
    m.spend(144);
    let a = m.read_u16(t + L::ANGLE).wrapping_sub(2) & 0xFF;
    m.write_u16(t + L::ANGLE, a);
    let (x, y) = trig::polar(m, a, L::SWAY_RADIUS);
    let vx = steer_x(m, t, (x as u16) << 1);
    m.write_u16(t + L::VEL_X, vx);
    let vy = steer_y(m, t, y as u16);
    m.write_u16(t + L::VEL_Y, vy);
    let on_ground = check_landing(m, t);
    if taken(m, on_ground, 48) {
        let f = m.read_u8(t + L::FLAGS_13);
        m.write_u8(t + L::FLAGS_13, f & !(1 << 6));
        platforms::move_with_scene(m, t);
        let ahead = m.read_u16(t + L::VEL_X) as i16 > 0;
        if taken(m, ahead, 12) {
            m.write_u16(t + L::VEL_X, 0);
        }
    }
    m.spend(48);
    move_probe(m, t);
    recoil(m);
    let landed = probe_ground(m, t);
    if taken(m, landed, 36) {
        sound::play(m, L::SND_LAND);
        drop_soldier(m, t);
    }
    m.spend(16);
}

/// Spiral on leaving (nothing if the radius is negative). Original:
/// `Airship_SpiralDescent_08b718`.
pub fn spiral(m: &mut impl Machine, t: u32) {
    m.spend(20);
    let r = m.read_u16(t + L::RADIUS);
    let (vx, vy) = if !branch(m, r & 0x8000 == 0) {
        m.spend(18);
        (0, 0)
    } else {
        let mut d = ((r as i16) >> 5) as u16;
        let odd = frame_odd(m);
        m.spend(52);
        if taken(m, odd, 4) {
            d = d.wrapping_neg();
        }
        m.spend(110);
        m.write_u16(t + L::VEL_Y, d << 8);
        m.write_u16(t + L::VEL_X, 0);
        move_probe(m, t);
        add16(m, t + L::RADIUS, 0xFFFD);
        let r = m.read_u16(t + L::RADIUS);
        let (x, y) = trig::polar(m, L::SPIRAL_ANGLE, r as i16);
        (x as u16, y as u16)
    };
    m.spend(56);
    m.write_u16(t + L::VEL_X, vx);
    m.write_u16(t + L::VEL_Y, vy);
    move_probe(m, t);
}

/// Original: `Airship_SteerX_08b778`.
pub fn steer_x(m: &mut impl Memory, t: u32, d1: u16) -> u16 {
    m.spend(24);
    let d = m.read_u16(t + L::GOAL.0).wrapping_sub(m.read_u16(t + L::X)) as i16;
    if !branch(m, d == 0) {
        let step = if branch(m, d > 0) { 8 } else { 18 };
        m.spend(step);
    }
    m.spend(16);
    match d {
        0 => d1,
        d if d < 0 => d1.wrapping_sub(L::STEER_STEP.0),
        _ => d1.wrapping_add(L::STEER_STEP.0),
    }
}

/// Original: `Airship_SteerY_08b796`.
pub fn steer_y(m: &mut impl Memory, t: u32, d2: u16) -> u16 {
    m.spend(24);
    let d = m.read_u16(t + L::GOAL.1).wrapping_sub(m.read_u16(t + L::Y)) as i16;
    if !branch(m, d == 0) {
        let step = if branch(m, d > 0) { 4 } else { 14 };
        m.spend(step);
    }
    m.spend(16);
    match d {
        0 => d2,
        d if d < 0 => d2.wrapping_sub(L::STEER_STEP.1),
        _ => d2.wrapping_add(L::STEER_STEP.1),
    }
}

fn under(m: &mut impl Memory, t: u32) -> motion::Surface {
    m.spend(56);
    let x = m.read_u16(t + L::X).wrapping_add(L::PROBE_AT.0);
    let y = m.read_u16(t + L::Y).wrapping_add(L::PROBE_AT.1);
    let s = motion::surface(m, t, x, y, (0, 0));
    // End of `$0280C6`.
    m.spend(8 + 8);
    branch(m, s.kind & 0x3F == 0);
    m.spend(36);
    s
}

/// Has the belly touched new landing ground? Stores the ground type in `PROBE`.
/// Original: `Airship_ProbeGround_08b7b0` (C).
pub fn probe_ground(m: &mut impl Memory, t: u32) -> bool {
    let s = under(m, t);
    let kind = s.kind & 0x3F;
    let was = m.read_u8(t + L::PROBE);
    let hit = !branch(m, kind == 0)
        && {
            m.spend(8);
            !branch(m, s.raw != L::KIND_LAND)
        }
        && {
            m.spend(16);
            !branch(m, was != 0)
        };
    m.spend(48);
    m.write_u8(t + L::PROBE, kind);
    hit
}

/// On the ground (landing or take-off)? On the take-off one it starts to leave.
/// Original: `Airship_CheckLanding_08b7f0` (C).
pub fn check_landing(m: &mut impl Memory, t: u32) -> bool {
    let s = under(m, t);
    if branch(m, s.kind & 0x3F == 0) {
        m.spend(36);
        return false;
    }
    m.spend(8);
    if branch(m, s.raw == L::KIND_LAND) {
        m.spend(36);
        return true;
    }
    m.spend(8);
    if taken(m, s.raw == L::KIND_DEPART, 28 + 36) {
        set_handler(m, t, L::DEPART);
        return true;
    }
    m.spend(36);
    false
}

/// Shake and, before a certain point in the level, a soldier who jumps.
/// Original: `Airship_DropSoldier_08b82c`.
pub fn drop_soldier(m: &mut impl Memory, t: u32) {
    m.spend(44);
    m.write_u16(t + L::RECOIL, L::RECOIL_FRAMES);
    m.spend(16);
    let far = camera_x(m) >= L::DROP_CAMERA_X;
    if !taken(m, !far, 84) {
        return;
    }
    let c = tasks::spawn(m, L::DEBRIS, t);
    fort::place_child(m, t, c);
    add16(m, c + L::X, L::DROP_AT.0);
    add16(m, c + L::Y, L::DROP_AT.1);
}

/// Alternating vertical shake while `RECOIL` lasts.
/// Original: `Airship_Recoil_08b862`.
pub fn recoil(m: &mut impl Machine) {
    let t = m.task_register();
    m.spend(16);
    let still = m.read_u16(t + L::RECOIL) == 0;
    if branch(m, still) {
        m.spend(RTS);
        return;
    }
    add16(m, t + L::RECOIL, 0xFFFF);
    m.spend(40);
    let odd = frame_odd(m);
    taken(m, !odd, 4);
    m.spend(156);
    let d = if odd { L::RECOIL_VY } else { L::RECOIL_VY.wrapping_neg() };
    let (vx, vy) = (m.read_u16(t + L::VEL_X), m.read_u16(t + L::VEL_Y));
    m.write_u16(t + L::VEL_Y, d);
    move_probe(m, t);
    m.write_u16(t + L::VEL_X, vx);
    m.write_u16(t + L::VEL_Y, vy);
}

/// Deck as a platform. Original: `Airship_TrailRecord_08b8b0`.
pub fn deck(m: &mut impl Memory, t: u32) {
    m.spend(52);
    let (dx, dy, w) = L::DECK;
    let x = m.read_u16(t + L::X).wrapping_sub(dx);
    let y = m.read_u16(t + L::Y).wrapping_add(dy);
    platforms::record(m, t, x, y, w);
}

/// Original: `Airship_TrailRecordAlt_08b8ca`.
pub fn deck_alt(m: &mut impl Memory, t: u32) {
    m.spend(52);
    let (dx, dy, w) = L::DECK;
    let x = m.read_u16(t + L::X).wrapping_sub(dx);
    let y = m.read_u16(t + L::Y).wrapping_add(dy);
    platforms::record_alt(m, t, x, y, w);
}

/// Ties the camera to its X. Original: `Camera_PublishLockX_08b8e4`.
pub fn publish_lock_x(m: &mut impl Memory, t: u32) {
    m.spend(52);
    let x = m.read_u16(t + L::X).wrapping_add(L::LOCK_DX);
    m.write_u16(L::LOCK_X, x);
}

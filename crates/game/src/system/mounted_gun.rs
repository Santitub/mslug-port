//! Mountable cannon of the airship: offered as a ring
//! (`player_air::register_ring`); when someone grabs it, it aims with that
//! player's pad (left/right turn, the button fires bursts of bullets) or, if
//! someone else grabs it (`RIDER` = 2), aims on its own at the nearest player
//! and fires shells. It has a child that draws the figure of whoever rides it.
//! Original: `Gun_*` (`$09A0D8`–`$09A5D6`).

use super::player_air::register_ring;
use super::{anim, hits, items, motion, pickup, platforms, slug, soldier, sound};
use super::{tasks, trig, turret, video};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{mounted_gun as L, task as T};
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

/// `x` → `$80 - x` (mirrors an angle about the vertical).
fn mirror(x: u8) -> u8 {
    0x40u8.wrapping_sub(x.wrapping_sub(0x40))
}

/// Out of view, removed with its children. Original: `Gun_GroundTail_09a0e0`.
pub fn ground_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let go = items::out_of_view(m, t, Some(L::HITBOX));
    if taken(m, go, 24) {
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Pose and frame by angle (and recoil), and draws it. Original:
/// `Gun_UpdateAngleSprite_09a0fc`.
pub fn update_sprite(m: &mut impl Memory, t: u32) {
    m.spend(54);
    let mut d = ((((m.read_u16(t + L::ANGLE) as i16) >> 8) as u16).wrapping_add(4) & 0xF8) as u8;
    if taken(m, d >= 0x88, 4) {
        d = d.wrapping_neg();
    }
    let f = m.read_u8(t + L::FACING);
    m.spend(8);
    let side = if branch(m, d < 0x40) { 16 } else { 46 };
    m.spend(side + 76);
    if d < 0x40 {
        m.write_u8(t + L::FACING, f & !1);
    } else {
        m.write_u8(t + L::FACING, f | 1);
        d = mirror(d);
    }
    let i = u32::from(d & 0x78);
    let frames = m.read_u32(L::POSES + i);
    let mut pose = m.read_u8(L::POSES + i + 7);
    let left = m.read_u8(t + L::FACING) & 1 != 0;
    if taken(m, left, 20) {
        pose = mirror(pose);
    }
    m.write_u8(t + L::POSE, pose);
    let mut r = m.read_u8(t + L::RECOIL);
    m.spend(28);
    if taken(m, r != 0, 16) {
        r -= 1;
        m.write_u8(t + L::RECOIL, r);
    }
    m.spend(80);
    let at = frames + u32::from(r) * 8;
    let v = m.read_u32(at);
    m.write_u32(t + L::FRAMES, v);
    let g = m.read_u32(at + 4);
    m.write_u32(t + L::GFX, g);
    turret::draw(m, t);
}

/// Offers its ring (at the tip, by angle) and returns the owner it had (`d4`).
/// If there was none, the original leaves in `d4` what the drawing left: byte
/// `+$32`. Original: `Gun_RegisterTarget_09a186`.
pub fn register_target(m: &mut impl Memory, t: u32) -> u8 {
    m.spend(28);
    let mut d = m.read_u8(t + L::ANGLE) & 0xF8;
    if taken(m, d >= 0x88, 4) {
        d = d.wrapping_neg();
    }
    m.spend(88);
    let i = u32::from(d >> 2);
    let x = m.read_u16(L::RING_DX + i).wrapping_add(m.read_u16(t + L::X));
    let y = m.read_u16(t + L::Y);
    let id = m.read_u8(t + L::RING_ID);
    match register_ring(m, t, x, y, id) {
        Some(o) => o,
        None => m.read_u8(t + L::SHRINK_H),
    }
}

/// Tip of the cannon by pose. Original: `Gun_MuzzlePos_09a1b6` (d0, d1).
pub fn muzzle(m: &mut impl Memory, t: u32) -> (u16, u16) {
    m.spend(116);
    let i = u32::from(m.read_u8(t + L::POSE) & 0xF0) >> 1;
    let x = m.read_u16(L::MUZZLE + i).wrapping_add(m.read_u16(t + L::X));
    let y = m.read_u16(L::MUZZLE + i + 2).wrapping_add(m.read_u16(t + L::Y));
    (x, y)
}

/// Follows the airship (or the scenery if loose). Original: `$09A1D8`.
fn follow(m: &mut impl Memory, t: u32) {
    m.spend(12);
    let loose = m.read_u8(t + L::ATTACHED) == 0;
    if taken(m, loose, 8) {
        platforms::move_with_scene(m, t);
        return;
    }
    m.spend(96);
    let p = owner(m, t);
    let x = m.read_u16(p + L::X).wrapping_add(m.read_u16(t + L::OFFSET.0));
    m.write_u16(t + L::X, x);
    let y = m.read_u16(p + L::Y).wrapping_add(m.read_u16(t + L::OFFSET.1));
    m.write_u16(t + L::Y, y);
    anim::apply_depth(m, t);
}

/// Shot `shot` from the tip, with recoil. Original: `$09A20E` (shell) and
/// `$09A246` (bullet).
fn fire(m: &mut impl Memory, t: u32, shot: u32) {
    m.spend(if shot == L::SHELL { 188 } else { 192 });
    m.write_u8(t + L::RECOIL, L::RECOIL_FRAMES);
    sound::play(m, L::SND_FIRE);
    // One line per game, `by` rows apart (and one even if there is none: it
    // counts as 256).
    let c = tasks::spawn(m, shot, L::SHOT_OWNER);
    let p = m.read_u8(t + L::POSE);
    m.write_u8(c + L::SHOT_POSE, p);
    let (x, y) = muzzle(m, t);
    m.write_u16(c + L::X, x);
    m.write_u16(c + L::Y, y);
}

/// Child: figure of whoever rides it. Original: `Gun_Child_Init_09a280`.
pub fn child(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let p = owner(m, t);
    let r = m.read_u8(p + L::RIDER);
    if branch(m, (r as i8) < 0) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(134 + 16);
    video::release_task_entries(m, t);
    let g = m.read_u16(L::CHILD_GFX + u32::from(r) * 2);
    anim::alloc_entry(m, t, g);
    set_handler(m, t, L::CHILD_SYNC);
    Flow::Return
}

/// Original: `Gun_Child_Sync_09a2b8`.
pub fn child_sync(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    let p = owner(m, t);
    let f = m.read_u8(p + L::FACING);
    m.write_u8(t + L::FACING, f);
    let frames = m.read_u32(p + L::FRAMES);
    let r = m.read_u8(p + L::RIDER);
    if branch(m, (r as i8) < 0) {
        m.spend(28 + 16);
        set_handler(m, t, L::CHILD);
        return Flow::Return;
    }
    m.spend(132 + 16);
    let g = m.read_u32(frames + u32::from(r) * 4);
    m.write_u32(t + L::GFX, g);
    for f in [L::X, L::Y, L::ATTR] {
        let v = m.read_u16(p + f);
        m.write_u16(t + f, v);
    }
    turret::draw(m, t);
    Flow::Return
}

/// Setup, tied to the parent with its initial position as offset. Original:
/// `Gun_Init_09a300`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(78);
    m.write_u8(t + L::ATTACHED, 0xFF);
    let x = m.read_u16(t + L::X);
    m.write_u16(t + L::OFFSET.0, x);
    let y = m.read_u16(t + L::Y);
    m.write_u16(t + L::OFFSET.1, y);
    setup(m, t)
}

/// Loose variant (no vehicle to follow): template table entry. Original:
/// `Gun_Init_09a300` (`$09A31A`).
pub fn start_free(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    m.write_u8(t + L::ATTACHED, 0);
    setup(m, t)
}

fn setup(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(228);
    m.write_u8(t + L::RECOIL, 0);
    anim::alloc_entry(m, t, L::GFX_ID);
    anim::set_attr(m, t, L::ATTR_V);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & 0xFFE3) | 4);
    let id = super::player_air::new_ring_id(m);
    m.write_u8(t + L::RING_ID, !id);
    m.write_u16(t + L::ANGLE, 0);
    tasks::spawn(m, L::CHILD, t);
    m.write_u16(t + L::ARMOR, L::ARMOR_V);
    m.write_u16(t + L::TIMER_1C, 2);
    slug::add_timer(m, t);
    set_handler(m, t, L::IDLE);
    idle(m)
}

/// Nobody on it: waits to be grabbed. Original: `Gun_Idle_09a374`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    m.write_u8(t + L::BURST, 0);
    m.write_u8(t + L::RECOIL, 0);
    m.write_u8(t + L::RIDER, 0xFF);
    m.write_u32(t + L::ATTACKS, 0xFFFF_FFFF);
    set_handler(m, t, L::IDLE_LOOP);
    idle_loop(m)
}

/// Original: `Gun_Idle_09a374` (`$09A390`).
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(58);
    follow(m, t);
    update_sprite(m, t);
    let o = register_target(m, t);
    if taken(m, (o as i8) >= 0, 40) {
        m.write_u8(t + L::RIDER, o);
        set_handler(m, t, L::AIM);
    }
    m.spend(10);
    ground_tail(m)
}

/// Mounted. Original: `Gun_Aim_09a3b0`.
pub fn aim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::AIM_LOOP);
    aim_loop(m)
}

/// Automatic: turns towards the player and fires shells in bursts of 3.
fn aim_auto(m: &mut impl Memory, t: u32) {
    m.spend(16);
    let near = pickup::angle_to_nearest(m, t);
    branch(m, near.is_none());
    let Some((a, _)) = near else { return };
    let mut d = u16::from(a);
    m.spend(16);
    let turning = m.read_u8(t + L::BURST) == 3;
    if taken(m, turning, 58) {
        d = (d << 8).wrapping_sub(m.read_u16(t + L::ANGLE));
        d = ((d as i16) >> 3) as u16;
        add16(m, t + L::ANGLE, d);
    }
    m.spend(12);
    let wait = m.read_u16(t + L::COOLDOWN) != 0;
    if taken(m, wait, 22) {
        add16(m, t + L::COOLDOWN, 0xFFFF);
        return;
    }
    // Quirk of the original: compares `d0`, which is the angle or the turn.
    m.spend(16);
    if branch(m, d.wrapping_add(0x80) & 0xFF00 != 0) {
        return;
    }
    let b = m.read_u8(t + L::BURST);
    m.spend(12);
    if taken(m, b == 0, 70) {
        m.write_u8(t + L::BURST, 3);
        let w = soldier::by_difficulty(m, t, L::AIM_WAIT);
        m.write_u16(t + L::COOLDOWN, w);
        return;
    }
    add16(m, t + L::COOLDOWN, 0xFFFF);
    m.spend(12);
    let wait = m.read_u16(t + L::COOLDOWN) != 0;
    if branch(m, wait) {
        return;
    }
    m.spend(46);
    m.write_u16(t + L::COOLDOWN, 2);
    m.write_u8(t + L::BURST, b - 1);
    fire(m, t, L::SHELL);
}

/// With player `rider`'s pad: turns with acceleration and fires bullets.
fn aim_pad(m: &mut impl Memory, t: u32, rider: u8) {
    m.spend(16);
    let pad = L::PADS[usize::from(rider != 0)];
    let side = if branch(m, rider != 0) { 20 } else { 30 };
    m.spend(side + 20);
    let held = m.read_u8(pad + 2) & 0xC;
    if !branch(m, held == 0) {
        m.spend(8);
        let goal_cost = if branch(m, held & 4 != 0) { 4 } else { 14 };
        m.spend(goal_cost + 66);
        let goal: u16 = if held & 4 != 0 { 0 } else { 0x8000 };
        let d = ((goal.wrapping_sub(m.read_u16(t + L::ANGLE)) as i16) >> 2) as i32;
        let neg = d < 0;
        let mag = d.unsigned_abs() as u16;
        let limit = m.read_u16(t + L::TURN).wrapping_add(0x100);
        taken(m, limit >= mag, 4);
        m.spend(42);
        let step = if limit < mag { limit } else { mag };
        m.write_u16(t + L::TURN, step);
        add16(m, t + L::ANGLE, if neg { step.wrapping_neg() } else { step });
    } else {
        m.spend(12);
        m.write_u16(t + L::TURN, 0);
    }
    m.spend(16);
    let shoot = m.read_u8(pad + 3) & 0x10 != 0;
    if taken(m, shoot, 24) {
        m.write_u8(t + L::BURST, 3);
        // Writes the high byte of the word `COOLDOWN`.
        m.write_u8(t + L::COOLDOWN, 1);
    }
    let b = m.read_u8(t + L::BURST);
    m.spend(12);
    if branch(m, b == 0) {
        return;
    }
    let n = m.read_u8(t + L::COOLDOWN).wrapping_sub(1);
    m.write_u8(t + L::COOLDOWN, n);
    m.spend(12);
    if branch(m, n != 0) {
        return;
    }
    m.spend(46);
    m.write_u8(t + L::COOLDOWN, 2);
    m.write_u8(t + L::BURST, b - 1);
    fire(m, t, L::BULLET);
}

/// Original: `Gun_Aim_09a3b0` (`$09A3B6`).
pub fn aim_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let r = m.read_u8(t + L::RIDER);
    if !branch(m, r != 2) {
        aim_auto(m, t);
        m.spend(10);
    } else {
        aim_pad(m, t, r);
    }
    m.spend(110);
    follow(m, t);
    update_sprite(m, t);
    anim::step(m, t);
    let o = register_target(m, t);
    when(m, t, (o as i8) < 0, L::IDLE);
    m.spend(10);
    ground_tail(m)
}

/// Shell of the automatic mode. Original: `Gun_Shell_09a520`.
pub fn shell(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(276);
    anim::alloc_entry(m, t, L::GFX_ID);
    let f = m.read_u8(t + L::FLAGS_6B);
    m.write_u8(t + L::FLAGS_6B, f | 0x10);
    m.write_u32(t + L::ATTACKS_B, L::SHELL_ATTACKS);
    slug::clear_flags13(m, t);
    m.write_u16(t + L::ATTR, 0xD000);
    let speed = soldier::by_difficulty(m, t, L::SHELL_SPEED);
    let p = m.read_u8(t + L::SHOT_POSE);
    let a = u16::from(p.wrapping_add(8) & 0xF0);
    let (vx, vy) = trig::polar(m, a, speed as i16);
    m.write_u16(t + L::VEL_X, vx as u16);
    m.write_u16(t + L::VEL_Y, vy as u16);
    let s = m.read_u32(L::SHELL_ANIMS + u32::from(p >> 4) * 4);
    if taken(m, s != 0xFFFF_FFFF, 16) {
        anim::start(m, t, s);
    }
    m.spend(28);
    set_handler(m, t, L::SHELL_LOOP);
    shell_loop(m)
}

/// Original: `Gun_Shell_09a520` (`$09A598`).
pub fn shell_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    let f = m.read_u8(t + L::FLAGS_13);
    m.write_u8(t + L::FLAGS_13, f | 1 << 6);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let hit = m.read_u8(t + L::FLAGS_13) & 1 << 1 != 0;
    if taken(m, hit, 8) {
        return tasks::finish(m);
    }
    m.spend(20);
    let out = items::out_of_view_seen(m, t, None);
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

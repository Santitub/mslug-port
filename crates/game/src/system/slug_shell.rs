//! Projectile of the Slug's cannon: leaves the muzzle at the cannon's angle,
//! accelerates up to its range, falls gliding with a smoke trail and, on
//! touching the ground or something solid, bursts (three attack boxes in a row
//! and the explosion).
//!
//! By the control layout, the shot on the flat can leave faster and go further
//! (with several buttons at once or while pushing).
//!
//! Original: `VehicleLaunch_Init_0311c0` (entries `$0311C0`, `$031240` and
//! `$0312B2`), `VehicleLaunch_Fall_031594`, `VehicleLaunch_Glide_03168a`,
//! `VehicleLaunch_Crash_0317d2` (`_CrashA/B/C`), `_Despawn_0318b8`,
//! `_ReleaseParent_0318d4`, the point-blank shot
//! `VehicleLaunch_InitDrop_0318e6` (`asm/player/tables_fx_030696.s`), the trail
//! smoke `$031B78` and the explosion `$031BD0`.

use super::{anim, banner, collision, hits, items, motion, platforms, rng, slug, slug_drive, sound, tasks, trig, turret};
use crate::cycles::{branch, BRA, JMP_ABS, RTS};
use crate::entity::Entity;
use crate::input::{self, Buttons, Edge};
use crate::layout::{slug_drive as D, slug_shell as L, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn parent(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

fn add16(m: &mut impl Memory, a: u32, v: u16) {
    let x = m.read_u16(a).wrapping_add(v);
    m.write_u16(a, x);
}

fn set_bits(m: &mut impl Memory, a: u32, bits: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v | bits);
}

/// Speed by the angle (`+$34`) and rate `speed`.
fn aim(m: &mut impl Memory, t: u32, speed: u16) {
    let a = m.read_u16(t + L::ANGLE);
    let (x, y) = trig::polar(m, a, speed as i16);
    m.write_u16(t + L::VEL_X, x as u16);
    m.write_u16(t + L::VEL_Y, y as u16);
}

/// Angle of the Slug's cannon (`+$80`) to angle of the projectile.
fn barrel_angle(m: &mut impl Memory, slug: u32) -> u16 {
    let a = m.read_u16(slug + L::SLUG_ANGLE);
    let off = if branch(m, (a as i16) > 0) {
        m.spend(8);
        L::ANGLE_OFFSET.0
    } else {
        m.spend(8 + BRA);
        L::ANGLE_OFFSET.1
    };
    a.wrapping_add(off) & 0xFF
}

/// Placed at the cannon's muzzle (point of the Slug's current frame).
fn at_muzzle(m: &mut impl Memory, t: u32, slug: u32, dy: u16) {
    let pp = m.read_u32(slug + L::SLUG_POSE);
    let pose = m.read_u32(pp);
    let (px, py) = (m.read_u16(pose + 8), m.read_u16(pose + 0xA));
    add16(m, t + L::X, px);
    add16(m, t + L::Y, py.wrapping_add(dy));
}

/// Common start of the three entries.
fn begin(m: &mut impl Memory, t: u32) {
    m.write_u32(t + L::ATTACKS, L::SHELL_ATTACKS);
    slug::clear_flags13(m, t);
    anim::start(m, t, L::SCRIPT);
}

/// Shot while stopped: position, angle and range from the table by slope.
/// Original: `VehicleLaunch_Init_0311c0`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(390);
    let p = parent(m, t);
    let k = u32::from(m.read_u16(p + L::SLUG_SLOPE_IDX)) * L::OFFSET_LEN;
    begin(m, t);
    let r = L::OFFSETS.wrapping_add_signed(i32::from(k as i16));
    let dx = m.read_u16(r + 4);
    add16(m, t + L::X, dx);
    let dy = m.read_u16(r + 6);
    add16(m, t + L::Y, dy);
    let a = m.read_u16(r + 8);
    m.write_u16(t + L::ANGLE, a);
    m.write_u16(t + L::FRAME, a >> 3);
    m.write_u16(t + L::RANGE, L::RANGE_IDLE);
    m.write_u16(t + L::SPEED, L::SPEED_BASE);
    aim(m, t, L::LAUNCH_SPEED);
    launch(m, t)
}

/// Shot to the left. Original: `VehicleLaunch_Init_0311c0+$80`.
pub fn left(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116 + 174);
    begin(m, t);
    let p = parent(m, t);
    let a = barrel_angle(m, p);
    m.write_u16(t + L::ANGLE, a);
    at_muzzle(m, t, p, 0);
    m.write_u16(t + L::SPEED, L::SPEED_BASE);
    m.write_u16(t + L::RANGE, L::RANGE_LEFT);
    m.write_u8(t + L::TRAIL, 0);
    m.write_u32(t + L::TRAIL_FX, L::SMOKE);
    finish_aim(m, t)
}

/// Shot on the flat (with the control layout's variants). Original:
/// `VehicleLaunch_Init_0311c0+$F2`.
pub fn flat(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 120 + 120);
    begin(m, t);
    m.write_u8(t + L::TRAIL, L::NO_TRAIL);
    m.write_u32(t + L::TRAIL_FX, L::SMOKE);
    m.write_u16(t + L::SPEED, L::SPEED_BASE);
    m.write_u16(t + L::RANGE, L::RANGE_FLAT);
    let p = parent(m, t);
    let a = barrel_angle(m, p);
    m.write_u16(t + L::ANGLE, a);
    let layout = m.read_u8(D::CONTROL_LAYOUT);
    // The original reads the layout again at each check; the first two change
    // nothing.
    m.spend(24);
    if !branch(m, layout != 3) {
        m.spend(8);
    }
    m.spend(44);
    if !branch(m, layout != 2) {
        m.spend(BRA);
    }
    m.spend(8);
    let handled = !branch(m, layout != L::LAYOUT_MULTI) && multi_button(m, t, p);
    if !handled {
        m.spend(8);
        if !branch(m, layout != L::LAYOUT_PUSH) {
            push_button(m, t, p);
        }
    }
    at_muzzle(m, t, p, L::MUZZLE_DY);
    finish_aim(m, t)
}

/// Buttons held by the driver (`$05CD90`, with `a6` saved).
fn held_buttons(m: &mut impl Memory, p: u32) -> Option<u32> {
    m.spend(72 + 18);
    let b = input::pressed_bits(m, Entity::from_raw(p), Buttons(0xF0), Edge::Held);
    if branch(m, b.is_none()) {
        return None;
    }
    // Counted by `$0323B4`.
    m.spend(76);
    b.map(|b| (b & 0xF0).count_ones())
}

/// With several buttons at once it leaves harder and lower. Returns whether any
/// is held.
fn multi_button(m: &mut impl Memory, t: u32, p: u32) -> bool {
    let Some(n) = held_buttons(m, p) else {
        return false;
    };
    m.spend(24);
    let mut tilt = None;
    for (k, (count, d, cost)) in [(4, 0xFFF8u16, 38), (3, 0, 38), (2, 8, 28)].into_iter().enumerate() {
        if k > 0 {
            m.spend(8);
        }
        if !branch(m, n != count) {
            m.spend(cost);
            tilt = Some(d);
            break;
        }
    }
    if let Some(d) = tilt {
        m.spend(36);
        m.write_u16(t + L::SPEED, L::SPEED_FAST);
        m.write_u16(t + L::RANGE, L::RANGE_FAST);
        let a = m.read_u16(t + L::ANGLE).wrapping_sub(d) & 0xF8;
        m.write_u16(t + L::ANGLE, a);
    }
    m.spend(BRA);
    true
}

/// Firing while pushing right, harder.
fn push_button(m: &mut impl Memory, t: u32, p: u32) {
    if held_buttons(m, p).is_none() {
        return;
    }
    m.spend(26 + 76);
    let push = slug_drive::push_right(m, p);
    if !branch(m, !push) {
        m.write_u16(t + L::SPEED, L::SPEED_FAST);
        m.write_u16(t + L::RANGE, L::RANGE_PUSH);
        let a = m.read_u16(t + L::ANGLE).wrapping_sub(8) & 0xF8;
        m.write_u16(t + L::ANGLE, a);
        m.write_u8(t + L::TRAIL, 0);
        // With layout 3 (the only one that gets here) clears `TRAIL`; the other
        // check, for 2, is never met.
        m.spend(84);
        branch(m, false);
        m.spend(12 + 24);
        branch(m, true);
    }
    m.spend(BRA);
}

/// Frame and initial speed by the angle, and on to the launch.
fn finish_aim(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(92);
    let a = m.read_u16(t + L::ANGLE);
    m.write_u16(t + L::FRAME, a >> 3);
    aim(m, t, L::LAUNCH_SPEED);
    launch(m, t)
}

/// Sound, layer, muzzle flash, graphic, counts the shot in the Slug, and off it
/// flies. Original: `VehicleLaunch_Init_0311c0+$330`.
fn launch(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(224);
    sound::play(m, L::SOUND);
    m.write_u16(t + L::ATTR, L::ATTR_FLY);
    let c = tasks::spawn(m, L::FLASH, t);
    anim::copy_sprite_pos(m, t, c);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u16(t + L::TRAVEL, 0);
    let p = parent(m, t);
    let n = m.read_u8(p + D::SHOTS).wrapping_add(1);
    m.write_u8(p + D::SHOTS, n);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, a & L::ATTR_KEEP);
    slug::clear_flags13(m, t);
    set_handler(m, t, L::FLY);
    fly(m)
}

/// In flight: accelerates up to its range and then falls; smoke trail,
/// collision and hits. Original: `VehicleLaunch_Init_0311c0+$382` (`$031542`).
pub fn fly(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let far = m.read_u16(t + L::TRAVEL) >= m.read_u16(t + L::RANGE);
    m.spend(28);
    if !branch(m, far) {
        m.spend(92);
        let s = m.read_u16(t + L::SPEED);
        aim(m, t, s);
        set_handler(m, t, L::CRUISE);
    }
    cruise(m)
}

/// Original: `$03156C`.
pub fn cruise(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let v = m.read_u16(t + L::VEL_X);
    add16(m, t + L::TRAVEL, v);
    let near = m.read_u16(t + L::TRAVEL) < m.read_u16(t + L::RANGE);
    m.spend(52);
    if !branch(m, near) {
        m.spend(70);
        set_handler(m, t, L::FALL);
        let g = (m.read_u16(t + L::SPEED) as i16 >> 4).wrapping_neg();
        m.write_u16(t + L::ACC_Y, g as u16);
        return fall(m);
    }
    fly_tail(m, t)
}

/// Falling: once it stops rising, glides. Original:
/// `VehicleLaunch_Fall_031594`.
pub fn fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let falling = m.read_u16(t + L::VEL_Y) as i16 <= 0;
    m.spend(12);
    slug::go_if(m, t, falling, L::GLIDE);
    fly_tail(m, t)
}

/// Frame by the direction of movement.
fn face_motion(m: &mut impl Memory, t: u32) {
    m.spend(92);
    let vx = (m.read_u16(t + L::VEL_X) as i16 >> 4) as u16;
    let vy = (m.read_u16(t + L::VEL_Y) as i16 >> 4) as u16;
    let a = banner::atan2(m, vx, vy);
    m.write_u16(t + L::FRAME, u16::from(a) >> 3);
}

/// Smoke trail every 12 frames (or on each one, by the controls). Returns the
/// created smoke.
fn trail(m: &mut impl Memory, t: u32) -> Option<u32> {
    let n = m.read_u8(t + L::TRAIL);
    m.spend(16);
    if branch(m, n == L::NO_TRAIL) {
        return None;
    }
    let n = n.wrapping_add(1);
    m.write_u8(t + L::TRAIL, n);
    let layout = m.read_u8(D::CONTROL_LAYOUT);
    m.spend(44);
    let mask = if !branch(m, layout != 3) {
        m.spend(8 + BRA);
        0
    } else {
        m.spend(20);
        if !branch(m, layout != 2) {
            m.spend(8 + BRA);
            0
        } else {
            m.spend(8);
            L::TRAIL_MASK
        }
    };
    if branch(m, n & mask != 0) {
        return None;
    }
    let fx = m.read_u32(t + L::TRAIL_FX);
    let c = tasks::spawn(m, fx, t);
    anim::copy_sprite_pos(m, t, c);
    Some(c)
}

/// Common end of the flight: smoke, advance, animation and hits.
fn fly_tail(m: &mut impl Machine, t: u32) -> Flow {
    face_motion(m, t);
    if let Some(c) = trail(m, t) {
        m.spend(108);
        for f in [L::ANGLE, L::FRAME, L::ATTR] {
            let v = m.read_u16(t + f);
            m.write_u16(c + f, v);
        }
    }
    m.spend(32);
    set_bits(m, t + T::FLAGS2, T::FLAGS2_FRESH);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    let hit = motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    slug::go_if(m, t, hit, L::CRASH_JMP);
    hit_tail(m, t)
}

/// Animation, attack boxes, collision with something solid or armoured, and off
/// screen.
fn hit_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(48);
    anim::step(m, t);
    let d1 = m.regs().d[1] as u8;
    let (_, _, d1) = hits::run_attack_list_d1(m, t, d1);
    let wall = m.read_u8(t + T::FLAGS3) & L::WALL != 0;
    slug::go_if(m, t, wall, L::CRASH);
    let blocked = m.read_u8(t + L::FLAGS_13) & L::BLOCKED != 0;
    m.spend(16);
    if !branch(m, !blocked) {
        m.spend(36);
        set_handler(m, t, L::CRASH_JMP);
        slug::go_if(m, t, d1 == L::ARMOURED, L::DESPAWN);
    }
    m.spend(36);
    let out = platforms_out(m, t);
    slug::go_if(m, t, out, L::RELEASE);
    m.spend(RTS);
    Flow::Return
}

fn platforms_out(m: &mut impl Memory, t: u32) -> bool {
    super::items::out_of_view_seen(m, t, Some(L::MARGINS))
}

/// Glide: with the strong shot goes back to the normal rate; brakes in X, falls
/// with gravity and bursts on touching ground. Original:
/// `VehicleLaunch_Glide_03168a`.
pub fn glide(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let fast = m.read_u16(t + L::RANGE) == L::RANGE_FAST;
    m.spend(16 + 52);
    if !branch(m, !fast) {
        m.spend(64);
        m.write_u16(t + L::SPEED, L::SPEED_BASE);
        let a = m.read_u16(t + L::ANGLE);
        let (x, _) = trig::polar(m, a, L::SPEED_BASE as i16);
        m.write_u16(t + L::VEL_X, x as u16);
    }
    m.write_u16(t + L::ACC_X, L::GLIDE_ACC.0);
    m.write_u16(t + L::ACC_Y, L::GLIDE_ACC.1);
    set_handler(m, t, L::GLIDE_LOOP);
    glide_loop(m)
}

/// Original: `VehicleLaunch_Glide_03168a__L0316be`.
pub fn glide_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if let Some(c) = trail(m, t) {
        m.spend(88);
        for f in [L::FRAME, L::ATTR] {
            let v = m.read_u16(t + f);
            m.write_u16(c + f, v);
        }
    }
    m.spend(56);
    let vy = slug::clamp(m, t + L::VEL_Y, L::MAX_FALL);
    m.write_u16(t + L::VEL_Y, vy);
    let forward = m.read_u16(t + L::VEL_X) as i16 > 0;
    if !branch(m, forward) {
        m.spend(24);
        m.write_u16(t + L::VEL_X, 0);
        m.write_u16(t + L::ACC_X, 0);
    }
    m.spend(32);
    set_bits(m, t + T::FLAGS2, T::FLAGS2_FRESH);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    let hit = motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
    if !branch(m, !hit) {
        m.spend(44);
        set_handler(m, t, L::CRASH_JMP);
        let r = m.regs();
        let floor = !collision::probe_floor(m, t, (r.d[3] as u16, r.d[4] as u16)).in_air;
        slug::go_if(m, t, floor, L::CRASH);
    }
    face_motion(m, t);
    hit_tail(m, t)
}

/// Bursts: marks the impact, sound, no boxes of its own, uncounts the shot,
/// becomes the explosion and creates the wave (three boxes in a row). Original:
/// `VehicleLaunch_Crash_0317d2` (and `_JmpCrash_0318b4`).
pub fn crash(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    // Includes `$0434DC`, which is just an `rts`.
    m.spend(252 + RTS);
    m.write_u8(L::IMPACT_FLAG, 1);
    sound::play(m, L::CRASH_SOUND);
    m.write_u16(t + L::ATTR, L::ATTR_FLY);
    m.write_u32(t + L::ATTACKS, T::NIL);
    slug::clear_flags13(m, t);
    let p = parent(m, t);
    let n = m.read_u8(p + D::SHOTS).wrapping_sub(1);
    m.write_u8(p + D::SHOTS, n);
    set_handler(m, t, L::EXPLOSION);
    let c = tasks::spawn(m, L::BLAST_A, t);
    anim::copy_sprite_pos(m, t, c);
    turret::copy_pilot(m, t, c);
    Flow::Return
}

/// One box of the wave: tests it and follows the projectile.
fn blast(m: &mut impl Machine, t: u32, attacks: u32) {
    slug::clear_flags13(m, t);
    m.write_u32(t + L::ATTACKS, attacks);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
}

/// Original: `VehicleLaunch_CrashA_031826`.
pub fn blast_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(140);
    set_handler(m, t, L::BLAST_B);
    blast(m, t, L::BLAST_ATTACKS[0]);
    slug::follow_owner(m, t);
    Flow::Return
}

/// Original: `VehicleLaunch_CrashB_03184e`.
pub fn blast_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(140);
    blast(m, t, L::BLAST_ATTACKS[1]);
    set_handler(m, t, L::BLAST_C);
    slug::follow_owner(m, t);
    Flow::Return
}

/// Original: `VehicleLaunch_CrashC_031876`.
pub fn blast_c(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(188);
    blast(m, t, L::BLAST_ATTACKS[2]);
    slug::follow_owner(m, t);
    m.write_u32(t + L::ATTACKS, T::NIL);
    slug::clear_flags13(m, t);
    set_handler(m, t, L::BLAST_END);
    Flow::Return
}

/// Original: `$0318AC`.
pub fn blast_end(m: &mut impl Machine) -> Flow {
    m.spend(JMP_ABS);
    tasks::finish(m)
}

/// Against something armoured: disappears without bursting. Original:
/// `VehicleLaunch_Despawn_0318b8`.
pub fn despawn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    tasks::kill_children(m, t);
    m.write_u32(t + L::ATTACKS, T::NIL);
    slug::clear_flags13(m, t);
    set_handler(m, t, L::RELEASE);
    Flow::Return
}

/// Uncounts the Slug's shot and is removed. Original:
/// `VehicleLaunch_ReleaseParent_0318d4`.
pub fn release(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    let p = parent(m, t);
    let n = m.read_u8(p + D::SHOTS).wrapping_sub(1);
    m.write_u8(p + D::SHOTS, n);
    tasks::finish(m)
}

/// Point-blank shot: no projectile comes out, only the flash at the cannon's
/// muzzle with the projectile's attack boxes. Original:
/// `VehicleLaunch_InitDrop_0318e6+$5E` (`$031944`).
pub fn point_blank(m: &mut impl Machine) -> Flow {
    m.spend(162 + 84);
    point_blank_at(m, L::OFFSETS)
}

/// Like [`point_blank`], on a slope or in the air (another table of positions).
/// Original: `VehicleLaunch_InitDrop_0318e6+$3C` (`$031922`).
pub fn point_blank_slope(m: &mut impl Machine) -> Flow {
    m.spend(172 + 84);
    point_blank_at(m, L::OFFSETS_SLOPE)
}

/// Copy of [`point_blank`] unused in the original. Original:
/// `VehicleLaunch_InitDrop_0318e6`.
pub fn point_blank_unused(m: &mut impl Machine) -> Flow {
    m.spend(256);
    point_blank_at(m, L::OFFSETS)
}

fn point_blank_at(m: &mut impl Machine, offsets: u32) -> Flow {
    let t = m.task_register();
    m.write_u32(t + L::ATTACKS, L::SHELL_ATTACKS);
    slug::clear_flags13(m, t);
    let p = parent(m, t);
    let k = u32::from(m.read_u16(p + L::SLUG_SLOPE_IDX)) * L::OFFSET_LEN;
    anim::start(m, t, L::POINT_BLANK_SCRIPT);
    // The index is used as a signed word.
    let r = offsets.wrapping_add(k as u16 as i16 as u32);
    let dx = m.read_u16(r + 4);
    add16(m, t + L::X, dx);
    let dy = m.read_u16(r + 6);
    add16(m, t + L::Y, dy);
    m.spend(96);
    sound::play(m, L::SOUND);
    let p = parent(m, t);
    let n = m.read_u8(p + D::SHOTS).wrapping_add(1);
    m.write_u8(p + D::SHOTS, n);
    slug::clear_flags13(m, t);
    set_handler(m, t, L::POINT_BLANK_LOOP);
    point_blank_loop(m)
}

/// Until the script ends or it leaves the screen; it also attacks on the last
/// frame. Original: `VehicleLaunch_InitDrop_0318e6+$B6` (`$03199C`).
pub fn point_blank_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    slug::go_if(m, t, done, L::RELEASE);
    m.spend(36);
    hits::run_attack_list(m, t);
    let out = items::out_of_view_seen(m, t, None);
    slug::go_if(m, t, out, L::RELEASE);
    m.spend(RTS);
    Flow::Return
}

/// Explosion of the projectile. Original: `$031BD0`.
pub fn explosion(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    anim::alloc_entry(m, t, L::EXPLOSION_GFX);
    anim::start(m, t, L::EXPLOSION_SCRIPT);
    m.write_u16(t + L::ATTR, L::EXPLOSION_ATTR);
    let (r, _) = rng::next(m);
    add16(m, t + L::X, (r & 0xF).wrapping_sub(8));
    set_handler(m, t, L::EXPLOSION_LOOP);
    explosion_loop(m)
}

/// Original: `$031C02`.
pub fn explosion_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(24);
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(RTS);
    Flow::Return
}

/// Trail smoke: two frames, each slightly further back. Original: `$031B78`.
pub fn smoke(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    anim::alloc_entry(m, t, L::SMOKE_GFX);
    anim::start(m, t, L::SMOKE_SCRIPT);
    m.write_u16(t + L::TRAVEL, L::SMOKE_FRAMES);
    set_handler(m, t, L::SMOKE_LOOP);
    smoke_loop(m)
}

/// Original: `$031B98`.
pub fn smoke_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60 + 16);
    let a = m.read_u16(t + L::ATTR).wrapping_sub(1);
    m.write_u16(t + L::ATTR, a);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let on = m.read_u8(t + L::ANIM_TIMER) != 0;
    if !branch(m, on) {
        m.spend(16);
        m.write_u8(t + L::ANIM_TIMER, 0xFF);
    }
    let n = m.read_u16(t + L::TRAVEL).wrapping_sub(1);
    m.write_u16(t + L::TRAVEL, n);
    if branch(m, (n as i16) > 0) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

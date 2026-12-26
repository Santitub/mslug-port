//! Turret vehicle: a base with a turret that turns towards the player, a body
//! that takes the hits and a driver. When the driver ends his climbing
//! animation, the turret follows the player and, after a while, recoils; the
//! driver flees and becomes a cannon that moves on its own firing shells. If
//! the body is destroyed, the base goes on as a leaving soldier (`$058F82`) and
//! leaves a shadow.
//!
//! The parent shares its state with the children: `+$20` (`$44` = base that
//! follows its parent, `$88` = "boss" variant), `+$21` (`$FF` = destroyed),
//! `+$34` (angle 0–31), `+$75` (driver), `+$7B` (recoil), `+$7C` (broken body)
//! and `+$7D` (cannon alive).
//! Original: `TurretCar_*` (`asm/enemies/vehicles/turret_car_props_04cbd4.s`,
//! `$04CBD4`–`$04D6EC`).

use super::{anim, boss_part, fort, hits, items, layer, manual_icons, motion, pickup, platforms, rng, slug, soldier,
            sound, spawner, tasks, tower_soldier, trig, turret};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{task as T, turret_car as L};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + L::OWNER)
}

fn add16(m: &mut impl Memory, a: u32, v: u16) {
    let x = m.read_u16(a).wrapping_add(v);
    m.write_u16(a, x);
}

fn shade_full(m: &mut impl Memory, t: u32) {
    for f in L::SHADE {
        m.write_u8(t + f, 0xFF);
    }
}

/// Faces left if angle `a` (0–31) has bit 3.
fn face_by_angle(m: &mut impl Memory, t: u32, a: u16) {
    let f = m.read_u8(t + L::FACING) | ((a as u8 >> 3) & 1);
    m.write_u8(t + L::FACING, f);
}

/// Child at `t`'s position; `last` = at the end of the list.
fn child(m: &mut impl Memory, t: u32, handler: u32, last: bool) -> u32 {
    let c = if last { tasks::spawn_last(m, handler, t).0 } else { tasks::spawn(m, handler, t) };
    anim::copy_sprite_pos(m, t, c);
    c
}

// --- Auxiliares (`$04D3CE`–`$04D6AC`) ----------------------------------------

/// The base follows its parent (offset); otherwise, follows the scene.
/// Original: `TurretCar_SyncPosIfBase_04d3ce`.
pub fn sync_pos(m: &mut impl Memory, t: u32) {
    m.spend(16);
    let base = m.read_u8(t + L::KIND) == L::KIND_BASE;
    if !branch(m, base) {
        m.spend(32);
        platforms::move_with_scene(m, t);
        return;
    }
    m.spend(96);
    let o = owner(m, t);
    let x = m.read_u16(o + L::X).wrapping_sub(L::BASE_OFFSET.0);
    m.write_u16(t + L::X, x);
    let y = m.read_u16(o + L::Y).wrapping_add(L::BASE_OFFSET.1);
    m.write_u16(t + L::Y, y);
}

/// Movement of the cannon: the base moves on ground (without losing the angle,
/// which the routine overwrites); otherwise, flies. `true` = collision.
/// Original: `TurretCar_ProbeGuided_04d3fe`.
pub fn probe_guided(m: &mut impl Machine, t: u32) -> bool {
    let r = m.regs();
    m.spend(32);
    let o = owner(m, t);
    let base = m.read_u8(o + L::KIND) == L::KIND_BASE;
    if branch(m, !base) {
        m.spend(32);
        let at = (r.d[3] as u16, r.d[4] as u16);
        return motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    }
    m.spend(64);
    let f = m.read_u8(t + L::FLAGS_13) | 1 << 6;
    m.write_u8(t + L::FLAGS_13, f);
    let a = m.read_u16(t + L::ANGLE);
    let row = r.d[4] as u16;
    let c = motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row));
    let cost = if branch(m, !c) { 4 } else { 14 };
    m.spend(cost + 40);
    branch(m, !c);
    m.spend(36);
    m.write_u16(t + L::ANGLE, a);
    c
}

/// Base no longer waiting (`+$80` = 0)? Original:
/// `TurretCar_IsBaseIdleDone_04d454`.
pub fn idle_done(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16 + 36);
    let base = m.read_u8(t + L::KIND) == L::KIND_BASE;
    if !taken(m, base, 16) {
        return false;
    }
    let done = m.read_u8(t + L::IDLE_DONE) == 0;
    !branch(m, !done)
}

/// The base frees its parent (`+$20` = 0). Original:
/// `TurretCar_ClearParent_04d474`.
pub fn release_owner(m: &mut impl Memory, t: u32) {
    m.spend(32);
    let go = m.read_u8(t + L::KIND) == L::KIND_BASE;
    if taken(m, go, 28) {
        let o = owner(m, t);
        m.write_u8(o + L::KIND, 0);
    }
}

/// Has `t`'s parent (the caller's grandparent) disappeared? Original:
/// `TurretCar_ParentOffworld_04d48a`.
pub fn parent_offworld(m: &mut impl Memory, t: u32) -> bool {
    let o = owner(m, t);
    m.spend(52 + 56);
    let gone = boss_part::parent_gone(m, o);
    branch(m, gone)
}

/// Turning step to `goal` (0–31) by the short way: 0, 1 or `$FF`. Original:
/// `TurretCar_AngleStep16_04d4b0`.
pub fn angle_step(m: &mut impl Memory, t: u32, goal: u16) -> u16 {
    let d = goal.wrapping_sub(m.read_u16(t + L::ANGLE));
    m.spend(16 + 16);
    if !taken(m, d != 0, 8) {
        return 0;
    }
    if branch(m, d & 0x10 != 0) {
        m.spend(4);
        return 0xFF;
    }
    m.spend(14);
    1
}

/// Turns one step towards `goal`.
fn turn_toward(m: &mut impl Memory, t: u32, goal: u16) {
    let d = angle_step(m, t, goal);
    let a = m.read_u16(t + L::ANGLE).wrapping_add(d) & 0x1F;
    m.write_u16(t + L::ANGLE, a);
}

/// Angle (0–31) to the nearest player (0 if there is none). Original:
/// `TurretCar_Angle16_04d4f0`.
pub fn angle16(m: &mut impl Memory, t: u32) -> u16 {
    m.spend(60);
    let a = pickup::angle_to_nearest(m, t).map_or(0, |(a, _)| u16::from(a));
    (a.wrapping_add(8) >> 3) & 0x1F
}

/// Speed from the angle at rate `+$36`. Original:
/// `TurretCar_VelFromAngle_04d502`.
pub fn vel_from_angle(m: &mut impl Memory, t: u32) {
    m.spend(92);
    let a = m.read_u16(t + L::ANGLE) << 3;
    let s = m.read_u16(t + L::SPEED) as i16;
    let (x, y) = trig::polar(m, a, s);
    m.write_u16(t + L::VEL_X, x as u16);
    m.write_u16(t + L::VEL_Y, y as u16);
}

/// Puts the angle in the history and moves with that of 16 frames ago (at half
/// rate, and with gravity if pointing down with ground above). Original:
/// `TurretCar_ShiftAngleHistory_04d51c`.
pub fn shift_history(m: &mut impl Memory, t: u32) {
    m.spend(4);
    for k in (L::HISTORY + 1..=L::HISTORY_LAST).rev() {
        m.spend(36);
        branch(m, k > L::HISTORY + 1);
        let v = m.read_u8(t + k - 1);
        m.write_u8(t + k, v);
    }
    let a = m.read_u16(t + L::ANGLE);
    m.write_u8(t + L::HISTORY, a as u8);
    let old = m.read_u8(t + L::HISTORY_LAST);
    let mut s = m.read_u16(t + L::SPEED) as i16;
    m.spend(84);
    let under = ground_above(m, t);
    if taken(m, under, 16) && taken(m, old & 0x10 != 0, 8) {
        s >>= 1;
    }
    m.spend(68 + 16);
    taken(m, old & 0x10 != 0, 12);
    let (x, y) = trig::polar(m, u16::from(old & 0x1F) << 3, s);
    m.write_u16(t + L::VEL_X, x as u16);
    m.write_u16(t + L::VEL_Y, y as u16);
    m.write_u16(t + L::ACC_Y, if old & 0x10 != 0 { L::CANNON_GRAVITY } else { 0 });
}

/// Random number 0–15. Original: `TurretCar_Rnd16_04d57e`.
pub fn rnd16(m: &mut impl Memory) -> u16 {
    m.spend(36);
    rng::below(m, 0x10).0
}

/// Angle to the player, mirrored (for the sprite index). Original:
/// `TurretCar_AngleToTargetMirror_04d58a`.
pub fn mirror_angle(m: &mut impl Memory, t: u32) -> u16 {
    m.spend(44 + 24);
    let a = pickup::angle_to_nearest(m, t).map_or(0, |(a, _)| u16::from(a));
    let mut d = a.wrapping_add(8) >> 3;
    if taken(m, d & 0x10 == 0, 16) {
        d = d.wrapping_neg();
    }
    d & 0x1F
}

/// Original: `TurretCar_OffworldA_04d5ac`.
pub fn offworld_a(m: &mut impl Memory, t: u32) -> bool {
    m.spend(36 + 36);
    let out = items::out_of_view(m, t, Some(L::OFFWORLD_A));
    branch(m, !out);
    out
}

/// Original: `TurretCar_OffworldB_04d5c8`.
pub fn offworld_b(m: &mut impl Memory, t: u32) -> bool {
    m.spend(36 + 36);
    let out = items::out_of_view_seen(m, t, Some(L::OFFWORLD_B));
    branch(m, !out);
    out
}

/// Copies the parent's angle. Original: `TurretCar_CopyParentAngle_04d5e4`.
pub fn copy_angle(m: &mut impl Memory, t: u32) {
    m.spend(52);
    let a = { let o = owner(m, t); m.read_u16(o + L::ANGLE) };
    m.write_u16(t + L::ANGLE, a);
}

/// Adds to `to` the offset from table `table` by `t`'s angle.
fn add_offset(m: &mut impl Memory, t: u32, to: u32, table: u32) {
    m.spend(118);
    let k = u32::from(m.read_u16(t + L::ANGLE) & 0x1F) * 4;
    let dx = m.read_u16(table + k);
    add16(m, to + L::X, dx);
    let dy = m.read_u16(table + k + 2);
    add16(m, to + L::Y, dy);
}

/// Muzzle of the cannon for shell `shell`. Original:
/// `TurretCar_AddMuzzleOffset_04d5f0`.
pub fn muzzle(m: &mut impl Memory, t: u32, shell: u32) {
    add_offset(m, t, shell, L::MUZZLE);
}

/// Sprite index by angle. Original: `TurretCar_SpriteIdxByAngle_04d612`.
pub fn sprite_by_angle(m: &mut impl Memory, a: u16) -> u16 {
    m.spend(66);
    m.read_u16(L::SPRITE_BY_ANGLE + u32::from(a & 0x1F) * 2)
}

/// Original: `TurretCar_AddOffsetA_04d624`.
pub fn offset_a(m: &mut impl Memory, t: u32) {
    add_offset(m, t, t, L::OFFSET_A);
}

/// Original: `TurretCar_AddOffsetB_04d646`.
pub fn offset_b(m: &mut impl Memory, t: u32) {
    add_offset(m, t, t, L::OFFSET_B);
}

/// Is there ground in the 48 pixels above (every 8)? Original:
/// `TurretCar_GroundProbeUp_04d668` (C = yes).
pub fn ground_above(m: &mut impl Memory, t: u32) -> bool {
    m.spend(48);
    let x = m.read_u16(t + L::X);
    let mut y = m.read_u16(t + L::Y);
    for _ in 0..L::PROBE_STEPS {
        m.spend(16 + 64);
        branch(m, false);
        y = y.wrapping_sub(L::PROBE_STEP);
        let floor = turret::kind_at(m, t, x, y) == L::TILE_FLOOR;
        if !branch(m, !floor) {
            m.spend(56);
            return true;
        }
    }
    m.spend(16 + 56);
    branch(m, true);
    false
}

/// Avoids angles `$11` and `$1F`. Original: `TurretCar_ClampAngle_04d6ac`.
pub fn clamp_angle(m: &mut impl Memory, t: u32) {
    m.spend(16 + 16);
    let a = m.read_u16(t + L::ANGLE);
    if taken(m, a == 0x11, 16) {
        add16(m, t + L::ANGLE, 2);
        return;
    }
    m.spend(16);
    if taken(m, a == 0x1F, 16) {
        add16(m, t + L::ANGLE, 0xFFFE);
    }
}

// --- Parent --------------------------------------------------------------------

/// Setup with the base following its parent. Original:
/// `TurretCar_Spawn_04cbd4`.
pub fn spawn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(46);
    m.write_u8(t + L::KIND, L::KIND_BASE);
    m.write_u8(t + L::IDLE_DONE, 0xFF);
    m.write_u8(t + L::FAST, 1);
    start(m)
}

/// Second entry: follows the scene and starts on passing X `$140`. Original:
/// `TurretCar_Spawn_04cbd4+$16`.
pub fn spawn_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = m.read_u16(t + L::X) as i16 > L::SPAWN_X as i16;
    if branch(m, go) {
        return start(m);
    }
    m.spend(16);
    Flow::Return
}

/// `.L04cbfc`: graphics, state and the body.
fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(168);
    anim::alloc_entry(m, t, L::GFX);
    shade_full(m, t);
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    m.write_u8(t + L::CANNON, 0xFF);
    m.write_u8(t + L::BODY_DEAD, 0);
    m.write_u8(t + L::WRECKED, 0);
    m.write_u16(t + L::ANGLE, 0);
    manual_icons::stop_motion(m, t);
    child(m, t, L::BODY, false);
    idle(m)
}

/// Turns to one side and waits for the driver to climb up. Original:
/// `TurretCar_Idle_04cc46`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24 + 112);
    let far = m.read_u16(t + L::ANGLE) & 8 != 0;
    let a = if branch(m, far) { L::IDLE_ANGLES.0 } else { L::IDLE_ANGLES.1 };
    if !far {
        m.spend(4);
    }
    m.write_u16(t + L::TARGET_ANGLE, a);
    m.write_u8(t + L::RECOIL, 0);
    m.write_u8(t + L::DRIVER, 0);
    m.write_u16(t + L::TIMER, 0);
    anim::start(m, t, L::IDLE_SCRIPT);
    set_handler(m, t, L::IDLE_LOOP);
    idle_loop(m)
}

/// Time to turn this frame? (every 8, or every 2 if fast). Counts from the
/// branch by rate.
fn turn_tick(m: &mut impl Memory, t: u32) -> bool {
    let fast = m.read_u8(t + L::FAST) != 0;
    let mask = if taken(m, fast, 4) { L::STEP_MASK.1 } else { L::STEP_MASK.0 };
    let n = m.read_u16(t + L::TIMER).wrapping_add(1) & mask;
    m.write_u16(t + L::TIMER, n);
    m.spend(12);
    !branch(m, n != 0)
}

/// If the body has destroyed it, goes on as a leaving soldier and leaves the
/// shadow (without leaving the frame: the rest of the loop goes on).
fn check_wrecked(m: &mut impl Memory, t: u32) {
    let whole = m.read_u8(t + L::WRECKED) != 0xFF;
    if branch(m, whole) {
        return;
    }
    m.spend(16 + 128);
    let go = m.read_u8(t + L::KIND) == L::KIND_BOSS;
    if taken(m, go, 28) {
        let o = owner(m, t);
        let n = m.read_u8(o + L::WRECKED).wrapping_add(1);
        m.write_u8(o + L::WRECKED, n);
    }
    m.write_u8(t + L::BODY_DEAD, 0xFF);
    set_handler(m, t, L::WRECK_HANDLER);
    child(m, t, L::WRECK_SHADOW, false);
    offset_b(m, t);
    release_owner(m, t);
}

/// Common end: if no longer waiting or out of view, ends.
fn tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16);
    let mut out = idle_done(m, t);
    if !branch(m, out) {
        m.spend(16);
        out = offworld_a(m, t);
        branch(m, !out);
    }
    if out {
        m.spend(36);
        m.write_u8(t + L::BODY_DEAD, 0xFF);
        release_owner(m, t);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Original: `TurretCar_Idle_04cc46+$3C`.
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    sync_pos(m, t);
    if turn_tick(m, t) {
        m.spend(68);
        let goal = m.read_u16(t + L::TARGET_ANGLE);
        turn_toward(m, t, goal);
    }
    m.spend(32);
    anim::step(m, t);
    check_wrecked(m, t);
    m.spend(24);
    let there = m.read_u16(t + L::TARGET_ANGLE) == m.read_u16(t + L::ANGLE);
    if taken(m, there, 16) {
        let driver = m.read_u8(t + L::DRIVER);
        if !branch(m, driver != 0xFF) {
            m.spend(38);
        } else {
            m.spend(16);
            branch(m, driver == 0x80);
        }
        match driver {
            0xFF => set_handler(m, t, L::TRACK),
            0x80 => {}
            _ => {
                m.spend(140);
                anim::start(m, t, L::DRIVE_SCRIPT);
                let a = m.read_u16(t + L::ANGLE);
                face_by_angle(m, t, a);
                child(m, t, L::DRIVER_TASK, true);
                m.write_u8(t + L::DRIVER, 0x80);
            }
        }
    }
    tail(m, t)
}

/// Follows the player with the turret and, when the time runs out with the
/// cannon ready, recoils. Original: `TurretCar_Track_04cd80`.
pub fn track(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    let n = soldier::by_difficulty(m, t, L::FIRE_TABLE);
    m.write_u16(t + L::FIRE_TIMER, n);
    set_handler(m, t, L::TRACK_LOOP);
    track_loop(m)
}

/// Original: `TurretCar_Track_04cd80+$16`.
pub fn track_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    sync_pos(m, t);
    if turn_tick(m, t) {
        m.spend(88);
        let a = mirror_angle(m, t);
        let goal = sprite_by_angle(m, a);
        turn_toward(m, t, goal);
    }
    m.spend(32);
    anim::step(m, t);
    check_wrecked(m, t);
    m.spend(16);
    let go = m.read_u8(t + L::CANNON) == 0xFF;
    if taken(m, go, 12) {
        add16(m, t + L::FIRE_TIMER, 0xFFFF);
        let go = m.read_u16(t + L::FIRE_TIMER) == 0;
        if taken(m, go, 52) {
            m.write_u8(t + L::CANNON, 0);
            m.write_u8(t + L::RECOIL, 0xFF);
            set_handler(m, t, L::RECOIL_STATE);
        }
    }
    tail(m, t)
}

/// Recoil of 50 frames. Original: `TurretCar_Recoil_04ce62`.
pub fn recoil(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(132);
    m.write_u8(t + L::RECOIL, 0);
    let a = m.read_u16(t + L::ANGLE);
    face_by_angle(m, t, a);
    m.write_u16(t + L::RECOIL_TIME, L::RECOIL_FRAMES);
    anim::start(m, t, L::RECOIL_SCRIPT);
    set_handler(m, t, L::RECOIL_LOOP);
    recoil_loop(m)
}

/// Original: `TurretCar_Recoil_04ce62+$2C` (draws offset and goes back to the
/// previous position).
pub fn recoil_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    sync_pos(m, t);
    let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    offset_b(m, t);
    anim::step(m, t);
    add16(m, t + L::RECOIL_TIME, 0xFFFF);
    let go = m.read_u16(t + L::RECOIL_TIME) == 0;
    if taken(m, go, 40) {
        m.write_u8(t + L::FACING, 0);
        set_handler(m, t, L::IDLE);
    }
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    m.spend(60);
    check_wrecked(m, t);
    tail(m, t)
}

// --- Body ---------------------------------------------------------------------

/// Body: takes the hits. Original: `TurretCar_Body_04cf2e`.
pub fn body(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(200);
    anim::alloc_entry(m, t, L::BODY_GFX);
    shade_full(m, t);
    m.write_u16(t + L::HP, L::BODY_HP);
    let hp = soldier::by_difficulty(m, t, L::BODY_HP_TABLE);
    m.write_u16(t + L::HP, hp);
    manual_icons::stop_motion(m, t);
    copy_angle(m, t);
    anim::start(m, t, L::BODY_SCRIPT);
    set_handler(m, t, L::BODY_LOOP);
    body_loop(m)
}

/// Original: `TurretCar_Body_04cf2e+$48`.
pub fn body_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(124);
    let o = owner(m, t);
    for f in [L::X, L::Y, L::ATTR] {
        let v = m.read_u16(o + f);
        m.write_u16(t + f, v);
    }
    copy_angle(m, t);
    let go = m.read_u8(o + L::RECOIL) == 0xFF;
    if taken(m, go, 36) {
        anim::start(m, t, L::BODY_RECOIL_SCRIPT);
    }
    m.spend(48);
    anim::step(m, t);
    // If the base has lost its parent, the original jumps to the hit flash
    // without checking whether it was hit.
    let base = m.read_u8(o + L::KIND) == L::KIND_BASE;
    let flash = taken(m, base, 16) && {
        let gone = parent_offworld(m, t);
        branch(m, gone)
    };
    if !flash {
        m.spend(32);
        let dead = m.read_u8(o + L::BODY_DEAD) == 0xFF;
        if branch(m, dead) {
            m.spend(8);
            return tasks::finish(m);
        }
    }
    let hit = flash || {
        m.spend(16);
        let hit = fort::hit_side(m, t).is_some();
        !branch(m, !hit)
    };
    if hit {
        m.spend(52);
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        let f = m.read_u8(t + L::FLAGS_13) & !(1 << 3);
        m.write_u8(t + L::FLAGS_13, f);
    }
    m.spend(16);
    let dead = fort::dead(m, t);
    if branch(m, !dead) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(152);
    sound::play(m, L::BODY_DEATH_SOUND);
    m.write_u8(o + L::WRECKED, 0xFF);
    for d in L::BODY_DEBRIS {
        spawner::install(m, t, d);
    }
    let boss = m.read_u8(o + L::KIND) == L::KIND_BOSS;
    if taken(m, boss, 36) {
        layer::blit(m, L::BOSS_BLIT);
    }
    m.spend(8);
    tasks::finish(m)
}

// --- Driver and cannon -------------------------------------------------------

/// Ends if the parent's body is broken.
fn driver_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(32);
    let o = owner(m, t);
    let dead = m.read_u8(o + L::BODY_DEAD) == 0xFF;
    if taken(m, dead, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Driver: climbs up and tells the parent. Original: `TurretCar_Driver_04d048`.
pub fn driver(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(284);
    anim::alloc_entry(m, t, L::DRIVER_GFX);
    let a = { let o = owner(m, t); m.read_u16(o + L::ANGLE) };
    face_by_angle(m, t, a);
    shade_full(m, t);
    let hp = soldier::by_difficulty(m, t, L::DRIVER_HP);
    m.write_u16(t + L::HP, hp);
    m.write_u32(t + L::ATTACKS, L::DRIVER_ATTACKS);
    slug::clear_flags13(m, t);
    manual_icons::stop_motion(m, t);
    anim::start(m, t, L::DRIVER_SCRIPT);
    set_handler(m, t, L::DRIVER_LOOP);
    driver_loop(m)
}

/// Original: `TurretCar_Driver_04d048+$60`.
pub fn driver_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    tower_soldier::copy_owner_pos(m, t);
    copy_angle(m, t);
    let go = anim::step(m, t);
    if taken(m, go, 56) {
        let o = owner(m, t);
        m.write_u8(o + L::DRIVER, 0xFF);
        set_handler(m, t, L::PANIC);
    }
    driver_tail(m, t)
}

/// Waits nervously until the parent recoils. Original:
/// `TurretCar_DriverPanic_04d0e2`.
pub fn panic(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    m.write_u8(t + L::FACING, 0);
    m.write_u16(t + L::TIMER, L::PANIC_TIME);
    anim::start(m, t, L::PANIC_SCRIPT);
    set_handler(m, t, L::PANIC_LOOP);
    panic_loop(m)
}

/// Original: `TurretCar_DriverPanic_04d0e2+$1E`.
pub fn panic_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    tower_soldier::copy_owner_pos(m, t);
    copy_angle(m, t);
    anim::step(m, t);
    let o = owner(m, t);
    let go = m.read_u8(o + L::RECOIL) == 0xFF;
    when(m, t, go, L::FLEE);
    driver_tail(m, t)
}

/// Flees and becomes the cannon. Original: `TurretCar_DriverFlee_04d13a`.
pub fn flee(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    sound::play(m, L::FLEE_SOUND);
    anim::start(m, t, L::FLEE_SCRIPT);
    set_handler(m, t, L::FLEE_LOOP);
    flee_loop(m)
}

/// Original: `TurretCar_DriverFlee_04d13a+$1C`.
pub fn flee_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    tower_soldier::copy_owner_pos(m, t);
    copy_angle(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::CANNON_TASK);
    driver_tail(m, t)
}

/// Mobile cannon: moves with the angle of 16 frames ago, aims at the player and
/// fires every 8; bursts on taking damage or after 600 frames. Original:
/// `TurretCar_Cannon_04d186`.
pub fn cannon(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(168 + 44);
    offset_a(m, t);
    add16(m, t + L::ATTR, 2);
    m.write_u8(t + L::LOW, 0);
    m.write_u16(t + L::TIMER, 0xFFFF);
    let s = soldier::by_difficulty(m, t, L::CANNON_SPEED);
    m.write_u16(t + L::SPEED, s);
    copy_angle(m, t);
    anim::start(m, t, L::CANNON_SCRIPT);
    // The original fills `+$97`…`+$89`; `+$88` stays as it was.
    let a = m.read_u16(t + L::ANGLE) as u8;
    for k in L::HISTORY + 1..=L::HISTORY_LAST {
        m.spend(26);
        branch(m, k < L::HISTORY_LAST);
        m.write_u8(t + k, a);
    }
    clamp_angle(m, t);
    set_handler(m, t, L::CANNON_LOOP);
    cannon_loop(m)
}

/// Original: `TurretCar_Cannon_04d186+$52`.
pub fn cannon_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    add16(m, t + L::TIMER, 1);
    let n = m.read_u16(t + L::TIMER);
    let mut goal = m.read_u16(t + L::TARGET_ANGLE);
    let old = branch(m, n as i16 > L::CANNON_LIFE as i16);
    if !old {
        m.spend(20);
    }
    let aim = if old {
        true
    } else if !branch(m, n & 0xF != 0) {
        m.spend(32 + 16 + 12);
        goal = angle16(m, t);
        let high = m.read_u8(t + L::LOW) != 0xFF;
        if taken(m, high, 32) {
            goal = rnd16(m);
            let low = m.read_u16(t + L::Y) as i16 >= L::CANNON_LOW_Y as i16;
            if taken(m, low, 12) {
                m.write_u8(t + L::LOW, 0xFF);
            }
        }
        let under = ground_above(m, t);
        if taken(m, under, 4) {
            goal = L::CANNON_UP_ANGLE;
        }
        m.write_u16(t + L::TARGET_ANGLE, goal);
        true
    } else {
        false
    };
    if aim {
        m.spend(44);
        let d = angle_step(m, t, goal) | 1;
        if taken(m, n & 0x1F == 0, 12) {
            m.write_u16(t + L::TURN, d);
        }
    }
    m.spend(20);
    if taken(m, n & 3 == 0, 52) {
        let d = m.read_u16(t + L::TURN);
        let a = m.read_u16(t + L::ANGLE).wrapping_add(d) & 0x1F;
        m.write_u16(t + L::ANGLE, a);
    }
    shift_history(m, t);
    m.spend(32);
    let hit = probe_guided(m, t);
    if branch(m, hit) {
        return cannon_blast(m, t);
    }
    anim::step(m, t);
    m.spend(36);
    if taken(m, n & 7 == 0, 16 + 48) {
        let down = m.read_u16(t + L::ANGLE) as i16 <= 0x10;
        let s = if !branch(m, !down) {
            m.spend(58);
            child(m, t, L::SHELL, false)
        } else {
            m.spend(60);
            let s = child(m, t, L::SHELL, true);
            add16(m, s + L::ATTR, 0xFFFF);
            s
        };
        muzzle(m, t, s);
        let a = u16::from(m.read_u8(t + L::HISTORY_LAST) & 0x1F);
        m.write_u16(s + L::ANGLE, a);
    }
    hits::run_attack_list(m, t);
    m.spend(32);
    let struck = m.read_u8(t + L::FLAGS_13) & 1 << 1 != 0;
    if branch(m, struck) {
        return cannon_blast(m, t);
    }
    m.spend(16);
    let go = fort::hit_side(m, t).is_some();
    if taken(m, go, 52) {
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        let f = m.read_u8(t + L::FLAGS_13) & !(1 << 3);
        m.write_u8(t + L::FLAGS_13, f);
    }
    m.spend(16);
    let dead = fort::dead(m, t);
    if !branch(m, !dead) {
        return cannon_blast(m, t);
    }
    m.spend(16);
    let out = offworld_b(m, t);
    if !branch(m, !out) {
        return cannon_gone(m, t);
    }
    m.spend(16);
    Flow::Return
}

/// `.L04d2f4`: explosion, debris and sound.
fn cannon_blast(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(130);
    let c = child(m, t, L::BLAST, false);
    m.write_u16(c + L::ATTR, L::BLAST_ATTR);
    spawner::install(m, t, L::BLAST_DEBRIS);
    sound::play(m, L::BLAST_SOUND);
    cannon_gone(m, t)
}

/// `.L04d32e`: the parent has its cannon free again.
fn cannon_gone(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(36);
    let o = owner(m, t);
    m.write_u8(o + L::CANNON, 0xFF);
    tasks::finish(m)
}

/// Shell of the cannon. Original: `TurretCar_Shell_04d340`.
pub fn shell(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(156);
    anim::start(m, t, L::SHELL_SCRIPT);
    m.write_u32(t + L::SHELL_BOX, L::SHELL_VIEW);
    anim::alloc_entry(m, t, L::SHELL_GFX);
    shade_full(m, t);
    m.write_u16(t + L::SPEED, L::SHELL_SPEED);
    // `d0` (0 or 1) is negated if even: the deviation is 0 or +1.
    let mut d = rng::below(m, 2).0;
    if taken(m, d & 1 == 0, 4) {
        d = d.wrapping_neg();
    }
    let a = m.read_u16(t + L::ANGLE).wrapping_add(d) & 0x1F;
    m.write_u16(t + L::ANGLE, a);
    vel_from_angle(m, t);
    let b = m.read_u32(t + L::SHELL_BOX);
    m.spend(76);
    let out = items::out_of_view_seen(m, t, Some(b));
    if branch(m, out) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(28);
    set_handler(m, t, L::SHELL_LOOP);
    shell_loop(m)
}

/// Original: `TurretCar_Shell_04d340+$68`.
pub fn shell_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    let done = anim::step(m, t);
    if branch(m, done) {
        m.spend(8);
        return tasks::finish(m);
    }
    let b = m.read_u32(t + L::SHELL_BOX);
    m.spend(32);
    let go = items::out_of_view_seen(m, t, Some(b));
    if taken(m, go, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

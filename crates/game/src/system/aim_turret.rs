//! Aiming turret (template `$8E`, mission 1): a body that flies to a watching
//! height above the player nearest in X and then orbits up and down, firing
//! bursts of projectiles (with their casings) according to the difficulty. It
//! carries a cannon as a child task. When killed it falls smoking and crashes
//! (or, with `PARAM_GATE` = $FF, flies off to the right); if the scroll moves
//! too far or its time runs out, it retreats downwards. Original: `AimTurret_*`
//! (`$060E62`–`$0619BE`, `asm/props/late_props_turrets_05e000.s`).

use super::{anim, banner, fort, hits, items, manual_icons, motion, parachute, pickup, platforms, slug, soldier, sound, spawner, sprite, tasks, trig};
use crate::cycles::branch;
use crate::layout::{aim_turret as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn add16(m: &mut impl Memory, a: u32, v: u16) {
    let x = m.read_u16(a);
    m.write_u16(a, x.wrapping_add(v));
}

fn sub16(m: &mut impl Memory, a: u32, v: u16) {
    let x = m.read_u16(a);
    m.write_u16(a, x.wrapping_sub(v));
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

fn facing_left(m: &mut impl Memory, t: u32) -> bool {
    m.read_u8(t + L::FACING) & L::FACING_LEFT != 0
}

/// Movement step with collision, ignoring the result (`$027CEE`).
fn probe_move(m: &mut impl Memory, t: u32, at: (u16, u16)) {
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
}

/// `d3`/`d4` on entry in the original (for [`probe_move`]).
fn entry_at(m: &mut impl Machine) -> (u16, u16) {
    let r = m.regs();
    (r.d[3] as u16, r.d[4] as u16)
}

/// The `d4` left by `Atan2_Angle256_05e018`: $FF if the first leg (in bytes)
/// minus the second is negative, otherwise 0.
fn atan2_d4(dx: u16, dy: u16) -> u16 {
    let x = (dx as i16) >> 1;
    let y = (dy as i16) >> 1;
    let a = (x as u8) ^ if x < 0 { 0xFF } else { 0 };
    let b = (y as u8) ^ if y < 0 { 0xFF } else { 0 };
    if a.wrapping_sub(b) & 0x80 != 0 { 0xFF } else { 0 }
}

fn target(m: &mut impl Memory, t: u32) -> ((u16, u16), (u16, u16)) {
    let pos = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    let tgt = (m.read_u16(t + L::TARGET_X), m.read_u16(t + L::TARGET_Y));
    (pos, tgt)
}

/// Watching height (`$100` + `$10` × `PARAM_HEIGHT`) and X of the nearest
/// active player. Original: `AimTurret_Acquire_06179e`.
pub fn acquire(m: &mut impl Memory, t: u32) {
    let h = u16::from(m.read_u8(t + L::PARAM_HEIGHT) & 0xF);
    m.spend(24 + u32::from(h) * (8 + 8 + 22) + 8 + 10 + 28);
    m.write_u16(t + L::TARGET_Y, L::HEIGHT_BASE + L::HEIGHT_STEP * h);
    let near = pickup::nearest_player_x(m, t);
    branch(m, near.is_none());
    m.spend(16);
    if let Some(p) = near {
        m.spend(24);
        let x = m.read_u16(p + L::X);
        m.write_u16(t + L::TARGET_X, x);
    }
}

/// Accelerates towards the target (angle with its `SPREAD`, force by distance)
/// and moves. `low`: the falling variant (more force in X and always
/// downwards). Original: `AimTurret_AimAtPlayer_06164c` /
/// `AimTurret_AimAtPlayerB_0616ca`.
pub fn aim(m: &mut impl Memory, t: u32, low: bool) {
    m.spend(120 + if low { 250 } else { 246 });
    let ((x, y), (tx, ty)) = target(m, t);
    let dx = ((tx.wrapping_sub(x) as i16) >> 1) as u16;
    let dy = ((ty.wrapping_sub(y) as i16) >> 1) as u16;
    let a = banner::atan2(m, dx, dy);
    let d4 = atan2_d4(dx, dy);
    let mut spread = u16::from(m.read_u8(t + L::SPREAD)) & L::SPREAD_MASK;
    let left = facing_left(m, t);
    if !branch(m, !left) {
        m.spend(4);
        spread = spread.wrapping_neg();
    }
    let angle = u16::from(a).wrapping_add(spread) & 0xFF;
    m.write_u16(t + L::ANGLE, angle);
    let shift = if low { 4 } else { 3 };
    m.spend(banner::distance_cycles((x, y), (tx, ty)));
    let r = banner::distance((x, y), (tx, ty)).wrapping_shl(shift);
    let (px, py) = trig::polar(m, angle, r as i16);
    let vx = m.read_u16(t + L::VEL_X);
    let vy = m.read_u16(t + L::VEL_Y);
    let ax = ((px as u16).wrapping_sub(vx) as i16) >> shift;
    let ay = ((py as u16).wrapping_sub(vy) as i16) >> 4;
    m.write_u16(t + L::ACC_X, ax as u16);
    m.write_u16(t + L::ACC_Y, if low { L::FALL_ACC_Y } else { ay as u16 });
    probe_move(m, t, (ty, d4));
}

/// Orbit: the angle turns and the vertical speed follows its sine (radius
/// `$40`). Original: `AimTurret_SinCos40_06161e`.
pub fn orbit_step(m: &mut impl Memory, t: u32, at: (u16, u16)) {
    m.spend(128);
    let a = m.read_u16(t + L::ANGLE).wrapping_sub(L::ORBIT_STEP) & 0xFF;
    m.write_u16(t + L::ANGLE, a);
    let (_, vy) = trig::polar(m, a, L::ORBIT_RADIUS);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::VEL_Y, vy as u16);
    probe_move(m, t, at);
}

/// Original: `AimTurret_StepAngle_06174a` (8) / `AimTurret_StepAngleB_061774`
/// ($10).
pub fn near(m: &mut impl Memory, t: u32, limit: i16) -> bool {
    let (pos, tgt) = target(m, t);
    m.spend(72 + banner::distance_cycles(pos, tgt));
    let far = branch(m, banner::distance(pos, tgt) as i16 > limit);
    m.spend(36);
    !far
}

/// Pose (0–6) from the horizontal speed and the mirroring. Original:
/// `AimTurret_Anim_0617d2`.
pub fn update_pose(m: &mut impl Memory, t: u32) {
    let v = m.read_u16(t + L::VEL_X) as i16;
    let k = L::POSE_THRESHOLDS.iter().filter(|&&th| v >= th).count() as u8;
    let left = facing_left(m, t);
    m.spend(28);
    branch(m, !left);
    // One comparison per threshold, until the first one not reached.
    m.spend(u32::from(k) * (8 + 10) + if k < L::LAST_POSE { 8 + 8 } else { 0 } + 28);
    let pose = if left { L::LAST_POSE - k } else { k };
    m.write_u8(t + L::AIM, pose);
}

fn pose(m: &mut impl Memory, t: u32) -> u32 {
    let p = m.read_u8(t + L::AIM);
    if branch(m, p <= L::LAST_POSE) {
        return u32::from(p);
    }
    m.spend(4);
    0
}

/// Body script for its pose (if any). Original: `AimTurret_Cooldown_0614b6`.
pub fn body_script(m: &mut impl Memory, t: u32) {
    m.spend(24 + 38 + 16);
    let p = pose(m, t);
    let s = m.read_u32(L::POSE_SCRIPTS + p * 4);
    if !branch(m, s == 0xFFFF_FFFF) {
        m.spend(16);
        anim::start(m, t, s);
    }
}

/// Hit this frame and not in the previous one? (the two `btst` of `$0615D2` and
/// `$0615F6`, with the palette write and `rts` that follow).
fn just_hit(m: &mut impl Memory, h: u8) -> bool {
    m.spend(16 + 36);
    if branch(m, h & 1 == 0) {
        return false;
    }
    m.spend(16);
    !branch(m, h & 2 != 0)
}

/// Alternates the two palettes every two frames and uses the flash one when
/// just hit. Original: `AimTurret_HitCheck_061580`.
pub fn flash(m: &mut impl Memory, t: u32) {
    m.spend(32 + 48);
    let k = m.read_u8(t + L::FLASH_TICK).wrapping_add(1);
    m.write_u8(t + L::FLASH_TICK, k);
    if !branch(m, k != 2) {
        m.spend(68);
        let b = m.read_u16(t + L::PAL_B);
        let a = m.read_u16(t + L::PAL_A);
        m.write_u16(t + L::PAL_B, a);
        m.write_u16(t + L::PAL_A, b);
        m.write_u16(t + L::PAL, b);
        m.write_u8(t + L::FLASH_TICK, 0);
    }
    let h = m.read_u8(t + L::HIT_HISTORY) << 1;
    m.write_u8(t + L::HIT_HISTORY, h);
    let hit = fort::hit_side(m, t).is_some();
    if !branch(m, !hit) {
        m.spend(52);
        m.write_u8(t + L::HIT_HISTORY, h | 1);
        let f = m.read_u8(t + L::FLAGS2);
        m.write_u8(t + L::FLAGS2, f & !L::HIT);
        sound::play(m, L::SND_HIT);
    }
    let h = m.read_u8(t + L::HIT_HISTORY);
    let src = if just_hit(m, h) { L::PAL_FLASH } else { L::PAL_A };
    let p = m.read_u16(t + src);
    m.write_u16(t + L::PAL, p);
}

/// Cannon palette: B if its body has just been hit. Original:
/// `AimTurret_GunOffset_0615f6`.
pub fn gun_palette(m: &mut impl Memory, t: u32) {
    m.spend(16);
    let o = owner(m, t);
    let h = m.read_u8(o + L::HIT_HISTORY);
    let src = if just_hit(m, h) { L::PAL_B } else { L::PAL_A };
    let p = m.read_u16(t + src);
    m.write_u16(t + L::PAL, p);
}

/// The cannon's own script (table by body pose: graphic and wait per frame, −1
/// = back to the start) and its drawing. Original:
/// `AimTurret_AnimScript_0614e6`.
pub fn gun_draw(m: &mut impl Memory, t: u32) {
    m.spend(40 + 92 + 178);
    let o = owner(m, t);
    let p = pose(m, o);
    let script = m.read_u32(L::GUN_SCRIPTS + p * 4);
    m.write_u32(t + L::SCRIPT, script);
    let w = m.read_u8(t + L::WAIT).wrapping_sub(1);
    m.write_u8(t + L::WAIT, w);
    if !branch(m, w as i8 > 0) {
        m.spend(86 + 46);
        let f = m.read_u8(t + L::FRAME).wrapping_add(1);
        m.write_u8(t + L::FRAME, f);
        let end = m.read_u32(script + u32::from(f) * L::FRAME_LEN) == L::FRAME_END;
        if !branch(m, !end) {
            m.spend(12);
            m.write_u8(t + L::FRAME, 0);
        }
        let f = u32::from(m.read_u8(t + L::FRAME));
        let wait = m.read_u8(script + f * L::FRAME_LEN + L::FRAME_WAIT);
        m.write_u8(t + L::WAIT, wait);
    }
    let f = u32::from(m.read_u8(t + L::FRAME));
    let gfx = m.read_u32(script + f * L::FRAME_LEN);
    let req = sprite::Request {
        pos: m.read_u32(t + L::X),
        key: m.read_u16(t + L::ATTR),
        palette: m.read_u16(t + L::PAL),
        shrink_v: m.read_u8(t + L::SHRINK_V),
        shrink_h: m.read_u8(t + L::SHRINK_H),
        flip: m.read_u8(t + L::FACING) & 3,
        gfx,
    };
    sprite::dispatch(m, t, req, false);
}

/// Fire control: waits between bursts; when one starts, takes the delay between
/// shots and the number of shots for the difficulty; fires a pair (projectile
/// and casing) each time the delay runs out. Original:
/// `AimTurret_RngDifficulty_0618b0` (with `AimTurret_Rts_061946` and
/// `AimTurret_RtsB_06194c`).
pub fn fire_control(m: &mut impl Memory, t: u32) {
    m.spend(16);
    let bw = m.read_u16(t + L::BURST_WAIT);
    if branch(m, bw as i16 > 0) {
        m.spend(28);
        m.write_u16(t + L::BURST_WAIT, bw - 1);
        return;
    }
    let new = m.read_u8(t + L::SHOTS) == L::SHOTS_NEW;
    m.spend(16);
    if !branch(m, !new) {
        m.spend(96);
        let w = soldier::by_difficulty(m, t, L::T_SHOT_WAIT);
        m.write_u8(t + L::SHOT_WAIT, w as u8);
        let n = soldier::by_difficulty(m, t, L::T_SHOTS);
        m.write_u8(t + L::SHOTS, n as u8);
    }
    let sw = m.read_u8(t + L::SHOT_WAIT);
    m.spend(16);
    if branch(m, sw as i8 > 0) {
        m.spend(28);
        m.write_u8(t + L::SHOT_WAIT, sw.wrapping_sub(1));
        return;
    }
    let shots = m.read_u8(t + L::SHOTS);
    m.spend(16);
    if branch(m, shots != 0) {
        spawn_pair(m, t);
        return;
    }
    m.spend(76);
    m.write_u8(t + L::SHOTS, L::SHOTS_NEW);
    let w = soldier::by_difficulty(m, t, L::T_BURST_WAIT);
    m.write_u16(t + L::BURST_WAIT, w);
}

/// One shot: projectile and casing, and the delay until the next. Original:
/// `AimTurret_SpawnPair_061910`.
pub fn spawn_pair(m: &mut impl Memory, t: u32) {
    m.spend(172);
    for h in [L::SHELL, L::BARREL] {
        let c = tasks::spawn(m, h, t);
        anim::copy_sprite_pos(m, t, c);
    }
    let w = soldier::by_difficulty(m, t, L::T_SHOT_WAIT);
    m.write_u8(t + L::SHOT_WAIT, w as u8);
    let n = m.read_u8(t + L::SHOTS).wrapping_sub(1);
    m.write_u8(t + L::SHOTS, n);
}

/// Retreat gate: time (`PARAM_GATE` × 64), allowed scroll distance
/// (`PARAM_DIST` × 16) and starting camera. Original:
/// `AimTurret_ScrollGate_061952`.
pub fn gate_start(m: &mut impl Memory, t: u32) {
    m.spend(148);
    let g = (u16::from(m.read_u8(t + L::PARAM_GATE)) << 6) & 0x7FFF;
    m.write_u16(t + L::GATE_TIMER, g);
    let d = u16::from(m.read_u8(t + L::PARAM_DIST)) << 4;
    m.write_u16(t + L::GATE_DIST, d);
    let cam = m.read_u16(L::CAMERA_X);
    m.write_u16(t + L::GATE_CAM, cam);
}

/// Time to retreat (time over or the camera has moved too far)? Original:
/// `AimTurret_ScrollGateB_06197c`.
pub fn gate(m: &mut impl Memory, t: u32) -> bool {
    m.spend(32 + 36);
    let g = m.read_u16(t + L::GATE_TIMER).wrapping_sub(L::GATE_STEP);
    m.write_u16(t + L::GATE_TIMER, g);
    if branch(m, g as i16 <= 0) {
        return true;
    }
    let d = m.read_u16(L::CAMERA_X).wrapping_sub(m.read_u16(t + L::GATE_CAM));
    let limit = m.read_u16(t + L::GATE_DIST) as i16;
    m.spend(52);
    branch(m, d as i16 > limit)
}

/// Lower priority than the next task? Original: `AimTurret_Stub_0619ae`.
pub fn below_next(m: &mut impl Memory, t: u32) -> bool {
    let next = m.read_u32(t + T::NEXT);
    let below = m.read_u8(t + T::PRIORITY) < m.read_u8(next + T::PRIORITY);
    m.spend(40 + 36);
    branch(m, below)
}

/// Drops its item slightly ahead. Original: `AimTurret_DropItem_061482`
/// (continues at `$0614B0`).
pub fn drop_item(m: &mut impl Memory, t: u32) -> Option<u32> {
    m.spend(52 + 92);
    let x = m.read_u16(t + L::X);
    let left = facing_left(m, t);
    if !branch(m, !left) {
        m.spend(4);
    }
    let dx = if left { L::ITEM_DX.wrapping_neg() } else { L::ITEM_DX };
    m.write_u16(t + L::X, x.wrapping_add(dx));
    let kind = m.read_u8(t + L::ITEM);
    let o = items::spawn_from(m, t, kind, L::ITEM_PARAMS);
    m.write_u16(t + L::X, x);
    o
}

/// Original: `AimTurret_Tmpl08E_060e62`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(428);
    let at = entry_at(m);
    for g in L::GFX_BODY {
        anim::alloc_entry(m, t, g);
    }
    sound::play(m, L::SND_LOOP);
    m.write_u8(t + L::HIT_HISTORY, 0);
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    manual_icons::stop_motion(m, t);
    probe_move(m, t, at);
    let f = m.read_u8(t + L::PARAM_FACING) & 3;
    m.write_u8(t + L::FACING, f);
    let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    m.write_u16(t + L::TARGET_X, x);
    m.write_u16(t + L::TARGET_Y, y);
    acquire(m, t);
    let v = soldier::by_difficulty(m, t, L::T_TIMER);
    m.write_u16(t + L::TIMER, v);
    let v = soldier::by_difficulty(m, t, L::T_BURST_WAIT_START);
    m.write_u16(t + L::BURST_WAIT, v);
    m.write_u8(t + L::SHOTS, L::SHOTS_NEW);
    m.write_u32(t + L::HITBOX, L::HITBOX_BODY);
    m.write_u8(t + L::GONE, 0);
    gate_start(m, t);
    tasks::spawn(m, L::GUN, t);
    active(m)
}

fn check_dead(m: &mut impl Memory, t: u32) {
    let dead = fort::dead(m, t);
    if !branch(m, !dead) {
        m.spend(44);
        let fly = m.read_u8(t + L::PARAM_GATE) == 0xFF;
        if !branch(m, !fly) {
            m.spend(28);
        }
        let h = if fly { L::DIE_B } else { L::DIE };
        set_handler(m, t, h);
    }
}

fn leave_if_out(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(40);
    let out = items::out_of_view(m, t, Some(L::MARGINS));
    if !branch(m, !out) {
        m.spend(20);
        m.write_u8(t + L::GONE, 0xFF);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Original: `AimTurret_Active_060f04`.
pub fn active(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::ACTIVE_LOOP);
    active_loop(m)
}

/// Flies to its target; once there, orbits. Original:
/// `AimTurret_Active_060f04+$6`.
pub fn active_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112 + 32 + 16);
    acquire(m, t);
    aim(m, t, false);
    flash(m, t);
    update_pose(m, t);
    body_script(m, t);
    anim::step(m, t);
    check_dead(m, t);
    fire_control(m, t);
    let turn = near(m, t, L::CLOSE);
    if !branch(m, !turn) {
        m.spend(28);
        set_handler(m, t, L::ORBIT);
    }
    let retreat = gate(m, t);
    if !branch(m, !retreat) {
        m.spend(28);
        set_handler(m, t, L::DORMANT);
    }
    leave_if_out(m, t)
}

/// Original: `AimTurret_ActiveB_060f88`.
pub fn orbit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::ORBIT_LOOP);
    orbit_loop(m)
}

/// Orbits over the target; if it gets far, chases it again. Original:
/// `AimTurret_ActiveB_060f88+$6`.
pub fn orbit_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112 + 32 + 16);
    let at = entry_at(m);
    acquire(m, t);
    orbit_step(m, t, at);
    flash(m, t);
    update_pose(m, t);
    body_script(m, t);
    anim::step(m, t);
    check_dead(m, t);
    fire_control(m, t);
    let turn = !near(m, t, L::CLOSE_ORBIT);
    if !branch(m, !turn) {
        m.spend(28);
        set_handler(m, t, L::ACTIVE);
    }
    let retreat = gate(m, t);
    if !branch(m, !retreat) {
        m.spend(28);
        set_handler(m, t, L::DORMANT);
    }
    leave_if_out(m, t)
}

/// Crashes: explosion, debris, sounds, and it is gone.
fn crash(m: &mut impl Memory, t: u32) {
    let c = tasks::spawn(m, L::EXPLOSION, t);
    anim::copy_sprite_pos(m, t, c);
    sub16(m, c + L::Y, L::EXPLOSION_DY);
    spawner::install(m, t, L::DEBRIS);
    sound::play(m, L::SND_CRASH);
    sound::stop(m, L::SND_LOOP);
    m.write_u8(t + L::GONE, 0xFF);
}

/// Falling: smoke every 4 frames, and removed when out of view.
fn falling(m: &mut impl Machine, t: u32) -> Flow {
    let puff = m.read_u8(L::FRAME_COUNTER) & 3 == 0;
    m.spend(24);
    if !branch(m, !puff) {
        m.spend(56 + 28);
        let s = spawner::install(m, t, L::SMOKE);
        let left = facing_left(m, t);
        if !branch(m, !left) {
            m.spend(4);
        }
        let dx = if left { L::SMOKE_DX.wrapping_neg() } else { L::SMOKE_DX };
        add16(m, s + L::X, dx);
        sub16(m, s + L::Y, L::SMOKE_DY);
    }
    m.spend(40);
    let out = items::out_of_view(m, t, Some(L::MARGINS));
    if !branch(m, !out) {
        m.spend(60);
        sound::play(m, L::SND_CRASH);
        sound::stop(m, L::SND_LOOP);
        m.write_u8(t + L::GONE, 0xFF);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Dies: falls to the ground. Original: `AimTurret_Die_06100c`.
pub fn die(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::TARGET_Y, L::LOW_TARGET_Y);
    anim::start(m, t, L::S_DIE);
    set_handler(m, t, L::DIE_LOOP);
    die_loop(m)
}

/// Original: `AimTurret_Die_06100c+$18`.
pub fn die_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    aim(m, t, true);
    flash(m, t);
    update_pose(m, t);
    anim::step(m, t);
    let down = m.read_u16(t + L::Y) as i16 >= L::CRASH_Y;
    if !branch(m, !down) {
        m.spend(180);
        crash(m, t);
        drop_item(m, t);
        return tasks::finish(m);
    }
    falling(m, t)
}

/// Dies flying off to the right. Original: `AimTurret_DieB_0610f4`.
pub fn die_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    m.write_u16(t + L::TARGET_X, L::FLY_OFF_TARGET.0);
    m.write_u16(t + L::TARGET_Y, L::FLY_OFF_TARGET.1);
    let s = m.read_u8(t + L::SPREAD) << 1;
    m.write_u8(t + L::SPREAD, s);
    anim::start(m, t, L::S_DIE);
    set_handler(m, t, L::DIE_B_LOOP);
    die_b_loop(m)
}

/// Original: `AimTurret_DieB_0610f4+$28`.
pub fn die_b_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    aim(m, t, false);
    flash(m, t);
    update_pose(m, t);
    anim::step(m, t);
    // `$04400E`: screen X.
    m.spend(60);
    let sx = m.read_u16(t + L::X).wrapping_add(m.read_u16(L::SCREEN_X));
    if !branch(m, (sx as i16) < L::FLY_OFF_SCREEN_X) {
        m.spend(212);
        crash(m, t);
        let c = tasks::spawn(m, L::GUN_ATTACK, t);
        anim::copy_sprite_pos(m, t, c);
        return tasks::finish(m);
    }
    falling(m, t)
}

/// Retreats downwards. Original: `AimTurret_Dormant_061204`.
pub fn dormant(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + L::TARGET_Y, L::LOW_TARGET_Y);
    set_handler(m, t, L::DORMANT_LOOP);
    dormant_loop(m)
}

/// Original: `AimTurret_Dormant_061204+$C`.
pub fn dormant_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    aim(m, t, true);
    flash(m, t);
    update_pose(m, t);
    body_script(m, t);
    anim::step(m, t);
    let out = items::out_of_view_seen(m, t, Some(L::MARGINS));
    if !branch(m, !out) {
        m.spend(40);
        m.write_u8(t + L::GONE, 0xFF);
        sound::stop(m, L::SND_LOOP);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Cannon (child task of the body). Original: `AimTurret_Gun_061254`.
pub fn gun(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    for g in L::GFX_GUN {
        anim::alloc_entry(m, t, g);
    }
    m.write_u8(t + L::WAIT, 0);
    m.write_u8(t + L::FRAME, 0);
    set_handler(m, t, L::GUN_LOOP);
    gun_loop(m)
}

/// Follows the body, draws itself and leaves with it. Original:
/// `AimTurret_Gun_061254+$26`.
pub fn gun_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    parachute::follow_owner(m, t);
    let o = owner(m, t);
    let f = m.read_u8(o + L::FACING);
    m.write_u8(t + L::FACING, f);
    gun_palette(m, t);
    gun_draw(m, t);
    let gone = m.read_u8(o + L::GONE) == 0xFF;
    if !branch(m, !gone) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Hit of the body as it flies off: its attack list for a few frames. Original:
/// `AimTurret_GunAttack_0612a8`.
pub fn gun_attack(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + L::COUNT, L::GUN_ATTACK_FRAMES);
    set_handler(m, t, L::GUN_ATTACK_LOOP);
    gun_attack_loop(m)
}

/// Original: `AimTurret_GunAttack_0612a8+$C`.
pub fn gun_attack_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    platforms::move_with_scene(m, t);
    m.write_u32(t + L::ATTACKS, L::ATTACKS_GUN);
    slug::clear_flags13(m, t);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    let c = m.read_u16(t + L::COUNT).wrapping_sub(1);
    m.write_u16(t + L::COUNT, c);
    if !branch(m, (c as i16) >= 0) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Casing ejected when firing. Original: `AimTurret_Barrel_0612e6`.
pub fn barrel(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(148);
    anim::alloc_entry(m, t, L::GFX_BARREL);
    parachute::follow_owner(m, t);
    sub16(m, t + L::ATTR, 1);
    let o = owner(m, t);
    let f = m.read_u8(o + L::FACING);
    m.write_u8(t + L::FACING, f);
    anim::start(m, t, L::S_BARREL);
    set_handler(m, t, L::BARREL_LOOP);
    barrel_loop(m)
}

/// Original: `AimTurret_Barrel_0612e6+$30`.
pub fn barrel_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    let gone = branch(m, done) || {
        m.spend(40);
        let out = items::out_of_view_seen(m, t, Some(L::MARGINS_SHELL));
        !branch(m, !out)
    };
    if gone {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Projectile: leaves the turret with its X speed and rises, slowing down in X.
/// Original: `AimTurret_Shell_061344`.
pub fn shell(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(380);
    sound::play(m, L::SND_SHOT);
    anim::alloc_entry(m, t, L::GFX_SHELL);
    anim::start(m, t, L::S_SHELL);
    manual_icons::stop_motion(m, t);
    let v = soldier::by_difficulty(m, t, L::T_SHELL_SPEED);
    m.write_u16(t + L::ACC_Y, v.wrapping_neg());
    let o = owner(m, t);
    for f in [L::VEL_X, L::X, L::Y] {
        let v = m.read_u16(o + f);
        m.write_u16(t + f, v);
    }
    sub16(m, t + L::Y, L::SHELL_DY);
    sub16(m, t + L::ATTR, 1);
    m.write_u16(t + L::TIMER, L::SHELL_TIMER);
    m.write_u32(t + L::HITBOX, L::HITBOX_SHELL);
    m.write_u32(t + L::ATTACKS, L::ATTACKS_SHELL);
    slug::clear_flags13(m, t);
    set_handler(m, t, L::SHELL_LOOP);
    shell_loop(m)
}

/// Flies; bursts when it touches ground, its turret leaves, it is destroyed or
/// its attack lands. Original: `AimTurret_Shell_061344+$80`.
pub fn shell_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 48 + 16 + 16 + 82);
    let at = entry_at(m);
    let hit = motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
    if !branch(m, !hit) {
        m.spend(28);
        set_handler(m, t, L::SHELL_BURST);
    }
    anim::step(m, t);
    let o = owner(m, t);
    let gone = m.read_u8(o + L::GONE) == 0xFF;
    if !branch(m, !gone) {
        m.spend(28);
        set_handler(m, t, L::SHELL_BURST);
    }
    let struck = fort::hit_side(m, t).is_some();
    if !branch(m, !struck) {
        m.spend(36);
        let f = m.read_u8(t + L::FLAGS2);
        m.write_u8(t + L::FLAGS2, f & !L::HIT);
        sound::play(m, L::SND_HIT);
    }
    let dead = fort::dead(m, t);
    if branch(m, dead) {
        m.spend(28);
        set_handler(m, t, L::SHELL_BURST);
    } else {
        m.spend(32);
        hits::run_attack_list(m, t);
        let landed = m.read_u8(t + L::FLAGS2) & L::ATTACK_HIT != 0;
        if !branch(m, !landed) {
            m.spend(28);
            set_handler(m, t, L::SHELL_BURST);
        }
    }
    let vx = m.read_u16(t + L::VEL_X);
    m.write_u16(t + L::ACC_X, ((0u16.wrapping_sub(vx) as i16) >> 4) as u16);
    let out = items::out_of_view_seen(m, t, Some(L::MARGINS_SHELL));
    if !branch(m, !out) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Original: `AimTurret_ShellBurst_061452`.
pub fn shell_burst(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(100);
    sound::play(m, L::SND_BURST);
    let c = tasks::spawn(m, L::FIRE, t);
    anim::copy_sprite_pos(m, t, c);
    set_handler(m, t, L::SHELL_BURST_LOOP);
    shell_burst_loop(m)
}

/// Original: `AimTurret_ShellBurst_061452+$22`.
pub fn shell_burst_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    anim::step(m, t);
    tasks::finish(m)
}

#[cfg(test)]
mod tests {
    use super::atan2_d4;

    #[test]
    fn d4_sign() {
        assert_eq!(atan2_d4(0, 0), 0);
        assert_eq!(atan2_d4(4, 40), 0xFF);
        assert_eq!(atan2_d4(40, 4), 0);
    }
}

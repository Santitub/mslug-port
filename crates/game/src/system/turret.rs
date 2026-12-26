//! Turret of the Slug (and of other vehicles with one). Every frame it is
//! placed on the chassis mount and reads the driver's pad. It turns to the
//! angle asked for by the direction: smoothly or, in the fast variant, almost
//! at once. It also fires bursts of three bullets.
//!
//! Original: `Turret_InitDir0..4` (`$0459A8`…`$045ABE`),
//! `Turret_SetupCommon_045A0A`, `Turret_Track_045A38`,
//! `Turret_AimSmooth_045B02`, `Turret_Tail_045B9C`,
//! `Turret_FollowParent_0458DC`, `Turret_ReadPlayerInput_04593A`,
//! `Turret_FireGroundSnap_04580C`, `Ent_SfxByMode_0457A6`,
//! `Ent_AnimFrame_0457CC` (`asm/enemies/vehicles/turret_boss2_04580c.s`) and
//! the helpers `$05CA2A`, `$08F714`, `$05E452`, `$05D674`, `$0517FE` and
//! `$0280C6`.

use super::{anim, explosion, items, motion, sound, sprite, tasks, video};
use crate::cycles::{branch, BRA, BSR, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JMP_ABS, JSR, RTS};
use crate::layout::{slug, task as T, turret as L};
use crate::mem::{Machine, Memory};
use crate::Flow;

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

/// Sector of the angle: the high byte rounded to multiples of 8.
fn sector(m: &mut impl Memory, t: u32) -> u16 {
    u16::from(m.read_u8(t + L::ANGLE).wrapping_add(4) & 0xF8)
}

/// Requests the turret's sprite: the players' if one controls it. Original:
/// `Ent_SfxByMode_0457A6`.
pub fn alloc_gfx(m: &mut impl Memory, t: u32) {
    let c = m.read_u8(t + L::CONTROLLER);
    m.spend(24);
    let mut player = branch(m, c == 1);
    if !player {
        m.spend(12);
        player = branch(m, c == 2);
    }
    m.spend(if player { 0 } else { 4 } + JMP_ABS);
    let gfx = if player { L::GFX_PLAYER } else { L::GFX_DEFAULT };
    anim::alloc_entry(m, t, gfx);
}

/// Draws the task with its sprite, position, attributes, palette, shrink and
/// flip. Original: `$05CA2A`.
pub fn draw(m: &mut impl Memory, t: u32) {
    // `dispatch` already counts the first instruction of the common end.
    m.spend(102);
    let req = sprite::Request {
        pos: m.read_u32(t + L::X),
        key: m.read_u16(t + L::ATTR),
        palette: m.read_u16(t + L::PALETTE),
        shrink_v: m.read_u8(t + L::SHRINK[0]),
        shrink_h: m.read_u8(t + L::SHRINK[1]),
        flip: m.read_u8(t + L::FLIP) & 3,
        gfx: m.read_u32(t + L::GFX),
    };
    sprite::dispatch(m, t, req, false);
}

/// Frame by the sector of the angle and the recoil; draws it and uses up one
/// recoil frame. Original: `Ent_AnimFrame_0457CC`.
pub fn anim_frame(m: &mut impl Memory, t: u32) {
    m.spend(146);
    let recoil = u32::from(m.read_u8(t + L::RECOIL));
    let at = L::FRAMES + u32::from(sector(m, t)) * 3 + recoil * 4;
    let gfx = m.read_u32(at);
    m.write_u32(t + L::GFX, gfx);
    draw(m, t);
    let r = m.read_u8(t + L::RECOIL);
    if !branch(m, r == 0) {
        m.spend(4 + 12);
        m.write_u8(t + L::RECOIL, r - 1);
    }
    m.spend(RTS);
}

/// Placed on the chassis mount; on a change of controller, changes sprite.
/// Original: `Turret_FollowParent_0458DC`.
pub fn follow(m: &mut impl Memory, t: u32) {
    let o = owner(m, t);
    m.spend(212);
    let v = m.read_u8(o + L::TIMER_59);
    m.write_u8(t + L::TIMER_59, v);
    let attr = m.read_u16(o + L::ATTR) | 1;
    let mount = m.read_u32(o + L::OWNER_MOUNT);
    let base = m.read_u32(mount);
    let x = m.read_u16(o + L::X).wrapping_add(m.read_u16(mount + 4)).wrapping_add(m.read_u16(base));
    let y = m.read_u16(o + L::Y).wrapping_add(m.read_u16(mount + 6)).wrapping_add(m.read_u16(base + 2));
    m.write_u16(t + L::ATTR, attr);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    let c = m.read_u8(o + L::CONTROLLER);
    let same = c == m.read_u8(t + L::CONTROLLER);
    if !branch(m, same) {
        m.spend(70);
        m.write_u8(t + L::CONTROLLER, c);
        let p = m.read_u8(o + L::PILOT);
        m.write_u8(t + L::PILOT, p);
        video::release_task_entries(m, t);
        alloc_gfx(m, t);
    }
    m.spend(RTS);
}

/// Pad actually read: the synthetic one if the autopilot is driving. Original:
/// `$05D674`.
pub fn effective_pad(m: &mut impl Memory, pad: u32) -> u32 {
    let on = m.read_u8(L::SCRIPTED_INPUT_ACTIVE) != 0;
    m.spend(20 + 16);
    let pad = if branch(m, !on) {
        pad
    } else {
        m.spend(4 + 20 + 8);
        if branch(m, pad == L::PAD_LIVE_P1) {
            L::PAD_SCRIPTED[0]
        } else {
            m.spend(20);
            L::PAD_SCRIPTED[1]
        }
    };
    m.spend(20 + RTS);
    pad
}

/// Direction of the driver's pad and, on pressing fire, a burst. Original:
/// `Turret_ReadPlayerInput_04593A`.
pub fn read_input(m: &mut impl Memory, t: u32) {
    let c = m.read_u8(t + L::CONTROLLER);
    m.spend(12);
    if !branch(m, (c as i8) >= 0) {
        m.spend(34 + RTS);
        m.write_u8(t + L::STICK, 0);
        m.write_u8(t + L::SHOTS, 0);
        return;
    }
    m.spend(8 + if c == 1 { BN + 30 } else { BT + 20 } + 100);
    let player = L::PLAYERS[if c == 1 { 0 } else { 1 }];
    let ctl = m.read_u32(player + T::OWNER);
    let pad = m.read_u32(ctl + L::PAD_PTR);
    let pad = effective_pad(m, pad);
    let stick = m.read_u8(pad + L::PAD_HELD) & L::STICK_MASK;
    m.write_u8(t + L::STICK, stick);
    let fire = m.read_u8(pad + L::PAD_PRESSED) & L::FIRE != 0;
    if !branch(m, !fire) {
        m.spend(60);
        sound::play(m, L::FIRE_SOUND);
        // If there was no burst in progress, the first bullet comes out at
        // once.
        let busy = m.read_u8(t + L::SHOTS) != 0;
        m.write_u8(t + L::SHOTS, L::BURST);
        if !busy {
            m.write_u8(t + L::SHOT_DELAY, 0);
        }
    }
    m.spend(RTS);
}

/// Copies the driver and the pad from `from` to `to`. Original: `$0517FE` (with
/// `$05CCC8`).
pub fn copy_pilot(m: &mut impl Memory, from: u32, to: u32) {
    // The second copy has its own routine (`$05CCC8`).
    m.spend(20 + JSR + 20 + 2 * RTS);
    copy_pilot_inline(m, from, to);
}

/// [`copy_pilot`] written inside the caller, which already counts its time.
fn copy_pilot_inline(m: &mut impl Memory, from: u32, to: u32) {
    for f in [L::PILOT, L::CONTROLLER] {
        let v = m.read_u8(from + f);
        m.write_u8(to + f, v);
    }
}

/// Type of tile (or platform) at a point. Original: `$0280C6` (C = not empty).
pub fn kind_at(m: &mut impl Memory, t: u32, x: u16, y: u16) -> u8 {
    let k = motion::surface(m, t, x, y, (0, 0)).kind & 0x3F;
    m.spend(8 + 8 + if k == 0 { BT } else { BN } + 20 + RTS);
    k
}

/// Fires a bullet at the current angle and, if the cannon's tip is not inside a
/// wall, the flash; if it is, only recoils. Original:
/// `Turret_FireGroundSnap_04580C`.
pub fn fire(m: &mut impl Memory, t: u32) {
    m.spend(364);
    let o = owner(m, t);
    let p = m.read_u8(o + L::PILOT);
    m.write_u8(t + L::PILOT, p);
    let (b, _) = tasks::spawn_last(m, L::SHOT, t);
    anim::copy_sprite_pos(m, t, b);
    copy_pilot(m, t, b);
    let a = m.read_u8(t + L::ANGLE).wrapping_add(4);
    m.write_u8(b + L::SHOT_ANGLE, a);
    for (k, f) in [L::SHOT_COUNT, L::SHOT_INDEX].into_iter().enumerate() {
        let v = m.read_u8(t + f);
        m.write_u8(b + L::SHOT_SLOT[k], v);
    }
    let i = m.read_u8(t + L::SHOT_INDEX).wrapping_add(1);
    m.write_u8(t + L::SHOT_INDEX, i);
    let o = owner(m, t);
    let f = m.read_u8(o + L::FLAGS_8C);
    m.write_u8(o + L::FLAGS_8C, f | L::FLAGS_8C_FIRED);
    let n = m.read_u8(t + L::SHOT_COUNT).wrapping_sub(1);
    m.write_u8(t + L::SHOT_COUNT, n);
    let s = u32::from(sector(m, t) >> 1);
    let x = m.read_u16(t + L::X).wrapping_add(m.read_u16(L::MUZZLE + s));
    let y = m.read_u16(t + L::Y).wrapping_add(m.read_u16(L::MUZZLE + s + 2));
    let kind = kind_at(m, t, x, y);
    // Empty, the three types that are passed through, and the high nibble at
    // zero.
    let clear = !branch(m, kind == 0) && {
        let mut pass = false;
        for k in L::PASS_KINDS {
            m.spend(8);
            if branch(m, kind == k) {
                pass = true;
                break;
            }
        }
        pass || {
            m.spend(16);
            !branch(m, kind & 0xF0 != 0)
        }
    };
    m.spend(if clear { 104 + RTS } else { 12 + RTS });
    if clear {
        let fl = tasks::spawn(m, L::FLASH, t);
        anim::copy_sprite_pos(m, t, fl);
        let d = (sector(m, t) >> 3) as u8;
        m.write_u8(fl + L::SHOT_ANGLE, d);
    } else {
        m.write_u8(t + L::RECOIL, L::RECOIL_FRAMES);
    }
}

/// Setup of the turret with variant `k` (0–4). Original:
/// `Turret_InitDir0_0459A8` … `Turret_InitDir4_045ABE` y
/// `Turret_SetupCommon_045A0A`.
pub fn init(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == L::SNAP { 164 } else { 50 + 124 });
    m.write_u8(t + L::VARIANT, k as u8);
    m.write_u32(t + L::TABLE, L::TABLES[k]);
    m.write_u16(t + L::ANGLE, L::START_ANGLE[k]);
    let snap = k == L::SNAP;
    if snap {
        m.write_u16(t + L::LAST_TARGET, 0);
    }
    video::release_task_entries(m, t);
    anim::alloc_entry(m, t, L::GFX_DEFAULT);
    m.write_u8(t + L::PILOT, L::NONE);
    m.write_u8(t + L::CONTROLLER, L::NONE);
    if !snap {
        m.write_u8(t + L::SHOT_INDEX, 0);
    }
    m.write_u8(t + L::RECOIL, 0);
    m.write_u16(t + L::TURN_SPEED, 0);
    if snap {
        m.write_u32(t + T::HANDLER, L::SNAP_TRACK);
        snap_track(m)
    } else {
        m.write_u32(t + T::HANDLER, L::TRACK);
        track(m)
    }
}

/// Angle asked for by the pad (`None` = none).
fn target(m: &mut impl Memory, t: u32) -> Option<u16> {
    let table = m.read_u32(t + L::TABLE);
    let stick = u32::from(m.read_u8(t + L::STICK) & L::STICK_MASK);
    let v = m.read_u32(table + stick * 4);
    branch(m, (v as i32) < 0);
    ((v as i32) >= 0).then_some(v as u16)
}

/// Turns to `to`. The speed grows by `accel` per frame and is at most what is
/// left shifted by `shift` bits. In the fast variant it accelerates more if
/// far.
fn turn(m: &mut impl Memory, t: u32, to: u16, accel: u16, shift: u32, far_accel: bool) {
    let diff = to.wrapping_sub(m.read_u16(t + L::ANGLE)) as i16;
    let dist = diff.wrapping_abs();
    // `sub`, `ext.l` and the absolute value; in the fast one, the comparison
    // with `SNAP_FAR`; then, the clamp to what is left and the signed addition.
    m.spend(16);
    if !branch(m, diff >= 0) {
        m.spend(4);
    }
    let far = far_accel && dist as u16 >= L::SNAP_FAR;
    if far_accel {
        m.spend(12);
        if !branch(m, !far) {
            m.spend(4);
        }
    }
    let accel = if far { L::SNAP_ACCEL_FAR } else { accel };
    let left = (dist >> shift) as u16;
    let speed = m.read_u16(t + L::TURN_SPEED).wrapping_add(accel);
    m.spend(if far_accel { 28 } else { 34 });
    if !branch(m, speed < left) {
        m.spend(4);
    }
    let speed = speed.min(left);
    m.spend(36);
    m.write_u16(t + L::TURN_SPEED, speed);
    let step = if diff < 0 { speed.wrapping_neg() } else { speed };
    let a = m.read_u16(t + L::ANGLE).wrapping_add(step);
    m.write_u16(t + L::ANGLE, a);
}

/// Rate of the burst: one bullet every two frames while any are left.
fn burst(m: &mut impl Memory, t: u32) {
    let d = m.read_u8(t + L::SHOT_DELAY);
    m.spend(12);
    if !branch(m, d == 0) {
        m.spend(4 + 12 + BRA);
        m.write_u8(t + L::SHOT_DELAY, d - 1);
        return;
    }
    m.write_u8(t + L::SHOT_DELAY, 1);
    let n = m.read_u8(t + L::SHOTS);
    m.spend(24);
    if !branch(m, n == 0) {
        m.spend(4 + 12 + BSR);
        m.write_u8(t + L::SHOTS, n - 1);
        fire(m, t);
    }
}

/// Turret with smooth turning. Original: `Turret_Track_045A38`.
pub fn track(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(98);
    follow(m, t);
    read_input(m, t);
    match target(m, t) {
        Some(to) => {
            turn(m, t, to, L::TURN_ACCEL, 2, false);
            m.spend(BRA);
        }
        None => {
            m.spend(12);
            m.write_u16(t + L::TURN_SPEED, 0);
        }
    }
    burst(m, t);
    m.spend(BSR + BRA);
    anim_frame(m, t);
    tail(m)
}

/// Fast-turning turret (keeps going to the last angle asked for). Original:
/// `Turret_AimSmooth_045B02`.
pub fn snap_track(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(98);
    follow(m, t);
    read_input(m, t);
    let to = match target(m, t) {
        Some(to) => {
            m.spend(12 + BRA);
            m.write_u16(t + L::LAST_TARGET, to);
            to
        }
        None => {
            m.spend(12);
            m.read_u16(t + L::LAST_TARGET)
        }
    };
    m.spend(4);
    turn(m, t, to, L::SNAP_ACCEL, 1, true);
    burst(m, t);
    m.spend(BSR + BRA);
    anim_frame(m, t);
    tail(m)
}

/// Does `t` have bit `bit` in this frame's player mask (that of `+$96` or of
/// `+$97`, alternating)? Original: `$08F714` (C = yes).
pub fn player_mask_hit(m: &mut impl Memory, t: u32, bit: u8) -> bool {
    let k = u32::from(m.read_u8(L::FRAME_COUNTER) & 1);
    let hit = m.read_u8(t + L::PLAYER_MASK + k) & bit != 0;
    m.spend(50);
    branch(m, !hit);
    m.spend(20 + RTS);
    hit
}

/// Is `t`'s owner still running? Original: `$05E452` (with `$05E3BA`).
pub fn owner_alive(m: &mut impl Memory, t: u32) -> bool {
    let o = owner(m, t);
    let h = m.read_u32(o + T::HANDLER);
    m.spend(16 + JMP_ABS);
    for inactive in slug::INACTIVE_HANDLERS {
        m.spend(16);
        if branch(m, h == inactive) {
            m.spend(4 + 20 + RTS);
            return false;
        }
    }
    m.spend(20 + RTS);
    true
}

/// End of every frame: if the chassis loses the turret, it explodes. If the
/// chassis disappears or ends, leaves a loose bullet and the turret is removed.
/// Original: `Turret_Tail_045B9C`.
pub fn tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    let o = owner(m, t);
    let p = m.read_u8(o + L::PILOT);
    m.write_u8(t + L::PILOT, p);
    let f = m.read_u8(t + L::FLAGS_8C);
    m.write_u8(t + L::FLAGS_8C, f & !L::FLAGS_8C_HIT);
    let lost = player_mask_hit(m, o, L::LOST_BIT);
    if !branch(m, !lost) {
        m.spend(28);
        m.write_u32(t + T::HANDLER, L::EXPLODE);
    }
    m.spend(JSR);
    let alive = owner_alive(m, t);
    if !branch(m, !alive) {
        let done = m.read_u8(o + L::OWNER_FLAGS_13) & L::OWNER_DONE != 0;
        m.spend(16 + 16);
        if !branch(m, done) {
            m.spend(RTS);
            return Flow::Return;
        }
    }
    drop_shot(m, t)
}

/// Loose bullet at `t`'s place. Original: `$045BE6` (and `$045C2A`).
fn spawn_loose_shot(m: &mut impl Memory, t: u32) -> u32 {
    let s = tasks::spawn(m, L::LOOSE_SHOT, L::ENEMY_ROOT);
    for f in [L::X, L::Y] {
        let v = m.read_u16(t + f);
        m.write_u16(s + f, v);
    }
    copy_pilot_inline(m, t, s);
    s
}

/// Leaves a loose bullet and is removed with its children. Original:
/// `Turret_Tail_045B9C+$4A`.
fn drop_shot(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(182);
    spawn_loose_shot(m, t);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

/// Sets `value` in the high nibble of `t`'s player mask for the next frame
/// (`+$96`/`+$97` alternating). Original: `PlayerSlot_SetLowNibble_08f6f2`
/// (misnamed).
fn mark_player_mask(m: &mut impl Memory, t: u32, value: u8) {
    m.spend(90 + RTS);
    let k = u32::from(!m.read_u8(L::FRAME_COUNTER) & 1);
    let a = t + L::PLAYER_MASK + k;
    let old = m.read_u8(a);
    m.write_u8(a, old | (value << 4) | (old & 0xF0));
}

/// The lost turret explodes. Original: `Boss2_Explode_045C20`.
pub fn explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(270);
    sound::play(m, L::EXPLODE_SOUND);
    spawn_loose_shot(m, t);
    let (e, _) = tasks::spawn_last(m, L::EXPLOSION, t);
    anim::copy_sprite_pos(m, t, e);
    m.write_u16(t + L::FALLEN, 0);
    m.write_u32(t + T::HANDLER, L::FALL);
    explode_fall(m)
}

/// Counts how much the layer moves up to `FALL_DIST`. Original:
/// `Boss2_Fall_045C72`.
pub fn explode_fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let v = m.read_u16(L::FALL_SPEED) as i16;
    m.spend(16);
    if !branch(m, v >= 0) {
        m.spend(4);
    }
    let d = v.wrapping_abs() as u16;
    let n = d.wrapping_add(m.read_u16(t + L::FALLEN));
    m.write_u16(t + L::FALLEN, n);
    m.spend(32);
    if !branch(m, n as i16 <= L::FALL_DIST) {
        m.spend(28);
        m.write_u32(t + T::HANDLER, L::SIGNAL);
    }
    m.spend(BRA);
    explode_tick(m, t)
}

/// Tells the chassis. Original: `Boss2_FlagSwap_045C98`.
pub fn explode_signal(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    let o = owner(m, t);
    let f = m.read_u8(o + L::FLAGS_8C);
    m.write_u8(o + L::FLAGS_8C, (f | L::SIGNAL_SENT) & !L::SIGNAL_ACK);
    m.write_u32(t + T::HANDLER, L::WAIT_ACK);
    explode_wait(m)
}

/// Waits for the chassis's reply. Original: `Boss2_WaitBit4_045CAE`.
pub fn explode_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let o = owner(m, t);
    let ack = m.read_u8(o + L::FLAGS_8C) & L::SIGNAL_ACK != 0;
    m.spend(32);
    if !branch(m, !ack) {
        m.spend(28);
        m.write_u32(t + T::HANDLER, L::DEATH);
    }
    explode_tick(m, t)
}

/// End of every frame: marks the owner. Original: `Boss2_TickParent_045CC2`.
fn explode_tick(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(62 + RTS);
    let o = owner(m, t);
    mark_player_mask(m, o, L::LOST_MARK);
    Flow::Return
}

/// Death animation. Original: `Boss2_Death_045CEA`.
pub fn explode_death(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(118);
    video::release_task_entries(m, t);
    alloc_gfx(m, t);
    sound::play(m, L::EXPLODE_SOUND);
    anim::start(m, t, L::DEATH_ANIM);
    m.write_u32(t + T::HANDLER, L::DEATH_LOOP);
    explode_death_loop(m)
}

/// Follows the chassis; while that is still running leaves the loose bullet and
/// is removed. Original: `Boss2_Death_045CEA+$26`. (When the animation ends the
/// original loads into `a0` a table, `$045CD6`, that nobody uses.)
pub fn explode_death_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(BSR + JSR);
    follow(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(44);
    }
    m.spend(JSR);
    let alive = owner_alive(m, t);
    if branch(m, alive) {
        return drop_shot(m, t);
    }
    m.spend(BRA);
    explode_tick(m, t)
}

/// Loose bullet (left by the turret when it loses its owner): leaves upwards
/// and in its facing, falls and, when its life runs out, becomes an explosion.
/// Original: `Boss2Shot_Init_045D3A`.
pub fn loose_shot(m: &mut impl Machine, at: (u16, u16)) -> Flow {
    let t = m.task_register();
    m.spend(214);
    alloc_gfx(m, t);
    anim::set_attr(m, t, L::SHOT_ATTR);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::SHOT_ATTR_KEEP) | L::SHOT_ATTR_SET);
    let (vx, vy) = L::SHOT_VEL;
    let left = m.read_u8(t + L::FLIP) & L::FACING_LEFT != 0;
    // `$05DCA4`: speed in its facing.
    m.spend(16 + if left { BN + 4 } else { BT } + 12 + RTS);
    m.write_u16(t + L::VEL_X, if left { vx.wrapping_neg() } else { vx });
    m.write_u16(t + L::VEL_Y, vy);
    m.write_u16(t + L::ACC_Y, L::SHOT_GRAVITY);
    m.write_u16(t + L::ACC_X, 0);
    m.write_u8(t + L::SHOT_LIFE, L::SHOT_LIFE_FRAMES);
    anim::start(m, t, L::SHOT_SCRIPT);
    m.write_u32(t + T::HANDLER, L::SHOT_FLY);
    loose_shot_fly(m, at)
}

/// Flight of the loose bullet. Original: `Boss2Shot_Fly_045D8C`.
pub fn loose_shot_fly(m: &mut impl Machine, at: (u16, u16)) -> Flow {
    let t = m.task_register();
    m.spend(44);
    motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
    anim::step(m, t);
    let live = m.read_u8(t + L::SHOT_LIFE) != 0;
    if !branch(m, live) {
        m.spend(44);
        sound::play(m, L::SHOT_SOUND);
        video::release_task_entries(m, t);
        return explosion::start(m, crate::layout::explosion::FIRE);
    }
    m.spend(20);
    let gone = items::out_of_view_seen(m, t, None);
    if !branch(m, !gone) {
        m.spend(24);
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(RTS);
    Flow::Return
}

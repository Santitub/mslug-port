//! Bazooka soldier's weapon: a child task that copies the soldier's `STATE`
//! every frame and, when it changes, jumps to the sub-state in its table
//! (still, alert and aiming at the target, firing, reloading towards the
//! horizontal...). It follows the soldier with its offset, reports with
//! `SIGNAL` when it has aimed or fired and, if the soldier dies, flies off
//! until it explodes. Firing drops a muzzle flash and a rocket that flies
//! according to range and angle, orients its sprite with its speed and bursts
//! on contact.
//!
//! Original: `BazookaWeapon_Child_06acb2` … `Bazooka_RocketHit_06b1d4`,
//! `BazookaWeapon_FollowParent_06b550` … `Bazooka_Fire_06b6f2` and
//! `BazookaWeapon_StateLookup_06b8ea`
//! (`asm/enemies/soldiers/bazooka_rocketvehicle_walker_06a000.s`).

use super::{anim, banner, bazooka, explosion, hits, items, motion, platforms, player_death, prisoner, slug, sound, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{bazooka_weapon as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a);
    m.write_u16(a, v.wrapping_add(d));
}

fn mirrored(m: &mut impl Memory, t: u32) -> bool {
    m.read_u8(t + L::FACING) & 1 != 0
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

fn signal_owner(m: &mut impl Memory, t: u32) {
    let o = owner(m, t);
    m.write_u8(o + L::SIGNAL, 1);
}

/// Attributes `attr` with priority bits `bits`.
fn set_attr(m: &mut impl Memory, t: u32, attr: u16, bits: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_MASK) | bits);
}

/// 4-frame counter: `true` every fourth frame.
fn every4(m: &mut impl Memory, t: u32) -> bool {
    let c = m.read_u8(t + L::COUNT).wrapping_add(1) & 3;
    m.write_u8(t + L::COUNT, c);
    m.spend(28);
    !branch(m, c != 0)
}

/// Aiming down or steeply up (angle 0, or 8 and above)? Then its sprite goes
/// one level behind.
fn low_angle(m: &mut impl Memory, t: u32) -> bool {
    let a = m.read_u16(t + L::AIM) & 0xF;
    if branch(m, a == 0) {
        return true;
    }
    m.spend(8);
    !branch(m, a < 8)
}

// --- Auxiliares (`$06B550`…`$06B8EA`) -----------------------------------

/// Placed at the soldier, with the offset he asks for. Original:
/// `BazookaWeapon_FollowParent_06b550`.
pub fn follow_parent(m: &mut impl Machine, t: u32) {
    m.spend(48 + 60 + 32 + 16);
    let p = prisoner::follow_parent(m, t);
    let dx = m.read_u8(p + L::OFFSET[0]) as i8 as u16;
    let mirror = mirrored(m, t);
    let dx = if taken(m, mirror, 4) { dx.wrapping_neg() } else { dx };
    add16(m, t + L::X, dx);
    let dy = m.read_u8(p + L::OFFSET[1]) as i8 as u16;
    add16(m, t + L::Y, dy);
    if low_angle(m, t) {
        m.spend(12);
        add16(m, t + L::ATTR, 0xFFFF);
    }
    let flag = m.read_u8(p + L::FLAGS_5A) & 0x80 != 0;
    if taken(m, flag, 16) {
        let f = m.read_u8(t + L::FLAGS_5A);
        m.write_u8(t + L::FLAGS_5A, f | 1);
    }
}

/// Range (0 near, 1 medium, 2 far) from the distance to the target, if it
/// measures it. Original: `Bazooka_RangeClass_06b5a4`.
pub fn range_class(m: &mut impl Memory, t: u32) {
    m.spend(12 + 16);
    let skip = m.read_u8(t + L::MEASURE) == 0;
    if branch(m, skip) {
        return;
    }
    let o = m.read_u32(t + L::TARGET);
    let a = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    let b = (m.read_u16(o + L::X), m.read_u16(o + L::Y));
    m.spend(92 + 20 + banner::distance_cycles(a, b));
    let d = banner::distance(a, b) as i16;
    let r = if !taken(m, d >= L::RANGE_NEAR, 12) {
        0
    } else if !taken(m, d >= L::RANGE_MID, 4) {
        1
    } else {
        2
    };
    m.write_u8(t + L::RANGE, r);
}

/// Very close to the target in height: horizontal, forwards (0) or backwards
/// (8), instead of angle `a`. Original: `Bazooka_AimClampNear_06b678` (nobody
/// looks at the C it leaves).
pub fn clamp_near(m: &mut impl Memory, t: u32, o: u32, a: u8) -> u8 {
    clamp_near_c(m, t, o, a).0
}

/// [`clamp_near`] and the C left by the original (= it was close in height).
pub fn clamp_near_c(m: &mut impl Memory, t: u32, o: u32, a: u8) -> (u8, bool) {
    m.spend(60);
    m.write_u8(t + L::AIM_SAVE, a);
    let dy = m.read_u16(o + L::Y).wrapping_sub(m.read_u16(t + L::Y)) as i16;
    if branch(m, dy < L::NEAR_DY.0) {
        return (aim_restore(m, t), false);
    }
    m.spend(8);
    if branch(m, dy > L::NEAR_DY.1) {
        return (aim_restore(m, t), false);
    }
    m.spend(40 + 12 + 40);
    let dx = m.read_u16(o + L::X).wrapping_sub(m.read_u16(t + L::X));
    let mirror = mirrored(m, t);
    let dx = if taken(m, mirror, 4) { dx.wrapping_neg() } else { dx };
    (if taken(m, dx as i16 <= 0, 4) { L::AIM_BEHIND } else { 0 }, true)
}

/// The angle stored by [`clamp_near`]. Original: `Bazooka_AimRestore_06b6c2` (C
/// = 0).
pub fn aim_restore(m: &mut impl Memory, t: u32) -> u8 {
    m.spend(48);
    m.read_u8(t + L::AIM_SAVE)
}

/// Original: `BazookaWeapon_SetState_06b942` (C = 0).
pub fn set_state(m: &mut impl Memory, t: u32, s: u8) {
    m.spend(48);
    m.write_u8(t + L::STATE, s);
}

/// Has the timer (`+$70`) run out? Original: `Bazooka_TimerExpired_06b53a` (C).
pub fn timer_expired(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16 + 36);
    let wait = (m.read_u16(t + crate::layout::bazooka::TIMER) as i16) > 0;
    !branch(m, wait)
}

/// Moves the aiming angle one step towards the target; `true` if it was already
/// there. Original: `Bazooka_AimStep_06b5ea`.
pub fn aim_step(m: &mut impl Memory, t: u32) -> bool {
    m.spend(60 + 32 + 8 + 52 + 36);
    let o = m.read_u32(t + L::TARGET);
    let above = m.read_u16(o + L::Y) as i16 > m.read_u16(t + L::Y) as i16;
    let table = if taken(m, !above, 20) { L::AIM_DOWN } else { L::AIM_UP };
    let dx = m.read_u16(o + L::X).wrapping_sub(m.read_u16(t + L::X)) as i16;
    taken(m, dx <= -L::AIM_DX_MAX, 4);
    taken(m, dx >= L::AIM_DX_MAX, 4);
    let dx = dx.clamp(-L::AIM_DX_MAX, L::AIM_DX_MAX);
    let i = (dx as u16).wrapping_add(0x100) >> 4;
    let mut a = m.read_u8(table + u32::from(i));
    let mirror = mirrored(m, t);
    if taken(m, mirror, 34) {
        a = m.read_u8(L::AIM_MIRROR + u32::from(a));
    }
    let want = u16::from(clamp_near(m, t, o, a)) & 0xF;
    let cur = m.read_u16(t + L::AIM);
    if branch(m, want == cur) {
        m.spend(36);
        return true;
    }
    m.spend(24 + 48);
    let down = (want.wrapping_sub(cur) as i16) <= 0;
    let d = if taken(m, down, 4) { 0xFFFF } else { 1 };
    m.write_u16(t + L::AIM, cur.wrapping_add(d));
    false
}

/// Still aiming? Only if it tracks the target and the angle is between 1 and
/// 12. Original: `Bazooka_AimDone_06b6cc` (C = yes).
pub fn keeps_aiming(m: &mut impl Memory, t: u32) -> bool {
    let a = m.read_u16(t + L::AIM);
    let track = m.read_u8(t + L::TRACK_TARGET) != 0;
    m.spend(12 + 36);
    taken(m, track, 12) && taken(m, a != 0, 16) && !branch(m, a >= L::AIM_LIMIT)
}

/// Fires: sound, muzzle flash and a rocket with the weapon's angle (mirrored
/// when facing left) and range. Original: `Bazooka_Fire_06b6f2`.
pub fn fire(m: &mut impl Memory, t: u32) {
    m.spend(48 + 166 + 200);
    sound::play(m, L::SND_FIRE);
    let aim = m.read_u16(t + L::AIM);
    let mut a = aim;
    let mirror = mirrored(m, t);
    if taken(m, mirror, 34) {
        // `move.b` on `d0`: the high byte stays that of the angle.
        let b = m.read_u8(L::AIM_MIRROR + u32::from(aim));
        a = (aim & 0xFF00) | u16::from(b);
    }
    m.write_u16(t + L::AIM_SAVE, a & 0xF);
    let f = tasks::spawn(m, L::FLASH, t);
    anim::copy_sprite_pos(m, t, f);
    m.write_u16(f + L::AIM, aim);
    let e = L::MUZZLE + u32::from(aim) * 4;
    let mut dx = m.read_u16(e);
    let dy = m.read_u16(e + 2);
    if taken(m, mirror, 4) {
        dx = dx.wrapping_neg();
    }
    m.write_u8(f + L::OFFSET[0], dx as u8);
    m.write_u8(f + L::OFFSET[1], dy as u8);
    let r = tasks::spawn(m, L::ROCKET, t);
    anim::copy_sprite_pos(m, t, r);
    let s = m.read_u16(t + L::AIM_SAVE);
    m.write_u16(r + L::AIM, s);
    add16(m, r + L::X, dx);
    add16(m, r + L::Y, dy);
    let k = m.read_u8(t + L::RANGE);
    m.write_u8(r + L::RANGE, k);
}

/// Copies the soldier's `STATE`; if it has changed, returns the sub-state of
/// its table to jump to. Original: `BazookaWeapon_StateLookup_06b8ea` (C =
/// salta a `a1`).
pub fn state_lookup(m: &mut impl Memory, t: u32) -> Option<u32> {
    m.spend(32 + 40);
    let variant = m.read_u8(t + L::VARIANT) != 0;
    taken(m, variant, 20);
    let table = L::STATE_TABLES[usize::from(variant)];
    let o = owner(m, t);
    let s = m.read_u8(o + L::STATE);
    let changed = s != m.read_u8(t + L::STATE);
    m.write_u8(t + L::STATE, s);
    if branch(m, !changed) {
        m.spend(12 + 36);
        return None;
    }
    // With a state of 8 or more the original runs `trap #15` (debug stop); the
    // soldier never sets one.
    m.spend(20 + 10 + 44);
    let h = m.read_u32(table + u32::from(s & 7) * 4);
    let none = branch(m, h == L::NO_STATE);
    m.spend(if none { 36 } else { 40 });
    (!none).then_some(h)
}

// --- Sub-estados (`$06ACB2`…`$06AF4E`) ----------------------------------

/// Start of every loop: if the soldier has died it flies off; if he changes
/// state, jumps to its sub-state (`Err` with the jump); otherwise follows him
/// and animates (`Ok` = has the script ended?).
fn head(m: &mut impl Machine, t: u32) -> Result<bool, Flow> {
    m.spend(16);
    let dead = m.read_u8(t + L::STATE) == L::ST_DEAD;
    if branch(m, dead) {
        return Err(fly_off(m));
    }
    m.spend(16);
    let next = state_lookup(m, t);
    taken(m, next.is_some(), 8);
    if let Some(h) = next {
        return Err(Flow::Goto(h));
    }
    m.spend(32);
    follow_parent(m, t);
    Ok(anim::step(m, t))
}

/// End of the loops: when the script ends goes back to the still pose and, if
/// the soldier has been hit, sets the hit pose. Original:
/// `BazookaWeapon_SpriteByParent78_06af4e`.
fn idle_tail(m: &mut impl Machine, t: u32, done: bool) -> Flow {
    m.spend(10);
    if taken(m, done, 36) {
        anim::start(m, t, L::S_IDLE);
    }
    hurt_pose(m, t);
    Flow::Return
}

/// If the soldier has been hit, the hit pose. Original:
/// `BazookaWeapon_SpriteByParent78_06af4e`.
pub fn hurt_pose(m: &mut impl Memory, t: u32) {
    m.spend(28 + 16);
    let o = owner(m, t);
    let hurt = m.read_u8(o + L::HURT) != 0;
    if taken(m, hurt, 36) {
        anim::start(m, t, L::S_HURT);
    }
}

fn idle_frame(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    match head(m, t) {
        Ok(done) => idle_tail(m, t, done),
        Err(f) => f,
    }
}

fn enter(m: &mut impl Machine, t: u32, script: u32, handler: u32) {
    anim::start(m, t, script);
    set_handler(m, t, handler);
}

/// Setup: graphics, range, state 0 and still pose (or its variant's). Original:
/// `BazookaWeapon_Child_06acb2`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    bazooka::alloc_gfx(m, t);
    let r = m.read_u8(t + L::RANGE) & 3;
    m.write_u8(t + L::RANGE, r);
    m.write_u8(t + L::STATE, 0);
    let fixed = m.read_u8(t + L::VARIANT) != 0;
    if branch(m, fixed) {
        return variant(m);
    }
    idle(m)
}

/// Still, horizontal. Original: `BazookaWeapon_Child_06acb2+$18`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::AIM, L::AIM_LEVEL);
    enter(m, t, L::S_IDLE, L::IDLE_LOOP);
    idle_loop(m)
}

/// Original: `BazookaWeapon_Child_06acb2+$30`.
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    idle_frame(m)
}

/// Alert: takes the soldier's target. Original:
/// `BazookaWeapon_Child_06acb2+$62`.
pub fn alert(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    m.write_u8(t + L::COUNT, 0);
    let o = owner(m, t);
    let target = m.read_u32(o + L::TARGET);
    m.write_u32(t + L::TARGET, target);
    enter(m, t, L::S_IDLE, L::ALERT_LOOP);
    alert_loop(m)
}

/// Every 4 frames measures the range and turns to the target; tells the soldier
/// when it gets there and stops tracking. Original:
/// `BazookaWeapon_Child_06acb2+$82`.
pub fn alert_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if every4(m, t) {
        range_class(m, t);
        let o = owner(m, t);
        m.write_u8(o + L::SIGNAL, 0);
        m.spend(60);
        let aimed = aim_step(m, t);
        if taken(m, aimed, 16) {
            let keeps = keeps_aiming(m, t);
            if taken(m, !keeps, 28) {
                signal_owner(m, t);
            }
        }
    }
    idle_frame(m)
}

/// Fires with the pose for its angle. Original:
/// `BazookaWeapon_Child_06acb2+$E8`.
pub fn shoot(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(74 + 44);
    let i = u32::from(m.read_u16(t + L::AIM) & 0xF);
    let s = m.read_u32(L::S_FIRE + i * 4);
    if taken(m, s != L::NO_SCRIPT, 16) {
        anim::start(m, t, s);
    }
    fire(m, t);
    set_handler(m, t, L::FIRE_LOOP);
    shoot_loop(m)
}

/// When the firing script ends, tells the soldier. Original:
/// `BazookaWeapon_Child_06acb2+$116`.
pub fn shoot_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    match head(m, t) {
        Ok(true) => {
            m.spend(8 + 28 + 16);
            signal_owner(m, t);
            Flow::Return
        }
        Ok(false) => {
            m.spend(10 + 16);
            Flow::Return
        }
        Err(f) => f,
    }
}

/// Recarga. Original: `BazookaWeapon_Child_06acb2+$144`.
pub fn reload(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u8(t + L::COUNT, 0);
    enter(m, t, L::S_IDLE, L::RELOAD_LOOP);
    reload_loop(m)
}

/// Every 4 frames brings the angle towards the horizontal; tells him when it
/// gets there. Original: `BazookaWeapon_Child_06acb2+$15A`.
pub fn reload_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if every4(m, t) {
        let a = m.read_u16(t + L::AIM) as i16;
        m.spend(20);
        match a.cmp(&(L::AIM_LEVEL as i16)) {
            core::cmp::Ordering::Equal => {
                m.spend(10 + 28);
                signal_owner(m, t);
            }
            core::cmp::Ordering::Less => {
                m.spend(8 + 10 + 22);
                add16(m, t + L::AIM, 1);
            }
            core::cmp::Ordering::Greater => {
                m.spend(8 + 8 + 4 + 22);
                add16(m, t + L::AIM, 0xFFFF);
            }
        }
    }
    idle_frame(m)
}

/// Original: `BazookaWeapon_Child_06acb2+$1C2`.
pub fn wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u8(t + L::COUNT, 0);
    enter(m, t, L::S_IDLE, L::WAIT_LOOP);
    wait_loop(m)
}

/// Original: `BazookaWeapon_Child_06acb2+$1D8`.
pub fn wait_loop(m: &mut impl Machine) -> Flow {
    idle_frame(m)
}

/// Fixed variant: aims by its height (4 if high, `$C` if not). Original:
/// `BazookaWeapon_Child_06acb2+$20A`.
pub fn variant(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28 + 76);
    m.write_u8(t + L::COUNT, 0);
    let tall = m.read_u8(t + L::TALL) != 0;
    let a = if taken(m, tall, 4) { L::AIM_TALL } else { L::AIM_SHORT };
    m.write_u16(t + L::AIM, a);
    enter(m, t, L::S_IDLE, L::VARIANT_LOOP);
    variant_loop(m)
}

/// Original: `BazookaWeapon_Child_06acb2+$234`.
pub fn variant_loop(m: &mut impl Machine) -> Flow {
    idle_frame(m)
}

/// State 5 (no hit handling at the end, and one level behind). Original:
/// `BazookaWeapon_State5_06af18`.
pub fn state5(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    enter(m, t, L::S_STATE5, L::STATE5_LOOP);
    state5_loop(m)
}

/// Original: `BazookaWeapon_State5_06af18+$12`.
pub fn state5_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let dead = m.read_u8(t + L::STATE) == L::ST_DEAD;
    if branch(m, dead) {
        return fly_off(m);
    }
    m.spend(16);
    let next = state_lookup(m, t);
    taken(m, next.is_some(), 8);
    if let Some(h) = next {
        return Flow::Goto(h);
    }
    m.spend(60);
    follow_parent(m, t);
    add16(m, t + L::ATTR, 0xFFFF);
    anim::step(m, t);
    Flow::Return
}

// --- When the soldier dies (`$06AF68`…`$06B038`) -------------------------
//
// The rocket vehicle (`system::rocket_vehicle`) has a byte-for-byte copy of
// these routines that only changes targets and tables: they take a [`Kit`].

/// Targets and tables of the weapon routines when its owner dies, of the flash
/// and of the rocket.
pub struct Kit {
    pub fly_loop: u32,
    pub fall_loop: u32,
    pub explode: u32,
    /// Above `FLY_TOP` (`jmp $518`) and out of view (`$5B6`+`$518`).
    pub finish: u32,
    pub free: u32,
    /// View margins and minimum X of the owner.
    pub off_world: (u32, i16),
    /// Flash offset (signed bytes X, Y).
    pub flash_offset: [u32; 2],
    pub rocket_script: u32,
    pub steep: u32,
    pub rocket_loop: u32,
    pub rocket_steep_loop: u32,
    pub rocket_hit: u32,
    pub rocket_margins: u32,
}

/// The bazooka soldier's.
pub const BAZOOKA: Kit = Kit {
    fly_loop: L::FLY_LOOP,
    fall_loop: L::FALL_LOOP,
    explode: L::EXPLODE,
    finish: L::FINISH,
    free: L::FREE,
    off_world: (crate::layout::bazooka::MARGINS, crate::layout::bazooka::LEFT_LIMIT),
    flash_offset: L::OFFSET,
    rocket_script: L::ROCKET_SCRIPT,
    steep: L::STEEP,
    rocket_loop: L::ROCKET_LOOP,
    rocket_steep_loop: L::ROCKET_STEEP_LOOP,
    rocket_hit: L::ROCKET_HIT,
    rocket_margins: L::ROCKET_MARGINS,
};

fn off_world(m: &mut impl Memory, t: u32, k: &Kit) -> bool {
    m.spend(40 + 36);
    let out = items::out_of_view(m, t, Some(k.off_world.0));
    if branch(m, out) {
        return true;
    }
    m.spend(16);
    let left = (m.read_u16(t + L::X) as i16) < k.off_world.1;
    branch(m, left)
}

/// Flies off backwards. Original: `BazookaWeapon_FlyOff_06af68`.
pub fn fly_off(m: &mut impl Machine) -> Flow {
    fly_off_with(m, &BAZOOKA)
}

/// [`fly_off`] with the targets of `k`.
pub fn fly_off_with(m: &mut impl Machine, k: &Kit) -> Flow {
    let t = m.task_register();
    m.spend(148);
    player_death::set_vx_facing(m, t, L::FLY_VX);
    m.write_u16(t + L::VEL_Y, L::FLY_VY);
    m.write_u16(t + L::ACC_Y, L::FLY_ACC_Y);
    m.write_u16(t + L::ACC_X, 0);
    set_attr(m, t, L::ATTR_FLY, 0);
    set_handler(m, t, k.fly_loop);
    fly_loop_with(m, k)
}

/// Flies: explodes on the ground or if its soldier goes; removed above
/// `FLY_TOP` or out of view (the last one that applies wins). Original:
/// `BazookaWeapon_FlyOff_06af68+$3C`.
pub fn fly_loop(m: &mut impl Machine) -> Flow {
    fly_loop_with(m, &BAZOOKA)
}

/// [`fly_loop`] with the targets of `k`.
pub fn fly_loop_with(m: &mut impl Machine, k: &Kit) -> Flow {
    let t = m.task_register();
    m.spend(36 + 52 + 16 + 16 + 16);
    let aim = m.read_u16(t + L::AIM);
    m.write_u16(t + L::AIM_SAVE, aim);
    let row = m.regs().d[4] as u16;
    let go = motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row));
    when(m, t, go, k.explode);
    let aim = m.read_u16(t + L::AIM_SAVE);
    m.write_u16(t + L::AIM, aim);
    anim::step(m, t);
    let go = m.read_u16(t + L::Y) as i16 <= L::FLY_TOP;
    when(m, t, go, k.finish);
    let go = prisoner::parent_dead(m, t);
    when(m, t, go, k.explode);
    let go = off_world(m, t, k);
    when(m, t, go, k.free);
    Flow::Return
}

/// Stays with the scene until the script ends and is removed. Original:
/// `BazookaWeapon_Fall_06aff6`.
pub fn fall(m: &mut impl Machine) -> Flow {
    fall_with(m, &BAZOOKA)
}

/// [`fall`] with the targets of `k`.
pub fn fall_with(m: &mut impl Machine, k: &Kit) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, k.fall_loop);
    fall_loop_with(m, k)
}

/// Original: `BazookaWeapon_Fall_06aff6+$06`.
pub fn fall_loop(m: &mut impl Machine) -> Flow {
    fall_loop_with(m, &BAZOOKA)
}

/// [`fall_loop`] with the targets of `k`.
pub fn fall_loop_with(m: &mut impl Machine, k: &Kit) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, k.free);
    Flow::Return
}

/// Explodes (no hit box). Original: `BazookaWeapon_Explode_06b014`.
pub fn explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    set_attr(m, t, L::ATTR_FLY, 0);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    // `Explosion_Fire_077f6a` (variant 5 of `layout::explosion::KINDS`).
    explosion::start(m, 5)
}

// --- Flash and rocket (`$06B038`…`$06B1E2`) ------------------------------

/// Muzzle flash. Original: `Bazooka_MuzzleFlash_06b038` (the code at `+$2C` is
/// never reached).
pub fn flash(m: &mut impl Machine) -> Flow {
    m.spend(102);
    flash_with(m, &BAZOOKA)
}

/// [`flash`] with the targets of `k`.
pub fn flash_with(m: &mut impl Machine, k: &Kit) -> Flow {
    let t = m.task_register();
    m.spend(104 + 10);
    set_attr(m, t, L::ATTR_FLY, L::FLASH_BITS);
    anim::alloc_entry(m, t, L::FLASH_GFX);
    for (o, f) in k.flash_offset.into_iter().zip([L::X, L::Y]) {
        let d = m.read_u8(t + o) as i8 as u16;
        add16(m, t + f, d);
    }
    add16(m, t + L::Y, L::FLASH_DY.wrapping_neg());
    anim::start(m, t, L::FLASH_SCRIPT);
    fall_with(m, k)
}

/// Rocket: speed by range and angle; with angles 1 to 7 it flies with its own
/// gravity (and another priority). Original: `Bazooka_Rocket_06b0aa`.
pub fn rocket(m: &mut impl Machine) -> Flow {
    rocket_with(m, &BAZOOKA, L::ROCKET_VEL)
}

/// [`rocket`] with the targets of `k` and the speed-by-range table `vel`.
pub fn rocket_with(m: &mut impl Machine, k: &Kit, vel: u32) -> Flow {
    let t = m.task_register();
    m.spend(352);
    let r = u32::from(m.read_u8(t + L::RANGE) & 7);
    let base = m.read_u32(vel + r * 4);
    let a = m.read_u16(t + L::AIM) & 0xF;
    let e = base.wrapping_add(u32::from(a) * 6);
    for (i, f) in [L::VEL_X, L::ACC_Y, L::VEL_Y].into_iter().enumerate() {
        let v = m.read_u16(e + i as u32 * 2);
        m.write_u16(t + f, v);
    }
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::FACING, f & 0xFE);
    anim::alloc_entry(m, t, L::ROCKET_GFX);
    let f = m.read_u8(t + L::FLAGS_6B);
    m.write_u8(t + L::FLAGS_6B, f | L::FLAG_6B_4);
    anim::start(m, t, k.rocket_script);
    set_attr(m, t, L::ATTR_ROCKET, L::ROCKET_BITS);
    m.write_u8(t + k.steep, 0);
    let level = branch(m, a == 0) || !taken(m, a < 8, 92);
    m.spend(if a == 0 { 0 } else { 8 });
    if level {
        m.spend(28);
        set_handler(m, t, k.rocket_loop);
        return rocket_loop_with(m, k);
    }
    set_attr(m, t, L::ATTR_ROCKET, L::STEEP_BITS);
    m.write_u8(t + k.steep, 1);
    set_handler(m, t, k.rocket_steep_loop);
    rocket_steep_loop_with(m, k)
}

/// Original: `Bazooka_Rocket_06b0aa+$AE`.
pub fn rocket_steep_loop(m: &mut impl Machine) -> Flow {
    rocket_steep_loop_with(m, &BAZOOKA)
}

/// [`rocket_steep_loop`] with the targets of `k`.
pub fn rocket_steep_loop_with(m: &mut impl Machine, k: &Kit) -> Flow {
    let t = m.task_register();
    m.spend(16 + 10);
    let row = m.regs().d[4] as u16;
    let go = motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row));
    when(m, t, go, k.rocket_hit);
    rocket_frame(m, t, k)
}

/// Original: `Bazooka_Rocket_06b0aa+$C8`.
pub fn rocket_loop(m: &mut impl Machine) -> Flow {
    rocket_loop_with(m, &BAZOOKA)
}

/// [`rocket_loop`] with the targets of `k`.
pub fn rocket_loop_with(m: &mut impl Machine, k: &Kit) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    let go = motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
    when(m, t, go, k.rocket_hit);
    rocket_frame(m, t, k)
}

/// Orients the sprite with its speed, animates, attacks and bursts on a hit;
/// removed out of view. Original: `Bazooka_Rocket_06b0aa+$D8`.
fn rocket_frame(m: &mut impl Machine, t: u32, k: &Kit) -> Flow {
    m.spend(140 + 40 + 16);
    let vx = ((m.read_u16(t + L::VEL_X) as i16) >> 4) as u16;
    let vy = ((m.read_u16(t + L::VEL_Y) as i16) >> 4) as u16;
    let a = u16::from(banner::atan2(m, vx, vy)) >> 3;
    m.write_u16(t + L::AIM, a);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let go = m.read_u8(t + L::FLAGS2) & L::SPENT != 0;
    when(m, t, go, k.explode);
    let go = items::out_of_view_seen(m, t, Some(k.rocket_margins));
    when(m, t, go, k.free);
    Flow::Return
}

/// Rocket impact: sounds and explodes. Original: `Bazooka_RocketHit_06b1d4`.
pub fn rocket_hit(m: &mut impl Machine) -> Flow {
    m.spend(30);
    sound::play(m, L::SND_HIT);
    explode(m)
}

//! The player's shot: the bullets launched by the arm's animation scripts, one
//! routine per weapon and direction.
//!
//! Original: `PlayerFire_Pistol_Spawn_03c710` and its directions
//! (`PlayerFire_Pistol_Fwd_03c776` … `PlayerFire_Pistol_DownB_03c854`,
//! `asm/player/fire_shells_03c62a.s`), the heavy weapons (`PlayerFire_HMG_*`,
//! `PlayerFire_Shotgun_*`, `PlayerFire_Rocket_*`) with the rocket launcher's
//! casings (`ShellCasing_Rocket_03d4ea`/`B_03d4f8`) and the grenades
//! (`Player_ThrowGrenadeBack_033256`, `Player_ThrowGrenade_0332bc`,
//! `asm/player/core_032aa8.s`).

use super::{anim, platforms, sound, tasks, turret};
use crate::layout::player_fire as L;
use crate::cycles::{branch, BRA, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JSR, RTS};
use crate::mem::{Flow, Machine, Memory};

/// Direction of a bullet relative to the shooter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aim {
    /// Where it faces.
    Forward,
    /// Facing direction, crouching (the bullet comes out lower).
    ForwardLow,
    /// Backwards.
    Back,
    Up,
    Down,
}

/// Player the shot comes from: `t` if it is a player task; otherwise (the arm),
/// its parent.
pub fn shooter_player(m: &mut impl Memory, t: u32) -> u32 {
    if L::PLAYERS.contains(&t) {
        t
    } else {
        m.read_u32(t + L::PARENT)
    }
}

/// [`shooter_player`] counting how long each shot takes to find them.
fn find_shooter(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(match L::PLAYERS.iter().position(|&p| p == t) {
        Some(0) => 6 + BT + 4 + BRA,
        Some(_) => 6 + BN + 6 + BN + 4 + BRA,
        None => 6 + BN + 6 + BT + 16,
    });
    shooter_player(m, t)
}

/// Counts the choice by `t`'s facing, with `each` cycles per branch (the one
/// that falls through ends in `bra`). `true` if facing left.
fn side_cost(m: &mut impl Memory, t: u32, each: u32) -> bool {
    m.spend(16);
    let left = m.read_u8(t + L::FACING) & L::FACING_LEFT != 0;
    if !branch(m, left) {
        m.spend(BRA);
    }
    m.spend(each);
    left
}

/// Bullet angle (in 1/32 of a turn) and the direction the original leaves in
/// `d1` (0 right, 1 up, 2 left; down, 0). The angle does not depend on the
/// facing: the bullet corrects it with its own flip.
pub fn angle(m: &mut impl Memory, t: u32, aim: Aim) -> (u8, u8) {
    let left = m.read_u8(t + L::FACING) & L::FACING_LEFT != 0;
    match aim {
        Aim::Up => (L::ANGLE_UP, 1),
        Aim::Down => (L::ANGLE_DOWN, 0),
        Aim::Forward | Aim::ForwardLow => (L::ANGLE_RIGHT, if left { 2 } else { 0 }),
        Aim::Back => (L::ANGLE_LEFT, if left { 0 } else { 2 }),
    }
}

/// Pistol bullet from `t`: counts the burst, spends ammo if there is any,
/// sounds, and the bullet leaves from the player's position. Original:
/// `PlayerFire_Pistol_Spawn_03c710`. Returns the bullet.
pub fn pistol_bullet(m: &mut impl Memory, t: u32) -> u32 {
    let p = find_shooter(m, t);
    let burst = m.read_u8(t + L::BURST).wrapping_add(1);
    m.write_u8(t + L::BURST, burst);
    let ammo = m.read_u16(p + L::AMMO);
    m.spend(28);
    if !branch(m, ammo == 0) {
        m.spend(16);
    }
    m.spend(164);
    if ammo != 0 && !crate::tweaks::get().infinite_ammo {
        m.write_u16(p + L::AMMO, ammo - 1);
    }
    sound::play(m, L::PISTOL_SOUND);
    let (b, _) = tasks::spawn_last(m, L::PISTOL_BULLET, t);
    for f in [L::X, L::Y, L::ATTR] {
        let v = m.read_u16(p + f);
        m.write_u16(b + f, v);
    }
    turret::copy_pilot(m, t, b);
    let y = m.read_u16(b + L::Y).wrapping_add(L::PISTOL_HEIGHT);
    m.write_u16(b + L::Y, y);
    b
}

/// `t`'s pistol shot in direction `aim`. Returns the bullet. Original:
/// `PlayerFire_Pistol_Fwd_03c776`, `_Up_03c7aa`, `_Back_03c7c8`,
/// `_FwdLow_03c7fc`, `_Down_03c836` y `_DownB_03c854`.
pub fn pistol(m: &mut impl Memory, t: u32, aim: Aim) -> u32 {
    m.spend(JSR);
    let b = pistol_bullet(m, t);
    if aim == Aim::ForwardLow {
        let y = m.read_u16(b + L::Y).wrapping_sub(L::LOW_DROP);
        m.write_u16(b + L::Y, y);
    }
    let (a, _) = angle(m, t, aim);
    match aim {
        Aim::Up | Aim::Down => m.spend(8),
        Aim::Forward => _ = side_cost(m, t, 8),
        Aim::ForwardLow => {
            m.spend(16);
            side_cost(m, t, 8);
        }
        // Here the taken branch is the right-hand one.
        Aim::Back => {
            m.spend(16);
            let left = m.read_u8(t + L::FACING) & L::FACING_LEFT != 0;
            if !branch(m, !left) {
                m.spend(BRA);
            }
            m.spend(8);
        }
    }
    m.spend(72);
    m.write_u8(b + L::ANGLE, a << 3);
    let burst = m.read_u8(t + L::BURST);
    m.write_u8(b + L::BULLET_BURST, burst);
    m.write_u8(b + L::SPREAD, 0);
    b
}

/// Flamethrower flame from `t`: resets the burst and, if the player has ammo
/// left, spends one, sounds and creates the flame at their position, slightly
/// higher. `None` without ammo (the original also abandons the routine that
/// called it). Original: `PlayerFire_Flame_Spawn_03ccd2`.
pub fn flame_spawn(m: &mut impl Machine, t: u32) -> Option<u32> {
    let p = find_shooter(m, t);
    m.write_u8(t + L::BURST, 0);
    let ammo = m.read_u16(p + L::AMMO);
    m.spend(28);
    if branch(m, ammo == 0) {
        m.spend(20 + RTS);
        return None;
    }
    m.spend(180);
    if !crate::tweaks::get().infinite_ammo {
        m.write_u16(p + L::AMMO, ammo - 1);
    }
    sound::play(m, L::FLAME_SOUND);
    let (b, _) = tasks::spawn_last(m, L::FLAME, t);
    for f in [L::X, L::Y, L::ATTR] {
        let v = m.read_u16(p + f);
        m.write_u16(b + f, v);
    }
    turret::copy_pilot(m, t, b);
    let y = m.read_u16(b + L::Y).wrapping_add(L::FLAME_HEIGHT);
    m.write_u16(b + L::Y, y);
    Some(b)
}

/// Direction of a flame: angle (in 1/32 of a turn), deviation, whether it comes
/// out shifted forwards (the diagonals) and whether low (crouching).
#[derive(Clone, Copy)]
pub struct Flame {
    pub angle: u8,
    pub spread: i8,
    pub ahead: bool,
    pub low: bool,
    /// After it, the same routine launches another (it does not end in `rts`).
    pub chained: bool,
}

/// `t`'s flame in direction `f`. Returns the flame, or `None` without ammo.
/// Original: `PlayerFire_Flame_FwdNeg_03cd3e` … `_DownPos_03d074` (and the
/// `…Low` variants).
pub fn flame(m: &mut impl Machine, t: u32, f: Flame) -> Option<u32> {
    m.spend(if f.low { JSR + JSR } else { JSR });
    // Without ammo only the inner routine is abandoned: the crouching one goes
    // on (with a projectile that is not one).
    let Some(b) = flame_spawn(m, t) else {
        if f.low {
            low_tail(m, t);
        }
        return None;
    };
    let first = f.angle == L::ANGLE_LEFT && f.spread == 0;
    side_cost(m, t, if f.ahead { 20 } else if first { 8 } else { 4 });
    m.spend(if f.chained { 60 } else { 60 + RTS });
    if f.ahead {
        let left = m.read_u8(t + L::FACING) & L::FACING_LEFT != 0;
        let x = m.read_u16(b + L::X);
        let x = if left { x.wrapping_add(L::FLAME_AHEAD) } else { x.wrapping_sub(L::FLAME_AHEAD) };
        m.write_u16(b + L::X, x);
    }
    m.write_u8(b + L::ANGLE, f.angle << 3);
    let burst = m.read_u8(t + L::BURST);
    m.write_u8(b + L::BULLET_BURST, burst);
    m.write_u8(b + L::SPREAD, f.spread as u8);
    if f.low {
        low_tail(m, t);
        let y = m.read_u16(b + L::Y).wrapping_sub(L::LOW_DROP);
        m.write_u16(b + L::Y, y);
    }
    Some(b)
}

/// What the crouching variant adds (with a `btst` without effect).
fn low_tail(m: &mut impl Memory, t: u32) {
    side_cost(m, t, 16 + RTS);
}

/// Player throwing the grenade. The original compares `t` with the *contents*
/// of the players' tasks (their routine), not with their address, so in
/// practice it is always the parent.
fn grenade_thrower(m: &mut impl Memory, t: u32) -> u32 {
    let [p1, p2] = L::PLAYERS;
    m.spend(42);
    let first = t == m.read_u32(p1);
    let own = branch(m, first) || {
        m.spend(22);
        let second = t == m.read_u32(p2);
        !branch(m, !second)
    };
    if own {
        m.spend(4 + BRA);
        t
    } else {
        m.spend(16);
        m.read_u32(t + L::PARENT)
    }
}

/// Grenade thrown from `t` forwards (`back = false`) or backwards: if the
/// player has any left, spends one and creates the grenade at `t`'s position,
/// facing where it goes, and the arm becomes busy. Returns the grenade and what
/// the task allocation leaves. Original: `Player_ThrowGrenade_0332bc` /
/// `Player_ThrowGrenadeBack_033256`.
pub fn grenade(m: &mut impl Memory, t: u32, back: bool) -> Option<(u32, u32, u8)> {
    let p = grenade_thrower(m, t);
    let bombs = m.read_u8(p + L::BOMBS);
    m.spend(16);
    if branch(m, bombs == 0) {
        m.spend(20 + RTS);
        return None;
    }
    if !crate::tweaks::get().infinite_bombs {
        m.write_u8(p + L::BOMBS, bombs - 1);
    }
    m.spend(if back { 144 } else { 136 } + ALLOC_OTHER + 20 + RTS);
    let (g, after) = tasks::spawn_last(m, L::GRENADE, L::GRENADE_PARENT);
    anim::copy_sprite_pos(m, t, g);
    let facing = m.read_u8(t + L::FACING) ^ if back { L::FACING_LEFT } else { 0 };
    m.write_u8(g + L::FACING, facing);
    turret::copy_pilot(m, t, g);
    let dx = if back { L::GRENADE_DX } else { L::GRENADE_DX.wrapping_neg() };
    let x = m.read_u16(g + L::X).wrapping_add(dx);
    m.write_u16(g + L::X, x);
    let st = m.read_u8(t + L::STATUS) | L::ARM_BUSY;
    m.write_u8(t + L::STATUS, st);
    Some((g, after, facing))
}

/// Allocation with another parent (`$05EAA4`/`$05EAB6`): what it adds to the
/// setup.
const ALLOC_OTHER: u32 = 78;

/// Heavy weapon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gun {
    /// Machine gun.
    Hmg,
    Shotgun,
    /// Lanzacohetes.
    Rocket,
}

/// Direction of a heavy weapon shot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeavyAim {
    Forward,
    /// Forwards, crouching (comes out lower).
    ForwardLow,
    Up,
    Down,
    /// Diagonal downwards (comes out lower).
    Diagonal,
    /// Backwards (rocket launcher only).
    Back,
}

/// Heavy weapon projectile from `t`: if the player has ammo left, spends one
/// (the machine gun, also from its burst), sounds and creates it at the
/// player's position (the shotgun and the rocket, higher). `None` without ammo
/// (the original also abandons the routine that called it). Original:
/// `PlayerFire_HMG_Spawn_03c872`, `PlayerFire_Shotgun_Spawn_03c9c4` and
/// `PlayerFire_Rocket_Spawn_03cb16` (with `Slot1008A0_Alloc4AE_05eaa4` and
/// `Slot1008A0_Alloc6FE_05eab6`).
pub fn heavy_spawn(m: &mut impl Memory, t: u32, gun: Gun) -> Option<u32> {
    let p = find_shooter(m, t);
    let ammo = m.read_u16(p + L::AMMO);
    m.spend(16);
    if branch(m, ammo == 0) {
        m.spend(20 + RTS);
        return None;
    }
    if !crate::tweaks::get().infinite_ammo {
        m.write_u16(p + L::AMMO, ammo - 1);
    }
    if gun == Gun::Hmg {
        let n = m.read_u8(p + L::HMG_BURST);
        m.spend(32);
        if !branch(m, n == 0) {
            m.spend(16);
            m.write_u8(p + L::HMG_BURST, n - 1);
        }
    }
    m.spend(if gun == Gun::Hmg { 128 } else { 160 } + ALLOC_OTHER);
    let k = gun as usize;
    sound::play(m, L::HEAVY_SOUND[k]);
    let b = match gun {
        Gun::Rocket => tasks::spawn_last(m, L::HEAVY_SHOT[k], L::HEAVY_PARENT).0,
        _ => tasks::spawn(m, L::HEAVY_SHOT[k], L::HEAVY_PARENT),
    };
    for f in [L::X, L::Y] {
        let v = m.read_u16(p + f);
        m.write_u16(b + f, v);
    }
    turret::copy_pilot(m, t, b);
    if gun != Gun::Hmg {
        let y = m.read_u16(b + L::Y).wrapping_add(L::PISTOL_HEIGHT);
        m.write_u16(b + L::Y, y);
    }
    Some(b)
}

fn shift(m: &mut impl Memory, t: u32, off: u32, d: u16) {
    let v = m.read_u16(t + off).wrapping_add(d);
    m.write_u16(t + off, v);
}

/// `t`'s heavy weapon shot in direction `aim`. The rocket launcher first drops
/// a casing (except on the diagonals). Returns the projectile with its
/// direction and side (what the original leaves in `d1` and `d0`), or `None`
/// without ammo. Original: `PlayerFire_HMG_Fwd_03c8de` …
/// `PlayerFire_Rocket_DiagB_03cca4`.
pub fn heavy(m: &mut impl Memory, t: u32, gun: Gun, aim: HeavyAim) -> Option<(u32, u8, u8)> {
    if gun == Gun::Rocket && aim != HeavyAim::Diagonal && aim != HeavyAim::Down {
        let routine = if aim == HeavyAim::Up { L::CASING_UP } else { L::CASING };
        m.spend(16 + JSR + JSR);
        let c = tasks::spawn(m, routine, t);
        anim::copy_sprite_pos(m, t, c);
        if aim == HeavyAim::Back {
            m.spend(32);
            let f = m.read_u8(t + L::FACING) ^ L::FACING_LEFT;
            m.write_u8(c + L::FACING, f);
        }
        if aim == HeavyAim::ForwardLow {
            m.spend(16);
            shift(m, c, L::Y, L::LOW_DROP.wrapping_neg());
        }
    }
    m.spend(JSR);
    let b = heavy_spawn(m, t, gun)?;
    if matches!(aim, HeavyAim::ForwardLow | HeavyAim::Diagonal) {
        m.spend(16);
        shift(m, b, L::Y, L::LOW_DROP.wrapping_neg());
    }
    let left = m.read_u8(t + L::FACING) & L::FACING_LEFT != 0;
    if gun == Gun::Rocket {
        let ahead = if left { L::ROCKET_DX.wrapping_neg() } else { L::ROCKET_DX };
        match aim {
            HeavyAim::Forward => shift(m, b, L::X, ahead),
            HeavyAim::Back => shift(m, b, L::X, ahead.wrapping_neg()),
            _ => {}
        }
    }
    if aim == HeavyAim::Up {
        m.spend(4);
    } else {
        let moved = gun == Gun::Rocket && matches!(aim, HeavyAim::Forward | HeavyAim::Back);
        side_cost(m, t, if moved { 20 } else { 4 });
    }
    m.spend(44);
    let dir = match aim {
        HeavyAim::Forward | HeavyAim::ForwardLow => 0,
        HeavyAim::Up => 1,
        HeavyAim::Down | HeavyAim::Back => 2,
        HeavyAim::Diagonal => 3,
    };
    let side = if aim != HeavyAim::Up && left { L::SIDE_LEFT } else { 0 };
    m.write_u8(b + L::HEAVY_DIR, dir);
    m.write_u8(b + L::HEAVY_SIDE, side);
    Some((b, dir, side))
}

/// Rocket launcher casing (`up` = the one that goes upwards). Original:
/// `ShellCasing_Rocket_03d4ea` y `ShellCasing_RocketB_03d4f8`.
pub fn casing(m: &mut impl Machine, up: bool) -> Flow {
    let t = m.task_register();
    m.spend(16 + JSR + BRA + 116);
    anim::start(m, t, if up { L::CASING_UP_SCRIPT } else { L::CASING_SCRIPT });
    anim::alloc_entry(m, t, L::CASING_GFX);
    anim::set_attr(m, t, L::CASING_ATTR);
    let a = (m.read_u16(t + L::ATTR) & L::CASING_ATTR_MASK) | L::CASING_ATTR_BITS;
    m.write_u16(t + L::ATTR, a.wrapping_add(L::CASING_DEPTH));
    m.write_u32(t + crate::layout::task::HANDLER, L::CASING_RUN);
    casing_run(m)
}

/// Moves with the scene until its script ends. Original:
/// `ShellCasing_RocketB_03d4f8` (from `$03D532`).
pub fn casing_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    platforms::move_with_scene(m, t);
    m.spend(JSR);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(RTS);
    Flow::Return
}

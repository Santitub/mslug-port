//! Enemy grenade, thrown by soldiers. Leaves the thrower's hand on one of the
//! trajectories in the table (or, in the scene mode that aims, straight at the
//! player's chest), flies spinning, slows a little above its launch height and
//! explodes on the ground, on hitting something, when hit or when the scene
//! says so; if it leaves the screen it is just lost.
//!
//! Original: `Grenade_SpawnFromThrower_055bce`, `Grenade_Task_055cd8` and
//! `Grenade_Explode_055fca`
//! (`asm/enemies/projectiles_grenade_mortar_055b96.s`), with the aiming at
//! `$05E172`.

use super::{anim, banner, collision, explosion, fort, hits, items, motion, pickup, platforms, player_death, rng, slug, soldier, sound, tasks, trig, turret, video};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{enemy_grenade as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn mode(m: &mut impl Memory) -> u8 {
    m.read_u8(L::MODE)
}

fn spins(m: &mut impl Memory) -> bool {
    L::MODE_SPIN.contains(&mode(m))
}

/// Creates the grenade below `thrower` (same X, `THROW_DY` lower, same
/// mirroring and trajectory). Returns the new task. Original:
/// `Grenade_SpawnFromThrower_055bce`.
pub fn spawn_from(m: &mut impl Memory, thrower: u32) -> u32 {
    m.spend(204);
    let g = tasks::spawn(m, L::TASK, L::PARENT);
    let x = m.read_u16(thrower + L::X);
    let y = m.read_u16(thrower + L::Y).wrapping_add(L::THROW_DY);
    m.write_u16(g + L::X, x);
    m.write_u16(g + L::Y, y);
    for f in [L::FACING, L::KIND] {
        let v = m.read_u8(thrower + f);
        m.write_u8(g + f, v);
    }
    g
}

/// Creates mortar `t`'s shell at its position (`MORTAR_DY` lower), with its
/// mirroring and variant. Returns the new task. Original:
/// `Mortar_SpawnFromParent_056438`.
pub fn mortar_spawn(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(190);
    let g = tasks::spawn(m, L::MORTAR_TASK, L::PARENT);
    for f in [L::X, L::Y] {
        let v = m.read_u16(t + f);
        m.write_u16(g + f, v);
    }
    for f in [L::FACING, L::VARIANT] {
        let v = m.read_u8(t + f);
        m.write_u8(g + f, v);
    }
    let y = m.read_u16(g + L::Y).wrapping_add(L::MORTAR_DY);
    m.write_u16(g + L::Y, y);
    g
}

/// Angle (1/256 of a turn) to the chest of the player in the search box; `None`
/// if there is none. Also returns the player. Original: `$05E172` (C =
/// none).
pub fn angle_to_player(m: &mut impl Memory, t: u32) -> Option<(u8, u32)> {
    m.spend(32);
    let p = pickup::player_in_box(m, t, L::AIM_BOX);
    let cost = if branch(m, p.is_none()) { 36 } else { 148 };
    m.spend(cost);
    let p = p?;
    let dx = m.read_u16(p + L::X).wrapping_sub(m.read_u16(t + L::X));
    let dy = m.read_u16(p + L::Y).wrapping_add(L::AIM_DY).wrapping_sub(m.read_u16(t + L::Y));
    Some((banner::atan2(m, dx, dy), p))
}

/// Rounds the aiming angle to eighths of a turn and brings the four diagonals a
/// little closer to the horizontal.
fn round_angle(m: &mut impl Memory, a: u16) -> u16 {
    m.spend(52);
    let a = (a + ((a & 0x10) << 1)) & 0xE0;
    if taken(m, a & 0x60 == 0x20, 22) {
        return (a + 8) & 0xF8;
    }
    m.spend(8);
    if taken(m, a & 0x60 == 0x60, 22) {
        return (a - 8) & 0xF8;
    }
    a
}

fn traj(kind: u8) -> u32 {
    L::TRAJ + u32::from(kind) * L::TRAJ_STRIDE
}

/// Setup: attributes, the trajectory from the table (or the one aimed at the
/// player), graphics and script. Original: `Grenade_Task_055cd8`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112 + 92 + 100);
    let f = m.read_u8(t + L::FLAGS_6B);
    m.write_u8(t + L::FLAGS_6B, f | L::FLAGS_6B_BIT4);
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    let row = traj(m.read_u8(t + L::KIND));
    let mut vx = m.read_u16(row);
    let left = m.read_u8(t + L::FACING) & L::FACING_LEFT != 0;
    if taken(m, left, 12) {
        vx = vx.wrapping_neg();
    }
    m.write_u16(t + L::VEL_X, vx);
    m.write_u16(t + L::ACC_X, 0);
    for (k, f) in [L::ACC_Y, L::VEL_Y, L::MOVE].into_iter().enumerate() {
        let v = m.read_u16(row + 2 + 2 * k as u32);
        m.write_u16(t + f, v);
    }
    let aimed = mode(m) == L::MODE_AIMED;
    if taken(m, aimed, 28) {
        m.write_u8(t + L::FACING, 0);
        let target = angle_to_player(m, t);
        branch(m, target.is_some());
        let Some((a, _)) = target else {
            m.spend(10);
            return gone(m);
        };
        m.spend(78 + 76);
        let v = m.read_u16(row) as i16;
        let r = v.wrapping_add(v >> 2);
        taken(m, r < 0, 4);
        let r = r.wrapping_abs();
        let a = round_angle(m, u16::from(a));
        m.write_u16(t + L::ANGLE, a);
        let (x, y) = trig::polar(m, a, r);
        m.write_u16(t + L::VEL_X, x as u16);
        m.write_u16(t + L::VEL_Y, y as u16);
        m.write_u16(t + L::ACC_X, 0);
        m.write_u16(t + L::ACC_Y, 0);
    }
    for g in L::GFX {
        anim::alloc_entry(m, t, g);
    }
    let p = m.read_u16(t + L::PAL_A);
    m.write_u16(t + L::PAL, p);
    let md = mode(m);
    // Three checks in a row (modes 3, 1 and 2).
    m.spend(100);
    for (k, md_k) in [L::MODE_SPIN[1], L::MODE_SPIN[0], L::MODE_AIMED].into_iter().enumerate() {
        if k > 0 {
            m.spend(20);
        }
        if taken(m, md == md_k, if k == 2 { 90 } else { 102 }) {
            break;
        }
        if k == 2 {
            m.spend(36);
        }
    }
    if spins(m) || md == L::MODE_AIMED {
        if md != L::MODE_AIMED {
            m.write_u8(t + L::FACING, 0);
        }
        let a = (m.read_u16(t + L::ANGLE) >> 3) & 0x1F;
        m.write_u16(t + L::ANGLE, a);
        anim::start(m, t, L::SCRIPT_SPIN);
    } else {
        anim::start(m, t, L::SCRIPT);
    }
    m.write_u32(t + L::ATTACKS, L::ATTACKS_FLY);
    slug::clear_flags13(m, t);
    let y = m.read_u16(t + L::Y);
    m.write_u16(t + L::START_Y, y);
    set_handler(m, t, L::FLY);
    fly(m)
}

/// Takes 1/32 from `v` (never leaving it unchanged if not 0, for X).
fn brake(v: u16, at_least_one: bool) -> u16 {
    let mut d = (v as i16) >> 5;
    if at_least_one && d == 0 {
        d = 1;
    }
    v.wrapping_sub(d as u16)
}

/// Original: `Grenade_Task_055cd8+$1A2`.
pub fn fly(m: &mut impl Machine) -> Flow {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, JSR, RTS};
    // `lea` + `move.l a1,(a6)`: change of handler.
    const SET: u32 = 16 + 12;
    let t = m.task_register();
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    let mv = m.read_u16(t + L::MOVE);
    m.spend(16);
    if mv == L::MOVE_ROLL {
        m.spend(BN + 16);
        let f = m.read_u8(t + L::FLAGS_13);
        m.write_u8(t + L::FLAGS_13, f | L::ROLLING);
    } else {
        m.spend(BT + 12 + if mv == 0 { BN } else { BT });
    }
    m.spend(JSR);
    let stop = mv == L::MOVE_ROLL || mv == 0;
    let landed = if stop {
        motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, at.1))
    } else {
        motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at))
    };
    m.spend(if landed { BN + SET } else { BT } + if stop { BRA } else { 0 } + JSR);
    if landed {
        set_handler(m, t, L::EXPLODE);
    }
    // On landing, the original leaves in `d2` the Y with the new fraction in
    // the low byte, and looks up the tile with it.
    let (x, mut y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    if landed {
        y = (y & 0xFF00) | u16::from(m.read_u8(t + crate::layout::collision::SUB_Y));
    }
    let k = turret::kind_at(m, t, x, y);
    m.spend(8);
    if k == L::TILE_SOLID {
        m.spend(BT);
        return explode(m);
    }
    m.spend(BN + 20);
    if mode(m) == L::MODE_AIMED {
        m.spend(BT);
    } else {
        m.spend(BN + 12 + 12);
        if m.read_u16(t + L::Y) >= m.read_u16(t + L::START_Y) {
            m.spend(BT);
        } else {
            m.spend(BN + 12 + 16 + 12 + 12);
            let vy = m.read_u16(t + L::VEL_Y);
            m.write_u16(t + L::VEL_Y, brake(vy, false));
            let vx = m.read_u16(t + L::VEL_X);
            if vx != 0 {
                m.spend(BN + 16 + if (vx as i16) >> 5 != 0 { BT } else { BN + 4 } + 12);
                m.write_u16(t + L::VEL_X, brake(vx, true));
            } else {
                m.spend(BT);
            }
        }
    }
    m.spend(4 + 16 + 8 + 8 + 16 + 14 + 22 + 20);
    let i = u32::from(m.read_u8(L::FRAME) & 3) * 2;
    let field = u32::from(m.read_u16(L::PAL_FIELDS + i));
    let p = m.read_u16(t + field);
    m.write_u16(t + L::PAL, p);
    // Two checks (mode 3 and mode 1), each with its `atan2`.
    let md = mode(m);
    let spin = spins(m);
    m.spend(if md == L::MODE_SPIN[1] { BN } else { BT } + 20 + if md == L::MODE_SPIN[0] { BN } else { BT });
    if spin {
        m.spend(12 + 12 + 14 + 14 + JSR);
        let vx = ((m.read_u16(t + L::VEL_X) as i16) >> 4) as u16;
        let vy = ((m.read_u16(t + L::VEL_Y) as i16) >> 4) as u16;
        let a = u16::from(banner::atan2(m, vx, vy)) >> 3;
        m.spend(12 + 12);
        m.write_u16(t + L::ANGLE, a);
    }
    m.spend(JSR);
    anim::step(m, t);
    m.spend(JSR);
    hits::run_attack_list(m, t);
    let struck = m.read_u8(t + L::FLAGS_13) & L::ATTACK_HIT != 0;
    m.spend(16 + if struck { BN + SET } else { BT } + JSR);
    if struck {
        set_handler(m, t, L::EXPLODE_QUIET);
    }
    let hit = fort::hit_side(m, t).is_some();
    m.spend(if hit { BN + SET } else { BT } + 16);
    if hit {
        set_handler(m, t, L::EXPLODE_HIT);
    }
    let stop_all = m.read_u8(L::STOP_ALL) != 0;
    m.spend(if stop_all { BN + SET } else { BT } + 4 + 16 + JSR);
    if stop_all {
        set_handler(m, t, L::EXPLODE_QUIET);
    }
    let gone = items::out_of_view_seen(m, t, Some(L::PROBE_BOX));
    m.spend(if gone { BN + SET } else { BT } + RTS);
    if gone {
        set_handler(m, t, L::GONE);
    }
    Flow::Return
}

fn finale(m: &mut impl Machine, attr: u16, prio: u16, snd: u16) -> Flow {
    let t = m.task_register();
    m.spend(if snd == L::SOUND_NONE { 72 } else { 82 });
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_PRIO_KEEP) | prio);
    sound::play(m, snd);
    blast(m)
}

/// Explodes against the ground. Original: `Grenade_Explode_055fca`.
pub fn explode(m: &mut impl Machine) -> Flow {
    finale(m, L::ATTR_GROUND, L::PRIO_BACK, L::SOUND)
}

/// Explodes in the air when hit. Original: `Grenade_Explode_055fca+$24`.
pub fn explode_hit(m: &mut impl Machine) -> Flow {
    finale(m, L::ATTR_AIR, L::PRIO_HIT, L::SOUND)
}

/// Explodes in the air without sound (it hit something or the scene says so).
/// Original: `Grenade_Explode_055fca+$48`.
pub fn explode_quiet(m: &mut impl Machine) -> Flow {
    finale(m, L::ATTR_AIR, L::PRIO_BACK, L::SOUND_NONE)
}

/// Stops doing damage, releases its sprites and becomes the explosion.
/// Original: `Grenade_Explode_055fca+$68`.
pub fn blast(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    m.write_u32(t + L::HITBOX, L::NONE);
    let f = m.read_u8(t + L::FLAGS_13);
    m.write_u8(t + L::FLAGS_13, f & !L::BLAST_CLEAR);
    video::release_task_entries(m, t);
    explosion::start(m, 1)
}

/// Lost: removes its children and itself. Original: `$056058`.
pub fn gone(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

/// Mortar shell: rolls on the ground slowing down (faster on slopes) and
/// explodes when it stops or turns back, on hitting or being hit, or when the
/// scene says so. Original: `Mortar_Shell_Task_05646c`.
pub fn mortar_shell(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(328);
    anim::alloc_entry(m, t, L::MORTAR_GFX);
    m.write_u32(t + L::ATTACKS, L::MORTAR_ATTACKS);
    slug::clear_flags13(m, t);
    slug::clear_flags13(m, t);
    let f = m.read_u8(t + L::FLAGS_13);
    m.write_u8(t + L::FLAGS_13, f | 1 << 5);
    let hp = soldier::by_difficulty(m, t, L::MORTAR_HP);
    m.write_u16(t + L::HP, hp);
    anim::set_attr(m, t, L::MORTAR_ATTR);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_PRIO_KEEP) | L::MORTAR_PRIO);
    player_death::set_vx_facing(m, t, L::MORTAR_SHELL_VX);
    m.write_u16(t + L::VEL_Y, L::MORTAR_SHELL_VY);
    m.write_u16(t + L::ACC_Y, L::MORTAR_SHELL_AY);
    m.write_u16(t + L::ACC_X, 0);
    anim::start(m, t, L::MORTAR_SCRIPT);
    set_handler(m, t, L::MORTAR_ROLL);
    mortar_roll(m)
}

/// Original: `Mortar_Shell_Task_05646c+$7A`.
pub fn mortar_roll(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let air = collision::probe_floor_regs(m);
    if taken(m, air, 26) {
        soldier::fall(m, t);
    } else {
        m.spend(34);
        soldier::move_ground(m, t);
        mortar_friction(m, t);
    }
    // Explodes when its speed no longer points where it faces.
    let vx = m.read_u16(t + L::VEL_X) as i16;
    let left = m.read_u8(t + L::FACING) & L::FACING_LEFT != 0;
    m.spend(28 + 8);
    let stopped = if branch(m, left) {
        vx <= 0
    } else {
        m.spend(10);
        vx >= 0
    };
    when(m, t, stopped, L::MORTAR_BLAST);
    m.spend(16 + 48 + 32 + 36 + 16);
    let go = m.read_u8(t + L::FLAGS_5A) & 1 << 5 != 0;
    when(m, t, go, L::MORTAR_BLAST);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let go = m.read_u8(t + L::FLAGS_13) & L::ATTACK_HIT != 0;
    when(m, t, go, L::MORTAR_BLAST);
    let f = m.read_u8(t + L::FLAGS_13);
    m.write_u8(t + L::FLAGS_13, f & !(1 << 3));
    let go = fort::dead(m, t);
    when(m, t, go, L::MORTAR_BLAST);
    let go = items::out_of_view_seen(m, t, Some(L::MORTAR_BOX));
    when(m, t, go, L::MORTAR_GONE);
    Flow::Return
}

/// Friction: `+$28` loses 1/256 (at least 1) and the slope pushes it. Original:
/// `$0563F4`.
pub fn mortar_friction(m: &mut impl Machine, t: u32) {
    m.spend(12 + 20 + 16);
    let vx = m.read_u16(t + L::VEL_X);
    if taken(m, vx != 0, 22 + 12) {
        let mut d = (vx as i16) >> 8;
        if taken(m, d == 0, 4) {
            d = 1;
        }
        m.write_u16(t + L::VEL_X, vx.wrapping_sub(d as u16));
    }
    let k = collision::slope_class_regs(m, t);
    if taken(m, k != 0, 8) {
        let cost = if branch(m, k >= 3) { 4 } else { 14 } + 8 + 12;
        m.spend(cost);
        let mut d = L::SLOPE_PUSH[usize::from(k >= 3)];
        if taken(m, k & 1 == 0, 4) {
            d = d.wrapping_neg();
        }
        let vx = m.read_u16(t + L::VEL_X).wrapping_sub(d);
        m.write_u16(t + L::VEL_X, vx);
    }
}

/// Estalla. Original: `$05659C`.
pub fn mortar_blast(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    sound::play(m, L::MORTAR_BLAST_SOUND);
    video::release_task_entries(m, t);
    anim::set_attr(m, t, L::MORTAR_BLAST_ATTR);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_PRIO_KEEP) | L::MORTAR_BLAST_PRIO);
    explosion::start(m, 5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_to_octants() {
        let round = |a| round_angle(&mut crate::mem::TestRam::default(), a);
        assert_eq!(round(0x00), 0x00);
        assert_eq!(round(0x0F), 0x00);
        assert_eq!(round(0x10), 0x28);
        assert_eq!(round(0x40), 0x40);
        assert_eq!(round(0x60), 0x58);
        assert_eq!(round(0xF0), 0x00);
    }

    #[test]
    fn brake_x_never_stalls() {
        assert_eq!(brake(0x10, true), 0x0F);
        assert_eq!(brake(0x40, true), 0x3E);
        // `asr.w #5` rounds towards −∞: −16 >> 5 = −1, so −16 − (−1) = −15.
        assert_eq!(brake(0xFFF0, false), 0xFFF1);
        // Below 32, without the minimum of 1, a positive speed does not change.
        assert_eq!(brake(0x10, false), 0x10);
    }
}

/// Mortar projectile launch (called by the script): speed in its facing, rise
/// and gravity. The original asks for a random number and overwrites it at once
/// with `move.w #$7F,d0`, so X always gains `$40`. Original:
/// `AnimOp08_MortarShell_19cb32` (`$29CB32`).
pub fn mortar_launch(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    player_death::set_vx_facing(m, t, L::MORTAR_VX);
    m.write_u16(t + L::VEL_Y, L::MORTAR_VY);
    m.write_u16(t + L::ACC_Y, L::MORTAR_AY);
    m.write_u16(t + L::ACC_X, 0);
    rng::next_regs(m);
    let vx = m.read_u16(t + L::VEL_X).wrapping_add(L::MORTAR_DX);
    m.write_u16(t + L::VEL_X, vx);
    let mut r = m.regs();
    r.d[0] = (r.d[0] & 0xFFFF_0000) | u32::from(vx);
    m.set_regs(r);
    Flow::Return
}

//! Player pistol bullet: leaves at the angle set by the shooter (plus the
//! spread of the setting), flies straight and, on hitting the ground or
//! something, or at the end of its life, explodes or is lost.
//!
//! Original: `PlayerGrenade_SpawnB_03093a` (and its loop `$030B28`),
//! `PlayerGrenade_SpawnFromVehicle_0308b0`, `PlayerGrenade_Spawn_0308c2`,
//! `Vehicle_JmpDeploy_045FDE`, `PlayerGrenade_ExplodeGround_030bb6`,
//! `PlayerGrenade_ExplodeAir_030bd6`, `JmpToScheduler_030bf6` and
//! `PlayerGrenade_AngleFromSpread_030bfe` (`asm/player/tables_fx_030696.s`).

use crate::cycles::{branch, BRA, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JMP_ABS, JSR, RTS};
use super::{anim, hits, items, manual_icons, motion, slug, tasks, trig};
use crate::layout::{bullet as L, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

fn set_bits(m: &mut impl Memory, a: u32, bits: u8, on: bool) {
    let v = m.read_u8(a);
    m.write_u8(a, if on { v | bits } else { v & !bits });
}

/// Small spread: the two low bits of `spread`, from -2 to +1. Original:
/// `PlayerGrenade_AngleFromSpread_030bfe`.
pub fn small_spread(angle: u16, spread: u8) -> u16 {
    (angle.wrapping_add(u16::from(spread & 3)).wrapping_sub(2)) & 0xFF
}

/// Fan spread (test mode and setting 5): from -8 to +6 in steps of 2, mirrored
/// by bit 3.
fn fan_spread(angle: u16, spread: u8) -> u16 {
    let mut d = u16::from(spread);
    if d & 8 != 0 {
        d = !d & 7;
    }
    let d = ((d + 4) & 7).wrapping_sub(4).wrapping_mul(2);
    d.wrapping_add(angle) & 0xFF
}

/// Launch angle (1/256 of a turn) for base angle `angle` and `spread`, by
/// setting.
pub fn launch_angle(m: &mut impl Memory, angle: u16, spread: u8) -> u16 {
    /// Body and `rts` of `$030BFE`, with its `jsr` and the `bra` back.
    const SMALL: u32 = JSR + 60 + BRA;
    let debug = m.read_u8(L::DEBUG) & L::DEBUG_SPREAD != 0;
    let layout = m.read_u8(L::CONTROL_LAYOUT);
    // The chain of comparisons goes in this order.
    let k = [5, 1, 3, 2, 0].iter().position(|&l| l == layout);
    if debug {
        m.spend(BN);
    } else {
        // One comparison (20) per setting until it finds its own.
        m.spend(BT + match k {
            Some(i) => i as u32 * (20 + BT) + 20 + BN,
            None => 5 * (20 + BT),
        });
    }
    if debug || layout == 5 {
        m.spend(32 + if spread & 8 == 0 { BT } else { BN + 12 } + 46);
        return fan_spread(angle, spread);
    }
    match layout {
        1 => {
            m.spend(52 + SMALL);
            let a = angle.wrapping_add(u16::from(spread & 1) * 2).wrapping_sub(1) & 0xFF;
            small_spread(a, spread)
        }
        2 | 3 => {
            m.spend(SMALL);
            small_spread(angle, spread)
        }
        0 => {
            m.spend(58);
            (angle.wrapping_add((u16::from(spread) + 4) & 7).wrapping_sub(4)) & 0xFF
        }
        _ => angle,
    }
}

/// Movement step with collision on the bullet's position. Returns whether it
/// hit something solid, the surface type and the cell. Original: `$027CEE`.
fn step(m: &mut impl Machine, t: u32) -> (bool, u8, u8) {
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    let mut out = (false, 0, 0);
    motion::on_entity_pos(m, t, |m| {
        let (hit, s) = motion::move_e_probe_surface(m, t, at);
        out = (hit, s.kind, s.raw);
        hit
    });
    out
}

/// Bullet start. Original: `PlayerGrenade_SpawnB_03093a`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(304);
    copy_source(m, t);
    m.write_u32(t + L::ATTACKS, L::ATTACK_LIST);
    slug::clear_flags13(m, t);
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    spawn_flash(m, t);
    m.write_u16(t + L::GFX_FIELD, L::GFX);
    anim::alloc_entry(m, t, L::GFX);
    start_script(m, t, L::SCRIPTS);
    launch(m, t)
}

/// Variants with another graphic and another script table: the graphic comes
/// first and the attack list last. Original:
/// `PlayerGrenade_SpawnFromVehicle_0308b0` (graphic `GFX_VEHICLE`) and
/// `PlayerGrenade_Spawn_0308c2` (graphic `GFX`).
pub fn start_alt(m: &mut impl Machine, gfx: u16) -> Flow {
    let t = m.task_register();
    m.spend(if gfx == L::GFX_VEHICLE { 42 } else { 32 } + 224 + 56);
    m.write_u16(t + L::GFX_FIELD, gfx);
    anim::alloc_entry(m, t, gfx);
    copy_source(m, t);
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    spawn_flash(m, t);
    start_script(m, t, L::SCRIPTS_ALT);
    m.write_u32(t + L::ATTACKS, L::ATTACK_LIST);
    slug::clear_flags13(m, t);
    launch(m, t)
}

/// Copies the angle and burst left by the shooter and flags the bullet.
fn copy_source(m: &mut impl Memory, t: u32) {
    let angle = m.read_u8(t + L::ANGLE_SRC);
    m.write_u8(t + L::ANGLE, angle);
    let burst = m.read_u8(t + L::BURST_SRC);
    m.write_u8(t + L::BURST, burst);
    set_bits(m, t + L::FLAGS_6B, L::BULLET_FLAG, true);
}

fn spawn_flash(m: &mut impl Memory, t: u32) {
    let flash = tasks::spawn(m, L::FLASH, t);
    anim::copy_sprite_pos(m, t, flash);
}

/// Script from the `scripts` table by angle.
fn start_script(m: &mut impl Memory, t: u32, scripts: u32) {
    let base = u16::from(m.read_u8(t + L::ANGLE)) & L::ANGLE_MASK;
    let script = m.read_u32(scripts + u32::from(base >> 4) * 4);
    if !branch(m, script == L::NO_SCRIPT) {
        m.spend(JSR);
        anim::start(m, t, script);
    }
}

/// Leaves: no inherited movement, angle with the spread, one step back for odd
/// bursts, speed and the turn with the arm; continues in the loop. Original:
/// `PlayerGrenade_SpawnB_03093a__L0309ae`.
pub fn launch(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(56);
    let base = u16::from(m.read_u8(t + L::ANGLE)) & L::ANGLE_MASK;
    let burst = m.read_u8(t + L::BURST);
    manual_icons::stop_motion(m, t);
    let spread = m.read_u8(t + L::SPREAD);
    let a = launch_angle(m, base, spread);
    let parent = m.read_u32(t + L::PARENT);
    m.spend(40);
    if !branch(m, burst & 1 == 0) {
        m.spend(52);
        // Odd bursts leave one step behind.
        let (dx, dy) = trig::polar(m, a, L::NUDGE);
        let left = m.read_u8(parent + L::FACING) & L::FACING_LEFT != 0;
        m.spend(if left { BN + 4 } else { BT } + 40);
        let dx = if left { dx.wrapping_neg() } else { dx };
        m.write_u16(t + L::VEL_X, dx as u16);
        m.write_u16(t + L::VEL_Y, dy as u16);
        step(m, t);
    }
    m.spend(112);
    let (vx, vy) = trig::polar(m, a, L::SPEED);
    m.write_u16(t + L::VEL_X, vx as u16);
    m.write_u16(t + L::VEL_Y, vy as u16);
    let player = m.read_u32(parent + L::PARENT);
    let follow = m.read_u8(player + L::FLAGS_6B) & L::FOLLOW_FACING != 0;
    if !branch(m, !follow) {
        let f = m.read_u8(parent + L::FACING);
        m.spend(48);
        m.write_u8(t + L::FACING, f);
        if !branch(m, f & L::FACING_LEFT == 0) {
            m.spend(12);
            let v = m.read_u16(t + L::VEL_X).wrapping_neg();
            m.write_u16(t + L::VEL_X, v);
        }
    }
    m.spend(44);
    slug::clear_flags13(m, t);
    m.write_u32(t + T::HANDLER, L::RUN);
    run(m)
}

/// Original: `PlayerGrenade_SpawnB_03093a__L030b28`.
pub fn run(m: &mut impl Machine) -> Flow {
    // `lea` + `move.l a1,(a6)`: change of handler.
    const SET: u32 = 16 + 12;
    let t = m.task_register();
    m.spend(16 + JSR);
    set_bits(m, t + L::FLAGS_13, L::FRESH, true);
    let (mut hit, mut kind, mut raw) = step(m, t);
    if !hit {
        m.spend(BN + JSR);
        (hit, kind, raw) = step(m, t);
        m.spend(if hit { BN } else { BT });
    } else {
        m.spend(BT);
    }
    if hit {
        let high = raw & L::CELL_HIGH;
        let vanish = kind == L::VANISH_KIND || (high != 0 && high != L::CELL_HIGH);
        m.spend(SET + 8 + if kind == L::VANISH_KIND {
            BT
        } else {
            BN + 8 + 8 + if high == 0 { BT } else { BN + 8 + if high == L::CELL_HIGH { BT } else { BN } }
        } + if vanish { SET + BRA } else { 0 });
        m.write_u32(t + T::HANDLER, if vanish { L::GONE } else { L::EXPLODE_GROUND });
    }
    m.spend(JSR);
    anim::step(m, t);
    let fuse = m.read_u8(t + L::FUSE).wrapping_sub(1);
    m.write_u8(t + L::FUSE, fuse);
    m.spend(16 + if fuse == 0 { BN + SET } else { BT } + JSR);
    if fuse == 0 {
        m.write_u32(t + T::HANDLER, L::GONE);
    }
    hits::run_attack_list(m, t);
    let struck = m.read_u8(t + L::FLAGS_13) & L::HIT != 0;
    m.spend(16 + if struck { BN + SET } else { BT } + 4 + 16 + JSR);
    if struck {
        m.write_u32(t + T::HANDLER, L::EXPLODE_AIR);
    }
    let gone = items::out_of_view_seen(m, t, Some(L::MARGINS));
    m.spend(if gone { BN + SET } else { BT } + RTS);
    if gone {
        m.write_u32(t + T::HANDLER, L::GONE);
    }
    Flow::Return
}

/// Explosion (on the ground or in the air): creates the effect with the same
/// sprite and is removed on the next frame. Returns the effect. Original:
/// `PlayerGrenade_ExplodeGround_030bb6` / `_ExplodeAir_030bd6`.
pub fn explode(m: &mut impl Machine, in_air: bool) -> u32 {
    let t = m.task_register();
    m.spend(116);
    let fx = if in_air { L::AIR_FX } else { L::GROUND_FX };
    let (e, _) = tasks::spawn_last(m, fx, t);
    anim::copy_sprite_pos(m, t, e);
    let g = m.read_u16(t + L::GFX_FIELD);
    m.write_u16(e + L::GFX_FIELD, g);
    m.write_u32(t + T::HANDLER, L::GONE);
    e
}

/// Original: `JmpToScheduler_030bf6`.
pub fn gone(m: &mut impl Machine) -> Flow {
    m.spend(JMP_ABS);
    tasks::finish(m)
}

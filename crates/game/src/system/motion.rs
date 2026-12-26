//! Entity movement with collision against the map: speed integration, subpixel
//! advance, stopping at the screen edges and landing on ground, slopes and
//! moving platforms.
//!
//! It all works on the collision work position (`WORK_POS` and its fractions),
//! which the caller copies from and to the entity.
//! Original: `Entity_IntegrateVelocity_026814`, `Entity_MoveX_WallStop_026836`,
//! `Entity_ClampXToScreenEdge_028074`, `Entity_ApplyVelLatch_0281c8`,
//! `Entity_MoveAndCollide_D_0274b8`, `Entity_SlopeDirTest_02822c`,
//! `Entity_SlopeResolve_0275f6`, `Entity_SlopeCommit_0275b8`, `$0999CA`
//! (`asm/entity/`).

use super::collision::{self, clamp_velocity};
use super::platforms;
use crate::layout::{collision as C, motion as L, task as T};
use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, JSR, RTS};
use crate::mem::Memory;

/// Cycles of `Entity_ClampVel_0267f8` (limit ±`$800`) for the sum `v`.
fn clamp_cycles(v: u16) -> u32 {
    let v = v as i16;
    8 + if v > L::MAX_SPEED as i16 {
        BN + 4 + BRA
    } else {
        BT + 4 + 4 + if v >= (L::MAX_SPEED as i16).wrapping_neg() { BT } else { BN + 4 }
    } + RTS
}

/// Speed += acceleration on both axes, limited to ±`MAX_SPEED`. Original:
/// `Entity_IntegrateVelocity_026814`.
pub fn integrate_velocity(m: &mut impl Memory, t: u32) {
    for (v, a) in [(L::VEL_X, L::ACC_X), (C::VEL_Y, C::ACC_Y)] {
        let n = m.read_u16(t + a).wrapping_add(m.read_u16(t + v));
        m.spend(12 + 12 + JSR + clamp_cycles(n) + 12);
        m.write_u16(t + v, clamp_velocity(n, L::MAX_SPEED).0);
    }
    m.spend(RTS);
}

fn is_player(t: u32) -> bool {
    crate::layout::PLAYER_ENTITY.contains(&t)
}

/// Players do not go past the screen edges (except in the scene without edges):
/// cancels speed `vx` outwards and keeps bit 7 of `FLAGS2` = inside. Original:
/// `Entity_ClampXToScreenEdge_028074`.
pub fn clamp_to_screen(m: &mut impl Memory, t: u32, vx: u16) -> u16 {
    // Salidas: `bset`/`bclr` + `andi`/`ori #..,ccr` + `rts`.
    const EXIT: u32 = 16 + 20 + RTS;
    let x = m.read_u16(t + C::X) as i16;
    let f = m.read_u8(t + T::FLAGS2);
    let open = m.read_u8(L::SCENE) == L::OPEN_SCENE;
    let inside = open || (L::LEFT_EDGE..=L::RIGHT_EDGE).contains(&x);
    let out = if x < L::LEFT_EDGE { (vx as i16) < 0 } else { (vx as i16) > 0 };
    m.spend(20);
    if open {
        m.spend(BT + EXIT);
    } else {
        m.spend(BN + 16);
        if x < L::LEFT_EDGE {
            m.spend(BN);
        } else {
            m.spend(BT + 16 + if inside { BT } else { BN });
        }
        if !inside {
            m.spend(4 + if out { BT + 4 } else { BN + BRA } + EXIT);
        } else {
            m.spend(EXIT);
        }
    }
    if inside {
        m.write_u8(t + T::FLAGS2, f | L::INSIDE);
        return vx;
    }
    m.write_u8(t + T::FLAGS2, f & !L::INSIDE);
    if out { 0 } else { vx }
}

/// Subpixel advance: leaves in `STEP` the whole pixels moved on each axis and
/// in `NEW_SUB` the new fractions. Walls (`+$69`) cut the X speed towards them.
/// Original: `Entity_MoveX_WallStop_026836`.
pub fn advance(m: &mut impl Memory, t: u32) {
    for k in 0..2 {
        let s = m.read_u8(C::WORK_SUB[k]);
        m.write_u8(L::NEW_SUB[k], s);
    }
    m.write_u16(L::STEP[0], 0);
    let walls = m.read_u8(t + L::WALLS);
    let mut vx = m.read_u16(t + L::VEL_X);
    m.spend(20 + 20 + 12 + 12 + 16 + wall_cycles(walls, vx));
    if (walls & L::WALL_RIGHT != 0 && (vx as i16) > 0) || (walls & L::WALL_LEFT != 0 && (vx as i16) < 0) {
        vx = 0;
    }
    // Scene 1: the original skips a dead block (`bra` after the `bne`).
    m.note_d3_d4(Some((0, 0xFFFF)), None);
    let scene = m.read_u8(L::SCENE);
    m.spend(4 + 20 + if scene != L::LOCKED_SCENE { BT } else { BN + BRA });
    // In the pit scene the players do not move below the edge.
    let pit_scene = scene == L::PIT_SCENE;
    let y = m.read_u16(t + C::Y) as i16;
    let pit = pit_scene && is_player(t) && y >= L::PIT_Y;
    m.spend(20 + if pit_scene { BN + player_cycles(t) + if is_player(t) { 16 + if y >= L::PIT_Y { BN + 4 } else { BT } } else { 0 } } else { BT });
    if pit {
        vx = 0;
    }
    let slug_free = m.read_u8(t + L::SLUG_FLAGS) & L::SLUG_FREE != 0;
    let edges = is_player(t) || (t == L::SLUG && !slug_free);
    // Player (`$026922`), the held Slug (`$02A276`, C = 1) or nobody?
    m.spend(edge_test_cycles(t, slug_free));
    if edges {
        m.spend(JSR);
        vx = clamp_to_screen(m, t, vx);
    }
    let mut vy = m.read_u16(t + C::VEL_Y);
    m.spend(4 + 4 + 12 + 4 + 4 + 12 + 22 + 12 + 4 + 12 + 12 + 20);
    m.spend(if pit_scene {
        BN + player_cycles(t) + if is_player(t) { 16 + if y >= L::PIT_Y { BN + 8 + if (vy as i16) > 0 { BN + 4 } else { BT } } else { BT } } else { 0 }
    } else {
        BT
    });
    if pit && (vy as i16) > 0 {
        vy = 0;
    }
    for (k, v) in [vx, vy].into_iter().enumerate() {
        let n = u16::from(m.read_u8(L::NEW_SUB[k])).wrapping_add(v);
        m.write_u8(L::NEW_SUB[k], n as u8);
        m.write_u16(L::STEP[k], ((n as i16) >> 8) as u16);
    }
    m.spend(4 + 4 + 12 + 22 + 12 + JSR + RTS);
    apply_latch(m, t);
}

/// Cycles of the wall check of `$026836` (`+$69` against the sign of `vx`),
/// from the first `beq`.
fn wall_cycles(walls: u8, vx: u16) -> u32 {
    let vx = vx as i16;
    if walls & L::WALL_RIGHT != 0 {
        if vx > 0 {
            return BN + 4 + BN + 4 + BRA;
        }
        BN + 4 + BT + left_wall_cycles(walls, vx)
    } else {
        BT + left_wall_cycles(walls, vx)
    }
}

fn left_wall_cycles(walls: u8, vx: i16) -> u32 {
    16 + if walls & L::WALL_LEFT == 0 { BT } else { BN + 4 + if vx >= 0 { BT } else { BN + 4 } }
}

/// Cycles of "does it bump into the screen edges?" (`cmpa` with both players
/// and the Slug, and `$02A276` for the latter) up to the `jsr` of the limit.
fn edge_test_cycles(t: u32, slug_free: bool) -> u32 {
    if t == crate::layout::PLAYER_ENTITY[0] {
        6 + BT
    } else if t == crate::layout::PLAYER_ENTITY[1] {
        6 + BN + 6 + BT
    } else if t != L::SLUG {
        6 + BN + 6 + BN + 6 + BT + BRA
    } else {
        6 + BN + 6 + BN + 6 + BN + JSR + 16 + if slug_free { BN + 20 + BRA } else { BT + 20 } + RTS + if slug_free { BT + BRA } else { BN + BRA }
    }
}

/// Cycles of the pit's "is it a player?" (`cmpa` with both players and the
/// `bra` if not), after the first `bne` not taken.
fn player_cycles(t: u32) -> u32 {
    if t == crate::layout::PLAYER_ENTITY[0] {
        6 + BT
    } else if t == crate::layout::PLAYER_ENTITY[1] {
        6 + BN + 6 + BT
    } else {
        6 + BN + 6 + BN + BRA
    }
}

/// In the push scene (with the scroll pushing) dy is not scaled; on gentle
/// slopes it is, to 2/3. Original: `Entity_ScaleDyForGravity_02800e`.
pub fn scale_dy(m: &mut impl Memory, t: u32, dy: u16) -> u16 {
    let g = m.read_u16(t + L::GRAVITY);
    m.spend(16);
    if g == L::GENTLE_UP {
        m.spend(BT);
    } else {
        m.spend(BN + 16);
        if g != L::GENTLE_DOWN {
            m.spend(BN + RTS);
            return dy;
        }
        m.spend(BT);
    }
    let push_scene = m.read_u8(L::SCENE) == L::PUSH_SCENE;
    m.spend(20);
    if push_scene {
        let push = m.read_u16(L::PUSH_ACTIVE) != 0;
        m.spend(BN + 16);
        if push {
            m.spend(BT + RTS);
            return dy;
        }
        m.spend(BN);
    } else {
        m.spend(BT);
    }
    m.spend(4 + 70 + 22 + 4 + RTS);
    ((i32::from(dy as i16) * L::GENTLE_SCALE) >> 8) as u16
}

/// One frame's advance along the slope: the X step comes from the speed (cut by
/// walls and screen edges) and the Y step depends on the ground slope (`+$34`):
/// none on the flat; the same as X on a gentle slope; ×64 in subpixels on the
/// 45° one. Leaves the steps in `STEP` and the fractions in `NEW_SUB`.
/// Original: `Entity_MoveXY_Probe_026992`.
pub fn advance_on_slope(m: &mut impl Memory, t: u32) {
    for k in 0..2 {
        let s = m.read_u8(C::WORK_SUB[k]);
        m.write_u8(L::NEW_SUB[k], s);
    }
    m.write_u16(L::STEP[0], 0);
    let walls = m.read_u8(t + L::WALLS);
    let mut vx = m.read_u16(t + L::VEL_X);
    m.spend(20 + 20 + 12 + 12 + 16 + wall_cycles(walls, vx));
    if (walls & L::WALL_RIGHT != 0 && (vx as i16) > 0) || (walls & L::WALL_LEFT != 0 && (vx as i16) < 0) {
        vx = 0;
    }
    // Scene 1: dead block as in `advance`.
    m.note_d3_d4(Some((0, 0xFFFF)), None);
    let scene = m.read_u8(L::SCENE);
    m.spend(4 + 20 + if scene != L::LOCKED_SCENE { BT } else { BN + BRA });
    let slug_free = m.read_u8(t + L::SLUG_FLAGS) & L::SLUG_FREE != 0;
    let edges = is_player(t) || (t == L::SLUG && !slug_free);
    m.spend(edge_test_cycles(t, slug_free));
    if edges {
        m.spend(JSR);
        vx = clamp_to_screen(m, t, vx);
    }
    m.spend(4 + JSR);
    let vx = scale_dy(m, t, vx);
    let n = u16::from(m.read_u8(L::NEW_SUB[0])).wrapping_add(vx);
    m.write_u8(L::NEW_SUB[0], n as u8);
    m.write_u16(L::STEP[0], ((n as i16) >> 8) as u16);
    m.spend(4 + 12 + 4 + 4 + 12 + 22 + 12 + JSR);
    apply_latch(m, t);
    let dx = m.read_u16(L::STEP[0]);
    let g = m.read_u16(t + L::GRAVITY);
    let neg = (g as i16) < 0;
    let signed = |v: u16| if neg { v.wrapping_neg() } else { v };
    m.spend(12 + 4 + 12 + 8);
    // Absolute value (`eor`/`sub` with the sign) and the comparisons.
    let abs_cycles = BN + 4 + BN + if neg { BN + 4 } else { BT } + 4 + 4 + 8;
    let no_vertical = m.read_u8(t + L::FLAGS_5B) & L::NO_VERTICAL != 0;
    let vertical_cycles = 16 + if no_vertical { BN + 12 } else { BT } + BRA;
    match (g as i16).unsigned_abs() {
        // Without a slope (in the air) or flat: on the flat it does not advance
        // in X either.
        _ if g == L::NO_SLOPE || (g as i16).unsigned_abs() == L::SLOPE_FLAT => {
            if g != L::NO_SLOPE {
                m.spend(abs_cycles + BN + 8 + BN + 8 + BT + 12 + vertical_cycles);
                m.write_u16(L::STEP[0], 0);
            } else {
                m.spend(BT + vertical_cycles);
            }
            if no_vertical {
                m.write_u16(L::STEP[1], 0);
            }
        }
        0 => {
            m.spend(BN + 4 + BT + 12 + BRA);
            m.write_u16(L::STEP[1], 0)
        }
        a if a == L::SLOPE_GENTLE => {
            m.spend(abs_cycles + BN + 8 + BT + 4 + 4 + 12 + BRA);
            m.write_u16(L::STEP[1], signed(dx))
        }
        a if a == L::SLOPE_STEEP => {
            m.spend(abs_cycles + BT + 12 + 8 + 18 + 4 + 4 + 4 + 4 + 12 + 22 + 12 + BRA);
            let n = u16::from(m.read_u8(L::NEW_SUB[1])).wrapping_add(signed(dx.wrapping_shl(6)));
            m.write_u8(L::NEW_SUB[1], n as u8);
            m.write_u16(L::STEP[1], ((n as i16) >> 8) as u16);
        }
        _ => debug_assert!(false, "unknown slope"),
    }
    let pit_scene = m.read_u8(L::SCENE) == L::PIT_SCENE;
    let low = (m.read_u16(t + C::Y) as i16) >= L::PIT_FLOOR;
    let down = (m.read_u16(L::STEP[1]) as i16) > 0;
    m.spend(20 + if !pit_scene {
        BT
    } else {
        BN + if t == crate::layout::PLAYER_ENTITY[0] {
            6 + BT
        } else if t == crate::layout::PLAYER_ENTITY[1] {
            6 + BN + 6 + BT
        } else {
            6 + BN + 6 + BN + BRA
        } + if is_player(t) { 16 + if !low { BT } else { BN + 16 + if down { BN + 12 + 12 + 20 + 20 } else { BT } } } else { 0 }
    } + RTS);
    let pit = pit_scene && is_player(t) && low && down;
    if pit {
        m.write_u16(L::STEP[0], 0);
        m.write_u16(L::STEP[1], 0);
        for k in 0..2 {
            let s = m.read_u8(C::WORK_SUB[k]);
            m.write_u8(L::NEW_SUB[k], s);
        }
    }
}

/// Sign of a speed as stored by the latch (0, 1 or `$FFFF`).
fn sign(v: u16) -> u16 {
    match (v as i16).signum() {
        0 => 0,
        1 => 1,
        _ => 0xFFFF,
    }
}

/// If the X advance had been blocked in the direction of the speed, this frame
/// does not move in X; the latches last one frame. Original:
/// `Entity_ApplyVelLatch_0281c8`.
pub fn apply_latch(m: &mut impl Memory, t: u32) {
    let lx = m.read_u16(L::LATCH[0]);
    let ly = m.read_u16(L::LATCH[1]);
    let (vx, vy) = (m.read_u16(t + L::VEL_X), m.read_u16(t + C::VEL_Y));
    // Each latch: sign of the speed (`ext`/`swap`/`or`) and compare; the Y one
    // does nothing on a match (the original branches the same way).
    let check = |l: u16, v: u16| {
        12 + if l == 0 { BT } else { BN + 12 + 4 + 4 + if v == 0 { BT } else { BN + 4 } + 4 + 4 + 4 + 12 }
    };
    m.spend(4 + check(lx, vx) + check(ly, vy));
    if lx != 0 {
        m.spend(if sign(vx) == lx { BN + 12 + 12 } else { BT });
    }
    if ly != 0 {
        m.spend(if sign(vy) == ly { BN } else { BT });
    }
    m.spend(12 + 12 + RTS);
    if lx != 0 && sign(vx) == lx {
        m.write_u16(L::STEP[0], 0);
        m.write_u8(L::NEW_SUB[0], 0);
    }
    m.write_u16(L::LATCH[0], 0);
    m.write_u16(L::LATCH[1], 0);
}

/// Surface under a point: map tile or, if there is a moving platform, the
/// platform type. Leaves the platform in `PLATFORM_UNDER`.
#[derive(Debug, Clone, Copy)]
pub struct Surface {
    /// Raw map cell (the `d7` the original leaves).
    pub raw: u8,
    pub kind: u8,
    pub record: u32,
    pub at: (u16, u16),
    /// Leftover of `d5` (see [`platforms::find_under_d5`]).
    pub d5: u16,
}

/// Original: the block `$027DB2` + `$09993C` repeated in the collision code.
pub fn surface(m: &mut impl Memory, t: u32, x: u16, y: u16, at: (u16, u16)) -> Surface {
    m.spend(JSR);
    let tile = collision::lookup_tile(m, t, x, y);
    m.spend(JSR);
    let (platform, d5) = platforms::find_under_d5(m, t, x, y);
    // `move.b d6,PLATFORM_UNDER`, `cmpi.b #$F` and, on a platform, the `moveq`s
    // and the `lea` of its tile.
    m.spend(16 + 8 + if platform.is_some() { BN + 4 * 4 + 20 + BRA } else { BT });
    m.write_u8(C::PLATFORM_UNDER, platform.map_or(0x0F, |p| p.1));
    if let Some((depth, _)) = platform {
        m.note_d3_d4(Some((0, 0xFFFF)), Some((u32::from(depth), 0xFFFF)));
    }
    match platform {
        Some((depth, _)) => Surface { raw: tile.raw, kind: L::PLATFORM_KIND, record: C::PLATFORM_TILE, at: (0, depth), d5 },
        None => Surface { raw: tile.raw, kind: tile.kind, record: tile.record, at: tile.frac.unwrap_or(at), d5 },
    }
}

/// Does the entity move away from slope `slope` (not landing) at its current
/// speed? Original: `Entity_SlopeDirTest_02822c` (C = it moves away).
pub fn leaving_slope(m: &mut impl Memory, t: u32, slope: u32) -> bool {
    let vx = m.read_u16(t + L::VEL_X) as i16;
    let mut vy = m.read_u16(t + C::VEL_Y) as i16;
    // Entry `movem`, reads, and the exit (`movem` + C + `rts`).
    const EXIT: u32 = 20 + 20 + RTS;
    m.spend(20 + 12 + 12 + 8);
    let (leave, c) = match m.read_u16(slope) {
        0 => (vy > 0, BN + 4 + if vy > 0 { BT } else { BN + BRA }),
        0xFFFF => (true, BT + 8 + BT),
        d if (d as i16) > 0 => {
            let steep = d == L::STEEP_UP;
            if steep {
                vy = vy.wrapping_mul(4);
            }
            let r = vy.wrapping_sub(vx) > 0;
            (r, BT + 8 + BN + 4 + BN + 8 + if steep { BN + 8 } else { BT } + 4 + if r { BT } else { BN + BRA })
        }
        d => {
            let steep = d == L::STEEP_DOWN;
            if steep {
                vy = vy.wrapping_mul(4);
            }
            let r = vy.wrapping_add(vx) > 0;
            (r, BT + 8 + BN + 4 + BT + 8 + if steep { BN + 8 } else { BT } + 4 + if r { BT } else { BN })
        }
    };
    m.spend(c + EXIT);
    leave
}

/// Ground height of a slope: on slope cells looks 8 or 16 pixels lower, takes
/// the gravity of the tile type and adjusts `y` to the height of the column.
/// `Ok((y, column))` = lands; `Err((y, cell))` = does not (held object without
/// gravity), with `y` already lowered and the cell looked at (what is left in
/// `d3`/`d4`). Original: `Entity_SlopeResolve_0275f6` /
/// `Entity_SlopeTail_02772c`.
pub(crate) fn slope_floor(m: &mut impl Memory, t: u32, x: u16, y: u16, mut s: Surface) -> Result<(u16, u16), (u16, (u16, u16))> {
    // The types in the order the original compares them.
    const ORDER: [u8; 21] = [
        0x0C, 0x0D, 0x0E, 0x0F, 0x1C, 0x1D, 0x1E, 0x1F, 0x34, 0x2C, 0x2D, 0x2E, 0x2F, 0x3C, 0x3D, 0x3E, 0x3F, 0x20, 0x21,
        0x30, 0x31,
    ];
    let mut y = y;
    let drop = match s.kind {
        0x0C..=0x0F | 0x1C..=0x1F | 0x34 | 0x20 | 0x21 | 0x30 | 0x31 => 8,
        0x2C..=0x2F | 0x3C..=0x3F => 16,
        _ => 0,
    };
    m.spend(match ORDER.iter().position(|&k| k == s.kind) {
        Some(p) => p as u32 * (8 + BN) + 8 + BT + if p >= 17 { BRA + 4 } else if p >= 9 { 4 + 4 } else { 4 },
        None => 21 * (8 + BN) + BRA,
    });
    if drop != 0 {
        y = y.wrapping_add(drop);
        s = surface(m, t, x, y, s.at);
    }
    let table = m.read_u32(s.record + L::T_SLOPE);
    let g = m.read_u16(table);
    m.write_u16(t + C::GRAVITY, g);
    let g2 = m.read_u16(table + L::T_GRAVITY2);
    m.write_u16(t + L::GRAVITY2, g2);
    // Table, gravities and the two forbidden slopes (`trap #15`).
    m.spend(16 + 16 + 20 + 16 + BT + 16 + BT + 16);
    let inside = m.read_u8(t + T::FLAGS2) & L::INSIDE != 0;
    if inside {
        m.spend(BN + 16 + if g == C::NO_GRAVITY { BN } else { BT });
    } else {
        m.spend(BT);
    }
    if inside && g == C::NO_GRAVITY {
        m.spend(20 + RTS);
        return Err((y, s.at));
    }
    m.spend(4 + 8 + 14 + 4 + 20 + RTS);
    let h = m.read_u16(table + 2 + u32::from(s.at.0.wrapping_mul(2)));
    Ok((y.wrapping_add(s.at.1).wrapping_sub(h), s.at.0))
}

/// Moves the work position by this frame's step and checks for landing. Returns
/// whether it touched ground. `at` = column and row the original leaves if it
/// does not look at the map (register leftovers). Original:
/// `Entity_MoveAndCollide_D_0274b8__L0274cc`.
pub fn land(m: &mut impl Memory, t: u32, mut at: (u16, u16)) -> bool {
    m.spend(JSR);
    at = platforms::apply_camera_work_at(m, t, at);
    let wx = m.read_u16(C::WORK_POS[0]);
    let wy = m.read_u16(C::WORK_POS[1]);
    let x = wx.wrapping_add(m.read_u16(L::STEP[0]));
    m.spend(3 * 12 + JSR);
    let ahead = collision::lookup_tile(m, t, x, wy);
    if let Some(f) = ahead.frac {
        at = f;
    }
    m.spend(match L::WALL_KINDS.iter().position(|&k| k == ahead.kind) {
        Some(p) => p as u32 * (8 + BN) + 8 + BT + 16 + 12 + 12,
        None => 8 * (8 + BN) + BRA,
    });
    if L::WALL_KINDS.contains(&ahead.kind) {
        let s = m.read_u8(t + C::STATE);
        m.write_u8(t + C::STATE, s | L::HIT_WALL);
        m.write_u16(L::STEP[0], 0);
        m.write_u8(L::NEW_SUB[0], 0);
    }
    let x = wx.wrapping_add(m.read_u16(L::STEP[0]));
    let mut y = wy.wrapping_add(m.read_u16(L::STEP[1])).wrapping_sub(1);
    m.spend(4 * 12 + 8);
    let s = surface(m, t, x, y, at);
    let up = (m.read_u16(t + C::VEL_Y) as i16) > 0;
    m.spend(8 + if s.kind == L::CEILING_KIND { BN + 12 + if up { BN + 12 } else { BT } } else { BT });
    if s.kind == L::CEILING_KIND && up {
        m.write_u16(t + C::VEL_Y, 0);
    }
    m.spend(JSR);
    let hit = collision::test_masks(m, s.record, s.d5, s.at.0, s.at.1);
    if hit.is_none() {
        m.spend(BT + COMMIT);
    }
    if let Some(hit) = hit {
        let slope = m.read_u32(hit + L::T_SLOPE);
        m.spend(BN + 16 + crate::cycles::BSR);
        let leave = leaving_slope(m, t, slope);
        m.spend(if leave { BN + COMMIT } else { BT + 16 + JSR });
        if !leave {
            match slope_floor(m, t, x, y, Surface { record: hit, ..s }) {
                Ok((floor, col)) => {
                    m.spend(BN + 8 + 12 + 12 + 12 + 8 + 14 + 12 + 16 + 16 + JSR + 20 + RTS);
                    m.write_u16(C::WORK_POS[0], x);
                    m.write_u16(C::WORK_POS[1], floor.wrapping_add(1));
                    m.write_u8(C::WORK_SUB[0], 0);
                    let sub = m.read_u8(slope + L::T_SUB_Y + u32::from(col));
                    m.write_u8(C::WORK_SUB[1], sub);
                    let st = m.read_u8(t + C::STATE);
                    m.write_u8(t + C::STATE, st | C::ON_FLOOR);
                    let p = m.read_u8(C::PLATFORM_UNDER);
                    set_platform(m, t, p);
                    return true;
                }
                Err((dropped, _)) => {
                    m.spend(BT + COMMIT);
                    y = dropped
                }
            }
        }
    }
    m.write_u16(C::WORK_POS[0], x);
    m.write_u16(C::WORK_POS[1], y.wrapping_add(1));
    for k in 0..2 {
        let v = m.read_u8(L::NEW_SUB[k]);
        m.write_u8(C::WORK_SUB[k], v);
    }
    false
}

/// Stores in the entity the platform it stands on (low nibble of the identifier
/// byte). Leaves in `d7` the high nibble, above the tile cell. Original:
/// `$0999CA`.
pub fn set_platform(m: &mut impl Memory, t: u32, id: u8) {
    m.spend(12 + 8 + 8 + 4 + 12 + RTS);
    let v = m.read_u8(t + L::ID);
    m.note_tile(v & 0xF0);
    m.write_u8(t + L::ID, (v & 0xF0) | (id & 0x0F));
}

/// One frame of movement with collision: removes its own gravity, integrates
/// the speed, advances and checks for landing. Original:
/// `Entity_MoveAndCollide_D_0274b8`. `row` = row the original leaves in `d4`
/// (in case it does not look at the map; `advance` leaves the column at 0).
pub fn move_and_collide(m: &mut impl Memory, t: u32, row: u16) -> bool {
    m.write_u16(t + C::GRAVITY, C::NO_GRAVITY);
    m.write_u16(t + L::GRAVITY2, C::NO_GRAVITY);
    // Falls into `land` without a `jsr` (`$0274CC`).
    m.spend(12 + 12 + JSR);
    integrate_velocity(m, t);
    m.spend(JSR);
    advance(m, t);
    land(m, t, (0, row))
}

/// Like [`move_and_collide`] but the vertical speed is only limited upwards,
/// and on landing it stops. Original: `Entity_MoveFall_027464`.
pub fn move_fall(m: &mut impl Memory, t: u32, row: u16) -> bool {
    m.write_u16(t + C::GRAVITY, C::NO_GRAVITY);
    m.write_u16(t + L::GRAVITY2, C::NO_GRAVITY);
    let vx = m.read_u16(t + L::ACC_X).wrapping_add(m.read_u16(t + L::VEL_X));
    m.spend(12 + 12 + 12 + 12 + JSR + clamp_cycles(vx) + 12);
    m.write_u16(t + L::VEL_X, clamp_velocity(vx, L::MAX_SPEED).0);
    let mut vy = m.read_u16(t + C::ACC_Y).wrapping_add(m.read_u16(t + C::VEL_Y));
    m.spend(12 + 12 + if (vy as i16) > 0 { BT } else { BN + JSR + clamp_cycles(vy) } + 12 + JSR);
    if (vy as i16) <= 0 {
        vy = clamp_velocity(vy, L::MAX_SPEED).0;
    }
    m.write_u16(t + C::VEL_Y, vy);
    advance(m, t);
    m.spend(JSR);
    let landed = land(m, t, (0, row));
    if landed {
        m.spend(BN + 12 + 12 + 20 + RTS);
        m.write_u16(t + C::ACC_Y, 0);
        m.write_u16(t + C::VEL_Y, 0);
        return true;
    }
    m.spend(BT + 20 + RTS);
    false
}

/// Runs `step` on the entity's position: copies it to the work area and back
/// afterwards (with whatever `step` says). Original: the wrappers `$027C2A`
/// (with `$027444`) and `$027D50` (with `$02773C`).
pub fn on_entity_pos<M: Memory>(m: &mut M, t: u32, step: impl FnOnce(&mut M) -> bool) -> bool {
    // All the wrappers cost the same: base of `a5`, four copies in, the `jsr`,
    // the `bcs`, four back and the exit with C.
    m.spend(4 + 4 * 20 + JSR);
    let x = m.read_u16(t + C::X);
    let y = m.read_u16(t + C::Y);
    m.write_u16(C::WORK_POS[0], x);
    m.write_u16(C::WORK_POS[1], y);
    for (w, f) in C::WORK_SUB.into_iter().zip([C::SUB_X, C::SUB_Y]) {
        let v = m.read_u8(t + f);
        m.write_u8(w, v);
    }
    let c = step(m);
    m.spend(if c { BT } else { BN } + 4 * 20 + 20 + RTS);
    let (x, y) = (m.read_u16(C::WORK_POS[0]), m.read_u16(C::WORK_POS[1]));
    m.write_u16(t + C::X, x);
    m.write_u16(t + C::Y, y);
    for (w, f) in C::WORK_SUB.into_iter().zip([C::SUB_X, C::SUB_Y]) {
        let v = m.read_u8(w);
        m.write_u8(t + f, v);
    }
    c
}

/// Movement with collision "E" (rising): advances and, if the new point is
/// solid, it is going up and the tile type does not forbid it, rests on the
/// surface. Returns whether it did. `at` = column and row the original leaves
/// if it does not look at the map. Original: `Entity_MoveAndCollide_E_02773c`
/// (with `Entity_SlopeCommit_0275b8`).
pub fn move_e(m: &mut impl Memory, t: u32, at: (u16, u16)) -> bool {
    move_e_at(m, t, at).0
}

/// [`move_e`] also returning the cell the original leaves in `d3`/`d4` (used by
/// the next pass when called twice).
pub fn move_e_at(m: &mut impl Memory, t: u32, mut at: (u16, u16)) -> (bool, (u16, u16)) {
    m.spend(JSR);
    at = platforms::apply_camera_work_at(m, t, at);
    m.spend(JSR);
    integrate_velocity(m, t);
    m.spend(JSR);
    advance(m, t);
    // `$026836` clears `d3`.
    at.0 = 0;
    let x = m.read_u16(C::WORK_POS[0]).wrapping_add(m.read_u16(L::STEP[0]));
    let mut y = m.read_u16(C::WORK_POS[1]).wrapping_add(m.read_u16(L::STEP[1])).wrapping_sub(1);
    m.spend(4 * 12 + 4);
    let s = surface(m, t, x, y, at);
    let mut left = s.at;
    // Not resting: `jmp Entity_CommitPos_02759a`.
    const NO: u32 = 8 + COMMIT;
    m.spend(8);
    let solid = s.kind != 0 && {
        let b = super::slope::solid_bit_d5(m, s.record, s.d5, s.at.0, s.at.1);
        m.spend(BN + JSR + solid_bit_cycles(b));
        b
    };
    if s.kind == 0 {
        m.spend(BT + NO);
    } else if !solid {
        m.spend(BT + NO);
    }
    if solid {
        let step = m.read_u16(L::STEP[1]);
        let dir = if step != 0 { step } else { m.read_u16(t + C::VEL_Y) };
        m.spend(BN + 16 + if step != 0 { BN + 16 + BRA } else { BT + 12 });
        let climb = (dir as i16) < 0 && m.read_u8(s.record + L::T_NO_CLIMB) == 0;
        if (dir as i16) >= 0 {
            m.spend(BT + NO);
        } else {
            m.spend(BN + 16 + if climb { BN + 8 + 16 + JSR } else { BT + NO });
        }
        if climb {
            let slope = m.read_u32(s.record + L::T_SLOPE);
            match slope_floor(m, t, x, y, s) {
                Ok((floor, col)) => {
                    // `Entity_SlopeCommit_0275b8` after the slope, with
                    // `$0999CA` (counted by `set_platform`).
                    m.spend(BN + 8 + 12 + 12 + 12 + 8 + 14 + 12 + 16 + 16 + JSR + 20 + RTS);
                    m.write_u16(C::WORK_POS[0], x);
                    m.write_u16(C::WORK_POS[1], floor.wrapping_add(1));
                    m.write_u8(C::WORK_SUB[0], 0);
                    let sub = m.read_u8(slope + L::T_SUB_Y + u32::from(col));
                    m.write_u8(C::WORK_SUB[1], sub);
                    let st = m.read_u8(t + C::STATE);
                    m.write_u8(t + C::STATE, st | C::ON_FLOOR);
                    let p = m.read_u8(C::PLATFORM_UNDER);
                    set_platform(m, t, p);
                    return (true, left);
                }
                Err((dropped, at2)) => {
                    m.spend(BT + COMMIT);
                    y = dropped;
                    left = at2;
                }
            }
        }
    }
    m.write_u16(C::WORK_POS[0], x);
    m.write_u16(C::WORK_POS[1], y.wrapping_add(1));
    for k in 0..2 {
        let v = m.read_u8(L::NEW_SUB[k]);
        m.write_u8(C::WORK_SUB[k], v);
    }
    (false, left)
}

/// Like [`move_e`] but without resting: advances and only says whether the cell
/// under the feet is solid and the tile type allows it (ignoring the direction
/// of movement). Original: `$0277C4`.
pub fn move_e_probe(m: &mut impl Memory, t: u32, at: (u16, u16)) -> bool {
    move_e_probe_surface(m, t, at).0
}

/// [`move_e_probe`] also returning the surface looked at (the original leaves
/// its type in `d0` and the cell in `d7`).
pub fn move_e_probe_surface(m: &mut impl Memory, t: u32, mut at: (u16, u16)) -> (bool, Surface) {
    m.spend(JSR);
    at = platforms::apply_camera_work_at(m, t, at);
    m.spend(JSR);
    integrate_velocity(m, t);
    m.spend(JSR);
    advance(m, t);
    // `$026836` clears `d3`.
    at.0 = 0;
    let x = m.read_u16(C::WORK_POS[0]).wrapping_add(m.read_u16(L::STEP[0]));
    let y = m.read_u16(C::WORK_POS[1]).wrapping_add(m.read_u16(L::STEP[1])).wrapping_sub(1);
    m.spend(4 * 12 + 4);
    let s = surface(m, t, x, y, at);
    m.spend(8);
    let hit = if s.kind == 0 {
        m.spend(BT + 8);
        false
    } else {
        let solid = super::slope::solid_bit_d5(m, s.record, s.d5, s.at.0, s.at.1);
        m.spend(BN + JSR + solid_bit_cycles(solid));
        if !solid {
            m.spend(BT + 8);
            false
        } else {
            let climb = m.read_u8(s.record + L::T_NO_CLIMB) == 0;
            m.spend(BN + 16 + if climb { BN + JSR + 16 + 20 + RTS } else { BT + 8 });
            climb
        }
    };
    m.spend(COMMIT);
    m.write_u16(C::WORK_POS[0], x);
    m.write_u16(C::WORK_POS[1], y.wrapping_add(1));
    for k in 0..2 {
        let v = m.read_u8(L::NEW_SUB[k]);
        m.write_u8(C::WORK_SUB[k], v);
    }
    (hit, s)
}

/// Cycles of `Entity_CommitPos_02759a` (new position, fractions and C = 0).
const COMMIT: u32 = 12 + 8 + 12 + 20 + 20 + 20 + RTS;

/// Cycles of `CollMap_TestSolidBit_027e62` (or `$027E7E`) with its result.
pub fn solid_bit_cycles(solid: bool) -> u32 {
    12 + 14 + 4 + 4 + 8 + if solid { BN } else { BT } + 20 + RTS
}

/// Movement with collision "C" (walking on the ground): integrates, advances
/// along the slope and, if the new point is a platform or a tile with the same
/// slope it is on, accepts it. Returns whether it was blocked (wall or change
/// of slope), without moving. Original: `Entity_MoveAndCollide_C_0272a8` (C =
/// bloqueado).
pub fn move_c(m: &mut impl Memory, t: u32) -> bool {
    use crate::layout::slope as S;
    // Bloqueado: `ori #$11,ccr` + `rts`.
    const BLOCKED: u32 = 20 + RTS;
    m.spend(JSR);
    integrate_velocity(m, t);
    m.spend(JSR);
    advance_on_slope(m, t);
    m.spend(JSR);
    platforms::apply_camera_work(m, t);
    let (wx, wy) = (m.read_u16(S::WORK_POS[0]), m.read_u16(S::WORK_POS[1]));
    let x = wx.wrapping_add(m.read_u16(S::STEP[0]));
    let y = wy.wrapping_sub(1).wrapping_add(m.read_u16(S::STEP[1]));
    // The original first looks at the tile under the feet without moving and
    // tests its masks, but does not use the result (it only takes time).
    m.spend(12 + 12 + 4 + JSR);
    let here = collision::lookup_tile(m, t, wx, wy.wrapping_sub(1));
    m.spend(12 + 12 + JSR);
    let (kind, mut slope) = if platforms::step_onto(m, t, x, y) {
        m.spend(BN + 4 * 5 + 20 + 4 + 16 + 26 + BRA);
        let table = m.read_u32(S::PLATFORM_TILE + S::T_SLOPE);
        let sub = m.read_u8(table + S::S_SUB_Y);
        m.write_u8(S::NEW_SUB[1], sub);
        (S::PLATFORM_KIND, table)
    } else {
        // Below the map, the leftovers of `d3`/`d4`.
        let (col, row) = here.frac.unwrap_or(m.d3_d4());
        let mut rec = here.record;
        let second = m.read_u8(rec + S::T_KIND_FLAGS) == 1;
        let g2_zero = m.read_u16(t + S::GRAVITY2) == 0;
        m.spend(BT + 12 + 12 + 16 + if second { BN + 12 + if g2_zero { BN + 8 } else { BT } } else { BT } + JSR);
        if second && g2_zero {
            rec += S::SECOND_MASK;
        }
        let on_platform = super::slope::platform_bit(m, rec, col, row);
        m.spend(solid_bit_cycles(on_platform));
        if on_platform {
            m.spend(BT);
        } else {
            let solid = super::slope::solid_bit(m, rec, col, row);
            let bit = m.read_u8(0x10_0000) & 1 != 0;
            m.spend(BN + JSR + solid_bit_cycles(solid) + if solid { BT + 20 + if bit { BN } else { BT } } else { BN + 20 + if bit { BN } else { BT } + BRA });
        }
        m.spend(12 + 12 + 20 + 4 + JSR);
        let tile = collision::lookup_tile(m, t, x, y);
        let mut rec = tile.record;
        let second = m.read_u8(rec + S::T_KIND_FLAGS) == 1;
        let g_zero = m.read_u16(t + S::GRAVITY) == 0;
        m.spend(16 + if second { BN + 12 + if g_zero { BN + 8 } else { BT } } else { BT } + 20 + 16);
        if second && g_zero {
            rec += S::SECOND_MASK;
        }
        (tile.kind, m.read_u32(rec + S::T_SLOPE))
    };
    let ramp_ok = m.read_u8(t + S::FLAGS_13) & S::RAMP_OK != 0;
    m.spend(match S::RAMP_KINDS.iter().position(|&k| k == kind) {
        Some(p) => p as u32 * (8 + BN) + 8 + BT + 16 + if ramp_ok { BT } else { BN + 20 },
        None => 4 * (8 + BN) + BRA,
    });
    if S::RAMP_KINDS.contains(&kind) && !ramp_ok {
        slope = S::FLAT_SLOPE;
    }
    m.spend(8);
    if S::WALL_KINDS.contains(&kind) {
        m.spend(if kind == S::WALL_KINDS[0] { BT } else { BN + 8 + BN } + 16 + BRA + BLOCKED);
        let st = m.read_u8(t + S::STATE);
        m.write_u8(t + S::STATE, st | S::HIT_WALL);
        return true;
    }
    m.spend(BN + 8 + BT + 12 + 12);
    if m.read_u16(t + S::GRAVITY2) != m.read_u16(slope + S::S_GRAVITY2) {
        m.spend(BT + BLOCKED);
        return true;
    }
    m.spend(BN + 12 + 8);
    if m.read_u16(t + S::GRAVITY) != m.read_u16(slope) {
        m.spend(BN + BLOCKED);
        return true;
    }
    m.spend(BT + 4 + 6 * 12 + 20 + RTS);
    m.write_u16(S::WORK_POS[0], x);
    m.write_u16(S::WORK_POS[1], y.wrapping_add(1));
    for k in 0..2 {
        let v = m.read_u8(S::NEW_SUB[k]);
        m.write_u8(S::WORK_SUB[k], v);
    }
    false
}

/// [`move_c`] on the entity's position, and the depth by height. Original:
/// `Entity_ProbeRevertCcr_027AFC` (C = bloqueado).
pub fn walk_c(m: &mut impl Memory, t: u32) -> bool {
    let c = on_entity_pos(m, t, |m| move_c(m, t));
    m.spend(JSR);
    super::anim::apply_depth(m, t);
    c
}

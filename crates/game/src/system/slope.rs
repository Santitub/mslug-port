//! Collision engine "B": the movement on slopes used by vehicles (the Slug's
//! wheels). Unlike engine "D" ([`motion::move_and_collide`]) the entity is
//! already on ground here: the Y step comes from the ground's slope and, if the
//! tile type changes (another slope or a ramp it can climb), the ground is
//! probed again to stick it to the new surface.
//!
//! Everything works on the collision work position (`WORK_POS` and its
//! fractions).
//! Original: `Entity_MoveAndCollide_B_027036`, `Entity_FloorProbe_026e0a`,
//! `Entity_WallProbeBoth_027020`, `CollMap_TestSolidBitC_027e7e`,
//! `CollMap_TestPlatformBitC_027e9c`, `Entity_StepB_UpdatePos_027902`
//! (`asm/entity/`).

use super::{anim, collision, motion, platforms};
use super::motion::solid_bit_cycles;
use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, JSR, RTS};
use crate::layout::slope as L;
use crate::mem::Memory;

/// Result of the ground probe: the point already stuck to the surface, the tile
/// type and its record, the column within the cell, the height of that column
/// (what the original leaves in `d4`) and the slope table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Probe {
    pub x: u16,
    pub y: u16,
    pub kind: u8,
    pub record: u32,
    pub col: u16,
    pub height: u16,
    pub slope: u32,
}

/// Bit (`col`, `row`) of the solid mask of type `record`? Original:
/// `CollMap_TestSolidBitC_027e7e` (C).
pub fn solid_bit(m: &mut impl Memory, record: u32, col: u16, row: u16) -> bool {
    mask_bit(m, record, 0, col, row)
}

/// Like [`solid_bit`], with the mask byte read into `d5` instead of `d0`: below
/// the map the column is a leftover and the bit may fall in the rest of `d5`
/// (the X looked up, or whatever [`super::platforms::find_under_d5`] leaves;
/// the high word comes from before). Original: `$027E62` (C).
pub fn solid_bit_d5(m: &mut impl Memory, record: u32, d5: u16, col: u16, row: u16) -> bool {
    let b = m.d5_high() | u32::from(d5 & 0xFF00) | u32::from(mask_byte(m, record, 0, row));
    b & (1 << (7u16.wrapping_sub(col) & 31)) != 0
}

/// Bit (`col`, `row`) of the platform mask of type `record`? Original:
/// `CollMap_TestPlatformBitC_027e9c` (C).
pub fn platform_bit(m: &mut impl Memory, record: u32, col: u16, row: u16) -> bool {
    mask_bit(m, record, L::PLATFORM_MASK, col, row)
}

/// Byte of row `row` of the mask (plus `off`) and whether it has the bit of
/// column `col` set (counting from the left).
pub fn mask_byte(m: &mut impl Memory, record: u32, off: u32, row: u16) -> u8 {
    let mask = m.read_u32(record);
    m.read_u8(mask.wrapping_add(off).wrapping_add(row as i16 as u32))
}

/// Time of [`solid_bit`] and [`platform_bit`] (the same): counted by their
/// callers with their `jsr` (`motion` already does it with its own).
pub fn spend_mask_bit(m: &mut impl Memory, on: bool) {
    use crate::cycles::{branch, RTS};
    m.spend(12 + 14 + 4 + 4 + 8);
    branch(m, !on);
    m.spend(20 + RTS);
}

fn mask_bit(m: &mut impl Memory, record: u32, off: u32, col: u16, row: u16) -> bool {
    let b = u32::from(mask_byte(m, record, off, row));
    let bit = 7u16.wrapping_sub(col) as u32 & 31;
    b & (1 << bit) != 0
}

/// Does it touch the wall (solid or platform) at (`col`, `row`)? Original:
/// `Entity_WallProbeBoth_027020` (C; the caller ignores it).
pub fn wall_probe(m: &mut impl Memory, record: u32, col: u16, row: u16) -> bool {
    m.spend(JSR);
    let p = platform_bit(m, record, col, row);
    m.spend(solid_bit_cycles(p));
    let hit = if p {
        m.spend(BT);
        true
    } else {
        m.spend(BN + JSR);
        let s = solid_bit(m, record, col, row);
        m.spend(solid_bit_cycles(s) + if s { BT } else { BN + BRA });
        s
    };
    m.spend(RTS);
    hit
}

/// Cycles of "is it facing one way and going the other?" (`$6A` against the
/// sign of the speed) from the `cmpi.b #0,$6A` to its final branch.
fn facing_cycles(m: &mut impl Memory, t: u32) -> u32 {
    let facing = m.read_u8(t + L::FACING);
    16 + if facing == 0 { BT } else { BN + 12 + 4 + 8 + 12 + 8 + 4 + if moving_against_facing(m, t) { BT } else { BN } }
}

/// Cycles of [`may_climb`] (bits `ok` of `+$13` and `force` of `+$5B`).
fn may_climb_cycles(m: &mut impl Memory, t: u32, ok: u8, force: u8) -> u32 {
    if m.read_u8(t + L::FLAGS_13) & ok == 0 {
        return 16 + BT;
    }
    if m.read_u16(L::STEP[0]) == 0 {
        return 16 + BN + 12 + BT;
    }
    16 + BN + 12 + BN + 16 + if m.read_u8(t + L::FLAGS_5B) & force != 0 { BT } else { BN + facing_cycles(m, t) }
}

/// Is the entity facing one side and moving to the other?
fn moving_against_facing(m: &mut impl Memory, t: u32) -> bool {
    let facing = m.read_u8(t + L::FACING) as i8;
    let vx = m.read_u16(t + L::VEL_X) as i16;
    facing != 0 && (facing < 0) != (vx < 0)
}

/// Can the entity climb the ramp / step? It needs the permission in `+$13`
/// (`ok`), to be moving and, unless `+$5B` (`force`) forces it, not to be going
/// backwards.
fn may_climb(m: &mut impl Memory, t: u32, ok: u8, force: u8) -> bool {
    m.read_u8(t + L::FLAGS_13) & ok != 0
        && m.read_u16(L::STEP[0]) != 0
        && (m.read_u8(t + L::FLAGS_5B) & force != 0 || !moving_against_facing(m, t))
}

fn set_state(m: &mut impl Memory, t: u32, bit: u8, on: bool) {
    let s = m.read_u8(t + L::STATE);
    m.write_u8(t + L::STATE, if on { s | bit } else { s & !bit });
}

/// Sticks the point to the ground surface: from the work position minus column
/// `col` (and plus row `row`) of the starting cell, looks at a point offset by
/// the direction of movement and by the new slope (`new_slope`) against the
/// current one; on slope cells it goes down 8 or 16 pixels, takes the gravity
/// from the slope table and adjusts Y to the column's height. Original:
/// `Entity_FloorProbe_026e0a`.
pub fn floor_probe(m: &mut impl Memory, t: u32, new_slope: u32, col: u16, row: u16) -> Probe {
    let step = m.read_u16(L::STEP[0]);
    let dir = if step != 0 { step } else { m.read_u16(t + L::VEL_X) };
    m.spend(16 + 16 + if step != 0 { BN + 16 + BRA } else { BT + 12 }
        + if dir == 0 { BT + 16 } else if (dir as i16) > 0 { BN + BT } else { BN + BN + 16 + BRA });
    let table = match dir as i16 {
        0 => L::PROBE_NONE,
        d if d > 0 => L::PROBE_RIGHT,
        _ => L::PROBE_LEFT,
    };
    let g = m.read_u16(t + L::GRAVITY);
    let mut k: u32 = match g as i16 {
        _ if g == L::NO_SLOPE || g == 0 => 8,
        v if v > 0 => 0,
        _ => 0x10,
    };
    m.spend(4 + 16 + if g == L::NO_SLOPE {
        BT + 4
    } else if g == 0 {
        BN + 12 + BT + 4
    } else if (g as i16) > 0 {
        BN + 12 + BN + BT
    } else {
        BN + 12 + BN + BN + 4 + BRA
    });
    let s = m.read_u16(new_slope);
    m.spend(8 + 8 + if s == L::NO_SLOPE { BT + 4 } else if (s as i16) < (g as i16) { BN + 12 + BN + 4 } else { BN + 12 + BT });
    if s == L::NO_SLOPE || (s as i16) < (g as i16) {
        k += 4;
    }
    let dx = m.read_u16(table + k);
    let dy = m.read_u16(table + k + 2);
    let x = m.read_u16(L::WORK_POS[0]).wrapping_sub(col).wrapping_add(dx);
    let mut y = m.read_u16(L::WORK_POS[1]).wrapping_sub(1).wrapping_add(row).wrapping_add(dy);
    m.spend(14 + 14 + 12 + 12 + 5 * 4);
    let mut surf = motion::surface(m, t, x, y, (col, row));
    // Chain of `cmpi.b`/`beq`: deep (9), deeper (8), ramps (4).
    let chain = |i: usize| i as u32 * (8 + BN) + 8 + BT;
    let ramp_ok = m.read_u8(t + L::FLAGS_13) & L::RAMP_OK != 0;
    let drop = if let Some(i) = L::DEEP_KINDS.iter().position(|&k| k == surf.kind) {
        m.spend(chain(i));
        8
    } else if let Some(i) = L::DEEPER_KINDS.iter().position(|&k| k == surf.kind) {
        m.spend(chain(9 + i) + 4);
        16
    } else if let Some(i) = L::RAMP_KINDS.iter().position(|&k| k == surf.kind) {
        m.spend(chain(17 + i) + 16 + if ramp_ok { BN + BRA } else { BT });
        if ramp_ok { 8 } else { 0 }
    } else {
        m.spend(21 * (8 + BN) + BRA);
        0
    };
    if drop != 0 {
        m.spend(4);
        y = y.wrapping_add(drop);
        surf = motion::surface(m, t, x, y, surf.at);
    }
    let slope = m.read_u32(surf.record + L::T_SLOPE);
    let g = m.read_u16(slope);
    // The two flat-slope traps (`trap #15`) never trigger.
    m.spend(16 + 16 + 20 + 16 + BT + 16 + BT + 8 + 14 + 8 + 4 + RTS);
    m.write_u16(t + L::GRAVITY, g);
    let g2 = m.read_u16(slope + L::S_GRAVITY2);
    m.write_u16(t + L::GRAVITY2, g2);
    let col = surf.at.0;
    let height = m.read_u16(slope + L::S_HEIGHTS + u32::from(col.wrapping_mul(2)));
    Probe { x, y: y.wrapping_sub(height), kind: surf.kind, record: surf.record, col, height, slope }
}

/// One frame of movement on slopes. Returns whether it probed the ground again
/// (the original's C: the surface has changed). `at` = column and row the
/// original leaves if it does not look at the map (register leftovers).
/// Original: `Entity_MoveAndCollide_B_027036`.
pub fn move_b(m: &mut impl Memory, t: u32, at: (u16, u16)) -> bool {
    move_ab(m, t, at, false)
}

/// Copy of engine B at `$026B56` (engine "A"): does the same and only lacks a
/// dead `bra`. Original: `Entity_MoveAndCollide_A_026b56`.
pub fn move_a(m: &mut impl Memory, t: u32, at: (u16, u16)) -> bool {
    move_ab(m, t, at, true)
}

fn move_ab(m: &mut impl Memory, t: u32, at: (u16, u16), a: bool) -> bool {
    m.spend(JSR);
    motion::integrate_velocity(m, t);
    m.spend(JSR);
    motion::advance_on_slope(m, t);
    // `$026992` clears `d3` (the column left if the map is not looked at).
    m.spend(JSR);
    let at = platforms::apply_camera_work_at(m, t, (0, at.1));
    let (wx, wy) = (m.read_u16(L::WORK_POS[0]), m.read_u16(L::WORK_POS[1]).wrapping_sub(1));
    m.spend(12 + 12 + 4 + JSR);
    let here = collision::lookup_tile(m, t, wx, wy);
    let (sx, sy) = (m.read_u16(L::STEP[0]), m.read_u16(L::STEP[1]));
    let (x, y) = (wx.wrapping_add(sx), wy.wrapping_add(sy));
    m.spend(12 + 12 + JSR);
    // Starting cell (for the probe), new type and slope table.
    let (from, kind, mut slope);
    if platforms::step_onto(m, t, x, y) {
        m.spend(BN + 5 * 4 + 20 + 4 + 16 + 26 + BRA);
        from = (0, 0);
        kind = L::PLATFORM_KIND;
        slope = m.read_u32(L::PLATFORM_TILE + L::T_SLOPE);
        let sub = m.read_u8(slope + L::S_SUB_Y);
        m.write_u8(L::NEW_SUB[1], sub);
    } else {
        let flat = m.read_u16(t + L::GRAVITY) == 0;
        from = here.frac.unwrap_or(at);
        // The original tests the masks of the starting tile and does not use
        // the result (it only takes time).
        let second_here = m.read_u8(here.record + L::T_KIND_FLAGS) == 1;
        let rec_here = here.record + if second_here && flat { L::SECOND_MASK } else { 0 };
        m.spend(BT + 12 + 12 + 16 + if second_here { BN + 12 + if flat { BN + 8 } else { BT } } else { BT } + JSR);
        let on_platform = platform_bit(m, rec_here, from.0, from.1);
        m.spend(solid_bit_cycles(on_platform));
        if on_platform {
            m.spend(BT);
        } else {
            let solid = solid_bit(m, rec_here, from.0, from.1);
            m.spend(BN + JSR + solid_bit_cycles(solid) + if solid { BT } else if a { BN } else { BN + BRA });
        }
        m.spend(12 + 12 + 20 + 4 + JSR);
        let ahead = collision::lookup_tile(m, t, x, y);
        let col = ahead.frac.unwrap_or(from).0;
        let mut record = ahead.record;
        let second = m.read_u8(record + L::T_KIND_FLAGS) == 1;
        m.spend(16 + if second { BN + 12 } else { BT });
        if second && flat {
            m.spend(BN + 12);
            let steps = if (sx as i16) >= 0 { L::STEP_UP_RIGHT } else { L::STEP_UP_LEFT };
            let pos = steps.iter().position(|&k| k == ahead.kind);
            m.spend(if (sx as i16) >= 0 { BN } else { BT } + match pos {
                Some(p) => p as u32 * (8 + BN) + 8 + BT,
                None => 2 * (8 + BN) + BRA,
            });
            let climb = pos.is_some() && may_climb(m, t, L::STEP_OK, L::STEP_FORCE);
            if pos.is_some() {
                let c = may_climb_cycles(m, t, L::STEP_OK, L::STEP_FORCE);
                m.spend(c);
            }
            if climb {
                m.spend(16 + BRA);
                set_state(m, t, L::ON_RAMP, true);
            } else {
                m.spend(8);
                record += L::SECOND_MASK;
            }
        } else if second {
            m.spend(BT);
        }
        m.spend(16 + 22 + 20);
        kind = ahead.kind;
        slope = m.read_u32(record + L::T_SLOPE);
        let sub = m.read_u8(slope + L::S_SUB_Y + u32::from(col));
        m.write_u8(L::NEW_SUB[1], sub);
    }
    // Ramps: only climbed facing them and with permission; otherwise, flat.
    let (up, down) = if (sx as i16) >= 0 { (L::RAMP_A, L::RAMP_B) } else { (L::RAMP_B, L::RAMP_A) };
    m.spend(12 + if (sx as i16) >= 0 { BN } else { BT });
    m.spend(match [0x20u8, 0x30, 0x21, 0x31].iter().position(|&k| k == kind) {
        Some(p) => p as u32 * (8 + BN) + 8 + BT,
        None => 4 * (8 + BN) + BRA,
    });
    if up.contains(&kind) {
        let c = may_climb_cycles(m, t, L::RAMP_OK, L::RAMP_FORCE);
        m.spend(c);
    }
    if up.contains(&kind) && may_climb(m, t, L::RAMP_OK, L::RAMP_FORCE) {
        m.spend(16 + BRA);
        set_state(m, t, L::ON_RAMP, true);
    } else if up.contains(&kind) || down.contains(&kind) {
        m.spend(20 + BRA);
        slope = L::FLAT_SLOPE;
    }
    let c = facing_cycles(m, t);
    m.spend(c);
    if !moving_against_facing(m, t) {
        m.spend(8 + if kind == L::WALL_KINDS[0] { BT } else { BN + 8 + if kind == L::WALL_KINDS[1] { BN } else { BT } });
    }
    if !moving_against_facing(m, t) && L::WALL_KINDS.contains(&kind) {
        m.spend(16 + BRA + 20 + RTS);
        set_state(m, t, L::HIT_WALL, true);
        return false;
    }
    let same2 = m.read_u16(t + L::GRAVITY2) == m.read_u16(slope + L::S_GRAVITY2);
    let same = same2 && m.read_u16(slope) == m.read_u16(t + L::GRAVITY);
    m.spend(12 + 12 + if !same2 { BT } else { BN + 8 + 12 + if same { BT } else { BN } });
    if same {
        m.spend(16 + 4 + 6 * 12 + 20 + RTS);
        set_state(m, t, L::ON_RAMP, false);
        m.write_u16(L::WORK_POS[0], x);
        m.write_u16(L::WORK_POS[1], y.wrapping_add(1));
        for k in 0..2 {
            let v = m.read_u8(L::NEW_SUB[k]);
            m.write_u8(L::WORK_SUB[k], v);
        }
        return false;
    }
    m.spend(4 + JSR);
    let p = floor_probe(m, t, slope, from.0, from.1);
    // Wall probe on the new point; the result is not used.
    m.spend(JSR);
    wall_probe(m, p.record, p.col, p.height);
    m.spend(12 + 14 + 12 + 4 + 12 + 12 + 20 + RTS);
    m.write_u8(L::WORK_SUB[0], 0);
    let sub = m.read_u8(p.slope + L::S_SUB_Y + u32::from(p.col));
    m.write_u8(L::WORK_SUB[1], sub);
    m.write_u16(L::WORK_POS[0], p.x);
    m.write_u16(L::WORK_POS[1], p.y.wrapping_add(1));
    true
}

/// [`move_b`] on the entity's position: copies it to the work area, moves,
/// returns it and applies the depth shading. Original:
/// `Entity_StepB_UpdatePos_027902` (C as in `move_b`).
pub fn move_b_entity(m: &mut impl Memory, t: u32, at: (u16, u16)) -> bool {
    let c = motion::on_entity_pos(m, t, |m| move_b(m, t, at));
    m.spend(JSR);
    anim::apply_depth(m, t);
    c
}

/// [`move_a`] on the entity's position, with the depth. Original:
/// `Entity_ProbeRevertCcr_027a92`.
pub fn move_a_entity(m: &mut impl Memory, t: u32, at: (u16, u16)) -> bool {
    let c = motion::on_entity_pos(m, t, |m| move_a(m, t, at));
    m.spend(JSR);
    anim::apply_depth(m, t);
    c
}

/// Collision engine "C": like [`move_b`] but without sticking to the new
/// ground. Advances the work position and only accepts it if still on the same
/// slope (same gravity in both tables); against a wall it sets `HIT_WALL`.
/// Returns whether it could NOT advance (the original's C). Original:
/// `Entity_MoveAndCollide_C_0272a8`.
pub fn move_c(m: &mut impl Memory, t: u32) -> bool {
    motion::move_c(m, t)
}

/// [`move_c`] on the entity's position, with the depth shading. Original:
/// `$027AFC`.
pub fn move_c_entity(m: &mut impl Memory, t: u32) -> bool {
    motion::walk_c(m, t)
}

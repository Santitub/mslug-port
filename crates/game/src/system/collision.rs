//! Collision of entities with the map: tile type under a point, test of that
//! type's 8×8 masks and probing of the ground under the feet (map or moving
//! platform).
//!
//! Each tile type (`TILE_TYPES`, 32 bytes) has two 8-row masks (solid and
//! platform), flags the entity may ask to ignore (`+$6B`) and the type that
//! replaces it in that case.
//! Original: `CollMap_LookupTile_027db2`, `CollMap_TestSolidOrPlatform_027e28`,
//! `SpritePubEffect_027EBA` (`asm/entity/collmap_hitbox_script_ops_027400.s`).

use super::{platforms, scroll};
use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, JSR, RTS};
use crate::layout::collision as L;
use crate::mem::{Machine, Memory};

/// Tile type under a point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tile {
    /// Map cell as is (with the high bits).
    pub raw: u8,
    /// Resulting type (0–63) and its record in `TILE_TYPES`.
    pub kind: u8,
    pub record: u32,
    /// Position inside the cell (x, y), if the map was looked up.
    pub frac: Option<(u16, u16)>,
}

/// Tile type at (`x`, `y`) for entity `t` (below the screen, type 0). Original:
/// `CollMap_LookupTile_027db2`.
pub fn lookup_tile(m: &mut impl Memory, t: u32, x: u16, y: u16) -> Tile {
    m.spend(4 * 4 + 8);
    let (mut cell, frac) = if (y as i16) > L::MAP_BOTTOM {
        m.spend(BT + 4);
        m.note_d0_d1(Some((0, 0xFFFF)), None);
        (0u8, None)
    } else {
        m.spend(BN + JSR);
        let h = scroll::test_point(m, x, y);
        m.note_d3_d4(Some((u32::from(h.frac.0), 0xFFFF)), Some((u32::from(h.frac.1), 0xFFFF)));
        m.spend(BRA);
        (h.cell, Some(h.frac))
    };
    let mut ignore = m.read_u8(t + L::IGNORE);
    m.spend(12);
    // Exit: restores `d1`/`d2` and `rts`.
    const OUT: u32 = 4 + 4 + RTS;
    loop {
        let pass = m.read_u8(t + L::GROUND) & L::GROUND_PASS != 0;
        m.spend(16 + if pass { BN + 4 + 8 + 8 + if cell & L::PASS_BITS == L::PASS_BITS { BN + 4 } else { BT } } else { BT });
        if pass && cell & L::PASS_BITS == L::PASS_BITS {
            cell = 0;
        }
        let raw = cell;
        let kind = cell & L::KIND_MASK;
        let record = L::TILE_TYPES + u32::from(kind) * L::TILE_TYPE_LEN;
        m.spend(4 + 8 + 20 + 4 + 8 + 16 + 8 + 12);
        if m.read_u8(record + L::T_FLAGS) & ignore == 0 {
            m.spend(BT + OUT);
            m.note_tile(raw);
            m.note_d0_d1(Some((u16::from(kind), 0xFF)), Some((x, 0xFFFF)));
            return Tile { raw, kind, record, frac };
        }
        ignore = 0;
        m.spend(BN + 4 + 4 + 12 + 8);
        m.note_d0_d1(Some((0, 0xFFFF)), None);
        match m.read_u8(record + L::T_NEXT) {
            0xFF => {
                m.spend(BT + OUT);
                m.note_tile(raw);
                m.note_d0_d1(None, Some((x, 0xFFFF)));
                return Tile { raw, kind: 0, record, frac };
            }
            next => {
                m.spend(BN + 4 + BRA);
                cell = next
            }
        }
    }
}

/// Is the bit at row `row`, column `col` set in either mask of type `record`?
/// Returns the record of the mask that matched (the second one is `+$10`
/// further on). Original: `CollMap_TestSolidOrPlatform_027e28`.
///
/// Below the map the column is a leftover of `d3` (e.g. `$FF`) and the
/// resulting bit (modulo 32, as the `btst` is on a register) falls outside the
/// mask byte: 8 to 15 is the high byte of `x`, whatever is left in `d5` (see
/// [`platforms::find_under_d5`]). Those above (never seen) are taken as 0.
pub fn test_masks(m: &mut impl Memory, record: u32, x: u16, col: u16, row: u16) -> Option<u32> {
    let bit = 7u16.wrapping_sub(col) & 31;
    let high = m.d5_high();
    for (i, rec) in [record, record + L::SECOND_MASK].into_iter().enumerate() {
        let mask = m.read_u32(rec);
        let b = m.read_u8(mask.wrapping_add(row as i16 as u32));
        // Reading the mask (the second one with an offset), the byte and the
        // bit.
        m.spend(if i == 0 { 12 } else { 16 } + 14 + 4 + 4 + 8);
        if (high | u32::from(x & 0xFF00) | u32::from(b)) & (1 << bit) != 0 {
            m.spend(BN + if i == 0 { BRA } else { 8 } + 20 + RTS);
            return Some(rec);
        }
        m.spend(BT);
    }
    m.spend(20 + RTS);
    None
}

/// Result of the ground probe (what the calling original code needs).
#[derive(Debug, Clone, Copy)]
pub struct Floor {
    pub in_air: bool,
    pub tile: Tile,
    /// Record and cell (column, row) tested.
    pub record: u32,
    pub at: (u16, u16),
    /// Record of the mask that matched, if any.
    pub hit: Option<u32>,
    pub platform: Option<(u16, u8)>,
}

/// Does entity `t` have ground under its feet? Looks at the map and the moving
/// platforms; leaves the platform (or `$F`) in `PLATFORM_UNDER` and, if
/// standing, sets bit 6 of `+$5A`. Original: `SpritePubEffect_027EBA` (C =
/// airborne). `frac_default` = column and row the original leaves when it does
/// not look at the map (register leftovers).
pub fn probe_floor(m: &mut impl Memory, t: u32, frac_default: (u16, u16)) -> Floor {
    let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    m.spend(12 + 12);
    probe_at(m, t, x, y, frac_default)
}

/// Like [`probe_floor`], with the feet at (`x`, `y`) instead of the entity's
/// position. Original: `SpritePubEffect_027EBA__L027ec2`.
pub fn probe_at(m: &mut impl Memory, t: u32, x: u16, y: u16, frac_default: (u16, u16)) -> Floor {
    let y = y.wrapping_sub(1);
    m.spend(4 + JSR);
    let tile = lookup_tile(m, t, x, y);
    m.spend(JSR);
    let (platform, d5) = platforms::find_under_d5(m, t, x, y);
    m.spend(16 + 8 + if platform.is_some() { BN + 4 * 4 + 20 + BRA } else { BT } + JSR);
    m.write_u8(L::PLATFORM_UNDER, platform.map_or(0x0F, |p| p.1));
    if let Some((depth, _)) = platform {
        m.note_d3_d4(Some((0, 0xFFFF)), Some((u32::from(depth), 0xFFFF)));
        m.note_d0_d1(Some((0x11, 0xFFFF)), None);
    }
    let (record, at) = match platform {
        Some((depth, _)) => (L::PLATFORM_TILE, (0, depth)),
        None => (tile.record, tile.frac.unwrap_or(frac_default)),
    };
    let hit = test_masks(m, record, d5, at.0, at.1);
    m.spend(if hit.is_some() { BN + 16 } else { BT } + 20 + RTS);
    if hit.is_some() {
        let g = m.read_u8(t + L::STATE);
        m.write_u8(t + L::STATE, g | L::ON_FLOOR);
    }
    Floor { in_air: hit.is_none(), tile, record, at, hit, platform }
}

/// Like [`probe_floor`], with the machine's `d3`/`d4` leftovers.
pub fn probe_floor_here(m: &mut impl Machine) -> bool {
    let t = m.task_register();
    let r = m.regs();
    probe_floor(m, t, (r.d[3] as u16, r.d[4] as u16)).in_air
}

/// Like [`probe_floor`], leaving `d3`/`d4` and `a1` as the original does for
/// the routines that follow. Original: `SpritePubEffect_027EBA` (C = airborne).
pub fn probe_floor_regs(m: &mut impl Machine) -> bool {
    let t = m.task_register();
    let mut r = m.regs();
    let f = probe_floor(m, t, (r.d[3] as u16, r.d[4] as u16));
    r.a[1] = f.hit.unwrap_or(f.record);
    r.d[3] = (r.d[3] & 0xFFFF_0000) | u32::from(f.at.0);
    r.d[4] = (r.d[4] & 0xFFFF_0000) | u32::from(f.at.1);
    m.set_regs(r);
    f.in_air
}

/// Class of slope `+$34` (1–4, 0 = other). Original: `$028158`.
pub fn slope_class(m: &mut impl Memory, t: u32) -> u16 {
    use crate::layout::slope_class as S;
    let v = m.read_u16(t + S::SLOPE);
    // Four chained comparisons (`cmpi` + `beq`), 14 for the one that matches.
    m.spend(24 + 10 + 16);
    let k = S::CLASSES.iter().position(|c| c.0 == v);
    m.spend(match k {
        Some(k) => k as u32 * (8 + 8) + 14,
        None => 3 * 8 + 4 * 8,
    });
    k.map_or(0, |k| S::CLASSES[k].1)
}

/// [`slope_class`] leaving `d7` = slope, like the original.
pub fn slope_class_regs(m: &mut impl Machine, t: u32) -> u16 {
    let mut r = m.regs();
    r.d[7] = (r.d[7] & 0xFFFF_0000) | u32::from(m.read_u16(t + crate::layout::slope_class::SLOPE));
    m.set_regs(r);
    slope_class(m, t)
}

/// Time of [`clamp_velocity`] (`$0267FC`, without setting up the limit).
pub fn spend_clamp(m: &mut impl Memory, v: u16, max: u16) {
    let (v, max) = (v as i16, max as i16);
    m.spend(4 + if v > max {
        BN + 4 + BRA
    } else {
        BT + 4 + 4 + if v >= max.wrapping_neg() { BT } else { BN + 4 }
    } + RTS);
}

/// Limits `v` to ±`max`. Returns the value and the limit with the sign the
/// original leaves in `d1`. Original: `ClampVelocity_0267f8`.
pub fn clamp_velocity(v: u16, max: u16) -> (u16, u16) {
    if (v as i16) > (max as i16) {
        (max, max)
    } else {
        let min = max.wrapping_neg();
        (if (v as i16) < (min as i16) { min } else { v }, min)
    }
}

/// One falling step on the working position: if the entity has gravity and
/// already stands on ground, nothing; otherwise limits the vertical speed, sets
/// the gravity acceleration and moves with collision. Returns whether it
/// touched ground (and then stops the fall). Original: `Entity_SaveRegs_0273fc`
/// / `Entity_MoveC_Tail_027400` / `..._Land_02742a`.
pub fn fall_step(m: &mut impl Machine, t: u32) -> bool {
    let mut row = m.regs().d[4] as u16;
    let flying = m.read_u16(t + L::GRAVITY) != L::NO_GRAVITY;
    m.spend(20 + 16 + if flying { BN } else { BT });
    if flying {
        m.spend(JSR);
        let col = m.regs().d[3] as u16;
        let at = platforms::apply_camera_work_at(m, t, (col, row));
        let (x, y) = (m.read_u16(L::WORK_POS[0]), m.read_u16(L::WORK_POS[1]));
        m.spend(12 + 12 + JSR);
        let f = probe_at(m, t, x, y, at);
        if !f.in_air {
            m.spend(BN + 20 + 20 + RTS);
            return true;
        }
        m.spend(BT);
        row = f.at.1;
    }
    // Limit ±`MAX_FALL` (`$0267F4`: enters through a `bra` to the `cmp`).
    let v = m.read_u16(t + L::VEL_Y) as i16;
    let max = L::MAX_FALL as i16;
    m.spend(20 + 12 + 4 + JSR + 10 + 4
        + if v > max { BN + 4 + BRA } else { BT + 4 + 4 + if v >= max.wrapping_neg() { BT } else { BN + 4 } }
        + RTS + 12 + 12 + JSR);
    let vy = clamp_velocity(m.read_u16(t + L::VEL_Y), L::MAX_FALL).0;
    m.write_u16(t + L::VEL_Y, vy);
    m.write_u16(t + L::ACC_Y, L::FALL_ACC);
    let landed = super::motion::move_and_collide(m, t, row);
    m.spend(if landed { BN + 12 + 12 } else { BT } + 20 + RTS);
    if landed {
        m.write_u16(t + L::ACC_Y, 0);
        m.write_u16(t + L::VEL_Y, 0);
        return true;
    }
    false
}

/// Fall of entity `t`: copies its position (with the fraction) to the working
/// one, takes a falling step and copies it back. Returns whether it touched
/// ground. Original: `Entity_ProbeTransformFreeCcr_027c8c`.
pub fn fall(m: &mut impl Machine, t: u32) -> bool {
    let mut r = m.regs();
    r.a[5] = L::SCRATCH_BASE;
    m.set_regs(r);
    let x = m.read_u16(t + L::X);
    let y = m.read_u16(t + L::Y);
    m.write_u16(L::WORK_POS[0], x);
    m.write_u16(L::WORK_POS[1], y);
    for (w, f) in L::WORK_SUB.into_iter().zip([L::SUB_X, L::SUB_Y]) {
        let v = m.read_u8(t + f);
        m.write_u8(w, v);
    }
    m.spend(4 + 4 * 20 + JSR);
    let landed = fall_step(m, t);
    m.spend(if landed { BT } else { BN } + 4 * 20 + 20 + RTS);
    let x = m.read_u16(L::WORK_POS[0]);
    let y = m.read_u16(L::WORK_POS[1]);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    for (w, f) in L::WORK_SUB.into_iter().zip([L::SUB_X, L::SUB_Y]) {
        let v = m.read_u8(w);
        m.write_u8(t + f, v);
    }
    landed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp() {
        assert_eq!(clamp_velocity(0x900, 0x800), (0x800, 0x800));
        assert_eq!(clamp_velocity(0x100, 0x800), (0x100, 0xF800));
        assert_eq!(clamp_velocity(0xF000, 0x800), (0xF800, 0xF800));
    }
}

/// Settles entity `t` on the ground: cuts Y to 10 bits and falls until it
/// touches ground; if it goes off the top, leaves it at the default position.
/// Original: `Entity_SnapToGround_05e7c0` (C = has touched the ground).
pub fn snap_to_ground(m: &mut impl Machine, t: u32) -> bool {
    use crate::layout::shared as S;
    let y = m.read_u16(t + S::Y) & S::Y_MASK;
    m.write_u16(t + S::Y, y);
    m.spend(16);
    loop {
        let above = (m.read_u16(t + S::Y) as i16) < 0;
        m.spend(16);
        if crate::cycles::branch(m, above) {
            m.spend(44 + RTS);
            m.write_u16(t + S::X, S::DEFAULT_POS.0);
            m.write_u16(t + S::Y, S::DEFAULT_POS.1);
            return false;
        }
        m.spend(JSR);
        let landed = fall(m, t);
        if !crate::cycles::branch(m, !landed) {
            m.spend(20 + RTS);
            return true;
        }
    }
}

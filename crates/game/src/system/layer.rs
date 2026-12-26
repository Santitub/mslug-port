//! Tiles of a scroll layer: each layer is a ring of 32×32 cells of 16 px (32
//! hardware sprites of 32 tiles) over a larger map. As it moves, the incoming
//! columns or rows are painted in VRAM, with the start row and attributes of
//! their span, and their piece of the collision map.
//!
//! The map (`scroll::C_PATH`) is {width.w, height.w, cells.l} with the cells by
//! columns, 4 bytes each (tile, attributes).
//!
//! Original: `$051C08` (whole window), `$051C82` (new column), `$051CF6` (new
//! row), `$051D84` (clipping with the map), `$051BA8` (span of the tile table),
//! `$051DE2` (write to SCB1), `$051E74` (erase), `CameraHook_Probe08_043DF4`,
//! `$043E0E`, `$043E24`, `$043E8C` (collision).

use crate::cycles::{branch, dbra, dbra_step, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, BSR, JSR, RTS};
use crate::layout::{hw, scroll as L, system as Y};
use crate::mem::Memory;

/// Piece of the map to paint: position in the ring (`ring`, in cells, still
/// without the tile base), position in the map (`map`), size and height of the
/// map (to skip columns).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub ring: (u16, u16),
    pub map: (u16, u16),
    pub size: (u16, u16),
    pub map_h: u16,
}

/// The layer's map: width, height and cells.
fn map_dims(m: &mut impl Memory, map: u32) -> (u16, u16) {
    (m.read_u16(map), m.read_u16(map + 2))
}

/// Clips a piece with the map (cells outside = not painted). `None` if nothing
/// is left. Original: `$051D84`.
pub fn clip(m: &mut impl Memory, map: u32, ring: (u16, u16), at: (u16, u16), size: (u16, u16)) -> Option<Window> {
    let (map_w, map_h) = map_dims(m, map);
    m.spend(4 + 8);
    let x = clip_axis(m, ring.0, at.0, size.0, map_w);
    let y = x.and_then(|_| {
        m.spend(4 + 12);
        clip_axis(m, ring.1, at.1, size.1, map_h)
    });
    // Both endings set or clear the carry.
    m.spend(if y.is_some() { 8 + 8 + 20 + RTS } else { 20 + RTS });
    let ((rx, mx, w), (ry, my, h)) = (x?, y?);
    Some(Window { ring: (rx, ry), map: (mx, my), size: (w, h), map_h })
}

/// One axis of [`clip`]: (ring, map, cells) within `0..limit`.
fn clip_axis(m: &mut impl Memory, ring: u16, at: u16, n: u16, limit: u16) -> Option<(u16, u16, u16)> {
    let (mut ring, mut at) = (ring, at);
    let mut end = at.wrapping_add(n);
    m.spend(4);
    if !branch(m, limit >= at) {
        // Starts before the map (or after it: then there is nothing).
        m.spend(4);
        if branch(m, end > at) {
            return None;
        }
        m.spend(4 + 4);
        ring = ring.wrapping_sub(at);
        at = 0;
    }
    m.spend(4);
    if !branch(m, limit >= end) {
        m.spend(4);
        end = limit;
    }
    let n = end.wrapping_sub(at);
    m.spend(4);
    (!branch(m, n == 0)).then_some((ring, at, n))
}

/// Span of the tile table covering column `col` of the map: sets the layer's
/// start row and attributes. The table is records {start.w, attributes.b,
/// row.b} ended by start = `$FFFF`; the layer remembers the last one used.
/// Original: `$051BA8`.
pub fn tile_lookup(m: &mut impl Memory, cam: u32, col: u16) {
    let mut p = m.read_u32(cam + L::C_TILE_TABLE);
    m.spend(20 + 16 + 4 + if p == 0 { BT } else { BN });
    if p != 0 {
        loop {
            let start = m.read_u16(p);
            let next = m.read_u16(p + 4);
            m.spend(8 + 12 + 4);
            if !branch(m, col >= start) {
                m.spend(8);
                if branch(m, start == 0) {
                    break;
                }
                m.spend(16 + BRA);
                p -= 4;
                continue;
            }
            m.spend(4);
            if branch(m, col < next) {
                m.spend(20 + 12 + 12 + 4 + 8 + 12);
                let attr = m.read_u8(p + 2);
                m.write_u8(cam + L::C_TILE_ATTR, attr);
                let row = u16::from(m.read_u8(p + 3)).wrapping_add(m.read_u16(cam + L::C_TILE_BASE[1]));
                m.write_u8(cam + L::C_TILE_ROW, (row.wrapping_neg() & 0x1F) as u8);
                break;
            }
            m.spend(16);
            if branch(m, next == 0xFFFF) {
                break;
            }
            m.spend(16 + BRA);
            p += 4;
        }
    }
    m.spend(16 + 20 + RTS);
    m.write_u32(cam + L::C_TILE_TABLE, p);
}

/// Offset (in bytes) of cell `at` of the map, as the original computes it:
/// column × height in 32 bits, plus the row in the low word.
fn cell_index(at: (u16, u16), map_h: u16) -> u32 {
    let p = u32::from(at.0) * u32::from(map_h);
    (p & 0xFFFF_0000) | u32::from((p as u16).wrapping_add(at.1))
}

/// Jump between map columns after reading `h` cells.
fn column_skip(map_h: u16, h: u16) -> u32 {
    (map_h.wrapping_sub(h).wrapping_mul(4) as i16) as u32
}

/// Paints in SCB1 the cells of `win` (two words per cell), each column starting
/// at its row. With size 0 the original's `dbra` goes round 65,536 times;
/// reproduced. Original: `$051DE2` (map in a1).
pub fn write_tiles(m: &mut impl Memory, cam: u32, map: u32, win: Window) {
    let (w, h) = (u32::from(win.size.0.wrapping_sub(1)) + 1, u32::from(win.size.1.wrapping_sub(1)) + 1);
    m.spend(28 + 70 + 3 * 4 + 16 + 18 + 5 * 4 + 12 + 12);
    let mut src = m.read_u32(map + 4).wrapping_add(cell_index(win.map, win.map_h).wrapping_mul(4));
    let skip = column_skip(win.map_h, win.size.1);
    let col0 = win.ring.0.wrapping_add(m.read_u16(cam + L::C_TILE_BASE[0]));
    let row0 = win.ring.1.wrapping_add(m.read_u16(cam + L::C_TILE_BASE[1]));
    let base = m.read_u16(cam + L::C_SPRITE_BASE);
    for i in 0..w {
        let col = col0.wrapping_add(i as u16) & 0x1F;
        let start = (row0 as u8).wrapping_add(m.read_u8(cam + L::C_COL_ROW + u32::from(col))) & 0x1F;
        let sprite = (col.wrapping_add(base) << 6).wrapping_add(0x40);
        let mut r = u16::from(start) * 2;
        m.spend(20 + 8 + 14 + 8 + 12 + 18 + 8 + 4 + 4);
        for j in 0..h {
            let a = sprite.wrapping_add(r);
            m.spend(18);
            for k in 0..2 {
                let v = m.read_u16(src);
                src = src.wrapping_add(2);
                vram(m, a.wrapping_add(k), v);
                m.spend(20 + if k == 0 { 8 } else { 4 + 8 });
            }
            r = (r + 2) & 0x3F;
            m.spend(dbra_step(j, h));
        }
        src = src.wrapping_add(skip);
        m.spend(20 + 4 + 8 + dbra_step(i, w));
    }
    m.spend(RTS);
}

/// Paints on a layer a piece of map described in ROM: {layer.l, map.l, column
/// and row in the ring, column and row in the map, width and height} (words).
/// Used by scenery that changes when broken. Original:
/// `Sprite_InvokeBlit8Params` (`$05022A`, with `$051DE2`).
pub fn blit(m: &mut impl Memory, cmd: u32) {
    m.spend(116);
    let cam = m.read_u32(cmd);
    let map = m.read_u32(cmd + 4);
    let mut w = [0u16; 6];
    for (k, v) in w.iter_mut().enumerate() {
        *v = m.read_u16(cmd + 8 + 2 * k as u32);
    }
    blit_regs(m, cam, map, w);
    m.spend(RTS);
}

/// Like [`blit`] with the parameters already loaded (`d0`–`d5`: column and row
/// in the ring, column and row in the map, width and height). Original:
/// `$051DE2`.
pub fn blit_regs(m: &mut impl Memory, cam: u32, map: u32, w: [u16; 6]) {
    let map_h = m.read_u16(map + 2);
    write_tiles(m, cam, map, Window { ring: (w[0], w[1]), map: (w[2], w[3]), size: (w[4], w[5]), map_h });
}

/// Erases (tile 0) in SCB1 a rectangle of layer `cam`: `at` = column and row in
/// the ring, `size` = width and height in cells. Unlike [`write_tiles`] writes
/// a single word per cell (the tile, not the attributes) and does not update
/// the RAM copy of `VRAM_ADDR`. With size 0 the original's `dbra` goes round
/// 65,536 times; reproduced. Original: `$051E74`.
pub fn clear_tiles(m: &mut impl Memory, cam: u32, at: (u16, u16), size: (u16, u16)) {
    let mut col = at.0.wrapping_add(m.read_u16(cam + L::C_TILE_BASE[0]));
    let row0 = at.1.wrapping_add(m.read_u16(cam + L::C_TILE_BASE[1]));
    let base = m.read_u16(cam + L::C_SPRITE_BASE);
    let cols = u32::from(size.0.wrapping_sub(1)) + 1;
    let rows = u32::from(size.1.wrapping_sub(1)) + 1;
    m.spend(52);
    for i in 0..cols {
        let c = col & 0x1F;
        let start = (row0 as u8).wrapping_add(m.read_u8(cam + L::C_COL_ROW + u32::from(c))) & 0x1F;
        let sprite = (c.wrapping_add(base) << 6).wrapping_add(0x40);
        let mut r = u16::from(start) * 2;
        m.spend(92);
        for j in 0..rows {
            m.spend(8);
            m.write_u16(hw::VRAM_ADDR, sprite.wrapping_add(r));
            m.write_u16(hw::VRAM_RW, 0);
            r = (r + 2) & 0x3F;
            m.spend(20 + 12 + dbra_step(j, rows));
        }
        col = col.wrapping_add(1);
        m.spend(32 + dbra_step(i, cols));
    }
    m.spend(RTS);
}

/// RAM copy of the address, `VRAM_ADDR` (16 cycles each) and the data (whose
/// time the caller counts).
fn vram(m: &mut impl Memory, addr: u16, data: u16) {
    m.write_u16(Y::VRAM_ADDR_SHADOW, addr);
    m.spend(16);
    m.write_u16(hw::VRAM_ADDR, addr);
    m.spend(16);
    m.write_u16(hw::VRAM_RW, data);
}

/// Cycles of [`corner`], with the map read (`$051C08`–`$051C1E`).
const CORNER: u32 = 16 + 12 + 12 + 12 + 14 + 12 + 14;

/// Cell of the corner of the layer's visible window.
fn corner(m: &mut impl Memory, cam: u32) -> (u16, u16) {
    let x = m.read_u16(cam + L::C_POS[0]).wrapping_add(m.read_u16(cam + L::C_BOX[0]));
    let y = m.read_u16(cam + L::C_POS[1]).wrapping_add(m.read_u16(cam + L::C_BOX[1]));
    (((x as i16) >> 4) as u16, ((y as i16) >> 4) as u16)
}

/// Spans and tiles of the columns of `win`.
fn fill(m: &mut impl Memory, cam: u32, map: u32, win: Window, looped: bool) {
    // Saving registers and the `bsr $051DE2` (restoring them goes at the end);
    // per column, the `bsr $051BA8` and the two bytes. The single column of
    // `$051C82` has no loop.
    let n = u32::from(win.size.0);
    m.spend(20 + BSR + n * (BSR + 4 + 12 + 8 + 22 + 22));
    if looped {
        m.spend(20 + 4 + 16 + 16 + n * 4 + dbra(n) + 20);
    }
    let base = m.read_u16(cam + L::C_TILE_BASE[0]);
    for i in 0..win.size.0 {
        let col = win.ring.0.wrapping_add(i);
        tile_lookup(m, cam, col);
        let c = u32::from(col.wrapping_add(base) & 0x1F);
        let row = m.read_u8(cam + L::C_TILE_ROW);
        let attr = m.read_u8(cam + L::C_TILE_ATTR);
        m.write_u8(cam + L::C_COL_ROW + c, row);
        m.write_u8(cam + L::C_COL_ATTR + c, attr);
    }
    write_tiles(m, cam, map, win);
    m.spend(20 + 20 + RTS);
}

/// Paints the layer's whole visible window. Original: `$051C08`.
pub fn refresh(m: &mut impl Memory, cam: u32) -> Option<Window> {
    let map = m.read_u32(cam + L::C_PATH);
    let at = corner(m, cam);
    m.write_u16(cam + L::C_ORIGIN_CELL[0], at.0);
    m.write_u16(cam + L::C_ORIGIN_CELL[1], at.1);
    let size = (m.read_u16(cam + L::C_BOX[2]), m.read_u16(cam + L::C_BOX[3]));
    m.spend(CORNER + 12 + 12 + 4 + 4 + 12 + 12 + BSR);
    let Some(win) = clip(m, map, at, at, size) else {
        m.spend(BT + RTS);
        return None;
    };
    m.spend(BN);
    fill(m, cam, map, win, true);
    Some(win)
}

/// If the layer has moved to another column of cells, paints the incoming one
/// (on the right if advancing, on the left if going back). Original: `$051C82`.
pub fn scroll_x(m: &mut impl Memory, cam: u32) -> Option<Window> {
    let map = m.read_u32(cam + L::C_PATH);
    let (mut x, y) = corner(m, cam);
    m.spend(CORNER + 12);
    if x == m.read_u16(cam + L::C_ORIGIN_CELL[0]) {
        m.spend(BT + 20 + RTS);
        return None;
    }
    m.write_u16(cam + L::C_ORIGIN_CELL[0], x);
    let back = (m.read_u16(cam + L::C_DELTA[0]) as i16) < 0;
    m.spend(BN + 12 + 8);
    if !branch(m, back) {
        m.spend(12 + 4);
        x = x.wrapping_add(m.read_u16(cam + L::C_BOX[2])).wrapping_sub(1);
    }
    let h = m.read_u16(cam + L::C_BOX[3]);
    m.spend(4 + 4 + 4 + 12 + BSR);
    let Some(win) = clip(m, map, (x, y), (x, y), (1, h)) else {
        m.spend(BT + 20 + RTS);
        return None;
    };
    m.spend(BN);
    fill(m, cam, map, win, false);
    Some(win)
}

/// The same with rows. Original: `$051CF6`.
pub fn scroll_y(m: &mut impl Memory, cam: u32) -> Option<Window> {
    let map = m.read_u32(cam + L::C_PATH);
    let (x, mut y) = corner(m, cam);
    m.spend(CORNER + 12);
    if y == m.read_u16(cam + L::C_ORIGIN_CELL[1]) {
        m.spend(BT + 20 + RTS);
        return None;
    }
    m.write_u16(cam + L::C_ORIGIN_CELL[1], y);
    let back = (m.read_u16(cam + L::C_DELTA[1]) as i16) < 0;
    m.spend(BN + 12 + 12);
    if !branch(m, back) {
        m.spend(12 + 4);
        y = y.wrapping_add(m.read_u16(cam + L::C_BOX[3])).wrapping_sub(1);
    }
    let w = m.read_u16(cam + L::C_BOX[2]);
    m.spend(4 + 4 + 4 + 12 + BSR);
    let Some(win) = clip(m, map, (x, y), (x, y), (w, 1)) else {
        m.spend(BT + 20 + RTS);
        return None;
    };
    m.spend(BN);
    fill(m, cam, map, win, true);
    Some(win)
}

/// Copies to the layer's collision map (ring of 32×32 longs) the cells of `win`
/// from collision map `src`. Original: `$043E8C`.
pub fn copy_collision(m: &mut impl Memory, cam: u32, src: u32, win: Window) {
    let (w, h) = (u32::from(win.size.0.max(1)), u32::from(win.size.1.max(1)));
    m.spend(12 + 12 + 70 + 6 * 4 + 18 + 16 + 20 + 10 + 4 + 4);
    m.spend(w * (4 + 4 + 8 + 18 + h * (8 + 26 + 4) + dbra(h) + 18 + 8) + dbra(w) + RTS);
    let off = ((cell_index(win.map, win.map_h) as u16).wrapping_mul(4) as i16) as u32;
    let mut a = src.wrapping_add(off);
    let skip = column_skip(win.map_h, win.size.1);
    let mut col = win.ring.0.wrapping_add(m.read_u16(cam + L::C_TILE_BASE[0])) << 7;
    let row = win.ring.1.wrapping_add(m.read_u16(cam + L::C_TILE_BASE[1])) << 2;
    for _ in 0..win.size.0 {
        let dst = cam + L::C_COLLMAP + u32::from(col & 0xF80);
        let mut r = row;
        for _ in 0..win.size.1 {
            let v = m.read_u32(a);
            a += 4;
            m.write_u32(dst + u32::from(r & 0x7C), v);
            r = r.wrapping_add(4);
        }
        a = a.wrapping_add(skip);
        col = col.wrapping_add(0x80);
    }
}

/// After painting `win`, if the layer has a collision map, copies its piece.
pub fn with_collision(m: &mut impl Memory, cam: u32, win: Option<Window>) -> bool {
    let Some(win) = win else {
        m.spend(BT + RTS);
        return false;
    };
    let src = m.read_u32(cam + L::C_COLLMAP_SRC);
    m.spend(BN + 16 + 4 + if src != 0 { BN + BRA } else { BT + RTS });
    if src != 0 {
        copy_collision(m, cam, src, win);
    }
    true
}

/// Whole window with its collision. Original: `CameraHook_Probe08_043DF4`.
pub fn refresh_all(m: &mut impl Memory, cam: u32) -> bool {
    m.spend(JSR);
    let w = refresh(m, cam);
    with_collision(m, cam, w)
}

/// New column with its collision. Original: `$043E0E`.
pub fn scroll_x_all(m: &mut impl Memory, cam: u32) -> bool {
    m.spend(JSR);
    let w = scroll_x(m, cam);
    with_collision(m, cam, w)
}

/// New row with its collision. Original: `$043E24`.
pub fn scroll_y_all(m: &mut impl Memory, cam: u32) -> bool {
    m.spend(JSR);
    let w = scroll_y(m, cam);
    with_collision(m, cam, w)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestRam;

    #[test]
    fn clip_cuts_to_the_map() {
        let mut m = TestRam::default();
        let map = 0x10_2000;
        m.write_u16(map, 10);
        m.write_u16(map + 2, 4);
        // Inside.
        let w = clip(&mut m, map, (2, 1), (2, 1), (3, 2)).unwrap();
        assert_eq!((w.map, w.size, w.map_h), ((2, 1), (3, 2), 4));
        // Sticks out on the right and below.
        let w = clip(&mut m, map, (8, 3), (8, 3), (5, 5)).unwrap();
        assert_eq!(w.size, (2, 1));
        // Starts before the map.
        let w = clip(&mut m, map, (0xFFFE, 0), (0xFFFE, 0), (5, 1)).unwrap();
        assert_eq!((w.ring.0, w.map.0, w.size.0), (0, 0, 3));
        // Entirely outside.
        assert!(clip(&mut m, map, (12, 0), (12, 0), (2, 1)).is_none());
    }

    #[test]
    fn collision_lands_in_the_ring() {
        let mut m = TestRam::default();
        let cam = 0x10_6F6C;
        let src = 0x10_3000;
        // Map 3 high: cell (1, 2) = index 5.
        m.write_u32(src + 5 * 4, 0xAABB_CCDD);
        let win = Window { ring: (1, 2), map: (1, 2), size: (1, 1), map_h: 3 };
        copy_collision(&mut m, cam, src, win);
        assert_eq!(m.read_u32(cam + L::C_COLLMAP + 0x80 + 8), 0xAABB_CCDD);
    }
}

/// Tile stamp number `k` of the scenery. Original: the 169 routines
/// `lea cmd,a2; jsr $05022A; rts` at `$055258` (without a symbol; the
/// decompilation counts them as part of `NeonSign_TilesOnB_055214`).
pub fn stage_blit(m: &mut impl Memory, k: usize) {
    m.spend(20 + JSR);
    blit(m, crate::layout::stage_blits::COMMANDS[k]);
    m.spend(RTS);
}

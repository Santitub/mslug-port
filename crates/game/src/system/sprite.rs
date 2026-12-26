//! Adding a sprite to the frame's draw list.
//!
//! A ROM sprite ("gfx") is a list of pieces; each piece is a block of tile
//! columns with its offset. To draw it, a sort key is added to one of the two
//! queues of the draw list (front or back) and a column record is written for
//! each hardware sprite needed (see [`super::render`]). Columns that fall off
//! screen are not written.
//!
//! There are eight variants: with or without horizontal flip, with or without
//! vertical flip, and with or without shrinking. With shrinking, the piece
//! positions are scaled and the horizontal shrink (4 bits per column) is shared
//! among the columns with a fraction accumulator.
//!
//! In the first mission, if the sprite is over water, its reflection is added
//! first: vertical flip, half the height and mirrored about the water line.
//!
//! Original: `Sprite_Dispatch_05A9E2` / `Sprite_Dispatch_05A9D6`,
//! `SpriteDispatchJT_05AA96` (the 8 variants),
//! `Sprite_DispatchSplashHook_05b1b2`, `Sprite_SplashScreenY_05b212`,
//! `CollMap_TestPoint_043F02`, `Viewport_CoordToScreen_096A5A`.

use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, JSR, RTS};
use crate::layout::{anim as A, camera, sprite_draw as D, sprites as S};
use crate::mem::Memory;

/// Draw request (the registers the original is called with).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// Screen X in the high word, Y in the low one.
    pub pos: u32,
    /// Sort key (larger = further in front).
    pub key: u16,
    /// Palette (low byte; goes to the high byte of the SCB1 attributes).
    pub palette: u16,
    /// Vertical shrink (`$FF` = full size).
    pub shrink_v: u8,
    /// Horizontal shrink (high nibble) (`$FF` = full size).
    pub shrink_h: u8,
    /// Bit 0 = horizontal mirror, bit 1 = vertical mirror.
    pub flip: u8,
    /// ROM graphic (negative = do not draw).
    pub gfx: u32,
}

/// Draws `req` in the front queue (`back` = false) or the back one; `task` is
/// the drawing task (for the reflection in the water).
pub fn dispatch(m: &mut impl Memory, task: u32, req: Request, back: bool) {
    let mode = (req.flip & 3) | if back { MODE_BACK } else { 0 };
    // Cycles: entry (the back one adds the bit and jumps), `jsr` to the water
    // hook and its `movem` on entry (20) and exit (20 + `rts`).
    m.spend(8 + if back { 8 + BRA } else { 0 } + JSR + 20 + 20 + RTS);
    if over_water(m, task) {
        // Restoring and saving the registers again, changing the flip and the
        // shrink, and both `jsr`.
        m.spend(20 + 20 + 8 + 4 + JSR + JSR);
        let reflected = Request {
            pos: (req.pos & 0xFFFF_0000) | u32::from(reflected_y(m, req.pos as u16)),
            shrink_v: D::REFLECTION_SHRINK_V,
            ..req
        };
        enqueue(m, reflected, mode ^ FLIP_V);
    }
    // The shrink arrives in the low bytes of `d3` and `d4`, and stays there if
    // no piece is written.
    m.note_d3_d4(Some((u32::from(req.shrink_h), 0xFF)), Some((u32::from(req.shrink_v), 0xFF)));
    enqueue(m, req, mode);
}

/// Draws entity `t` with its drawing fields; if it has the projection bit, its
/// position moves towards the camera's centre in proportion to the shrink
/// (objects "in the background"). `back` = back queue. Original:
/// `Sprite_Dispatch_05CA60` / `Sprite_Dispatch_05CAC0`.
pub fn draw_entity_projected(m: &mut impl Memory, t: u32, back: bool) {
    let mut pos = m.read_u32(t + D::ENT_POS);
    let shrink_v = m.read_u8(t + D::ENT_SHRINK_V);
    let shrink_h = m.read_u8(t + D::ENT_SHRINK_H);
    // Minus the `andi` (and the `ori` with its jump) already counted by
    // `dispatch`, the same in both queues.
    m.spend(68 + 50);
    let projected = m.read_u8(t + D::ENT_FLAGS) & D::ENT_PROJECTED != 0;
    if crate::cycles::taken(m, projected, 284) {
        let project = |v: u16, center: u16, scale: u8| -> u16 {
            let d = i32::from(v.wrapping_sub(center) as i16) * (i32::from(scale) + 1);
            ((d >> 8) as u16).wrapping_add(center)
        };
        let cx = m.read_u16(camera::LIMIT_X);
        let cy = m.read_u16(camera::LIMIT_Y);
        let x = project((pos >> 16) as u16, cx, shrink_h);
        let y = project(pos as u16, cy, shrink_v);
        pos = (u32::from(x) << 16) | u32::from(y);
    }
    let req = Request {
        pos,
        key: m.read_u16(t + D::ENT_KEY),
        palette: m.read_u16(t + D::ENT_PALETTE),
        shrink_v,
        shrink_h,
        flip: m.read_u8(t + D::ENT_FLIP) & 3,
        gfx: m.read_u32(t + D::ENT_GFX),
    };
    dispatch(m, t, req, back);
}

const FLIP_H: u8 = 1;
const FLIP_V: u8 = 2;
const MODE_BACK: u8 = 4;

/// Must the reflection be drawn? Only in scenes with water, with the camera at
/// the start of the level, if the water tile is below the task's point.
/// Original: `Sprite_DispatchSplashHook_05b1b2`.
fn over_water(m: &mut impl Memory, task: u32) -> bool {
    m.spend(20);
    if m.read_u8(D::WATER_OFF) != 0 {
        m.spend(BT);
        return false;
    }
    m.spend(BN + 20 + 4 + 8);
    if m.read_u16(A::CAMERA_X) as i16 > D::WATER_CAMERA_MAX {
        m.spend(BT);
        return false;
    }
    m.spend(BN + 12 + 12 + 8 + JSR);
    let x = m.read_u16(task + A::X);
    let y = m.read_u16(task + A::Y).wrapping_add(D::WATER_PROBE_DY);
    let water = collmap_cell(m, x, y) == D::WATER_CELL;
    m.spend(4 + 8 + if water { BN } else { BT });
    water
}

/// Screen Y of the reflection of a sprite at `y`: symmetric about the water
/// line. Original: `Sprite_SplashScreenY_05b212`.
fn reflected_y(m: &mut impl Memory, y: u16) -> u16 {
    m.spend(20 + 4 + 4 + 4 + JSR + 4 + 4 + 4 + 20 + 4 + RTS);
    let (_, water) = world_to_screen(m, 0, D::WATER_LINE_Y);
    let d = y.wrapping_add(2).wrapping_sub(water);
    water.wrapping_sub(d)
}

/// World → screen (Y upwards in the world). Original:
/// `Viewport_CoordToScreen_096A5A`.
pub fn world_to_screen(m: &mut impl Memory, x: u16, y: u16) -> (u16, u16) {
    m.spend(172);
    let cx = m.read_u16(A::CAMERA_X);
    let cy = m.read_u16(A::CAMERA_Y);
    let sx = x.wrapping_sub(cx).wrapping_add(1);
    let sy = D::SCREEN_HEIGHT.wrapping_sub(y.wrapping_sub(cy)).wrapping_add(1);
    (sx, sy)
}

/// Collision map cell at screen point `(x, y)` (0 = free). Original:
/// `CollMap_TestPoint_043F02` (the original also sets C if the cell is not 0).
pub fn collmap_cell(m: &mut impl Memory, x: u16, y: u16) -> u8 {
    let c = D::COLLMAP;
    let x = x
        .wrapping_add(m.read_u16(c + D::CM_ORIGIN_X))
        .wrapping_add(m.read_u16(c + D::CM_TILE_X) << 4);
    let y = m
        .read_u16(c + D::CM_ORIGIN_Y)
        .wrapping_sub(y)
        .wrapping_add(m.read_u16(c + D::CM_TILE_Y) << 4);
    let index = ((x & 0x1F0) << 3) | ((y & 0x1F8) >> 2) | ((x & 8) >> 3);
    let cell = m.read_u8(c + D::CM_CELLS + u32::from(index));
    m.spend(232 + if cell != 0 { BT } else { BN } + 20 + RTS);
    cell
}

/// Adds the key to its queue and writes the column records; if none is written,
/// undoes the key. Original: `Sprite_Dispatch_05A9D6` from `$05A9EA`.
fn enqueue(m: &mut impl Memory, req: Request, mode: u8) {
    // Cycles: entry (4 + 20 + 4) and exit (`move usp` + `rts`).
    m.spend(4 + 20 + 4 + 4 + RTS);
    if req.gfx & 0x8000_0000 != 0 {
        m.spend(BT);
        return;
    }
    let head = m.read_u16(S::DRAW_COUNT);
    m.note_d0_d1(None, Some((head, 0xFFFF)));
    m.spend(BN + 4 + 12 + 8);
    if head >= D::RECORDS_BYTES {
        m.spend(BT);
        return;
    }
    let front = m.read_u16(S::QUEUE_FILL[0]);
    let back = m.read_u16(S::QUEUE_FILL[1]);
    m.spend(BN + 12 + 12 + 4);
    if front >= back {
        m.spend(BT);
        return;
    }
    let entry = (u32::from(req.key) << 16) | u32::from(head);
    let is_back = mode & MODE_BACK != 0;
    // Inserting the key; preparing the variant (116), `jsr` and its `bra.w`; on
    // return, comparing (48).
    m.spend(BN + 8 + if is_back { BT + 4 + 16 + 18 + 12 } else { BN + 16 + 18 + 4 + 12 + BRA } + 116 + JSR + BRA + 48);
    if is_back {
        let back = back - S::SORT_KEY_SIZE as u16;
        m.write_u32(S::SORT_KEYS + u32::from(back), entry);
        m.write_u16(S::QUEUE_FILL[1], back);
    } else {
        m.write_u32(S::SORT_KEYS + u32::from(front), entry);
        m.write_u16(S::QUEUE_FILL[0], front + S::SORT_KEY_SIZE as u16);
    }

    // Leftover in `a4`: the key list (the shrinking variants change it for each
    // piece's SCB2).
    m.note_a3_a4(None, Some(S::SORT_KEYS));
    let start = S::RECORDS + u32::from(head);
    let shrink = req.shrink_v & req.shrink_h != 0xFF;
    let end = write_records(m, &req, start, mode & 3, shrink);

    let written = end.wrapping_sub(S::RECORDS);
    // Leftover in `a3`: the offset in the record list.
    m.note_a3_a4(Some(written), None);
    m.note_d0_d1(Some((head, 0xFFFF)), None);
    let written = written as u16;
    if m.read_u16(S::DRAW_COUNT) == written {
        m.spend(BT + 8 + if is_back { BT + 12 } else { BN + 12 + BRA });
        if is_back {
            let v = m.read_u16(S::QUEUE_FILL[1]);
            m.write_u16(S::QUEUE_FILL[1], v.wrapping_add(S::SORT_KEY_SIZE as u16));
        } else {
            let v = m.read_u16(S::QUEUE_FILL[0]);
            m.write_u16(S::QUEUE_FILL[0], v.wrapping_sub(S::SORT_KEY_SIZE as u16));
        }
    } else {
        m.spend(BN + 12 + BRA);
        m.write_u16(S::DRAW_COUNT, written);
    }
}

/// Does the SCB4 word (X << 7) fall in the invisible area between the right of
/// the screen and the wrap on the left?
fn off_screen(scb4: u16) -> bool {
    (D::OFFSCREEN_FIRST..D::OFFSCREEN_END).contains(&scb4)
}

/// Writes a column record at `*rec` and advances; returns whether there is
/// still room.
fn put(m: &mut impl Memory, rec: &mut u32, tiles: u32, attr: u16, scb2: u16, scb34: u32) -> bool {
    m.write_u32(*rec + S::R_TILES, tiles);
    m.write_u16(*rec + S::R_ATTR, attr);
    m.write_u16(*rec + S::R_SCB2, scb2);
    m.write_u32(*rec + S::R_SCB3, scb34);
    *rec += S::RECORD_SIZE;
    *rec < D::RECORDS_END
}

/// The 8 variants: goes through the graphic's pieces and writes one record per
/// visible column. Returns where it ends. Original: `SpriteDispatchJT_05AA96`.
fn write_records(m: &mut impl Memory, req: &Request, start: u32, flip: u8, shrink: bool) -> u32 {
    let mut rec = start;
    if rec >= D::RECORDS_END {
        m.spend(6 + BT + RTS);
        return rec;
    }
    // Cycles of variant `v` (bit 0 horizontal flip, bit 1 vertical, bit 2
    // shrink): preparing, each piece, and after each column (written or off
    // screen) whatever it advances before the `dbra`.
    let v = usize::from(flip & 3) | if shrink { 4 } else { 0 };
    const PRE: [u32; 8] = [30, 30, 30, 30, 148, 148, 156, 156];
    const PART: [u32; 8] = [124, 136, 162, 174, 280, 292, 310, 322];
    const AFTER: [u32; 8] = [12, 8, 12, 8, 16, 12, 16, 12];
    let (h_flip, v_flip) = (flip & FLIP_H != 0, flip & FLIP_V != 0);
    m.spend(6 + BN + PRE[v]);

    let flip_h = flip & FLIP_H != 0;
    let flip_v = flip & FLIP_V != 0;
    let mut gfx = req.gfx;
    let parts = m.read_u8(gfx);
    let attr = (req.palette << 8) | u16::from(m.read_u8(gfx + 1) ^ flip);
    gfx += 2;
    let reversed = if flip_v { u32::from(S::R_REVERSED) } else { 0 };

    // Shrinking: scale of each axis, horizontal shrink per column (normal and
    // one less) and step of the fraction accumulator.
    let scale_v = u32::from(req.shrink_v) + 1;
    let scale_h = u32::from(req.shrink_h) + 1;
    let step = (((req.shrink_h & 0x0F) ^ 0x0F) << 4) as u8;
    let col_shrink = (u16::from(req.shrink_h >> 4) << 8) | u16::from(req.shrink_v & 0xF0);
    let col_shrink = (u32::from(col_shrink.wrapping_sub(0x100)) << 16 | u32::from(col_shrink)) | reversed << 16 | reversed;
    if shrink {
        m.write_u8(D::SHRINK_STEP, step);
    }

    let x0 = (req.pos >> 16) as u16;
    let y0 = req.pos as u16;
    let mut left = parts;
    loop {
        let mut dx = m.read_u16(gfx);
        let mut dy = m.read_u16(gfx + 2);
        let cols = m.read_u8(gfx + 4);
        let height = m.read_u8(gfx + 5);
        gfx += 6;
        if flip_h {
            dx = !dx;
        }
        if flip_v {
            dy = dy.wrapping_neg().wrapping_add((u16::from(height) << 4).wrapping_sub(1));
        }
        let column_bytes = u32::from(height) * 2;
        let columns = u16::from(cols.wrapping_sub(1)) + 1;
        m.spend(PART[v]);
        if shrink {
            // Height shrunk by table (up to 16 tiles) or as is, and the rest of
            // the piece's preparation.
            m.spend(if height < 0x11 { BN + 70 } else { BT + 12 } + if v_flip { 220 } else { 212 });
        }

        // SCB2 of each column (and the "one less" one) and height in SCB3.
        let (scb2, scb3_height) = if shrink {
            let p = i32::from(dy as i16) * scale_v as i32;
            let p = if p >= 0 { p + 0xFF } else { p };
            dy = (p >> 8) as u16;
            let q = i32::from(dx as i16) * scale_h as i32;
            m.write_u8(D::SHRINK_FRACTION, q as u8);
            dx = (q >> 8) as u16;
            let v = if height < 0x11 {
                let i = (height.wrapping_sub(1) << 4) | (req.shrink_v & 0x0F);
                m.read_u8(D::SHRINK_V_TABLE + u32::from(i))
            } else {
                req.shrink_v & 0x0F
            };
            let v = (col_shrink as u8 & 0xF0) | v;
            let s = (col_shrink & 0xFF00_FF00) | u32::from(v) << 16 | u32::from(v);
            let h = (((scale_v * u32::from(height)) as u16).wrapping_add(0xFF)) >> 8;
            (s, h)
        } else {
            let s = if flip_v { 0x1FFF } else { 0x0FFF };
            (s << 16 | s, u16::from(height))
        };

        // Leftovers of `d3` (width of the last column) and `d4` (SCB2).
        let mut d3 = if shrink { 0 } else { D::COLUMN_STEP };
        m.note_d3_d4(Some((u32::from(d3), 0xFFFF)), Some((scb2, if shrink { u32::MAX } else { 0xFFFF })));
        if shrink {
            m.note_a3_a4(None, Some(scb2));
        }

        let x = dx.wrapping_add(x0) & 0x1FF;
        let y = dy.wrapping_add(y0);
        let mut scb34 = ((u32::from(y) << 16 | u32::from(x)) << 7) | u32::from(scb3_height) << 16 | u32::from(height);

        if flip_v {
            gfx += column_bytes;
        }
        for i in 0..columns {
            let dbra = if i + 1 < columns { 10 } else { 14 };
            let mut col = scb2 as u16;
            let mut draw = true;
            if shrink {
                let f = m.read_u8(D::SHRINK_FRACTION);
                let (nf, carry) = if flip_h { f.overflowing_add(step) } else { f.overflowing_sub(step) };
                m.write_u8(D::SHRINK_FRACTION, nf);
                d3 = (d3 & 0xFF00) | u16::from(step);
                m.note_d3_d4(Some((u32::from(d3), 0xFFFF)), None);
                m.spend(24 + if carry { BN + 8 } else { BT });
                if carry {
                    col = (scb2 >> 16) as u16;
                    draw = col & 0x8000 == 0;
                    m.spend(if draw { BN } else { BT + 12 + dbra });
                }
            }
            if draw {
                m.spend(if shrink { 28 } else { 0 } + if h_flip { 4 } else { 0 });
                let width = if shrink { ((col & 0x0F00) + 0x100) >> 1 } else { D::COLUMN_STEP };
                if shrink {
                    d3 = width;
                    m.note_d3_d4(Some((u32::from(d3), 0xFFFF)), None);
                }
                let lo = scb34 as u16;
                let lo = if flip_h { lo.wrapping_sub(width) } else { lo };
                scb34 = (scb34 & 0xFFFF_0000) | u32::from(lo);
                // Visible above ($F800..) or below (..$A000).
                m.spend(if lo >= D::OFFSCREEN_END {
                    8 + BT
                } else if off_screen(lo) {
                    8 + BN + 8 + BT
                } else {
                    8 + BN + 8 + BN
                });
                if !off_screen(lo) {
                    let more = put(m, &mut rec, gfx, attr, col, scb34);
                    m.spend(46);
                    if !more {
                        m.spend(BT);
                        if shrink {
                            // A full list stops before restoring `d4`.
                            let d4 = if col == scb2 as u16 { scb2 } else { scb2.rotate_left(16) };
                            m.note_d3_d4(None, Some((d4, u32::MAX)));
                        }
                        m.note_d0_d1(None, Some((scb34 as u16, 0xFFFF)));
                        records_end(m, rec);
                        return finish(m, rec);
                    }
                    m.spend(BN);
                }
                m.spend(AFTER[v] + dbra);
                if !flip_h {
                    scb34 = (scb34 & 0xFFFF_0000) | u32::from(lo.wrapping_add(width));
                }
            }
            gfx += column_bytes;
        }
        if flip_v {
            gfx -= column_bytes;
        }
        left = left.wrapping_sub(1);
        m.spend(if v_flip { 8 } else { 0 } + 8 + if left != 0 { BT } else { BN });
        if left == 0 {
            m.note_d0_d1(None, Some((scb34 as u16, 0xFFFF)));
            records_end(m, rec);
            return finish(m, rec);
        }
    }
}

/// Cycles of the end of the variants: removing the piece counter, marking the
/// last record (if any) and `rts`.
fn records_end(m: &mut impl Memory, rec: u32) {
    m.spend(30 + if rec == S::RECORDS { BT } else { BN + 16 } + RTS);
}

/// Marks the last record written as the end of the object.
fn finish(m: &mut impl Memory, rec: u32) -> u32 {
    if rec != S::RECORDS {
        let a = rec - S::RECORD_SIZE + S::R_SCB2;
        let v = m.read_u8(a);
        m.write_u8(a, v | S::R_LAST);
    }
    rec
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestRam as Ram;

    fn setup(m: &mut Ram) {
        m.write_u8(D::WATER_OFF, 1);
        m.write_u16(S::DRAW_COUNT, 0);
        m.write_u16(S::QUEUE_FILL[0], 0);
        m.write_u16(S::QUEUE_FILL[1], 0x348);
    }

    /// A piece of 2 columns × 3 tiles at (5, 7).
    fn gfx(m: &mut Ram, at: u32) {
        let bytes = [1u8, 0x01, 0, 5, 0, 7, 2, 3];
        for (i, b) in bytes.iter().enumerate() {
            m.write_u8(at + i as u32, *b);
        }
    }

    fn req(gfx: u32) -> Request {
        Request { pos: 0x0010_0020, key: 0x1234, palette: 0x22, shrink_v: 0xFF, shrink_h: 0xFF, flip: 0, gfx }
    }

    #[test]
    fn two_columns_front_queue() {
        let mut m = Ram::default();
        setup(&mut m);
        gfx(&mut m, 0x10_F000);
        dispatch(&mut m, 0x10_0400, req(0x10_F000), false);
        assert_eq!(m.read_u32(S::SORT_KEYS), 0x1234_0000);
        assert_eq!(m.read_u16(S::QUEUE_FILL[0]), 4);
        assert_eq!(m.read_u16(S::DRAW_COUNT), 24);
        let r = S::RECORDS;
        assert_eq!(m.read_u32(r), 0x10_F008);
        assert_eq!(m.read_u16(r + 4), 0x2201);
        assert_eq!(m.read_u16(r + 6), 0x0FFF);
        assert_eq!(m.read_u16(r + 8), (0x27 << 7) | 3);
        assert_eq!(m.read_u16(r + 10), (0x15 << 7) | 3);
        assert_eq!(m.read_u32(r + 12), 0x10_F00E);
        assert_eq!(m.read_u16(r + 12 + 6), 0x8FFF);
        assert_eq!(m.read_u16(r + 12 + 10), (0x25 << 7) | 3);
    }

    #[test]
    fn nothing_visible_undoes_key() {
        let mut m = Ram::default();
        setup(&mut m);
        gfx(&mut m, 0x10_F000);
        let mut r = req(0x10_F000);
        r.pos = 0x0160_0020; // X off screen
        dispatch(&mut m, 0x10_0400, r, true);
        assert_eq!(m.read_u16(S::QUEUE_FILL[1]), 0x348);
        assert_eq!(m.read_u16(S::DRAW_COUNT), 0);
    }
}

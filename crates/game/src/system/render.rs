//! Sprite renderer: sorts the frame's draw list and writes each object's sprite
//! columns to VRAM (SCB1, SCB2 and SCB4).
//!
//! The draw list has two queues: the first (front to back from the start) is
//! sorted with a heap; the second (from the end) by insertion. Each entry
//! points at a series of column records (one per hardware sprite); the last one
//! has the `R_LAST` mark. A queue is traversed one way on one frame and the
//! other way on the next.
//! Original: `SpriteQueue_SortAndRenderSCB1_05b232`,
//! `SpriteQueue_RenderRange_05b370`, `SCB1_WriteTileColumn_05b52e`.

use crate::layout::{hw, sprites as S};
use crate::mem::Memory;

/// Writes `data` to VRAM word `addr` (like a `move.l` to `REG_VRAMADDR`).
fn vram(m: &mut impl Memory, addr: u16, data: u16) {
    m.write_u32(hw::VRAM_ADDR, (u32::from(addr) << 16) | u32::from(data));
}

/// Writes hardware sprite `sprite` + 1 with column record `rec`: its tiles in
/// SCB1 (in order or reversed; if not full height, the rest of the column to
/// 0), and then SCB4 and SCB2. Original: `SCB1_WriteTileColumn_05b52e`.
pub fn write_column(m: &mut impl Memory, sprite: u16, rec: u32) {
    write_column_with(m, sprite, rec, false);
}

/// Like [`write_column`], and SCB3 too (vertical position and height).
/// Original: `SCB1_WriteTileColumnTerm_05bf76`.
pub fn write_column_full(m: &mut impl Memory, sprite: u16, rec: u32) {
    write_column_with(m, sprite, rec, true);
}

/// The original jumps to one of four unrolled copies (in order or reversed,
/// full or not) and enters them by the number of tiles. Each write is followed
/// by the time of its `move.l` and the next `add`.
fn write_column_with(m: &mut impl Memory, sprite: u16, rec: u32, with_scb3: bool) {
    const WRITE: u32 = 12 + 4;
    let scb2 = m.read_u16(rec + S::R_SCB2);
    let scb4 = m.read_u16(rec + S::R_SCB4);
    let attr = m.read_u16(rec + S::R_ATTR);
    let reversed = scb2 & S::R_REVERSED != 0;
    let full = scb2 as u8 == S::FULL_HEIGHT;
    let mut tiles = m.read_u32(rec + S::R_TILES);
    let n = u16::from((scb4 as u8).wrapping_sub(1) & S::MAX_TILES) + 1;
    let mut addr = (sprite << 6).wrapping_add(S::SCB1_WORDS);
    // Picking the copy, preparing the registers and entering it.
    m.spend(68 + 10 + 96 + 10);
    for _ in 0..n {
        // `move.w (a6)+` / `move.w -(a6)`.
        let tile = if reversed {
            m.spend(10);
            tiles = tiles.wrapping_sub(2);
            m.read_u16(tiles)
        } else {
            m.spend(8);
            let t = m.read_u16(tiles);
            tiles = tiles.wrapping_add(2);
            t
        };
        vram(m, addr, tile);
        m.spend(WRITE);
        vram(m, addr.wrapping_add(1), attr);
        m.spend(WRITE);
        addr = addr.wrapping_add(2);
    }
    if !full {
        m.spend(24);
        for _ in 0..(S::SCB1_WORDS - 2 * n) {
            vram(m, addr, 0);
            m.spend(WRITE);
            addr = addr.wrapping_add(1);
        }
    }
    let n = sprite.wrapping_add(1);
    m.spend(28);
    vram(m, S::SCB4.wrapping_add(n), scb4);
    m.spend(WRITE);
    if with_scb3 {
        m.spend(12);
        let scb3 = m.read_u16(rec + S::R_SCB3);
        vram(m, S::SCB3.wrapping_add(n), scb3);
        m.spend(12);
    }
    // The other `sub.l` and `move.w $6(a3)`.
    m.spend(4 + 12);
    vram(m, S::SCB2.wrapping_add(n), scb2);
    m.spend(12 + crate::cycles::RTS);
}

/// Hides the `k` hardware sprites from `from` (loop `move.l`, `add.l`, `dbra`,
/// entered at the `dbra`).
fn hide_run(m: &mut impl Memory, from: u16, k: u16) {
    m.spend(24 + crate::cycles::BRA);
    for i in 0..k {
        m.spend(10);
        write_scb3(m, from.wrapping_add(i), 0);
        m.spend(12 + 4);
    }
    m.spend(14);
}

/// SCB3 of hardware sprite `sprite` + 1 (0 = hidden).
fn write_scb3(m: &mut impl Memory, sprite: u16, v: u16) {
    vram(m, S::SCB3.wrapping_add(sprite).wrapping_add(1), v);
}

/// Vblank: completes queue `q` with entries `[start, end)`: sprites that
/// already have SCB1 only get SCB3; the others, the whole column. Hides those
/// left over from the previous frame and records how many were free. Original:
/// `SpriteQueue_RenderSCB234_05b400`.
pub fn render_scb234(m: &mut impl Memory, q: u32, mut start: u32, mut end: u32) {
    use crate::cycles::{BRA, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BSR, RTS};
    let reached = m.read_u16(q + S::QUEUE_REACHED);
    let first = m.read_u16(q + S::QUEUE_FIRST);
    let last = m.read_u16(q + S::QUEUE_LAST);
    let prev = m.read_u16(q + S::QUEUE_LIMIT) as i16;
    m.spend(12);
    if m.read_u8(q + S::QUEUE_ACTIVE) & 0x80 != 0 {
        m.spend(BN + 46);
        let mut d0 = first;
        while end > start {
            m.spend(6 + BN + 32);
            let mut rec = first_record(m, start);
            loop {
                m.spend(4);
                if d0 >= last {
                    m.spend(BT + 40);
                    queue_full(m, q, d0);
                    return;
                }
                m.spend(BN + 12);
                if d0 < reached {
                    m.spend(BN + 24);
                    let v = m.read_u16(rec + S::R_SCB3);
                    vram(m, S::SCB3_FIRST.wrapping_add(d0), v);
                    m.spend(12 + BRA);
                } else {
                    m.spend(BT + BSR);
                    write_column_full(m, d0, rec);
                }
                d0 = d0.wrapping_add(1);
                let stop = is_last(m, rec);
                rec += S::RECORD_SIZE;
                m.spend(28);
                if stop {
                    m.spend(BN + 8 + BRA);
                    break;
                }
                m.spend(BT);
            }
            start += S::SORT_KEY_SIZE;
        }
        m.spend(6 + BT + 20 + 12);
        m.write_u16(q + S::QUEUE_RESULT, last.wrapping_sub(d0));
        let mut from = if prev < 0 {
            m.spend(BN + 4);
            last
        } else {
            m.spend(BT);
            prev as u16
        };
        m.spend(4);
        if from < d0 {
            m.spend(BN + 4);
            from = d0;
        } else {
            m.spend(BT);
        }
        hide_run(m, from, last.wrapping_sub(from));
        m.write_u16(q + S::QUEUE_LIMIT, d0);
        m.spend(BRA + 12 + RTS);
    } else {
        m.spend(BT + 46);
        let mut d0 = last;
        while end > start {
            m.spend(6 + BN + 40);
            end -= S::SORT_KEY_SIZE;
            let mut rec = first_record(m, end);
            loop {
                m.spend(4);
                if first >= d0 {
                    m.spend(BT + 40);
                    queue_full(m, q, d0);
                    return;
                }
                m.spend(BN + 4 + 4 + 12);
                d0 = d0.wrapping_sub(1);
                if d0 < reached {
                    m.spend(BT + BSR);
                    write_column_full(m, d0, rec);
                } else {
                    m.spend(BN + 24);
                    let v = m.read_u16(rec + S::R_SCB3);
                    vram(m, S::SCB3_FIRST.wrapping_add(d0), v);
                    m.spend(12 + BRA);
                }
                let stop = is_last(m, rec);
                rec += S::RECORD_SIZE;
                m.spend(20);
                if stop {
                    m.spend(BN + BRA);
                    break;
                }
                m.spend(BT);
            }
        }
        m.spend(6 + BT + 20 + 12);
        m.write_u16(q + S::QUEUE_RESULT, d0.wrapping_sub(first));
        let mut to = if prev < 0 {
            m.spend(BN + 4);
            first
        } else {
            m.spend(BT);
            prev as u16
        };
        m.spend(4);
        if to >= d0 {
            m.spend(BN + 4);
            to = d0;
        } else {
            m.spend(BT);
        }
        hide_run(m, first, to.wrapping_sub(first));
        m.write_u16(q + S::QUEUE_LIMIT, d0);
        m.spend(12 + RTS);
    }
}

/// The queue's area is full: no free sprite is left.
fn queue_full(m: &mut impl Memory, q: u32, reached: u16) {
    m.write_u16(q + S::QUEUE_LIMIT, reached);
    m.write_u16(q + S::QUEUE_RESULT, 0);
}

/// Column record pointed at by list entry `e`.
fn first_record(m: &mut impl Memory, e: u32) -> u32 {
    let off = m.read_u16(e) as i16;
    S::RECORDS.wrapping_add(off as u32)
}

fn is_last(m: &mut impl Memory, rec: u32) -> bool {
    m.read_u8(rec + S::R_SCB2) & S::R_LAST != 0
}

/// Writes to VRAM entries `[start, end)` of the list in the sprite area of
/// queue `q`, alternating direction every frame; records how far it got.
/// Original: `SpriteQueue_RenderRange_05b370`.
pub fn render_range(m: &mut impl Memory, q: u32, mut start: u32, mut end: u32) {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, BSR, RTS};
    let limit = m.read_u16(q + S::QUEUE_LIMIT);
    let active = !m.read_u8(q + S::QUEUE_ACTIVE);
    m.write_u8(q + S::QUEUE_ACTIVE, active);
    let first = m.read_u16(q + S::QUEUE_FIRST);
    let last = m.read_u16(q + S::QUEUE_LAST);
    // Cycles: reading the limit and toggling the direction (12 + 12), preparing
    // each direction (42); head of each entry `cmpa` + `bls`; per column both
    // comparisons, the `bsr` and the advance.
    let mut c = 24 + 42;
    let mut cut = false;
    let mut d0;
    if active & 0x80 != 0 {
        // Forwards, from the first sprite of the area.
        c += BN;
        d0 = first;
        'outer: while end > start {
            c += 6 + BN + 32;
            let mut rec = first_record(m, start);
            loop {
                if d0 >= last {
                    c += 4 + BT;
                    cut = true;
                    break 'outer;
                }
                if d0 >= limit {
                    c += 4 + BN + 4 + BT;
                    cut = true;
                    break 'outer;
                }
                c += 4 + BN + 4 + BN + BSR;
                m.spend(c);
                // `addq`, `addi`, `tst.b` and `adda` after the column.
                c = 4 + 8 + 12 + 8;
                write_column(m, d0, rec);
                d0 = d0.wrapping_add(1);
                let stop = is_last(m, rec);
                rec += S::RECORD_SIZE;
                if stop {
                    c += BN + 8 + BRA;
                    break;
                }
                c += BT;
            }
            start += S::SORT_KEY_SIZE;
        }
        // List finished: `bls` + `bra.w` to the exit.
        if !cut {
            c += 6 + BT + BRA;
        }
    } else {
        // Backwards, from the last sprite of the area.
        c += BT;
        d0 = last;
        'outer: while end > start {
            c += 6 + BN + 40;
            end -= S::SORT_KEY_SIZE;
            let mut rec = first_record(m, end);
            loop {
                if first >= d0 {
                    c += 4 + BT;
                    cut = true;
                    break 'outer;
                }
                if limit >= d0 {
                    c += 4 + BN + 4 + BT;
                    cut = true;
                    break 'outer;
                }
                d0 = d0.wrapping_sub(1);
                c += 4 + BN + 4 + BN + 4 + 8 + BSR;
                m.spend(c);
                c = 12 + 8;
                write_column(m, d0, rec);
                let stop = is_last(m, rec);
                rec += S::RECORD_SIZE;
                if stop {
                    c += BN + BRA;
                    break;
                }
                c += BT;
            }
        }
        if !cut {
            c += 6 + BT;
        }
    }
    m.write_u16(q + S::QUEUE_REACHED, d0);
    m.spend(c + 12 + RTS);
}

/// Key at position `pos` of the heap (in bytes, from 4).
fn heap_key(m: &mut impl Memory, pos: u16) -> u32 {
    m.read_u32(S::SORT_KEYS - S::SORT_KEY_SIZE + u32::from(pos))
}

fn set_heap_key(m: &mut impl Memory, pos: u16, v: u32) {
    m.write_u32(S::SORT_KEYS - S::SORT_KEY_SIZE + u32::from(pos), v);
}

/// Sinks `v` from `pos` in a heap of `size` bytes. Returns the original's
/// cycles from `move.w d6,d5` until `v` is stored.
fn sift_down(m: &mut impl Memory, mut pos: u16, size: u16, v: u32) -> u32 {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT};
    let mut c = 4 + 4 + 4;
    let mut child = pos.wrapping_add(pos);
    loop {
        let mut k = heap_key(m, child);
        c += 18 + 4;
        if child < size {
            let right = heap_key(m, child + 4);
            c += BN + 18 + 4;
            if right >= k {
                k = right;
                child += 4;
                c += BN + 4 + 4;
            } else {
                c += BT;
            }
        } else {
            c += BT;
        }
        c += 4;
        if k < v {
            c += BT;
            break;
        }
        set_heap_key(m, pos, k);
        pos = child;
        child = child.wrapping_add(child);
        c += BN + 18 + 4 + 4 + 4;
        if size < child {
            c += BN;
            break;
        }
        c += BT;
    }
    set_heap_key(m, pos, v);
    c + 18
}

/// Sorts (heap) the `size / 4` keys of the first queue. Returns the original's
/// cycles (without the entry `lea`).
fn heap_sort(m: &mut impl Memory, mut size: u16) -> u32 {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT};
    let mut pos = (size >> 1) & 0xFFFC;
    if size == 0 {
        return BT;
    }
    if pos == 0 {
        return BN + 20 + BT;
    }
    let mut c = BN + 20 + BN;
    while pos != 0 {
        let v = heap_key(m, pos);
        c += 18 + sift_down(m, pos, size, v) + 4;
        pos -= 4;
        c += if pos != 0 { BT } else { BN };
    }
    c += 4;
    loop {
        let top = heap_key(m, 4);
        let v = heap_key(m, size);
        set_heap_key(m, size, top);
        size -= 4;
        c += 16 + 18 + 18 + 4 + 4;
        if size == 4 {
            set_heap_key(m, 4, v);
            return c + BT + 16;
        }
        c += BN + sift_down(m, 4, size, v) + 10;
    }
}

/// Sorts (insertion) the second queue, from `from` to the end of the list.
/// Returns the original's cycles from `cmpi.w #$344,d7`.
fn insertion_sort(m: &mut impl Memory, from: u16) -> u32 {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT};
    if from >= S::SECOND_SORT_LIMIT {
        return 8 + BT;
    }
    let mut c = 8 + BN + 8 + 16;
    let lo = S::SORT_KEYS + u32::from(from);
    let end = S::SORT_KEYS + S::DRAW_LIST_SECOND;
    let mut next = lo + 4;
    while next < end {
        let v = m.read_u32(next);
        let mut a3 = next - 4;
        next += 4;
        let mut d1 = m.read_u32(a3);
        c += 4 + 12 + 14 + 4;
        if d1 <= v {
            c += BT + 6 + if next < end { BT } else { BN };
            continue;
        }
        c += BN;
        loop {
            m.write_u32(a3 + 4, d1);
            a3 -= 4;
            d1 = m.read_u32(a3);
            c += 16 + 14 + 6;
            if lo > a3 {
                c += BT;
                break;
            }
            c += BN + 4;
            if d1 <= v {
                c += BN;
                break;
            }
            c += BT;
        }
        m.write_u32(a3 + 4, v);
        c += 16 + 6 + if next < end { BT } else { BN };
    }
    c
}

/// Sorts both queues and writes their sprites (SCB1, SCB2 and SCB4) to VRAM;
/// leaves the queues ready for the vblank. Original:
/// `SpriteQueue_SortAndRenderSCB1_05b232`.
pub fn sort_and_render(m: &mut impl Memory) {
    use crate::cycles::{BSR, RTS};
    let fill = [m.read_u16(S::QUEUE_FILL[0]), m.read_u16(S::QUEUE_FILL[1])];
    // Cycles: entry (20 + 16 + 12) and the sorts; the second starts with 16 +
    // 16 + 12. Before each `bsr` to the renderer, preparing the queue (14 + 20
    // + 16 + 20 + 24 + 16 + 12 + 18; 16 + 20 + 12 + 16 + 16 + 12 + 8) and at
    // the end 12 + 12 + `rts`.
    let c = 48 + heap_sort(m, fill[0]) + 44 + insertion_sort(m, fill[1]);
    m.spend(c + 140 + BSR);
    let q = S::QUEUES[0];
    let v = m.read_u16(S::BAND_FIRST);
    m.write_u16(q + S::QUEUE_FIRST, v);
    let v = m.read_u16(S::BAND_SPLIT[0]);
    m.write_u16(q + S::QUEUE_LAST, v);
    render_range(m, q, S::DRAW_LIST, S::DRAW_LIST + u32::from(fill[0]));
    m.spend(100 + BSR);
    let q = S::QUEUES[1];
    let v = m.read_u16(S::BAND_END);
    m.write_u16(q + S::QUEUE_FIRST, v);
    m.write_u16(q + S::QUEUE_LAST, S::BAND_TOTAL);
    render_range(m, q, S::DRAW_LIST + u32::from(fill[1]), S::DRAW_LIST + S::DRAW_LIST_SECOND);
    m.write_u8(S::FLUSH_PENDING, 0xFF);
    m.spend(12 + 12 + RTS);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestMachine;

    /// Last VRAM write (address, data): `vram` writes the long to
    /// `REG_VRAMADDR`.
    fn last_write(m: &mut TestMachine) -> (u16, u16) {
        (m.read_u16(hw::VRAM_ADDR), m.read_u16(hw::VRAM_ADDR + 2))
    }

    #[test]
    fn full_column_ends_with_scb2_after_scb3() {
        let mut m = TestMachine::default();
        let rec = S::RECORDS;
        m.write_u32(rec + S::R_TILES, 0x20_0000);
        m.write_u16(rec + S::R_SCB2, 0x0FFF);
        m.write_u16(rec + S::R_SCB3, 0x1234);
        m.write_u16(rec + S::R_SCB4, 0x0002);
        write_column_full(&mut m, 4, rec);
        assert_eq!(last_write(&mut m), (S::SCB2 + 5, 0x0FFF));
    }

    #[test]
    fn heap_sort_orders_keys() {
        let mut m = TestMachine::default();
        let keys = [5u32, 1, 9, 3, 7, 2];
        for (i, k) in keys.iter().enumerate() {
            m.write_u32(S::SORT_KEYS + 4 * i as u32, *k);
        }
        heap_sort(&mut m, 4 * keys.len() as u16);
        let got: Vec<u32> = (0..keys.len()).map(|i| m.read_u32(S::SORT_KEYS + 4 * i as u32)).collect();
        assert_eq!(got, vec![1, 2, 3, 5, 7, 9]);
    }

    #[test]
    fn insertion_sort_orders_second_queue() {
        let mut m = TestMachine::default();
        let from = (S::DRAW_LIST_SECOND - 16) as u16;
        for (i, k) in [8u32, 4, 6, 1].iter().enumerate() {
            m.write_u32(S::SORT_KEYS + u32::from(from) + 4 * i as u32, *k);
        }
        insertion_sort(&mut m, from);
        let got: Vec<u32> = (0..4).map(|i| m.read_u32(S::SORT_KEYS + u32::from(from) + 4 * i)).collect();
        assert_eq!(got, vec![1, 4, 6, 8]);
    }
}

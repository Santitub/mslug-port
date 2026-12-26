//! Fixed texts on the fix layer: credits and difficulty level, and the frame
//! erased at the start of each scene. Original:
//! `Hud_DrawCreditsAndOverlay_001db8`, `FixOverlay_DrawCreditsOrFree_052050`,
//! `FixOverlay_PutCreditsLine_0520e2`, `FixOverlay_ClearCreditsArea_0521b2`,
//! `$05223A` (level), `FixLayer_QuadBatch_046AC6`, `Fix_BlitRect_05DA9C`.

use crate::layout::{bios_ram, hud as H, hw};
use crate::cycles::{branch, BRA, BSR, JMP_ABS, JSR, RTS};
use crate::layout::fix_anim as FA;
use crate::mem::Memory;

/// Writes a character (with its attributes) on the fix layer.
pub fn put(m: &mut impl Memory, at: u16, ch: u16) {
    m.write_u16(hw::VRAM_ADDR, at);
    m.write_u16(hw::VRAM_RW, ch);
}

/// [`put`] with the time of its `move.l` / `movem.w`, and then `after`.
pub fn put_then(m: &mut impl Memory, at: u16, ch: u16, after: u32) {
    put(m, at, ch);
    m.spend(20 + after);
}

/// 2×2 character in the order and at the pace of the original, which repeats
/// this unrolled piece in many places: (0,0) (1,0) (0,1) (1,1). Counts up to
/// the last write (120); the caller counts what follows.
pub fn put_quad(m: &mut impl Memory, at: u16, ch: u16) {
    put_then(m, at, ch, 8 + 4);
    put_then(m, at.wrapping_add(H::COLUMN), ch.wrapping_add(1), 8 + 8);
    put_then(m, at.wrapping_add(1), ch.wrapping_add(0x10), 8 + 4);
    put_then(m, at.wrapping_add(H::COLUMN + 1), ch.wrapping_add(0x11), 0);
}

/// `n` consecutive blank characters from `at`.
fn blank(m: &mut impl Memory, at: u16, n: u16) {
    for k in 0..n {
        put_then(m, at + k * H::COLUMN, H::ATTR | u16::from(H::BLANK), 8);
        dbra_step(m, k, n);
    }
}

/// The original prepares the attributes and sets them again to the same value
/// if bit 4 of the orders is 1: only the time changes (`again`).
fn attrs(m: &mut impl Memory, setup: u32, again: u32) {
    let same = m.read_u8(H::FLAGS) & H::ATTR_AGAIN == 0;
    m.spend(setup);
    if !branch(m, same) {
        m.spend(again);
    }
}

fn arcade(m: &mut impl Memory) -> bool {
    m.read_u8(bios_ram::MVS_FLAG) != 0
}

/// Does cell `a` fall in the visible area? Counts the original's two (signed)
/// comparisons.
fn visible(m: &mut impl Memory, a: u16) -> bool {
    m.spend(8);
    if branch(m, a as i16 > H::FIX_LAST as i16) {
        return false;
    }
    m.spend(8);
    !branch(m, (a as i16) < H::FIX_FIRST as i16)
}

/// Pass `k` of `n` of a `dbra` loop.
fn dbra_step(m: &mut impl Memory, k: u16, n: u16) {
    m.spend(if k + 1 < n { 10 } else { 14 });
}

/// Fills a rectangle of the fix layer with `ch` (only inside the visible area).
/// Original: `Fix_BlitRect_05DA9C` (a1, d0, d1, d2).
pub fn fill_rect(m: &mut impl Memory, at: u16, ch: u16, cols: u16, rows: u16) {
    m.spend(32);
    for r in 0..rows {
        m.spend(8);
        for c in 0..cols {
            let a = at.wrapping_add(r).wrapping_add(c.wrapping_mul(H::COLUMN));
            if visible(m, a) {
                put_then(m, a, ch, 0);
            }
            m.spend(8);
            dbra_step(m, c, cols);
        }
        m.spend(8);
        dbra_step(m, r, rows);
    }
    m.spend(20 + RTS);
}

/// Block of consecutive characters: `ch` in the first column, +1 per column and
/// +`TILE_ROW_STEP` per row (only inside the visible area). Original:
/// `ThunkTarget_05da56` (a1, d0, d1, d2).
pub fn fill_tiles(m: &mut impl Memory, at: u16, ch: u16, cols: u16, rows: u16) {
    m.spend(32);
    for r in 0..rows {
        m.spend(18);
        let row_ch = ch.wrapping_add(r.wrapping_mul(crate::layout::fix::TILE_ROW_STEP));
        for c in 0..cols {
            let a = at.wrapping_add(r).wrapping_add(c.wrapping_mul(H::COLUMN));
            if visible(m, a) {
                put_then(m, a, row_ch.wrapping_add(c), 0);
            }
            m.spend(12);
            dbra_step(m, c, cols);
        }
        m.spend(24);
        dbra_step(m, r, rows);
    }
    m.spend(20 + RTS);
}

/// ROM text at `text` from `at` with attributes `attr` (`TEXT_NEWLINE` = next
/// row, `TEXT_END` = end). Original: `Fix_BlitStream_05DAD8` (a1, a2, d0).
/// Returns where the text ended in ROM.
pub fn draw_text(m: &mut impl Memory, at: u16, text: u32, attr: u16) -> u32 {
    use crate::layout::fix::{TEXT_END, TEXT_NEWLINE};
    let (mut row, mut pos, mut p) = (at, at, text);
    m.spend(8 + 10);
    loop {
        m.spend(16);
        let c = m.read_u8(p);
        p += 1;
        if branch(m, c == TEXT_END) {
            m.spend(8 + RTS);
            return p;
        }
        m.spend(8);
        if branch(m, c == TEXT_NEWLINE) {
            m.spend(8 + 4 + BRA + 10);
            row = row.wrapping_add(1);
            pos = row;
            continue;
        }
        if visible(m, pos) {
            m.spend(4);
            put_then(m, pos, attr | u16::from(c), 0);
        }
        m.spend(8 + BRA);
        pos = pos.wrapping_add(H::COLUMN);
    }
}

/// Erases the screen frame. Original: `FixLayer_QuadBatch_046AC6`.
pub fn clear_border(m: &mut impl Memory) {
    for (at, cols, rows) in H::BORDER {
        m.spend(16 + JSR);
        fill_rect(m, at, u16::from(H::BLANK), cols, rows);
    }
    m.spend(RTS);
}

/// Erases the frame with a taller lower strip. Original:
/// `FixLayer_ClearTopRows_046a96`.
pub fn clear_border_tall(m: &mut impl Memory) {
    for (k, (at, cols, rows)) in H::BORDER_TALL.into_iter().chain(H::BORDER[2..].iter().copied()).enumerate() {
        if k == H::BORDER_TALL.len() {
            m.spend(BRA);
        }
        m.spend(16 + JSR);
        fill_rect(m, at, u16::from(H::BLANK), cols, rows);
    }
    m.spend(RTS);
}

/// A "CREDITS nn" line at `at` with the BCD credits in `credits`. Original:
/// `FixOverlay_PutCreditsLine_0520e2`.
fn credits_line(m: &mut impl Memory, at: u16, credits: u32) {
    let n = m.read_u8(credits);
    m.spend(20);
    for (k, &ch) in H::CREDITS_TEXT.iter().enumerate() {
        let k = k as u16;
        if k == 6 {
            m.spend(24);
            if !branch(m, n >= 2) {
                m.spend(4);
            }
        }
        m.spend(match k {
            6 => 0,
            7 => 8 + 8,
            _ => 8,
        });
        let ch = if k == 6 && n < 2 { H::BLANK } else { ch };
        put_then(m, at + k * H::COLUMN, H::ATTR | u16::from(ch), 0);
        if k < 6 {
            m.spend(8);
            dbra_step(m, k, 6);
        }
    }
    m.spend(8 + 4 + 14 + BSR);
    for (k, d) in [n >> 4, n & 0xF].into_iter().enumerate() {
        if k == 1 {
            m.spend(8 + 4);
        }
        m.spend(8);
        put_then(m, at + (8 + k as u16) * H::COLUMN, H::ATTR | u16::from(b'0' + d), 8 + RTS);
    }
}

/// Credits. Original: `FixOverlay_DrawCreditsOrFree_052050`.
pub fn draw_credits(m: &mut impl Memory) {
    m.spend(16);
    let mvs = arcade(m);
    if !branch(m, !mvs) {
        let hidden = m.read_u8(H::BIOS_HIDE) & H::HIDE_CREDITS != 0;
        m.spend(24);
        if branch(m, hidden) {
            m.spend(RTS);
            return;
        }
    }
    let flags = m.read_u8(H::FLAGS);
    m.spend(20);
    if branch(m, flags & H::CLEAR_CREDITS != 0) {
        for (at, n) in H::CREDITS_CLEAR {
            attrs(m, 40, 12);
            blank(m, at, n);
        }
        m.write_u8(H::FLAGS, flags & !(H::DRAW_CREDITS | H::CLEAR_CREDITS));
        m.spend(20 + RTS);
        return;
    }
    m.spend(20);
    if branch(m, flags & H::DRAW_CREDITS == 0) {
        m.spend(RTS);
        return;
    }
    m.spend(BSR);
    for (k, (at, n)) in H::CREDITS_AREA.into_iter().enumerate() {
        if k == 0 {
            attrs(m, 40, 12);
        } else {
            m.spend(8);
        }
        blank(m, at, n);
    }
    m.spend(RTS + 16);
    let mut credits = if branch(m, !mvs) {
        m.spend(20);
        H::CREDITS_AES
    } else {
        let valid = m.read_u16(H::CREDITS_MVS_VALID) != 0;
        m.spend(20 + 16);
        if branch(m, valid) {
            H::CREDITS_MVS
        } else {
            m.spend(20 + BRA);
            H::CREDITS_BACKUP
        }
    };
    attrs(m, 24, 4);
    // With a single slot (or on console) there is one counter per player.
    m.spend(16);
    let per_player = branch(m, !mvs) || {
        let several = m.read_u8(H::BIOS_SLOTS) != 1;
        m.spend(20);
        !branch(m, several)
    };
    if per_player {
        m.spend(4 + BSR);
        credits_line(m, H::CREDITS_P1, credits);
        m.spend(8);
        credits += 1;
    }
    m.spend(4);
    credits_line(m, H::CREDITS_P2, credits);
}

/// Difficulty level (arcade only). Original: `$05223A`.
pub fn draw_level(m: &mut impl Memory) {
    m.spend(16);
    let mvs = arcade(m);
    if branch(m, !mvs) {
        m.spend(RTS);
        return;
    }
    let hidden = m.read_u8(H::BIOS_HIDE) & H::HIDE_LEVEL != 0;
    m.spend(24);
    if branch(m, hidden) {
        m.spend(RTS);
        return;
    }
    let flags = m.read_u8(H::FLAGS);
    m.spend(20);
    if branch(m, flags & H::CLEAR_LEVEL != 0) {
        attrs(m, 40, 12);
        blank(m, H::LEVEL_POS, H::LEVEL_CLEAR);
        m.write_u8(H::FLAGS, flags & !(H::DRAW_LEVEL | H::CLEAR_LEVEL));
        m.spend(20 + RTS);
        return;
    }
    m.spend(20);
    if branch(m, flags & H::DRAW_LEVEL == 0) {
        m.spend(RTS);
        return;
    }
    attrs(m, 48, 4);
    for (k, &t) in H::LEVEL_TILES.iter().enumerate() {
        m.spend(8);
        put_then(m, H::LEVEL_POS + k as u16 * H::COLUMN, H::ATTR | u16::from(t), 8);
        dbra_step(m, k as u16, H::LEVEL_TILES.len() as u16);
    }
    let level = crate::tweaks::difficulty(m).wrapping_add(b'1');
    m.spend(16 + 8);
    put_then(m, H::LEVEL_POS + 6 * H::COLUMN, H::ATTR | u16::from(level), RTS);
}

/// Per-frame part in the scenes: credits and level. Original:
/// `Hud_DrawCreditsAndOverlay_001db8`.
pub fn draw(m: &mut impl Memory) {
    m.write_u8(H::FLAGS, H::EVERY_FRAME);
    m.spend(16 + JSR);
    draw_credits(m);
    m.spend(JMP_ABS);
    draw_level(m);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestMachine;

    #[test]
    fn border_stays_inside_fix_layer() {
        let mut m = TestMachine::default();
        fill_rect(&mut m, 0x74E0, 0x20, 2, 1);
        // The second column (0x7500) is left out: the last one written is
        // 0x74E0.
        assert_eq!(m.read_u16(hw::VRAM_ADDR), 0x74E0);
    }
}

/// Fix layer animation of task `t`: list of 8-byte frames {first tile (`$FFFF`
/// = end; 0 = jumps to the list at `+2`), columns, rows, frames} drawn at cell
/// `+$22`. Starts list `list`. Original: `$05DB58`.
pub fn fix_anim_start(m: &mut impl Memory, t: u32, list: u32) {
    m.spend(56);
    m.write_u32(t + FA::CURSOR, list);
    let n = m.read_u16(list + FA::FRAMES);
    m.write_u16(t + FA::LEFT, n);
    fix_anim_draw(m, t);
    m.spend(RTS);
}

/// Draws the current frame. Original: `$05DBC2`.
pub fn fix_anim_draw(m: &mut impl Memory, t: u32) {
    m.spend(76);
    let f = m.read_u32(t + FA::CURSOR);
    let at = m.read_u16(t + FA::CELL);
    let (ch, cols, rows) = (m.read_u16(f), m.read_u16(f + 2), m.read_u16(f + 4));
    fill_tiles(m, at, ch, cols, rows);
    m.spend(RTS);
}

/// Erases the current frame. Original: `$05DBDC`.
pub fn fix_anim_erase(m: &mut impl Memory, t: u32) {
    m.spend(28);
    let f = m.read_u32(t + FA::CURSOR);
    let end = m.read_u16(f) == FA::END;
    if branch(m, end) {
        m.spend(16);
        return;
    }
    m.spend(56);
    let at = m.read_u16(t + FA::CELL);
    let (cols, rows) = (m.read_u16(f + 2), m.read_u16(f + 4));
    fill_rect(m, at, FA::BLANK, cols, rows);
    m.spend(RTS);
}

/// One frame of the animation; returns whether it has ended. Original:
/// `$05DB6A`.
pub fn fix_anim_step(m: &mut impl Memory, t: u32) -> bool {
    m.spend(28);
    let cur = m.read_u32(t + FA::CURSOR);
    let end = m.read_u16(cur) == FA::END;
    if branch(m, end) {
        m.spend(36);
        return true;
    }
    m.spend(28);
    let n = m.read_u16(t + FA::LEFT).wrapping_sub(1);
    m.write_u16(t + FA::LEFT, n);
    if branch(m, n as i16 > 0) {
        m.spend(36);
        return false;
    }
    m.spend(JSR);
    fix_anim_erase(m, t);
    m.spend(16 + 16 + 12);
    let f = m.read_u32(t + FA::CURSOR) + FA::FRAME_LEN;
    m.write_u32(t + FA::CURSOR, f);
    let code = m.read_u16(f);
    if branch(m, code != 0) {
        m.spend(12);
        branch(m, code == FA::END);
    }
    match code {
        0 => {
            m.spend(16 + JSR);
            let next = m.read_u32(f + 2);
            fix_anim_start(m, t, next);
            m.spend(20 + RTS);
            false
        }
        FA::END => {
            m.spend(36);
            true
        }
        _ => {
            m.spend(12 + 12 + JSR);
            let n = m.read_u16(f + FA::FRAMES);
            m.write_u16(t + FA::LEFT, n);
            fix_anim_draw(m, t);
            m.spend(BRA + 20 + RTS);
            false
        }
    }
}

/// Writes `v` in hexadecimal (4 digits, one per column) on the fix layer from
/// `at`; leaves the digits in `HEX_DIGITS`. Original: `$05D6C2`.
pub fn put_hex4(m: &mut impl Memory, at: u16, v: u16) {
    m.spend(370);
    for k in 0..4u32 {
        let d = (v >> (12 - 4 * k)) & 0xF;
        m.write_u16(H::HEX_DIGITS + 2 * k, d);
    }
    for k in 0..4u32 {
        let d = m.read_u16(H::HEX_DIGITS + 2 * k);
        let ch = m.read_u8(H::HEX_CHARS + u32::from(d));
        m.spend(34);
        put_then(m, at.wrapping_add(k as u16 * H::COLUMN), u16::from(ch), 8);
        dbra_step(m, k as u16, 4);
    }
    m.spend(RTS);
}

/// List of glyphs of `cols` × `rows` tiles (ended by `GLYPH_END`) with
/// attributes `attr`, one after another from `at`. Returns the final position
/// and the list after the mark. Original: `$05DB1A`.
pub fn draw_glyph_list(m: &mut impl Memory, mut at: u16, list: u32, attr: u16, cols: u16, rows: u16) -> (u16, u32) {
    m.spend(4);
    let mut p = list;
    loop {
        m.spend(16);
        let g = m.read_u16(p);
        p += 2;
        if !branch(m, g != H::GLYPH_END) {
            m.spend(16);
            return (at, p);
        }
        m.spend(4 + 20 + JSR);
        fill_tiles(m, at, g | attr, cols, rows);
        m.spend(20 + 8 + BRA);
        at = at.wrapping_add(H::GLYPH_STEP);
    }
}

/// The `digits` hexadecimal digits of `value` with 2 × 2 glyphs from `at` and
/// attributes `attr`; leading zeros (except the last digit) are blank. Leaves
/// the digits in `HEX_DIGITS` and returns the final position. Original:
/// `$05D7BE` (8 cifras) / `$05D7D8` (4).
pub fn draw_number(m: &mut impl Memory, mut at: u16, value: u32, digits: u32, attr: u16) -> u16 {
    m.spend(if digits == 8 { 74 } else { 64 });
    for k in 0..digits - 1 {
        m.spend(58 + crate::cycles::shift(4 * (digits - 1 - k)));
        branch(m, k != digits - 2);
    }
    m.spend(68);
    for k in 0..digits {
        let d = ((value >> (4 * (digits - 1 - k))) & 0xF) as u16;
        m.write_u16(H::HEX_DIGITS + 2 * k, d);
    }
    let mut seen = false;
    for k in 0..digits {
        let mut d = m.read_u16(H::HEX_DIGITS + 2 * k);
        m.spend(12);
        let blank = !branch(m, d != 0)
            && {
                m.spend(4);
                !branch(m, seen)
            }
            && {
                m.spend(4);
                !branch(m, k == digits - 1)
            };
        if blank {
            m.spend(14);
            d = H::NUMBER_BLANK;
        } else {
            m.spend(4);
            seen = true;
        }
        m.spend(66);
        let g = m.read_u16(H::NUMBER_GLYPHS + u32::from(d) * 2).wrapping_add(attr);
        fill_tiles(m, at, g, 2, 2);
        m.spend(20 + 8 + crate::cycles::dbra_step(k, digits));
        at = at.wrapping_add(H::GLYPH_STEP);
    }
    m.spend(RTS);
    at
}

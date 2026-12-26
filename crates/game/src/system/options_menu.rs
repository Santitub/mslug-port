//! Options menu: difficulty (4 levels), lives (1..5) and, in Europe, language;
//! A on "EXIT" stores the settings and ends the scene. The credits row has
//! routines but the menu never calls them. Also the two-row choice of the
//! continue screen (AES), whose row 1 leads to this menu. Original:
//! `OptionsMenu_*`, `OptionSelect2_*`, `OptionSelect_*Cursor`,
//! `Input_PressedEither_099ed2`
//! (`asm/frontend/hiscore_memcard_options_09773c.s`), `FixGlyph16_*`,
//! `FixGlyphRun_*` (`asm/video/hud_fix_glyph16_099f3a.s`).

use crate::cycles::{branch, taken, JSR, RTS};
use super::{continue_count, hud, player_hud, tasks};
use crate::layout::{options_menu as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn europe(m: &mut impl Memory) -> bool {
    m.read_u8(L::REGION) == L::EUROPE
}

fn row(m: &mut impl Memory, t: u32) -> u16 {
    m.read_u16(t + L::ROW)
}

/// Buttons just pressed on pad 1 (or on 2 if 1 pressed nothing). Original:
/// `Input_PressedEither_099ed2`.
pub fn pressed(m: &mut impl Memory) -> u8 {
    m.spend(16);
    let p = m.read_u8(L::PRESSED[0]);
    let first = branch(m, p != 0);
    m.spend(if first { 16 } else { 32 });
    if first { p } else { m.read_u8(L::PRESSED[1]) }
}

/// Cursor on the current row (`ch` = drawn or erased). Original:
/// `FixGlyph16_DrawCursorA_099F3A` / `FixGlyph16_DrawCursorB_099F86`.
fn cursor(m: &mut impl Memory, t: u32, ch: u16) {
    m.spend(16 + 12 + 8 + 14 + 4);
    let table = m.read_u32(t + L::ROW_TABLE);
    let r = u32::from(row(m, t));
    let at = m.read_u16(table + 2 * r);
    hud::put_quad(m, at, ch);
    m.spend(8 + RTS);
}

/// Original: `FixGlyphRun_Draw2F61F0_099FD2`.
fn draw_level(m: &mut impl Memory, t: u32) {
    m.spend(80);
    let text = L::LEVEL_TEXTS + u32::from(m.read_u8(t + L::LEVEL)) * L::LEVEL_TEXT_LEN;
    continue_count::big_text(m, L::LEVEL_AT, text, L::PAL);
    m.spend(RTS);
}

/// Large digit of field `field` at `at`. Original:
/// `FixGlyph16_DrawDigit72EF_099FF2` / `FixGlyph16_DrawDigit72F3_09A03C`.
fn draw_digit(m: &mut impl Memory, t: u32, field: u32, at: u16) {
    m.spend(4 + 4 + 12 + 8 + 8);
    let n = u16::from(m.read_u8(t + field));
    hud::put_quad(m, at, (n << 1).wrapping_add(L::DIGIT_BASE));
    m.spend(8 + RTS);
}

/// Original: `FixGlyphRun_DrawPad2P_09A086`.
fn draw_language(m: &mut impl Memory, t: u32) {
    m.spend(20);
    let eu = europe(m);
    if branch(m, !eu) {
        m.spend(16);
        return;
    }
    m.spend(16);
    let on = m.read_u8(t + L::LANG) == 1;
    let off = branch(m, !on);
    m.spend(if off { 20 } else { 30 } + 4 + 4 + JSR);
    let text = L::LANG_TEXTS[usize::from(on)];
    player_hud::draw_big_text(m, L::LANG_AT, text, L::PAL as u8);
    m.spend(RTS);
}

/// Clamps `v` to `MIN..=MAX` (unsigned comparisons, like the original).
fn clamp(m: &mut impl Memory, v: u8) -> u8 {
    taken(m, v < L::MIN, 12);
    m.spend(16);
    taken(m, v > L::MAX, 12);
    v.clamp(L::MIN, L::MAX)
}

/// Creates the orbit, draws the menu with the current settings and the cursor
/// on the first row. Original: `OptionsMenu_Tpl_099ba6`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20 + JSR);
    tasks::spawn(m, L::ORBIT_TASK, t);
    m.spend(20);
    let eu = europe(m);
    let other = branch(m, !eu);
    m.spend(if other { 48 } else { 58 });
    let (rows, last) = if eu { (L::ROWS_EUROPE, L::LAST_ROW_EUROPE) } else { (L::ROWS, L::LAST_ROW) };
    m.write_u32(t + L::ROW_TABLE, rows);
    m.write_u16(t + L::LAST, last);
    for (at, text) in L::TEXTS {
        m.spend(4 + 20 + 4 + JSR);
        continue_count::big_text(m, at, text, L::PAL);
    }
    m.spend(20);
    let eu = europe(m);
    if taken(m, eu, 44) {
        player_hud::draw_big_text(m, L::TEXT_EUROPE.0, L::TEXT_EUROPE.1, L::PAL as u8);
    }
    m.spend(4 + 20 + 4 + JSR);
    continue_count::big_text(m, L::TEXT_EXIT.0, L::TEXT_EXIT.1, L::PAL);
    m.spend(122);
    m.write_u16(t + L::ROW, 0);
    let dip = u32::from(m.read_u8(L::DIFFICULTY) & L::DIFFICULTY_MASK);
    let level = m.read_u8(L::DIP_TO_LEVEL + dip);
    m.write_u8(t + L::LEVEL, level);
    let lives = m.read_u8(L::LIVES);
    let lives = clamp(m, lives);
    m.write_u8(t + L::N_LIVES, lives);
    m.spend(52);
    let credits = m.read_u8(L::CREDITS).wrapping_add(1);
    let credits = clamp(m, credits);
    m.write_u8(t + L::N_CREDITS, credits);
    m.spend(40);
    let other = m.read_u8(L::LANGUAGE) != 1;
    if taken(m, other, 12) {
        m.write_u8(t + L::LANG, 0);
    } else {
        m.write_u8(t + L::LANG, 1);
    }
    m.spend(JSR);
    draw_level(m, t);
    m.spend(JSR);
    draw_digit(m, t, L::N_LIVES, L::LIVES_AT);
    m.spend(JSR);
    draw_language(m, t);
    m.spend(JSR);
    cursor(m, t, L::CURSOR);
    m.write_u32(t + T::HANDLER, L::LOOP);
    m.spend(16 + 12);
    run(m)
}

/// One frame of the menu. Original: `OptionsMenu_Tpl_099ba6` (`$099CEE`) y
/// `OptionsMenu_Row1/Row2/NavDown/NavUp/Adj*`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    let p = pressed(m);
    let leave = !branch(m, p & L::B_A == 0) && {
        m.spend(24);
        let other = m.read_u16(t + L::LAST) != row(m, t);
        !branch(m, other)
    };
    if leave {
        m.spend(138);
        save(m, t);
        m.spend(24);
        m.write_u8(crate::layout::script::SCENE_BUSY, 0);
        return tasks::finish(m);
    }
    // Quirk: with A pressed outside the last row, the original has overwritten
    // the buttons with the number of the last row and does not look at the
    // sides.
    let p = if p & L::B_A != 0 { m.read_u16(t + L::LAST) as u8 } else { p };
    let lr = p & (L::B_LEFT | L::B_RIGHT);
    m.spend(8);
    if !branch(m, lr == 0) {
        let r = row(m, t);
        m.spend(16);
        if !branch(m, r != 0) {
            m.spend(JSR);
            adjust_level(m, t, lr);
            m.spend(RTS);
            return Flow::Return;
        }
        m.spend(16);
        if !branch(m, r != 1) {
            m.spend(JSR);
            adjust_lives(m, t, lr);
            m.spend(RTS);
            return Flow::Return;
        }
        m.spend(20);
        let eu = europe(m);
        if !branch(m, !eu) {
            m.spend(16);
            if !branch(m, r != 2) {
                m.spend(JSR);
                adjust_language(m, t, lr);
                m.spend(RTS);
                return Flow::Return;
            }
        }
    }
    navigate(m, t);
    Flow::Return
}

/// Stores the chosen settings in the BIOS ones.
fn save(m: &mut impl Memory, t: u32) {
    let level = u32::from(m.read_u8(t + L::LEVEL));
    let dip = m.read_u8(L::LEVEL_TO_DIP + level);
    m.write_u8(L::DIFFICULTY, dip);
    let lives = m.read_u8(t + L::N_LIVES);
    m.write_u8(L::LIVES, lives);
    let credits = m.read_u8(t + L::N_CREDITS).wrapping_sub(1);
    m.write_u8(L::CREDITS, credits);
    let eu = europe(m);
    if taken(m, eu, 24) {
        let lang = m.read_u8(t + L::LANG);
        m.write_u8(L::LANGUAGE, lang);
    }
}

/// Up/down (new press): moves the cursor, wrapping around. Original:
/// `OptionsMenu_NavDown_099d94`, `OptionsMenu_NavUp_099dbe`.
fn navigate(m: &mut impl Machine, t: u32) {
    m.spend(24);
    let p = pressed(m);
    if taken(m, p & L::B_DOWN != 0, JSR) {
        cursor(m, t, L::CURSOR_ERASE);
        m.spend(12 + 12 + 12);
        let r = row(m, t).wrapping_add(1);
        let over = r > m.read_u16(t + L::LAST);
        taken(m, over, 12);
        m.spend(JSR);
        let r = if over { 0 } else { r };
        m.write_u16(t + L::ROW, r);
        cursor(m, t, L::CURSOR);
        m.spend(RTS);
        return;
    }
    m.spend(24);
    let up = pressed(m) & L::B_UP != 0;
    if taken(m, up, JSR) {
        cursor(m, t, L::CURSOR_ERASE);
        m.spend(12);
        let r = row(m, t);
        taken(m, r == 0, 20);
        m.spend(16);
        let r = if r == 0 { m.read_u16(t + L::LAST) } else { r - 1 };
        m.write_u16(t + L::ROW, r);
        cursor(m, t, L::CURSOR);
    }
    m.spend(16);
}

/// Original: `OptionsMenu_AdjDifficulty_099de4`.
fn adjust_level(m: &mut impl Machine, t: u32, lr: u8) -> Flow {
    m.spend(8);
    let v = m.read_u8(t + L::LEVEL);
    let left = lr & L::B_LEFT != 0;
    let cost = if branch(m, !left) { 8 + 8 + 44 } else { 44 };
    m.spend(cost);
    let v = if lr & L::B_LEFT != 0 { v.wrapping_sub(1) } else { v.wrapping_add(1) };
    m.write_u8(t + L::LEVEL, v & L::LEVEL_MASK);
    draw_level(m, t);
    m.spend(RTS);
    Flow::Return
}

/// Cost of adding one to `v` or subtracting it without going out of range
/// (`left` = subtract).
fn adjust_cost(m: &mut impl Memory, v: u8, left: bool) {
    if branch(m, !left) {
        m.spend(8 + 8 + 28);
        taken(m, v.wrapping_add(1) > L::MAX, 12);
    } else {
        m.spend(28);
        taken(m, v.wrapping_sub(1) < L::MIN, 12);
    }
    m.spend(JSR);
}

/// Original: `OptionsMenu_AdjLives_099e14`.
fn adjust_lives(m: &mut impl Machine, t: u32, lr: u8) -> Flow {
    m.spend(8);
    let v = m.read_u8(t + L::N_LIVES);
    adjust_cost(m, v, lr & L::B_LEFT != 0);
    let v = if lr & L::B_LEFT != 0 { v.wrapping_sub(1).max(L::MIN) } else { v.wrapping_add(1).min(L::MAX) };
    m.write_u8(t + L::N_LIVES, v);
    draw_digit(m, t, L::N_LIVES, L::LIVES_AT);
    m.spend(RTS);
    Flow::Return
}

/// Original: `OptionsMenu_Adj2PMode_099e9c`.
fn adjust_language(m: &mut impl Machine, t: u32, lr: u8) -> Flow {
    m.spend(28);
    m.spend(10);
    let left = lr & L::B_LEFT != 0;
    let cost = if branch(m, !left) { 8 + 8 + 28 } else { 28 };
    m.spend(cost);
    m.write_u8(t + L::LANG, if lr & L::B_LEFT != 0 { 0 } else { 1 });
    draw_language(m, t);
    m.spend(RTS);
    Flow::Return
}

/// Credits row (not used by the menu). Original:
/// `OptionsMenu_AdjCredits_099e58`.
pub fn adjust_credits(m: &mut impl Memory, t: u32, lr: u8) {
    m.spend(8);
    let v = m.read_u8(t + L::N_CREDITS);
    if lr & (L::B_LEFT | L::B_RIGHT) != 0 {
        adjust_cost(m, v, lr & L::B_LEFT != 0);
    } else {
        m.spend(10 + 8 + 10 + 16);
    }
    if lr & L::B_LEFT != 0 {
        m.write_u8(t + L::N_CREDITS, v.wrapping_sub(1).max(L::MIN));
    } else if lr & L::B_RIGHT != 0 {
        m.write_u8(t + L::N_CREDITS, v.wrapping_add(1).min(L::MAX));
    } else {
        return;
    }
    draw_digit(m, t, L::N_CREDITS, L::CREDITS_AT);
    m.spend(RTS);
}

// --- Choice of the continue screen --------------------------------------

/// Cursor of the choice on the current row. Original:
/// `OptionSelect_DrawCursor_099ee4`.
fn choice_cursor(m: &mut impl Memory, t: u32) {
    m.spend(20 + 12 + 8 + 14 + 4);
    let r = u32::from(row(m, t));
    let at = m.read_u16(L::CHOICE_ROWS + 2 * r);
    hud::put_then(m, at, L::CHOICE_CURSOR[0], 8 + 4);
    hud::put_then(m, at.wrapping_add(crate::layout::hud::COLUMN), L::CHOICE_CURSOR[1], RTS);
}

/// Original: `OptionSelect_EraseCursor_099f10`.
fn choice_erase(m: &mut impl Memory, t: u32) {
    m.spend(20 + 12 + 8 + 14 + 4);
    let r = u32::from(row(m, t));
    let at = m.read_u16(L::CHOICE_ROWS + 2 * r);
    hud::put_then(m, at, L::CHOICE_BLANK, 8);
    hud::put_then(m, at.wrapping_add(crate::layout::hud::COLUMN), L::CHOICE_BLANK, RTS);
}

/// Draws both rows and the cursor on the first. Original:
/// `OptionSelect2_Tpl_099b06`.
pub fn choice(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    for (at, text) in L::CHOICE_TEXTS {
        m.spend(4 + 4 + 20 + JSR);
        hud::draw_text(m, at, text, L::CHOICE_ATTR);
    }
    m.write_u16(t + L::ROW, 0);
    m.spend(12 + JSR);
    choice_cursor(m, t);
    m.write_u32(t + T::HANDLER, L::CHOICE_LOOP);
    m.spend(16 + 12);
    choice_run(m)
}

/// A leaves the chosen row in `BACK_TO_TITLE`, ends the scene and is removed;
/// down/up toggle the row. Original: `OptionSelect2_Tpl_099b06` (`$099B3C`),
/// `OptionSelect2_Left_099b84`.
pub fn choice_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    let a = pressed(m) & L::B_A != 0;
    if taken(m, a, 60) {
        let r = row(m, t) & 1;
        m.write_u8(L::BACK_TO_TITLE, r as u8);
        m.write_u8(crate::layout::script::SCENE_BUSY, 0);
        return tasks::finish(m);
    }
    m.spend(24);
    let down = pressed(m) & L::B_DOWN != 0;
    let step = if taken(m, down, 16) {
        1
    } else {
        m.spend(24);
        let up = pressed(m) & L::B_UP != 0;
        if !taken(m, up, 16) {
            m.spend(16);
            return Flow::Return;
        }
        0xFFFF
    };
    choice_erase(m, t);
    m.spend(44);
    let r = row(m, t).wrapping_add(step) & 1;
    m.write_u16(t + L::ROW, r);
    choice_cursor(m, t);
    m.spend(RTS);
    Flow::Return
}

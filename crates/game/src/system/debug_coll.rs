//! Collision map view, only in debug mode (bit 0 of `DEBUG`, created by
//! `script::install_mission_slots`). With D held on pad 1, A paints on the fix
//! layer the low nibble of each cell (the solid types), B the high one and C
//! removes it; repainted as the camera moves. With bit 1 of `DEBUG` there is
//! also a cursor, moved with D and the stick, that prints its position, the
//! cell under it and whether it is out of view.
//!
//! Original: `asm/props/late_props_turrets_05e000.s` (`DebugColl_*`,
//! `$05EFCA`–`$05F308`) and the buttons at `$05CCD0`–`$05CEE8`.

use super::{anim, hud, items, scroll, tasks};
use crate::cycles::{branch, taken, BRA, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JSR, RTS};
use crate::layout::{bios, debug_coll as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Is bit `b` set in byte `edge` (`HELD` or `PRESSED`) of pad `pad`, as it
/// comes (whoever is playing)? Original: `$05CFF8` and its entries
/// `$05CCD0`–`$05CEDA` (C).
pub fn pad_bit(m: &mut impl Memory, pad: u32, edge: u32, b: u8) -> bool {
    m.spend(4 + 4 + 20 + BRA + 14 + 4);
    let on = m.read_u8(pad + edge) & b != 0;
    branch(m, on);
    m.spend(20 + RTS);
    on
}

fn held(m: &mut impl Memory, b: u8) -> bool {
    m.spend(JSR);
    pad_bit(m, L::PAD, L::HELD, b)
}

fn pressed(m: &mut impl Memory, b: u8) -> bool {
    m.spend(JSR);
    pad_bit(m, L::PAD, L::PRESSED, b)
}

fn go(m: &mut impl Memory, t: u32, on: bool, handler: u32) {
    if taken(m, on, 28) {
        set_handler(m, t, handler);
    }
}

/// Creates the cursor (if due) and gets ready to go over the screen. Original:
/// `$05EFCA`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    let cursor = m.read_u8(L::DEBUG) & L::DEBUG_CURSOR != 0;
    if taken(m, cursor, 16 + JSR) {
        tasks::spawn(m, L::CURSOR, t);
    }
    m.spend(7 * 12);
    rewind(m, t);
    m.write_u8(t + L::SHRINK[0], 0xFF);
    m.write_u8(t + L::SHRINK[1], 0xFF);
    m.write_u8(t + L::FLIP, 0);
    m.write_u16(t + L::ATTR, 1);
    idle_start(m)
}

/// Back to the first cell (top left).
fn rewind(m: &mut impl Memory, t: u32) {
    m.write_u16(t + L::X, L::FIRST_X);
    m.write_u16(t + L::Y, L::FIRST_Y);
    m.write_u16(t + L::AT, L::FIRST_AT);
}

fn enter(m: &mut impl Machine, handler: u32) {
    let t = m.task_register();
    m.spend(12 + 16 + 12);
    m.write_u16(t + L::DRAWN_X, L::NOT_DRAWN);
    set_handler(m, t, handler);
}

/// Painting nothing. Original: `DebugColl_Idle_05f00a`.
pub fn idle_start(m: &mut impl Machine) -> Flow {
    enter(m, L::IDLE);
    idle(m)
}

/// Original: `DebugColl_Idle_05f00a+$C`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let hold = held(m, L::D);
    if !branch(m, !hold) {
        let a = pressed(m, L::A);
        go(m, t, a, L::LOW_START);
        // A `bcs` was meant to skip B if A was pressed, but the `move` before
        // it has already cleared the carry: with both, B wins.
        branch(m, false);
        let b = pressed(m, L::B);
        go(m, t, b, L::HIGH_START);
    }
    m.spend(RTS);
    Flow::Return
}

/// Low nibble of the cells. Original: `$05F046`.
pub fn low_start(m: &mut impl Machine) -> Flow {
    enter(m, L::LOW);
    low(m)
}

/// Original: `$05F052`.
pub fn low(m: &mut impl Machine) -> Flow {
    show(m, false)
}

/// High nibble of the cells. Original: `$05F0B0`.
pub fn high_start(m: &mut impl Machine) -> Flow {
    enter(m, L::HIGH);
    high(m)
}

/// Original: `$05F0BC`.
pub fn high(m: &mut impl Machine) -> Flow {
    show(m, true)
}

/// Repaints if the camera has moved and checks the buttons: the other nibble,
/// or off.
fn show(m: &mut impl Machine, high: bool) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let moved = m.read_u16(t + L::DRAWN_X) != m.read_u16(L::CAMERA_X);
    if taken(m, moved, JSR) {
        m.call(bios::FIX_CLEAR);
        m.spend(JSR);
        draw(m, t, high);
        m.spend(36);
        let x = m.read_u16(L::CAMERA_X);
        m.write_u16(t + L::DRAWN_X, x);
    }
    let hold = held(m, L::D);
    if !branch(m, !hold) {
        // Holding the button is enough here.
        let (b, other) = if high { (L::A, L::LOW_START) } else { (L::B, L::HIGH_START) };
        let swap = held(m, b);
        go(m, t, swap, other);
        let off = pressed(m, L::C);
        if taken(m, off, JSR) {
            m.call(bios::FIX_CLEAR);
            m.spend(28);
            set_handler(m, t, L::IDLE_START);
        }
    }
    m.spend(RTS);
    Flow::Return
}

/// Paints one digit per screen cell, by columns and top to bottom; cells at 0
/// are left alone (the high nibble view checks the whole cell). Original:
/// `$05F11A` y `$05F18E`.
pub fn draw(m: &mut impl Memory, t: u32, high: bool) {
    loop {
        let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
        m.spend(24 + JSR);
        let cell = scroll::test_point(m, x, y).cell;
        m.spend(32);
        let shown = if high { cell } else { cell & 0xF };
        if taken(m, shown != 0, if high { 98 } else { 60 }) {
            let digit = u32::from(if high { cell >> 4 } else { shown });
            let mut ch = m.read_u16(L::DIGITS + 2 * digit);
            if high {
                ch = (ch & 0xFFF).wrapping_add(L::HIGH_PALETTE);
            }
            let at = m.read_u16(t + L::AT);
            hud::fill_tiles(m, at, ch, 1, 1);
        }
        let at = m.read_u16(t + L::AT).wrapping_add(1);
        m.write_u16(t + L::AT, at);
        let y = y.wrapping_sub(8);
        m.write_u16(t + L::Y, y);
        m.spend(40);
        if branch(m, y >= L::LAST_Y) {
            continue;
        }
        m.write_u16(t + L::Y, L::FIRST_Y);
        m.write_u16(t + L::AT, at.wrapping_add(L::NEXT_COLUMN));
        let x = x.wrapping_add(8);
        m.write_u16(t + L::X, x);
        m.spend(52);
        if branch(m, x <= L::LAST_X) {
            continue;
        }
        m.spend(36 + RTS);
        return rewind(m, t);
    }
}

/// Cursor. Original: `$05F212`.
pub fn cursor(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(4 + JSR);
    anim::alloc_entry(m, t, L::CURSOR_GFX);
    m.spend(72 + 16 + 16 + JSR + 28);
    m.write_u16(t + L::X, L::FIRST_X);
    m.write_u16(t + L::Y, L::FIRST_Y);
    m.write_u8(t + L::SHRINK[0], 0xFF);
    m.write_u8(t + L::SHRINK[1], 0xFF);
    m.write_u8(t + L::FLIP, 0);
    m.write_u16(t + L::ATTR, 0xFFFF);
    let f = m.read_u8(t + T::FLAGS);
    m.write_u8(t + T::FLAGS, f | L::BACK_LAYER);
    anim::start(m, t, L::S_CURSOR);
    set_handler(m, t, L::CURSOR_LOOP);
    cursor_loop(m)
}

/// Original: `$05F256`.
pub fn cursor_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let hold = held(m, L::D);
    if !branch(m, !hold) {
        for (b, field, d) in L::CURSOR_MOVES {
            let on = held(m, b);
            if taken(m, on, 12) {
                let v = m.read_u16(t + field);
                m.write_u16(t + field, v.wrapping_add(d));
            }
        }
    }
    m.spend(JSR);
    anim::step(m, t);
    let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    m.spend(24 + 20 + JSR + 4 + JSR);
    // X comes out in world coordinates but Y in screen ones (the original
    // restores the one saved before converting it).
    let (wx, _) = anim::screen_to_world(m, x, y);
    hud::put_hex4(m, L::SHOW_AT, wx);
    m.spend(20 + 4 + JSR);
    hud::put_hex4(m, L::SHOW_AT + 1, y);
    m.spend(24 + JSR);
    let cell = scroll::test_point(m, x, y).cell;
    m.spend(8 + 4 + JSR);
    hud::put_hex4(m, L::SHOW_AT + 2, u16::from(cell));
    m.spend(16 + JSR);
    let out = items::out_of_view_seen(m, t, Some(L::MARGINS));
    m.spend(if out { BN + 4 + BRA } else { BT + 4 } + 4 + JSR);
    hud::put_hex4(m, L::SHOW_AT + 3, if out { 0xFFFF } else { 0 });
    m.spend(RTS);
    Flow::Return
}

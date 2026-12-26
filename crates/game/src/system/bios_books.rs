//! Test mode bookkeeping: the arcade machine's books by day and month, the list
//! of games and the books of each one, in three pages (last seven days and
//! twelve months).
//!
//! Each entry is 16 bytes: the date and three numbers.
//!
//! Original: `$C19570`-`$C19CE2` of the `asia-s3` BIOS, not decompiled.

use super::bios::mess_out;
use super::bios_boot::call;
use super::bios_main::{fix_blank, from_bcd, push32};
use super::bios_setup::{game_lines, list_games, new_line};
use super::bios_test::{blink_return, close, hex, move_cursor, open, pressed, title, Out};
use crate::cycles::{branch, dbra, dbra_step, BRA, JSR, RTS};
use crate::layout::{bios_books as A, bios_boot as K, bios_code as B, bios_main as L, bios_setup as S, bios_test as T};
use crate::mem::{Flow, Machine, Memory};

/// Original: `$C19570`.
pub fn books(m: &mut impl Machine) -> Flow {
    m.spend(12);
    m.write_u16(S::LINE, 0);
    books_list(m)
}

/// The list: coins, games played and each game. Original: `$C19574`.
pub fn books_list(m: &mut impl Machine) -> Flow {
    m.spend(24);
    m.write_u8(B::NO_SRAM_LOCK, 1);
    let games = list_games(m, 40, 8, 20);
    m.spend(12 + 4 + 12 + JSR);
    m.write_u8(S::GAME_COUNT, games);
    m.write_u8(S::LINE_COUNT, games + 2);
    fix_blank(m);
    m.spend(96);
    let mut o = open(m);
    o.l(m, T::MSG_VERSION);
    title(m, &mut o);
    o.l(m, A::MSG_BOOKS);
    o.l(m, 0);
    game_lines(m, &mut o, 1, games);
    m.spend(52);
    o.w(m, 0);
    close(m, o);
    mess_out(m);
    m.spend(20);
    let v = m.read_u16(S::LINE);
    m.write_u16(S::LINE_NEXT, v);
    books_cursor(m)
}

/// Original: `$C19642`.
fn books_cursor(m: &mut impl Memory) -> Flow {
    m.spend(28);
    move_cursor(m, (S::LINE, S::LINE_NEXT), 72, |n| 0x7085 + 2 * n);
    m.write_u16(T::BLINK, 0);
    Flow::Goto(A::BOOKS_LOOP)
}

/// Original: `$C1964A`.
pub fn books_loop(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(L::WAIT_VBLANK, A::BOOKS_INPUT)
}

/// Original: `$C1964E` y `$C196F8`.
pub fn books_input(m: &mut impl Machine) -> Flow {
    m.spend(36);
    blink_return(m);
    let keys = pressed(m);
    if !branch(m, keys & T::KEY_C == 0) {
        m.spend(28);
        m.write_u8(B::NO_SRAM_LOCK, 0);
        return Flow::Return;
    }
    m.spend(8);
    if branch(m, keys & T::KEY_A != 0) {
        m.spend(36);
        push32(m, A::BOOKS_LIST);
        let line = m.read_u16(S::LINE);
        if branch(m, line == 0) {
            return machine_open::<0>(m);
        }
        m.spend(8);
        if branch(m, line == 1) {
            return machine_open::<1>(m);
        }
        m.spend(BRA);
        return game_open(m, u32::from(line) - 2);
    }
    match new_line(m, keys) {
        Some(()) => books_cursor(m),
        None => Flow::Goto(A::BOOKS_LOOP),
    }
}

/// Copies the last seven days, from today backwards. Original: `$C19C88`.
fn copy_days(m: &mut impl Memory, o: &mut Out, from: u32, today: u8) {
    m.spend(26 + 7 * 112 + dbra(7) + RTS);
    let mut day = u32::from(today);
    for _ in 0..7 {
        o.copy(m, from + day * 16, 4);
        if !branch(m, day != 0) {
            m.spend(4);
            day = u32::from(L::BOOK_DAYS);
        }
        day -= 1;
    }
}

/// Original: `$C19CB0`.
fn copy_months(m: &mut impl Memory, o: &mut Out, from: u32) {
    m.spend(4 + 48 * 20 + dbra(48) + RTS);
    o.copy(m, from, 48);
}

/// Opens the machine's books (0 = coins, 1 = games played). Original: `$C19710`
/// y `$C19838`.
fn machine_open<const KIND: usize>(m: &mut impl Memory) -> Flow {
    m.spend(128);
    let mut o = Out(A::ROWS);
    let today = m.read_u8(K::BOOK_DAY);
    copy_days(m, &mut o, L::BOOKS_DAY[KIND ^ 1], today);
    copy_months(m, &mut o, L::BOOKS_MONTH[KIND ^ 1]);
    m.write_u32(S::ITEM, 0);
    Flow::Goto(A::PAGE[KIND])
}

/// Opens those of one game. Original: `$C1999E`.
fn game_open(m: &mut impl Memory, line: u32) -> Flow {
    m.spend(568);
    let entry = S::GAMES + line * S::GAME_LEN;
    let save = u32::from(m.read_u8(entry + 3));
    m.write_u32(S::ENTRY, entry + 4);
    let today = m.read_u8(L::GAME_DAY + save);
    let mut o = Out(A::ROWS);
    copy_days(m, &mut o, A::BOOKS_GAME_DAY + save * 0x240, today);
    copy_months(m, &mut o, L::BOOKS_GAME_MONTH + save * 0xC0);
    // And the total since it was installed.
    o.copy(m, L::BOOKS_GAME + save * 16, 4);
    m.write_u16(S::ITEM, 0);
    Flow::Goto(A::PAGE[2])
}

/// Original: `$C19732`, `$C1985A` y `$C19A0A`.
pub fn page<const KIND: usize>(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    fix_blank(m);
    m.spend(if KIND == 2 { 288 - 44 } else { 140 - 44 });
    let mut o = open(m);
    o.l(m, A::MSG_FRAME);
    o.l(m, A::MSG_HEADER[KIND]);
    if KIND == 2 {
        o.l(m, 0);
        o.at(m, 0x7143, T::TEXT);
        let name = m.read_u32(S::ENTRY);
        o.copy(m, name, 4);
        o.w(m, 0xFF00);
        o.w(m, 0);
    }
    close(m, o);
    mess_out(m);
    m.spend(28);
    let page = m.read_u16(S::ITEM);
    if !branch(m, page != 0) {
        m.spend(JSR);
        days::<KIND>(m);
        m.spend(BRA);
    } else {
        m.spend(24);
        let first = if branch(m, page == 1) {
            1
        } else {
            m.spend(20);
            7
        };
        m.spend(JSR);
        months::<KIND>(m, first);
    }
    Flow::Goto(A::LOOP[KIND])
}

/// Original: `$C1977C`, `$C198A4` y `$C19A74`.
pub fn page_loop<const KIND: usize>(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(L::WAIT_VBLANK, A::INPUT[KIND])
}

/// A turns the page and C goes back. Original: `$C19780`, `$C198A8` y
/// `$C19A78`.
pub fn page_input<const KIND: usize>(m: &mut impl Machine) -> Flow {
    m.spend(20);
    let keys = pressed(m);
    if !branch(m, keys & T::KEY_C == 0) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(8);
    if branch(m, keys & T::KEY_A == 0) {
        return Flow::Goto(A::LOOP[KIND]);
    }
    m.spend(24);
    let mut page = m.read_u16(S::ITEM) + 1;
    if !branch(m, page != 3) {
        m.spend(4);
        page = 0;
    }
    m.spend(22);
    m.write_u16(S::ITEM, page);
    Flow::Goto(A::PAGE[KIND])
}

/// The three numbers of a line; for games played, the last one is the average
/// length.
fn numbers<const KIND: usize>(m: &mut impl Memory, o: &mut Out, row: u16, book: u32) {
    // Original: `$C19B62`, `$C19B6E` y `$C19B7A`.
    m.spend(30 + 30);
    number(m, o, row + 0x180, book + 4);
    number(m, o, row + 0x280, book + 8);
    if KIND == 0 {
        m.spend(20);
        number(m, o, row + 0x380, book + 12);
    } else {
        average(m, o, row, book);
    }
}

/// Closes a line and prints it.
fn show(m: &mut impl Machine, mut o: Out) {
    o.w(m, 0);
    close(m, o);
    mess_out(m);
}

/// One line per day, up to the first one without a date. Original: `$C197A6` y
/// `$C198CE`.
fn days<const KIND: usize>(m: &mut impl Machine) {
    m.spend(24);
    for k in 0..7 {
        m.spend(12);
        let book = A::ROWS + k * 16;
        let none = m.read_u8(book + 1) == 0;
        if branch(m, none) {
            break;
        }
        m.spend(216 - 40);
        let row = 0x7009 + 3 * k as u16;
        let mut o = open(m);
        o.l(m, 0);
        // Original: `$C19AA0`. Sundays, in another colour.
        m.spend(44);
        o.at(m, row + 0x80, T::TEXT);
        let sunday = m.read_u8(book + 3) == 0;
        if !branch(m, !sunday) {
            m.spend(12);
            o.mark(m);
        }
        m.spend(108);
        let month = m.read_u8(book + 1);
        let month = from_bcd(m, month);
        m.spend(50);
        o.copy(m, A::MONTHS + u32::from(month) * 4, 1);
        o.patch(m, 1, b'/');
        // Original: `$C19B2E`.
        m.spend(24);
        let day = m.read_u8(book + 2);
        let mut digits = hex(m, day);
        if !branch(m, digits[0] != b'0') {
            m.spend(4);
            digits[0] = b' ';
        }
        m.spend(32);
        o.text(m, &digits);
        o.w(m, 0xFF00);
        numbers::<KIND>(m, &mut o, row, book);
        show(m, o);
        m.spend(40 + dbra_step(k, 7));
    }
    m.spend(RTS);
}

/// Six months and, for a game, the total after the last one. Original:
/// `$C197F4`, `$C1995A` y `$C1991C`.
fn months<const KIND: usize>(m: &mut impl Machine, first: u32) {
    m.spend(if KIND == 2 { JSR + 8 } else { 8 });
    let books = A::ROWS + (6 + first) * 16;
    for k in 0..6 {
        let row = 0x7009 + 3 * k as u16;
        let mut o = open(m);
        o.l(m, 0);
        // Original: `$C19ADC`.
        m.spend(220 - 44 + 90);
        o.at(m, row + 0xC0, T::TEXT);
        o.copy(m, A::MONTHS + (first + k) * 4, 1);
        numbers::<KIND>(m, &mut o, row, books + k * 16);
        show(m, o);
        m.spend(44 + dbra_step(k, 6));
    }
    m.spend(RTS);
    if KIND == 2 {
        m.spend(8);
        if !branch(m, first != 7) {
            m.spend(196 - 20);
            let mut o = open(m);
            o.l(m, 0);
            // Original: `$C19B42`.
            m.spend(76);
            o.at(m, 0x701B + 0xC0, T::TEXT);
            o.text(m, b"TOTAL\xFF");
            numbers::<KIND>(m, &mut o, 0x701B, books + 6 * 16);
            show(m, o);
            m.spend(20);
        }
        m.spend(RTS);
    }
}

/// 32-bit division by repeated subtraction. Returns quotient and remainder.
/// Original: `$C19CBA`.
fn divide(m: &mut impl Memory, v: u32, by: u32) -> (u32, u32) {
    m.spend(22 + 32 * 16 + dbra(32) + 34);
    let (mut q, mut rest) = (v, 0u32);
    for _ in 0..32 {
        rest = rest << 1 | q >> 31;
        q <<= 1;
        if !branch(m, rest < by) {
            m.spend(8);
            rest -= by;
            q += 1;
        }
    }
    (q, rest)
}

/// One digit, blank while there are only leading zeros; leaves the remainder in
/// `v`. Original: `$C19CD6`.
fn digit(m: &mut impl Memory, o: &mut Out, v: &mut u32, by: u32, blank: &mut u8) {
    let (q, rest) = divide(m, *v, by);
    *v = rest;
    m.spend(4 + 28);
    if !branch(m, q as u8 == 0) {
        m.spend(4);
        *blank = b'0';
    }
    o.b(m, q as u8 | *blank);
}

/// A seven-digit number. Original: `$C19B82`.
fn number(m: &mut impl Memory, o: &mut Out, pos: u16, at: u32) {
    m.spend(36);
    let mut v = m.read_u32(at);
    o.at(m, pos, T::TEXT);
    if !branch(m, v < A::NUMBER_MAX) {
        m.spend(4);
        v = A::NUMBER_MAX;
    }
    m.spend(260);
    let mut blank = b' ';
    for by in [1_000_000, 100_000, 10_000, 1_000, 100, 10] {
        digit(m, o, &mut v, by, &mut blank);
    }
    o.b(m, v as u8 | b'0');
    o.b(m, 0xFF);
}

/// Minutes and seconds per game. Original: `$C19BF8`.
fn average(m: &mut impl Memory, o: &mut Out, row: u16, book: u32) {
    m.spend(64);
    let time = m.read_u32(book + 12);
    let plays = m.read_u32(book + 4);
    o.at(m, row + 0x380, T::TEXT);
    let (mut minutes, seconds) = if !branch(m, plays != 0) {
        m.spend(28);
        (0, 0)
    } else {
        m.spend(24);
        let (mut each, _) = divide(m, time, plays);
        if !branch(m, each < A::AVERAGE_MAX) {
            m.spend(4);
            each = A::AVERAGE_MAX;
        }
        m.spend(38);
        divide(m, each, 60)
    };
    m.spend(236);
    let mut blank = b' ';
    digit(m, o, &mut minutes, 100, &mut blank);
    digit(m, o, &mut minutes, 10, &mut blank);
    o.b(m, minutes as u8 | b'0');
    o.b(m, 0xFF);
    o.at(m, row + 0x3E0, T::TEXT);
    o.b(m, b':');
    let (tens, units) = divide(m, seconds, 10);
    o.b(m, tens as u8 | b'0');
    o.b(m, units as u8 | b'0');
    o.b(m, 0xFF);
}

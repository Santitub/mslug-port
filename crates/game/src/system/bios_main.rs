//! The BIOS between cold boot and the game: bookkeeping and slots of the arcade
//! machine (in backup RAM), the return from the game (`SYSTEM_RETURN`) and the
//! `USER` requests.
//!
//! The BIOS has not been decompiled: this reproduces the disassembled
//! `asia-s3`. It supports machines with up to six cartridges, so nearly
//! everything loops over slots even if there is only one here. Whatever waits
//! for the vblank or the Z80 is split into routines, one for each place where
//! the original comes back from a wait; values that survive a wait go in its
//! registers.
//!
//! Original: `$C10174`-`$C1062F`, `$C10DB0`-`$C11580`, `$C11654`, `$C11BEE`,
//! `$C11C42`, `$C11FCC`, `$C12A0E` and `$C1727E`.

use super::bios_boot::{call, movem_zero, pads_init, sprites_clear, DELAY, DELAY_SHORT};
use crate::cycles::{dbra, dbra_step, BRA, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BSR, JMP_ABS, JSR, RTS};
use crate::layout::{bios_boot as K, bios_code as B, bios_main as L, bios_ram as R, hw};
use crate::mem::{Flow, Machine, Memory};

/// Delay at `$C1705E`: one more `bsr` than [`DELAY`].
const DELAY_LONG: u32 = BSR + (2 * (BSR + 40) + 40) + DELAY;
/// When reading a clock bit: from the read to raising CLK, and from there to
/// lowering it.
const CLK_UP: u32 = 16 + JSR + 4 + JSR;
const CLK_DOWN: u32 = 16 + RTS + 4 + JSR;

/// Counts a conditional branch and returns whether it is taken.
fn taken(m: &mut impl Memory, c: bool) -> bool {
    m.spend(if c { BT } else { BN });
    c
}

pub(super) fn push32(m: &mut impl Machine, v: u32) {
    let sp = m.stack_pointer().wrapping_sub(4);
    m.set_stack_pointer(sp);
    m.write_u32(sp, v);
}

pub(super) fn bump8(m: &mut impl Memory, a: u32, by: u8) -> u8 {
    let v = m.read_u8(a).wrapping_add(by);
    m.write_u8(a, v);
    v
}

fn unlock(m: &mut impl Memory) {
    m.write_u8(B::SRAM_UNLOCK, 0);
}

fn lock(m: &mut impl Memory) {
    m.write_u8(B::SRAM_LOCK, 0);
}

/// BCD to binary by table. Original: `$C1217C`.
pub(super) fn from_bcd(m: &mut impl Memory, v: u8) -> u8 {
    m.spend(38);
    m.read_u8(L::BCD_TABLE + u32::from(v))
}

// --- Bookkeeping at boot (`$C10DB0`).

/// Starts a new bookkeeping section and asks for the time. Original: `$C10DB0`.
pub fn bookkeeping(m: &mut impl Machine) -> Flow {
    m.write_u8(B::START_LOCK, 0xFF);
    m.spend(52);
    unlock(m);
    m.spend(108 + 0x16 * 8 + dbra(0x16) + JSR);
    m.write_u16(L::LAST_SLOT, 0xFFFF);
    m.write_u16(B::CARD_GAMES, 0);
    m.write_u32(B::PLAY_TIME, 0);
    m.write_u32(B::COIN_PREV2, 0);
    m.write_u8(B::PLAY_FRAMES, B::SECOND_FRAMES);
    for a in B::COINS..B::COINS + 0x16 {
        m.write_u8(a, 0);
    }
    let mut r = m.regs();
    r.a[4] = L::BOOK_BASE;
    m.set_regs(r);
    call(L::CLOCK_READ, L::BOOKKEEPING_DATE)
}

/// Reads the clock: freezes the time... Original: `$C11C42`.
pub fn clock_read(m: &mut impl Machine) -> Flow {
    m.spend(4 + JSR);
    set_d0(m, 3);
    call(K::RTC_COMMAND, L::CLOCK_HELD)
}

/// ...sets the clock to shift out bits... Original: `$C11C48`.
pub fn clock_held(m: &mut impl Machine) -> Flow {
    m.spend(BSR + DELAY_SHORT + 4 + JSR);
    set_d0(m, 1);
    call(K::RTC_COMMAND, L::CLOCK_SHIFT)
}

/// ...and reads them. Original: `$C11C52`.
pub fn clock_shift(m: &mut impl Machine) {
    m.spend(BSR + DELAY_SHORT + 20);
    let sec = clock_bits(m, 8, 0);
    m.write_u8(L::DATE + 6, sec);
    m.spend(12);
    let min = clock_bits(m, 8, sec);
    m.write_u8(L::DATE + 5, min);
    m.spend(12);
    let hour = clock_bits(m, 8, min);
    m.write_u8(L::DATE + 4, hour);
    m.spend(12);
    let day = clock_bits(m, 8, hour);
    m.write_u8(L::DATE + 2, day);
    m.spend(12);
    let month = clock_bits(m, 8, day);
    m.write_u8(L::DATE + 3, month & 0xF);
    m.spend(4 + 8 + 12 + 14 + 8);
    let mut month = month >> 4;
    if !taken(m, month < 10) {
        m.spend(4);
        month += 6;
    }
    m.write_u8(L::DATE + 1, month);
    m.spend(12);
    let year = clock_bits(m, 8, month);
    m.write_u8(L::DATE, year);
    m.spend(8 + 4);
    clock_bits(m, 4, year);
    m.spend(RTS);
}

/// Shifts in `n` bits from the top. Original: `$C11CA6` / `$C11CA8`.
fn clock_bits(m: &mut impl Memory, n: u32, mut v: u8) -> u8 {
    m.spend(JSR + if n == 8 { 4 } else { 0 });
    for i in 0..n {
        let bit = m.read_u8(B::STATUS_A) & 0x80;
        m.spend(CLK_UP);
        m.write_u8(K::RTC_PINS, K::RTC_CLK);
        m.spend(CLK_DOWN);
        m.write_u8(K::RTC_PINS, 0);
        m.spend(172 - CLK_UP - CLK_DOWN + dbra_step(i, n));
        v = v >> 1 | bit;
    }
    m.spend(RTS);
    v
}

fn set_d0(m: &mut impl Machine, v: u32) {
    let mut r = m.regs();
    r.d[0] = v;
    m.set_regs(r);
}

/// Clears a 16-byte entry. Original: `$C1156E`.
fn clear_book(m: &mut impl Memory, a: u32) {
    m.spend(92);
    for k in 0..4 {
        m.write_u32(a + k * 4, 0);
    }
}

/// Opens the entry of a day, with its date. Returns its address. Original:
/// `$C1155C`.
fn open_day(m: &mut impl Memory, books: u32, day: u8) -> u32 {
    m.spend(84);
    let a = books + u32::from(day) * 16;
    clear_book(m, a);
    let date = m.read_u32(L::BOOK_DATE);
    m.write_u32(a, date);
    a
}

/// With the time read: changes day or month in the books, checks which games
/// are installed and matches them with the previous ones. Original: `$C10DF4`.
pub fn bookkeeping_date(m: &mut impl Machine) {
    m.spend(92 - JSR);
    let hms = m.read_u32(L::DATE + 4);
    m.write_u32(B::CLOCK[0], hms);
    m.write_u8(L::DATE_CHANGED, 1);
    let mut same = true;
    for i in 0..3 {
        m.spend(12);
        let (a, b) = (m.read_u8(L::DATE + i), m.read_u8(L::BOOK_DATE + i));
        if taken(m, a != b) {
            same = false;
            break;
        }
        m.spend(if i == 2 { 14 } else { BRA });
    }
    if same {
        m.spend(22);
        m.write_u8(L::DATE_CHANGED, 0);
    } else {
        new_day(m);
    }

    // List of games of this boot, empty.
    m.spend(28 + 8 * 28 + dbra(8));
    for i in 0..K::SLOTS {
        m.write_u32(L::FOUND + 0x20 + i * 4, 0);
        m.write_u32(L::FOUND + i * 4, K::SLOT_EMPTY);
    }
    // Slots of the machine: 2, 4 or 6.
    m.spend(4);
    let sys = m.read_u8(B::SYSTYPE);
    m.spend(24);
    let mut count = 2;
    if !taken(m, sys & 0x40 == 0) {
        m.spend(4);
        count = 6;
        let st = m.read_u8(B::STATUS_A);
        m.spend(24);
        if !taken(m, st & 0x20 != 0) {
            m.spend(4);
            count = 4;
        }
    }
    m.write_u8(K::SLOT_COUNT, count);
    m.spend(12 + 10);
    m.write_u8(L::SLOT_SELECT, 0);
    m.spend(16);
    m.write_u8(L::FIX_CART, 0);
    m.spend(16 + JSR);
    let end = u32::from(count) * 4;
    find_games(m, end);
    m.write_u8(K::FIX_BIOS, 0);
    m.spend(16 + 16 + 4 + 12 + 4 + 4 + JSR);
    drop_repeated(m, end);
    m.spend(JSR);
    let mut out = keep_missing(m, end);
    m.spend(JSR);
    match_old(m, end, &mut out);
    m.spend(JSR);
    match_found(m, end);
    m.spend(JSR);
    store_table(m, end);
    m.spend(JSR);
    date_new(m, end);
    m.spend(12);
    let changed = m.read_u8(L::DATE_CHANGED) != 0;
    if !taken(m, !changed) {
        m.spend(JSR);
        new_day_slots(m);
    }

    // The hour, in binary; the quarters of an hour in steps of 4.
    for a in [B::CLOCK[1], B::CLOCK[2]] {
        let v = m.read_u8(a);
        m.spend(12 + JSR);
        let v = from_bcd(m, v);
        m.write_u8(a, v);
        m.spend(12);
    }
    let h = m.read_u8(B::CLOCK[0]);
    m.spend(12 + JSR);
    let h = from_bcd(m, h);
    m.spend(10 + 12 + 12 + 12);
    m.write_u8(B::CLOCK[0], h << 2);
    m.write_u8(B::CLOCK[3], B::CLOCK_UNIT);
    m.write_u8(L::SLOT_CURSOR, 0);
    lock(m);
    m.spend(16);
    m.write_u8(K::FIX_BIOS, 0);
    m.spend(16);
    m.write_u8(K::VECTOR_BIOS, 0);
    m.spend(16 + RTS);
}

/// New day: entry of the day and, if due, of the month. Original: `$C10E1A`.
fn new_day(m: &mut impl Memory) {
    m.spend(68);
    let old_month = m.read_u8(L::BOOK_DATE + 1);
    m.write_u8(B::RAM, old_month);
    let date = m.read_u32(L::DATE);
    m.write_u32(L::BOOK_DATE, date);
    let mut day = m.read_u8(K::BOOK_DAY).wrapping_add(1);
    if !taken(m, day < L::BOOK_DAYS) {
        m.spend(4);
        day = 0;
    }
    m.spend(142);
    m.write_u8(K::BOOK_DAY, day);
    open_day(m, L::BOOKS_DAY[0], day);
    let a = open_day(m, L::BOOKS_DAY[1], day);
    m.write_u32(B::BOOK_COINS[0], a);
    let month = m.read_u8(L::BOOK_DATE + 1);
    if taken(m, month == old_month) {
        return;
    }
    m.spend(152 + 8 * 24 + dbra(8));
    let at = u32::from(from_bcd(m, month).wrapping_sub(1)) * 16;
    clear_book(m, L::BOOKS_MONTH[0] + at);
    clear_book(m, L::BOOKS_MONTH[1] + at);
    m.write_u32(B::BOOK_COINS[1], L::BOOKS_MONTH[1] + at);
    for i in 0..K::SLOTS {
        clear_book(m, L::BOOKS_GAME_MONTH + at + i * 0xC0);
    }
}

/// Checks which slots have a game and which is the first. Original: `$C10F56`.
fn find_games(m: &mut impl Memory, end: u32) {
    m.write_u8(L::FIRST_SLOT, 0xFF);
    m.spend(16);
    let mut at = 0;
    loop {
        m.spend(14);
        let slot = (at >> 2) as u8;
        m.write_u8(L::SLOT, slot);
        m.spend(12);
        m.write_u8(L::SLOT_SELECT, slot);
        m.spend(16 + JSR);
        let valid = cart_valid(m);
        if !taken(m, !valid) {
            m.spend(34);
            let game = m.read_u16(L::CART_GAME);
            m.write_u16(L::FOUND + at, game);
            let eye = m.read_u8(L::CART_EYECATCHER);
            if !taken(m, eye != 0) {
                m.spend(12);
                let first = m.read_u8(L::FIRST_SLOT);
                if !taken(m, first & 0x80 == 0) {
                    m.spend(12);
                    m.write_u8(L::FIRST_SLOT, slot);
                }
            }
        }
        m.spend(8);
        at += 4;
        if !taken(m, at != end) {
            break;
        }
    }
    m.spend(RTS);
}

/// Cartridge `NEO-GEO` header and security code. (With other headers the
/// original tries two of special cartridges; this game's is neither.) Original:
/// `$C11FCC`.
fn cart_valid(m: &mut impl Memory) -> bool {
    m.spend(36);
    for i in 0..7 {
        m.spend(12);
        let (a, b) = (m.read_u8(L::CART_NAME + i), m.read_u8(L::CART_NAME_ROM + i));
        if taken(m, a != b) {
            m.spend(RTS);
            return false;
        }
        m.spend(if i == 6 { 14 } else { BRA });
    }
    m.spend(28);
    let mut code = m.read_u32(L::CART_SECURITY);
    if taken(m, code & 1 != 0) {
        m.spend(RTS);
        return false;
    }
    m.spend(32);
    let mut rom = L::SECURITY_ROM.0;
    loop {
        m.spend(12);
        let (a, b) = (m.read_u16(code), m.read_u16(rom));
        code += 2;
        rom += 2;
        if taken(m, a != b) {
            m.spend(RTS);
            return false;
        }
        m.spend(6);
        if !taken(m, rom != L::SECURITY_ROM.1) {
            m.spend(4 + RTS);
            return true;
        }
    }
}

/// Removes repeated games (it only compares each one with the next found after
/// it). Original: `$C1100E`.
fn drop_repeated(m: &mut impl Memory, end: u32) {
    m.spend(12);
    let games = m.read_u16(B::CARD_GAMES);
    if !taken(m, games != 0) {
        m.spend(12);
        let last = end - 4;
        let mut a = 0;
        loop {
            m.spend(14);
            let g = m.read_u16(L::FOUND + a);
            if !taken(m, g == 0) {
                m.spend(4);
                let mut b = a;
                loop {
                    m.spend(14);
                    let other = m.read_u16(L::FOUND + 4 + b);
                    if !taken(m, other != g) {
                        m.spend(14);
                        m.write_u16(L::FOUND + 4 + b, 0);
                    }
                    m.spend(8);
                    b += 4;
                    if !taken(m, b as u16 != last as u16) {
                        break;
                    }
                }
            }
            m.spend(8);
            a += 4;
            if !taken(m, a != last) {
                break;
            }
        }
    }
    m.spend(RTS);
}

/// Adds an old slot to the list of games that are gone.
fn append(m: &mut impl Memory, out: &mut u32, at: u32) {
    for a in [K::SLOT_TABLE + at, L::SLOT_DATES + at] {
        let v = m.read_u32(a);
        m.write_u32(*out, v);
        *out += 4;
    }
}

/// Sets aside the games that are gone, so as not to lose their books. Returns
/// the end of that list. Original: `$C1103E`.
fn keep_missing(m: &mut impl Memory, end: u32) -> u32 {
    m.spend(20 + 8 * 24 + dbra(8) + 20);
    for i in 0..K::SLOTS {
        m.write_u32(L::MISSING + i * 8, K::SLOT_EMPTY);
        m.write_u32(L::MISSING + i * 8 + 4, 0);
    }
    let mut out = L::MISSING;
    let mut old = 0;
    loop {
        m.spend(14);
        let g = m.read_u16(K::SLOT_TABLE + old);
        if !taken(m, g == 0) {
            m.spend(4);
            if !find(m, L::FOUND, g, end).1 {
                m.spend(52);
                append(m, &mut out, old);
            }
        }
        m.spend(8);
        old += 4;
        if !taken(m, old != end) {
            break;
        }
    }
    m.spend(RTS);
    out
}

/// Finds a game in a list; tells where and whether it is there.
fn find(m: &mut impl Memory, list: u32, game: u16, end: u32) -> (u32, bool) {
    let mut at = 0;
    loop {
        m.spend(14);
        let g = m.read_u16(list + at);
        if taken(m, g == game) {
            return (at, true);
        }
        m.spend(8);
        at += 4;
        if !taken(m, at != end) {
            return (at, false);
        }
    }
}

/// Copies the save slot and date from an old slot to a matching one.
fn inherit(m: &mut impl Memory, old: u32, new: u32) {
    m.spend(56);
    let v = m.read_u16(K::SLOT_TABLE + old + 2);
    m.write_u16(L::FOUND + new + 2, v);
    let v = m.read_u32(L::SLOT_DATES + old);
    m.write_u32(L::FOUND + 0x20 + new, v);
}

/// Games set aside in earlier boots: those that are back recover their slot and
/// the rest stay in the list. Original: `$C1107E`.
fn match_old(m: &mut impl Memory, end: u32, out: &mut u32) {
    m.spend(4);
    let mut old = end;
    loop {
        m.spend(14);
        let g = m.read_u16(K::SLOT_TABLE + old);
        if !taken(m, g == 0) {
            m.spend(4);
            match find(m, L::FOUND, g, end) {
                (new, true) => inherit(m, old, new),
                _ => {
                    m.spend(62);
                    append(m, out, old);
                }
            }
        }
        m.spend(12);
        old += 4;
        if !taken(m, old != 0x20) {
            break;
        }
    }
    m.spend(RTS);
}

/// Games still installed keep their slot. Original: `$C110B6`.
fn match_found(m: &mut impl Memory, end: u32) {
    m.spend(4);
    let mut new = 0;
    loop {
        m.spend(14);
        let g = m.read_u16(L::FOUND + new);
        if !taken(m, g == 0) {
            m.spend(4);
            match find(m, K::SLOT_TABLE, g, end) {
                (old, true) => inherit(m, old, new),
                _ => m.spend(BT),
            }
        }
        m.spend(8);
        new += 4;
        if !taken(m, new != end) {
            break;
        }
    }
    m.spend(RTS);
}

/// Stores the new table: the slots and then the missing games. Original:
/// `$C110E2`.
fn store_table(m: &mut impl Memory, end: u32) {
    let n = end / 4;
    let rest = K::SLOTS - n;
    m.spend(4 + n * 72 + (n - 1) * BT + BN + 16 + rest * 64 + (rest - 1) * BT + BN + RTS);
    for at in (0..end).step_by(4) {
        let v = m.read_u32(L::FOUND + at);
        m.write_u32(K::SLOT_TABLE + at, v);
        let v = m.read_u32(L::FOUND + 0x20 + at);
        m.write_u32(L::SLOT_DATES + at, v);
    }
    for (i, at) in (end..0x20).step_by(4).enumerate() {
        let from = L::MISSING + i as u32 * 8;
        let v = m.read_u32(from);
        m.write_u32(K::SLOT_TABLE + at, v);
        let v = m.read_u32(from + 4);
        m.write_u32(L::SLOT_DATES + at, v);
    }
}

/// Installation date of new games. Original: `$C1110C`.
fn date_new(m: &mut impl Memory, end: u32) {
    m.spend(4);
    let mut at = 0;
    loop {
        m.spend(14);
        let g = m.read_u16(K::SLOT_TABLE + at);
        if !taken(m, g == 0) {
            m.spend(18);
            let save = m.read_u16(K::SLOT_TABLE + at + 2);
            if !taken(m, save != 0xFFFF) {
                m.spend(30);
                let date = m.read_u32(L::BOOK_DATE);
                m.write_u32(L::SLOT_DATES + at, date);
            }
        }
        m.spend(8);
        at += 4;
        if !taken(m, at != end) {
            break;
        }
    }
    m.spend(RTS);
}

/// Save slot of slot `SLOT_CURSOR`.
fn cursor_save(m: &mut impl Memory) -> u16 {
    let slot = u32::from(m.read_u8(L::SLOT_CURSOR));
    m.read_u16(K::SLOT_TABLE + slot * 4 + 2)
}

/// Address, from a ROM table, of the books of the save slot of `SLOT_CURSOR`.
/// Original: `$C114D0` (by day) and `$C11524` (by hour).
fn cursor_books(m: &mut impl Memory, table: u32) -> u32 {
    m.spend(100);
    let save = cursor_save(m);
    m.read_u32(table + u32::from(save) * 4)
}

/// Days since the game in slot `SLOT_CURSOR` was installed. Original:
/// `$C11508`.
fn cursor_days(m: &mut impl Memory) -> u32 {
    m.spend(116);
    L::GAME_DAYS + u32::from(cursor_save(m)) * 4
}

/// New day in the books of each installed game. Original: `$C1112A`.
fn new_day_slots(m: &mut impl Memory) {
    m.spend(16);
    m.write_u8(L::SLOT_CURSOR, 0);
    let mut at = 0;
    loop {
        m.spend(30);
        let g = m.read_u16(K::SLOT_TABLE + at);
        if !taken(m, g == 0) {
            m.spend(14);
            let save = m.read_u16(K::SLOT_TABLE + at + 2);
            let used = taken(m, save & 0x8000 == 0) || {
                m.spend(18);
                !taken(m, save >> 8 != 0x80)
            };
            if used {
                m.spend(80);
                let books = cursor_books(m, L::BOOKS_GAME_DAY_TABLE);
                let k = L::GAME_DAY + u32::from(save & 7);
                let mut day = m.read_u8(k).wrapping_add(1);
                if !taken(m, day < L::BOOK_DAYS) {
                    m.spend(4);
                    day = 0;
                }
                m.spend(58);
                m.write_u8(k, day);
                open_day(m, books, day);
                let days = cursor_days(m);
                let n = m.read_u32(days);
                m.write_u32(days, n.wrapping_add(1));
            }
        }
        m.spend(54);
        let slot = bump8(m, L::SLOT_CURSOR, 1);
        at = u32::from(slot) * 4;
        let count = m.read_u8(K::SLOT_COUNT);
        if !taken(m, slot < count) {
            break;
        }
    }
    m.spend(RTS);
}

// --- Registering the game of each slot (`$C111A0`).

/// Finds, from slot `SLOT_CURSOR`, a game without a save slot and gives it one.
/// `SLOT_CURSOR` = 8 when done. Original: `$C111A0`.
pub fn register_games(m: &mut impl Machine) -> Flow {
    m.spend(36);
    unlock(m);
    m.spend(32);
    let mut slot = m.read_u8(L::SLOT_CURSOR);
    loop {
        m.spend(28);
        let at = u32::from(slot) * 4;
        let mut r = m.regs();
        r.a[4] = L::BOOK_BASE;
        r.a[2] = K::SLOT_TABLE;
        r.d[5] = u32::from(slot);
        r.d[6] = at;
        m.set_regs(r);
        let g = m.read_u16(K::SLOT_TABLE + at);
        if !taken(m, g == 0) {
            m.spend(14);
            let save = m.read_u16(K::SLOT_TABLE + at + 2);
            if !taken(m, save & 0x8000 == 0) {
                m.spend(18);
                if !taken(m, save >> 8 == 0x80) {
                    new_game(m, at);
                    m.spend(JSR);
                    return call(L::SLOT_SWITCH, L::NEW_GAME_SELECTED);
                }
                m.spend(12);
                let count = m.read_u8(K::SLOT_COUNT);
                if !taken(m, slot >= count) {
                    m.spend(30);
                    m.write_u8(K::SLOT_TABLE + at + 2, 0);
                    return call(L::SLOT_SWITCH, L::GAME_BACK_SELECTED);
                }
            }
        }
        m.spend(24);
        slot += 1;
        m.write_u8(L::SLOT_CURSOR, slot);
        if !taken(m, slot < 8) {
            break;
        }
    }
    lock(m);
    m.spend(16 + RTS);
    Flow::Return
}

/// Gives the game the first free slot and opens its books. Original: `$C111D4`.
fn new_game(m: &mut impl Memory, at: u32) {
    m.spend(4);
    let mut save = 0u8;
    'free: loop {
        m.spend(4);
        for i in 0..K::SLOTS {
            m.spend(14);
            let used = m.read_u8(K::SLOT_TABLE + i * 4 + 3);
            if taken(m, used == save) {
                m.spend(14);
                save += 1;
                continue 'free;
            }
            m.spend(12);
            if taken(m, i + 1 == K::SLOTS) {
                break 'free;
            }
            m.spend(BRA);
        }
    }
    m.spend(76 + 0x90 * 12 + dbra(0x90));
    m.write_u16(K::SLOT_TABLE + at + 2, u16::from(save));
    m.write_u8(L::GAME_DAY + u32::from(save), 0);
    let books = cursor_books(m, L::BOOKS_GAME_DAY_TABLE);
    for i in 0..0x90 {
        m.write_u32(books + i * 4, 0);
    }
    m.spend(90 + 0x18 * 12 + dbra(0x18));
    open_day(m, books, 0);
    clear_book(m, L::BOOKS_GAME + u32::from(save) * 16);
    let hours = cursor_books(m, L::BOOKS_GAME_HOUR_TABLE);
    for i in 0..0x18 {
        m.write_u32(hours + i * 4, 0);
    }
    m.spend(82 + 0x30 * 12 + dbra(0x30));
    let days = cursor_days(m);
    m.write_u32(days, 0);
    let months = m.read_u32(L::BOOKS_GAME_MONTH_TABLE + u32::from(save) * 4);
    for i in 0..0x30 {
        m.write_u32(months + i * 4, 0);
    }
}

/// With its slot selected, stores the game's name. Original: `$C1124E`.
pub fn new_game_selected(m: &mut impl Machine) {
    m.spend(204);
    let text = soft_dips(m);
    let at = m.regs().d[6] & 0xFFFF;
    let save = u32::from(m.read_u16(K::SLOT_TABLE + at + 2));
    for k in 0..4 {
        let v = m.read_u32(text + k * 4);
        m.write_u32(L::GAME_NAMES + save * 16 + k * 4, v);
    }
    lock(m);
    m.spend(16 + RTS);
}

/// A game that comes back already has books. Original: `$C112A0`.
pub fn game_back_selected(m: &mut impl Machine) {
    m.spend(BRA);
    lock(m);
    m.spend(16 + RTS);
}

/// Game texts and settings for the machine's region.
fn soft_dips(m: &mut impl Memory) -> u32 {
    let region = u32::from(m.read_u8(K::MACHINE_ID + 1));
    m.read_u32(L::CART_SOFT_DIPS + region * 4)
}

/// Sets the game's factory settings. Original: `$C10612`.
fn default_dips(m: &mut impl Memory) {
    m.spend(JSR + 80 + 72 + 12 * 30 + dbra(12) + RTS);
    let from = soft_dips(m) + 16;
    for k in 0..6 {
        let v = m.read_u8(from + k);
        m.write_u8(L::SOFT_DIPS + k, v);
    }
    for k in 6..18 {
        let v = m.read_u8(from + k);
        m.write_u8(L::SOFT_DIPS + k, v >> 4);
    }
}

// --- Waiting for the Z80 and changing slot.

/// Changes to slot `d5` when the Z80 is ready. Original: `$C10F90`.
pub fn slot_switch(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(L::SOUND_SYNC, L::SLOT_READY)
}

/// Original: `$C10F94`.
pub fn slot_ready(m: &mut impl Machine) {
    let slot = m.regs().d[5] as u8;
    m.write_u8(L::SLOT, slot);
    for (a, v) in [(L::SLOT_SELECT, slot), (L::FIX_CART, 0), (L::VECTOR_CART, 0)] {
        m.spend(16);
        m.write_u8(a, v);
    }
    m.spend(16 + RTS);
}

/// Asks the Z80 to prepare for a cartridge change (command 1) and waits for the
/// answer; retries every four vblanks, eight times. Original: `$C10FAE`.
pub fn sound_sync(m: &mut impl Machine) -> Flow {
    let reply = m.read_u8(B::SOUND);
    m.spend(20);
    let mut r = m.regs();
    r.d[0] = (r.d[0] & !0xFF) | u32::from(reply.wrapping_sub(1));
    if taken(m, reply == 1) {
        m.set_regs(r);
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(58);
    let sp = m.stack_pointer().wrapping_sub(6);
    let sr = 0x2000 | u16::from(m.interrupt_mask()) << 8;
    m.set_stack_pointer(sp);
    m.write_u32(sp, r.d[1]);
    m.write_u16(sp + 4, sr);
    m.write_u8(B::SOUND_BUSY, 1);
    m.set_interrupt_mask(0);
    r.d[1] = (r.d[1] & 0xFFFF_0000) | 7;
    m.set_regs(r);
    Flow::Goto(L::SOUND_TRY)
}

/// Sets how long this attempt waits. Original: `$C10FCE`.
pub fn sound_try(m: &mut impl Machine) -> Flow {
    m.spend(24);
    let until = m.read_u16(L::FRAME_COUNT_LOW).wrapping_add(4);
    let mut r = m.regs();
    r.d[1] = (r.d[1] << 16) | u32::from(until);
    m.set_regs(r);
    Flow::Goto(L::SOUND_ASK)
}

/// Original: `$C10FD8`.
pub fn sound_ask(m: &mut impl Machine) -> Flow {
    m.write_u8(B::SOUND, L::SOUND_PREPARE);
    m.spend(16);
    m.write_u8(hw::WATCHDOG, 0);
    m.spend(16);
    Flow::Goto(L::SOUND_REPLY)
}

/// Original: `$C10FE6`.
pub fn sound_reply(m: &mut impl Machine) -> Flow {
    let reply = m.read_u8(B::SOUND);
    let mut r = m.regs();
    r.d[0] = (r.d[0] & !0xFF) | u32::from(reply.wrapping_sub(1));
    m.set_regs(r);
    m.spend(20);
    let ready = taken(m, reply == 1);
    Flow::Goto(if ready { L::SOUND_READY } else { L::SOUND_TIMEOUT })
}

/// And whether it is time to retry. Original: `$C10FF0`.
pub fn sound_timeout(m: &mut impl Machine) -> Flow {
    let now = m.read_u16(L::FRAME_COUNT_LOW);
    let mut r = m.regs();
    m.spend(16);
    if taken(m, now != r.d[1] as u16) {
        m.write_u8(hw::WATCHDOG, 0);
        m.spend(16);
        return Flow::Goto(L::SOUND_REPLY);
    }
    m.spend(4);
    let left = ((r.d[1] >> 16) as u16).wrapping_sub(1);
    r.d[1] = (r.d[1] << 16) | u32::from(left);
    m.set_regs(r);
    m.spend(if left == 0xFFFF { 14 } else { BRA });
    Flow::Goto(if left == 0xFFFF { L::SOUND_READY } else { L::SOUND_TRY })
}

/// Restores the interrupts. Original: `$C10FFE`.
pub fn sound_ready(m: &mut impl Machine) {
    m.spend(78 + DELAY_LONG);
    let sp = m.stack_pointer();
    let mut r = m.regs();
    r.d[1] = m.read_u32(sp);
    m.set_regs(r);
    let sr = m.read_u16(sp + 4);
    m.set_stack_pointer(sp + 6);
    // The wait's return addresses overwrite what was just popped.
    m.write_u32(sp + 2, L::SOUND_READY + 8);
    m.write_u32(sp - 2, L::DELAY_INNER);
    m.set_interrupt_mask((sr >> 8) as u8 & 7);
    m.write_u8(B::SOUND_BUSY, 0);
}

/// Waits for the vblank (flagged by `SYSTEM_INT1`). Original: `$C1727E`.
pub fn wait_vblank(m: &mut impl Machine) -> Flow {
    m.spend(16);
    m.write_u8(B::VBLANK_WAIT, 1);
    Flow::Goto(L::WAIT_VBLANK_TEST)
}

/// Original: `$C17286`. Leaves in Z whether it has arrived.
pub fn wait_vblank_test(m: &mut impl Machine) -> Flow {
    let waiting = m.read_u8(B::VBLANK_WAIT) != 0;
    m.spend(16);
    wait_vblank_branch(m, waiting)
}

/// The branch back. Kept apart because the vblank may come between the check
/// and it; `waiting` is what was seen before. Original: `$C1728C`.
pub fn wait_vblank_again(m: &mut impl Machine, waiting: bool) -> Flow {
    m.spend(if waiting { BT } else { BN + RTS });
    if waiting {
        Flow::Goto(L::WAIT_VBLANK_TEST)
    } else {
        Flow::Return
    }
}

/// While waiting, the branch is another routine; otherwise it returns.
fn wait_vblank_branch(m: &mut impl Machine, waiting: bool) -> Flow {
    if waiting {
        return Flow::Goto(L::WAIT_VBLANK_AGAIN);
    }
    wait_vblank_again(m, false)
}

// --- Main loop states (`$C10168`) and entering the game.

/// State 0: registers the new games. Original: `$C10174`.
pub fn start_games(m: &mut impl Machine) -> Flow {
    m.spend(28);
    m.write_u8(B::NO_SRAM_LOCK, 1);
    call(L::REGISTER_GAMES, L::GAMES_REGISTERED)
}

/// A newly registered game is initialised (request 0); with no more, goes on as
/// if returning from one. Original: `$C1017E`.
pub fn games_registered(m: &mut impl Machine) -> Flow {
    m.spend(32);
    m.write_u8(B::NO_SRAM_LOCK, 0);
    let slot = m.read_u8(L::SLOT_CURSOR);
    if taken(m, slot == 8) {
        return Flow::Goto(L::NEXT_STATE);
    }
    m.spend(46);
    default_dips(m);
    m.write_u8(R::USER_MODE, 0);
    user(m, 0, 0)
}

/// State 1: the NEO GEO animation, shown by the BIOS or the game depending on
/// the cartridge header. Original: `$C101A0`.
pub fn title_state(m: &mut impl Machine) -> Flow {
    m.spend(48);
    m.write_u8(B::START_LOCK, 10);
    m.write_u8(R::USER_MODE, 0);
    m.write_u8(L::TITLE_SLOT, 0);
    let eye = m.read_u8(L::CART_EYECATCHER);
    if taken(m, eye == 0) {
        m.spend(32);
        m.write_u8(R::SYSTEM_MODE, 1);
        m.write_u8(B::NO_SRAM_LOCK, 0);
        return Flow::Goto(L::EYECATCHER);
    }
    m.spend(4);
    if taken(m, eye != 1) {
        m.spend(22);
        m.write_u16(R::SYSTEM_MODE, 2);
        return Flow::Goto(K::MAIN);
    }
    m.spend(18);
    user(m, 1, 1)
}

/// State 2: the demo or, with credits, the title. If the card has saves, it
/// asks first. Original: `$C101EA`.
pub fn demo_state(m: &mut impl Machine) -> Flow {
    m.spend(16);
    let games = m.read_u16(B::CARD_GAMES);
    if taken(m, games == 0) {
        return demo_request(m);
    }
    m.write_u8(B::START_LOCK, 0xFF);
    m.spend(16);
    m.write_u8(K::VECTOR_BIOS, 0);
    m.spend(16);
    m.write_u16(L::TIMER, 0x12C);
    m.spend(12);
    m.write_u32(L::TEXT_COLOR, L::COLOR_WHITE);
    m.spend(184);
    m.write_u8(B::MESS_BUSY, 1);
    let mut a = B::MESS_QUEUE;
    m.write_u32(a, L::MSG_SLOT);
    m.write_u32(a + 4, 0);
    for (i, w) in [5, 0x9F, 0x108].into_iter().enumerate() {
        m.write_u16(a + 8 + i as u32 * 2, w);
    }
    let slot = m.read_u8(L::SLOT);
    m.write_u8(a + 14, slot.wrapping_add(b'1'));
    m.write_u8(a + 15, 0xFF);
    m.write_u16(a + 16, 0);
    a += 18;
    m.write_u32(B::MESS_END, a);
    m.write_u8(B::MESS_BUSY, 0);
    m.set_interrupt_mask(0);
    Flow::Goto(L::SLOT_NOTICE)
}

/// Original: `$C1024E`.
pub fn slot_notice(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(L::WAIT_VBLANK, L::SLOT_NOTICE_FRAME)
}

/// Until a button is pressed or five seconds pass. Original: `$C10252`.
pub fn slot_notice_frame(m: &mut impl Machine) -> Flow {
    m.spend(16);
    let edge = m.read_u8(B::STATUS_EDGE);
    if taken(m, edge & 2 != 0) {
        return demo_request(m);
    }
    m.spend(12);
    let left = m.read_u16(L::TIMER).wrapping_sub(1);
    m.write_u16(L::TIMER, left);
    if taken(m, left != 0) {
        return Flow::Goto(L::SLOT_NOTICE);
    }
    demo_request(m)
}

/// Original: `$C10260`.
fn demo_request(m: &mut impl Machine) -> Flow {
    m.spend(48);
    m.write_u8(B::START_LOCK, 10);
    m.write_u8(R::USER_MODE, R::USER_MODE_ATTRACT);
    let mut request = 2;
    let free = m.read_u8(B::FREE_PLAY_B) != 0;
    if !taken(m, free) {
        m.spend(16);
        let credits = m.read_u16(B::CREDITS);
        if !taken(m, credits == 0) {
            m.spend(4);
            request = R::USER_REQUEST_TITLE;
        }
    }
    user(m, request, 2)
}

/// Prepares the `USER` request (`d0`) with mode `d1`. Original: `$C10286`.
fn user(m: &mut impl Machine, request: u8, mode: u8) -> Flow {
    m.spend(32);
    let mut r = m.regs();
    r.d[0] = (r.d[0] & !0xFF) | u32::from(request);
    r.d[1] = (r.d[1] & !0xFF) | u32::from(mode);
    m.set_regs(r);
    m.write_u32(B::PLAYER_MOD, 0);
    m.write_u32(B::PLAYER_MOD_PREV, 0);
    m.write_u16(hw::IRQ_ACK, hw::IRQ_ACK_ALL);
    m.spend(16 + 12);
    m.set_interrupt_mask(0);
    Flow::Goto(L::USER_SOUND)
}

/// Silences the sound and waits for the vblank. Original: `$C1029A`.
pub fn user_sound(m: &mut impl Machine) -> Flow {
    m.write_u8(B::SOUND, L::SOUND_RESET);
    m.spend(32);
    call(L::WAIT_VBLANK, L::USER_ENTER)
}

/// Enters the game (`USER`). Original: `$C102A6`.
pub fn user_enter(m: &mut impl Machine) -> Flow {
    m.spend(12);
    m.set_interrupt_mask(7);
    m.write_u16(hw::LSPC_MODE, K::LSPC_MODE);
    m.spend(16 + 44);
    let mut r = m.regs();
    m.write_u8(R::USER_REQUEST, r.d[0] as u8);
    r.d[1] |= u32::from(R::SYSTEM_MODE_GAME);
    m.set_regs(r);
    m.write_u8(R::SYSTEM_MODE, r.d[1] as u8);
    m.write_u8(B::NO_SRAM_LOCK, 0);
    m.write_u8(L::VECTOR_CART, 0);
    m.spend(16);
    lock(m);
    m.spend(16 + JMP_ABS);
    Flow::Goto(L::CART_USER)
}

// --- Return from the game (`SYSTEM_RETURN`).

/// The game has finished what it was asked to do. Original: `$C102D2`.
pub fn system_return(m: &mut impl Machine) -> Flow {
    m.write_u8(B::START_LOCK, 0xFF);
    m.spend(16);
    m.write_u16(hw::LSPC_MODE, K::LSPC_MODE);
    m.spend(16);
    let mode = m.read_u8(R::SYSTEM_MODE);
    m.write_u8(R::SYSTEM_MODE, mode & !R::SYSTEM_MODE_GAME);
    m.spend(20);
    m.write_u8(hw::WATCHDOG, 0);
    m.spend(16);
    m.write_u16(hw::IRQ_ACK, hw::IRQ_ACK_ALL);
    m.spend(16 + 12 + JSR);
    m.set_interrupt_mask(0);
    call(L::WAIT_VBLANK, L::RETURN_VBLANK)
}

/// Original: `$C10300`.
pub fn return_vblank(m: &mut impl Machine) -> Flow {
    m.write_u8(K::VECTOR_BIOS, 0);
    m.spend(92);
    m.set_stack_pointer(B::RAM);
    let mut r = m.regs();
    r.d[..7].fill(0);
    r.a[0] = 0;
    r.d[7] = 0x1F;
    r.a[1] = K::PALETTE_END;
    m.set_regs(r);
    Flow::Goto(L::RETURN_PALETTE)
}

/// Original: `$C10326`.
pub fn return_palette(m: &mut impl Machine) -> Flow {
    let mut r = m.regs();
    for _ in 0..8 {
        r.a[1] = movem_zero(m, r.a[1], 8);
    }
    let n = (r.d[7] as u16).wrapping_sub(1);
    r.d[7] = u32::from(n);
    m.set_regs(r);
    if n != 0xFFFF {
        m.spend(BRA);
        return Flow::Wait;
    }
    m.spend(14 + JSR);
    pads_init(m);
    m.spend(20 + 12 + 16 + JSR);
    r.a[5] = B::RAM;
    m.set_regs(r);
    m.write_u8(B::MESS_BUSY, 0);
    m.write_u32(B::MESS_END, B::MESS_QUEUE);
    fix_blank(m);
    m.spend(JSR);
    sprites_clear(m);
    Flow::Goto(L::NEXT_STATE)
}

/// Fills the fix layer with spaces. Original: `$C12A0E`.
pub fn fix_blank(m: &mut impl Memory) {
    bump8(m, B::MESS_BUSY, 1);
    m.write_u32(B::MESS_END, B::MESS_QUEUE);
    m.spend(12 + 16 + 20);
    m.write_u16(hw::VRAM_MOD, 1);
    m.spend(12 + 4);
    m.write_u16(hw::VRAM_ADDR, B::FIX_EDGE.0);
    m.spend(12 + 4);
    for i in 0..0x500 {
        m.write_u8(hw::WATCHDOG, 0);
        m.spend(16);
        m.write_u16(hw::VRAM_RW, B::FIX_EDGE.1);
        m.spend(8 + dbra_step(i, 0x500));
    }
    bump8(m, B::MESS_BUSY, 0xFF);
    m.spend(12 + RTS);
}

/// Decides what comes next from the state being left, then goes back to the
/// main loop. Original: `$C10368`.
pub fn next_state(m: &mut impl Machine) -> Flow {
    m.spend(76);
    push32(m, K::MAIN);
    let state = u32::from(m.read_u8(B::STATE)) * 4;
    let to = m.read_u32(L::NEXT_TABLE + state);
    let mut r = m.regs();
    r.d[0] = state;
    r.a[0] = to;
    m.set_regs(r);
    Flow::Goto(to)
}

fn set_state(m: &mut impl Memory, s: u8) {
    m.write_u8(B::STATE, s);
}

/// After initialising a game: stores its settings and goes to the next slot.
/// Original: `$C10396`.
pub fn after_start(m: &mut impl Machine) -> Flow {
    m.spend(36);
    m.write_u8(B::NO_SRAM_LOCK, 1);
    let mut slot = m.read_u8(L::SLOT_CURSOR);
    if !taken(m, slot == 8) {
        m.spend(JSR);
        save_dips(m);
        m.spend(JSR);
        save_game_ram(m);
        unlock(m);
        m.spend(16 + 16 + 4);
        slot += 1;
        m.write_u8(L::SLOT_CURSOR, slot);
        m.spend(16);
        lock(m);
        m.spend(16 + 8);
        if !taken(m, slot >= 8) {
            m.spend(BRA + 28);
            m.write_u8(B::NO_SRAM_LOCK, 0);
            return Flow::Return;
        }
    }
    // All initialised: with switch 1 on, to the test mode.
    let dips = m.read_u8(B::DIPSW);
    m.spend(24);
    if taken(m, dips & 1 == 0 || crate::boot::take_bios_test()) {
        return Flow::Goto(B::TEST_MODE);
    }
    m.spend(16);
    let games = m.read_u16(B::CARD_GAMES);
    if !taken(m, games != 0) {
        m.spend(16);
        let first = m.read_u8(L::FIRST_SLOT);
        let mut r = m.regs();
        r.d[5] = u32::from(first);
        m.set_regs(r);
        if !taken(m, first & 0x80 != 0) {
            unlock(m);
            m.spend(16 + JSR);
            return call(L::SLOT_SWITCH, L::FIRST_SELECTED);
        }
    }
    m.spend(12 + JSR);
    set_state(m, 2);
    call(L::NEXT_SLOT, L::START_DONE)
}

/// Selects the first slot whose animation is the BIOS's: state 1. Original:
/// `$C10408`.
pub fn first_selected(m: &mut impl Machine) {
    m.write_u8(B::SOUND, L::SOUND_RESET);
    m.spend(16);
    lock(m);
    m.spend(16 + BRA + 12 + 12 + RTS);
    set_state(m, 1);
    m.write_u8(B::NO_SRAM_LOCK, 0);
}

/// Original: `$C10422`.
pub fn start_done(m: &mut impl Machine) {
    m.spend(16 + 12 + JSR);
    m.write_u8(B::NO_SRAM_LOCK, 0);
    let slot = m.read_u8(L::SLOT);
    slot_lamp(m, slot);
    m.spend(RTS);
}

/// After the animation: loads the game's settings. Original: `$C10432`.
pub fn after_title(m: &mut impl Machine) {
    m.spend(12 + 16 + JSR);
    set_state(m, 2);
    let slot = m.read_u8(L::SLOT);
    slot_lamp(m, slot);
    m.write_u8(B::NO_SRAM_LOCK, 1);
    m.spend(12 + JSR);
    unlock(m);
    m.spend(16 + 20 + 16 + 12 + 12 + BRA);
    m.write_u8(L::SLOT_CURSOR, slot);
    load_game(m);
    m.write_u8(B::NO_SRAM_LOCK, 0);
    m.spend(12 + RTS);
}

/// After a game: closes its books. Original: `$C10452`.
pub fn after_game(m: &mut impl Machine) -> Flow {
    m.spend(12 + JSR);
    m.write_u8(R::HARD_START, 0);
    close_play_time(m);
    m.spend(12 + 12 + JSR);
    m.write_u8(B::NO_SRAM_LOCK, 1);
    set_state(m, 2);
    save_game_ram(m);
    m.spend(12 + 16);
    m.write_u8(B::NO_SRAM_LOCK, 0);
    let free = m.read_u8(B::FREE_PLAY_B) != 0;
    if !taken(m, free) {
        m.spend(16);
        let credits = m.read_u16(B::CREDITS);
        if !taken(m, credits == 0) {
            m.spend(24);
            let v = m.read_u16(B::COMPULSION_RESET);
            m.write_u16(R::COMPULSION_TIMER, v);
        }
    }
    let card = m.read_u8(B::STATUS_B) & B::STATUS_B_NO_CARD;
    m.spend(24);
    if taken(m, card != 0) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(JSR);
    call(L::CARD_LEFT, L::AFTER_GAME_END)
}

/// Original: `$C10498`.
pub fn after_game_end(m: &mut impl Machine) {
    m.spend(RTS);
}

/// Stores the game's RAM and finds another slot, which is what states 2, 4 and
/// 5 do. Original: `$C1049A`, `$C104C8` y `$C104E2`.
fn leave_slot(m: &mut impl Machine, go: u32, then: u32) -> Flow {
    m.spend(12 + 12 + JSR);
    set_state(m, 2);
    m.write_u8(B::NO_SRAM_LOCK, 1);
    save_game_ram(m);
    m.spend(JSR);
    call(go, then)
}

/// Original: `$C1049A`.
pub fn after_demo(m: &mut impl Machine) -> Flow {
    leave_slot(m, L::NEXT_SLOT, L::DEMO_SLOT)
}

/// Back at the first slot, the animation again. Original: `$C104AE`.
pub fn demo_slot(m: &mut impl Machine) {
    m.spend(88 - 56);
    let (first, slot) = (m.read_u8(L::FIRST_SLOT), m.read_u8(L::SLOT));
    if !taken(m, first != slot) {
        m.spend(12);
        set_state(m, 1);
    }
    m.spend(28);
    m.write_u8(B::NO_SRAM_LOCK, 0);
}

/// Game change button, forwards. Original: `$C104C8`.
pub fn select_next(m: &mut impl Machine) -> Flow {
    leave_slot(m, L::NEXT_SLOT, L::SELECT_NEXT_END)
}

/// And backwards. Original: `$C104E2`.
pub fn select_prev(m: &mut impl Machine) -> Flow {
    leave_slot(m, L::PREV_SLOT, L::SELECT_PREV_END)
}

/// Original: `$C104DC` y `$C104F6`.
pub fn select_end(m: &mut impl Machine) {
    m.spend(28);
    m.write_u8(B::NO_SRAM_LOCK, 0);
}

/// Credits inserted during the demo: stays in the same slot. Original:
/// `$C104FC`.
pub fn after_credit(m: &mut impl Machine) {
    m.spend(28);
    set_state(m, 2);
}

/// Stores the settings left by the game. Original: `$C112A2`.
fn save_dips(m: &mut impl Memory) {
    m.spend(44);
    let slot = u32::from(m.read_u8(L::SLOT));
    if taken(m, slot >= 8) {
        m.spend(RTS);
        return;
    }
    m.spend(46);
    let save = u32::from(m.read_u16(K::SLOT_TABLE + slot * 4 + 2));
    if taken(m, save >= 8) {
        m.spend(RTS);
        return;
    }
    unlock(m);
    m.spend(16 + 14 + 16 + 18 + 16);
    for k in 0..4 {
        let v = m.read_u32(L::SOFT_DIPS + k * 4);
        m.write_u32(L::GAME_DIPS + save * 16 + k * 4, v);
        m.spend(20);
    }
    lock(m);
    m.spend(16 + RTS);
}

/// Where a slot's game RAM is stored (4 KiB each).
fn backup_of(save: u16) -> u32 {
    L::GAME_BACKUP.wrapping_add(u32::from(save.rotate_right(4)))
}

/// Stores the piece of RAM requested by the header (high scores). Original:
/// `$C112EC`.
fn save_game_ram(m: &mut impl Memory) {
    m.spend(48);
    let slot = u32::from(m.read_u8(L::SLOT));
    if taken(m, slot >= 8) {
        m.spend(RTS);
        return;
    }
    unlock(m);
    m.spend(126);
    let save = m.read_u16(K::SLOT_TABLE + slot * 4 + 2);
    let (from, len) = (m.read_u32(L::CART_BACKUP), u32::from(m.read_u16(L::CART_BACKUP_LEN)));
    copy_bytes(m, from, backup_of(save), len);
    lock(m);
    m.spend(16 + RTS);
}

/// Copies `len` bytes, and one even if it is 0.
fn copy_bytes(m: &mut impl Memory, from: u32, to: u32, len: u32) {
    let n = len.max(1);
    for k in 0..n {
        m.write_u8(hw::WATCHDOG, 0);
        m.spend(16);
        let v = m.read_u8(from + k);
        m.write_u8(to + k, v);
        m.spend(12 + 6);
        taken(m, k + 1 < n);
    }
}

/// Finds the next slot with a game. Original: `$C1138E`.
pub fn next_slot(m: &mut impl Machine) -> Flow {
    m.spend(20);
    m.write_u8(B::LED_LATCH, 0xFF);
    m.spend(16 + BSR + DELAY_LONG + 16 + 12);
    let mut slot = m.read_u8(L::SLOT);
    let count = m.read_u8(K::SLOT_COUNT);
    loop {
        m.spend(16);
        slot = slot.wrapping_add(1);
        if !taken(m, slot < count) {
            m.spend(4);
            slot = 0;
        }
        m.spend(30);
        let g = m.read_u16(K::SLOT_TABLE + u32::from(slot) * 4);
        if !taken(m, g == 0) {
            break;
        }
    }
    go_to_slot(m, slot)
}

/// Finds the previous one. Original: `$C1133C`.
pub fn prev_slot(m: &mut impl Machine) -> Flow {
    m.spend(20);
    m.write_u8(B::LED_LATCH, 0xFF);
    m.spend(16 + BSR + DELAY_LONG + 16 + 12);
    let mut slot = m.read_u8(L::SLOT);
    loop {
        m.spend(4);
        slot = slot.wrapping_sub(1);
        if !taken(m, slot & 0x80 == 0) {
            m.spend(16);
            slot = m.read_u8(K::SLOT_COUNT).wrapping_sub(1);
        }
        m.spend(30);
        let g = m.read_u16(K::SLOT_TABLE + u32::from(slot) * 4);
        if !taken(m, g == 0) {
            break;
        }
    }
    m.spend(BRA);
    go_to_slot(m, slot)
}

/// Turns on its light and changes to it. Original: `$C113C0`.
fn go_to_slot(m: &mut impl Machine, slot: u8) -> Flow {
    unlock(m);
    m.spend(16 + 4 + 4);
    m.write_u8(B::LED_DATA, !slot);
    m.spend(16);
    m.write_u8(B::LED_LATCH, 0xF7);
    m.spend(16 + 12 + JSR);
    m.write_u8(L::SLOT_CURSOR, slot);
    let mut r = m.regs();
    r.d[5] = u32::from(slot);
    r.a[4] = L::BOOK_BASE;
    r.a[2] = K::SLOT_TABLE;
    m.set_regs(r);
    call(L::SLOT_SWITCH, L::SLOT_ENTERED)
}

/// Original: `$C113E0`.
pub fn slot_entered(m: &mut impl Machine) {
    m.write_u8(B::SOUND, L::SOUND_RESET);
    m.spend(16);
    load_game(m);
}

/// Loads the stored RAM, settings and books of the slot's game. Original:
/// `$C113E8`.
fn load_game(m: &mut impl Memory) {
    m.spend(142);
    let at = K::SLOT_TABLE + u32::from(m.read_u8(L::SLOT)) * 4;
    let game = m.read_u16(at);
    m.write_u16(L::SOFT_DIPS, game);
    let save = m.read_u16(at + 2) & 0xFF;
    let (to, len) = (m.read_u32(L::CART_BACKUP), u32::from(m.read_u16(L::CART_BACKUP_LEN)));
    copy_bytes(m, backup_of(save), to, len);
    m.spend(164);
    let game = m.read_u16(L::SOFT_DIPS);
    let save = u32::from(save);
    for k in 0..4 {
        let v = m.read_u32(L::GAME_DIPS + save * 16 + k * 4);
        m.write_u32(L::SOFT_DIPS + k * 4, v);
    }
    // Quirk of game number 5: a setting imposed by the machine.
    if !taken(m, game != 5) {
        m.spend(12);
        let on = m.read_u8(L::DEMO_SOUND_OFF);
        if !taken(m, on == 0) {
            m.spend(12);
            m.write_u8(L::SOFT_DIPS + 6, 1);
        }
    }
    m.spend(356 - 16 - 16 - RTS);
    let books = cursor_books(m, L::BOOKS_GAME_DAY_TABLE);
    let day = u32::from(m.read_u8(L::GAME_DAY + save));
    m.write_u32(B::BOOK_PLAYS[0], books + day * 16);
    let months = m.read_u32(L::BOOKS_GAME_MONTH_TABLE + save * 4);
    let month = m.read_u8(L::BOOK_DATE + 1);
    let month = u32::from(from_bcd(m, month));
    m.write_u32(B::BOOK_PLAYS[2], (months + month * 16).wrapping_sub(16));
    let hours = cursor_books(m, L::BOOKS_GAME_HOUR_TABLE);
    m.write_u32(B::BOOK_HOURS, hours);
    m.write_u32(B::BOOK_PLAYS[1], L::BOOKS_GAME + save * 16);
    m.write_u8(B::LED_LATCH, 0xFF);
    m.spend(16);
    lock(m);
    m.spend(16 + RTS);
}

/// Turns on the slot's light. Original: `$C11654`.
fn slot_lamp(m: &mut impl Memory, slot: u8) {
    m.write_u8(B::LED_LATCH, 0xFF);
    m.spend(16 + BSR + DELAY + 4);
    m.write_u8(B::LED_DATA, !slot);
    m.spend(16);
    m.write_u8(B::LED_LATCH, 0xF7);
    m.spend(16 + BSR + DELAY);
    m.write_u8(B::LED_LATCH, 0xFF);
    m.spend(16 + RTS);
}

/// Adds the time played to the five books. Original: `$C11BEE`.
fn close_play_time(m: &mut impl Memory) {
    m.spend(20);
    m.write_u8(B::NO_SRAM_LOCK, 1);
    m.spend(12);
    unlock(m);
    m.spend(16 + 16 + 5 * 32 + 16 + 12 + 12);
    let t = m.read_u32(B::PLAY_TIME);
    let [p0, p1, p2] = B::BOOK_PLAYS;
    let [c0, c1] = B::BOOK_COINS;
    for (book, off) in [(p0, 0xC), (p1, 0xC), (p2, 0xC), (c0, 0x24C), (c1, 0xCC)] {
        let a = m.read_u32(book) + off;
        let v = m.read_u32(a);
        m.write_u32(a, v.wrapping_add(t));
    }
    m.write_u32(B::PLAY_TIME, 0);
    m.write_u8(B::PLAY_FRAMES, B::SECOND_FRAMES);
    m.write_u8(B::NO_SRAM_LOCK, 0);
    lock(m);
    m.spend(16 + RTS);
}

// --- Forgotten card notice (`$C10504`).

/// When the game ends with the card inserted. Original: `$C10504`.
pub fn card_left(m: &mut impl Machine) -> Flow {
    m.spend(28);
    m.set_interrupt_mask(7);
    call(L::SOUND_SYNC, L::CARD_LEFT_SYNC)
}

/// Original: `$C1050C`.
pub fn card_left_sync(m: &mut impl Machine) -> Flow {
    m.spend(40);
    m.write_u8(B::SOUND_BUSY, 1);
    m.set_interrupt_mask(0);
    call(L::WAIT_VBLANK, L::CARD_LEFT_SHOW)
}

/// Shows the message. Original: `$C1051A`.
pub fn card_left_show(m: &mut impl Machine) -> Flow {
    m.write_u8(K::VECTOR_BIOS, 0);
    m.spend(16);
    m.write_u8(K::FIX_BIOS, 0);
    m.spend(16);
    m.write_u8(B::SOUND, L::SOUND_RESET);
    m.spend(128 - 32);
    m.write_u8(B::SOUND_OFF, 0xFF);
    m.write_u8(B::SOUND_BUSY, 0);
    let japan = m.read_u8(R::MVS_FLAG + 1) == 0;
    if !taken(m, japan) {
        m.spend(16);
    }
    m.spend(52);
    let msg = L::MSG_CARD_LEFT[usize::from(!japan)];
    queue_message(m, msg);
    m.write_u16(L::COUNTER, 0x100);
    Flow::Goto(L::CARD_LEFT_WAIT)
}

/// Adds a message to the `MESS_OUT` queue.
pub(super) fn queue_message(m: &mut impl Memory, msg: u32) {
    let at = m.read_u32(B::MESS_END);
    m.write_u32(at, msg);
    m.write_u32(B::MESS_END, at + 4);
}

/// Original: `$C1055E`.
pub fn card_left_wait(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(L::WAIT_VBLANK, L::CARD_LEFT_FRAME)
}

/// Blinks until it is removed or 256 frames pass. Original: `$C10562`.
pub fn card_left_frame(m: &mut impl Machine) -> Flow {
    let out = m.read_u8(B::STATUS_B) & B::STATUS_B_NO_CARD != 0;
    m.spend(24);
    if !taken(m, out) {
        m.spend(28);
        let left = m.read_u16(L::COUNTER).wrapping_sub(1);
        m.write_u16(L::COUNTER, left);
        if !taken(m, left == 0) {
            m.spend(20);
            let mut color = 0;
            if !taken(m, left & 0x1F >= 0x16) {
                m.spend(4);
                color = 0xEEE;
            }
            m.write_u16(L::TEXT_COLOR, color);
            m.spend(16 + BRA);
            return Flow::Goto(L::CARD_LEFT_WAIT);
        }
    }
    m.write_u16(L::TEXT_COLOR, 0);
    m.spend(16 + 12 + JSR);
    m.set_interrupt_mask(7);
    call(L::SOUND_SYNC, L::CARD_LEFT_END_SYNC)
}

/// Original: `$C105A6`.
pub fn card_left_end_sync(m: &mut impl Machine) -> Flow {
    m.spend(40);
    m.write_u8(B::SOUND_BUSY, 1);
    m.set_interrupt_mask(0);
    call(L::WAIT_VBLANK, L::CARD_LEFT_END)
}

/// Original: `$C105B4`.
pub fn card_left_end(m: &mut impl Machine) {
    m.write_u8(L::FIX_CART, 0);
    m.spend(16);
    m.write_u8(L::VECTOR_CART, 0);
    m.spend(16);
    m.write_u8(B::SOUND, L::SOUND_RESET);
    m.spend(16 + 12 + 12 + RTS);
    m.write_u8(B::SOUND_OFF, 0);
    m.write_u8(B::SOUND_BUSY, 0);
}

/// `jmp $C102D2`, from the animation.
pub(super) fn quit(m: &mut impl Memory) -> Flow {
    m.spend(JMP_ABS);
    Flow::Goto(B::RETURN)
}

//! Test mode settings: the list of installed games, the settings of each one
//! (from the table in its header) and those of the arcade machine (price, free
//! play, time to start and demo sound).
//!
//! Original: `$C1898A`-`$C1956E` and `$C19EDC`-`$C1A286` of the `asia-s3` BIOS,
//! not decompiled.

use super::bios::{bcd_add, mess_out};
use super::bios_boot::call;
use super::bios_main::{bump8, fix_blank, push32};
use super::bios_test::{blink_return, close, hex, messages, move_cursor, open, pressed, repeated, step, title, Out};
use crate::cycles::{branch, dbra, BRA, JMP_ABS, JSR, RTS};
use crate::layout::{bios_boot as K, bios_code as B, bios_main as L, bios_setup as S, bios_test as T};
use crate::mem::{Flow, Machine, Memory};

// --- List of games.

/// Copies the installed games to `GAMES` (slot, save slot and name) and returns
/// how many there are. `again` = cost of moving to the next. Original:
/// `$C189A2` y `$C19588`.
pub(super) fn list_games(m: &mut impl Memory, clear: u32, slots: u8, again: u32) -> u8 {
    m.spend(clear * 12 + dbra(clear) + 64);
    for k in 0..clear {
        m.write_u32(S::GAMES + k * 4, 0);
    }
    let mut o = Out(S::GAMES);
    let mut found = 0;
    let mut slot = 0u8;
    loop {
        m.spend(8);
        let at = K::SLOT_TABLE + u32::from(slot) * 4;
        let game = m.read_u16(at);
        if !branch(m, game == 0) {
            m.spend(150);
            found += 1;
            o.w(m, u16::from(slot));
            let save = m.read_u16(at + 2);
            o.w(m, save);
            o.copy(m, L::GAME_NAMES + u32::from(save) * 16, 4);
        }
        m.spend(again);
        slot += 1;
        if !branch(m, slot < slots) {
            return found;
        }
    }
}

/// One line per game, `by` rows apart (and one even if there is none: it counts
/// as 256). Original: `$C18A12` y `$C195F4`.
pub(super) fn game_lines(m: &mut impl Memory, o: &mut Out, by: u16, games: u8) {
    let mut at = S::GAMES;
    let mut left = games;
    loop {
        m.spend(188);
        o.w(m, 5);
        o.w(m, by);
        o.w(m, T::TEXT);
        o.text(m, b"SLOT");
        let slot = m.read_u8(at + 1);
        o.b(m, slot.wrapping_add(b'1'));
        o.b(m, b' ');
        o.copy(m, at + 4, 4);
        o.w(m, 0xFF00);
        at += S::GAME_LEN;
        left = left.wrapping_sub(1);
        if !branch(m, left != 0) {
            break;
        }
    }
}

/// Original: `$C1898A`.
pub fn setup(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(L::SOUND_SYNC, S::SETUP_START)
}

/// Original: `$C1898E`.
pub fn setup_start(m: &mut impl Machine) -> Flow {
    m.spend(24 + 40);
    m.write_u8(B::NO_SRAM_LOCK, 1);
    let slots = m.read_u8(K::SLOT_COUNT);
    let games = list_games(m, 30, slots, 24);
    m.write_u8(S::GAME_COUNT, games);
    m.write_u8(S::LINE_COUNT, games + 1);
    m.write_u16(S::LINE, 0);
    Flow::Goto(S::SETUP_LIST)
}

/// The list: the arcade machine and its games. Original: `$C189EE`.
pub fn setup_list(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    fix_blank(m);
    m.spend(96);
    let games = m.read_u8(S::GAME_COUNT);
    let mut o = open(m);
    o.l(m, T::MSG_VERSION);
    title(m, &mut o);
    o.l(m, S::MSG_SETUP);
    o.l(m, 0);
    game_lines(m, &mut o, 2, games);
    m.spend(56);
    o.w(m, 0);
    close(m, o);
    let v = m.read_u16(S::LINE);
    m.write_u16(S::LINE_NEXT, v);
    setup_cursor(m)
}

/// Original: `$C18A5C`.
fn setup_cursor(m: &mut impl Memory) -> Flow {
    m.spend(28);
    move_cursor(m, (S::LINE, S::LINE_NEXT), 80, |n| 0x7085u16.wrapping_add(n.wrapping_mul(3)));
    m.write_u16(T::BLINK, 0);
    Flow::Goto(S::SETUP_LOOP)
}

/// Original: `$C18A64`.
pub fn setup_loop(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(L::WAIT_VBLANK, S::SETUP_INPUT)
}

/// Original: `$C18A68` y `$C18B0C`.
pub fn setup_input(m: &mut impl Machine) -> Flow {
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
        push32(m, S::SETUP_LIST);
        let game = m.read_u16(S::LINE) != 0;
        if branch(m, game) {
            return Flow::Goto(S::GAME);
        }
        m.spend(JMP_ABS);
        return Flow::Goto(S::MACHINE);
    }
    match new_line(m, keys) {
        Some(()) => setup_cursor(m),
        None => Flow::Goto(S::SETUP_LOOP),
    }
}

/// Moves the line of a list of games, if possible. Original: `$C18A84` y
/// `$C1966A`.
pub(super) fn new_line(m: &mut impl Memory, keys: u8) -> Option<()> {
    m.spend(8);
    if branch(m, keys & T::KEY_VERTICAL == 0) {
        return None;
    }
    let by = step(m, keys & T::KEY_DOWN != 0, 0xFF) as i8;
    m.spend(24);
    let to = m.read_u16(S::LINE).wrapping_add(by as u16);
    let count = m.read_u8(S::LINE_COUNT);
    if branch(m, to as u8 >= count) {
        return None;
    }
    m.spend(22);
    m.write_u16(S::LINE_NEXT, to);
    Some(())
}

// --- Settings of a game (`$C18F2C`).
//
// The header has 16 bytes of defaults and then the 12-letter texts: two times,
// two numbers and up to ten option lists. `ITEMS` keeps, per line, which
// setting it is and which byte it is in.

/// Original: `$C18F2C`.
pub fn game(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(L::SOUND_SYNC, S::GAME_WAIT)
}

/// Original: `$C18F32`.
pub fn game_wait(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(L::WAIT_VBLANK, S::GAME_LOAD)
}

/// Selects its slot and copies the texts of the header. Original: `$C18F36`.
pub fn game_load(m: &mut impl Machine) -> Flow {
    m.write_u8(B::NO_SRAM_LOCK, 1);
    m.spend(12);
    m.write_u8(B::SRAM_UNLOCK, 0);
    m.spend(16 + 144);
    m.set_interrupt_mask(7);
    let line = u32::from(m.read_u16(S::LINE).wrapping_sub(1));
    let entry = S::GAMES + line * S::GAME_LEN;
    m.write_u32(S::ENTRY, entry);
    let slot = m.read_u16(entry) as u8;
    m.write_u8(L::SLOT_SELECT, slot);
    m.spend(16);
    m.write_u8(L::FIX_CART, slot);
    m.spend(16 + 200);
    let region = u32::from(m.read_u8(K::MACHINE_ID + 1));
    let mut from = m.read_u32(L::CART_SOFT_DIPS + region * 4) + 16;
    let mut text = Out(S::TEXTS);
    let mut items = Out(S::ITEMS);
    let mut count = 0u16;
    let mut copy = |m: &mut _, longs: u32| {
        text.copy(m, from, longs);
        from += longs * 4;
    };
    copy(m, 4);
    for (kind, at) in [(0, 0), (1, 2), (2, 4), (3, 5)] {
        // The costs of the first one are in the 404.
        if kind != 0 {
            m.spend(12);
        }
        let none = if kind < 2 {
            m.read_u16(S::TEXTS + at) == 0xFFFF
        } else {
            m.read_u8(S::TEXTS + at) == 0xFF
        };
        if !branch(m, none) {
            m.spend(80);
            copy(m, 3);
            items.w(m, kind);
            items.w(m, at as u16);
            count += 1;
        }
    }
    m.spend(8);
    for at in 6..16u16 {
        m.spend(16);
        let options = m.read_u8(S::TEXTS + u32::from(at)) & 0xF;
        if branch(m, options == 0) {
            break;
        }
        m.spend(60);
        copy(m, 3);
        for k in 0..options {
            m.spend(64);
            copy(m, 3);
            branch(m, k + 1 < options);
        }
        m.spend(36);
        items.w(m, at - 2);
        items.w(m, at);
        count += 1;
        branch(m, at < 15);
    }
    m.write_u8(K::FIX_BIOS, 0);
    m.spend(28);
    m.set_interrupt_mask(0);
    let mut r = m.regs();
    r.d[7] = u32::from(count);
    m.set_regs(r);
    Flow::Goto(S::GAME_OPEN)
}

/// Copies its stored settings. Original: `$C19026`.
pub fn game_open(m: &mut impl Machine) -> Flow {
    m.spend(232);
    let count = m.regs().d[7] as u16;
    m.write_u16(S::ITEM_COUNT, count);
    let saved = saved_dips(m);
    Out(L::SOFT_DIPS).copy(m, saved, 4);
    m.write_u32(S::ITEM, 0);
    m.write_u16(S::PAGE, 0);
    Flow::Goto(S::GAME_PAGE)
}

fn saved_dips(m: &mut impl Memory) -> u32 {
    let entry = m.read_u32(S::ENTRY);
    L::GAME_DIPS + u32::from(m.read_u16(entry + 2)) * 16
}

/// Skips the texts of setting `kind`; tells whether the game has it.
fn skip_item(m: &mut impl Memory, kind: u8, value: &mut u32, text: &mut u32) -> bool {
    m.spend(8);
    let (len, none) = if !branch(m, kind >= 2) {
        (2, m.read_u16(*value) == 0xFFFF)
    } else {
        m.spend(8);
        if branch(m, kind >= 4) {
            m.spend(104);
            let options = u32::from(m.read_u8(*value) & 0xF);
            *value += 1;
            *text += (options + 1) * S::TEXT_LEN;
            return true;
        }
        (1, m.read_u8(*value) == 0xFF)
    };
    m.spend(12);
    *value += len;
    if !branch(m, none) {
        m.spend(26);
        *text += S::TEXT_LEN;
    }
    !none
}

/// Prints a page of eight settings. Original: `$C19056`.
pub fn game_page(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    fix_blank(m);
    m.spend(216);
    bump8(m, B::MESS_BUSY, 1);
    let mut o = Out(B::MESS_QUEUE);
    o.l(m, 0);
    o.at(m, 0x7144, T::TEXT);
    let entry = m.read_u32(S::ENTRY);
    o.copy(m, entry + 4, 4);
    o.w(m, 0xFF00);
    o.w(m, 3);
    o.w(m, 0x70C7);
    let first = m.read_u16(S::PAGE);
    let count = m.read_u16(S::ITEM_COUNT);
    for line in 0..8 {
        m.spend(12);
        let item = first + line;
        if branch(m, item >= count) {
            break;
        }
        m.spend(40);
        let (mut value, mut text) = (S::TEXTS, S::TEXTS + 16);
        let (mut kind, mut n) = (0, 0);
        loop {
            m.spend(4);
            if branch(m, n == item) {
                break;
            }
            if skip_item(m, kind, &mut value, &mut text) {
                m.spend(4);
                n += 1;
            }
            m.spend(14);
            kind += 1;
        }
        m.spend(92 + if line < 7 { BRA } else { 14 });
        o.w(m, T::TEXT);
        o.copy(m, text, 3);
        o.w(m, 0xFF00);
        o.l(m, 0x0005_0002);
    }
    m.spend(60);
    o.0 -= 4;
    o.w(m, 0);
    close(m, o);
    mess_out(m);
    m.spend(40);
    m.write_u32(S::SECONDS - 1, 0);
    m.write_u16(S::ITEM, first);
    let mut full = true;
    for line in 0..8 {
        m.spend(24);
        let item = m.read_u16(S::ITEM);
        if branch(m, item >= count) {
            full = false;
            break;
        }
        m.spend(28 + if line < 7 { BRA } else { 14 });
        item_value(m);
        m.write_u16(S::ITEM, item + 1);
    }
    if full {
        m.spend(JSR);
        mess_out(m);
        m.spend(20);
    }
    m.spend(36);
    let v = m.read_u16(S::ITEM_NEXT);
    m.write_u16(S::ITEM, v);
    item_cursor(m);
    Flow::Goto(S::GAME_LOOP)
}

/// Original: `$C194F8`.
fn item_cursor(m: &mut impl Memory) {
    move_cursor(m, (S::ITEM, S::ITEM_NEXT), 88, |n| 0x7067 + 3 * (n & 0xFF07));
}

/// Which setting line `ITEM` is and which byte it is in.
fn item(m: &mut impl Memory) -> (u16, u32) {
    let at = S::ITEMS + u32::from(m.read_u16(S::ITEM)) * 4;
    (m.read_u16(at), u32::from(m.read_u16(at + 2)))
}

/// Queues the value of setting `ITEM`. Original: `$C192E8`.
fn item_value(m: &mut impl Memory) {
    m.spend(254);
    let mut o = open(m);
    o.l(m, 0);
    let line = m.read_u16(S::ITEM) & 7;
    let (kind, at) = item(m);
    o.at(m, 0x7287 + 3 * line, 0x308);
    let (mut value, mut text) = (S::TEXTS, S::TEXTS + 16);
    for k in 0..kind {
        m.spend(4);
        branch(m, false);
        skip_item(m, k as u8, &mut value, &mut text);
        m.spend(14);
    }
    m.spend(4);
    branch(m, true);
    m.spend(28);
    let dip = L::SOFT_DIPS + at;
    if !branch(m, at < 6) {
        m.spend(222);
        let v = u32::from(m.read_u8(dip));
        o.copy(m, text + S::TEXT_LEN * (v + 1), 3);
        o.w(m, 0xFF00);
        o.w(m, 0);
        close(m, o);
        return;
    }
    m.spend(8);
    if branch(m, at < 4) {
        m.spend(210);
        time_part(m, &mut o, dip, 0);
        o.l(m, 0x0005_003F);
        o.w(m, T::TEXT);
        o.text(m, b"min ");
        o.w(m, 0xFF00);
        o.l(m, 0x0005_007F);
        o.w(m, T::TEXT);
        time_part(m, &mut o, dip, 1);
        o.l(m, 0x0005_003F);
        o.w(m, T::TEXT);
        o.text(m, b"sec\xFF");
    } else if branch(m, at == 4) {
        m.spend(34);
        let v = m.read_u8(dip);
        decimal(m, &mut o, v);
        m.spend(46);
        o.w(m, 0xFF00);
    } else {
        times(m, &mut o, dip);
        m.spend(8);
        o.b(m, 0xFF);
    }
    m.spend(52);
    o.w(m, 0);
    close(m, o);
}

/// Minutes (0) or seconds (1) of a time, highlighted while being changed.
/// Original: `$C194D4`.
fn time_part(m: &mut impl Memory, o: &mut Out, dip: u32, part: u16) {
    m.spend(24);
    let here = m.read_u16(S::ITEM) == m.read_u16(S::ITEM_NEXT);
    if !branch(m, !here) {
        m.spend(12);
        let chosen = m.read_u16(S::SECONDS - 1) == part;
        if !branch(m, !chosen) {
            m.spend(12);
            o.mark(m);
        }
    }
    m.spend(56);
    let v = m.read_u8(dip + u32::from(part));
    let digits = hex(m, v);
    o.text(m, &digits);
    o.w(m, 0xFF00);
}

/// Two decimal digits, without the leading zero.
fn decimal(m: &mut impl Memory, o: &mut Out, v: u8) {
    m.spend(140);
    let mut tens = v / 10 + b'0';
    if !branch(m, tens != b'0') {
        m.spend(4);
        tens = b' ';
    }
    o.b(m, tens);
    o.b(m, v % 10 + b'0');
}

/// Continues allowed: none, unlimited or a number. Original: `$C193A0`.
fn times(m: &mut impl Memory, o: &mut Out, dip: u32) {
    m.spend(14);
    let v = m.read_u8(dip);
    if branch(m, v == 0) {
        m.spend(82);
        return o.text(m, b"WITHOUT  ");
    }
    m.spend(8);
    if branch(m, v == S::TIMES_ENDLESS) {
        m.spend(82);
        return o.text(m, b"INFINITE ");
    }
    m.spend(24);
    decimal(m, o, v);
    m.spend(80);
    o.text(m, b" times");
    if !branch(m, v != 1) {
        m.spend(12);
        o.patch(m, 1, b' ');
    }
    m.spend(8);
    o.b(m, b' ');
}

/// Original: `$C1914A`.
pub fn game_loop(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(L::WAIT_VBLANK, S::GAME_INPUT)
}

/// Selects a setting, changes it, or stores them and leaves. Original:
/// `$C1914E`.
pub fn game_input(m: &mut impl Machine) -> Flow {
    m.spend(24);
    let keys = pressed(m);
    if branch(m, keys & T::KEY_C != 0) {
        // Original: `$C19544`.
        m.write_u8(B::SRAM_UNLOCK, 0);
        m.spend(224);
        let saved = saved_dips(m);
        Out(saved).copy(m, L::SOFT_DIPS, 4);
        return Flow::Return;
    }
    m.spend(8);
    let again = Flow::Goto(S::GAME_LOOP);
    if !branch(m, keys & T::KEY_VERTICAL == 0) {
        let by = step(m, keys & T::KEY_DOWN != 0, 0xFF) as i8;
        m.spend(24);
        let from = m.read_u16(S::ITEM);
        let to = from.wrapping_add(by as u16);
        let count = m.read_u16(S::ITEM_COUNT);
        if branch(m, to >= count) {
            return again;
        }
        m.spend(36);
        m.write_u16(S::ITEM_NEXT, to);
        if !branch(m, (from ^ to) & 8 == 0) {
            m.spend(30);
            m.write_u16(S::PAGE, to & 0xFFF8);
            return Flow::Goto(S::GAME_PAGE);
        }
        // Times have a highlighted digit: they must be reprinted.
        for cost in [54, 70] {
            m.spend(cost);
            if cost == 70 {
                item_cursor(m);
            }
            let time = item(m).0 < 2;
            if !branch(m, !time) {
                m.spend(JSR);
                item_value(m);
            }
        }
        m.spend(BRA);
        return again;
    }
    m.spend(74);
    let (kind, at) = item(m);
    if !branch(m, kind >= 2) {
        m.spend(8);
        if !branch(m, keys & T::KEY_SIDES == 0) {
            m.spend(42);
            bump_bit(m, S::SECONDS);
            item_value(m);
            return again;
        }
    }
    m.spend(20);
    let keys = repeated(m) & T::KEYS_AB;
    if branch(m, keys == 0) {
        return again;
    }
    change_item(m, kind, L::SOFT_DIPS + at, keys & T::KEY_A != 0);
    item_value(m);
    again
}

/// Toggles bit 0 (`bchg`).
fn bump_bit(m: &mut impl Memory, at: u32) {
    let v = m.read_u8(at);
    m.write_u8(at, v ^ 1);
}

/// Original: `$C19208`.
fn change_item(m: &mut impl Memory, kind: u16, dip: u32, up: bool) {
    m.spend(8);
    if branch(m, kind < 2) {
        m.spend(26 - 12);
        let by = step(m, up, 0x99);
        change_time(m, dip, by);
        m.spend(26);
        return;
    }
    let (value, first, cost) = if branch(m, kind == 2) {
        // Lives: 1 to 99.
        let by = step(m, up, 0xFF);
        m.spend(12);
        let mut v = m.read_u8(dip);
        loop {
            m.spend(4);
            v = v.wrapping_add(by);
            if branch(m, v == 0) {
                continue;
            }
            m.spend(8);
            if !branch(m, v >= 100) {
                break;
            }
        }
        (v, 0, 38)
    } else {
        m.spend(8);
        if branch(m, kind == 3) {
            // Continues: none to unlimited.
            let by = step(m, up, 0xFF);
            m.spend(12);
            let mut v = m.read_u8(dip);
            loop {
                m.spend(12);
                v = v.wrapping_add(by);
                if !branch(m, v > S::TIMES_ENDLESS) {
                    break;
                }
            }
            (v, 0, 38)
        } else {
            let by = step(m, up, 0xFF);
            m.spend(66);
            let options = m.read_u8(S::TEXTS + (dip - L::SOFT_DIPS)) & 0xF;
            let mut v = m.read_u8(dip).wrapping_add(by);
            if !branch(m, v & 0x80 == 0) {
                m.spend(8);
                v = options.wrapping_sub(1);
            }
            m.spend(4);
            if !branch(m, v < options) {
                m.spend(4);
                v = 0;
            }
            (v, 0, 40)
        }
    };
    m.write_u8(dip + first, value);
    m.spend(cost);
}

/// Minutes (0 to 29) or seconds; never both zero. Original: `$C19262`.
fn change_time(m: &mut impl Memory, dip: u32, by: u8) {
    m.spend(12);
    let seconds = m.read_u16(S::SECONDS - 1) != 0;
    m.spend(14);
    if !branch(m, seconds) {
        let mut v = m.read_u8(dip);
        loop {
            m.spend(18);
            v = bcd_add(v, by, false).0;
            if !branch(m, v >= 0x30) {
                break;
            }
        }
        m.spend(24);
        m.write_u8(dip, v);
        return;
    }
    let mut v = m.read_u8(dip + 1);
    loop {
        m.spend(10);
        v = bcd_add(v, by, false).0;
        if !branch(m, v != 0) {
            m.spend(14);
            let zero = m.read_u8(dip) == 0;
            if branch(m, zero) {
                continue;
            }
        }
        m.spend(8);
        if !branch(m, v >= 0x60) {
            break;
        }
    }
    m.spend(14);
    m.write_u8(dip + 1, v);
}

// --- Arcade machine settings (`$C19EDC`): two prices (coins and
// games), free play, time to start and demo sound.

/// Original: `$C19EDC`.
pub fn machine(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    fix_blank(m);
    m.spend(96);
    messages(m, &[S::MSG_MACHINE]);
    m.write_u32(S::ITEM, 0);
    m.write_u8(S::SIDE, 2);
    for line in 0..5 {
        m.spend(JSR + 46);
        // Original: `$C1A21E`.
        match line {
            0 | 1 => rate(m, line),
            2 => free_play(m),
            3 => compulsion(m),
            _ => demo_sound(m),
        }
        m.spend(JSR);
        mess_out(m);
        m.spend(20 + 12 + 16);
        m.write_u16(S::ITEM, line + 1);
        branch(m, line < 4);
    }
    m.spend(28);
    m.write_u32(S::ITEM, 0);
    m.write_u8(S::SIDE, 0);
    machine_cursor(m)
}

/// Original: `$C19F22`.
fn machine_cursor(m: &mut impl Memory) -> Flow {
    m.spend(48);
    // Original: `$C1A240`.
    move_cursor(m, (S::ITEM, S::ITEM_NEXT), 80, |n| 0x7068 + 3 * n);
    rate(m, 0);
    rate(m, 1);
    Flow::Goto(S::MACHINE_LOOP)
}

/// Original: `$C19F2E`.
pub fn machine_loop(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(L::WAIT_VBLANK, S::MACHINE_INPUT)
}

/// Original: `$C19F32`.
pub fn machine_input(m: &mut impl Machine) -> Flow {
    m.spend(20);
    let keys = pressed(m);
    if !branch(m, keys & T::KEY_C == 0) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(8);
    let line = m.read_u16(S::ITEM);
    if branch(m, keys & T::KEY_VERTICAL == 0) {
        m.spend(70);
        match line {
            0 | 1 => change_rate(m, line, keys),
            2 => toggle(m, keys, B::FREE_PLAY_A, free_play),
            3 => change_compulsion(m),
            _ => toggle(m, keys, L::DEMO_SOUND_OFF, demo_sound),
        }
        return Flow::Goto(S::MACHINE_LOOP);
    }
    let by = step(m, keys & T::KEY_DOWN != 0, 0xFF) as i8;
    m.spend(20);
    let to = line.wrapping_add(by as u16);
    if branch(m, to >= 5) {
        return Flow::Goto(S::MACHINE_LOOP);
    }
    m.spend(22);
    m.write_u16(S::ITEM_NEXT, to);
    machine_cursor(m)
}

/// Original: `$C19FF2` y `$C19FE6`.
fn rate(m: &mut impl Memory, line: u16) {
    m.spend([24, 34][usize::from(line)] + 132 + RTS);
    let mut o = open(m);
    o.l(m, 0);
    let row = 0x7008 + 3 * line;
    let side = m.read_u8(S::SIDE);
    let here = m.read_u16(S::ITEM) == line;
    for (k, (number, plural)) in [(0x1E0, 0x280), (0x2C0, 0x3A0)].into_iter().enumerate() {
        // Original: `$C1A02E`.
        m.spend(40);
        o.at(m, row + number, T::TEXT);
        if !branch(m, usize::from(side) != k) {
            m.spend(12);
            if !branch(m, !here) {
                m.spend(12);
                o.mark(m);
            }
        }
        m.spend(76);
        let v = m.read_u8(B::COIN_RATE + 2 * u32::from(line) + k as u32).wrapping_add(b'0');
        o.b(m, v);
        o.b(m, 0xFF);
        o.at(m, row + plural, T::TEXT);
        o.b(m, b'S');
        if !branch(m, v != b'1') {
            m.spend(12);
            o.patch(m, 1, b' ');
        }
        m.spend(24);
        o.b(m, 0xFF);
    }
    o.w(m, 0);
    close(m, o);
}

/// Original: `$C19F86`.
fn change_rate(m: &mut impl Memory, line: u16, keys: u8) {
    m.spend(20);
    let change = repeated(m) & T::KEYS_AB;
    if !branch(m, change != 0) {
        m.spend(20);
        if branch(m, keys & T::KEY_SIDES == 0) {
            m.spend(RTS);
            return;
        }
        m.spend(26);
        bump_bit(m, S::SIDE);
    } else {
        m.write_u8(B::SRAM_UNLOCK, 0);
        m.spend(16);
        let by = step(m, change & T::KEY_A != 0, 0xFF);
        m.spend(56);
        let mut at = B::COIN_RATE + 2 * u32::from(line);
        let second = m.read_u8(S::SIDE) & 1 != 0;
        if !branch(m, !second) {
            m.spend(8);
            at += 1;
        }
        m.spend(12);
        let mut v = m.read_u8(at).wrapping_add(by);
        if !branch(m, v != 0) {
            m.spend(4);
            v = 9;
        }
        m.spend(8);
        if !branch(m, v < 10) {
            m.spend(4);
            v = 1;
        }
        m.spend(8);
        m.write_u8(at, v);
    }
    m.spend(12);
    branch(m, line == 0);
    rate(m, line);
}

/// Changes a yes/no setting and prints it. Original: `$C1A07A` y `$C1A1A2`.
fn toggle<M: Memory>(m: &mut M, keys: u8, at: u32, draw: impl Fn(&mut M)) {
    m.spend(20);
    if branch(m, keys & T::KEYS_AB == 0) {
        m.spend(RTS);
        return;
    }
    m.write_u8(B::SRAM_UNLOCK, 0);
    m.spend(28);
    let on = m.read_u8(at) != 0;
    branch(m, !on);
    m.spend(if on { 14 } else { 4 } + 12);
    m.write_u8(at, u8::from(!on));
    draw(m);
}

fn yes_no(m: &mut impl Memory, at: u32, msgs: [u32; 2]) {
    m.spend(56);
    let on = m.read_u8(at) != 0;
    if !branch(m, !on) {
        m.spend(16);
    }
    m.spend(40 + RTS);
    messages(m, &[msgs[usize::from(on)]]);
}

/// Original: `$C1A09C`.
fn free_play(m: &mut impl Memory) {
    yes_no(m, B::FREE_PLAY_A, S::MSG_FREE_PLAY);
}

/// Original: `$C1A1C4`.
fn demo_sound(m: &mut impl Memory) {
    yes_no(m, L::DEMO_SOUND_OFF, S::MSG_DEMO_SOUND);
}

/// Seconds given to start (0 = unlimited). Original: `$C1A13A`.
fn compulsion(m: &mut impl Memory) {
    m.spend(40 + 28 + RTS);
    let mut o = open(m);
    let off = m.read_u8(B::FREE_PLAY_B) != 0;
    if branch(m, off) {
        m.spend(12);
        o.l(m, S::MSG_NO_COMPULSION);
    } else {
        m.spend(146);
        o.l(m, 0);
        o.at(m, 0x7391, T::TEXT);
        let v = m.read_u8(B::COMPULSION_RESET);
        let digits = hex(m, v);
        o.text(m, &digits);
        o.text(m, b" sec \xFF");
        o.w(m, 0);
    }
    close(m, o);
}

/// Original: `$C1A0F6`.
fn change_compulsion(m: &mut impl Memory) {
    m.spend(20);
    let keys = repeated(m) & T::KEYS_AB;
    if branch(m, keys == 0) {
        m.spend(RTS);
        return;
    }
    m.write_u8(B::SRAM_UNLOCK, 0);
    m.spend(16);
    let by = step(m, keys & T::KEY_A != 0, 0x99);
    m.spend(12);
    let mut v = m.read_u8(B::COMPULSION_RESET);
    loop {
        m.spend(18);
        v = bcd_add(v, by, false).0;
        if !branch(m, v >= 0x60) {
            break;
        }
    }
    m.spend(40);
    m.write_u8(B::COMPULSION_RESET, v);
    m.write_u8(B::COMPULSION_RESET + 1, B::SECOND_FRAMES);
    m.write_u8(B::FREE_PLAY_B, 0);
    if !branch(m, v != 0) {
        m.spend(12);
        m.write_u8(B::FREE_PLAY_B, 1);
    }
    compulsion(m);
}

//! BIOS memory card: format, find, load, save and delete games, read their
//! titles and the user name; and the error screens, with the menu to delete a
//! game when there is no room for another.
//!
//! A formatted card has a header, a directory (game, save number and first
//! block), a table of linked blocks with its copy and checksums, and the data.
//! There are three wirings: the normal 8-bit one and two 16-bit ones
//! ([`Wiring`]). Ours is always the first; only a corrupt header can ask for
//! the others.
//!
//! Not ported: formatting a 16-bit card and the header of cards with ROM
//! (`SNK ROM`). An 8-bit one reads `$FF` in the high byte, so the original does
//! not get there either.
//!
//! One difference from the original, with a corrupt header: see [`misplaced`].
//!
//! The answer goes to `CARD_ANSWER`. The base of the card is in `a6`, as in the
//! original, which does not restore it.
//!
//! Original: `$C12346`-`$C13E72` of the `asia-s3` BIOS, not decompiled.

use super::bios::{card_locks, mess_out};
use super::bios_boot::{call, count_down, low, DBRA_END};
use super::bios_main::{fix_blank, push32, queue_message};
use crate::cycles::{branch, dbra, dbra_step, BRA, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JSR, RTS};
use crate::layout::{bios_boot as K, bios_card as C, bios_code as B, bios_main as L, bios_ram as R, hw};
use crate::mem::{Flow, Machine, Memory};

/// How the card is wired (`WIRING`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wiring {
    /// 8 bits: one datum in the low byte of each word.
    Byte,
    /// 16 bits: two data per word.
    Word,
    /// 16 bits, every other word.
    Strided,
}
use Wiring::{Byte, Strided, Word};

impl Wiring {
    fn read(m: &mut impl Memory) -> Self {
        match m.read_u8(C::WIRING + 1) {
            0 => Byte,
            v if v & 0x80 != 0 => Strided,
            _ => Word,
        }
    }
    /// Picks a value (nearly always a cost) by wiring.
    fn pick<T>(self, byte: T, word: T, strided: T) -> T {
        match self {
            Byte => byte,
            Word => word,
            Strided => strided,
        }
    }
    /// Bytes per directory entry.
    fn entry(self) -> u32 {
        self.pick(8, 4, 8)
    }
    /// Offset of the first block in the entry.
    fn block(self) -> u32 {
        self.pick(6, 2, 4)
    }
    /// Step from one datum to the next.
    fn step(self) -> u32 {
        self.pick(2, 2, 4)
    }
}

fn answer(m: &mut impl Memory, v: u8) {
    m.write_u8(B::CARD_ANSWER, v);
}

/// `move.b #v,CARD_ANSWER` / `rts`.
fn fail(m: &mut impl Memory, v: u8) {
    m.spend(28);
    answer(m, v);
}

fn watchdog(m: &mut impl Memory) {
    m.write_u8(hw::WATCHDOG, 0);
}

/// `dbra` branching back: `again` = another iteration.
fn turn(m: &mut impl Memory, again: bool) -> bool {
    m.spend(if again { BRA } else { DBRA_END });
    again
}

/// Enables writing. Original: `$C13E58`.
fn unlock(m: &mut impl Memory) {
    for reg in C::UNLOCK {
        m.write_u8(reg, 0);
        m.spend(16);
    }
    m.spend(RTS);
}

/// Sets the low eight bits of a word.
fn set_low(m: &mut impl Memory, a: u32, v: u8) {
    let w = m.read_u16(a);
    m.write_u16(a, (w & 0xFF00) | u16::from(v));
}

fn set_high(m: &mut impl Memory, a: u32, v: u8) {
    let w = m.read_u16(a);
    m.write_u16(a, (w & 0xFF) | (u16::from(v) << 8));
}

/// Is the write-protect tab on? Leaves the error answer.
fn protected(m: &mut impl Memory) -> bool {
    let on = m.read_u8(B::STATUS_B) & C::PROTECTED != 0;
    m.spend(24);
    if !branch(m, !on) {
        fail(m, C::CANNOT);
    }
    on
}

// --- Start and end of a command.

/// Original: `$C12346`.
pub fn body(m: &mut impl Machine) -> Flow {
    answer(m, 0);
    m.spend(36);
    m.write_u8(C::REGSEL, 0);
    m.spend(16);
    m.write_u8(C::BANK, 0);
    m.spend(16 + 48);
    let mut r = m.regs();
    r.a[6] = C::BASE;
    m.set_regs(r);
    let command = u32::from(m.read_u8(K::CARD_COMMAND));
    Flow::Goto(m.read_u32(C::COMMANDS + command * 4))
}

/// Closes the card when the command returns. Original: `$C1238C`.
pub fn done(m: &mut impl Machine) {
    m.spend(JSR);
    card_locks(m);
    m.spend(RTS);
}

// --- Header.

/// Checks the header and works out where each table is. Returns the base, or
/// `None` if the card is not formatted. Original: `$C13978`.
fn open(m: &mut impl Memory) -> Option<u32> {
    let base = C::BASE;
    // The `SNK ROM` mark fails on the first word: the high byte is `$FF`.
    m.spend(28 + 12 + BT);
    watchdog(m);
    m.spend(52);
    for k in 0..8 {
        m.spend(24);
        let want = m.read_u8(C::SIGNATURE + k);
        let differs = m.read_u16(base + C::HDR_SIGNATURE + k * 4) as u8 != want;
        if branch(m, differs) {
            fail(m, C::UNFORMATTED);
            return None;
        }
        turn(m, k < 7);
    }
    m.spend(32);
    let version = m.read_u16(base + C::VERSION) as u8;
    m.write_u8(C::HDR_VERSION, version);
    if branch(m, version >= C::VERSION_LIMIT) {
        fail(m, C::CANNOT);
        return None;
    }
    m.spend(16);
    let strided = m.read_u16(base + C::STRIDED) as u8 != 0;
    let hi = m.read_u16(base + C::SIZE_HI);
    if branch(m, strided) {
        m.spend(50);
        m.write_u16(C::CARD_LEN, hi);
        m.write_u16(C::WIRING, 0x80);
        layout(m, base, hi);
        return Some(base);
    }
    m.spend(94);
    let size = (hi << 8) | (m.read_u16(base + C::SIZE_LO) & 0xFF);
    m.write_u16(C::CARD_LEN, size);
    let wide = m.read_u16(base + C::WIDE) & 0xFF;
    m.write_u16(C::WIRING, wide);
    if branch(m, wide == 0) {
        layout(m, base, size);
    } else {
        m.spend(BRA);
        layout_wide(m, base, size);
    }
    Some(base)
}

/// Where each table is, by size. Original: `$C13D02`.
fn layout(m: &mut impl Memory, base: u32, size: u16) {
    m.spend(184);
    set_layout(m, base, C::LAYOUTS + u32::from((size >> 8) & 0xFFF0));
}

/// The same with two data per word. Original: `$C13DBA`.
fn layout_wide(m: &mut impl Memory, base: u32, size: u16) {
    m.spend(56 + 184 - 48);
    set_layout(m, base, C::LAYOUTS_WIDE + u32::from((size >> 7) & 0xFFF0));
}

/// Original: `$C13D0C`.
fn set_layout(m: &mut impl Memory, base: u32, row: u32) {
    let dir = base.wrapping_add(m.read_u32(row));
    m.write_u32(C::DIR, dir);
    let last = m.read_u16(row + 4);
    m.write_u16(C::DIR_LAST, last);
    let table = dir.wrapping_add(m.read_u32(row + 6));
    m.write_u32(C::TABLE, table);
    let len = m.read_u16(row + 10);
    m.write_u16(C::TABLE_LEN, len);
    let data = table.wrapping_add(m.read_u32(row + 12));
    m.write_u32(C::DATA, data);
}

// --- Block table: checksums and copy.

/// Words in a table (as counted by the original's `dbra`).
fn table_words(m: &mut impl Memory) -> u32 {
    u32::from((m.read_u16(C::TABLE_LEN) >> 1).wrapping_sub(1)) + 1
}

fn add_word(sum: u8, v: u16, w: Wiring) -> u8 {
    let s = sum.wrapping_add(v as u8);
    if w == Byte {
        s
    } else {
        s.wrapping_add((v >> 8) as u8)
    }
}

/// Adds up a table and leaves `at` after it. Original: `$C137CC`, `$C13884` y
/// `$C13958`.
fn sum(m: &mut impl Memory, at: &mut u32, w: Wiring) -> u8 {
    let n = table_words(m);
    watchdog(m);
    m.spend(44 + n * w.pick(12, 38, 46) + dbra(n) + RTS);
    let mut s = 0;
    for _ in 0..n {
        let v = m.read_u16(*at);
        s = add_word(s, v, w);
        *at += w.step();
    }
    s
}

/// Checks both tables; if only one fails, rebuilds it from the other. With both
/// wrong the card is corrupt (`false`). Original: `$C13726`.
fn check_tables(m: &mut impl Memory, base: u32, w: Wiring) -> bool {
    m.spend(12);
    if !branch(m, w == Strided) {
        branch(m, w == Word);
    }
    let mut at = m.read_u32(C::TABLE);
    if misplaced(m, at) {
        return false;
    }
    let mut bad = 0;
    m.spend(4 + 16 + JSR);
    let s = sum(m, &mut at, w);
    m.spend(w.pick(16, 16, 38));
    let want = if w == Strided { m.read_u16(base + C::SUM_COPY) >> 8 } else { m.read_u16(base + C::SUM) };
    if !branch(m, want as u8 == s) {
        m.spend(4);
        bad = 1;
    }
    m.spend(JSR);
    let s = sum(m, &mut at, w);
    m.spend(16);
    let want = m.read_u16(base + C::SUM_COPY);
    if !branch(m, want as u8 == s) {
        m.spend(4);
        bad += 2;
    }
    m.spend(4);
    if branch(m, bad == 0) {
        m.spend(RTS);
        return true;
    }
    m.spend(8);
    if branch(m, bad == 2) {
        write_copy(m, base, w);
        return true;
    }
    if branch(m, bad < 2) {
        restore_table(m, base, w);
        return true;
    }
    m.spend(12 + RTS);
    answer(m, C::DAMAGED);
    false
}

/// Copies the table to its copy and stores the checksums. Original: `$C1376C`,
/// `$C13820` y `$C138DE`.
fn write_copy(m: &mut impl Memory, base: u32, w: Wiring) {
    watchdog(m);
    m.spend(16 + JSR);
    unlock(m);
    m.spend(64);
    let from = m.read_u32(C::TABLE);
    // With `Strided` they overlap: the copy goes word by word, in order.
    let to = from + u32::from(m.read_u16(C::TABLE_LEN));
    let n = table_words(m);
    m.spend(n * w.pick(20, 46, 62) + dbra(n) + w.pick(40, 40, 70));
    let mut s = 0;
    for k in 0..n {
        let v = m.read_u16(from + k * w.step());
        m.write_u16(to + k * w.step(), v);
        s = add_word(s, v, w);
    }
    let v = u16::from(s) * if w == Strided { 0x101 } else { 1 };
    m.write_u16(base + C::SUM, v);
    m.write_u16(base + C::SUM_COPY, v);
}

/// Restores the table from its copy (which also undoes a half-finished save).
/// Original: `$C137A0`, `$C13858` y `$C13920`.
fn restore_table(m: &mut impl Memory, base: u32, w: Wiring) {
    watchdog(m);
    m.spend(16 + JSR);
    unlock(m);
    m.spend(60);
    let to = m.read_u32(C::TABLE);
    let from = to + u32::from(m.read_u16(C::TABLE_LEN));
    let n = table_words(m);
    m.spend(n * w.pick(12, 12, 28) + dbra(n) + w.pick(36, 36, 70));
    for k in 0..n {
        let v = m.read_u16(from + k * w.step());
        m.write_u16(to + k * w.step(), v);
    }
    let s = m.read_u16(base + C::SUM_COPY);
    if w == Strided {
        m.write_u16(base + C::SUM_COPY, (s << 8) | (s & 0xFF));
    } else {
        m.write_u16(base + C::SUM, s);
    }
}

// --- Bloques.

/// Address of a block's data. Original: `$C13616`, `$C1363C` y `$C13664`.
fn block_data(m: &mut impl Memory, base: u32, block: u16, w: Wiring) -> u32 {
    m.spend(w.pick(60, 58, 60));
    base + (u32::from(block & 0xFF) << w.pick(7, 6, 7))
}

/// Where the block is in the table, and whether it is the low byte of the word
/// (always with 8 bits).
fn slot(table: u32, block: u16, w: Wiring) -> (u32, bool) {
    let b = u32::from(block);
    let odd = b & 1 != 0;
    match w {
        Byte => (table + b * 2, true),
        Word => (table + (b & !1), odd),
        // The original does not clear bit 0: each block uses its own word.
        Strided => (table + b * 2, odd),
    }
}

/// Block that follows another, and its data. Original: `$C1360C`, `$C13626` y
/// `$C1364C`.
fn next_block(m: &mut impl Memory, base: u32, table: u32, block: u16, w: Wiring) -> (u16, u32) {
    let (at, odd) = slot(table, block & 0xFF, w);
    m.spend(w.pick(26, 16, 20));
    let v = m.read_u16(at);
    let next = if w == Byte {
        v
    } else if branch(m, odd) {
        m.spend(14);
        v
    } else {
        m.spend(46);
        v >> 8
    };
    let data = block_data(m, base, next, w);
    (next, data)
}

/// Frees a chain of blocks. Original: `$C134CA`, `$C134E4` y `$C1351E`.
fn free_chain(m: &mut impl Memory, table: u32, mut block: u16, w: Wiring) {
    loop {
        let (at, odd) = slot(table, block & 0xFF, w);
        if w == Byte {
            m.spend(52);
            block = m.read_u16(at);
            m.write_u16(at, 0);
        } else {
            m.spend(w.pick(0, 16, 20));
            let v = m.read_u16(at);
            if branch(m, odd) {
                m.spend(48);
                m.write_u16(at, v & 0xFF00);
                block = v;
            } else {
                m.spend(74);
                m.write_u16(at, v & 0xFF);
                block = v >> 8;
            }
        }
        if !branch(m, block as u8 >= C::BLOCK_FIRST) {
            break;
        }
    }
    m.spend(RTS);
}

/// First free block. Looks at as many as saves fit. Original: `$C1355A`,
/// `$C1357A` y `$C135AA`.
fn free_block(m: &mut impl Memory, table: u32, w: Wiring) -> Option<u16> {
    m.spend(20);
    let last = m.read_u16(C::DIR_LAST);
    let mut block = 0;
    let mut v = 0;
    let found = loop {
        let (at, odd) = slot(table, block, w);
        let free = if w == Byte || !odd {
            watchdog(m);
            m.spend(w.pick(34, 56, 68));
            v = m.read_u16(at);
            if w == Byte { v as u8 == 0 } else { v >> 8 == 0 }
        } else {
            m.spend(4);
            v as u8 == 0
        };
        if branch(m, free) {
            break Some(block);
        }
        m.spend(4);
        block = u16::wrapping_add(block, 1);
        if !turn(m, block <= last && block != 0) {
            break None;
        }
    };
    m.spend(20);
    found
}

// --- Directory.

/// First free entry. Original: `$C135DE`, `$C135EC` and `$C135FC`.
fn free_entry(m: &mut impl Memory, w: Wiring) -> Option<u32> {
    let mut at = m.read_u32(C::DIR);
    let mut left = m.read_u16(C::DIR_LAST);
    let found = loop {
        m.spend(w.pick(12, 34, 34));
        let kind = entry_kind(m, at, w);
        if branch(m, kind == C::FREE) {
            break Some(at);
        }
        m.spend(8);
        at += w.entry();
        left = left.wrapping_sub(1);
        if !turn(m, left != 0xFFFF) {
            break None;
        }
    };
    m.spend(RTS);
    found
}

/// Save number of the entry (`FREE` = free).
fn entry_kind(m: &mut impl Memory, at: u32, w: Wiring) -> u8 {
    let v = m.read_u16(at);
    if w == Byte { v as u8 } else { (v >> 8) as u8 }
}

/// First byte of the game number.
fn entry_game(m: &mut impl Memory, at: u32, w: Wiring) -> u8 {
    m.read_u16(at + w.pick(2, 0, 0)) as u8
}

/// Second byte, which on 16-bit cards shares a word with the block.
fn entry_game2(m: &mut impl Memory, at: u32, w: Wiring) -> u8 {
    if w == Byte {
        m.read_u16(at + 4) as u8
    } else {
        (m.read_u16(at + w.block()) >> 8) as u8
    }
}

/// Does it belong to the requested game? Counts up to the branch that decides
/// it.
fn same_game(m: &mut impl Memory, at: u32, w: Wiring) -> bool {
    m.spend(w.pick(24, 20, 20));
    let differs = entry_game(m, at, w) != m.read_u8(C::GAME);
    if branch(m, differs) {
        return false;
    }
    m.spend(w.pick(24, 46, 46));
    let differs = entry_game2(m, at, w) != m.read_u8(C::GAME + 1);
    !branch(m, differs)
}

/// Finds the requested save (game and number). Original: `$C13674` y `$C136EE`.
fn find_entry(m: &mut impl Memory, w: Wiring) -> Option<u32> {
    if w == Strided {
        m.spend(32);
    } else {
        m.spend(16);
        branch(m, w == Word);
        m.spend(28);
    }
    let mut at = m.read_u32(C::DIR);
    let mut left = m.read_u16(C::DIR_LAST);
    loop {
        if w == Byte {
            watchdog(m);
        }
        m.spend(w.pick(32, 38, 38));
        let kind = entry_kind(m, at, w);
        if !branch(m, kind == C::FREE) && same_game(m, at, w) {
            m.spend(12);
            let same = kind == m.read_u8(C::OPTION);
            if branch(m, same) {
                m.spend(RTS);
                return Some(at);
            }
        }
        m.spend(8);
        at += w.entry();
        left = left.wrapping_sub(1);
        if !turn(m, left != 0xFFFF) {
            m.spend(4 + RTS);
            return None;
        }
    }
}

/// With a corrupt size in the header, the original takes the addresses from
/// outside its table. If they are odd, the 68000 raises an address error and
/// the fault screen appears. Here (the only difference from the original) the
/// answer is that the card is corrupt.
fn misplaced(m: &mut impl Memory, table: u32) -> bool {
    let odd = table & 1 != 0;
    if odd {
        answer(m, C::DAMAGED);
    }
    odd
}

/// Checks header and tables, as nearly every command starts.
fn open_checked(m: &mut impl Memory) -> Option<(u32, Wiring)> {
    m.spend(JSR);
    let base = open(m);
    m.spend(12);
    if !branch(m, base.is_some()) {
        m.spend(RTS);
        return None;
    }
    let base = base?;
    let w = Wiring::read(m);
    m.spend(JSR);
    let good = check_tables(m, base, w);
    m.spend(12);
    if branch(m, !good) {
        m.spend(RTS);
        return None;
    }
    let dir = m.read_u32(C::DIR);
    if misplaced(m, dir) {
        return None;
    }
    Some((base, w))
}

fn limit_option(m: &mut impl Memory) {
    let v = m.read_u8(C::OPTION);
    m.write_u8(C::OPTION, v & 0xF);
}

// --- Commands.

/// Command 1: which saves a game has (one bit per number). Original: `$C12D04`.
pub fn find(m: &mut impl Memory) {
    m.spend(12 + JSR);
    m.write_u16(C::OPTION, 0);
    let base = open(m);
    m.spend(12);
    if !branch(m, base.is_some()) {
        m.spend(RTS);
        return;
    }
    let w = Wiring::read(m);
    m.spend(44);
    if !branch(m, w == Strided) {
        branch(m, w == Word);
    }
    let mut at = m.read_u32(C::DIR);
    if misplaced(m, at) {
        return;
    }
    let mut left = m.read_u16(C::DIR_LAST);
    let mut set = 0u16;
    loop {
        watchdog(m);
        m.spend(w.pick(32, 54, 54));
        let kind = entry_kind(m, at, w);
        if !branch(m, kind == C::FREE) && same_game(m, at, w) {
            m.spend(16);
            set |= 1 << (kind & 0xF);
        }
        m.spend(8);
        at += w.entry();
        left = left.wrapping_sub(1);
        if !turn(m, left != 0xFFFF) {
            break;
        }
    }
    m.spend(28);
    m.write_u16(C::OPTION, set);
}

/// Command 2: loads a save. Original: `$C12DCC`.
pub fn read(m: &mut impl Memory) {
    let Some((base, w)) = open_checked(m) else { return };
    m.spend(28);
    limit_option(m);
    branch(m, w == Strided);
    m.spend(JSR);
    let entry = find_entry(m, w);
    m.spend(4);
    if !branch(m, entry.is_some()) {
        return fail(m, C::NO_DATA);
    }
    let Some(entry) = entry else { return };
    if w == Strided {
        m.spend(76);
    } else {
        m.spend(56);
        branch(m, w == Word);
        m.spend(32);
    }
    let mut to = m.read_u32(K::CARD_BUFFER);
    let mut left = m.read_u16(K::CARD_SIZE);
    let table = m.read_u32(C::TABLE);
    let mut block = m.read_u16(entry + w.block());
    let mut from = block_data(m, base, block, w);
    'read: loop {
        let words = w.pick(64, 32, 32);
        for k in 0..words {
            m.spend(w.pick(20, 46, 54));
            let v = m.read_u16(from);
            from += w.step();
            let bytes = if w == Byte { [v as u8, 0] } else { v.to_be_bytes() };
            for (i, b) in bytes.into_iter().take(w.pick(1, 2, 2)).enumerate() {
                if i == 1 {
                    m.spend(12);
                }
                m.write_u8(to, b);
                to = to.wrapping_add(1);
                left = left.wrapping_sub(1);
                if branch(m, left == 0) {
                    break 'read;
                }
            }
            turn(m, k + 1 < words);
        }
        m.spend(24);
        (block, from) = next_block(m, base, table, block, w);
        if branch(m, (block as u8) < C::BLOCK_FIRST) {
            break;
        }
        watchdog(m);
        m.spend(30);
    }
    m.spend(32);
    m.write_u32(K::CARD_BUFFER, to);
}

/// Marks a block as the last in the chain; with 16 bits, the branch that picks
/// the byte goes here.
fn mark_last(m: &mut impl Memory, table: u32, block: u16, w: Wiring) {
    let (at, odd) = slot(table, block, w);
    if w == Byte {
        m.write_u16(at, C::BLOCK_LAST);
    } else if branch(m, odd) {
        set_low(m, at, C::BLOCK_LAST as u8);
    } else {
        set_high(m, at, C::BLOCK_LAST as u8);
    }
}

/// Links `next` after `block`.
fn link(m: &mut impl Memory, table: u32, block: u16, next: u16, w: Wiring) {
    let (at, odd) = slot(table, block, w);
    if w == Byte {
        m.write_u16(at, next);
    } else if odd {
        set_low(m, at, next as u8);
    } else {
        set_high(m, at, next as u8);
    }
}

/// Command 3: stores a save, over any with the same number. If it does not fit,
/// leaves the card as it was. Original: `$C12EDC`.
pub fn save(m: &mut impl Memory) {
    if protected(m) {
        return;
    }
    let Some((base, w)) = open_checked(m) else { return };
    limit_option(m);
    m.spend(16 + JSR);
    unlock(m);
    m.spend(56);
    if !branch(m, w == Strided) {
        branch(m, w == Word);
    }
    let table = m.read_u32(C::TABLE);
    m.spend(20);
    let entry = free_entry(m, w);
    // The branch is reversed only with 8 bits.
    branch(m, entry.is_some() == (w == Byte));
    let Some(entry) = entry else { return fail(m, C::CARD_FULL) };
    m.spend(JSR);
    let block = free_block(m, table, w);
    m.spend(4);
    branch(m, block.is_none());
    let Some(mut block) = block else { return fail(m, C::CARD_FULL) };
    m.spend(w.pick(86, 40, 44));
    if w == Byte {
        m.write_u16(entry + w.block(), block);
    } else {
        set_low(m, entry + w.block(), block as u8);
    }
    mark_last(m, table, block, w);
    if w != Byte {
        let odd = block & 1 != 0;
        m.spend(if odd { 32 } else { 54 } + w.pick(0, 60, 68));
    }
    let mut to = block_data(m, base, block, w);
    let mut from = m.read_u32(K::CARD_BUFFER);
    let mut left = m.read_u16(K::CARD_SIZE);
    if w != Byte {
        left = left.wrapping_add(1) >> 1;
    }
    'save: loop {
        let words = w.pick(64, 32, 32);
        for k in 0..words {
            m.spend(w.pick(20, 16, 24));
            let v = if w == Byte { u16::from(m.read_u8(from)) } else { m.read_u16(from) };
            from = from.wrapping_add(w.pick(1, 2, 2));
            m.write_u16(to, v);
            to += w.step();
            left = left.wrapping_sub(1);
            if branch(m, left == 0) {
                break 'save;
            }
            turn(m, k + 1 < words);
        }
        m.spend(JSR);
        let next = free_block(m, table, w);
        m.spend(4);
        if !branch(m, next.is_some()) {
            m.spend(JSR);
            restore_table(m, base, w);
            m.spend(BRA);
            return fail(m, C::CARD_FULL);
        }
        let Some(next) = next else { return };
        m.spend(w.pick(60, 8, 16));
        mark_last(m, table, next, w);
        link(m, table, block, next, w);
        if w != Byte {
            // The path depends on whether each block is even or odd.
            let odd = block & 1 != 0;
            if next & 1 == 0 {
                m.spend(52);
                branch(m, odd);
            } else {
                m.spend(40);
                branch(m, !odd);
            }
            m.spend(if odd { w.pick(0, 32, 44) } else { w.pick(0, 68, 66) } + w.pick(0, 20, 28));
        }
        block = next;
        to = block_data(m, base, block, w);
        watchdog(m);
        m.spend(30);
    }
    m.spend(20);
    let old = find_entry(m, w);
    m.spend(4);
    branch(m, old.is_some());
    if let Some(old) = old {
        // There was one with that number: it keeps the new blocks.
        m.spend(w.pick(58, 78, 78));
        let chain = m.read_u16(old + w.block());
        free_chain(m, table, chain, w);
        let new = m.read_u16(entry + w.block());
        if w == Byte {
            m.write_u16(old + w.block(), new);
        } else {
            set_low(m, old + w.block(), new as u8);
        }
    } else {
        m.spend(w.pick(78, 126, 126));
        let (game, game2) = (m.read_u8(C::GAME), m.read_u8(C::GAME + 1));
        let number = m.read_u8(C::OPTION);
        if w == Byte {
            m.write_u16(entry + 2, u16::from(game));
            m.write_u16(entry + 4, u16::from(game2));
            m.write_u16(entry, u16::from(number));
        } else {
            m.write_u16(entry, u16::from_be_bytes([number, game]));
            set_high(m, entry + w.block(), game2);
        }
    }
    write_copy(m, base, w);
}

/// Command 4: deletes a save. Original: `$C131F2`.
pub fn delete(m: &mut impl Memory) {
    if protected(m) {
        return;
    }
    let Some((base, w)) = open_checked(m) else { return };
    m.spend(12);
    branch(m, w == Strided);
    m.spend(JSR);
    let entry = find_entry(m, w);
    m.spend(4);
    branch(m, entry.is_some());
    let Some(entry) = entry else { return fail(m, C::NO_DATA) };
    m.spend(JSR);
    unlock(m);
    if w == Strided {
        m.spend(62);
    } else {
        m.spend(28);
        branch(m, w == Word);
        m.spend(46);
    }
    let table = m.read_u32(C::TABLE);
    m.write_u16(entry, if w == Byte { u16::from(C::FREE) } else { u16::from(C::FREE) << 8 });
    let chain = m.read_u16(entry + w.block());
    free_chain(m, table, chain, w);
    write_copy(m, base, w);
}

/// Command 5: title (20 letters), game and number of save `CARD_SIZE` in the
/// directory, and moves on to the next. Original: `$C1328A`.
pub fn title(m: &mut impl Memory) {
    let Some((base, w)) = open_checked(m) else { return };
    m.spend(72);
    if !branch(m, w == Strided) {
        branch(m, w == Word);
    }
    let mut to = m.read_u32(K::CARD_BUFFER);
    let mut count = m.read_u16(K::CARD_SIZE).wrapping_add(1);
    let mut at = m.read_u32(C::DIR);
    let mut left = m.read_u16(C::DIR_LAST);
    loop {
        watchdog(m);
        m.spend(w.pick(32, 54, 54));
        let kind = entry_kind(m, at, w);
        if !branch(m, kind == C::FREE) {
            m.spend(4);
            count = count.wrapping_sub(1);
            if branch(m, count == 0) {
                break;
            }
        }
        m.spend(8);
        at += w.entry();
        left = left.wrapping_sub(1);
        if !turn(m, left != 0xFFFF) {
            return fail(m, C::NO_DATA);
        }
    }
    m.spend(48);
    let block = m.read_u16(at + w.block());
    let mut from = block_data(m, base, block, w);
    let words = w.pick(20, 10, 10);
    for k in 0..words {
        let v = m.read_u16(from);
        from += w.step();
        m.spend(w.pick(16, 16, 24));
        // `$FF` would end the message: replaced by 0.
        let [mut hi, mut lo] = v.to_be_bytes();
        if !branch(m, lo != 0xFF) {
            m.spend(4);
            lo = 0;
        }
        if w == Byte {
            m.write_u8(to, lo);
            to = to.wrapping_add(1);
        } else {
            m.spend(12);
            if !branch(m, hi != 0xFF) {
                m.spend(8);
                hi = 0;
            }
            m.write_u16(to, u16::from_be_bytes([hi, lo]));
            to = to.wrapping_add(2);
        }
        m.spend(8);
        turn(m, k + 1 < words);
    }
    m.spend(w.pick(66, 88, 98) + 48);
    let (game, game2) = (entry_game(m, at, w), entry_game2(m, at, w));
    m.write_u8(C::GAME, game);
    m.write_u8(C::GAME + 1, game2);
    let kind = entry_kind(m, at, w);
    m.write_u8(C::OPTION, kind & 0xF);
    let n = m.read_u16(K::CARD_SIZE).wrapping_add(1);
    m.write_u16(K::CARD_SIZE, n);
}

/// Command 6: writes the user name. Original: `$C133E0`.
pub fn set_user(m: &mut impl Memory) {
    m.spend(JSR);
    let base = open(m);
    m.spend(12);
    branch(m, base.is_none());
    let Some(base) = base else { return m.spend(RTS) };
    // Here the error `rts` is the normal exit.
    if protected(m) {
        return;
    }
    let w = Wiring::read(m);
    m.spend(JSR);
    unlock(m);
    m.spend(12);
    let from = m.read_u32(K::CARD_BUFFER);
    if branch(m, w == Strided) {
        m.spend(68 + 8 * 24 + dbra(8) + RTS);
        set_high(m, base + C::HDR_BIOS, 0xFF);
        for k in 0..8 {
            let v = m.read_u16(from + k * 2);
            m.write_u16(base + C::USER_TEXT + k * 4, v);
        }
    } else {
        m.spend(44 + 16 * 16 + dbra(16) + RTS);
        m.write_u16(base + C::USER, 0xFF);
        // The high byte holds what was left from locating the tables; an 8-bit
        // card does not store it.
        let stale = m.read_u32(C::DATA) as u16 & 0xFF00;
        for k in 0..16 {
            let v = m.read_u8(from + k);
            m.write_u16(base + C::USER_TEXT + k * 2, stale | u16::from(v));
        }
    }
}

/// Command 7: reads the user name. Original: `$C13444`.
pub fn get_user(m: &mut impl Memory) {
    m.spend(JSR);
    let base = open(m);
    m.spend(12);
    branch(m, base.is_none());
    let Some(base) = base else { return m.spend(RTS) };
    let strided = Wiring::read(m) == Strided;
    m.spend(12);
    branch(m, strided);
    let to = m.read_u32(K::CARD_BUFFER);
    m.spend(if strided { 36 } else { 44 });
    let set = if strided { m.read_u16(base + C::HDR_BIOS) >> 8 } else { m.read_u16(base + C::USER) & 0xFF };
    if !branch(m, set != 0) {
        return fail(m, C::NO_DATA);
    }
    m.spend(if strided { 20 } else { 4 });
    let n = if strided { 8 } else { 16 };
    for k in 0..n {
        m.spend(16);
        let v = m.read_u16(base + C::USER_TEXT + k * if strided { 4 } else { 2 });
        let [mut hi, mut lo] = v.to_be_bytes();
        if !branch(m, lo != 0xFF) {
            m.spend(4);
            lo = 0;
        }
        if strided {
            m.spend(8);
            if branch(m, hi == 0xFF) {
                hi = 0;
            } else {
                m.spend(8);
            }
            m.spend(16);
            m.write_u16(to + k * 2, u16::from_be_bytes([hi, lo]));
        } else {
            m.spend(8);
            m.write_u8(to + k, lo);
        }
        turn(m, k + 1 < n);
    }
    m.spend(RTS);
}

// --- Command 0: format.

/// First it measures the card. Original: `$C12A46`.
pub fn format(m: &mut impl Machine) -> Flow {
    if protected(m) {
        return Flow::Return;
    }
    m.spend(JSR);
    call(C::PROBE, C::PROBED)
}

fn no_ram(m: &mut impl Machine, cost: u32) -> Flow {
    m.spend(cost);
    set_size(m, 0);
    Flow::Return
}

/// Measured size (`d6`).
fn set_size(m: &mut impl Machine, size: u32) {
    let mut r = m.regs();
    r.d[6] = size;
    m.set_regs(r);
}

/// Measures the card (in steps of 4 KB of addresses, until it repeats) and
/// starts testing its RAM. Original: `$C13A0C`.
pub fn probe(m: &mut impl Machine) -> Flow {
    // The `SNK ROM` mark fails on the first word.
    m.spend(40 + 12 + BT + JSR);
    m.write_u16(C::WIRING, 0);
    unlock(m);
    m.spend(40);
    let base = C::BASE;
    m.write_u16(base, 0xAAAA);
    m.write_u16(base + 4, 0x5555);
    // A 16-bit one would return both bytes.
    m.spend(BN + 8);
    let v = m.read_u16(base);
    if !branch(m, v as u8 == 0xAA) {
        return no_ram(m, RTS);
    }
    m.spend(24);
    m.write_u16(base, 0x55);
    let v = m.read_u16(base);
    if !branch(m, v as u8 == 0x55) {
        return no_ram(m, RTS);
    }
    m.spend(4);
    let mut size = 0u32;
    loop {
        watchdog(m);
        m.spend(28);
        size += 0x1000;
        if branch(m, size == 0x8000) {
            break;
        }
        m.spend(40);
        m.write_u16(base + size, 0xAA);
        m.write_u16(base, 0);
        let v = m.read_u16(base + size);
        if branch(m, v as u8 != 0xAA) {
            break;
        }
        m.spend(24);
        m.write_u16(base + size, 0x55);
        let v = m.read_u16(base + size);
        if !branch(m, v as u8 == 0x55) {
            break;
        }
    }
    m.spend(4 + BN + 28);
    let mut r = m.regs();
    r.d[6] = size;
    r.d[5] = size / 2 - 1;
    r.d[7] = low(r.d[7], r.d[5] as u16);
    r.d[0] = 0x55;
    r.a[0] = base;
    m.set_regs(r);
    Flow::Goto(C::PROBE_FILL[0])
}

/// Fills the card with `$55` (`N` = 0) or `$AA`: one word per call, as the
/// screen keeps running. Original: `$C13AA8` y `$C13AD2`.
pub fn probe_fill<const N: usize>(m: &mut impl Machine) -> Flow {
    watchdog(m);
    let mut r = m.regs();
    m.write_u16(r.a[0], r.d[0] as u16);
    r.a[0] += 2;
    m.spend(24);
    let again = count_down(&mut r.d[7]);
    if !turn(m, again) {
        m.spend(8);
        r.a[0] = r.a[6];
        r.d[7] = low(r.d[7], r.d[5] as u16);
    }
    m.set_regs(r);
    if again { Flow::Wait } else { Flow::Goto(C::PROBE_CHECK[N]) }
}

/// Reads it back. Original: `$C13AB8` y `$C13AE2`.
pub fn probe_check<const N: usize>(m: &mut impl Machine) -> Flow {
    watchdog(m);
    m.spend(28);
    let mut r = m.regs();
    let v = m.read_u16(r.a[0]);
    r.a[0] += 2;
    if branch(m, v as u8 != r.d[0] as u8) {
        return no_ram(m, 20);
    }
    let again = count_down(&mut r.d[7]);
    if !turn(m, again) {
        r.a[0] = r.a[6];
        if N == 0 {
            m.spend(12);
            r.d[0] = (r.d[0] & !0xFF) | 0xAA;
        } else {
            m.spend(24);
            let pairs = ((r.d[5] as u16).wrapping_add(1) >> 1).wrapping_sub(1);
            r.d[5] = low(r.d[5], pairs);
        }
        r.d[7] = low(r.d[7], r.d[5] as u16);
    }
    m.set_regs(r);
    match (again, N) {
        (true, _) => Flow::Wait,
        (false, 0) => Flow::Goto(C::PROBE_FILL[1]),
        _ => Flow::Goto(C::PROBE_ADDR_FILL),
    }
}

/// Writes its address in each pair of words. Original: `$C13AFE`.
pub fn probe_addr_fill(m: &mut impl Machine) -> Flow {
    watchdog(m);
    let mut r = m.regs();
    let at = r.a[0];
    m.write_u16(at, at as u16 >> 8);
    m.write_u16(at + 2, at as u16);
    r.d[0] = low(r.d[0], at as u16 >> 8);
    r.a[0] += 4;
    m.spend(62);
    let again = count_down(&mut r.d[7]);
    if !turn(m, again) {
        m.spend(8);
        r.a[0] = r.a[6];
        r.d[7] = low(r.d[7], r.d[5] as u16);
    }
    m.set_regs(r);
    if again { Flow::Wait } else { Flow::Goto(C::PROBE_ADDR_CHECK) }
}

/// And reads them back. Original: `$C13B16`.
pub fn probe_addr_check(m: &mut impl Machine) -> Flow {
    watchdog(m);
    m.spend(58);
    let mut r = m.regs();
    let at = r.a[0];
    let v = m.read_u16(at);
    if branch(m, v as u8 != (at >> 8) as u8) {
        return no_ram(m, 20);
    }
    m.spend(12);
    let v = m.read_u16(at + 2);
    if branch(m, v as u8 != at as u8) {
        return no_ram(m, 20);
    }
    r.a[0] += 4;
    let again = count_down(&mut r.d[7]);
    m.set_regs(r);
    if turn(m, again) {
        return Flow::Wait;
    }
    m.spend(RTS);
    Flow::Return
}

/// Once measured, writes the header, directory and empty tables. Original:
/// `$C12A5E`.
pub fn probed(m: &mut impl Machine) {
    m.spend(12);
    let size = m.regs().d[6] as u16;
    m.write_u16(C::CARD_LEN, size);
    if branch(m, size == 0) {
        return fail(m, C::CANNOT);
    }
    // The test only accepts 8-bit cards.
    m.spend(12 + BT + JSR);
    let base = C::BASE;
    layout(m, base, size);
    m.spend(12 + 10 * 8 + dbra(10) + 106 + 16 * 8 + dbra(16) + 20 + 8 * 24 + dbra(8) + 36 + BN + 32);
    for k in 0..10 {
        m.write_u16(base + k * 2, 0);
    }
    m.write_u16(base + C::SIZE_HI, size >> 8);
    m.write_u16(base + C::SIZE_LO, size);
    let version = m.read_u16(C::BIOS_VERSION);
    m.write_u16(base + C::HDR_BIOS, version);
    for at in [C::SUM, C::SUM_COPY, C::USER] {
        m.write_u16(base + at, 0);
    }
    for k in 0..16 {
        m.write_u16(base + C::USER_TEXT + k * 2, 0x20);
    }
    for k in 0..8 {
        let v = m.read_u8(C::SIGNATURE + k);
        m.write_u16(base + C::HDR_SIGNATURE + k * 4, u16::from(v));
    }
    let country = m.read_u8(C::BIOS_COUNTRY);
    m.write_u16(base + C::HDR_COUNTRY, u16::from(country));
    let n = u32::from(m.read_u16(C::DIR_LAST)) + 1;
    let dir = m.read_u32(C::DIR);
    m.spend(n * 16 + dbra(n));
    for k in 0..n {
        m.write_u16(dir + k * 8, u16::from(C::FREE));
    }
    watchdog(m);
    m.spend(284);
    // The blocks taken by the header and tables.
    let taken = u32::from((m.read_u32(C::DATA).wrapping_sub(base) as u16) >> 7);
    let table = m.read_u32(C::TABLE);
    let copy = table + u32::from(m.read_u16(C::TABLE_LEN));
    let words = table_words(m);
    for t in [table, copy] {
        m.spend(48 + words * 8 + dbra(words) + 28 + taken * 8 + dbra(taken) + RTS);
        for k in 0..words {
            m.write_u16(t + k * 2, 0);
        }
        for k in 0..taken {
            m.write_u16(t + k * 2, C::BLOCK_SYSTEM);
        }
    }
    let mut at = table;
    for to in [C::SUM, C::SUM_COPY] {
        m.spend(words * 12 + dbra(words) + RTS);
        let mut s = 0;
        for _ in 0..words {
            let v = m.read_u16(at);
            s = add_word(s, v, Byte);
            at += 2;
        }
        m.write_u16(base + to, u16::from(s));
    }
}

// --- Error screens.

/// Picks the screen from the error (`d0`) and the command that raised it.
/// Original: `$C123DC`.
pub fn error_show(m: &mut impl Machine) -> Flow {
    m.spend(50);
    let error = m.regs().d[0] * 8;
    let command = u32::from(m.read_u8(K::CARD_COMMAND) & 7);
    let screen = m.read_u8(C::SCREEN_OF + (error | command));
    if branch(m, screen & 0x80 != 0) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(138);
    m.write_u32(B::MESS_END, B::MESS_QUEUE);
    m.write_u8(B::MESS_BUSY, 0);
    m.write_u8(C::SCREEN_TAKEN, 0);
    push32(m, C::SCREEN_DONE);
    let mode = m.read_u16(R::SYSTEM_MODE);
    m.write_u16(C::SAVED_MODE, mode);
    // Meanwhile the BIOS handles the vblank.
    m.write_u8(R::SYSTEM_MODE, (mode >> 8) as u8 & !R::SYSTEM_MODE_GAME);
    m.set_interrupt_mask(0);
    Flow::Goto(m.read_u32(C::SCREENS + u32::from(screen)))
}

/// Restores the screen and the machine. Original: `$C1242C`.
pub fn screen_done(m: &mut impl Machine) {
    m.spend(JSR);
    card_locks(m);
    m.spend(JSR);
    restore_screen(m);
    m.spend(20 + RTS);
    let mode = m.read_u16(C::SAVED_MODE);
    m.write_u16(R::SYSTEM_MODE, mode);
}

/// Saves the game's fix layer and colours (the first time) and blanks it.
/// Original: `$C12958`.
fn take_screen(m: &mut impl Memory) {
    m.spend(12);
    let taken = m.read_u8(C::SCREEN_TAKEN) != 0;
    if !branch(m, taken) {
        m.write_u8(C::SCREEN_TAKEN, 1);
        m.spend(12 + 12 + 20);
        m.write_u16(hw::VRAM_MOD, 1);
        m.spend(12 + 4);
        m.write_u16(hw::VRAM_ADDR, B::FIX_EDGE.0);
        m.spend(12 + 4);
        for k in 0..0x500 {
            watchdog(m);
            m.spend(16);
            let v = m.read_u16(hw::VRAM_RW);
            m.spend(8);
            m.write_u16(hw::VRAM_RW, v);
            m.write_u16(B::RAM + k * 2, v);
            m.spend(8 + 8 + dbra_step(k, 0x500));
        }
        m.spend(12);
        for (to, (reg, _)) in C::SAVED_COLORS.into_iter().zip(C::COLORS) {
            let v = m.read_u32(reg);
            m.write_u32(to, v);
            m.spend(32);
        }
        for (reg, color) in C::COLORS {
            m.write_u32(reg, color);
            m.spend(20);
        }
    }
    m.spend(JSR);
    fix_blank(m);
    m.spend(RTS);
}

/// Original: `$C129BE`.
fn restore_screen(m: &mut impl Memory) {
    m.spend(12);
    let taken = m.read_u8(C::SCREEN_TAKEN) != 0;
    if !branch(m, !taken) {
        m.write_u32(B::MESS_END, B::MESS_QUEUE);
        m.spend(12 + 16 + 20);
        m.write_u16(hw::VRAM_MOD, 1);
        m.spend(12 + 4);
        m.write_u16(hw::VRAM_ADDR, B::FIX_EDGE.0);
        m.spend(12 + 4);
        for k in 0..0x500 {
            watchdog(m);
            m.spend(16);
            let v = m.read_u16(B::RAM + k * 2);
            m.write_u16(hw::VRAM_RW, v);
            m.spend(12 + dbra_step(k, 0x500));
        }
        for (from, (reg, _)) in C::SAVED_COLORS.into_iter().zip(C::COLORS) {
            let v = m.read_u32(from);
            m.write_u32(reg, v);
            m.spend(32);
        }
        m.spend(12 + 12);
        m.write_u8(C::SCREEN_TAKEN, 0);
    }
    m.spend(RTS);
}

/// A message and "press a button". Original: `$C124D2`.
fn notice(m: &mut impl Machine, msg: u32) -> Flow {
    m.spend(26 + JSR);
    take_screen(m);
    m.spend(100);
    queue_message(m, msg);
    queue_message(m, C::MSG_PUSH_BUTTON);
    m.write_u16(C::TIMEOUT, C::TIMEOUT_FRAMES);
    Flow::Goto(C::NOTICE_WAIT)
}

/// "No data for this game". Original: `$C1243C`.
pub fn no_data(m: &mut impl Machine) -> Flow {
    notice(m, C::MSG_NO_DATA)
}

/// "Card error". Original: `$C12444`.
pub fn damaged(m: &mut impl Machine) -> Flow {
    notice(m, C::MSG_ERROR)
}

/// "Card protected". Original: `$C1244C`.
pub fn write_protected(m: &mut impl Machine) -> Flow {
    notice(m, C::MSG_PROTECTED)
}

/// Original: `$C124F8`.
pub fn notice_wait(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(C::READ_PAD, C::NOTICE_FRAME)
}

/// Time over? No limit on a console.
fn timed_out(m: &mut impl Memory) -> bool {
    m.spend(12);
    let console = m.read_u8(R::MVS_FLAG) == 0;
    if branch(m, console) {
        return false;
    }
    m.spend(12);
    let left = m.read_u16(C::TIMEOUT).wrapping_sub(1);
    m.write_u16(C::TIMEOUT, left);
    left == 0
}

/// Waits for a button or, on arcade machines, 15 seconds. Original: `$C124FC`.
pub fn notice_frame(m: &mut impl Machine) -> Flow {
    m.spend(8);
    let button = m.regs().d[0] & 0xF0 != 0;
    if !branch(m, button) {
        let console = m.read_u8(R::MVS_FLAG) == 0;
        let over = timed_out(m);
        if !console {
            branch(m, !over);
        }
        if !over {
            return Flow::Goto(C::NOTICE_WAIT);
        }
    }
    m.spend(RTS);
    Flow::Return
}

/// Waits for the vblank and reads both pads together. Original: `$C12916`.
pub fn read_pad(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(L::WAIT_VBLANK, C::READ_PAD_VBLANK)
}

/// Leaves in `d0` what was just pressed (low byte) and with repeat (the byte
/// above, in the high word). Original: `$C1291A`.
pub fn read_pad_vblank(m: &mut impl Machine) {
    m.spend(88);
    let mut r = m.regs();
    r.a[5] = B::RAM;
    let mut both = [0u8; 2];
    for (v, field) in both.iter_mut().zip([B::PAD_PRESSED, B::PAD_REPEAT]) {
        *v = m.read_u8(B::PAD[0] + field) | m.read_u8(B::PAD[1] + field);
    }
    let high = |d: u32, v: u8| (d & 0xFF00_FFFF) | u32::from(v) << 16;
    let lowest = |d: u32, v: u8| (d & 0xFFFF_FF00) | u32::from(v);
    // The original's `swap` also moves the bytes it does not touch.
    r.d[0] = lowest(high(r.d[0].rotate_left(16), both[1]), both[0]);
    let mahjong = m.read_u8(B::PAD[0]) == B::PAD_TYPE_MULTI;
    if !branch(m, !mahjong) {
        m.spend(36);
        let mut v = m.read_u8(B::PAD[2] + 1) & 0x7F;
        let last = m.read_u8(B::PAD[2] + 2) & 1 != 0;
        if !branch(m, !last) {
            m.spend(8);
            v |= 0x80;
        }
        m.spend(26);
        v = v.rotate_right(4);
        r.d[0] = lowest(high(r.d[0], v), v).rotate_left(16);
        r.d[1] = lowest(r.d[1], v);
    }
    m.spend(RTS);
    m.set_regs(r);
}

/// Unformatted card: a console asks; an arcade machine just formats it.
/// Original: `$C12510`.
pub fn ask_format(m: &mut impl Machine) -> Flow {
    m.spend(12);
    let arcade = m.read_u8(R::MVS_FLAG) != 0;
    if branch(m, arcade) {
        return do_format(m);
    }
    m.spend(JSR);
    take_screen(m);
    m.spend(68);
    queue_message(m, C::MSG_ASK_FORMAT);
    Flow::Goto(C::ASK_WAIT)
}

/// Original: `$C12532`.
pub fn ask_wait(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(C::READ_PAD, C::ASK_FRAME)
}

/// A = yes, B = no. Original: `$C12536`.
pub fn ask_frame(m: &mut impl Machine) -> Flow {
    m.spend(8);
    let d0 = m.regs().d[0];
    if !branch(m, d0 & 0x20 == 0) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(8);
    if branch(m, d0 & 0x10 == 0) {
        return Flow::Goto(C::ASK_WAIT);
    }
    do_format(m)
}

/// Original: `$C12544`.
fn do_format(m: &mut impl Machine) -> Flow {
    m.spend(48);
    let command = m.read_u8(K::CARD_COMMAND);
    m.write_u8(C::COMMAND_SAVED, command);
    m.write_u8(K::CARD_COMMAND, C::CMD_FORMAT);
    call(B::CARD, C::FORMATTED)
}

/// Once formatted, repeats the command that failed. Original: `$C12554`.
pub fn formatted(m: &mut impl Machine) -> Flow {
    m.spend(12);
    let good = m.read_u8(B::CARD_ANSWER) == 0;
    if !branch(m, good) {
        return notice(m, C::MSG_CANNOT_FORMAT);
    }
    m.spend(36);
    let command = m.read_u8(C::COMMAND_SAVED);
    m.write_u8(K::CARD_COMMAND, command);
    call(B::CARD, C::RETRIED)
}

/// Original: `$C1256C`.
pub fn retried(m: &mut impl Machine) {
    m.spend(RTS);
}

// --- Card full: choosing which save to delete.

/// Sets the save request aside. Original: `$C12610`.
pub fn full(m: &mut impl Machine) -> Flow {
    m.spend(120);
    let command = m.read_u8(K::CARD_COMMAND);
    m.write_u8(C::COMMAND_SAVED, command);
    for (to, from) in [(C::SAVED_GAME, C::GAME), (C::SAVED_OPTION, C::OPTION), (C::SAVED_SIZE, K::CARD_SIZE)] {
        let v = m.read_u16(from);
        m.write_u16(to, v);
    }
    let v = m.read_u32(K::CARD_BUFFER);
    m.write_u32(C::SAVED_BUFFER, v);
    m.write_u16(K::CARD_SIZE, 0);
    Flow::Goto(C::COUNT)
}

/// Asks for the title of save `CARD_SIZE`.
fn ask_title(m: &mut impl Memory, then: u32) -> Flow {
    m.write_u32(K::CARD_BUFFER, C::TITLE);
    m.write_u8(K::CARD_COMMAND, C::CMD_TITLE);
    call(B::CARD, then)
}

/// Counts the saves by asking for titles until there are no more. Original:
/// `$C12632`.
pub fn count(m: &mut impl Machine) -> Flow {
    m.spend(44);
    ask_title(m, C::COUNTED)
}

/// Original: `$C12644`.
pub fn counted(m: &mut impl Machine) -> Flow {
    m.spend(12);
    let more = m.read_u8(B::CARD_ANSWER) == 0;
    if branch(m, more) {
        return Flow::Goto(C::COUNT);
    }
    m.spend(72);
    let last = m.read_u16(K::CARD_SIZE).wrapping_sub(1);
    m.write_u16(C::LAST, last);
    m.write_u16(C::LISTING, 0);
    m.write_u32(C::CURSOR, 0);
    m.write_u16(C::TIMEOUT, C::TIMEOUT_FRAMES);
    page(m)
}

/// Starts listing a page from `LISTING`. Original: `$C12662`.
fn page(m: &mut impl Machine) -> Flow {
    m.spend(12 + JSR);
    m.write_u16(C::ROW, 0);
    take_screen(m);
    m.spend(52);
    queue_message(m, C::MSG_FULL);
    let first = m.read_u16(C::LISTING) == 0;
    if !branch(m, first) {
        m.spend(12);
        queue_message(m, C::MSG_PREVIOUS);
    }
    m.spend(32);
    Flow::Goto(C::LIST)
}

/// Original: `$C1268E`.
pub fn list(m: &mut impl Machine) -> Flow {
    m.spend(64);
    let n = m.read_u16(C::LISTING);
    m.write_u16(K::CARD_SIZE, n);
    ask_title(m, C::LISTED)
}

/// Writes a title and goes on until the page is full. Original: `$C126A6`.
pub fn listed(m: &mut impl Machine) -> Flow {
    m.spend(12);
    let failed = m.read_u8(B::CARD_ANSWER) != 0;
    if branch(m, failed) {
        return cancel(m);
    }
    m.spend(108 + 10 * 12 + dbra(10) + 60);
    let at = m.read_u32(B::MESS_END);
    let row = m.read_u16(C::ROW);
    m.write_u32(at, 0);
    m.write_u16(at + 4, 3);
    m.write_u16(at + 6, C::TITLE_AT.wrapping_add(row * 2));
    m.write_u16(at + 8, 0x109);
    for k in 0..10 {
        let v = m.read_u16(C::TITLE + k * 2);
        m.write_u16(at + 10 + k * 2, v);
    }
    m.write_u32(at + 30, 0xFF00_0000);
    m.write_u32(B::MESS_END, at + 34);
    mess_out(m);
    m.spend(40);
    let n = m.read_u16(C::LISTING).wrapping_add(1);
    m.write_u16(C::LISTING, n);
    let all = n > m.read_u16(C::LAST);
    if !branch(m, all) {
        m.spend(28);
        let row = m.read_u16(C::ROW).wrapping_add(1);
        m.write_u16(C::ROW, row);
        if branch(m, row != C::ROWS) {
            return Flow::Goto(C::LIST);
        }
        m.spend(68);
        queue_message(m, C::MSG_NEXT);
    }
    move_cursor(m)
}

/// Original: `$C1271E`.
fn move_cursor(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    draw_cursor(m);
    Flow::Goto(C::MENU_WAIT)
}

/// Moves the bar from the previous row to the new one. Original: `$C127F6`.
fn draw_cursor(m: &mut impl Memory) {
    m.spend(160 + 2 * (88 + 140));
    let at = m.read_u32(B::MESS_END);
    m.write_u32(at, 0);
    let old = m.read_u16(C::CURSOR);
    bar(m, at + 4, old, C::BAR_OFF);
    let new = m.read_u16(C::CURSOR_NEXT);
    m.write_u16(C::CURSOR, new);
    bar(m, at + 12, new, C::BAR_ON);
    m.write_u16(at + 20, 0);
    m.write_u32(B::MESS_END, at + 22);
}

/// Original: `$C12826`.
fn bar(m: &mut impl Memory, at: u32, item: u16, look: u16) {
    let row = item % C::ROWS;
    m.write_u16(C::ROW, row);
    for (k, v) in [3, C::BAR_AT + row * 2, 0x1108, look].into_iter().enumerate() {
        m.write_u16(at + k as u32 * 2, v);
    }
}

/// Original: `$C12722`.
pub fn menu_wait(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(C::READ_PAD, C::MENU_FRAME)
}

/// Stick = move (changing page), A = delete, B = leave. Original: `$C12726`.
pub fn menu_frame(m: &mut impl Machine) -> Flow {
    let console = m.read_u8(R::MVS_FLAG) == 0;
    let over = timed_out(m);
    if !console && branch(m, over) {
        return cancel(m);
    }
    let d0 = m.regs().d[0];
    m.spend(8);
    if branch(m, d0 & 0x20 != 0) {
        return cancel(m);
    }
    m.spend(8);
    if branch(m, d0 & 0x10 != 0) {
        return delete_chosen(m);
    }
    m.spend(12);
    let stick = (d0 >> 16) & 3;
    if branch(m, stick == 0) {
        return Flow::Goto(C::MENU_WAIT);
    }
    m.spend(12);
    let mut by = 1u16;
    if !branch(m, stick & 2 != 0) {
        m.spend(4);
        by = 0xFFFF;
    }
    m.spend(28);
    let to = m.read_u16(C::CURSOR).wrapping_add(by);
    let last = m.read_u16(C::LAST);
    if branch(m, to > last) {
        return Flow::Goto(C::MENU_WAIT);
    }
    m.spend(32);
    m.write_u16(C::CURSOR_NEXT, to);
    let row = m.read_u16(C::ROW).wrapping_add(by);
    if branch(m, row < C::ROWS) {
        return move_cursor(m);
    }
    m.spend(4);
    if !branch(m, row & 0x8000 == 0) {
        m.spend(42 + 140);
        m.write_u16(C::LISTING, to - to % C::ROWS);
    }
    page(m)
}

/// Original: `$C127D6`.
fn restore_request(m: &mut impl Memory) {
    m.spend(124);
    let command = m.read_u8(C::COMMAND_SAVED);
    m.write_u8(K::CARD_COMMAND, command);
    let v = m.read_u32(C::SAVED_BUFFER);
    m.write_u32(K::CARD_BUFFER, v);
    for (from, to) in [(C::SAVED_SIZE, K::CARD_SIZE), (C::SAVED_GAME, C::GAME), (C::SAVED_OPTION, C::OPTION)] {
        let v = m.read_u16(from);
        m.write_u16(to, v);
    }
}

/// Nothing deleted: the previous error stays. Original: `$C1278E`.
fn cancel(m: &mut impl Machine) -> Flow {
    m.spend(52);
    restore_request(m);
    let v = m.read_u8(B::CARD_ANSWER_COPY);
    answer(m, v);
    Flow::Return
}

/// Finds the owner of the selected save. Original: `$C1279A`.
fn delete_chosen(m: &mut impl Machine) -> Flow {
    m.spend(64);
    let n = m.read_u16(C::CURSOR);
    m.write_u16(K::CARD_SIZE, n);
    ask_title(m, C::VICTIM_FOUND)
}

/// Original: `$C127B2`.
pub fn victim_found(m: &mut impl Machine) -> Flow {
    m.spend(28);
    m.write_u8(K::CARD_COMMAND, C::CMD_DELETE);
    call(B::CARD, C::VICTIM_DELETED)
}

/// Saves again. Original: `$C127BC`.
pub fn victim_deleted(m: &mut impl Machine) -> Flow {
    m.spend(32);
    restore_request(m);
    call(B::CARD, C::SAVED)
}

/// If it still does not fit, the menu again. Original: `$C127C4`.
pub fn saved(m: &mut impl Machine) -> Flow {
    m.spend(36);
    let v = m.read_u8(B::CARD_ANSWER);
    m.write_u8(B::CARD_ANSWER_COPY, v);
    if branch(m, v == C::CARD_FULL) {
        return Flow::Goto(C::FULL);
    }
    m.spend(RTS);
    Flow::Return
}

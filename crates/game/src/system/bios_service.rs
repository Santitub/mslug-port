//! Service card: dumps the machine's books and settings to it (up to ten
//! machines per card) and restores them on another board.
//!
//! Dumped with the card inserted and SELECT pressed on an arcade machine (see
//! `bios::card_save`), and restored with no game installed and the service
//! button (see `bios_test::no_game`): pick the machine with the stick and
//! confirm with all four buttons at once.
//!
//! The card must be 16-bit and about 100 KB; on a normal 2 KB one the BIOS
//! writes anyway, some parts over others.
//!
//! Original: `$C11A38`-`$C11B60` and `$C1A328`-`$C1A690` of the `asia-s3` BIOS,
//! not decompiled.

use super::bios::mess_out;
use super::bios_boot::{call, pads_init};
use super::bios_main::{fix_blank, push32};
use super::bios_test::{close, messages, open, Out};
use crate::cycles::{branch, BRA, JMP_ABS, JSR, RTS};
use crate::layout::{bios_boot as K, bios_card as C, bios_code as B, bios_main as L, bios_ram as R, bios_service as V, bios_test as T, hw};
use crate::mem::{Flow, Machine, Memory};

/// Writes a machine register (a `move.b` to an absolute address).
fn latch(m: &mut impl Memory, a: u32) {
    m.write_u8(a, 0);
    m.spend(16);
}

/// Start of the data stored for machine `n`.
fn dump_at(n: u16) -> u32 {
    V::DUMPS + u32::from(n) * V::DUMP_LEN
}

/// Original: `$C11B58` y `$C1A688`.
fn copy(m: &mut impl Memory, from: u32, to: u32, words: u32) {
    m.spend(4 + 16 + JSR);
    for k in 0..words {
        m.write_u8(hw::WATCHDOG, 0);
        m.spend(8);
        let v = m.read_u16(from + k * 2);
        m.write_u16(to + k * 2, v);
        m.spend(12 + 4);
        branch(m, k + 1 < words);
    }
    m.spend(RTS);
}

// --- Volcado.

/// Finds this machine's place on the card (or gives it the next free one) and
/// starts dumping. Does nothing if the card is from another series or full.
/// Original: `$C11A38`.
pub fn dump(m: &mut impl Machine) -> Flow {
    let refuse = |m: &mut _| {
        Memory::spend(m, RTS);
        Flow::Return
    };
    let id = m.read_u32(V::MACHINE);
    m.spend(16 + 16);
    let other = m.read_u32(V::CARD_MACHINE) != id;
    if branch(m, other) {
        return refuse(m);
    }
    let mut n = m.read_u16(V::PLACE);
    m.spend(12);
    if !branch(m, n & 0x8000 != 0) {
        let last = m.read_u16(V::CARD_COUNT);
        m.spend(12);
        if branch(m, n > last) {
            return refuse(m);
        }
        m.spend(BRA);
    } else {
        n = m.read_u16(V::CARD_COUNT);
        m.spend(12 + 8);
        if branch(m, n >= V::MACHINES) {
            return refuse(m);
        }
        m.set_interrupt_mask(7);
        m.spend(12 + 4);
        for a in [C::REGSEL, C::BANK, C::UNLOCK[0], C::UNLOCK[1], B::SRAM_UNLOCK] {
            latch(m, a);
        }
        m.write_u16(V::PLACE, n);
        m.spend(12);
        latch(m, B::SRAM_LOCK);
        m.spend(4 + 4);
        m.write_u16(V::CARD_COUNT, n + 1);
        m.spend(12);
    }
    m.set_interrupt_mask(7);
    m.spend(12 + 4);
    m.write_u8(B::STATUS_EDGE, 0);
    m.spend(12);
    for a in [C::REGSEL, C::BANK, C::UNLOCK[0], C::UNLOCK[1]] {
        latch(m, a);
    }
    m.spend(4 + 70 + 16 + 8 + 20);
    let mut r = m.regs();
    r.a[0] = dump_at(n);
    r.a[3] = hw::WATCHDOG;
    r.d[0] = (r.d[0] & 0xFFFF_0000) | u32::from(n);
    m.set_regs(r);
    // `movem.l d0/a0-a6,-(a7)`.
    for v in r.a[..7].iter().rev() {
        push32(m, *v);
    }
    push32(m, r.d[0]);
    m.spend(20);
    m.write_u8(hw::WATCHDOG, 0);
    m.spend(8 + JSR);
    call(L::CLOCK_READ, V::DUMP_DATED)
}

/// With the date read, copies the books and announces it. Original: `$C11AD2`.
pub fn dump_dated(m: &mut impl Machine) -> Flow {
    let sp = m.stack_pointer();
    let to = m.read_u32(sp + 4);
    m.set_stack_pointer(sp + 8 * 4);
    m.spend(20);
    let mut at = to;
    for k in 0..2 {
        let v = m.read_u32(L::DATE + k * 4);
        m.write_u32(at, v);
        m.spend(24);
        at += 4;
    }
    for (from, words) in V::PARTS {
        copy(m, from, at, words);
        at += words * 2;
    }
    for a in B::CARD_LOCK {
        latch(m, a);
    }
    let (a, v) = T::COLORS[0];
    m.write_u32(a, v);
    m.spend(20 + JSR);
    fix_blank(m);
    m.spend(16 + 16 + 12);
    let english = m.read_u8(R::MVS_FLAG + 1) != 0;
    if !branch(m, !english) {
        m.spend(16);
    }
    m.write_u32(B::MESS_QUEUE, V::MSG_DUMPED[usize::from(english)]);
    m.spend(12);
    m.write_u32(B::MESS_END, B::MESS_QUEUE + 4);
    m.spend(16);
    // Here the original clears the high byte of the pointer, which is already
    // 0.
    m.write_u8(B::MESS_END, 0);
    m.spend(12 + JSR);
    mess_out(m);
    m.spend(4);
    let mut r = m.regs();
    r.d[7] = V::DUMP_DELAY;
    m.set_regs(r);
    Flow::Goto(V::DUMP_WAIT)
}

/// Leaves the notice up (almost three seconds) and goes back to the BIOS.
/// Original: `$C11B48`.
pub fn dump_wait(m: &mut impl Machine) -> Flow {
    m.write_u8(hw::WATCHDOG, 0);
    m.spend(16 + 4);
    let mut r = m.regs();
    r.d[7] = r.d[7].wrapping_sub(1);
    m.set_regs(r);
    if branch(m, r.d[7] != 0) {
        return Flow::Wait;
    }
    m.spend(JMP_ABS);
    Flow::Goto(B::RETURN)
}

// --- Restoring.

/// After clearing RAM and palette (like the test mode), sets up the screen.
/// Original: `$C1A3BE`.
pub fn restore_init(m: &mut impl Machine) -> Flow {
    for (a, v) in T::COLORS {
        m.write_u32(a, v);
        m.spend(20);
    }
    let mut r = m.regs();
    r.a[5] = B::RAM;
    m.set_regs(r);
    m.spend(20 + JSR);
    pads_init(m);
    m.write_u8(V::SCREEN, 1);
    m.write_u8(B::SOUND_OFF, 0xFF);
    m.write_u8(B::NO_BOOKKEEPING, 1);
    let region = m.read_u8(K::MACHINE_ID + 1);
    m.write_u8(R::MVS_FLAG + 1, region);
    m.write_u8(R::MVS_FLAG, 0x80);
    m.write_u32(B::MESS_END, B::MESS_QUEUE);
    m.spend(12 + 12 + 12 + 24 + 16 + 16);
    latch(m, T::SHADOW_OFF);
    m.write_u16(hw::IRQ_ACK, hw::IRQ_ACK_ALL);
    m.spend(16 + 12);
    m.set_interrupt_mask(0);
    m.write_u16(V::CHOSEN, 0);
    m.spend(12);
    Flow::Goto(V::RESTORE_OPEN)
}

/// Original: `$C1A420`.
pub fn restore_open(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    fix_blank(m);
    messages(m, &[V::MSG_INSERT]);
    m.spend(12 + 16 + 12 + 16 + 12);
    restore_ask(m)
}

/// Original: `$C1A43C`.
pub fn restore_ask(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(L::WAIT_VBLANK, V::RESTORE_POLL)
}

/// Until there is a service card with something on it. Original: `$C1A442`.
pub fn restore_poll(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    let card = service_card(m);
    m.spend(4);
    if branch(m, !card) {
        return Flow::Goto(V::RESTORE_ASK);
    }
    m.write_u16(V::CHOSEN, 0);
    m.spend(12 + JSR);
    fix_blank(m);
    restore_loop(m)
}

/// Original: `$C1A454`.
pub fn restore_loop(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(L::WAIT_VBLANK, V::RESTORE_FRAME)
}

/// One frame of the choice: up and down change machine, all four buttons
/// restore it. Original: `$C1A45A`.
pub fn restore_frame(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    draw(m);
    m.spend(JSR);
    let card = service_card(m);
    m.spend(4);
    if branch(m, !card) {
        return Flow::Goto(V::RESTORE_OPEN);
    }
    let held = m.read_u8(B::PAD_COPY[0] + B::PAD_CUR);
    m.spend(12 + 8 + 8);
    if branch(m, held & V::KEYS_ALL == V::KEYS_ALL) {
        return Flow::Goto(V::RESTORE);
    }
    let keys = m.read_u8(B::PAD_COPY[0] + B::PAD_PRESSED) & T::KEY_VERTICAL;
    m.spend(12 + 8);
    if branch(m, keys == 0) {
        return Flow::Goto(V::RESTORE_LOOP);
    }
    let mut n = m.read_u16(V::CHOSEN);
    m.spend(20 + 12 + 4 + 8);
    let up = branch(m, keys & 1 != 0);
    if !up {
        m.spend(4);
    }
    let by = if up { 1u8 } else { 0xFF };
    // Only the low byte changes: below 0 it goes on down from 255 to the last
    // one there is.
    loop {
        n = (n & 0xFF00) | u16::from((n as u8).wrapping_add(by));
        m.spend(4);
        let count = m.read_u16(V::CARD_COUNT);
        m.spend(12);
        if !branch(m, n >= count) {
            break;
        }
    }
    m.write_u16(V::CHOSEN, n);
    m.spend(12 + JSR);
    fix_blank(m);
    m.spend(BRA);
    Flow::Goto(V::RESTORE_LOOP)
}

/// The machine number and its games. Original: `$C1A4A8`.
fn draw(m: &mut impl Machine) {
    let mut o = open(m);
    m.spend(12 + 16);
    o.l(m, V::MSG_BACKUP);
    o.l(m, 0);
    o.at(m, V::NUMBER_AT, T::TEXT);
    let n = m.read_u8(V::CHOSEN + 1);
    o.b(m, n | b'0');
    o.b(m, 0xFF);
    o.w(m, 0);
    m.spend(12 + 12 + 3 * 8 + 12 + 8 + 8 + 8 + 8 + 16);
    close(m, o);
    m.spend(12 + JSR);
    mess_out(m);
    let mut o = open(m);
    m.spend(12 + 16);
    o.l(m, 0);
    m.spend(12 + JSR);
    games(m, &mut o);
    o.w(m, 0);
    m.spend(8 + 16);
    close(m, o);
    m.spend(12 + RTS);
}

/// One line per slot with a game. Original: `$C1A57A`.
fn games(m: &mut impl Memory, o: &mut Out) {
    let n = m.read_u16(V::CHOSEN);
    let at = dump_at(n);
    m.spend(20 + 12 + 4 + 70 + 8);
    o.l(m, V::LIST_AT);
    m.spend(12 + 4);
    for k in 0..K::SLOTS {
        let there = m.read_u16(at + V::DUMP_SLOTS + k * 4) != 0;
        m.spend(14);
        if !branch(m, !there) {
            o.l(m, V::LINE_FEED);
            o.w(m, T::TEXT);
            o.text(m, b"SLOT");
            o.b(m, b'1' + k as u8);
            o.b(m, b' ');
            m.spend(12 + 8 + 12 + 4 + 10 + 8 + 8 + 8);
            let place = m.read_u16(at + V::DUMP_SLOTS + 2 + k * 4) & 0xFF;
            m.spend(14 + 8 + 14 + 8 + 18);
            o.copy(m, at + V::DUMP_NAMES + u32::from(place) * 16, 4);
            m.spend(4 * 20);
            o.w(m, 0xFF00);
            m.spend(8);
        }
        m.spend(4 + 8);
        branch(m, k + 1 < K::SLOTS);
    }
    m.spend(RTS);
}

/// Restores the chosen machine; its games are marked as pending recognition.
/// Original: `$C1A5E2`.
pub fn restore(m: &mut impl Machine) -> Flow {
    m.spend(20);
    m.set_interrupt_mask(7);
    m.spend(12);
    latch(m, B::SRAM_UNLOCK);
    let n = m.read_u16(V::CHOSEN);
    m.spend(12 + 4 + 70 + 20 + 8 + 20);
    let id = m.read_u32(V::CARD_MACHINE);
    m.write_u32(V::MACHINE, id);
    m.spend(32);
    m.write_u16(V::PLACE, n);
    m.spend(20);
    let mut at = dump_at(n);
    for k in 0..2 {
        let v = m.read_u32(at);
        m.write_u32(V::DATE + k * 4, v);
        m.spend(24);
        at += 4;
    }
    for (to, words) in V::PARTS {
        copy(m, at, to, words);
        at += words * 2;
    }
    m.spend(16 + 4);
    for k in 0..K::SLOTS {
        let there = m.read_u16(K::SLOT_TABLE + k * 4) != 0;
        m.spend(14);
        if !branch(m, !there) {
            m.write_u8(K::SLOT_TABLE + k * 4 + 2, V::SLOT_PENDING);
            m.spend(14);
        }
        m.spend(4 + 8);
        branch(m, k + 1 < K::SLOTS);
    }
    latch(m, B::SRAM_LOCK);
    let end = m.read_u32(B::MESS_END);
    m.spend(16);
    m.write_u32(end, V::MSG_RESTORED);
    m.spend(12);
    m.write_u32(B::MESS_END, end + 4);
    m.spend(16 + JSR);
    mess_out(m);
    Flow::Goto(V::RESTORED)
}

/// Stays here until the machine is turned off. Original: `$C1A680`.
pub fn restored(m: &mut impl Machine) -> Flow {
    m.write_u8(hw::WATCHDOG, 0);
    m.spend(16 + BRA);
    Flow::Wait
}

/// Is there a service card with something stored? Original: `$C1A536`.
pub(super) fn service_card(m: &mut impl Memory) -> bool {
    m.spend(4);
    let out = m.read_u8(B::STATUS_B) & B::STATUS_B_NO_CARD != 0;
    m.spend(24);
    if !branch(m, !out) {
        m.spend(RTS);
        return false;
    }
    m.spend(56);
    for k in 0..8 {
        m.spend(16);
        let v = m.read_u16(C::BASE + C::HDR_SIGNATURE + k * 4) as u8;
        let good = m.read_u8(T::SERVICE_SIGNATURE + k);
        if branch(m, v != good) {
            m.spend(RTS);
            return false;
        }
        m.spend(8);
        branch(m, k < 7);
        m.spend(if k < 7 { 0 } else { 6 });
    }
    m.spend(28);
    let version = m.read_u16(C::BASE + C::VERSION) as u8 & 0xF0;
    if branch(m, version != C::VERSION_SERVICE) {
        m.spend(RTS);
        return false;
    }
    m.spend(12);
    let empty = m.read_u16(V::CARD_COUNT) == 0;
    if branch(m, empty) {
        m.spend(RTS);
        return false;
    }
    m.spend(20);
    true
}

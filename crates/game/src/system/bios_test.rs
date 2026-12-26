//! Arcade test mode: the menu (with date and time), the step by step machine
//! test (grid, colours, controls, clearing the backup RAM and clock), the
//! switches, the calendar and the exit.
//!
//! The settings are in `system::bios_setup` and the bookkeeping in
//! `system::bios_books`. Each screen goes back to the menu with an `rts` to an
//! address the menu leaves on the stack.
//!
//! Texts come from the ROM and go through the `MESS_OUT` queue ([`Out`]).
//!
//! Original: `$C16034`-`$C168FA`, `$C17AE6`-`$C188D4` and `$C11CC0`-`$C11FBC`
//! of the `asia-s3` BIOS, not decompiled.

use super::bios::bcd_add;
use super::bios_boot::{call, clear_down, clear_palette, palette_clear_start, sram_init};
use super::bios_main::{bump8, fix_blank, from_bcd, push32};
use crate::cycles::{branch, dbra, dbra_step, BRA, JMP_ABS, JSR, RTS};
use crate::layout::{bios_boot as K, bios_code as B, bios_main as L, bios_ram as R, bios_test as T, hw};
use crate::mem::{Flow, Machine, Memory};

// --- Message queue.

/// Messages added to the `MESS_OUT` queue (the original's `a0`).
pub(super) struct Out(pub u32);

impl Out {
    pub fn b(&mut self, m: &mut impl Memory, v: u8) {
        m.write_u8(self.0, v);
        self.0 += 1;
    }
    pub fn w(&mut self, m: &mut impl Memory, v: u16) {
        m.write_u16(self.0, v);
        self.0 += 2;
    }
    pub fn l(&mut self, m: &mut impl Memory, v: u32) {
        m.write_u32(self.0, v);
        self.0 += 4;
    }
    pub fn text(&mut self, m: &mut impl Memory, s: &[u8]) {
        for &c in s {
            self.b(m, c);
        }
    }
    pub fn copy(&mut self, m: &mut impl Memory, from: u32, n: u32) {
        for k in 0..n {
            let v = m.read_u32(from + k * 4);
            self.l(m, v);
        }
    }
    /// Command 3 (position) and the text command that follows.
    pub fn at(&mut self, m: &mut impl Memory, pos: u16, text: u16) {
        self.w(m, 3);
        self.w(m, pos);
        self.w(m, text);
    }
    /// Changes a byte already written.
    pub fn patch(&mut self, m: &mut impl Memory, back: u32, v: u8) {
        m.write_u8(self.0 - back, v);
    }
    /// Highlights the next text (the command just written).
    pub fn mark(&mut self, m: &mut impl Memory) {
        m.write_u16(self.0 - 2, T::TEXT_MARKED);
    }
}

/// Locks `MESS_OUT` out and moves to the end of the queue.
pub(super) fn open(m: &mut impl Memory) -> Out {
    bump8(m, B::MESS_BUSY, 1);
    Out(m.read_u32(B::MESS_END))
}

pub(super) fn close(m: &mut impl Memory, o: Out) {
    m.write_u32(B::MESS_END, o.0);
    bump8(m, B::MESS_BUSY, 0xFF);
}

/// Queues ROM texts.
pub(super) fn messages(m: &mut impl Memory, list: &[u32]) {
    let mut o = open(m);
    for &msg in list {
        o.l(m, msg);
    }
    close(m, o);
}

/// BIOS title. Original: `$C17EAA`.
pub(super) fn title(m: &mut impl Memory, o: &mut Out) {
    m.spend(28);
    o.l(m, T::MSG_TITLE);
}

/// Erases the cursor of a list and prints it at its new place. `row` = cost of
/// computing the position. Original: `$C17CCA`, `$C18AA4`, `$C194F8`, `$C1968A`
/// y `$C1A240`.
pub(super) fn move_cursor(m: &mut impl Memory, (cur, next): (u32, u32), row: u32, pos: impl Fn(u16) -> u16) {
    m.spend(152 + 2 * row);
    let mut o = open(m);
    o.l(m, 0);
    let at = m.read_u16(cur);
    o.at(m, pos(at), T::TEXT_MARKED);
    o.w(m, 0x20FF);
    let to = m.read_u16(next);
    m.write_u16(cur, to);
    o.at(m, pos(to), T::TEXT_MARKED);
    o.w(m, 0x11FF);
    o.w(m, 0);
    close(m, o);
}

/// `moveq #1` or, if not, `minus`.
pub(super) fn step(m: &mut impl Memory, plus: bool, minus: u8) -> u8 {
    m.spend(12);
    if branch(m, plus) {
        return 1;
    }
    m.spend(4);
    minus
}

/// Buttons just pressed by player 1.
pub(super) fn pressed(m: &mut impl Memory) -> u8 {
    m.read_u8(B::PAD[0] + B::PAD_PRESSED)
}

/// And those that repeat when held.
pub(super) fn repeated(m: &mut impl Memory) -> u8 {
    m.read_u8(B::PAD[0] + B::PAD_REPEAT)
}

/// Blinks a text (with it, and blank).
fn blink(m: &mut impl Memory, msgs: [u32; 2]) {
    let left = m.read_u8(T::BLINK_LEFT);
    m.write_u8(T::BLINK_LEFT, left.wrapping_sub(1));
    if branch(m, left != 0) {
        return;
    }
    m.spend(40);
    let shown = !m.read_u8(T::BLINK);
    m.write_u8(T::BLINK, shown);
    let k = usize::from(shown & 0x80 == 0);
    branch(m, k == 1);
    m.spend([34, 24][k] + 28);
    m.write_u8(T::BLINK_LEFT, [0x32, 0xA][k]);
    messages(m, &[msgs[k]]);
}

/// How to go back to the menu, blinking. Original: `$C17EB2`.
pub(super) fn blink_return(m: &mut impl Memory) {
    m.spend(12 + RTS);
    blink(m, T::MSG_RETURN);
}

/// How to go to the next test. Original: `$C17F40`.
fn blink_next(m: &mut impl Memory) {
    m.spend(26 + 28);
    blink(m, T::MSG_NEXT);
}

/// A two-digit BCD number, without the leading zero.
fn two_digits(m: &mut impl Memory, o: &mut Out, v: u8) {
    o.b(m, b' ');
    if !branch(m, v >> 4 == 0) {
        m.spend(20);
        o.patch(m, 1, (v >> 4) + b'0');
    }
    m.spend(52);
    o.b(m, (v & 0xF) + b'0');
    o.w(m, 0xFF00);
}

/// A byte in hexadecimal. Original: `$C16F54`.
pub(super) fn hex(m: &mut impl Memory, v: u8) -> [u8; 2] {
    m.spend(56 + 8);
    [v >> 4, v & 0xF].map(|n| {
        let letter = branch(m, n >= 10);
        m.spend(24);
        n + if letter { 0x37 } else { b'0' }
    })
}

/// Original: `$C17E7A`.
fn weekday(m: &mut impl Memory, o: &mut Out) {
    m.spend(74);
    o.w(m, T::TEXT);
    let day = u32::from(m.read_u8(L::DATE + 3));
    o.copy(m, T::WEEKDAYS + day * 4, 1);
}

// --- Menu (`$C17AE6`).

/// Enters the test mode. Original: `$C17AE6`.
pub fn enter(m: &mut impl Machine) -> Flow {
    m.spend(60);
    let mut r = m.regs();
    r.a[5] = B::RAM;
    m.set_regs(r);
    m.set_interrupt_mask(7);
    m.write_u16(R::SYSTEM_MODE, 0);
    call(L::SOUND_SYNC, T::CLEAR_START[0])
}

/// Starts clearing the work RAM and the palette, as at boot (`COPY`: 0 =
/// entering the menu, 1 = in the machine test, 2 = restoring a service card).
/// Original: `$C17AF8`, `$C16034` y `$C1A328`.
pub fn clear_start<const COPY: usize>(m: &mut impl Machine) -> Flow {
    if COPY == 1 {
        m.spend(12);
        m.set_interrupt_mask(7);
    }
    m.write_u8(K::VECTOR_BIOS, 0);
    m.spend(16);
    m.write_u8(K::FIX_BIOS, 0);
    m.spend(16 + 16 + 20 + 4);
    m.write_u8(hw::WATCHDOG, 0);
    m.spend(16);
    let mut r = m.regs();
    r.d[..4].fill(0);
    r.a[0] = K::WORK_RAM_END;
    r.d[7] = (r.d[7] & 0xFFFF_0000) | 0x1FF;
    m.set_regs(r);
    Flow::Goto(T::CLEAR_RAM[COPY])
}

/// One iteration. Original: `$C17B1C`, `$C1605C` y `$C1A34C`.
pub fn clear_ram<const COPY: usize>(m: &mut impl Machine) -> Flow {
    if clear_down(m, 0x80) {
        m.write_u8(hw::WATCHDOG, 0);
        m.spend(16);
        return Flow::Wait;
    }
    m.write_u8(hw::PAL_BANK1, 0);
    m.spend(40);
    palette_clear_start(m);
    Flow::Goto(T::CLEAR_PALETTE1[COPY])
}

/// One `movem` of the palette clear. Original: `$C17B50`, `$C16090` y
/// `$C1A380`.
pub fn clear_palette1<const COPY: usize, const STEP: u32>(m: &mut impl Machine) -> Flow {
    if let Some(next) = clear_palette::<STEP>(m, T::CLEAR_PALETTE1[COPY]) {
        return next;
    }
    m.write_u8(hw::WATCHDOG, 0);
    m.spend(16);
    m.write_u8(hw::PAL_BANK0, 0);
    m.spend(40);
    palette_clear_start(m);
    Flow::Goto(T::CLEAR_PALETTE0[COPY])
}

/// And of the other bank. Original: `$C17B7A`, `$C160BA` y `$C1A3AA`.
pub fn clear_palette0<const COPY: usize, const STEP: u32>(m: &mut impl Machine) -> Flow {
    if let Some(next) = clear_palette::<STEP>(m, T::CLEAR_PALETTE0[COPY]) {
        return next;
    }
    Flow::Goto(T::CLEARED[COPY])
}

/// BIOS variables after clearing the RAM, and the interrupts.
fn restart(m: &mut impl Machine) {
    let mut r = m.regs();
    r.a[5] = B::RAM;
    m.set_regs(r);
    m.write_u8(B::SOUND_OFF, 0xFF);
    m.write_u8(B::NO_BOOKKEEPING, 1);
    let region = m.read_u8(K::MACHINE_ID + 1);
    m.write_u8(R::MVS_FLAG + 1, region);
    m.write_u8(R::MVS_FLAG, 0x80);
    m.write_u32(B::MESS_END, B::MESS_QUEUE);
    m.spend(12 + 12 + 24 + 16 + 16);
    m.write_u8(T::SHADOW_OFF, 0);
    m.spend(16);
    m.write_u16(hw::IRQ_ACK, hw::IRQ_ACK_ALL);
    m.spend(16 + 12);
    m.set_interrupt_mask(0);
}

fn text_colors(m: &mut impl Memory) {
    for (a, v) in T::COLORS {
        m.write_u32(a, v);
        m.spend(20);
    }
}

/// Original: `$C17B8E`.
pub fn menu_init(m: &mut impl Machine) -> Flow {
    text_colors(m);
    m.write_u32(T::CURSOR_COLOR, 0x100F_0000);
    m.spend(20 + 20);
    restart(m);
    Flow::Goto(T::MENU_OPEN)
}

/// Opens the menu on the first line. Original: `$C17BE8`.
pub fn menu_open(m: &mut impl Machine) -> Flow {
    m.spend(12);
    m.write_u16(T::MENU, 0);
    menu_back(m)
}

/// Return from a screen. Original: `$C17BEE`.
pub fn menu_back(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    fix_blank(m);
    m.spend(JSR);
    call(L::CLOCK_READ, T::MENU_DRAW)
}

/// Three numbers of the date.
fn date_part(m: &mut impl Memory, o: &mut Out, list: [(u16, u32); 3]) {
    for (pos, at) in list {
        // Original: `$C17D12`.
        m.spend(58);
        o.at(m, pos, T::TEXT);
        let v = m.read_u8(L::DATE + at);
        two_digits(m, o, v);
    }
}

/// The texts and the date. Original: `$C17BF6`.
pub fn menu_draw(m: &mut impl Machine) -> Flow {
    m.spend(284);
    let mut o = open(m);
    o.l(m, T::MSG_MENU);
    o.l(m, T::MSG_VERSION);
    title(m, &mut o);
    o.l(m, 0);
    date_part(m, &mut o, [(0x7318, 0), (0x7258, 1), (0x72B8, 2)]);
    o.w(m, 3);
    o.w(m, 0x7398);
    weekday(m, &mut o);
    o.w(m, 0);
    close(m, o);
    let v = m.read_u16(T::MENU);
    m.write_u16(T::MENU_NEXT, v);
    menu_cursor(m);
    Flow::Goto(T::MENU_LOOP)
}

/// Original: `$C17CCA`.
fn menu_cursor(m: &mut impl Memory) {
    move_cursor(m, (T::MENU, T::MENU_NEXT), 80, |n| 0x70E5 + 3 * n);
}

/// Original: `$C17C56`.
pub fn menu_loop(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(L::CLOCK_READ, T::MENU_TIME)
}

/// The time. Original: `$C17C5C`.
pub fn menu_time(m: &mut impl Machine) -> Flow {
    m.spend(188);
    let mut o = open(m);
    o.l(m, 0);
    date_part(m, &mut o, [(0x725A, 4), (0x72BA, 5), (0x731A, 6)]);
    o.w(m, 0);
    close(m, o);
    call(L::WAIT_VBLANK, T::MENU_INPUT)
}

/// Moves the cursor or opens a screen. Original: `$C17C98` y `$C17FCA`.
pub fn menu_input(m: &mut impl Machine) -> Flow {
    m.spend(20);
    let keys = pressed(m);
    if branch(m, keys & T::KEY_A != 0) {
        m.spend(70);
        push32(m, T::MENU_BACK);
        let at = u32::from(m.read_u16(T::MENU));
        return Flow::Goto(m.read_u32(T::SCREENS + at * 4));
    }
    m.spend(8);
    if branch(m, keys & T::KEY_VERTICAL == 0) {
        return Flow::Goto(T::MENU_LOOP);
    }
    let by = step(m, keys & T::KEY_DOWN != 0, 0xFF) as i8;
    m.spend(12);
    let to = m.read_u16(T::MENU).wrapping_add(by as u16);
    if branch(m, to & 0x8000 != 0) {
        return Flow::Goto(T::MENU_LOOP);
    }
    m.spend(8);
    if !branch(m, to >= 6) {
        m.spend(38);
        m.write_u16(T::MENU_NEXT, to);
        menu_cursor(m);
    }
    Flow::Goto(T::MENU_LOOP)
}

// --- Machine test (`$C16034`): one state per screen.

/// Original: `$C160CE`.
pub fn hardware_init(m: &mut impl Machine) -> Flow {
    m.spend(20);
    restart(m);
    Flow::Goto(T::HARDWARE_FIRST)
}

/// With a slot already selected it starts at the clock. Original: `$C1610A`.
pub fn hardware_first(m: &mut impl Machine) -> Flow {
    m.spend(16);
    let none = m.read_u8(L::LAST_SLOT) & 0x80 != 0;
    if !branch(m, none) {
        m.spend(24);
        m.write_u16(T::STATE, 0xC);
        m.write_u16(T::BLINK, 0);
    }
    Flow::Goto(T::HARDWARE_LOOP)
}

/// Original: `$C1611C`.
pub fn hardware_loop(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(L::WAIT_VBLANK, T::HARDWARE_FRAME)
}

/// One frame of the current state. Original: `$C16120`.
pub fn hardware_frame(m: &mut impl Machine) -> Flow {
    m.spend(16);
    let state = m.read_u16(T::STATE);
    if !branch(m, state < 2) {
        m.spend(JSR);
        blink_next(m);
    }
    m.spend(74);
    let to = m.read_u32(T::STATES + u32::from(state) * 4);
    call(to, T::HARDWARE_AGAIN)
}

/// Original: `$C16144`.
pub fn hardware_again(m: &mut impl Machine) -> Flow {
    m.spend(BRA);
    Flow::Goto(T::HARDWARE_LOOP)
}

fn set_state(m: &mut impl Memory, v: u16) {
    m.write_u16(T::STATE, v);
}

/// Button for the next test.
fn next_pressed(m: &mut impl Memory) -> bool {
    m.spend(16);
    let on = m.read_u8(B::STATUS_EDGE) & 1 != 0;
    !branch(m, !on)
}

/// State 0: the grid. Original: `$C1617E`.
pub fn grid(m: &mut impl Machine) {
    for (at, v) in [(L::TEXT_COLOR, L::COLOR_WHITE), (T::COLORS[1].0, 0x000E_0000), (T::CURSOR_COLOR, 0x000E_0000)] {
        m.write_u32(at, v);
        m.spend(20);
    }
    bump8(m, B::MESS_BUSY, 1);
    m.spend(12 + 20);
    m.write_u16(hw::VRAM_MOD, 1);
    m.spend(12 + 4 * 4);
    m.write_u16(hw::VRAM_ADDR, B::FIX_EDGE.0);
    m.spend(12 + 4);
    for i in 0..20 {
        for pair in [[1, 3], [2, 4]] {
            m.spend(4);
            for k in 0..16 {
                m.write_u16(hw::VRAM_RW, pair[0]);
                m.spend(8 + 4);
                m.write_u16(hw::VRAM_RW, pair[1]);
                m.spend(8 + dbra_step(k, 16));
            }
        }
        m.spend(dbra_step(i, 20));
    }
    // The border, in another colour: side columns and top and bottom rows.
    for (at, n, by) in [(0x7000, 0x60, 0), (0x74A0, 0x60, 0), (0x7002, 0x28, 0x20), (0x701D, 0x28, 0)] {
        m.write_u16(hw::VRAM_ADDR, at);
        m.spend(12 + 4);
        if by != 0 {
            m.write_u16(hw::VRAM_MOD, by);
            m.spend(12);
        }
        m.spend(JSR);
        // Original: `$C16228`.
        for i in 0..n {
            m.spend(12);
            let v = m.read_u16(hw::VRAM_RW);
            m.spend(8 + 8);
            m.write_u16(hw::VRAM_RW, v | 0x1000);
            m.spend(8 + dbra_step(i, n));
        }
        m.spend(RTS);
    }
    bump8(m, B::MESS_BUSY, 0xFF);
    set_state(m, 1);
    m.spend(12 + 12 + RTS);
}

/// States 1 and 3: until a button is pressed. Original: `$C1623C` y `$C1629A`.
pub fn hold<const NEXT: u16>(m: &mut impl Machine) {
    if next_pressed(m) {
        m.spend(12);
        set_state(m, NEXT);
    }
    m.spend(RTS);
}

/// State 2: the colour bars. Original: `$C1624C`.
pub fn colors(m: &mut impl Machine) {
    for (k, v) in [0xE00, 0xE0, 0xE, 0xEEE].into_iter().enumerate() {
        m.write_u16(T::BAR_COLOR + 0x20 * k as u32, v);
        m.spend(16);
    }
    m.spend(JSR);
    fix_blank(m);
    m.spend(124);
    screen(m, T::MSG_COLORS);
    set_state(m, 3);
}

/// The common lines and the text of a screen.
fn screen(m: &mut impl Memory, msg: u32) {
    let mut o = open(m);
    o.l(m, T::MSG_VERSION);
    title(m, &mut o);
    o.l(m, msg);
    close(m, o);
}

/// State 4: opens the controls test. Original: `$C1637C`.
pub fn inputs_open(m: &mut impl Machine) {
    m.spend(JSR);
    fix_blank(m);
    text_colors(m);
    m.write_u8(B::NO_LEDS, 1);
    m.write_u8(T::SHOWN, 0);
    m.write_u8(T::MENU_NEXT, 0);
    // Slots in the cabinet.
    let mut slots = 2;
    m.spend(16 + 12 + 12 + 4);
    let many = m.read_u8(B::SYSTYPE) & 0x40 != 0;
    m.spend(16 + 8);
    if !branch(m, !many) {
        m.spend(4);
        slots = 6;
        let six = m.read_u8(B::STATUS_A) & 0x20 != 0;
        m.spend(16 + 8);
        if !branch(m, six) {
            m.spend(4);
            slots = 4;
        }
    }
    m.spend(136);
    m.write_u8(T::MENU_NEXT + 1, slots);
    screen(m, T::MSG_INPUTS);
    set_state(m, 5);
}

/// State 5: shows the controls, the switches and the coins. Original:
/// `$C163F0`.
pub fn inputs(m: &mut impl Machine) {
    if next_pressed(m) {
        m.spend(40);
        m.write_u8(B::NO_LEDS, 0);
        set_state(m, 6);
        return;
    }
    m.spend(88);
    let mut o = open(m);
    o.l(m, 0);
    let start = m.read_u8(B::STATUS_PREV);
    let pads = [0, 1].map(|k| u16::from(m.read_u8(B::PAD[k] + B::PAD_CUR)));
    // Original: `$C164DC`.
    m.spend(74);
    bits(m, &mut o, (0x000A, 0x0102, 0x71A9), 10, u16::from(start) << 8 | pads[0]);
    m.spend(12 + 10 + 16 + 4 + JSR + 74);
    bits(m, &mut o, (0x000A, 0x0102, 0x7209), 10, u16::from(start >> 2) << 8 | pads[1]);
    let dips = !m.read_u8(B::DIPSW);
    // Original: `$C164AA`.
    m.spend(16 + 4 + JSR + 52);
    bits(m, &mut o, (0x0008, 0x2002, 0x7328), 8, u16::from(dips));
    // Original: `$C16452`.
    m.spend(JSR + 40);
    block(m, &mut o, (0x0004, 0x0102, 0x73AB));
    let test = !m.read_u8(B::SYSTYPE) & B::SYSTYPE_TEST != 0;
    m.spend(208 - 40);
    let coins = m.read_u8(B::COIN_PREV);
    for on in [test, coins & 1 != 0, coins & 2 != 0, coins & 4 != 0] {
        branch(m, on);
        m.spend(24);
        o.w(m, if on { T::BIT_ON } else { T::BIT_OFF });
    }
    m.spend(8 + 16 + 12 + RTS);
    o.w(m, 0);
    close(m, o);
}

/// Header of a column of `len` boxes.
fn block(m: &mut impl Memory, o: &mut Out, (len, by, pos): (u16, u16, u16)) {
    o.w(m, 0x0301);
    o.w(m, len);
    o.w(m, by);
    o.w(m, 3);
    o.w(m, pos);
    o.w(m, 7);
}

/// One box per bit, lowest first.
fn bits(m: &mut impl Memory, o: &mut Out, at: (u16, u16, u16), n: u32, v: u16) {
    block(m, o, at);
    m.spend(n * (16 + 8) + dbra(n) + RTS);
    for k in 0..n {
        let on = v >> k & 1 != 0;
        if !branch(m, !on) {
            m.spend(12);
        }
        o.w(m, if on { T::BIT_ON } else { T::BIT_OFF });
    }
}

/// States 6 and 7: do nothing. Original: `$C16600` y `$C16606`.
pub fn skip(m: &mut impl Machine) {
    m.spend(28);
    let v = m.read_u16(T::STATE);
    set_state(m, v.wrapping_add(1));
}

/// State 8. Original: `$C1660C`.
pub fn skip_reset(m: &mut impl Machine) {
    m.spend(40);
    set_state(m, 9);
    m.write_u16(T::FIELD, 0);
}

/// State 9. Original: `$C1661A`.
pub fn skip_last(m: &mut impl Machine) {
    m.spend(28);
    set_state(m, 0xA);
}

/// State 10: clear the backup RAM? Original: `$C16622`.
pub fn backup_open(m: &mut impl Machine) {
    m.spend(JSR);
    fix_blank(m);
    m.spend(124);
    screen(m, T::MSG_BACKUP);
    set_state(m, 0xB);
}

/// State 11: cleared with A, B and C together. Original: `$C16650`.
pub fn backup(m: &mut impl Machine) -> Flow {
    m.spend(16);
    let next = m.read_u8(B::STATUS_EDGE) & 1 != 0;
    if !branch(m, next) {
        m.spend(28);
        let keys = m.read_u8(B::PAD[0] + B::PAD_CUR) & T::KEYS_ABC;
        if branch(m, keys != T::KEYS_ABC) {
            m.spend(RTS);
            return Flow::Return;
        }
        m.spend(12 + JSR);
        m.set_interrupt_mask(7);
        sram_init(m);
        m.spend(12);
        m.set_interrupt_mask(0);
        return Flow::Goto(T::BACKUP_WAIT);
    }
    backup_done(m)
}

/// Original: `$C16680`.
fn backup_done(m: &mut impl Machine) -> Flow {
    m.spend(12 + RTS);
    set_state(m, 0xC);
    Flow::Return
}

/// Original: `$C16672`.
pub fn backup_wait(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(L::WAIT_VBLANK, T::BACKUP_HELD)
}

/// Until the buttons are released. Original: `$C16676`.
pub fn backup_held(m: &mut impl Machine) -> Flow {
    m.spend(20);
    let held = m.read_u8(B::PAD[0] + B::PAD_PREV) & T::KEYS_ABC != 0;
    if branch(m, held) {
        return Flow::Goto(T::BACKUP_WAIT);
    }
    backup_done(m)
}

/// State 12: the date. Original: `$C166D6`.
pub fn clock_open(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    fix_blank(m);
    text_colors(m);
    m.spend(JSR);
    call(L::CLOCK_READ, T::CLOCK_DRAW)
}

/// Original: `$C166F2`.
pub fn clock_draw(m: &mut impl Machine) {
    m.spend(400);
    date_now(m, Some(T::MSG_CLOCK));
    date_fields(m);
    m.write_u16(T::FIELD, 0);
    set_state(m, 0xD);
}

/// State 13: setting the clock. Original: `$C1678A`.
pub fn clock(m: &mut impl Machine) -> Flow {
    if next_pressed(m) {
        m.spend(28);
        set_state(m, 0);
        return Flow::Return;
    }
    m.spend(16);
    let keys = pressed(m);
    if branch(m, keys & T::KEY_D != 0) {
        m.spend(16);
        let slot = m.read_u8(L::LAST_SLOT);
        if branch(m, slot & 0x80 != 0) {
            return Flow::Goto(T::CLOCK_SET);
        }
        m.spend(28);
        m.set_interrupt_mask(7);
        let mut r = m.regs();
        r.d[5] = (r.d[5] & !0xFF) | u32::from(slot);
        m.set_regs(r);
        return call(L::SLOT_SWITCH, T::CLOCK_SLOT);
    }
    m.spend(36);
    date_fields(m);
    if date_edit(m, keys, JSR) {
        return call(T::DATE_REFRESH, T::CLOCK_EDITED);
    }
    Flow::Return
}

/// Original: `$C167D4` y `$C1880E`.
pub fn clock_edited(m: &mut impl Machine) {
    m.spend(RTS);
}

/// With the slot selected. Original: `$C1683E`.
pub fn clock_slot(m: &mut impl Machine) -> Flow {
    m.write_u8(K::VECTOR_BIOS, 0);
    m.spend(44 - JSR);
    m.set_interrupt_mask(0);
    Flow::Goto(T::CLOCK_CART)
}

/// Also sets the cartridge's clock. Original: `$C16848`.
pub fn clock_cart(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    cart_clock_set(m);
    m.write_u8(K::FIX_BIOS, 0);
    m.spend(16);
    Flow::Goto(T::CLOCK_SET)
}

/// Original: `$C16852`.
pub fn clock_set(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(T::SET_CLOCK, T::CLOCK_IS_SET)
}

/// If the date was valid, starts the screen again. Original: `$C16856`.
pub fn clock_is_set(m: &mut impl Machine) -> Flow {
    m.spend(4);
    let good = m.regs().d[7] as u8 == 0;
    if branch(m, good) {
        return Flow::Goto(T::CLOCK_OPEN);
    }
    m.spend(RTS);
    Flow::Return
}

// --- Date.

/// A number of the date, highlighted if it is the one being changed (`index`).
/// Original: `$C168BE`.
fn field(m: &mut impl Memory, o: &mut Out, pos: u16, at: u32, index: u16) {
    m.spend(32 + 42);
    o.at(m, pos, T::TEXT);
    let here = m.read_u16(T::FIELD) == index;
    if !branch(m, !here) {
        m.spend(4);
        o.mark(m);
    }
    let v = m.read_u8(L::DATE + at);
    two_digits(m, o, v);
}

/// The clock's time, with its titles the first time.
fn date_now(m: &mut impl Memory, msg: Option<u32>) {
    let mut o = open(m);
    if let Some(msg) = msg {
        o.l(m, T::MSG_VERSION);
        title(m, &mut o);
        o.l(m, msg);
    }
    o.l(m, 0);
    let list = [(0x720A, 0), (0x714A, 1), (0x71AA, 2), (0x714D, 4), (0x71AD, 5), (0x720D, 6)];
    for (k, (pos, at)) in list.into_iter().enumerate() {
        field(m, &mut o, pos, at, 7 + k as u16);
    }
    o.w(m, 3);
    o.w(m, 0x728A);
    weekday(m, &mut o);
    o.w(m, 0);
    close(m, o);
}

/// The six numbers that can be changed. Original: `$C1685E` y `$C18876`.
fn date_fields(m: &mut impl Memory) {
    m.spend(288);
    let mut o = open(m);
    o.l(m, 0);
    let list = [(0x7119, 1), (0x7179, 2), (0x71D9, 0), (0x7239, 4), (0x7299, 5), (0x72F9, 6)];
    for (k, (pos, at)) in list.into_iter().enumerate() {
        field(m, &mut o, pos, at, k as u16);
    }
    o.w(m, 0);
    close(m, o);
}

/// Left and right pick the number; A and B change it. Returns whether the clock
/// must be read again (`jsr`: cost of that call). Original: `$C167AC` y
/// `$C187EC`.
fn date_edit(m: &mut impl Memory, keys: u8, jsr: u32) -> bool {
    if !branch(m, keys & T::KEY_SIDES == 0) {
        let by = step(m, keys & T::KEY_RIGHT != 0, 0xFF);
        m.spend(12);
        let mut n = m.read_u16(T::FIELD) as u8;
        loop {
            m.spend(12);
            n = n.wrapping_add(by);
            if !branch(m, n >= 6) {
                break;
            }
        }
        m.spend(12 + jsr);
        m.write_u16(T::FIELD, u16::from(n));
        return true;
    }
    m.spend(20);
    let keys = repeated(m) & T::KEYS_AB;
    if branch(m, keys == 0) {
        m.spend(jsr);
        return true;
    }
    let by = step(m, keys & T::KEY_A != 0, 0x99);
    m.spend(60 + 30);
    let n = u32::from(m.read_u16(T::FIELD));
    let at = u32::from(m.read_u8(T::DATE_FIELDS + n));
    let mut v = m.read_u8(L::DATE + at);
    loop {
        m.spend(14);
        v = bcd_add(v, by, false).0;
        if branch(m, at == 0) {
            break;
        }
        m.spend(14);
        let max = m.read_u8(T::DATE_MAX + at);
        if branch(m, v > max) {
            continue;
        }
        m.spend(14);
        let min = m.read_u8(T::DATE_MIN + at);
        if !branch(m, v < min) {
            break;
        }
    }
    m.write_u8(L::DATE + at, v);
    false
}

/// Reads the clock again and shows the time, leaving the date being set alone.
/// Original: `$C1872E`.
pub fn date_refresh(m: &mut impl Machine) -> Flow {
    m.spend(92);
    // `movem.l d0-d7/a0-a6,-(a7)`: none of those registers is used here.
    let sp = m.stack_pointer().wrapping_sub(15 * 4);
    m.set_stack_pointer(sp);
    for k in [0, 4] {
        let v = m.read_u32(L::DATE + k);
        m.write_u32(T::DATE_COPY + k, v);
    }
    call(L::CLOCK_READ, T::DATE_REFRESHED)
}

/// Original: `$C18744`.
pub fn date_refreshed(m: &mut impl Machine) {
    m.spend(410);
    date_now(m, None);
    for k in [0, 4] {
        let v = m.read_u32(T::DATE_COPY + k);
        m.write_u32(L::DATE + k, v);
    }
    let sp = m.stack_pointer().wrapping_add(15 * 4);
    m.set_stack_pointer(sp);
}

/// Works out the weekday of the date set. `false` = there is no such day.
/// Original: `$C11ECA`.
fn date_check(m: &mut impl Memory) -> bool {
    m.spend(130);
    let year = m.read_u8(L::DATE);
    let year = from_bcd(m, year);
    m.write_u8(T::CLOCK_YEAR, year);
    let month = m.read_u8(L::DATE + 1);
    let month = from_bcd(m, month);
    m.write_u8(T::CLOCK_MONTH, month << 4);
    // Entry 0 of the table is February in leap years.
    let mut row = month;
    if !branch(m, month != 2) {
        m.spend(12);
        if !branch(m, year & 3 != 0) {
            m.spend(4);
            row = 0;
        }
    }
    m.spend(54);
    let day = m.read_u8(L::DATE + 2);
    let day = from_bcd(m, day);
    m.write_u8(T::CLOCK_DAY, day);
    let last = m.read_u8(T::MONTH_DAYS + u32::from(row));
    if branch(m, day > last) {
        m.spend(20);
        return false;
    }
    m.spend(20);
    if !branch(m, year & 3 != 0) {
        m.spend(4);
        row = 0;
    }
    let mut days = 0u16;
    let mut k = 1u8;
    loop {
        m.spend(4);
        if branch(m, month == k) {
            break;
        }
        m.spend(22);
        let mut n = m.read_u8(T::MONTH_DAYS + u32::from(k));
        if !branch(m, k != 2) {
            m.spend(4);
            if !branch(m, row != 0) {
                m.spend(4);
                n = 29;
            }
        }
        m.spend(18);
        days = days.wrapping_add(u16::from(n));
        k = k.wrapping_add(1);
    }
    m.spend(74 + 140);
    let first = m.read_u8(T::YEAR_FIRST_DAY + u32::from(year));
    let n = days.wrapping_add(u16::from(day)).wrapping_sub(1).wrapping_add(u16::from(first));
    m.write_u8(T::CLOCK_MONTH, (month << 4).wrapping_add((n % 7) as u8));
    true
}

/// What is sent to the clock, from seconds to year.
const CLOCK_BYTES: [u32; 6] = [L::DATE + 6, L::DATE + 5, L::DATE + 4, L::DATE + 2, T::CLOCK_MONTH, L::DATE];

/// Shifts `n` bits into a clock. Original: `$C11D16`, `$C11E5A` y `$C11E7E`.
fn clock_out(m: &mut impl Memory, pins: u32, n: u32, v: u8) {
    m.spend(4);
    for k in 0..n {
        let bit = v >> k & 1;
        m.spend(4);
        for v in [bit, bit | K::RTC_CLK, bit] {
            m.spend(8 + JSR);
            m.write_u8(pins, v);
            m.spend(16 + RTS);
        }
        m.spend(8 + dbra_step(k, n));
    }
}

fn clock_command(m: &mut impl Machine, command: u32, then: u32) -> Flow {
    m.spend(20);
    let mut r = m.regs();
    r.d[0] = command;
    m.set_regs(r);
    call(K::RTC_COMMAND, then)
}

/// Sets the clock. Leaves in `d7` whether the date was wrong. Original:
/// `$C11CC0`.
pub fn set_clock(m: &mut impl Machine) -> Flow {
    m.spend(40);
    let bad = !date_check(m);
    let mut r = m.regs();
    r.a[5] = B::RAM;
    r.d[7] = u32::from(bad);
    m.set_regs(r);
    if branch(m, bad) {
        m.spend(RTS);
        return Flow::Return;
    }
    clock_command(m, 1, T::SET_CLOCK_BYTES)
}

/// Original: `$C11CD6`.
pub fn set_clock_bytes(m: &mut impl Machine) -> Flow {
    for at in CLOCK_BYTES {
        m.spend(12 + JSR);
        let v = m.read_u8(at);
        clock_out(m, K::RTC_PINS, 8, v);
        m.spend(RTS);
    }
    clock_command(m, 2, T::SET_CLOCK_HOLD)
}

/// Original: `$C11D0C`.
pub fn set_clock_hold(m: &mut impl Machine) -> Flow {
    clock_command(m, 0, T::SET_CLOCK_END)
}

/// Original: `$C11D12`.
pub fn set_clock_end(m: &mut impl Machine) {
    m.spend(4 + RTS);
    let mut r = m.regs();
    r.d[7] = 0;
    m.set_regs(r);
}

/// The same with a clock on the cartridge. Original: `$C11E04`.
fn cart_clock_set(m: &mut impl Memory) {
    m.spend(40 + RTS);
    let bad = !date_check(m);
    if branch(m, bad) {
        return;
    }
    m.spend(4 + JSR);
    cart_clock_command(m, 1);
    for at in CLOCK_BYTES {
        m.spend(12 + JSR);
        let v = m.read_u8(at);
        clock_out(m, T::CART_CLOCK, 8, v);
        m.spend(RTS);
    }
    m.spend(4 + JSR);
    cart_clock_command(m, 2);
    m.spend(4 + JSR);
    cart_clock_command(m, 0);
    m.spend(4);
}

/// Original: `$C11E7E`.
fn cart_clock_command(m: &mut impl Memory, command: u8) {
    clock_out(m, T::CART_CLOCK, 4, command);
    for v in [K::RTC_STB, 0] {
        m.spend(4 + JSR);
        m.write_u8(T::CART_CLOCK, v);
        m.spend(16 + RTS);
    }
    m.spend(RTS);
}

// --- Menu calendar (`$C18686`).

/// Original: `$C18686`.
pub fn calendar(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    fix_blank(m);
    m.write_u32(T::COLORS[1].0, T::COLORS[1].1);
    m.spend(20 + JSR);
    call(L::CLOCK_READ, T::CALENDAR_DRAW)
}

/// Original: `$C18698`.
pub fn calendar_draw(m: &mut impl Machine) -> Flow {
    m.spend(394);
    m.write_u16(T::BLINK, 0);
    date_now(m, Some(T::MSG_CALENDAR));
    date_fields(m);
    m.write_u16(T::FIELD, 0);
    Flow::Goto(T::CALENDAR_LOOP)
}

/// Original: `$C187C0`.
pub fn calendar_loop(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(L::WAIT_VBLANK, T::CALENDAR_INPUT)
}

/// Original: `$C187C4`.
pub fn calendar_input(m: &mut impl Machine) -> Flow {
    m.spend(32);
    blink_return(m);
    let keys = pressed(m);
    if !branch(m, keys & T::KEY_C == 0) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(16);
    if branch(m, keys & T::KEY_D != 0) {
        m.spend(JSR);
        return call(T::SET_CLOCK, T::CALENDAR_SET);
    }
    m.spend(60);
    date_fields(m);
    if date_edit(m, keys, crate::cycles::BSR) {
        push32(m, T::CALENDAR_LOOP);
        return call(T::DATE_REFRESH, T::CALENDAR_EDITED);
    }
    Flow::Goto(T::CALENDAR_LOOP)
}

/// Original: `$C1886C`.
pub fn calendar_set(m: &mut impl Machine) -> Flow {
    m.spend(4);
    let good = m.regs().d[7] as u8 == 0;
    if branch(m, good) {
        return Flow::Goto(T::CALENDAR);
    }
    m.spend(BRA);
    Flow::Goto(T::CALENDAR_LOOP)
}

// --- Interruptores (`$C18454`).

/// Original: `$C18454`.
pub fn dips(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    fix_blank(m);
    m.spend(96);
    screen(m, T::MSG_DIPS);
    let v = !m.read_u8(B::DIPSW);
    m.spend(16 + 4 + 12 + JSR);
    m.write_u8(T::SHOWN, v);
    dips_draw(m, v);
    m.write_u16(T::BLINK, 0);
    m.spend(12);
    Flow::Goto(T::DIPS_LOOP)
}

/// Original: `$C1848C`.
pub fn dips_loop(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(L::WAIT_VBLANK, T::DIPS_INPUT)
}

/// Prints them again if they change. Original: `$C18490`.
pub fn dips_input(m: &mut impl Machine) -> Flow {
    m.spend(32);
    blink_return(m);
    let leave = pressed(m) & T::KEY_C != 0;
    if !branch(m, !leave) {
        m.spend(RTS);
        return Flow::Return;
    }
    let v = !m.read_u8(B::DIPSW);
    m.spend(32);
    let shown = m.read_u8(T::SHOWN);
    if !branch(m, v == shown) {
        m.spend(36);
        m.write_u8(T::SHOWN, v);
        dips_draw(m, v);
    }
    Flow::Goto(T::DIPS_LOOP)
}

/// One line per group of switches: which ones, how they are set and what it
/// means. Original: `$C184B4`.
fn dips_draw(m: &mut impl Memory, dips: u8) {
    m.spend(72 + 52);
    let mut o = open(m);
    o.l(m, 0);
    let mut row = 0x700C;
    let mut at = T::DIP_TABLE;
    loop {
        m.spend(8);
        let mask = m.read_u16(at) as u8;
        at += 2;
        if branch(m, mask == 0) {
            break;
        }
        m.spend(48 + 44);
        let value = mask & dips;
        o.at(m, row + 0x240, 0x308);
        for k in 0..8 {
            m.spend(8 + 16);
            let mine = mask >> k & 1 != 0;
            branch(m, !mine);
            m.spend(if mine { 30 } else { 4 });
            o.b(m, if mine { b'0' + (value >> k & 1) } else { b'.' });
        }
        m.spend(dbra(8));
        o.w(m, 0xFF00);
        o.w(m, 3);
        o.w(m, row + 0x380);
        o.w(m, 0xA);
        loop {
            m.spend(8);
            let option = m.read_u16(at);
            at += 2;
            if branch(m, option & 0x8000 != 0) {
                break;
            }
            m.spend(4);
            if !branch(m, option as u8 != value) {
                m.spend(24);
                row += 2;
                o.copy(m, at, 1);
            }
            m.spend(18);
            at += 4;
        }
    }
    o.w(m, 0);
    close(m, o);
}

// --- Exit (`$C18402`).

/// Resets the machine; if the test switch is on, asks to turn it off first.
/// Original: `$C18402`.
pub fn leave(m: &mut impl Machine) -> Flow {
    let off = m.read_u8(B::DIPSW) & 1 != 0;
    m.spend(24);
    if branch(m, off) {
        m.spend(JMP_ABS);
        return Flow::Goto(T::RESET);
    }
    m.spend(JSR);
    fix_blank(m);
    m.spend(68);
    messages(m, &[T::MSG_LEAVE]);
    Flow::Goto(T::LEAVE_WAIT)
}

/// Original: `$C1842A`.
pub fn leave_wait(m: &mut impl Machine) -> Flow {
    let on = m.read_u8(B::DIPSW) & 1 == 0;
    m.spend(24);
    if branch(m, on) {
        return Flow::Wait;
    }
    m.spend(JMP_ABS);
    Flow::Goto(T::RESET)
}

// --- No games.

/// With no game installed it goes to the machine test, unless the service
/// button is pressed and there is a service card to restore the books from
/// ([`super::bios_service`]). Original: `$C10D66`.
pub fn no_game(m: &mut impl Machine) -> Flow {
    let service = m.read_u8(B::STATUS_A) & 4 == 0;
    m.spend(24);
    if !branch(m, !service) {
        m.spend(JSR);
        let card = super::bios_service::service_card(m);
        m.spend(4);
        if !branch(m, !card) {
            m.spend(JMP_ABS);
            return Flow::Goto(T::CLEAR_START[2]);
        }
    }
    m.spend(JMP_ABS);
    Flow::Goto(T::CLEAR_START[1])
}

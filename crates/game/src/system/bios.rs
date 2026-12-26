//! Console BIOS routines called by the game: clearing the fix layer, the
//! message queue, credits, the vblank reading of pads and coins, and the memory
//! card.
//!
//! The BIOS is not part of the game and has not been decompiled: this
//! reproduces the disassembled `asia-s3`. Where the original leaves for another
//! part of the BIOS without returning (`jmp` to the main loop, the test mode or
//! the card), the routine returns the address and leaves on the stack the
//! return addresses the original would have left, so that the BIOS code can go
//! on.
//!
//! Original: vectors `$C00438` (`SYSTEM_INT1`), `$C0044A` (`SYSTEM_IO`),
//! `$C00450` (`CREDIT_CHECK`), `$C00468` (`CARD`), `$C0046E` (`CARD_ERROR`),
//! `$C004C2` (`FIX_CLEAR`) and `$C004CE` (`MESS_OUT`), with their subroutines
//! `$C1067A`-`$C11D7E` and `$C16ED0`-`$C1747E`.
//!
//! Timing: each routine counts ([`Memory::spend`]) the cycles of the original
//! on the path taken. The time the BIOS takes in the vblank decides which
//! frames are late; with other timings a recording no longer matches the game.
//! The bridge counts the calls to the game.

use crate::layout::{bios_card as C, bios_code as B, bios_ram, hw, routine};
use crate::mem::{Flow, Machine, Memory};

// Cycles of the control instructions (see `crate::cycles`).
use crate::cycles::{BRA, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BSR, JSR, RTE, RTS};
/// The `jmp` of each vector.
pub const VECTOR_JMP: u32 = crate::cycles::JMP_ABS;
/// The delay at `$C17066` (three `bsr` to six `nop` and a fourth pass through
/// them).
const PAD_DELAY: u32 = 3 * (BSR + 6 * 4 + RTS) + 6 * 4 + RTS;

fn cy(m: &mut impl Memory, n: u32) {
    m.spend(n);
}

/// Jump to another part of the BIOS, without returning.
pub(super) type Jump = Option<u32>;

/// If the subroutine has jumped, leaves with the same jump.
macro_rules! or_jump {
    ($e:expr) => {
        if let Some(to) = $e {
            return Some(to);
        }
    };
}

/// `jsr` to a subroutine that may not return: keeps the return address on the
/// stack meanwhile and, if it jumps, leaves it there like the original.
pub(super) fn jsr<M: Machine>(m: &mut M, ret: u32, f: impl FnOnce(&mut M) -> Jump) -> Jump {
    let sp = m.stack_pointer().wrapping_sub(4);
    m.set_stack_pointer(sp);
    m.write_u32(sp, ret);
    let j = f(m);
    if j.is_none() {
        m.set_stack_pointer(sp.wrapping_add(4));
    }
    j
}

/// Sets `a5` = BIOS RAM before jumping (the target code uses it).
fn jump_with_a5(m: &mut impl Machine, to: u32) -> Jump {
    let mut r = m.regs();
    r.a[5] = B::RAM;
    m.set_regs(r);
    Some(to)
}

fn flow(j: Jump) -> Flow {
    j.map_or(Flow::Return, Flow::Goto)
}

/// BCD subtraction of a byte (`sbcd`, with MAME's 68000 semantics). Returns the
/// result and the borrow.
pub fn bcd_sub(dst: u8, src: u8, x: bool) -> (u8, bool) {
    let (a, b, xc) = (u16::from(src), u16::from(dst), u16::from(x));
    let low = (dst & 0x0F).wrapping_sub(src & 0x0F).wrapping_sub(u8::from(x));
    let r1 = b.wrapping_sub(a).wrapping_sub(xc);
    let mut r = if low & 0x10 != 0 { r1.wrapping_sub(6) } else { r1 };
    if r1 & 0x100 != 0 {
        r = r.wrapping_sub(0x60);
    }
    (r as u8, r & 0x300 != 0)
}

/// BCD addition of a byte (`abcd`, with MAME's 68000 semantics).
pub fn bcd_add(dst: u8, src: u8, x: bool) -> (u8, bool) {
    let (a, b, xc) = (u16::from(src), u16::from(dst), u16::from(x));
    let r1 = b + a + xc;
    let mut r = if (b & 0x0F) + (a & 0x0F) + xc > 9 { r1 + 6 } else { r1 };
    if r > 0x9F {
        r += 0x60;
    }
    (r as u8, r & 0x300 != 0)
}

/// `move.w d0,(a0)` / `dbra` loop at `$C16F04` (with its `rts`).
fn fill_fix(m: &mut impl Memory, v: u16, n: u16) {
    for i in 0..n {
        m.write_u16(hw::VRAM_RW, v);
        cy(m, 8 + if i + 1 < n { BT } else { 14 });
    }
    cy(m, RTS);
}

/// Clears the fix layer: the visible area to `$FF` and the border columns to
/// `$20`. Original: `FIX_CLEAR` (`$C16ED0`).
pub fn fix_clear(m: &mut impl Memory) {
    cy(m, 20);
    m.write_u16(hw::VRAM_MOD, 1);
    cy(m, 12);
    m.write_u16(hw::VRAM_ADDR, B::FIX_BODY.0);
    cy(m, 12 + 4 + 4 + JSR);
    fill_fix(m, B::FIX_BODY.1, B::FIX_BODY.2);
    cy(m, 4 + 4 + JSR);
    fill_fix(m, B::FIX_EDGE.1, B::FIX_EDGE_LEN);
    m.write_u16(hw::VRAM_ADDR, B::FIX_EDGE.0);
    cy(m, 12 + 4);
    fill_fix(m, B::FIX_EDGE.1, B::FIX_EDGE_LEN);
}

/// State of the `MESS_OUT` interpreter (registers kept from one command to the
/// next; `a2`, `d5` and `d6` start with whatever the caller had, and commands 5
/// and 6 use them as they are).
struct Mess {
    a1: u32,
    a2: u32,
    d5: u32,
    d6: u32,
}

impl Mess {
    /// Writes a string from `a2` with the format in `d5`: bit 17 = words, bit
    /// 16 = fixed length (otherwise up to the terminator `d5.b` / `d5.w`); for
    /// bytes, `d5` gives the high byte. Original: `$C173AA`.
    fn string(&mut self, m: &mut impl Memory) {
        let d5 = self.d5;
        cy(m, 8);
        if d5 & 1 << 17 != 0 {
            cy(m, BT + 4 + 8);
            if d5 & 1 << 16 != 0 {
                cy(m, BT);
                let mut n = d5 as u16;
                loop {
                    let w = m.read_u16(self.a2);
                    self.a2 += 2;
                    m.write_u16(hw::VRAM_RW, w);
                    n = n.wrapping_sub(1);
                    cy(m, 12 + 4);
                    if n == 0 {
                        cy(m, BN);
                        break;
                    }
                    cy(m, BT);
                }
            } else {
                cy(m, BN);
                loop {
                    let w = m.read_u16(self.a2);
                    self.a2 += 2;
                    cy(m, 8 + 4);
                    if w == d5 as u16 {
                        cy(m, BT);
                        break;
                    }
                    cy(m, BN);
                    m.write_u16(hw::VRAM_RW, w);
                    cy(m, 8 + BT);
                }
            }
        } else {
            cy(m, BN + 4 + 4 + 8);
            let hi = d5 as u16 & 0xFF00;
            if d5 & 1 << 16 != 0 {
                cy(m, BT);
                let mut n = d5 as u8;
                loop {
                    let b = m.read_u8(self.a2);
                    self.a2 += 1;
                    cy(m, 8);
                    m.write_u16(hw::VRAM_RW, hi | u16::from(b));
                    n = n.wrapping_sub(1);
                    cy(m, 8 + 4);
                    if n == 0 {
                        cy(m, BN);
                        break;
                    }
                    cy(m, BT);
                }
            } else {
                cy(m, BN);
                loop {
                    let b = m.read_u8(self.a2);
                    self.a2 += 1;
                    cy(m, 8 + 4);
                    if b == d5 as u8 {
                        cy(m, BT);
                        break;
                    }
                    cy(m, BN);
                    m.write_u16(hw::VRAM_RW, hi | u16::from(b));
                    cy(m, 8 + BT);
                }
            }
        }
        cy(m, RTS);
    }

    /// Two-row text (top and bottom half of each letter) with high byte `hi`,
    /// up to `$FF`; `mapped` converts ASCII to the BIOS character set.
    /// Original: `$C173E8` / `$C1744E`.
    fn text(&mut self, m: &mut impl Memory, hi: u8, mapped: bool) {
        // Frame: `move.w`, `move.b`, `lsl.w #8`, two rows (`movea`, `jsr`;
        // between them `addq`, `move.w`, `addi`) and the final rounding.
        m.write_u16(hw::VRAM_MOD, 0x20);
        cy(m, 12 + 4 + 22 + 4 + JSR);
        let mut d2 = u16::from(hi) << 8;
        for row in 0..2 {
            if row == 1 {
                self.d6 = (self.d6 & 0xFFFF_0000) | u32::from((self.d6 as u16).wrapping_add(1));
                cy(m, 4);
                m.write_u16(hw::VRAM_ADDR, self.d6 as u16);
                cy(m, 8 + 4 + 8 + JSR);
                d2 = d2.wrapping_add(0x100);
            }
            self.a2 = self.a1;
            loop {
                let b = m.read_u8(self.a2);
                self.a2 += 1;
                d2 = (d2 & 0xFF00) | u16::from(b);
                cy(m, 8 + 8);
                if b == 0xFF {
                    cy(m, BT + RTS);
                    break;
                }
                cy(m, BN);
                if !mapped {
                    m.write_u16(hw::VRAM_RW, d2);
                    cy(m, 8 + BT);
                    continue;
                }
                cy(m, 8);
                let c = if b < 0x20 {
                    cy(m, BT);
                    b.wrapping_add(0x80)
                } else if b < 0x60 || b & 0x80 != 0 {
                    cy(m, if b < 0x60 { BN + 8 + BT } else { BN + 8 + BN + 4 + BT });
                    m.write_u16(hw::VRAM_RW, d2);
                    cy(m, 8 + BT);
                    continue;
                } else {
                    cy(m, BN + 8 + BN + 4 + BN + 8);
                    b.wrapping_sub(0x40).wrapping_add(0x80)
                };
                d2 = (d2 & 0xFF00) | u16::from(c);
                let mut w = d2 & 0xF0FF;
                cy(m, 8 + 4 + 8 + 8);
                if d2 & 0x100 == 0 {
                    w = (w & 0xFF00) | u16::from((w as u8).wrapping_add(0x40));
                    cy(m, BN + 8);
                } else {
                    cy(m, BT);
                }
                m.write_u16(hw::VRAM_RW, w);
                cy(m, 8 + BT);
            }
        }
        cy(m, 4 + 4 + 8 + 4 + RTS);
        self.a1 = (self.a2 + 1) & !1;
    }
}

/// Runs the BIOS message queue (`MESS_END` > `MESS_QUEUE`): each entry points
/// to commands (0 = the commands follow) of two bytes (parameter, command) that
/// write to the fix layer. Empties the queue at the end. Original: `MESS_OUT`
/// (`$C17290`).
pub fn mess_out(m: &mut impl Machine) {
    cy(m, 16);
    if m.read_u8(B::MESS_BUSY) != 0 {
        cy(m, BT + RTS);
        return;
    }
    cy(m, BN + 16 + 20 + 20 + 20 + 16);
    let busy = m.read_u8(B::MESS_BUSY);
    m.write_u8(B::MESS_BUSY, busy.wrapping_add(1));
    m.write_u32(B::MESS_STACK_PTR, B::MESS_STACK);
    let r = m.regs();
    let mut s = Mess { a1: 0, a2: r.a[2], d5: r.d[5], d6: r.d[6] };
    let mut a0 = B::MESS_QUEUE;
    'queue: loop {
        // `cmpa.l MESS_END,a0` / `bcs`.
        cy(m, 22);
        if a0 >= m.read_u32(B::MESS_END) {
            cy(m, BN);
            break;
        }
        cy(m, BT + 12 + 4);
        s.a1 = m.read_u32(a0);
        a0 += 4;
        let inline = s.a1 == 0;
        if inline {
            s.a1 = a0;
            cy(m, BN + 4);
        } else {
            cy(m, BT);
        }
        loop {
            let d1 = m.read_u8(s.a1);
            let cmd = m.read_u8(s.a1 + 1);
            s.a1 += 2;
            cy(m, 8 + 4 + 8 + 8);
            if cmd >= 14 {
                cy(m, BT);
            } else {
                // `bcc` not taken, `lsl.w`, `movea.l` from the table,
                // `jsr (a3)` and (except command 0, on return) the `bra`.
                cy(m, BN + 10 + 18 + JSR);
            }
            match cmd {
                0 => {
                    if inline {
                        a0 = s.a1;
                    }
                    cy(m, 4 + if inline { BN + 4 } else { BT } + 12 + RTS);
                    continue 'queue;
                }
                1 => {
                    s.d5 = (u32::from(d1) << 16) | u32::from(m.read_u16(s.a1));
                    s.a1 += 2;
                    cy(m, 4 + 4 + 8 + RTS);
                }
                2 => {
                    cy(m, 4);
                    m.write_u16(hw::VRAM_MOD, d1 as i8 as u16);
                    cy(m, 12 + RTS);
                }
                3 => {
                    s.d6 = (s.d6 & 0xFFFF_0000) | u32::from(m.read_u16(s.a1));
                    s.a1 += 2;
                    cy(m, 8);
                    m.write_u16(hw::VRAM_ADDR, s.d6 as u16);
                    cy(m, 8 + RTS);
                }
                4 => {
                    s.a2 = m.read_u32(s.a1);
                    s.a1 += 4;
                    cy(m, 12 + 4 + BSR);
                    s.string(m);
                    cy(m, 4 + BT + RTS);
                }
                5 => {
                    let add = m.read_u16(s.a1);
                    s.a1 += 2;
                    s.d6 = (s.d6 & 0xFFFF_0000) | u32::from((s.d6 as u16).wrapping_add(add));
                    cy(m, 8);
                    m.write_u16(hw::VRAM_ADDR, s.d6 as u16);
                    cy(m, 8 + RTS);
                }
                // Uses the `a2` left by the previous command.
                6 => s.string(m),
                7 => {
                    s.a2 = s.a1;
                    cy(m, 4 + 4 + BT + BSR);
                    s.string(m);
                    cy(m, 4 + BN + 4 + 4 + 8 + 4 + RTS);
                    s.a1 = (s.a2 + 1) & !1;
                }
                8 => s.text(m, d1, false),
                9 => s.text(m, d1, true),
                10 => {
                    let to = m.read_u32(s.a1);
                    s.a1 += 4;
                    let sp = m.read_u32(B::MESS_STACK_PTR);
                    m.write_u32(sp, s.a1);
                    m.write_u32(B::MESS_STACK_PTR, sp + 4);
                    s.a1 = to;
                    cy(m, 12 + 20 + 12 + 20 + 4 + RTS);
                }
                11 => {
                    let sp = m.read_u32(B::MESS_STACK_PTR).wrapping_sub(4);
                    s.a1 = m.read_u32(sp);
                    m.write_u32(B::MESS_STACK_PTR, sp);
                    cy(m, 20 + 14 + 20 + RTS);
                }
                12 | 13 => {
                    let mut w = m.read_u16(s.a1);
                    s.a1 += 2;
                    let mut n = d1;
                    cy(m, 8);
                    loop {
                        m.write_u16(hw::VRAM_RW, w);
                        if cmd == 13 {
                            w = (w & 0xFF00) | u16::from((w as u8).wrapping_add(1));
                        }
                        n = n.wrapping_sub(1);
                        cy(m, 8 + 4 + if cmd == 13 { 4 } else { 0 });
                        if n == 0 {
                            cy(m, BN);
                            break;
                        }
                        cy(m, BT);
                    }
                    cy(m, RTS);
                }
                // Unknown command: the queue is abandoned.
                _ => break 'queue,
            }
            cy(m, BT);
        }
    }
    m.write_u32(B::MESS_END, B::MESS_QUEUE);
    m.write_u8(B::MESS_BUSY, 0);
    cy(m, 20 + 16 + RTS);
}

/// Subtracts `need` credits (BCD) from `left`; if there are not enough, cancels
/// the request `req` and returns 0. Original: `$C10808` (counts from the
/// `bcc`).
fn take_credits(m: &mut impl Memory, req: u32, need: u8, left: u8) -> u8 {
    let (r, borrow) = bcd_sub(left, need, false);
    if !borrow {
        cy(m, BT + RTS);
        return r;
    }
    m.write_u8(req, 0);
    cy(m, BN + 4 + 8 + RTS);
    0
}

/// On arcade machines, cancels the credit requests in
/// `bios_ram::CREDIT_REQUEST` that cannot be paid (on the title screen, if
/// player 1 is not asking, player 2 needs twice as many). Does nothing on a
/// console. Original: `CREDIT_CHECK` (`$C107CE`).
pub fn credit_check(m: &mut impl Memory) {
    cy(m, 20 + 12);
    if m.read_u8(bios_ram::MVS_FLAG) == 0 {
        cy(m, BT + RTS);
        return;
    }
    cy(m, BN + 12);
    m.write_u16(bios_ram::CREDIT_REQUEST[2], 0);
    let dips = m.read_u8(B::DIPSW);
    cy(m, 16 + 8);
    if dips & B::DIP_COIN_CHUTES == 0 {
        cy(m, BT + RTS);
        return;
    }
    cy(m, BN + 16 + 16 + 16);
    let left = m.read_u8(B::CREDITS);
    let [p1, p2, ..] = bios_ram::CREDIT_REQUEST;
    let doubled = if m.read_u8(bios_ram::USER_MODE) == bios_ram::USER_MODE_ATTRACT {
        cy(m, BN + 8);
        let none = m.read_u8(p1) == 0;
        cy(m, if none { BT } else { BN });
        none
    } else {
        cy(m, BT);
        false
    };
    if doubled {
        let need = m.read_u8(p2);
        let (need, _) = bcd_add(need, need, false);
        // `addq`, `sub.b`, `move.b`, `abcd`, `bra` into the middle of
        // `$C10808`.
        cy(m, 8 + 4 + 8 + 6 + BT + 4 + 6);
        take_credits(m, p2, need, left);
    } else {
        let need = m.read_u8(p1);
        cy(m, JSR + 8 + 4 + 6);
        let left = take_credits(m, p1, need, left);
        let need = m.read_u8(p2);
        cy(m, 8 + 8 + 4 + 6);
        take_credits(m, p2, need, left);
    }
}

/// Vblank reading of pads, coins and start buttons. Original: `SYSTEM_IO`
/// (`$C1067A`).
pub fn system_io(m: &mut impl Machine) -> Jump {
    cy(m, 20 + 16 + JSR);
    let n = m.read_u32(B::FRAME_COUNT);
    m.write_u32(B::FRAME_COUNT, n.wrapping_add(1));
    or_jump!(jsr(m, B::RET_IO_COINS, coins));
    cy(m, JSR);
    pads(m);
    // (Here the original does a `tst.w` of its own ROM and a `bne` to the next
    // instruction: no effect but the time.)
    cy(m, 16 + BT + 12);
    let lock = m.read_u8(B::START_LOCK) as i8;
    if lock < 0 {
        cy(m, BT);
    } else if lock > 0 {
        cy(m, BN + BN + 12 + BT);
        m.write_u8(B::START_LOCK, (lock - 1) as u8);
    } else {
        cy(m, BN + BT + 12);
        if m.read_u8(bios_ram::SYSTEM_MODE) & bios_ram::SYSTEM_MODE_GAME != 0 {
            cy(m, BN + JSR);
            start_buttons(m);
            cy(m, JSR);
            or_jump!(jsr(m, B::RET_IO_START, title_start));
        } else {
            cy(m, BT);
        }
    }
    cy(m, 12);
    if m.read_u8(bios_ram::MVS_FLAG) == 0 {
        cy(m, BT + RTS);
        return None;
    }
    cy(m, BN + 16);
    if m.read_u8(bios_ram::USER_MODE) != bios_ram::USER_MODE_GAME {
        cy(m, BT + RTS);
        return None;
    }
    cy(m, BN + JSR);
    play_time(m);
    cy(m, RTS);
    None
}

/// Vblank while the BIOS is in charge: messages and `SYSTEM_IO` (unless
/// disabled). Original: `SYSTEM_INT1` (`$C10646`).
pub fn system_int1(m: &mut impl Machine) -> Flow {
    m.write_u16(hw::IRQ_ACK, hw::IRQ_ACK_VBLANK);
    cy(m, 16);
    let d0 = m.regs().d[0] as u8;
    m.write_u8(hw::WATCHDOG, d0);
    cy(m, 16 + 16);
    if m.read_u8(B::INT1_OFF) == 0 {
        // movem.l d0-d7/a0-a6,-(a7)
        let r = m.regs();
        let sp = m.stack_pointer();
        let saved = sp.wrapping_sub(60);
        for (i, v) in r.d.iter().chain(r.a.iter()).enumerate() {
            m.write_u32(saved + i as u32 * 4, *v);
        }
        m.set_stack_pointer(saved);
        cy(m, BN + 20 + JSR);
        mess_out(m);
        m.set_regs(r);
        cy(m, JSR);
        if let Some(to) = jsr(m, B::RET_INT1_IO, system_io) {
            return Flow::Goto(to);
        }
        m.set_stack_pointer(sp);
        m.set_regs(r);
        m.write_u8(B::VBLANK_WAIT, 0);
        cy(m, 16 + 20);
    } else {
        cy(m, BT);
    }
    let n = m.read_u8(B::INT1_COUNT);
    m.write_u8(B::INT1_COUNT, n.wrapping_add(1));
    cy(m, 16 + RTE);
    Flow::ReturnFromInterrupt
}

/// Coins, test button, counters and lamps of the arcade machine (nothing on a
/// console). Original: `$C1167E`.
fn coins(m: &mut impl Machine) -> Jump {
    cy(m, 12);
    if m.read_u8(bios_ram::MVS_FLAG) == 0 {
        cy(m, BN + RTS);
        return None;
    }
    // (`cmpi.b #1,STATE` followed by `bra`: a comparison with no effect.)
    cy(m, BT + 16 + BT + 12);
    if m.read_u8(B::NO_LEDS) == 0 {
        cy(m, BN);
        m.write_u8(B::LED_LATCH, 0xFF);
        cy(m, 16);
    } else {
        cy(m, BT);
    }
    cy(m, 12);
    if m.read_u8(B::STATE) == 0 {
        cy(m, BT);
    } else {
        cy(m, BN + 20);
        if m.read_u8(B::COUNTER_PULSE) & 0x10 != 0 {
            cy(m, BT);
        } else {
            cy(m, BN + JSR);
            or_jump!(jsr(m, B::RET_COINS_CARD, card_save));
            let dips = m.read_u8(B::DIPSW);
            cy(m, 16 + 8);
            if dips & B::DIP_FREEZE != 0 {
                cy(m, BT);
            } else {
                // Frozen by the DIP switch: waits feeding the watchdog (with
                // interrupts off).
                cy(m, BN + 6 + 12);
                while {
                    m.write_u8(B::DIPSW, 0);
                    cy(m, 16);
                    let dips = m.read_u8(B::DIPSW);
                    cy(m, 16 + 8);
                    dips & B::DIP_FREEZE == 0
                } {
                    cy(m, BT);
                }
                cy(m, BN + 12);
            }
        }
    }
    m.write_u8(B::SRAM_UNLOCK, 0);
    cy(m, 16 + 20);
    let test = !m.read_u8(B::SYSTYPE);
    let prev = m.read_u8(B::TEST_PREV);
    m.write_u8(B::TEST_PREV, test);
    let edge = (prev ^ test) & test;
    m.write_u8(B::TEST_EDGE, edge);
    cy(m, 16 + 4 + 12 + 12 + 4 + 4 + 12 + 12);
    if m.read_u8(B::STATE) == 0 {
        cy(m, BT);
    } else {
        cy(m, BN + 8);
        if edge & B::SYSTYPE_TEST != 0 {
            cy(m, BN + 8);
            return Some(B::TEST_MODE);
        }
        cy(m, BT);
    }
    let now = !m.read_u8(B::STATUS_A);
    let older = m.read_u8(B::COIN_PREV2);
    let prev = m.read_u8(B::COIN_PREV);
    m.write_u8(B::COIN_PREV2, prev);
    m.write_u8(B::COIN_PREV, now);
    m.write_u8(B::COIN_EDGE, (now ^ prev) & now);
    // A coin that shows up after two frames with the slot clear is accepted.
    let inserted = !(older | prev) & now;
    let books = (m.read_u32(B::BOOK_COINS[0]), m.read_u32(B::BOOK_COINS[1]));
    cy(m, 16 + 4 + 12 * 4 + 4 * 4 + 12 + 4 + 4 * 4 + 16 * 4 + JSR);
    let mut any = coin_slot(m, inserted, 0, books);
    cy(m, 4 + 4 + 4 + 8 + JSR);
    any |= coin_slot(m, inserted, 1, books);
    cy(m, JSR);
    any |= service_credit(m, books);
    cy(m, 4);
    if any {
        cy(m, BN + 20 + 12);
        let reset = m.read_u16(B::COMPULSION_RESET);
        m.write_u16(bios_ram::COMPULSION_TIMER, reset);
        let n = m.read_u8(B::COIN_SOUNDS);
        m.write_u8(B::COIN_SOUNDS, n.wrapping_add(1));
    } else {
        cy(m, BT);
    }
    cy(m, JSR);
    coin_sound(m);
    cy(m, 12);
    if m.read_u8(B::NO_BOOKKEEPING) == 0 {
        cy(m, BN);
        counters(m);
    } else {
        cy(m, BT);
    }
    cy(m, JSR);
    clock(m);
    cy(m, 12);
    if m.read_u8(B::NO_LEDS) == 0 {
        cy(m, BN + 12 + 4 + 16);
        let (credits, latch) = if m.read_u8(B::CREDIT_DISPLAY_P2) & 1 != 0 {
            cy(m, BN + 12 + 4);
            (m.read_u8(B::CREDITS + 1), 0xDF)
        } else {
            cy(m, BT);
            (m.read_u8(B::CREDITS), 0xEF)
        };
        cy(m, 4);
        m.write_u8(B::LED_DATA, !credits);
        cy(m, 16 + JSR);
        sram_lock(m);
        m.write_u8(B::LED_LATCH, latch);
        cy(m, 16);
    } else {
        cy(m, BT);
    }
    cy(m, RTS);
    None
}

/// Coin in slot `slot` (0 / 1): counts it and, on reaching the coins per
/// credit, adds the credits (BCD, up to 99). Original: `$C11870`.
fn coin_slot(m: &mut impl Memory, inserted: u8, slot: u32, books: (u32, u32)) -> bool {
    cy(m, 4);
    if inserted & (1 << slot) == 0 {
        cy(m, BT + RTS);
        return false;
    }
    cy(m, BN + 4 + 14 + 14 + 12);
    let count = B::COINS + slot;
    let c = m.read_u8(count).wrapping_add(1);
    m.write_u8(count, c);
    let t = m.read_u8(count + B::COINS_TOTAL).wrapping_add(1);
    m.write_u8(count + B::COINS_TOTAL, t);
    if m.read_u8(B::NO_BOOKKEEPING) == 0 {
        cy(m, BN + 18 + 18);
        let off = 4 + slot * 4;
        for book in [books.0, books.1] {
            let v = m.read_u32(book + off);
            m.write_u32(book + off, v.wrapping_add(1));
        }
    } else {
        cy(m, BT);
    }
    cy(m, 14 + 8);
    let rate = B::COIN_RATE + slot * 2;
    let c = m.read_u8(count);
    let need = m.read_u8(rate);
    if c < need {
        cy(m, BT + RTS);
        return true;
    }
    cy(m, BN + 14 + 4 + 12 + 12 + 6);
    m.write_u8(count, c - need);
    let gain = m.read_u8(rate + 1);
    let credits = m.read_u8(B::CREDITS);
    let (sum, carry) = bcd_add(gain, credits, false);
    cy(m, if carry { BN + 4 } else { BT } + 12 + RTS);
    m.write_u8(B::CREDITS, if carry { B::CREDITS_MAX } else { sum });
    true
}

/// Service button: one free credit. Original: `$C118B0`.
fn service_credit(m: &mut impl Memory, books: (u32, u32)) -> bool {
    cy(m, 16);
    if m.read_u8(B::COIN_EDGE) & (1 << B::COIN_EDGE_SERVICE) == 0 {
        cy(m, BT + RTS);
        return false;
    }
    cy(m, BN + 4 + 12);
    if m.read_u8(B::NO_BOOKKEEPING) == 0 {
        cy(m, BN + 16 + 16);
        for book in [books.0, books.1] {
            let v = m.read_u32(book + B::BOOK_SERVICE);
            m.write_u32(book + B::BOOK_SERVICE, v.wrapping_add(1));
        }
    } else {
        cy(m, BT);
    }
    let credits = m.read_u8(B::CREDITS);
    let (sum, carry) = bcd_add(credits, 1, false);
    cy(m, 4 + 12 + 6 + if carry { BN + 4 } else { BT } + 12 + RTS);
    m.write_u8(B::CREDITS, if carry { B::CREDITS_MAX } else { sum });
    true
}

/// Pending coin sound: asks the game for it (or stops the sound if disabled).
/// Original: `$C1199E`.
fn coin_sound(m: &mut impl Machine) {
    cy(m, 12);
    if m.read_u8(B::START_LOCK) != 0 {
        cy(m, BT + RTS);
        return;
    }
    cy(m, BN + 16);
    if m.read_u8(B::STATE) < 2 {
        cy(m, BT + RTS);
        return;
    }
    cy(m, BN + 12);
    if m.read_u8(B::SOUND_BUSY) != 0 {
        cy(m, BT + RTS);
        return;
    }
    cy(m, BN + 12);
    if m.read_u8(B::COIN_SOUNDS) == 0 {
        cy(m, BT + RTS);
        return;
    }
    cy(m, BN + 12 + 12);
    let n = m.read_u8(B::COIN_SOUNDS);
    m.write_u8(B::COIN_SOUNDS, n - 1);
    if m.read_u8(B::SOUND_OFF) != 0 {
        cy(m, BN);
        m.write_u8(B::SOUND, B::SOUND_STOP);
        cy(m, 16 + BT + RTS);
    } else {
        cy(m, BT + JSR);
        m.call(routine::HEADER_COIN_SOUND);
        // On return, `lea` of `a4` and `a5`.
        cy(m, 20 + 20 + RTS);
    }
}

/// Pulses of the mechanical coin counters. Original: `$C117A0`.
fn counters(m: &mut impl Memory) {
    cy(m, 12);
    let pulse = m.read_u8(B::COUNTER_PULSE);
    if pulse != 0 {
        cy(m, BN + 20 + 4 + 12 + 4 + 4 + 12 + 8);
        let idx = u32::from(m.read_u8(B::COUNTER_INDEX)) * 2;
        let left = pulse - 1;
        m.write_u8(B::COUNTER_PULSE, left);
        let v = left & B::COUNTER_PULSE_ON;
        let base = if v != 0 { B::COUNTERS[1] } else { B::COUNTERS[0] };
        cy(m, if v != 0 { BN + 20 } else { BT });
        m.write_u8(base + idx, v);
        cy(m, 14 + BT);
        return;
    }
    cy(m, BT + 4 + 16);
    for i in 0..2 {
        let pending = B::COUNTER_PENDING + i;
        let n = m.read_u8(pending);
        cy(m, 14);
        if n != 0 {
            cy(m, BN + 14 + 12 + 12 + BT);
            m.write_u8(pending, n - 1);
            m.write_u8(B::COUNTER_INDEX, i as u8);
            m.write_u8(B::COUNTER_PULSE, B::COUNTER_PULSE_FRAMES);
            return;
        }
        cy(m, BT + 4 + 8 + if i == 0 { BT } else { BN });
    }
}

/// Bookkeeping clock (frames, seconds, minutes, quarters of an hour). Original:
/// `$C1182A`.
fn clock(m: &mut impl Memory) {
    let [hours, minutes, seconds, frames] = B::CLOCK;
    cy(m, 12);
    let f = m.read_u8(frames).wrapping_sub(1);
    m.write_u8(frames, f);
    if f != 0 {
        cy(m, BT + RTS);
        return;
    }
    cy(m, BN + 12);
    m.write_u8(frames, B::CLOCK_UNIT);
    for unit in [seconds, minutes] {
        cy(m, 12 + 16);
        let v = m.read_u8(unit).wrapping_add(1);
        m.write_u8(unit, v);
        if v < B::CLOCK_UNIT {
            cy(m, BT + RTS);
            return;
        }
        cy(m, BN + 12);
        m.write_u8(unit, 0);
    }
    cy(m, 12 + 16);
    let h = m.read_u8(hours).wrapping_add(4);
    m.write_u8(hours, h);
    if h >= B::CLOCK_HOURS_END {
        cy(m, BN + 12);
        m.write_u8(hours, 0);
    } else {
        cy(m, BT);
    }
    cy(m, RTS);
}

/// Locks the backup RAM again (unless disabled). Original: `$C11190`.
fn sram_lock(m: &mut impl Memory) {
    cy(m, 16);
    if m.read_u8(B::NO_SRAM_LOCK) == 0 {
        cy(m, BN);
        m.write_u8(B::SRAM_LOCK, 0);
        cy(m, 16);
    } else {
        cy(m, BT);
    }
    cy(m, RTS);
}

/// With the card inserted and SELECT pressed on an arcade machine, checks
/// whether it is a service card, to which the backup RAM is dumped. Original:
/// `$C119E2`.
fn card_save(m: &mut impl Machine) -> Jump {
    cy(m, 16);
    if m.read_u8(B::STATE) == 1 {
        cy(m, BT);
    } else {
        cy(m, BN + 16);
        if m.read_u8(bios_ram::USER_MODE) != bios_ram::USER_MODE_ATTRACT {
            cy(m, BT + RTS);
            return None;
        }
        cy(m, BN);
    }
    let status = m.read_u8(B::STATUS_B);
    cy(m, 16 + 8);
    if status & B::STATUS_B_NO_CARD != 0 {
        cy(m, BN + RTS);
        return None;
    }
    cy(m, BT + 16);
    if m.read_u8(B::STATUS_EDGE) & 2 == 0 {
        cy(m, BT + RTS);
        return None;
    }
    // Only with a service card (version `$2x`), which ours is not.
    cy(m, BN + 76);
    for k in 0..8 {
        cy(m, 16);
        let want = m.read_u8(C::SIGNATURE + k);
        if m.read_u16(C::BASE + C::HDR_SIGNATURE + k * 4) as u8 != want {
            cy(m, BT + RTS);
            return None;
        }
        cy(m, BN + 8 + if k < 7 { BRA } else { 14 });
    }
    cy(m, 28);
    if m.read_u16(C::BASE + C::VERSION) as u8 & 0xF0 != C::VERSION_SERVICE {
        cy(m, BT + RTS);
        return None;
    }
    // Continues in `bios_service::dump`.
    cy(m, BN);
    let mut r = m.regs();
    r.a[4] = 0xD0_8000;
    r.a[6] = C::BASE;
    m.set_regs(r);
    jump_with_a5(m, C::SERVICE_DUMP)
}

/// Reads the four pads, START and SELECT. Each read happens on its own cycle:
/// when it falls on a frame edge, that decides which buttons it sees. Original:
/// `$C17080`.
fn pads(m: &mut impl Machine) {
    // The high bytes of d4-d6 are the caller's; only the multi-type pads use
    // them.
    let r = m.regs();
    cy(m, 20 + 16 + 20 + 4);
    m.write_u8(B::POUTPUT, B::PAD_SELECT[0]);
    cy(m, 8 + BSR + PAD_DELAY);
    let hi = m.read_u8(B::STATUS_B) << 4;
    cy(m, 16);
    let mut d5 = (r.d[5] & !0xFF) | u32::from(m.read_u8(B::P2));
    cy(m, 16 + 4);
    d5 = d5.rotate_left(16);
    d5 = (d5 & !0xFF) | u32::from(m.read_u8(B::P1));
    cy(m, 16 + 14);
    m.write_u8(B::POUTPUT, B::PAD_SELECT[1]);
    cy(m, 8 + BSR + PAD_DELAY);
    let lo = m.read_u8(B::STATUS_B);
    cy(m, 16);
    let mut d4 = (r.d[4] & !0xFF) | u32::from(m.read_u8(B::P2));
    cy(m, 16 + 4);
    d4 = d4.rotate_left(16);
    d4 = (d4 & !0xFF) | u32::from(m.read_u8(B::P1));
    let mut d2 = !((lo & 0x0F) | hi);
    let mut d3 = (m.read_u8(B::STATUS_PREV) ^ d2) & d2;
    let mut d6 = r.d[6];
    cy(m, 16 + 8 + 4 + 4 + 16 + 4 + 4 + 16);
    let multi = if m.read_u8(B::PAD[0]) == B::PAD_TYPE_MULTI {
        cy(m, BT);
        true
    } else {
        cy(m, BN + 16);
        let multi = m.read_u8(B::PAD[1]) == B::PAD_TYPE_MULTI;
        cy(m, if multi { BN } else { BT });
        multi
    };
    if multi {
        cy(m, JSR);
        d6 = read_multi(m, d6);
    }
    cy(m, 4 + JSR);
    pad_pair(m, B::PAD[0], 0xCF, (d4 as u8, d5 as u8), &mut d6, (&mut d2, &mut d3));
    d4 = d4.rotate_left(16);
    d5 = d5.rotate_left(16);
    d6 = d6.rotate_left(16);
    cy(m, 4 + 4 + 4 + 16 + 4 + JSR);
    pad_pair(m, B::PAD[1], 0x3F, (d4 as u8, d5 as u8), &mut d6, (&mut d2, &mut d3));
    cy(m, 16 + 4 + JSR);
    multi_start(m, B::PAD[0], 1, (&mut d2, &mut d3));
    cy(m, 16 + 4 + JSR);
    multi_start(m, B::PAD[1], 3, (&mut d2, &mut d3));
    m.write_u8(B::STATUS_PREV, d2);
    m.write_u8(B::STATUS_EDGE, d3);
    m.write_u8(B::STATUS_CUR, d2 & 0x55);
    m.write_u8(B::STATUS_PRESSED, d3 & 0x55);
    cy(m, 12 + 12 + 8 + 8 + 12 + 12);
    m.write_u8(B::POUTPUT, 0);
    cy(m, 16 + 16 + 16 + JSR);
    copy_pad(m, B::PAD[0], B::PAD_COPY[0]);
    // The second copy falls through to `$C17150`: its `rts` is this routine's.
    cy(m, 16 + 16);
    copy_pad(m, B::PAD[1], B::PAD_COPY[1]);
}

/// Extra read for multi-type pads. Original: `$C1724C`.
fn read_multi(m: &mut impl Memory, d6: u32) -> u32 {
    m.write_u8(B::POUTPUT, B::PAD_SELECT_MULTI[0]);
    cy(m, 8 + BSR + PAD_DELAY);
    let mut d6 = (d6 & !0xFF) | u32::from(m.read_u8(B::P2));
    cy(m, 16 + 4);
    d6 = d6.rotate_left(16);
    d6 = (d6 & !0xFF) | u32::from(m.read_u8(B::P1));
    cy(m, 16 + 22);
    d6 <<= 8;
    m.write_u8(B::POUTPUT, B::PAD_SELECT_MULTI[1]);
    cy(m, 8 + BSR + PAD_DELAY);
    d6 = (d6 & !0xFF) | u32::from(m.read_u8(B::P1));
    cy(m, 16 + 4);
    d6 = d6.rotate_left(16);
    d6 = (d6 & !0xFF) | u32::from(m.read_u8(B::P2));
    cy(m, 16 + 4 + RTS);
    d6.rotate_left(16)
}

/// A pad and the one sharing its port (`+12`; if there is none, it is cleared
/// and its START/SELECT bits removed with `mask`). Original: `$C171C8`.
fn pad_pair(m: &mut impl Memory, pad: u32, mask: u8, (a, b): (u8, u8), d6: &mut u32, (d2, d3): (&mut u8, &mut u8)) {
    cy(m, 12);
    if m.read_u8(pad) == B::PAD_TYPE_MULTI {
        *d2 &= mask;
        *d3 &= mask;
        cy(m, BT + 4 + 4 + 4 + JSR);
        multi_byte(m, pad + 1, *d6 as u8);
        cy(m, 4 + JSR);
        multi_byte(m, pad + 2, b);
        *d6 = (*d6 & 0xFFFF_0000) | u32::from((*d6 as u16) >> 8);
        cy(m, 22 + 4);
        multi_byte(m, pad + 3, *d6 as u8);
        return;
    }
    cy(m, BN + 4 + JSR);
    pad_update(m, pad, a);
    cy(m, 16 + 8);
    let other = pad + 2 * B::PAD_STRIDE;
    if m.read_u8(other) == 0 {
        cy(m, BT + 12 + 16 + 4 + 4 + RTS);
        m.write_u8(other + B::PAD_PREV, 0);
        m.write_u32(other + B::PAD_CUR, 0);
        *d2 &= mask;
        *d3 &= mask;
        return;
    }
    cy(m, BN + 4);
    pad_update(m, other, b);
}

/// Pad state from the read value (active low): previous, current, just pressed
/// and auto-repeat. Original: `$C171DE`.
fn pad_update(m: &mut impl Memory, pad: u32, raw: u8) {
    cy(m, 4 + 12 + 4 + 12 + 12 + 4 + 4 + 12 + RTS);
    let cur = !raw;
    let prev = m.read_u8(pad + B::PAD_CUR);
    if cur == prev {
        cy(m, BN + 12);
        let t = m.read_u8(pad + B::PAD_TIMER).wrapping_sub(1);
        m.write_u8(pad + B::PAD_TIMER, t);
        if (t as i8) >= 0 {
            cy(m, BT + 12);
            m.write_u8(pad + B::PAD_REPEAT, 0);
        } else {
            cy(m, BN + 12 + BT + 12 + BT);
            m.write_u8(pad + B::PAD_TIMER, B::PAD_REPEAT_NEXT);
            m.write_u8(pad + B::PAD_REPEAT, cur);
        }
    } else {
        cy(m, BT + 12 + 12 + BT);
        m.write_u8(pad + B::PAD_TIMER, B::PAD_REPEAT_FIRST);
        m.write_u8(pad + B::PAD_REPEAT, cur);
    }
    m.write_u8(pad + B::PAD_PREV, prev);
    m.write_u8(pad + B::PAD_CUR, cur);
    m.write_u8(pad + B::PAD_PRESSED, (cur ^ prev) & cur);
}

/// One byte of a multi-type pad: current and just pressed (`+12`). Original:
/// `$C1723A`.
fn multi_byte(m: &mut impl Memory, at: u32, raw: u8) {
    cy(m, 8 + 4 + 8 + 8 + 4 + 4 + 12 + RTS);
    let cur = !raw;
    let prev = m.read_u8(at);
    m.write_u8(at, cur);
    m.write_u8(at + 12, (cur ^ prev) & cur);
}

/// On multi-type pads START only counts with no other key pressed. Original:
/// `$C171A0`.
fn multi_start(m: &mut impl Memory, pad: u32, bit: u8, (d2, d3): (&mut u8, &mut u8)) {
    cy(m, 12);
    if m.read_u8(pad) != B::PAD_TYPE_MULTI {
        cy(m, BT + RTS);
        return;
    }
    cy(m, BN + 8);
    if *d2 & (1 << bit) == 0 {
        cy(m, BT + RTS);
        return;
    }
    cy(m, BN + 12 + 8 + 12 + 4);
    let keys = m.read_u8(pad + 3) & 0x1F;
    if m.read_u8(pad + 1) & keys != 0 {
        cy(m, BT);
    } else {
        cy(m, BN + 12 + 4);
        if m.read_u8(pad + 2) & keys == 0 {
            cy(m, BT + RTS);
            return;
        }
        cy(m, BN);
    }
    cy(m, 8 + 8 + RTS);
    *d2 &= !(1 << bit);
    *d3 &= !(1 << bit);
}

/// Copy of the pad for the game (multi-type ones are reduced to two bytes).
/// Original: `$C17150`.
fn copy_pad(m: &mut impl Memory, pad: u32, to: u32) {
    cy(m, 12);
    if m.read_u8(pad) != B::PAD_TYPE_MULTI {
        cy(m, BN + 20 + 20 + RTS);
        let l = m.read_u32(pad);
        m.write_u32(to, l);
        let w = m.read_u16(pad + 4);
        m.write_u16(to + 4, w);
        return;
    }
    cy(m, BT + 8 + 12 + 12 + JSR + 12 + 12 + 12 + 12 + JSR + 12 + 12 + RTS);
    m.write_u8(to, 1);
    let (a, b) = (m.read_u8(pad + 1), m.read_u8(pad + 2));
    let v = pack_multi(m, a, b);
    m.write_u8(to + 1, v);
    m.write_u8(to + 2, v);
    let (a, b) = (m.read_u8(pad + 13), m.read_u8(pad + 14));
    let v = pack_multi(m, a, b);
    m.write_u8(to + 3, v);
    m.write_u8(to + 4, v);
}

/// Seven bits of `a` with bit 0 of `b` on top, nibbles swapped. Original:
/// `$C1718E`.
fn pack_multi(m: &mut impl Memory, a: u8, b: u8) -> u8 {
    cy(m, 8 + 8 + if b & 1 != 0 { BN + 8 } else { BT } + 14 + RTS);
    ((a & 0x7F) | ((b & 1) << 7)).rotate_right(4)
}

/// Start buttons: on START (or when the title countdown of an arcade machine
/// with credits ends) decides who starts and tells the game (`PLAYER_START`).
/// Original: `$C106C8`.
fn start_buttons(m: &mut impl Machine) {
    cy(m, 12);
    let mode = m.read_u8(bios_ram::USER_MODE);
    if mode == 0 {
        cy(m, BT + RTS);
        return;
    }
    // START of the four players (bits 0, 2, 4, 6) into bits 3..0 (a
    // four-iteration `dbra` loop).
    cy(m, BN + 4 + 12 + 4 + 3 * (12 + BT) + 12 + 14 + 4);
    let edge = m.read_u8(B::STATUS_PRESSED);
    let mut d0 = (0..4).fold(0u8, |acc, i| (acc << 1) | ((edge >> (6 - 2 * i)) & 1));
    if d0 == 0 {
        cy(m, BN + 16);
        if mode != bios_ram::USER_MODE_ATTRACT {
            cy(m, BT + RTS);
            return;
        }
        cy(m, BN + 16);
        if m.read_u16(B::CREDITS) == 0 {
            cy(m, BT + RTS);
            return;
        }
        cy(m, BN + 16);
        if m.read_u8(B::FREE_PLAY_B) != 0 {
            cy(m, BT + RTS);
            return;
        }
        cy(m, BN + 12);
        let secs = m.read_u8(bios_ram::COMPULSION_TIMER);
        if secs != 0 {
            cy(m, BN + 12);
            let f = m.read_u8(B::COMPULSION_FRAMES).wrapping_sub(1);
            m.write_u8(B::COMPULSION_FRAMES, f);
            if (f as i8) >= 0 {
                cy(m, BT + RTS);
                return;
            }
            cy(m, BN + 12 + 4 + 4 + 6 + 12);
            m.write_u8(B::COMPULSION_FRAMES, B::SECOND_FRAMES);
            let (secs, _) = bcd_sub(secs, 1, false);
            m.write_u8(bios_ram::COMPULSION_TIMER, secs);
            if secs != 0 {
                cy(m, BT + RTS);
                return;
            }
            cy(m, BN);
        } else {
            cy(m, BT);
        }
        // The countdown is over: whoever has credits starts.
        cy(m, 12 + 4 + 16);
        m.write_u8(B::TITLE_TIMEOUT, 1);
        d0 = if m.read_u8(B::CREDITS) != 0 {
            cy(m, BT);
            1
        } else {
            cy(m, BN + 4);
            2
        };
    } else {
        cy(m, BT);
    }
    cy(m, 12 + JSR);
    m.write_u8(B::START_FLAG, d0);
    start_cost(m, d0);
    cy(m, 12);
    if m.read_u8(B::START_FLAG) == 0 {
        cy(m, BT + RTS);
        return;
    }
    cy(m, BN + 20 + JSR);
    m.call(routine::HEADER_PLAYER_START);
    cy(m, 20 + 12 + 8);
    if m.read_u8(B::START_FLAG) & 0x0F == 0 {
        cy(m, BT + RTS);
        return;
    }
    cy(m, BN + 12 + 12 + 12 + 12 + JSR);
    m.write_u8(B::START_LOCK, 1);
    m.write_u16(bios_ram::COMPULSION_TIMER, 0);
    m.write_u8(B::TITLE_TIMEOUT, 0);
    m.write_u8(B::STATE, B::STATE_GAME_STARTED);
    charge_start(m);
    cy(m, RTS);
}

/// On arcade machines, who can start given the credits (`START_FLAG`).
/// Original: `$C1077A`.
fn start_cost(m: &mut impl Memory, d0: u8) {
    cy(m, 12);
    if m.read_u8(bios_ram::MVS_FLAG) == 0 {
        cy(m, BT + RTS);
        return;
    }
    cy(m, BN + 8);
    let mut i = usize::from(d0 & 3);
    if i == 0 {
        cy(m, BT + 12 + RTS);
        m.write_u8(B::START_FLAG, 0);
        return;
    }
    cy(m, BN + 8);
    if i & 2 != 0 {
        cy(m, BN + 16);
        if m.read_u8(bios_ram::USER_MODE) == bios_ram::USER_MODE_ATTRACT {
            cy(m, BN + 4);
            i = 0;
        } else {
            cy(m, BT);
        }
    } else {
        cy(m, BT);
    }
    cy(m, 16 + 8);
    if m.read_u8(B::DIPSW) & B::DIP_COIN_CHUTES != 0 {
        cy(m, BN + 14 + 16 + 4);
        if m.read_u8(B::CREDITS) < B::START_CREDITS[i] {
            cy(m, BN + 4);
            i += 4;
        } else {
            cy(m, BT);
        }
    } else {
        cy(m, BT);
    }
    cy(m, 14 + 12 + RTS);
    m.write_u8(B::START_FLAG, B::START_RESULT[i]);
}

/// Charges a credit to each player who starts and records it in the books.
/// Original: `$C10836` / `$C118DC`.
fn charge_start(m: &mut impl Memory) {
    cy(m, JSR + 16 + 20 + 16 + 12);
    m.write_u8(B::SRAM_UNLOCK, 0);
    let mut flags = m.read_u8(B::START_FLAG);
    for p in 0..2 {
        cy(m, JSR + 8 + 8);
        let playing = m.read_u8(B::PLAYER_MOD_PREV + p);
        let starts = flags & 1 != 0;
        flags = flags.rotate_right(1);
        if !starts {
            cy(m, BT + 8 + RTS);
            continue;
        }
        cy(m, BN + 4 + 16 + 8);
        if m.read_u8(B::DIPSW) & B::DIP_COIN_CHUTES != 0 {
            let c = m.read_u8(B::CREDITS);
            let (c, borrow) = bcd_sub(c, 1, false);
            cy(m, BN + 12 + 4 + 6 + if borrow { BN + 4 } else { BT } + 12);
            m.write_u8(B::CREDITS, if borrow { 0 } else { c });
        } else {
            cy(m, BT);
        }
        // Five books (`movea`, sometimes `lea`, `jsr $C11990`), the hour
        // (`movea`, `moveq`, `move.b`, `addq.l`) and `addq`, `rts`.
        let book = 16 + 4 + if playing != 0 { BN + 16 } else { BT } + RTS;
        cy(m, 5 * (16 + JSR + book) + 2 * 16 + 16 + 4 + 12 + 18 + 8 + RTS);
        let books = [
            m.read_u32(B::BOOK_PLAYS[0]),
            m.read_u32(B::BOOK_PLAYS[1]),
            m.read_u32(B::BOOK_PLAYS[2]),
            m.read_u32(B::BOOK_COINS[0]) + B::BOOK_COINS_PLAY[0],
            m.read_u32(B::BOOK_COINS[1]) + B::BOOK_COINS_PLAY[1],
        ];
        for book in books {
            let v = m.read_u32(book + 4);
            m.write_u32(book + 4, v.wrapping_add(1));
            if playing != 0 {
                let v = m.read_u32(book + 8);
                m.write_u32(book + 8, v.wrapping_add(1));
            }
        }
        let hours = m.read_u32(B::BOOK_HOURS) + u32::from(m.read_u8(B::CLOCK[0]));
        let v = m.read_u32(hours);
        m.write_u32(hours, v.wrapping_add(1));
    }
    cy(m, JSR);
    sram_lock(m);
    cy(m, RTS + RTS);
}

/// On the arcade title: with credits (or START and saved games on the card)
/// ends the demo and returns to the BIOS to start. Original: `$C1083C`.
fn title_start(m: &mut impl Machine) -> Jump {
    cy(m, 12);
    if m.read_u8(B::NO_LEDS) == 0 {
        cy(m, BN);
        m.write_u8(B::LED_LATCH, 0xFF);
        cy(m, 16);
    } else {
        cy(m, BT);
    }
    cy(m, 12);
    if m.read_u8(B::START_LOCK) != 0 {
        cy(m, BT + RTS);
        return None;
    }
    cy(m, BN + 12 + 8);
    if m.read_u8(bios_ram::USER_MODE) != bios_ram::USER_MODE_ATTRACT {
        cy(m, BT + RTS);
        return None;
    }
    cy(m, BN + 12);
    let state = if m.read_u8(B::TITLE_TIMEOUT) != 0 {
        // The original does `andi.b #8` on the mode (1): always 4.
        cy(m, BT + 4 + 8 + BT);
        4
    } else if hard_start(m) {
        m.write_u8(bios_ram::HARD_START, 1);
        6
    } else {
        cy(m, 16);
        if m.read_u16(B::CARD_GAMES) != 0 {
            cy(m, BT);
        } else {
            cy(m, BN + 16);
            if m.read_u8(B::FREE_PLAY_A) != 0 {
                cy(m, BT);
            } else {
                cy(m, BN + 16);
                if m.read_u16(B::CREDITS) == 0 {
                    cy(m, BT + RTS);
                    return None;
                }
                cy(m, BN);
            }
        }
        cy(m, 12 + 8);
        let d0 = m.read_u8(B::STATUS_EDGE) & 0x0A;
        if d0 == 0 {
            cy(m, BT + RTS);
            return None;
        }
        cy(m, BN + 4 + 8);
        if d0 & 8 != 0 {
            cy(m, BN + 4);
            5
        } else {
            cy(m, BT);
            4
        }
    };
    cy(m, 12 + 12 + JSR);
    m.write_u8(B::TITLE_TIMEOUT, 0);
    m.write_u8(B::STATE, state);
    m.call(routine::HEADER_DEMO_END);
    cy(m, 8);
    Some(B::RETURN)
}

/// On the title: with credits, nothing pressed yet and no free play, starts at
/// once (counts up to the `bra` or the branch that rules it out).
fn hard_start(m: &mut impl Memory) -> bool {
    cy(m, BN + 16);
    if m.read_u16(B::CREDITS) == 0 {
        cy(m, BT);
        return false;
    }
    cy(m, BN + 12);
    if m.read_u8(bios_ram::HARD_START) != 0 {
        cy(m, BT);
        return false;
    }
    cy(m, BN + 16);
    if m.read_u8(B::FREE_PLAY_B) != 0 {
        cy(m, BT);
        return false;
    }
    cy(m, BN + 4 + 16 + BT);
    true
}

/// Play time for the books (while any player is in a game). Original:
/// `$C11BB0`.
fn play_time(m: &mut impl Memory) {
    cy(m, 16 + 20 + 20 + 16);
    m.write_u8(B::SRAM_UNLOCK, 0);
    let playing = if m.read_u8(B::PLAYER_MOD_PREV) == 1 {
        cy(m, BT);
        true
    } else {
        cy(m, BN + 16);
        let p2 = m.read_u8(B::PLAYER_MOD_PREV + 1) == 1;
        cy(m, if p2 { BN } else { BT });
        p2
    };
    if playing {
        cy(m, 12);
        let f = m.read_u8(B::PLAY_FRAMES).wrapping_sub(1);
        m.write_u8(B::PLAY_FRAMES, f);
        if (f as i8) < 0 {
            cy(m, BN + 12 + 16);
            m.write_u8(B::PLAY_FRAMES, B::SECOND_FRAMES);
            let t = m.read_u32(B::PLAY_TIME);
            m.write_u32(B::PLAY_TIME, t.wrapping_add(1));
        } else {
            cy(m, BT);
        }
    }
    cy(m, 28 + JSR);
    let mods = m.read_u32(B::PLAYER_MOD);
    m.write_u32(B::PLAYER_MOD_PREV, mods);
    sram_lock(m);
    cy(m, RTS);
}

pub(super) fn card_locks(m: &mut impl Memory) {
    m.write_u8(B::CARD_LOCK[0], 0);
    cy(m, 16);
    m.write_u8(B::CARD_LOCK[1], 0);
    cy(m, 16 + RTS);
}

/// Memory card access: answers `CARD_NONE` without a card; with one, continues
/// in the BIOS code. Original: `CARD` (`$C1231E`).
pub fn card(m: &mut impl Machine) -> Flow {
    cy(m, 20 + 24 + 16 + 12);
    // pea $C1238C: closes the card on return.
    let sp = m.stack_pointer().wrapping_sub(4);
    m.set_stack_pointer(sp);
    m.write_u32(sp, B::RET_CARD);
    m.write_u32(B::CARD_SP, sp);
    m.write_u8(B::CARD_BUSY, 0xFF);
    let status = m.read_u8(B::STATUS_B);
    cy(m, 16 + 8);
    if status & B::STATUS_B_NO_CARD == 0 {
        cy(m, BT);
        return flow(jump_with_a5(m, B::CARD_BODY));
    }
    // `move.b`, `rts` to `$C1238C`: `jsr` to close the card, and `rts`.
    cy(m, BN);
    m.write_u8(B::CARD_ANSWER, B::CARD_NONE);
    cy(m, 12 + RTS + JSR);
    m.set_stack_pointer(sp.wrapping_add(4));
    card_locks(m);
    cy(m, RTS);
    Flow::Return
}

/// If the card's last answer is an error, continues in the BIOS error screen.
/// Original: `CARD_ERROR` (`$C12392`).
pub fn card_error(m: &mut impl Machine) -> Flow {
    cy(m, 20 + 16 + 4 + 12 + 12 + 8);
    let sp = m.stack_pointer();
    m.write_u32(B::CARD_SP, sp);
    let answer = m.read_u8(B::CARD_ANSWER);
    m.write_u8(B::CARD_ANSWER_COPY, answer);
    let mut r = m.regs();
    let e = answer.wrapping_sub(B::CARD_ERROR_FIRST);
    r.d[0] = u32::from(e);
    m.set_regs(r);
    if answer < B::CARD_ERROR_FIRST {
        cy(m, BT + RTS);
        return Flow::Return;
    }
    cy(m, BN + 8);
    if e >= B::CARD_ERROR_COUNT {
        cy(m, BN + RTS);
        return Flow::Return;
    }
    cy(m, BT);
    flow(jump_with_a5(m, B::CARD_ERROR_SHOW))
}

/// `SYSTEM_IO` as a system routine.
pub fn system_io_flow(m: &mut impl Machine) -> Flow {
    flow(system_io(m))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bcd() {
        assert_eq!(bcd_sub(0x10, 1, false), (0x09, false));
        assert_eq!(bcd_sub(0x00, 1, false), (0x99, true));
        assert_eq!(bcd_add(0x99, 1, false), (0x00, true));
        assert_eq!(bcd_add(0x25, 0x25, false), (0x50, false));
    }
}

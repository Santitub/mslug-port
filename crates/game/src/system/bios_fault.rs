//! BIOS fault screen (`d6` = what failed) and the endless tests it runs with
//! all switches on.
//!
//! Original: `$C15AAC`-`$C15BDE` and `$C10B7A`-`$C10BD4` of the `asia-s3` BIOS,
//! not decompiled.

use super::bios::mess_out;
use super::bios_boot::{call, sram_init};
use super::bios_main::fix_blank;
use super::bios_test::{hex, Out};
use crate::cycles::{branch, dbra_step, JSR, RTS};
use crate::layout::{bios_boot as K, bios_code as B, bios_fault as F, hw};
use crate::mem::{Flow, Machine, Memory};

/// Shows what failed and, if it is a memory, where (`a0`), what was written
/// (`d0`) and what was read (`d1`). Original: `$C15AAC`.
pub fn fault(m: &mut impl Machine) -> Flow {
    m.spend(20);
    let mut r = m.regs();
    r.a[5] = B::RAM;
    m.set_regs(r);
    m.write_u16(hw::IRQ_ACK, hw::IRQ_ACK_ALL);
    m.spend(16 + 16);
    let console = m.read_u8(K::MACHINE_ID) == 0;
    if branch(m, console) {
        plain_color(m, r.d[6]);
        return Flow::Goto(F::STOP);
    }
    m.write_u32(F::ADDRESS, r.a[0]);
    m.write_u16(F::WRITTEN, r.d[0] as u16);
    m.write_u16(F::READ, r.d[1] as u16);
    m.write_u16(F::CODE, r.d[6] as u16);
    m.spend(16 + 3 * 12);
    m.write_u16(hw::VRAM_ADDR, B::FIX_EDGE.0);
    m.spend(16);
    m.write_u8(hw::WATCHDOG, 0);
    m.spend(16);
    m.write_u16(hw::VRAM_MOD, 1);
    m.spend(16 + 4 + 4);
    for i in 0..F::FIX_WORDS {
        m.write_u16(hw::VRAM_RW, 0xF020);
        m.spend(16 + dbra_step(i, F::FIX_WORDS));
    }
    m.write_u32(F::TEXT_COLOR, 0x0EEE_0000);
    m.spend(108);
    let mut o = Out(B::MESS_QUEUE);
    let code = r.d[6] as u16;
    o.copy(m, F::MESSAGES + u32::from(code) * 4, 1);
    if !branch(m, code >= F::MEMORY_CODES) {
        m.spend(224);
        o.l(m, 0);
        o.l(m, 0x0001_F0FF);
        o.w(m, 0x2002);
        o.l(m, 0x0003_708D);
        o.w(m, 7);
        for (at, n) in [(F::ADDRESS, 4), (F::WRITTEN, 2), (F::READ, 2)] {
            if at != F::ADDRESS {
                o.w(m, 0x2020);
            }
            for k in 0..n {
                // Original: `$C15A7C`.
                m.spend(40 + RTS);
                let v = m.read_u8(at + k);
                let digits = hex(m, v);
                o.text(m, &digits);
            }
        }
        o.l(m, 0x20FF_0000);
    }
    m.spend(60 - 16);
    m.write_u32(B::MESS_END, o.0);
    m.write_u8(B::MESS_BUSY, 0);
    mess_out(m);
    Flow::Goto(F::STOP)
}

/// On a console, which has no texts: the whole palette in one colour. Never
/// reached with this BIOS, which is an arcade one. Original: `$C15B9C`.
fn plain_color(m: &mut impl Memory, code: u32) {
    const LONGS: u32 = 0x800;
    m.spend(26);
    let color = m.read_u32(F::COLORS + u32::from(code as u16) * 4);
    for (bank, after) in [(hw::PAL_BANK1, 16 + 20 + 4 + 4), (hw::PAL_BANK0, 16 + 4)] {
        m.write_u8(bank, 0);
        m.spend(after);
        for k in 0..LONGS {
            m.write_u8(hw::WATCHDOG, 0);
            m.spend(16);
            m.write_u32(hw::PALETTE_RAM + k * 4, color);
            m.spend(12 + dbra_step(k, LONGS));
        }
    }
    m.write_u16(hw::PALETTE_RAM, 0);
    m.spend(26);
}

/// Original: `$C15B74`.
pub fn stop(m: &mut impl Machine) -> Flow {
    m.write_u16(hw::IRQ_ACK, hw::IRQ_ACK_ALL);
    m.spend(16);
    Flow::Goto(F::STOPPED)
}

/// Stays here. Original: `$C15B7C`.
pub fn stopped(m: &mut impl Machine) -> Flow {
    m.write_u8(hw::WATCHDOG, 0);
    m.spend(26);
    Flow::Wait
}

// --- Endless tests.

/// Original: `$C10B7A`.
pub fn burn_in(m: &mut impl Machine) -> Flow {
    m.spend(20 + JSR);
    let mut r = m.regs();
    r.a[5] = B::RAM;
    m.set_regs(r);
    fix_blank(m);
    m.write_u32(F::BURN_COLOR.0, F::BURN_COLOR.1);
    m.spend(20 + 72);
    m.write_u32(B::MESS_QUEUE, F::MSG_BURN_IN);
    m.write_u32(B::MESS_END, B::MESS_QUEUE + 4);
    m.write_u8(B::MESS_BUSY, 0);
    mess_out(m);
    Flow::Goto(F::BURN_RAM)
}

/// Original: `$C10BA8`.
pub fn burn_ram(m: &mut impl Machine) -> Flow {
    m.spend(44);
    let mut r = m.regs();
    r.d[6] = 0;
    r.a[0] = K::WORK_RAM;
    r.d[5] = (r.d[5] & 0xFFFF_0000) | u32::from(K::WORK_RAM_WORDS - 1);
    m.set_regs(r);
    call(K::RAM_TEST, F::BURN_SRAM)
}

/// Original: `$C10BB8`.
pub fn burn_sram(m: &mut impl Machine) -> Flow {
    m.write_u8(B::SRAM_UNLOCK, 0);
    m.spend(56);
    let mut r = m.regs();
    r.d[6] = (r.d[6] & !0xFF) | u32::from((r.d[6] as u8).wrapping_add(1));
    r.a[0] = K::SRAM;
    m.set_regs(r);
    call(K::SRAM_CHECK, F::BURN_AGAIN)
}

/// Until a switch is turned off. Original: `$C10BCA`.
pub fn burn_again(m: &mut impl Machine) -> Flow {
    let dips = m.read_u8(B::DIPSW);
    m.spend(16);
    if branch(m, dips == 0) {
        return Flow::Goto(F::BURN_RAM);
    }
    m.spend(JSR);
    sram_init(m);
    Flow::Goto(K::CLOCK_TEST)
}

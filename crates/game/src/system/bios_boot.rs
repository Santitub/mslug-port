//! BIOS cold boot: tests work RAM, backup RAM, palette, VRAM, the clock and the
//! BIOS itself, clears everything and enters its main loop, which decides
//! whether to initialise the game or show the NEO GEO animation or the demo.
//!
//! The BIOS has not been decompiled: this reproduces the disassembled
//! `asia-s3`. What is not ported (multi-game machines) continues in its own
//! code: the routine jumps there with the registers set as in the original.
//!
//! Timing: these tests take seconds, with the screen and the watchdog running,
//! so they do not fit in one call. Each loop is a routine that runs one
//! iteration and asks to continue at the same address. Those that write start
//! the iteration at the write, so that each word changes on the same cycle as
//! in the original. What a loop keeps between iterations goes in the original's
//! registers: the RAM is being cleared underneath.
//!
//! Original: `$C10002`-`$C10168`, `$C10A84`-`$C10DAE`, `$C11592`-`$C11652`,
//! `$C11D3A`-`$C11D84`, `$C1207C`-`$C1217A`, `$C16F0C` and `$C16FD4`.

use crate::cycles::{dbra_step, BRA, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BSR, JMP_ABS, JSR, RTS};
use crate::layout::{bios_boot as K, bios_code as B, bios_ram, hw};
use crate::mem::{Flow, Machine, Memory, Regs};

/// `dbra` that falls through.
pub(super) const DBRA_END: u32 = 14;
/// `move.b d0,(a2)`: feeds the watchdog inside a loop.
const KICK: u32 = 8;
/// The delays at `$C17066` and `$C17062` (chained `bsr` to six `nop`).
pub(super) const DELAY_SHORT: u32 = 3 * (BSR + 40) + 40;
pub(super) const DELAY: u32 = BSR + 2 * (BSR + 40) + 40 + DELAY_SHORT;

/// `jsr` to another routine with its own timing: leaves the return on the
/// stack.
pub(super) fn call(routine: u32, then: u32) -> Flow {
    Flow::Call { routine, then }
}

pub(super) fn low(r: u32, v: u16) -> u32 {
    (r & 0xFFFF_0000) | u32::from(v)
}

/// `dbra` on a register: returns whether the loop goes on.
pub(super) fn count_down(d: &mut u32) -> bool {
    let n = (*d as u16).wrapping_sub(1);
    *d = low(*d, n);
    n != 0xFFFF
}

fn watchdog(m: &mut impl Memory) {
    m.write_u8(hw::WATCHDOG, 0);
}

/// Reset entry point. Original: `$C10002`.
pub fn reset(m: &mut impl Machine) -> Flow {
    m.set_interrupt_mask(7);
    m.spend(12);
    watchdog(m);
    m.spend(16);
    m.write_u16(hw::IRQ_ACK, hw::IRQ_ACK_ALL);
    m.spend(16);
    m.write_u16(hw::LSPC_MODE, K::LSPC_MODE);
    m.spend(16 + 20 + JMP_ABS);
    let mut r = m.regs();
    r.a[5] = B::RAM;
    m.set_regs(r);
    Flow::Goto(K::HW_TEST)
}

/// Turns off the machine's displays and starts with the work RAM. Original:
/// `$C10A84`.
pub fn hw_test(m: &mut impl Machine) -> Flow {
    m.write_u8(B::LED_LATCH, 0xFF);
    m.spend(16 + BSR + DELAY);
    m.write_u8(B::LED_DATA, 0xFF);
    m.spend(16);
    for v in [0xF7, 0xFF, 0xEF, 0xFF, 0xDF] {
        m.write_u8(B::LED_LATCH, v);
        m.spend(16 + BSR + DELAY);
    }
    m.write_u8(B::LED_LATCH, 0xFF);
    m.spend(16);
    for reg in [K::VECTOR_BIOS, K::FIX_BIOS, K::COIN_LOCKOUT[0], K::COIN_LOCKOUT[1]] {
        m.write_u8(reg, 0);
        m.spend(16);
    }
    m.spend(4 + 20 + 4 + JSR);
    let mut r = m.regs();
    r.d[6] = 0;
    r.a[0] = K::WORK_RAM;
    r.d[5] = low(r.d[5], K::WORK_RAM_WORDS - 1);
    m.set_regs(r);
    call(K::RAM_TEST, K::AFTER_WORK_RAM)
}

/// Original: `$C10B04`.
pub fn test_sram(m: &mut impl Machine) -> Flow {
    m.write_u8(B::SRAM_UNLOCK, 0);
    m.spend(56);
    next_test(m, |r| r.a[0] = K::SRAM);
    call(K::SRAM_CHECK, K::AFTER_SRAM)
}

/// Stores the test number (`d6`, the error code if it fails).
fn next_test(m: &mut impl Machine, f: impl FnOnce(&mut Regs)) {
    let mut r = m.regs();
    r.d[6] = (r.d[6] & !0xFF) | u32::from((r.d[6] as u8).wrapping_add(1));
    f(&mut r);
    m.set_regs(r);
}

/// Original: `$C10B16`.
pub fn test_palette1(m: &mut impl Machine) -> Flow {
    m.spend(28);
    m.write_u8(hw::PAL_BANK0, 0);
    m.spend(16 + JSR);
    let mut r = m.regs();
    r.d[6] = 2;
    r.a[0] = hw::PALETTE_RAM;
    r.d[5] = low(r.d[5], K::PALETTE_WORDS - 1);
    m.set_regs(r);
    call(K::RAM_TEST, K::AFTER_PALETTE1)
}

/// Original: `$C10B2C`.
pub fn test_palette0(m: &mut impl Machine) -> Flow {
    m.spend(24);
    next_test(m, |r| r.a[0] = hw::PALETTE_RAM);
    m.write_u8(hw::PAL_BANK1, 0);
    m.spend(16 + JSR);
    call(K::RAM_TEST, K::AFTER_PALETTE0)
}

/// Tests the slow VRAM. Original: `$C10B3E`.
pub fn test_vram_slow(m: &mut impl Machine) -> Flow {
    m.write_u8(hw::PAL_BANK0, 0);
    m.spend(16 + 4 + 20);
    m.write_u16(hw::VRAM_MOD, 1);
    m.spend(12 + 4 + 4 + JSR);
    next_test(m, |r| {
        r.a[1] = hw::VRAM_RW;
        r.d[4] = 0;
        r.d[5] = low(r.d[5], K::VRAM_SLOW_WORDS - 1);
    });
    call(K::VRAM_TEST, K::AFTER_VRAM_SLOW)
}

/// Tests the fast VRAM (control blocks). Original: `$C10B5C`.
pub fn test_vram_fast(m: &mut impl Machine) -> Flow {
    m.spend(24);
    let mut r = m.regs();
    r.d[4] = K::VRAM_FAST;
    r.d[5] = low(r.d[5], K::VRAM_FAST_WORDS - 1);
    m.set_regs(r);
    call(K::VRAM_TEST, K::AFTER_VRAM_FAST)
}

/// With all switches on it repeats the tests forever (in the BIOS code);
/// otherwise goes on to the clock. Original: `$C10B6A`.
pub fn after_tests(m: &mut impl Machine) -> Flow {
    m.write_u8(B::SRAM_LOCK, 0);
    m.spend(16);
    let dips = m.read_u8(B::DIPSW);
    let mut r = m.regs();
    r.d[0] = (r.d[0] & !0xFF) | u32::from(dips);
    m.set_regs(r);
    m.spend(16 + if dips != 0 { BT } else { BN });
    Flow::Goto(if dips != 0 { K::CLOCK_TEST } else { K::BURN_IN })
}

// --- RAM test (`a0`, `d5` + 1 words): writes `$5555`, `$AAAA` and the
// address of each word, and reads them back. No stack: it may be what is being
// cleared.

/// Takes the return from the stack into `a6` and starts. Original: `$C12106`.
pub fn ram_test(m: &mut impl Machine) -> Flow {
    let sp = m.stack_pointer();
    let back = m.read_u32(sp);
    m.set_stack_pointer(sp.wrapping_add(4));
    m.spend(44);
    watchdog(m);
    m.spend(KICK);
    let mut r = m.regs();
    r.a[2] = hw::WATCHDOG;
    r.a[6] = back;
    r.a[1] = r.a[0];
    r.d[0] = low(r.d[0], 0x5555);
    r.d[7] = low(r.d[7], r.d[5] as u16);
    m.set_regs(r);
    Flow::Goto(K::RAM_WRITE[0])
}

/// Back to the start of the block for another pass.
fn rewind(r: &mut Regs) {
    r.a[0] = r.a[1];
    r.d[7] = low(r.d[7], r.d[5] as u16);
}

/// One iteration of the loop that writes `d0` (pass 2 first changes it to the
/// next address). Original: `$C12118`, `$C1213C` y `$C1215E`.
pub fn ram_write<const PASS: usize>(m: &mut impl Machine) -> Flow {
    let mut r = m.regs();
    m.write_u16(r.a[0], r.d[0] as u16);
    r.a[0] = r.a[0].wrapping_add(2);
    m.spend(8);
    let again = count_down(&mut r.d[7]);
    if again {
        m.spend(BRA);
        watchdog(m);
        m.spend(KICK);
        if PASS == 2 {
            m.spend(4);
            r.d[0] = low(r.d[0], r.a[0] as u16);
        }
    } else {
        m.spend(DBRA_END + 8);
        rewind(&mut r);
    }
    m.set_regs(r);
    Flow::Goto(if again { K::RAM_WRITE[PASS] } else { K::RAM_READ[PASS] })
}

/// One iteration of the read-back loop; a different word ends in the error
/// screen. Original: `$C12122`, `$C12146` y `$C12168`.
pub fn ram_read<const PASS: usize>(m: &mut impl Machine) -> Flow {
    let mut r = m.regs();
    watchdog(m);
    m.spend(KICK);
    if PASS == 2 {
        m.spend(4);
        r.d[0] = low(r.d[0], r.a[0] as u16);
    }
    let v = m.read_u16(r.a[0]);
    m.spend(12);
    r.d[1] = low(r.d[1], v);
    if v != r.d[0] as u16 {
        m.spend(BT);
        m.set_regs(r);
        return Flow::Goto(K::ERROR);
    }
    r.a[0] = r.a[0].wrapping_add(2);
    m.spend(BN + 8);
    if count_down(&mut r.d[7]) {
        m.spend(BRA);
        m.set_regs(r);
        return Flow::Wait;
    }
    m.spend(DBRA_END);
    if PASS == 2 {
        m.spend(JMP_ABS);
        m.set_regs(r);
        return Flow::Goto(r.a[6]);
    }
    rewind(&mut r);
    if PASS == 0 {
        m.spend(12);
        watchdog(m);
        m.spend(KICK);
        r.d[0] = low(r.d[0], 0xAAAA);
    } else {
        m.spend(8);
        watchdog(m);
        m.spend(KICK + 4);
        r.d[0] = low(r.d[0], r.a[0] as u16);
    }
    m.set_regs(r);
    Flow::Goto(K::RAM_WRITE[PASS + 1])
}

// --- VRAM test (from `d4`, `d5` + 1 words): `$5555`, `$AAAA` and the
// count 0, 1, 2...

/// Original: `$C1207C`.
pub fn vram_test(m: &mut impl Machine) -> Flow {
    let mut r = m.regs();
    vram_rewind(m, &mut r);
    m.spend(20);
    r.d[0] = low(r.d[0], 0x5555);
    m.set_regs(r);
    Flow::Goto(K::VRAM_WRITE[0])
}

fn vram_rewind(m: &mut impl Memory, r: &mut Regs) {
    m.write_u16(hw::VRAM_ADDR, r.d[4] as u16);
    r.d[7] = low(r.d[7], r.d[5] as u16);
}

/// One iteration of the write loop. Original: `$C12086`, `$C120B2` y `$C120DE`.
pub fn vram_write<const PASS: usize>(m: &mut impl Machine) -> Flow {
    let mut r = m.regs();
    m.write_u16(hw::VRAM_RW, r.d[0] as u16);
    m.spend(8);
    if PASS != 2 {
        watchdog(m);
        m.spend(KICK);
    } else {
        m.spend(4);
        r.d[0] = low(r.d[0], (r.d[0] as u16).wrapping_add(1));
    }
    let again = count_down(&mut r.d[7]);
    if again {
        m.spend(BRA);
        if PASS == 2 {
            watchdog(m);
            m.spend(KICK);
        }
    } else {
        m.spend(DBRA_END);
        vram_rewind(m, &mut r);
        m.spend(20);
        r.a[0] = r.d[4];
        if PASS == 2 {
            m.spend(4);
            r.d[0] = 0;
        }
    }
    m.set_regs(r);
    Flow::Goto(if again { K::VRAM_WRITE[PASS] } else { K::VRAM_READ[PASS] })
}

/// One iteration of the read-back loop (it rewrites what it read, which is what
/// advances the address). Original: `$C12096`, `$C120C2` y `$C120F0`.
pub fn vram_read<const PASS: usize>(m: &mut impl Machine) -> Flow {
    let mut r = m.regs();
    watchdog(m);
    m.spend(KICK);
    let v = m.read_u16(hw::VRAM_RW);
    m.spend(8);
    m.write_u16(hw::VRAM_RW, v);
    m.spend(12);
    r.d[1] = low(r.d[1], v);
    if v != r.d[0] as u16 {
        m.spend(BT);
        m.set_regs(r);
        return Flow::Goto(K::ERROR);
    }
    r.a[0] = r.a[0].wrapping_add(1);
    m.spend(BN + 8);
    if PASS == 2 {
        m.spend(4);
        r.d[0] = low(r.d[0], (r.d[0] as u16).wrapping_add(1));
    }
    if count_down(&mut r.d[7]) {
        m.spend(BRA);
        m.set_regs(r);
        return Flow::Wait;
    }
    m.spend(DBRA_END);
    if PASS == 2 {
        m.spend(RTS);
        m.set_regs(r);
        return Flow::Return;
    }
    vram_rewind(m, &mut r);
    m.spend(20);
    if PASS == 0 {
        r.d[0] = low(r.d[0], 0xAAAA);
    } else {
        watchdog(m);
        m.spend(KICK);
        r.d[0] = 0;
    }
    m.set_regs(r);
    Flow::Goto(K::VRAM_WRITE[PASS + 1])
}

// --- Backup RAM.

/// If the backup RAM has the signature it is left alone; otherwise it is tested
/// and rebuilt. Original: `$C11592`.
pub fn sram_check(m: &mut impl Machine) -> Flow {
    let force = m.read_u8(B::DIPSW) == 0;
    m.spend(16 + if force { BT } else { BN + 40 });
    let valid = !force && (0..K::SRAM_MAGIC_LEN).all(|i| {
        let same = m.read_u8(K::SRAM_MAGIC_ROM + i) == m.read_u8(K::SRAM_MAGIC + i);
        m.spend(12 + if !same { BT } else { BN + if i + 1 == K::SRAM_MAGIC_LEN { DBRA_END } else { BRA } });
        same
    });
    if valid {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(JSR);
    call(K::RAM_TEST, K::AFTER_SRAM_TEST)
}

/// After testing the backup RAM: rebuilds it, unless all switches are on.
/// Original: `$C115B4`.
pub fn sram_tested(m: &mut impl Machine) -> Flow {
    if m.read_u8(B::DIPSW) == 0 {
        m.spend(16 + BN + RTS);
        return Flow::Return;
    }
    m.spend(16 + BT);
    sram_init(m);
    Flow::Return
}

/// Factory state of the backup RAM: signature, default settings and the eight
/// game slots empty. Original: `$C115BE`.
pub fn sram_init(m: &mut impl Machine) {
    m.write_u8(B::NO_SRAM_LOCK, 1);
    m.spend(16);
    m.write_u8(B::SRAM_UNLOCK, 0);
    m.spend(56);
    let mut top = K::SRAM + K::SRAM_LEN;
    for i in 0..0x400 {
        watchdog(m);
        m.spend(16);
        for _ in 0..4 {
            top = movem_zero(m, top, 4);
        }
        m.spend(dbra_step(i, 0x400));
    }
    m.spend(40);
    for i in 0..K::SRAM_MAGIC_LEN {
        let v = m.read_u8(K::SRAM_MAGIC_ROM + i);
        m.write_u8(K::SRAM_MAGIC + i, v);
        m.spend(12 + dbra_step(i, K::SRAM_MAGIC_LEN));
    }
    m.spend(44);
    for i in 0..K::SRAM_SETTINGS_LEN {
        let v = m.read_u8(K::SRAM_SETTINGS_ROM + i);
        m.write_u8(B::COIN_RATE + i, v);
        m.spend(12 + dbra_step(i, K::SRAM_SETTINGS_LEN));
    }
    m.write_u8(K::BOOK_DAY, K::BOOK_DAY_LAST);
    m.spend(44);
    for i in 0..K::SLOTS {
        m.write_u32(K::SLOT_TABLE + i * 4, K::SLOT_EMPTY);
        m.spend(12 + dbra_step(i, K::SLOTS));
    }
    m.write_u32(K::SRAM_TAIL, 0xF0F0_F0F0);
    m.spend(20);
    m.write_u16(K::SRAM_TAIL + 4, 0xFFFF);
    m.spend(16);
    m.write_u8(B::SRAM_LOCK, 0);
    m.spend(16 + RTS);
}

// --- Clock.

/// Sets a level on the clock pins (`d1`). A separate routine because the STB
/// edge restarts the clock count: it must fall on its cycle. Original:
/// `$C11D7E`.
pub fn rtc_pins(m: &mut impl Machine) {
    let v = m.regs().d[1] as u8;
    m.write_u8(K::RTC_PINS, v);
    m.spend(32);
}

/// Shifts in the four bits of command `d0`. Original: `$C11D3A`.
pub fn rtc_command(m: &mut impl Machine) -> Flow {
    m.spend(4);
    let mut r = m.regs();
    for i in 0..4 {
        let bit = r.d[0] as u8 & 1;
        m.spend(4);
        for v in [bit, bit | K::RTC_CLK, bit] {
            m.spend(8 + JSR);
            m.write_u8(K::RTC_PINS, v);
            m.spend(32);
        }
        m.spend(8 + dbra_step(i, 4));
        r.d[0] = (r.d[0] & !0xFF) | u32::from(r.d[0] as u8 >> 1);
    }
    r.d[7] = 0xFFFF;
    m.set_regs(r);
    Flow::Goto(K::RTC_STROBE)
}

/// Raises STB, which runs the command. Original: `$C11D5C`.
pub fn rtc_strobe(m: &mut impl Machine) -> Flow {
    m.spend(4 + JSR);
    let mut r = m.regs();
    r.d[1] = (r.d[1] & !0xFF) | u32::from(K::RTC_STB);
    m.set_regs(r);
    call(K::RTC_SET_PINS, K::RTC_STB_DONE)
}

/// Lowers STB. Original: `$C11D64`.
pub fn rtc_strobe_end(m: &mut impl Machine) {
    m.spend(4 + JSR);
    m.write_u8(K::RTC_PINS, 0);
    m.spend(32 + RTS);
    let mut r = m.regs();
    r.d[1] = 0;
    m.set_regs(r);
}

/// Asks the clock for its one-second pulse. Original: `$C10BD6`.
pub fn clock_test(m: &mut impl Machine) -> Flow {
    m.spend(20);
    set_d0(m, 8);
    call(K::RTC_COMMAND, K::CLOCK_EDGE1)
}

fn set_d0(m: &mut impl Machine, v: u32) {
    let mut r = m.regs();
    r.d[0] = v;
    m.set_regs(r);
}

/// Waits for the first edge. Original: `$C10BDC`.
pub fn clock_edge1(m: &mut impl Machine) -> Flow {
    m.spend(20);
    let d0 = m.regs().d[0];
    set_d0(m, (d0 & !0xFF) | u32::from(K::RTC_TP));
    call(K::WAIT_TP, K::CLOCK_EDGE2)
}

/// Counts vblanks until the next edge. Original: `$C10BE4`.
pub fn clock_edge2(m: &mut impl Machine) -> Flow {
    m.spend(60);
    m.write_u8(B::INT1_COUNT, 0);
    m.write_u8(B::INT1_OFF, 1);
    m.set_interrupt_mask(0);
    call(K::WAIT_TP, K::CLOCK_STOP)
}

/// Turns the pulse off. Original: `$C10BFA`.
pub fn clock_stop(m: &mut impl Machine) -> Flow {
    m.spend(48);
    m.set_interrupt_mask(7);
    m.write_u8(B::INT1_OFF, 0);
    set_d0(m, 7);
    call(K::RTC_COMMAND, K::CLOCK_CHECK)
}

/// A second must last 57 to 63 vblanks; then the BIOS checksums itself.
/// Original: `$C10C0A`.
pub fn clock_check(m: &mut impl Machine) -> Flow {
    let n = m.read_u8(B::INT1_COUNT);
    let mut r = m.regs();
    r.d[0] = (r.d[0] & !0xFF) | u32::from(n.wrapping_sub(K::SECOND_MIN));
    m.set_regs(r);
    m.spend(24);
    if n < K::SECOND_MIN {
        m.spend(BT);
        return Flow::Goto(K::CLOCK_ERROR);
    }
    m.spend(BN + 8);
    if n - K::SECOND_MIN >= K::SECOND_RANGE {
        m.spend(BT);
        return Flow::Goto(K::CLOCK_ERROR);
    }
    m.spend(BN + 24);
    if m.read_u32(K::BIOS_ID_AT) != K::BIOS_ID {
        m.spend(BT);
        return Flow::Goto(K::CARD_TEST);
    }
    // The cartridge vectors (`$0`-`$7F`) are part of the sum.
    m.spend(BN + 24);
    let mut sum = 0u8;
    for a in 0..0x80 {
        watchdog(m);
        m.spend(16);
        sum = sum.wrapping_add(m.read_u8(a));
        m.spend(8 + dbra_step(a, 0x80));
    }
    m.spend(24);
    r.d[0] = u32::from(sum);
    r.d[7] = K::BIOS_SUM_LEN;
    r.a[0] = K::BIOS_SUM_FROM;
    m.set_regs(r);
    Flow::Goto(K::BIOS_SUM)
}

/// Waits for the one-second pulse to rise. Original: `$C10D94`.
pub fn wait_tp(m: &mut impl Machine) -> Flow {
    watchdog(m);
    m.spend(20);
    let mut r = m.regs();
    r.d[2] = r.d[0];
    m.set_regs(r);
    Flow::Goto(K::WAIT_TP_READ)
}

/// One read of the pulse. Original: `$C10D9C`.
pub fn wait_tp_read(m: &mut impl Machine) -> Flow {
    let v = m.read_u8(B::STATUS_A);
    let mut r = m.regs();
    let rise = (r.d[0] as u8 ^ v) & v & K::RTC_TP;
    let set = |d: &mut u32, v: u8| *d = (*d & !0xFF) | u32::from(v);
    set(&mut r.d[0], v);
    set(&mut r.d[1], v);
    // If it does not rise, the iteration already leaves the previous read in
    // `d2`.
    set(&mut r.d[2], if rise == 0 { v } else { rise });
    m.set_regs(r);
    m.spend(36);
    if rise == 0 {
        m.spend(BT);
        watchdog(m);
        m.spend(20);
        return Flow::Wait;
    }
    m.spend(BN + RTS);
    Flow::Return
}

/// One iteration of the BIOS checksum. Original: `$C10C4E`.
pub fn bios_sum(m: &mut impl Machine) -> Flow {
    let mut r = m.regs();
    watchdog(m);
    let v = m.read_u8(r.a[0]);
    r.d[0] = (r.d[0] & !0xFF) | u32::from((r.d[0] as u8).wrapping_add(v));
    r.a[0] += 1;
    r.d[7] -= 1;
    m.spend(28);
    if r.d[7] != 0 {
        m.spend(BT);
        m.set_regs(r);
        return Flow::Wait;
    }
    m.spend(BN + 20);
    r.d[6] = 6;
    let good = m.read_u8(K::BIOS_SUM_AT) == r.d[0] as u8;
    m.spend(if good { BN } else { BT + JMP_ABS });
    m.set_regs(r);
    Flow::Goto(if good { K::CARD_TEST } else { K::ERROR })
}

/// Checks for a memory card. Original: `$C10C66`.
pub fn card_query(m: &mut impl Machine) -> Flow {
    m.spend(68);
    m.write_u8(K::CARD_COMMAND, K::CARD_COMMAND_CHECK);
    m.write_u32(K::CARD_BUFFER, B::RAM);
    m.write_u16(K::CARD_SIZE, 0);
    call(B::CARD, K::CARD_TESTED)
}

/// If there is an unformatted one, tests its RAM. Original: `$C10C82`.
pub fn card_test(m: &mut impl Machine) -> Flow {
    m.spend(20);
    if m.read_u8(B::CARD_ANSWER) != B::CARD_ERROR_FIRST {
        m.spend(BT);
        return Flow::Goto(K::BOOKKEEPING_CALL);
    }
    m.spend(BN);
    if card_ram_ok(m) {
        m.spend(BRA);
        return Flow::Goto(K::BOOKKEEPING_CALL);
    }
    let mut r = m.regs();
    r.d[6] = 7;
    m.set_regs(r);
    m.spend(BT + 4 + JMP_ABS);
    Flow::Goto(K::ERROR)
}

/// Writes and reads back `$55`, `$AA` and the address. Original: `$C10C8E`.
fn card_ram_ok(m: &mut impl Memory) -> bool {
    for reg in K::CARD_ENABLE {
        m.write_u8(reg, 0);
        m.spend(16);
    }
    m.spend(32);
    let words = K::CARD_RAM_WORDS;
    for (i, v) in [0x55u16, 0xAA].into_iter().enumerate() {
        m.spend(if i == 0 { 0 } else { 12 });
        for k in 0..words {
            watchdog(m);
            m.spend(16);
            m.write_u16(K::CARD_RAM + k * 2, v);
            m.spend(8 + dbra_step(k, words));
        }
        m.spend(8);
        for k in 0..words {
            watchdog(m);
            m.spend(16);
            let got = m.read_u16(K::CARD_RAM + k * 2);
            m.spend(12);
            if got as u8 != v as u8 {
                return false;
            }
            m.spend(BN + if k + 1 == words { DBRA_END } else { BRA });
        }
    }
    let pairs = words / 2;
    m.spend(8);
    for k in 0..pairs {
        let a = K::CARD_RAM + k * 4;
        watchdog(m);
        m.spend(16 + 30);
        m.write_u16(a, a as u16 >> 8);
        m.spend(8);
        m.write_u16(a + 2, a as u16);
        m.spend(8 + dbra_step(k, pairs));
    }
    m.spend(8);
    for k in 0..pairs {
        let a = K::CARD_RAM + k * 4;
        watchdog(m);
        m.spend(16 + 30);
        let got = m.read_u16(a);
        m.spend(12);
        if got as u8 != (a >> 8) as u8 {
            return false;
        }
        m.spend(BN);
        let got = m.read_u16(a + 2);
        m.spend(12);
        if got as u8 != a as u8 {
            return false;
        }
        m.spend(BN + if k + 1 == pairs { DBRA_END } else { BRA });
    }
    true
}

/// Updates the books. Original: `$C10D4A`.
pub fn bookkeeping(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(K::BOOKKEEPING, K::BOOKKEEPING_DONE)
}

/// With a game installed, clears the machine; with none, continues in the BIOS
/// code. Original: `$C10D4E`.
pub fn find_game(m: &mut impl Machine) -> Flow {
    m.spend(24);
    let mut n = 0u8;
    let mut at = K::SLOT_TABLE;
    loop {
        m.spend(8);
        if m.read_u16(at) != 0 {
            m.spend(BT + JMP_ABS);
            return Flow::Goto(K::CLEAR);
        }
        at += 4;
        n = n.wrapping_add(1);
        m.spend(BN + 28);
        if n == m.read_u8(K::SLOT_COUNT) {
            m.spend(BN);
            return Flow::Goto(K::NO_GAME);
        }
        m.spend(BT);
    }
}

// --- Clearing.

/// `movem.l` of `n` zero registers down from `top`: writes from top to bottom,
/// word by word. Returns where it ends.
pub(super) fn movem_zero(m: &mut impl Memory, mut top: u32, n: u32) -> u32 {
    for _ in 0..n * 2 {
        top -= 2;
        m.write_u16(top, 0);
    }
    m.spend(20);
    top
}

/// One iteration of a downward clear with `movem.l d0-d3,-(a0)`.
pub(super) fn clear_down(m: &mut impl Machine, bytes: u32) -> bool {
    let mut r = m.regs();
    for _ in 0..bytes / 16 {
        r.a[0] = movem_zero(m, r.a[0], 4);
    }
    let again = count_down(&mut r.d[7]);
    m.spend(if again { BRA } else { DBRA_END });
    m.set_regs(r);
    again
}

/// Original: `$C10028`.
pub fn clear_start(m: &mut impl Machine) -> Flow {
    m.spend(BRA + 40);
    watchdog(m);
    m.spend(16);
    let mut r = m.regs();
    r.d[..4].fill(0);
    r.a[0] = K::WORK_RAM_END;
    r.d[7] = low(r.d[7], 0x1FF);
    m.set_regs(r);
    Flow::Goto(K::CLEAR_RAM)
}

pub(super) fn palette_clear_start(m: &mut impl Machine) {
    let mut r = m.regs();
    r.a[0] = K::PALETTE_END;
    r.d[7] = low(r.d[7], 0x7F);
    m.set_regs(r);
}

/// Original: `$C10050`.
pub fn clear_ram(m: &mut impl Machine) -> Flow {
    if clear_down(m, 0x80) {
        watchdog(m);
        m.spend(16);
        return Flow::Wait;
    }
    m.write_u8(hw::PAL_BANK1, 0);
    m.spend(40);
    palette_clear_start(m);
    Flow::Goto(K::CLEAR_PALETTE1)
}

/// One `movem` of the palette clear (four per iteration: one per routine,
/// because the picture is visible meanwhile). Tells whether the bank goes on.
pub(super) fn clear_palette<const STEP: u32>(m: &mut impl Machine, top: u32) -> Option<Flow> {
    let mut r = m.regs();
    r.a[0] = movem_zero(m, r.a[0], 4);
    let last = STEP == 3;
    let again = !last || count_down(&mut r.d[7]);
    if last {
        m.spend(if again { BRA } else { DBRA_END });
    }
    m.set_regs(r);
    again.then_some(Flow::Goto(if last { top } else { top + 4 * (STEP + 1) }))
}

/// Original: `$C10084`.
pub fn clear_palette1<const STEP: u32>(m: &mut impl Machine) -> Flow {
    if let Some(next) = clear_palette::<STEP>(m, K::CLEAR_PALETTE1) {
        return next;
    }
    watchdog(m);
    m.spend(16);
    m.write_u8(hw::PAL_BANK0, 0);
    m.spend(40);
    palette_clear_start(m);
    Flow::Goto(K::CLEAR_PALETTE0)
}

/// Original: `$C100AE`.
pub fn clear_palette0<const STEP: u32>(m: &mut impl Machine) -> Flow {
    if let Some(next) = clear_palette::<STEP>(m, K::CLEAR_PALETTE0) {
        return next;
    }
    watchdog(m);
    m.spend(16 + JSR);
    call(B::FIX_CLEAR, K::CLEAR_VRAM_START)
}

/// Sets up the VRAM clear (goes on from where `FIX_CLEAR` left it). Original:
/// `$C100CC`.
pub fn clear_vram_start(m: &mut impl Machine) -> Flow {
    m.spend(20);
    m.write_u16(hw::VRAM_MOD, 1);
    m.spend(12);
    m.write_u16(hw::VRAM_RW, B::FIX_EDGE.1);
    m.spend(16);
    watchdog(m);
    m.spend(16);
    let mut r = m.regs();
    r.a[1] = hw::VRAM_RW;
    r.d[1] = (r.d[1] & !0xFF) | 0xFF;
    r.d[7] = low(r.d[7], 0x5F3);
    m.set_regs(r);
    Flow::Goto(K::CLEAR_VRAM)
}

/// One iteration: 16 words, alternating both halves of `d1`. Original:
/// `$C100E8`.
pub fn clear_vram(m: &mut impl Machine) -> Flow {
    let mut r = m.regs();
    for _ in 0..8 {
        m.write_u16(hw::VRAM_RW, r.d[1] as u16);
        m.spend(12);
        m.write_u16(hw::VRAM_RW, (r.d[1] >> 16) as u16);
        m.spend(12);
    }
    let again = count_down(&mut r.d[7]);
    m.set_regs(r);
    if again {
        m.spend(BRA);
        watchdog(m);
        m.spend(16);
        return Flow::Wait;
    }
    m.spend(DBRA_END + 16);
    call(K::SPRITES_CLEAR, K::CLEAR_DONE)
}

/// Removes the sprites (the three control blocks) and sets the first tile
/// column to `$FF`. Original: `$C16F0C`.
pub fn sprites_clear(m: &mut impl Memory) {
    m.spend(20);
    m.write_u16(hw::VRAM_MOD, 1);
    m.spend(12);
    m.write_u16(hw::VRAM_ADDR, K::SCB2);
    m.spend(12);
    for v in [0x0FFF, 0, 0xBE00] {
        m.spend(8 + JSR);
        fill(m, v, 0x200);
    }
    m.write_u16(hw::VRAM_ADDR, 0);
    m.spend(12 + 4);
    m.write_u16(hw::VRAM_MOD, 2);
    m.spend(12 + 4 + BRA);
    fill(m, 0xFF, 0x20);
}

fn fill(m: &mut impl Memory, v: u16, n: u32) {
    for i in 0..n {
        m.write_u16(hw::VRAM_RW, v);
        m.spend(8 + dbra_step(i, n));
    }
    m.spend(RTS);
}

/// Stores the machine type and region. Original: `$C10132` y `$C1002C`.
pub fn clear_done(m: &mut impl Machine) -> Flow {
    m.spend(BRA + 34);
    let v = m.read_u16(K::MACHINE_ID);
    m.write_u16(bios_ram::MVS_FLAG, v);
    Flow::Goto(K::MAIN_INIT)
}

/// Empties the message queue and the pads. Original: `$C10136`.
pub fn main_init(m: &mut impl Machine) -> Flow {
    m.spend(32);
    m.write_u32(B::MESS_END, B::MESS_QUEUE);
    pads_init(m);
    Flow::Goto(K::MAIN)
}

/// Pad types from the switches. Original: `$C16FD4`.
pub fn pads_init(m: &mut impl Memory) {
    m.spend(108);
    for pad in B::PAD {
        m.write_u8(pad, 0);
    }
    let normal = m.read_u8(B::DIPSW) & K::DIP_MULTI != 0;
    m.spend(24 + if normal { BT } else { BN + 12 });
    if !normal {
        m.write_u8(B::PAD[0], B::PAD_TYPE_MULTI);
    }
    m.write_u8(B::POUTPUT, 0);
    m.spend(8 + RTS);
}

/// Main loop: depending on the state, initialises the game, shows the animation
/// or goes to the demo. Original: `$C10142`.
pub fn main_loop(m: &mut impl Machine) -> Flow {
    watchdog(m);
    m.spend(108);
    m.set_stack_pointer(B::RAM);
    let mode = m.read_u8(bios_ram::SYSTEM_MODE);
    m.write_u8(bios_ram::SYSTEM_MODE, mode & !bios_ram::SYSTEM_MODE_GAME);
    let state = u32::from(m.read_u8(B::STATE)) * 4;
    let to = m.read_u32(K::MAIN_TABLE + state);
    let mut r = m.regs();
    r.a[5] = B::RAM;
    r.d[0] = state;
    r.a[0] = to;
    m.set_regs(r);
    Flow::Goto(to)
}

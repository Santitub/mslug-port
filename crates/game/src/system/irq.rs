//! Interrupts: vblank and timer.
//!
//! Original: vblank vector (`$0008F6`), `VBlankTick_Master_001E5E`,
//! `Deferred_RunQueue_001efe`, `Deferred_Push_001f4a`, `$000960` (50 Hz
//! detection) and timer interrupt (`$0008D6`).

use super::{inc_u16, inc_u8, sound, video};
use crate::layout::{bios, bios_code, bios_ram, hw, routine, system as S};
use crate::mem::{Flow, Machine, Memory, Regs};

/// Vblank. While the BIOS is in charge (at boot, in the arcade menu) the vblank
/// is its own; with the game running, the frame's work is done, the BIOS reads
/// pads and coins, and the video registers are restored. Original: `$0008F6`.
pub fn vblank(m: &mut impl Machine) -> Flow {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JMP_ABS, JSR, RTE};
    if m.read_u8(bios_ram::SYSTEM_MODE) & bios_ram::SYSTEM_MODE_GAME == 0 {
        m.spend(16 + BN + JMP_ABS);
        return Flow::Goto(bios::SYSTEM_INT1);
    }
    // Each stretch is counted where it happens: sound commands go out from
    // here, and the Z80 receives them at this cycle. The time of a hardware
    // write goes after doing it.
    m.spend(16 + BT + 20 + JSR);
    // `movem.l d0-d7/a0-a6,-(a7)`: if the BIOS keeps control, the registers
    // stay on the stack.
    let saved = m.regs();
    let sp = m.stack_pointer();
    let frame = sp.wrapping_sub(60);
    for (i, v) in saved.d.iter().chain(saved.a.iter()).enumerate() {
        m.write_u32(frame + i as u32 * 4, *v);
    }
    m.set_stack_pointer(frame);
    vblank_tick(m);
    m.spend(JSR);
    detect_pal(m);
    let vram_mod = m.read_u16(hw::VRAM_MOD);
    m.spend(16 + 20 + 16 + 8);
    let mode = m.read_u16(S::LSPC_MODE_SHADOW);
    m.write_u16(hw::LSPC_MODE, mode & !hw::LSPC_MODE_TIMER_IRQ);
    m.spend(16 + JSR);
    m.call(bios::MESS_OUT);
    m.spend(20);
    m.write_u16(hw::VRAM_MOD, vram_mod);
    m.spend(20 + JSR);
    // When a game starts from the title, the BIOS takes control here and the
    // vblank does not return.
    m.spend(super::bios::VECTOR_JMP);
    if let Some(to) = super::bios::jsr(m, bios_code::RET_VBLANK_IO, super::bios::system_io) {
        return Flow::Goto(to);
    }
    m.set_stack_pointer(sp);
    m.write_u16(hw::LSPC_MODE, mode);
    m.spend(28);
    let addr = m.read_u16(S::VRAM_ADDR_SHADOW);
    m.write_u16(hw::VRAM_ADDR, addr);
    m.spend(28 + 20 + RTE);
    m.set_regs(saved);
    Flow::ReturnFromInterrupt
}

/// Work of every vblank: watchdog, sound queue and, if the game has finished a
/// frame, palette copy, deferred calls and sprites. Original:
/// `VBlankTick_Master_001E5E`.
pub fn vblank_tick(m: &mut impl Machine) {
    use crate::cycles::{BRA, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JSR, RTS};
    // Return through `SKIPPED_VBLANKS`: `addq` + `rts`.
    const SKIP: u32 = 16 + RTS;
    m.write_u16(hw::IRQ_ACK, hw::IRQ_ACK_VBLANK);
    m.spend(16);
    inc_u8(m, S::STALL_VBLANKS);
    m.spend(16 + 20);
    // If the game goes more than 10 vblanks without advancing, the watchdog is
    // left to reset the machine.
    if m.read_u8(S::STALL_VBLANKS) <= 10 {
        m.spend(BN);
        m.write_u8(hw::WATCHDOG, 0);
        m.spend(16);
    } else {
        m.spend(BT);
    }
    m.spend(16 + JSR);
    inc_u8(m, S::VBLANKS_THIS_FRAME);
    sound::pump(m);
    m.spend(16);
    let delay = m.read_u8(S::VBLANK_DELAY);
    if delay != 0 {
        m.spend(BN + 4 + 16 + BRA + SKIP);
        m.write_u8(S::VBLANK_DELAY, delay - 1);
        inc_u16(m, S::SKIPPED_VBLANKS);
        return;
    }
    m.spend(BT + 20);
    // This frame's work is already done, or (after the first) two vblanks have
    // not yet passed: the game runs at 30 frames per second.
    let too_soon = if m.read_u8(S::FRAME_STARTED) != 0 {
        let soon = m.read_u8(S::VBLANKS_THIS_FRAME) <= 1;
        m.spend(BN + 20 + if soon { BT } else { BN });
        soon
    } else {
        m.spend(BT);
        false
    };
    if too_soon {
        m.spend(SKIP);
        inc_u16(m, S::SKIPPED_VBLANKS);
        return;
    }
    m.spend(16);
    if m.read_u8(S::FRAME_READY) != 0 {
        m.spend(BT + SKIP);
        inc_u16(m, S::SKIPPED_VBLANKS);
        return;
    }
    m.spend(BN + 16);
    if m.read_u8(S::PAL_FLUSH_BLOCK) != 0 {
        m.spend(BT);
    } else {
        m.spend(BN + 16);
        if m.read_u8(S::PAL_FLUSH_REQUEST) != 0 {
            m.spend(BN + 16 + JSR);
            m.write_u8(S::PAL_FLUSH_REQUEST, 0);
            video::flush_palettes(m);
        } else {
            m.spend(BT);
        }
    }
    m.spend(JSR);
    run_deferred(m);
    m.spend(JSR);
    video::flush_sprite_queues(m);
    m.spend(16 + RTS);
    m.write_u8(S::FRAME_READY, 1);
}

/// Runs the calls the game has left for the vblank (each with its context in
/// `a6`). Original: `Deferred_RunQueue_001efe`.
pub fn run_deferred(m: &mut impl Machine) {
    use crate::cycles::{BRA, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JSR, RTS};
    m.spend(16 + 10);
    let vram_addr = m.read_u16(S::VRAM_ADDR_SHADOW);
    loop {
        m.spend(16 + 16);
        let r = m.read_u8(S::DEFERRED_READ);
        if r == m.read_u8(S::DEFERRED_WRITE) {
            m.spend(BT + 8 + 16 + RTS);
            break;
        }
        let wrap = r + 1 >= S::DEFERRED_LEN;
        m.spend(BN + 4 + 8 + if wrap { BN + 4 } else { BT } + 16 + 20 + 8 + 12 + 18 + 18 + JSR + BRA);
        let r = (r + 1) % S::DEFERRED_LEN;
        m.write_u8(S::DEFERRED_READ, r);
        let e = S::DEFERRED_QUEUE + u32::from(r) * 8;
        let ctx = m.read_u32(e + 4);
        let f = m.read_u32(e);
        let mut regs = m.regs();
        regs.a[6] = ctx;
        regs.a[0] = f;
        m.call_original(f, &mut regs);
        m.set_regs(regs);
    }
    m.write_u16(S::VRAM_ADDR_SHADOW, vram_addr);
}

/// Leaves `routine` for the next vblank, with `ctx` as context. If the queue is
/// full, it is lost. Original: `Deferred_Push_001f4a`.
pub fn defer(m: &mut impl Memory, routine: u32, ctx: u32) {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, RTS};
    let w = (m.read_u8(S::DEFERRED_WRITE) + 1) % S::DEFERRED_LEN;
    let wrap = m.read_u8(S::DEFERRED_WRITE) + 1 >= S::DEFERRED_LEN;
    m.spend(16 + 4 + 8 + if wrap { BN + 4 } else { BT } + 16);
    if w == m.read_u8(S::DEFERRED_READ) {
        m.spend(BT + RTS);
        return;
    }
    m.spend(BN + 4 + 8 + 12 + 20 + 18 + 18 + 16 + RTS);
    let e = S::DEFERRED_QUEUE + u32::from(w) * 8;
    m.write_u32(e + 4, ctx);
    m.write_u32(e, routine);
    m.write_u8(S::DEFERRED_WRITE, w);
}

/// Records whether the machine is 50 Hz. Original: `$000960`.
pub fn detect_pal(m: &mut impl Memory) -> bool {
    m.spend(4);
    let pal = m.read_u16(hw::LSPC_MODE) & hw::LSPC_MODE_PAL != 0;
    m.spend(16 + 8 + if pal { 8 + 4 } else { 10 } + 16 + 16);
    m.write_u8(S::IS_PAL, u8::from(pal));
    pal
}

/// Interrupts the game does not use. Original: `$0008F0` y `$0008F4`.
pub fn unused(m: &mut impl Machine) -> Flow {
    m.spend(crate::cycles::RTE);
    Flow::ReturnFromInterrupt
}

/// Timer interrupt: calls the hook set by the game. Original: `$0008D6`.
pub fn timer(m: &mut impl Machine) -> Flow {
    m.write_u16(hw::IRQ_ACK, hw::IRQ_ACK_TIMER);
    m.spend(112);
    let hook = m.read_u32(S::TIMER_IRQ_HOOK);
    if hook != routine::NOP {
        let saved = m.regs();
        let mut r: Regs = saved;
        m.call_original(hook, &mut r);
        // The original only saves a0.
        r.a[0] = saved.a[0];
        m.set_regs(r);
    } else {
        m.spend(crate::cycles::RTS);
    }
    Flow::ReturnFromInterrupt
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestMachine;

    #[test]
    fn deferred_queue_runs_in_order() {
        let mut m = TestMachine::default();
        defer(&mut m, 0x1000, 1);
        defer(&mut m, 0x2000, 2);
        run_deferred(&mut m);
        assert_eq!(m.calls, vec![0x1000, 0x2000]);
        run_deferred(&mut m);
        assert_eq!(m.calls.len(), 2);
    }

    #[test]
    fn bios_owns_vblank_until_game_starts() {
        let mut m = TestMachine::default();
        assert_eq!(vblank(&mut m), Flow::Goto(bios::SYSTEM_INT1));
        m.write_u8(bios_ram::SYSTEM_MODE, bios_ram::SYSTEM_MODE_GAME);
        assert_eq!(vblank(&mut m), Flow::ReturnFromInterrupt);
        assert_eq!(m.calls, vec![bios::MESS_OUT]);
        assert_eq!(m.read_u32(bios_code::FRAME_COUNT), 1);
    }
}

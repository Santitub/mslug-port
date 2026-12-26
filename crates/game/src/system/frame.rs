//! Frame loop: the task that sets the pace of the game.
//!
//! It is the first in the list. Waits for the vblank to do its work (palette,
//! sprites), then reads the pads, checks the pause and prepares the next frame;
//! then the scheduler goes on to the other tasks.
//! Original: `VBlank_FrameLoop_001f84`.

use super::{inc_u16, inc_u8, pads, palette, render, sound, tasks, video};
use crate::layout::{bios_ram, hw, routine, system as S, task as T};
use crate::cycles::{BRANCH_NOT_TAKEN, BRANCH_TAKEN};
use crate::mem::{Flow, Machine};

/// Setup (only once): resets the vblank counters, gives the vblank to the game
/// and leaves the wait as the task's routine. Original:
/// `VBlank_FrameLoop_001f84`.
pub fn start(m: &mut impl Machine) -> Flow {
    m.spend(256);
    m.write_u8(S::FRAME_PARAM_A, 0);
    m.write_u8(S::FRAME_PARAM_B, 3);
    let t = m.task_register();
    for off in [T::FLAGS, T::FLAGS2, T::FLAGS5, T::FLAGS3] {
        m.write_u8(t + off, 0);
    }
    for a in [
        S::DEFERRED_READ,
        S::DEFERRED_WRITE,
        S::VBLANK_DELAY,
        S::PAL_FLUSH_REQUEST,
        S::PAL_FLUSH_BLOCK,
        S::STALL_VBLANKS,
        S::FRAME_READY,
        S::FRAME_FLAG,
    ] {
        m.write_u8(a, 0);
    }
    let mode = m.read_u8(bios_ram::SYSTEM_MODE);
    m.write_u8(bios_ram::SYSTEM_MODE, mode | bios_ram::SYSTEM_MODE_GAME);
    m.write_u32(t + T::HANDLER, routine::FRAME_WAIT);
    let mut r = m.regs();
    r.a[1] = routine::FRAME_WAIT;
    m.set_regs(r);
    Flow::Goto(routine::FRAME_WAIT)
}

/// One pass of the frame wait. Counts the time instruction by instruction: this
/// is where the vblank usually comes in, and the original handles it after the
/// current one. Original: `$001FE2`.
pub fn wait(m: &mut impl Machine) -> Flow {
    inc_u16(m, S::IDLE_SPINS);
    m.spend(16);
    m.write_u8(S::STALL_VBLANKS, 0);
    m.spend(16);
    let started = m.read_u8(S::FRAME_STARTED) != 0;
    m.spend(20);
    m.spend(if started { BRANCH_NOT_TAKEN } else { BRANCH_TAKEN });
    if started {
        let soon = m.read_u8(S::VBLANKS_THIS_FRAME) <= 1;
        m.spend(20);
        m.spend(if soon { BRANCH_TAKEN } else { BRANCH_NOT_TAKEN });
        if soon {
            return Flow::Wait;
        }
    }
    let ready = m.read_u8(S::FRAME_READY) != 0;
    m.spend(16);
    m.spend(if ready { BRANCH_NOT_TAKEN } else { BRANCH_TAKEN });
    if !ready {
        return Flow::Wait;
    }
    m.write_u8(S::VBLANKS_THIS_FRAME, 0);
    m.spend(48);
    pads::read_frame(m);
    if pads::poll_pause(m) {
        // Paused: the frame does not advance (`bra` to the wait).
        m.spend(BRANCH_NOT_TAKEN);
        m.write_u16(S::SKIPPED_VBLANKS, 0);
        m.spend(16);
        m.write_u8(S::FRAME_READY, 0);
        m.spend(26);
        return Flow::Wait;
    }
    m.spend(BRANCH_TAKEN + 16);
    let reply = sound::poll_reply(m);
    m.write_u8(S::SOUND_REPLY_FRAME, reply);
    inc_u8(m, S::FRAME_COUNTER);
    let flag = m.read_u8(S::FRAME_FLAG);
    m.write_u8(S::FRAME_FLAG_PREV, flag);
    m.write_u8(S::FRAME_FLAG, 0);
    m.spend(16 + 16 + 16 + 16 + 16 + 16);
    tasks::store_active_players(m);
    let marked = m.read_u16(T::MARKED);
    m.write_u16(T::MARKED_PREV, marked);
    m.write_u16(T::MARKED, 0);
    m.write_u16(T::RUN_COUNT, 0);
    m.spend(16 + 16 + 16 + 16);
    m.write_u8(S::FRAME_STARTED, 1);
    m.spend(16 + 14 + 16);
    let a6 = m.task_register();
    video::begin_draw_frame(m);
    let spins = m.read_u16(S::IDLE_SPINS);
    m.write_u16(S::IDLE_SPINS, 0);
    m.write_u16(S::SKIPPED_VBLANKS, 0);
    m.spend(16 + 16 + 16 + 12 + 16);
    let mut r = m.regs();
    r.d[0] = u32::from(spins);
    r.a[6] = a6;
    m.set_regs(r);
    Flow::Return
}

/// Render task (last in the list): updates the palettes (without the vblank
/// copying them half done), asks for them to be copied, prepares the sprites
/// and leaves the frame waiting for the vblank. Original:
/// `VBlank_RenderFrame_002098`.
pub fn render(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    for off in [T::FLAGS, T::FLAGS2, T::FLAGS5, T::FLAGS3] {
        m.write_u8(t + off, 0);
    }
    m.write_u8(S::PAL_FLUSH_BLOCK, 0xFF);
    // Cycles: four `clr.b` (48), saving a6 (14), flagging (16) and `jsr`.
    m.spend(48 + 14 + 16 + crate::cycles::JSR);
    palette::update_all(m);
    m.write_u8(hw::NO_SHADOW, 0xFF);
    m.write_u8(S::PAL_FLUSH_REQUEST, 0xFF);
    m.write_u8(S::PAL_FLUSH_BLOCK, 0);
    // Three writes and `jsr`.
    m.spend(48 + crate::cycles::JSR);
    render::sort_and_render(m);
    // Here the original writes the d0 left by the render (any value will do:
    // only the write matters).
    let d0 = m.regs().d[0] as u8;
    m.write_u8(hw::NO_SHADOW, d0);
    m.set_task_register(t);
    m.spend(16 + 12);
    m.write_u8(S::FRAME_READY, 0);
    m.spend(16 + crate::cycles::RTS);
    Flow::Return
}

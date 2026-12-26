//! Boot, main loop and interrupts.
//!
//! Original: `mrom/asm/core/main_1e00.s` and `vectors_0000.s`.

use crate::flow::{Phase, Sound, PARKED_AT};
use crate::layout::ram;
use crate::math::{map_bank, ym};
use crate::{adpcm_a, adpcm_b, commands, fm, sequencer, ssg};

/// Rounds of the wait walked in one go.
const WAIT_CHUNK: usize = 64;

/// Runs a part of the program and returns the next one.
pub(crate) fn run_phase(s: &mut Sound, phase: Phase) -> Phase {
    match phase {
        Phase::Reset => {
            reset(s);
            Phase::Commands
        }
        Phase::Commands => {
            s.to(0x1E43);
            s.set(ram::TICK, s.b(ram::TICK).wrapping_add(1));
            s.call(0x1E43);
            commands::dispatch(s);
            Phase::Ssg
        }
        Phase::Ssg => {
            s.call(0x1E46);
            ssg::update(s);
            Phase::Fm
        }
        Phase::Fm => {
            s.call(0x1E49);
            fm::update(s);
            Phase::AdpcmA
        }
        Phase::AdpcmA => {
            s.call(0x1E4C);
            adpcm_a::update(s);
            Phase::AdpcmB
        }
        Phase::AdpcmB => {
            s.call(0x1E4F);
            adpcm_b::update(s);
            Phase::EffectTracks
        }
        Phase::EffectTracks => {
            s.call(0x1E52);
            sequencer::update_sfx(s);
            Phase::MusicTracks
        }
        Phase::MusicTracks => {
            s.call(0x1E55);
            sequencer::update_music(s);
            s.to(0x1E5B);
            Phase::Wait
        }
        Phase::Wait => wait(s),
        Phase::Parked => {
            let at = s.pc();
            for _ in 0..WAIT_CHUNK {
                s.jump(at);
            }
            Phase::Parked
        }
        Phase::BiosLoop | Phase::BiosTest => unreachable!("belongs to the BIOS program"),
    }
}

/// Boot: everything silent and the timer running.
///
/// Original: `Reset_0000` and `Main_Init_1E00`.
fn reset(s: &mut Sound) {
    s.to(0x0001);
    s.disable_interrupts();
    s.to(0x0003);
    s.out(0x18, 0);
    s.to(0x1E03);
    s.out(0x0C, 0);
    s.set_w(ram::YM_LATCH, 0x0004);
    s.call(0x1E0D);
    s.branch(0x1F88, false);
    map_bank(s, 2, 0x1F8B);
    s.ret(0x1FA5);
    s.call(0x1E10);
    commands::reset_ring(s);
    s.call(0x1E13);
    commands::reset(s);
    s.call(0x1E16);
    ssg::start(s);
    s.call(0x1E19);
    fm::start(s);
    s.call(0x1E1C);
    adpcm_a::start(s);
    s.call(0x1E1F);
    adpcm_b::start(s);
    s.call(0x1E22);
    sequencer::clear_music(s);
    s.call(0x1E25);
    sequencer::clear_sfx(s);
    s.set(ram::TICK_PENDING, 0);
    s.set(ram::ADPCM_ENDED, 0);
    s.set(ram::TICK_COUNT, 0);
    s.set(ram::TICKS_ELAPSED, 1);
    s.call(0x1E37);
    ym(s, 0x1E70, 4, 0x24, 0xAC);
    ym(s, 0x1E74, 4, 0x25, 0x03);
    ym(s, 0x1E78, 4, 0x27, 0x35);
    s.ret(0x1E79);
    s.to(0x1E3E);
    s.out(0x08, 0);
    s.to(0x1E3F);
    s.enable_interrupts();
}

/// Waits for the timer tick and passes on the tick count. Original:
/// `Main_WaitTick_1E5B`.
fn wait(s: &mut Sound) -> Phase {
    for _ in 0..WAIT_CHUNK {
        s.to(0x1E5C);
        let pending = s.b(ram::TICK_PENDING);
        if !s.branch(0x1E5D, pending == 0) {
            s.to(0x1E62);
            s.set(ram::TICK_PENDING, pending - 1);
            s.to(0x1E64);
            let count = s.b(ram::TICK_COUNT);
            s.to(0x1E66);
            s.set(ram::TICK_COUNT, 0);
            s.set(ram::TICKS_ELAPSED, count);
            s.to(0x1E3F);
            return Phase::Commands;
        }
    }
    Phase::Wait
}

/// YM2610 timer B: counts a tick and checks which samples have ended. Original:
/// `IRQ_Timer_1E7A`.
pub(crate) fn timer_interrupt(s: &mut Sound) {
    s.to(0x1E86);
    let [port, reg] = s.w(ram::YM_LATCH).to_le_bytes();
    ym(s, 0x1E8C, 4, 0x27, 0x35);
    s.to(0x1E91);
    let pending = s.b(ram::TICK_PENDING);
    if !s.branch(0x1E93, pending >= 2) {
        s.to(0x1E97);
        s.set(ram::TICK_PENDING, pending + 1);
    }
    s.to(0x1E99);
    s.set(ram::TICK_COUNT, s.b(ram::TICK_COUNT).wrapping_add(1));
    s.to(0x1E9B);
    let ended = s.input(6, s.st.last_status);
    s.to(0x1E9E);
    s.set(ram::ADPCM_ENDED, ended);
    loop {
        s.to(0x1EA2);
        let busy = s.ym_busy();
        if !s.branch(0x1EA2, busy) {
            break;
        }
    }
    // Selects again the register the interrupted routine had.
    s.to(0x1EA8);
    s.out(port, reg);
    s.to(0x1EB1);
    s.enable_interrupts();
    s.ret(0x1EB1);
}

/// Command from the 68000: 1 and 3 restart; the rest go to the ring. Original:
/// `NMI_Command_1ED6`.
pub(crate) fn command_interrupt(s: &mut Sound) {
    s.to(0x1EE0);
    s.out(0x08, 0);
    s.to(0x1EE2);
    let command = s.input(0, 0);
    if s.branch(0x1EE4, command == 1) {
        return park(s);
    }
    if s.branch(0x1EE9, command == 3) {
        s.push_return(0);
        s.ret(0x1F52);
        s.restore_interrupts();
        s.restart(0, Phase::Reset);
        return;
    }
    s.to(0x1EF0);
    let write = s.b(ram::RING_WRITE) & 0x0F;
    s.to(0x1EFA);
    s.set(ram::RING + write as u16, command);
    s.to(0x1F00);
    s.set(ram::RING_WRITE, (write + 1) & 0x0F);
    s.ret(0x1F08);
    s.restore_interrupts();
}

/// Command 1: silences the chip and stops in RAM, so that the BIOS can change
/// the sound ROM. Original: `NMI_SoftReset_1F0A`.
fn park(s: &mut Sound) {
    s.to(0x1F0B);
    s.disable_interrupts();
    ym(s, 0x1F10, 4, 0x07, 0xFF);
    ym(s, 0x1F14, 4, 0x11, 0x00);
    ym(s, 0x1F18, 4, 0x10, 0x01);
    ym(s, 0x1F1C, 4, 0xB5, 0x00);
    ym(s, 0x1F1E, 4, 0xB6, 0x00);
    ym(s, 0x1F21, 6, 0xB6, 0x00);
    ym(s, 0x1F23, 6, 0xB5, 0x00);
    ym(s, 0x1F27, 6, 0x00, 0xFF);
    for i in 0..6 {
        ym(s, 0x1F2B + 2 * i, 6, 0x08 + i as u8, 0x00);
    }
    // `jr $`
    s.to(0x1F3B);
    s.set(PARKED_AT, 0x18);
    s.set(PARKED_AT + 1, 0xFE);
    s.to(0x1F49);
    s.out(0x0C, 1);
    s.push_return(PARKED_AT);
    s.ret(0x1F49);
    s.restore_interrupts();
    s.restart(PARKED_AT, Phase::Parked);
}

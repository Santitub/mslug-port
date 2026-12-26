//! BIOS sound program (`sm1`): boot, main loop, timers and direct commands.
//!
//! The console boots with this ROM in place. The program silences the YM2610,
//! starts the timers and loops looking at a request queue (`bios_commands.rs`).
//! With the game it is empty: the BIOS only sends it command 1 (it stops in
//! RAM, so that the ROM can be changed for the cartridge's) and 3 (restart).
//! The music is in `bios_music.rs`.
//!
//! Slightly more than half of the ROM (samples, effects, script commands)
//! cannot be reached by any command. It is not ported: if it were reached, the
//! stretch ends with [`Sound::unported`] and the emulated Z80 goes on (see
//! `lib.rs`).
//!
//! It is not decompiled: the names are the port's and the addresses, those of
//! `sm1.sm1`. Timings in `flow_table.rs`.

use crate::bios_commands::{self, start_timers};
use crate::bios_music::update_track;
use crate::flow::{Phase, Sound};
use crate::layout::bios as ram;

/// Rounds of the main loop walked in one go.
const LOOP_CHUNK: usize = 8;

/// Calls at `at` the routine that writes to the YM2610 the register and value
/// of `rv` (high and low byte). `port`: 4 (part A) or 6 (part B). It does not
/// check whether the chip is busy: it waits a fixed time.
///
/// Original: `$2936` and `$2941`.
pub(crate) fn ym(s: &mut Sound, at: u16, port: u8, rv: u16) {
    let [reg, value] = rv.to_be_bytes();
    let base = if port == 4 { 0x2936 } else { 0x2941 };
    s.call(at);
    write(s, base + 4, base + 8, port, reg, value);
    s.ret(base + 10);
}

/// Writes `value` to `reg` of the YM2610 with two `out`s, each followed by its
/// wait, at `reg_at` and `value_at`.
pub(crate) fn write(s: &mut Sound, reg_at: u16, value_at: u16, port: u8, reg: u8, value: u8) {
    s.to(reg_at);
    s.out(port, reg);
    wait_reg(s, reg_at);
    s.to(value_at);
    s.out(port + 1, value);
    wait_value(s, value_at);
}

/// Wait after choosing the register (`rst 8`).
pub(crate) fn wait_reg(s: &mut Sound, at: u16) {
    s.call(at);
    s.ret(0x1626);
}

/// Wait after writing the value (`rst $10`).
pub(crate) fn wait_value(s: &mut Sound, at: u16) {
    s.call(at);
    s.ret(0x162D);
}

/// Walks to the jump at `at`, which is taken only in the unported part.
pub(crate) fn unused_jump(s: &mut Sound, at: u16, taken: bool) {
    if s.branch(at, taken) {
        s.unported();
    }
}

/// Walks to the jump at `at`, which is always taken except in the unported
/// part.
pub(crate) fn usual_jump(s: &mut Sound, at: u16, taken: bool) {
    if !s.branch(at, taken) {
        s.unported();
    }
}

/// Like [`unused_jump`], with a call.
fn unused_call(s: &mut Sound, at: u16, taken: bool) {
    if s.call_if(at, taken) {
        s.unported();
    }
}

/// Like [`usual_jump`], with the conditional `ret` that ends a routine.
fn usual_ret(s: &mut Sound, at: u16, taken: bool) {
    if !s.ret_if(at, taken) {
        s.unported();
    }
}

/// Boot: RAM to zero, chip silent and timer running.
///
/// Original: `$0000` and `$00D0`.
pub(crate) fn reset(s: &mut Sound) -> Phase {
    s.to(0x0001);
    s.disable_interrupts();
    s.to(0x00D9);
    s.set(ram::PARKED, 0);
    s.to(0x00DC);
    s.set(0xF800, 0);
    for i in 0..0x7FFu16 {
        s.clearing = 0xF800 + i;
        s.branch(0x00E5, i < 0x7FE);
        // Copies the previous byte: it drags along what a command leaves on the
        // stack.
        s.set(0xF801 + i, s.b(0xF800 + i));
    }
    s.to(0x00EC);
    s.set(0xFE2C, 0xFF);
    s.to(0x00EF);
    s.set(0xFE30, 0xFF);
    s.to(0x00F2);
    s.set(0xFE31, 0xFF);
    s.to(0x00F7);
    s.set(0xFE25, 3);
    silence_fm(s, 0x00F7);
    silence_adpcm(s, 0x00FA);
    s.call(0x00FD);
    silence_ssg(s);
    s.to(0x0104);
    s.out(0xC0, 1);
    ym(s, 0x0107, 4, 0x2730);
    ym(s, 0x010D, 4, 0x1001);
    ym(s, 0x0113, 4, 0x1C00);
    for (after, at) in [(0x011A, 0xFE65), (0x011D, 0xFC33), (0x0120, 0xFE2F), (0x0123, 0xFE29), (0x0126, 0xFE28)] {
        s.to(after);
        s.set(at, 0);
    }
    s.call(0x0128);
    set_timer(s, 3);
    s.to(0x0130);
    s.set(0xFE1E, 0x0A);
    start_timers(s, 0x0130);
    s.to(0x0135);
    s.out(0x08, 0x0A);
    Phase::BiosLoop
}

/// Releases the four FM notes. Original: `$09A3`.
pub(crate) fn silence_fm(s: &mut Sound, at: u16) {
    s.call(at);
    ym(s, 0x09A6, 4, 0x2801);
    ym(s, 0x09AC, 4, 0x2802);
    ym(s, 0x09B2, 4, 0x2805);
    ym(s, 0x09B8, 4, 0x2806);
    s.ret(0x09BB);
}

/// Silences the three SSG channels, except with sound `$7F`. Original: `$09BC`.
pub(crate) fn silence_ssg(s: &mut Sound) {
    s.to(0x09BF);
    let mode = s.b(ram::MODE);
    if s.ret_if(0x09C1, mode == 4) {
        return;
    }
    ym(s, 0x09C5, 4, 0x0800);
    ym(s, 0x09CB, 4, 0x0900);
    ym(s, 0x09D1, 4, 0x0A00);
    s.ret(0x09D4);
}

/// Stops the samples: the six ADPCM-A channels and ADPCM-B. Original: `$09D5`.
pub(crate) fn silence_adpcm(s: &mut Sound, at: u16) {
    s.call(at);
    ym(s, 0x09DF, 6, 0x0087);
    ym(s, 0x09E5, 4, 0x1C07);
    for (i, at) in [0x09E9u16, 0x09FB, 0x0A0D].into_iter().enumerate() {
        s.to(at + 3);
        let keep = s.b(0xFE42 + i as u16);
        unused_jump(s, at + 4, keep != 0);
        ym(s, at + 8, 6, 0x0080 | 8 << i);
        ym(s, at + 14, 4, 0x1C00 | 8 << i);
    }
    s.to(0x0A22);
    let mode = s.b(ram::MODE);
    unused_jump(s, 0x0A24, mode == 3);
    ym(s, 0x0A29, 4, 0x1001);
    ym(s, 0x0A2F, 4, 0x1000);
    ym(s, 0x0A35, 4, 0x1C80);
    ym(s, 0x0A3B, 4, 0x1C00);
    ym(s, 0x0A41, 6, 0x013F);
    s.ret(0x0A46);
}

/// Sets timer A to pace `speed` of the table. Original: `$2910`.
fn set_timer(s: &mut Sound, speed: u16) {
    let entry = ram::TIMER_TABLE + 2 * (speed & 0x0F);
    let [low, high] = [s.b(entry), s.b(entry + 1)];
    ym(s, 0x2923, 4, 0x2500 | low as u16);
    s.to(0x2929);
    s.set(ram::TIMER + 5, low);
    ym(s, 0x292D, 4, 0x2400 | high as u16);
    s.to(0x2933);
    s.set(ram::TIMER + 4, high);
    s.ret(0x2935);
}

/// Main loop: looks at one slot of the queue per round. Original: `$0135`.
pub(crate) fn main_loop(s: &mut Sound) -> Phase {
    for _ in 0..LOOP_CHUNK {
        s.to(0x0139);
        s.set(0xFE58, 0);
        s.to(0x013C);
        s.set(ram::PARKED, 0);
        s.to(0x013D);
        s.enable_interrupts();
        s.to(0x0140);
        let slot = s.b(ram::SLOT) & 7;
        s.to(0x0145);
        s.set(ram::SLOT_NOW, slot);
        s.to(0x0151);
        s.set(ram::SLOT, slot + 1);
        s.to(0x0152);
        let request = s.b(ram::QUEUE + 2 * slot as u16);
        if s.call_if(0x0153, request != 0) {
            bios_commands::dispatch(s, slot);
        }
        s.to(0x0157);
        s.enable_interrupts();
        s.to(0x015A);
        let other = s.b(0xFE65);
        usual_jump(s, 0x015B, other == 0);
        if s.lost() {
            break;
        }
    }
    Phase::BiosLoop
}

/// YM2610 timer: A drives the sound and B, the music. Collects the finished
/// samples and re-arms the one that went off. Original: `$1EB5`.
pub(crate) fn timer_interrupt(s: &mut Sound) {
    s.to(0x0039);
    s.disable_interrupts();
    s.to(0x1EC2);
    s.set(ram::TICK_A, 0xFF);
    s.to(0x1EC5);
    s.set(ram::TICK_B, 0xFF);
    s.to(0x1EC9);
    // The stack holds the return addresses and 6 register pairs.
    s.set_w(ram::TIMER_SP, ram::STACK - 2 * s.returns().len() as u16 - 12);
    s.to(0x1ECB);
    let ended = s.input(6, s.st.last_status);
    s.to(0x1ECE);
    s.set(ram::ADPCM_ENDED, ended);
    unused_call(s, 0x1ED0, ended & 0x80 != 0);
    for channel in (0..6u16).rev() {
        let at = 0x1EDA + 10 * (5 - channel);
        if s.call_if(at, ended >> channel & 1 != 0) {
            sample_ended(s, channel);
        }
    }
    s.to(0x1F11);
    let status = s.input(4, 1);
    s.to(0x1F14);
    s.set(ram::STATUS, status);
    if s.branch(0x1F16, status & 2 != 0) {
        s.to(0x1FD1);
        s.set(ram::TICK_B, 0);
        s.to(0x1FD4);
        s.set(0xFC38, 0);
        s.to(0x1FD7);
        let playing = s.b(ram::SONG_ON);
        if !s.branch(0x1FD8, playing == 0) {
            update_song(s);
        }
    } else {
        // Jumps to the next instruction: only the time it takes changes.
        s.branch(0x1F1B, status & 1 != 0);
        s.to(0x1F21);
        s.set(ram::TICK_A, 0);
        s.to(0x1F26);
        s.set(0xFC38, 1);
        update_sounds(s);
    }
    end_timer(s);
}

/// Re-arms the timer and returns. Original: `$2253`.
pub(crate) fn end_timer(s: &mut Sound) {
    s.to(0x2256);
    let tick_b = s.b(ram::TICK_B);
    if s.branch(0x2257, tick_b != 0) {
        s.call(0x2260);
        ym(s, 0x161B, 4, 0x271F);
        s.ret(0x161E);
    } else {
        s.call(0x225A);
        ym(s, 0x1622, 4, 0x272F);
        s.ret(0x1625);
    }
    s.to(0x226C);
    s.enable_interrupts();
    s.ret(0x226C);
}

/// One tick of the eleven music tracks. Original: `$1FDB`.
fn update_song(s: &mut Sound) {
    let fading = s.b(ram::FADING);
    unused_call(s, 0x1FE7, fading != 0);
    for (i, voice) in (1..=4).chain(8..=14).enumerate() {
        let i = i as u16;
        update_track(s, 0x1FF3 + 0x13 * i, voice, ram::SONG_TRACKS + 0x10 * i, &mut 0);
        unused_call(s, 0x1FFA + 0x13 * i, fading != 0);
    }
}

/// The tick of timer A: it only has work if something of the SSG is playing.
///
/// Original: `$1F26-$1FB9`, with `$118C`, `$1CB5`, `$1BF9`, `$1E24` and
/// `$1A18`.
fn update_sounds(s: &mut Sound) {
    s.call(0x1F26);
    s.to(0x118F);
    let quiet = s.b(ram::NO_SOUNDS);
    if s.branch(0x1190, quiet != 0) {
        s.call(0x11B3);
        silence_ssg(s);
        s.to(0x11B9);
        let mode = s.b(ram::MODE);
        if !s.ret_if(0x11BB, mode == 4) {
            s.to(0x11C0);
            s.set(ram::JINGLE_ON, 0);
            s.ret(0x11C0);
        }
    } else {
        for i in 0..3 {
            let sliding = s.b(ram::SLIDES + 0x0B * i);
            usual_jump(s, 0x11A1, sliding == 0);
            s.branch(0x11AE, i < 2);
        }
        s.ret(0x11B2);
    }

    s.call(0x1F29);
    s.to(0x1CB8);
    let v = s.b(0xFE2F);
    unused_jump(s, 0x1CB9, v != 0);
    s.to(0x1CBE);
    let v = s.b(0xFC33);
    usual_ret(s, 0x1CBF, v == 0);

    s.call(0x1F2C);
    s.to(0x1BFC);
    let v = s.b(0xFE2F);
    unused_jump(s, 0x1BFD, v != 0);
    s.to(0x1C02);
    let v = s.b(0xFA88);
    usual_ret(s, 0x1C03, v == 0);

    s.call(0x1F2F);
    s.to(0x1E27);
    let v = s.b(0xFE2F);
    if s.ret_if(0x1E28, v != 0) {
        return s.unported();
    }
    s.to(0x1E2C);
    let v = s.b(0xFE1D);
    usual_ret(s, 0x1E2D, v == 0);

    for track in 1..5u16 {
        s.call(0x1F34 + 5 * (track - 1));
        idle_track(s, track);
    }
    s.to(0x1F49);
    let playing = s.b(ram::JINGLE_ON);
    if !s.branch(0x1F4A, playing == 0) {
        let mut left = 0;
        for (i, (voice, t)) in ram::JINGLE_TRACKS.into_iter().enumerate() {
            update_track(s, 0x1F56 + 12 * i as u16, voice, t, &mut left);
        }
    }
    for (at, flag) in [(0x1F7D, 0xFBF3), (0x1F8F, 0xFBFC), (0x1FA1, 0xFC05)] {
        s.to(at + 3);
        let v = s.b(flag);
        usual_jump(s, at + 4, v == 0);
    }
    s.to(0x1FB6);
    let v = s.b(0xFC35);
    usual_jump(s, 0x1FB7, v == 0);
}

/// Checks that track `track` is stopped.
///
/// Original: `$1A18` and `$1BED`.
fn idle_track(s: &mut Sound, track: u16) {
    s.ret_if(0x1A1A, false);
    s.to(0x1A25);
    let wait = s.b(ram::TRACK_WAITS + track - 1);
    if s.ret_if(0x1A26, wait != 0) {
        return s.unported();
    }
    s.call(0x1A2A);
    for i in 1..=track {
        s.branch(0x1BF6, i < track);
    }
    s.ret(0x1BF8);
    s.to(0x1A33);
    let data = s.w(ram::TRACKS + 0x10 * track + 4);
    usual_ret(s, 0x1A39, data == 0);
}

/// The sample of an ADPCM-A channel has ended: clears its flag.
///
/// Original: `$0298`, with `$0315`, `$02EE` and `$02FC`.
fn sample_ended(s: &mut Sound, channel: u16) {
    s.to(0x0299);
    s.disable_interrupts();
    let mask = s.b(ram::CHANNEL_MASKS + channel);
    ym(s, 0x02A5, 4, 0x1C00 | mask as u16);
    ym(s, 0x02AB, 4, 0x1C00);
    s.call(0x02AF);
    s.ret(0x0324);
    s.to(0x02B4);
    let voice = s.b(ram::CHANNEL_VOICES + 7 * channel);
    usual_jump(s, 0x02B4, voice == 0);
    s.call(0x02EA);
    s.call(0x02EF);
    // Only channels 3-5 have a record.
    let none = s.branch(0x02FF, channel < 3);
    s.ret(0x0314);
    if !s.ret_if(0x02F2, none) {
        let slot = ram::CHANNEL_SLOTS + 9 * (channel - 3);
        s.to(0x02F7);
        s.set(slot, 0);
        s.to(0x02FB);
        s.set(slot + 2, 0);
        s.ret(0x02FB);
    }
    s.ret(0x02ED);
}

/// Command from the 68000: 1, 3 and `$10` are served here; the rest go to the
/// queue. Original: `$0066`.
pub(crate) fn command_interrupt(s: &mut Sound) {
    s.to(0x006C);
    let command = s.input(0, 1);
    if s.branch(0x006F, command == 1) {
        park(s);
    } else if s.branch(0x0074, command == 3) {
        restart(s);
    } else if s.branch(0x0079, command == 0x10) {
        s.push_return(0x0E35);
        s.ret(0x0B9E);
        s.restore_interrupts();
        s.restart(0x0E35, Phase::BiosTest);
    } else {
        // During the RAM test, the command's stack would change what it
        // measures.
        if matches!(s.returns().last(), Some(0x0E79..=0x0EED)) {
            return s.unported();
        }
        if s.returns().last() == Some(&0x00E5) {
            let at = s.clearing;
            let pushed = [at, at + 1, 0xFFFF - at, 0x0044, 0x00E5];
            for (i, v) in pushed.into_iter().enumerate() {
                s.set_w(ram::STACK - 10 + 2 * i as u16, v);
            }
            if command != 0 {
                s.set_w(ram::STACK - 12, 0x008B);
            }
        }
        if !s.branch(0x007D, command == 0) {
            enqueue(s, command);
        }
        s.ret(0x00BD);
        s.restore_interrupts();
    }
}

/// Notes a command in the queue, other than in the slot being looked at, and
/// answers.
///
/// Original: `$0080` and `$0B66`.
fn enqueue(s: &mut Sound, command: u8) {
    let hold = s.b(0xFE58);
    unused_jump(s, 0x0084, hold != 0);
    s.call(0x0088);
    s.to(0x0B69);
    let looking = s.b(ram::SLOT_NOW);
    s.to(0x0B6D);
    let free = s.b(ram::SLOT_FREE) & 7;
    if !s.ret_if(0x0B70, free != looking) {
        s.to(0x0B74);
        let free = s.b(ram::SLOT_FREE);
        s.to(0x0B78);
        s.set(ram::SLOT_FREE, free.wrapping_add(1));
        s.ret(0x0B78);
    }
    s.to(0x008E);
    let slot = s.b(ram::SLOT_FREE) & 7;
    let entry = ram::QUEUE + 2 * slot as u16;
    s.to(0x009A);
    s.set(entry, 0xFF);
    s.to(0x009C);
    s.set(entry + 1, command);
    s.to(0x00A2);
    s.set(ram::SLOT_FREE, (slot + 1) & 7);
    s.to(0x00A6);
    s.set(0xFE2C, 0);
    s.to(0x00B3);
    let answer = s.b(0xFE69) | 0x80;
    s.to(0x00B7);
    s.out(0x0C, answer);
    s.to(0x00B9);
    s.out(0x00, answer);
}

/// Command 1: silences the chip and stops in RAM, so that the BIOS can change
/// the sound ROM.
///
/// Original: `$0B79` and `$0BAF`.
fn park(s: &mut Sound) {
    s.to(0x0B7D);
    s.out(0x0C, 0);
    s.to(0x0B7F);
    s.out(0x00, 0);
    s.push_return(0x0BAF);
    s.ret(0x0B86);
    s.restore_interrupts();
    s.to(0x0BB0);
    s.disable_interrupts();
    s.to(0x0BB3);
    s.out(0x0C, 0);
    for i in 0..0x30 {
        s.branch(0x0BB5, i < 0x2F);
    }
    s.to(0x0BBA);
    s.out(0x0C, 0);
    for (after, at) in [(0x0BBD, 0xFE2F), (0x0BC0, 0xFE29), (0x0BC3, 0xFE28)] {
        s.to(after);
        s.set(at, 0);
    }
    s.to(0x0BC4);
    s.disable_interrupts();
    ym(s, 0x0BC7, 4, 0xB500);
    ym(s, 0x0BCA, 6, 0xB500);
    ym(s, 0x0BD0, 4, 0xB600);
    ym(s, 0x0BD3, 6, 0xB600);
    ym(s, 0x0BD9, 6, 0x00BF);
    ym(s, 0x0BDF, 4, 0x1001);
    ym(s, 0x0BE5, 4, 0x1CBF);
    ym(s, 0x0BEB, 4, 0x1C00);
    // Volume of the FM operators to the minimum.
    for i in 0..13u16 {
        ym(s, 0x0BF3, 4, 0x417F + (i << 8));
        ym(s, 0x0BF6, 6, 0x417F + (i << 8));
        s.branch(0x0BFF, i < 12);
    }
    ym(s, 0x0C04, 4, 0x2801);
    ym(s, 0x0C0A, 4, 0x2802);
    ym(s, 0x0C10, 4, 0x2805);
    ym(s, 0x0C16, 4, 0x2806);
    ym(s, 0x0C1C, 4, 0x0800);
    ym(s, 0x0C22, 4, 0x0900);
    ym(s, 0x0C28, 4, 0x0A00);
    // `jp $FFFD`
    s.to(0x0C30);
    s.set(ram::PARKED_AT, 0xC3);
    s.to(0x0C33);
    s.set_w(ram::PARKED_AT + 1, ram::PARKED_AT);
    s.to(0x0C38);
    s.set(ram::PARKED, 1);
    s.to(0x0C3A);
    s.out(0x0C, 1);
    s.jump(0x0C3A);
    s.restart(ram::PARKED_AT, Phase::Parked);
}

/// Command 3: boots again.
///
/// Original: `$0B88` and `$0CFC`.
fn restart(s: &mut Sound) {
    s.to(0x0B8C);
    s.out(0x0C, 0);
    s.to(0x0B8E);
    s.out(0x00, 0);
    s.push_return(0x0CFC);
    s.ret(0x0B95);
    s.restore_interrupts();
    s.to(0x0CFD);
    s.disable_interrupts();
    s.to(0x0D02);
    s.set(ram::RESTARTED, 1);
    s.to(0x0D05);
    s.out(0x0C, 0);
    s.to(0x0D07);
    s.out(0x00, 0);
    s.jump(0x0D07);
    s.restart(0, Phase::Reset);
}

//! Track commands: notes (`$00-$BF`) and control (`$C0-$D9`). Original:
//! `mrom/asm/seq/opcodes_5362.s`.

use crate::channel::{change_multiples, change_volume, note_on};
use crate::flow::Sound;
use crate::layout::{ram, track};
use crate::math::{map_bank, percent, semitone};
use crate::sequencer::{set_fade, set_ratio};

/// How the track goes on after a command.
pub enum Next {
    Continue,
    /// The note has not found a channel.
    NoChannel,
    /// It stops (and goes silent).
    Stop,
    /// It has reached its end.
    End,
}

/// Levels of loops and subroutines (bytes of the stack).
const STACK_SIZE: u8 = 6;
/// Centre of the pitch offset: `$D7`/`$D8` do not go beyond `±$1000`.
const BEND_LIMIT: u16 = 0x1000;

/// Values taken by the notes that do not bring them.
pub fn reset_last_note(s: &mut Sound, t: u16) {
    s.set(t + track::LAST_NOTE, 0x40);
    s.set(t + track::LAST_WAIT, 0xC0);
    s.set(t + track::LAST_HOLD, 0xC0);
    s.set(t + track::LAST_VOLUME, 0x7F);
}

fn set_flag(s: &mut Sound, t: u16, flag: u8, on: bool) {
    let f = s.b(t + track::FLAGS);
    s.set(t + track::FLAGS, if on { f | flag } else { f & !flag });
}

/// Runs a track command. Original: `Seq_TrackFetch_5362`.
pub fn run(s: &mut Sound, t: u16) -> Next {
    let bank = s.b(t + track::BANK);
    let same = s.b(ram::BANK) == bank;
    if !s.branch(0x5369, same) {
        map_bank(s, bank, 0x536C);
    }
    let at = s.w(ram::SEQ_PTR);
    let code = s.b(at);
    let at = at.wrapping_add(1);
    if s.branch(0x538E, code >= 0xDA) {
        return Next::Stop;
    }
    if s.branch(0x5393, code < 0xC0) {
        return note(s, t, code, at);
    }
    s.jump_to(0x53A2, 0x53A3 + 3 * (code - 0xC0) as u16);
    control(s, t, code, at)
}

fn control(s: &mut Sound, t: u16, code: u8, at: u16) -> Next {
    let v = s.b(at);
    let v2 = s.b(at.wrapping_add(1));
    let word = u16::from_le_bytes([v, v2]);
    // Position after a command with `n` data bytes.
    let skip = |n: u16| at.wrapping_add(n);
    let mut next = skip(1);
    match code {
        // Instrument.
        0xC0 => s.set(t + track::INSTRUMENT, v),
        0xC1 => {
            s.set_w(t + track::INSTRUMENT, word);
            next = skip(2);
        }
        // Jump.
        0xC2 => {
            next = skip(2).wrapping_add(word);
            reset_last_note(s, t);
        }
        // Repeat on the same channel.
        0xC3 => {
            let off = s.branch(0x569D, v == 0);
            set_flag(s, t, track::KEEP_CHANNEL, !off);
        }
        // Subrutina.
        0xC4 => {
            s.set_w(ram::SEQ_PTR, skip(2).wrapping_add(word));
            let top = s.b(t + track::STACK_TOP);
            if s.branch(0x566B, top == 0) {
                return Next::Continue;
            }
            let top = top.wrapping_sub(2);
            if s.branch(0x5672, top >= STACK_SIZE) {
                return Next::Stop;
            }
            s.set(t + track::STACK_TOP, top);
            s.set_w(t + track::STACK + top as u16, skip(2));
            reset_last_note(s, t);
            return Next::Continue;
        }
        // End of subroutine or of track.
        0xC5 => {
            let top = s.b(t + track::STACK_TOP);
            if !s.branch(0x55A3, top < STACK_SIZE) {
                return Next::End;
            }
            s.set(t + track::STACK_TOP, top + 2);
            next = s.w(t + track::STACK + top as u16);
            reset_last_note(s, t);
        }
        0xC6 => s.set(t + track::VIBRATO, v & 0x7F),
        0xC7 => s.set(t + track::TREMOLO, v & 0x7F),
        0xC8 => s.set(t + track::GLIDE, v & 0x7F),
        // Pedal: the notes are not released.
        0xC9 => {
            let off = s.branch(0x5563, v == 0);
            set_flag(s, t, track::SUSTAIN, !off);
        }
        // Pitch offset and wait.
        0xCA => {
            let high = if word & 0x2000 != 0 { 0xFF } else { 0 };
            s.set_w(t + track::BEND, u16::from_le_bytes([(word >> 5) as u8, high]));
            s.set(t + track::WAIT, s.b(skip(2)));
            next = skip(3);
        }
        0xCB => s.set(t + track::WAIT, v),
        // Side: 3 both, 2 left, 1 right.
        0xCC => {
            let pan = if s.branch(0x5527, v == 0x40) {
                3
            } else if s.branch(0x552B, v < 0x40) {
                2
            } else {
                1
            };
            s.set(t + track::PAN, pan);
        }
        0xCD => {
            s.set_w(ram::SEQ_PTR, skip(2));
            s.call(0x5517);
            set_ratio(s, v, v2);
            return Next::Continue;
        }
        0xCE => s.set(t + track::VOLUME, percent(v & 0x7F)),
        // Start of loop: the number of rounds goes at the end.
        0xCF => {
            s.set_w(ram::SEQ_PTR, at);
            let top = s.b(t + track::STACK_TOP).wrapping_sub(1);
            if s.branch(0x55DE, top >= STACK_SIZE) {
                return Next::Stop;
            }
            s.set(t + track::STACK_TOP, top);
            s.set(t + track::STACK + top as u16, 0);
            next = at;
            reset_last_note(s, t);
        }
        0xD0 => return loop_end(s, t, at),
        0xD1 => {
            if s.branch(0x54CD, v < 0x40) {
                set_flag(s, t, track::PORTAMENTO_ON, false);
                s.set_w(t + track::BEND, 0);
            } else {
                let on = s.b(t + track::FLAGS) & track::PORTAMENTO_ON != 0;
                set_flag(s, t, track::PORTAMENTO_ON, true);
                if !s.branch(0x54D8, on) {
                    s.set(t + track::GLIDE_FROM, 0xFF);
                }
            }
        }
        0xD2 => s.set(t + track::PORTAMENTO, v),
        // Volume and multiples of the FM operators.
        0xD3..=0xD6 => {
            s.set(t + track::WAIT, v2);
            s.set_w(ram::SEQ_PTR, skip(2));
            let o = 0x14 * (code - 0xD3) as u16;
            s.call(0x542B + o);
            let ok = match code {
                0xD3 => change_volume(s, t, v, false),
                0xD4 => change_volume(s, t, v, true),
                0xD5 => change_multiples(s, t, v, true),
                _ => change_multiples(s, t, v, false),
            };
            let lost = s.branch(0x542E + o, !ok);
            return if lost { Next::NoChannel } else { Next::Continue };
        }
        // Raises the pitch.
        0xD7 => {
            let base = s.w(t + track::BEND).wrapping_sub(BEND_LIMIT);
            let (sum, over) = base.overflowing_add(v as u16);
            let sum = if s.branch(0x548A, !over) { sum } else { 0xFFFF };
            s.set_w(t + track::BEND, sum.wrapping_add(BEND_LIMIT));
            s.set(t + track::WAIT, v2);
            next = skip(2);
        }
        // Lowers it.
        0xD8 => {
            let base = s.w(t + track::BEND).wrapping_add(BEND_LIMIT);
            let (diff, under) = base.overflowing_sub(v as u16);
            let diff = if s.branch(0x54B3, !under) { diff } else { 0 };
            s.set_w(t + track::BEND, diff.wrapping_sub(BEND_LIMIT));
            s.set(t + track::WAIT, v2);
            next = skip(2);
        }
        // Notice to the 68000; the low bit changes so that it can tell them
        // apart.
        0xD9 => {
            let toggle = s.b(ram::REPLY_TOGGLE).wrapping_add(1);
            s.to(0x5407);
            s.set(ram::REPLY_TOGGLE, toggle);
            s.to(0x540C);
            s.out(0x0C, (v & 0x3F) * 2 + 0x80 | toggle & 1);
        }
        // `$DA`: unreachable, the original stops the track before looking at
        // it.
        _ => {
            s.set(ram::FADE_DOWN, 1);
            s.set_w(ram::SEQ_PTR, next);
            s.call(0x541A);
            set_fade(s, v);
            return Next::Continue;
        }
    }
    s.set_w(ram::SEQ_PTR, next);
    Next::Continue
}

/// End of loop: rounds (0 = forever) and jump to the start. Original:
/// `SeqOp_D0_LoopEnd_5605`.
fn loop_end(s: &mut Sound, t: u16, at: u16) -> Next {
    let top = s.b(t + track::STACK_TOP);
    if s.branch(0x560A, top >= STACK_SIZE) {
        return Next::Stop;
    }
    let counter = t + track::STACK + top as u16;
    let left = s.b(counter);
    let done = if !s.branch(0x561C, left == 0) {
        let last = s.branch(0x561F, left == 1);
        if !last {
            s.set(counter, left - 1);
        }
        last
    } else {
        let times = s.b(at);
        !s.branch(0x5626, times == 0) && {
            let last = s.branch(0x5629, times == 1);
            if !last {
                s.set(counter, times - 1);
            }
            last
        }
    };
    let after = at.wrapping_add(3);
    if done {
        s.branch(0x564D, false);
        s.set(t + track::STACK_TOP, top + 1);
        s.set_w(ram::SEQ_PTR, after);
    } else {
        s.set_w(ram::SEQ_PTR, after.wrapping_add(s.w(at.wrapping_add(1))));
        reset_last_note(s, t);
    }
    Next::Continue
}

/// Note: the top five bits give it relative to the previous one and the bottom
/// three say which values repeat (wait, duration and volume). Original:
/// `Seq_NoteEvent_56EA`.
fn note(s: &mut Sound, t: u16, code: u8, mut at: u16) -> Next {
    let mut read = |s: &Sound| {
        let v = s.b(at);
        at = at.wrapping_add(1);
        v
    };
    let note = if s.branch(0x56EF, code & 0xF8 == 0xB8) {
        read(s)
    } else {
        (code >> 3).wrapping_sub(0x0B).wrapping_add(s.b(t + track::LAST_NOTE))
    };
    s.set(t + track::LAST_NOTE, note);
    s.set(ram::NOTE, note);
    let mut value = |s: &mut Sound, bit: u8, branch: u16, field: u16| {
        if !s.branch(branch, code & bit != 0) {
            let v = read(s);
            s.set(t + field, v);
        }
        s.b(t + field)
    };
    let wait = value(s, 1, 0x5709, track::LAST_WAIT);
    s.set(t + track::WAIT, wait);
    s.set(ram::NOTE_WAIT, wait);
    let hold = value(s, 2, 0x571B, track::LAST_HOLD);
    s.set(ram::NOTE_HOLD, hold);
    let volume = value(s, 4, 0x572A, track::LAST_VOLUME);
    s.set(ram::NOTE_VOLUME, volume);
    s.set_w(ram::SEQ_PTR, at);
    if !s.branch(0x573C, s.b(t + track::FLAGS) & track::PORTAMENTO_ON == 0) {
        // Starts at the pitch of the previous note.
        let from = s.b(t + track::GLIDE_FROM);
        if !s.branch(0x5744, from == 0xFF) {
            let distance = semitone(s, from).wrapping_sub(semitone(s, note));
            s.set_w(t + track::BEND, s.w(t + track::BEND).wrapping_add(distance));
        }
    }
    s.set(t + track::GLIDE_FROM, note);
    if s.branch(0x5774, hold == 0) {
        return Next::Continue;
    }
    // The original means to check the volume too, but does not compare it.
    s.branch(0x577A, false);
    s.call(0x577D);
    let ok = note_on(s, t);
    if s.branch(0x5780, !ok) {
        return Next::NoChannel;
    }
    Next::Continue
}

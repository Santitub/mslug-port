//! Music and sounds of the BIOS program: tracks, FM and SSG voices.
//!
//! Each track reads a script with notes (`$01-$30`, the duration), commands
//! (`$31-$5F`) and instruments (`$80-$FF`). The ROM only has four pieces of
//! music and one sound, which use eight of the commands and no samples: the
//! rest is not reached by any 68000 command and ends in [`Sound::unported`]
//! (`examples/bios_coverage.rs` checks it).
//!
//! Voices 1-4 are FM, 5-7 SSG and 0 the noise; 8-14 are for samples.

use crate::bios::{end_timer, silence_fm, silence_ssg, unused_jump, usual_jump, wait_reg, wait_value, write, ym};
use crate::flow::Sound;
use crate::layout::bios::{self as ram, track};

/// Where an FM voice is in the YM2610 and its register copy in RAM.
struct FmVoice {
    port: u8,
    index: u8,
    shadow: u16,
}

fn fm_voice(voice: u8) -> FmVoice {
    let second = voice >= 3;
    let index = if second { voice - 2 } else { voice };
    let (port, base) = if second { (6, ram::FM_SHADOW_B) } else { (4, ram::FM_SHADOW_A) };
    FmVoice { port, index, shadow: base + index as u16 }
}

/// One tick of track `t`, called at `at`. `left` is what remains in register E:
/// turning off an SSG voice writes the pitch of that note, whatever it is.
/// Original: `$20BE`.
pub(crate) fn update_track(s: &mut Sound, at: u16, voice: u8, t: u16, left: &mut u8) {
    s.set(ram::VOICE, voice);
    s.call(at);
    let mut flags = s.b(t);
    let active = s.b(t + track::PAN) & 1 != 0;
    if s.ret_if(0x20C2, !active) {
        return;
    }
    if !s.branch(0x20C7, flags & 1 == 0) {
        usual_jump(s, 0x20CF, flags & 2 != 0);
        let wait = s.b(t + track::LENGTH).wrapping_sub(1);
        s.set(t + track::LENGTH, wait);
        if s.ret_if(0x21FE, wait != 0) {
            return;
        }
        let tail = s.b(t + track::TAIL);
        usual_jump(s, 0x2207, tail == 0);
        flags &= !3;
        s.set(t, flags);
        if !s.branch(0x2223, flags & 8 != 0) {
            // FM is turned off right before the next note.
            let fm = s.branch(0x222B, voice < 5);
            if !fm || s.branch(0x224E, voice == 0) {
                unused_jump(s, 0x2230, voice == 14);
                unused_jump(s, 0x2235, voice >= 8);
                s.call(0x2239);
                note_off(s, voice, t, left);
            }
        }
    }
    s.to(0x20D6);
    s.set(t, flags & 8 | 0xF3);
    let at = s.w(t + track::NEXT);
    s.call(0x20E7);
    let next = read_script(s, at, voice, t);
    if s.lost() {
        return;
    }
    s.set_w(t + track::NEXT, next);

    if s.branch(0x20F4, voice == 0) {
        // The noise track only has rests.
        s.call(0x214A);
        let gate = s.b(t) & 0xF0;
        usual_jump(s, 0x1367, gate == 0);
        noise_off(s);
        return s.ret(0x214D);
    }
    unused_jump(s, 0x20F9, voice >= 8);
    s.call(0x20FC);
    let (gate, note) = pitch(s, t);
    if s.branch(0x2104, voice >= 5) {
        s.call(0x213A);
        let volume = s.b(t + track::ACCENT);
        ym(s, 0x29DF, 4, (voice as u16 + 3) << 8 | volume as u16);
        s.ret(0x29E4);
        s.call(0x213D);
        *left = ssg_note(s, voice, gate, note);
        return s.ret(0x2140);
    }
    let level = s.b(ram::SONG_VOLUME).wrapping_add(s.b(t + track::VOLUME));
    let (level, over) = level.overflowing_add(s.b(t + track::ACCENT));
    let ok = !s.branch(0x210F, over) && s.branch(0x2113, level < 0x7F);
    s.call(0x211B);
    fm_volume(s, voice, if ok { level } else { 0x7F });
    if !s.branch(0x2122, s.b(t) & 8 != 0) {
        s.call(0x2129);
        note_off(s, voice, t, left);
    }
    s.call(0x212F);
    fm_note(s, voice, t, gate, note);
    s.ret(0x2132);
}

/// Note to play (octave in the top three bits) and its key-on bits.
///
/// Original: `$21E3` and `$1E59`.
fn pitch(s: &mut Sound, t: u16) -> (u8, u8) {
    s.call(0x21E9);
    let key = s.b(t + track::KEY) as u16;
    let step = s.b(t + track::TRANSPOSE).wrapping_add(s.b(ram::KEY_STEPS + key));
    unused_jump(s, 0x1E64, step & 0x80 != 0);
    let note = s.b(ram::STEP_NOTES + step as u16);
    s.ret(0x1E74);
    let note = note.wrapping_add(s.b(t + track::OCTAVE_SHIFT)).wrapping_add(s.b(t + track::OCTAVE));
    s.ret(0x21FA);
    (s.b(t) & 0xF0, note)
}

/// Reads the script up to the next note and returns where it goes on. Original:
/// `$226D`.
fn read_script(s: &mut Sound, mut at: u16, voice: u8, t: u16) -> u16 {
    while !s.lost() {
        let v = s.b(at);
        unused_jump(s, 0x2276, v == 0);
        if s.branch(0x227B, v < 0x31) {
            return read_note(s, at, voice, t);
        }
        if s.branch(0x2280, v < 0x60) {
            at = opcode(s, v - 0x30, at + 1, voice, t);
            continue;
        }
        usual_jump(s, 0x2285, v & 0x80 != 0);
        s.call(0x2290);
        load_patch(s, v & 0x7F, voice);
        s.call(0x2296);
        send_patch(s, voice);
        at += 1;
        // Volume, octave and detune may follow.
        let v = s.b(at);
        if s.call_if(0x229C, v & 0x80 != 0) {
            unused_jump(s, 0x22B1, voice >= 8);
            s.set(t + track::VOLUME, v.wrapping_sub(0x88));
            s.ret(0x22BA);
            at += 1;
        }
        let v = s.b(at);
        if s.call_if(0x22A1, v & 0x80 != 0) {
            usual_jump(s, 0x22E1, v & 1 == 0);
            s.set(t + track::OCTAVE_SHIFT, (v & 0x0E) << 4);
            s.ret(0x22F5);
            at += 1;
        }
        let v = s.b(at);
        if s.call_if(0x22A6, v & 0x80 != 0) {
            s.set(t + track::DETUNE, v.wrapping_sub(0xB8));
            s.ret(0x22DB);
            at += 1;
        }
    }
    at
}

/// Note or rest: duration, volume and key. Original: `$22FA`.
fn read_note(s: &mut Sound, at: u16, voice: u8, t: u16) -> u16 {
    s.call(0x22FF);
    let gate = s.b(ram::GATES + voice as u16);
    usual_jump(s, 0x28BF, gate == 7);
    s.ret(0x28EB);
    s.set(t + track::LENGTH, s.b(at));
    s.set(t + track::TAIL, 0);
    let v = s.b(at + 1);
    let flags = s.b(t);
    if s.branch(0x230C, v & 0x40 != 0) {
        usual_jump(s, 0x235E, voice != 14);
        s.set(t, flags & 0x0F | 4);
        s.ret(0x2370);
        return at + 3;
    }
    // Without bit 7, it is tied to the next one.
    let tie = s.branch(0x2310, v & 0x80 == 0);
    s.set(t, flags & !8 | (tie as u8) << 3);
    usual_jump(s, 0x2321, voice != 14);
    s.set(t + track::ACCENT, v & 0x1F);
    unused_jump(s, 0x233B, voice == 0);
    unused_jump(s, 0x233F, voice >= 8);
    let v = s.b(at + 2);
    s.set(t + track::KEY, v & 0x0F);
    s.set(t + track::OCTAVE, v & 0xF0);
    s.ret(0x234E);
    at + 3
}

/// Script command; `at` is its first data byte. Returns where it goes on.
///
/// Original: table at `$2384`.
fn opcode(s: &mut Sound, op: u8, at: u16, voice: u8, t: u16) -> u16 {
    s.to(0x2383);
    if !matches!(op, 0x05 | 0x06 | 0x10 | 0x12 | 0x14 | 0x21 | 0x23 | 0x25) {
        s.unported();
        return at;
    }
    s.push_return(0x226D);
    s.jump_to(0x2383, 0x2384 + 3 * op as u16);
    let calls = ram::CALLS + 0x10 * voice as u16;
    match op {
        // Calls another piece of the script.
        0x05 => {
            call_stack(s, 0x283B);
            let depth = s.b(calls).wrapping_add(1);
            s.set(calls, depth);
            s.call(0x2840);
            s.ret(0x281B);
            s.set_w(calls + depth.wrapping_mul(3) as u16, at + 2);
            s.ret(0x2850);
            s.w(at)
        }
        // Returns from it.
        0x06 => {
            call_stack(s, 0x2856);
            let depth = s.b(calls);
            if s.branch(0x285B, depth == 0) {
                s.ret(0x2868);
                return at;
            }
            s.set(calls, depth - 1);
            s.call(0x285E);
            s.ret(0x281B);
            s.ret(0x2866);
            s.w(calls + depth.wrapping_mul(3) as u16)
        }
        // End of the music: leaves the interrupt halfway.
        0x10 => {
            s.set(ram::SONG_ON, 0);
            s.set(ram::SONG_ON - 1, 0);
            silence_fm(s, 0x2788);
            let sample = s.b(0xFE2F);
            if !s.branch(0x278F, sample != 0) {
                ym(s, 0x2794, 4, 0x1001);
                ym(s, 0x279A, 4, 0x1000);
                ym(s, 0x27A0, 6, 0x0087);
            }
            ym(s, 0x27A7, 6, 0x013F);
            s.leave_interrupt(end_timer);
            at
        }
        // Back to the start.
        0x12 => {
            let start = s.w(t + track::START);
            s.set_w(t + track::NEXT, start);
            s.ret(0x27BE);
            start
        }
        // Side it plays on.
        0x14 => {
            usual_jump(s, 0x26E1, voice < 5);
            let fm = fm_voice(voice);
            let second = s.branch(0x26F2, voice >= 3);
            s.call(if second { 0x2712 } else { 0x26FE });
            let side = s.b(at) << 6;
            s.set(t + track::PAN, s.b(t + track::PAN) | side);
            let pan = s.b(fm.shadow + 0x84) & 0x3F | side;
            s.set(fm.shadow + 0x84, pan);
            s.ret(0x2733);
            ym(s, if second { 0x2715 } else { 0x2701 }, fm.port, (0xB4 + fm.index as u16) << 8 | pan as u16);
            s.ret(if second { 0x2719 } else { 0x2705 });
            at + 1
        }
        // Noise mix.
        0x21 => {
            s.set(ram::NOISE_MIX, s.b(at));
            s.ret(0x25EF);
            at + 1
        }
        // Shape and period of the SSG envelope.
        0x23 => {
            for (i, (call, reg)) in [(0x25D6, 0x0D00), (0x25DD, 0x0B00), (0x25E4, 0x0C00)].into_iter().enumerate() {
                let v = s.b(at + i as u16);
                ym(s, call, 4, reg | v as u16);
            }
            s.ret(0x25E8);
            at + 3
        }
        // End of the sound: also leaves the interrupt.
        _ => {
            let mode = s.b(ram::MODE);
            if !s.branch(0x2585, mode != 4) {
                s.set(ram::MODE, 0);
            }
            s.set(ram::JINGLE_ON, 0);
            s.call(0x258F);
            silence_ssg(s);
            s.leave_interrupt(end_timer);
            at
        }
    }
}

/// Call stack of the track (the music ones). Original: `$27DD`.
fn call_stack(s: &mut Sound, at: u16) {
    s.call(at);
    let timer_a = s.b(0xFC38);
    unused_jump(s, 0x27E1, timer_a != 0);
    s.ret(0x27EE);
}

/// Turns off a voice. Original: `$1533`.
fn note_off(s: &mut Sound, voice: u8, t: u16, left: &mut u8) {
    if s.branch(0x1534, voice == 0) {
        noise_off(s);
    } else if !s.branch(0x1539, voice >= 5) {
        s.to(0x123E);
        fm_note(s, voice, t, 0, 0);
    } else {
        unused_jump(s, 0x1540, voice >= 8);
        *left = ssg_note(s, voice, 0, *left);
    }
}

/// Reads the SSG mixer; ends at `at`.
fn read_mixer(s: &mut Sound, at: u16) -> u8 {
    s.to(at - 3);
    s.out(4, 7);
    wait_reg(s, at - 3);
    s.to(at);
    s.input(5, s.st.last_mixer)
}

/// Removes the noise from the three channels. Original: `$1385`.
fn noise_off(s: &mut Sound) {
    let mixer = read_mixer(s, 0x138C) | 0x38;
    ym(s, 0x1393, 4, 0x0700 | mixer as u16);
    s.ret(0x1396);
}

/// Sets the pitch of an SSG voice (and opens it in the mixer if `gate`).
/// Returns what is left in E.
///
/// Original: `$12D4`, with `$1397`.
fn ssg_note(s: &mut Sound, voice: u8, gate: u8, note: u8) -> u8 {
    let channel = voice.wrapping_sub(5) as u16 & 3;
    s.call(0x12D4);
    if !s.branch(0x139B, channel == 0) {
        s.branch(0x139F, channel == 1);
    }
    let sliding = s.b(ram::SLIDES + 0x0B * channel);
    unused_jump(s, 0x13B0, sliding != 0);
    s.ret(0x13B5);
    s.ret_if(0x12D7, false);
    s.set(0xFE45, gate);
    let open = if s.branch(0x12E4, gate == 0) { 0 } else { s.b(ram::CHANNEL_MASKS + channel) };
    let mixer = read_mixer(s, 0x12F7) & !open;
    ym(s, 0x12FD, 4, 0x0700 | mixer as u16);

    let mut period = s.w(ram::SSG_PERIODS + 2 * (note & 0x1F) as u16);
    let octave = note >> 5;
    if !s.branch(0x1312, octave == 0) {
        for i in 1..=octave {
            s.branch(0x131C, i < octave);
        }
        period >>= octave;
    }
    s.branch(0x1323, false);
    let test = if s.branch(0x1327, channel == 0) {
        0x1349
    } else if s.branch(0x132B, channel == 1) {
        0x133D
    } else {
        0x1331
    };
    if !s.branch(test, gate == 0) {
        s.set_w(ram::SSG_TONES + 2 * channel, period);
    }
    let [low, high] = period.to_le_bytes();
    write(s, 0x1355, 0x1359, 4, 2 * channel as u8, low);
    write(s, 0x135E, 0x1362, 4, 2 * channel as u8 + 1, high);
    s.ret(0x1364);
    low
}

/// Turns on (or off, with `gate` at 0) an FM voice and sets its pitch.
///
/// Original: `$123E`, with `$1BC7`.
fn fm_note(s: &mut Sound, voice: u8, t: u16, gate: u8, note: u8) {
    let fm = fm_voice(voice);
    let second = !s.branch(0x1246, voice < 3);
    let key = fm.index | (second as u8) << 2 | gate;
    write(s, 0x1269, 0x126F, 4, 0x28, key);
    s.set(ram::TIMER + 8, key);
    if s.branch(0x127A, key & 0xF0 == 0) {
        return s.ret(0x12D3);
    }
    let detune = s.b(t + track::DETUNE) as i8;
    s.branch(0x1298, detune >= 0);
    let [low, high] =
        s.w(ram::FM_PITCHES + 2 * (note & 0x1F) as u16).wrapping_add_signed(detune as i16).to_le_bytes();
    let high = high | note >> 2 & 0x38;
    write(s, 0x12AE, 0x12B2, fm.port, 0xA4 + fm.index, high);
    write(s, 0x12B9, 0x12BD, fm.port, 0xA0 + fm.index, low);
    s.set(fm.shadow + 0x70, low);
    s.set(fm.shadow + 0x74, high);
    s.call(0x12CD);
    s.call(0x1BCD);
    for i in 1..=voice {
        s.branch(0x1BF6, i < voice);
    }
    s.ret(0x1BF8);
    let vibrato = ram::TRACKS + 0x10 * voice as u16;
    let speed = s.b(vibrato + 3);
    usual_jump(s, 0x1BD4, speed == 0);
    s.set(vibrato + 8, s.b(vibrato + 8) | 8);
    s.ret(0x1BEC);
    s.ret(0x12D3);
}

/// Volume of the audible operators. Original: `$294C`.
fn fm_volume(s: &mut Sound, voice: u8, volume: u8) {
    let fm = fm_voice(voice);
    s.branch(0x2954, voice >= 3);
    let volume = volume & 0x7F;
    let algorithm = s.b(fm.shadow + 0x80) & 7;
    let audible = s.b(ram::AUDIBLE + algorithm as u16);
    for (i, (at, slot, inner)) in
        [(0x2992, 0, 0x29B0), (0x2997, 8, 0x29B9), (0x299C, 4, 0x29C2), (0x29A1, 12, 0)].into_iter().enumerate()
    {
        if !s.call_if(at, audible >> i & 1 != 0) {
            continue;
        }
        s.set(fm.shadow + 0x10 + slot as u16, volume);
        if inner != 0 {
            s.call(inner);
        }
        s.to(0x29D0);
        s.out(fm.port, 0x40 + fm.index + slot);
        wait_reg(s, 0x29D2);
        s.to(0x29D6);
        s.out(fm.port + 1, volume);
        wait_value(s, 0x29D6);
        s.ret(0x29D7);
        if inner != 0 {
            s.ret(inner + 3);
        }
    }
    s.ret(0x29AA);
}

/// Loads an instrument into the voice's register copy.
///
/// Original: `$162E`, with `$17B1`, `$17B6` and `$17FD`.
fn load_patch(s: &mut Sound, patch: u8, voice: u8) {
    if s.branch(0x164A, voice >= 5) || s.branch(0x164E, voice == 0) {
        return s.ret(0x17B0);
    }
    s.branch(0x1656, voice < 3);
    let p = ram::PATCHES + 0x34 * patch as u16;
    let shadow = fm_voice(voice).shadow;
    let mut reg = shadow;
    let mut put = |s: &mut Sound, v: u8| {
        s.set(reg, v);
        reg += 4;
    };
    // Detune and multiple.
    for (i, (detune, multiple)) in [(2, 6), (4, 8), (3, 7), (5, 9)].into_iter().enumerate() {
        let mut v = s.b(p + detune);
        if s.call_if(0x166A + 17 * i as u16, v >= 4) {
            s.ret(0x17B5);
            v = v.wrapping_neg() | 4;
        }
        let v = v.rotate_left(4) | s.b(p + multiple);
        put(s, v);
    }
    // Level, except that of the audible ones: the volume sets it.
    let audible = s.b(ram::AUDIBLE + s.b(p + 1) as u16);
    for (i, (bit, level)) in [(0, 0x0A), (2, 0x0C), (1, 0x0B), (3, 0x0D)].into_iter().enumerate() {
        let keep = s.branch(0x16B8 + 9 * i as u16, audible >> bit & 1 != 0);
        let old = s.b(shadow + 0x10 + 4 * i as u16);
        let v = if keep { old } else { s.b(p + level) };
        put(s, v);
    }
    for (scale, attack) in [(0x0E, 0x12), (0x10, 0x14), (0x0F, 0x13), (0x11, 0x15)] {
        let v = s.b(p + scale).rotate_right(2) | s.b(p + attack);
        put(s, v);
    }
    let tremolo = s.b(p + 0x33);
    for (i, (bit, decay)) in [(0, 0x16), (2, 0x18), (1, 0x17), (3, 0x19)].into_iter().enumerate() {
        let on = tremolo >> bit & 1;
        s.branch(0x1708 + 14 * i as u16, on == 0);
        let v = on << 7 | s.b(p + decay);
        put(s, v);
    }
    for sustain in [0x1A, 0x1C, 0x1B, 0x1D] {
        let v = s.b(p + sustain);
        put(s, v);
    }
    for (level, release) in [(0x1E, 0x22), (0x20, 0x24), (0x1F, 0x23), (0x21, 0x25)] {
        let v = s.b(p + level).rotate_left(4) | s.b(p + release);
        put(s, v);
    }
    for envelope in [0x26, 0x28, 0x27, 0x29] {
        let v = s.b(p + envelope);
        put(s, v);
    }
    s.set(shadow + 0x80, s.b(p).rotate_left(3) | s.b(p + 1));
    s.set(shadow + 0x84, s.b(shadow + 0x84) & 0xC0 | s.b(p + 0x32));

    s.call(0x17A9);
    for i in 1..=voice {
        s.branch(0x17C5, i < voice);
    }
    let vibrato = ram::TRACKS + 0x10 * voice as u16;
    for (to, from) in [(2, 0x2A), (3, 0x2B), (0, 0x2C), (1, 0x2D), (0x0F, 0x30)] {
        s.set(vibrato + to, s.b(p + from));
    }
    s.set(vibrato + 8, 0);
    s.call(0x17EB);
    let depth = s.b(p + 0x2E);
    usual_jump(s, 0x1802, depth == 0);
    s.ret(0x1812);
    s.set_w(vibrato + 4, 0);
    s.ret(0x17FC);
    s.ret(0x17B0);
}

/// Sends the voice's register copy to the YM2610. Original: `$1816`.
fn send_patch(s: &mut Sound, voice: u8) {
    if s.ret_if(0x1818, voice >= 5) || s.ret_if(0x181A, voice == 0) {
        return;
    }
    s.branch(0x181E, voice < 3);
    let fm = fm_voice(voice);
    for i in 0..28 {
        let v = s.b(fm.shadow + 4 * i as u16);
        write(s, 0x1854, 0x1858, fm.port, 0x30 + fm.index + 4 * i, v);
        if !s.branch(0x185F, i % 4 < 3) {
            s.branch(0x1862, i < 27);
        }
    }
    let v = s.b(fm.shadow + 0x80);
    write(s, 0x186E, 0x1873, fm.port, 0xB0 + fm.index, v);
    let v = s.b(fm.shadow + 0x84);
    write(s, 0x187E, 0x1883, fm.port, 0xB4 + fm.index, v);
    s.ret(0x1885);
}

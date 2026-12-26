//! The ADPCM-B channel (samples at any speed, with separate start, loop and
//! end). Original: `mrom/asm/channel/adpcmb_3fca.s`.

use crate::channel::{begin, bend, count_down, init, mix};
use crate::envelope::*;
use crate::flow::Sound;
use crate::layout::{ch, channels, ram, table, track};
use crate::math::{map_bank, percent, resolve, scale, scale_word, semitone, ym};
use crate::ssg::load_effects;

/// Part of the sample that is playing (`ch::B_STATE`).
const TAIL: u8 = 1;
const LOOP: u8 = 2;
const ATTACK: u8 = 3;
const PENDING: u8 = 4;
/// Repeats of the loop: it does not end.
const FOREVER: u8 = 0xFF;

/// Start-up.
///
/// Original: `ADPCMB_Init_3FCA`.
pub fn start(s: &mut Sound) {
    let c = channels::ADPCM_B;
    s.call(0x3FCE);
    s.call(0x3FE4);
    init(s, c);
    s.set(c + ch::KIND, 3);
    s.set(c + ch::B_PAN, 0);
    s.set(c + ch::B_PAN_SENT, 0);
    s.set(c + ch::B_STATE, 0);
    s.call(0x3FFC);
    env_clear(s, c + ch::B_ENVELOPE);
    s.call(0x4006);
    lfo_clear(s, c + ch::B_VIBRATO);
    s.call(0x4012);
    lfo_clear(s, c + ch::B_TREMOLO);
    s.call(0x401E);
    glide_clear(s, c + ch::B_GLIDE);
    s.ret(0x4023);
    ym(s, 0x3FD6, 4, 0x1B, 0);
    ym(s, 0x3FDA, 4, 0x10, 1);
    ym(s, 0x3FDE, 4, 0x11, 0);
    s.ret(0x3FDF);
}

/// Updates the channel. Original: `ADPCMB_Update_4024`.
pub fn update(s: &mut Sound) {
    let c = channels::ADPCM_B;
    let t = begin(s, c, 0x4030);
    let state = s.b(c + ch::B_STATE);
    if !s.branch(0x4037, state == 0) && update_sample(s, c, state) {
        update_pan(s, c, t);
        update_pitch(s, c, t);
        update_level(s, c, t);
    }
    if count_down(s, c, t, 0x423C) {
        s.call(0x427B);
        env_release(s, c + ch::B_ENVELOPE);
    }
    s.ret(0x427E);
}

/// Moves to the next part of the sample if the one playing has ended. Returns
/// whether it is still playing.
fn update_sample(s: &mut Sound, c: u16, state: u8) -> bool {
    let start = s.w(c + ch::B_START);
    let attack = s.w(c + ch::B_ATTACK);
    let looped = s.w(c + ch::B_LOOP);
    let tail = s.w(c + ch::B_TAIL);
    // Part in which to look for something to play: attack, loop or end.
    let mut from;
    let mut search = ATTACK;
    if s.branch(0x403C, state == PENDING) {
        from = start;
        if !s.branch(0x405D, attack == 0) {
            play(s, c, from, attack - 1, ATTACK);
            return true;
        }
    } else {
        s.to(0x4043);
        let ended = s.b(ram::ADPCM_ENDED) & 0x80 != 0;
        if s.branch(0x4045, !ended) {
            return true;
        }
        if s.branch(0x404A, state == TAIL) {
            stop(s, c);
            return false;
        }
        from = start.wrapping_add(attack);
        if s.branch(0x404E, state == LOOP) {
            let repeats = s.b(c + ch::B_REPEATS);
            if s.branch(0x4088, repeats == FOREVER) {
                return true;
            }
            if !s.branch(0x408C, repeats == 0) {
                s.set(c + ch::B_REPEATS, repeats - 1);
                ym(s, 0x4097, 4, 0x1C, 0x80);
                ym(s, 0x409A, 4, 0x1C, 0x00);
                return true;
            }
            from = from.wrapping_add(looped);
            search = LOOP;
        }
    }
    if search == ATTACK && !s.branch(0x4077, looped == 0) {
        play(s, c, from, looped - 1, LOOP);
        return true;
    }
    if s.branch(0x40B1, tail == 0) {
        stop(s, c);
        return false;
    }
    play(s, c, from, tail, TAIL);
    true
}

/// Sends a part of the sample to the chip.
fn play(s: &mut Sound, c: u16, from: u16, length: u16, part: u8) {
    s.set(c + ch::B_STATE, part);
    let [from_lo, from_hi] = from.to_le_bytes();
    let [end_lo, end_hi] = from.wrapping_add(length).to_le_bytes();
    ym(s, 0x40BF, 4, 0x1B, 0);
    s.set(c + ch::SENT_LEVEL, 0);
    ym(s, 0x40C7, 4, 0x11, 0);
    s.set(c + ch::B_PAN_SENT, 0);
    ym(s, 0x40CF, 4, 0x12, from_lo);
    ym(s, 0x40D2, 4, 0x13, from_hi);
    ym(s, 0x40D9, 4, 0x14, end_lo);
    ym(s, 0x40DC, 4, 0x15, end_hi);
    ym(s, 0x40E0, 4, 0x1C, 0x80);
    ym(s, 0x40E4, 4, 0x1C, 0x00);
    ym(s, 0x40E8, 4, 0x10, 0x01);
    let go = if s.branch(0x40F0, part != LOOP) { 0x80 } else { 0x90 };
    ym(s, 0x40F6, 4, 0x10, go);
}

/// The sample has ended.
fn stop(s: &mut Sound, c: u16) {
    ym(s, 0x40FF, 4, 0x1B, 0);
    s.set(c + ch::B_STATE, 0);
    s.set(env_level(c + ch::B_ENVELOPE), 0);
}

fn update_pan(s: &mut Sound, c: u16, t: u16) {
    let fixed = s.b(c + ch::B_PAN);
    let pan = if s.branch(0x410E, fixed != 0) { fixed } else { s.b(t + track::PAN) };
    let pan = pan.rotate_right(2);
    if !s.branch(0x4119, s.b(c + ch::B_PAN_SENT) == pan) {
        s.set(c + ch::B_PAN_SENT, pan);
        ym(s, 0x4121, 4, 0x11, pan);
    }
}

/// Speed of the sample, with the pitch effects.
fn update_pitch(s: &mut Sound, c: u16, t: u16) {
    let base = s.w(c + ch::PITCH).wrapping_add(s.w(t + track::BEND));
    let pitch = bend(s, t, base, c + ch::B_VIBRATO, c + ch::B_GLIDE, 0x4136);
    if s.branch(0x415C, s.w(c + ch::SENT_PITCH) == pitch) {
        return;
    }
    s.set_w(c + ch::SENT_PITCH, pitch);
    let [fine, octave] = pitch.to_le_bytes();
    let mut octave = octave as i8;
    let normal = s.w(c + ch::B_RATE);
    // speed · 2^(fraction of an octave)
    let factor = s.b(table::OCTAVE + fine as u16);
    s.call(0x416B);
    let (mut rate, over) = scale_word(s, factor, normal).overflowing_add(normal);
    if !s.branch(0x4170, !over) {
        rate = rate >> 1 | 0x8000;
        octave = octave.wrapping_add(1);
    }
    if !s.branch(0x4179, octave == 0) {
        if s.branch(0x417C, octave > 0) {
            loop {
                let over = rate & 0x8000 != 0;
                rate <<= 1;
                if !s.branch(0x418B, !over) {
                    rate = 0xFFFF;
                }
                octave -= 1;
                if !s.branch(0x4190, octave != 0) {
                    break;
                }
            }
        } else {
            loop {
                rate >>= 1;
                octave += 1;
                if !s.branch(0x4184, octave != 0) {
                    break;
                }
            }
        }
    }
    let [lo, hi] = rate.to_le_bytes();
    ym(s, 0x4198, 4, 0x19, lo);
    ym(s, 0x419B, 4, 0x1A, hi);
}

fn update_level(s: &mut Sound, c: u16, t: u16) {
    s.call(0x419F);
    let level = env_step(s, c + ch::B_ENVELOPE);
    s.set(ram::TMP_LEVEL, level);
    s.call(0x41AB);
    let (wave, amplitude) = lfo_step(s, c + ch::B_TREMOLO, s.b(t + track::TREMOLO));
    let tremolo = wave.wrapping_sub(amplitude).wrapping_sub(1);
    let level = scale(s, level, tremolo, 0x41CC);
    let v = mix(s, c, t, level, 0x41E8);
    let sent = s.b(c + ch::SENT_LEVEL);
    s.set(c + ch::SENT_LEVEL, v);
    if !s.branch(0x422D, sent == v) {
        ym(s, 0x423B, 4, 0x1B, percent(v));
    }
}

/// Original: `ADPCMB_LoadPatch_427F`.
pub fn load_patch(s: &mut Sound, c: u16, patch: u16, bank: u8) {
    s.set(c + ch::PCM_BANK, bank);
    s.call(0x428B);
    let next = env_load(s, c + ch::B_ENVELOPE, patch.wrapping_add(1));
    load_effects(s, c + ch::B_TREMOLO, next, 0x429A);
    s.set_w(c + ch::PCM_TABLE, next.wrapping_add(16));
    s.ret(0x42C9);
}

/// Pitch relative to the note the sample was recorded at. Original:
/// `ADPCMB_SetPitch_42CA`.
pub fn set_pitch(s: &mut Sound, c: u16) {
    let v = semitone(s, s.b(c + ch::NOTE)).wrapping_sub(semitone(s, s.b(c + ch::B_ROOT)));
    s.set_w(c + ch::PITCH, v);
    s.set_w(c + ch::SENT_PITCH, 0xFFFF);
    s.ret(0x42EE);
}

/// Looks up the note's sample and starts envelope and effects. Original:
/// `ADPCMB_KeyOn_42EF`.
pub fn key_on(s: &mut Sound, c: u16, t: u16) {
    s.set(c + ch::B_STATE, PENDING);
    let bank = s.b(c + ch::PCM_BANK);
    let same = s.b(ram::BANK) == bank;
    if !s.branch(0x42FC, same) {
        map_bank(s, bank, 0x42FF);
    }
    let note = s.b(c + ch::NOTE);
    let mut zone = s.w(c + ch::PCM_TABLE);
    loop {
        let top = s.b(zone);
        if s.branch(0x4323, note == top) || s.branch(0x4325, note < top) || s.lost() {
            break;
        }
        zone = zone.wrapping_add(6);
    }
    let root = s.b(zone.wrapping_add(1));
    s.set(c + ch::B_ROOT, root);
    s.call(0x4331);
    let sample = resolve(s, zone.wrapping_add(2)).0;
    let p = |s: &Sound, i: u16| s.b(sample.wrapping_add(i));
    for (from, to) in [(0, ch::B_RATE), (1, ch::B_RATE + 1), (2, ch::B_PAN), (3, ch::B_REPEATS)] {
        let v = p(s, from);
        s.set(c + to, v);
    }
    for (i, field) in [ch::B_START, ch::B_ATTACK, ch::B_LOOP, ch::B_TAIL].into_iter().enumerate() {
        let v = s.w(sample.wrapping_add(4 + 2 * i as u16));
        s.set_w(c + field, v);
    }
    s.call(0x436A);
    env_start(s, c + ch::B_ENVELOPE);
    s.call(0x4370);
    lfo_start(s, c + ch::B_TREMOLO);
    s.call(0x4376);
    lfo_start(s, c + ch::B_VIBRATO);
    s.call(0x4383);
    glide_start(s, c + ch::B_GLIDE, s.b(t + track::GLIDE));
    s.ret(0x4388);
}

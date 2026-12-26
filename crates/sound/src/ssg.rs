//! The three SSG channels (square wave and noise). Original:
//! `mrom/asm/channel/ssg_2515.s`.

use crate::channel::{begin, bend, count_down, init, mix};
use crate::envelope::*;
use crate::flow::Sound;
use crate::layout::{ch, channels, ram, table, track};
use crate::math::{scale, semitone, ym};

/// Size of each channel's copy in the original.
const COPY: u16 = 0x1A5;

/// Start-up: everything silent.
///
/// Original: `SSG_Init_2515`.
pub fn start(s: &mut Sound) {
    ym(s, 0x251A, 4, 0x08, 0);
    ym(s, 0x2520, 4, 0x09, 0);
    ym(s, 0x2526, 4, 0x0A, 0);
    s.set(ram::SSG_MIXER, 0x38);
    s.set(ram::SSG_MIXER + 1, 0x38);
    ym(s, 0x2534, 4, 0x07, 0x38);
    for (i, &c) in channels::SSG.iter().enumerate() {
        s.set(c + ch::SSG_MASK, 0x09 << i);
        s.call(0x253D + 0xB * i as u16);
        s.call(0x255D);
        init(s, c);
        s.set(c + ch::KIND, 0);
        s.call(0x256B);
        env_clear(s, c + ch::SSG_ENVELOPE);
        s.call(0x2575);
        lfo_clear(s, c + ch::SSG_VIBRATO);
        s.call(0x2581);
        lfo_clear(s, c + ch::SSG_TREMOLO);
        s.call(0x258D);
        glide_clear(s, c + ch::SSG_GLIDE);
        s.ret(0x2592);
    }
    s.set_w(ram::SSG_NOISE, 0);
    s.ret(0x255C);
}

/// Updates the three channels and the common registers. Original:
/// `SSG_Update_2593`.
pub fn update(s: &mut Sound) {
    for i in 0..3 {
        update_channel(s, i);
    }
    let noise = s.b(ram::SSG_NOISE);
    let sent = s.b(ram::SSG_NOISE + 1);
    s.set(ram::SSG_NOISE + 1, noise);
    if !s.branch(0x2A8B, sent == noise) {
        ym(s, 0x2A92, 4, 0x06, noise);
    }
    let mixer = s.b(ram::SSG_MIXER);
    let sent = s.b(ram::SSG_MIXER + 1);
    s.set(ram::SSG_MIXER + 1, mixer);
    if !s.ret_if(0x2A98, sent == mixer) {
        // The channels without tone go to the noise.
        ym(s, 0x2AA6, 4, 0x07, mixer | (!mixer & 7) << 3);
        s.ret(0x2AA7);
    }
}

fn update_channel(s: &mut Sound, i: u16) {
    let c = channels::SSG[i as usize];
    let o = COPY * i;
    let t = begin(s, c, 0x259F + o);
    s.call(0x25A5 + o);
    let mut level = env_step(s, c + ch::SSG_ENVELOPE);
    s.set(ram::TMP_LEVEL, level);
    if !s.branch(0x25AC + o, level == 0) {
        s.call(0x25B5 + o);
        let (wave, amplitude) = lfo_step(s, c + ch::SSG_TREMOLO, s.b(t + track::TREMOLO));
        let tremolo = wave.wrapping_sub(amplitude).wrapping_sub(1);
        level = scale(s, level, tremolo, 0x25D6 + o);
        s.set(ram::TMP_LEVEL, level);
        if !s.branch(0x25DA + o, level == 0) && !s.branch(0x25E1 + o, s.b(c + ch::VOLUME) == 0) {
            update_pitch(s, c, t, i);
        }
    }
    let v = mix(s, c, t, level, 0x26A5 + o);
    let sent = s.b(c + ch::SENT_LEVEL);
    s.set(c + ch::SENT_LEVEL, v);
    if !s.branch(0x26EA + o, sent == v) {
        ym(s, 0x26F5 + o, 4, 0x08 + i as u8, s.b(table::LEVEL + v as u16));
    }
    if count_down(s, c, t, 0x26F6 + o) {
        s.call(0x2735 + o);
        env_release(s, c + ch::SSG_ENVELOPE);
    }
    s.to(0x2738 + o);
}

/// Pitch (or noise frequency) with its effects.
fn update_pitch(s: &mut Sound, c: u16, t: u16, i: u16) {
    let o = COPY * i;
    if !s.branch(0x25E8 + o, s.b(c + ch::SSG_NOISE) == 0) {
        s.call(0x25F1 + o);
        let (wave, amplitude) = lfo_step(s, c + ch::SSG_VIBRATO, s.b(t + track::VIBRATO));
        let v = (wave as i16 * 2 - amplitude as i16) >> 3;
        let mut n = (s.b(c + ch::NOTE) & 0x1F).wrapping_add(v as u8);
        if !s.branch(0x260E + o, n & 0x80 == 0) {
            n = 0;
        }
        if !s.branch(0x2614 + o, n < 0x20) {
            n = 0x1F;
        }
        s.set(ram::SSG_NOISE, n);
        s.jump(0x261B + o);
        return;
    }
    let base = s.w(c + ch::PITCH).wrapping_add(s.w(c + ch::SSG_TUNE)).wrapping_add(s.w(t + track::BEND));
    s.set_w(ram::TMP_PITCH, base);
    let pitch = bend(s, t, base, c + ch::SSG_VIBRATO, c + ch::SSG_GLIDE, 0x2636 + o);
    if s.branch(0x265B + o, s.w(c + ch::SENT_PITCH) == pitch) {
        return;
    }
    s.set_w(c + ch::SENT_PITCH, pitch);
    let [fine, mut octave] = pitch.to_le_bytes();
    if !s.branch(0x2665 + o, octave < 0x10) {
        octave = 0x0F;
    }
    // One period table per octave; the top eight use the high byte.
    let period = 0x100 * ((octave & 7) as u16 * 2 + 1) + fine as u16;
    let (mut lo, mut hi) = (s.b(period), s.b(period + 0x100));
    if !s.branch(0x2678 + o, octave & 8 == 0) {
        (lo, hi) = (hi, 0);
    }
    ym(s, 0x2682 + o, 4, 2 * i as u8, lo);
    ym(s, 0x2685 + o, 4, 2 * i as u8 + 1, hi);
}

/// Original: `SSG_LoadPatch_2AA8`.
pub fn load_patch(s: &mut Sound, c: u16, patch: u16) {
    let p = |s: &Sound, i: u16| s.b(patch.wrapping_add(i));
    let tune = p(s, 1) as i8 as u16;
    s.set_w(c + ch::SSG_TUNE, tune);
    let noise = p(s, 2);
    s.set(c + ch::SSG_NOISE, noise);
    let wanted = if noise == 0 { 0xC7 } else { 0x38 };
    let mask = s.b(c + ch::SSG_MASK);
    let mixer = (wanted ^ s.b(ram::SSG_MIXER) | mask) ^ wanted;
    s.set(ram::SSG_MIXER, mixer);
    s.call(0x2AD1);
    let next = env_load(s, c + ch::SSG_ENVELOPE, patch.wrapping_add(3));
    load_effects(s, c + ch::SSG_TREMOLO, next, 0x2AE0);
    s.ret(0x2B01);
}

/// Loads tremolo, vibrato and slide, which are contiguous. `at` is the first of
/// the three calls.
pub fn load_effects(s: &mut Sound, first: u16, patch: u16, at: u16) {
    s.call(at);
    lfo_load(s, first, patch);
    s.call(at + 0x0D);
    lfo_load(s, first + 0x0E, patch.wrapping_add(6));
    s.call(at + 0x1A);
    glide_load(s, first + 0x1C, patch.wrapping_add(12));
}

/// Original: `SSG_SetPitch_2B02`.
pub fn set_pitch(s: &mut Sound, c: u16) {
    let v = semitone(s, s.b(c + ch::NOTE));
    s.set_w(c + ch::PITCH, v);
    s.ret(0x2B11);
}

/// Original: `SSG_KeyOn_2B12`.
pub fn key_on(s: &mut Sound, c: u16, t: u16) {
    s.call(0x2B1A);
    env_start(s, c + ch::SSG_ENVELOPE);
    s.call(0x2B25);
    lfo_start(s, c + ch::SSG_TREMOLO);
    s.call(0x2B30);
    lfo_start(s, c + ch::SSG_VIBRATO);
    s.call(0x2B3D);
    glide_start(s, c + ch::SSG_GLIDE, s.b(t + track::GLIDE));
    s.ret(0x2B42);
}

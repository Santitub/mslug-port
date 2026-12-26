//! Volume envelope, LFO (vibrato and tremolo) and pitch slide.
//!
//! All three are kept inside each channel, in blocks of 14 bytes.
//! Original: `mrom/asm/channel/envelope_219b.s`.

use crate::flow::Sound;
use crate::layout::{ram, table};
use crate::math::{percent, scale, semitone};

/// Envelope.
mod env {
    /// 0 stopped, 1 attack, 2 decay, 3 sustained, 4 released.
    pub const STATE: u16 = 0x0;
    pub const SUSTAIN: u16 = 0x1;
    /// Speed of each phase.
    pub const ATTACK: u16 = 0x2;
    pub const DECAY: u16 = 0x4;
    pub const HOLD: u16 = 0x6;
    pub const RELEASE: u16 = 0x8;
    pub const RATE: u16 = 0xA;
    /// Volume (fractional and whole part).
    pub const LEVEL: u16 = 0xC;
}

/// LFO.
mod lfo {
    /// Whether the track's setting changes the amplitude (otherwise, the
    /// speed).
    pub const SCALED: u16 = 0x0;
    pub const SPEED: u16 = 0x1;
    pub const AMPLITUDE: u16 = 0x2;
    /// How much the track's setting weighs in the amplitude.
    pub const SENSITIVITY: u16 = 0x3;
    /// Ticks left before it starts.
    pub const DELAY: u16 = 0x4;
    pub const PHASE: u16 = 0x5;
    /// Waveform.
    pub const SHAPE: u16 = 0x7;
    pub const NOISE: u16 = 0x8;
    /// Gradual onset: speed and value, each in low and high byte.
    pub const FADE_SPEED: u16 = 0x9;
    pub const FADE: u16 = 0xA;
    pub const FADE_SPEED_HI: u16 = 0xB;
    pub const FADE_HI: u16 = 0xC;
    pub const DELAY_INIT: u16 = 0xD;
}

/// Pitch slide.
mod glide {
    pub const SPEED: u16 = 0x0;
    pub const TIME: u16 = 0x2;
    pub const FRACTION: u16 = 0x3;
    pub const CURRENT: u16 = 0x4;
    pub const MODE: u16 = 0x6;
    pub const TARGET: u16 = 0x7;
    pub const TIME_INIT: u16 = 0x9;
    pub const SPEED_INIT: u16 = 0xA;
    pub const NOTE_INIT: u16 = 0xB;
    pub const ABSOLUTE: u16 = 0xC;
}

/// Turns off an envelope. Original: `Ch_ClearActive_RST30_0030`.
pub fn env_clear(s: &mut Sound, e: u16) {
    s.ret(0x0037);
    s.set(e + env::STATE, 0);
    s.set(e + env::LEVEL + 1, 0);
}

/// Loads an envelope from the instrument and returns the next address.
/// Original: `Seq_LoadOpPtrs_219B`.
pub fn env_load(s: &mut Sound, e: u16, patch: u16) -> u16 {
    s.set(e + env::STATE, 0);
    s.set_w(e + env::LEVEL, 0);
    let rate = |s: &mut Sound, field: u16, from: u16, at: u16| {
        let i = s.b(patch.wrapping_add(from)) as u16;
        let v = if s.branch(at, i == 0) {
            0
        } else {
            u16::from_le_bytes([s.b(table::ENV_RATE_LO + i), s.b(table::ENV_RATE_HI + i)])
        };
        s.set_w(e + field, v);
    };
    rate(s, env::ATTACK, 0, 0x21AB);
    rate(s, env::DECAY, 1, 0x21C2);
    let sustain = !s.b(patch.wrapping_add(2));
    s.set(e + env::SUSTAIN, sustain);
    rate(s, env::HOLD, 3, 0x21DF);
    rate(s, env::RELEASE, 4, 0x21F6);
    s.ret(0x2207);
    patch.wrapping_add(5)
}

/// Starts the envelope at the attack. Original: `Env_Start_2208`.
pub fn env_start(s: &mut Sound, e: u16) {
    s.set(e + env::STATE, 1);
    let rate = s.w(e + env::ATTACK);
    s.set_w(e + env::RATE, rate);
    s.ret(0x2218);
}

/// Releases the note. Original: `Env_Release_2219`.
pub fn env_release(s: &mut Sound, e: u16) {
    if s.ret_if(0x221B, s.b(e + env::STATE) == 0) {
        return;
    }
    s.set(e + env::STATE, 4);
    let rate = s.w(e + env::RELEASE);
    s.set_w(e + env::RATE, rate);
    s.ret(0x222C);
}

/// Advances the envelope one tick and returns its volume. Original:
/// `Env_Step_222D`.
pub fn env_step(s: &mut Sound, e: u16) -> u8 {
    let state = s.b(e + env::STATE);
    if s.ret_if(0x222F, state == 0) {
        return 0;
    }
    let rate = s.w(e + env::RATE);
    let level = s.w(e + env::LEVEL);
    let held = (level >> 8) as u8;
    if s.branch(0x223A, state == 1) {
        let (v, over) = level.overflowing_add(rate);
        s.set_w(e + env::LEVEL, v);
        if s.ret_if(0x225A, !over) {
            return (v >> 8) as u8;
        }
        s.set(e + env::LEVEL + 1, 0xFF);
        s.set(e + env::STATE, 2);
        let rate = s.w(e + env::DECAY);
        s.set_w(e + env::RATE, rate);
        s.ret(0x226B);
        return 0xFF;
    }
    if s.branch(0x223D, state == 2) {
        if !s.branch(0x226E, rate != 0) {
            s.ret(0x2273);
            return held;
        }
        let (v, under) = level.overflowing_sub(rate);
        s.set(e + env::LEVEL, v as u8);
        let high = (v >> 8) as u8;
        let sustain = s.b(e + env::SUSTAIN);
        if !s.branch(0x227D, under) && !s.branch(0x2280, high < sustain) {
            s.set(e + env::LEVEL + 1, high);
            s.ret(0x2283);
            return high;
        }
        s.set(e + env::LEVEL + 1, sustain);
        if !s.branch(0x2289, sustain != 0) {
            s.set(e + env::STATE, 0);
            s.ret(0x228D);
            return 0;
        }
        s.set(e + env::STATE, 3);
        let rate = s.w(e + env::HOLD);
        s.set_w(e + env::RATE, rate);
        s.ret(0x229C);
        return sustain;
    }
    if !s.branch(0x2241, rate != 0) {
        s.ret(0x2246);
        return held;
    }
    let (v, under) = level.overflowing_sub(rate);
    s.set_w(e + env::LEVEL, v);
    if s.ret_if(0x224E, !under) {
        return (v >> 8) as u8;
    }
    s.set(e + env::LEVEL + 1, 0);
    s.set(e + env::STATE, 0);
    s.ret(0x2252);
    0
}

/// Volume left in the envelope (`+$0D`).
pub fn env_level(e: u16) -> u16 {
    e + env::LEVEL + 1
}

/// Turns off an LFO. Original: `Lfo_Clear_229D`.
pub fn lfo_clear(s: &mut Sound, l: u16) {
    for field in [lfo::SCALED, lfo::SPEED, lfo::AMPLITUDE] {
        s.set(l + field, 0);
    }
    s.ret(0x22A7);
}

/// Loads an LFO from the instrument. Original: `Lfo_Load_22A8`.
pub fn lfo_load(s: &mut Sound, l: u16, patch: u16) {
    let p = |s: &Sound, i: u16| s.b(patch.wrapping_add(i));
    let kind = p(s, 0);
    s.set(l + lfo::SHAPE, kind & 0x7F);
    s.set(l + lfo::SCALED, kind >> 7);
    let delay = p(s, 1);
    s.set(l + lfo::DELAY_INIT, delay);
    let speed = p(s, 2);
    s.set(l + lfo::SPEED, speed);
    let amplitude = percent(p(s, 3));
    s.set(l + lfo::AMPLITUDE, amplitude);
    let sensitivity = percent(p(s, 5));
    s.set(l + lfo::SENSITIVITY, sensitivity);
    let i = !s.b(table::LOG + p(s, 4) as u16) as u16;
    s.set(l + lfo::FADE_SPEED, s.b(table::EXP_LO + i));
    s.set(l + lfo::FADE_SPEED_HI, s.b(table::EXP + i));
    s.set(l + lfo::FADE, 0);
    s.set(l + lfo::FADE_HI, 0);
    s.ret(0x22F3);
}

/// One step of the random generator: mixes in register `R`. `at` is the
/// instruction after the one that reads it.
fn random(s: &mut Sound, at: u16) -> u8 {
    s.to(at);
    let [lo, hi] = s.w(ram::RANDOM).to_le_bytes();
    let v = s.refresh().wrapping_add(lo) ^ hi;
    s.to(at + 8);
    s.set_w(ram::RANDOM, u16::from_le_bytes([hi, v]));
    v
}

/// Starts an LFO with the note.
///
/// Original: `Env_Init_22F4` and `Rng_Next_2300`.
pub fn lfo_start(s: &mut Sound, l: u16) {
    let delay = s.b(l + lfo::DELAY_INIT);
    s.set(l + lfo::DELAY, delay);
    s.set_w(l + lfo::PHASE, 0);
    let v = random(s, 0x230D);
    s.set(l + lfo::NOISE, v);
    s.set(l + lfo::FADE, 0);
    s.set(l + lfo::FADE_HI, 0);
    s.ret(0x231D);
}

/// Advances an LFO one tick, with the setting the track asks for. Returns the
/// wave (from 0 to the amplitude) and the amplitude. Original:
/// `Env_Update_231E`.
pub fn lfo_step(s: &mut Sound, l: u16, adjust: u8) -> (u8, u8) {
    let speed = s.b(l + lfo::SPEED);
    let amplitude = s.b(l + lfo::AMPLITUDE);
    let sensitivity = s.b(l + lfo::SENSITIVITY);
    if s.branch(0x2327, s.b(l + lfo::SCALED) == 0) {
        let speed = adjust.wrapping_add(speed);
        if !s.branch(0x2359, amplitude == 0) && !s.branch(0x235F, speed == 0) {
            return lfo_wave(s, l, speed, amplitude);
        }
    } else if !s.branch(0x232B, speed == 0) {
        let extra = scale(s, adjust.wrapping_mul(2), sensitivity, 0x2349);
        let (sum, over) = extra.overflowing_add(amplitude);
        if !s.branch(0x234C, sum == 0) {
            let amplitude = if s.branch(0x234F, !over) { sum } else { 0xFF };
            return lfo_wave(s, l, speed, amplitude);
        }
    }
    s.ret(0x236B);
    (0, 0)
}

/// Common part: delay, wave and gradual onset.
fn lfo_wave(s: &mut Sound, l: u16, speed: u8, amplitude: u8) -> (u8, u8) {
    let delay = s.b(l + lfo::DELAY);
    if !s.branch(0x2364, delay == 0) {
        s.set(l + lfo::DELAY, delay - 1);
        s.ret(0x236B);
        return (0, 0);
    }
    let sum = s.b(l + lfo::PHASE) as u16 + speed as u16 + 1;
    let phase = sum as u8;
    let wrapped = sum > 0xFF;
    s.set(l + lfo::PHASE, phase);
    let turns = s.b(l + lfo::PHASE + 1).wrapping_add(wrapped as u8);
    s.set(l + lfo::PHASE + 1, turns);
    let odd = turns & 1 != 0;
    let mask = |on: bool| if on { 0xFF } else { 0 };
    let shape = s.b(l + lfo::SHAPE);
    let wave = if s.branch(0x237D, shape == 1) {
        // Sawtooth.
        phase
    } else if s.branch(0x2380, shape == 2) {
        !phase
    } else if s.branch(0x2383, shape == 3) {
        // Square.
        mask(!odd)
    } else if s.branch(0x2386, shape == 4) {
        // Random, a new one per cycle.
        if !s.branch(0x239A, !wrapped) {
            let v = random(s, 0x23A2);
            s.set(l + lfo::NOISE, v);
        }
        s.b(l + lfo::NOISE)
    } else {
        // Triangular.
        phase ^ mask(odd)
    };
    // The wave comes in gradually.
    let (lo, carry) = s.b(l + lfo::FADE).overflowing_add(s.b(l + lfo::FADE_SPEED));
    s.set(l + lfo::FADE, lo);
    let up = s.b(l + lfo::FADE_SPEED_HI) as u16 + s.b(l + lfo::FADE_HI) as u16 + carry as u16;
    let fade = up as u8 | mask(up > 0xFF);
    s.set(l + lfo::FADE_HI, fade);
    let amplitude = scale(s, fade, amplitude, 0x23D3);
    let wave = scale(s, amplitude, wave, 0x23ED);
    s.ret(0x23ED);
    (wave, amplitude)
}

/// Removes the slide. Original: `Pitch_Clear_23EE`.
pub fn glide_clear(s: &mut Sound, g: u16) {
    s.set_w(g + glide::SPEED, 0);
    s.ret(0x23F5);
}

/// Sets the distance it covers, in signed semitones. Original:
/// `Pitch_SetNote_23F6`.
fn glide_set_note(s: &mut Sound, g: u16, note: u8) -> u16 {
    let sign = if note & 0x80 != 0 { 0xFF } else { 0 };
    let mode = (sign ^ s.b(g + glide::MODE)) & 0xBF ^ sign;
    s.set(g + glide::MODE, mode);
    let mut steps = (note ^ sign).wrapping_sub(sign);
    if !s.branch(0x2408, steps != 0x80) {
        steps -= 1;
    }
    let v = (semitone(s, steps) as i16 >> 2) as u16;
    s.set_w(g + glide::TARGET, v);
    s.ret(0x241F);
    v
}

/// Sets the speed. Original: `Pitch_SetFine_2420`.
fn glide_set_speed(s: &mut Sound, g: u16, v: u8) {
    s.set_w(g + glide::SPEED, (v as u16) << 4);
    s.ret(0x242D);
}

/// Loads the slide from the instrument. Original: `Pitch_Load_242E`.
pub fn glide_load(s: &mut Sound, g: u16, patch: u16) {
    let p = |s: &Sound, i: u16| s.b(patch.wrapping_add(i));
    let kind = p(s, 0);
    s.set(g + glide::MODE, kind << 7);
    s.set(g + glide::ABSOLUTE, kind & 0xF0);
    let time = p(s, 1);
    s.set(g + glide::TIME_INIT, time);
    let note = p(s, 3);
    s.set(g + glide::NOTE_INIT, note);
    s.call(0x244A);
    glide_set_note(s, g, note);
    let speed = p(s, 2);
    s.set(g + glide::SPEED_INIT, speed);
    s.call(0x2453);
    glide_set_speed(s, g, speed);
    s.set(g + glide::FRACTION, 0);
    s.set_w(g + glide::CURRENT, 0);
    s.ret(0x2460);
}

/// Starts the slide with the note; `param` is the track's. Original:
/// `Pitch_Update_2461`.
pub fn glide_start(s: &mut Sound, g: u16, param: u8) {
    let note = s.b(g + glide::NOTE_INIT);
    let note = if s.branch(0x2465, s.b(g + glide::ABSOLUTE) != 0) {
        param.wrapping_sub(0x40).wrapping_add(note)
    } else {
        let speed = s.b(g + glide::SPEED_INIT).wrapping_add(param);
        s.call(0x246B);
        glide_set_speed(s, g, speed);
        note
    };
    s.call(0x247A);
    let v = glide_set_note(s, g, note);
    s.set_w(g + glide::CURRENT, v);
    s.set(g + glide::FRACTION, 0);
    let time = s.b(g + glide::TIME_INIT);
    s.set(g + glide::TIME, time);
    s.ret(0x248D);
}

/// Advances the slide and returns what it adds to the pitch. Original:
/// `Vib_Update_248E`.
pub fn glide_step(s: &mut Sound, g: u16) -> u16 {
    let speed = s.w(g + glide::SPEED);
    if !s.branch(0x2493, speed != 0) {
        s.ret(0x2497);
        return 0;
    }
    let time = s.b(g + glide::TIME);
    let mut current = s.w(g + glide::CURRENT);
    if !s.branch(0x249B, time == 0) {
        s.set(g + glide::TIME, time - 1);
    } else {
        let [fraction, whole] = speed.to_le_bytes();
        let (f, borrow) = s.b(g + glide::FRACTION).overflowing_sub(fraction);
        s.set(g + glide::FRACTION, f);
        let (v, under) = current.overflowing_sub(whole as u16 + borrow as u16);
        current = v;
        if !s.branch(0x24B7, !under) {
            current = 0;
        }
        s.set_w(g + glide::CURRENT, current);
    }
    let mode = s.b(g + glide::MODE);
    let target = s.w(g + glide::TARGET);
    if s.branch(0x24C3, mode & 0x80 != 0) {
        if s.branch(0x24D3, mode & 0x40 == 0) {
            s.ret(0x24DD);
            current
        } else {
            s.ret(0x24DB);
            current.wrapping_neg()
        }
    } else {
        let away = !s.branch(0x24CB, mode & 0x40 == 0);
        s.ret(0x24D1);
        if away { current.wrapping_sub(target) } else { target.wrapping_sub(current) }
    }
}

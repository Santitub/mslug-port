//! The four FM channels. Original: `mrom/asm/channel/fm_2b43.s`.

use crate::channel::{begin, bend, count_down, init, mix};
use crate::envelope::*;
use crate::flow::Sound;
use crate::layout::{ch, channels, op, ram, table, track};
use crate::math::{semitone, ym, ym_write};
use crate::ssg::load_effects;

/// Size of each channel's copy in the original.
const COPY: u16 = 0x23E;

/// Boot: keys released and operators at the minimum. Original: `FM_Init_2B43`.
pub fn start(s: &mut Sound) {
    ym(s, 0x2B48, 4, 0x21, 0);
    for (i, code) in [1, 2, 5, 6].into_iter().enumerate() {
        ym(s, 0x2B4C + 4 * i as u16, 4, 0x28, code);
    }
    for port in [4, 6] {
        for (i, reg) in [0x41, 0x42, 0x45, 0x46, 0x49, 0x4A, 0x4D, 0x4E].into_iter().enumerate() {
            ym(s, 0x2B5C + 4 * i as u16, port, reg, 0x7F);
        }
        s.branch(0x2B7C, port != 4);
    }
    for (i, code) in [1, 2, 5, 6].into_iter().enumerate() {
        let c = channels::FM[i];
        s.set(c + ch::FM_CODE, code);
        s.call(0x2B8B + 0xB * i as u16);
        start_channel(s, c);
    }
    s.set(ram::FM_LFO, 0);
    s.set(ram::FM_LFO_SET, 0);
    s.ret(0x2BB6);
}

/// Original: `FM_InitChannel_2BB7`.
fn start_channel(s: &mut Sound, c: u16) {
    s.call(0x2BB7);
    init(s, c);
    s.set(c + ch::KIND, 1);
    for i in 0..4 {
        s.set(c + ch::FM_OPS + i * op::SIZE + op::DIRTY, 0);
    }
    for f in [ch::FM_PAN, ch::FM_PAN_SENT, ch::FM_KEY, ch::FM_KEY_SENT] {
        s.set(c + f, 0);
    }
    s.set(c + ch::FM_ALGO, 0xFF);
    s.set(c + ch::FM_ALGO_SENT, 0xFF);
    s.call(0x2BE5);
    lfo_clear(s, c + ch::FM_VIBRATO);
    s.call(0x2BF1);
    lfo_clear(s, c + ch::FM_TREMOLO);
    s.call(0x2BFD);
    glide_clear(s, c + ch::FM_GLIDE);
    s.ret(0x2C02);
}

/// Writes the registers of an operator that `dirty` marks. Original:
/// `FM_WriteOpRegs_2C03`.
fn write_op(s: &mut Sound, mut dirty: u8, o: u16, port: u8, mut reg: u8) {
    for i in 0..7 {
        let v = s.b(o + i);
        let write = dirty & 1 != 0;
        dirty >>= 1;
        let at = if i == 0 { 0x2C07 } else { 0x2C07 + 0x0E * i };
        if i == 6 {
            // Last one: the write returns directly.
            if s.branch(at, write) {
                ym_write(s, port, reg, v);
            } else {
                s.ret(0x2C5E);
            }
            return;
        }
        if s.call_if(at, write) {
            ym_write(s, port, reg, v);
        }
        if s.ret_if(at + 5, dirty == 0) {
            return;
        }
        reg = reg.wrapping_add(0x10);
    }
}

/// Updates the four channels. Original: `FM_Update_2C5F`.
pub fn update(s: &mut Sound) {
    let lfo = s.b(ram::FM_LFO);
    let sent = s.b(ram::FM_LFO_SET);
    s.set(ram::FM_LFO_SET, lfo);
    if !s.branch(0x2C67, sent == lfo) {
        ym(s, 0x2C6E, 4, 0x22, lfo);
    }
    for i in 0..4 {
        update_channel(s, i);
    }
    s.ret(0x3567);
}

fn update_channel(s: &mut Sound, i: u16) {
    let c = channels::FM[i as usize];
    let a = COPY * i;
    // Two channels per half of the chip: the registers repeat.
    let port = if i < 2 { 4 } else { 6 };
    let n = i as u8 & 1;
    let t = begin(s, c, 0x2C7B + a);

    let new_patch = s.b(c + ch::FM_ALGO) & 0x80 != 0;
    if !s.branch(0x2C82 + a, !new_patch) {
        // New instrument: silent while it changes.
        s.set(c + ch::FM_PAN_SENT, 0);
        ym(s, 0x2C8F + a, port, 0xB5 + n, 0);
        s.set(c + ch::SENT_LEVEL, 0xFF);
    }
    update_pitch(s, c, t, a, port, n);

    s.call(0x2D0B + a);
    let (wave, amplitude) = lfo_step(s, c + ch::FM_TREMOLO, s.b(t + track::TREMOLO));
    let mut level = wave.wrapping_sub(amplitude).wrapping_sub(1);
    if !s.branch(0x2D15 + a, !new_patch) {
        level = 0;
    }
    let v = mix(s, c, t, level, 0x2D37 + a);
    let sent = s.b(c + ch::SENT_LEVEL);
    s.set(c + ch::SENT_LEVEL, v);
    if !s.branch(0x2D7C + a, sent == v) {
        set_levels(s, c, a, s.b(table::LEVEL + (v | 0x80) as u16));
    }
    for (k, reg) in [0x31, 0x39, 0x35, 0x3D].into_iter().enumerate() {
        let o = operator(c, k as u16);
        let dirty = s.b(o + op::DIRTY);
        let at = [0x2DEC, 0x2DFE, 0x2E10, 0x2E22][k] + a;
        if !s.branch(at, dirty == 0) {
            s.call(at + 7);
            write_op(s, dirty, o, port, reg + n);
            s.set(o + op::DIRTY, 0);
        }
    }

    let algo = s.b(c + ch::FM_ALGO) & 0x7F;
    s.set(c + ch::FM_ALGO, algo);
    if !s.branch(0x2E39 + a, s.b(c + ch::FM_ALGO_SENT) == algo) {
        s.set(c + ch::FM_ALGO_SENT, algo);
        ym(s, 0x2E40 + a, port, 0xB1 + n, algo);
    }
    let mut pan = s.b(c + ch::FM_PAN);
    if !s.branch(0x2E47 + a, pan & 0xC0 != 0) {
        pan |= (s.b(t + track::PAN) & 3) << 6;
    }
    if !s.branch(0x2E54 + a, s.b(c + ch::FM_PAN_SENT) == pan) {
        s.set(c + ch::FM_PAN_SENT, pan);
        ym(s, 0x2E5C + a, port, 0xB5 + n, pan);
    }
    let key = s.b(c + ch::FM_KEY);
    if !s.branch(0x2E61 + a, s.b(c + ch::FM_KEY_SENT) == key) {
        s.set(c + ch::FM_KEY_SENT, key);
        ym(s, 0x2E6A + a, 4, 0x28, key);
    }
    if count_down(s, c, t, 0x2E6B + a) {
        // Releasing the note: only the channel code, without operators.
        s.set(c + ch::FM_KEY, s.b(c + ch::FM_CODE));
    }
    s.to(0x2EAD + a);
}

fn operator(c: u16, k: u16) -> u16 {
    c + ch::FM_OPS + k * op::SIZE
}

/// Pitch with its effects.
fn update_pitch(s: &mut Sound, c: u16, t: u16, a: u16, port: u8, n: u8) {
    let base = s
        .w(c + ch::PITCH)
        .wrapping_add((s.b(c + ch::FM_OCTAVE) as u16) << 8)
        .wrapping_add(s.w(t + track::BEND));
    s.set_w(ram::TMP_PITCH, base);
    let mut pitch = bend(s, t, base, c + ch::FM_VIBRATO, c + ch::FM_GLIDE, 0x2CAD + a);
    if s.branch(0x2CD3 + a, s.w(c + ch::SENT_PITCH) == pitch) {
        return;
    }
    s.set_w(c + ch::SENT_PITCH, pitch);
    if !s.branch(0x2CDD + a, pitch & 0x8000 == 0) {
        pitch = 0;
    }
    let [fine, mut octave] = pitch.to_le_bytes();
    let mut freq = u16::from_be_bytes([
        s.b(table::FM_FREQ_HI + fine as u16),
        s.b(table::FM_FREQ_LO + fine as u16),
    ]);
    if !s.branch(0x2CEA + a, octave < 8) {
        if s.branch(0x2CEC + a, octave == 8) {
            octave = 7;
            freq = freq.wrapping_mul(2);
        } else {
            freq = 0xFFFF;
        }
    }
    let [lo, hi] = freq.to_le_bytes();
    ym(s, 0x2D00 + a, port, 0xA5 + n, octave.wrapping_mul(8) | hi);
    ym(s, 0x2D04 + a, port, 0xA1 + n, lo);
}

/// Applies the attenuation to the operators that are audible in the algorithm.
fn set_levels(s: &mut Sound, c: u16, a: u16, attenuation: u8) {
    let algo = s.b(c + ch::FM_ALGO) & 7;
    let first = if s.branch(0x2D8C + a, algo < 4) {
        3
    } else if s.branch(0x2D90 + a, algo < 5) {
        2
    } else if s.branch(0x2D94 + a, algo < 7) {
        1
    } else {
        0
    };
    for (i, k) in [0, 2, 1, 3].into_iter().enumerate().skip(first) {
        let o = operator(c, k);
        let v = s.b(o + op::BASE_LEVEL).wrapping_add(attenuation);
        let v = if v & 0x80 != 0 { 0xFF } else { v };
        if !s.branch(0x2DA2 + 0x14 * i as u16 + a, s.b(o + op::LEVEL) == v) {
            s.set(o + op::LEVEL, v);
            mark(s, o, op::LEVEL);
        }
    }
}

/// Marks an operator register to be written.
fn mark(s: &mut Sound, o: u16, reg: u16) {
    let d = s.b(o + op::DIRTY);
    s.set(o + op::DIRTY, d | 1 << reg);
}

/// Original: `FM_LoadPatch_3568`.
pub fn load_patch(s: &mut Sound, c: u16, patch: u16) {
    let p = |s: &Sound, i: u16| s.b(patch.wrapping_add(i));
    for k in 0..4 {
        let o = operator(c, k);
        for i in 0..7 {
            s.branch(0x3580, i < 6);
            let v = p(s, 6 + 7 * k + i);
            s.set(o + i, v);
        }
        s.set(o + op::DIRTY, 0x7F);
        s.branch(0x3588, k < 3);
    }
    for k in 0..4 {
        let o = operator(c, k);
        s.set(o + op::BASE_LEVEL, s.b(o + op::LEVEL));
    }
    let slots = p(s, 1) & 0xF0;
    s.set(c + ch::FM_SLOTS, slots);
    let algo = p(s, 2) | 0x80;
    s.set(c + ch::FM_ALGO, algo);
    let (lfo, pan) = (p(s, 3), p(s, 4));
    if s.branch(0x35B7, lfo & 8 == 0) {
        s.set(c + ch::FM_PAN, pan & 0xC0);
    } else {
        s.set(ram::FM_LFO, lfo);
        s.set(c + ch::FM_PAN, pan);
    }
    s.set(c + ch::FM_PAN_SENT, 0);
    let octave = p(s, 5);
    s.set(c + ch::FM_OCTAVE, octave);
    load_effects(s, c + ch::FM_TREMOLO, patch.wrapping_add(0x22), 0x35E3);
    s.ret(0x3604);
}

/// Original: `FM_SetPitch_3605`.
pub fn set_pitch(s: &mut Sound, c: u16) {
    let v = semitone(s, s.b(c + ch::NOTE));
    s.set_w(c + ch::PITCH, v);
    s.ret(0x3614);
}

/// Original: `FM_KeyOn_3615`.
pub fn key_on(s: &mut Sound, c: u16, t: u16) {
    let code = s.b(c + ch::FM_CODE);
    if !s.branch(0x361C, s.b(c + ch::FM_KEY_SENT) == code) {
        // It was pressed: it is released first.
        s.set(c + ch::FM_KEY_SENT, code);
        ym(s, 0x3625, 4, 0x28, code);
    }
    s.set(c + ch::FM_KEY, s.b(c + ch::FM_SLOTS) & 0xF0 | code);
    if !s.branch(0x3633, s.b(c + ch::FM_ALGO) & 0x40 == 0) {
        // The instrument restarts the chip's LFO.
        let lfo = (s.b(ram::FM_LFO) | 8) & 0x0F;
        s.set(ram::FM_LFO, lfo);
        ym(s, 0x3646, 4, 0x22, lfo & 7);
        s.set(ram::FM_LFO_SET, 0xFF);
    }
    s.call(0x3654);
    lfo_start(s, c + ch::FM_TREMOLO);
    s.call(0x365F);
    lfo_start(s, c + ch::FM_VIBRATO);
    s.call(0x366C);
    glide_start(s, c + ch::FM_GLIDE, s.b(t + track::GLIDE));
    s.ret(0x3671);
}

/// Raises or lowers by one the attenuation of the operators in `mask`.
///
/// Original: `FM_OpVolumeUp_3672` and `FM_OpVolumeDown_36AA`.
pub fn change_levels(s: &mut Sound, c: u16, mask: u8, more: bool) {
    s.set_w(c + ch::INSTRUMENT, 0xFFFF);
    let (skip, limit, last, end) =
        if more { (0x3688, 0x3690, 0x36A0, 0x36A9) } else { (0x36C0, 0x36C7, 0x36D7, 0x36E0) };
    for k in 0..4 {
        let o = operator(c, k);
        if !s.branch(skip, mask >> k & 1 == 0) {
            let v = s.b(o + op::BASE_LEVEL);
            let stop = if more { v >= 0x7F } else { v == 0 };
            if !s.branch(limit, stop) {
                let v = if more { v + 1 } else { v - 1 };
                s.set(o + op::BASE_LEVEL, v);
                s.set(o + op::LEVEL, v);
                mark(s, o, op::LEVEL);
            }
        }
        s.branch(last, k < 3);
    }
    // The original always forces the volume of the fourth channel to be
    // recomputed, not that of the one that changed.
    s.set(channels::FM[3] + ch::SENT_LEVEL, 0xFF);
    s.ret(end);
}

/// Raises or lowers by one the multiple of the operators in `mask`.
///
/// Original: `FM_OpParam3_36E1` and `FM_OpParam4_3711`.
pub fn change_multiples(s: &mut Sound, c: u16, mask: u8, up: bool) {
    s.set_w(c + ch::INSTRUMENT, 0xFFFF);
    let (skip, limit, last, end) =
        if up { (0x36F7, 0x36FF, 0x370C, 0x3710) } else { (0x3727, 0x372E, 0x373B, 0x373F) };
    for k in 0..4 {
        let o = operator(c, k);
        if !s.branch(skip, mask >> k & 1 == 0) {
            let v = s.b(o + op::MULTIPLE);
            let stop = if up { v >= 0x0F } else { v == 0 };
            if !s.branch(limit, stop) {
                s.set(o + op::MULTIPLE, if up { v + 1 } else { v - 1 });
                mark(s, o, op::MULTIPLE);
            }
        }
        s.branch(last, k < 3);
    }
    s.ret(end);
}

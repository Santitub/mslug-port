//! What all channels share: volume, pitch, duration, allocation of channels to
//! tracks and note start.
//!
//! Original: `mrom/asm/core/command_2050.s` (structures),
//! `mrom/asm/channel/adpcmb_3fca.s` (`Ch_AllocByType`, `Ch_NoteOn`) and
//! `chtype_4aa0.s`.

use crate::envelope::{glide_step, lfo_step};
use crate::flow::Sound;
use crate::layout::{ch, channels, ram, table, track};
use crate::math::{resolve, scale};
use crate::{adpcm_a, adpcm_b, fm, ssg};

/// Value of `ch::TRACK` when the channel belongs to nobody (it falls in ROM,
/// where the "track" flags are 0).
const NO_TRACK: u16 = 0x0040;

/// Leaves a channel as on power-on. Original: `Ch_InitStruct_1FE5`.
pub fn init(s: &mut Sound, c: u16) {
    s.set_w(c + ch::TRACK, NO_TRACK);
    for f in [ch::VOLUME, ch::HOLD, ch::WAIT, ch::SENT_LEVEL, ch::NOTE, ch::PITCH, ch::PITCH + 1] {
        s.set(c + f, 0);
    }
    for f in [ch::FLAGS, ch::PRIORITY, ch::AGE] {
        s.set(c + f, 0xFF);
    }
    s.set_w(c + ch::SENT_PITCH, 0xFFFF);
    s.set_w(c + ch::INSTRUMENT, 0xFFFF);
    s.ret(0x201A);
}

/// Releases the channel from its track. Original: `Ch_ResetStruct_201B`.
fn reset(s: &mut Sound, c: u16) {
    for f in [ch::VOLUME, ch::HOLD, ch::WAIT] {
        s.set(c + f, 0);
    }
    for f in [ch::FLAGS, ch::PRIORITY, ch::AGE] {
        s.set(c + f, 0xFF);
    }
    s.set_w(c + ch::SENT_PITCH, 0xFFFF);
    s.set_w(c + ch::TRACK, NO_TRACK);
    s.ret(0x203E);
}

/// Start of a channel's update: releases it if its track has just stopped.
/// Returns the track (the one it had at the start).
pub fn begin(s: &mut Sound, c: u16, call_reset: u16) -> u16 {
    let t = s.w(c + ch::TRACK);
    if s.call_if(call_reset, s.b(t + track::FLAGS) & track::RESET != 0) {
        reset(s, c);
    }
    t
}

/// Whether the track is a music one: the master volume and the tempo affect it.
fn is_music(s: &Sound, t: u16) -> bool {
    s.b(t + track::FLAGS) & track::IS_MUSIC != 0
}

/// Volume of the channel: `level` times that of the note, that of the track and
/// the master one. `at` is where the first product ends in the original.
pub fn mix(s: &mut Sound, c: u16, t: u16, level: u8, at: u16) -> u8 {
    let v = scale(s, s.b(c + ch::VOLUME), level, at);
    let v = scale(s, v, s.b(t + track::VOLUME), at + 0x1B);
    let music = is_music(s, t);
    let master = if s.branch(at + 0x22, !music) { 0xFF } else { s.b(ram::MASTER_VOLUME) };
    scale(s, master, v, at + 0x40)
}

/// Adds the vibrato and the slide to `base`. `at` is the call to the LFO.
pub fn bend(s: &mut Sound, t: u16, base: u16, vibrato: u16, glide: u16, at: u16) -> u16 {
    s.call(at);
    let (wave, amplitude) = lfo_step(s, vibrato, s.b(t + track::VIBRATO));
    let v = base.wrapping_add(wave as u16 * 2).wrapping_sub(amplitude as u16);
    s.set_w(ram::TMP_PITCH, v);
    s.call(at + 0x16);
    v.wrapping_add(glide_step(s, glide))
}

/// Counts down the duration of the note. Returns whether to release it. `at` is
/// where this piece starts in the original.
pub fn count_down(s: &mut Sound, c: u16, t: u16, at: u16) -> bool {
    let music = is_music(s, t);
    let step = if s.branch(at + 0x06, !music) { 1 } else { s.b(ram::TEMPO_STEP) };
    let age = s.b(c + ch::AGE).saturating_add(step);
    s.set(c + ch::AGE, age);
    let hold = s.b(c + ch::HOLD);
    let sustain = s.b(t + track::FLAGS) & track::SUSTAIN != 0;
    let flags = s.b(c + ch::FLAGS);
    if s.branch(at + 0x19, hold == 0) {
        // It had already ended: it is released if the track has lifted the
        // pedal.
        if s.branch(at + 0x31, sustain) || s.branch(at + 0x38, flags & track::SUSTAIN == 0) {
            return false;
        }
        s.set(c + ch::FLAGS, flags & !track::SUSTAIN);
        return true;
    }
    let hold = hold.wrapping_sub(step);
    s.set(c + ch::HOLD, hold);
    if s.branch(at + 0x1E, hold != 0) {
        return false;
    }
    if s.branch(at + 0x24, !sustain) {
        return true;
    }
    s.set(c + ch::FLAGS, flags | track::SUSTAIN);
    false
}

/// Looks for a chip channel of the kind the instrument asks for: the track's
/// own if it repeats a note, a free one or the one with the lowest priority.
/// Leaves it assigned. Original: `Ch_AllocByType_4389`.
fn alloc(s: &mut Sound, t: u16) -> Option<u16> {
    let kind = s.b(s.w(ram::NOTE_PATCH));
    let (list, mut at): (&[u16], u16) = if s.branch(0x438F, kind == 0) {
        (&channels::SSG, 0x46C7)
    } else if s.branch(0x4394, kind == 1) {
        (&channels::FM, 0x481A)
    } else if s.branch(0x4399, kind == 2) {
        (&channels::ADPCM_A, 0x4430)
    } else if s.branch(0x439E, kind == 3) {
        (&[channels::ADPCM_B], 0x43B5)
    } else {
        s.ret(0x43A8);
        return None;
    };
    let note = s.b(ram::NOTE);
    let music = is_music(s, t);
    let (mut best, mut rank, mut priority, mut age) = (0, 0, 0, 0);
    for &c in list {
        let (hold, p, a) = (s.b(c + ch::HOLD), s.b(c + ch::PRIORITY), s.b(c + ch::AGE));
        if !s.branch(at + 0x0C, s.w(c + ch::TRACK) != t)
            && !s.branch(at + 0x14, note != s.b(c + ch::NOTE))
            && !s.branch(at + 0x1B, hold == 0)
        {
            (best, rank) = (c, 3);
            break;
        }
        // Music does not take channels from effects.
        let usable = s.branch(at + 0x2A, !music)
            || !s.branch(at + 0x30, s.b(c + ch::FLAGS) & track::IS_MUSIC == 0);
        // 1 sounding, 2 released, 3 released long ago.
        if usable && {
            let r = if s.branch(at + 0x39, hold != 0) {
                1
            } else if s.branch(at + 0x42, s.b(c + ch::WAIT) >= a) {
                2
            } else {
                3
            };
            let better = s.branch(at + 0x47, rank < r)
                || !s.branch(at + 0x4A, rank != r)
                    && if s.branch(at + 0x51, p == priority) {
                        !s.branch(at + 0x5D, a < age)
                    } else {
                        s.branch(at + 0x53, p > priority)
                    };
            if better {
                rank = r;
            }
            better
        } {
            (best, priority, age) = (c, p, a);
        }
        s.to(at + 0x6C);
        at += 0x6C;
    }
    if s.ret_if(0x49D1, rank == 0) {
        return None;
    }
    if !s.branch(0x49D4, rank >= 2) {
        // It is playing: only if the track has as much priority.
        if s.ret_if(0x49DB, priority < s.b(t + track::PRIORITY)) {
            return None;
        }
        s.set(best + ch::HOLD, 0);
    }
    let old = s.w(t + track::CHANNEL);
    s.set_w(t + track::CHANNEL, best);
    s.set_w(best + ch::TRACK, t);
    if !s.branch(0x49F8, old == 0) {
        s.set(old + ch::PRIORITY, 0xFF);
    }
    s.ret(0x4A02);
    Some(best)
}

/// The track's channel, if it is still its own. Original: `Ch_KeyOn_4AE2`.
pub fn owned(s: &mut Sound, t: u16) -> Option<u16> {
    let c = s.w(t + track::CHANNEL);
    if s.ret_if(0x4AEA, c == 0) {
        return None;
    }
    let mine = s.w(c + ch::TRACK) == t;
    if s.branch(0x4AFC, mine) {
        s.ret(0x4B02);
        return Some(c);
    }
    s.ret(0x4B00);
    None
}

/// Address and bank of the track's instrument. Original:
/// `Instr_ResolvePtr_4B5D`.
fn instrument(s: &mut Sound, t: u16) -> (u16, u8) {
    let [index, bank] = s.w(t + track::INSTRUMENT).to_le_bytes();
    let offset = index as u16 * 4;
    let base = if s.branch(0x4B6A, bank != 0xFF) {
        let offset = offset.wrapping_add((bank as u16) << 9);
        s.call(0x4B7B);
        resolve(s, table::BANKS).0.wrapping_add(offset)
    } else {
        table::DEFAULT_PATCHES + offset
    };
    s.call(0x4B80);
    let r = resolve(s, base);
    s.ret(0x4B83);
    r
}

/// Starts the note prepared in `ram::NOTE*`. Returns whether it played.
/// Original: `Ch_NoteOn_4A03`.
pub fn note_on(s: &mut Sound, t: u16) -> bool {
    s.call(0x4A03);
    let (patch, bank) = instrument(s, t);
    s.set_w(ram::NOTE_PATCH, patch);
    s.set(ram::NOTE_BANK, bank);
    let flags = s.b(t + track::FLAGS);
    let mut channel = None;
    if !s.branch(0x4A11, flags & track::KEEP_CHANNEL == 0) {
        s.call(0x4A13);
        let own = owned(s, t);
        if s.branch(0x4A16, own.is_some()) {
            let same = own.filter(|&c| s.b(patch) == s.b(c + ch::KIND));
            if s.branch(0x4A2D, same.is_some()) {
                channel = same;
            }
        } else if !s.branch(0x4A1C, flags & track::IS_MUSIC != 0)
            && !s.branch(0x4A22, flags & track::HAS_NOTE == 0)
        {
            // An effect that has lost its channel does not look for another.
            s.ret(0x4A25);
            return false;
        }
    }
    let c = match channel {
        Some(c) => c,
        None => {
            s.call(0x4A30);
            let c = alloc(s, t);
            if s.ret_if(0x4A33, c.is_none()) {
                return false;
            }
            c.unwrap_or(0)
        }
    };
    let flags = flags | track::HAS_NOTE;
    s.set(t + track::FLAGS, flags);
    s.set(c + ch::PRIORITY, s.b(t + track::PRIORITY));
    s.set(c + ch::NOTE, s.b(ram::NOTE));
    s.set(c + ch::VOLUME, s.b(ram::NOTE_VOLUME));
    s.set(c + ch::WAIT, s.b(ram::NOTE_WAIT));
    s.set(c + ch::AGE, 0);
    let was_on = s.b(c + ch::HOLD) != 0;
    s.set(c + ch::HOLD, s.b(ram::NOTE_HOLD).max(1));
    s.set(c + ch::FLAGS, flags);
    let kind = s.b(c + ch::KIND);
    if !s.branch(0x4A69, was_on) {
        let wanted = s.w(t + track::INSTRUMENT);
        if !s.branch(0x4A7B, s.w(c + ch::INSTRUMENT) == wanted) {
            s.set_w(c + ch::INSTRUMENT, wanted);
            load_patch(s, c, t, kind, patch, bank);
        }
        key_on(s, c, t, kind);
    }
    set_pitch(s, c, kind);
    s.ret(0x4AE1);
    true
}

/// Loads the instrument into the channel.
fn load_patch(s: &mut Sound, c: u16, _t: u16, kind: u8, patch: u16, bank: u8) {
    let routine = [0x2AA8, 0x3568, 0x3F41, 0x427F][kind as usize & 3];
    s.jump_to(0x4A9F, routine);
    s.push_return(0x4AA8);
    match kind {
        0 => ssg::load_patch(s, c, patch),
        1 => fm::load_patch(s, c, patch),
        2 => adpcm_a::load_patch(s, c, patch, bank),
        _ => adpcm_b::load_patch(s, c, patch, bank),
    }
}

/// Starts envelopes and effects. Original: `Ch_DispatchKeyOn_4AA8`.
fn key_on(s: &mut Sound, c: u16, t: u16, kind: u8) {
    let routine = [0x2B12, 0x3615, 0x3FBA, 0x42EF][kind as usize & 3];
    s.jump_to(0x4ABB, routine);
    s.push_return(0x4AC4);
    match kind {
        0 => ssg::key_on(s, c, t),
        1 => fm::key_on(s, c, t),
        2 => adpcm_a::key_on(s, c),
        _ => adpcm_b::key_on(s, c, t),
    }
}

/// Sets the pitch (or the sample) of the note. Original:
/// `Ch_DispatchPitch_4AC4`.
fn set_pitch(s: &mut Sound, c: u16, kind: u8) {
    let routine = [0x2B02, 0x3605, 0x3F60, 0x42CA][kind as usize & 3];
    s.jump_to(0x4AD7, routine);
    s.push_return(0x4AE0);
    match kind {
        0 => ssg::set_pitch(s, c),
        1 => fm::set_pitch(s, c),
        2 => adpcm_a::select_sample(s, c),
        _ => adpcm_b::set_pitch(s, c),
    }
}

/// Whether the channel is FM. Original: `Ch_IsFM_4B03`.
fn is_fm(s: &mut Sound, c: u16) -> bool {
    let fm = s.b(c + ch::KIND) == 1;
    if !s.ret_if(0x4B08, !fm) {
        s.ret(0x4B0A);
    }
    fm
}

/// Commands `$D3`/`$D4`: lower or raise the track's volume (in FM, the levels
/// of the operators in `mask`). Returns whether it has a channel.
///
/// Original: `Ch_SetNote_4B0B` (lowers) and `Ch_SetNote2_4B26` (raises).
pub fn change_volume(s: &mut Sound, t: u16, mask: u8, up: bool) -> bool {
    let o = if up { 0x1B } else { 0 };
    s.call(0x4B0B + o);
    let c = owned(s, t);
    if s.ret_if(0x4B0E + o, c.is_none()) {
        return false;
    }
    let c = c.unwrap_or(0);
    s.call(0x4B0F + o);
    let fm = is_fm(s, c);
    if !s.branch(0x4B12 + o, !fm) {
        s.call(0x4B14 + o);
        fm::change_levels(s, c, mask, !up);
        s.ret(0x4B18 + o);
        return true;
    }
    let v = s.b(t + track::VOLUME);
    s.set(t + track::VOLUME, if up { v.saturating_add(2) } else { v.saturating_sub(2) });
    s.ret(0x4B25 + o);
    true
}

/// Commands `$D5`/`$D6`: raise or lower the multiple of the operators in
/// `mask`. Returns whether it has a channel.
///
/// Original: `Ch_SetNote3_4B41` and `Ch_SetNote4_4B4F`.
pub fn change_multiples(s: &mut Sound, t: u16, mask: u8, up: bool) -> bool {
    let o = if up { 0 } else { 0x0E };
    s.call(0x4B41 + o);
    let c = owned(s, t);
    if s.ret_if(0x4B44 + o, c.is_none()) {
        return false;
    }
    let c = c.unwrap_or(0);
    s.call(0x4B45 + o);
    let fm = is_fm(s, c);
    if !s.ret_if(0x4B49 + o, !fm) {
        s.call(0x4B4A + o);
        fm::change_multiples(s, c, mask, up);
        s.ret(0x4B4E + o);
    }
    true
}

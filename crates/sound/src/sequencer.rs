//! Sequencer: 14 music tracks and 8 effect tracks, tempo and master volume.
//! Original: `mrom/asm/seq/sequencer_4c84.s`.

use crate::channel::owned;
use crate::flow::Sound;
use crate::layout::{ram, table, track};
use crate::math::{exp, log, map_bank, resolve};
use crate::opcodes;

fn music_track(i: u16) -> u16 {
    track::MUSIC + track::SIZE * i
}

fn sfx_track(i: u16) -> u16 {
    track::SFX + track::SIZE * i
}

/// Empties the music tracks. Original: `Seq_Init_4C84`.
pub fn clear_music(s: &mut Sound) {
    s.set_w(ram::TEMPO_ACC, 0);
    for i in 0..track::MUSIC_COUNT {
        let t = music_track(i);
        s.set(t + track::FLAGS, track::RESET);
        s.set_w(t + track::CHANNEL, 0);
        s.branch(0x4CA3, i + 1 < track::MUSIC_COUNT);
    }
    s.ret(0x4CA5);
}

/// Empties the effect tracks (boot). Original: `Seq_InitTracks_5025`.
pub fn clear_sfx(s: &mut Sound) {
    for i in 0..track::SFX_COUNT {
        free_sfx(s, sfx_track(i));
        s.branch(0x504B, i + 1 < track::SFX_COUNT);
    }
    s.ret(0x504D);
}

/// Stops the effects, except those that use the program's own instruments.
/// Original: `Seq_StopAllTracks_504E`.
pub fn stop_all_sfx(s: &mut Sound) {
    for i in 0..track::SFX_COUNT {
        let t = sfx_track(i);
        if !s.branch(0x505D, s.b(t + track::INSTRUMENT + 1) == 0xFF) {
            free_sfx(s, t);
        }
        s.branch(0x5078, i + 1 < track::SFX_COUNT);
    }
    s.ret(0x507A);
}

fn free_sfx(s: &mut Sound, t: u16) {
    s.set(t + track::FLAGS, track::RESET);
    s.set(t + track::PRIORITY, 0xFF);
    s.set(t + track::GROUP, 0);
    s.set_w(t + track::CHANNEL, 0);
    s.set_w(t + track::INSTRUMENT, 0);
}

/// One tick of the music: portamento, master volume, tempo and, when due, one
/// step of the tracks. Original: `Seq_Update_4CA6`.
pub fn update_music(s: &mut Sound) {
    for i in 0..track::MUSIC_COUNT {
        let t = music_track(i);
        if s.call_if(0x4CAE + 0x0B * i, s.b(t + track::FLAGS) & track::PORTAMENTO_ON != 0) {
            portamento(s, t);
        }
    }
    update_fade(s);
    s.set(ram::TEMPO_STEP, 0);
    let before = s.b(ram::TEMPO + 1);
    approach(s, ram::TEMPO, 0x4D81);
    let changed = s.b(ram::TEMPO + 1) != before;
    if s.call_if(0x4DCE, changed) {
        update_ratio(s);
    }
    approach(s, ram::TEMPO_ADJUST, 0x4DD7);

    let adjust = s.b(ram::TEMPO_ADJUST + 1);
    let (sum, over) = (s.b(ram::TEMPO + 1) as i8).overflowing_add(adjust as i8);
    let tempo = if s.branch(0x4E27, !over) {
        sum
    } else if adjust & 0x80 != 0 {
        i8::MIN
    } else {
        i8::MAX
    };
    let speed = (tempo as u8).wrapping_add(0x80) as u16 + 1;
    let ticks = s.b(ram::TICKS_ELAPSED);
    if s.ret_if(0x4E37, ticks == 0) {
        return;
    }
    let times = if s.branch(0x4E3D, ticks == 1) {
        1
    } else if s.branch(0x4E41, ticks == 2) {
        2
    } else {
        3
    };
    let acc = s.w(ram::TEMPO_ACC).wrapping_add(speed * times);
    s.set_w(ram::TEMPO_ACC, acc);
    let steps = (acc >> 8) as u8;
    if s.ret_if(0x4E4C, steps == 0) {
        return;
    }
    s.set(ram::TEMPO_ACC + 1, (steps - 1) & 3);
    s.set(ram::TEMPO_STEP, 1);
    for i in 0..track::MUSIC_COUNT {
        let t = music_track(i);
        let flags = s.b(t + track::FLAGS) & !track::RESET;
        s.set(t + track::FLAGS, flags);
        if s.call_if(0x4E65 + 0x10 * i, flags & track::PLAYING != 0) {
            step(s, t);
        }
    }
    s.ret(0x4F38);
}

/// Raises or lowers the master volume.
fn update_fade(s: &mut Sound) {
    let mut v = s.w(ram::MASTER_FADE);
    let step = s.w(ram::FADE_STEP);
    if s.branch(0x4D4B, s.b(ram::FADE_DOWN) != 0) {
        if !s.branch(0x4D67, v == 0) {
            let (next, under) = v.overflowing_sub(step);
            v = if s.branch(0x4D6B, !under) { next } else { 0 };
        }
    } else if !s.branch(0x4D50, v >= 0xFF00) {
        let (next, over) = v.overflowing_add(step);
        v = next;
        // The comparison is the wrong way round: the rise reaches the maximum
        // at once.
        if s.branch(0x4D54, over) || s.branch(0x4D59, next < 0xFF00) {
            v = 0xFFFF;
        }
    }
    s.to(0x4D73);
    s.set_w(ram::MASTER_FADE, v);
}

/// Brings a value (high byte of `at`) closer to its target (`+2`) at its speed
/// (`+3`). `code` is the first jump in the original.
fn approach(s: &mut Sound, at: u16, code: u16) {
    let (value, target, rate) = (s.b(at + 1), s.b(at + 2), s.b(at + 3));
    if !s.branch(code, value != target) {
        return;
    }
    if !s.branch(code + 0x09, rate != 0) {
        s.set(at + 1, target);
        return;
    }
    let delta = ((target as i8 >> 1) - (value as i8 >> 1)) as u8;
    if !s.branch(code + 0x1C, delta != 0) {
        s.set(at + 3, 0);
        return;
    }
    let sign = if delta & 0x80 != 0 { 0xFF } else { 0 };
    let (sum, over) = log(s, delta ^ sign).overflowing_add(log(s, rate));
    let sum = if s.branch(code + 0x32, over) { sum } else { 0 };
    let step = u16::from_be_bytes([sign, exp(s, sum) ^ sign]) << 4;
    s.set_w(at, s.w(at).wrapping_add(step));
}

/// Command `$CD` of a track: changes the tempo to a ratio of its own. Original:
/// `Seq_SetTempo_4F39`.
pub fn set_ratio(s: &mut Sound, ratio: u8, rate: u8) {
    s.set(ram::TEMPO_ADJUST + 3, rate);
    s.set(ram::TEMPO_RATIO, ratio);
    update_ratio(s);
}

/// Original: `Seq_ApplyTempo_4F40`.
fn update_ratio(s: &mut Sound) {
    let ratio = s.b(ram::TEMPO_RATIO);
    if !s.branch(0x4F45, ratio != 0x40) {
        s.set(ram::TEMPO_ADJUST + 2, 0);
        s.ret(0x4F4B);
        return;
    }
    let tempo = s.b(ram::TEMPO + 1);
    s.call(0x4F50);
    let v = scale_tempo(s, tempo, ratio);
    s.set(ram::TEMPO_ADJUST + 2, v.wrapping_sub(tempo));
    s.ret(0x4F5A);
}

/// Command from the 68000: takes the tempo to a ratio of the music's. Original:
/// `Seq_TempoCurve_4F5B`.
pub fn change_tempo(s: &mut Sound, rate: u8, ratio: u8) {
    s.set(ram::TEMPO + 3, rate);
    s.call(0x4F62);
    let v = scale_tempo(s, s.b(ram::SONG_TEMPO), ratio);
    s.set(ram::TEMPO + 2, v);
    s.ret(0x4F68);
}

/// `tempo · ratio / $40`, by logarithms. Original: `Seq_ScaleByCurve_4F69`.
fn scale_tempo(s: &mut Sound, tempo: u8, ratio: u8) -> u8 {
    let (sum, over) = log(s, tempo.wrapping_add(0x80)).overflowing_add(log(s, ratio));
    let (v, under) = sum.overflowing_sub(0xC0);
    let v = if s.branch(0x4F73, over) {
        if s.branch(0x4F7E, under) { v } else { 0xFF }
    } else if s.branch(0x4F77, !under) {
        v
    } else {
        0
    };
    s.ret(0x4F87);
    exp(s, v).wrapping_sub(0x80)
}

/// Speed at which the master volume changes (0 = at once). Original:
/// `Seq_SetVolumeLevel_4F88`.
pub fn set_fade(s: &mut Sound, v: u8) {
    if !s.branch(0x4F89, v != 0) {
        s.to(0x4F91);
        s.set_w(ram::FADE_STEP, 0xFFFF);
        s.ret(0x4F91);
        return;
    }
    s.to(0x4FA2);
    s.set_w(ram::FADE_STEP, (exp(s, v) as u16) << 4);
    s.ret(0x4FA2);
}

/// Starts the music whose header is at `song`. Original: `Seq_StartMusic_4FA3`.
pub fn start_music(s: &mut Sound, song: u16) {
    s.to(0x4FA6);
    s.out(0x0C, 0);
    let tempo = s.b(table::SONG_TEMPO + s.b(song) as u16);
    for a in [ram::SONG_TEMPO, ram::TEMPO + 1, ram::TEMPO + 2] {
        s.set(a, tempo);
    }
    s.set(ram::TEMPO + 3, 0);
    s.set(ram::TEMPO, 0);
    s.set(ram::TEMPO_RATIO, 0x40);
    s.set(ram::TEMPO_ACC, 0);
    for i in 0..4 {
        s.set(ram::TEMPO_ADJUST + i, 0);
    }
    s.to(0x4FDC);
    s.set(ram::MASTER_VOLUME, 0);
    s.to(0x4FDF);
    s.set(ram::FADE_DOWN, 0);
    let mut entry = song.wrapping_add(1);
    let mut i = 0;
    while i < track::MUSIC_COUNT {
        if s.branch(0x4FF0, is_end(s, entry)) {
            break;
        }
        let t = music_track(i);
        s.call(0x4FF3);
        init_track(s, t, entry);
        s.set(t + track::FLAGS, s.b(t + track::FLAGS) | track::IS_MUSIC);
        s.set(t + track::PRIORITY, s.b(entry.wrapping_add(4)));
        entry = entry.wrapping_add(5);
        i += 1;
        s.branch(0x500B, i < track::MUSIC_COUNT);
    }
    if !s.branch(0x500F, i == track::MUSIC_COUNT) {
        while i < track::MUSIC_COUNT {
            let t = music_track(i);
            s.set(t + track::FLAGS, track::RESET);
            s.set_w(t + track::CHANNEL, 0);
            i += 1;
            s.branch(0x5022, i < track::MUSIC_COUNT);
        }
    }
    s.ret(0x5024);
}

/// A 24-bit address of zero ends the track lists.
fn is_end(s: &Sound, entry: u16) -> bool {
    s.w(entry) == 0 && s.b(entry.wrapping_add(2)) == 0
}

/// Starts the effect whose header is at `sfx`: four effects it cuts off, its
/// group and its tracks. Original: `Seq_StartSfx_507B`.
pub fn start_sfx(s: &mut Sound, sfx: u16) {
    for i in 0..4 {
        let id = s.w(sfx.wrapping_add(2 * i));
        s.call(0x5081 + 9 * i);
        stop_sfx(s, id);
    }
    let group = s.b(sfx.wrapping_add(8));
    let mut entry = sfx.wrapping_add(9);
    while !s.branch(0x50B2, is_end(s, entry)) && !s.lost() {
        let priority = s.b(entry.wrapping_add(4));
        s.call(0x50B9);
        let free = find_track(s, group, priority);
        if !s.branch(0x50C0, free.is_none()) {
            let t = free.unwrap_or(0);
            s.call(0x50C3);
            init_track(s, t, entry);
            s.set(t + track::PRIORITY, priority);
            s.set(t + track::GROUP, group);
            s.set(t + track::FLAGS, s.b(t + track::FLAGS) | track::KEEP_CHANNEL);
        }
        entry = entry.wrapping_add(5);
    }
    s.ret(0x50DA);
}

/// Whether the track was started by the current command.
fn is_new(s: &Sound, t: u16) -> bool {
    s.w(t + track::STARTED) == s.w(ram::COMMAND_COUNT)
}

/// Looks for a track for an effect: a free one, one of its group (of no higher
/// priority) or the one with the lowest priority. Original:
/// `Seq_FindFreeTrack_50DB`.
fn find_track(s: &mut Sound, group: u8, priority: u8) -> Option<u16> {
    // 0 none, 1 busy but can be taken, 2 free.
    let mut found = 0;
    let mut worst = priority;
    for i in 0..track::SFX_COUNT {
        let t = sfx_track(i);
        let mut free = s.branch(0x50E8, s.b(t + track::FLAGS) & track::PLAYING == 0);
        if !free
            && !s.branch(0x50ED, group == 0)
            && !s.branch(0x50F2, group != s.b(t + track::GROUP))
            && !s.branch(0x5103, is_new(s, t))
        {
            if !s.branch(0x5109, s.b(t + track::PRIORITY) >= priority) {
                // A more important one of the group is playing: it is left
                // alone.
                found = 0;
                break;
            }
            s.call(0x5112);
            stop_track(s, t);
            free = true;
        }
        if free {
            found = 2;
            s.set_w(ram::FREE_TRACK, t);
            if s.branch(0x513B, group == 0) {
                break;
            }
        } else if !s.branch(0x511E, found == 2) {
            let p = s.b(t + track::PRIORITY);
            if !s.branch(0x5125, p < worst) {
                worst = p;
                found = 1;
                s.set_w(ram::FREE_TRACK, t);
            }
        }
        s.branch(0x5148, i + 1 < track::SFX_COUNT);
    }
    s.ret(0x514E);
    (found != 0).then(|| s.w(ram::FREE_TRACK))
}

/// One step of the effect tracks. Original: `Seq_UpdateTracks_514F`.
pub fn update_sfx(s: &mut Sound) {
    for i in 0..track::SFX_COUNT {
        let t = sfx_track(i);
        let o = 0x18 * i;
        let flags = s.b(t + track::FLAGS) & !track::RESET;
        s.set(t + track::FLAGS, flags);
        if !s.branch(0x5158 + o, flags & track::PLAYING == 0) {
            if s.call_if(0x5161 + o, flags & track::PORTAMENTO_ON != 0) {
                portamento(s, t);
            }
            s.call(0x5164 + o);
            step(s, t);
        }
    }
    s.ret(0x520F);
}

/// Stops the tracks started by effect `id` (except those of the current
/// command). Original: `Seq_StopTrackById_5210`.
pub fn stop_sfx(s: &mut Sound, id: u16) {
    if s.ret_if(0x5212, id == 0) {
        return;
    }
    for i in 0..track::SFX_COUNT {
        let t = sfx_track(i);
        if !s.branch(0x5224, s.w(t + track::ID) != id) && !s.branch(0x5233, is_new(s, t)) {
            s.set(t + track::FLAGS, track::RESET);
            s.set_w(t + track::CHANNEL, 0);
            s.set(t + track::PRIORITY, 0xFF);
        }
        s.branch(0x524C, i + 1 < track::SFX_COUNT);
    }
    s.ret(0x5250);
}

/// Prepares a track to read from where `entry` says. Original:
/// `Seq_TrackInit_5251`.
fn init_track(s: &mut Sound, t: u16, entry: u16) {
    let old = s.b(ram::BANK);
    s.call(0x525B);
    let (ptr, bank) = resolve(s, entry);
    s.set_w(t + track::PTR, ptr);
    s.set(t + track::BANK, bank);
    if !s.branch(0x526C, bank == old) {
        map_bank(s, old, 0x526F);
    }
    s.set(t + track::GROUP, 0);
    s.set(t + track::FLAGS, track::PLAYING | track::RESET);
    s.set_w(t + track::CHANNEL, 0);
    s.set_w(t + track::INSTRUMENT, 0xFFFF);
    for f in [track::WAIT, track::VIBRATO, track::TREMOLO, track::GLIDE, track::PORTAMENTO] {
        s.set(t + f, 0);
    }
    s.set_w(t + track::BEND, 0);
    s.set(t + track::VOLUME, 0xFF);
    s.set(t + track::PAN, 3);
    s.set(t + track::STACK_TOP, 6);
    s.set_w(t + track::STARTED, s.w(ram::COMMAND_COUNT));
    s.set_w(t + track::ID, s.w(ram::SFX_ID));
    opcodes::reset_last_note(s, t);
    s.ret(0x52E9);
}

/// Brings what is left of the portamento closer to zero. Original:
/// `Seq_TrackPortamento_52EA`.
fn portamento(s: &mut Sound, t: u16) {
    let bend = s.w(t + track::BEND);
    if s.ret_if(0x52EE, s.b(t + track::FLAGS) & track::PORTAMENTO_ON == 0)
        || s.ret_if(0x52F5, bend == 0)
    {
        return;
    }
    let speed = s.b(t + track::PORTAMENTO).wrapping_mul(2);
    let step = s.w(table::PORTAMENTO + speed as u16);
    let (v, passed) = if s.branch(0x530A, bend & 0x8000 == 0) {
        let (v, under) = bend.overflowing_sub(step);
        (v, s.branch(0x531A, under))
    } else {
        let (v, over) = bend.overflowing_add(step);
        (v, s.branch(0x530F, over))
    };
    s.set_w(t + track::BEND, if passed { 0 } else { v });
    s.ret(if passed {
        0x532A
    } else if bend & 0x8000 == 0 {
        0x5322
    } else {
        0x5317
    });
}

/// One step of a track: counts down the wait or runs commands up to the next
/// one.
///
/// Original: `Seq_TrackStep_532B` and `Seq_TrackNextOp_533E`.
fn step(s: &mut Sound, t: u16) {
    let mut wait = s.b(t + track::WAIT);
    if !s.branch(0x532F, wait != 0) {
        s.set_w(ram::SEQ_PTR, s.w(t + track::PTR));
        loop {
            match opcodes::run(s, t) {
                opcodes::Next::Continue => {}
                // A note without a channel ends the effect; the music goes on.
                opcodes::Next::NoChannel => {
                    if !s.branch(0x578A, s.b(t + track::FLAGS) & track::IS_MUSIC != 0) {
                        stop_track(s, t);
                        return;
                    }
                }
                opcodes::Next::Stop => return stop_track(s, t),
                opcodes::Next::End => return end_track(s, t),
            }
            wait = s.b(t + track::WAIT);
            if !s.branch(0x5342, wait == 0) {
                break;
            }
            if s.lost() {
                return;
            }
        }
        s.set_w(t + track::PTR, s.w(ram::SEQ_PTR));
    }
    s.set(t + track::WAIT, wait.wrapping_sub(1));
    let flags = s.b(t + track::FLAGS);
    if s.ret_if(0x5355, flags & track::IS_MUSIC != 0)
        || s.ret_if(0x535A, flags & track::HAS_NOTE == 0)
    {
        return;
    }
    // An effect that has lost its channel ends.
    s.call(0x535B);
    let mine = owned(s, t).is_some();
    if s.ret_if(0x535E, mine) {
        return;
    }
    s.branch(0x578A, false);
    stop_track(s, t);
}

/// Stops a track and silences it. Original: `Seq_TrackStop_578D`.
fn stop_track(s: &mut Sound, t: u16) {
    s.set(t + track::VOLUME, 0);
    end_track(s, t);
}

/// Ends a track; its notes go on until released.
fn end_track(s: &mut Sound, t: u16) {
    s.set(t + track::FLAGS, track::RESET);
    s.set_w(t + track::CHANNEL, 0);
    s.set(t + track::PRIORITY, 0xFF);
    s.ret(0x57A0);
}

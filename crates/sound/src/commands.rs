//! Commands from the 68000.
//!
//! Original: `mrom/asm/core/command_*.s` and `NMI_RingPop_1EBB`.

use crate::flow::Sound;
use crate::layout::{ram, table};
use crate::math::resolve;
use crate::sequencer::*;

/// Forgets the unserved commands. Original: `NMI_RingReset_1EB3`.
pub fn reset_ring(s: &mut Sound) {
    s.set(ram::RING_READ, 0);
    s.set(ram::RING_WRITE, 0);
    s.ret(0x1EBA);
}

/// Original: `Cmd_InitState_203F`.
pub fn reset(s: &mut Sound) {
    for a in [ram::STOP_NEXT, ram::SFX_ID, ram::COMMAND_GROUP, ram::TEMPO_PARAM, ram::FADE_IN] {
        s.set(a, 0);
    }
    s.ret(0x204F);
}

/// Takes the next command from the ring. Original: `NMI_RingPop_1EBB`.
fn next(s: &mut Sound) -> Option<u8> {
    s.to(0x1EBF);
    let write = s.b(ram::RING_WRITE);
    let read = s.b(ram::RING_READ);
    if s.branch(0x1EC2, read == write) {
        s.ret(0x1ED5);
        return None;
    }
    s.to(0x1ECD);
    s.set(ram::RING_READ, (read & 0x0F).wrapping_add(1) & 0x0F);
    s.to(0x1ED2);
    let v = s.b(ram::RING + (read & 0x0F) as u16);
    s.ret(0x1ED3);
    Some(v)
}

/// Serves a command. Below `$20` they are control ones (and set the group of
/// what comes next); from `$20`, the number of a piece of music or an effect.
/// Original: `Cmd_Dispatch_2050`.
pub fn dispatch(s: &mut Sound) {
    s.call(0x2050);
    let command = next(s);
    if s.ret_if(0x2053, command.is_none()) {
        return;
    }
    let v = command.unwrap_or(0);
    s.to(0x205B);
    s.set_w(ram::COMMAND_COUNT, s.w(ram::COMMAND_COUNT).wrapping_add(1));
    if s.branch(0x205D, v >= 0x20) {
        return play(s, v);
    }
    if !s.branch(0x2061, v == 0x0F) {
        s.set(ram::COMMAND_GROUP, v);
    }
    if s.ret_if(0x2068, v >= 0x10) {
        return;
    }
    s.jump_to(0x2075, s.w(0x2076 + 2 * v as u16));
    match v {
        // Stops the music.
        0x02 => {
            s.set(ram::FADE_IN, 0);
            s.call(0x2105);
            set_fade(s, 0);
            start_music(s, table::SILENT_SONG);
        }
        // Stops everything.
        0x04 => {
            s.call(0x215D);
            clear_music(s);
            stop_all_sfx(s);
        }
        0x05 => clear_music(s),
        0x06 => stop_all_sfx(s),
        0x0C => {
            s.set(ram::STOP_NEXT, 0xFF);
            s.ret(0x2114);
        }
        0x0F => start_sfx(s, table::SILENT_SFX),
        _ => s.ret(0x20D3),
    }
}

/// Second part of a command. Original: `Cmd_DispatchHi_2096`.
fn play(s: &mut Sound, v: u8) {
    s.set(ram::SFX_ID, v);
    let id = v - 0x20;
    s.set(ram::SOUND_ID, id);
    let group = s.b(ram::COMMAND_GROUP);
    if s.branch(0x20A3, group >= 0x10) {
        return play_sfx(s, id, group);
    }
    s.jump_to(0x20B2, s.w(0x20B3 + 2 * group as u16));
    match group {
        0x00 => play_music(s, id),
        // Speed of the tempo change, and the tempo.
        0x07 => {
            s.set(ram::TEMPO_PARAM, id);
            s.ret(0x216F);
        }
        0x08 => change_tempo(s, s.b(ram::TEMPO_PARAM), id.wrapping_add(0x20) >> 1),
        0x09 => {
            s.set(ram::FADE_IN, id);
            s.ret(0x2184);
        }
        // Lowers or raises the master volume.
        0x0A => {
            s.to(0x218A);
            s.set(ram::FADE_DOWN, 1);
            set_fade(s, id);
        }
        0x0B => {
            s.to(0x2195);
            s.set(ram::FADE_DOWN, 0);
            set_fade(s, id);
        }
        _ => s.ret(0x20D3),
    }
}

/// Address of entry `id` of a list.
fn entry(s: &mut Sound, list: u16, id: u8, call: u16) -> Option<u16> {
    s.call(call);
    let e = resolve(s, list).0.wrapping_add(id as u16 * 4);
    let empty = s.w(e) == 0 && s.b(e.wrapping_add(2)) == 0;
    if s.ret_if(call + 0x12, empty) {
        return None;
    }
    s.call(call + 0x15);
    Some(resolve(s, e).0)
}

/// Original: `Cmd_PlayMusic_20D4`.
fn play_music(s: &mut Sound, id: u8) {
    s.call(0x20D7);
    set_fade(s, s.b(ram::FADE_IN));
    s.set(ram::FADE_IN, 0);
    if let Some(song) = entry(s, table::BANKS + 4, id, 0x20E1) {
        start_music(s, song);
    }
}

/// Original: `Cmd_PlaySfx_2115`.
fn play_sfx(s: &mut Sound, id: u8, group: u8) {
    if !s.branch(0x2119, s.b(ram::STOP_NEXT) == 0) {
        s.set(ram::STOP_NEXT, 0);
        return stop_sfx(s, s.w(ram::SFX_ID));
    }
    let list = table::BANKS + 8 + 4 * (group.wrapping_sub(0x10) & 0x0F) as u16;
    if let Some(sfx) = entry(s, list, id, 0x2136) {
        start_sfx(s, sfx);
    }
}

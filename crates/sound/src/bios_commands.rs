//! Commands of the BIOS sound program served by the main loop: control, the
//! four pieces of music and the sound, plus the self-test.
//!
//! The table at `$51D4` says what each command is; nearly all are "nothing".

use crate::bios::{silence_adpcm, silence_fm, silence_ssg, unused_jump, usual_jump, ym};
use crate::flow::{Phase, Sound};
use crate::layout::bios::{self as ram, track};

/// Serves the request in slot `slot` of the queue. Original: `$0169`.
pub(crate) fn dispatch(s: &mut Sound, slot: u8) {
    let entry = ram::QUEUE + 2 * slot as u16;
    s.to(0x016E);
    s.set(0xFE2C, 0xFF);
    s.to(0x0170);
    s.set(entry, 0);
    s.to(0x0172);
    let id = s.b(entry + 1);
    s.set(ram::COMMAND, id);
    let kind = s.b(ram::COMMAND_KINDS + id as u16);
    s.set(0xFE3B, kind);
    if s.ret_if(0x0184, kind == 0) {
        return;
    }
    if s.branch(0x0187, kind == 1) {
        control(s, id);
    } else if s.branch(0x018C, kind == 2) {
        s.set(ram::FADING, 0);
        begin(s, 0x0EF0);
        play_song(s, id);
    } else {
        unused_jump(s, 0x0191, kind == 3);
        unused_jump(s, 0x0196, kind == 4);
        usual_jump(s, 0x019B, kind == 5);
        play_jingle(s, id);
    }
}

/// Walks the `di` right before `after`.
fn begin(s: &mut Sound, after: u16) {
    s.to(after);
    s.disable_interrupts();
}

/// Commands 2 and 4-9 (1, 3 and `$10` do not go through the queue).
///
/// Original: table at `$0B18`.
fn control(s: &mut Sound, id: u8) {
    s.to(0x0B17);
    if !matches!(id, 2 | 4..=9) {
        return s.unported();
    }
    s.jump_to(0x0B17, 0x0B18 + 3 * id as u16);
    match id {
        // The last music, even if music is forbidden.
        2 => {
            begin(s, 0x0BA2);
            s.set(ram::STAY, 0);
            s.set(ram::FADING, 0);
            start_song(s, 0x5F);
        }
        // Everything silent and forbidden.
        4 => {
            begin(s, 0x0D0B);
            s.set(ram::STAY, 0);
            clear_queue(s, 0x0D0F);
            for at in [0xFE2F, ram::SONG_ON, ram::SONG_ON - 1, 0xFCD0] {
                s.set(at, 0);
            }
            stop_samples(s, 0x0D1F);
            silence_fm(s, 0x0D22);
            silence_adpcm(s, 0x0D25);
            s.call(0x0D28);
            silence_ssg(s);
            restart_timers(s, 0x0D2B);
            s.set(ram::NO_SOUNDS, 0xFF);
            s.set(ram::NO_MUSIC, 0xFF);
            s.ret(0x0D36);
        }
        // No music.
        5 => {
            begin(s, 0x0D38);
            s.set(ram::STAY, 0);
            clear_queue(s, 0x0D3C);
            silence_fm(s, 0x0D3F);
            s.set(ram::NO_MUSIC, 0xFF);
            restart_timers(s, 0x0D47);
            s.set(ram::SONG_ON, 0);
            s.ret(0x0D4E);
        }
        // No sounds.
        6 => {
            begin(s, 0x0D50);
            s.set(ram::STAY, 0);
            clear_queue(s, 0x0D54);
            stop_samples(s, 0x0D57);
            s.call(0x0D5A);
            silence_ssg(s);
            s.set(ram::NO_SOUNDS, 0xFF);
            s.ret(0x0D62);
        }
        // Both allowed, only music or only sounds.
        7 => {
            begin(s, 0x0D64);
            clear_queue(s, 0x0D64);
            start_timers(s, 0x0D67);
            s.set(ram::NO_MUSIC, 0);
            s.set(ram::NO_SOUNDS, 0);
            s.ret(0x0D71);
        }
        8 => {
            begin(s, 0x0D73);
            clear_queue(s, 0x0D73);
            s.set(ram::NO_MUSIC, 0);
            start_timers(s, 0x0D7A);
            s.ret(0x0D7E);
        }
        _ => {
            begin(s, 0x0D80);
            clear_queue(s, 0x0D80);
            s.set(ram::NO_SOUNDS, 0);
            start_timers(s, 0x0D87);
            s.ret(0x0D8A);
        }
    }
}

/// Empties the queue. The 68000's command may come in halfway. Original:
/// `$01AD`.
fn clear_queue(s: &mut Sound, at: u16) {
    s.call(at);
    s.to(0x01B3);
    s.set(ram::SLOT_FREE, 0);
    s.to(0x01B8);
    s.set(ram::SLOT, 0);
    for i in 0..16 {
        s.to(0x01BF);
        s.set(ram::QUEUE + i, 0);
        s.branch(0x01C0, i < 15);
    }
    s.ret(0x01C3);
}

/// Stops any samples playing (there never are any). Original: `$0A47`.
fn stop_samples(s: &mut Sound, at: u16) {
    s.call(at);
    for (jump, flag) in [(0x0A4B, 0xFE2F), (0x0A51, 0xFC35)] {
        let playing = s.b(flag);
        unused_jump(s, jump, playing != 0);
    }
    for i in 0..3 {
        let slot = ram::CHANNEL_SLOTS + 9 * i;
        for (jump, flag) in [(0x0A8C, 0xFE42 + i), (0x0A92, slot), (0x0A98, slot + 7)] {
            let playing = s.b(flag);
            unused_jump(s, jump + 0x2C * i, playing != 0);
        }
    }
    s.ret(0x0B0A);
}

/// Original: `$1611`.
fn restart_timers(s: &mut Sound, at: u16) {
    s.call(at);
    ym(s, 0x1614, 4, 0x2735);
    s.ret(0x1617);
}

/// Original: `$15FC`.
pub(crate) fn start_timers(s: &mut Sound, at: u16) {
    s.call(at);
    ym(s, 0x15FF, 4, 0x273F);
    s.ret(0x1602);
}

/// Plays a piece of music if allowed. Original: `$0EEF`.
fn play_song(s: &mut Sound, id: u8) {
    let forbidden = s.b(ram::NO_MUSIC);
    if s.branch(0x0EF8, forbidden != 0) {
        return s.ret(0x118B);
    }
    let sample = s.b(0xFE2F);
    if s.branch(0x0EFF, sample != 0) || s.branch(0x0F05, s.b(0xFC35) != 0) {
        return load_song(s, id);
    }
    start_song(s, id);
}

/// Original: `$0F07`.
fn start_song(s: &mut Sound, id: u8) {
    s.set(0xFC3E, 0);
    ym(s, 0x0F0E, 4, 0x1001);
    ym(s, 0x0F14, 4, 0x1000);
    load_song(s, id);
}

/// Prepares a track: script at `script` and side it plays on.
fn start_track(s: &mut Sound, at: u16, voice: u8, t: u16, script: u16, pan: u8) {
    s.call(at);
    s.set(ram::GATES + voice as u16, 7);
    s.ret(0x28FD);
    s.set(t, 0);
    s.set(t + track::PAN, pan);
    let script = s.w(script);
    s.set_w(t + track::NEXT, script);
    s.set_w(t + track::START, script);
}

/// Empties the call stacks of a voice.
fn clear_calls(s: &mut Sound, voice: u8) {
    s.set(ram::LOOPS + 0x10 * voice as u16, 0);
    s.set(ram::CALLS + 0x10 * voice as u16, 0);
}

/// Loads the header of a piece of music: pace and eleven tracks. Original:
/// `$0F17`.
fn load_song(s: &mut Sound, id: u8) {
    s.set(ram::SONG_ON, 0xFF);
    s.set(ram::SONG_ON - 1, 0xFF);
    let song = s.w(ram::SONGS + 2 * id.wrapping_sub(0x20) as u16);
    silence_fm(s, 0x0F35);
    for at in [0x0F55, 0x0F74] {
        for i in 0..7 {
            s.branch(at, i < 6);
        }
    }
    let tempo = s.b(song + 0x17);
    s.set(0xFE2B, tempo);
    s.call(0x0F7C);
    ym(s, 0x2907, 4, 0x2600 | tempo as u16);
    s.set(ram::TIMER + 6, tempo);
    s.ret(0x290F);
    let calls = [0x0F83, 0x0FB2, 0x0FE1, 0x1010, 0x103F, 0x1069, 0x1093, 0x10BD, 0x10E7, 0x1111, 0x113B];
    for (i, (at, voice)) in calls.into_iter().zip((1..=4).chain(8..=14)).enumerate() {
        let i = i as u16;
        clear_calls(s, voice);
        let pan = s.b(song + 0x1B + 2 * i) | 0xC0;
        start_track(s, at, voice, ram::SONG_TRACKS + 0x10 * i, song + 1 + 2 * i, pan);
    }
    for at in [0xFB63, 0xFB64, 0xFBEA, 0xFBEB] {
        s.set(at, 0xC0);
    }
    let fading = s.b(ram::FADING);
    unused_jump(s, 0x1163, fading != 0);
    s.set(ram::SONG_VOLUME, s.b(song + 0x18));
    s.set(0xFAC5, s.b(song + 0x1A));
    let side = s.b(song + 0x19);
    s.set(0xFAC4, side);
    ym(s, 0x117D, 6, 0x0100 | side as u16);
    s.set_w(0xFE34, 0);
    s.call(0x1186);
    ym(s, 0x1622, 4, 0x272F);
    s.ret(0x1625);
    s.ret(0x1189);
}

/// Sound `$7F`: three SSG tracks and the noise one. Original: `$087A`.
fn play_jingle(s: &mut Sound, id: u8) {
    begin(s, 0x087B);
    s.set(0xFE3A, id);
    s.call(0x0881);
    for i in 0..3 {
        s.set(ram::SLIDES + 0x0B * i, 0);
    }
    s.ret(0x09A2);
    let jingle = s.w(ram::JINGLES + 2 * id.wrapping_sub(0x60) as u16);
    // It plays even if sounds are forbidden.
    let always = s.b(ram::ALWAYS);
    usual_jump(s, 0x08A3, always == id);
    s.set(ram::MODE, 4);
    let priority = s.b(jingle);
    let playing = s.b(ram::JINGLE_ON);
    if !s.branch(0x08B8, playing == 0) {
        let current = s.b(ram::JINGLE_PRIORITY);
        if s.ret_if(0x08BE, current < priority) {
            return;
        }
    }
    s.set(ram::JINGLE_PRIORITY, priority);
    s.set(ram::JINGLE_ON, 0xFF);
    s.call(0x08C8);
    silence_ssg(s);
    let tracks = ram::JINGLE_TRACKS.into_iter().zip([0x08F2, 0x091A, 0x0942, 0x0969]);
    for (i, ((voice, t), at)) in tracks.enumerate() {
        let i = i as u16;
        clear_calls(s, voice);
        let pan = s.b(jingle + 9 + i);
        start_track(s, at, voice, t, jingle + 1 + 2 * i, pan);
    }
    s.set(ram::NOISE_MIX, s.b(jingle + 0x0D));
    s.ret(0x098E);
}

/// Command `$10`: sums the ROM, tests the RAM, answers 1 if all is well and
/// boots again. The sum always comes out wrong: it includes the windows, which
/// show the cartridge's ROM. Original: `$0E35`.
pub(crate) fn self_test(s: &mut Sound) -> Phase {
    begin(s, 0x0E36);
    s.to(0x0E47);
    s.set(ram::STAY, 0);
    let mut sum = 0u8;
    for at in 0..0xF000u16 {
        sum = sum.wrapping_add(s.b(at));
        s.branch(0x0E4D, at == 0xEFFF);
    }
    let expected = s.b(0x0014);
    let mut good = s.branch(0x0E58, sum == expected);
    good &= fill_and_check(s, 0x55, 0x0E85) && fill_and_check(s, 0xAA, 0x0EA1);
    good &= addresses_match(s);
    s.branch(0x0E6F, good);
    s.to(0x0E75);
    s.out(0x0C, good as u8);
    s.jump(0x0E76);
    Phase::Reset
}

/// Fills the RAM with `v` (`ldir` at `at`) and checks it.
fn fill_and_check(s: &mut Sound, v: u8, at: u16) -> bool {
    s.to(at);
    s.set(0xF800, v);
    for i in 0..0x7FFu16 {
        s.branch(at, i < 0x7FE);
        s.set(0xF801 + i, s.b(0xF800 + i));
    }
    for i in 0..0x7FFu16 {
        s.to(at + 10);
        let bad = s.b(0xF800 + i) != v;
        if s.branch(at + 10, bad) {
            return false;
        }
        s.branch(at + 13, i < 0x7FE);
    }
    true
}

/// Writes its address in each word of the RAM and checks it.
fn addresses_match(s: &mut Sound) -> bool {
    for i in 0..0x3FFu16 {
        let at = 0xF800 + 2 * i;
        s.set_w(at, at);
        s.branch(0x0ECA, i < 0x3FE);
    }
    for i in 0..0x3FFu16 {
        let at = 0xF800 + 2 * i;
        let [low, high] = at.to_le_bytes();
        if s.branch(0x0ED6, s.b(at) != low) || s.branch(0x0EDB, s.b(at + 1) != high) {
            s.jump_to(0x0EED, 0x0E6A);
            return false;
        }
        s.branch(0x0EE1, i < 0x3FE);
    }
    s.jump_to(0x0EE7, 0x0E6A);
    true
}

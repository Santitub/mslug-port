//! While going to an instruction it already counts as paused: it stays there.

use crate::layout::{ch, channels, ram, track};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Ssg,
    Fm,
    AdpcmA,
    AdpcmB,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Channel {
    pub kind: Kind,
    /// The note being played, if it has not ended.
    pub note: Option<Note>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Note {
    /// In semitones; in ADPCM-A it chooses the sample.
    pub key: u8,
    pub volume: u8,
    /// Bank and number.
    pub instrument: u16,
    pub music: bool,
    /// Code with which the 68000 requested it (that of `sound::play`).
    pub code: u16,
    /// Track that plays it (the music ones and the effect ones, from 0).
    pub track: u8,
}

fn word(ram: &[u8], at: u16) -> u16 {
    u16::from_le_bytes([byte(ram, at), byte(ram, at + 1)])
}

fn byte(ram: &[u8], at: u16) -> u8 {
    ram[usize::from(at - ram::TICK)]
}

/// The 14 channels, in the order of `neogeo_hw::audio::ym2610::Mixer`.
pub fn channels(ram: &[u8]) -> [Channel; 14] {
    let fm = channels::FM.map(|c| (Kind::Fm, c));
    let all = channels::SSG
        .map(|c| (Kind::Ssg, c))
        .into_iter()
        .chain(fm)
        .chain(channels::ADPCM_A.map(|c| (Kind::AdpcmA, c)))
        .chain([(Kind::AdpcmB, channels::ADPCM_B)]);
    let mut out = [Channel { kind: Kind::Ssg, note: None }; 14];
    for (o, (kind, c)) in out.iter_mut().zip(all) {
        *o = Channel { kind, note: note(ram, c) };
    }
    out
}

fn note(ram: &[u8], c: u16) -> Option<Note> {
    let t = word(ram, c + ch::TRACK);
    let index = |first: u16, count: u16| {
        let d = t.checked_sub(first)?;
        (d % track::SIZE == 0 && d / track::SIZE < count).then_some((d / track::SIZE) as u8)
    };
    let (music, n) = match index(track::MUSIC, track::MUSIC_COUNT) {
        Some(n) => (true, n),
        None => (false, index(track::SFX, track::SFX_COUNT)?),
    };
    (byte(ram, c + ch::HOLD) != 0).then(|| Note {
        key: byte(ram, c + ch::NOTE),
        volume: byte(ram, c + ch::VOLUME),
        instrument: word(ram, c + ch::INSTRUMENT),
        music,
        code: word(ram, t + track::ID),
        track: n,
    })
}

/// Master volume of the music.
pub fn music_volume(ram: &[u8]) -> u8 {
    byte(ram, ram::MASTER_VOLUME)
}

//! The six ADPCM-A channels (percussion and voices at a fixed speed). Original:
//! `mrom/asm/channel/adpcma_3740.s`.

use crate::channel::{begin, count_down, init, mix};
use crate::envelope::*;
use crate::flow::Sound;
use crate::layout::{ch, channels, ram, table, track};
use crate::math::{map_bank, resolve, ym};

/// Size of each channel's copy in the original.
const COPY: u16 = 0x146;
/// Envelope offsets the original leaves in `E`.
const RATE: u16 = 0x0A;
const LEVEL: u16 = 0x0D;

/// State of the sample (`ch::A_STATE`).
const PLAYING: u8 = 1;
const PENDING: u8 = 2;

/// Start-up.
///
/// Original: `ADPCMA_Init_3740`.
pub fn start(s: &mut Sound) {
    ym(s, 0x3745, 6, 0x02, 0x00);
    ym(s, 0x374B, 6, 0x00, 0xFF);
    ym(s, 0x3751, 4, 0x1C, 0xFF);
    ym(s, 0x3757, 6, 0x01, 0x3E);
    for (i, &c) in channels::ADPCM_A.iter().enumerate() {
        s.call(0x375C + 7 * i as u16);
        s.call(0x3783);
        init(s, c);
        s.set(c + ch::KIND, 2);
        s.set(c + ch::A_STATE, 0);
        s.set(c + ch::A_PAN_SENT, 0);
        s.call(0x3798);
        env_clear(s, c + ch::A_ENVELOPE);
        s.ret(0x379B);
    }
    s.ret(0x3782);
}

/// Updates the six channels. Original: `ADPCMA_Update_379C`.
pub fn update(s: &mut Sound) {
    for i in 0..6 {
        update_channel(s, i);
    }
    s.ret(0x3F40);
}

fn update_channel(s: &mut Sound, i: u16) {
    let c = channels::ADPCM_A[i as usize];
    let o = COPY * i;
    let t = begin(s, c, 0x37A8 + o);
    let state = s.b(c + ch::A_STATE);
    if !s.branch(0x37B0 + o, state == 0) {
        let sounding = if s.branch(0x37B5 + o, state == PENDING) {
            play(s, c, i);
            true
        } else {
            // The interrupt notes which samples have ended.
            s.to(0x37BA + o);
            let ended = s.b(ram::ADPCM_ENDED) >> i & 1 != 0;
            s.branch(0x37BC + o, !ended)
        };
        if sounding {
            update_level(s, c, t, i);
        } else {
            s.set(c + ch::A_STATE, 0);
            s.set(c + ch::VOLUME, 0);
        }
    }
    if count_down(s, c, t, 0x38A0 + o) {
        s.call(0x38DF + o);
        env_release(s, c + ch::A_ENVELOPE);
    }
    s.to(0x38E2 + o);
}

/// Sends the sample to the chip.
fn play(s: &mut Sound, c: u16, i: u16) {
    let o = COPY * i;
    let n = i as u8;
    let bit = 1 << i;
    let [start_lo, start_hi] = s.w(c + ch::A_START).to_le_bytes();
    let [end_lo, end_hi] = s.w(c + ch::A_END).to_le_bytes();
    s.set(c + ch::A_STATE, PLAYING);
    ym(s, 0x37DB + o, 6, 0x08 + n, 0);
    s.set(c + ch::SENT_LEVEL, 0);
    ym(s, 0x37E3 + o, 6, 0x00, 0x80 | bit);
    ym(s, 0x37E9 + o, 4, 0x1C, bit);
    ym(s, 0x37EC + o, 4, 0x1C, 0);
    ym(s, 0x37F2 + o, 6, 0x10 + n, start_lo);
    ym(s, 0x37F7 + o, 6, 0x18 + n, start_hi);
    ym(s, 0x37FB + o, 6, 0x20 + n, end_lo);
    ym(s, 0x37FF + o, 6, 0x28 + n, end_hi);
    ym(s, 0x3804 + o, 6, 0x00, bit);
}

/// Volume and side.
fn update_level(s: &mut Sound, c: u16, t: u16, i: u16) {
    let o = COPY * i;
    let e = c + ch::A_ENVELOPE;
    let before = s.b(e);
    s.call(0x3808 + o);
    let level = env_step(s, e);
    let v = mix(s, c, t, level, 0x3827 + o);
    let same_level = s.b(c + ch::SENT_LEVEL) == v;
    s.set(c + ch::SENT_LEVEL, v);
    let fixed = s.b(c + ch::A_PAN);
    let out = if s.branch(0x3871 + o, fixed != 0) {
        // The sample has its own side: the original mixes it with whatever was
        // left in register `E`, which points at the envelope.
        let left = match (before, s.b(e)) {
            (1, 2) | (2, 3) => e + RATE,
            (2, 2) if s.w(e + RATE) != 0 => e + LEVEL,
            _ => e,
        };
        fixed | (left as u8).rotate_right(2)
    } else {
        let pan = s.b(t + track::PAN) & 3;
        let same_pan = s.b(c + ch::A_PAN_SENT) == pan;
        s.set(c + ch::A_PAN_SENT, pan);
        if s.branch(0x387E + o, same_pan) && s.branch(0x3886 + o, same_level) {
            return;
        }
        let q = s.b(table::LEVEL_ADPCM + v as u16);
        if s.branch(0x388F + o, q >= 1) {
            q - 1 | pan << 6
        } else {
            0
        }
    };
    ym(s, 0x389F + o, 6, 0x08 + i as u8, out);
}

/// Original: `ADPCMA_LoadPatch_3F41`.
pub fn load_patch(s: &mut Sound, c: u16, patch: u16, bank: u8) {
    s.set(c + ch::PCM_BANK, bank);
    s.call(0x3F50);
    let next = env_load(s, c + ch::A_ENVELOPE, patch.wrapping_add(1));
    s.set_w(c + ch::PCM_TABLE, next.wrapping_add(6));
    s.ret(0x3F5F);
}

/// Looks up the note's sample. Original: `ADPCMA_SelectSample_3F60`.
pub fn select_sample(s: &mut Sound, c: u16) {
    let bank = s.b(c + ch::PCM_BANK);
    let same = s.b(ram::BANK) == bank;
    if !s.branch(0x3F67, same) {
        map_bank(s, bank, 0x3F6A);
    }
    let zones = s.w(c + ch::PCM_TABLE);
    let key = s.b(c + ch::NOTE).wrapping_sub(s.b(zones.wrapping_add(4)));
    let index = s.b(zones.wrapping_add(5).wrapping_add(key as u16)) as u16;
    s.call(0x3F9F);
    let sample = resolve(s, zones).0.wrapping_add(index * 5);
    // Side, start and end.
    for i in 0..5 {
        let v = s.b(sample.wrapping_add(i));
        s.set(c + ch::A_PAN + i, v);
    }
    s.ret(0x3FB9);
}

/// Original: `ADPCMA_KeyOn_3FBA`.
pub fn key_on(s: &mut Sound, c: u16) {
    s.set(c + ch::A_STATE, PENDING);
    s.call(0x3FC6);
    env_start(s, c + ch::A_ENVELOPE);
    s.ret(0x3FC9);
}

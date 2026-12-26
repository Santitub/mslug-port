//! FM synthesis of the YM2610: 4 channels of 4 operators.
//!
//! Port of ymfm (`ymfm_fm.ipp` and `ymfm_opn.cpp`), for this chip only:
//! Copyright (c) 2021, Aaron Giles, BSD-3-Clause (`licenses/BSD-3-Clause.txt`).
//! `tools/port/fm_check.sh` compares it with the original.
//!
//! The chip decodes the registers of six channels, but only 1, 2, 4 and 5 exist.

use super::ym2610::Mixer;

/// Registers: `$000`-`$0FF` through the first port, `$100`-`$1FF` through the
/// second.
const REGISTERS: usize = 0x200;
const MODE: usize = 0x27;
const KEY_ON: usize = 0x28;

/// Register offset of each channel that sounds.
const CHANNEL_AT: [usize; 4] = [0x001, 0x002, 0x101, 0x102];
/// Channel (in [`CHANNEL_AT`]) that can have one frequency per operator and is
/// played by timer A.
const SPECIAL: usize = 1;
/// Offset of the operators within their channel, in the order they are chained.
const OPERATOR_AT: [usize; 4] = [0x0, 0x8, 0x4, 0xC];

const ENV_MAX: u32 = 0x3FF;
/// From here on, the operator is not heard.
const ENV_QUIET: u32 = 0x380;
/// Attack rate that starts at full volume.
const ATTACK_AT_ONCE: u32 = 62;
/// The envelope advances every this many samples.
const ENV_DIVIDER: u32 = 3;
/// Without register changes, the channels are reviewed every this many samples.
const REVIEW_EVERY: u32 = 4096;

/// Quarter of a sine, as attenuation (4.8), read from the chip's ROM.
const SIN: [u16; 256] = [
    0x859, 0x6c3, 0x607, 0x58b, 0x52e, 0x4e4, 0x4a6, 0x471, 0x443, 0x41a, 0x3f5, 0x3d3,
    0x3b5, 0x398, 0x37e, 0x365, 0x34e, 0x339, 0x324, 0x311, 0x2ff, 0x2ed, 0x2dc, 0x2cd,
    0x2bd, 0x2af, 0x2a0, 0x293, 0x286, 0x279, 0x26d, 0x261, 0x256, 0x24b, 0x240, 0x236,
    0x22c, 0x222, 0x218, 0x20f, 0x206, 0x1fd, 0x1f5, 0x1ec, 0x1e4, 0x1dc, 0x1d4, 0x1cd,
    0x1c5, 0x1be, 0x1b7, 0x1b0, 0x1a9, 0x1a2, 0x19b, 0x195, 0x18f, 0x188, 0x182, 0x17c,
    0x177, 0x171, 0x16b, 0x166, 0x160, 0x15b, 0x155, 0x150, 0x14b, 0x146, 0x141, 0x13c,
    0x137, 0x133, 0x12e, 0x129, 0x125, 0x121, 0x11c, 0x118, 0x114, 0x10f, 0x10b, 0x107,
    0x103, 0x0ff, 0x0fb, 0x0f8, 0x0f4, 0x0f0, 0x0ec, 0x0e9, 0x0e5, 0x0e2, 0x0de, 0x0db,
    0x0d7, 0x0d4, 0x0d1, 0x0cd, 0x0ca, 0x0c7, 0x0c4, 0x0c1, 0x0be, 0x0bb, 0x0b8, 0x0b5,
    0x0b2, 0x0af, 0x0ac, 0x0a9, 0x0a7, 0x0a4, 0x0a1, 0x09f, 0x09c, 0x099, 0x097, 0x094,
    0x092, 0x08f, 0x08d, 0x08a, 0x088, 0x086, 0x083, 0x081, 0x07f, 0x07d, 0x07a, 0x078,
    0x076, 0x074, 0x072, 0x070, 0x06e, 0x06c, 0x06a, 0x068, 0x066, 0x064, 0x062, 0x060,
    0x05e, 0x05c, 0x05b, 0x059, 0x057, 0x055, 0x053, 0x052, 0x050, 0x04e, 0x04d, 0x04b,
    0x04a, 0x048, 0x046, 0x045, 0x043, 0x042, 0x040, 0x03f, 0x03e, 0x03c, 0x03b, 0x039,
    0x038, 0x037, 0x035, 0x034, 0x033, 0x031, 0x030, 0x02f, 0x02e, 0x02d, 0x02b, 0x02a,
    0x029, 0x028, 0x027, 0x026, 0x025, 0x024, 0x023, 0x022, 0x021, 0x020, 0x01f, 0x01e,
    0x01d, 0x01c, 0x01b, 0x01a, 0x019, 0x018, 0x017, 0x017, 0x016, 0x015, 0x014, 0x014,
    0x013, 0x012, 0x011, 0x011, 0x010, 0x00f, 0x00f, 0x00e, 0x00d, 0x00d, 0x00c, 0x00c,
    0x00b, 0x00a, 0x00a, 0x009, 0x009, 0x008, 0x008, 0x007, 0x007, 0x007, 0x006, 0x006,
    0x005, 0x005, 0x005, 0x004, 0x004, 0x004, 0x003, 0x003, 0x003, 0x002, 0x002, 0x002,
    0x002, 0x001, 0x001, 0x001, 0x001, 0x001, 0x001, 0x001, 0x000, 0x000, 0x000, 0x000,
    0x000, 0x000, 0x000, 0x000,
];

/// Mantissa of the attenuation to volume conversion, read from the chip's ROM.
const POWER: [u16; 256] = [
    0x3fa, 0x3f5, 0x3ef, 0x3ea, 0x3e4, 0x3df, 0x3da, 0x3d4, 0x3cf, 0x3c9, 0x3c4, 0x3bf,
    0x3b9, 0x3b4, 0x3ae, 0x3a9, 0x3a4, 0x39f, 0x399, 0x394, 0x38f, 0x38a, 0x384, 0x37f,
    0x37a, 0x375, 0x370, 0x36a, 0x365, 0x360, 0x35b, 0x356, 0x351, 0x34c, 0x347, 0x342,
    0x33d, 0x338, 0x333, 0x32e, 0x329, 0x324, 0x31f, 0x31a, 0x315, 0x310, 0x30b, 0x306,
    0x302, 0x2fd, 0x2f8, 0x2f3, 0x2ee, 0x2e9, 0x2e5, 0x2e0, 0x2db, 0x2d6, 0x2d2, 0x2cd,
    0x2c8, 0x2c4, 0x2bf, 0x2ba, 0x2b5, 0x2b1, 0x2ac, 0x2a8, 0x2a3, 0x29e, 0x29a, 0x295,
    0x291, 0x28c, 0x288, 0x283, 0x27f, 0x27a, 0x276, 0x271, 0x26d, 0x268, 0x264, 0x25f,
    0x25b, 0x257, 0x252, 0x24e, 0x249, 0x245, 0x241, 0x23c, 0x238, 0x234, 0x230, 0x22b,
    0x227, 0x223, 0x21e, 0x21a, 0x216, 0x212, 0x20e, 0x209, 0x205, 0x201, 0x1fd, 0x1f9,
    0x1f5, 0x1f0, 0x1ec, 0x1e8, 0x1e4, 0x1e0, 0x1dc, 0x1d8, 0x1d4, 0x1d0, 0x1cc, 0x1c8,
    0x1c4, 0x1c0, 0x1bc, 0x1b8, 0x1b4, 0x1b0, 0x1ac, 0x1a8, 0x1a4, 0x1a0, 0x19c, 0x199,
    0x195, 0x191, 0x18d, 0x189, 0x185, 0x181, 0x17e, 0x17a, 0x176, 0x172, 0x16f, 0x16b,
    0x167, 0x163, 0x160, 0x15c, 0x158, 0x154, 0x151, 0x14d, 0x149, 0x146, 0x142, 0x13e,
    0x13b, 0x137, 0x134, 0x130, 0x12c, 0x129, 0x125, 0x122, 0x11e, 0x11b, 0x117, 0x114,
    0x110, 0x10c, 0x109, 0x106, 0x102, 0x0ff, 0x0fb, 0x0f8, 0x0f4, 0x0f1, 0x0ed, 0x0ea,
    0x0e7, 0x0e3, 0x0e0, 0x0dc, 0x0d9, 0x0d6, 0x0d2, 0x0cf, 0x0cc, 0x0c8, 0x0c5, 0x0c2,
    0x0be, 0x0bb, 0x0b8, 0x0b5, 0x0b1, 0x0ae, 0x0ab, 0x0a8, 0x0a4, 0x0a1, 0x09e, 0x09b,
    0x098, 0x094, 0x091, 0x08e, 0x08b, 0x088, 0x085, 0x082, 0x07e, 0x07b, 0x078, 0x075,
    0x072, 0x06f, 0x06c, 0x069, 0x066, 0x063, 0x060, 0x05d, 0x05a, 0x057, 0x054, 0x051,
    0x04e, 0x04b, 0x048, 0x045, 0x042, 0x03f, 0x03c, 0x039, 0x036, 0x033, 0x030, 0x02d,
    0x02a, 0x028, 0x025, 0x022, 0x01f, 0x01c, 0x019, 0x016, 0x014, 0x011, 0x00e, 0x00b,
    0x008, 0x006, 0x003, 0x000,
];

/// Sign of [`WAVE`].
const NEGATIVE: u16 = 0x8000;

/// The whole sine: attenuation and sign for each of the 1024 phases.
static WAVE: [u16; 1024] = {
    let mut wave = [0; 1024];
    let mut i = 0;
    while i < 1024 {
        let quarter = if i & 0x100 != 0 { !i & 0xFF } else { i & 0xFF };
        wave[i] = SIN[quarter] | if i & 0x200 != 0 { NEGATIVE } else { 0 };
        i += 1;
    }
    wave
};

/// Envelope increments: 8 steps of 4 bits for each rate.
const INCREMENTS: [u32; 64] = {
    const SLOW: [u32; 4] = [0x1010_1010, 0x1011_1010, 0x1110_1110, 0x1111_1110];
    const FAST: [u32; 4] = [0x1111_1111, 0x2111_2111, 0x2121_2121, 0x2221_2221];
    let mut t = [0; 64];
    let mut rate = 0;
    while rate < 64 {
        t[rate] = match rate {
            0 | 1 => 0,
            2..=5 => SLOW[0],
            6 | 7 => SLOW[2],
            8..=47 => SLOW[rate & 3],
            48..=51 => FAST[rate & 3],
            // Twice and four times the previous ones.
            52..=59 => FAST[rate & 3] << (rate / 4 - 12),
            _ => 0x8888_8888,
        };
        rate += 1;
    }
    t
};

/// Frequency offset for each key code and detune.
const DETUNE: [[u8; 4]; 32] = [
    [0, 0, 1, 2], [0, 0, 1, 2], [0, 0, 1, 2], [0, 0, 1, 2],
    [0, 1, 2, 2], [0, 1, 2, 3], [0, 1, 2, 3], [0, 1, 2, 3],
    [0, 1, 2, 4], [0, 1, 3, 4], [0, 1, 3, 4], [0, 1, 3, 5],
    [0, 2, 4, 5], [0, 2, 4, 6], [0, 2, 4, 6], [0, 2, 5, 7],
    [0, 2, 5, 8], [0, 3, 6, 8], [0, 3, 6, 9], [0, 3, 7, 10],
    [0, 4, 8, 11], [0, 4, 8, 12], [0, 4, 9, 13], [0, 5, 10, 14],
    [0, 5, 11, 16], [0, 6, 12, 17], [0, 6, 13, 19], [0, 7, 14, 20],
    [0, 8, 16, 22], [0, 8, 16, 22], [0, 8, 16, 22], [0, 8, 16, 22],
];

/// Vibrato: the two shifts (one per nibble) that, added, give the fraction of
/// the frequency for each depth and position.
const VIBRATO: [[u8; 8]; 8] = [
    [0x77, 0x77, 0x77, 0x77, 0x77, 0x77, 0x77, 0x77],
    [0x77, 0x77, 0x77, 0x77, 0x72, 0x72, 0x72, 0x72],
    [0x77, 0x77, 0x77, 0x72, 0x72, 0x72, 0x17, 0x17],
    [0x77, 0x77, 0x72, 0x72, 0x17, 0x17, 0x12, 0x12],
    [0x77, 0x77, 0x72, 0x17, 0x17, 0x17, 0x12, 0x07],
    [0x77, 0x77, 0x17, 0x12, 0x07, 0x07, 0x02, 0x01],
    [0x77, 0x77, 0x17, 0x12, 0x07, 0x07, 0x02, 0x01],
    [0x77, 0x77, 0x17, 0x12, 0x07, 0x07, 0x02, 0x01],
];

/// Samples (less one) that each LFO step lasts.
const LFO_PERIOD: [u8; 8] = [109, 78, 72, 68, 63, 45, 9, 6];

/// How the operators are chained in each algorithm. The inputs are positions in
/// the list of [`Channel::output`].
struct Algorithm {
    to_2: usize,
    to_3: usize,
    to_4: usize,
    /// Operators 1, 2 and 3 heard, besides the 4th.
    heard: [bool; 3],
}

const fn algorithm(to_2: usize, to_3: usize, to_4: usize, heard: [u8; 3]) -> Algorithm {
    Algorithm { to_2, to_3, to_4, heard: [heard[0] != 0, heard[1] != 0, heard[2] != 0] }
}

static ALGORITHMS: [Algorithm; 8] = [
    algorithm(1, 2, 3, [0, 0, 0]),
    algorithm(0, 5, 3, [0, 0, 0]),
    algorithm(0, 2, 6, [0, 0, 0]),
    algorithm(1, 0, 7, [0, 0, 0]),
    algorithm(1, 0, 3, [0, 1, 0]),
    algorithm(1, 1, 1, [0, 1, 1]),
    algorithm(1, 0, 0, [0, 1, 1]),
    algorithm(0, 0, 0, [1, 1, 1]),
];

/// `count` bits of `v` from bit `at`.
const fn bits(v: u32, at: u32, count: u32) -> u32 {
    v >> at & ((1 << count) - 1)
}

/// Volume (13 bits) of an attenuation (5.8).
fn volume(attenuation: u32) -> i32 {
    let mantissa = (u32::from(POWER[(attenuation & 0xFF) as usize]) | 0x400) << 2;
    (mantissa >> (attenuation >> 8)) as i32
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Attack,
    Decay,
    Sustain,
    Release,
}

/// What pressed a key.
const BY_REGISTER: u8 = 1;
const BY_TIMER: u8 = 2;

#[derive(Clone, Copy)]
struct Operator {
    /// Phase (10.10).
    phase: u32,
    /// Attenuation of the envelope (4.6).
    env: u32,
    stage: Stage,
    /// The SSG-EG shape has the envelope upside down.
    inverted: bool,
    /// Key as the envelope sees it, and who is holding it now.
    key: bool,
    held_by: u8,

    // From the registers, by `load`.
    /// Block and frequency.
    pitch: u32,
    detune: i32,
    /// Frequency multiplier, times two.
    multiple: u32,
    /// Phase increment, except with vibrato.
    step: u32,
    level: u32,
    sustain: u32,
    /// Rate of each [`Stage`].
    rates: [u32; 4],
    tremolo: bool,
    /// SSG-EG shape, if it is on.
    shape: Option<u8>,
}

impl Operator {
    const fn new() -> Self {
        Self {
            phase: 0,
            env: ENV_MAX,
            stage: Stage::Release,
            inverted: false,
            key: false,
            held_by: 0,
            pitch: 0,
            detune: 0,
            multiple: 1,
            step: 0,
            level: 0,
            sustain: 0,
            rates: [0; 4],
            tremolo: false,
            shape: None,
        }
    }

    /// Reads its registers; `at` is its offset and `pitch` its block and
    /// frequency.
    fn load(&mut self, regs: &[u8; REGISTERS], at: usize, pitch: u32) {
        let reg = |base: usize| u32::from(regs[base + at]);
        // Key code: block and top bit of the frequency, and one more that
        // depends on the next ones.
        let code = bits(pitch, 10, 4) << 1 | 0xFE80 >> bits(pitch, 7, 4) & 1;

        let detune = bits(reg(0x30), 4, 3);
        let offset = i32::from(DETUNE[code as usize][(detune & 3) as usize]);
        self.pitch = pitch;
        self.detune = if detune & 4 != 0 { -offset } else { offset };
        self.multiple = (bits(reg(0x30), 0, 4) * 2).max(1);
        self.step = self.step_with(0, 0);
        self.level = bits(reg(0x40), 0, 7) << 3;

        // The last sustain level is much lower than the others.
        let sustain = bits(reg(0x80), 4, 4);
        self.sustain = if sustain == 15 { 31 } else { sustain } << 5;

        let extra = code >> (3 - bits(reg(0x50), 6, 2));
        let rate = |v: u32| if v == 0 { 0 } else { (v + extra).min(63) };
        self.rates = [
            rate(bits(reg(0x50), 0, 5) * 2),
            rate(bits(reg(0x60), 0, 5) * 2),
            rate(bits(reg(0x70), 0, 5) * 2),
            rate(bits(reg(0x80), 0, 4) * 4 + 2),
        ];
        self.tremolo = reg(0x60) & 0x80 != 0;
        self.shape = (reg(0x90) & 8 != 0).then_some((reg(0x90) & 7) as u8);
    }

    /// Phase increment with this vibrato.
    fn step_with(&self, depth: u32, vibrato: i32) -> u32 {
        let mut frequency = bits(self.pitch, 0, 11) << 1;
        if depth != 0 {
            let top = bits(self.pitch, 4, 7);
            let shifts = VIBRATO[depth as usize][vibrato.unsigned_abs() as usize & 7];
            let mut offset = (top >> (shifts & 0xF)) + (top >> (shifts >> 4));
            if depth > 5 {
                offset <<= depth - 5;
            }
            let offset = (offset >> 2) as i32;
            frequency = frequency.wrapping_add_signed(if vibrato < 0 { -offset } else { offset }) & 0xFFF;
        }
        let step = (frequency << bits(self.pitch, 11, 3)) >> 2;
        (step.wrapping_add_signed(self.detune) & 0x1_FFFF) * self.multiple >> 1
    }

    /// Follows the key. Returns whether the operator can be heard.
    fn follow_key(&mut self) -> bool {
        let key = self.held_by != 0;
        if key != self.key {
            self.key = key;
            if key {
                self.press();
            } else {
                self.release();
            }
        }
        self.held_by &= !BY_TIMER;
        self.stage != Stage::Release || self.env < ENV_QUIET
    }

    fn press(&mut self) {
        if self.stage != Stage::Attack {
            self.inverted = self.shape.is_some_and(|s| s & 4 != 0);
            self.phase = 0;
            self.attack();
        }
    }

    fn attack(&mut self) {
        self.stage = Stage::Attack;
        if self.rates[Stage::Attack as usize] >= ATTACK_AT_ONCE {
            self.env = 0;
        }
    }

    fn release(&mut self) {
        if self.stage != Stage::Release {
            self.stage = Stage::Release;
            if self.inverted {
                self.env = 0x200u32.wrapping_sub(self.env) & ENV_MAX;
                self.inverted = false;
            }
        }
    }

    /// One sample. `env_step` is the envelope counter, if it advances now.
    fn clock(&mut self, env_step: Option<u32>, depth: u32, vibrato: Option<i32>) {
        match self.shape {
            Some(shape) => self.follow_shape(shape),
            None => self.inverted = false,
        }
        if let Some(counter) = env_step {
            self.clock_envelope(counter);
        }
        let step = match vibrato {
            Some(v) if depth != 0 => self.step_with(depth, v),
            _ => self.step,
        };
        self.phase = self.phase.wrapping_add(step);
    }

    /// SSG-EG: what to do at the end of each envelope. Bit 0 of the shape holds
    /// the end, bit 1 alternates the direction and bit 2 starts upside down.
    fn follow_shape(&mut self, shape: u8) {
        if self.env & 0x200 == 0 {
            return;
        }
        let (hold, alternate, start) = (shape & 1 != 0, shape & 2 != 0, shape & 4 != 0);
        if hold {
            self.inverted = start != alternate;
            if self.stage != Stage::Attack {
                self.env = if self.inverted { 0x200 } else { ENV_MAX };
            }
        } else {
            self.inverted ^= alternate;
            if matches!(self.stage, Stage::Decay | Stage::Sustain) {
                self.attack();
            }
            if !alternate {
                self.phase = 0;
            }
        }
        if self.stage == Stage::Release {
            self.env = ENV_MAX;
        }
    }

    fn clock_envelope(&mut self, counter: u32) {
        if self.stage == Stage::Attack && self.env == 0 {
            self.stage = Stage::Decay;
        }
        // Right after: with the sustain level at 0 there is no decay.
        if self.stage == Stage::Decay && self.env >= self.sustain {
            self.stage = Stage::Sustain;
        }

        // The rate says every how many steps it advances, and how much.
        let rate = self.rates[self.stage as usize];
        let shift = rate >> 2;
        let counter = counter << shift;
        if counter & 0x7FF != 0 {
            return;
        }
        let increment = bits(INCREMENTS[rate as usize], 4 * bits(counter, shift.max(11), 3), 4);

        if self.stage == Stage::Attack {
            // The fastest ones only count when pressing the key.
            if rate < ATTACK_AT_ONCE {
                self.env = self.env.wrapping_add_signed((!(self.env as i32) * increment as i32) >> 4);
            }
            return;
        }
        if self.shape.is_none() {
            self.env += increment;
        } else if self.env < 0x200 {
            self.env += 4 * increment;
        }
        self.env = self.env.min(ENV_MAX);
    }

    /// Output (14 bits with sign), with its phase shifted by `modulation`.
    fn output(&self, modulation: i32, tremolo: u32) -> i32 {
        if self.env > ENV_QUIET {
            return 0;
        }
        let wave = WAVE[((self.phase >> 10) as i32).wrapping_add(modulation) as usize & 0x3FF];
        let mut env = if self.inverted { 0x200u32.wrapping_sub(self.env) & ENV_MAX } else { self.env };
        if self.tremolo {
            env += tremolo;
        }
        env = (env + self.level).min(ENV_MAX);
        let v = volume(u32::from(wave & !NEGATIVE) + (env << 2));
        if wave & NEGATIVE != 0 { -v } else { v }
    }
}

#[derive(Clone, Copy)]
struct Channel {
    ops: [Operator; 4],
    /// Last two outputs of operator 1, which modulates itself, and the one that
    /// will come in next.
    feedback: [i32; 2],
    feedback_in: i32,
    /// Some operator can be heard.
    active: bool,
}

impl Channel {
    const fn new() -> Self {
        Self { ops: [Operator::new(); 4], feedback: [0; 2], feedback_in: 0, active: true }
    }

    fn press(&mut self, operators: u8, by: u8) {
        for (i, op) in self.ops.iter_mut().enumerate() {
            op.held_by = op.held_by & !by | if operators >> i & 1 != 0 { by } else { 0 };
        }
    }

    /// Mix of its operators, without panning.
    fn output(&mut self, connection: u8, heard: bool, tremolo: u32) -> i32 {
        /// Volume of the FM in the YM2610: 13 bits.
        const SHIFT: u32 = 1;
        let own = match connection >> 3 & 7 {
            0 => 0,
            n => (self.feedback[0] + self.feedback[1]) >> (10 - n),
        };
        let one = self.ops[0].output(own, tremolo);
        self.feedback_in = one;
        if !heard {
            return 0;
        }

        // Nothing, operators 1 to 3, (unused), 1+2, 1+3 and 2+3.
        let a = &ALGORITHMS[usize::from(connection & 7)];
        let mut out = [0; 8];
        out[1] = one;
        out[2] = self.ops[1].output(out[a.to_2] >> 1, tremolo);
        out[5] = out[1] + out[2];
        out[3] = self.ops[2].output(out[a.to_3] >> 1, tremolo);
        out[6] = out[1] + out[3];
        out[7] = out[2] + out[3];
        let mut sum = self.ops[3].output(out[a.to_4] >> 1, tremolo) >> SHIFT;
        for (i, _) in a.heard.iter().enumerate().filter(|(_, &heard)| heard) {
            sum = (sum + (out[i + 1] >> SHIFT)).clamp(-32768, 32767);
        }
        sum
    }
}

#[derive(Clone, Copy, Default)]
struct Lfo {
    /// Samples within the step in the low byte, and the step above.
    counter: u32,
    tremolo: u32,
}

impl Lfo {
    /// One sample. Returns the vibrato (-7 to 7).
    fn clock(&mut self, control: u8) -> i32 {
        if control & 8 == 0 {
            // Stopped at 0, which is the most tremolo there is.
            *self = Self { counter: 0, tremolo: 0x3F };
            return 0;
        }
        let sample = self.counter & 0xFF;
        self.counter = self.counter.wrapping_add(1);
        if sample >= u32::from(LFO_PERIOD[usize::from(control & 7)]) {
            self.counter = self.counter.wrapping_add(0x101 - sample);
        }
        let step = self.counter >> 8;
        self.tremolo = bits(step, 0, 6) ^ if step & 0x40 == 0 { 0x3F } else { 0 };
        let vibrato = (bits(step, 2, 3) ^ if step & 0x20 != 0 { 7 } else { 0 }) as i32;
        if step & 0x40 != 0 { -vibrato } else { vibrato }
    }
}

#[derive(Clone)]
pub(crate) struct Fm {
    regs: Box<[u8; REGISTERS]>,
    channels: [Channel; 4],
    lfo: Lfo,
    /// High part of the frequency, waiting for the low one: of the channels and
    /// of the operators of [`SPECIAL`].
    latch: [u8; 2],
    env_counter: u32,
    env_divider: u32,
    /// Some register changed since the last sample.
    changed: bool,
    unchanged_for: u32,
}

impl Fm {
    pub fn new() -> Self {
        let mut regs = Box::new([0; REGISTERS]);
        for at in [0xB4, 0x1B4] {
            regs[at..at + 3].fill(0xC0);
        }
        Self {
            regs,
            channels: [Channel::new(); 4],
            lfo: Lfo::default(),
            latch: [0; 2],
            env_counter: 0,
            env_divider: 0,
            changed: true,
            unchanged_for: 0,
        }
    }

    /// Writes a register; those of the second port start at `$100`.
    pub fn write(&mut self, at: usize, v: u8) {
        self.changed = true;
        match at & 0xF8 {
            // Frequencies: the high part waits for the low one.
            0xA0 | 0xA8 => {
                let latch = &mut self.latch[at >> 3 & 1];
                if at & 3 == 3 {
                } else if at & 4 != 0 {
                    *latch = v & 0x3F;
                } else {
                    self.regs[at] = v;
                    self.regs[at | 4] = *latch;
                }
            }
            _ => self.regs[at] = v,
        }
        if at == KEY_ON {
            if let Some(c) = Self::key_channel(v) {
                self.channels[c].press(v >> 4, BY_REGISTER);
            }
        }
    }

    /// Channel (in [`CHANNEL_AT`]) that a write to the key register refers to.
    pub fn key_channel(v: u8) -> Option<usize> {
        match v & 7 {
            1 => Some(0),
            2 => Some(1),
            5 => Some(2),
            6 => Some(3),
            _ => None,
        }
    }

    /// End of timer A, which in CSM mode plays the special channel.
    pub fn timer_a(&mut self) {
        if self.regs[MODE] >> 6 == 2 {
            self.channels[SPECIAL].press(0xF, BY_TIMER);
            self.changed = true;
        }
    }

    /// Block and frequency of an operator.
    fn pitch(&self, channel: usize, operator: usize) -> u32 {
        let own = channel == SPECIAL && self.regs[MODE] >> 6 != 0;
        let at = match (own, operator) {
            (true, 0) => 0xA9,
            (true, 1) => 0xAA,
            (true, 2) => 0xA8,
            _ => 0xA0 + CHANNEL_AT[channel],
        };
        u32::from(self.regs[at | 4] & 0x3F) << 8 | u32::from(self.regs[at])
    }

    fn review(&mut self) {
        for c in 0..self.channels.len() {
            let mut active = false;
            for i in 0..4 {
                let pitch = self.pitch(c, i);
                let op = &mut self.channels[c].ops[i];
                op.load(&self.regs, CHANNEL_AT[c] + OPERATOR_AT[i], pitch);
                active |= op.follow_key();
            }
            self.channels[c].active = active;
        }
        self.changed = false;
        self.unchanged_for = 0;
    }

    /// One sample: left, right and each channel without panning.
    pub fn sample(&mut self, mixer: &mut Mixer) -> (i32, i32, [i32; 4]) {
        if self.changed || self.unchanged_for >= REVIEW_EVERY {
            self.review();
        } else {
            self.unchanged_for += 1;
        }

        self.env_divider += 1;
        let env_step = (self.env_divider == ENV_DIVIDER).then(|| {
            self.env_divider = 0;
            self.env_counter = self.env_counter.wrapping_add(1);
            self.env_counter
        });
        let control = self.regs[0x22];
        let vibrato = self.lfo.clock(control);
        let vibrato = (control & 8 != 0).then_some(vibrato);

        let (mut left, mut right, mut each) = (0, 0, [0; 4]);
        for (c, channel) in self.channels.iter_mut().enumerate() {
            let connection = self.regs[0xB0 + CHANNEL_AT[c]];
            let sides = self.regs[0xB4 + CHANNEL_AT[c]];
            channel.feedback = [channel.feedback[1], channel.feedback_in];
            for op in &mut channel.ops {
                op.clock(env_step, u32::from(sides & 7), vibrato);
            }
            if channel.active {
                let tremolo = self.lfo.tremolo << 1 >> [7, 3, 1, 0][usize::from(sides >> 4 & 3)];
                each[c] = channel.output(connection, sides & 0xC0 != 0, tremolo);
            }
            let heard = mixer.fm(c, each[c]);
            if sides & 0x80 != 0 {
                left += heard;
            }
            if sides & 0x40 != 0 {
                right += heard;
            }
        }
        (left, right, each)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made-up writes, to exercise everything: mostly to the registers of the
    /// channels that sound, with some timer A in between.
    struct Script(u32);

    impl Script {
        fn next(&mut self) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            self.0
        }
    }

    /// Checksum of the output of the script. The expected ones are printed by
    /// `tools/port/fm_check.sh`, which runs the same script with ymfm.
    fn run(seed: u32, samples: u32) -> u64 {
        let mut rnd = Script(seed);
        let mut fm = Fm::new();
        let mut mixer = Mixer::default();
        let mut sum = 0xCBF2_9CE4_8422_2325u64;
        for _ in 0..samples {
            if rnd.next() % 64 == 0 {
                for _ in 0..rnd.next() % 24 {
                    let (r, v) = (rnd.next(), rnd.next() as u8);
                    match r % 16 {
                        0 | 1 => fm.write(KEY_ON, v | if r & 0x100 != 0 { 0xF0 } else { 0 }),
                        2 => fm.write(0x22, v & 0xF),
                        3 => fm.write(MODE, v & 0xC0),
                        4 => fm.timer_a(),
                        _ => fm.write((0x30 + (r >> 8) % 0xD0 + (r >> 20 & 1) * 0x100) as usize, v),
                    }
                }
            }
            let (l, r, _) = fm.sample(&mut mixer);
            for v in [l, r] {
                sum = (sum ^ u64::from(v as u32)).wrapping_mul(0x100_0000_01B3);
            }
        }
        sum
    }

    #[test]
    fn same_output_as_ymfm() {
        for (seed, sum) in [
            (1, 0xC31E_664C_8B85_D32F),
            (2, 0xD331_DE42_2021_8A60),
            (3, 0x1CC5_3197_B2EA_A057),
            (4, 0x34F7_7CC8_D88C_EA00),
        ] {
            assert_eq!(run(seed, 200_000), sum, "seed {seed}");
        }
    }

    #[test]
    fn silent_until_a_key_is_pressed() {
        let mut fm = Fm::new();
        assert!((0..10_000).all(|_| fm.sample(&mut Mixer::default()) == (0, 0, [0; 4])));
    }
}

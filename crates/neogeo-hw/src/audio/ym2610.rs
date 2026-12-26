//! YM2610: 4 FM channels ([`super::fm`]), 3 SSG, 6 ADPCM-A and 1 ADPCM-B, with
//! its timers and status register.
//!
//! ADPCM and SSG follow ymfm (`ymfm_adpcm.cpp` and `ymfm_ssg.cpp`), Copyright
//! (c) 2021, Aaron Giles, BSD-3-Clause (`licenses/BSD-3-Clause.txt`).
//!
//! Each [`Ym2610::step_one_sample`] advances every channel one output sample:
//! 144 clocks of the 8 MHz chip, about 55,555 Hz.

#![allow(clippy::cast_possible_wrap, clippy::cast_sign_loss,
         clippy::cast_possible_truncation, clippy::cast_lossless,
         clippy::cast_precision_loss, clippy::too_many_lines,
         clippy::similar_names, clippy::if_not_else)]

use super::fm::Fm;

// ===========================================================================
//   ADPCM-A decoding tables (ymfm)
// ===========================================================================

/// Yamaha's "1.1^N" step table — 49 entries (`16 * 1.1^N`, rounded).
const ADPCMA_STEPS: [i32; 49] = [
     16,  17,   19,   21,   23,   25,   28,
     31,  34,   37,   41,   45,   50,   55,
     60,  66,   73,   80,   88,   97,  107,
    118, 130,  143,  157,  173,  190,  209,
    230, 253,  279,  307,  337,  371,  408,
    449, 494,  544,  598,  658,  724,  796,
    876, 963, 1060, 1166, 1282, 1411, 1552,
];

/// Step increment per nibble bottom-3-bits — 8 entries.
/// Note: 4 entries are -1*16 because nibbles 0..3 decrease step.
const ADPCMA_STEP_INC: [i32; 8] = [
    -1 * 16, -1 * 16, -1 * 16, -1 * 16,
     2 * 16,  5 * 16,  7 * 16,  9 * 16,
];

/// Accumulator increment for each step and nibble: `[step*16 + nib]`.
static JEDI_TABLE: once_cell::sync::Lazy<[i32; 49 * 16]> =
    once_cell::sync::Lazy::new(|| {
        let mut t = [0i32; 49 * 16];
        for step in 0..49usize {
            for nib in 0..16usize {
                let mag = (2 * (nib as i32 & 0x07) + 1) * ADPCMA_STEPS[step] / 8;
                t[step * 16 + nib] = if nib & 0x08 != 0 { -mag } else { mag };
            }
        }
        t
    });

// ===========================================================================
//   ADPCM-B (Delta-T) step scale (ymfm)
// ===========================================================================

/// How much the step grows with each magnitude, in 64ths.
const DELTAT_STEP_SCALE: [i32; 8] = [57, 57, 57, 57, 77, 102, 128, 153];

// ===========================================================================
//   ADPCM-A channel
// ===========================================================================

#[derive(Debug, Clone)]
struct AdpcmAChan {
    /// True when the channel is currently keyed-on.
    on: bool,
    /// Instrument level (IL) — raw 5-bit register value already XORed with 0x1F.
    /// Range 0..=31, where 0 = loudest and 31 = silent.
    /// Combined with the chip master TL (also 0..=63, 0=loudest) per ymfm.
    il: u8,
    /// Pan mask straight from register: bit 7 = pan LEFT, bit 6 = pan RIGHT
    /// (matches ymfm `m_regs.ch_pan_left/right`).
    pan: u8,
    /// Start address in bytes (low 24 bits used).
    start: u32,
    /// End address (inclusive, bytes).
    end: u32,
    /// Current sample-byte address (bytes×2 = nibbles).
    addr_nib: u32,
    /// Buffered byte (so we don't refetch on every nibble).
    cur_byte: u8,
    /// Accumulator (12-bit signed).
    acc: i32,
    /// Step index (0..48), the stride into JEDI_TABLE.
    step: i32,
    /// Cached output: `(acc * vol_mul) >> vol_shift
    /// & ~3` so that ticks *between* nibble events reproduce the exact same
    /// 12-bit value the real chip's track-and-hold output would hold.
    /// Updated every time a nibble is processed OR the volume registers
    /// change (TL master, IL per-channel).
    adpcm_out: i32,
    /// Cached `(vol_mul, vol_shift)` for this channel — derived from
    /// `adpcmTL + IL` and refreshed whenever either changes.
    vol_mul: i32,
    vol_shift: i32,
}

impl AdpcmAChan {
    const fn new() -> Self {
        Self {
            // Default IL=0 (loudest) and pan=both. Matches MAME/ymfm reset state
            // and means that a key-on issued before the driver writes $08..$0D
            // is still audible (some BIOS test routines rely on this).
            on: false, il: 0, pan: 0xC0,
            start: 0, end: 0,
            addr_nib: 0, cur_byte: 0, acc: 0, step: 0,
            adpcm_out: 0,
            // Default vol: IL=0+TL=0 -> mul=15, shift=1 (loudest non-silent).
            vol_mul: 15, vol_shift: 1,
        }
    }
    fn key_on(&mut self) {
        self.on = true;
        self.addr_nib = self.start * 2;
        self.acc = 0;
        self.step = 0;
        self.cur_byte = 0;
        self.adpcm_out = 0;
    }
    fn key_off(&mut self) {
        self.on = false;
        // ymfm `adpcm_a_channel::clock`: `if (m_playing == 0) { m_accumulator = 0; return false; }`.
        // Silencing the accumulator on keyoff prevents residual DC and
        // eliminates the click/hum tail that could otherwise leak through the
        // track-and-hold path (see `adpcm_out` refresh below).
        self.acc = 0;
        self.adpcm_out = 0;
    }

    /// Recompute `(vol_mul, vol_shift)` and `adpcm_out` from current
    /// `acc` + cached volume. Mirrors ymfm `adpcm_a_channel::output`
    /// (`ymfm_adpcm.cpp:223-246`) which computes
    ///   `mul   = 15 - (vol & 7)`
    ///   `shift = 4 + 1 + (vol >> 3)`
    ///   `value = ((int16_t(acc << 4) * mul) >> shift) & ~3`
    /// The `acc << 4` sign-extends the 12-bit accumulator into an int16
    /// centred at zero, so the previous `acc * vol_mul` (with a shift of
    /// only `1 + (vol >> 3)`) both lost the sign bit and was off by 16 in
    /// amplitude. This new form is bit-identical to ymfm.
    fn refresh_volume(&mut self, master_tl: u8) {
        let volume = (self.il as i32) + (master_tl as i32);
        if volume >= 63 {
            self.vol_mul = 0;
            self.vol_shift = 0;
        } else {
            self.vol_mul = 15 - (volume & 7);              // 0.75 dB per step
            self.vol_shift = 4 + 1 + (volume >> 3);        // -6 dB per step, +4 for `acc << 4`
        }
        // Recompute cached output sample (same formula as step_nibble below).
        //
        // **BUG FIX (v42)**: the previous form `((self.acc as i16 as i32) << 4)`
        // did NOT mask to 12 bits first, so it lost the sign of the 12-bit
        // accumulator whenever `self.acc` was stored in the 0..4095 unsigned
        // range. That path is executed every time the driver writes TL / IL /
        // pan mid-stream (which mslug2's intro does constantly), producing
        // samples up to 2x over-amplified compared to the track-and-hold path
        // in `step_nibble`. The exact ymfm formula is
        // `int16_t(m_accumulator << 4)` -- first shift the 12-bit UNSIGNED
        // value by 4 into the top nibble of an int16 slot, THEN reinterpret
        // that int16 with sign so bit-11 (which is now bit-15) sign-extends
        // into the full 32-bit multiplication. Without the initial mask the
        // sign extension is meaningless because bit-15 of the raw i32 is 0.
        self.adpcm_out = if !self.on || self.vol_mul == 0 {
            0
        } else {
            let ext = (((self.acc & 0xFFF) as u16) << 4) as i16 as i32;
            ((ext * self.vol_mul) >> self.vol_shift) & !3
        };
    }
    /// Advance one nibble. Returns the 12-bit accumulator sample.
    ///
    /// Verbatim port of ymfm `adpcm_a_channel::clock` (`ymfm_adpcm.cpp:151-214`):
    ///
    /// 1. If not playing → clear `acc` and return.
    /// 2. If we are about to read nibble 0 (byte-aligned), fetch the byte AND
    ///    check EOS by comparing `(cur_addr ^ end_shifted) & 0xfffff == 0`
    ///    (20 bits only — ymfm comment: "only low 20 bits are used for
    ///    comparison on the YM2610").
    /// 3. Decode the nibble via the jedi table, wrap `acc` to 12 bits with a
    ///    simple `& 0xfff` (no sign-extend — the accumulator IS 12-bit).
    /// 4. Update `step_index` clamped to `[0, 48]` (note: our `step` field
    ///    stores `step_index * 16`, so we cap at `48*16 = 768`).
    fn step_nibble(&mut self, rom: &[u8]) -> i32 {
        // ymfm: `if (m_playing == 0) { m_accumulator = 0; return false; }`
        if !self.on {
            self.acc = 0;
            return 0;
        }

        let data;
        if (self.addr_nib & 1) == 0 {
            // About to read nibble 0 → fetch the byte first AND check EOS.
            // ymfm end-comparison uses only the low 20 bits (`& 0xfffff`).
            //   uint32_t end = (m_regs.ch_end(m_choffs) + 1) << m_address_shift;
            //   if (((m_curaddress ^ end) & 0xfffff) == 0) { stop; }
            // In our layout `self.end` already includes the trailing `| 0xFF`
            // written by `write_adpcm_a` (i.e. `((hi<<8)|lo)<<8 | 0xFF`),
            // which equals `((end_reg + 1) << 8) - 1`. Convert to the
            // ymfm-canonical `(end_reg + 1) << 8 == self.end + 1`, then
            // multiply by 2 to move from bytes to nibbles.
            let end_nib = (self.end + 1) << 1;
            let cur_nib = self.addr_nib;
            // 20 bits of bytes → 21 bits of nibbles. Compare after masking.
            if ((cur_nib ^ end_nib) & ((1 << 21) - 1)) == 0 {
                self.on = false;
                self.acc = 0;
                self.adpcm_out = 0;
                return 0;
            }
            let byte_addr = (self.addr_nib >> 1) as usize;
            self.cur_byte = if byte_addr < rom.len() { rom[byte_addr] } else { 0 };
            data = ((self.cur_byte >> 4) & 0x0F) as i32;
        } else {
            // Low nibble of previously-fetched byte.
            data = (self.cur_byte & 0x0F) as i32;
        }
        self.addr_nib = self.addr_nib.wrapping_add(1);

        // Update accumulator: `self.step` is already in units of
        // `step_index * 16` (ADPCMA_STEP_INC is pre-multiplied) so
        // `step + data` is the index.
        let jedi_idx = (self.step as usize) + (data as usize);
        let delta = JEDI_TABLE[jedi_idx.min(JEDI_TABLE.len() - 1)];
        // ymfm: `m_accumulator = (m_accumulator + delta) & 0xfff;` — the
        // 12-bit hardware accumulator wraps modulo-4096. We then reinterpret
        // it as a signed 12-bit value when computing the DAC output below.
        self.acc = (self.acc.wrapping_add(delta)) & 0xFFF;

        // Update step index (clamped 0..=48).
        self.step = self.step.wrapping_add(ADPCMA_STEP_INC[(data & 7) as usize]);
        if self.step > 48 * 16 { self.step = 48 * 16; }
        if self.step < 0       { self.step = 0; }

        // Compute cached track-and-hold output using the SAME formula as
        // ymfm `adpcm_a_channel::output` (`ymfm_adpcm.cpp:239`):
        //   value = ((int16_t(m_accumulator << 4) * mul) >> shift) & ~3
        // The `<< 4` sign-extends the 12-bit accumulator into an int16
        // centred at zero (bit 11 becomes bit 15). Between nibble events the
        // YM3016 DAC holds this value.
        self.adpcm_out = if self.vol_mul == 0 {
            0
        } else {
            // Sign-extend from 12-bit acc to i32 via `acc << 4` reinterpreted
            // as i16 then widened. This exactly mirrors ymfm's cast chain.
            let ext = (((self.acc & 0xFFF) as u16) << 4) as i16 as i32;
            ((ext * self.vol_mul) >> self.vol_shift) & !3
        };

        // Return the signed 12-bit accumulator (for callers that peek).
        (((self.acc & 0xFFF) as u16) << 4) as i16 as i32 >> 4
    }
}

// ===========================================================================
//   ADPCM-B (Delta-T) channel
// ===========================================================================

#[derive(Debug, Clone)]
struct DeltaTChan {
    on: bool,
    /// Output volume (0..255, raw register $1B).
    volume: u8,
    /// Pan mask: bit 7 = LEFT, bit 6 = RIGHT (ymfm convention).
    pan: u8,
    /// Delta (sample rate increment) — 16-bit.
    delta: u16,
    /// Start byte address.
    start: u32,
    /// End byte address (inclusive).
    end: u32,
    /// **Legacy toggle** (kept for A/B testing against older baselines).
    /// ymfm `adpcm_b_channel::output` ALWAYS linear-interpolates between
    /// the previous and current accumulator using the Q16 fractional
    /// `m_position`:
    ///   `(prev * ((pos ^ 0xFFFF) + 1) + cur * pos) >> 16`
    /// so the default MUST be `true` for chip-accurate output. Setting this
    /// to `false` reproduces our v33 raw-sample behaviour (subjective A/B
    /// only, do NOT use in production).
    interpolate: bool,
    /// Internal Q16 fractional sample counter used for Delta-T nibble timing.
    now_step: u32,
    /// Current byte-nibble address.
    addr_nib: u32,
    cur_byte: u8,
    /// Forecast/accumulator (16-bit signed) — the current decoded sample.
    acc: i32,
    /// Previous decoded sample, used as the lower endpoint for linear
    /// interpolation (ymfm `adpcm_b_channel::output`).
    prev_acc: i32,
    /// Forecast delta (16-bit, "step size"). ymfm calls this `m_adpcm_step`
    /// and clamps it to `[STEP_MIN, STEP_MAX] = [127, 24576]`.
    adpcmd: i32,
    /// Loop flag (REG 0x10 bit 4).
    looped: bool,
    /// Which nibble of the current byte we consume next: 0 = high nibble
    /// (freshly fetched), 1 = low nibble. Matches ymfm `m_curnibble` and is
    /// XORed each nibble step (`ymfm_adpcm.cpp:472`).
    curnibble: u8,
}

const DELTAT_ADDR_MASK: u32 = (1 << 25) - 1;

impl DeltaTChan {
    const fn new() -> Self {
        Self {
            // ymfm reset: regdata all zeroed -> volume=0 (mute), pan=0 (no out),
            // delta=0. Driver writes the real values before key-on.
            on: false, volume: 0, pan: 0,
            delta: 0,
            start: 0, end: 0,
            // Chip-accurate default: linear interpolation always ON, like ymfm.
            interpolate: true,
            now_step: 0, addr_nib: 0, cur_byte: 0,
            acc: 0, prev_acc: 0, adpcmd: 127,
            looped: false,
            curnibble: 0,
        }
    }
    fn key_on(&mut self) {
        self.on = true;
        // ymfm `load_start`: `m_curaddress = start << address_shift; m_curnibble = 0;`
        self.addr_nib = (self.start * 2) & DELTAT_ADDR_MASK;
        self.curnibble = 0;
        self.now_step = 0;
        self.acc = 0;
        self.prev_acc = 0;
        self.adpcmd = 127;
        self.cur_byte = 0;
    }
    fn key_off(&mut self) {
        self.on = false;
        // Match ymfm: clear the accumulator so the DAC settles to zero and
        // no residual sample leaks through the interpolator.
        self.acc = 0;
        self.prev_acc = 0;
    }
    /// Advance one output sample at the YM2610 native ~55.5 kHz rate.
    ///
    /// Verbatim port of ymfm `adpcm_b_channel::clock`+`::output`
    /// (`ymfm_adpcm.cpp:447-558`). Structural differences vs the previous
    /// version:
    ///
    /// * `curnibble` is now an explicit field (was inferred from address
    ///   parity, which is close but not identical when `addr_nib` wraps).
    /// * EOS check is done AFTER decoding the SECOND nibble of a byte
    ///   (i.e. when we just processed `curnibble==1`), matching ymfm exactly.
    /// * Linear interpolation is ALWAYS applied (default `interpolate=true`),
    ///   which is what the real chip does through the YM3016 DAC.
    fn step_one(&mut self, rom: &[u8]) -> i32 {
        if !self.on { return self.acc; }

        // Advance the Q16 fractional position by delta_n.
        let new_pos = (self.now_step as u32).wrapping_add(self.delta as u32);
        self.now_step = new_pos & 0xFFFF;

        // If we did not overflow, the DAC just holds the previous value.
        // Still emit the interpolated sample so callers get smooth audio.
        if new_pos < 0x1_0000 {
            return self.output_sample();
        }

        // At least one overflow: process nibble(s). In practice the delta_n
        // is much smaller than 0x10000 so a single overflow per call is the
        // norm, but we loop just in case (matches ymfm which also loops
        // implicitly via `clock` being called per FM sample).
        //
        // ymfm reads the byte ONLY on curnibble==0, then extracts:
        //   uint8_t data = uint8_t(m_curbyte << (4 * m_curnibble)) >> 4;
        //   m_curnibble ^= 1;
        if self.curnibble == 0 {
            // Fetch a fresh byte from V-ROM.
            let byte_addr = (self.addr_nib >> 1) as usize;
            self.cur_byte = if byte_addr < rom.len() { rom[byte_addr] } else { 0 };
        }
        let data: i32 = if self.curnibble == 0 {
            ((self.cur_byte >> 4) & 0x0F) as i32
        } else {
            (self.cur_byte & 0x0F) as i32
        };
        self.curnibble ^= 1;

        // After consuming the LOW nibble (curnibble is now 0 post-XOR), we
        // advance the byte cursor and check EOS/limit/repeat — same order
        // as ymfm `ymfm_adpcm.cpp:474-508`.
        if self.curnibble == 0 {
            // Compute inclusive-last-byte end: ymfm uses
            //   at_end := m_curaddress == ((end + 1) << address_shift) - 1
            // In our layout `self.end` already stores `((end_reg << 8) | 0xFF)`
            // written by write_reg_a $14/$15, which equals the ymfm-canonical
            // `((end_reg + 1) << 8) - 1`. So we can compare byte addresses
            // directly: current byte address == self.end.
            let cur_byte = self.addr_nib >> 1;
            if cur_byte == self.end {
                if self.looped {
                    // Loop back to start: reload cursor, keep acc smooth.
                    self.addr_nib = (self.start << 1) & DELTAT_ADDR_MASK;
                    // Do NOT reset acc/adpcmd on loop — ymfm `load_start`
                    // reloads the address but leaves the accumulator; the
                    // driver is expected to encode a smooth loop point.
                } else {
                    self.on = false;
                    self.acc = 0;
                    self.prev_acc = 0;
                    return 0;
                }
            } else {
                self.addr_nib = self.addr_nib.wrapping_add(2) & DELTAT_ADDR_MASK;
            }
        }

        // Snapshot previous accumulator for interpolation.
        self.prev_acc = self.acc;

        // Yamaha Delta-T decode (ymfm formulas, `ymfm_adpcm.cpp:521-531`):
        //   forecast: 1/8, 3/8, 5/8, ... (odd numerators)
        //   delta = (2 * mag + 1) * adpcmd / 8;  sign from bit 3
        let mag = (data & 7) as i32;
        let mut delta = (2 * mag + 1) * self.adpcmd / 8;
        if data & 8 != 0 { delta = -delta; }
        self.acc = (self.acc + delta).clamp(-32768, 32767);

        // Scale the ADPCM step: 0.9, 0.9, 0.9, 0.9, 1.2, 1.6, 2.0, 2.4.
        // (Table implicitly /64.)
        self.adpcmd = (self.adpcmd * DELTAT_STEP_SCALE[mag as usize] / 64)
            .clamp(127, 24576);

        self.output_sample()
    }

    /// Interpolated DAC output using the Q16 fractional position.
    /// Mirrors ymfm `adpcm_b_channel::output` (`ymfm_adpcm.cpp:548`):
    ///   `result = (prev * ((position ^ 0xFFFF) + 1) + accum * position) >> 16`
    #[inline]
    fn output_sample(&self) -> i32 {
        if self.interpolate {
            let pos = self.now_step as i64;
            let inv = ((pos ^ 0xFFFF) + 1) as i64;
            (((self.prev_acc as i64) * inv + (self.acc as i64) * pos) >> 16) as i32
        } else {
            self.acc
        }
    }
}

// ===========================================================================
//   SSG (AY-3-8910 derived: 3 square tones + 1 noise + envelope)
// ===========================================================================
//
// Ported from ymfm `ymfm_ssg.cpp` / MAME ay8910. Keeps amplitude curve and
// envelope semantics consistent with what Neo Geo titles expect.
//
//   - SSG external clock is YM2610_master / 4 (= 2 MHz on Neo Geo).
//   - Tone/noise/envelope step clock inside the AY core is 250 kHz.
//   - Tone/noise period units are clock/16 (state toggle at 50% duty).
//   - Envelope: 32-step state machine + 4-bit shape decode.
//   - Volume curve: 32-entry table calibrated by MAME (`s_amplitudes`).
//
// Internal clock vs host output:
//   - YM2610 host output is master / 144 (~55.555 kHz).
//   - SSG step clock is 250 kHz (= 4.5 internal ticks per host sample).
//   We use a 16.16 fixed-point fractional counter so the SSG core advances
//   exactly the right number of internal ticks per host sample.

/// 32-entry amplitude table from `ymfm_ssg.cpp` (`s_amplitudes`).
/// 0 = silent, 31 = loudest.
const SSG_AMPLITUDES: [i16; 32] = [
        0,    32,    78,   141,   178,   222,   262,   306,
      369,   441,   509,   585,   701,   836,   965,  1112,
     1334,  1595,  1853,  2146,  2576,  3081,  3576,  4135,
     5000,  6006,  7023,  8155,  9963, 11976, 14132, 16382,
];

/// SSG internal step clock = chip / 4.
///
/// For NeoGeo (`NEOGEO_YM2610_CLOCK = NEOGEO_MASTER_CLOCK/3 = 24_000_000/3 = 8_000_000`):
///   SSG external clock = 8_000_000 / 4 = 2_000_000 Hz
///
/// Inside, the tone and noise generators use a further /8 divider, so:
///   SSG step clock = 2_000_000 / 8 = 250_000 Hz
///
/// Tone frequency = step_clock / (2 * period) = 125_000 / period (canonical AY formula).
#[allow(dead_code)]
pub(crate) const SSG_STEP_CLOCK_HZ: u32 = 250_000;

/// Host audio sample rate = master / 144 = 8_000_000 / 144 ≈ 55_555.555 Hz.
#[allow(dead_code)]
pub(crate) const HOST_SAMPLE_RATE_HZ: u32 = 55_555;

/// SSG step-clock ticks per host audio sample, in 16.16 fixed-point.
///
/// Exact ratio: 250_000 / (8_000_000/144) = 250_000 * 144 / 8_000_000 = **4.5**
///   → `4.5 * 65536 = 294_912`.
///
/// **Bug fix (v34)**: the previous value `18 << 16` (= 18 ticks/sample) drove
/// the SSG at ~999_990 Hz, four times the real chip's 250 kHz step clock.
/// That made every BIOS coin beep, menu click and SSG-driven SFX play
/// **two octaves too high** (`500_000 / period` vs the correct
/// `125_000 / period`). User-visible symptom: insert-coin sound "more
/// trebly than it should be".
const SSG_TICKS_PER_SAMPLE_Q16: u32 = 294_912;

/// YM2610 busy duration after each data-port write, expressed in Z80 cycles.
///
/// MAME/ymfm marks YM2610 writes busy for `32 * clock_prescale()` chip clocks.
/// On Neo Geo the YM2610 runs at 8 MHz and the OPN prescale is 6, so the busy
/// window is `32 * 6 = 192` YM clocks = 24 µs. The Z80 runs at 4 MHz, hence
/// `24 µs * 4 MHz = 96` T-states.
const YM2610_BUSY_Z80_CYCLES: u32 = 96;

#[derive(Debug, Clone)]
struct Ssg {
    /// Channel tone period (12-bit) for A, B, C.
    tone_period: [u16; 3],
    /// Noise period (5-bit).
    noise_period: u8,
    /// Mixer register R7: bits 0..2 = tone disable per channel (active high),
    /// bits 3..5 = noise disable per channel.
    mixer: u8,
    /// Per-channel amplitude/env-enable (R8, R9, R10).
    /// Bit 4 = envelope enable; bits 0..3 = fixed amplitude (0..15).
    vol: [u8; 3],
    /// Envelope period (16-bit).
    env_period: u16,
    /// Envelope shape (R13, 4 bits).
    env_shape: u8,
    /// Tone counters.
    tone_count: [u32; 3],
    tone_state: [u8; 3],
    /// Noise counter + LFSR (17-bit, feedback from bits 0 and 3).
    noise_count: u32,
    noise_state: u32,
    /// Envelope counter + state (state grows from 0 upwards; ymfm semantics).
    env_count: u32,
    env_state: u32,
    /// Q16 accumulator for ticks-per-host-sample.
    tick_frac: u32,
    /// Running DC estimator (Q16) for the AC-coupling HPF applied to the SSG
    /// output — mirrors the series-capacitor between the YM3016 SSG pin and
    /// the amplifier stage on the Neo Geo audio board. One-pole HP ~10 Hz.
    dc_estimator_q16: i64,
}

impl Ssg {
    /// One-pole HP alpha in Q16 for ~10 Hz cutoff at 55555 Hz.
    /// `round((1 - exp(-2*pi*10/55555)) * 65536) = 74`.
    const HP_ALPHA_Q16: i64 = 74;

    const fn new() -> Self {
        Self {
            tone_period: [0; 3], noise_period: 0, mixer: 0xFF,
            vol: [0; 3], env_period: 0, env_shape: 0,
            tone_count: [0; 3], tone_state: [0; 3],
            noise_count: 0, noise_state: 1,
            env_count: 0, env_state: 0,
            tick_frac: 0,
            dc_estimator_q16: 0,
        }
    }

    /// Write a register (0x00..0x0F).
    fn write_reg(&mut self, reg: u8, val: u8) {
        match reg {
            0x00 => self.tone_period[0] = (self.tone_period[0] & 0xFF00) | val as u16,
            0x01 => self.tone_period[0] = (self.tone_period[0] & 0x00FF) | ((val as u16 & 0x0F) << 8),
            0x02 => self.tone_period[1] = (self.tone_period[1] & 0xFF00) | val as u16,
            0x03 => self.tone_period[1] = (self.tone_period[1] & 0x00FF) | ((val as u16 & 0x0F) << 8),
            0x04 => self.tone_period[2] = (self.tone_period[2] & 0xFF00) | val as u16,
            0x05 => self.tone_period[2] = (self.tone_period[2] & 0x00FF) | ((val as u16 & 0x0F) << 8),
            0x06 => self.noise_period = val & 0x1F,
            0x07 => self.mixer = val,
            0x08 => self.vol[0] = val & 0x1F,
            0x09 => self.vol[1] = val & 0x1F,
            0x0A => self.vol[2] = val & 0x1F,
            0x0B => self.env_period = (self.env_period & 0xFF00) | val as u16,
            0x0C => self.env_period = (self.env_period & 0x00FF) | ((val as u16) << 8),
            0x0D => {
                // Shape write resets the envelope state machine (ymfm).
                self.env_shape = val & 0x0F;
                self.env_state = 0;
                self.env_count = 0;
            }
            _ => {}
        }
    }

    /// One internal SSG tick (master/8). Mirrors ymfm `ssg_engine::clock`.
    ///
    /// The AY-3-8910 datasheet states "a period of 0 shall produce an
    /// identical result to a period of 1"; ymfm relies on that implicitly.
    /// We enforce it explicitly with `.max(1)` on the three dividers so a
    /// power-on register still holding 0 never toggles every single tick.
    #[inline]
    fn clock_tick(&mut self) {
        for chan in 0..3 {
            self.tone_count[chan] = self.tone_count[chan].wrapping_add(1);
            let period = (self.tone_period[chan] as u32).max(1);
            if self.tone_count[chan] >= period {
                self.tone_state[chan] ^= 1;
                self.tone_count[chan] = 0;
            }
        }
        self.noise_count = self.noise_count.wrapping_add(1);
        let np = (self.noise_period as u32).max(1);
        if (self.noise_count >> 1) >= np && self.noise_count != 1 {
            let fb = ((self.noise_state & 1) ^ ((self.noise_state >> 3) & 1)) << 17;
            self.noise_state = (self.noise_state ^ fb) >> 1;
            self.noise_count = 0;
        }
        self.env_count = self.env_count.wrapping_add(1);
        let ep = (self.env_period as u32).max(1);
        if self.env_count >= ep {
            self.env_state = self.env_state.wrapping_add(1);
            self.env_count = 0;
        }
    }

    /// Compute current envelope volume (0..=31) using ymfm shape decode.
    #[inline]
    fn envelope_volume(&mut self) -> u32 {
        let hold = (self.env_shape & 0x01) != 0;
        let alternate = (self.env_shape & 0x02) != 0;
        let attack = (self.env_shape & 0x04) != 0;
        let cont = (self.env_shape & 0x08) != 0;
        if (hold || !cont) && self.env_state >= 32 {
            self.env_state = 32;
            if (attack ^ alternate) && cont { 31 } else { 0 }
        } else {
            let mut atk = attack;
            if alternate {
                atk ^= ((self.env_state >> 5) & 1) != 0;
            }
            let s = self.env_state & 31;
            if atk { s } else { s ^ 31 }
        }
    }

    #[cfg(test)]
    fn step_one(&mut self) -> i32 {
        self.mix(&mut Mixer::default())
    }

    /// Advance one host sample. Returns AC-coupled mono i32 (centred at 0).
    fn mix(&mut self, out: &mut Mixer) -> i32 {
        self.tick_frac = self.tick_frac.wrapping_add(SSG_TICKS_PER_SAMPLE_Q16);
        let ticks = self.tick_frac >> 16;
        self.tick_frac &= 0xFFFF;
        for _ in 0..ticks {
            self.clock_tick();
        }

        let env_vol = self.envelope_volume();
        let noise_bit = self.noise_state & 1;
        let mixer = self.mixer;
        // Unipolar 3-channel sum — exactly like ymfm `ssg_engine::output`.
        let mut acc: i32 = 0;
        for chan in 0..3 {
            let noise_on = ((mixer >> (chan + 3)) & 1) as u32 | noise_bit;
            let tone_on  = ((mixer >> chan) & 1) as u32 | self.tone_state[chan] as u32;
            let on = noise_on & tone_on;
            if on == 0 { continue; }
            let volume: u32 = if (self.vol[chan] & 0x10) != 0 {
                env_vol
            } else {
                let v = ((self.vol[chan] & 0x0F) as u32) * 2;
                if v != 0 { v | 1 } else { 0 }
            };
            acc += out.pass(chan, SSG_AMPLITUDES[(volume & 31) as usize] as i32);
        }

        // AC-couple via one-pole HPF: y[n] = x[n] - dc, dc += alpha*(x - dc).
        // Mirrors the AC-coupling capacitor on the SSG analog output pin.
        let x_q16 = (acc as i64) << 16;
        let error = x_q16 - self.dc_estimator_q16;
        self.dc_estimator_q16 += (error * Self::HP_ALPHA_Q16) >> 16;
        ((x_q16 - self.dc_estimator_q16) >> 16) as i32
    }
}

// ===========================================================================
//   V-ROM classification (MAME naming convention)
// ===========================================================================

/// Which ADPCM address space a V-ROM belongs to based on its filename.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VRomKind {
    /// `*-v1*` (`v1`, `v11`, `v12`, ...) — ADPCM-A samples.
    AdpcmA,
    /// `*-v2*` (`v2`, `v21`, `v22`, ...) — ADPCM-B (Delta-T) samples.
    AdpcmB,
    /// Unlabelled or shared V-ROM — alias into both spaces.
    Shared,
}

/// Classify a V-ROM by its MAME filename.
///
/// **Rule (verified against `hash/neogeo.xml` in MAME upstream):**
///
/// * Extension of the form `vXY` — **two digits**, e.g. `021-v11.v11`,
///   `021-v21.v21`, `nam75-v11.v11`, `wh1-v22.v22`: the FIRST digit encodes
///   the region (`1` → ADPCM-A, `2` → ADPCM-B) and the second digit is the
///   index of that ROM within its region.
///
/// * Extension of the form `vX` — **one digit**, e.g. `201-v1.v1`,
///   `201-v2.v2`, `201-v3.v3`, `201-v4.v4` (Metal Slug and every other cart
///   that only uses ADPCM-A): the digit is just an index; ALL such files
///   belong to the ADPCM-A region.
///
/// * Anything else (single unlabelled `.rom` / `.bin` V blob): shared — alias
///   the same data into both address spaces.
///
/// This rule reproduces MAME's `<dataarea name="ymsnd:adpcma">` /
/// `<dataarea name="ymsnd:adpcmb">` grouping for every cart in the current
/// `neogeo.xml`.
fn classify_v_rom(filename: &str) -> VRomKind {
    let base = filename
        .rsplit(|c| c == '/' || c == '\\')
        .next()
        .unwrap_or(filename)
        .to_ascii_lowercase();

    let dot = match base.rfind('.') {
        Some(d) => d,
        None => return VRomKind::Shared,
    };
    let ext = &base[dot + 1..];
    let ext_bytes = ext.as_bytes();

    // `vXY` (two digits): first digit selects the region.
    if ext_bytes.len() == 3
        && ext_bytes[0] == b'v'
        && ext_bytes[1].is_ascii_digit()
        && ext_bytes[2].is_ascii_digit()
    {
        return match ext_bytes[1] {
            b'1' => VRomKind::AdpcmA,
            b'2' => VRomKind::AdpcmB,
            // 3–9 would be exotic (SSG-only channel? there's no such thing
            // on YM2610). Play safe and share the blob rather than dropping
            // audio for a set we don't recognise.
            _ => VRomKind::Shared,
        };
    }

    // `vX` (one digit): index only — always ADPCM-A.
    if ext_bytes.len() == 2
        && ext_bytes[0] == b'v'
        && ext_bytes[1].is_ascii_digit()
    {
        return VRomKind::AdpcmA;
    }

    VRomKind::Shared
}

#[cfg(test)]
mod v_rom_classify_tests {
    use super::{classify_v_rom, VRomKind};

    // ---- Two-digit extensions (region-encoded) --------------------------

    #[test]
    fn joyjoy_two_digit_split() {
        // MAME `hash/neogeo.xml` for joyjoy has 021-v11.v11 in
        // <dataarea name="ymsnd:adpcma"> and 021-v21.v21 in
        // <dataarea name="ymsnd:adpcmb">.
        assert_eq!(classify_v_rom("021-v11.v11"), VRomKind::AdpcmA);
        assert_eq!(classify_v_rom("021-v21.v21"), VRomKind::AdpcmB);
    }

    // ---- One-digit extensions (index only — ALL ADPCM-A) ----------------

    #[test]
    fn mslug_all_v_roms_are_adpcm_a() {
        // MAME `hash/neogeo.xml` for mslug puts BOTH v1 and v2 inside the
        // `ymsnd:adpcma` dataarea at offsets 0x000000 and 0x400000. There is
        // NO `ymsnd:adpcmb` dataarea for Metal Slug.
        assert_eq!(classify_v_rom("201-v1.v1"), VRomKind::AdpcmA);
        assert_eq!(classify_v_rom("201-v2.v2"), VRomKind::AdpcmA);
    }

    #[test]
    fn case_insensitive() {
        assert_eq!(classify_v_rom("021-V11.V11"), VRomKind::AdpcmA);
        assert_eq!(classify_v_rom("021-V21.V21"), VRomKind::AdpcmB);
    }

    #[test]
    fn unlabelled_falls_back_to_shared() {
        assert_eq!(classify_v_rom("custom-adpcm.rom"), VRomKind::Shared);
        assert_eq!(classify_v_rom("foo.bin"), VRomKind::Shared);
    }
}

// ===========================================================================
//   YM2610 main struct
// ===========================================================================

/// Channels of the chip in [`Mixer`]: SSG 0-2, FM 3-6, ADPCM-A 7-12, ADPCM-B
/// 13.
pub const CHANNELS: usize = 14;
const FM_FIRST: usize = 3;
const ADPCM_A_FIRST: usize = 7;
const ADPCM_B_AT: usize = 13;

/// Mix seen from outside: which channels are muted and how loud each one is. It
/// changes nothing the sound program can notice.
#[derive(Clone, Default)]
pub struct Mixer {
    /// One bit per muted channel.
    pub muted: u16,
    /// The loudest each one has been (muted ones too) since it was reset.
    pub peak: [i32; CHANNELS],
}

impl Mixer {
    /// Like [`Self::pass`], for an FM channel (0-3).
    #[inline]
    pub(super) fn fm(&mut self, channel: usize, v: i32) -> i32 {
        self.pass(FM_FIRST + channel, v)
    }

    /// Notes the sample of a channel; returns what reaches the mix.
    #[inline]
    fn pass(&mut self, channel: usize, v: i32) -> i32 {
        self.peak[channel] = self.peak[channel].max(v.abs());
        if self.muted >> channel & 1 != 0 { 0 } else { v }
    }
}

#[derive(Clone)]
pub struct Ym2610 {
    pub mixer: Mixer,
    /// Register file part A (00..FF).
    regs_a: Box<[u8; 256]>,
    /// Register file part B (00..FF).
    regs_b: Box<[u8; 256]>,
    /// Last address latched on port-A pair (0x4 = address, 0x5 = data).
    addr_a: u8,
    /// Last address latched on port-B pair (0x6 = address, 0x7 = data).
    addr_b: u8,
    /// Status register: bit 0 = TimerA, bit 1 = TimerB, bit 7 = busy.
    /// Bits 0/1 also gated by REG 0x29 mask (FM IRQ enables).
    status_a: u8,
    /// Remaining busy time after the last YM2610 data write, in Z80 cycles.
    busy_z80_cycles: u32,

    /// 6 ADPCM-A channels.
    adpcm_a: [AdpcmAChan; 6],
    /// 1 ADPCM-B channel (Delta-T).
    adpcm_b: DeltaTChan,
    /// SSG (3 channels).
    ssg: Ssg,

    /// IRQ line state (driven by Timer A/B + ADPCM-A end flags).
    pub irq_out: bool,
    /// Enable mask for IRQ (REG 0x29 / 0x1C bits).
    irq_enable: u8,
    /// Timer A reload value (10-bit, written via $24 high + $25 low 2 bits).
    timer_a_period: u32,
    /// Timer B reload value (8 bits).
    timer_b_period: u32,
    /// Timer A enable (bit 0 of $27 mode register).
    timer_a_enabled: bool,
    /// Timer B enable (bit 1).
    timer_b_enabled: bool,
    /// Timer A counter, in YM2610 output samples (1 sample = 144 master cycles).
    timer_a_count: i32,
    /// Timer B counter, in YM2610 output samples.
    timer_b_count: i32,
    /// ADPCM-A "arrived end" flags (one bit per channel).
    adpcm_a_end_flags: u8,
    /// Global ADPCM-A TL (master volume, 0..63, 0=loudest).
    adpcma_tl: u8,
    fm: Fm,

    // DEBUG diagnostics (counts of non-zero contributions per subsystem).
    pub dbg_fm_nz: u64,
    pub dbg_adpcma_nz: u64,
    pub dbg_adpcmb_nz: u64,
    pub dbg_ssg_nz: u64,
    pub dbg_adpcma_keyon: u64,
    pub dbg_adpcmb_keyon: u64,
    pub dbg_fm_keyon: u64,
    /// Per-channel key-on counters for ADPCM-A (6 channels) and FM (4 channels).
    pub dbg_adpcma_keyon_ch: [u64; 6],
    pub dbg_adpcma_nz_ch: [u64; 6],
    pub dbg_fm_keyon_ch: [u64; 4],
    pub dbg_fm_nz_ch: [u64; 4],
    pub dbg_timer_flag_set: u64,
    pub dbg_status_read_nonzero: u64,
    pub dbg_status_read_total: u64,

    /// Fractional sample counter (for ADPCM-A 18.5 kHz at ~55 kHz output).
    adpcm_a_frac: u32,

    /// Tick subdivider for SSG (master / 8 — we tick it once per output sample
    /// which is close enough for sound effects).

    /// V-ROM space 0 (ADPCM-A) and 1 (ADPCM-B). The bus owns these slices;
    /// we keep a pointer-equivalent via shared Vec slices set at boot.
    pub adpcm_a_rom: Vec<u8>,
    pub adpcm_b_rom: Vec<u8>,
}

impl std::fmt::Debug for Ym2610 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ym2610")
            .field("addr_a", &self.addr_a)
            .field("addr_b", &self.addr_b)
            .field("status_a", &self.status_a)
            .field("irq_out", &self.irq_out)
            .field("adpcm_a_rom_len", &self.adpcm_a_rom.len())
            .field("adpcm_b_rom_len", &self.adpcm_b_rom.len())
            .finish()
    }
}

impl Default for Ym2610 {
    fn default() -> Self { Self::new() }
}

impl Ym2610 {
    pub fn new() -> Self {
        Self {
            regs_a: Box::new([0; 256]),
            regs_b: Box::new([0; 256]),
            addr_a: 0, addr_b: 0, status_a: 0, busy_z80_cycles: 0,
            adpcm_a: [
                AdpcmAChan::new(), AdpcmAChan::new(), AdpcmAChan::new(),
                AdpcmAChan::new(), AdpcmAChan::new(), AdpcmAChan::new(),
            ],
            adpcm_b: DeltaTChan::new(),
            ssg: Ssg::new(),
            irq_out: false,
            irq_enable: 0,
            adpcm_a_end_flags: 0,
            adpcma_tl: 0,
            timer_a_period: 0,
            timer_b_period: 0,
            timer_a_enabled: false,
            timer_b_enabled: false,
            timer_a_count: 0,
            timer_b_count: 0,
            fm: Fm::new(),
            dbg_fm_nz: 0,
            dbg_adpcma_nz: 0,
            dbg_adpcmb_nz: 0,
            dbg_ssg_nz: 0,
            dbg_adpcma_keyon: 0,
            dbg_adpcmb_keyon: 0,
            dbg_fm_keyon: 0,
            dbg_adpcma_keyon_ch: [0; 6],
            dbg_adpcma_nz_ch: [0; 6],
            dbg_fm_keyon_ch: [0; 4],
            dbg_fm_nz_ch: [0; 4],
            dbg_timer_flag_set: 0,
            dbg_status_read_nonzero: 0,
            mixer: Mixer::default(),
            dbg_status_read_total: 0,
            adpcm_a_frac: 0,
            adpcm_a_rom: Vec::new(),
            adpcm_b_rom: Vec::new(),
        }
    }

    /// Hook V-ROM data into the chip, routing each ROM to the correct
    /// ADPCM address space based on its MAME filename.
    ///
    /// ## Naming convention (MAME hash/neogeo.xml)
    ///
    /// The Neo Geo YM2610 has **two independent 24-bit address spaces**:
    /// ADPCM-A (region "adpcma" in MAME) and
    /// ADPCM-B (region "adpcmb" in MAME).
    /// Cartridges label their V-ROMs so the loader can tell them apart:
    ///
    /// * `NNN-v1?.v1?` (e.g. `021-v11.v11`, `202-v11.v1`) → **ADPCM-A**
    /// * `NNN-v2?.v2?` (e.g. `021-v21.v21`, `202-v21.v2`) → **ADPCM-B**
    /// * `NNN-v.v` or a single unlabelled V-ROM              → shared blob
    ///   (a lot of early carts and Metal Slug's `201-v1..v4` fall into
    ///   this bucket — they only carry ADPCM-A data and no ADPCM-B channel)
    ///
    /// Getting the routing wrong is catastrophic: the ADPCM-B Delta-T decoder
    /// walks its accumulator based on the bytes it reads, and feeding it
    /// ADPCM-A data (which is a different encoding, not signed deltas) makes
    /// the accumulator saturate positive within a few samples — exactly the
    /// "pitido constante + DC offset" symptom we were tracking in JoyJoy Kid.
    ///
    /// MAME reference: `src/mame/neogeo/neogeo.cpp` (`m_ym->set_addrmap(0,
    /// adpcma_map); m_ym->set_addrmap(1, adpcmb_map)`).
    pub fn install_v_roms(&mut self, v_roms: &[(String, Vec<u8>)]) {
        if v_roms.is_empty() {
            return;
        }
        // Bucket the ROMs by their MAME naming convention.
        let mut a_bucket: Vec<&(String, Vec<u8>)> = Vec::new();
        let mut b_bucket: Vec<&(String, Vec<u8>)> = Vec::new();
        let mut unlabelled: Vec<&(String, Vec<u8>)> = Vec::new();
        for entry in v_roms {
            match classify_v_rom(&entry.0) {
                VRomKind::AdpcmA => a_bucket.push(entry),
                VRomKind::AdpcmB => b_bucket.push(entry),
                VRomKind::Shared => unlabelled.push(entry),
            }
        }

        let concat = |bucket: &[&(String, Vec<u8>)]| -> Vec<u8> {
            let mut out = Vec::with_capacity(bucket.iter().map(|(_, d)| d.len()).sum());
            for (_, d) in bucket { out.extend_from_slice(d); }
            out
        };

        if a_bucket.is_empty() && b_bucket.is_empty() {
            // No naming hints at all — behave like the previous loader and
            // alias the shared blob into both spaces.
            let blob = concat(&unlabelled);
            self.adpcm_a_rom = blob.clone();
            self.adpcm_b_rom = blob;
        } else {
            // Named A/B ROMs are authoritative. Any unlabelled leftovers
            // (rare, would indicate a malformed set) get appended to A —
            // matching what MAME does for combined regions.
            let mut a = concat(&a_bucket);
            a.extend_from_slice(&concat(&unlabelled));
            let b = concat(&b_bucket);

            // MAME `neogeo_base_state::init_audio()` (src/mame/snk/neogeo.cpp:1367-1369):
            //     if (ymdelta_size) install adpcm_b
            //     else if (ym_size)  install adpcm_a in the ADPCM-B space
            // — the ADPCM-B address space falls back to the ADPCM-A blob
            // when the cart doesn't ship a separate delta-T ROM. Without
            // this fallback a driver that key-ons ADPCM-B on a mslug-style
            // cart would read all-zeros and hang the Delta-T decoder.
            self.adpcm_a_rom = a.clone();
            self.adpcm_b_rom = if b.is_empty() { a } else { b };
        }

        log::info!(
            "YM2610: V-ROM installed — ADPCM-A {} bytes ({} files), ADPCM-B {} bytes ({} files, {})",
            self.adpcm_a_rom.len(), a_bucket.len() + unlabelled.len(),
            self.adpcm_b_rom.len(), b_bucket.len(),
            if b_bucket.is_empty() && !self.adpcm_b_rom.is_empty() { "aliased-from-A per MAME fallback" } else { "native" },
        );
    }

    /// Read from port 0..=3 (the I/O ports as the Z80 sees them).
    /// Port 0 = status register, ports 1/2/3 = misc/SSG status/ADPCM status.
    pub fn read_port(&mut self, port: u8) -> u8 {
        match port & 3 {
            0 => {
                self.dbg_status_read_total += 1;
                let status = self.status_with_busy();
                if status != 0 { self.dbg_status_read_nonzero += 1; }
                status
            }
            1 => {
                // SSG register data — returns last latched SSG reg value
                let reg = self.addr_a & 0x0F;
                if reg < 0x10 { self.regs_a[reg as usize] } else { 0 }
            }
            2 => self.adpcm_a_end_flags,
            3 => 0,
            _ => unreachable!(),
        }
    }

    /// Write to port 0..=3 — the Z80 view.
    /// Port 0 = address A, port 1 = data A, port 2 = address B, port 3 = data B.
    pub fn write_port(&mut self, port: u8, val: u8) {
        match port & 3 {
            0 => self.addr_a = val,
            1 => {
                self.write_reg_a(self.addr_a, val);
                self.busy_z80_cycles = YM2610_BUSY_Z80_CYCLES;
            }
            2 => self.addr_b = val,
            3 => {
                self.write_reg_b(self.addr_b, val);
                self.busy_z80_cycles = YM2610_BUSY_Z80_CYCLES;
            }
            _ => unreachable!(),
        }
    }

    #[inline]
    fn status_with_busy(&self) -> u8 {
        if self.busy_z80_cycles != 0 {
            self.status_a | 0x80
        } else {
            self.status_a
        }
    }

    /// Advance the YM2610 host-visible busy timer by Z80 cycles.
    pub fn elapse_z80_cycles(&mut self, cycles: u32) {
        self.busy_z80_cycles = self.busy_z80_cycles.saturating_sub(cycles);
    }

    // -----------------------------------------------------------------
    //  YM2610 register decoder
    // -----------------------------------------------------------------
    //  Port A  ($04 addr / $05 data):
    //    $00..$0F  SSG
    //    $10..$1C  ADPCM-B (Delta-T)
    //      $10: control 1   $11: control 2  (pan/AD-DA mode)
    //      $12: start L     $13: start H
    //      $14: stop  L     $15: stop  H
    //      $19: delta L     $1A: delta H
    //      $1B: volume      $1C: flag-control / IRQ mask
    //    $20..$2F  OPN mode / timers / FM key
    //      $24/$25: timer-A hi/lo   $26: timer-B    $27: mode
    //      $28:    FM key on/off (slot mask in high nibble, channel in low)
    //      $2D/$2E/$2F: prescaler
    //    $30..$FF  FM ch.1/2 operator regs (DT/MUL, TL, KS/AR, AM/DR, SR, SL/RR, etc.)
    //  Port B  ($06 addr / $07 data):
    //    $00..$2F  ADPCM-A control:
    //      $00: control (b7=dump/off  b5..0=channel mask)
    //      $01: master TL (b5..0 inverted)
    //      $08..$0D: per-channel pan(7..6) + IL(4..0 inverted)
    //      $10..$15: start L    $18..$1D: start H
    //      $20..$25: end   L    $28..$2D: end   H
    //    $30..$FF  FM ch.3/4 operator regs
    fn write_reg_a(&mut self, addr: u8, val: u8) {
        self.regs_a[addr as usize] = val;
        match addr {
            // SSG
            0x00..=0x0F => self.ssg.write_reg(addr, val),
            // ADPCM-B / Delta-T
            0x10 => {
                if val & 0x01 != 0 { self.adpcm_b.key_off(); }
                if val & 0x80 != 0 {
                    self.adpcm_b.looped = val & 0x10 != 0;
                    self.adpcm_b.key_on();
                    self.dbg_adpcmb_keyon += 1;
                }
            }
            0x11 => self.adpcm_b.pan = val & 0xC0,
            0x12 | 0x13 => {
                let lo = self.regs_a[0x12] as u32;
                let hi = self.regs_a[0x13] as u32;
                self.adpcm_b.start = ((hi << 8) | lo) << 8;
            }
            0x14 | 0x15 => {
                let lo = self.regs_a[0x14] as u32;
                let hi = self.regs_a[0x15] as u32;
                self.adpcm_b.end = (((hi << 8) | lo) << 8) | 0xFF;
            }
            0x19 | 0x1A => {
                self.adpcm_b.delta = (self.regs_a[0x19] as u16) | ((self.regs_a[0x1A] as u16) << 8);
            }
            0x1B => self.adpcm_b.volume = val,
            0x1C => {} // flag mask — ignore
            0x22 => self.fm.write(0x22, val),

            // Timer A: $24 = bits 9..2, $25 = bits 1..0
            0x24 | 0x25 => {
                self.timer_a_period = ((self.regs_a[0x24] as u32) << 2)
                                    | ((self.regs_a[0x25] as u32) & 0x03);
            }
            // Timer B (8 bits)
            0x26 => { self.timer_b_period = self.regs_a[0x26] as u32; }
            0x27 => {
                // bit 0 = Load TA, 1 = Load TB, 2 = Enable TA IRQ, 3 = Enable TB IRQ,
                // bit 4 = Reset TA flag, 5 = Reset TB flag.
                //
                // ymfm: the Load bit is edge-triggered — the counter
                // is (re)loaded only on the 0→1 transition, not while the
                // driver holds the bit high. Otherwise every subsequent write
                // to $27 (e.g. flag-reset writes) would restart the timer.
                // We compare against the previously-latched value in regs_a.
                // Note: `regs_a[0x27]` was just overwritten to `val` at the
                // top of `write_reg_a`, so we mirror the state via the
                // enabled flags (which reflect the last effective load).
                let prev_ta_enabled = self.timer_a_enabled;
                let prev_tb_enabled = self.timer_b_enabled;
                if val & 0x10 != 0 { self.status_a &= !0x01; }
                if val & 0x20 != 0 { self.status_a &= !0x02; }
                let load_ta = val & 0x01 != 0;
                let load_tb = val & 0x02 != 0;
                if load_ta && !prev_ta_enabled {
                    self.timer_a_count = (1024 - self.timer_a_period as i32).max(1);
                }
                self.timer_a_enabled = load_ta;
                if load_tb && !prev_tb_enabled {
                    self.timer_b_count = ((256 - self.timer_b_period as i32) * 16).max(1);
                }
                self.timer_b_enabled = load_tb;
                self.irq_enable = val & 0x0C;
                self.fm.write(0x27, val);
            }
            0x28 => {
                if let Some(c) = Fm::key_channel(val).filter(|_| val & 0xF0 != 0) {
                    self.dbg_fm_keyon += 1;
                    self.dbg_fm_keyon_ch[c] += 1;
                }
                self.fm.write(0x28, val);
            }
            0x2D | 0x2E | 0x2F => {}
            // FM operator registers (channels 1 & 2 — bank 0)
            0x30..=0xFF => self.fm.write(usize::from(addr), val),
            _ => {}
        }
    }

    fn write_reg_b(&mut self, addr: u8, val: u8) {
        self.regs_b[addr as usize] = val;
        // ADPCM-A registers ($00..$2F)
        if addr < 0x30 {
            self.write_adpcm_a(addr, val);
            return;
        }
        // FM operator registers (channels 3 & 4 — bank 1)
        self.fm.write(0x100 | usize::from(addr), val);
    }

    fn write_adpcm_a(&mut self, addr: u8, val: u8) {
        match addr {
            0x00 => {
                // YM2610 ADPCM-A control. bit 7 = dump (key off when set),
                // bits 5..0 = per-channel key-on mask.
                // Reference: ymfm `adpcm_a_engine::write` + Yamaha datasheet.
                if val & 0x80 != 0 {
                    for ch in 0..6 {
                        if val & (1 << ch) != 0 { self.adpcm_a[ch].key_off(); }
                    }
                } else {
                    for ch in 0..6 {
                        if val & (1 << ch) != 0 {
                            self.adpcm_a[ch].key_on();
                            self.dbg_adpcma_keyon += 1;
                            self.dbg_adpcma_keyon_ch[ch] += 1;
                        }
                    }
                }
            }
            0x01 => {
                // ADPCM-A master Total Level (TL), stored inverted: 0 = loudest,
                // 63 = silent.
                self.adpcma_tl = (val & 0x3F) ^ 0x3F;
                // A master-TL change requires recomputing every channel's
                // cached `adpcm_out` so silent ticks don't keep emitting the
                // previous (louder) value.
                let tl = self.adpcma_tl;
                for ch in 0..6 { self.adpcm_a[ch].refresh_volume(tl); }
            }
            0x08..=0x0D => {
                // Per-channel: IL (bits 0..=4) + pan-L (bit 7) + pan-R (bit 6).
                // IL is also stored inverted (0 = loudest, 31 = silent).
                let ch = (addr - 0x08) as usize;
                self.adpcm_a[ch].il = (val & 0x1F) ^ 0x1F;
                self.adpcm_a[ch].pan = val & 0xC0;
                let tl = self.adpcma_tl;
                self.adpcm_a[ch].refresh_volume(tl);
            }
            0x10..=0x15 => {
                let ch = (addr - 0x10) as usize;
                let lo = val as u32;
                let hi = self.regs_b[(0x18 + ch) as usize] as u32;
                self.adpcm_a[ch].start = ((hi << 8) | lo) << 8;
            }
            0x18..=0x1D => {
                let ch = (addr - 0x18) as usize;
                let lo = self.regs_b[(0x10 + ch) as usize] as u32;
                let hi = val as u32;
                self.adpcm_a[ch].start = ((hi << 8) | lo) << 8;
            }
            0x20..=0x25 => {
                let ch = (addr - 0x20) as usize;
                let lo = val as u32;
                let hi = self.regs_b[(0x28 + ch) as usize] as u32;
                self.adpcm_a[ch].end = (((hi << 8) | lo) << 8) | 0xFF;
            }
            0x28..=0x2D => {
                let ch = (addr - 0x28) as usize;
                let lo = self.regs_b[(0x20 + ch) as usize] as u32;
                let hi = val as u32;
                self.adpcm_a[ch].end = (((hi << 8) | lo) << 8) | 0xFF;
            }
            _ => {}
        }
    }

    /// Advance Timer A/B by one output sample.  Returns true if a new IRQ
    /// edge was generated this sample.
    fn tick_timers(&mut self) -> bool {
        let mut new_irq = false;
        if self.timer_a_enabled {
            self.timer_a_count -= 1;
            if self.timer_a_count <= 0 {
                self.fm.timer_a();
                self.timer_a_count += (1024 - self.timer_a_period as i32).max(1);
                if self.irq_enable & 0x04 != 0 && (self.status_a & 0x01) == 0 {
                    self.status_a |= 0x01;
                    new_irq = true;
                }
            }
        }
        if self.timer_b_enabled {
            self.timer_b_count -= 1;
            if self.timer_b_count <= 0 {
                self.timer_b_count += ((256 - self.timer_b_period as i32) * 16).max(1);
                if self.irq_enable & 0x08 != 0 && (self.status_a & 0x02) == 0 {
                    self.status_a |= 0x02;
                    new_irq = true;
                }
            }
        }
        if new_irq { self.irq_out = true; self.dbg_timer_flag_set += 1; }
        new_irq
    }

    /// Generate one stereo sample at ~55,555 Hz native rate.
    /// Returns `(left, right)` as i16.
    ///
    /// Mixing follows MAME's `neogeo_stereo` machine config
    /// (`src/mame/snk/neogeo.cpp`, route gains `add_route`):
    ///
    /// ```text
    /// m_ym->add_route(0, "speaker", 0.84, 0);   // SSG  -> L
    /// m_ym->add_route(0, "speaker", 0.84, 1);   // SSG  -> R
    /// m_ym->add_route(1, "speaker", 0.98, 0);   // FM/ADPCM L
    /// m_ym->add_route(2, "speaker", 0.98, 1);   // FM/ADPCM R
    /// ```
    ///
    /// We keep all stages in i32 and apply the gains as exact integer ratios
    /// (`*84/100` and `*98/100`) on the final stereo sum, then clamp to i16.
    pub fn step_one_sample(&mut self) -> (i16, i16) {
        let _ = self.tick_timers();

        // ADPCM-A clocking. Native rate is master/432 ≈ 18.518 kHz, host
        // mixes at master/144 ≈ 55.555 kHz, so the nibble advance ratio is
        // exactly 3.
        self.adpcm_a_frac = self.adpcm_a_frac.wrapping_add(1);
        let advance_a = self.adpcm_a_frac >= 3;
        if advance_a { self.adpcm_a_frac = 0; }

        // ADPCM-A mixing. Each
        // channel holds a cached `adpcm_out = (acc * vol_mul) >> vol_shift
        // & ~3` that is refreshed *only* when a nibble is decoded or the
        // driver writes to TL/IL/PAN registers (see `refresh_volume`).
        // Between nibble events the chip's analog output stays at this
        // value (track-and-hold).
        let mut fm_left: i32  = 0;
        let mut fm_right: i32 = 0;

        for ch_idx in 0..6 {
            let was_on = self.adpcm_a[ch_idx].on;
            if advance_a {
                self.adpcm_a[ch_idx].step_nibble(&self.adpcm_a_rom);
            }
            let scaled = self.adpcm_a[ch_idx].adpcm_out;
            let pan = self.adpcm_a[ch_idx].pan;
            let heard = self.mixer.pass(ADPCM_A_FIRST + ch_idx, scaled);
            // bit 7 = pan left, bit 6 = pan right (ymfm convention).
            if pan & 0x80 != 0 { fm_left  += heard; }
            if pan & 0x40 != 0 { fm_right += heard; }
            if scaled != 0 {
                self.dbg_adpcma_nz += 1;
                self.dbg_adpcma_nz_ch[ch_idx] += 1;
            }
            if was_on && !self.adpcm_a[ch_idx].on {
                self.adpcm_a_end_flags |= 1 << ch_idx;
            }
        }

        // ADPCM-B (Delta-T). ymfm mixes with `(sample * volume) >> 9`
        // (`>> 8` for volume, `>> 1` for the YM2610's rshift=1).
        let b = self.adpcm_b.step_one(&self.adpcm_b_rom);
        let bv = self.adpcm_b.volume as i32;
        let b_scaled = (b * bv) >> 9;
        let heard = self.mixer.pass(ADPCM_B_AT, b_scaled);
        if self.adpcm_b.pan & 0x80 != 0 { fm_left  += heard; }
        if self.adpcm_b.pan & 0x40 != 0 { fm_right += heard; }
        if b_scaled != 0 { self.dbg_adpcmb_nz += 1; }

        let (fm_l, fm_r, per_ch) = self.fm.sample(&mut self.mixer);
        fm_left  += fm_l;
        fm_right += fm_r;
        if fm_l != 0 || fm_r != 0 { self.dbg_fm_nz += 1; }
        for c in 0..4 {
            if per_ch[c] != 0 { self.dbg_fm_nz_ch[c] += 1; }
        }

        // SSG: mono (Neo Geo wires the SSG analog output to both speakers
        // through the YM3016 mixer). The raw SSG output is on roughly the
        // same scale as the FM mix; we keep it as-is and only apply route
        // gain 0.84 below.
        let ssg = self.ssg.mix(&mut self.mixer);
        if ssg != 0 { self.dbg_ssg_nz += 1; }

        // Apply MAME `add_route` gains (0.84 for SSG, 0.98 for FM/ADPCM)
        // as exact integer ratios to keep the arithmetic in i64 to avoid
        // overflow before the final clamp.
        let left_i64  = (fm_left  as i64) * 98 / 100 + (ssg as i64) * 84 / 100;
        let right_i64 = (fm_right as i64) * 98 / 100 + (ssg as i64) * 84 / 100;

        let l = left_i64.clamp(-32768, 32767) as i16;
        let r = right_i64.clamp(-32768, 32767) as i16;
        (l, r)
    }

    /// Read status register (busy + timer overflows + IRQ).
    pub fn read_status(&self) -> u8 {
        self.status_with_busy()
    }

    /// Render `n` stereo samples. Helper used when the host wants a
    /// fixed buffer rather than per-sample iteration.
    pub fn render(&mut self, out_l: &mut [i16], out_r: &mut [i16]) {
        let n = out_l.len().min(out_r.len());
        for i in 0..n {
            let (l, r) = self.step_one_sample();
            out_l[i] = l;
            out_r[i] = r;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adpcma_register_pairs_map_start_and_end_per_channel() {
        let mut ym = Ym2610::new();

        // Channel 4 start = 0x123400, end = 0x5678FF.
        ym.write_reg_b(0x14, 0x34);
        ym.write_reg_b(0x1C, 0x12);
        ym.write_reg_b(0x24, 0x78);
        ym.write_reg_b(0x2C, 0x56);

        assert_eq!(ym.adpcm_a[4].start, 0x123400);
        assert_eq!(ym.adpcm_a[4].end, 0x5678FF);
    }

    #[test]
    fn adpcma_keyon_after_typical_setup_produces_audio() {
        // Real Neo Geo drivers do: write IL/pan ($08..$0D), then key-on.
        // Verify the full pipeline produces non-zero stereo output.
        let mut ym = Ym2610::new();
        ym.adpcm_a_rom = vec![0x4Cu8; 0x1000];
        ym.write_reg_b(0x10, 0x00); ym.write_reg_b(0x18, 0x00);
        ym.write_reg_b(0x20, 0x0F); ym.write_reg_b(0x28, 0x00);
        // Loudest: $01 master TL register field = $3F (XORed gives 0).
        ym.write_reg_b(0x01, 0x3F);
        // $08 per-channel: bits 4..0 = IL ($1F = loudest after XOR), pan = both.
        ym.write_reg_b(0x08, 0xDF);
        ym.write_reg_b(0x00, 0x01);
        assert!(ym.adpcm_a[0].on);
        let mut total_nz = 0;
        let mut peak = 0i32;
        let mut vol_dump = (0,0,0);
        for i in 0..512 {
            let (l, r) = ym.step_one_sample();
            if l != 0 || r != 0 { total_nz += 1; }
            let pk = (l as i32).abs().max((r as i32).abs());
            if pk > peak { peak = pk; }
            if i == 100 {
                let il = ym.adpcm_a[0].il as i32;
                let tl = ym.adpcma_tl as i32;
                vol_dump = (il, tl, (il ^ 0x1F) + (tl ^ 0x3F));
            }
        }
        assert!(total_nz > 0,
            "ADPCM-A key-on must produce audio (got 0 nz, peak={peak}, il/tl/vol={:?})", vol_dump);
    }

    #[test]
    fn adpcma_pan_bit7_routes_to_left_channel() {
        let mut ym = Ym2610::new();
        ym.adpcm_a_rom = vec![0x4Cu8; 0x1000];
        ym.write_reg_b(0x10, 0x00); ym.write_reg_b(0x18, 0x00);
        ym.write_reg_b(0x20, 0x0F); ym.write_reg_b(0x28, 0x00);
        ym.write_reg_b(0x01, 0x3F);  // master TL loudest
        ym.write_reg_b(0x08, 0x9F);  // pan=LEFT only ($80) + IL=$1F (loudest)
        ym.write_reg_b(0x00, 0x01);
        let mut l_nz = 0; let mut r_nz = 0;
        for _ in 0..512 {
            let (l, r) = ym.step_one_sample();
            if l != 0 { l_nz += 1; }
            if r != 0 { r_nz += 1; }
        }
        assert!(l_nz > 0, "pan=$80 should produce LEFT audio (got {l_nz})");
        assert_eq!(r_nz, 0, "pan=$80 must be silent on RIGHT (got {r_nz})");
    }

    #[test]
    fn adpcma_pan_bit6_routes_to_right_channel() {
        let mut ym = Ym2610::new();
        ym.adpcm_a_rom = vec![0x4Cu8; 0x1000];
        ym.write_reg_b(0x10, 0x00); ym.write_reg_b(0x18, 0x00);
        ym.write_reg_b(0x20, 0x0F); ym.write_reg_b(0x28, 0x00);
        ym.write_reg_b(0x01, 0x3F);
        ym.write_reg_b(0x08, 0x5F);  // pan=RIGHT only ($40) + IL=$1F (loudest)
        ym.write_reg_b(0x00, 0x01);
        let mut l_nz = 0; let mut r_nz = 0;
        for _ in 0..512 {
            let (l, r) = ym.step_one_sample();
            if l != 0 { l_nz += 1; }
            if r != 0 { r_nz += 1; }
        }
        assert!(r_nz > 0, "pan=$40 should produce RIGHT audio (got {r_nz})");
        assert_eq!(l_nz, 0, "pan=$40 must be silent on LEFT (got {l_nz})");
    }

    #[test]
    fn adpcma_table_matches_formula() {
        let steps_ref: [i32; 49] = [
             16,  17,   19,   21,   23,   25,   28,
             31,  34,   37,   41,   45,   50,   55,
             60,  66,   73,   80,   88,   97,  107,
            118, 130,  143,  157,  173,  190,  209,
            230, 253,  279,  307,  337,  371,  408,
            449, 494,  544,  598,  658,  724,  796,
            876, 963, 1060, 1166, 1282, 1411, 1552,
        ];
        assert_eq!(ADPCMA_STEPS, steps_ref, "ADPCMA_STEPS divergent");
        for step in 0..49usize {
            for nib in 0..16usize {
                let mag = (2 * (nib as i32 & 0x7) + 1) * steps_ref[step] / 8;
                let expected = if nib & 0x08 != 0 { -mag } else { mag };
                assert_eq!(JEDI_TABLE[step * 16 + nib], expected,
                    "JEDI mismatch step={step} nib={nib}");
            }
        }
    }

    #[test]
    fn adpcma_step_inc_matches_ymfm() {
        // ymfm has {-1,-1,-1,-1,2,5,7,9}; here it is pre-multiplied by 16 so that the index is `step + nib` without
        // multiplying on each nibble.
        let expected: [i32; 8] = [-16, -16, -16, -16, 32, 80, 112, 144];
        assert_eq!(ADPCMA_STEP_INC, expected);
    }

    #[test]
    fn adpcma_volume_table_matches_formula() {
        // ymfm: vol = adpcmTL + IL; if vol>=63 silent; else
        //       mul = 15 - (vol & 7), shift = 4 + 1 + (vol >> 3),
        //       out = ((int16_t(acc << 4) * mul) >> shift) & ~3.
        let mut ch = AdpcmAChan::new();
        ch.on = true;
        ch.acc = 0x100;
        for tl in 0u8..64 {
            for il in 0u8..32 {
                ch.il = il;
                ch.refresh_volume(tl);
                let vol = il as i32 + tl as i32;
                let (exp_mul, exp_shift) = if vol >= 63 {
                    (0, 0)
                } else {
                    (15 - (vol & 7), 5 + (vol >> 3))
                };
                assert_eq!(ch.vol_mul, exp_mul,
                    "vol_mul mismatch TL={tl} IL={il}");
                assert_eq!(ch.vol_shift, exp_shift,
                    "vol_shift mismatch TL={tl} IL={il}");
                let exp_out = if exp_mul == 0 { 0 } else {
                    let ext = ((ch.acc as i16 as i32) << 4) as i32;
                    ((ext * exp_mul) >> exp_shift) & !3
                };
                assert_eq!(ch.adpcm_out, exp_out,
                    "adpcm_out cache mismatch TL={tl} IL={il}");
            }
        }
    }

    #[test]
    fn adpcma_tl_write_refreshes_all_channels() {
        // If the driver lowers the master TL in the middle of a note, the six
        // active channels must attenuate at once.
        let mut ym = Ym2610::new();
        ym.adpcm_a_rom = vec![0x4Cu8; 0x1000];
        ym.write_reg_b(0x10, 0x00); ym.write_reg_b(0x18, 0x00);
        ym.write_reg_b(0x20, 0x0F); ym.write_reg_b(0x28, 0x00);
        ym.write_reg_b(0x01, 0x3F);   // master TL loudest -> stored 0
        ym.write_reg_b(0x08, 0xDF);   // ch0 IL loudest, pan=both
        ym.write_reg_b(0x00, 0x01);   // key-on ch0
        for _ in 0..32 { ym.step_one_sample(); }
        // After the key-on, vol_mul must be != 0 on ch0.
        let mul_loud = ym.adpcm_a[0].vol_mul;
        assert!(mul_loud > 0, "ch0 vol_mul should be non-zero after loud key-on");
        // TL raised to maximum silence (val=0x00 -> stored 0x3F).
        ym.write_reg_b(0x01, 0x00);
        // Master TL=0x3F + IL=0x1F=31 -> vol=94 >=63 -> mul=0, shift=0.
        assert_eq!(ym.adpcm_a[0].vol_mul, 0,
            "TL write must zero vol_mul (silent)");
        assert_eq!(ym.adpcm_a[0].vol_shift, 0,
            "TL write must zero vol_shift (silent)");
        assert_eq!(ym.adpcm_a[0].adpcm_out, 0,
            "cached adpcm_out must be 0 after silence write");
    }

    #[test]
    fn adpcmb_defaults_to_raw_non_interpolated_output() {
        let mut dt = DeltaTChan::new();
        dt.on = true;
        dt.interpolate = false;
        dt.acc = 1234;
        dt.prev_acc = -4321;
        dt.now_step = 0x8000;
        dt.delta = 0;
        assert_eq!(dt.step_one(&[]), 1234,
            "chip-accurate Delta-T mode must return raw current sample");
    }

    #[test]
    fn adpcmb_optional_interpolation_matches_formula() {
        let mut dt = DeltaTChan::new();
        dt.on = true;
        dt.interpolate = true;
        dt.acc = 1000;
        dt.prev_acc = -1000;
        dt.now_step = 0x8000;
        dt.delta = 0;
        assert_eq!(dt.step_one(&[]), 0,
            "midpoint interpolation must average prev/current samples");
    }

    #[test]
    fn adpcmb_nibble_cursor_wraps_to_25_bits() {
        let mut dt = DeltaTChan::new();
        dt.on = true;
        dt.interpolate = false;
        dt.delta = 1;
        dt.now_step = 0xFFFF;
        dt.end = 0xFF_FFFE;      // ensure EOS does not stop playback first
        dt.addr_nib = DELTAT_ADDR_MASK - 1;
        dt.curnibble = 1;        // consume low nibble so the byte cursor advances
        let _ = dt.step_one(&[]);
        assert_eq!(dt.addr_nib, 0,
            "Delta-T nibble cursor must wrap to 25 bits like MAME");
    }

    // -- SSG clock accuracy audit (v34): the high-pitched coin beep bug --

    #[test]
    fn ssg_step_clock_matches_prescaler_chain() {
        // NeoGeo YM2610 clock = master/3 = 24_000_000/3 = 8_000_000.
        // External SSG clock = 8_000_000 * 2 / 8 = 2_000_000.
        // Internal step clock (chip clock / 8):
        //   2_000_000 / 8 = 250_000 Hz.
        const NEOGEO_YM2610_CLOCK: u32 = 24_000_000 / 3;
        const SSG_PRES: u32 = 4 * 2;
        let ssg_external = NEOGEO_YM2610_CLOCK * 2 / SSG_PRES;
        let ssg_internal = ssg_external / 8;
        assert_eq!(ssg_external, 2_000_000, "SSG external clock must be 2 MHz");
        assert_eq!(ssg_internal, SSG_STEP_CLOCK_HZ,
            "SSG internal step clock must be 250 kHz");
    }

    #[test]
    fn ssg_ticks_per_sample_yields_canonical_tone_frequency() {
        // The AY tone freq formula is `clock_step / (2 * period)`. The host
        // mixer runs at `master/144 = ~55_555 Hz` and on every host sample
        // we advance the SSG by `SSG_TICKS_PER_SAMPLE_Q16 >> 16` ticks (plus
        // a Q16 fractional accumulator). Equivalent ticks/sec = host_rate *
        // (Q16 / 65536). We require ticks/sec == SSG_STEP_CLOCK_HZ (= 250000).
        let ticks_per_sample_f = SSG_TICKS_PER_SAMPLE_Q16 as f64 / 65536.0;
        let host_rate = HOST_SAMPLE_RATE_HZ as f64;
        let effective_ssg_hz = host_rate * ticks_per_sample_f;
        // 55_555 * 4.5 = 249_997.5 ≈ 250_000 (chip-accurate within 0.01 %).
        let err = (effective_ssg_hz - SSG_STEP_CLOCK_HZ as f64).abs();
        assert!(err < 50.0,
            "effective SSG clock {} Hz differs from chip's {} by {} Hz \
             (must be <50 Hz)", effective_ssg_hz, SSG_STEP_CLOCK_HZ, err);
    }



    // -- Timer A/B (mode register $27) --

    #[test]
    fn timer_a_period_matches_formula() {
        // TAC = (1024 - TA).
        let mut ym = Ym2610::new();
        // TA = $024<<2 | $025[1..0]; pick TA = 1.
        ym.write_reg_a(0x24, 0);
        ym.write_reg_a(0x25, 1);
        // Load TA via $27 bit 0.
        ym.write_reg_a(0x27, 0x01);
        assert_eq!(ym.timer_a_count, 1024 - 1,
            "timer A count must equal 1024 - TA after load");
    }

    #[test]
    fn timer_b_period_matches_formula() {
        // TBC = (256 - TB) << 4.
        let mut ym = Ym2610::new();
        ym.write_reg_a(0x26, 5);
        ym.write_reg_a(0x27, 0x02);   // Load TB via $27 bit 1.
        assert_eq!(ym.timer_b_count, (256 - 5) * 16,
            "timer B count must equal (256 - TB) << 4 after load");
    }

    #[test]
    fn timer_irq_flag_resets_on_mode_bit4_bit5() {
        let mut ym = Ym2610::new();
        ym.status_a = 0x03;            // simulate Timer A + B overflow latched.
        ym.write_reg_a(0x27, 0x10);    // reset TA flag
        assert_eq!(ym.status_a & 0x01, 0, "bit 4 of $27 must clear Timer A flag");
        assert_eq!(ym.status_a & 0x02, 0x02, "Timer B flag must remain set");
        ym.write_reg_a(0x27, 0x20);    // reset TB flag
        assert_eq!(ym.status_a & 0x02, 0, "bit 5 of $27 must clear Timer B flag");
    }

    /// Muting the three SSG channels leaves silence, their level is still
    /// measured and the chip stays the same.
    #[test]
    fn muted_channels_keep_running() {
        let mut a = Ym2610::new();
        for (reg, v) in [(0x07, 0x3E), (0x08, 0x0F), (0x00, 0x1C), (0x01, 0x01)] {
            a.ssg.write_reg(reg, v);
        }
        let mut b = a.clone();
        b.mixer.muted = 0b111;
        let mut heard = 0;
        for _ in 0..5000 {
            heard = heard.max(a.step_one_sample().0);
            assert_eq!(b.step_one_sample(), (0, 0));
        }
        assert!(heard > 0 && a.mixer.peak[0] > 0);
        assert_eq!(a.mixer.peak, b.mixer.peak);
        assert_eq!((a.ssg.tone_count, a.ssg.tone_state), (b.ssg.tone_count, b.ssg.tone_state));
    }

    #[test]
    fn step_one_sample_returns_silence_on_reset_chip() {
        // Fresh chip with no key-ons should produce dead silence on both lanes
        // for the first second of audio (=55_555 samples).
        let mut ym = Ym2610::new();
        let mut left_nz = 0u32;
        let mut right_nz = 0u32;
        for _ in 0..HOST_SAMPLE_RATE_HZ {
            let (l, r) = ym.step_one_sample();
            if l != 0 { left_nz += 1; }
            if r != 0 { right_nz += 1; }
        }
        assert_eq!(left_nz, 0, "reset chip must be silent on left channel");
        assert_eq!(right_nz, 0, "reset chip must be silent on right channel");
    }

    #[test]
    fn ssg_concert_a_period_produces_440hz_range() {
        // Reality check: programming a tone to play A4 (440 Hz) should give
        // a period close to canonical AY value.
        //   period_canonical = 125_000 / 440 ≈ 284 (0x11C)
        // After our v34 fix the SSG sample loop should emit ≈440 Hz when
        // we program period=284. Without the fix it would be ~1.76 kHz.
        let mut ssg = Ssg::new();
        ssg.write_reg(0x07, 0b00111110);   // mixer: tone A on, others off
        ssg.write_reg(0x08, 0x0F);         // ch A vol = max fixed
        ssg.write_reg(0x00, 0x1C);         // tone A period low byte
        ssg.write_reg(0x01, 0x01);         // tone A period high (0x011C = 284)
        // Count rising edges of channel A over exactly 1 second of host
        // samples (HOST_SAMPLE_RATE_HZ samples).
        let mut last = 0u8;
        let mut edges = 0u32;
        for _ in 0..HOST_SAMPLE_RATE_HZ {
            let _ = ssg.step_one();
            let cur = ssg.tone_state[0];
            if cur == 1 && last == 0 { edges += 1; }
            last = cur;
        }
        // Expected 440 ± 5 Hz (tolerance for the 0.01% Q16 rounding).
        assert!(edges >= 430 && edges <= 450,
            "SSG A4 (period=284) should emit ~440 rising edges/sec, got {edges} \
             — if value is ~1760 the prescaler/clock fix regressed");
    }

    #[test]
    fn busy_flag_stays_high_for_96_z80_cycles_after_data_write() {
        let mut ym = Ym2610::new();
        ym.write_port(0, 0x22);
        ym.write_port(1, 0x08);
        assert_eq!(ym.read_status() & 0x80, 0x80, "busy must raise immediately after data write");
        ym.elapse_z80_cycles(YM2610_BUSY_Z80_CYCLES - 1);
        assert_eq!(ym.read_status() & 0x80, 0x80, "busy must remain asserted before the final cycle");
        ym.elapse_z80_cycles(1);
        assert_eq!(ym.read_status() & 0x80, 0x00, "busy must clear after 96 Z80 cycles");
    }
}

#[cfg(test)]
mod adpcm_a_volume_tests {
    use super::AdpcmAChan;

    /// Regression test for the mslug2 intro bug: `refresh_volume` must
    /// sign-extend the 12-bit accumulator identically to ymfm's
    /// `int16_t(m_accumulator << 4)` sequence in
    /// `src/devices/sound/ymfm/src/ymfm_adpcm.cpp:239`.
    ///
    /// Before the v42 fix an accumulator value with bit-11 set (i.e. a negative
    /// 12-bit two's-complement number) came out of `refresh_volume` as a large
    /// POSITIVE sample, doubling the peak and desynchronising the
    /// track-and-hold path used by `step_nibble`. The result was the "sampled
    /// voice twice as loud as in MAME" symptom in the Metal Slug 2 intro.
    #[test]
    fn refresh_volume_sign_extends_12bit_accumulator() {
        let mut ch = AdpcmAChan::new();
        ch.on = true;
        ch.il = 0;
        ch.refresh_volume(0);

        // Case A: acc = 0x100 -> positive sample stays positive.
        ch.acc = 0x100;
        ch.refresh_volume(0);
        let pos = ch.adpcm_out;
        assert!(pos > 0, "positive 12-bit sample should stay positive, got {pos}");

        // Case B: acc = 0x800 -> bit-11 set, must sign-extend to negative.
        ch.acc = 0x800;
        ch.refresh_volume(0);
        let neg = ch.adpcm_out;
        assert!(neg < 0, "negative 12-bit sample must sign-extend, got {neg}");

        // Case C: magnitude of -2048 must exceed magnitude of +256 by ~8x.
        assert!(
            neg.unsigned_abs() >= pos.unsigned_abs() * 4,
            "expected |neg|>>|pos| but neg={neg} pos={pos}",
        );
    }

    /// `refresh_volume` and `step_nibble`'s track-and-hold cache MUST match
    /// bit-for-bit for the same (acc, vol). Otherwise a mid-stream register
    /// write introduces an audible discontinuity in the DAC output.
    #[test]
    fn refresh_volume_matches_track_and_hold() {
        let mut ch = AdpcmAChan::new();
        ch.on = true; ch.il = 0;
        ch.refresh_volume(0);
        for acc in [0i32, 0x001, 0x100, 0x7FF, 0x800, 0xC00, 0xFFF] {
            ch.acc = acc;
            let expected = {
                let ext = (((acc & 0xFFF) as u16) << 4) as i16 as i32;
                ((ext * ch.vol_mul) >> ch.vol_shift) & !3
            };
            ch.refresh_volume(0);
            assert_eq!(
                ch.adpcm_out, expected,
                "acc=0x{acc:03X}: refresh_volume={} vs manual={}",
                ch.adpcm_out, expected,
            );
        }
    }
}

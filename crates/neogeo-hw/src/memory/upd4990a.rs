//! NEC uPD4990A real-time clock / calendar emulation.
//!
//! Follows MAME's `upd1990a.cpp`, Copyright (c) Curt Coder, hap, BSD-3-Clause
//! (`licenses/BSD-3-Clause.txt`).
//!
//! The Neo Geo BIOS uses this chip to source the current date/time for the
//! title-screen display. The official BIOSes (`asia-s3.rom`,
//! `japan-j3.bin`) refuse to boot the cartridge if they cannot complete the
//! "time read" handshake, displaying "CALENDAR ERROR" instead.
//!
//! Interface (write at `$380028..$38002F`, byte LSB):
//!   bit 0 — DATA_IN  (shift register input)
//!   bit 1 — CLK      (shifts on rising edge)
//!   bit 2 — STB      (latches command on rising edge)
//!
//! Read (via `$380001` STATUS_B port):
//!   bit 6 — TP       (1 Hz "test pulse" / programmable rate)
//!   bit 7 — DATA_OUT (LSB of shift register in shift mode,
//!                     or 1 Hz pulse in pulse mode)

/// 68K cycles per second. NEOGEO_MASTER_CLOCK = 24 MHz, 68K = master/2.
pub const CYCLES_PER_SECOND: u64 = 12_000_000;

/// uPD4990A is driven by a 32.768 kHz XTAL. Used to derive the TP /
/// data_out divisors via the same ratios MAME uses
/// (clock/512 → 64 Hz toggle = 32 Hz pulse, etc.).
pub const XTAL_HZ: u64 = 32_768;

/// What the data output shows, depending on the last command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    /// The 1 Hz pulse.
    Pulse,
    /// The shift register, which moves with each clock.
    Shift,
    /// The shift register, stopped.
    Held,
}

const fn to_bcd(v: u32) -> u8 {
    (v / 10 << 4 | v % 10) as u8
}

const fn from_bcd(v: u8) -> u32 {
    (v >> 4) as u32 * 10 + (v & 0xF) as u32
}

#[derive(Debug, Clone)]
pub struct Upd4990a {
    // ---- Current time (BCD-free decimal) ----
    pub seconds: u32, pub minutes: u32, pub hours: u32,
    pub day: u32, pub month: u32, pub year: u32, pub weekday: u32,

    /// What the data output shows.
    pub mode: Output,

    /// Shift register: the time counter ([`Upd4990a::time_counter`]) from bit 0
    /// and the command behind.
    pub shift_reg: u64,
    /// Last 4-bit command latched on STB.
    pub command: u8,

    // ---- Counters ----
    /// Sub-second cycle counter for the 1 Hz tp pulse (counts up to CYCLES_PER_SECOND).
    pub count: u64,
    /// Sub-interval cycle counter for the programmable tp rate. Counts
    /// **half-period** cycles — when it overflows we toggle `tp`.
    pub tp_count: u64,
    /// TP half-period in 68K cycles (i.e. one toggle every `tp_interval` cyc).
    pub tp_interval: u64,

    /// Sub-interval cycle counter for the data_out 1 Hz pulse (pulse mode).
    pub data_out_count: u64,
    /// Data-out half-period in 68K cycles.
    pub data_out_interval: u64,
    /// Latched data_out level (in pulse mode it toggles at data_out_interval).
    pub data_out_pulse: bool,

    /// Output line states.
    pub tp: bool,
    pub prev_clk: bool,
    pub prev_stb: bool,

    /// Set to the time (see [`Upd4990a::set_clock`]): the date goes in and out
    /// whole and the days advance. Without this (the default, so as not to
    /// change recordings or network play) the BIOS reads the date 0/0/0.
    pub calendar: bool,
}

/// Compute the 68K-cycle half-period needed for a given TP-toggle
/// frequency (Hz). MAME uses `clock()/div * 2` for the toggle rate, so the
/// half-period (one full cycle = two halves) is `CYCLES_PER_SECOND /
/// (toggle_hz)`.
fn half_period_cycles(toggle_hz: u64) -> u64 {
    if toggle_hz == 0 { CYCLES_PER_SECOND }
    else { CYCLES_PER_SECOND / toggle_hz }
}

impl Default for Upd4990a {
    fn default() -> Self {
        Self::new()
    }
}

impl Upd4990a {
    pub fn new() -> Self {
        // Default to a sensible date: 2024-01-01 12:00:00, Monday.
        // Reset state matches MAME: TP/data_out toggle from the very first
        // tick at register-hold rates (64 Hz / 1 Hz pulse) so the BIOS's
        // RTC calibration loop completes within a few thousand cycles
        // instead of waiting for a software-triggered MODE_REGISTER_HOLD.
        Self {
            seconds: 0, minutes: 0, hours: 12,
            day: 1, month: 1, year: 24, weekday: 1,
            mode: Output::Pulse,
            shift_reg: 0,
            command: 0,
            count: 0,
            tp_count: 0,
            // MODE_REGISTER_HOLD default: TP toggles at 128 Hz (= 64 Hz pulse).
            // MAME: `from_hz((clock()/512.0) * 2.0)` with clock = XTAL(32768)
            //   = 32768/512 * 2 = 128 Hz toggle.
            tp_interval: half_period_cycles(128),
            data_out_count: 0,
            // Data-out 1 Hz pulse (= 2 Hz toggle in MAME).
            data_out_interval: half_period_cycles(2),
            data_out_pulse: false,
            tp: false,
            prev_clk: false,
            prev_stb: false,
            calendar: false,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Sets the clock, with the full date. `year` is the whole year and
    /// `weekday` goes from 0 (Sunday) to 6.
    pub fn set_clock(&mut self, year: u32, month: u32, day: u32, weekday: u32, h: u32, m: u32, s: u32) {
        (self.year, self.month, self.day, self.weekday) = (year % 100, month, day, weekday);
        (self.hours, self.minutes, self.seconds) = (h, m, s.min(59));
        self.calendar = true;
    }

    /// The time as the chip counts it: seconds, minutes, hours, day, month and
    /// weekday (one nibble each, the month in binary) and year.
    fn time_counter(&self) -> [u8; 8] {
        let month = (self.month << 4 | self.weekday) as u8;
        [to_bcd(self.seconds), to_bcd(self.minutes), to_bcd(self.hours), to_bcd(self.day), month, to_bcd(self.year), 0, 0]
    }

    fn set_time_counter(&mut self, c: [u8; 8]) {
        (self.seconds, self.minutes, self.hours) = (from_bcd(c[0]), from_bcd(c[1]), from_bcd(c[2]));
        (self.day, self.year) = (from_bcd(c[3]), from_bcd(c[5]));
        (self.month, self.weekday) = (u32::from(c[4] >> 4), u32::from(c[4] & 0xF));
    }

    /// One more second.
    fn advance_second(&mut self) {
        /// Adds 1; says whether it starts over.
        fn wraps(v: &mut u32, first: u32, last: u32) -> bool {
            *v += 1;
            let over = *v > last;
            if over {
                *v = first;
            }
            over
        }
        if !(wraps(&mut self.seconds, 0, 59) && wraps(&mut self.minutes, 0, 59) && wraps(&mut self.hours, 0, 23)) {
            return;
        }
        self.weekday = (self.weekday + 1) % 7;
        let days = match self.month {
            2 if self.year % 4 == 0 => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        if self.calendar && wraps(&mut self.day, 1, days) && wraps(&mut self.month, 1, 12) {
            self.year = (self.year + 1) % 100;
        }
    }

    /// Tick the chip by `cycles` 68K cycles.
    pub fn tick(&mut self, cycles: u32) {
        let c = cycles as u64;
        self.count = self.count.wrapping_add(c);

        // 1 Hz second rollover (calendar advance).
        if self.count >= CYCLES_PER_SECOND {
            self.count -= CYCLES_PER_SECOND;
            self.advance_second();
        }

        // TP toggle — every `tp_interval` 68K cycles we flip `tp`. MAME does
        // it via a timer; here we accumulate cycles and toggle when we cross
        // a half-period boundary. Use a while-loop so that we cope with
        // ticks larger than the interval (high-frequency TP modes).
        self.tp_count = self.tp_count.wrapping_add(c);
        while self.tp_count >= self.tp_interval && self.tp_interval > 0 {
            self.tp_count -= self.tp_interval;
            self.tp = !self.tp;
        }

        // Data-out pulse toggle (only seen in pulse mode).
        self.data_out_count = self.data_out_count.wrapping_add(c);
        while self.data_out_count >= self.data_out_interval && self.data_out_interval > 0 {
            self.data_out_count -= self.data_out_interval;
            self.data_out_pulse = !self.data_out_pulse;
        }
    }

    /// CPU writes via `$380028..$38002F` (bus offset `$28`). Only the low
    /// 3 bits matter: bit 0 = DATA_IN, bit 1 = CLK, bit 2 = STB.
    ///
    /// In serial mode (MVS pulls C0/C1/C2 = 1, so `c_unlatched == 7`) the
    /// command is read from the **7th nibble** of the shift register. We
    /// keep the shift register as 7 nibbles packed into a u64 (28 bits used,
    /// nibble[6] in bits 24-27). MAME's clock callback for the 7th nibble:
    ///
    /// ```c
    /// m_shift_reg[6] >>= 1;
    /// m_shift_reg[6] |= (m_data_in << 3);
    /// ```
    ///
    /// On a rising STB edge the chip latches `m_c = m_shift_reg[6]`.
    pub fn write(&mut self, data: u8) {
        let new_data = (data & 1) != 0;
        let new_clk = (data & 2) != 0;
        let new_stb = (data & 4) != 0;
        log::trace!(
            "uPD4990A pin write: DATA={} CLK={} STB={} (shift_reg=${:016X})",
            new_data as u8, new_clk as u8, new_stb as u8, self.shift_reg
        );

        // CLK rising edge: shift the 7th nibble. The other nibbles only
        // shift while in MODE_SHIFT (time-set / time-read) — implement them
        // simultaneously since the 68K test path doesn't depend on the LSB.
        if new_clk && !self.prev_clk && self.calendar {
            // 52-bit register: 48 of date and, behind, the 4 of the command,
            // which always shift; the date, only in shift mode.
            let order = self.shift_reg >> 48 & 0xF;
            let mut date = self.shift_reg & 0xFFFF_FFFF_FFFF;
            if self.mode == Output::Shift {
                date = date >> 1 | (order & 1) << 47;
            }
            self.shift_reg = (order >> 1 | u64::from(new_data) << 3) << 48 | date;
        } else if new_clk && !self.prev_clk {
            // Shift nibble[6] (bits 24-27): rotate right within the nibble,
            // inserting DATA_IN at bit 3 (the MSB of the nibble).
            let nib6 = ((self.shift_reg >> 24) & 0xF) as u8;
            let new_nib6 = (nib6 >> 1) | (if new_data { 0b1000 } else { 0 });
            self.shift_reg = (self.shift_reg & !(0xF << 24)) | ((new_nib6 as u64) << 24);

            // When the chip is in MODE_SHIFT also rotate the lower 24 bits
            // (nibbles 0..5) so time-set / time-read work. We mirror MAME's
            // serial-mode bit propagation: each nibble takes the LSB of
            // the next as its new MSB; the lowest nibble feeds back to
            // `data_out`.
            if self.mode == Output::Shift {
                let lsb0 = (self.shift_reg & 1) as u8;
                let mut s = self.shift_reg & 0x00FF_FFFF;
                // Propagate: each byte-pair really, but treat per-nibble.
                // Shift the whole 24-bit window right by 1, then inject
                // nib6's LSB into bit 23.
                let nib6_lsb = (new_nib6 & 1) as u64;
                s = (s >> 1) | (nib6_lsb << 23);
                self.shift_reg = (self.shift_reg & !0x00FF_FFFF) | s;
                // Keep `data_out` exposed as the LSB so `data_out()` reads it.
                let _ = lsb0; // (consumed by `data_out` separately)
            }
        }

        // STB rising edge: latch `command = shift_reg[6]` and process it.
        if new_stb && !self.prev_stb {
            self.command = ((self.shift_reg >> if self.calendar { 48 } else { 24 }) & 0xF) as u8;
            log::info!(
                "uPD4990A STB rising: command=${:X} (nibble[6]=${:X}, shift_reg=${:016X})",
                self.command, self.command, self.shift_reg
            );
            self.process_command();
        }

        self.prev_clk = new_clk;
        self.prev_stb = new_stb;
    }

    fn process_command(&mut self) {
        match self.command & 0x0F {
            0x00 => {
                // MODE_REGISTER_HOLD: per MAME, this restarts the timers at
                // their default rates. TP at 64 Hz pulse (128 Hz toggle),
                // data_out at 1 Hz pulse (2 Hz toggle).
                self.mode = Output::Pulse;
                self.tp_interval = half_period_cycles(128);
                self.data_out_interval = half_period_cycles(2);
                self.tp_count = 0;
                self.data_out_count = 0;
                self.tp = false;
                self.data_out_pulse = false;
            }
            0x01 => {
                // Register shift mode -- data_out reads from shift reg LSB.
                self.mode = Output::Shift;
            }
            0x02 => {
                // Time set.
                self.mode = Output::Held;
                self.set_time_counter(self.shift_reg.to_le_bytes());
            }
            0x03 => {
                // Time read.
                self.mode = Output::Pulse;
                self.shift_reg = u64::from_le_bytes(self.time_counter());
                if self.calendar {
                    self.shift_reg |= 3 << 48; // the command is still in its place
                }
            }
            cmd @ (0x04 | 0x05 | 0x06 | 0x07) => {
                // TP at nn Hz pulse → 2*nn Hz toggle. MAME uses div table
                // {512, 128, 16, 8} so toggle = clock/div*2.
                let pulse_hz = [64u64, 256, 2048, 4096][(cmd & 3) as usize];
                self.tp_interval = half_period_cycles(pulse_hz * 2);
                self.tp_count = 0;
                self.tp = false;
            }
            cmd @ (0x08 | 0x09 | 0x0A | 0x0B) => {
                // TP_1S_INT (8), TP_10S_INT (9), TP_30S_INT (A), TP_60S_INT (B).
                // MAME: `m_timer_tp->adjust(zero, 0, one_second * mul / 2.0)`
                // with mul = {1, 10, 30, 60}. The `attotime::zero` first-fire
                // means the timer **toggles immediately** when the command is
                // latched. The subsequent toggles fire every `1s * mul / 2`,
                // so the full TP cycle (low → high → low) lasts `mul` seconds.
                //
                // In 68K cycles, half-period = `CYCLES_PER_SECOND * mul / 2`.
                // We emulate the immediate toggle by pre-setting `tp` to
                // `true` (because MAME's `m_tp` initial value is 0, and the
                // first callback flips it to 1 at t=0). The wait loop in the
                // BIOS at `$C10D94` keys off the **rising edge** of tp, so
                // starting with `tp = true` means the *first* wait sees no
                // rising edge until tp falls (after mul/2 seconds) and then
                // rises again (after mul seconds total). That gives the
                // calibration loop the ~1 second it needs at cmd=8.
                let mul = [1u64, 10, 30, 60][(cmd & 3) as usize];
                self.tp_interval = (CYCLES_PER_SECOND * mul) / 2;
                self.tp_count = 0;
                self.tp = true; // first "toggle" already fired (t=0)
                log::debug!(
                    "uPD4990A: MODE_TP_{}S_INT cmd={} interval={} cycles (tp=true)",
                    mul, cmd, self.tp_interval
                );
            }
            0x0C..=0x0F => {
                // MODE_INT_RESET_OUTPUT (C) and undocumented (D-F).
                // Reset TP to 0 — used to clear a long interval pulse early.
                self.mode = Output::Pulse;
                self.tp = false;
                self.tp_count = 0;
            }
            _ => {}
        }
    }

    /// `data_out` line. In shift mode it's the LSB of the shift register;
    /// in pulse mode it's the 1 Hz pulse toggled by the tick loop.
    pub fn data_out(&self) -> bool {
        if self.mode == Output::Pulse {
            self.data_out_pulse
        } else {
            (self.shift_reg & 1) != 0
        }
    }

    /// Pack `tp` and `data_out` into the two status bits the BIOS reads on
    /// `$380001` (bit 6 = tp, bit 7 = data_out).
    pub fn status_bits(&self) -> u8 {
        let mut v = 0u8;
        if self.tp { v |= 0x40; }
        if self.data_out() { v |= 0x80; }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 4-bit command, like the BIOS.
    fn order(c: &mut Upd4990a, v: u8) {
        for i in 0..4 {
            c.write(v >> i & 1);
            c.write(v >> i & 1 | 2);
        }
        c.write(4);
        c.write(0);
    }

    #[test]
    fn date_goes_in_and_out() {
        let mut c = Upd4990a::new();
        c.set_clock(2026, 12, 31, 4, 23, 59, 59);
        c.tick(CYCLES_PER_SECOND as u32);
        order(&mut c, 3);
        order(&mut c, 1);
        let mut v = 0u64;
        for i in 0..48 {
            v |= u64::from(c.data_out()) << i;
            c.write(2);
            c.write(0);
        }
        assert_eq!(v, 0x27_15_01_00_00_00);
        // And the other way round: setting it to 26/2/28.
        for i in 0..48 {
            let b = (0x26_26_28_12_34_56u64 >> i & 1) as u8;
            c.write(b);
            c.write(b | 2);
        }
        order(&mut c, 2);
        assert_eq!((c.year, c.month, c.weekday, c.day, c.hours, c.minutes, c.seconds), (26, 2, 6, 28, 12, 34, 56));
    }
}

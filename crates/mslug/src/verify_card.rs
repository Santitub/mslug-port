//! Thorough test of the BIOS memory card (`system::bios_card`).
//!
//! With the machine booted it is given random commands (save, load, delete,
//! list, format...) on the same card, which gradually fills up and sometimes
//! has bytes corrupted, and its error screens are opened with random buttons.
//! Each routine is compared with the ROM as in `verify-system` and the machine
//! goes on through the ROM.
//!
//! Half of the batches use a 16-bit card, which the machine does not have but
//! the BIOS code allows for. Formatting those is not ported: the ROM does it,
//! without comparing.

use crate::verify_system::{print_stats, visit, Stats};
use anyhow::Result;
use mslug_bridge::system::{set_mode, SYSTEM_PORTS};
use mslug_game::layout::{bios_boot as K, bios_card as C, bios_code as B, bios_ram as R};
use neogeo_hw::cpu::m68k::Bus;
use neogeo_hw::memory::bus::WideCard;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

/// Return of the command: never run.
const END: u32 = 0xFF_FFF0;
/// Code of the card in the BIOS.
const CODE: std::ops::Range<u32> = 0xC1_2346..0xC1_3E74;
/// Formatting: with a 16-bit one, not ported.
const FORMAT: [std::ops::Range<u32>; 2] = [0xC1_2A46..0xC1_2D04, 0xC1_3A0C..0xC1_3E58];
/// Data saved and place where it is read back.
const BUFFER: u32 = 0x10_8000;

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        ((self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) % u64::from(n)) as u32
    }
    fn one_in(&mut self, n: u32) -> bool {
        self.below(n) == 0
    }
}

struct Tester {
    sys: neogeo_hw::System,
    index: HashMap<u32, usize>,
    stats: BTreeMap<u32, Stats>,
    rng: Rng,
    /// BIOS instructions that have been run.
    run: BTreeSet<u32>,
}

impl Tester {
    /// Calls `routine` and follows it through the ROM until it returns, with
    /// the buttons changing on each frame if `buttons`.
    fn call(&mut self, routine: u32, buttons: bool, frames: u32) -> bool {
        let sys = &mut self.sys;
        let cpu0 = sys.m68k.clone();
        sys.m68k.a[7] -= 4;
        let sp = sys.m68k.a[7];
        sys.bus.write32(sp, END);
        sys.m68k.pc = routine;
        let mut done = false;
        let held = self.rng.below(3);
        'frames: for f in 0..frames {
            sys.bus.p1_input = 0xFF;
            if buttons && f > 2 && f % 3 == 0 {
                // Nearly always the stick; now and then, A or B.
                let press = match self.rng.below(24) {
                    0 => 0x10,
                    1 => 0x20,
                    n if n < 16 && held > 0 => 2,
                    n if n < 20 => 1,
                    _ => 0,
                };
                sys.bus.p1_input = !press;
            }
            let mut budget = 202_752i64;
            while budget > 0 {
                if sys.m68k.pc & 0xFF_FFFF == END {
                    done = true;
                    break 'frames;
                }
                let pc = sys.m68k.pc & 0xFF_FFFF;
                if sys.bus.memcard_wide.is_none() || !FORMAT.iter().any(|r| r.contains(&pc)) {
                    visit(sys, &self.index, &mut self.stats);
                }
                if CODE.contains(&pc) {
                    self.run.insert(pc);
                }
                budget -= i64::from(sys.step());
            }
        }
        sys.bus.p1_input = 0xFF;
        let irq = sys.m68k.pending_irq;
        sys.m68k = cpu0;
        sys.m68k.pending_irq = irq;
        done
    }

    /// A card command with random parameters.
    fn command(&mut self, command: u8) {
        let r = &mut self.rng;
        let bus = &mut self.sys.bus;
        bus.memcard_protected = r.one_in(12);
        bus.write8(K::CARD_COMMAND, command);
        bus.write32(K::CARD_BUFFER, BUFFER);
        let size = match command {
            C::CMD_TITLE => r.below(20),
            _ if r.one_in(4) => 1 + r.below(1200),
            _ => 1 + r.below(200),
        };
        bus.write16(K::CARD_SIZE, size as u16);
        bus.write16(C::GAME, 0x0201 + r.below(3) as u16 * 0x100 + r.below(2) as u16);
        bus.write8(C::OPTION, r.below(16) as u8);
        if matches!(command, 3 | 6) {
            for k in 0..size.max(16) {
                let v = if r.one_in(10) { 0xFF } else { r.below(256) as u8 };
                bus.write8(BUFFER + k, v);
            }
        }
        self.call(B::CARD, false, 60);
    }

    /// Corrupts the card: header, tables or anywhere.
    fn damage(&mut self) {
        let r = &mut self.rng;
        if let Some(card) = &mut self.sys.bus.memcard_wide {
            // The header, the first table, or anywhere.
            let at = match r.below(4) {
                0 => r.below(0x80),
                1 => 0x18 + r.below(0x28),
                2 => r.below(0x300),
                _ => r.below(card.data.len() as u32),
            };
            card.data[at as usize] ^= 1 << r.below(8);
            return;
        }
        let card = &mut self.sys.bus.memcard_ram;
        match r.below(12) {
            // Another wiring and another size (those in the table).
            0 | 1 => card[C::WIDE as usize / 2] = r.below(2) as u8,
            2 | 3 => card[C::STRIDED as usize / 2] = r.below(2) as u8,
            4 => card[C::SIZE_HI as usize / 2] = (r.below(9) * 0x10) as u8,
            5 => card[C::VERSION as usize / 2] = r.below(32) as u8,
            6 => card[C::HDR_SIGNATURE as usize / 2 + 2 * r.below(8) as usize] ^= 1,
            7 => card[C::SUM as usize / 2 + r.below(2) as usize] ^= 0x55,
            8 => card[C::USER as usize / 2 + r.below(17) as usize] = 0xFF,
            // Directory, block table or its copy.
            9 => card[0x40 + r.below(0x80) as usize] ^= 1 << r.below(8),
            10 => card[0xC0 + r.below(0x40) as usize] ^= 1 << r.below(8),
            _ => card[r.below(0x800) as usize] = r.below(256) as u8,
        }
    }

    /// An error screen, with its menu if the card is full.
    fn screen(&mut self, error: u8, idle: bool) {
        let r = &mut self.rng;
        let bus = &mut self.sys.bus;
        let mode = bus.read8(R::MVS_FLAG);
        bus.write8(R::MVS_FLAG, if idle { 1 } else { r.below(2) as u8 });
        bus.write8(B::PAD[0], if r.one_in(8) { B::PAD_TYPE_MULTI } else { 1 });
        bus.write8(B::CARD_ANSWER, error);
        bus.write8(K::CARD_COMMAND, [2, 3, 3, 4, 5][r.below(5) as usize]);
        if error == C::CARD_FULL {
            bus.write8(K::CARD_COMMAND, 3);
        }
        self.call(B::CARD_ERROR, !idle, if idle { 1000 } else { 160 });
        self.sys.bus.write8(R::MVS_FLAG, mode);
    }
}

pub fn run(rom: &PathBuf, cases: u32, seed: u64) -> Result<()> {
    set_mode(false, true);
    let mut sys = crate::load(rom)?;
    for f in 0..1000 {
        crate::auto_inputs(&mut sys, 0, f);
        let mut budget = 202_752i64;
        while budget > 0 {
            budget -= i64::from(sys.step());
        }
        sys.audio_buffer.clear();
    }
    let index = SYSTEM_PORTS.iter().enumerate().map(|(i, p)| (p.entry, i)).collect();
    let rng = Rng(seed.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut t = Tester { sys, index, stats: BTreeMap::new(), rng, run: BTreeSet::new() };
    t.sys.bus.memcard_ram.fill(0xFF);
    // One in three batches starts with the screen without touching anything.
    if seed % 3 == 0 {
        t.screen(C::NO_DATA, true);
    }
    if seed % 2 == 1 {
        // With `strided`, the ROM's formatting only accepts a 32 KB one.
        let strided = seed % 4 == 3;
        let size = if strided { 0x8000 } else { 0x800 << (seed / 4 % 4) };
        t.sys.bus.memcard_wide = Some(WideCard { data: vec![0xFF; size], strided });
    }
    let mut good = (t.sys.bus.memcard_ram.clone(), t.sys.bus.memcard_wide.clone());
    for n in 0..cases {
        if n % 60 == 0 {
            // Good card: formatted the first time and then the saved one.
            (t.sys.bus.memcard_ram, t.sys.bus.memcard_wide) = good.clone();
            if n % 240 == 0 {
                t.command(C::CMD_FORMAT);
            }
        }
        let answer = t.sys.bus.read8(B::CARD_ANSWER);
        match t.rng.below(40) {
            0..=15 => t.command(3),
            16..=19 => t.command(2),
            20..=22 => t.command(4),
            23..=25 => t.command(1),
            26..=29 => t.command(C::CMD_TITLE),
            30 => t.command(6),
            31..=32 => t.command(7),
            33 if n % 4 == 0 => t.command(C::CMD_FORMAT),
            34 | 35 if answer > 0x80 => t.screen(answer, false),
            36 => {
                let error = C::UNFORMATTED + t.rng.below(5) as u8;
                t.screen(error, false);
            }
            37 | 38 if n % 60 > 30 => t.damage(),
            _ => {}
        }
        if n % 60 == 30 {
            good = (t.sys.bus.memcard_ram.clone(), t.sys.bus.memcard_wide.clone());
        }
        t.sys.audio_buffer.clear();
    }
    // `MSLUG_CARD_PCS=FILE`: where it has been, to measure the coverage.
    if let Some(p) = std::env::var_os("MSLUG_CARD_PCS") {
        std::fs::write(p, t.run.iter().map(|a| format!("{a:06X}\n")).collect::<String>())?;
    }
    print_stats(&mut t.stats)
}

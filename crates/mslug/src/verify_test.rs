//! Thorough test of the BIOS test mode (`system::bios_test`, `bios_setup`,
//! `bios_books`), its fault screen (`bios_fault`) and the service card
//! (`bios_service`).
//!
//! With the machine booted the menu, the machine test or a given screen is
//! opened with random backup RAM, date, switches and cartridge settings, and
//! random buttons are pressed. Each routine is compared with the ROM as in
//! `verify-system` and the machine goes on through the ROM.

use crate::verify_system::{print_stats, visit, Stats};
use anyhow::Result;
use mslug_bridge::system::{set_mode, SYSTEM_PORTS};
use mslug_game::layout::{bios_boot as K, bios_card as C, bios_code as B, bios_main as L, bios_service as V, bios_test as T};
use neogeo_hw::cpu::m68k::Bus;
use neogeo_hw::memory::bus::WideCard;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

/// Return of the routine: never run.
const END: u32 = 0xFF_FFF0;
/// Code of the test mode and the fault screen in the BIOS.
const CODE: [std::ops::Range<u32>; 6] =
    [0xC1_0DF4..0xC1_12A2, 0xC1_0B7A..0xC1_0BD6, 0xC1_1A38..0xC1_1B62, 0xC1_1CC0..0xC1_2000, 0xC1_5A7C..0xC1_6900, 0xC1_7AE6..0xC1_A692];
/// Entry points: how many times out of a hundred.
const STARTS: [(u32, u32); 12] = [
    (B::TEST_MODE, 18),
    (0xC1_8454, 6),
    (0xC1_898A, 18),
    (0xC1_9570, 16),
    (0xC1_8686, 8),
    (T::CLEAR_START[1], 10),
    (T::CLOCK_OPEN, 0),
    (K::NO_GAME, 8),
    (C::SERVICE_DUMP, 4),
    (LEAVE, 3),
    (K::ERROR, 8),
    (K::BURN_IN, 1),
];
const LEAVE: u32 = 0xC1_8402;
/// Made-up cartridge settings: they are written here (outside the code).
const DIPS_AT: usize = 0x7_F000;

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
    fn bcd(&mut self, from: u32, to: u32) -> u8 {
        let v = from + self.below(to - from + 1);
        (v / 10 * 16 + v % 10) as u8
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
    fn w8(&mut self, a: u32, v: u8) {
        self.sys.bus.backup_ram[a as usize & 0xFFFF] = v;
    }
    fn w16(&mut self, a: u32, v: u16) {
        self.w8(a, (v >> 8) as u8);
        self.w8(a + 1, v as u8);
    }
    fn w32(&mut self, a: u32, v: u32) {
        self.w16(a, (v >> 16) as u16);
        self.w16(a + 2, v as u16);
    }

    /// A tally: date and three numbers, sometimes huge or zero.
    fn book(&mut self, at: u32) {
        let empty = self.rng.one_in(9);
        let r = &mut self.rng;
        let date = [r.bcd(0, 99), if empty { 0 } else { r.bcd(1, 12) }, r.bcd(1, 31), r.below(7) as u8];
        for (k, v) in date.into_iter().enumerate() {
            self.w8(at + k as u32, v);
        }
        for k in 1..4 {
            let bits = self.rng.below(33);
            let v = if bits == 0 { 0 } else { self.rng.below(u32::MAX) >> (32 - bits) };
            self.w32(at + 4 * k, v);
        }
    }

    /// Random machine: games installed, prices, tallies, clock...
    fn scramble(&mut self) {
        let slots = [1, 2, 4, 6][self.rng.below(4) as usize];
        self.w8(K::SLOT_COUNT, slots);
        for k in 0..K::SLOTS {
            let there = self.rng.below(3) != 0;
            self.w16(K::SLOT_TABLE + k * 4, if there { 0x201 } else { 0 });
            self.w16(K::SLOT_TABLE + k * 4 + 2, if there { k as u16 } else { 0xFFFF });
            for c in 0..16 {
                let v = 0x41 + self.rng.below(26) as u8;
                self.w8(L::GAME_NAMES + k * 16 + c, v);
            }
            let r = &mut self.rng;
            let mut dips = [r.bcd(0, 29), r.bcd(0, 59), r.bcd(0, 29), r.bcd(0, 59), 1 + r.below(99) as u8, [0, 1, 2, 99, 100, r.below(101) as u8][r.below(6) as usize]].to_vec();
            dips.extend((0..10).map(|_| r.below(2) as u8));
            for (c, v) in dips.into_iter().enumerate() {
                self.w8(L::GAME_DIPS + k * 16 + c as u32, v);
            }
            let day = self.rng.below(36) as u8;
            self.w8(L::GAME_DAY + k, day);
        }
        let day = self.rng.below(36) as u8;
        self.w8(K::BOOK_DAY, day);
        // All the tallies (cabinet and games) are contiguous.
        for at in (0xD0_8320u32..0xD0_A1A0).step_by(16) {
            self.book(at);
        }
        for k in 0..4 {
            let v = 1 + self.rng.below(9) as u8;
            self.w8(B::COIN_RATE + k, v);
        }
        for a in [B::FREE_PLAY_A, B::FREE_PLAY_B, L::DEMO_SOUND_OFF] {
            let v = self.rng.below(2) as u8;
            self.w8(a, v);
        }
        let v = if self.rng.one_in(3) { 1 } else { self.rng.bcd(0, 59) };
        self.w8(B::COMPULSION_RESET, v);
        let v = if self.rng.one_in(2) { 0xFF } else { 0 };
        self.w8(L::LAST_SLOT, v);
        let r = &mut self.rng;
        let clock = &mut self.sys.bus.upd4990a;
        (clock.year, clock.month, clock.day) = (r.below(100), 1 + r.below(12), 1 + r.below(31));
        clock.weekday = r.below(7);
        (clock.hours, clock.minutes, clock.seconds) = (r.below(24), r.below(60), r.below(60));
        self.sys.bus.systype = [0xFF, 0xBF, 0x7F, 0x3F][r.below(4) as usize];
        self.sys.bus.dipsw = if r.one_in(3) { r.below(256) as u8 | 0x80 } else { 0xFF };
        Arc::make_mut(&mut self.sys.bus.system_rom)[0x401] = r.below(3) as u8;
        self.cartridge();
    }

    /// Random slot table: each game with its place, removed (`$80` in the high
    /// byte) or new (`$FFFF`).
    fn slot_table(&mut self) {
        let mut saves: Vec<u16> = (0..K::SLOTS as u16).collect();
        for k in (1..saves.len()).rev() {
            saves.swap(k, self.rng.below(k as u32 + 1) as usize);
        }
        for (k, save) in saves.into_iter().enumerate() {
            let at = K::SLOT_TABLE + 4 * k as u32;
            let (game, save) = match self.rng.below(6) {
                0 | 1 => (0x200 + k as u16, save),
                2 | 3 => (0x200 + k as u16, 0x8000 | save),
                4 => (0x200 + k as u16, 0xFFFF),
                _ => (0, 0xFFFF),
            };
            self.w16(at, game);
            self.w16(at + 2, save);
        }
    }

    /// Made-up cartridge settings, with every type (the game only has some).
    fn cartridge(&mut self) {
        let r = &mut self.rng;
        let mut d = vec![b'X'; 16];
        for _ in 0..2 {
            d.extend(if r.one_in(3) { [0xFF, 0xFF] } else { [r.bcd(0, 29), r.bcd(0, 59)] });
        }
        for _ in 0..2 {
            d.push(if r.one_in(3) { 0xFF } else { 3 });
        }
        let lists = if r.one_in(2) { 10 } else { r.below(10) };
        let sizes: Vec<u32> = (0..10).map(|k| if k < lists { 2 + r.below(4) } else { 0 }).collect();
        d.extend(sizes.iter().map(|&n| n as u8));
        let texts = (0..4).count() as u32 + sizes.iter().filter(|&&n| n > 0).map(|n| n + 1).sum::<u32>();
        d.extend((0..texts * 12).map(|_| 0x41 + r.below(26) as u8));
        let rom = Arc::make_mut(&mut self.sys.bus.p_rom);
        rom[DIPS_AT..DIPS_AT + d.len()].copy_from_slice(&d);
        for k in 0..3 {
            let at = L::CART_SOFT_DIPS as usize + 4 * k;
            rom[at..at + 4].copy_from_slice(&(DIPS_AT as u32).to_be_bytes());
        }
    }

    /// Inserts a service card: nearly always a 16-bit one with a few machines
    /// saved; sometimes the normal one, empty or of another series (if `good`,
    /// always one that can be dumped to).
    fn service_card(&mut self, good: bool) {
        let r = &mut self.rng;
        let mut w = vec![0u8; 0x2_0000];
        let version = if r.one_in(8) { 0 } else { 0x20 };
        let count = if r.one_in(5) { 0 } else { 1 + r.below(if good { 9 } else { 10 }) as u16 };
        for v in w[V::DUMPS as usize & 0xFFFF..].iter_mut() {
            *v = 0x20 + r.below(64) as u8;
        }
        for n in 0..10 {
            for k in 0..K::SLOTS {
                let at = 0x100 + n * V::DUMP_LEN + V::DUMP_SLOTS + k * 4;
                let game = if r.one_in(3) { [0; 4] } else { [2, 1, 0, r.below(8) as u8] };
                w[at as usize..][..4].copy_from_slice(&game);
            }
        }
        for k in 0..8 {
            w[C::HDR_SIGNATURE as usize + 4 * k + 1] = self.sys.bus.system_rom[(T::SERVICE_SIGNATURE & 0x1_FFFF) as usize + k];
        }
        w[C::VERSION as usize + 1] = version;
        w[0x70..0x74].copy_from_slice(&0x1234_5678u32.to_be_bytes());
        w[0x74..0x76].copy_from_slice(&count.to_be_bytes());
        let place = match r.below(4) {
            0 if !good => r.below(11) as u16,
            _ => 0xFFFF,
        };
        let wide = good || !r.one_in(6);
        let mut id = if !good && r.one_in(8) { 1 } else { 0x1234_5678 };
        if wide {
            self.sys.bus.memcard_wide = Some(WideCard { data: w, strided: false });
        } else {
            // On the 8-bit one, the high byte of each word reads `$FF`.
            for (k, v) in self.sys.bus.memcard_ram.iter_mut().enumerate() {
                *v = w[2 * k + 1];
            }
            id = 0xFF34_FF78;
        }
        self.w32(V::MACHINE, id);
        self.w16(V::PLACE, place);
    }

    /// Enters `routine` and follows it through the ROM until it returns or time
    /// runs out, with random buttons.
    fn walk(&mut self, routine: u32, frames: u32) {
        let cpu0 = self.sys.m68k.clone();
        self.sys.m68k.a[7] -= 4;
        let sp = self.sys.m68k.a[7];
        self.sys.bus.write32(sp, END);
        self.sys.m68k.pc = routine;
        if routine == K::ERROR {
            let r = &mut self.rng;
            self.sys.m68k.d[6] = r.below(9);
            self.sys.m68k.a[0] = r.below(0x100_0000);
            self.sys.m68k.d[0] = r.below(u32::MAX);
            self.sys.m68k.d[1] = r.below(u32::MAX);
            Arc::make_mut(&mut self.sys.bus.system_rom)[0x400] = if r.one_in(4) { 0 } else { 0x80 };
        }
        if [K::ERROR, K::BURN_IN, K::NO_GAME].contains(&routine) {
            // They belong to the boot: no interrupts.
            self.sys.m68k.sr.0 |= 0x700;
        }
        if [C::SERVICE_DUMP, L::BOOKKEEPING_DATE].contains(&routine) {
            let a = &mut self.sys.m68k.a;
            (a[4], a[5], a[6]) = (0xD0_8000, B::RAM, C::BASE);
        }
        if routine == K::BURN_IN {
            self.sys.bus.dipsw = 0;
        }
        if routine == LEAVE && self.rng.below(4) != 0 {
            self.sys.bus.dipsw = 0xFE;
        }
        // The service button is already pressed on entering `NO_GAME`.
        let mut held = if routine == K::NO_GAME { 3 } else { 0 };
        'frames: for f in 0..frames {
            if held == 0 {
                self.buttons(routine);
                held = 1 + self.rng.below(4);
                if self.rng.one_in(12) {
                    held = 30;
                }
            }
            held -= 1;
            if f + 100 > frames && routine == K::BURN_IN || f + 8 > frames {
                self.sys.bus.dipsw = 0xFF;
            }
            let mut budget = 202_752i64;
            while budget > 0 {
                let pc = self.sys.m68k.pc & 0xFF_FFFF;
                // Going back to the boot means leaving.
                if pc == END || (pc == T::RESET && routine != T::RESET) || pc == B::RETURN || pc == K::CLOCK_TEST {
                    break 'frames;
                }
                visit(&mut self.sys, &self.index, &mut self.stats);
                if CODE.iter().any(|r| r.contains(&pc)) {
                    self.run.insert(pc);
                }
                budget -= i64::from(self.sys.step());
            }
            self.sys.audio_buffer.clear();
        }
        let bus = &mut self.sys.bus;
        (bus.p1_input, bus.p2_input, bus.start_select, bus.coin_inputs) = (0xFF, 0xFF, 0xFF, 0xFF);
        Arc::make_mut(&mut bus.system_rom)[0x400] = 0x80;
        let irq = self.sys.m68k.pending_irq;
        self.sys.m68k = cpu0;
        self.sys.m68k.pending_irq = irq;
    }

    fn buttons(&mut self, routine: u32) {
        let r = &mut self.rng;
        let hardware = routine == T::CLEAR_START[1] || routine == K::NO_GAME;
        let p1 = match r.below(40) {
            0..=6 => 2,
            7..=11 => 1,
            12..=14 => 4,
            15..=17 => 8,
            18..=23 => 0x10,
            24..=26 => 0x20,
            27 => 0x40,
            28 => 0x80,
            29 if hardware => 0x70,
            30..=33 if routine == K::NO_GAME => 0xF0,
            _ => 0,
        };
        let bus = &mut self.sys.bus;
        bus.p1_input = !p1;
        bus.p2_input = if r.one_in(6) { r.below(256) as u8 } else { 0xFF };
        bus.start_select = if r.one_in(if hardware { 5 } else { 30 }) { !(1 << r.below(4)) } else { 0xFF };
        bus.coin_inputs = if r.one_in(20) { !(1 << r.below(5)) } else { 0xFF };
        if r.one_in(25) && routine != K::BURN_IN && routine != LEAVE {
            bus.dipsw = r.below(256) as u8 | 0x80;
        }
    }
}

/// Setup of the games of each slot on power-on, with games that are removed and
/// come back. Every slot sees the same cartridge, so the slot table is made up
/// too.
fn games(t: &mut Tester, cases: u32) {
    let start = t.sys.clone();
    for _ in 0..cases {
        t.sys = start.clone();
        t.scramble();
        t.slot_table();
        for _ in 0..6 {
            // Consecutive power-ons with another cartridge: the previous one is
            // set aside and, if it comes back, recovers its place.
            let game = 0x200 + t.rng.below(5) as u16;
            let rom = Arc::make_mut(&mut t.sys.bus.p_rom);
            rom[L::CART_GAME as usize..][..2].copy_from_slice(&game.to_be_bytes());
            let repeated = u16::from(t.rng.one_in(3));
            t.w16(B::CARD_GAMES, repeated);
            if t.rng.one_in(3) {
                t.slot_table();
            } else {
                // The boot opens it earlier; the setup leaves it closed.
                t.sys.bus.write8(B::SRAM_UNLOCK, 0);
                if t.rng.one_in(2) {
                    let r = &mut t.rng;
                    let date = [r.bcd(0, 99), r.bcd(1, 12), r.bcd(1, 28), r.below(7) as u8, r.bcd(0, 23), r.bcd(0, 59), r.bcd(0, 59)];
                    for (k, v) in date.into_iter().enumerate() {
                        t.sys.bus.write8(L::DATE + k as u32, v);
                    }
                }
                t.walk(L::BOOKKEEPING_DATE, 30);
            }
            t.w8(L::SLOT_CURSOR, 0);
            for _ in 0..=K::SLOTS {
                t.walk(L::REGISTER_GAMES, 60);
                if t.sys.bus.read8(L::SLOT_CURSOR) >= K::SLOTS as u8 {
                    break;
                }
                let next = t.sys.bus.read8(L::SLOT_CURSOR) + 1;
                t.w8(L::SLOT_CURSOR, next);
            }
        }
    }
}

/// Whole sessions of the test mode: one machine with the original code and
/// another with only the port (nothing of the original BIOS), with the same
/// buttons. A ported routine runs in one go, so a single frame may end
/// differently; what is looked at is how many in a row, and that it matches
/// once the buttons are released.
fn whole(t: &mut Tester, cases: u32) -> Result<()> {
    use mslug_code::Program;
    set_mode(true, false);
    let menu = t.sys.clone();
    let mut bad = 0;
    for case in 0..cases {
        t.sys = menu.clone();
        t.scramble();
        let routine = [B::TEST_MODE, K::NO_GAME, T::CLEAR_START[1], C::SERVICE_DUMP][case as usize % 4];
        t.sys.m68k.pc = routine;
        if [K::NO_GAME, C::SERVICE_DUMP].contains(&routine) {
            // They belong to the boot and the vblank: no interrupts.
            t.sys.m68k.sr.0 |= 0x700;
            t.sys.bus.coin_inputs = 0xFB;
            t.service_card(routine == C::SERVICE_DUMP);
            let a = &mut t.sys.m68k.a;
            (a[4], a[5], a[6]) = (0xD0_8000, B::RAM, C::BASE);
        }
        let mut port = t.sys.clone();
        let (mut po, mut pp) = (Program::new(), Program::manual_only());
        mslug_bridge::install_all(|a, f| pp.set_override(a, f));
        let (mut held, mut differ, mut streak, mut longest) = (if routine == K::NO_GAME { 3 } else { 0 }, 0, 0, 0);
        let mut last = String::new();
        // The dump lasts about 170 frames and goes on in the game's demo.
        let frames = if routine == C::SERVICE_DUMP { 300 } else { 2400 };
        for f in 0..frames {
            if f + 60 > frames {
                let bus = &mut t.sys.bus;
                (bus.p1_input, bus.p2_input, bus.start_select, bus.coin_inputs) = (0xFF, 0xFF, 0xFF, 0xFF);
            } else if held == 0 {
                t.buttons(routine);
                held = 1 + t.rng.below(6);
            }
            held = held.max(1) - 1;
            let (a, b) = (&t.sys.bus, &mut port.bus);
            (b.p1_input, b.p2_input, b.start_select, b.coin_inputs, b.dipsw) =
                (a.p1_input, a.p2_input, a.start_select, a.coin_inputs, a.dipsw);
            po.run_frame(&mut t.sys);
            pp.run_frame(&mut port);
            t.sys.audio_buffer.clear();
            port.audio_buffer.clear();
            if let Some(a) = pp.halted_at {
                last = format!("the port stops at ${a:06X}");
                break;
            }
            let (a, b) = (&t.sys.bus, &port.bus);
            let sp = (t.sys.m68k.a[7].min(port.m68k.a[7]) & 0xFFFF) as usize;
            let ram = (0..0x1_0000).find(|&k| a.work_ram[k] != b.work_ram[k] && !(sp.saturating_sub(0x800)..sp + 0x80).contains(&k));
            let what = [
                (ram.is_some(), format!("RAM ${:06X}", 0x10_0000 + ram.unwrap_or(0))),
                (a.lspc.vram[..] != b.lspc.vram[..], "VRAM".into()),
                (a.palette_ram != b.palette_ram, "palette".into()),
                (a.backup_ram != b.backup_ram, "backup RAM".into()),
            ];
            last = what.into_iter().filter(|w| w.0).map(|w| w.1).collect::<Vec<_>>().join(", ");
            if last.is_empty() {
                streak = 0;
            } else {
                differ += 1;
                streak += 1;
                longest = longest.max(streak);
            }
        }
        if !last.is_empty() {
            bad += 1;
        }
        println!("session {case} (${routine:06X}): {differ} of {frames} frames different, {longest} in a row at most; at the end: {}",
                 if last.is_empty() { "equal" } else { &last });
    }
    println!("total: {cases} sessions, {bad} failures");
    Ok(())
}

pub fn run(rom: &PathBuf, cases: u32, seed: u64, sessions: bool, slots: bool) -> Result<()> {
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
    // It starts from the menu already open, with everything as the BIOS leaves
    // it.
    t.sys.m68k.pc = B::TEST_MODE;
    while t.sys.m68k.pc & 0xFF_FFFF != T::MENU_INPUT {
        t.sys.step();
    }
    if sessions {
        return whole(&mut t, cases);
    }
    if slots {
        games(&mut t, cases);
    }
    let start = t.sys.clone();
    for _ in 0..if slots { 0 } else { cases } {
        t.sys = start.clone();
        t.scramble();
        let mut n = t.rng.below(100);
        let (mut routine, _) = STARTS[0];
        for (a, share) in STARTS {
            if n < share {
                routine = a;
                break;
            }
            n -= share;
        }
        if routine == K::NO_GAME {
            // With the service button, sometimes with a service card.
            t.sys.bus.coin_inputs = if t.rng.one_in(2) { 0xFB } else { 0xFF };
        }
        if [K::NO_GAME, C::SERVICE_DUMP].contains(&routine) {
            t.service_card(false);
        }
        let frames = match routine {
            K::ERROR => 6,
            LEAVE => 40,
            C::SERVICE_DUMP => 200,
            K::BURN_IN => 260,
            _ => 700,
        };
        t.walk(routine, frames);
    }
    // `MSLUG_TEST_PCS=FILE`: where it has been, to measure the coverage.
    if let Some(p) = std::env::var_os("MSLUG_TEST_PCS") {
        std::fs::write(p, t.run.iter().map(|a| format!("{a:06X}\n")).collect::<String>())?;
    }
    print_stats(&mut t.stats)
}

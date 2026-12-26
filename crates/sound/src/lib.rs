//! Sound program of Metal Slug, ported from the Z80 to Rust.
//!
//! The 68000 sends commands through a port; the program keeps them in a ring
//! and, at the pace of the YM2610 timer, advances 14 music tracks and 8 effect
//! tracks over 3 SSG channels, 4 FM, 6 ADPCM-A and 1 ADPCM-B. Music, effects
//! and instruments are read from the user's M-ROM.
//!
//! - [`driver`]: boot, main loop and interrupts.
//! - [`commands`]: commands from the 68000.
//! - [`sequencer`] and [`opcodes`]: tracks, tempo and master volume.
//! - [`channel`], [`ssg`], [`fm`], [`adpcm_a`], [`adpcm_b`]: channels.
//! - [`envelope`]: envelope, LFO and pitch slide.
//! - [`bios`]: what the game uses of the BIOS sound program.
//! - [`flow`]: the original's exact timing.
//! - [`check`]: comparison with the emulated Z80.
//!
//! Original: `mrom/asm/{core,channel,seq}/` of the decompilation.

mod adpcm_a;
mod adpcm_b;
mod bios;
mod bios_commands;
mod bios_music;
mod channel;
pub mod check;
mod commands;
mod driver;
mod envelope;
mod flow;
mod flow_table;
mod fm;
mod layout;
mod math;
mod opcodes;
mod sequencer;
mod ssg;
pub mod view;

use std::sync::Arc;

use neogeo_hw::audio::audio_bus::{AudioBus, AudioBusRef};
use neogeo_hw::audio::SoundProgram;
use neogeo_hw::cpu::z80::{Cpu, Z80Bus};

use flow::{is_parked, Interrupt, Phase, Port, Sound, State, PARKED_AT};
use layout::bios::STACK as BIOS_STACK;

/// End of the program in the M-ROM (only data follows).
const PROGRAM_END: usize = 0x57A1;
/// FNV-1a hash of the known program.
const PROGRAM_HASH: u64 = 0x5B00_D286_BF93_65EF;

/// End of the fixed ROM in the BIOS sound program and its hash.
const BIOS_ROM_END: usize = 0x8000;
const BIOS_ROM_HASH: u64 = 0x9848_2F22_8FCA_1ABF;

/// Main loop, right after the boot.
const MAIN_LOOP: u16 = 0x1E3F;

/// Sound driver.
#[derive(Clone)]
pub struct Driver {
    /// The user's M-ROM.
    rom: Arc<[u8]>,
    state: State,
    /// Fixed ROM of the BIOS (empty until it is set and if it is not the known
    /// one).
    bios_rom: Arc<[u8]>,
    /// The emulated Z80, while it runs something unported (BIOS music or
    /// effects, another BIOS): until the cartridge's program boots again.
    emulated: Option<Box<Cpu>>,
    /// Where it stopped for lack of the emulated Z80.
    stopped: Option<u16>,
    /// Last instruction walked and its register `R` (for comparing).
    last: (u16, u8),
}

impl Driver {
    pub fn new(m1: &[u8]) -> Self {
        Driver {
            rom: m1.into(),
            state: State::new(),
            bios_rom: Arc::new([]),
            emulated: None,
            stopped: None,
            last: (0, 0),
        }
    }

    /// Whether `m1` is the M-ROM the port is made for.
    pub fn supports(m1: &[u8]) -> bool {
        m1.len().is_power_of_two() && m1.len() > PROGRAM_END && hash(&m1[..PROGRAM_END]) == PROGRAM_HASH
    }

    /// Redoes the current stretch.
    fn run(&mut self) {
        let low = if self.state.bios { &self.bios_rom } else { &self.rom };
        if let Some(pc) = Sound::run(&self.rom, low, &mut self.state) {
            log::error!("sound: path lost at ${pc:04X} ({:?})", self.state.phase);
        }
    }

    /// Handles the change of sound ROM and what is not ported. Returns whether
    /// the emulated Z80 is in charge.
    ///
    /// On looking for the games of the slots (`$C10DF4`), the BIOS puts the
    /// cartridge's ROM in place for a moment without stopping the Z80, which
    /// runs whatever data is where it was. Only the emulated Z80 repeats that;
    /// without it, the BIOS program goes on as if nothing had happened and the
    /// change waits for it to stop.
    fn attend(&mut self, bus: &mut AudioBus) -> bool {
        let bios = !bus.use_cart_audio && !bus.sm1_rom.is_empty();
        if let Some(cpu) = &self.emulated {
            if !bios && cpu.regs.pc == MAIN_LOOP {
                self.return_from_emulator(bus);
            }
            return self.emulated.is_some();
        }
        if self.stopped.is_some() {
            return false;
        }
        let ended = self.state.pos == self.state.tape.len();
        if self.state.unported && ended {
            self.leave_to_emulator(bus, "unported part");
        } else if bios != self.state.bios {
            if bios && !self.knows_bios(&bus.sm1_rom) {
                self.leave_to_emulator(bus, "unknown BIOS sound ROM");
            } else if !self.switch_rom(bios) && neogeo_hw::HAS_INTERPRETER {
                self.leave_to_emulator(bus, "ROM change halfway");
            }
        }
        self.emulated.is_some()
    }

    /// Whether `sm1` is the ROM the port is made for (and keeps it).
    fn knows_bios(&mut self, sm1: &[u8]) -> bool {
        if self.bios_rom.is_empty() && sm1.len() >= BIOS_ROM_END && hash(&sm1[..BIOS_ROM_END]) == BIOS_ROM_HASH {
            self.bios_rom = sm1[..BIOS_ROM_END].into();
        }
        !self.bios_rom.is_empty()
    }

    /// Changes the ROM if the Z80 is where it does not matter which one is in
    /// place: stopped in RAM or about to boot.
    fn switch_rom(&mut self, bios: bool) -> bool {
        let st = &mut self.state;
        if st.tape.is_empty() {
            st.bios = bios;
            return true;
        }
        let at_reset = st.pos == 0 && st.phase == Phase::Reset;
        let pc = st.tape.get(st.pos).map_or(st.end.pc, |slot| slot.pc);
        if !at_reset && !is_parked(pc) {
            return false;
        }
        if st.pos > 0 {
            if st.pos < st.tape.len() {
                st.end.pc = pc;
                st.end.r = st.tape[st.pos - 1].r;
                st.next = Phase::Parked;
            }
            st.commit();
        }
        st.bios = bios;
        self.run();
        true
    }

    /// The emulated Z80 on the instruction the port is at, with its RAM.
    ///
    /// Each stretch starts with nothing useful in the registers (except HL in
    /// the wait), so it is enough to repeat it from its start with the same
    /// interrupts and reads.
    fn emulate(&self, bus: &AudioBus) -> (Cpu, Vec<u8>) {
        let st = &self.state;
        let mut cpu = Cpu::new();
        cpu.reset();
        cpu.regs.pc = st.start.pc;
        cpu.regs.sp = match st.start.pc {
            // Before the boot sets the stack any value will do.
            pc if pc == 0 || pc == PARKED_AT || !st.bios && pc != BIOS_STACK + 1 => 0xFFF0,
            _ => BIOS_STACK,
        };
        if st.phase == Phase::Wait {
            cpu.regs.set_hl(layout::ram::TICK_PENDING);
        }
        cpu.regs.im = 1;
        cpu.regs.r = st.start.r;
        cpu.regs.iff1 = st.start.iff;
        cpu.regs.iff2 = st.start.iff2;
        cpu.ei_delay = st.start.ei_delay;
        let mut past = AudioBus::new();
        past.m1_rom = self.rom.to_vec();
        past.sm1_rom = bus.sm1_rom.clone();
        past.use_cart_audio = !st.bios;
        past.bank_sel = st.start.banks;
        // Before the first stretch, the RAM is what was left in the console.
        let ram = if st.tape.is_empty() { &bus.ram[..] } else { &st.base[..] };
        past.ram.copy_from_slice(ram);
        let mut bus = Past { bus: past, reads: st.ports[..st.port_pos].iter() };
        let mut taken = st.taken.iter().peekable();
        for i in 0..st.pos {
            while let Some((_, kind)) = taken.next_if(|t| t.0 as usize == i) {
                match kind {
                    Interrupt::Command => cpu.request_nmi(),
                    Interrupt::Timer => cpu.request_irq(0xFF),
                }
            }
            cpu.step(&mut bus);
        }
        cpu.nmi_pending = st.nmi_pending;
        if st.irq_line {
            cpu.request_irq(0xFF);
        }
        (cpu, bus.bus.ram.to_vec())
    }

    /// Hands over to the emulated Z80; without it, the sound stops here.
    fn leave_to_emulator(&mut self, bus: &mut AudioBus, why: &str) {
        let st = &self.state;
        let pc = st.tape.get(st.pos).map_or(st.end.pc, |slot| slot.pc);
        if !neogeo_hw::HAS_INTERPRETER {
            log::error!("sound: {why} at ${pc:04X}");
            self.stopped = Some(pc);
            return;
        }
        log::debug!("sound: {why}: the emulated Z80 takes over from ${pc:04X}");
        let (cpu, ram) = self.emulate(bus);
        bus.ram.copy_from_slice(&ram);
        self.emulated = Some(Box::new(cpu));
    }

    /// Goes back to the port when the cartridge's program has just booted.
    fn return_from_emulator(&mut self, bus: &AudioBus) {
        let Some(cpu) = self.emulated.take() else { return };
        let mut st = State::new();
        st.base.copy_from_slice(&bus.ram[..]);
        st.phase = Phase::Commands;
        st.start.pc = MAIN_LOOP;
        st.start.ei_delay = cpu.ei_delay;
        st.start.r = cpu.regs.r;
        st.start.banks = bus.bank_sel;
        st.start.iff = cpu.regs.iff1;
        st.start.iff2 = cpu.regs.iff2;
        st.nmi_pending = cpu.nmi_pending;
        st.irq_line = cpu.irq_line;
        log::debug!("sound: the port takes over");
        self.state = st;
        self.run();
    }

    /// Accepts the stretch if it has finished and does the next one. Returns
    /// whether `base` has the RAM up to date.
    fn next_phase(&mut self, bus: &AudioBus) -> bool {
        if self.state.pos != self.state.tape.len() {
            return false;
        }
        let first = self.state.tape.is_empty();
        if first {
            // The RAM survives a reset of the console.
            self.state.base.copy_from_slice(&bus.ram[..]);
        } else {
            self.state.commit();
        }
        self.run();
        !first
    }

    /// Advances one instruction of the original.
    fn advance(&mut self, bus: &mut impl Z80Bus) -> u32 {
        let at = self.state.pos as u32;
        if self.state.nmi_pending {
            self.state.nmi_pending = false;
            self.state.taken.push((at, Interrupt::Command));
            self.run();
        } else if self.state.irq_line && self.state.tape[self.state.pos].timer_ok {
            self.state.irq_line = false;
            self.state.taken.push((at, Interrupt::Timer));
            self.run();
        }
        while let Some(&(i, port)) = self.state.ports.get(self.state.port_pos) {
            if i != at {
                break;
            }
            self.state.port_pos += 1;
            self.access(bus, at, port);
        }
        let slot = self.state.tape[self.state.pos];
        self.state.pos += 1;
        self.last = (slot.pc, slot.r);
        slot.cost as u32
    }

    /// Makes a port access on the hardware.
    fn access(&mut self, bus: &mut impl Z80Bus, at: u32, port: Port) {
        match port {
            Port::Out { port, value } => bus.io_write(port as u16, value),
            Port::Bank { region, bank } => {
                bus.io_read(u16::from_be_bytes([bank, 8 + region]));
            }
            Port::In { port, guess } => {
                let v = bus.io_read(port as u16);
                // The cartridge's program only checks whether it is busy.
                let mask = if port == 4 && !self.state.bios { 0x80 } else { 0xFF };
                match port {
                    6 => self.state.last_status = v,
                    5 => self.state.last_mixer = v,
                    _ => {}
                }
                if (v ^ guess) & mask != 0 {
                    self.state.inputs.push((at, v));
                    self.run();
                }
            }
        }
    }
}

/// Hardware already seen: repeats what was read and writes nothing.
struct Past<'a> {
    bus: AudioBus,
    reads: std::slice::Iter<'a, (u32, Port)>,
}

impl Z80Bus for Past<'_> {
    fn read(&mut self, addr: u16) -> u8 {
        AudioBusRef { bus: &mut self.bus }.read(addr)
    }
    fn write(&mut self, addr: u16, value: u8) {
        AudioBusRef { bus: &mut self.bus }.write(addr, value);
    }
    fn io_read(&mut self, port: u16) -> u8 {
        if matches!(port as u8, 8..=0xB) {
            return AudioBusRef { bus: &mut self.bus }.io_read(port);
        }
        self.reads.find_map(|(_, p)| match p {
            Port::In { guess, .. } => Some(*guess),
            _ => None,
        }).unwrap_or(0)
    }
    fn io_write(&mut self, _: u16, _: u8) {}
}

fn hash(rom: &[u8]) -> u64 {
    rom.iter()
        .fold(0xCBF2_9CE4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3))
}

impl SoundProgram for Driver {
    fn reset(&mut self) {
        self.state = State::new();
        self.emulated = None;
        self.stopped = None;
    }

    fn step(&mut self, bus: &mut AudioBus) -> u32 {
        self.attend(bus);
        if self.stopped.is_some() {
            return 4;
        }
        if self.emulated.is_none() && self.next_phase(bus) {
            bus.ram.copy_from_slice(&self.state.base[..]);
        }
        let mut bus = AudioBusRef { bus };
        match &mut self.emulated {
            Some(cpu) => cpu.step(&mut bus),
            None => self.advance(&mut bus),
        }
    }

    fn request_nmi(&mut self) {
        match &mut self.emulated {
            Some(cpu) => cpu.request_nmi(),
            None => self.state.nmi_pending = true,
        }
    }

    fn request_irq(&mut self) {
        match &mut self.emulated {
            Some(cpu) => cpu.request_irq(0xFF),
            None => self.state.irq_line = true,
        }
    }

    fn stopped(&self) -> Option<u16> {
        self.stopped
    }

    fn boxed_clone(&self) -> Box<dyn SoundProgram> {
        Box::new(self.clone())
    }
}

/// The sound program for `m1`: the port, the port compared with the Z80
/// (`MSLUG_CHECK_SOUND=1`) or nothing (emulated Z80) if it is not the known ROM
/// or it is requested with `MSLUG_SOUND=z80`.
pub fn program(m1: &[u8]) -> Option<Box<dyn SoundProgram>> {
    if neogeo_hw::HAS_INTERPRETER && std::env::var("MSLUG_SOUND").is_ok_and(|v| v == "z80") {
        return None;
    }
    if !Driver::supports(m1) {
        if neogeo_hw::HAS_INTERPRETER {
            log::warn!("sound: unknown M-ROM, using the emulated Z80");
        } else {
            log::error!("sound: unknown M-ROM; \"port only\" has no emulated Z80: no sound");
        }
        return None;
    }
    if neogeo_hw::HAS_INTERPRETER && std::env::var_os("MSLUG_CHECK_SOUND").is_some() {
        return Some(Box::new(check::Checked::new(m1)));
    }
    Some(Box::new(Driver::new(m1)))
}

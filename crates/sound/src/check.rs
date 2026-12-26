//! Comparison of the port with the emulated Z80, instruction by instruction.
//!
//! The emulated Z80 runs the M-ROM and drives the hardware; the port advances
//! at the same time against what the Z80 has read from and written to the
//! ports. The address, the duration, register `R`, each port access and, at the
//! end of each part of the program, the whole RAM except the stack must match.

use std::sync::atomic::{AtomicU64, Ordering};

use neogeo_hw::audio::audio_bus::{AudioBus, AudioBusRef};
use neogeo_hw::audio::SoundProgram;
use neogeo_hw::cpu::z80::{Cpu, Z80Bus};

use crate::flow::Phase;
use crate::layout::channels;
use crate::Driver;

static STEPS: AtomicU64 = AtomicU64::new(0);
static FAILURES: AtomicU64 = AtomicU64::new(0);
static HANDOVERS: AtomicU64 = AtomicU64::new(0);

/// Instructions compared and differences found in this process.
pub fn totals() -> (u64, u64) {
    (STEPS.load(Ordering::Relaxed), FAILURES.load(Ordering::Relaxed))
}

/// Times the emulated Z80 took over because of something unported.
pub fn handovers() -> u64 {
    HANDOVERS.load(Ordering::Relaxed)
}

/// Port access (`None` in `out` if it is a read).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Access {
    port: u16,
    write: bool,
    value: u8,
}

/// Accesses of the original in one instruction (one at most).
struct Recorder<'a> {
    bus: AudioBusRef<'a>,
    log: Vec<Access>,
}

impl Z80Bus for Recorder<'_> {
    fn read(&mut self, addr: u16) -> u8 {
        self.bus.read(addr)
    }
    fn write(&mut self, addr: u16, value: u8) {
        self.bus.write(addr, value);
    }
    fn io_read(&mut self, port: u16) -> u8 {
        let value = self.bus.io_read(port);
        self.log.push(Access { port, write: false, value });
        value
    }
    fn io_write(&mut self, port: u16, value: u8) {
        self.bus.io_write(port, value);
        self.log.push(Access { port, write: true, value });
    }
}

/// Acts as the hardware for the port with what happened in the original.
struct Replay {
    log: Vec<Access>,
    next: usize,
    error: Option<String>,
}

impl Replay {
    fn take(&mut self, port: u16, write: Option<u8>) -> u8 {
        let expected = self.log.get(self.next).copied();
        self.next += 1;
        let low = port as u8;
        // In `in a,(n)` and `out (n),a` the high byte of the port does not
        // matter, nor the value in those that only count for being accessed.
        let bank = matches!(low, 8..=0xB) && write.is_none();
        let ok = expected.is_some_and(|e| {
            e.write == write.is_some()
                && if bank { e.port == port } else { e.port as u8 == low }
                && (matches!(low, 0x08 | 0x18) || write.map_or(true, |v| v == e.value))
        });
        if !ok {
            let got = write.map_or("lee".into(), |v| format!("writes {v:02X}"));
            self.error = Some(format!("port {port:04X} {got}; original {expected:02X?}"));
        }
        expected.map_or(0, |e| e.value)
    }
}

impl Z80Bus for Replay {
    fn read(&mut self, _: u16) -> u8 {
        0
    }
    fn write(&mut self, _: u16, _: u8) {}
    fn io_read(&mut self, port: u16) -> u8 {
        self.take(port, None)
    }
    fn io_write(&mut self, port: u16, value: u8) {
        self.take(port, Some(value));
    }
}

/// Emulated Z80 with the port beside it.
#[derive(Clone)]
pub struct Checked {
    cpu: Cpu,
    driver: Driver,
    /// There has been a difference: only the emulated one goes on.
    failed: bool,
    /// It is rebooting after a command that cut the program.
    resetting: bool,
    recent: [u16; 12],
}

/// RAM the boot leaves dirty and that is always written before being read:
/// intermediate results, the note, what each instrument loads and the tracks
/// (which are left stopped).
fn is_scratch(addr: u16) -> bool {
    let channels = [channels::SSG.as_slice(), &channels::FM, &channels::ADPCM_A, &[channels::ADPCM_B]];
    let patch = channels.concat().into_iter().rev().find(|&c| c <= addr).is_some_and(|c| {
        // What the instrument sets, up to the next channel.
        addr < 0xFBF5 && !matches!(addr, 0xF903..=0xF906 | 0xFAA3..=0xFAA4) && addr - c >= 0x15
    });
    patch || matches!(addr, 0xF809 | 0xF812..=0xF814 | 0xFBF5..=0xFDE5 | 0xFDF2..=0xFF0B | 0xFF0D..=0xFF0E)
}

/// RAM differences (address, port, original), without those `skip` says or the
/// stack, which grows down from `$FFF0` (from `$FFFC` in the BIOS program).
fn ram_differences(port: &[u8], original: &[u8], skip: impl Fn(u16) -> bool) -> Vec<(u16, u8, u8)> {
    if port == original {
        return Vec::new();
    }
    (0xF800..=0xFFFFu16)
        .zip(port.iter().zip(original))
        .filter(|&(a, (p, o))| p != o && !(0xFF0F..0xFFFD).contains(&a) && !skip(a))
        .map(|(a, (&p, &o))| (a, p, o))
        .collect()
}

impl Checked {
    pub fn new(m1: &[u8]) -> Self {
        let mut cpu = Cpu::new();
        cpu.reset();
        Checked { cpu, driver: Driver::new(m1), failed: false, resetting: false, recent: [0; 12] }
    }

    pub fn failed(&self) -> bool {
        self.failed
    }

    fn fail(&mut self, what: String) {
        self.failed = true;
        FAILURES.fetch_add(1, Ordering::Relaxed);
        eprintln!(
            "sound: DIFFERENCE at {:?}: {what}\n  last ones: {:04X?}",
            self.driver.state.phase, self.recent
        );
    }
}

impl SoundProgram for Checked {
    fn reset(&mut self) {
        self.cpu.reset();
        self.driver.reset();
        self.failed = false;
    }

    fn step(&mut self, bus: &mut AudioBus) -> u32 {
        let emulated = self.failed || {
            let was = self.driver.emulated.is_some();
            let ram = bus.ram.to_vec();
            let emulated = self.driver.attend(bus);
            if emulated && !was {
                HANDOVERS.fetch_add(1, Ordering::Relaxed);
                if std::env::var_os("MSLUG_SOUND_HANDOVERS").is_some() {
                    eprintln!("sound: the emulated Z80 goes on at ${:04X}, phase {:?}", self.cpu.regs.pc, self.driver.state.phase);
                }
                let st = &self.driver.state;
                // The stack is not valid until the boot sets it, nor the RAM if
                // a restart command has cut a routine.
                let no_stack = st.phase == Phase::Reset && st.pos < 16;
                let cut = self.resetting || matches!(st.phase, Phase::Reset | Phase::Parked | Phase::BiosTest);
                // The port has just prepared the Z80 that takes over from it.
                let bad = ram_differences(&bus.ram[..], &ram, |_| cut);
                bus.ram.copy_from_slice(&ram);
                let key = |c: &Cpu| {
                    let r = &c.regs;
                    (r.pc, if no_stack { 0 } else { r.sp }, r.r, r.iff1, r.iff2, c.ei_delay, c.nmi_pending, c.irq_line)
                };
                let port = self.driver.emulated.as_ref().map(|c| key(c));
                if port != Some(key(&self.cpu)) || !bad.is_empty() {
                    let cpu = key(&self.cpu);
                    self.fail(format!("relevo: port {port:X?}, original {cpu:X?}, RAM {bad:04X?}"));
                }
            }
            emulated
        };
        if emulated {
            let used = self.cpu.step(&mut AudioBusRef { bus });
            if self.driver.emulated.is_some() {
                self.driver.emulated = Some(Box::new(self.cpu.clone()));
            }
            return used;
        }
        if self.driver.next_phase(bus) {
            let phase = self.driver.state.phase;
            let after_reset = self.resetting;
            let base = &self.driver.state.base;
            // The boot of the BIOS program does clear the whole RAM.
            let dirty = after_reset && !self.driver.state.bios;
            let bad = ram_differences(&base[..], &bus.ram[..], |a| dirty && is_scratch(a));
            // A restart command may cut a routine between two writes;
            // everything is compared at the end of the boot.
            let cut = matches!(phase, Phase::Reset | Phase::Parked | Phase::BiosTest);
            if !cut && !bad.is_empty() {
                self.fail(format!("RAM (address, port, original): {bad:04X?}"));
                return self.cpu.step(&mut AudioBusRef { bus });
            }
            self.resetting = cut;
            if after_reset && !cut {
                // Remains of stopped tracks: made equal for what follows.
                self.driver.state.base.copy_from_slice(&bus.ram[..]);
                self.driver.run();
            }
        }
        let pc = self.cpu.regs.pc;
        let interrupt = if self.cpu.nmi_pending {
            Some(0x66)
        } else if self.cpu.irq_line && self.cpu.regs.iff1 && !self.cpu.ei_delay {
            Some(0x38)
        } else {
            None
        };
        let pc = interrupt.unwrap_or(pc);
        let mut recorder = Recorder { bus: AudioBusRef { bus }, log: Vec::new() };
        let used = self.cpu.step(&mut recorder);
        let mut replay = Replay { log: recorder.log, next: 0, error: None };
        let cost = self.driver.advance(&mut replay);
        self.recent.rotate_left(1);
        self.recent[11] = pc;
        STEPS.fetch_add(1, Ordering::Relaxed);
        let (port_pc, r) = self.driver.last;
        if port_pc != pc || cost != used || r != self.cpu.regs.r {
            self.fail(format!(
                "port ${port_pc:04X} {cost} T R={r:02X}, original ${pc:04X} {used} T R={:02X}",
                self.cpu.regs.r
            ));
        } else if let Some(e) = replay.error {
            self.fail(format!("${pc:04X}: {e}"));
        } else if replay.next != replay.log.len() {
            self.fail(format!("${pc:04X}: the original accesses {:02X?}", replay.log));
        }
        used
    }

    fn request_nmi(&mut self) {
        self.cpu.request_nmi();
        self.driver.request_nmi();
    }

    fn request_irq(&mut self) {
        self.cpu.request_irq(0xFF);
        self.driver.request_irq();
    }

    fn boxed_clone(&self) -> Box<dyn SoundProgram> {
        Box::new(self.clone())
    }
}

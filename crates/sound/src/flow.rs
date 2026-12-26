//! Timing engine of the sound program.
//!
//! The original is a Z80 program whose sound depends on **when** it writes to
//! the YM2610 and on when its interrupts come in, which may be in the middle of
//! any routine. Here the routines are ordinary Rust: they do their work in one
//! go on a copy of the RAM and, at the same time, walk the original's path
//! ([`Sound::to`], [`Sound::branch`], [`Sound::call`]...) to note how long each
//! instruction lasts and on which one it touches the ports. With that **tape**
//! the driver then advances at the pace of the hardware.
//!
//! If an interrupt comes in halfway through the tape, the stretch is repeated
//! from its start knowing on which instruction it came in: the result is the
//! same up to that point and different from it on, as on the console. This way
//! the state is data that can be copied (saved games, network) and no other
//! thread is needed.
//!
//! Rule for what the routines and the interrupts share (tick flag, command
//! ring, selected YM port): walk the path until **after** the instruction that
//! reads or writes and only then touch the RAM; interrupts come in on walking
//! the next instruction.

use crate::flow_table::{self, pack};
use crate::layout::{bios, ram};

/// Time the YM2610 is busy after a write, in T-states.
const YM_BUSY: i64 = 96;
/// Bytes of Z80 RAM (`$F800-$FFFF`).
pub const RAM_SIZE: usize = 0x800;
/// Address where the original stops after command 1 (`jr $`).
pub const PARKED_AT: u16 = ram::TICK;

/// Z80 interrupt.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Interrupt {
    /// Command from the 68000 (NMI).
    Command,
    /// YM2610 timer (IRQ).
    Timer,
}

/// Port access.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Port {
    /// Writes `value` to `port`.
    Out { port: u8, value: u8 },
    /// Reads `port`; `guess` is what the routine assumed it was.
    In { port: u8, guess: u8 },
    /// Chooses `bank` for window `region` of the ROM.
    Bank { region: u8, bank: u8 },
}

/// Part of the program that runs in one go.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// Full start-up (`Reset_0000`).
    Reset,
    /// One round of the main loop, in parts.
    Commands,
    Ssg,
    Fm,
    AdpcmA,
    AdpcmB,
    EffectTracks,
    MusicTracks,
    /// Waits for the next tick.
    Wait,
    /// Stopped in RAM until command 3 (after command 1). Valid for both
    /// programs: the BIOS changes the ROM while it lasts.
    Parked,
    /// Rounds of the main loop of the BIOS program.
    BiosLoop,
    /// Its self-test (command `$10`).
    BiosTest,
}

/// An instruction of the original on the tape.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    /// Address of the instruction (`$0066`/`$0038` with cost 11/13 if it is the
    /// entry of an interrupt).
    pub pc: u16,
    /// T-estados.
    pub cost: u8,
    /// Whether the timer can come in right before it.
    pub timer_ok: bool,
    /// Register `R` at the end.
    pub r: u8,
}

/// What persists between stretches besides the RAM.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Regs {
    pub pc: u16,
    /// Refresh counter: the original uses it as a source of randomness.
    pub r: u8,
    pub banks: [u8; 4],
    /// Interrupciones permitidas (`IFF1`, `IFF2`).
    pub iff: bool,
    pub iff2: bool,
    /// `ei` does not take effect until the next instruction.
    pub ei_delay: bool,
    /// T-states left until the YM is free.
    pub busy: i64,
}

/// State of the driver.
#[derive(Clone)]
pub struct State {
    /// RAM at the start of the current stretch.
    pub(crate) base: Box<[u8; RAM_SIZE]>,
    pub(crate) start: Regs,
    pub(crate) phase: Phase,
    /// RAM and registers at the end of the stretch.
    pub(crate) ram: Box<[u8; RAM_SIZE]>,
    pub(crate) end: Regs,
    pub(crate) next: Phase,

    pub(crate) tape: Vec<Slot>,
    pub(crate) ports: Vec<(u32, Port)>,
    /// Instruction of the tape the hardware is on, and next port.
    pub(crate) pos: usize,
    pub(crate) port_pos: usize,
    /// Interrupts that came in during this stretch and what was read from the
    /// ports.
    pub(crate) taken: Vec<(u32, Interrupt)>,
    pub(crate) inputs: Vec<(u32, u8)>,
    /// Last state read from the YM (to guess the next one).
    pub(crate) last_status: u8,
    /// Last value written to the SSG mixer (same purpose).
    pub(crate) last_mixer: u8,

    pub(crate) nmi_pending: bool,
    pub(crate) irq_line: bool,

    /// Sound ROM in place: the BIOS's or the cartridge's.
    pub(crate) bios: bool,
    /// The stretch ends in an unported part of the BIOS ROM.
    pub(crate) unported: bool,
}

impl State {
    pub(crate) fn new() -> Self {
        let regs = Regs {
            pc: 0,
            r: 0,
            banks: [0x1E, 0x0E, 0x06, 0x02],
            iff: false,
            iff2: false,
            ei_delay: false,
            busy: 0,
        };
        State {
            base: Box::new([0; RAM_SIZE]),
            start: regs,
            phase: Phase::Reset,
            ram: Box::new([0; RAM_SIZE]),
            end: regs,
            next: Phase::Reset,
            tape: Vec::new(),
            ports: Vec::new(),
            pos: 0,
            port_pos: 0,
            taken: Vec::new(),
            inputs: Vec::new(),
            last_status: 0,
            last_mixer: 0xFF,
            nmi_pending: false,
            irq_line: false,
            bios: false,
            unported: false,
        }
    }

    /// Accepts the finished stretch and prepares the next one.
    pub(crate) fn commit(&mut self) {
        self.base.copy_from_slice(&self.ram[..]);
        self.start = self.end;
        self.phase = self.next;
        self.taken.clear();
        self.inputs.clear();
        self.pos = 0;
        self.port_pos = 0;
    }
}

/// Whether `pc` is where a command 1 leaves the Z80 stopped (in RAM).
pub(crate) fn is_parked(pc: u16) -> bool {
    pc == PARKED_AT || pc == bios::PARKED_AT
}

/// Original path at `pc` (0 = not an instruction), with the fixed ROM `low`.
fn flow(low: &[u8], in_bios: bool, pc: u16) -> u32 {
    match pc {
        // `jr $` and `jp $` that command 1 leaves written in RAM.
        PARKED_AT => pack(2, 12, 12, 1, true, pc),
        bios::PARKED_AT => pack(3, 10, 10, 1, true, pc),
        _ => flow_table::at(low, in_bios, pc),
    }
}

/// Why what the current routine does no longer counts.
enum Cut {
    /// A stop command: the program goes on in another phase with this RAM.
    Restart(Box<[u8; RAM_SIZE]>, Phase),
    /// The interrupt is already over, from inside a routine.
    Interrupt(Box<[u8; RAM_SIZE]>, Vec<u16>),
}

/// One pass over a stretch of the program.
pub struct Sound<'a> {
    pub(crate) rom: &'a [u8],
    /// Fixed ROM (`$0000-$7FFF`): the cartridge's or the BIOS's.
    low: &'a [u8],
    pub(crate) st: &'a mut State,
    regs: Regs,
    /// T-states since the start of the stretch, at the start and at the end of
    /// the last instruction.
    before: i64,
    now: i64,
    busy_until: i64,
    returns: Vec<u16>,
    taken: usize,
    inputs: usize,
    cut: Option<Cut>,
    /// Calls pending on entering the timer, with their return address.
    timer_depth: usize,
    /// How far the RAM clear of the BIOS boot has got.
    pub(crate) clearing: u16,
    /// The Rust path does not match the original (only through a bug in the
    /// port).
    pub(crate) lost: Option<u16>,
}

impl<'a> Sound<'a> {
    /// (Re)does the current stretch of `st`.
    pub(crate) fn run(rom: &'a [u8], low: &'a [u8], st: &'a mut State) -> Option<u16> {
        st.ram.copy_from_slice(&st.base[..]);
        st.tape.clear();
        st.ports.clear();
        st.unported = false;
        let regs = st.start;
        let phase = st.phase;
        let mut s = Sound {
            rom,
            low,
            st,
            regs,
            before: 0,
            now: 0,
            busy_until: regs.busy,
            returns: Vec::with_capacity(8),
            taken: 0,
            inputs: 0,
            cut: None,
            timer_depth: 0,
            clearing: 0,
            lost: None,
        };
        let mut next = match phase {
            Phase::Reset if s.st.bios => crate::bios::reset(&mut s),
            Phase::BiosLoop => crate::bios::main_loop(&mut s),
            Phase::BiosTest => crate::bios_commands::self_test(&mut s),
            _ => crate::driver::run_phase(&mut s, phase),
        };
        if let Some(Cut::Restart(ram, phase)) = s.cut.take() {
            s.st.ram = ram;
            next = phase;
        }
        s.regs.busy = (s.busy_until - s.now).max(0);
        s.st.end = s.regs;
        s.st.next = next;
        s.lost
    }

    // ---- Memory ----

    /// Byte of the Z80 memory (fixed ROM, ROM windows or RAM).
    pub fn b(&self, addr: u16) -> u8 {
        let a = addr as usize;
        let (region, mask, shift, base) = match a {
            0..=0x7FFF => return self.low.get(a).copied().unwrap_or(0xFF),
            0xF800.. => return self.st.ram[a - 0xF800],
            0xF000.. => (0, 0x7F, 11, 0xF000),
            0xE000.. => (1, 0x3F, 12, 0xE000),
            0xC000.. => (2, 0x1F, 13, 0xC000),
            _ => (3, 0x0F, 14, 0x8000),
        };
        let bank = (self.regs.banks[region] & mask) as usize;
        self.rom[((bank << shift) & (self.rom.len() - 1)) + a - base]
    }

    /// Word (low byte first).
    pub fn w(&self, addr: u16) -> u16 {
        u16::from_le_bytes([self.b(addr), self.b(addr.wrapping_add(1))])
    }

    /// Writes a byte to RAM.
    pub fn set(&mut self, addr: u16, v: u8) {
        if addr >= 0xF800 {
            self.st.ram[addr as usize - 0xF800] = v;
        }
    }

    /// Writes a word to RAM.
    pub fn set_w(&mut self, addr: u16, v: u16) {
        let [lo, hi] = v.to_le_bytes();
        self.set(addr, lo);
        self.set(addr.wrapping_add(1), hi);
    }

    // ---- Path of the original ----

    /// Walks an instruction; `jump` if it is a jump that is taken.
    fn tick(&mut self, jump: bool) {
        if self.cut.is_some() {
            return;
        }
        self.enter_interrupts();
        if self.cut.is_some() {
            return;
        }
        let f = flow(self.low, self.st.bios, self.regs.pc);
        if f == 0 {
            self.lost.get_or_insert(self.regs.pc);
            return;
        }
        let jump = jump || f >> 15 & 1 != 0;
        let cost = (if jump { f >> 8 } else { f >> 3 } & 0x1F) as u8;
        self.push(self.regs.pc, cost, (f >> 13 & 3) as u8);
        self.regs.ei_delay = false;
        self.regs.pc = if jump { (f >> 16) as u16 } else { self.regs.pc + (f & 7) as u16 };
    }

    fn push(&mut self, pc: u16, cost: u8, m1: u8) {
        let timer_ok = self.regs.iff && !self.regs.ei_delay;
        let r = self.regs.r;
        self.regs.r = r & 0x80 | r.wrapping_add(m1) & 0x7F;
        self.before = self.now;
        self.now += cost as i64;
        self.st.tape.push(Slot { pc, cost, timer_ok, r: self.regs.r });
    }

    /// Brings in the interrupts that came in at this point.
    fn enter_interrupts(&mut self) {
        while let Some(&(at, kind)) = self.st.taken.get(self.taken) {
            if at as usize != self.st.tape.len() || self.cut.is_some() {
                break;
            }
            self.taken += 1;
            let back = self.regs.pc;
            match kind {
                Interrupt::Command => {
                    self.push(0x66, 11, 1);
                    self.regs.iff2 = self.regs.iff;
                    self.regs.iff = false;
                    self.regs.pc = 0x66;
                }
                Interrupt::Timer => {
                    self.push(0x38, 13, 1);
                    self.regs.iff2 = false;
                    self.regs.iff = false;
                    self.regs.pc = 0x38;
                }
            }
            self.returns.push(back);
            if kind == Interrupt::Timer {
                self.timer_depth = self.returns.len();
            }
            match (kind, self.st.bios) {
                (Interrupt::Command, false) => crate::driver::command_interrupt(self),
                (Interrupt::Timer, false) => crate::driver::timer_interrupt(self),
                (Interrupt::Command, true) => crate::bios::command_interrupt(self),
                (Interrupt::Timer, true) => crate::bios::timer_interrupt(self),
            }
            if kind == Interrupt::Timer && matches!(self.cut, Some(Cut::Interrupt(..))) {
                if let Some(Cut::Interrupt(ram, returns)) = self.cut.take() {
                    self.st.ram = ram;
                    self.returns = returns;
                }
            }
        }
    }

    /// Walks the original up to the instruction at `at`, without running it.
    /// Follows unconditional jumps by itself.
    pub fn to(&mut self, at: u16) {
        for _ in 0..400 {
            if self.regs.pc == at || self.cut.is_some() {
                return;
            }
            self.tick(false);
        }
        self.lost.get_or_insert(at);
        self.regs.pc = at;
    }

    /// Walks to the conditional jump at `at` and takes it if `taken`.
    pub fn branch(&mut self, at: u16, taken: bool) -> bool {
        self.to(at);
        self.tick(taken);
        taken
    }

    /// Walks to the jump at `at` and takes it.
    pub fn jump(&mut self, at: u16) {
        self.branch(at, true);
    }

    /// Walks to the `jp (hl)` at `at` and jumps to `target`.
    pub fn jump_to(&mut self, at: u16, target: u16) {
        self.to(at);
        self.tick(false);
        if self.cut.is_none() {
            self.regs.pc = target;
        }
    }

    /// Walks to the call at `at` and enters it.
    pub fn call(&mut self, at: u16) {
        self.call_if(at, true);
    }

    /// Like [`Self::call`], if `taken`.
    pub fn call_if(&mut self, at: u16, taken: bool) -> bool {
        self.to(at);
        // The interrupt comes in before the call: its return address goes
        // below.
        let back = at + (flow(self.low, self.st.bios, at) & 7) as u16;
        self.tick(taken);
        if taken {
            self.returns.push(back);
        }
        taken
    }

    /// Leaves `target` as the address the next `ret` will return to.
    pub fn push_return(&mut self, target: u16) {
        self.returns.push(target);
    }

    /// Walks to the `ret` at `at` and returns.
    pub fn ret(&mut self, at: u16) {
        self.ret_if(at, true);
    }

    /// Like [`Self::ret`], if `taken`.
    pub fn ret_if(&mut self, at: u16, taken: bool) -> bool {
        self.to(at);
        self.tick(taken);
        if taken {
            let back = self.returns.pop().unwrap_or(0);
            if self.cut.is_none() {
                self.regs.pc = back;
            }
        }
        taken
    }

    /// It has walked `ei`: interrupts are valid after the next one.
    pub(crate) fn enable_interrupts(&mut self) {
        if self.cut.is_none() {
            self.regs.iff = true;
            self.regs.iff2 = true;
            self.regs.ei_delay = true;
        }
    }

    /// Has gone through `di`.
    pub(crate) fn disable_interrupts(&mut self) {
        if self.cut.is_none() {
            self.regs.iff = false;
            self.regs.iff2 = false;
        }
    }

    /// It has walked `retn`: they are valid again as before the command.
    pub(crate) fn restore_interrupts(&mut self) {
        if self.cut.is_none() {
            self.regs.iff = self.regs.iff2;
        }
    }

    /// Cuts the stretch: the program goes on through `phase` from `pc`.
    pub(crate) fn restart(&mut self, pc: u16, phase: Phase) {
        if self.cut.is_none() {
            self.regs.pc = pc;
            self.cut = Some(Cut::Restart(self.st.ram.clone(), phase));
        }
    }

    /// The original restores the stack of the timer's entry and leaves through
    /// `end`: whatever is left of the current routines no longer counts.
    pub(crate) fn leave_interrupt(&mut self, end: fn(&mut Self)) {
        if self.cut.is_some() {
            return;
        }
        self.returns.truncate(self.timer_depth);
        end(self);
        if self.cut.is_none() {
            self.cut = Some(Cut::Interrupt(self.st.ram.clone(), self.returns.clone()));
        }
    }

    /// Return addresses on the stack.
    pub(crate) fn returns(&self) -> &[u16] {
        &self.returns
    }

    /// The original goes on through an unported part: the stretch ends here.
    pub(crate) fn unported(&mut self) {
        if self.cut.is_none() {
            self.st.unported = true;
            self.restart(self.regs.pc, Phase::Reset);
        }
    }

    /// Address of the next instruction.
    pub(crate) fn pc(&self) -> u16 {
        self.regs.pc
    }

    /// Whether the port has got lost (so as not to stay in a loop).
    pub fn lost(&self) -> bool {
        self.lost.is_some() || self.cut.is_some()
    }

    /// Register `R` after the last instruction walked.
    pub fn refresh(&self) -> u8 {
        self.regs.r
    }

    // ---- Ports (on the last instruction walked) ----

    fn port(&mut self, p: Port) {
        if self.cut.is_none() {
            let at = self.st.tape.len() as u32 - 1;
            self.st.ports.push((at, p));
        }
    }

    /// Writes to a port.
    pub fn out(&mut self, port: u8, value: u8) {
        self.port(Port::Out { port, value });
        if (port == 5 || port == 7) && self.cut.is_none() {
            self.busy_until = self.before + YM_BUSY;
        }
    }

    /// Reads a port. If, when the hardware gets there, the value is other than
    /// `guess`, the stretch is repeated with the right one.
    pub fn input(&mut self, port: u8, guess: u8) -> u8 {
        if self.cut.is_some() {
            return 0;
        }
        let at = self.st.tape.len() as u32 - 1;
        let v = match self.st.inputs.get(self.inputs) {
            Some(&(i, v)) if i == at => {
                self.inputs += 1;
                v
            }
            _ => guess,
        };
        self.port(Port::In { port, guess: v });
        v
    }

    /// Reads whether the YM2610 is busy.
    pub fn ym_busy(&mut self) -> bool {
        let guess = if self.busy_until > self.before { 0x80 } else { 0 };
        self.input(4, guess) & 0x80 != 0
    }

    /// Puts `bank` in window `region` of the ROM.
    pub fn select_bank(&mut self, region: u8, bank: u8) {
        self.port(Port::Bank { region, bank });
        if self.cut.is_none() {
            self.regs.banks[region as usize] = bank;
        }
    }
}

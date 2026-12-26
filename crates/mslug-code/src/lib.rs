//! Runs the 68000 program: at each address, the Rust function put there by the
//! hand-written port or, if there is none, the instruction of the user's ROM
//! with the 68000 interpreter (the reference).

use neogeo_hw::cpu::m68k::{Cpu, Exception};
use mslug_live::unported::Tracker;
use neogeo_hw::{NeoGeoBus, System};

/// Function that replaces the code at an address; returns the cycles used.
pub type InsFn = fn(&mut Cpu, &mut NeoGeoBus) -> u32;

/// Can this executable run the original program? (Feature `juego`; the "port
/// only" executable has no interpreter.)
pub const HAS_GAME: bool = cfg!(feature = "juego");

const PROM_END: u32 = 0x30_0000;
const BIOS_BASE: u32 = 0xC0_0000;
const BIOS_END: u32 = 0xD0_0000;

/// Dispatch table PC -> function of the port, and the pace of the machine.
pub struct Program {
    prom: Vec<Option<InsFn>>,
    bios: Vec<Option<InsFn>>,
    /// Steps run by the port / instructions run by the interpreter.
    pub native: u64,
    pub interp: u64,
    /// "Manual port only" mode (see [`Program::manual_only`]): without the
    /// interpreter; on reaching code without a function it stops here.
    pub only_manual: bool,
    /// It is the port (see [`Program::manual_only`]).
    port: bool,
    /// Where it stopped in manual-only mode (PC of the first instruction
    /// without a hand-written function).
    pub halted_at: Option<u32>,
    /// Keep-going mode (see [`Program::keep_going`]): the interpreter fills in
    /// the unported routines instead of stopping.
    fallback: bool,
    /// Unported routines run in keep-going mode.
    pub unported: Tracker,
    /// CPU speed relative to the machine's (1 = original). With N, the 68000
    /// does N times more work per frame and the rest of the hardware (vblank,
    /// sound, clock) keeps its pace: the game does not run faster (it waits for
    /// vblank), but slows down less in the busy parts. See
    /// [`Program::set_cpu_speed`].
    cpu_speed: u32,
    /// CPU cycles not yet passed to the hardware (remainder of dividing by
    /// `cpu_speed`).
    cpu_rest: u32,
    /// CPU cycles of the last step that went past the end of its frame and have
    /// not been given to the hardware: the following frames give them (without
    /// running the CPU meanwhile). A ported routine is a single step and may
    /// last several CPU frames (e.g. the render in a fade, ~950 000 cycles).
    /// Without this each such call would fit in one presented frame and the
    /// game would look sped up; giving all its time to the hardware at once
    /// would make picture and sound jerky.
    cpu_debt: u64,
    /// Live timing (see [`mslug_live`]): the hardware advances while each
    /// ported routine runs and the vblank interrupt can come in halfway. It is
    /// the frame from which it is used (see [`Program::set_live`]).
    live: Option<u32>,
    worker: Option<mslug_live::Worker>,
    /// Debugging: cycles spent per address (if `Some`).
    pub pc_hist: Option<std::collections::HashMap<u32, u64>>,
}

impl Default for Program {
    fn default() -> Self {
        Self::new()
    }
}

impl Program {
    pub fn new() -> Self {
        Self {
            prom: vec![None; (PROM_END / 2) as usize],
            bios: vec![None; ((BIOS_END - BIOS_BASE) / 2) as usize],
            native: 0,
            interp: 0,
            // Without the interpreter there is nothing to go on with.
            only_manual: !HAS_GAME,
            port: false,
            halted_at: None,
            cpu_speed: 1,
            cpu_rest: 0,
            pc_hist: None,
            cpu_debt: 0,
            live: None,
            worker: None,
            fallback: false,
            unported: Tracker::new(),
        }
    }

    /// Only the hand-written port, added with [`Program::set_override`]: on
    /// reaching an instruction without a function, the CPU stops and it is
    /// recorded in `halted_at`. It shows how far the game gets with the port.
    pub fn manual_only() -> Self {
        let mut p = Self::new();
        p.only_manual = true;
        p.port = true;
        p.set_live(true);
        p
    }

    /// With the port, whether the hardware advances live (the default) or the
    /// routines go in one piece, as in old recordings. Only with the machine
    /// just turned on. `MSLUG_VBLANK` overrides it: `vivo`, `entero`, or
    /// `vivo@N` to go live from frame N.
    pub fn set_live(&mut self, on: bool) {
        if self.port {
            self.live = env_vblank().unwrap_or(on.then_some(0));
            self.worker = None;
        }
    }

    /// Does vblank come in on time from the start? The original program goes by
    /// instructions: always.
    pub fn is_live(&self) -> bool {
        !self.port || self.live == Some(0)
    }

    /// What [`Program::is_live`] will be in a new game with the port.
    pub fn live_by_default() -> bool {
        env_vblank().unwrap_or(Some(0)) == Some(0)
    }

    /// Like [`Program::manual_only`], but without stopping: when the port
    /// reaches an instruction without a hand-written function, the interpreter
    /// runs the one in the ROM and it is recorded in `unported`. As soon as that
    /// code calls a ported routine, the port is used again. It shows in one pass
    /// all the routines missing in a long game, instead of one stop at a time.
    ///
    /// Without the interpreter ([`HAS_GAME`]) it is the same as
    /// [`Program::manual_only`]: it stops.
    pub fn keep_going() -> Self {
        let mut p = Self::manual_only();
        p.fallback = HAS_GAME;
        p
    }

    /// Replaces the instruction at `addr` (entry of a routine) with `f`. Used
    /// by the hand-written port (`mslug_bridge::install`): `f` does all the
    /// work of the routine and returns to the caller.
    pub fn set_override(&mut self, addr: u32, f: InsFn) {
        let a = addr & 0xFF_FFFF;
        assert!(a & 1 == 0, "set_override: ${a:06X} is odd");
        if a < PROM_END {
            self.prom[(a / 2) as usize] = Some(f);
        } else if (BIOS_BASE..BIOS_END).contains(&a) {
            // Hand-ported BIOS routines.
            self.bios[((a - BIOS_BASE) / 2) as usize] = Some(f);
        } else {
            panic!("set_override: ${a:06X} outside the P-ROM and the BIOS");
        }
    }

    #[inline]
    pub fn get(&self, pc: u32) -> Option<InsFn> {
        let pc = pc & 0xFF_FFFF;
        if pc & 1 != 0 {
            return None;
        }
        if pc < PROM_END {
            self.prom[(pc / 2) as usize]
        } else if (BIOS_BASE..BIOS_END).contains(&pc) {
            self.bios[((pc - BIOS_BASE) / 2) as usize]
        } else {
            None
        }
    }

    /// A CPU step equivalent to `System::step`, with the port's functions.
    #[inline]
    pub fn step(&mut self, sys: &mut System) -> u32 {
        let used = self.cpu_step(sys);
        self.post(sys, u64::from(used));
        used
    }

    /// Sets the CPU speed (1 = the machine's, 2 = double...).
    pub fn set_cpu_speed(&mut self, n: u32) {
        self.cpu_speed = n.max(1);
        self.cpu_rest = 0;
        self.cpu_debt = 0;
    }

    pub fn cpu_speed(&self) -> u32 {
        self.cpu_speed
    }

    /// Copies the timing across frames of `other` (speed, remainder and pending
    /// excess): to go on from the same machine in two programs
    /// (`mslug compare`).
    pub fn copy_timing(&mut self, other: &Program) {
        self.cpu_speed = other.cpu_speed;
        self.cpu_rest = other.cpu_rest;
        self.cpu_debt = other.cpu_debt;
        self.worker = None;
    }

    /// Did the last frame end with a routine halfway? Then the machine can be
    /// neither copied nor moved (only happens with live timing).
    pub fn busy(&self) -> bool {
        self.worker.as_ref().is_some_and(|w| w.busy())
    }

    /// What is left of a frame (`left` cycles) with live timing. Stops if
    /// `before` gives false; returns the cycles left.
    fn run_live(&mut self, sys: &mut System, left: u64, before: &mut dyn FnMut(&mut System) -> bool) -> u64 {
        struct Frame<'a> {
            prog: *mut Program,
            before: &'a mut dyn FnMut(&mut System) -> bool,
        }
        /// # Safety
        /// `ctx` is the `Frame` of this call to `run_live`.
        unsafe fn step(ctx: usize, sys: *mut System) -> Option<u64> {
            let (prog, sys) = unsafe {
                let f = &mut *(ctx as *mut Frame);
                if !mslug_live::paused(|| (f.before)(&mut *sys)) {
                    return None;
                }
                (&mut *f.prog, &mut *sys)
            };
            let pc = sys.m68k.pc;
            let used = u64::from(prog.cpu_step(sys));
            if let Some(h) = &mut prog.pc_hist {
                *h.entry(pc).or_default() += used;
            }
            Some(used)
        }
        let speed = self.cpu_speed;
        // Another machine: the previous thread is no longer valid.
        let mut w = match self.worker.take() {
            Some(w) if w.matches(sys) => w,
            _ => mslug_live::Worker::new(u64::from(self.cpu_rest), self.cpu_debt, step),
        };
        let prog = std::ptr::from_mut(self);
        let mut f = Frame { prog, before };
        // SAFETY: `self` and `sys` are exclusive during the call, and the
        // thread only touches them inside it.
        unsafe { w.frame(prog as usize, std::ptr::from_mut(&mut f) as usize, sys, left, speed) };
        (self.cpu_rest, self.cpu_debt) = (w.rest() as u32, w.owed());
        let left = w.left();
        self.worker = Some(w);
        left
    }

    /// Only the CPU part (without advancing the hardware).
    #[inline]
    pub fn cpu_step(&mut self, sys: &mut System) -> u32 {
        if self.halted_at.is_some() {
            return 4;
        }
        let cpu = &mut sys.m68k;
        let irq_takes = cpu.pending_irq > 0
            && (cpu.pending_irq == 7 || cpu.pending_irq > cpu.sr.interrupt_mask());
        if irq_takes {
            if self.fallback && self.get(sys.m68k.pc).is_none() {
                self.unported.interrupted(sys.m68k.pc & 0xFF_FFFF);
            }
            let cpu = &mut sys.m68k;
            let level = cpu.pending_irq;
            cpu.pending_irq = 0;
            cpu.stopped = false;
            let vec = match level {
                1 => Exception::Interrupt1,
                2 => Exception::Interrupt2,
                3 => Exception::Interrupt3,
                _ => Exception::Spurious,
            };
            cpu.enter_exception(&mut sys.bus, vec);
            cpu.sr.set_interrupt_mask(level);
            cpu.cycles = cpu.cycles.wrapping_add(44);
            return 44;
        }
        if cpu.stopped {
            cpu.cycles = cpu.cycles.wrapping_add(4);
            return 4;
        }
        if let Some(f) = self.get(cpu.pc) {
            cpu.instr_pc = cpu.pc;
            let c = f(cpu, &mut sys.bus);
            cpu.cycles = cpu.cycles.wrapping_add(u64::from(c));
            self.native += 1;
            self.unported.leave();
            return c;
        }
        if self.fallback {
            self.unported.step(cpu.pc & 0xFF_FFFF, &mut sys.bus);
            self.interp += 1;
            return cpu.step(&mut sys.bus);
        }
        if self.only_manual {
            self.halted_at = Some(cpu.pc & 0xFF_FFFF);
            return 4;
        }
        self.interp += 1;
        cpu.step(&mut sys.bus)
    }

    /// A frame (same budget as `System::run_frame`).
    ///
    /// A ported routine is a single step and may last several CPU frames (the
    /// render in a fade, ~950 000 cycles). Its time is given to the hardware
    /// (video, sound, vblank) frame by frame, as in the original, and the CPU
    /// does not run again until that time has been spent (see `cpu_debt`). So
    /// each presented frame has one frame of picture and sound.
    pub fn run_frame(&mut self, sys: &mut System) {
        self.run_frame_with(sys, |_| {});
    }

    /// CPU cycles of the last routine not yet given to the hardware.
    pub fn cpu_debt(&self) -> u64 {
        self.cpu_debt
    }

    /// Pending timing (remainder and excess), to save it next to a copy of the
    /// machine (which cannot be made if [`Program::busy`]).
    pub fn timing(&self) -> (u32, u64) {
        (self.cpu_rest, self.cpu_debt)
    }

    /// Sets what [`Program::timing`] returned, on going back to that copy.
    pub fn set_timing(&mut self, (rest, debt): (u32, u64)) {
        (self.cpu_rest, self.cpu_debt) = (rest, debt);
        self.worker = None;
    }

    /// Like [`Program::run_frame`], calling `before` before each step
    /// (instruction or whole ported routine).
    pub fn run_frame_with(&mut self, sys: &mut System, mut before: impl FnMut(&mut System)) {
        let mut part = self.frame_start(sys);
        self.frame_run(sys, &mut part, |s| {
            before(s);
            true
        });
        self.frame_end(sys);
    }

    /// Starts a frame that will be run in parts: afterwards,
    /// [`Program::frame_run`] (or [`Program::frame_step`], if not live) and
    /// [`Program::frame_end`]. It is what [`Program::run_frame_with`] does.
    pub fn frame_start(&mut self, sys: &mut System) -> FramePart {
        mslug_live::unported::set_frame(sys.dbg_frame);
        if let (Some(pc), None) = (sys.sound.as_ref().and_then(|s| s.stopped()), self.halted_at) {
            self.halted_at = Some(neogeo_hw::audio::SOUND_STOP | u32::from(pc));
        }
        // Machine just turned on: nothing pending from the previous one.
        if sys.dbg_frame == 0 && sys.master_cycles == 0 {
            self.set_timing((0, 0));
        }
        let frame: u64 = FRAME_CYCLES * u64::from(self.cpu_speed);
        if self.live.is_some_and(|n| sys.dbg_frame >= n) {
            return FramePart { left: frame, carry: true, live: true };
        }
        // What is left of the last long step.
        let owed = self.cpu_debt.min(frame);
        self.post(sys, owed);
        self.cpu_debt -= owed;
        // `MSLUG_CPU_DEBT_FROM=N` (debugging): the excess is only carried over
        // from frame N, to replay up to there the recordings made when it was
        // not carried over (it was given whole to the hardware and dropped).
        static FROM: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
        let from = *FROM.get_or_init(|| std::env::var("MSLUG_CPU_DEBT_FROM").ok().and_then(|v| v.parse().ok()).unwrap_or(0));
        FramePart { left: frame - owed, carry: sys.dbg_frame >= from, live: false }
    }

    /// Does what is left of the started frame, calling `before` before each
    /// step. If it gives false, it stops there: the machine can be copied and
    /// resumed with another call.
    pub fn frame_run(&mut self, sys: &mut System, part: &mut FramePart, mut before: impl FnMut(&mut System) -> bool) {
        if part.live {
            part.left = self.run_live(sys, part.left, &mut before);
            return;
        }
        while part.left > 0 && before(sys) {
            self.frame_step(sys, part);
        }
    }

    /// A step (instruction or ported routine) of the started frame. Not valid
    /// with live timing.
    #[inline]
    pub fn frame_step(&mut self, sys: &mut System, part: &mut FramePart) {
        let pc0 = sys.m68k.pc;
        let used = u64::from(self.cpu_step(sys));
        if let Some(h) = &mut self.pc_hist {
            *h.entry(pc0).or_default() += used;
        }
        if used > part.left && part.carry {
            // Up to the end of the frame now; the rest, in the following ones.
            self.post(sys, part.left);
            self.cpu_debt = used - part.left;
            part.left = 0;
        } else {
            self.post(sys, used);
            part.left = part.left.saturating_sub(used);
        }
    }

    pub fn frame_end(&mut self, sys: &mut System) {
        sys.dbg_frame = sys.dbg_frame.wrapping_add(1);
    }

    /// Passes `cycles` CPU cycles to the hardware: at the CPU speed (advances
    /// `cycles / cpu_speed`, keeping the remainder for the next time) and in
    /// chunks of at most [`POST_CHUNK`] cycles, as if they were 68000
    /// instructions.
    ///
    /// A ported routine is a single step of hundreds of thousands of cycles
    /// (the render in a fade). Given all at once, the Z80 would run all of its
    /// own in a row and then the YM2610 would produce all its samples, so its
    /// timer ticks (the tempo of the music) would merge into a single interrupt
    /// and the music would go slow.
    fn post(&mut self, sys: &mut System, cycles: u64) {
        let mut hw = cycles;
        if self.cpu_speed != 1 {
            let t = u64::from(self.cpu_rest) + cycles;
            hw = t / u64::from(self.cpu_speed);
            self.cpu_rest = (t % u64::from(self.cpu_speed)) as u32;
        }
        while hw > 0 {
            let c = hw.min(POST_CHUNK);
            hw -= c;
            sys.post_cpu(c as u32);
        }
    }
}

/// A frame halfway (see [`Program::frame_start`]).
#[derive(Clone, Copy, Debug)]
pub struct FramePart {
    /// Cycles it has left.
    pub left: u64,
    /// Whether what goes past the end is carried over to the next one.
    carry: bool,
    /// With live timing.
    live: bool,
}

/// `MSLUG_VBLANK`: from which frame it goes live (`Some(None)` = never).
fn env_vblank() -> Option<Option<u32>> {
    let v = std::env::var("MSLUG_VBLANK").ok()?;
    match v.as_str() {
        "entero" => Some(None),
        "vivo" => Some(Some(0)),
        v => v.strip_prefix("vivo@")?.parse().ok().map(Some),
    }
}

/// 68000 cycles in a video frame.
const FRAME_CYCLES: u64 = 202_752;

/// Hardware cycles given at a time in [`Program::post`] (the length of a long
/// 68000 instruction).
const POST_CHUNK: u64 = 32;

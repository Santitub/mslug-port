//! The machine and time: advancing, going back and jumping to a frame.
//!
//! The game repeats exactly with the same inputs, so going back only takes a
//! copy every [`EVERY`] frames and the inputs of each one: the previous copy is
//! restored and played again up to the requested frame.
//!
//! The 68000 can be driven by the port or by the original ROM (interpreted,
//! one instruction per step), and switched on the fly: the RAM is the
//! same. A frame almost always ends with a ported routine halfway, and in that
//! state it can be neither copied nor switched: it is done as soon as that
//! routine ends, already within the next frame. With the ROM, a frame can be
//! left halfway at any instruction.

use crate::{memory, objects};
use anyhow::{ensure, Context, Result};
use mslug_bridge::force::{self, Force};
use mslug_code::{FramePart, Program};
use mslug_game::boot::{self, Boot};
use mslug_game::layout::routine;
use neogeo_hw::graphics::{Painter, Picture};
use neogeo_hw::replay::{Inputs, Replay};
use neogeo_hw::video::SCREEN_W;
use neogeo_hw::{RomSet, System, SystemConfig};
use std::collections::VecDeque;
use std::ops::Range;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

/// Frames between two copies and copies kept (20 seconds).
const EVERY: u32 = 30;
const COPIES: usize = 40;
/// Where the BIOS code starts.
const BIOS: u32 = 0xC0_0000;
/// Scheduler step at the end of each task.
const AFTER_TASK: u32 = routine::SCHEDULER_AFTER_TASK;

/// Visible layers.
pub static SPRITES: AtomicBool = AtomicBool::new(true);
pub static TEXTS: AtomicBool = AtomicBool::new(true);

/// The game's drawing, without the hidden layers.
struct Layers;

impl Painter for Layers {
    fn paint(&self, p: &Picture, rows: Range<usize>, frame: &mut [u32]) {
        let (sprites, texts) = (SPRITES.load(Relaxed), TEXTS.load(Relaxed));
        let chip = neogeo_hw::graphics::Chip { lspc: p.chip.lspc, lo_rom: p.chip.lo_rom, fix_bank: p.chip.fix_bank };
        let q = Picture {
            vram: p.vram,
            palette: p.palette,
            shadow: p.shadow,
            sprites: if sprites { p.sprites } else { &[] },
            text: if texts { p.text } else { &[] },
            animation: p.animation,
            chip,
        };
        debug_assert_eq!(frame.len() % SCREEN_W, 0);
        mslug_video::Native.paint(&q, rows, frame);
    }
}

struct Copy {
    frame: u32,
    sys: System,
    timing: (u32, u64),
    turns: Turns,
    original: bool,
    /// Made within the frame, between two routines: what was left of it.
    part: Option<Part>,
}

impl Copy {
    /// First frame it can be used to go back to.
    fn from(&self) -> u32 {
        self.frame + u32::from(self.part.is_some())
    }
}

/// A routine run and the task that ran it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Ran {
    pub pc: u32,
    pub task: u32,
}

/// Routines by game rounds: with many objects, a round through all the tasks
/// lasts more than one frame.
#[derive(Clone, PartialEq, Default)]
pub struct Turns {
    now: Vec<Ran>,
    /// The last complete one.
    pub before: Vec<Ran>,
    last: Ran,
    /// Those that started on the last frame: on the previous round that task
    /// did not run them.
    pub started: Vec<Ran>,
    /// Rounds needed before trusting `before` after switching between the port
    /// and the ROM, which do not go through the same places.
    settling: u8,
}

impl Turns {
    fn run(&mut self, r: Ran) {
        // The wait for the frame ends: new round.
        if self.last.pc == routine::FRAME_WAIT && r.pc == AFTER_TASK {
            self.before = std::mem::take(&mut self.now);
            self.settling = self.settling.saturating_sub(1);
        }
        self.last = r;
        if self.now.contains(&r) {
            return;
        }
        self.now.push(r);
        if self.settling == 0 && !self.before.contains(&r) {
            self.started.push(r);
        }
    }
}

/// Change of a watched place in RAM and who made it.
pub struct Change {
    pub at: u32,
    pub wide: bool,
    pub from: u16,
    pub to: u16,
    pub by: Ran,
}

/// What goes in on each frame.
#[derive(Clone)]
struct Step {
    inputs: Inputs,
    forced: Vec<Force>,
    /// With the original ROM.
    original: bool,
}

/// Frame a medias.
#[derive(Clone)]
struct Part {
    left: FramePart,
    step: Step,
    /// Instructions (or ported routines) done.
    done: u32,
    /// What is watched and its previous value.
    watch: Vec<(u32, bool)>,
    values: Vec<u16>,
    last: Ran,
    /// It has already stopped before the current instruction.
    stopped: bool,
}

impl Part {
    /// Notes what has changed among the watched places, by `by`.
    fn compare(&mut self, sys: &System, changes: &mut Vec<Change>, by: Ran) {
        for (v, &(at, wide)) in self.values.iter_mut().zip(&self.watch) {
            let to = memory::read(&sys.bus.work_ram[..], at, wide);
            if to != *v {
                changes.push(Change { at, wide, from: std::mem::replace(v, to), to, by });
            }
        }
    }
}

/// What is seen before each ROM instruction, to decide whether to stop.
pub struct Look<'a> {
    pub sys: &'a System,
    pub changes: &'a [Change],
    pub started: &'a [Ran],
}

pub struct Machine {
    pub sys: System,
    /// The port, and the original ROM.
    pub prog: Program,
    pub rom: Program,
    /// Who should drive the 68000, and who does.
    pub use_rom: bool,
    in_rom: bool,
    part: Option<Part>,
    /// Muted sound channels.
    pub muted: u16,
    pub frame: u32,
    boot: Boot,
    fresh: System,
    copies: VecDeque<Copy>,
    /// Inputs of the frames from `first`.
    steps: VecDeque<Step>,
    first: u32,
    /// The whole recording and where it is.
    source: Option<Replay>,
    replay: Option<Replay>,
    /// What is requested for the next frame.
    forced: Vec<Force>,
    pub turns: Turns,
    /// Places in RAM being watched (and whether they are 16-bit) and their
    /// changes on the last frame.
    pub watch: Vec<(u32, bool)>,
    changes: Vec<Change>,
}

impl Machine {
    pub fn new(rom: &Path, bios: &Path, boot: Boot, replay: Option<Replay>) -> Result<Self> {
        let mut sys = System::new(SystemConfig {
            hardware: neogeo_hw::Hardware::Mvs,
            trace_cpu: false,
            trace_audio_io: false,
            audio_sample_rate: Some(55_555),
        });
        let mut rs = RomSet::default();
        rs.load_parent_bios_zip(bios).with_context(|| format!("loading the BIOS {}", bios.display()))?;
        ensure!(!rs.bios.is_empty(), "{} contains no Neo Geo BIOS", bios.display());
        rs.load_cart_any(rom).with_context(|| format!("loading {}", rom.display()))?;
        sys.load(rs)?;
        sys.sound = mslug_sound::program(&sys.audio.m1_rom);
        sys.painter = Arc::new(Layers);
        sys.reset();
        let mut prog = Program::keep_going();
        mslug_bridge::system::set_mode(true, true);
        mslug_bridge::system::set_keep_going(true);
        mslug_bridge::install_all(|a, f| prog.set_override(a, f));
        let mut m = Machine {
            fresh: sys.clone(),
            sys,
            prog,
            rom: Program::new(),
            use_rom: false,
            in_rom: false,
            part: None,
            muted: 0,
            frame: 0,
            boot,
            copies: VecDeque::new(),
            steps: VecDeque::new(),
            first: 0,
            source: replay,
            replay: None,
            forced: Vec::new(),
            turns: Turns::default(),
            watch: Vec::new(),
            changes: Vec::new(),
        };
        m.power_on(boot);
        Ok(m)
    }

    /// Turns off and on.
    pub fn power_on(&mut self, boot: Boot) {
        self.boot = boot;
        self.sys = self.fresh.clone();
        let (mut speed, mut live) = (1, true);
        self.replay = self.source.clone();
        if let Some(r) = &self.replay {
            (speed, live) = (r.cpu, r.live);
            // The recording's boot mode and cheats are noted too.
            if let Some(b) = r.boot.as_deref().and_then(Boot::from_name) {
                self.boot = b;
            }
            if let Some(t) = r.tweaks.as_deref().and_then(mslug_game::tweaks::Tweaks::from_line) {
                mslug_game::tweaks::set(t);
            }
        }
        boot::set(self.boot);
        force::clear();
        self.prog.set_cpu_speed(speed);
        self.prog.set_live(live);
        self.rom.set_cpu_speed(speed);
        // Booting somewhere else is done by the port.
        self.use_rom &= self.boot == Boot::Game;
        self.in_rom = self.use_rom;
        self.part = None;
        (self.frame, self.first) = (0, 0);
        self.copies.clear();
        self.steps.clear();
        self.forced.clear();
        self.turns = Turns::default();
    }

    /// Frames of the recording being replayed.
    pub fn replaying(&self) -> Option<u32> {
        self.replay.as_ref().map(|r| r.frames)
    }

    /// Leaves the recording: from here on the keyboard is in charge.
    pub fn release(&mut self) {
        (self.source, self.replay) = (None, None);
    }

    pub fn force(&mut self, f: Force) {
        self.forced.push(f);
    }

    /// A frame with inputs `live` (or those of the recording), or what is left
    /// of the one halfway.
    pub fn step(&mut self, live: Inputs) {
        self.begin(live);
        self.go(|_| false);
    }

    /// Starts a frame, if there is none halfway.
    pub fn begin(&mut self, live: Inputs) {
        if self.part.is_some() {
            return;
        }
        live.write(&mut self.sys);
        let mut forced = std::mem::take(&mut self.forced);
        if let Some(r) = &mut self.replay {
            if r.apply(&mut self.sys, self.frame) {
                forced.extend(r.forces.iter().filter(|(f, _)| *f == self.frame).filter_map(|(_, l)| Force::from_line(l)));
            } else {
                self.replay = None;
            }
        }
        let step = Step { inputs: Inputs::read(&self.sys), forced, original: self.use_rom };
        self.start(step);
    }

    /// Like [`Machine::begin`], taking the current place as already seen.
    pub fn begin_here(&mut self, live: Inputs) {
        if self.part.is_none() {
            self.begin(live);
            if let Some(p) = &mut self.part {
                p.stopped = true;
            }
        }
    }

    fn start(&mut self, step: Step) {
        if !self.busy() && self.copy_due() {
            self.save(None);
        }
        self.steps.push_back(step.clone());
        self.run(step);
    }

    fn run(&mut self, step: Step) {
        step.inputs.write(&mut self.sys);
        step.forced.iter().copied().for_each(force::request);
        if step.original && !self.busy() {
            self.change_to(true);
        }
        self.sys.audio.ym.mixer.peak = Default::default();
        let program = if self.in_rom { &mut self.rom } else { &mut self.prog };
        let left = program.frame_start(&mut self.sys);
        self.part = Some(Part { left, step, done: 0, watch: Vec::new(), values: Vec::new(), last: Ran::default(), stopped: false });
    }

    fn copy_due(&self) -> bool {
        self.copies.back().is_none_or(|c| self.frame >= c.frame + EVERY)
    }

    /// Is a ported routine halfway?
    fn busy(&self) -> bool {
        !self.in_rom && self.prog.busy()
    }

    fn change_to(&mut self, rom: bool) {
        if self.in_rom != rom {
            self.in_rom = rom;
            let (from, to) = if rom { (&self.prog, &mut self.rom) } else { (&self.rom, &mut self.prog) };
            to.set_timing(from.timing());
            self.turns = Turns { settling: 2, ..Default::default() };
        }
    }

    /// Goes on with the started frame until it ends (`true`) or, with the ROM,
    /// until `stop` says to stop before an instruction.
    pub fn go(&mut self, mut stop: impl FnMut(&Look) -> bool) -> bool {
        let Some(mut p) = self.part.take() else { return true };
        self.turns.started.clear();
        self.changes.clear();
        self.sys.audio.ym.mixer.muted = self.muted;
        let look = |s: &System, (at, wide)| memory::read(&s.bus.work_ram[..], at, wide);
        if p.watch != self.watch {
            p.watch.clone_from(&self.watch);
            p.values = p.watch.iter().map(|&w| look(&self.sys, w)).collect();
        }
        while p.left.left > 0 {
            if !self.in_rom {
                self.go_port(&mut p);
                continue;
            }
            let cpu = &self.sys.m68k;
            let now = Ran { pc: cpu.pc & 0xFF_FFFF, task: cpu.a[6] & 0xFF_FFFF };
            // The port can only take over between two tasks.
            if !p.step.original && now.pc == AFTER_TASK {
                self.change_to(false);
                continue;
            }
            if now != p.last {
                // Only what the port does as one step.
                let entry = || now.pc == routine::FRAME_WAIT || now.pc == AFTER_TASK || objects::u32_at(&self.sys, now.task) & 0xFF_FFFF == now.pc;
                if now.pc < BIOS && entry() {
                    self.turns.run(now);
                }
                p.last = now;
            }
            if !p.stopped && stop(&Look { sys: &self.sys, changes: &self.changes, started: &self.turns.started }) {
                p.stopped = true;
                self.part = Some(p);
                return false;
            }
            p.stopped = false;
            if force::due(now.pc) {
                force::apply(&self.sys.m68k, &mut self.sys.bus);
            }
            self.rom.frame_step(&mut self.sys, &mut p.left);
            p.done += 1;
            p.compare(&self.sys, &mut self.changes, now);
        }
        let program = if self.in_rom { &mut self.rom } else { &mut self.prog };
        program.frame_end(&mut self.sys);
        self.frame += 1;
        true
    }

    /// Goes on with the frame with the port, to the end or until the ROM takes
    /// over.
    fn go_port(&mut self, p: &mut Part) {
        // What could not be done at the start of the frame, as soon as the
        // routine that was halfway ends.
        let copy = self.copy_due() && p.step.forced.is_empty();
        let mut pending = copy || p.step.original;
        while p.left.left > 0 {
            let mut left = p.left;
            let (turns, changes) = (&mut self.turns, &mut self.changes);
            self.prog.frame_run(&mut self.sys, &mut left, |sys| {
                if pending {
                    return false;
                }
                let cpu = &sys.m68k;
                let now = Ran { pc: cpu.pc & 0xFF_FFFF, task: cpu.a[6] & 0xFF_FFFF };
                // What the previous step changed.
                let last = p.last;
                p.compare(sys, changes, last);
                // Only the game (the BIOS goes by instructions), and not what
                // runs in the interrupt: it may come in here or halfway through
                // a routine.
                if now != last && now.pc < BIOS && cpu.sr.interrupt_mask() == 0 {
                    turns.run(now);
                }
                p.last = now;
                p.done += 1;
                true
            });
            p.left = left;
            if left.left == 0 {
                break;
            }
            pending = false;
            if copy {
                self.save(Some(p.clone()));
            }
            if p.step.original {
                self.change_to(true);
                p.done = 0;
                break;
            }
        }
        let last = p.last;
        p.compare(&self.sys, &mut self.changes, last);
    }

    /// Instructions done of the frame halfway.
    pub fn done(&self) -> Option<u32> {
        self.part.as_ref().map(|p| p.done)
    }

    /// Is the original ROM driving the 68000?
    pub fn in_rom(&self) -> bool {
        self.in_rom
    }

    /// Goes back to before the last instruction.
    pub fn back_instruction(&mut self) {
        if let Some(p) = self.part.as_ref().filter(|p| p.done > 0) {
            let (step, n) = (p.step.clone(), p.done - 1);
            self.back_to(self.frame);
            self.resume(step, n);
            return;
        }
        // The last one of the previous frame: how many it had must be counted.
        self.back_to(self.frame);
        let Some(step) = self.steps.back().cloned().filter(|_| self.frame > self.oldest()) else { return };
        let frame = self.frame - 1;
        self.back_to(frame);
        let mut n = 0u32;
        self.start(step.clone());
        self.go(|_| {
            n += 1;
            false
        });
        self.back_to(frame);
        self.resume(step, n.saturating_sub(1));
    }

    /// Does the first `n` instructions of a frame already played.
    fn resume(&mut self, step: Step, n: u32) {
        self.start(step);
        let mut seen = 0;
        self.go(|_| {
            seen += 1;
            seen > n
        });
    }

    pub fn changes(&self) -> &[Change] {
        &self.changes
    }

    fn save(&mut self, part: Option<Part>) {
        if self.copies.back().is_some_and(|c| c.frame == self.frame) {
            return;
        }
        let timing = if self.in_rom { self.rom.timing() } else { self.prog.timing() };
        let roms = Roms::take(&mut self.sys);
        let sys = self.sys.clone();
        roms.put(&mut self.sys);
        self.copies.push_back(Copy { frame: self.frame, sys, timing, turns: self.turns.clone(), original: self.in_rom, part });
        if self.copies.len() > COPIES {
            self.copies.pop_front();
            let first = self.copies[0].frame;
            self.steps.drain(..(first - self.first) as usize);
            self.first = first;
        }
    }

    /// First frame it can go back to.
    pub fn oldest(&self) -> u32 {
        self.copies.front().map_or(self.frame, Copy::from)
    }

    /// Goes back to frame `to` (or to the oldest one left).
    pub fn back_to(&mut self, to: u32) {
        let to = to.clamp(self.oldest(), self.frame);
        let Some(i) = self.copies.iter().rposition(|c| c.from() <= to) else { return };
        force::clear();
        let roms = Roms::take(&mut self.sys);
        self.copies.truncate(i + 1);
        let c = &self.copies[i];
        self.sys = c.sys.clone();
        roms.put(&mut self.sys);
        self.prog.set_timing(c.timing);
        self.rom.set_timing(c.timing);
        self.in_rom = c.original;
        self.part.clone_from(&c.part);
        self.turns.clone_from(&c.turns);
        self.prog.halted_at = None;
        self.frame = c.frame;
        self.steps.truncate((to - self.first) as usize);
        self.replay = self.source.clone().filter(|r| to < r.frames);
        // A copy from within the frame: first, what was left of it.
        if self.part.is_some() {
            self.go(|_| false);
        }
        while self.frame < to {
            let s = self.steps[(self.frame - self.first) as usize].clone();
            self.run(s);
            self.go(|_| false);
        }
        self.sys.audio_buffer.clear();
    }

    /// Does the last frame again, so that the chosen layers are seen.
    pub fn redraw(&mut self) {
        // The picture presented is that of the previous vblank: two are needed.
        let half = self.part.as_ref().map(|p| (p.step.clone(), p.done));
        let to = self.frame;
        let from = to.saturating_sub(2).max(self.oldest());
        let again: Vec<Step> = self.steps.iter().skip((from - self.first) as usize).take((to - from) as usize).cloned().collect();
        self.back_to(from);
        for s in again {
            self.start(s);
            self.go(|_| false);
        }
        if let Some((step, n)) = half {
            self.resume(step, n);
        }
        self.sys.audio_buffer.clear();
    }
}

/// What does not change and need not be copied.
struct Roms {
    gfx: Vec<u8>,
    c: Vec<Vec<u8>>,
    s: Vec<u8>,
    sfix: Vec<u8>,
    lo: Vec<u8>,
    m1: Vec<u8>,
    sm1: Vec<u8>,
    a: Vec<u8>,
    b: Vec<u8>,
}

impl Roms {
    fn take(s: &mut System) -> Self {
        use std::mem::take;
        Roms {
            gfx: take(&mut s.sprite_gfx_decoded),
            c: take(&mut s.c_roms),
            s: take(&mut s.s_rom),
            sfix: take(&mut s.bios_sfix),
            lo: take(&mut s.lo_rom),
            m1: take(&mut s.audio.m1_rom),
            sm1: take(&mut s.audio.sm1_rom),
            a: take(&mut s.audio.ym.adpcm_a_rom),
            b: take(&mut s.audio.ym.adpcm_b_rom),
        }
    }

    fn put(self, s: &mut System) {
        s.sprite_gfx_decoded = self.gfx;
        s.c_roms = self.c;
        s.s_rom = self.s;
        s.bios_sfix = self.sfix;
        s.lo_rom = self.lo;
        s.audio.m1_rom = self.m1;
        s.audio.sm1_rom = self.sm1;
        s.audio.ym.adpcm_a_rom = self.a;
        s.audio.ym.adpcm_b_rom = self.b;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A round split over two frames does not make anyone "start".
    #[test]
    fn turns_longer_than_a_frame() {
        let mut t = Turns::default();
        let r = |pc, task| Ran { pc, task };
        let turn = [r(routine::FRAME_WAIT, 1), r(AFTER_TASK, 1), r(0x5000, 2), r(AFTER_TASK, 2), r(0x6000, 3)];
        for i in 0..4 {
            for half in turn.chunks(3) {
                t.started.clear();
                half.iter().for_each(|&x| t.run(x));
                assert!(i < 1 || t.started.is_empty(), "round {i}: {:?}", t.started);
            }
        }
        t.started.clear();
        [r(routine::FRAME_WAIT, 1), r(AFTER_TASK, 1), r(0x7000, 2)].into_iter().for_each(|x| t.run(x));
        assert_eq!(t.started, [r(0x7000, 2)]);
    }

    /// Going back and on gives exactly the same. With the ROM and a recording:
    /// `MSLUG_TEST_REPLAY=file cargo test -p mslug-debug -- --ignored`.
    #[test]
    #[ignore = "needs the ROM"]
    fn back_is_exact() {
        // vblank on time and as in old recordings.
        [true, false].into_iter().for_each(back_with);
    }

    fn back_with(live: bool) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut replay = Replay::load(Path::new(&std::env::var("MSLUG_TEST_REPLAY").unwrap())).unwrap();
        replay.live = live;
        let mut m = Machine::new(&root.join("internal/mslug.zip"), &root.join("internal/bios.zip"), Boot::Game, Some(replay)).unwrap();
        let idle = Inputs { p1: 0xFF, p2: 0xFF, start_select: 0xFF, coin: 0xFF };
        type Seen = (u32, Vec<u8>, Vec<u32>, u64, Turns);
        let see = |m: &Machine| -> Seen { (m.frame, m.sys.bus.work_ram.to_vec(), m.sys.render_frame_pixels(), m.sys.master_cycles, m.turns.clone()) };
        while m.frame < 3000 {
            m.step(idle);
        }
        let mut seen = Vec::new();
        for _ in 0..400 {
            seen.push(see(&m));
            m.step(idle);
        }
        for back in [3399, 3397, 3380, 3250, 3001] {
            m.back_to(back);
            assert!(see(&m) == seen[back as usize - 3000], "back to {back}");
            m.redraw();
            assert!(see(&m) == seen[back as usize - 3000], "redraw {back}");
            for _ in 0..70.min(3399 - back) {
                m.step(idle);
                assert!(see(&m) == seen[m.frame as usize - 3000], "de {back} a {}", m.frame);
            }
        }
    }

    /// The ROM gives the same as the port, instruction by instruction or in one
    /// go, and it can switch back and forth between the two.
    #[test]
    #[ignore = "needs the ROM"]
    fn rom_is_exact() {
        [true, false].into_iter().for_each(rom_with);
    }

    fn rom_with(live: bool) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut replay = Replay::load(Path::new(&std::env::var("MSLUG_TEST_REPLAY").unwrap())).unwrap();
        replay.live = live;
        let mut m = Machine::new(&root.join("internal/mslug.zip"), &root.join("internal/bios.zip"), Boot::Game, Some(replay)).unwrap();
        let idle = Inputs { p1: 0xFF, p2: 0xFF, start_select: 0xFF, coin: 0xFF };
        while m.frame < 3000 {
            m.step(idle);
        }
        m.use_rom = true;
        type Seen = (u32, Vec<u8>, [u32; 8], [u32; 8], u32, u64);
        let see = |m: &Machine| -> Seen {
            let c = &m.sys.m68k;
            (m.frame, m.sys.bus.work_ram.to_vec(), c.d, c.a, c.pc, m.sys.master_cycles)
        };
        let mut seen = Vec::new();
        for _ in 0..90 {
            seen.push(see(&m));
            m.step(idle);
        }
        assert!(m.in_rom());
        // A trozos.
        m.back_to(3040);
        m.begin(idle);
        let mut walk = Vec::new();
        for i in 1..=500 {
            assert!(!m.go(|_| true));
            assert_eq!(m.done(), Some(i - 1));
            walk.push(see(&m));
        }
        for i in (0..walk.len() - 1).rev().take(40) {
            m.back_instruction();
            assert!(see(&m) == walk[i], "instruction {i}");
        }
        m.redraw();
        assert!(see(&m) == walk[walk.len() - 41]);
        m.step(idle);
        assert!(see(&m) == seen[41], "end the frame halfway");
        // The last instruction of the previous frame and forward again.
        m.back_instruction();
        assert_eq!(m.frame, 3040);
        m.go(|_| false);
        assert!(see(&m) == seen[41]);
        // Back to the port, without going through anything unported.
        let missing = mslug_bridge::unported(m.prog.unported.hits()).len();
        m.use_rom = false;
        for _ in 0..200 {
            m.step(idle);
            assert!(m.turns.started.len() < 40);
        }
        assert!(!m.in_rom());
        assert_eq!(mslug_bridge::unported(m.prog.unported.hits()).len(), missing);
        m.back_to(3041);
        assert!(m.in_rom() && see(&m) == seen[41]);
    }
}

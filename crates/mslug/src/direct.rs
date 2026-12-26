//! `mslug direct`: calls each ported routine directly and compares it with the
//! ROM (RAM, palette, VRAM, command to the Z80 and own cycles), without having
//! to play up to it.
//!
//! 1. Plays the six missions for a while and saves real states (right when the
//!    scheduler is about to call a task).
//! 2. Puts the routine in that task, or in a freshly created child, and lets it
//!    run several steps: if it moves on to another routine, it follows that
//!    one.
//! 3. To take both sides of each branch, it looks at which value the ROM
//!    compares before each `bcc` (`tst`, `cmpi`, `btst`, `move`) and in other
//!    attempts starts with that value changed. The states that uncover a new
//!    side are saved to go on from them.
//!
//! The states are partly made up: a failure here may come from a value that is
//! impossible in the game, and must be looked into. What matches, matches.

use anyhow::Result;
use mslug_bridge::cyclecase::{run_port, save_case, PortRun};
use mslug_bridge::system::{CpuMachine, SYSTEM_PORTS};
use mslug_game::layout::task as T;
use neogeo_hw::cpu::m68k::{Bus, Cpu};
use neogeo_hw::NeoGeoBus;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

pub struct Opts {
    /// List of routines already checked (they are skipped).
    pub known: Option<PathBuf>,
    pub entries: Vec<String>,
    pub tries: u32,
    pub steps: u32,
    pub seed: u64,
    pub threads: usize,
    /// Tally in the format of `MSLUG_CYCLES_OUT`.
    pub out: Option<PathBuf>,
    /// Show the branch sides not taken.
    pub missing: bool,
    /// Recordings to get more states from.
    pub replays: Vec<PathBuf>,
    /// Folder where to leave the first bad case of each routine, for
    /// `mslug cycles --path`.
    pub cases: Option<PathBuf>,
}

/// `SchedulerDispatch…`: chooses the mission's list (see `verify_system`).
const MISSION_SELECT: u32 = 0x00_1452;
/// Cycles per frame.
const FRAME: i64 = 202_752;
/// ROM instructions per call before giving it up.
const MAX_STEPS: u32 = 120_000;
/// Cycles per call beyond which the data is impossible (in the game a routine
/// does not exceed one frame).
const MAX_CYCLES: u32 = 150_000;
/// Seconds per routine beyond which it warns.
const SLOW: u64 = 15;
/// Calls to each routine already checked, to get states.
const SEED_TRIES: u32 = 8;
/// States kept per routine.
const CORPUS: usize = 48;

/// Mark of the `Operand`s that are a pointer to be swapped for another.
const POINTER: u32 = 0xDEAD_BEEF;

static SEEN_PANICS: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

#[derive(Clone)]
struct State {
    cpu: Cpu,
    bus: NeoGeoBus,
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 8
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }
}

/// Value that decides a branch: address, size and what it is compared with.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Operand {
    addr: u32,
    size: u32,
    with: u32,
    bit: bool,
}

#[derive(Default)]
struct Report {
    calls: u64,
    bad_cycles: u64,
    first_cycles: Option<(u32, u32)>,
    bad_state: u64,
    first_state: Option<String>,
    lost: u64,
    /// Calls with data on which the original itself hangs.
    hopeless: u64,
    /// Why it was impossible the first time.
    why: Option<String>,
    /// Branches of the routine itself: address → sides seen (bit 0 not taken,
    /// bit 1 taken).
    sides: BTreeMap<u32, u8>,
}

fn in_ram(a: u32) -> bool {
    (0x10_0000..0x10_F000).contains(&a)
}

/// Starting states: of any task, of each routine's family (`slug_fire` and
/// `slug_crouch` belong to `slug`) and of the same Rust function.
#[derive(Default)]
struct Donors {
    any: Vec<State>,
    family: HashMap<&'static str, Vec<State>>,
    same: HashMap<&'static str, Vec<State>>,
}

fn family(rust: &'static str) -> &'static str {
    let m = rust.strip_prefix("system::").unwrap_or(rust);
    m.split(['_', ':']).next().unwrap_or(m)
}

/// What it plays: one of the six missions or a recording.
enum Game<'a> {
    Mission(u8),
    Replay(&'a PathBuf),
}

/// Plays and saves states, further and further apart.
fn play(rom: &PathBuf, game: &Game, wanted: &HashSet<&'static str>) -> Result<Donors> {
    let mut sys = crate::load(rom)?;
    let (mission, mut replay) = match game {
        Game::Mission(m) => (Some(*m), None),
        Game::Replay(p) => (None, crate::load_replay(Some(p.as_path()))?),
    };
    let mut fz = crate::Fuzz::new(u64::from(mission.unwrap_or(0)) + 11);
    let entries: HashMap<u32, &'static str> = SYSTEM_PORTS.iter().map(|p| (p.entry, p.rust)).collect();
    let families: HashSet<&str> = wanted.iter().map(|w| family(w)).collect();
    let mut calls: HashMap<&'static str, (u32, u32)> = HashMap::new();
    let (mut started, mut due) = (false, u32::MAX);
    let mut out = Donors::default();
    let frames = if replay.is_some() { 40_000 } else { 6000 };
    for f in 0..frames {
        match replay.as_mut() {
            Some(r) => {
                r.apply(&mut sys, f);
            }
            None => fz.inputs(&mut sys, f),
        };
        if started && mission.is_some() {
            sys.bus.write8(0x10_04C7, 0x13);
        }
        let mut budget = FRAME;
        while budget > 0 {
            let pc = sys.m68k.pc & 0xFF_FFFF;
            if pc == MISSION_SELECT && !started {
                started = true;
                due = f + 500;
                if let Some(m) = mission {
                    sys.bus.write8(mslug_game::layout::msg_select::SAVED_INDEX, m);
                }
            }
            if let Some(&rust) = entries.get(&pc) {
                let t = sys.m68k.a[6] & 0xFF_FFFF;
                let task = in_ram(t) && t & 1 == 0 && sys.bus.read32(t) & 0xFF_FFFF == pc;
                let mut keep = |key: &'static str, max: u32| {
                    let c = calls.entry(key).or_default();
                    c.0 += 1;
                    // The 1st, the 5th, the 25th…
                    let due = c.1 < max && c.0 == 5u32.pow(c.1);
                    c.1 += u32::from(due);
                    due
                };
                let state = || State { cpu: sys.m68k.clone(), bus: sys.bus.clone() };
                if wanted.contains(rust) && keep(rust, 5) {
                    out.same.entry(rust).or_default().push(state());
                }
                if task && families.contains(family(rust)) && keep(family(rust), 7) {
                    out.family.entry(family(rust)).or_default().push(state());
                }
                if f >= due && t >= T::POOL && task {
                    out.any.push(state());
                    due = f + 211;
                }
            }
            budget -= i64::from(sys.step());
        }
    }
    Ok(out)
}

/// Value looked at by the instruction at `pc`, if it leaves flags for a branch.
fn operand(cpu: &Cpu, bus: &mut NeoGeoBus) -> Option<Operand> {
    let pc = cpu.pc & 0xFF_FFFF;
    let op = bus.read16(pc);
    let mut at = pc + 2;
    let (size, with, bit) = match op >> 8 {
        0x4A if op >> 6 & 3 != 3 => (1 << (op >> 6 & 3), 0, false),
        0x0C if op >> 6 & 3 != 3 => {
            let size = 1 << (op >> 6 & 3);
            let v = if size == 4 { bus.read32(at) } else { u32::from(bus.read16(at)) };
            at += if size == 4 { 4 } else { 2 };
            (size, v, false)
        }
        0x08 if op >> 6 & 3 == 0 => {
            let n = bus.read16(at) & 7;
            at += 2;
            (1, 1 << n, true)
        }
        0x10..=0x3F if op >> 6 & 7 == 0 => ([0, 1, 4, 2][usize::from(op >> 12)], 0, false),
        _ => return None,
    };
    let r = usize::from(op & 7);
    let addr = match op >> 3 & 7 {
        2 => cpu.a[r],
        5 => cpu.a[r].wrapping_add(bus.read16(at) as i16 as u32),
        7 if r == 1 => bus.read32(at),
        _ => return None,
    } & 0xFF_FFFF;
    (in_ram(addr) && (size == 1 || addr & 1 == 0)).then_some(Operand { addr, size, with, bit })
}

/// Task field read into a data register (`move.b/w d(An),Dn` or
/// `(An,Dm.w),Dn`): if it hangs later, it may be an index outside the table.
fn index_field(cpu: &Cpu, bus: &mut NeoGeoBus) -> Option<Operand> {
    let pc = cpu.pc & 0xFF_FFFF;
    let op = bus.read16(pc);
    let size = match op & 0xF1C0 {
        0x1000 => 1,
        0x3000 => 2,
        _ => return None,
    };
    let base = cpu.a[usize::from(op & 7)];
    let ext = bus.read16(pc + 2);
    let addr = match op >> 3 & 7 {
        5 => base.wrapping_add(ext as i16 as u32),
        6 if ext & 0x8800 == 0 => base.wrapping_add(cpu.d[usize::from(ext >> 12 & 7)] as i16 as u32).wrapping_add(ext as i8 as u32),
        _ => return None,
    } & 0xFF_FFFF;
    (in_ram(addr) && (size == 1 || addr & 1 == 0)).then_some(Operand { addr, size, with: 1, bit: false })
}

/// Changes the value so that the branch has a chance to go the other way.
fn flip(bus: &mut NeoGeoBus, o: Operand, rng: &mut Rng) {
    let old = (0..o.size).fold(0u32, |v, k| v << 8 | u32::from(bus.read8(o.addr + k)));
    let v = if o.bit {
        old ^ o.with
    } else if o.size == 4 {
        [T::NIL, 0x10_0440, 0x10_04E0, 0, 0x400, o.with][rng.below(6)]
    } else {
        match rng.below(8) {
            0 | 1 => o.with,
            2 | 3 => o.with.wrapping_add(1),
            4 | 5 => o.with.wrapping_sub(1),
            6 => old ^ 1 << rng.below(8 * o.size as usize),
            _ => rng.next() as u32,
        }
    };
    for k in 0..o.size {
        bus.write8(o.addr + k, (v >> (8 * (o.size - 1 - k))) as u8);
    }
}

/// Puts in a pointer field what another task of another state has in the same
/// field (an entity, a ROM table...).
fn borrow_pointer(bus: &mut NeoGeoBus, addr: u32, base: &[&State], rng: &mut Rng) {
    // First fixed slot (players, Slug...) aligned with the others.
    const FIRST: u32 = T::POOL - 13 * T::SIZE;
    let field = addr.wrapping_sub(FIRST) % T::SIZE;
    for _ in 0..200 {
        let other = base[rng.below(base.len())];
        // Half of the time, the same task of the other state.
        let at = if rng.one_in(2) { addr } else { FIRST + T::SIZE * rng.below(T::POOL_COUNT as usize + 13) as u32 + field };
        let at = (at & 0xFFFF) as usize;
        let v = other.bus.work_ram.get(at..at + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
        if v & 1 == 0 && ((0x1000..0x30_0000).contains(&v)) {
            bus.write32(addr, v);
            return;
        }
    }
}

/// Noise: registers with plausible values and some single field of the task.
fn noise(s: &mut State, rng: &mut Rng) {
    if rng.one_in(2) {
        for r in 0..8 {
            if rng.one_in(3) {
                s.cpu.d[r] = match rng.below(5) {
                    0 => 0,
                    1 => rng.below(16) as u32,
                    2 => rng.below(320) as u32,
                    3 => (rng.below(64) as i32 - 32) as u32,
                    _ => rng.next() as u32 & 0xFFFF,
                };
            }
        }
        for r in 0..4 {
            if rng.one_in(3) {
                s.cpu.a[r] = [s.cpu.a[6], 0x10_0440, 0x10_04E0, T::POOL + T::SIZE * rng.below(40) as u32][rng.below(4)];
            }
        }
        s.cpu.sr.0 = s.cpu.sr.0 & !0x1F | rng.next() as u16 & 0x1F;
    }
    let t = s.cpu.a[6] & 0xFF_FFFF;
    if rng.one_in(2) {
        // Position relative to the players.
        for (field, span) in [(0x22u32, 400), (0x24, 300)] {
            let v = s.bus.read16(0x10_0440 + field).wrapping_add(rng.below(span) as u16).wrapping_sub(span as u16 / 2);
            s.bus.write16(t + field, v);
        }
    }
    for _ in 0..rng.below(3) {
        let a = t + 0x1E + rng.below(0x80) as u32;
        // Without touching what looks like a pointer.
        let long = s.bus.read32(a & !3);
        if !(0x1000..0x30_0000).contains(&long) && long != T::NIL {
            s.bus.write8(a, [0, 1, 0xFF, 0x80, rng.next() as u8][rng.below(5)]);
        }
    }
}

/// Routines left unchecked because of a failure of the tool.
static TOOL_FAILURES: AtomicUsize = AtomicUsize::new(0);

/// A freshly created child of the current task, with routine `entry`.
fn fresh(s: &mut State, entry: u32) {
    // The previous call of this thread may have used up the limit.
    mslug_bridge::system::reset_accesses();
    let t = s.cpu.a[6];
    let o = {
        let mut m = CpuMachine { cpu: &mut s.cpu, bus: &mut s.bus, cycles: 0, halted: None, spent: 0, nested: Vec::new(), hw: None };
        mslug_game::system::tasks::spawn(&mut m, entry, t)
    };
    for f in [0x22, 0x24] {
        let v = s.bus.read16(t + f);
        s.bus.write16(o + f, v);
    }
    s.cpu.a[6] = o;
}

struct Outcome {
    after: Option<State>,
    operands: Vec<Operand>,
    news: bool,
}

/// A call: the Rust function and the ROM from the same state.
fn check(s: &State, rep: &mut Report, deep: &mut HashMap<u32, u8>, cases: Option<&Path>) -> Outcome {
    let mut r = s.clone();
    let mut o = s.clone();
    let mut out = Outcome { after: None, operands: Vec::new(), news: false };
    let port = catch_unwind(AssertUnwindSafe(|| run_port(&mut r.cpu, &mut r.bus))).ok().flatten();
    // Without the port returning, the ROM runs up to the limit.
    let end = if port.is_some() { (r.cpu.pc & 0xFF_FFFF, r.cpu.a[7]) } else { (u32::MAX, 0) };
    let base = s.cpu.a[7];
    let mut last: Option<Operand> = None;
    let (mut reached, mut crashed) = (false, false);
    // Exception handlers (address error, illegal, `trap`...).
    let traps: Vec<u32> = (2..12).chain(32..48).map(|v| o.bus.read32(4 * v) & 0xFF_FFFF).collect();
    // Last pointers read from memory, in case one is to blame.
    let mut pointers: Vec<Operand> = Vec::new();
    // Last fields read into a register: table indices.
    let mut fields: Vec<Operand> = Vec::new();
    let mut last_pc = 0;
    let mut trail = std::collections::VecDeque::new();
    for _ in 0..MAX_STEPS {
        let pc = o.cpu.pc & 0xFF_FFFF;
        let op = o.bus.read16(pc);
        last_pc = pc;
        // Trail of jumps, to know how the hang was reached.
        if op & 0xF000 == 0x6000 || op & 0xFF80 == 0x4E80 || op == 0x4E75 {
            if trail.len() == 6 {
                trail.pop_front();
            }
            trail.push_back(pc);
        }
        let sp = o.cpu.a[7];
        let cond = op & 0xF000 == 0x6000 && op >> 8 > 0x61;
        if !cond {
            if let Some(x) = operand(&o.cpu, &mut o.bus) {
                last = Some(x);
            } else if op != 0x4E75 {
                last = None;
            }
        } else if let Some(x) = last {
            if out.operands.len() < 400 {
                out.operands.push(x);
            }
        }
        if op & 0xF1F8 == 0x2068 {
            // `movea.l d16(An),Am`.
            let d = o.bus.read16(pc + 2) as i16;
            let addr = o.cpu.a[usize::from(op & 7)].wrapping_add_signed(i32::from(d)) & 0xFF_FFFF;
            if in_ram(addr) && addr & 1 == 0 {
                pointers.push(Operand { addr, size: 4, with: POINTER, bit: false });
            }
        }
        if let Some(f) = index_field(&o.cpu, &mut o.bus) {
            fields.push(f);
        }
        o.cpu.step(&mut o.bus);
        if cond {
            let len = if op & 0xFF == 0 { 4 } else { 2 };
            let side = if o.cpu.pc & 0xFF_FFFF == pc + len { 1 } else { 2 };
            let seen = deep.entry(pc).or_default();
            out.news |= *seen & side == 0;
            *seen |= side;
            if sp == base {
                *rep.sides.entry(pc).or_default() |= side;
            }
        }
        if mslug_bridge::cycles::at_end(&o.cpu, end) {
            reached = true;
            break;
        }
        // Exception (odd or impossible pointer): the handler given by the
        // header's vector.
        let pc = o.cpu.pc & 0xFF_FFFF;
        if pc < 0x100 || pc != 0 && traps.contains(&pc) {
            crashed = true;
            break;
        }
        // Search of an entity's palette (`$0029A8`): it never has more than
        // three (`$0029F2` does not give the fourth), and with garbage in that
        // counter the loop reads outside the entity.
        if pc == 0x00_29A8 && o.bus.read16(o.cpu.a[6].wrapping_add(0x1E) & 0xFF_FFFF) > 3 {
            crashed = true;
            break;
        }
    }
    let long = !reached && !crashed && port.is_none();
    if crashed || long {
        rep.hopeless += 1;
        rep.why.get_or_insert_with(|| format!("{} after ${last_pc:06X} ({:06X?}; a1 {:06X} a2 {:06X} d2 {:X})", if crashed { "exception" } else { "does not end" }, trail, o.cpu.a[1], o.cpu.a[2], o.cpu.d[2]));
        out.operands.extend(pointers.iter().rev().take(3));
        out.operands.extend(fields.iter().rev().take(6));
        return out;
    }
    let Some(PortRun { spent, inner, nested, hw }) = port else { return out };
    if spent + inner > MAX_CYCLES && !reached {
        // An impossible counter (65 536 rounds).
        rep.hopeless += 1;
        rep.why.get_or_insert_with(|| format!("{} cycles", spent + inner));
        return out;
    }
    if !reached {
        rep.lost += 1;
        rep.first_state.get_or_insert_with(|| format!("the ROM does not reach ${:06X} (it is at ${:06X})", end.0, o.cpu.pc & 0xFF_FFFF));
        return out;
    }
    rep.calls += 1;
    let (own, own_hw) = mslug_bridge::cycles::original_own_hw(s.cpu.clone(), s.bus.clone(), end, &nested, spent);
    match own {
        // With the total right, each hardware access must fall on its cycle.
        Some(c) if c == spent => mslug_bridge::cycles::record_hw(s.cpu.pc & 0xFF_FFFF, &own_hw, &hw),
        c => {
            rep.bad_cycles += 1;
            if let (None, Some(d)) = (rep.first_cycles, cases) {
                let _ = save_case(d, rep.calls as u32, c.unwrap_or(0), &s.cpu, &s.bus);
            }
            rep.first_cycles.get_or_insert((c.unwrap_or(0), spent));
        }
    }
    let sp = (base & 0xFFFF) as usize;
    let stack = |i: usize| (sp.saturating_sub(0x800)..sp).contains(&i);
    let ram = (0..o.bus.work_ram.len()).find(|&i| o.bus.work_ram[i] != r.bus.work_ram[i] && !stack(i));
    let diff = if let Some(i) = ram {
        Some(format!("RAM ${:06X} antes={:02X} rom={:02X} rust={:02X} (a6 ${:06X})", 0x10_0000 + i, s.bus.work_ram[i], o.bus.work_ram[i], r.bus.work_ram[i], s.cpu.a[6]))
    } else if o.bus.palette_ram != r.bus.palette_ram {
        Some("palette".into())
    } else if o.bus.lspc.vram[..] != r.bus.lspc.vram[..] {
        Some("VRAM".into())
    } else if o.bus.sound_latch != r.bus.sound_latch {
        Some("command to the Z80".into())
    } else {
        None
    };
    if let Some(d) = diff {
        rep.bad_state += 1;
        rep.first_state.get_or_insert(d);
    }
    out.after = Some(o);
    out
}

/// A call without comparing: only for what it leaves.
fn only_port(s: &State) -> Outcome {
    let mut r = s.clone();
    let ok = catch_unwind(AssertUnwindSafe(|| run_port(&mut r.cpu, &mut r.bus))).ok().flatten().is_some();
    Outcome { after: ok.then_some(r), operands: Vec::new(), news: false }
}

fn explore(entry: u32, base: &[&State], related: usize, o: &Opts, tries: u32, cases: Option<&Path>, seed: bool, index: &HashSet<u32>) -> (Report, Vec<(u32, State)>) {
    let mut rng = Rng((u64::from(entry) << 20 ^ o.seed).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut rep = Report::default();
    let mut deep = HashMap::new();
    let mut corpus: Vec<(State, Vec<Operand>, bool)> = Vec::new();
    let mut next: Vec<(u32, State)> = Vec::new();
    let mut handed: HashMap<u32, usize> = HashMap::new();
    for n in 0..tries {
        let only_bad = corpus.iter().all(|c| c.2);
        let from = if corpus.is_empty() || rng.one_in(if only_bad { 2 } else { 3 }) { None } else { Some(rng.below(corpus.len())) };
        let mut s = match from {
            Some(k) => {
                let (s, ops, _) = &corpus[k];
                let mut s = s.clone();
                for _ in 0..1 + rng.below(3) {
                    if ops.is_empty() {
                        continue;
                    }
                    let op = ops[rng.below(ops.len())];
                    if op.with == POINTER {
                        borrow_pointer(&mut s.bus, op.addr, base, &mut rng);
                    } else {
                        flip(&mut s.bus, op, &mut rng);
                    }
                }
                s
            }
            None => {
                // Those of its family go first and come up half of the time.
                let k = if related > 0 && !rng.one_in(3) { rng.below(related) } else { (n as usize + rng.below(3)) % base.len() };
                let mut s = base[k].clone();
                if rng.one_in(if k < related { 4 } else { 1 }) && in_ram(s.cpu.a[6]) {
                    fresh(&mut s, entry);
                }
                s
            }
        };
        s.cpu.pending_irq = 0;
        if n as usize >= base.len() && rng.one_in(2) {
            noise(&mut s, &mut rng);
        }
        for _ in 0..if seed { 2 } else { o.steps } {
            let t = s.cpu.a[6] & 0xFF_FFFF;
            if !in_ram(t) || t & 1 != 0 {
                break;
            }
            s.cpu.pc = entry;
            s.bus.write32(t, entry);
            let r = if seed { only_port(&s) } else { check(&s, &mut rep, &mut deep, cases) };
            // The states it hangs on are only useful for fixing one of their
            // pointers: a few, so that they do not hide the others.
            let crashed = r.after.is_none();
            let room = if crashed { corpus.iter().filter(|c| c.2).count() < 6 } else { corpus.len() < CORPUS };
            if (r.news || corpus.is_empty()) && room && !r.operands.is_empty() {
                let ops: BTreeSet<Operand> = r.operands.iter().copied().collect();
                corpus.push((s.clone(), ops.into_iter().collect(), crashed));
            }
            let Some(after) = r.after else { break };
            // The task may go on in another routine, and have created children.
            let mut a = after;
            a.cpu.a[7] = s.cpu.a[7];
            a.cpu.a[6] = s.cpu.a[6];
            let h = a.bus.read32(t) & 0xFF_FFFF;
            for k in 0..T::POOL_COUNT {
                let c = T::POOL + k * T::SIZE;
                let ch = a.bus.read32(c) & 0xFF_FFFF;
                if ch != entry && ch != s.bus.read32(c) & 0xFF_FFFF && index.contains(&ch) {
                    let seen = handed.entry(ch).or_default();
                    if *seen < 6 {
                        *seen += 1;
                        let mut child = a.clone();
                        child.cpu.a[6] = c;
                        next.push((ch, child));
                    }
                }
            }
            if h != entry {
                break;
            }
            s = a;
        }
    }
    (rep, next)
}

pub fn run(rom: &PathBuf, o: &Opts) -> Result<()> {
    mslug_bridge::system::set_mode(false, true);
    if let Some(d) = &o.cases {
        std::fs::create_dir_all(d)?;
    }
    let known: HashSet<u32> = match &o.known {
        Some(p) => std::fs::read_to_string(p)?.lines().filter_map(|l| u32::from_str_radix(l.split(' ').next()?, 16).ok()).collect(),
        None => HashSet::new(),
    };
    let wanted: Vec<u32> = SYSTEM_PORTS
        .iter()
        .filter(|p| !known.contains(&p.entry) && mslug_bridge::cyclecase::matches(&o.entries, p.entry, p.original))
        .map(|p| p.entry)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let index: HashSet<u32> = wanted.iter().copied().collect();
    // Those already checked are only called (a little) so that they leave ready
    // the tasks of those being looked at.
    let seeds: Vec<u32> = known.iter().copied().filter(|e| SYSTEM_PORTS.iter().any(|p| p.entry == *e)).collect();
    let names: HashMap<u32, &'static str> = SYSTEM_PORTS.iter().map(|p| (p.entry, p.rust)).collect();
    let rusts: HashSet<&'static str> = wanted.iter().map(|e| names[e]).collect();
    let mut list: Vec<Game> = (0..6).map(Game::Mission).collect();
    list.extend(o.replays.iter().map(Game::Replay));
    let games: Vec<Result<Donors>> = std::thread::scope(|sc| {
        let rusts = &rusts;
        let h: Vec<_> = list.iter().map(|g| sc.spawn(move || play(rom, g, rusts))).collect();
        h.into_iter().map(|h| h.join().expect("game")).collect()
    });
    let mut donors = Donors::default();
    for g in games {
        let g = g?;
        donors.any.extend(g.any);
        for (k, v) in g.family {
            donors.family.entry(k).or_default().extend(v);
        }
        for (k, v) in g.same {
            donors.same.entry(k).or_default().extend(v);
        }
    }
    anyhow::ensure!(!donors.any.is_empty(), "no game has given states");
    eprintln!("{} routines; states: {} of any task, {} of their family, {} of their same function", wanted.len(), donors.any.len(),
              donors.family.values().map(Vec::len).sum::<usize>(), donors.same.values().map(Vec::len).sum::<usize>());
    std::panic::set_hook(Box::new(|i| {
        // Those with impossible data are of no interest; where the others are
        // is.
        let at = i.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        if SEEN_PANICS.lock().is_ok_and(|mut s| s.insert(at.clone())) {
            eprintln!("panic at {at}: {}", i.payload().downcast_ref::<String>().map(String::as_str).or(i.payload().downcast_ref::<&str>().copied()).unwrap_or("?"));
        }
    }));

    let reports: Mutex<BTreeMap<u32, Report>> = Mutex::default();
    // Second round: with the states left by the routines that lead to each one
    // (the task already prepared by whoever creates it).
    let mut handed: HashMap<u32, Vec<State>> = HashMap::new();
    for round in 0..4 {
        // The first one, only those already checked, with a short time limit.
        mslug_bridge::system::limit_spent(if round == 0 { 2 * MAX_CYCLES } else { 4_000_000 });
        let jobs: Vec<u32> = if round == 0 { seeds.clone() } else { wanted.iter().copied().filter(|e| round == 1 || handed.contains_key(e)).collect() };
        let at = AtomicUsize::new(0);
        let found: Mutex<Vec<(u32, u32, State)>> = Mutex::default();
        let running: Mutex<BTreeMap<u32, std::time::Instant>> = Mutex::default();
        let left = AtomicUsize::new(jobs.len());
        std::thread::scope(|sc| {
            // Watchdog: which routine does not end.
            sc.spawn(|| {
                let mut told = HashSet::new();
                while left.load(Ordering::Relaxed) > 0 {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    for (e, since) in running.lock().expect("running").iter() {
                        if since.elapsed().as_secs() >= SLOW && told.insert(*e) {
                            eprintln!("${e:06X} has been running for more than {SLOW} s");
                        }
                    }
                }
            });
            for _ in 0..o.threads {
                sc.spawn(|| loop {
                    let Some(&e) = jobs.get(at.fetch_add(1, Ordering::Relaxed)) else { break };
                    running.lock().expect("running").insert(e, std::time::Instant::now());
                    let mut from: Vec<&State> = Vec::new();
                    from.extend(handed.get(&e).into_iter().flatten());
                    if round <= 1 {
                        from.extend(donors.same.get(names[&e]).into_iter().flatten());
                        from.extend(donors.family.get(family(names[&e])).into_iter().flatten());
                    }
                    let related = from.len();
                    if round <= 1 {
                        from.extend(&donors.any);
                    }
                    let seed = !index.contains(&e);
                    let (tries, cases) = if seed { (SEED_TRIES, None) } else { (o.tries, o.cases.as_deref()) };
                    let done = catch_unwind(AssertUnwindSafe(|| explore(e, &from, related, o, tries, cases, seed, &index)));
                    let (rep, next) = done.unwrap_or_else(|_| {
                        eprintln!("${e:06X}: the tool failed with this routine");
                        TOOL_FAILURES.fetch_add(1, Ordering::Relaxed);
                        Default::default()
                    });
                    running.lock().expect("running").remove(&e);
                    left.fetch_sub(1, Ordering::Relaxed);
                    found.lock().expect("states").extend(next.into_iter().map(|(to, s)| (to, e, s)));
                    if seed {
                        continue;
                    }
                    let mut all = reports.lock().expect("report");
                    let r = all.entry(e).or_default();
                    r.calls += rep.calls;
                    r.bad_state += rep.bad_state;
                    r.lost += rep.lost;
                    r.hopeless += rep.hopeless;
                    r.why = r.why.take().or(rep.why);
                    r.bad_cycles += rep.bad_cycles;
                    r.first_cycles = r.first_cycles.or(rep.first_cycles);
                    r.first_state = r.first_state.take().or(rep.first_state);
                    for (pc, s) in rep.sides {
                        *r.sides.entry(pc).or_default() |= s;
                    }
                });
            }
        });
        handed.clear();
        let mut found = found.into_inner().expect("states");
        // Also by who leaves it: it must not depend on which thread ends first.
        found.sort_by_key(|(e, from, _)| (*e, *from));
        for (e, _, s) in found {
            let v = handed.entry(e).or_default();
            if v.len() < 24 {
                v.push(s);
            }
        }
    }
    let reports = reports.into_inner().expect("report");
    let failures = TOOL_FAILURES.load(Ordering::Relaxed);
    anyhow::ensure!(failures == 0, "the tool failed on {failures} routines: the pass is not valid");

    let (mut ok, mut full, mut sides, mut total) = (0, 0, 0, 0);
    let mut out = String::new();
    for (e, r) in &reports {
        let name = mslug_bridge::symbols::describe(*e);
        let seen: u32 = r.sides.values().map(|s| s.count_ones()).sum();
        let of = 2 * r.sides.len() as u32;
        (sides, total) = (sides + seen, total + of);
        let clean = r.calls > 0 && r.bad_cycles == 0 && r.bad_state == 0 && r.lost == 0;
        ok += u32::from(clean);
        full += u32::from(clean && seen == of);
        if !clean {
            let (a, b) = r.first_cycles.unwrap_or_default();
            println!("{e:06X} calls {} cycles≠ {} ({a} {b}) state≠ {} lost {} impossible {} | {} | {name}", r.calls, r.bad_cycles, r.bad_state, r.lost, r.hopeless, r.first_state.as_deref().or(if r.calls == 0 { r.why.as_deref() } else { None }).unwrap_or("-"));
        }
        if o.missing && seen < of {
            let l: Vec<String> = r.sides.iter().filter(|(_, s)| **s != 3).map(|(pc, s)| format!("{pc:06X}{}", if *s == 1 { "→" } else { "↓" })).collect();
            println!("{e:06X} not taken: {} | {name}", l.join(" "));
        }
        // Only what matches completely counts as exact on the list.
        if r.calls > 0 {
            let bad = r.bad_cycles + r.bad_state + r.lost;
            let (a, b) = r.first_cycles.unwrap_or_default();
            out += &format!("{e:06X} {} {} {bad} {a} {b} {name}\n", r.calls, r.calls);
        }
    }
    if let Some(p) = &o.out {
        std::fs::write(p, out)?;
    }
    print!("{}", mslug_bridge::cycles::report_hw(usize::MAX));
    println!("total: {} routines, {ok} without any difference ({full} with both sides of all their branches); {sides} of {total} branch sides taken", reports.len());
    Ok(())
}

//! Timing test cases per function: capture real calls to the ported routines
//! and check afterwards, one by one and in seconds, that the Rust function
//! counts (`m.spend`) the same cycles as the original.
//!
//! **Capture** (in any run: `mslug-sdl`, `mslug play`...):
//!
//! - `MSLUG_CYCLES_CAPTURE=dir`: saves in `dir/ENTRY.cases` the machine state
//!   (registers, RAM, palette, backup RAM, VRAM) before some calls to each
//!   routine of [`crate::system::SYSTEM_PORTS`].
//! - `MSLUG_CYCLES_ENTRIES=...`: only those routines (hex addresses or ranges,
//!   or parts of the original name; separated by commas).
//! - `MSLUG_CYCLES_SAMPLES=N` (default 6): at most N cases per routine, one for
//!   each different time of the original (which gives different paths). The
//!   first 200 calls are examined and then one in 50, so as not to slow down
//!   the game.
//!
//! **Check**: [`measure`] runs the Rust function and the original (with the
//! interpreter) on the state of a case and returns what each one counts and the
//! original's path (runs of consecutive instructions, and the calls with how
//! long they take), which is what must be annotated. Used by `mslug cycles`
//! (see "Exact timing" in `docs/CONTRIBUTING.md`).

use crate::system::{apply_flow, CpuMachine, SYSTEM_PORTS};
use flate2::read::MultiGzDecoder;
use flate2::write::GzEncoder;
use neogeo_hw::cpu::m68k::{Bus, Cpu, StatusRegister};
use neogeo_hw::NeoGeoBus;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const MAGIC: &[u8; 4] = b"MSC1";

/// State of the machine before a call.
#[derive(Clone)]
pub struct Case {
    pub entry: u32,
    /// Number of the call to the routine in the game where it was captured.
    pub call: u32,
    /// The original's own cycles on capturing it.
    pub orig: u32,
    pub d: [u32; 8],
    pub a: [u32; 8],
    pub usp: u32,
    pub ssp: u32,
    pub pc: u32,
    pub sr: u16,
    pub bank: u32,
    pub bios_at_zero: bool,
    pub vram_addr: u16,
    pub vram_mod: u16,
    pub lspc_mode: u16,
    pub work_ram: Vec<u8>,
    pub palette: Vec<u8>,
    pub backup: Vec<u8>,
    pub vram: Vec<u16>,
}

impl Case {
    fn from_machine(entry: u32, call: u32, orig: u32, cpu: &Cpu, bus: &NeoGeoBus) -> Case {
        Case {
            entry,
            call,
            orig,
            d: cpu.d,
            a: cpu.a,
            usp: cpu.usp,
            ssp: cpu.ssp,
            pc: cpu.pc,
            sr: cpu.sr.0,
            bank: bus.p_rom_bank_offset as u32,
            bios_at_zero: bus.bios_at_zero,
            vram_addr: bus.lspc.vram_addr,
            vram_mod: bus.lspc.vram_mod,
            lspc_mode: bus.lspc.lspc_mode,
            work_ram: bus.work_ram.to_vec(),
            palette: bus.palette_ram.to_vec(),
            backup: bus.backup_ram.to_vec(),
            vram: bus.lspc.vram.to_vec(),
        }
    }

    /// Leaves `cpu`/`bus` (of a machine with the ROM loaded) as they were.
    pub fn restore(&self, cpu: &mut Cpu, bus: &mut NeoGeoBus) {
        cpu.d = self.d;
        cpu.a = self.a;
        cpu.usp = self.usp;
        cpu.ssp = self.ssp;
        cpu.pc = self.pc;
        cpu.sr = StatusRegister(self.sr);
        cpu.pending_irq = 0;
        cpu.stopped = false;
        bus.p_rom_bank_offset = self.bank as usize;
        bus.bios_at_zero = self.bios_at_zero;
        bus.lspc.vram_addr = self.vram_addr;
        bus.lspc.vram_mod = self.vram_mod;
        bus.lspc.lspc_mode = self.lspc_mode;
        bus.work_ram.copy_from_slice(&self.work_ram);
        bus.palette_ram.copy_from_slice(&self.palette);
        bus.backup_ram.copy_from_slice(&self.backup);
        bus.lspc.vram.copy_from_slice(&self.vram);
    }

    fn write(&self, w: &mut impl Write) -> std::io::Result<()> {
        w.write_all(MAGIC)?;
        for v in [self.entry, self.call, self.orig] {
            w.write_all(&v.to_be_bytes())?;
        }
        for v in self.d.iter().chain(&self.a).chain([&self.usp, &self.ssp, &self.pc, &self.bank]) {
            w.write_all(&v.to_be_bytes())?;
        }
        for v in [self.sr, self.vram_addr, self.vram_mod, self.lspc_mode, u16::from(self.bios_at_zero)] {
            w.write_all(&v.to_be_bytes())?;
        }
        for b in [&self.work_ram, &self.palette, &self.backup] {
            w.write_all(&(b.len() as u32).to_be_bytes())?;
            w.write_all(b)?;
        }
        w.write_all(&(self.vram.len() as u32).to_be_bytes())?;
        for v in &self.vram {
            w.write_all(&v.to_be_bytes())?;
        }
        Ok(())
    }

    fn read(r: &mut impl Read) -> std::io::Result<Option<Case>> {
        let mut m = [0u8; 4];
        match r.read_exact(&mut m) {
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(e) => return Err(e),
            Ok(()) => {}
        }
        if &m != MAGIC {
            return Err(std::io::Error::other("invalid case file"));
        }
        let u32_ = |r: &mut dyn Read| -> std::io::Result<u32> {
            let mut b = [0u8; 4];
            r.read_exact(&mut b)?;
            Ok(u32::from_be_bytes(b))
        };
        let u16_ = |r: &mut dyn Read| -> std::io::Result<u16> {
            let mut b = [0u8; 2];
            r.read_exact(&mut b)?;
            Ok(u16::from_be_bytes(b))
        };
        let bytes = |r: &mut dyn Read| -> std::io::Result<Vec<u8>> {
            let n = u32_(r)? as usize;
            let mut v = vec![0u8; n];
            r.read_exact(&mut v)?;
            Ok(v)
        };
        let (entry, call, orig) = (u32_(r)?, u32_(r)?, u32_(r)?);
        let mut d = [0u32; 8];
        let mut a = [0u32; 8];
        for v in d.iter_mut().chain(a.iter_mut()) {
            *v = u32_(r)?;
        }
        let (usp, ssp, pc, bank) = (u32_(r)?, u32_(r)?, u32_(r)?, u32_(r)?);
        let (sr, vram_addr, vram_mod, lspc_mode, baz) = (u16_(r)?, u16_(r)?, u16_(r)?, u16_(r)?, u16_(r)?);
        let (work_ram, palette, backup) = (bytes(r)?, bytes(r)?, bytes(r)?);
        let n = u32_(r)? as usize;
        let mut vram = Vec::with_capacity(n);
        for _ in 0..n {
            vram.push(u16_(r)?);
        }
        Ok(Some(Case {
            entry, call, orig, d, a, usp, ssp, pc, sr, bank, bios_at_zero: baz != 0,
            vram_addr, vram_mod, lspc_mode, work_ram, palette, backup, vram,
        }))
    }
}

/// Case file of the routine of `entry`.
pub fn case_file(dir: &Path, entry: u32) -> PathBuf {
    dir.join(format!("{entry:06X}.cases"))
}

/// Saved cases of a routine.
pub fn load_cases(path: &Path) -> std::io::Result<Vec<Case>> {
    let mut r = MultiGzDecoder::new(std::io::BufReader::new(std::fs::File::open(path)?));
    let mut v = Vec::new();
    while let Some(c) = Case::read(&mut r)? {
        v.push(c);
    }
    Ok(v)
}

/// Does the routine match a filter of `MSLUG_CYCLES_ENTRIES` / of
/// `mslug cycles` (hex address or range, or part of the original name)?
pub fn matches(filter: &[String], entry: u32, original: &str) -> bool {
    filter.is_empty()
        || filter.iter().any(|f| {
            let h = |x: &str| u32::from_str_radix(x.trim().trim_start_matches('$').trim_start_matches("0x").replace('_', "").as_str(), 16).ok();
            if let Some((a, b)) = f.split_once('-') {
                if let (Some(a), Some(b)) = (h(a), h(b)) {
                    return (a..=b).contains(&entry);
                }
            }
            h(f) == Some(entry) || original.contains(f.as_str())
        })
}

struct Capture {
    dir: PathBuf,
    filter: Vec<String>,
    samples: usize,
    /// Per routine: calls seen, times of the original already saved.
    seen: HashMap<u32, (u32, HashSet<u32>)>,
}

fn capture() -> Option<&'static Mutex<Capture>> {
    static C: OnceLock<Option<Mutex<Capture>>> = OnceLock::new();
    C.get_or_init(|| {
        let dir = PathBuf::from(std::env::var("MSLUG_CYCLES_CAPTURE").ok().filter(|d| !d.is_empty())?);
        std::fs::create_dir_all(&dir).ok()?;
        let filter = std::env::var("MSLUG_CYCLES_ENTRIES")
            .map(|s| s.split(',').filter(|x| !x.is_empty()).map(String::from).collect())
            .unwrap_or_default();
        let samples = std::env::var("MSLUG_CYCLES_SAMPLES").ok().and_then(|v| v.parse().ok()).unwrap_or(6);
        eprintln!("capturing timing cases in {}", dir.display());
        Some(Mutex::new(Capture { dir, filter, samples, seen: HashMap::new() }))
    })
    .as_ref()
}

/// Must this call be examined (save the state before it)?
pub fn wants(entry: u32) -> bool {
    let Some(c) = capture() else { return false };
    let Ok(mut c) = c.lock() else { return false };
    let Some(p) = SYSTEM_PORTS.iter().find(|p| p.entry == entry) else { return false };
    if !matches(&c.filter, entry, p.original) {
        return false;
    }
    let samples = c.samples;
    let s = c.seen.entry(entry).or_default();
    s.0 += 1;
    s.1.len() < samples && (s.0 <= 200 || s.0 % 50 == 0)
}

/// Saves the case if the original took `orig` cycles of its own and there was
/// none with that time yet.
pub fn offer(entry: u32, cpu: &Cpu, bus: &NeoGeoBus, orig: u32) {
    let Some(c) = capture() else { return };
    let Ok(mut c) = c.lock() else { return };
    let dir = c.dir.clone();
    let s = c.seen.entry(entry).or_default();
    if !s.1.insert(orig) {
        return;
    }
    let call = s.0;
    if let Err(e) = save_case(&dir, call, orig, cpu, bus) {
        eprintln!("could not save the case of ${entry:06X}: {e}");
    }
}

/// Adds to the folder the state before calling the routine of `cpu.pc`.
pub fn save_case(dir: &Path, call: u32, orig: u32, cpu: &Cpu, bus: &NeoGeoBus) -> std::io::Result<()> {
    let entry = cpu.pc & 0xFF_FFFF;
    let case = Case::from_machine(entry, call, orig, cpu, bus);
    let f = std::fs::OpenOptions::new().create(true).append(true).open(case_file(dir, entry))?;
    let mut gz = GzEncoder::new(std::io::BufWriter::new(f), flate2::Compression::fast());
    case.write(&mut gz)?;
    gz.finish()?.flush()
}

/// A stretch of the original's path.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Consecutive instructions from `from` to `to` (including the last one).
    Run { from: u32, to: u32, cycles: u32 },
    /// `jsr`/`bsr` at `at` to `target`: `call` = the call instruction, `inner`
    /// = how long the called routine takes to return. `bridge`: called by the
    /// port through the bridge (does not count in the routine). `check`: if the
    /// called routine is ported (Rust to Rust), what its Rust function counts
    /// and the original's own time from that state.
    Call { at: u32, target: u32, call: u32, inner: u32, bridge: bool, sub: Vec<SubCall>, check: Option<Check> },
}

/// Check of a ported routine called from Rust to Rust: `port` = what its
/// function counts, `orig` = the original's own time.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub port: u32,
    pub orig: Option<u32>,
    /// Path of the original within the routine.
    pub path: Vec<Step>,
}

/// Call made inside another (one more level): `cycles` with its `jsr`; `bridge`
/// = made by the port through the bridge (does not count).
#[derive(Clone, Debug, PartialEq)]
pub struct SubCall {
    pub target: u32,
    pub cycles: u32,
    pub bridge: bool,
    pub check: Option<Check>,
}

/// Result of checking a case.
pub struct Measure {
    /// What the Rust function counts (`m.spend`; 0 = it does not count its
    /// time).
    pub port: u32,
    /// The original's own cycles (without the calls through the bridge).
    pub orig: Option<u32>,
    /// Path of the original.
    pub path: Vec<Step>,
}

/// What a Rust function called with [`run_port`] has done.
pub struct PortRun {
    /// Cycles it counts.
    pub spent: u32,
    /// Those of the routines it called through the bridge, and which ones they
    /// are.
    pub inner: u32,
    pub nested: Vec<u32>,
    /// Its hardware accesses.
    pub hw: Vec<crate::cycles::HwAccess>,
}

/// Runs the Rust function of the routine of `cpu.pc`.
pub fn run_port(cpu: &mut Cpu, bus: &mut NeoGeoBus) -> Option<PortRun> {
    let entry = cpu.pc & 0xFF_FFFF;
    let f = SYSTEM_PORTS.iter().find(|p| p.entry == entry)?.run;
    crate::system::reset_accesses();
    let mut m = CpuMachine { cpu: &mut *cpu, bus: &mut *bus, cycles: 0, halted: None, spent: 0, nested: Vec::new(), hw: Some(Vec::new()) };
    let flow = f(&mut m);
    let run = PortRun { spent: m.spent, inner: m.cycles, nested: m.nested, hw: m.hw.unwrap_or_default() };
    apply_flow(cpu, bus, flow, entry);
    Some(run)
}

/// Runs the entry's Rust function and the original on `cpu`/`bus` (already with
/// the case's state), and compares. `None` if the entry is not ported.
pub fn measure(cpu: &mut Cpu, bus: &mut NeoGeoBus) -> Option<Measure> {
    let depth = std::env::var("MSLUG_CYCLES_DEPTH").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    measure_at(cpu, bus, depth)
}

/// Checks the ported routine the original has just entered (Rust to Rust),
/// without going deeper.
fn check_here(cpu: &Cpu, bus: &NeoGeoBus, depth: u32) -> Option<Check> {
    let entry = cpu.pc & 0xFF_FFFF;
    SYSTEM_PORTS.iter().find(|p| p.entry == entry)?;
    let (mut c, mut b) = (cpu.clone(), bus.clone());
    let m = measure_at(&mut c, &mut b, depth - 1)?;
    Some(Check { port: m.port, orig: m.orig, path: m.path })
}

/// `checks`: levels of routines called from Rust to Rust that are checked (0 =
/// none).
fn measure_at(cpu: &mut Cpu, bus: &mut NeoGeoBus, checks: u32) -> Option<Measure> {
    let entry = cpu.pc & 0xFF_FFFF;
    let f = SYSTEM_PORTS.iter().find(|p| p.entry == entry)?.run;
    let (mut oc, mut ob) = (cpu.clone(), bus.clone());
    let (flow, spent, nested) = {
        let mut m = CpuMachine { cpu: &mut *cpu, bus: &mut *bus, cycles: 0, halted: None, spent: 0, nested: Vec::new(), hw: None };
        let flow = f(&mut m);
        (flow, m.spent, m.nested)
    };
    apply_flow(cpu, bus, flow, entry);
    // The total, as measured by `MSLUG_CHECK_CYCLES` (it knows the tail jumps
    // to bridge routines); the path is only for display.
    let orig = crate::cycles::original_own(&mut oc.clone(), &mut ob.clone(), (cpu.pc & 0xFF_FFFF, cpu.a[7]), &nested);
    let (_, path) = path_inner(&mut oc, &mut ob, (cpu.pc & 0xFF_FFFF, cpu.a[7]), &nested, checks);
    Some(Measure { port: spent, orig, path })
}

/// Like [`crate::cycles::original_own`], also recording the path.
pub fn original_path(cpu: &mut Cpu, bus: &mut NeoGeoBus, end: (u32, u32), nested: &[u32]) -> (Option<u32>, Vec<Step>) {
    path_inner(cpu, bus, end, nested, 0)
}

/// `checks`: levels of ported routines called from Rust to Rust that are
/// checked as well (each one sees two levels of calls).
fn path_inner(cpu: &mut Cpu, bus: &mut NeoGeoBus, end: (u32, u32), nested: &[u32], checks: u32) -> (Option<u32>, Vec<Step>) {
    cpu.pending_irq = 0;
    let mut own = 0u32;
    let mut next = 0usize;
    let mut path: Vec<Step> = Vec::new();
    for _ in 0..2_000_000 {
        let sp = cpu.a[7];
        let at = cpu.pc & 0xFF_FFFF;
        let c = cpu.step(bus);
        let pc = cpu.pc & 0xFF_FFFF;
        // Was it a call (jsr/bsr): the stack drops by 4 with the return right
        // after the instruction?
        let ret = bus.read32(cpu.a[7] & 0xFF_FFFF) & 0xFF_FFFF;
        let is_call = cpu.a[7] == sp.wrapping_sub(4) && ret > at && ret <= at + 6 && pc != ret;
        // The port ends right on entering the call (e.g. the scheduler goes to
        // the next task's routine): it is not followed inside.
        let is_call = is_call && !(pc == end.0 && cpu.a[7] == end.1);
        if is_call {
            let bridge = next < nested.len() && pc == nested[next] & 0xFF_FFFF;
            if bridge {
                next += 1;
            }
            let check = if checks > 0 && !bridge { check_here(cpu, bus, checks) } else { None };
            let mut inner = 0u32;
            let mut steps = 0u32;
            let mut sub: Vec<SubCall> = Vec::new();
            while !(cpu.pc & 0xFF_FFFF == ret && cpu.a[7] == sp) {
                let isp = cpu.a[7];
                let iat = cpu.pc & 0xFF_FFFF;
                let ic = cpu.step(bus);
                inner += ic;
                steps += 1;
                if steps > 2_000_000 {
                    return (None, path);
                }
                let ipc = cpu.pc & 0xFF_FFFF;
                let iret = bus.read32(cpu.a[7] & 0xFF_FFFF) & 0xFF_FFFF;
                let icall = !bridge
                    && isp == sp.wrapping_sub(4)
                    && cpu.a[7] == isp.wrapping_sub(4)
                    && iret > iat
                    && iret <= iat + 6
                    && ipc != iret;
                // Inside a call the port makes from Rust to Rust, those it
                // makes through the bridge do not count either (as in
                // `cycles::original_own`); the `jsr` does. The calls of this
                // level are recorded in `sub`.
                let nested_bridge = !bridge && next < nested.len() && ipc == nested[next] & 0xFF_FFFF && cpu.a[7] == isp.wrapping_sub(4);
                if nested_bridge || icall {
                    if nested_bridge {
                        next += 1;
                    }
                    let icheck = if checks > 0 && !nested_bridge && isp == sp.wrapping_sub(4) { check_here(cpu, bus, checks) } else { None };
                    let mut cyc = ic;
                    while !(cpu.pc & 0xFF_FFFF == iret && cpu.a[7] == isp) {
                        let jsp = cpu.a[7];
                        let c2 = cpu.step(bus);
                        steps += 1;
                        if steps > 2_000_000 {
                            return (None, path);
                        }
                        if nested_bridge {
                            continue;
                        }
                        cyc += c2;
                        inner += c2;
                        // Further down, those of the bridge are skipped too.
                        if next < nested.len() && cpu.pc & 0xFF_FFFF == nested[next] & 0xFF_FFFF && cpu.a[7] == jsp.wrapping_sub(4) {
                            next += 1;
                            let jret = bus.read32(cpu.a[7] & 0xFF_FFFF) & 0xFF_FFFF;
                            while !(cpu.pc & 0xFF_FFFF == jret && cpu.a[7] == jsp) {
                                cpu.step(bus);
                                steps += 1;
                                if steps > 2_000_000 {
                                    return (None, path);
                                }
                            }
                        }
                    }
                    if isp == sp.wrapping_sub(4) {
                        sub.push(SubCall { target: ipc, cycles: cyc, bridge: nested_bridge, check: icheck });
                    }
                }
                // Calls that do not return (the scheduler changes the stack):
                // it ends inside, where the port ends.
                if !bridge && crate::cycles::at_end(cpu, end) {
                    path.push(Step::Call { at, target: pc, call: c, inner, bridge, sub, check });
                    return (Some(own + c + inner), path);
                }
            }
            own += c + if bridge { 0 } else { inner };
            path.push(Step::Call { at, target: pc, call: c, inner, bridge, sub, check });
        } else {
            own += c;
            match path.last_mut() {
                // Follows the previous one (without a jump).
                Some(Step::Run { to, cycles, .. }) if at > *to && at <= *to + 10 && !jumped(*to, at, bus) => {
                    *to = at;
                    *cycles += c;
                }
                _ => path.push(Step::Run { from: at, to: at, cycles: c }),
            }
        }
        if crate::cycles::at_end(cpu, end) {
            return (Some(own), path);
        }
    }
    (None, path)
}

/// Did the instruction at `prev` jump (instead of going on at `at`)? Only
/// branches are checked (`bcc`/`bra`/`dbcc`/`jmp`/`rts`); the other
/// instructions always go on at the next one (≤ 10 bytes).
fn jumped(prev: u32, at: u32, bus: &mut NeoGeoBus) -> bool {
    let op = bus.read16(prev);
    let next = match op >> 12 {
        // bcc/bra (bsr is already a call): 8, 16 or 32-bit offset.
        6 => prev + match op & 0xFF { 0 => 4, 0xFF => 6, _ => 2 },
        // dbcc
        5 if op & 0xF8 == 0xC8 => prev + 4,
        // jmp / rts / rte: always another stretch.
        4 if op & 0xFFC0 == 0x4EC0 || op == 0x4E75 || op == 0x4E73 || op == 0x4E77 => return true,
        _ => return false,
    };
    next != at
}

//! Exact timing of the ported routines: check against the original.
//!
//! Each Rust function runs in one go and counts its time with
//! [`Memory::spend`](mslug_game::mem::Memory::spend): the bridge uses that
//! count, without fixed amounts. The nested calls a routine makes through the
//! bridge (`call_original` / `call`) are counted by the bridge separately.
//! `tools/cycles/uncounted.py` looks in the code for those that count nothing.
//!
//! `MSLUG_CHECK_CYCLES` also runs the original on a copy of the machine and
//! compares its **own** cycles (without those nested calls, which are skipped
//! on finding them) with those counted by the port:
//!
//! - `MSLUG_CHECK_CYCLES=1`: only the routines that count their time; warns of
//!   each routine that does not match (the first time) and leaves a report.
//! - `MSLUG_CHECK_CYCLES=all`: all of them; one that counts nothing also shows
//!   as not matching.
//!
//! The report comes out with [`report`] (at the end of `play`, `verify-system`
//! and `mslug-sdl`). `MSLUG_CYCLES_OUT=file` also leaves each routine's tally
//! for `tools/cycles/exact.py`, with which the battery fails if an exact
//! routine stops being so.

use neogeo_hw::cpu::m68k::{Bus, Cpu};
use neogeo_hw::NeoGeoBus;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Off,
    Counted,
    All,
}

/// Check mode (`MSLUG_CHECK_CYCLES`).
pub fn mode() -> Mode {
    static M: OnceLock<Mode> = OnceLock::new();
    *M.get_or_init(|| match std::env::var("MSLUG_CHECK_CYCLES").as_deref() {
        Ok("all") => Mode::All,
        Ok("") | Ok("0") | Err(_) => Mode::Off,
        Ok(_) => Mode::Counted,
    })
}

#[derive(Default, Clone)]
struct Stat {
    calls: u64,
    /// Calls in which the routine counted its time.
    counted: u64,
    /// Of those, the ones that do not match.
    bad: u64,
    /// The original's own cycles and those counted by the port (sum).
    orig: u64,
    port: u64,
    /// Sum of |original − port| per call.
    err: u64,
    /// First mismatch: (original, port).
    first: Option<(u32, u32)>,
    /// The original did not reach the port's return point.
    lost: u64,
}

fn stats() -> &'static Mutex<HashMap<u32, Stat>> {
    static S: OnceLock<Mutex<HashMap<u32, Stat>>> = OnceLock::new();
    S.get_or_init(Default::default)
}

/// Routines that have counted their time at some point (with `=1` only those
/// are checked; the first call of each is missed).
fn counting() -> &'static Mutex<HashSet<u32>> {
    static S: OnceLock<Mutex<HashSet<u32>>> = OnceLock::new();
    S.get_or_init(Default::default)
}

static PAUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Stops measuring (or starts again). `mslug verify-system` only measures the
/// calls it compares, not those of the port that drives the game.
pub fn pause(on: bool) {
    PAUSED.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Must the state be saved before running the routine of `entry`?
pub fn wants(entry: u32) -> bool {
    if PAUSED.load(std::sync::atomic::Ordering::Relaxed) {
        return false;
    }
    match mode() {
        Mode::Off => false,
        Mode::All => true,
        Mode::Counted => counting().lock().is_ok_and(|s| s.contains(&entry)),
    }
}

/// Records that the routine of `entry` counts its time (`spent` > 0), to check
/// its next calls with `MSLUG_CHECK_CYCLES=1`.
pub fn seen(entry: u32, spent: u32) {
    if spent > 0 && mode() == Mode::Counted {
        if let Ok(mut s) = counting().lock() {
            s.insert(entry);
        }
    }
}

/// Routine of a task being removed (`system::tasks::finishing`).
pub const TASK_FINISHING: u32 = 0x00_052A;

/// Is the original at exit point `end` (PC and stack)? Removal is sometimes
/// reached from inside a `jsr`: there the stack does not matter, because the
/// scheduler restores it.
pub fn at_end(cpu: &Cpu, end: (u32, u32)) -> bool {
    cpu.pc & 0xFF_FFFF == end.0 && (cpu.a[7] == end.1 || end.0 == TASK_FINISHING)
}

/// The original's own cycles from state `cpu`/`bus` (a copy) to `end` = (PC,
/// A7) left by the port, skipping the nested calls to `nested` (in the order
/// the port made them). `None` if it does not get there.
pub fn original_own(cpu: &mut Cpu, bus: &mut NeoGeoBus, end: (u32, u32), nested: &[u32]) -> Option<u32> {
    original_own_after(cpu, bus, end, nested, 0, &mut Vec::new())
}

/// Like [`original_own`], for a port that counted `port` cycles. The same
/// routine may run twice: first inside the code the port does in Rust and then
/// nested (e.g. `$04A0D4`, called by the sitting death and called again by its
/// script). Matching the first pass with the recorded one subtracts the wrong
/// one, so, if it does not match, letting the first ones through is tried and
/// accepted only if the count is then the same.
pub fn original_own_for(cpu: Cpu, bus: NeoGeoBus, end: (u32, u32), nested: &[u32], port: u32) -> Option<u32> {
    original_own_hw(cpu, bus, end, nested, port).0
}

/// [`original_own_for`] with the original's hardware accesses.
pub fn original_own_hw(cpu: Cpu, bus: NeoGeoBus, end: (u32, u32), nested: &[u32], port: u32) -> (Option<u32>, Vec<HwAccess>) {
    /// Earlier passes that are tried.
    const MAX_PASSES: usize = 3;
    let mut hw = Vec::new();
    let (mut c, mut b) = (cpu, bus);
    if port == 0 || nested.is_empty() {
        return (original_own_after(&mut c, &mut b, end, nested, 0, &mut hw), hw);
    }
    let start = (c.clone(), b.clone());
    let first = original_own_after(&mut c, &mut b, end, nested, 0, &mut hw);
    if first == Some(port) {
        return (first, hw);
    }
    for passes in 1..=MAX_PASSES {
        let (mut c, mut b) = start.clone();
        let mut hw = Vec::new();
        if original_own_after(&mut c, &mut b, end, nested, passes, &mut hw) == Some(port) {
            return (Some(port), hw);
        }
    }
    (first, hw)
}

/// A hardware access (video, palette, sound, pads, latches) and its cycle
/// within the routine: the start of its instruction in the original, what has
/// been counted so far in the port. 32-bit ones are two.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HwAccess {
    pub addr: u32,
    pub write: bool,
    pub at: u32,
}

/// Does `addr` belong to the hardware? (registers `$300000`-`$3FFFFF` and
/// palette).
pub fn is_hw(addr: u32) -> bool {
    (0x30_0000..0x40_2000).contains(&addr)
}

/// The original's bus, which records the hardware accesses.
struct HwBus<'a> {
    bus: &'a mut NeoGeoBus,
    log: &'a mut Vec<HwAccess>,
    at: u32,
}

impl HwBus<'_> {
    fn note(&mut self, addr: u32, write: bool) {
        let addr = addr & 0xFF_FFFF;
        if is_hw(addr) {
            self.log.push(HwAccess { addr, write, at: self.at });
        }
    }
}

impl Bus for HwBus<'_> {
    fn read8(&mut self, addr: u32) -> u8 {
        self.note(addr, false);
        self.bus.read8(addr)
    }
    fn write8(&mut self, addr: u32, v: u8) {
        self.note(addr, true);
        self.bus.write8(addr, v);
    }
    fn read16(&mut self, addr: u32) -> u16 {
        self.note(addr, false);
        self.bus.read16(addr)
    }
    fn write16(&mut self, addr: u32, v: u16) {
        self.note(addr, true);
        self.bus.write16(addr, v);
    }
}

/// [`original_own`] letting the first `passes` matches through; with any, it
/// requires all the nested calls to be found.
fn original_own_after(
    cpu: &mut Cpu,
    bus: &mut NeoGeoBus,
    end: (u32, u32),
    nested: &[u32],
    passes: usize,
    hw: &mut Vec<HwAccess>,
) -> Option<u32> {
    let mut left = passes;
    cpu.pending_irq = 0;
    let mut own = 0u32;
    let mut next = 0usize;
    // At least one step: waiting loops (`Flow::Wait`) go back to the same
    // point.
    for _ in 0..2_000_000 {
        let sp = cpu.a[7];
        own += cpu.step(&mut HwBus { bus: &mut *bus, log: &mut *hw, at: own });
        let pc = cpu.pc & 0xFF_FFFF;
        // Call (`jsr`) or tail jump (`jmp`, returns to the caller).
        let entered = cpu.a[7] == sp.wrapping_sub(4) || cpu.a[7] == sp;
        if next < nested.len() && pc == nested[next] & 0xFF_FFFF && entered {
            if left > 0 {
                left -= 1;
                continue;
            }
            // Nested call (counted by the bridge): up to its return.
            next += 1;
            let ret = bus.read32(cpu.a[7] & 0xFF_FFFF) & 0xFF_FFFF;
            let ret_sp = cpu.a[7].wrapping_add(4);
            let mut steps = 0u32;
            while !(cpu.pc & 0xFF_FFFF == ret && cpu.a[7] == ret_sp) {
                cpu.step(bus);
                steps += 1;
                if steps > 2_000_000 {
                    return None;
                }
            }
        }
        if at_end(cpu, end) {
            return (passes == 0 || next == nested.len()).then_some(own);
        }
    }
    None
}

/// Routine being traced (`MSLUG_TRACE=DIR`).
pub fn traced() -> Option<u32> {
    static T: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    *T.get_or_init(|| std::env::var("MSLUG_TRACE").ok().and_then(|v| u32::from_str_radix(&v, 16).ok()))
}

/// Records a checked call: `port` = cycles counted by the routine (0 if it does
/// not count its time), `orig` = the original's own cycles.
pub fn record(entry: u32, port: u32, orig: Option<u32>) {
    let Ok(mut all) = stats().lock() else { return };
    let st = all.entry(entry).or_default();
    st.calls += 1;
    let Some(orig) = orig else {
        st.lost += 1;
        return;
    };
    st.orig += u64::from(orig);
    st.counted += u64::from(port > 0);
    st.port += u64::from(port);
    st.err += u64::from(orig.abs_diff(port));
    // A routine that counts nothing is wrong too.
    if orig != port {
        st.bad += 1;
        if traced() == Some(entry) {
            // Marks for `tools/cycles/odd_paths.py`: the next call.
            eprintln!("CYCLES {orig} {port}");
        }
        if st.first.is_none() {
            st.first = Some((orig, port));
            eprintln!("cycles ${entry:06X} {}: original {orig}, port {port}", crate::symbols::describe(entry));
        }
    }
}

/// Hardware accesses of a routine that do not fall where the original's do.
#[derive(Default, Clone)]
struct HwStat {
    /// Calls with accesses and those with some off time.
    calls: u64,
    bad: u64,
    /// The largest gap (port − original), its address and its cycle.
    worst: i64,
    worst_addr: u32,
    worst_at: u32,
    /// Calls in which the accesses are not the same or not in the same order.
    other: u64,
}

fn hw_stats() -> &'static Mutex<HashMap<u32, HwStat>> {
    static S: OnceLock<Mutex<HashMap<u32, HwStat>>> = OnceLock::new();
    S.get_or_init(Default::default)
}

/// Compares the cycle each hardware access falls on. The routine's total may be
/// exact and still write before or after the original if the `spend` is not
/// next to what it measures. Reads are only checked if they are the same ones
/// (`clr` and others read before writing).
pub fn record_hw(entry: u32, orig: &[HwAccess], port: &[HwAccess]) {
    let pick = |v: &[HwAccess], w: bool| v.iter().filter(|a| a.write == w).copied().collect::<Vec<_>>();
    let same = |a: &[HwAccess], b: &[HwAccess]| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.addr == y.addr);
    let (wo, wp) = (pick(orig, true), pick(port, true));
    let (ro, rp) = (pick(orig, false), pick(port, false));
    if wo.is_empty() && wp.is_empty() && rp.is_empty() {
        return;
    }
    let Ok(mut all) = hw_stats().lock() else { return };
    let st = all.entry(entry).or_default();
    st.calls += 1;
    if !same(&wo, &wp) {
        st.other += 1;
        return;
    }
    let mut pairs: Vec<_> = wo.iter().zip(&wp).collect();
    if same(&ro, &rp) {
        pairs.extend(ro.iter().zip(&rp));
    }
    let worst = pairs.into_iter().max_by_key(|(o, p)| o.at.abs_diff(p.at));
    if let Some((o, p)) = worst.filter(|(o, p)| o.at != p.at) {
        st.bad += 1;
        let d = i64::from(p.at) - i64::from(o.at);
        if d.abs() > st.worst.abs() {
            (st.worst, st.worst_addr, st.worst_at) = (d, o.addr, o.at);
        }
    }
}

/// Report of [`record_hw`].
pub fn report_hw(top: usize) -> String {
    let all = hw_stats().lock().map(|s| s.clone()).unwrap_or_default();
    let mut bad: Vec<_> = all.iter().filter(|(_, s)| s.bad + s.other > 0).collect();
    bad.sort_by_key(|(_, s)| std::cmp::Reverse(s.worst.abs()));
    let mut s = format!("hardware accesses: {} routines with any, {} off their cycle\n", all.len(), bad.len());
    for (e, st) in bad.iter().take(top) {
        s += &format!(
            "  hw ${e:06X} {:40} {} of {} calls; the worst {:+} cycles at ${:06X} (cycle {}); different in {}\n",
            crate::symbols::describe(**e),
            st.bad,
            st.calls,
            st.worst,
            st.worst_addr,
            st.worst_at,
            st.other
        );
    }
    s
}

/// Tally per routine in the file of `MSLUG_CYCLES_OUT`: address, checked calls,
/// those that counted their time, those that do not match, the first mismatch
/// (original, port) and the name.
fn dump(all: &HashMap<u32, Stat>) {
    let Ok(path) = std::env::var("MSLUG_CYCLES_OUT") else { return };
    let mut rows: Vec<_> = all.iter().collect();
    rows.sort_by_key(|(&e, _)| e);
    let text: String = rows
        .into_iter()
        .map(|(e, st)| {
            let (o, p) = st.first.unwrap_or_default();
            format!("{e:06X} {} {} {} {o} {p} {}\n", st.calls - st.lost, st.counted, st.bad, crate::symbols::describe(*e))
        })
        .collect();
    if let Err(e) = std::fs::write(&path, text) {
        eprintln!("MSLUG_CYCLES_OUT: cannot write {path}: {e}");
    }
}

/// Report of the check (empty if it is off). Lists the first `top` of each
/// group, or as many as `MSLUG_CHECK_CYCLES_TOP` says (a number, or `all` for
/// all).
pub fn report(top: usize) -> String {
    if mode() == Mode::Off {
        return String::new();
    }
    let top = match std::env::var("MSLUG_CHECK_CYCLES_TOP").as_deref() {
        Ok("all") => usize::MAX,
        Ok(n) => n.trim().parse().unwrap_or(top),
        Err(_) => top,
    };
    let all = stats().lock().map(|s| s.clone()).unwrap_or_default();
    dump(&all);
    let mut exact = 0;
    let mut partial = 0;
    let mut bad: Vec<(u32, Stat)> = Vec::new();
    let mut fixed: Vec<(u32, Stat)> = Vec::new();
    let mut lost = 0;
    for (&e, st) in &all {
        lost += st.lost;
        if st.counted > 0 {
            if st.bad == 0 && st.counted == st.calls - st.lost {
                exact += 1;
            } else if st.bad == 0 {
                partial += 1;
            } else {
                bad.push((e, st.clone()));
            }
        } else if st.calls > st.lost {
            fixed.push((e, st.clone()));
        }
    }
    let mut s = format!(
        "cycles: {} routines checked; {} count their time ({exact} exact, {partial} exact \
         on some paths, {} do not match)",
        all.len(),
        exact + partial + bad.len(),
        bad.len()
    );
    if lost > 0 {
        s += &format!("; {lost} calls in which the original does not reach the same point");
    }
    s += "\n";
    bad.sort_by_key(|(_, st)| std::cmp::Reverse(st.err));
    for (e, st) in bad.iter().take(top) {
        let (o, p) = st.first.unwrap_or_default();
        s += &format!(
            "  ${e:06X} {:40} {} of {} calls wrong (first: original {o}, port {p})\n",
            crate::symbols::describe(*e),
            st.bad,
            st.counted
        );
    }
    if mode() == Mode::All && !fixed.is_empty() {
        let total: u64 = fixed.iter().map(|(_, st)| st.err).sum();
        s += &format!(
            "  not counting their time: {} routines, total error {total} cycles; the largest:\n",
            fixed.len()
        );
        fixed.sort_by_key(|(_, st)| std::cmp::Reverse(st.err));
        for (e, st) in fixed.iter().take(top) {
            let n = st.calls - st.lost;
            s += &format!(
                "  ${e:06X} {:40} {n:>8} calls, mean {:>6} cycles, error {}\n",
                crate::symbols::describe(*e),
                st.orig / n.max(1),
                st.err
            );
        }
    }
    s += &report_hw(top);
    s
}

/// Cycles of a frame (the budget of `Program::run_frame` at speed 1).
pub const FRAME_CYCLES: u32 = 202_752;

/// Tally of each ported routine (always on, cheap): calls, calls without
/// counting their time and the longest call.
#[derive(Default, Clone, Copy)]
struct Tally {
    calls: u64,
    uncounted: u64,
    max: u32,
    /// Calls of more than one CPU frame.
    long: u64,
}

/// Global and not per thread: with live timing the CPU runs in its own.
static TALLY: OnceLock<Mutex<HashMap<u32, Tally>>> = OnceLock::new();

/// Records a call to the routine of `entry` that spent `total` cycles (with its
/// calls through the bridge); `counted` = it counted its time.
pub fn tally(entry: u32, total: u32, counted: bool) {
    if let Ok(mut t) = TALLY.get_or_init(Default::default).lock() {
        let e = t.entry(entry).or_default();
        e.calls += 1;
        e.uncounted += u64::from(!counted);
        e.max = e.max.max(total);
        e.long += u64::from(total > FRAME_CYCLES);
    }
}

/// Report of the tally: routines with some call of more than one CPU frame
/// (such an atomic step spans several vblanks: it is worth checking whether the
/// original also takes that long, e.g. with `mslug compare`) and those that do
/// not count their time, by number of calls. `name` gives the original name of
/// an entry.
pub fn tally_report(top: usize, name: impl Fn(u32) -> String) -> String {
    let all: Vec<(u32, Tally)> = TALLY.get_or_init(Default::default).lock().map(|t| t.iter().map(|(&e, &s)| (e, s)).collect()).unwrap_or_default();
    let mut long: Vec<_> = all.iter().filter(|(_, s)| s.long > 0).collect();
    long.sort_by_key(|(_, s)| std::cmp::Reverse(s.max));
    let mut unc: Vec<_> = all.iter().filter(|(_, s)| s.uncounted > 0).collect();
    unc.sort_by_key(|(_, s)| std::cmp::Reverse(s.uncounted));
    let unc_calls: u64 = unc.iter().map(|(_, s)| s.uncounted).sum();
    let calls: u64 = all.iter().map(|(_, s)| s.calls).sum();
    let mut s = format!(
        "long routines: {} with some call of more than one CPU frame; not counting their time: {} routines, \
         {unc_calls} of {calls} calls\n",
        long.len(),
        unc.len()
    );
    for (e, st) in long.iter().take(top) {
        s += &format!(
            "  long  ${e:06X} {:<40} max {:>8} cycles ({:.1} frames), {} of {} calls\n",
            name(*e),
            st.max,
            f64::from(st.max) / f64::from(FRAME_CYCLES),
            st.long,
            st.calls
        );
    }
    for (e, st) in unc.iter().take(top) {
        s += &format!("  uncounted ${e:06X} {:<40} {} of {} calls\n", name(*e), st.uncounted, st.calls);
    }
    s
}

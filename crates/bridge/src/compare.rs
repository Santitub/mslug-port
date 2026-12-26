//! Logic comparison: each ported routine against the ROM, including task
//! routines (which `portcheck` does not see).
//!
//! Each call starts from the same state on both sides, so any recording works,
//! even one that no longer follows the original game.
//!
//! - `MSLUG_COMPARE=ranges` (hex, separated by commas: `04BB9A-04CAA6,07CF02`):
//!   on each call to an entry of `SYSTEM_PORTS` in those ranges it also runs
//!   the original on a copy and compares work RAM (without the stack) and VRAM.
//!   Checks the first 300 calls of each entry and then one in 16.
//! - `MSLUG_COMPARE_SHOW=N` (default 1): differences shown per entry.
//!
//! The report ([`report`]) comes out when `mslug play` and `mslug-sdl` end.

use crate::system::{apply_flow, CpuMachine, SYSTEM_PORTS};
use neogeo_hw::cpu::m68k::Cpu;
use mslug_game::mem::Flow;
use neogeo_hw::NeoGeoBus;
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Mutex, OnceLock};

const RAM: u32 = 0x10_0000;
/// How much the stack may take below `a7` at the end.
const STACK: u32 = 0x800;
const FIRST_CALLS: u64 = 300;
const THEN_EVERY: u64 = 16;
const MAX_STEPS: u32 = 3_000_000;
#[derive(Default)]
struct Stat {
    real: u64,
    bad: u64,
    /// The original did not reach the same point as the port.
    lost: u64,
    panics: u64,
    shown: Vec<String>,
}

struct State {
    ranges: Vec<(u32, u32)>,
    show: usize,
    stats: BTreeMap<u32, Stat>,
}

fn config() -> Option<&'static Mutex<State>> {
    static S: OnceLock<Option<Mutex<State>>> = OnceLock::new();
    S.get_or_init(|| {
        let v = std::env::var("MSLUG_COMPARE").ok()?;
        let hex = |s: &str| u32::from_str_radix(s.trim().trim_start_matches('$'), 16).ok();
        let ranges: Vec<_> = v
            .split(',')
            .filter_map(|r| match r.split_once('-') {
                Some((a, b)) => Some((hex(a)?, hex(b)?)),
                None => hex(r).map(|a| (a, a)),
            })
            .collect();
        let num = |n: &str, d: u32| std::env::var(n).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
        Some(Mutex::new(State {
            ranges,
            show: num("MSLUG_COMPARE_SHOW", 1) as usize,
            stats: BTreeMap::new(),
        }))
    })
    .as_ref()
}

impl State {
    fn inside(&self, e: u32) -> bool {
        self.ranges.iter().any(|&(a, b)| (a..=b).contains(&e))
    }
}

/// Before running the routine of `entry`.
pub fn before(entry: u32, cpu: &Cpu, bus: &NeoGeoBus) {
    let Some(st) = config() else { return };
    // Within a comparison, nested calls do not count.
    let Ok(mut st) = st.try_lock() else { return };
    if st.inside(entry) {
        let n = st.stats.entry(entry).or_default();
        n.real += 1;
        if n.real <= FIRST_CALLS || n.real % THEN_EVERY == 0 {
            check(&mut st, entry, cpu.clone(), bus.clone());
        }
    }
}

fn check(st: &mut State, entry: u32, cpu: Cpu, bus: NeoGeoBus) {
    let f = SYSTEM_PORTS.iter().find(|p| p.entry == entry).expect("entry").run;
    let (mut pc, mut pb) = (cpu.clone(), bus.clone());
    let task = cpu.a[6];
    let run = catch_unwind(AssertUnwindSafe(|| {
        let mut m = CpuMachine { cpu: &mut pc, bus: &mut pb, cycles: 0, halted: None, spent: 0, nested: Vec::new(), hw: None };
        let flow = f(&mut m);
        let halted = m.halted;
        (flow, halted)
    }));
    let s = st.stats.entry(entry).or_default();
    let Ok((flow, halted)) = run else {
        s.panics += 1;
        return;
    };
    if halted.is_some() {
        s.lost += 1;
        return;
    }
    // On being removed, the original may jump to the scheduler from inside a
    // call (with more stack) or not.
    let jumps = matches!(flow, Flow::Goto(_));
    apply_flow(&mut pc, &mut pb, flow, entry);
    let (mut oc, mut ob) = (cpu, bus);
    oc.pending_irq = 0;
    let end = (pc.pc & 0xFF_FFFF, pc.a[7]);
    let reached = (0..MAX_STEPS).any(|_| {
        oc.step(&mut ob);
        oc.pc & 0xFF_FFFF == end.0 && (oc.a[7] == end.1 || jumps && end.1.wrapping_sub(oc.a[7]) < 0x40)
    });
    if !reached {
        s.lost += 1;
        if s.shown.len() < st.show {
            s.shown.push(format!("the original does not reach ${:06X}", end.0));
        }
        return;
    }
    let skip = end.1.saturating_sub(STACK)..end.1;
    let mut diffs = Vec::new();
    for (i, (p, o)) in pb.work_ram.iter().zip(ob.work_ram.iter()).enumerate() {
        let a = RAM + i as u32;
        if p != o && !skip.contains(&a) {
            let name = if (task..task + 0xA0).contains(&a) { format!("task+${:02X}", a - task) } else { format!("${a:06X}") };
            diffs.push(format!("{name}: ROM {o:02X}, port {p:02X}"));
        }
    }
    for (i, (p, o)) in pb.lspc.vram.iter().zip(ob.lspc.vram.iter()).enumerate() {
        if p != o {
            diffs.push(format!("VRAM ${i:04X}: ROM {o:04X}, port {p:04X}"));
        }
    }
    if !diffs.is_empty() {
        s.bad += 1;
        if s.shown.len() < st.show {
            let n = diffs.len();
            diffs.truncate(8);
            s.shown.push(format!("{n} diferencias: {}", diffs.join("; ")));
        }
    }
}

/// Report of the comparison (empty if it is off).
pub fn report() -> String {
    let Some(st) = config() else { return String::new() };
    let Ok(st) = st.lock() else { return String::new() };
    let mut s = String::new();
    let (mut seen, mut bad) = (0, 0);
    for p in SYSTEM_PORTS.iter().filter(|p| st.inside(p.entry)) {
        let d = Stat::default();
        let r = st.stats.get(&p.entry).unwrap_or(&d);
        seen += u32::from(r.real > 0);
        bad += u32::from(r.bad + r.lost > 0);
        s += &format!(
            "  ${:06X} {:48} {:>7} calls {:>5} wrong {:>5} lost {:>4} panics\n",
            p.entry, p.original, r.real, r.bad, r.lost, r.panics
        );
        for d in &r.shown {
            s += &format!("      {d}\n");
        }
    }
    format!("comparison with the ROM: {seen} entries tested, {bad} with differences\n{s}")
}

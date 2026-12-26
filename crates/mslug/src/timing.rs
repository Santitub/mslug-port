//! Where the port gains or loses time relative to the original, on the go
//! (`compare --timing`).
//!
//! Both sides note the hardware cycle on which each step starts: the original,
//! each instruction; the port, each routine. Each step of the port is paired
//! with the same address (and stack) of the original, and what the lead changes
//! from one step to the next is down to the first one. The cycles on which the
//! Z80 receives each sound command are compared too.
use neogeo_hw::System;
use std::collections::{BTreeMap, VecDeque};

/// Start of a step: address, stack and cycle.
#[derive(Clone, Copy)]
pub struct Step {
    pc: u32,
    sp: u32,
    at: u64,
}

pub fn step(sys: &System) -> Step {
    Step { pc: sys.m68k.pc & 0xFF_FFFF, sp: sys.m68k.a[7], at: sys.master_cycles }
}

/// Vblank interrupt.
const VBLANK: u32 = 0x00_08F6;
/// Further apart than this, they are not the same step.
const WINDOW: i64 = 6_000;

#[derive(Default)]
struct Jump {
    times: u32,
    total: i64,
    worst: i64,
    frame: u32,
    /// Step that follows in the worst case.
    next: u32,
}

#[derive(Default)]
pub struct Timing {
    orig: VecDeque<Step>,
    port: VecDeque<(Step, u32)>,
    last: Option<(Step, i64)>,
    lost: BTreeMap<u32, u32>,
    jumps: BTreeMap<u32, Jump>,
    matched: u64,
    exact: u64,
    snd_o: Vec<(u64, u8, u32)>,
    snd_p: Vec<(u64, u8, u32)>,
    /// Vblanks of the original: cycle on which it starts to be served and
    /// instruction it came in on.
    irqs: Vec<(u64, u32)>,
    before: u32,
    /// Changes left to show, in order (`MSLUG_TIMING_LOG=N`).
    log: u32,
}

impl Timing {
    pub fn new() -> Self {
        let log = std::env::var("MSLUG_TIMING_LOG").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        Timing { log, ..Default::default() }
    }

    /// What each side noted in a frame.
    pub fn frame(&mut self, f: u32, o: Vec<Step>, p: Vec<Step>, orig: &mut System, port: &mut System) {
        for s in &o {
            if s.pc == VBLANK {
                self.irqs.push((s.at, self.before));
            }
            self.before = s.pc;
        }
        // Debugging: when each vblank comes in within the frame.
        if self.log > 0 {
            for (n, v, sys) in [("original", &o, &*orig), ("port", &p, &*port)] {
                let t: Vec<String> = v.iter().filter(|s| s.pc == VBLANK || s.pc == 0xC0_044A).map(|s| format!("${:06X} {}", s.pc, sys.master_cycles as i64 - s.at as i64)).collect();
                println!("irq f{f} {n}: {}", t.join(", "));
            }
        }
        self.orig.extend(o);
        self.port.extend(p.into_iter().map(|s| (s, f)));
        for (sys, to) in [(orig, &mut self.snd_o), (port, &mut self.snd_p)] {
            to.extend(sys.sound_times.iter_mut().flat_map(|v| v.drain(..)).map(|(at, v)| (at, v, f)));
        }
        let Some(end) = self.orig.back().map(|s| s.at as i64) else { return };
        while let Some(&(s, f)) = self.port.front() {
            if s.at as i64 + WINDOW > end {
                break;
            }
            self.port.pop_front();
            self.pair(s, f);
        }
    }

    fn pair(&mut self, s: Step, f: u32) {
        while self.orig.front().is_some_and(|o| (o.at as i64) < s.at as i64 - WINDOW) {
            self.orig.pop_front();
        }
        let before = self.last.map_or(0, |l| l.1);
        let near = self
            .orig
            .iter()
            .enumerate()
            .take_while(|(_, o)| o.at as i64 <= s.at as i64 + WINDOW)
            .filter(|(_, o)| (o.pc, o.sp) == (s.pc, s.sp))
            .map(|(i, o)| (i, s.at as i64 - o.at as i64))
            .min_by_key(|&(_, d)| (d - before).abs());
        let Some((i, d)) = near else {
            *self.lost.entry(s.pc).or_default() += 1;
            return;
        };
        self.orig.drain(..=i);
        self.matched += 1;
        self.exact += u64::from(d == 0);
        if let Some((l, was)) = self.last {
            let by = d - was;
            // Half a cycle of rounding on each side with the CPU at double
            // speed.
            if by != 0 && self.log > 0 {
                self.log -= 1;
                println!("  f{f} ${:06X} -> ${:06X}: {was:+} a {d:+}", l.pc, s.pc);
            }
            if by.abs() > 1 {
                let j = self.jumps.entry(l.pc).or_default();
                j.times += 1;
                j.total += by.abs();
                if by.abs() > j.worst.abs() {
                    (j.worst, j.frame, j.next) = (by, f, s.pc);
                }
            }
        }
        self.last = Some((s, d));
    }

    pub fn show(&self) {
        let name = mslug_bridge::symbols::describe;
        println!("timing: {} steps of the port paired, {} on the same cycle", self.matched, self.exact);
        let mut v: Vec<_> = self.jumps.iter().collect();
        v.sort_by_key(|(_, j)| std::cmp::Reverse(j.total));
        println!("  steps that change the lead (times, cycles in total, the worst and its frame):");
        for (pc, j) in v.iter().take(40) {
            println!("    ${pc:06X} {:6} {:8} {:+6} f{} -> ${:06X}  {}", j.times, j.total, j.worst, j.frame, j.next, name(**pc));
        }
        let mut v: Vec<_> = self.lost.iter().collect();
        v.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
        println!("  unpaired: {}", v.iter().take(12).map(|(pc, n)| format!("${pc:06X}:{n}")).collect::<Vec<_>>().join(" "));
        let same = self.snd_o.iter().zip(&self.snd_p).take_while(|(a, b)| a.1 == b.1).count();
        println!("  sound commands: {} and {}, the first {same} equal", self.snd_o.len(), self.snd_p.len());
        let mut hist: BTreeMap<i64, u32> = BTreeMap::new();
        let mut worst = Vec::new();
        let mut by_pc: BTreeMap<u32, BTreeMap<i64, u32>> = BTreeMap::new();
        for (a, b) in self.snd_o.iter().zip(&self.snd_p).take(same) {
            let d = b.0 as i64 - a.0 as i64;
            *hist.entry(d).or_default() += 1;
            let i = self.irqs.partition_point(|q| q.0 <= a.0);
            let at = if i > 0 { self.irqs[i - 1].1 } else { 0 };
            let e = by_pc.entry(at).or_default();
            *e.entry(d).or_default() += 1;
            worst.push((d, a.2, a.1));
        }
        worst.sort_by_key(|w| std::cmp::Reverse(w.0.abs()));
        println!("  lead (cycles: times): {}", hist.iter().map(|(d, n)| format!("{d:+}:{n}")).collect::<Vec<_>>().join(" "));
        println!("  by where the vblank came in on the original (previous instruction):");
        let mut v: Vec<_> = by_pc.iter().collect();
        v.sort_by_key(|(_, h)| std::cmp::Reverse(h.values().sum::<u32>()));
        for (pc, h) in v.iter().take(16) {
            let h = h.iter().map(|(d, n)| format!("{d:+}:{n}")).collect::<Vec<_>>().join(" ");
            println!("    ${pc:06X} {h}  {}", name(**pc));
        }
        println!("  worst (cycles, frame, order):");
        for w in worst.iter().take(15) {
            println!("    {:+} f{} ${:02X}", w.0, w.1, w.2);
        }
    }
}

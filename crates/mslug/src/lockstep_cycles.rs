//! `lockstep-cycles`: on which cycle does the hand-written port diverge from
//! the original game? Tool for the work of "Exact timing"
//! (`docs/CONTRIBUTING.md`).
//!
//! Two machines with the same inputs (a recording of `mslug-sdl --record`, or
//! the automatic coin): the reference with the original program (the
//! original, instruction by instruction) and the other with
//! `--only-manual --keep-going` (each ported routine runs in one go and counts
//! the cycles its port says).
//!
//! - Without `--trace`: per frame, the accumulated cycles of each side and the
//!   different RAM bytes. The first row with a cycle difference is where the
//!   time drift starts. (RAM differences of a few bytes for 1-3 frames may be
//!   just the cut: at the end of the frame, a long routine of the port has
//!   ended and the original is halfway.)
//! - With `--trace`: compares step by step. Each step of the port (an
//!   instruction, or a whole routine) must start on the same cycle and at the
//!   same address as some step of the original. On the first mismatch it shows
//!   the last steps of the port (with what each one spent) and those of the
//!   original around it: the routine to blame is the last step of the port, and
//!   what it should have taken is read in the original's cycles.
//!
//! At the end, without `--trace`, it summarises the video frames on which the
//! game did not advance (slowdown) on each side and the 10 s windows with the
//! most.
//!
//! With `MSLUG_MANUAL_EXACT_CYCLES=1` each ported routine (system ones too)
//! spends what the original takes, measured with the interpreter: this shows
//! whether a mismatch is only timing. Beware: the measurement may fail in
//! routines that do not return to the same point (e.g. `$00080C`, which comes
//! out with more than a million cycles).
use anyhow::Result;
use mslug_code::Program;
use neogeo_hw::replay::Replay;
use neogeo_hw::System;
use std::collections::HashMap;
use std::path::PathBuf;

/// 68000 cycles per frame (the cut of `Program::run_frame`).
const FRAME_CYCLES: i64 = 202_752;
/// RAM not compared: the stack ($10F000-) and the round counter of the vblank
/// wait loop ($106EE0, idle time: it depends on the cycles, not on the game
/// state).
const RAM_LIMIT: usize = 0xF000;
const IDLE_COUNTER: std::ops::Range<usize> = 0x6EE0..0x6EE2;
/// Game frame counter ($106F28): if it does not advance on a vblank, that video
/// frame repeats the picture (slowdown).
const FRAME_COUNTER: usize = 0x6F28;
/// Window for the slowdown summary (10 s).
const WINDOW: u32 = 600;

fn ram_diff(a: &System, b: &System) -> Vec<usize> {
    (0..RAM_LIMIT)
        .filter(|&i| !IDLE_COUNTER.contains(&i) && a.bus.work_ram[i] != b.bus.work_ram[i])
        .collect()
}

/// Inputs of frame `f`: those of the recording or the automatic ones.
fn inputs(rp: &mut Option<Replay>, sys: &mut System, coin: u32, f: u32) {
    match rp {
        Some(r) => {
            r.apply(sys, f);
        }
        None => crate::auto_inputs(sys, coin, f),
    }
}

/// A frame: steps until the budget is spent. Returns the cycles.
fn frame(p: &mut Program, sys: &mut System, mut each: impl FnMut(u32, u64)) -> u64 {
    let mut budget = FRAME_CYCLES * i64::from(p.cpu_speed());
    let mut used = 0u64;
    while budget > 0 {
        let pc = sys.m68k.pc & 0xFF_FFFF;
        let u = u64::from(p.step(sys));
        each(pc, u);
        used += u;
        budget -= u as i64;
    }
    sys.dbg_frame = sys.dbg_frame.wrapping_add(1);
    used
}

pub fn run(rom: &PathBuf, replay: Option<PathBuf>, frames: Option<u32>, coin: u32, trace: bool) -> Result<()> {
    let mut r = crate::load(rom)?;
    let mut n = crate::load(rom)?;
    let mut pr = Program::new();
    let mut pn = Program::keep_going();
    mslug_bridge::system::set_mode(true, true);
    mslug_bridge::system::set_keep_going(true);
    let k = mslug_bridge::install_all(|a, f| pn.set_override(a, f));
    eprintln!("manual port: {k} routines replaced by hand-written Rust");
    let mut rp1 = crate::load_replay(replay.as_deref())?;
    let mut rp2 = match &replay {
        Some(p) => Some(Replay::load(p).map_err(anyhow::Error::msg)?),
        None => None,
    };
    let frames = crate::frames_for(frames, rp1.as_ref());
    if let Some(rp) = &rp1 {
        pr.set_cpu_speed(rp.cpu);
        pn.set_cpu_speed(rp.cpu);
    }
    if trace {
        return run_trace(&mut r, &mut n, &mut pr, &mut pn, &mut rp1, &mut rp2, frames, coin);
    }
    let (mut tr, mut tn) = (0u64, 0u64);
    let mut first_cycles = None;
    let mut shown = 0;
    let (mut lag_r, mut lag_n) = (0u32, 0u32);
    let mut windows: Vec<(u32, u32)> = Vec::new();
    for f in 0..frames {
        let (fc_r, fc_n) = (r.bus.work_ram[FRAME_COUNTER], n.bus.work_ram[FRAME_COUNTER]);
        inputs(&mut rp1, &mut r, coin, f);
        inputs(&mut rp2, &mut n, coin, f);
        tr += frame(&mut pr, &mut r, |_, _| {});
        tn += frame(&mut pn, &mut n, |_, _| {});
        if (f / WINDOW) as usize >= windows.len() {
            windows.push((0, 0));
        }
        let w = windows.last_mut().unwrap();
        if r.bus.work_ram[FRAME_COUNTER] == fc_r {
            lag_r += 1;
            w.0 += 1;
        }
        if n.bus.work_ram[FRAME_COUNTER] == fc_n {
            lag_n += 1;
            w.1 += 1;
        }
        let d = ram_diff(&r, &n);
        if tr != tn && first_cycles.is_none() {
            first_cycles = Some(f);
            println!("frame {f}: first cycle difference (original {tr}, port {tn})");
        }
        if !d.is_empty() && shown < 20 {
            shown += 1;
            let s: Vec<String> = d.iter().take(10)
                .map(|&i| format!("${:06X} {:02X}/{:02X}", 0x10_0000 + i, r.bus.work_ram[i], n.bus.work_ram[i]))
                .collect();
            println!("frame {f}: cycles {:+}; RAM differs in {} bytes (original/port): {}", tn as i64 - tr as i64, d.len(), s.join(" "));
        }
    }
    println!("video frames on which the game does not advance: original {lag_r} ({:.1} %), port {lag_n} ({:.1} %)",
        100.0 * f64::from(lag_r) / f64::from(frames), 100.0 * f64::from(lag_n) / f64::from(frames));
    let mut worst: Vec<(usize, &(u32, u32))> = windows.iter().enumerate().collect();
    worst.sort_by_key(|(_, w)| std::cmp::Reverse(w.0));
    for (i, (a, b)) in worst.iter().take(6) {
        let i = *i as u32;
        println!("  frames {}-{}: original {a} not advancing out of {WINDOW}, port {b}", i * WINDOW, (i + 1) * WINDOW - 1);
    }
    println!("end ({frames} frames): cycles original {tr}, port {tn} ({:+})", tn as i64 - tr as i64);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_trace(
    r: &mut System,
    n: &mut System,
    pr: &mut Program,
    pn: &mut Program,
    rp1: &mut Option<Replay>,
    rp2: &mut Option<Replay>,
    frames: u32,
    coin: u32,
) -> Result<()> {
    // Steps of the original (start cycle → address) of the last frames, and the
    // last steps of the port.
    let mut steps: HashMap<u64, u32> = HashMap::new();
    let mut recent: Vec<(u64, u32, u64)> = Vec::new();
    let (mut cr, mut cn) = (0u64, 0u64);
    let describe = mslug_bridge::symbols::describe;
    for f in 0..frames {
        inputs(rp1, r, coin, f);
        inputs(rp2, n, coin, f);
        if f % 2 == 0 {
            let lim = cn.saturating_sub(3 * FRAME_CYCLES as u64 * u64::from(pn.cpu_speed()));
            steps.retain(|&c, _| c >= lim);
        }
        frame(pr, r, |pc, u| {
            steps.insert(cr, pc);
            cr += u;
        });
        let mut bad = None;
        frame(pn, n, |pc, u| {
            if bad.is_none() && steps.get(&cn) != Some(&pc) {
                bad = Some((cn, pc));
            }
            if bad.is_none() {
                recent.push((cn, pc, u));
                if recent.len() > 12 {
                    recent.remove(0);
                }
            }
            cn += u;
        });
        if let Some((c, pc)) = bad {
            println!("frame {f}, cycle {c}: the port starts a step at ${pc:06X} ({}) and the original does not", describe(pc));
            println!("last steps of the port (cycle, address, cycles spent):");
            for (c, p, u) in &recent {
                println!("  {c}: ${p:06X} {} (+{u})", describe(*p));
            }
            let from = recent.first().map_or(c, |x| x.0);
            let mut around: Vec<(u64, u32)> = steps.iter().filter(|(&k, _)| k >= from && k <= c + 400).map(|(&k, &v)| (k, v)).collect();
            around.sort();
            println!("steps of the original in that stretch:");
            for (k, p) in around.iter().rev().take(40).rev() {
                println!("  {k}: ${p:06X} {}", describe(*p));
            }
            return Ok(());
        }
        if f % 1000 == 0 {
            eprintln!("frame {f}: ok");
        }
    }
    println!("{frames} frames: each step of the port starts where one of the original does");
    Ok(())
}

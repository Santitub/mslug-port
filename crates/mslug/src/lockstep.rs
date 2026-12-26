//! `lockstep-manual`: the original program against the same game with the
//! hand-ported routines in place, frame by frame.

use anyhow::{bail, Result};
use mslug_code::Program;
use neogeo_hw::cpu::m68k::Cpu;
use std::path::PathBuf;

fn cpu_diff(a: &Cpu, b: &Cpu) -> Vec<String> {
    let mut v = Vec::new();
    for i in 0..8 {
        if a.d[i] != b.d[i] {
            v.push(format!("D{i} ref={:08X} rust={:08X}", a.d[i], b.d[i]));
        }
        if a.a[i] != b.a[i] {
            v.push(format!("A{i} ref={:08X} rust={:08X}", a.a[i], b.a[i]));
        }
    }
    if a.sr.0 != b.sr.0 {
        v.push(format!("SR ref={:04X} rust={:04X}", a.sr.0, b.sr.0));
    }
    if a.pc != b.pc {
        v.push(format!("PC ref={:06X} rust={:06X}", a.pc, b.pc));
    }
    if a.usp != b.usp {
        v.push(format!("USP ref={:08X} rust={:08X}", a.usp, b.usp));
    }
    if a.ssp != b.ssp {
        v.push(format!("SSP ref={:08X} rust={:08X}", a.ssp, b.ssp));
    }
    if a.stopped != b.stopped {
        v.push(format!("stopped ref={} rust={}", a.stopped, b.stopped));
    }
    v
}

/// The original program (reference) against the same game with the
/// hand-ported routines replaced (`--manual`). The comparison is not
/// instruction by instruction but of the **game state** (RAM except the stack,
/// palette) at the end of each frame. If a caller depended on a register or
/// flag that the original routine leaves and the Rust one does not, it would
/// show here.
pub fn run_manual(rom: &PathBuf, frames: u32, coin: u32, fuzz: Option<u64>, atomic_ref: bool) -> Result<()> {
    let mut r = crate::load(rom)?;
    let mut n = crate::load(rom)?;
    let mut pr = Program::new();
    let mut pn = Program::new();
    let k = mslug_bridge::install(|a, f| pn.set_override(a, f));
    eprintln!("{k} routines replaced by hand-written Rust");
    if atomic_ref {
        // Reference with the same granularity: each original routine in a
        // single step.
        mslug_bridge::install_with(|a, f| pr.set_override(a, f), mslug_bridge::call_rom_atomic);
    }
    let mut fr = fuzz.map(crate::Fuzz::new);
    let mut fn_ = fuzz.map(crate::Fuzz::new);
    for f in 0..frames {
        match (fr.as_mut(), fn_.as_mut()) {
            (Some(a), Some(b)) => {
                a.inputs(&mut r, f);
                b.inputs(&mut n, f);
            }
            _ => {
                crate::auto_inputs(&mut r, coin, f);
                crate::auto_inputs(&mut n, coin, f);
            }
        }
        if atomic_ref && std::env::var_os("MSLUG_MANUAL_EXACT_CYCLES").is_some() {
            // Same number of steps and cycles on both sides: the flow can be
            // compared instruction by instruction.
            let mut budget: u64 = 202_752;
            let mut hist: std::collections::VecDeque<(u32, String)> = Default::default();
            // MSLUG_WATCH=1004C7: stop at the first step on which that RAM byte
            // differs.
            let watch = std::env::var("MSLUG_WATCH").ok()
                .and_then(|v| u32::from_str_radix(&v, 16).ok())
                .map(|a| (a & 0xFFFF) as usize);
            while budget > 0 {
                let pc = r.m68k.pc & 0xFF_FFFF;
                let c1 = pr.step(&mut r);
                let c2 = pn.step(&mut n);
                let d = cpu_diff(&r.m68k, &n.m68k);
                hist.push_back((pc, d.join(" ")));
                if hist.len() > 12 {
                    hist.pop_front();
                }
                let wdiff = watch.is_some_and(|w| r.bus.work_ram[w] != n.bus.work_ram[w]);
                if r.m68k.pc != n.m68k.pc || c1 != c2 || wdiff {
                    let h: Vec<String> = hist.iter().map(|(a, d)| format!("  ${a:06X} {d}")).collect();
                    bail!("frame {f}: the flow diverges (cycles {c1}/{c2}); last steps (pc, different regs after it):\n{}", h.join("\n"));
                }
                budget = budget.saturating_sub(u64::from(c1));
            }
            r.dbg_frame = r.dbg_frame.wrapping_add(1);
            n.dbg_frame = n.dbg_frame.wrapping_add(1);
        } else {
            pr.run_frame(&mut r);
            pn.run_frame(&mut n);
        }
        // The 68000 stack is at the end of the work RAM ($10F000-). $106EE0:
        // round counter of the vblank wait loop (the frame's idle time): it
        // depends on the cycles, not on the game state.
        let lim = 0xF000;
        let d: Vec<usize> = (0..lim)
            .filter(|&i| !(0x6EE0..0x6EE2).contains(&i) && r.bus.work_ram[i] != n.bus.work_ram[i])
            .collect();
        if !d.is_empty() {
            let shown: Vec<String> = d.iter().take(12)
                .map(|&i| format!("${:06X} ref={:02X} manual={:02X}", 0x10_0000 + i, r.bus.work_ram[i], n.bus.work_ram[i]))
                .collect();
            bail!("frame {f}: RAM differs in {} bytes: {}", d.len(), shown.join(", "));
        }
        if r.bus.palette_ram[..] != n.bus.palette_ram[..] {
            bail!("frame {f}: palette differs");
        }
        if f % 1000 == 0 {
            eprintln!("frame {f}: ok");
        }
    }
    println!("manual OK: {frames} frames with the manual port in place, same state as the original");
    Ok(())
}

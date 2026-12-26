//! Verification of the hand-written port (`mslug-game`) against the ROM. The
//! original routine -> Rust function table is in `mslug-bridge`, with an
//! adapter per routine that translates the registers of the original call into
//! the Rust arguments.
//!
//! During a game (which always follows the ROM), each time the PC reaches one
//! of those routines:
//!   1. the ROM runs up to its `rts` → reference RAM;
//!   2. from the same initial state the Rust function is called on a copy of
//!      the RAM → ported RAM;
//!   3. the RAMs are compared (and the returned value, if any).
//!
//! Registers, flags and cycles are not compared: the readable port does not
//! reproduce them, only the **observable behaviour**.

use anyhow::Result;
use mslug_bridge::{apply_ret, rom_ret, Fx, Port, Ram, CALLEES, PORTS};
use neogeo_hw::cpu::m68k::Bus;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

#[derive(Default)]
struct Stats {
    /// Times the game has called the routine.
    seen: u64,
    /// Calls checked (sampling: all of the first 1000 and then fewer and fewer,
    /// to cover the whole game at a reasonable cost).
    calls: u64,
    fails: u64,
    first: Option<String>,
    /// Calls in which the CPU after the replacement (`mslug-sdl --manual`) is
    /// not left as the ROM leaves it (registers / flags). Not a failure of the
    /// readable port, but one of the replacement if the caller uses them.
    reg_diffs: u64,
    reg_kinds: std::collections::BTreeSet<String>,
}

pub fn run(rom: &PathBuf, frames: u32, coin: u32, fuzz: Option<u64>) -> Result<()> {
    let mut sys = crate::load(rom)?;
    let mut fz = fuzz.map(crate::Fuzz::new);
    let mut stats: BTreeMap<u32, Stats> = BTreeMap::new();
    let mut skip: Option<u32> = None;
    let index: HashMap<u32, usize> = PORTS.iter().enumerate().map(|(i, p)| (p.entry, i)).collect();
    for f in 0..frames {
        match fz.as_mut() {
            Some(z) => z.inputs(&mut sys, f),
            None => crate::auto_inputs(&mut sys, coin, f),
        }
        let mut budget: i64 = 202_752;
        while budget > 0 {
            let pc = sys.m68k.pc & 0xFF_FFFF;
            if skip != Some(pc) {
                if let Some(&i) = index.get(&pc) {
                    let st = stats.entry(pc).or_default();
                    st.seen += 1;
                    if st.seen % (st.seen / 1000).max(1) == 0 {
                        check(&mut sys, &PORTS[i], st);
                        skip = Some(pc);
                        continue;
                    }
                }
            }
            skip = None;
            budget -= i64::from(sys.step());
        }
    }
    println!("{:<34} {:<42} {:>9} {:>8} {:>6} {:>7}", "original", "Rust", "calls", "checked", "failures", "regs≠");
    let mut bad = false;
    let (mut tc, mut tf) = (0, 0);
    for p in PORTS {
        let s = stats.remove(&p.entry).unwrap_or_default();
        println!("{:<34} {:<42} {:>9} {:>8} {:>6} {:>7}", p.original, p.rust, s.seen, s.calls, s.fails, s.reg_diffs);
        if !s.reg_kinds.is_empty() {
            println!("    different registers/flags after the replacement: {}",
                     s.reg_kinds.iter().cloned().collect::<Vec<_>>().join(" "));
        }
        tc += s.calls;
        tf += s.fails;
        if let Some(m) = s.first {
            println!("    first failure: {m}");
            bad = true;
        }
    }
    println!("total: {tc} calls checked, {tf} failures ({frames} frames)");
    if bad {
        anyhow::bail!("some functions of the manual port do not behave like the ROM");
    }
    Ok(())
}

fn check(sys: &mut neogeo_hw::System, p: &Port, st: &mut Stats) {
    let cpu0 = sys.m68k.clone();
    let ram0 = sys.bus.work_ram.to_vec();
    let irq = sys.m68k.pending_irq;
    sys.m68k.pending_irq = 0;

    // --- ROM up to the rts, noting the calls to unported routines
    let ret_sp = cpu0.a[7].wrapping_add(4);
    let ret_pc = sys.bus.read32(cpu0.a[7] & 0xFF_FFFF) & 0xFF_FFFF;
    let mut rom_calls: Vec<(&'static str, u32)> = Vec::new();
    let mut steps = 0;
    loop {
        let pc = sys.m68k.pc & 0xFF_FFFF;
        if let Some((_, n, arg)) = CALLEES.iter().find(|(a, _, _)| *a == pc) {
            rom_calls.push((n, arg(&sys.m68k)));
        }
        sys.m68k.step(&mut sys.bus);
        steps += 1;
        if (sys.m68k.pc & 0xFF_FFFF == ret_pc && sys.m68k.a[7] == ret_sp) || steps > 1_000_000 {
            break;
        }
    }
    let ram_rom = sys.bus.work_ram.to_vec();
    let cpu_rom = sys.m68k.clone();

    // --- Rust from the same state
    let mut ram_rust = ram0.clone();
    let mut fx = Fx::default();
    let got = (p.run)(&cpu0, &mut Ram::new(&mut ram_rust), &mut fx);
    let want = rom_ret(got, &cpu_rom);

    // CPU as the replacement would leave it (`mslug_bridge::call_rust`).
    let mut cpu_sub = cpu0.clone();
    apply_ret(&mut cpu_sub, got, ret_pc);
    let mut rk = Vec::new();
    for i in 0..8 {
        if cpu_sub.d[i] != cpu_rom.d[i] {
            rk.push(format!("D{i}"));
        }
        if cpu_sub.a[i] != cpu_rom.a[i] {
            rk.push(format!("A{i}"));
        }
    }
    for (bit, n) in [(1u16, "C"), (2, "V"), (4, "Z"), (8, "N"), (16, "X")] {
        if cpu_sub.sr.0 & bit != cpu_rom.sr.0 & bit {
            rk.push(n.to_string());
        }
    }
    if cpu_sub.pc & 0xFF_FFFF != cpu_rom.pc & 0xFF_FFFF {
        rk.push("PC".into());
    }
    if !rk.is_empty() {
        st.reg_diffs += 1;
        st.reg_kinds.extend(rk);
    }

    // The unported routines called by the ROM write their own RAM: the RAM is
    // only compared if there were no calls (if there were, they must be the
    // same ones, and the RAM outside the block of new entities is compared).
    let mut diffs = Vec::new();
    if got != want {
        diffs.push(format!("returns rom={want:?} rust={got:?}"));
    }
    if rom_calls != fx.calls {
        diffs.push(format!("calls rom={rom_calls:?} rust={:?}", fx.calls));
    }
    if rom_calls.is_empty() {
        let bad: Vec<usize> = (0..ram_rom.len()).filter(|&i| ram_rom[i] != ram_rust[i]).collect();
        // The stack (near A7) is not game state.
        let sp = (cpu0.a[7] & 0xFFFF) as usize;
        let bad: Vec<usize> = bad.into_iter().filter(|&i| !(sp.saturating_sub(0x200)..sp + 8).contains(&i)).collect();
        if let Some(&i) = bad.first() {
            diffs.push(format!("RAM: {} different bytes, first ${:06X} rom={:02X} rust={:02X}",
                               bad.len(), 0x10_0000 + i, ram_rom[i], ram_rust[i]));
        }
    }
    st.calls += 1;
    if !diffs.is_empty() {
        st.fails += 1;
        if st.first.is_none() {
            st.first = Some(format!("call {}: {}", st.calls, diffs.join("; ")));
        }
    }

    // --- the game goes on through the ROM from the initial state
    sys.m68k = cpu0;
    sys.m68k.pending_irq = irq;
    sys.bus.work_ram.copy_from_slice(&ram0);
}

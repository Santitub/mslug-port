//! Progress of the hand-written port: functions of the game (the code routines
//! of the decompilation), how many already have a readable Rust function, the
//! percentage (by number and by bytes) and how far the game gets in manual-only
//! mode (`--only-manual`).

use anyhow::Result;
use mslug_bridge::symbols;
use std::collections::HashSet;
use std::path::PathBuf;

/// Routines of the decompilation: `addr  size  name  file  kind`.
static FUNCS: &str = include_str!("../../../tools/symbols/functions.tsv");

/// Boot script task and its cursor (the scene in progress).
const SCRIPT_TASK: u32 = 0x10_01C0;
const SCRIPT_CURSOR: u32 = 0x70;

struct Func {
    addr: u32,
    size: u32,
}

fn code_functions() -> Vec<Func> {
    FUNCS
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() < 5 || !(f[4] == "code" || f[4] == "mixed") {
                return None;
            }
            Some(Func { addr: u32::from_str_radix(f[0], 16).ok()?, size: f[1].parse().ok()? })
        })
        .collect()
}

pub fn run(rom: &PathBuf, frames: u32, coin: u32) -> Result<()> {
    // --- funciones portadas
    let funcs = code_functions();
    let starts: HashSet<u32> = funcs.iter().map(|f| f.addr).collect();
    let mut ported: HashSet<u32> = mslug_bridge::PORTS.iter().map(|p| p.entry).collect();
    ported.extend(mslug_bridge::system::SYSTEM_PORTS.iter().map(|p| p.entry));
    let entries = ported.len();
    let done: Vec<&Func> = funcs.iter().filter(|f| ported.contains(&f.addr)).collect();
    let total_bytes: u64 = funcs.iter().map(|f| u64::from(f.size)).sum();
    let done_bytes: u64 = done.iter().map(|f| u64::from(f.size)).sum();
    let other = ported.iter().filter(|a| !starts.contains(a)).count();

    // --- how far the manual-only mode gets
    let mut sys = crate::load(rom)?;
    let mut prog = mslug_code::Program::manual_only();
    mslug_bridge::system::set_mode(true, true);
    mslug_bridge::install_all(|a, f| prog.set_override(a, f));
    let mut halt = None;
    for f in 0..frames {
        crate::auto_inputs(&mut sys, coin, f);
        prog.run_frame(&mut sys);
        if let Some(pc) = prog.halted_at {
            halt = Some((f, pc));
            break;
        }
    }
    let ram = |a: u32| -> u32 {
        let i = (a - 0x10_0000) as usize;
        u32::from_be_bytes([sys.bus.work_ram[i], sys.bus.work_ram[i + 1], sys.bus.work_ram[i + 2], sys.bus.work_ram[i + 3]])
    };
    let cursor = ram(SCRIPT_TASK + SCRIPT_CURSOR);
    let scene = match rom_u32(&sys, cursor) {
        Some(h) => symbols::describe(h),
        None => "?".into(),
    };

    println!("Progress of the hand-written port");
    println!(
        "  functions of the game (code of the decompilation): {}  ({} bytes)",
        funcs.len(),
        total_bytes
    );
    println!(
        "  ported with a readable Rust function:              {}  ({:.2} %)",
        done.len(),
        100.0 * done.len() as f64 / funcs.len() as f64
    );
    println!(
        "  by bytes of code:                                  {} of {}  ({:.2} %)",
        done_bytes,
        total_bytes,
        100.0 * done_bytes as f64 / total_bytes as f64
    );
    println!("  entries replaced (incl. {other} internal entry points or vectors): {entries}");
    match halt {
        Some((f, pc)) => println!(
            "  --only-manual: reaches frame {f}; stops at ${pc:06X} = {}; script scene: {scene}",
            symbols::describe(pc)
        ),
        None => println!("  --only-manual: {frames} frames without stopping; script scene: {scene}"),
    }
    Ok(())
}

/// Long word of the program ROM (the scene is a pointer of the script's list,
/// which is in the P-ROM).
fn rom_u32(sys: &neogeo_hw::System, a: u32) -> Option<u32> {
    let p = &sys.bus.p_rom;
    let off = match a {
        0..=0x0F_FFFF => a as usize,
        0x20_0000..=0x2F_FFFF => (a - 0x10_0000) as usize,
        _ => return None,
    };
    let b = p.get(off..off + 4)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

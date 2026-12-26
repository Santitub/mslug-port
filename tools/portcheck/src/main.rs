//! Checks ported system routines call by call against the ROM.
//!
//! Plays a recording in `--keep-going` with the whole port and, each time the
//! CPU enters one of the chosen entries, runs from the same state the Rust
//! function and the original (interpreter up to the same return point) and
//! compares the work RAM (without the stack) and the VRAM.
//!
//! It only sees the entries reached from ROM code. With `--leave-in-rom` the
//! chosen entries are not replaced (the ROM runs) and so the calls between them
//! are seen too; the game follows the original's path and is not diverted by
//! what is being compared.
//!
//! Usage (from the repo root):
//!   tools/portcheck/target/release/portcheck --replay records/GAME.txt \
//!       --ranges 03FF24-040268,077190 [--frames N] [--leave-in-rom] [--audio] [--rom internal/mslug.zip] [--bios internal/bios.zip]
//!
//! `--audio` emulates the sound like `mslug-sdl` (the game may take another
//! path than without it) and `--bios` loads the BIOS of another zip, like
//! `mslug-sdl` (`internal/bios.zip`); `mslug play` uses the romset's. To follow
//! the same path as `mslug-sdl`: `--audio --bios internal/bios.zip`.
use mslug_code::Program;
use neogeo_hw::replay::Replay;
use neogeo_hw::{RomSet, System, SystemConfig};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

/// 68000 cycles per frame (12 MHz / 59.18 Hz), like the rest of the tools.
const FRAME_CYCLES: i64 = 202_752;
/// Checks per entry at most (afterwards, one in every N).
const SAMPLES: u32 = 300;

fn load(rom: &str, bios: Option<&str>, audio: bool) -> System {
    // With sound (like `mslug-sdl`) the Z80 answers at another pace and the
    // game takes another path than with `mslug play`.
    let rate = audio.then_some(55_555);
    let mut s = System::new(SystemConfig { hardware: neogeo_hw::Hardware::Mvs, trace_cpu: false, trace_audio_io: false, audio_sample_rate: rate });
    let mut rs = RomSet::default();
    // The separate BIOS is loaded first and takes precedence over the romset's
    // (as in `mslug-sdl`).
    if let Some(b) = bios {
        rs.load_parent_bios_zip(Path::new(b)).expect("BIOS");
    }
    rs.load_cart_any(Path::new(rom)).expect("ROM");
    s.load(rs).expect("ROM");
    s.reset();
    s
}

fn parse_ranges(s: &str) -> Vec<(u32, u32)> {
    s.split(',')
        .filter(|x| !x.is_empty())
        .map(|x| {
            let h = |v: &str| u32::from_str_radix(v.trim().trim_start_matches('$').trim_start_matches("0x").replace('_', "").as_str(), 16).expect("hex address");
            match x.split_once('-') {
                Some((a, b)) => (h(a), h(b)),
                None => (h(x), h(x)),
            }
        })
        .collect()
}

#[derive(Default, Clone)]
struct Stat {
    seen: u32,
    checked: u32,
    first_fail: Option<String>,
    fails: u32,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let opt = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let replay = opt("--replay").expect("--replay is missing");
    let ranges = parse_ranges(&opt("--ranges").expect("--ranges is missing"));
    let rom = opt("--rom").unwrap_or_else(|| "internal/mslug.zip".into());
    let leave = args.iter().any(|a| a == "--leave-in-rom");
    let wanted = |x: u32| ranges.iter().any(|&(a, b)| (a..=b).contains(&x));

    let mut rp = Replay::load(Path::new(&replay)).expect("recording");
    let frames: u32 = opt("--frames").map(|v| v.parse().unwrap()).unwrap_or(rp.frames);
    let bios = opt("--bios");
    let mut sys = load(&rom, bios.as_deref(), args.iter().any(|a| a == "--audio"));
    let mut prog = Program::keep_going();
    prog.set_cpu_speed(rp.cpu);
    mslug_bridge::system::set_mode(true, true);
    mslug_bridge::system::set_keep_going(true);
    mslug_bridge::install_all(|x, f| {
        if !(leave && wanted(x)) {
            prog.set_override(x, f)
        }
    });
    let entries: HashSet<u32> = mslug_bridge::system::SYSTEM_PORTS.iter().map(|p| p.entry).filter(|&e| wanted(e)).collect();
    if entries.is_empty() {
        eprintln!("no entry of SYSTEM_PORTS in those ranges");
        std::process::exit(2);
    }

    let mut st: BTreeMap<u32, Stat> = BTreeMap::new();
    for f in 0..frames {
        rp.apply(&mut sys, f);
        let mut budget = FRAME_CYCLES;
        while budget > 0 {
            let pc = sys.m68k.pc & 0xFF_FFFF;
            if entries.contains(&pc) {
                let e = st.entry(pc).or_default();
                e.seen += 1;
                if e.seen % (e.seen / SAMPLES).max(1) == 0 {
                    e.checked += 1;
                    if let Some(msg) = compare(&sys, f) {
                        e.fails += 1;
                        e.first_fail.get_or_insert(msg);
                    }
                }
            }
            budget -= prog.step(&mut sys) as i64;
        }
        sys.dbg_frame = sys.dbg_frame.wrapping_add(1);
    }

    let mut fails = 0;
    println!("{:<8} {:<45} {:>8} {:>6} {:>6}  first failure", "entry", "original", "calls", "check", "wrong");
    for p in mslug_bridge::system::SYSTEM_PORTS.iter().filter(|p| entries.contains(&p.entry)) {
        let s = st.get(&p.entry).cloned().unwrap_or_default();
        if s.fails > 0 {
            fails += 1;
        }
        println!("{:06X}   {:<45} {:>8} {:>6} {:>6}  {}", p.entry, p.original, s.seen, s.checked, s.fails, s.first_fail.unwrap_or_default());
    }
    let unseen = entries.iter().filter(|e| !st.contains_key(e)).count();
    println!("entries: {}  without calls: {unseen}  with failures: {fails}", entries.len());
    std::process::exit(if fails > 0 { 1 } else { 0 });
}

/// Runs the Rust function and the original from the current state and returns
/// the first difference (or `None` if they match).
fn compare(sys: &System, f: u32) -> Option<String> {
    let mut cr = sys.m68k.clone();
    let mut br = sys.bus.clone();
    cr.pending_irq = 0;
    mslug_bridge::system::call_system_any(&mut cr, &mut br)?;
    let target = (cr.pc & 0xFF_FFFF, cr.a[7]);
    let mut co = sys.m68k.clone();
    let mut bo = sys.bus.clone();
    co.pending_irq = 0;
    let mut reached = false;
    for _ in 0..3_000_000 {
        co.step(&mut bo);
        if (co.pc & 0xFF_FFFF, co.a[7]) == target {
            reached = true;
            break;
        }
    }
    if !reached {
        return Some(format!("f{f}: the ROM does not reach {:06X}", target.0));
    }
    let sp = (sys.m68k.a[7] & 0xFFFF) as usize;
    let ram: Vec<usize> = (0..0x10000usize)
        .filter(|&i| !(sp.saturating_sub(0x800)..sp).contains(&i) && bo.work_ram[i] != br.work_ram[i])
        .collect();
    let vram = (0..0x8000usize).find(|&i| bo.lspc.vram[i] != br.lspc.vram[i]);
    if ram.is_empty() && vram.is_none() {
        return None;
    }
    let first: Vec<String> = ram
        .iter()
        .take(6)
        .map(|&i| format!("{:06X} rom {:02X} / rust {:02X}", 0x10_0000 + i, bo.work_ram[i], br.work_ram[i]))
        .collect();
    Some(format!("f{f} a6={:06X}: RAM {} {:?} VRAM {:?}", sys.m68k.a[6] & 0xFF_FFFF, ram.len(), first, vram))
}

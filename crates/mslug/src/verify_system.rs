//! Verification of the ported system routines (`mslug_bridge::system`) against
//! the ROM.
//!
//! During a game (which goes on through the ROM, except a recording, which goes
//! on through the port as it was played: see `follow_port`), each time the PC
//! reaches the entry of a ported system routine:
//!   1. from a copy of the full state (CPU and bus: RAM, palette, VRAM, video
//!      and sound registers) the Rust function runs, and says how execution
//!      goes on (returns, `rte`, jumps, calls a task or waits) → target PC and
//!      stack;
//!   2. from another copy the ROM runs until it reaches that same PC with that
//!      same stack;
//!   3. RAM (except the stack area), palette, VRAM and the last command to the
//!      Z80 are compared. Different registers are counted separately.
//!
//! The system routines call routines not ported yet: on the Rust side they run
//! with the interpreter, as on the ROM side.

use anyhow::Result;
use neogeo_hw::cpu::m68k::Bus;
use mslug_bridge::system::{call_system, set_mode, SYSTEM_PORTS};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

#[derive(Default)]
pub(crate) struct Stats {
    seen: u64,
    calls: u64,
    fails: u64,
    first: Option<String>,
    /// Calls in which the ROM ends on its fault screen and the port answers
    /// that the card is damaged (`bios_card::misplaced`).
    faults: u64,
    reg_diffs: u64,
    reg_kinds: BTreeSet<String>,
}

/// Shortcuts for the battery to reach missions 2 to 6 without a recording. They
/// are written to the common machine, outside the comparisons: the ROM and the
/// port always start from the same state.
#[derive(Default)]
pub struct Shortcut {
    /// Mission to start at (0 = the first).
    pub mission: Option<u8>,
    /// Bytes rewritten at the start of each frame of the game. The third value
    /// is how many game frames to wait first.
    pub hold: Vec<(u32, u8, u32)>,
    /// Frames between spawns of the parade.
    pub parade: Option<u32>,
    /// Parade of these templates only (empty: all).
    pub actors: Vec<u16>,
    /// List of the script launched instead of the mission's.
    pub script: Option<u32>,
}

impl Shortcut {
    /// `hold` = `ADDR=VALUE[@FRAMES],...`, address and value in hexadecimal.
    pub fn new(mission: Option<u8>, hold: Option<&str>, parade: Option<u32>, actors: Vec<u16>, script: Option<&str>) -> Result<Self> {
        let mut v = Vec::new();
        for p in hold.unwrap_or("").split(',').filter(|p| !p.is_empty()) {
            let (a, b) = p.split_once('=').ok_or_else(|| anyhow::anyhow!("--hold: \"=\" missing in {p}"))?;
            let (b, wait) = b.split_once('@').unwrap_or((b, "0"));
            v.push((u32::from_str_radix(a, 16)?, u8::from_str_radix(b, 16)?, wait.parse()?));
        }
        let script = script.map(|s| u32::from_str_radix(s, 16)).transpose()?;
        Ok(Self { mission, hold: v, parade, actors, script })
    }

    fn any(&self) -> bool {
        self.mission.is_some() || !self.hold.is_empty() || self.parade.is_some() || self.script.is_some()
    }
}

/// `BootScr_MsgSelect_Dispatch_001452` (`system::msg_select::select`): chooses
/// the mission's list by `SAVED_INDEX`.
const MISSION_SELECT: u32 = 0x00_1452;
/// `SchedulerDispatch_LoopB_000FE0` (`system::script::next`): moves on to the
/// next step of the list.
const SCRIPT_NEXT: u32 = 0x00_0FE0;

/// Parade: how far it advances in the list from one game to the next.
const PARADE_STRIDE: usize = 47;

pub fn run(rom: &PathBuf, frames: u32, coin: u32, fuzz: Option<u64>, mut replay: Option<neogeo_hw::replay::Replay>, shortcut: &Shortcut, card: Option<&std::path::Path>) -> Result<()> {
    set_mode(false, true);
    // A recording without shortcuts is followed as it was played: through the
    // port.
    let played = replay.is_some() && !shortcut.any();
    let mut sys = if played { crate::load_like_sdl(rom)? } else { crate::load(rom)? };
    if let Some(p) = card.filter(|p| p.exists()) {
        let b = std::fs::read(p)?;
        anyhow::ensure!(b.len() == sys.bus.memcard_ram.len(), "{}: not a memory card", p.display());
        sys.bus.memcard_ram.copy_from_slice(&b);
    }
    let mut fz = fuzz.map(crate::Fuzz::new);
    let mut stats: BTreeMap<u32, Stats> = BTreeMap::new();
    let index: HashMap<u32, usize> = SYSTEM_PORTS.iter().enumerate().map(|(i, p)| (p.entry, i)).collect();
    let mut skip: Option<u32> = None;
    let mut mission = shortcut.mission;
    let mut script = shortcut.script;
    let (mut playing, mut started) = (false, 0);
    // The parade: the seed and the mission share the list out among games.
    let turn = (fuzz.unwrap_or(0) as usize * 5 + usize::from(shortcut.mission.unwrap_or(0)) % 5) * PARADE_STRIDE;
    let mut parade = shortcut.parade.map(|_| match &shortcut.actors[..] {
        [] => mslug_bridge::poke::Parade::new(&mut sys.bus, turn),
        kinds => mslug_bridge::poke::Parade::only(&mut sys.bus, kinds),
    });
    let mut next_actor = 0u32;
    if let Some(r) = replay.as_mut().filter(|_| played) {
        follow_port(&mut sys, r, frames, &index, &mut stats);
    }
    for f in 0..if played { 0 } else { frames } {
        match (replay.as_mut(), fz.as_mut()) {
            (Some(r), _) => { r.apply(&mut sys, f); }
            (None, Some(z)) => z.inputs(&mut sys, f),
            (None, None) => crate::auto_inputs(&mut sys, coin, f),
        }
        // Once a game is on: earlier it would break the BIOS's RAM test.
        for &(a, v, wait) in shortcut.hold.iter().filter(|_| playing) {
            if f - started >= wait {
                sys.bus.write8(a, v);
            }
        }
        let mut budget: i64 = 202_752;
        while budget > 0 {
            let pc = sys.m68k.pc & 0xFF_FFFF;
            if pc == MISSION_SELECT {
                if !playing {
                    (playing, started) = (true, f);
                }
                if let Some(n) = mission.take() {
                    sys.bus.write8(mslug_game::layout::msg_select::SAVED_INDEX, n);
                }
                if let Some(at) = script.take() {
                    let cursor = sys.m68k.a[6] + mslug_game::layout::task::SCRIPT_CURSOR;
                    sys.bus.write32(cursor, at - 4);
                    sys.m68k.pc = SCRIPT_NEXT;
                    continue;
                }
            }
            if let (Some(every), Some(p)) = (shortcut.parade, parade.as_mut()) {
                if pc == mslug_game::layout::events::RUN && skip != Some(pc) {
                    if f >= next_actor {
                        // The first one, a while after the level starts.
                        if next_actor != 0 {
                            p.step(&sys.m68k, &mut sys.bus);
                        }
                        next_actor = f + every;
                    } else if f + every == next_actor + 2 {
                        p.settle(&mut sys.bus);
                    }
                }
            }
            if skip != Some(pc) && !diverted(pc) {
                if let Some(&i) = index.get(&pc) {
                    let st = stats.entry(pc).or_default();
                    st.seen += 1;
                    if due(st.seen, &sys) {
                        check(&mut sys, i, st);
                        skip = Some(pc);
                        continue;
                    }
                }
            }
            skip = None;
            budget -= i64::from(sys.step());
        }
    }
    if let Some(p) = card {
        std::fs::write(p, &sys.bus.memcard_ram[..])?;
    }
    println!("{:<36} {:<40} {:>9} {:>8} {:>6} {:>6}", "original", "Rust", "calls", "checked", "failures", "regs≠");
    let mut bad = false;
    let (mut tc, mut tf) = (0, 0);
    for p in SYSTEM_PORTS {
        let Some(s) = stats.remove(&p.entry) else {
            println!("{:<36} {:<40} {:>9}", p.original, p.rust, 0);
            continue;
        };
        println!("{:<36} {:<40} {:>9} {:>8} {:>6} {:>6}", p.original, p.rust, s.seen, s.calls, s.fails, s.reg_diffs);
        if !s.reg_kinds.is_empty() {
            println!("    different registers: {}", s.reg_kinds.iter().cloned().collect::<Vec<_>>().join(" "));
        }
        tc += s.calls;
        tf += s.fails;
        if let Some(m) = s.first {
            println!("    first failure: {m}");
            bad = true;
        }
    }
    print_high_bytes();
    print!("{}", mslug_bridge::cycles::report(40));
    print!("{}", mslug_bridge::cycles::tally_report(15, mslug_bridge::symbols::describe));
    if let Some(p) = &parade {
        println!("parade: {} spawns out of {}", p.shown, p.len());
    }
    println!("total: {tc} calls checked, {tf} failures ({frames} frames)");
    if bad {
        anyhow::bail!("some ported system routines do not behave like the ROM");
    }
    Ok(())
}

/// Result of a test with only the routines that came up.
pub(crate) fn print_stats(stats: &mut BTreeMap<u32, Stats>) -> Result<()> {
    let (mut tc, mut tf) = (0, 0);
    for p in SYSTEM_PORTS {
        let Some(s) = stats.remove(&p.entry) else { continue };
        println!("{:<36} {:<40} {:>9} {:>8} {:>6}", p.original, p.rust, s.seen, s.calls, s.fails);
        (tc, tf) = (tc + s.calls, tf + s.fails);
        if s.faults > 0 {
            println!("    faults of the original: {}", s.faults);
        }
        if let Some(m) = s.first {
            println!("    first failure: {m}");
        }
    }
    print_high_bytes();
    print!("{}", mslug_bridge::cycles::report(40));
    println!("total: {tc} calls checked, {tf} failures");
    anyhow::ensure!(tf == 0, "some ported routines do not behave like the ROM");
    Ok(())
}

/// Replays a recording through the port, with the CPU speed and the sound it
/// was played with (the ROM instruction by instruction places the vblank
/// differently and the game drifts from the recorded one). Before each ported
/// routine it compares it with the ROM and follows the original's inside, to
/// compare the ones it calls too.
fn follow_port(sys: &mut neogeo_hw::System, replay: &mut neogeo_hw::replay::Replay, frames: u32, index: &HashMap<u32, usize>, stats: &mut BTreeMap<u32, Stats>) {
    use mslug_bridge::system::set_keep_going;
    let mut prog = mslug_code::Program::keep_going();
    prog.set_cpu_speed(replay.cpu);
    prog.set_live(replay.live);
    mslug_bridge::install_all(|a, f| prog.set_override(a, f));
    // Comparing, as in the other games; otherwise, as in the game.
    let compare_on = |on: bool| {
        set_mode(!on, true);
        set_keep_going(!on);
        mslug_bridge::cycles::pause(!on);
    };
    compare_on(false);
    for f in 0..frames {
        replay.apply(sys, f);
        mslug_bridge::force::from_replay(replay, f);
        prog.run_frame_with(sys, |sys| {
            // Before comparing, so that both start from the same thing.
            if mslug_bridge::force::due(sys.m68k.pc) {
                mslug_bridge::force::apply(&sys.m68k, &mut sys.bus);
            }
            if !index.contains_key(&(sys.m68k.pc & 0xFF_FFFF)) {
                return;
            }
            compare_on(true);
            let Some(target) = visit(sys, index, stats) else { return compare_on(false) };
            let (cpu0, bus0) = (sys.m68k.clone(), sys.bus.clone());
            // As in the port, without interrupts in between.
            sys.m68k.pending_irq = 0;
            for _ in 0..3_000_000 {
                sys.m68k.step(&mut sys.bus);
                if mslug_bridge::cycles::at_end(&sys.m68k, target) {
                    break;
                }
                visit(sys, index, stats);
            }
            (sys.m68k, sys.bus) = (cpu0, bus0);
            compare_on(false);
        });
        sys.audio_buffer.clear();
    }
    compare_on(true);
}

/// Of the routines that come up a lot, one in so many calls is checked (with
/// `MSLUG_CHECK_D0D1`, always the task before `soldier::idle`).
fn due(seen: u64, sys: &neogeo_hw::System) -> bool {
    use mslug_game::layout::{soldier as L, task as T};
    let long = |a: u32| {
        let k = a as usize & 0xFFFF;
        sys.bus.work_ram.get(k..k + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    };
    let t = sys.m68k.a[6];
    let before_idle = || long(t) == Some(sys.m68k.pc) && long(t + T::NEXT).and_then(long) == Some(L::IDLE);
    seen % (seen / 500).max(1) == 0 || *HIGH_BYTES_ON && before_idle()
}

/// If the PC is at a ported routine and it is due, checks it. Returns where it
/// ends (PC and stack).
pub(crate) fn visit(sys: &mut neogeo_hw::System, index: &HashMap<u32, usize>, stats: &mut BTreeMap<u32, Stats>) -> Option<(u32, u32)> {
    let pc = sys.m68k.pc & 0xFF_FFFF;
    let &i = index.get(&pc)?;
    if diverted(pc) {
        return None;
    }
    let st = stats.entry(pc).or_default();
    st.seen += 1;
    due(st.seen, sys).then(|| check(sys, i, st))
}

fn first_diff(a: &[u8], b: &[u8], skip: impl Fn(usize) -> bool) -> Option<(usize, usize)> {
    let bad: Vec<usize> = (0..a.len().min(b.len())).filter(|&i| a[i] != b[i] && !skip(i)).collect();
    bad.first().map(|&i| (i, bad.len()))
}

/// Path of the ROM from a state (the first jumps, without repeating the loops),
/// to see why a routine does not return.
fn jumps(cpu: &neogeo_hw::cpu::m68k::Cpu, bus: &neogeo_hw::NeoGeoBus) -> String {
    let (mut cpu, mut bus) = (cpu.clone(), bus.clone());
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for _ in 0..200_000 {
        let pc = cpu.pc & 0xFF_FFFF;
        cpu.step(&mut bus);
        let to = cpu.pc & 0xFF_FFFF;
        if !(pc..=pc + 10).contains(&to) && seen.insert((pc, to)) {
            out.push(format!("{pc:06X}>{to:06X}(a7 {:04X})", cpu.a[7] & 0xFFFF));
        }
    }
    out.join(" ")
}

/// Is it a card command that answered "damaged"?
fn card_fault(entry: u32, bus: &mut neogeo_hw::NeoGeoBus) -> bool {
    use mslug_game::layout::{bios_card::DAMAGED, bios_code::CARD_ANSWER};
    (0xC1_2D04..0xC1_33E0).contains(&entry) && bus.read8(CARD_ANSWER) == DAMAGED
}

/// `SchedulerBootstrap_Boot_000E8E` (`system::script::boot`).
const SOUNDTEST_BOOT: u32 = 0x00_0E8E;
/// Wait of the sound test, which with `scenes` moves on to the selector by
/// itself.
const SOUNDTEST_WAIT: u32 = 0x00_159E;

/// Does the boot mode (`mslug_game::boot`) divert it on purpose? It does not
/// exist in the original: it is not compared.
fn diverted(pc: u32) -> bool {
    use mslug_game::boot::{get, to_sound_test, Boot};
    (to_sound_test() && pc == SOUNDTEST_BOOT) || (get() == Boot::Scenes && pc == SOUNDTEST_WAIT) || (get().mission().is_some() && pc == MISSION_SELECT)
}

/// `MSLUG_CHECK_D0D1=1`: which task runs right before `soldier::idle` and
/// whether the port leaves the high bytes of `d0` and `d1` equal or different
/// from each other as the ROM does (8 cycles depend on that).
#[derive(Default)]
struct HighBytes {
    /// Last task that returned to the scheduler, and whether it matched.
    last: (u32, bool),
    /// Previous task → (times, times it does not match).
    before: BTreeMap<u32, (u32, u32)>,
    /// First mismatching case of each task.
    odd: BTreeMap<u32, String>,
}
static HIGH_BYTES: std::sync::Mutex<HighBytes> = std::sync::Mutex::new(HighBytes { last: (0, true), before: BTreeMap::new(), odd: BTreeMap::new() });

fn high_bytes(before: &neogeo_hw::cpu::m68k::Cpu, bus: &neogeo_hw::NeoGeoBus, rom: &neogeo_hw::cpu::m68k::Cpu, rust: &neogeo_hw::cpu::m68k::Cpu) {
    use mslug_game::layout::{routine as R, soldier as L};
    if !*HIGH_BYTES_ON {
        return;
    }
    let entry = before.pc & 0xFF_FFFF;
    let mut h = HIGH_BYTES.lock().expect("d0/d1");
    if entry == L::IDLE {
        let g = (before.a[6] + L::GRAVITY) as usize & 0xFFFF;
        if bus.work_ram[g..g + 2] != [0, 0] {
            let (who, good) = h.last;
            let n = h.before.entry(who).or_default();
            n.0 += 1;
            n.1 += u32::from(!good);
        }
    }
    if rom.pc & 0xFF_FFFF == R::SCHEDULER_AFTER_TASK {
        let same = |c: &neogeo_hw::cpu::m68k::Cpu| (c.d[0] ^ c.d[1]) & 0xFF00 == 0;
        h.last = (entry, same(rom) == same(rust));
        if !h.last.1 {
            h.odd.entry(entry).or_insert_with(|| {
                format!("rom {:04X}/{:04X} rust {:04X}/{:04X}, antes {:04X}/{:04X}", rom.d[0] as u16, rom.d[1] as u16, rust.d[0] as u16, rust.d[1] as u16, before.d[0] as u16, before.d[1] as u16)
            });
        }
    }
}
fn print_high_bytes() {
    let h = HIGH_BYTES.lock().expect("d0/d1");
    for (who, (n, bad)) in &h.before {
        let name = SYSTEM_PORTS.iter().find(|p| p.entry == *who).map_or("?", |p| p.rust);
        println!("d0/d1 before soldier::idle: ${who:06X} {name} {n} times, {bad} wrong");
        if let Some(o) = h.odd.get(who).filter(|_| *bad > 0) {
            println!("    {o}");
        }
    }
}
static HIGH_BYTES_ON: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::var_os("MSLUG_CHECK_D0D1").is_some());

fn check(sys: &mut neogeo_hw::System, i: usize, st: &mut Stats) -> (u32, u32) {
    let _p = &SYSTEM_PORTS[i];
    let irq = sys.m68k.pending_irq;
    sys.m68k.pending_irq = 0;
    // `MSLUG_POKE`: the bridge writes those bytes before each routine; here, on
    // the common machine, so that the ROM starts from the same state.
    mslug_bridge::poke::apply(&mut sys.bus, sys.m68k.pc);
    let cpu0 = sys.m68k.clone();
    let bus0 = sys.bus.clone();

    // --- Rust
    let mut cpu_r = cpu0.clone();
    let mut bus_r = bus0.clone();
    call_system(&mut cpu_r, &mut bus_r);
    let target_pc = cpu_r.pc & 0xFF_FFFF;
    let target_sp = cpu_r.a[7];

    // --- ROM up to the same point
    let mut steps = 0u32;
    // MSLUG_TRACE=02B004: trace of the ROM's PCs in the calls to that routine.
    let trace = mslug_bridge::cycles::traced()
        == Some(cpu0.pc & 0xFF_FFFF);
    let reached = loop {
        if trace {
            let c = &sys.m68k;
            eprintln!("T {:06X} d0={:08X} d1={:08X} d2={:08X} d3={:08X} d4={:08X} a0={:08X} a1={:08X} d5={:08X} d6={:08X}",
                      c.pc & 0xFF_FFFF, c.d[0], c.d[1], c.d[2], c.d[3], c.d[4], c.a[0], c.a[1], c.d[5], c.d[6]);
        }
        sys.m68k.step(&mut sys.bus);
        steps += 1;
        if mslug_bridge::cycles::at_end(&sys.m68k, (target_pc, target_sp)) {
            break true;
        }
        if steps > 3_000_000 {
            break false;
        }
    };

    let mut diffs = Vec::new();
    if !reached && card_fault(cpu0.pc & 0xFF_FFFF, &mut bus_r) && jumps(&cpu0, &bus0).contains(">C0040E") {
        st.faults += 1;
    } else if !reached {
        diffs.push(format!(
            "the ROM does not reach PC ${target_pc:06X} with A7 ${target_sp:08X} (it is at ${:06X}, A7 ${:08X})",
            sys.m68k.pc & 0xFF_FFFF,
            sys.m68k.a[7]
        ));
        eprintln!("${:06X}: the ROM does not return. Jumps: {}", cpu0.pc & 0xFF_FFFF, jumps(&cpu0, &bus0));
    } else {
        // Stack: whatever is below A7 (the initial one, or the final one if the
        // routine popped data) is not game state.
        let sp = (cpu0.a[7].max(sys.m68k.a[7]) & 0xFFFF) as usize;
        let in_stack = |i: usize| (sp.saturating_sub(0x800)..sp).contains(&i);
        if let Some((i, n)) = first_diff(&sys.bus.work_ram[..], &bus_r.work_ram[..], in_stack) {
            diffs.push(format!(
                "RAM: {n} different bytes, first ${:06X} before={:02X} rom={:02X} rust={:02X} (a6 ${:06X}, target ${target_pc:06X}, {steps} ROM instr.)",
                0x10_0000 + i,
                bus0.work_ram[i],
                sys.bus.work_ram[i],
                bus_r.work_ram[i],
                cpu0.a[6] & 0xFF_FFFF
            ));
            // MSLUG_DIFF_ALL=1: lists every different byte.
            if std::env::var_os("MSLUG_DIFF_ALL").is_some() {
                let all: Vec<String> = (0..sys.bus.work_ram.len())
                    .filter(|&k| !in_stack(k) && sys.bus.work_ram[k] != bus_r.work_ram[k])
                    .map(|k| format!("${:06X}:{:02X}/{:02X}/{:02X}", 0x10_0000 + k, bus0.work_ram[k], sys.bus.work_ram[k], bus_r.work_ram[k]))
                    .collect();
                diffs.push(format!("all (before/rom/rust): {}", all.join(" ")));
            }
        }
        if let Some((i, n)) = first_diff(&sys.bus.palette_ram[..], &bus_r.palette_ram[..], |_| false) {
            diffs.push(format!("palette: {n} different bytes, first +${i:04X}"));
        }
        if let Some((i, n)) = first_diff(&sys.bus.backup_ram[..], &bus_r.backup_ram[..], |_| false) {
            let (a, b) = (sys.bus.backup_ram[i], bus_r.backup_ram[i]);
            diffs.push(format!("backup RAM: {n} different bytes, first $D0{i:04X} rom={a:02X} rust={b:02X}"));
        }
        if sys.bus.systemlatch != bus_r.systemlatch {
            diffs.push(format!("system register rom={:02X} rust={:02X}", sys.bus.systemlatch, bus_r.systemlatch));
        }
        // What was sent to the clock (the pulses depend on time).
        let clock = |c: &neogeo_hw::NeoGeoBus| {
            let c = &c.upd4990a;
            (c.command, c.mode, c.shift_reg, c.year, c.month, c.day, c.weekday)
        };
        if clock(&sys.bus) != clock(&bus_r) {
            diffs.push(format!("clock rom={:X?} rust={:X?}", clock(&sys.bus), clock(&bus_r)));
        }
        let (va, vb) = (&sys.bus.lspc.vram[..], &bus_r.lspc.vram[..]);
        if let Some(k) = (0..va.len()).find(|&k| va[k] != vb[k]) {
            diffs.push(format!("VRAM: first difference at ${k:04X} rom={:04X} rust={:04X}", va[k], vb[k]));
        }
        if let Some((i, n)) = first_diff(&sys.bus.memcard_ram[..], &bus_r.memcard_ram[..], |_| false) {
            diffs.push(format!("card: {n} different bytes, first +${i:03X}"));
        }
        if let (Some(a), Some(b)) = (&sys.bus.memcard_wide, &bus_r.memcard_wide) {
            if let Some((i, n)) = first_diff(&a.data, &b.data, |_| false) {
                diffs.push(format!("16-bit card: {n} different bytes, first +${i:04X}"));
            }
        }
        if sys.bus.sound_latch != bus_r.sound_latch {
            diffs.push(format!("command to the Z80 rom={:02X} rust={:02X}", sys.bus.sound_latch, bus_r.sound_latch));
        }
        if sys.bus.lspc.vram_addr != bus_r.lspc.vram_addr || sys.bus.lspc.vram_mod != bus_r.lspc.vram_mod {
            diffs.push("different VRAM registers (address / increment)".into());
        }
        if (sys.m68k.sr.0 ^ cpu_r.sr.0) & 0x0700 != 0 {
            diffs.push(format!("interrupt mask rom={} rust={}", sys.m68k.sr.interrupt_mask(), cpu_r.sr.interrupt_mask()));
        }
        let mut rk = Vec::new();
        for r in 0..8 {
            if sys.m68k.d[r] != cpu_r.d[r] {
                rk.push(format!("D{r}"));
            }
            if r < 7 && sys.m68k.a[r] != cpu_r.a[r] {
                rk.push(format!("A{r}"));
            }
        }
        if !rk.is_empty() {
            st.reg_diffs += 1;
            st.reg_kinds.extend(rk);
        }
    }
    if reached {
        high_bytes(&cpu0, &bus0, &sys.m68k, &cpu_r);
    }
    st.calls += 1;
    if !diffs.is_empty() {
        st.fails += 1;
        if trace {
            eprintln!("FAILS {}", diffs.join("; "));
        }
        if st.first.is_none() {
            st.first = Some(format!("call {}: {}", st.calls, diffs.join("; ")));
        }
    }

    // --- the game goes on through the ROM from the initial state
    sys.m68k = cpu0;
    sys.m68k.pending_irq = irq;
    sys.bus = bus0;
    (target_pc, target_sp)
}

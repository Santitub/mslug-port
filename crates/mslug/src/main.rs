//! `mslug` — 1:1 port of Metal Slug (Neo Geo, 1996) to Rust.
//!
//! Strategy (see README.md):
//!   * The hardware (68000, Z80/YM2610, LSPC, bus) is provided by `neogeo-hw`.
//!   * The game is replaced function by function: each ported 68000 routine
//!     (module `game`) is registered by its entry address and the CPU runs it
//!     in Rust instead of interpreting the ROM.
//!   * `verify` checks the 1:1 contract: on each call to a ported function it
//!     runs the original 68000 version and the Rust one on the same state and
//!     requires identical registers, SR, touched memory and cycles.

mod game;
mod verify;
mod lockstep;
mod cycles_cmd;
mod direct;
mod lockstep_cycles;
mod manual;
mod roadmap;
mod progress;
mod verify_system;
mod verify_test;
mod verify_card;
mod compare;
mod timing;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use neogeo_hw::native::NativeTable;
use neogeo_hw::{RomSet, System, SystemConfig};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Parser)]
#[command(name = "mslug", about = "Metal Slug — 1:1 port to Rust")]
struct Cli {
    /// MAME zip of the game (mslug.zip, with the neogeo BIOS inside or next to
    /// it).
    #[arg(long, global = true, default_value = "internal/mslug.zip")]
    rom: PathBuf,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Runs the game (headless) with the ported functions active.
    Run {
        #[arg(long, default_value_t = 3000)]
        frames: u32,
        /// Directory to dump PNG captures to.
        #[arg(long)]
        dump: Option<PathBuf>,
        #[arg(long, default_value_t = 100)]
        every: u32,
        /// Automatic coin + START (frame of the coin; 0 = no).
        #[arg(long, default_value_t = 400)]
        coin: u32,
        /// Run only the ROM (without ported functions), as a reference.
        #[arg(long)]
        rom_only: bool,
    },
    /// Differential mode: ROM vs Rust on each call to a ported function.
    Verify {
        #[arg(long, default_value_t = 3000)]
        frames: u32,
        #[arg(long, default_value_t = 400)]
        coin: u32,
    },
    /// Lists the ported functions.
    List,
    /// Hand-written port (`mslug-game`): compares each readable Rust function
    /// with its original routine during a game (RAM and returned value).
    /// Hand-ported system routines (boot, interrupts, scheduler, frame loop...)
    /// against the ROM, with the full state of the machine (RAM, palette, VRAM,
    /// sound).
    VerifySystem {
        /// Frames to run (3000 by default, or as long as --replay lasts).
        #[arg(long)]
        frames: Option<u32>,
        #[arg(long, default_value_t = 400)]
        coin: u32,
        /// Entradas pseudoaleatorias.
        #[arg(long)]
        fuzz: Option<u64>,
        /// Coin and START without touching anything else (goes through the
        /// whole tutorial).
        #[arg(long)]
        hands_off: bool,
        /// Inputs recorded with `mslug-sdl --record` (replaces the automatic
        /// coin and --fuzz). Without --frames, it lasts as long as the
        /// recording.
        #[arg(long)]
        replay: Option<PathBuf>,
        /// Starts at this mission (0 to 5) instead of the first one.
        #[arg(long)]
        mission: Option<u8>,
        /// Bytes rewritten on each frame: ADDR=VALUE[@FRAMES],... in hex, with
        /// how many game frames to wait first (e.g. 1004C7=7F, player 1
        /// invulnerable).
        #[arg(long)]
        hold: Option<String>,
        /// Parade: every so many game frames it creates the next spawn of the
        /// lists of all the missions (with --fuzz N it starts at another
        /// point). Covers enemies and objects no game reaches.
        #[arg(long)]
        parade: Option<u32>,
        /// Parade of these templates only (numbers of table `$0E8000`,
        /// separated by commas), one by one and with time: N frames until it is
        /// hurt, N until it is finished off and N of margin (bosses).
        #[arg(long, value_delimiter = ',', requires = "parade")]
        actors: Vec<u16>,
        /// Start at another list of the script instead of the mission's:
        /// address (hex) of its first long word in the ROM. With `D52`, the
        /// ending sequence; with `E52`, scene C.
        #[arg(long)]
        script: Option<String>,
        /// Memory card: loaded from this file (if it exists) and left in it at
        /// the end.
        #[arg(long)]
        card: Option<PathBuf>,
    },
    /// Random commands and screens of the BIOS memory card, routine by routine
    /// against the ROM.
    VerifyCard {
        #[arg(long, default_value_t = 1200)]
        cases: u32,
        #[arg(long, default_value_t = 0)]
        seed: u64,
    },
    /// Random screens of the BIOS test mode and its fault screen, routine by
    /// routine against the ROM.
    VerifyTest {
        #[arg(long, default_value_t = 12)]
        cases: u32,
        #[arg(long, default_value_t = 0)]
        seed: u64,
        /// Whole sessions (port against original, frame by frame) instead of
        /// routine by routine.
        #[arg(long)]
        whole: bool,
        /// Setup of the games of each slot on power-on, with games that are
        /// removed and come back.
        #[arg(long, conflicts_with = "whole")]
        slots: bool,
    },
    VerifyManual {
        #[arg(long, default_value_t = 6000)]
        frames: u32,
        #[arg(long, default_value_t = 400)]
        coin: u32,
        /// Pseudo-random inputs (reaches more parts of the game).
        #[arg(long)]
        fuzz: Option<u64>,
    },
    /// The port against the original from the same machine, frame by frame:
    /// RAM, VRAM, palette, picture, sound and frame pace (see
    /// `crates/mslug/src/compare.rs`)
    Compare {
        /// Recording of `mslug-sdl --record` (otherwise, automatic coin)
        #[arg(long)]
        replay: Option<PathBuf>,
        /// Last frame (by default, as long as the recording lasts or 3000)
        #[arg(long)]
        frames: Option<u32>,
        #[arg(long, default_value_t = 400)]
        coin: u32,
        /// Frame on which the machine is copied from the port to the original
        /// (before it only the port runs)
        #[arg(long, default_value_t = 0)]
        from: u32,
        /// Consecutive frames with different RAM before it counts as diverged
        #[arg(long, default_value_t = 3)]
        settle: u32,
        /// RAM addresses shown for each divergence
        #[arg(long, default_value_t = 8)]
        show: usize,
        /// Also resynchronise every N frames
        #[arg(long)]
        resync_every: Option<u32>,
        /// Divergences shown (the rest are only counted)
        #[arg(long, default_value_t = 40)]
        max_reports: usize,
        /// Follows the helicopter; when that dies, withdraws the ledge and
        /// explodes.
        #[arg(long, default_value_t = 60)]
        window: u32,
        /// Never resynchronise (measuring the pace of a stretch)
        #[arg(long)]
        no_resync: bool,
        /// RAM bytes (hex, separated by commas) written for both sides when
        /// they change
        #[arg(long, value_delimiter = ',', value_parser = parse_hex)]
        watch: Vec<u32>,
        /// CPU speed of both sides from --from (1 = the machine's; by default,
        /// the recording's)
        #[arg(long)]
        cpu: Option<u32>,
        /// Video and audio of both sides from --from: DIR/original/, DIR/port/
        /// and DIR/lado_a_lado.mp4 (original on the left and on the left
        /// channel).
        #[arg(long)]
        av: Option<PathBuf>,
        /// Tell which routines gain or lose cycles relative to the original
        /// (with `--no-resync`)
        #[arg(long)]
        timing: bool,
    },
    /// Original game against the same one with the manual port in place
    /// (`--manual`): compares RAM and palette at the end of each frame.
    LockstepManual {
        #[arg(long, default_value_t = 8000)]
        frames: u32,
        #[arg(long, default_value_t = 400)]
        coin: u32,
        #[arg(long)]
        fuzz: Option<u64>,
        /// Reference with each original routine run in one go (same granularity
        /// as the replacement): isolates behaviour differences from timing ones
        /// (use with MSLUG_MANUAL_EXACT_CYCLES=1).
        #[arg(long)]
        atomic_ref: bool,
    },
    /// Exact timing per function: compares the cycles counted by each ported
    /// routine (`m.spend`) with the original's in the cases captured with
    /// `MSLUG_CYCLES_CAPTURE=DIR`. See "Exact timing" in docs/CONTRIBUTING.md
    Cycles {
        /// Folder of cases (`MSLUG_CYCLES_CAPTURE`)
        #[arg(long, default_value = "build/cycles")]
        cases: PathBuf,
        /// Show the original's path in the cases that do not match
        #[arg(long)]
        path: bool,
        /// Routines: hex addresses or ranges, or parts of the original name
        entries: Vec<String>,
    },
    /// Calls each ported routine directly from real and altered states and
    /// compares it with the ROM (state and cycles), without playing up to it.
    /// See "Single routines" in docs/CONTRIBUTING.md
    Direct {
        /// Skip the routines on this list (tools/cycles/exact.txt)
        #[arg(long)]
        known: Option<PathBuf>,
        /// Attempts per routine and round
        #[arg(long, default_value_t = 300)]
        tries: u32,
        /// Consecutive steps of each attempt
        #[arg(long, default_value_t = 6)]
        steps: u32,
        #[arg(long, default_value_t = 1)]
        seed: u64,
        #[arg(long, default_value_t = 16)]
        threads: usize,
        /// Tally for tools/cycles/exact.py
        #[arg(long)]
        out: Option<PathBuf>,
        /// Show the branch sides not taken
        #[arg(long)]
        missing: bool,
        /// Recordings to get starting states from as well
        #[arg(long = "from-replay")]
        replays: Vec<PathBuf>,
        /// Leave here the first badly timed case of each routine, for
        /// `mslug cycles --cases FOLDER --path`
        #[arg(long = "save-cases")]
        cases: Option<PathBuf>,
        /// Routines: hex addresses or ranges, or parts of the original name
        entries: Vec<String>,
    },
    /// Original game against `--only-manual --keep-going` with the
    /// same inputs: where the time drift starts (cycles per frame) and, with
    /// --trace, the routine that causes it. See "Exact timing" in
    /// docs/CONTRIBUTING.md
    LockstepCycles {
        /// Recording of `mslug-sdl --record` (otherwise, automatic coin)
        #[arg(long)]
        replay: Option<PathBuf>,
        /// Frames (by default, as long as the recording lasts or 3000)
        #[arg(long)]
        frames: Option<u32>,
        #[arg(long, default_value_t = 400)]
        coin: u32,
        /// Step by step: stop at the first step of the port that does not start
        /// on the same cycle and address as one of the original
        #[arg(long)]
        trace: bool,
    },
    /// Roadmap of the manual port: routines run by the game in order of first
    /// execution, which ones are ported and how much they cover.
    Roadmap {
        #[arg(long, default_value_t = 8000)]
        frames: u32,
        #[arg(long, default_value_t = 400)]
        coin: u32,
        #[arg(long)]
        fuzz: Option<u64>,
        #[arg(long, default_value_t = 25)]
        top: usize,
        /// Full list to this file.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Progress of the hand-written port: total functions, ported ones,
    /// percentage and how far the manual-only mode gets.
    Progress {
        #[arg(long, default_value_t = 20000)]
        frames: u32,
        #[arg(long, default_value_t = 400)]
        coin: u32,
    },
    /// Plays with the original program (interpreted from the ROM) or, with
    /// --only-manual, with the port.
    Play {
        /// Frames to run (3000 by default, or as long as --replay lasts).
        #[arg(long)]
        frames: Option<u32>,
        #[arg(long, default_value_t = 400)]
        coin: u32,
        #[arg(long)]
        dump: Option<PathBuf>,
        #[arg(long, default_value_t = 100)]
        every: u32,
        /// Video and sound just as they would be seen and heard (one picture
        /// frame and one audio frame per presented frame, at 59.19 Hz): writes
        /// DIR/video.mp4 (with ffmpeg) and DIR/audio.wav.
        #[arg(long)]
        av: Option<PathBuf>,
        /// With --av: first frame recorded.
        #[arg(long, default_value_t = 0)]
        av_from: u32,
        /// With --av: last frame recorded (by default, to the end).
        #[arg(long)]
        av_to: Option<u32>,
        /// Pseudo-random inputs with this seed (instead of the fixed pattern),
        /// with periodic coin + START to continue: covers more parts of the
        /// game.
        #[arg(long)]
        fuzz: Option<u64>,
        /// Replace the hand-ported routines with their Rust function.
        #[arg(long)]
        manual: bool,
        /// Only the hand-written port (without running the ROM): stops at
        /// the first instruction without a Rust function and says which one it
        /// is.
        #[arg(long)]
        only_manual: bool,
        /// With --only-manual: do not stop at unported code; the
        /// interpreter runs it from the ROM and at the end each unported routine used is
        /// listed (first frame and times).
        #[arg(long)]
        keep_going: bool,
        /// With --keep-going: how many routines to list at the end.
        #[arg(long, default_value_t = 60)]
        keep_top: usize,
        /// With --only-manual: not the BIOS in the ROM either.
        #[arg(long)]
        no_bios_code: bool,
        /// If the port stops, saves a PNG capture of the last frame in this
        /// file (without having to dump every frame with --dump).
        #[arg(long)]
        halt_shot: Option<PathBuf>,
        /// Coin and START, but without stick or buttons: lets the whole
        /// tutorial run before the first mission.
        #[arg(long)]
        hands_off: bool,
        /// Inputs recorded with `mslug-sdl --record` (replaces the automatic
        /// coin and --fuzz). Without --frames, it lasts as long as the
        /// recording.
        #[arg(long)]
        replay: Option<PathBuf>,
    },
    /// Dumps the P-ROM (CPU view) and the loaded BIOS to `out/` (for the
    /// scripts of `tools/`).
    DumpRoms {
        #[arg(long, default_value = "build/rom")]
        out: PathBuf,
    },
}

pub fn load(rom: &PathBuf) -> Result<System> {
    load_with(rom, None)
}

/// The machine as `mslug-sdl` sets it up: with sound and the BIOS of `bios.zip`
/// if it is next to the ROM. For replaying what was recorded with it.
pub fn load_like_sdl(rom: &PathBuf) -> Result<System> {
    let bios = rom.with_file_name("bios.zip");
    let mut sys = load_with(rom, bios.exists().then_some(bios.as_path()))?;
    sys.config.audio_sample_rate = Some(AV_RATE);
    Ok(sys)
}

fn load_with(rom: &PathBuf, bios: Option<&std::path::Path>) -> Result<System> {
    let mut sys = System::new(SystemConfig {
        hardware: neogeo_hw::Hardware::Mvs,
        trace_cpu: false,
        trace_audio_io: false,
        audio_sample_rate: None,
    });
    let mut rs = RomSet::default();
    if let Some(b) = bios {
        rs.load_parent_bios_zip(b).with_context(|| format!("loading the BIOS {}", b.display()))?;
    }
    rs.load_cart_any(rom).with_context(|| format!("loading {}", rom.display()))?;
    sys.load(rs)?;
    sys.sound = mslug_sound::program(&sys.audio.m1_rom);
    sys.painter = mslug_video::painter();
    sys.reset();
    Ok(sys)
}

/// Automatic inputs identical to those of pydmg
/// (`--auto-coin-frame N --auto-press-start-frame N+100 --press-period-frames 300`).
/// With `play --hands-off`: coin and START, but without touching the stick or
/// the buttons (lets the whole "How to play" tutorial run).
pub static HANDS_OFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn auto_inputs(sys: &mut System, coin: u32, f: u32) {
    // Game demo (from coin+1300): right + alternating fire + jump every 48
    // frames + grenade every 90 (like tools/dev/emu_input.py).
    let hands_off = HANDS_OFF.load(std::sync::atomic::Ordering::Relaxed);
    if coin != 0 && f >= coin + 1300 && !hands_off {
        let k = (f - coin - 1300) / 6;
        let mut m: u8 = 8;
        if k % 2 == 1 { m |= 16; }
        if k % 8 == 0 { m |= 32; }
        if (f - coin) % 90 < 6 { m |= 64; }
        sys.bus.p1_input = !m;
    }
    if coin == 0 {
        return;
    }
    if f == coin {
        sys.bus.coin_inputs &= !0x01;
    } else if f == coin + 8 {
        sys.bus.coin_inputs |= 0x01;
    }
    let start = coin + 100;
    if f >= start {
        // Hands off, START only once (pressing it again skips the tutorial).
        let period = if hands_off { u32::MAX } else { 300 };
        if (f - start) % period < 4 {
            sys.bus.start_select &= !0x01;
        } else {
            sys.bus.start_select |= 0x01;
        }
    }
}

/// Loads a recording of `mslug-sdl --record`.
pub fn load_replay(p: Option<&std::path::Path>) -> Result<Option<neogeo_hw::replay::Replay>> {
    let Some(p) = p else { return Ok(None) };
    let r = neogeo_hw::replay::Replay::load(p).map_err(anyhow::Error::msg)?;
    eprintln!("replaying {} ({} frames)", p.display(), r.frames);
    // The boot mode it was recorded with, if no other is requested.
    if let (Some(b), None) = (r.boot.as_deref().and_then(mslug_game::boot::Boot::from_name), std::env::var_os("MSLUG_BOOT")) {
        mslug_game::boot::set(b);
    }
    if let Some(t) = r.tweaks.as_deref().filter(|t| !t.is_empty()) {
        eprintln!("warning: recorded with cheats ({t}); only `play` with the hand-written port sets them");
    }
    if !r.forces.is_empty() {
        eprintln!("warning: things were forced during the game; only `play` with the hand-written port and `verify-system` repeat them");
    }
    Ok(Some(r))
}

/// Frames to run: those requested, or the length of the recording, or 3000.
pub fn frames_for(frames: Option<u32>, replay: Option<&neogeo_hw::replay::Replay>) -> u32 {
    frames.unwrap_or_else(|| replay.map_or(3000, |r| r.frames))
}

/// Reproducible pseudo-random inputs (xorshift64*) for `play --fuzz`. Every
/// 4..36 frames it chooses a new state of stick and buttons (biased towards
/// right and fire, to advance), and every 600 frames it inserts a coin and
/// presses START (continue / start).
pub struct Fuzz {
    s: u64,
    hold: u32,
    p1: u8,
}

impl Fuzz {
    pub fn new(seed: u64) -> Self {
        Self { s: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1, hold: 0, p1: 0 }
    }
    fn next(&mut self) -> u64 {
        self.s ^= self.s >> 12;
        self.s ^= self.s << 25;
        self.s ^= self.s >> 27;
        self.s.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn inputs(&mut self, sys: &mut System, f: u32) {
        let c = f % 600;
        if c == 0 {
            sys.bus.coin_inputs &= !0x01;
        } else if c == 8 {
            sys.bus.coin_inputs |= 0x01;
        }
        if (100..104).contains(&c) || (300..304).contains(&c) {
            sys.bus.start_select &= !0x01;
        } else {
            sys.bus.start_select |= 0x01;
        }
        if self.hold == 0 {
            let r = self.next();
            self.hold = 4 + (r % 33) as u32;
            let mut m: u8 = 0;
            let d = (r >> 8) % 10;
            m |= match d { 0..=4 => 0x08, 5 => 0x04, 6 => 0x01, 7 => 0x02, 8 => 0x09, _ => 0 };
            if (r >> 16) % 3 != 0 { m |= 0x10; } // A shoots
            if (r >> 20) % 4 == 0 { m |= 0x20; } // B jump
            if (r >> 24) % 8 == 0 { m |= 0x40; } // C granada
            if (r >> 28) % 32 == 0 { m |= 0x80; }
            self.p1 = m;
        }
        self.hold -= 1;
        // alternate the fire so that it counts as presses
        let m = if f % 2 == 1 { self.p1 & !0x10 } else { self.p1 };
        sys.bus.p1_input = !m;
    }
}

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::List => {
            for (addr, name, _) in game::FUNCTIONS {
                println!("${addr:06X}  {name}");
            }
            println!("{} ported functions", game::FUNCTIONS.len());
        }
        Cmd::Run { frames, dump, every, coin, rom_only } => {
            let mut sys = load(&cli.rom)?;
            if !rom_only {
                let mut t = NativeTable::new();
                game::register(&mut t);
                sys.m68k.native = Some(Arc::new(t));
            }
            if let Some(d) = &dump {
                std::fs::create_dir_all(d)?;
            }
            for f in 0..frames {
                auto_inputs(&mut sys, coin, f);
                sys.run_frame();
                if let Some(d) = &dump {
                    if f % every.max(1) == 0 {
                        let fr = sys.render_frame_pixels();
                        let png = neogeo_hw::video::frame_to_png(
                            &fr, neogeo_hw::video::SCREEN_W, neogeo_hw::video::SCREEN_H);
                        std::fs::write(d.join(format!("frame-{f:05}.png")), png)?;
                    }
                }
            }
            println!("frames={frames} instructions={} native_calls={}",
                     sys.instructions, sys.m68k.native_calls);
        }
        Cmd::Verify { frames, coin } => verify::run(&cli.rom, frames, coin)?,
        Cmd::VerifyManual { frames, coin, fuzz } => manual::run(&cli.rom, frames, coin, fuzz)?,
        Cmd::VerifySystem { frames, coin, fuzz, hands_off, replay, mission, hold, parade, actors, script, card } => {
            let shortcut = verify_system::Shortcut::new(mission, hold.as_deref(), parade, actors, script.as_deref())?;
            HANDS_OFF.store(hands_off, std::sync::atomic::Ordering::Relaxed);
            let replay = load_replay(replay.as_deref())?;
            let frames = frames_for(frames, replay.as_ref());
            verify_system::run(&cli.rom, frames, coin, fuzz, replay, &shortcut, card.as_deref())?
        }
        Cmd::VerifyTest { cases, seed, whole, slots } => verify_test::run(&cli.rom, cases, seed, whole, slots)?,
        Cmd::VerifyCard { cases, seed } => verify_card::run(&cli.rom, cases, seed)?,
        Cmd::Roadmap { frames, coin, fuzz, top, out } => roadmap::run(&cli.rom, frames, coin, fuzz, top, out)?,
        Cmd::Progress { frames, coin } => progress::run(&cli.rom, frames, coin)?,
        Cmd::Compare { replay, frames, coin, from, settle, show, resync_every, max_reports, window, no_resync, watch, cpu, av, timing } => {
            compare::run(&cli.rom, compare::Opts { replay, frames, coin, from, settle, show, resync_every, max_reports, window, no_resync, watch, cpu, av, timing })?
        }
        Cmd::Direct { known, tries, steps, seed, threads, out, missing, replays, cases, entries } => {
            direct::run(&cli.rom, &direct::Opts { known, entries, tries, steps, seed, threads, out, missing, replays, cases })?
        }
        Cmd::Cycles { cases, path, entries } => cycles_cmd::run(&cli.rom, &cases, entries, path)?,
        Cmd::LockstepCycles { replay, frames, coin, trace } => lockstep_cycles::run(&cli.rom, replay, frames, coin, trace)?,
        Cmd::LockstepManual { frames, coin, fuzz, atomic_ref } => lockstep::run_manual(&cli.rom, frames, coin, fuzz, atomic_ref)?,
        Cmd::Play { frames, coin, dump, every, av, av_from, av_to, fuzz, manual, only_manual, keep_going, keep_top, no_bios_code, halt_shot, hands_off, replay } => {
            HANDS_OFF.store(hands_off, std::sync::atomic::Ordering::Relaxed);
            let mut replay = load_replay(replay.as_deref())?;
            let frames = frames_for(frames, replay.as_ref());
            let mut sys = load(&cli.rom)?;
            let only_manual = only_manual || keep_going;
            let mut prog = if keep_going {
                mslug_code::Program::keep_going()
            } else if only_manual {
                mslug_code::Program::manual_only()
            } else {
                mslug_code::Program::new()
            };
            // The CPU speed it was recorded with (smooth mode of mslug-sdl).
            if let Some(r) = &replay {
                prog.set_cpu_speed(r.cpu);
                prog.set_live(r.live);
                if let Some(t) = r.tweaks.as_deref().and_then(mslug_game::tweaks::Tweaks::from_line) {
                    mslug_game::tweaks::set(t);
                }
            }
            if manual || only_manual {
                let n = if only_manual {
                    mslug_bridge::system::set_mode(true, !no_bios_code);
                    mslug_bridge::system::set_keep_going(keep_going);
                    mslug_bridge::install_all(|a, f| prog.set_override(a, f))
                } else {
                    mslug_bridge::install(|a, f| prog.set_override(a, f))
                };
                println!("manual port: {n} routines replaced by hand-written Rust");
            }
            if let Some(d) = &dump {
                std::fs::create_dir_all(d)?;
            }
            let mut av = match &av {
                Some(d) => {
                    sys.config.audio_sample_rate = Some(AV_RATE);
                    Some(Av::start(d)?)
                }
                None => None,
            };
            let t0 = std::time::Instant::now();
            let mut fz = fuzz.map(Fuzz::new);
            // Debugging: `MSLUG_RAMLOG=106F28,106ED9` writes those work RAM
            // bytes on each frame where any changes.
            let ramlog: Vec<usize> = std::env::var("MSLUG_RAMLOG").ok().map(|v| {
                v.split(',').filter_map(|a| usize::from_str_radix(a.trim().trim_start_matches('$'), 16).ok())
                    .map(|a| a & 0xFFFF).collect()
            }).unwrap_or_default();
            let mut ramlast: Vec<u8> = Vec::new();
            // Debugging: `MSLUG_SOUNDLOG=1` writes "snd frame command" for each
            // command the CPU sends to the Z80 (REG_SOUND).
            if std::env::var_os("MSLUG_SOUNDLOG").is_some() {
                sys.bus.sound_log = Some(Vec::new());
            }
            // Debugging: `MSLUG_CPU_AT=N:V` changes the CPU speed to V on frame
            // N (e.g. reach a place with the recording's and see from there the
            // accurate mode, V = 1).
            let cpu_at: Option<(u32, u32)> = std::env::var("MSLUG_CPU_AT").ok().and_then(|v| {
                let (a, b) = v.split_once(':')?;
                Some((a.parse().ok()?, b.parse().ok()?))
            });
            for f in 0..frames {
                if cpu_at.is_some_and(|(n, _)| n == f) {
                    prog.set_cpu_speed(cpu_at.unwrap().1);
                }
                match (replay.as_mut(), fz.as_mut()) {
                    (Some(r), _) => {
                        r.apply(&mut sys, f);
                        mslug_bridge::force::from_replay(r, f);
                    }
                    (None, Some(z)) => z.inputs(&mut sys, f),
                    (None, None) => auto_inputs(&mut sys, coin, f),
                }
                prog.run_frame(&mut sys);
                if let Some(l) = &mut sys.bus.sound_log {
                    for v in l.drain(..) {
                        println!("snd {f} {v:02X}");
                    }
                }
                if !ramlog.is_empty() {
                    let now: Vec<u8> = ramlog.iter().map(|&a| sys.bus.work_ram[a]).collect();
                    if now != ramlast {
                        let hex: Vec<String> = now.iter().map(|b| format!("{b:02X}")).collect();
                        println!("ramlog {f} {}", hex.join(" "));
                        ramlast = now;
                    }
                }
                if let Some(pc) = prog.halted_at {
                    println!("{}", mslug_bridge::halt_report(pc, f, &sys.m68k));
                    // The CPU stops halfway through a frame: the picture
                    // presented is that of the previous VBLANK. With the CPU
                    // frozen, the video advances one more frame so that the
                    // capture includes everything the port wrote before
                    // stopping.
                    prog.run_frame(&mut sys);
                    if let Some(p) = &halt_shot {
                        if let Some(dir) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
                            std::fs::create_dir_all(dir)?;
                        }
                        let fr = sys.render_frame_pixels();
                        let png = neogeo_hw::video::frame_to_png(
                            &fr, neogeo_hw::video::SCREEN_W, neogeo_hw::video::SCREEN_H);
                        std::fs::write(p, png)?;
                        println!("  capture of the stop: {}", p.display());
                    }
                    if let Some(d) = &dump {
                        let fr = sys.render_frame_pixels();
                        let png = neogeo_hw::video::frame_to_png(
                            &fr, neogeo_hw::video::SCREEN_W, neogeo_hw::video::SCREEN_H);
                        std::fs::write(d.join(format!("halt-{f:05}.png")), png)?;
                    }
                    break;
                }
                if let Some(a) = &mut av {
                    if f >= av_from && av_to.is_none_or(|t| f <= t) {
                        a.frame(&sys)?;
                    }
                    sys.audio_buffer.clear();
                }
                if let Some(d) = &dump {
                    if f % every.max(1) == 0 {
                        let fr = sys.render_frame_pixels();
                        let png = neogeo_hw::video::frame_to_png(
                            &fr, neogeo_hw::video::SCREEN_W, neogeo_hw::video::SCREEN_H);
                        std::fs::write(d.join(format!("frame-{f:05}.png")), png)?;
                    }
                }
            }
            if let Some(a) = av.take() {
                a.finish()?;
            }
            println!("frames={frames} in {:.1}s; steps of the port {}, instructions of the ROM {}",
                     t0.elapsed().as_secs_f64(), prog.native, prog.interp);
            if keep_going {
                keep_going_report(&prog, keep_top);
            }
            print!("{}", mslug_bridge::cycles::report(40));
            print!("{}", mslug_bridge::compare::report());
            if only_manual {
                print!("{}", mslug_bridge::cycles::tally_report(15, mslug_bridge::symbols::describe));
            }
        }
        Cmd::DumpRoms { out } => {
            let sys = load(&cli.rom)?;
            std::fs::create_dir_all(&out)?;
            std::fs::write(out.join("prom.bin"), &sys.bus.p_rom[..])?;
            std::fs::write(out.join("bios.bin"), &sys.bus.system_rom[..])?;
            println!("prom {} B, bios {} B -> {}", sys.bus.p_rom.len(), sys.bus.system_rom.len(), out.display());
        }
    }
    if std::env::var_os("MSLUG_CHECK_VIDEO").is_some() {
        let (lines, failures) = mslug_video::check::totals();
        println!("video: {lines} lines compared, {failures} different");
        anyhow::ensure!(failures == 0, "the port's drawing does not match the chip");
    }
    if std::env::var_os("MSLUG_CHECK_SOUND").is_some() {
        let (steps, failures) = mslug_sound::check::totals();
        println!("sound: {steps} Z80 instructions compared, {failures} differences");
        anyhow::ensure!(failures == 0, "the ported sound program does not match the Z80");
    }
    Ok(())
}

/// Report of `play --keep-going` (see [`mslug_bridge::keep_going_report`]).
fn keep_going_report(prog: &mslug_code::Program, top: usize) {
    print!("{}", mslug_bridge::keep_going_report(prog.unported.hits(), prog.native, top));
}

/// Address in hex (`10E1D3`, `$10E1D3`, `0x10_E1D3`).
fn parse_hex(v: &str) -> Result<u32, String> {
    let t = v.trim().trim_start_matches('$').trim_start_matches("0x").replace('_', "");
    u32::from_str_radix(&t, 16).map_err(|e| format!("{v}: {e}"))
}

/// Audio rate of `--av` (that of the YM2610 in the emulator).
const AV_RATE: u32 = 55_555;

/// `play --av`: video (ffmpeg through standard input) and audio (WAV).
pub(crate) struct Av {
    dir: PathBuf,
    ffmpeg: std::process::Child,
    audio: Vec<i16>,
    frames: u32,
}

impl Av {
    pub(crate) fn start(dir: &std::path::Path) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        let ffmpeg = std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "abgr", "-s", "320x224", "-r", "59.185606", "-i", "-"])
            .args(["-vf", "scale=640:448:flags=neighbor", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "18"])
            .arg(dir.join("video_mudo.mp4"))
            .stdin(std::process::Stdio::piped())
            .spawn()
            .context("starting ffmpeg (needed for --av)")?;
        Ok(Self { dir: dir.to_path_buf(), ffmpeg, audio: Vec::new(), frames: 0 })
    }

    fn frame(&mut self, sys: &System) -> Result<()> {
        self.frame_with(sys, &sys.audio_buffer)
    }

    /// A frame with the picture of `sys` and this audio.
    pub(crate) fn frame_with(&mut self, sys: &System, audio: &[i16]) -> Result<()> {
        use std::io::Write;
        let px = sys.render_frame_pixels();
        let bytes: Vec<u8> = px.iter().flat_map(|p| (p | 0xFF).to_le_bytes()).collect();
        self.ffmpeg.stdin.as_mut().context("ffmpeg without input")?.write_all(&bytes)?;
        self.audio.extend_from_slice(audio);
        self.frames += 1;
        Ok(())
    }

    pub(crate) fn finish(mut self) -> Result<()> {
        drop(self.ffmpeg.stdin.take());
        self.ffmpeg.wait()?;
        let wav = self.dir.join("audio.wav");
        write_wav(&wav, &self.audio, AV_RATE)?;
        let out = self.dir.join("video.mp4");
        let st = std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-i"])
            .arg(self.dir.join("video_mudo.mp4"))
            .arg("-i")
            .arg(&wav)
            .args(["-c:v", "copy", "-c:a", "aac", "-b:a", "192k", "-shortest"])
            .arg(&out)
            .status()?;
        anyhow::ensure!(st.success(), "ffmpeg could not join video and audio");
        std::fs::remove_file(self.dir.join("video_mudo.mp4"))?;
        println!(
            "av: {} video frames ({:.2} s) and {:.2} s of audio in {}",
            self.frames,
            f64::from(self.frames) / 59.185_606,
            self.audio.len() as f64 / 2.0 / f64::from(AV_RATE),
            out.display()
        );
        Ok(())
    }
}

/// 16-bit stereo WAV.
fn write_wav(path: &std::path::Path, s: &[i16], rate: u32) -> Result<()> {
    let data = (s.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + s.len() * 2);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for v in s {
        b.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(path, b)?;
    Ok(())
}

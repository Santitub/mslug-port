//! `mslug-sdl` — Metal Slug (1:1 port to Rust) with an SDL2 window.
//!
//! Runs the game (`mslug-code`) on the Neo Geo hardware of `neogeo-hw` and shows
//! it in a window with sound: the hand-written port or, with `--original`, the
//! original program of the ROM, interpreted, to compare by eye and ear.
//!
//! Default keys (P1): cursors, Z/X/C/V = A/B/C/D (fire, jump, grenade, —),
//! Enter/1 = START, 5 = coin, F2 = service. P2: I/K/J/L, Q/W/E/R = A..D, 2 =
//! START, 6 = coin. Pads (SDL GameController: XInput, DualShock, Switch...):
//! the first one connected is P1 and the second P2; d-pad or left stick,
//! A/B/X/Y = A/B/C/D, Start = START, Back = coin. F1 = controls menu to rebind
//! (saved in `input::default_path()` or `--input-config`) · F11 = full screen ·
//! F12 = PNG capture · P = pause · F5 = restart · Tab = turbo.
//!
//! The game does not start on opening: the start screen comes out
//! ([`launcher`]: play, choose the ROM, settings, exit) over its own
//! background; the machine is not turned on until `PLAY`. Esc (or Guide on the
//! pad) opens it again during the game as a pause menu. `--no-menu` (or
//! recording, replaying, `--auto-coin` and `--shot-at`) starts directly. The
//! ROM can also be chosen by dragging it onto the window. Cheats, difficulty,
//! filter, full screen, window size and the chosen ROM are remembered in
//! `prefs.cfg`, next to the controls file, and the scores in `scores.bin`
//! (`mslug_core::scores`).
//!
//! `--record F` records in text file `F` the inputs that reach the game on each
//! frame (only those of the configured controls and only with the window
//! active); `--replay F` feeds them back frame by frame and, at the end, gives
//! the pads back to the player (or closes the game with `--exit-at-end`);
//! `--speed N` replays N times faster (0 = no limit). The same recording works
//! in `mslug play --replay` and `mslug verify-system --replay`.

// Opened from its icon on Windows, without a terminal window (see `console`).
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod console;
mod debug;
mod gpu;
mod input;
mod launcher;
mod lobby;
mod net;
mod menu;
mod pad_art;
mod prefs;
mod preview;
mod solo;
mod takes;
mod ui;
mod update;

use anyhow::{Context, Result};
use clap::Parser;
use mslug_code::Program;
use mslug_core::bezel::{self, Bezel};
use mslug_core::lang::{self, tr};
use mslug_core::{scores, trf};
use neogeo_hw::video::{SCREEN_H, SCREEN_W};
use neogeo_hw::{RomSet, System, SystemConfig};
use sdl2::audio::{AudioCallback, AudioSpecDesired};
use neogeo_hw::replay::{Inputs, Recorder, Replay};
use sdl2::event::{Event, WindowEvent};
use sdl2::keyboard::Keycode;
use sdl2::pixels::PixelFormatEnum;
use sdl2::rect::Rect;
use sdl2::surface::Surface;
use sdl2::video::FullscreenType;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Version of the release, which the CI gives in `MSLUG_VERSION`; `dev` in any
/// other build.
pub const VERSION: &str = match option_env!("MSLUG_VERSION") {
    Some(v) if !v.is_empty() => v,
    _ => "dev",
};

#[derive(Parser)]
#[command(name = "mslug-sdl", version = VERSION, about = "Metal Slug — 1:1 port to Rust (SDL2 window)")]
struct Cli {
    /// BIOS region in this session (by default, that of the settings). When
    /// replaying, the recording's applies, and online, the BIOS's.
    #[arg(long)]
    region: Option<prefs::Region>,
    /// Start the game directly, without the start screen.
    #[arg(long)]
    no_menu: bool,
    /// Internal use: records the clip for the filter preview in a file, with
    /// that ROM and BIOS (without window or sound), and exits.
    #[arg(long, hide = true, num_args = 3, value_names = ["FILE", "ROM", "BIOS"])]
    make_preview: Option<Vec<PathBuf>>,
    /// Save the whole window (interface included) on these refreshes (not game
    /// frames), in the captures directory.
    #[arg(long, value_delimiter = ',', hide = true)]
    window_shot_at: Vec<u32>,
    /// Internal use (tests): keys and clicks fed in on those refreshes, e.g.
    /// `60:Down,70:Return,90:@640/400` (`@x/y` = click on that point of the
    /// window, `!x/y` = right click).
    #[arg(long, value_delimiter = ',', hide = true, value_parser = parse_ui_input)]
    ui_input: Vec<(u32, UiInput)>,
    /// Multiplayer: open a room right at the start (with the user's own
    /// settings) and wait for the second player.
    #[arg(long)]
    net_host: bool,
    /// Multiplayer: join the room of this machine (IP or name).
    #[arg(long, value_name = "IP")]
    net_join: Option<String>,
    /// Internal use: open the multiplayer screen at the start.
    #[arg(long, hide = true)]
    net_browse: bool,
    /// Internal use (tests): character chosen and confirmed automatically on
    /// starting the online game (`marco` or `tarma`).
    #[arg(long, hide = true, value_name = "CHARACTER")]
    net_pick: Option<String>,
    /// Internal use (tests): the room of `--net-host` allows choosing the same
    /// character.
    #[arg(long, hide = true)]
    net_same: bool,
    /// Multiplayer: record the online games this time (like the "Record games"
    /// setting).
    #[arg(long)]
    net_record: bool,
    /// Window scale (by default, the saved size or 3).
    #[arg(long)]
    scale: Option<u32>,
    /// Without sound.
    #[arg(long)]
    mute: bool,
    /// Show the full 320 px (304 by default, like MAME).
    #[arg(long)]
    no_crop: bool,
    /// Exit after N frames (0 = no limit).
    #[arg(long, default_value_t = 0)]
    frames: u32,
    /// Automatic captures on these frames (e.g. "1000,3000"), besides F12.
    #[arg(long, value_delimiter = ',')]
    shot_at: Vec<u32>,
    /// Automatic coin + START on this frame (0 = no).
    #[arg(long, default_value_t = 0)]
    auto_coin: u32,
    /// Directory of the captures (F12).
    #[arg(long, default_value = "build/shots")]
    shots: PathBuf,
    /// Run the original program of the ROM, interpreted, instead of the port.
    #[arg(long, conflicts_with_all = ["manual", "only_manual", "keep_going"])]
    original: bool,
    /// Run the original program with part of the port: the routines that have a readable Rust
    /// function (crate mslug-game) replace the original ones.
    #[arg(long)]
    manual: bool,
    /// Run the game **only** with the hand-written port (nothing
    /// interpreted): it stops at the first game instruction without a Rust
    /// function and says which one it is.
    #[arg(long)]
    only_manual: bool,
    /// Like --only-manual, but without stopping at unported code: the
    /// interpreter runs it and, on closing, the unported routines used are
    /// listed (builds with `title-info` also count them in the title).
    #[arg(long)]
    keep_going: bool,
    /// With --keep-going: how many routines to list on closing.
    #[arg(long, default_value_t = 60)]
    keep_top: usize,
    /// With --only-manual: do not use the BIOS in the ROM either.
    #[arg(long)]
    no_bios_code: bool,
    /// Controls file (by default in the user's configuration directory; see
    /// `mslug-sdl --help`).
    #[arg(long)]
    input_config: Option<PathBuf>,
    /// Record the game's inputs (frame by frame) in this text file. Only what
    /// reaches the game through the configured controls and with the window
    /// active counts; pause and menu are not recorded.
    #[arg(long)]
    record: Option<PathBuf>,
    /// Replay a recording made with --record. At the end, the pads go back to
    /// the player (can be combined with --record to go on with the game and
    /// record it whole in another file).
    #[arg(long)]
    replay: Option<PathBuf>,
    /// With --replay: game frames per window frame while the recording lasts (4
    /// = four times faster; 0 = as fast as possible, without waiting for the
    /// refresh). No sound unless it is 1.
    #[arg(long, default_value_t = 1)]
    speed: u32,
    /// Post-processing filter: none, scanlines, arcade, tv, pvm or cabinet (by
    /// default, the saved one).
    #[arg(long, value_parser = parse_filter)]
    filter: Option<mslug_core::post::Preset>,
    /// Quality of the cabinet filter: low, medium or high (by default, the
    /// saved one).
    #[arg(long, value_parser = parse_quality)]
    quality: Option<mslug_core::post::Quality>,
    /// With --replay: close the game at the end of the recording (and print the
    /// --keep-going report) instead of giving the pads back.
    #[arg(long)]
    exit_at_end: bool,
    /// Cheat (not with --original): lives at the start (1-99).
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=99))]
    lives: Option<u8>,
    /// Cheat (not with --original): difficulty 1-8 instead of the setting.
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=8))]
    difficulty: Option<u8>,
    /// Cheat (not with --original): lives are not used up.
    #[arg(long)]
    infinite_lives: bool,
    /// Cheat (not with --original): bombs are not used up.
    #[arg(long)]
    infinite_bombs: bool,
    /// Cheat (not with --original): the weapon's ammo is not used up.
    #[arg(long)]
    infinite_ammo: bool,
    /// Cheat (not with --original): attacks do not reach the players.
    #[arg(long)]
    invincible: bool,
    /// Cheat (not with --original): weapon at the start of each life: 0 pistol,
    /// 1 S (shotgun), 2 F (flame shot), 3 R (rocket launcher), 4 H (heavy
    /// machine gun).
    #[arg(long, value_parser = clap::value_parser!(u8).range(0..=4))]
    weapon: Option<u8>,
    /// Cheat (not with --original): play as player 2 (Tarma) with player 1's
    /// pads.
    #[arg(long)]
    player2: bool,
}

/// Audio queue shared with the SDL callback.
struct Ring(Arc<Mutex<VecDeque<i16>>>);

impl AudioCallback for Ring {
    type Channel = i16;
    fn callback(&mut self, out: &mut [i16]) {
        let mut q = self.0.lock().unwrap();
        for s in out.iter_mut() {
            *s = q.pop_front().unwrap_or(0);
        }
    }
}

/// Size to which the CPU filters the picture that takes up `game`: the real
/// one, up to `POST_MAX_H` high.
fn post_size(game: Rect) -> (u32, u32) {
    let k = (POST_MAX_H as f32 / game.height() as f32).min(1.0);
    (((game.width() as f32 * k).round() as u32).max(1), ((game.height() as f32 * k).round() as u32).max(1))
}

/// Also saves the filtered capture, always with the CPU filter.
fn save_post_shot(from: gpu::Source, prefs: &prefs::Prefs, (w, h): (u32, u32), dir: &std::path::Path, frame: u32) -> Result<()> {
    let (w, h) = (w as usize, h as usize);
    let Some(mut p) = mslug_core::post::Post::with_quality(prefs.filter, prefs.quality, from.w, from.h, w, h) else { return Ok(()) };
    let mut buf = vec![0; w * h];
    p.apply(from.px, from.stride, from.x0, &mut buf);
    let rgba: Vec<u32> = buf.iter().map(|&px| px << 8 | 0xFF).collect();
    let f = dir.join(format!("shot-{frame:06}-{}.png", p.preset().id()));
    std::fs::write(&f, neogeo_hw::video::frame_to_png(&rgba, w, h))?;
    eprintln!("filtered capture: {}", f.display());
    Ok(())
}

/// Sets the language of the menus.
fn set_lang(c: lang::Choice) {
    // Windows does not have the locale environment variables: SDL is asked.
    #[cfg(windows)]
    if c == lang::Choice::Auto {
        let l = sdl2::locale::get_preferred_locales().find_map(|l| lang::from_locale(&l.lang));
        lang::set(l.unwrap_or(lang::Lang::En));
        return;
    }
    lang::set(c.resolve());
}

/// Test input of `--ui-input`.
#[derive(Clone, Copy, Debug)]
enum UiInput {
    Key(Keycode),
    Click(sdl2::mouse::MouseButton, i32, i32),
}

fn parse_ui_input(s: &str) -> Result<(u32, UiInput), String> {
    let bad = || format!("{s}: expected REFRESH:KEY or REFRESH:@x/y");
    let (t, what) = s.split_once(':').ok_or_else(bad)?;
    let t = t.parse().map_err(|_| bad())?;
    let at = |v: &str| v.split_once('/').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)));
    let i = if let Some((x, y)) = what.strip_prefix('@').and_then(at) {
        UiInput::Click(sdl2::mouse::MouseButton::Left, x, y)
    } else if let Some((x, y)) = what.strip_prefix('!').and_then(at) {
        UiInput::Click(sdl2::mouse::MouseButton::Right, x, y)
    } else {
        UiInput::Key(Keycode::from_name(what).ok_or_else(bad)?)
    };
    Ok((t, i))
}

/// Puts the test inputs of refresh `tick` in the SDL queue.
fn push_ui_input(sdl: &sdl2::Sdl, list: &[(u32, UiInput)], tick: u32) -> Result<()> {
    let ev = sdl.event().map_err(anyhow::Error::msg)?;
    for &(_, i) in list.iter().filter(|(t, _)| *t == tick) {
        let (timestamp, window_id, which) = (0, 1, 0);
        let all = match i {
            UiInput::Key(k) => {
                let keymod = sdl2::keyboard::Mod::NOMOD;
                vec![
                    Event::KeyDown { timestamp, window_id, keycode: Some(k), scancode: None, keymod, repeat: false },
                    Event::KeyUp { timestamp, window_id, keycode: Some(k), scancode: None, keymod, repeat: false },
                ]
            }
            UiInput::Click(mouse_btn, x, y) => {
                let mousestate = sdl2::mouse::MouseState::from_sdl_state(0);
                vec![
                    Event::MouseMotion { timestamp, window_id, which, mousestate, x, y, xrel: 0, yrel: 0 },
                    Event::MouseButtonDown { timestamp, window_id, which, mouse_btn, clicks: 1, x, y },
                ]
            }
        };
        for e in all {
            ev.push_event(e).map_err(anyhow::Error::msg)?;
        }
    }
    Ok(())
}

fn parse_quality(s: &str) -> Result<mslug_core::post::Quality, String> {
    let ids: Vec<_> = mslug_core::post::Quality::ALL.iter().map(|q| q.id()).collect();
    mslug_core::post::Quality::from_id(s).ok_or_else(|| format!("unknown quality; possible ones: {}", ids.join(", ")))
}

fn parse_filter(s: &str) -> Result<mslug_core::post::Preset, String> {
    let ids: Vec<_> = mslug_core::post::Preset::ALL.iter().map(|p| p.id()).collect();
    mslug_core::post::Preset::from_id(s).ok_or_else(|| format!("unknown filter; possible ones: {}", ids.join(", ")))
}

/// Machine without a cartridge (no ROM yet: neither run nor drawn).
fn machine(audio: bool) -> System {
    System::new(SystemConfig {
        hardware: neogeo_hw::Hardware::Mvs,
        trace_cpu: false,
        trace_audio_io: false,
        audio_sample_rate: if audio { Some(55_555) } else { None },
    })
}

/// State of one of the two files (BIOS or game).
#[derive(Clone, Copy, PartialEq, Eq)]
enum FileState {
    Ok,
    Missing,
    Failed,
}

/// Checks that `p` is a zip with some Neo Geo BIOS.
fn check_bios(p: &std::path::Path) -> Result<()> {
    let mut rs = RomSet::default();
    rs.load_parent_bios_zip(p).with_context(|| format!("reading {}", p.display()))?;
    anyhow::ensure!(!rs.bios.is_empty(), "{} contains no Neo Geo BIOS", p.display());
    Ok(())
}

/// Checks that `p` is a game romset (with a 68000 program).
fn check_game(p: &std::path::Path) -> Result<()> {
    let mut rs = RomSet::default();
    rs.load_cart_any(p).with_context(|| format!("reading {}", p.display()))?;
    anyhow::ensure!(!rs.cart.p_rom.is_empty(), "{} does not contain a game program", p.display());
    Ok(())
}

fn file_state(p: &std::path::Path, check: fn(&std::path::Path) -> Result<()>) -> FileState {
    if !p.exists() {
        return FileState::Missing;
    }
    match check(p) {
        Ok(()) => FileState::Ok,
        Err(e) => {
            eprintln!("{e:#}");
            FileState::Failed
        }
    }
}

/// Machine with the BIOS of zip `bios` and the game of `rom`. The BIOS is
/// loaded first, so it takes precedence over those in the game's romset.
fn load(rom: &std::path::Path, bios: &std::path::Path, audio: bool) -> Result<System> {
    let mut sys = machine(audio);
    let mut rs = RomSet::default();
    rs.load_parent_bios_zip(bios).with_context(|| format!("loading the BIOS {}", bios.display()))?;
    anyhow::ensure!(!rs.bios.is_empty(), "{} contains no Neo Geo BIOS", bios.display());
    rs.load_cart_any(rom).with_context(|| format!("loading {}", rom.display()))?;
    sys.load(rs)?;
    sys.sound = mslug_sound::program(&sys.audio.m1_rom);
    sys.painter = mslug_video::painter();
    sys.reset();
    Ok(sys)
}

use input::set;

/// Area of the window (real `w`×`h`) where the game's picture (`vw`×`vh`) goes:
/// as large as possible, undistorted and centred.
fn game_rect(w: u32, h: u32, vw: u32, vh: u32, pixel_aspect: f32) -> Rect {
    let (x, y, gw, gh) = mslug_core::post::fit(vw as usize, vh as usize, pixel_aspect, w, h.max(1));
    Rect::new(x as i32, y as i32, gw, gh)
}

/// Title of the window, in ASCII only: some window managers show a UTF-8 one as
/// mojibake.
const TITLE: &str = "Metal Slug";

/// CPU speed in smooth mode (see "Speed" in the settings): at double there are
/// almost no slowdowns left.
const FLUID_CPU: u32 = 2;

/// Frames for which the panel shows what has been forced.
const FORCED_SHOWN: u32 = 180;
/// Maximum height to which the CPU filters; above it, SDL scales the result.
const POST_MAX_H: u32 = 1440;
use launcher::Cmd;

fn main() -> std::process::ExitCode {
    console::attach();
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Error: {e:?}");
            console::show_error(&e);
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let mut cli = Cli::parse();
    // The debug build always uses the port (and goes on if something is
    // missing).
    cli.keep_going |= debug::ON && !cli.manual && !cli.original && !solo::ON;
    // The other boot modes are done by the hand-written code.
    cli.only_manual |= cli.keep_going || mslug_game::boot::get() != mslug_game::boot::Boot::Game;
    // By default, the port as on Android: like --keep-going, but the report on
    // closing is only for those who ask for it.
    let report = cli.keep_going;
    cli.keep_going |= !cli.original && !cli.manual && !cli.only_manual && !solo::ON;
    cli.only_manual |= cli.keep_going;
    if solo::ON {
        solo::prepare(&mut cli)?;
    }
    let cfg_path = cli.input_config.clone().unwrap_or_else(input::default_path);
    let prefs_path = prefs::path_near(&cfg_path);
    let mut prefs = prefs::Prefs::load(&prefs_path);
    set_lang(prefs.lang);
    // Start screen unless asked to start directly or in an automatic run
    // (recording, replaying, tests).
    let start_menu = !(cli.no_menu || cli.replay.is_some() || cli.record.is_some() || cli.auto_coin > 0 || !cli.shot_at.is_empty());
    if let Some([out, rom, bios]) = cli.make_preview.as_deref() {
        // Preview recording process: the demo with the original program,
        // without inputs.
        let mut sys = load(rom, bios, false)?;
        let mut prog = Program::new();
        let clip = preview::Clip::record(&mut sys, |s| prog.run_frame(s));
        clip.save(out, &preview::key(rom, bios))?;
        eprintln!("preview: {} pictures in {}", clip.len(), out.display());
        return Ok(());
    }
    // Those chosen on the start screen (empty = none yet).
    let mut rom_path = prefs.rom.clone().unwrap_or_default();
    let mut bios_path = prefs.bios.clone().unwrap_or_default();
    let chosen = prefs.rom.is_some() && prefs.bios.is_some();
    if !chosen && !start_menu {
        anyhow::bail!("no ROM or BIOS chosen yet: open mslug-sdl without options and use LOAD BIOS and LOAD ROM");
    }
    // Without both valid files it stays on the start screen to choose them.
    let (mut sys, mut rom_ok) = match load(&rom_path, &bios_path, !cli.mute) {
        Ok(s) => (s, true),
        Err(e) if start_menu => {
            if chosen {
                eprintln!("{e:#}");
            }
            (machine(!cli.mute), false)
        }
        Err(e) => return Err(e),
    };
    let (mut rom_state, mut bios_state) = if rom_ok {
        (FileState::Ok, FileState::Ok)
    } else {
        (file_state(&rom_path, check_game), file_state(&bios_path, check_bios))
    };
    let mut rom_bytes = std::fs::metadata(&rom_path).map_or(0, |m| m.len());
    let mut bios_bytes = std::fs::metadata(&bios_path).map_or(0, |m| m.len());
    let mut launcher = launcher::Launcher::new(start_menu);
    // Scores: restored on power-on and saved on playing, except in the games
    // that must repeat exactly (recording, replaying and tests) and online.
    let keep_scores = cli.record.is_none() && cli.replay.is_none() && cli.auto_coin == 0 && cli.shot_at.is_empty() && cli.frames == 0;
    let mut dbg = debug::Debug::new();
    let mut keeper = scores::Keeper::new(cfg_path.with_file_name("scores.bin"));
    let mut high: Vec<scores::Score> = Vec::new();
    // Machine just turned on: with the saved scores.
    let mut region = cli.region.unwrap_or(prefs.region);
    // That of the loaded BIOS, without the setting (that of the rooms that set
    // no other).
    let mut own_region = 0;
    // With a recording, its own applies until it ends.
    let mut replaying = cli.replay.is_some();
    // Game recorded or replayed from the menu: neither restores nor saves
    // anything.
    let mut clean = false;
    // Boot mode of the recording being replayed.
    let mut take_boot = None;
    macro_rules! switched_on {
        () => {
            if rom_ok {
                mslug_game::boot::set(take_boot.unwrap_or(dbg.opts.boot));
                own_region = sys.bus.bios_region();
                if !replaying {
                    sys.bus.set_bios_region(region.code());
                }
                if keep_scores && !clean {
                    keeper.restore(&mut sys);
                }
                high = keeper.table(&sys);
            }
        };
    }
    switched_on!();
    // Preview of the filters (only with the start screen).
    let clip_path = preview::path_near(&cfg_path);
    let mut preview = if rom_ok && start_menu { preview::Preview::start(&clip_path, &rom_path, &bios_path) } else { preview::Preview::NoRom };
    // Cheats: those of the options over the saved ones (or, if none are saved,
    // those of `tweaks::DEFAULT`).
    let base = if prefs.tweaks != mslug_game::tweaks::Tweaks::default() { prefs.tweaks } else { mslug_game::tweaks::DEFAULT };
    let tweaks = mslug_game::tweaks::Tweaks {
        lives: cli.lives.or(base.lives),
        difficulty: cli.difficulty.map(|d| d - 1).or(base.difficulty),
        infinite_lives: cli.infinite_lives || base.infinite_lives,
        infinite_bombs: cli.infinite_bombs || base.infinite_bombs,
        infinite_ammo: cli.infinite_ammo || base.infinite_ammo,
        invincible: cli.invincible || base.invincible,
        weapon: cli.weapon.or(base.weapon),
        swap_players: cli.player2 || base.swap_players,
        look: None,
    };
    mslug_game::tweaks::set(tweaks);
    if tweaks != mslug_game::tweaks::Tweaks::default() {
        eprintln!("trucos: {tweaks:?}");
        if !cli.only_manual {
            eprintln!("warning: cheats only work with the port (without --original)");
        }
    }
    let mut prog = if cli.keep_going {
        Program::keep_going()
    } else if cli.only_manual {
        Program::manual_only()
    } else {
        Program::new()
    };
    if cli.manual || cli.only_manual {
        let n = if cli.only_manual {
            mslug_bridge::system::set_mode(true, !cli.no_bios_code);
            mslug_bridge::system::set_keep_going(cli.keep_going);
            mslug_bridge::install_all(|a, f| prog.set_override(a, f))
        } else {
            mslug_bridge::install(|a, f| prog.set_override(a, f))
        };
        eprintln!("manual port: {n} routines replaced by hand-written Rust");
    }

    let sdl = sdl2::init().map_err(anyhow::Error::msg)?;
    let video = sdl.video().map_err(anyhow::Error::msg)?;
    sdl2::hint::set("SDL_RENDER_SCALE_QUALITY", "nearest");

    let mut cfg = input::Config::load(&cfg_path);
    let mut menu = menu::Menu::default();
    // Pads already connected arrive as ControllerDeviceAdded at the start.
    let gc = match sdl.game_controller() {
        Ok(gc) => {
            // Optional extra mappings next to the controls file.
            let db = cfg_path.with_file_name("gamecontrollerdb.txt");
            if db.exists() {
                match gc.load_mappings(&db) {
                    Ok(n) => eprintln!("pads: {n} mappings from {}", db.display()),
                    Err(e) => eprintln!("mandos: {}: {e}", db.display()),
                }
            }
            Some(gc)
        }
        Err(e) => {
            eprintln!("pads not available: {e}");
            None
        }
    };
    let mut pads: Vec<sdl2::controller::GameController> = Vec::new();

    let ring = Arc::new(Mutex::new(VecDeque::<i16>::with_capacity(1 << 16)));
    let _audio = if cli.mute {
        None
    } else {
        let audio = sdl.audio().map_err(anyhow::Error::msg)?;
        let want = AudioSpecDesired { freq: Some(55_555), channels: Some(2), samples: Some(1024) };
        let dev = audio
            .open_playback(None, &want, |_| Ring(ring.clone()))
            .map_err(anyhow::Error::msg)?;
        dev.resume();
        Some(dev)
    };

    let crop: u32 = if cli.no_crop { 0 } else { 8 };
    let (vw, vh) = (SCREEN_W as u32 - 2 * crop, SCREEN_H as u32);
    let (win_w, win_h) = match (cli.scale, prefs.window) {
        (None, Some(wh)) => wh,
        (s, _) => (vw * s.unwrap_or(3), vh * s.unwrap_or(3) + 26),
    };
    let mut window = video
        .window(TITLE, win_w, win_h)
        .position_centered()
        .resizable()
        .build()
        .map_err(anyhow::Error::msg)?;
    if let Some((w, h, mut px)) = launcher::icon() {
        if let Ok(s) = Surface::from_data(&mut px, w, h, w * 4, PixelFormatEnum::RGBA32) {
            window.set_icon(s);
        }
    }
    gpu::request();
    let mut canvas = window.into_canvas().build().map_err(anyhow::Error::msg)?;
    // The filters go on the GPU; if that is not possible, on the CPU.
    let mut gpu = match gpu::Gpu::new(&video, &canvas) {
        Ok(g) => Some(g),
        Err(e) => {
            eprintln!("filters on the CPU: {e}");
            None
        }
    };
    // The interface is drawn at the real resolution of the window; the game's
    // picture fills the window, scaled without distortion.
    let tc = canvas.texture_creator();
    let mut ui = ui::Ui::new(&tc);
    // The renderer produces 0xRRGGBBAA; ABGR8888 in little-endian = R,G,B,A in
    // memory.
    let mut tex = tc
        .create_texture_streaming(PixelFormatEnum::ABGR8888, SCREEN_W as u32, SCREEN_H as u32)
        .map_err(anyhow::Error::msg)?;
    // Background of the start screen: own pixel art, enlarged without
    // smoothing.
    let bg_tex = match launcher::background() {
        Some((bw, bh, px)) => {
            let mut t = tc.create_texture_static(PixelFormatEnum::ABGR8888, bw, bh).map_err(anyhow::Error::msg)?;
            t.update(None, &px, bw as usize * 4).map_err(anyhow::Error::msg)?;
            Some((t, bw, bh))
        }
        None => None,
    };
    // Background of the pause: the game reduced and blurred, enlarged with a
    // linear filter.
    sdl2::hint::set("SDL_RENDER_SCALE_QUALITY", "1");
    let mut back_tex = tc
        .create_texture_streaming(PixelFormatEnum::ABGR8888, launcher::BACK_W as u32, launcher::BACK_H as u32)
        .map_err(anyhow::Error::msg)?;
    sdl2::hint::set("SDL_RENDER_SCALE_QUALITY", "0");
    let mut back_buf: Vec<[u8; 4]> = Vec::new();
    let src = Rect::new(crop as i32, 0, vw, vh);
    // Filter on the CPU: texture of the output size (redone on changing the
    // size or the filter).
    if let Some(f) = cli.filter {
        prefs.filter = f;
    }
    if let Some(q) = cli.quality {
        prefs.quality = q;
    }
    let mut post: Option<(mslug_core::post::Post, sdl2::render::Texture)> = None;
    let mut post_buf: Vec<u32> = Vec::new();
    // Size of the filtered picture shown (`None` = no filter).
    let mut filtered: Option<(u32, u32)> = None;

    let mut events = sdl.event_pump().map_err(anyhow::Error::msg)?;
    let frame_time = Duration::from_secs_f64(1.0 / 59.185_606);
    // `MSLUG_FRAMELOG=file` (diagnosis of the real pace): for each refresh,
    // "frame game_counter µs_since_start µs_emulating queued_samples".
    let mut framelog = match std::env::var_os("MSLUG_FRAMELOG") {
        Some(p) => Some(std::io::BufWriter::new(std::fs::File::create(p)?)),
        None => None,
    };
    let framelog_t0 = Instant::now();
    let mut deadline = Instant::now() + frame_time;
    let (mut paused, mut turbo, mut fullscreen) = (false, false, prefs.fullscreen);
    if fullscreen {
        let _ = canvas.window_mut().set_fullscreen(FullscreenType::Desktop);
    }
    let mut frame: u32 = 0;
    // Unported routines already reported on the terminal.
    let mut unported_seen = std::collections::BTreeSet::new();
    let mut fps_t = Instant::now();
    let mut fps_n = 0u32;
    let mut fps_last = 0.0;
    let mut halt_shown = false;
    // Online game in progress (beta).
    let mut netm: Option<net::NetMatch> = None;
    // Message with which the online game ends (left by the loop).
    let mut net_end: Option<Option<String>> = None;
    let mut net_quick = false;
    let mut own_takes = takes::Takes::new(&cfg_path);
    update::clean();
    let mut updater = update::Updater::default();
    // How the last search went (for the settings) and whether the player asked
    // for it.
    let (mut update_info, mut update_asked) = (String::new(), false);
    // Updated executable to open on closing this one.
    let mut reopen: Option<PathBuf> = None;
    if start_menu && prefs.updates && update::available() && !solo::ON {
        updater.check();
    }
    // Recording of the online game.
    let mut net_take: Option<takes::Take> = None;
    macro_rules! end_net_take {
        () => {
            match net_take.take().and_then(takes::Take::finish) {
                Some(Ok((p, n))) => {
                    eprintln!("recording saved in {} ({n} frames)", p.display());
                    own_takes.saved(&p, n);
                    Some(trf!("Partida grabada en {}.", "Match recorded in {}.", p.display()))
                }
                Some(Err(e)) => Some(trf!("No se ha podido grabar la partida: {e}", "The match could not be recorded: {e}")),
                None => None,
            }
        };
    }
    // The controls are only read with the window active (SDL pads report even
    // without the focus).
    let mut focused = canvas.window().window_flags()
        & sdl2::sys::SDL_WindowFlags::SDL_WINDOW_INPUT_FOCUS as u32
        != 0;
    let mut replay = match &cli.replay {
        Some(p) => {
            let r = Replay::load(p).map_err(anyhow::Error::msg)?;
            eprintln!("replaying {} ({} frames)", p.display(), r.frames);
            Some(r)
        }
        None => None,
    };
    // The user's cheats while those of a recording apply.
    let mut own_tweaks: Option<mslug_game::tweaks::Tweaks> = None;
    // Sets the recording's boot mode and cheats, if it states them.
    macro_rules! start_like {
        ($r:expr) => {
            if let Some((b, t)) = takes::start_of($r) {
                take_boot = Some(b);
                own_tweaks = Some(mslug_game::tweaks::get());
                mslug_game::tweaks::set(t);
                if !cli.only_manual && (b != Default::default() || t != Default::default()) {
                    eprintln!("warning: the recording boots in \"{}\" with cheats \"{}\", and that only works with the port", b.name(), t.to_line());
                }
            }
        };
    }
    if let Some(r) = &replay {
        start_like!(r);
        mslug_game::boot::set(take_boot.unwrap_or(dbg.opts.boot));
    }
    // File being recorded or replayed.
    let mut take_path = cli.record.clone().or_else(|| cli.replay.clone());
    // CPU speed: that of the recording being replayed or that of the settings
    // (smooth = double).
    prog.set_cpu_speed(replay.as_ref().map_or(if prefs.fluid { FLUID_CPU } else { 1 }, |r| r.cpu));
    prog.set_live(replay.as_ref().is_none_or(|r| r.live));
    let mut recorder = match &cli.record {
        Some(p) => {
            let protected = replay.as_ref().is_some_and(|r| r.card_protected);
            let changed = match &replay {
                Some(r) => r.region,
                None => (region.code() != own_region).then(|| region.code()),
            };
            let mut r = Recorder::create(p, prog.cpu_speed(), protected, changed, prog.is_live()).with_context(|| format!("creating {}", p.display()))?;
            takes::write_start(&mut r, mslug_game::boot::get(), &mslug_game::tweaks::get())?;
            eprintln!("recording the inputs in {}", p.display());
            Some(r)
        }
        None => None,
    };

    // Stops recording (closing the file) or replaying.
    macro_rules! end_takes {
        () => {
            if let (Some(r), Some(p)) = (recorder.take(), &take_path) {
                let n = r.finish()?;
                eprintln!("recording saved in {} ({n} frames)", p.display());
                own_takes.saved(p, n);
            }
            drop(replay.take());
            replaying = false;
        };
    }
    // The last thing forced and until which frame it is shown.
    let mut forced: Option<(String, u32)> = None;
    // Before turning on another machine: the user's own settings come back.
    // `$clean`: the next one neither restores nor saves anything.
    macro_rules! leave_game {
        ($clean:expr) => {
            end_takes!();
            clean = $clean;
            mslug_bridge::force::clear();
            forced = None;
            take_boot = None;
            if let Some(t) = own_tweaks.take() {
                mslug_game::tweaks::set(t);
            }
            prog.set_cpu_speed(if prefs.fluid { FLUID_CPU } else { 1 });
            prog.set_live(true);
        };
    }

    // Frame of the black bars, painted for a style, a window and a game
    // rectangle.
    type BezelKey = (Bezel, mslug_core::skins::Style, u32, u32, Rect);
    let mut bezel_tex: Option<(BezelKey, Option<sdl2::render::Texture>)> = None;
    macro_rules! can_force {
        () => {
            debug::ON && cli.only_manual && launcher.in_game && rom_ok && replay.is_none() && netm.is_none() && prog.halted_at.is_none()
        };
    }
    // State for the menus.
    macro_rules! state {
        () => {
            launcher::State {
                fullscreen,
                tweaks: mslug_game::tweaks::get(),
                tweaks_on: cli.only_manual,
                can_reset: (debug::ON || (replay.is_none() && recorder.is_none())) && netm.is_none(),
                can_tune: !launcher.in_game && replay.is_none() && netm.is_none(),
                filter: prefs.filter,
                quality: prefs.quality,
                original_aspect: prefs.original_aspect,
                volume: prefs.volume,
                muted: prefs.muted,
                sound: !cli.mute,
                fluid: prefs.fluid,
                region,
                lang: prefs.lang,
                bezel: prefs.bezel,
                skin: prefs.skin,
                record_net: prefs.record_net,
                updates: prefs.updates,
                update_info: update_info.clone(),
                debug: dbg.opts,
                can_force: can_force!(),
                takes: if debug::ON { own_takes.view(replay.is_some() || recorder.is_some()) } else { Default::default() },
            }
        };
    }
    // Saves the scores of the running game.
    macro_rules! save_scores {
        () => {
            if keep_scores && !clean && dbg.keeps() && rom_ok && frame > 0 && netm.is_none() {
                keeper.save(&sys);
            }
        };
    }

    let mut ticks: u32 = 0;
    'main: loop {
        ticks += 1;
        if !cli.ui_input.is_empty() {
            push_ui_input(&sdl, &cli.ui_input, ticks)?;
        }
        let mut new_rom: Option<PathBuf> = None;
        for ev in events.poll_iter() {
            match &ev {
                Event::ControllerDeviceAdded { which, .. } => {
                    if let Some(gc) = &gc {
                        match gc.open(*which) {
                            Ok(p) if !pads.iter().any(|q| q.instance_id() == p.instance_id()) => {
                                eprintln!("pad {} connected (P{}): {}", p.instance_id(), pads.len() + 1, p.name());
                                pads.push(p);
                            }
                            Ok(_) => {}
                            Err(e) => eprintln!("pad {which}: {e}"),
                        }
                    }
                    continue;
                }
                Event::ControllerDeviceRemoved { which, .. } => {
                    pads.retain(|p| p.instance_id() != *which);
                    eprintln!("pad {which} disconnected");
                    continue;
                }
                _ => {}
            }
            if let Event::DropFile { filename, .. } = &ev {
                new_rom = Some(PathBuf::from(filename));
                continue;
            }
            let state = state!();
            let mut cmd = None;
            if menu.open {
                match menu.event(&ev, &mut cfg) {
                    menu::Outcome::Ignored => {}
                    menu::Outcome::Consumed => continue,
                    menu::Outcome::Closed { changed } => {
                        if changed {
                            match cfg.save(&cfg_path) {
                                Ok(()) => eprintln!("controls saved in {}", cfg_path.display()),
                                Err(e) => eprintln!("could not save the controls in {}: {e}", cfg_path.display()),
                            }
                        }
                        continue;
                    }
                }
            } else if launcher.open {
                let (ow, oh) = canvas.output_size().unwrap_or((vw, vh));
                ui.set_scale(ow as f32 / canvas.window().size().0.max(1) as f32);
                match launcher.event(&ev, &state, rom_ok, &mut ui, ow, oh) {
                    launcher::Response::Ignored => {}
                    launcher::Response::Consumed => continue,
                    launcher::Response::Run(c) => cmd = Some(c),
                }
            }
            if cmd.is_none() {
                let in_game = !menu.open && !launcher.open;
                match ev {
                    Event::Quit { .. } => break 'main,
                    Event::Window { win_event: WindowEvent::FocusGained, .. } => focused = true,
                    Event::Window { win_event: WindowEvent::FocusLost, .. } => focused = false,
                    Event::ControllerButtonDown { button: sdl2::controller::Button::Guide, .. } if in_game => {
                        cmd = Some(Cmd::Menu)
                    }
                    // Debugging: one frame (with repeat) and speed.
                    Event::KeyDown { keycode: Some(k @ (Keycode::F6 | Keycode::F7 | Keycode::F8 | Keycode::F9)), .. }
                        if debug::ON && in_game && netm.is_none() =>
                    {
                        match k {
                            Keycode::F6 => dbg.opts.overlay ^= true,
                            Keycode::F7 => {
                                // The first time it only pauses.
                                if paused {
                                    dbg.request_step();
                                }
                                paused = true;
                            }
                            _ => dbg.change_speed(if k == Keycode::F8 { -1 } else { 1 }),
                        }
                    }
                    Event::KeyDown { keycode: Some(k), repeat: false, .. } => match k {
                        Keycode::F4 if debug::ON && in_game => cmd = Some(Cmd::Force),
                        Keycode::Escape if in_game => cmd = Some(Cmd::Menu),
                        Keycode::F1 if !menu.open => cmd = Some(Cmd::Controls),
                        Keycode::P if in_game && netm.is_none() => cmd = Some(Cmd::Pause),
                        Keycode::F5 if in_game && netm.is_none() && rom_ok && replay.is_none() && recorder.is_none() => cmd = Some(Cmd::Reset),
                        Keycode::Tab => turbo = true,
                        Keycode::F11 => cmd = Some(Cmd::Fullscreen),
                        Keycode::F12 if rom_ok => cmd = Some(Cmd::Screenshot),
                        _ => {}
                    },
                    // Online soldier selection, with the mouse.
                    Event::MouseButtonDown { x, y, .. } if in_game => {
                        if let Some(m) = &mut netm {
                            let k = canvas.output_size().map_or(1.0, |o| o.0 as f32 / canvas.window().size().0.max(1) as f32);
                            m.click((x as f32 * k) as i32, (y as f32 * k) as i32);
                        }
                    }
                    Event::KeyUp { keycode: Some(Keycode::Tab), repeat: false, .. } => turbo = false,
                    _ => {}
                }
            }
            // Commands from the start screen or the keyboard shortcuts.
            match cmd {
                None => {}
                Some(Cmd::Quit) => break 'main,
                Some(Cmd::Play) => {
                    launcher.play();
                    paused = false;
                }
                Some(Cmd::Menu) => {
                    save_scores!();
                    launcher.pause_menu();
                }
                Some(Cmd::Pause) => paused = !paused,
                Some(c @ (Cmd::Reset | Cmd::MainMenu)) => {
                    save_scores!();
                    // Like turning it off and on: new machine from the ROM (the
                    // Rust routines are in `prog`, not in the machine).
                    leave_game!(false);
                    sys = load(&rom_path, &bios_path, !cli.mute)?;
                    prog.halted_at = None;
                    halt_shown = false;
                    paused = false;
                    frame = 0;
                    ring.lock().unwrap().clear();
                    switched_on!();
                    if c == Cmd::MainMenu {
                        launcher.main_menu();
                        eprintln!("back to the main menu");
                    } else {
                        launcher.play();
                        eprintln!("game restarted");
                    }
                }
                Some(Cmd::Fullscreen) => {
                    if !fullscreen {
                        // Window size before going full screen.
                        prefs.window = Some(canvas.window().size());
                    }
                    fullscreen = !fullscreen;
                    let t = if fullscreen { FullscreenType::Desktop } else { FullscreenType::Off };
                    let _ = canvas.window_mut().set_fullscreen(t);
                    prefs.fullscreen = fullscreen;
                    prefs.store(&prefs_path);
                }
                Some(Cmd::Screenshot) => {
                    std::fs::create_dir_all(&cli.shots)?;
                    let fr = sys.render_frame_pixels();
                    let png = neogeo_hw::video::frame_to_png(&fr, SCREEN_W, SCREEN_H);
                    let p = cli.shots.join(format!("shot-{frame:06}.png"));
                    std::fs::write(&p, png)?;
                    eprintln!("capture: {}", p.display());
                    if let Some(size) = filtered {
                        let from = gpu::Source { px: &fr, stride: SCREEN_W, x0: crop as usize, w: vw as usize, h: vh as usize };
                        save_post_shot(from, &prefs, size, &cli.shots, frame)?;
                    }
                }
                Some(Cmd::Controls) => {
                    menu.toggle(&cfg);
                }
                Some(Cmd::Filter(f)) => {
                    prefs.filter = f;
                    prefs.store(&prefs_path);
                }
                Some(Cmd::Quality(q)) => {
                    prefs.quality = q;
                    prefs.store(&prefs_path);
                }
                Some(Cmd::Volume(v)) => {
                    prefs.volume = v;
                    prefs.muted = false;
                    prefs.store(&prefs_path);
                }
                Some(Cmd::Mute) => {
                    prefs.muted ^= true;
                    prefs.store(&prefs_path);
                }
                Some(Cmd::RecordNet) => {
                    prefs.record_net ^= true;
                    prefs.store(&prefs_path);
                }
                Some(Cmd::Updates) => {
                    prefs.updates ^= true;
                    prefs.store(&prefs_path);
                }
                Some(Cmd::CheckUpdate) if !update::available() => {
                    update_info = tr("Esta copia no es de una release: no se actualiza.", "This copy is not from a release: it does not update.").into();
                }
                Some(Cmd::CheckUpdate) => {
                    if !updater.busy() {
                        update_info = tr("Buscando…", "Looking…").into();
                    }
                    update_asked = true;
                    updater.check();
                }
                Some(Cmd::Update) => {
                    if !updater.busy() {
                        launcher.note(tr("Descargando la actualización…", "Downloading the update…"));
                    }
                    update_asked = true;
                    updater.install();
                }
                Some(Cmd::Speed) => {
                    prefs.fluid ^= true;
                    prog.set_cpu_speed(if prefs.fluid { FLUID_CPU } else { 1 });
                    prefs.store(&prefs_path);
                }
                Some(Cmd::Region(r)) => {
                    // The game has not started: the BIOS has not read it yet.
                    region = r;
                    sys.bus.set_bios_region(r.code());
                    prefs.region = r;
                    prefs.store(&prefs_path);
                }
                Some(Cmd::Aspect) => {
                    prefs.original_aspect ^= true;
                    prefs.store(&prefs_path);
                }
                Some(Cmd::Bezel(b)) => {
                    prefs.bezel = b;
                    prefs.store(&prefs_path);
                }
                Some(Cmd::Skin(k)) => {
                    prefs.skin = k;
                    prefs.store(&prefs_path);
                }
                Some(Cmd::Lang(l)) => {
                    prefs.lang = l;
                    set_lang(l);
                    prefs.store(&prefs_path);
                }
                Some(Cmd::Debug(o)) => {
                    if o.boot != dbg.opts.boot {
                        mslug_game::boot::set(o.boot);
                    }
                    dbg.opts = o;
                }
                Some(Cmd::Force) => {
                    if can_force!() {
                        let f = dbg.opts.forced();
                        mslug_bridge::force::request(f);
                        if let Some(r) = &mut recorder {
                            r.force(frame, &f.to_line())?;
                        }
                        // The high scores from before do count.
                        save_scores!();
                        clean = true;
                        forced = Some((trf!("Forzado: {}", "Forced: {}", dbg.opts.force_label()), frame + FORCED_SHOWN));
                        launcher.play();
                    }
                }
                Some(Cmd::Take(takes::Cmd::Pick(d))) => own_takes.pick(d),
                Some(Cmd::Take(takes::Cmd::Stop)) => {
                    end_takes!();
                }
                Some(Cmd::Take(c)) if rom_ok => {
                    // Like `Reset`, but with nothing saved.
                    let loaded = if c == takes::Cmd::Play {
                        match own_takes.load() {
                            Some((p, Ok(r))) => Some((p, Some(r))),
                            Some((_, Err(e))) => {
                                own_takes.failed(e);
                                None
                            }
                            None => None,
                        }
                    } else {
                        match own_takes.new_file() {
                            Ok(p) => Some((p, None)),
                            Err(e) => {
                                own_takes.failed(format!("{e:#}"));
                                None
                            }
                        }
                    };
                    if let Some((p, r)) = loaded {
                        leave_game!(true);
                        if let Some(r) = &r {
                            start_like!(r);
                            prog.set_cpu_speed(r.cpu);
                            prog.set_live(r.live);
                            replaying = true;
                        }
                        sys = load(&rom_path, &bios_path, !cli.mute)?;
                        prog.halted_at = None;
                        halt_shown = false;
                        paused = false;
                        frame = 0;
                        ring.lock().unwrap().clear();
                        switched_on!();
                        if r.is_some() {
                            eprintln!("replaying {}", p.display());
                        } else {
                            let changed = (region.code() != own_region).then(|| region.code());
                            let mut rec = Recorder::create(&p, prog.cpu_speed(), false, changed, prog.is_live()).with_context(|| format!("creating {}", p.display()))?;
                            takes::write_start(&mut rec, mslug_game::boot::get(), &mslug_game::tweaks::get())?;
                            eprintln!("recording the inputs in {}", p.display());
                            recorder = Some(rec);
                        }
                        replay = r;
                        take_path = Some(p);
                        launcher.play();
                    }
                }
                Some(Cmd::Take(_)) => {}
                Some(Cmd::Leave) => net_end = Some(None),
                Some(Cmd::Tweaks(t)) => {
                    mslug_game::tweaks::set(t);
                    eprintln!("trucos: {t:?}");
                    prefs.tweaks = t;
                    prefs.store(&prefs_path);
                }
            }
        }

        // New file (dragged onto the window or chosen in the dialog). When
        // dragged, what it is gets checked: with a game program, the game;
        // otherwise, the BIOS.
        let picked = match new_rom.take() {
            Some(p) => {
                let slot = if check_game(&p).is_ok() { launcher::Slot::Game } else { launcher::Slot::Bios };
                Some((slot, p))
            }
            None => launcher.poll_pick(),
        };
        // The automatic recording belongs to a single machine: it is not
        // changed.
        if let Some((slot, p)) = picked.filter(|_| !solo::ON) {
            let p = std::fs::canonicalize(&p).unwrap_or(p);
            let bytes = std::fs::metadata(&p).map_or(0, |m| m.len());
            match slot {
                launcher::Slot::Bios => match check_bios(&p) {
                    Ok(()) => {
                        eprintln!("BIOS: {}", p.display());
                        bios_path = p;
                        bios_bytes = bytes;
                        bios_state = FileState::Ok;
                        prefs.bios = Some(bios_path.clone());
                        prefs.store(&prefs_path);
                    }
                    Err(e) => {
                        eprintln!("{e:#}");
                        launcher.note(trf!("{} no contiene las BIOS de la Neo Geo.", "{} has no Neo Geo BIOS.", p.display()));
                    }
                },
                launcher::Slot::Game => match check_game(&p) {
                    Ok(()) => {
                        eprintln!("juego: {}", p.display());
                        rom_path = p;
                        rom_bytes = bytes;
                        rom_state = FileState::Ok;
                        prefs.rom = Some(rom_path.clone());
                        prefs.store(&prefs_path);
                    }
                    Err(e) => {
                        eprintln!("{e:#}");
                        launcher.note(trf!("{} no es un romset de Metal Slug válido.", "{} is not a valid Metal Slug romset.", p.display()));
                    }
                },
            }
            // With both, the new machine is started.
            if rom_state == FileState::Ok && bios_state == FileState::Ok {
                match load(&rom_path, &bios_path, !cli.mute) {
                    Ok(s) => {
                        leave_game!(false);
                        sys = s;
                        rom_ok = true;
                        switched_on!();
                        bezel_tex = None;
                        launcher.lobby.rom = 0;
                        prog.halted_at = None;
                        halt_shown = false;
                        frame = 0;
                        ring.lock().unwrap().clear();
                        launcher.files_ready(slot);
                        preview = preview::Preview::start(&clip_path, &rom_path, &bios_path);
                    }
                    Err(e) => {
                        eprintln!("{e:#}");
                        rom_ok = false;
                        preview = preview::Preview::NoRom;
                        launcher.note(trf!("No arranca con estos ficheros: {e}", "It does not boot with these files: {e}"));
                    }
                }
            } else {
                rom_ok = false;
                preview = preview::Preview::NoRom;
                launcher.file_loaded(slot);
            }
        }

        if let Some(ev) = updater.poll() {
            use update::Event as Ev;
            // On its own, it only speaks up if there is something to say.
            let quiet = !update_asked && matches!(ev, Ev::Current | Ev::NotYet(_));
            let going = matches!(ev, Ev::Progress(_));
            update_info = match ev {
                Ev::Offline => tr("Sin conexión a internet: no se han podido buscar actualizaciones.", "No internet connection: could not look for updates.").to_string(),
                Ev::Current => trf!("Tienes la última versión, la {}.", "You have the latest version, {}.", VERSION),
                Ev::NotYet(v) => trf!("Ha salido la versión {v}, pero todavía no está para este sistema.", "Version {v} is out, but not for this system yet."),
                Ev::Found(r) => {
                    launcher.update_found(&r.version);
                    trf!("Hay una versión nueva, la {}: elige ACTUALIZAR en el menú principal.", "There is a new version, {}: choose UPDATE in the main menu.", r.version)
                }
                Ev::Progress(p) => trf!("Descargando la actualización… {p} %", "Downloading the update… {p} %"),
                Ev::Installed(exe) => {
                    // A game in progress is not cut short.
                    if !launcher.in_game && netm.is_none() {
                        reopen = Some(exe);
                        break 'main;
                    }
                    tr("Actualización instalada: se usará la próxima vez que abras el programa.", "Update installed: it will be used the next time you open the program.").to_string()
                }
                Ev::Failed(e) => {
                    eprintln!("update: {e}");
                    trf!("No se ha podido actualizar: {e}", "Could not update: {e}")
                }
            };
            if going {
                launcher.progress(update_info.clone());
            } else if !quiet {
                launcher.note(update_info.clone());
            }
            if !updater.busy() {
                update_asked = false;
            }
        }

        // Multiplayer: digests to check that the other one has the same, and
        // the game when someone joins (or a room is joined).
        if rom_ok && launcher.lobby.rom == 0 {
            // The loaded BIOS is compared, without the user's own region
            // setting.
            let set = sys.bus.bios_region();
            sys.bus.set_bios_region(own_region);
            launcher.lobby.rom = mslug_core::rom_fingerprint(&sys);
            sys.bus.set_bios_region(set);
            launcher.lobby.code = mslug_core::code_fingerprint();
        }
        if rom_ok && (cli.net_host || cli.net_join.is_some() || cli.net_browse) && !net_quick {
            net_quick = true;
            let st = state!();
            launcher.lobby.same_chars_default = cli.net_same;
            launcher.quick_net(&st, cli.net_host, cli.net_join.as_deref());
        }
        if let Some(j) = launcher.lobby.poll() {
            save_scores!();
            if let Some(m) = netm.take() {
                prog = m.leave().prog;
            }
            end_net_take!();
            if prefs.record_net || cli.net_record {
                match own_takes.new_net_file() {
                    Ok(p) => {
                        eprintln!("recording the online game in {}", p.display());
                        net_take = Some(takes::Take::new(p));
                    }
                    Err(e) => eprintln!("cannot record the online game: {e:#}"),
                }
            }
            netm = Some(net::NetMatch::start(j, &mut prog));
            // The chosen boot mode is for a single machine only.
            mslug_game::boot::set(Default::default());
            if let (Some(m), Some(p)) = (&mut netm, &cli.net_pick) {
                m.choose(u8::from(p.eq_ignore_ascii_case("tarma")), true);
            }
            // Both start with the machine just turned on, always with sound:
            // without it the sound CPU does not run the same and the game would
            // differ from the other one's.
            sys = load(&rom_path, &bios_path, true)?;
            if let Some(r) = netm.as_ref().and_then(|m| m.settings.region) {
                sys.bus.set_bios_region(r);
            }
            prog.halted_at = None;
            halt_shown = false;
            paused = false;
            frame = 0;
            ring.lock().unwrap().clear();
            launcher.net_started();
        }
        if let Some(msg) = net_end.take() {
            if let Some(m) = netm.take() {
                let saved = if msg.is_some() { m.restore() } else { m.leave() };
                prog = saved.prog;
                // Bridge modes of this launch (the port changed them).
                if cli.only_manual {
                    mslug_bridge::system::set_mode(true, !cli.no_bios_code);
                    mslug_bridge::system::set_keep_going(cli.keep_going);
                } else {
                    mslug_bridge::system::set_mode(false, true);
                    mslug_bridge::system::set_keep_going(false);
                }
                prog.set_cpu_speed(if prefs.fluid { FLUID_CPU } else { 1 });
                sys = load(&rom_path, &bios_path, !cli.mute)?;
                prog.halted_at = None;
                halt_shown = false;
                frame = 0;
                ring.lock().unwrap().clear();
                switched_on!();
                let parts: Vec<String> = msg.into_iter().chain(end_net_take!()).collect();
                launcher.net_ended((!parts.is_empty()).then(|| parts.join(" ")));
                eprintln!("network: end of the game; the user's own settings are back");
            }
        }

        // Online the game never stops (the other one keeps playing): with
        // menus, the local pad is released.
        if let Some(m) = &mut netm {
            let pad = if menu.open || launcher.open || !focused {
                mslug_core::Pad::default()
            } else {
                cfg.apply(&mut sys, &events.keyboard_state(), &pads, focused, false);
                mslug_core::Pad::from_p1(Inputs::read(&sys))
            };
            let vol = if prefs.muted { 0 } else { i32::from(prefs.volume) };
            // The start goes fast and without sound.
            let quiet = m.phase() != net::Phase::Play;
            let net_region = m.settings.region;
            let mut step = |i: mslug_core::FrameInputs| {
                i.to_inputs(false).write(&mut sys);
                if let Some(t) = &mut net_take {
                    t.frame(frame, &sys, &prog, net_region);
                }
                prog.run_frame(&mut sys);
                frame += 1;
                fps_n += 1;
                if quiet {
                    sys.audio_buffer.clear();
                } else if !sys.audio_buffer.is_empty() {
                    let mut q = ring.lock().unwrap();
                    if q.len() > 1 << 15 {
                        q.clear();
                    }
                    q.extend(sys.audio_buffer.drain(..).map(|v| (i32::from(v) * vol / 100) as i16));
                }
                mslug_core::state_hash(&sys)
            };
            let mut st = m.tick(pad, &mut step);
            // If the other one's input is missing it is checked often, so as
            // not to lose a whole refresh for a message that comes slightly
            // late.
            let until = Instant::now() + frame_time * 3 / 4;
            while matches!(st, net::Status::Playing) && m.waiting() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(1));
                st = m.tick(pad, &mut step);
            }
            if let net::Status::Ended(msg) = st {
                net_end = Some(Some(msg));
            }
            if let (Some(pc), false) = (prog.halted_at, halt_shown) {
                halt_shown = true;
                eprintln!("{}", mslug_bridge::halt_report(pc, frame, &sys.m68k));
            }
        }

        // With the start screen the machine stays off (it does not start until
        // `PLAY`); in pause, with menus or without a ROM, nothing advances
        // (online it advances above).
        let stopped = solo::ON && prog.halted_at.is_some();
        let frozen = !rom_ok || (paused && !dbg.stepping()) || menu.open || launcher.open || netm.is_some() || stopped;
        if !menu.open && !launcher.open && netm.is_none() {
            cfg.apply(&mut sys, &events.keyboard_state(), &pads, focused, mslug_game::tweaks::get().swap_players);
        }
        if cli.auto_coin > 0 {
            let c = cli.auto_coin;
            if frame == c { set(&mut sys.bus.coin_inputs, 0x01, true); }
            if frame == c + 8 { set(&mut sys.bus.coin_inputs, 0x01, false); }
            if frame >= c + 100 { set(&mut sys.bus.start_select, 0x01, (frame - c - 100) % 300 < 4); }
        }
        // With --speed several frames are emulated per window refresh while the
        // recording lasts (with 0, no limit: as many as fit in a refresh).
        let fast = replay.is_some() && cli.speed != 1;
        let due = if frozen { 0 } else { dbg.due() };
        let budget = Instant::now() + frame_time * 3 / 4;
        let emu_t0 = Instant::now();
        let mut step = 0u32;
        loop {
            let more = if frozen {
                false
            } else if !fast {
                step < due
            } else if step == 0 {
                true
            } else if cli.speed == 0 {
                Instant::now() < budget
            } else {
                step < cli.speed
            };
            if !more {
                break;
            }
            step += 1;
            if let Some(r) = &mut replay {
                if !r.apply(&mut sys, frame) {
                    if cli.exit_at_end {
                        eprintln!("end of the recording (frame {frame}): the game is closed");
                        break 'main;
                    }
                    eprintln!("end of the recording (frame {frame}): the pads go back to the player");
                    replay = None;
                    replaying = false;
                } else {
                    mslug_bridge::force::from_replay(r, frame);
                }
            }
            if let Some(r) = &mut recorder {
                r.frame(frame, Inputs::read(&sys))?;
            }
            prog.run_frame(&mut sys);
            frame += 1;
            fps_n += 1;
            if let (Some(pc), false) = (prog.halted_at, halt_shown) {
                halt_shown = true;
                let report = mslug_bridge::halt_report(pc, frame, &sys.m68k);
                eprintln!("{report}");
                // Stopped halfway through a frame: the video advances one more
                // frame (CPU frozen) so that the capture shows what has been
                // written.
                prog.run_frame(&mut sys);
                // Capture of the stop (also in the interactive window).
                std::fs::create_dir_all(&cli.shots)?;
                let fr = sys.render_frame_pixels();
                let png = neogeo_hw::video::frame_to_png(&fr, SCREEN_W, SCREEN_H);
                let shot = cli.shots.join(format!("halt-{frame:06}.png"));
                std::fs::write(&shot, &png)?;
                eprintln!("  capture of the stop: {}", shot.display());
                if let (true, Some(r), Some(p)) = (solo::ON, &mut recorder, &cli.record) {
                    r.mark_end()?;
                    solo::save_halt(p, &report, &png)?;
                }
                if cli.frames > 0 {
                    // Without an interactive window (tests): the end.
                    break 'main;
                }
            }
            if fast || dbg.silent() {
                sys.audio_buffer.clear();
            }
            if !sys.audio_buffer.is_empty() {
                let mut q = ring.lock().unwrap();
                // If the queue grows (turbo / window stopped) the old part is
                // discarded.
                if q.len() > 1 << 15 {
                    q.clear();
                }
                // Volume of the settings (0..100; silence if muted).
                let vol = if prefs.muted { 0 } else { i32::from(prefs.volume) };
                if vol == 100 {
                    q.extend(sys.audio_buffer.drain(..));
                } else {
                    q.extend(sys.audio_buffer.drain(..).map(|v| (i32::from(v) * vol / 100) as i16));
                }
            }
        }

        let emu_us = emu_t0.elapsed().as_micros();
        // Every now and then, in case the program closes badly.
        if !frozen && ticks.is_multiple_of(300) {
            save_scores!();
        }

        let mode = if cli.keep_going {
            "Rust port"
        } else if cli.only_manual {
            "Rust port only"
        } else {
            "original ROM"
        };
        // Without a ROM there is no picture (the machine has no cartridge).
        let fr = if rom_ok { sys.render_frame_pixels() } else { Vec::new() };
        canvas.set_draw_color(sdl2::pixels::Color::RGB(0, 0, 0));
        canvas.clear();
        let (ow, oh) = canvas.output_size().map_err(anyhow::Error::msg)?;
        ui.set_scale(ow as f32 / canvas.window().size().0.max(1) as f32);
        let aspect = if prefs.original_aspect { mslug_core::post::PIXEL_ASPECT } else { 1.0 };
        let game = game_rect(ow, oh, vw, vh, aspect);
        // Online game not yet visible: choosing a soldier or starting.
        let picking = netm.as_ref().is_some_and(|m| m.phase() != net::Phase::Play);
        if launcher.open {
            if launcher.in_game && rom_ok && !picking {
                // In pause, the game stopped and blurred.
                launcher::backdrop(&fr, SCREEN_W, crop as usize, &mut back_buf);
                back_tex
                    .update(None, back_buf.as_flattened(), launcher::BACK_W * 4)
                    .map_err(anyhow::Error::msg)?;
                let r = launcher::cover(launcher::BACK_W as u32, launcher::BACK_H as u32, ow, oh);
                canvas.copy(&back_tex, None, r).map_err(anyhow::Error::msg)?;
            } else if let Some((t, bw, bh)) = &bg_tex {
                canvas.copy(t, None, launcher::cover_right(*bw, *bh, ow, oh)).map_err(anyhow::Error::msg)?;
            }
            let state = state!();
            let file = |st: FileState, path, bytes| match st {
                FileState::Ok => launcher::Rom::Ready { path, bytes },
                FileState::Missing => launcher::Rom::Missing(path),
                FileState::Failed => launcher::Rom::Failed(path),
            };
            preview.poll(&clip_path);
            let shot = match &mut preview {
                preview::Preview::NoRom => launcher::Shot::NoRom,
                preview::Preview::Recording(..) => launcher::Shot::Recording,
                preview::Preview::Failed => launcher::Shot::Failed,
                preview::Preview::Ready(p) => launcher::Shot::Frame(p.frame()),
            };
            let info = launcher::Info {
                rom: file(rom_state, &rom_path, rom_bytes),
                bios: file(bios_state, &bios_path, bios_bytes),
                pads: pads.iter().map(|p| p.name()).collect(),
                original: !cli.only_manual,
                preview: shot,
                scores: &high,
            };
            launcher.draw(&mut canvas, &mut ui, ow, oh, &state, rom_ok, &info);
        } else if let (true, Some(m)) = (picking, &mut netm) {
            if let Some((t, bw, bh)) = &bg_tex {
                canvas.copy(t, None, launcher::cover(*bw, *bh, ow, oh)).map_err(anyhow::Error::msg)?;
            }
            canvas.set_blend_mode(sdl2::render::BlendMode::Blend);
            m.draw_pick(&mut canvas, &mut ui, ow, oh, &sys, prefs.skin);
        } else if rom_ok {
            // Frame around the game, if there are bars left.
            let area = bezel::Area { x: game.x().max(0) as usize, y: game.y().max(0) as usize, w: game.width() as usize, h: game.height() as usize };
            if prefs.bezel == Bezel::Ambient && bezel::has_bands(ow as usize, oh as usize, area) {
                launcher::backdrop(&fr, SCREEN_W, crop as usize, &mut back_buf);
                back_tex
                    .update(None, back_buf.as_flattened(), launcher::BACK_W * 4)
                    .map_err(anyhow::Error::msg)?;
                let r = launcher::cover(launcher::BACK_W as u32, launcher::BACK_H as u32, ow, oh);
                back_tex.set_color_mod(120, 120, 120);
                canvas.copy(&back_tex, None, r).map_err(anyhow::Error::msg)?;
                back_tex.set_color_mod(255, 255, 255);
            } else {
                let key = (prefs.bezel, prefs.skin, ow, oh, game);
                if bezel_tex.as_ref().is_none_or(|(k, _)| *k != key) {
                    let img = bezel::render(prefs.bezel, prefs.skin, Some(&sys), ow as usize, oh as usize, area);
                    let t = match img {
                        Some(px) => {
                            let mut t = tc.create_texture_static(PixelFormatEnum::ABGR8888, ow, oh).map_err(anyhow::Error::msg)?;
                            t.update(None, &px, ow as usize * 4).map_err(anyhow::Error::msg)?;
                            t.set_blend_mode(sdl2::render::BlendMode::Blend);
                            Some(t)
                        }
                        None => None,
                    };
                    bezel_tex = Some((key, t));
                }
                if let Some((_, Some(t))) = &bezel_tex {
                    canvas.copy(t, None, None).map_err(anyhow::Error::msg)?;
                }
            }
            tex.with_lock(None, |buf: &mut [u8], pitch: usize| {
                for y in 0..SCREEN_H {
                    for x in 0..SCREEN_W {
                        let px = fr[y * SCREEN_W + x];
                        let o = y * pitch + x * 4;
                        buf[o..o + 4].copy_from_slice(&px.to_be_bytes());
                    }
                }
            })
            .map_err(anyhow::Error::msg)?;
            if !prefs.filter.computes() {
                // Smoothing is done by the GPU on enlarging the texture.
                let smooth = prefs.filter == mslug_core::post::Preset::Smooth;
                tex.set_scale_mode(if smooth { sdl2::render::ScaleMode::Linear } else { sdl2::render::ScaleMode::Nearest });
                post = None;
                filtered = None;
                canvas.copy(&tex, Some(src), game).map_err(anyhow::Error::msg)?;
            } else if let Some(g) = &mut gpu {
                filtered = Some(post_size(game));
                let from = gpu::Source { px: &fr, stride: SCREEN_W, x0: crop as usize, w: vw as usize, h: vh as usize };
                g.draw(&canvas, from, prefs.filter, prefs.quality, game, oh);
            } else {
                let (pw, ph) = post_size(game);
                filtered = Some((pw, ph));
                let stale = post.as_ref().is_none_or(|(p, _)| p.preset() != prefs.filter || p.quality() != prefs.quality || p.out_size() != (pw as usize, ph as usize));
                if stale {
                    post = None;
                    if let Some(p) = mslug_core::post::Post::with_quality(prefs.filter, prefs.quality, vw as usize, vh as usize, pw as usize, ph as usize) {
                        // If it must be enlarged (more than POST_MAX_H), better
                        // smooth.
                        sdl2::hint::set("SDL_RENDER_SCALE_QUALITY", if ph < game.height() { "1" } else { "0" });
                        let t = tc.create_texture_streaming(PixelFormatEnum::ARGB8888, pw, ph).map_err(anyhow::Error::msg)?;
                        sdl2::hint::set("SDL_RENDER_SCALE_QUALITY", "0");
                        post = Some((p, t));
                    }
                }
                if let Some((p, t)) = post.as_mut() {
                    post_buf.resize((pw * ph) as usize, 0);
                    p.apply(&fr, SCREEN_W, crop as usize, &mut post_buf);
                    t.with_lock(None, |buf: &mut [u8], pitch: usize| {
                        for (y, row) in post_buf.chunks(pw as usize).enumerate() {
                            let line = &mut buf[y * pitch..][..pw as usize * 4];
                            for (o, px) in line.chunks_exact_mut(4).zip(row) {
                                o.copy_from_slice(&px.to_le_bytes());
                            }
                        }
                    })
                    .map_err(anyhow::Error::msg)?;
                    canvas.copy(t, None, game).map_err(anyhow::Error::msg)?;
                }
            }
            if paused && !menu.open {
                // Pause notice (P) at the top right.
                let label = tr("PAUSA", "PAUSED");
                let (lh, _) = ui.line();
                let tw = ui.width(label);
                let r = Rect::new(ow as i32 - tw - ui.px(40.0), ui.px(14.0), (tw + ui.px(24.0)) as u32, (lh + ui.px(10.0)) as u32);
                ui.round_rect(&mut canvas, r, ui.px(8.0), sdl2::pixels::Color::RGBA(20, 16, 10, 210));
                ui.text(&mut canvas, r.x() + ui.px(12.0), r.y() + ui.px(5.0), label, ui::theme::ACCENT);
            }
        }
        if mslug_bridge::force::refused() {
            forced = Some((tr("No se ha podido forzar: hace falta un jugador en una misión", "Could not force it: a player in a mission is needed").to_string(), frame + FORCED_SHOWN));
        }
        if debug::ON && dbg.opts.overlay && rom_ok && !launcher.open && !menu.open && netm.is_none() {
            let stats = debug::Stats {
                frame,
                fps: fps_last,
                emu_us,
                cpu_debt: prog.cpu_debt(),
                native: prog.native,
                unported: prog.unported.hits(),
                halted: prog.halted_at,
                paused,
                forced: forced.as_ref().filter(|f| frame < f.1).map(|f| f.0.clone()),
                take: take_path.as_deref().and_then(|p| match (&recorder, &replay) {
                    (Some(_), _) => Some(trf!("GRABANDO {}   {}", "RECORDING {}   {}", takes::name(p), takes::clock(frame))),
                    (_, Some(r)) => Some(trf!("REPRODUCIENDO {}   {} / {}", "PLAYING {}   {} / {}", takes::name(p), takes::clock(frame), takes::clock(r.frames))),
                    _ => None,
                }),
            };
            debug::draw_overlay(&mut canvas, &mut ui, game, &sys, &dbg.opts, &stats, &mut dbg.panel);
        }
        if let (Some(m), false) = (&netm, launcher.open || picking) {
            m.draw(&mut canvas, &mut ui, ow);
        }
        if menu.open {
            let area = if launcher.open { Rect::new(0, 0, ow, oh) } else { game };
            menu.draw(&mut canvas, &mut ui, area, &cfg, &pads);
        }
        if cli.window_shot_at.contains(&ticks) {
            let px = canvas.read_pixels(None, PixelFormatEnum::RGBA8888).map_err(anyhow::Error::msg)?;
            let rgba: Vec<u32> = px.as_chunks::<4>().0.iter().map(|&c| u32::from_le_bytes(c)).collect();
            std::fs::create_dir_all(&cli.shots)?;
            let f = cli.shots.join(format!("window-{ticks:06}.png"));
            std::fs::write(&f, neogeo_hw::video::frame_to_png(&rgba, ow as usize, oh as usize))?;
            eprintln!("window: {}", f.display());
        }
        canvas.present();

        if fps_t.elapsed() >= Duration::from_secs(1) {
            let fps = fps_n as f64 / fps_t.elapsed().as_secs_f64();
            fps_last = fps;
            let info = match prog.halted_at {
                Some(pc) => format!("manual port only | STOPPED at {} (frame {frame})",
                                    mslug_bridge::symbols::describe(pc)),
                None if cli.keep_going => {
                    let missing = mslug_bridge::unported(prog.unported.hits());
                    for (&pc, h) in &missing {
                        if unported_seen.insert(pc) {
                            eprintln!("not ported: ${pc:06X} {} (frame {})", mslug_bridge::symbols::describe(pc), h.frame);
                        }
                    }
                    let total = prog.native + missing.values().map(|h| h.ins).sum::<u64>();
                    let pct = if total == 0 { 100.0 } else { 100.0 * prog.native as f64 / total as f64 };
                    format!("{mode} | {fps:.1} fps | frame {frame} | not ported {} | port {pct:.2} %",
                            missing.len())
                }
                None => format!("{mode} | {fps:.1} fps | frame {frame}"),
            };
            // Without the notice, a stopped port would look like a frozen game.
            if cfg!(feature = "title-info") || prog.halted_at.is_some() {
                let _ = canvas.window_mut().set_title(&format!("{TITLE} - {info}"));
            }
            fps_n = 0;
            fps_t = Instant::now();
        }
        if rom_ok && cli.shot_at.contains(&frame) {
            std::fs::create_dir_all(&cli.shots)?;
            let png = neogeo_hw::video::frame_to_png(&fr, SCREEN_W, SCREEN_H);
            std::fs::write(cli.shots.join(format!("shot-{frame:06}.png")), png)?;
            if let Some(size) = filtered {
                let from = gpu::Source { px: &fr, stride: SCREEN_W, x0: crop as usize, w: vw as usize, h: vh as usize };
                save_post_shot(from, &prefs, size, &cli.shots, frame)?;
            }
        }
        if cli.frames > 0 && (frame >= cli.frames || (frame == 0 && ticks >= cli.frames)) {
            break;
        }
        if let Some(log) = &mut framelog {
            use std::io::Write;
            let q = ring.lock().unwrap().len();
            let fc = sys.bus.work_ram[0x6F28];
            writeln!(log, "{frame} {fc} {} {emu_us} {q}", framelog_t0.elapsed().as_micros())?;
        }
        if !turbo && !(fast && cli.speed == 0) {
            let now = Instant::now();
            if now < deadline {
                std::thread::sleep(deadline - now);
                deadline += frame_time;
            } else {
                deadline = now + frame_time;
            }
        }
    }
    save_scores!();
    end_net_take!();
    // Window size for the next time.
    if !fullscreen {
        prefs.window = Some(canvas.window().size());
    }
    prefs.store(&prefs_path);
    if let (Some(r), Some(p)) = (recorder, &take_path) {
        let n = r.finish()?;
        eprintln!("recording saved in {} ({n} frames)", p.display());
    }
    eprint!("{}", mslug_bridge::cycles::report(40));
    eprint!("{}", mslug_bridge::compare::report());
    if report {
        eprint!("{}", mslug_bridge::keep_going_report(prog.unported.hits(), prog.native, cli.keep_top));
    }
    if let Some(exe) = reopen {
        update::restart(&exe);
    }
    Ok(())
}

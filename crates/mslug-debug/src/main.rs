//! `mslug-debug` — debugger of the Metal Slug port.
//!
//! The game in the centre and, around it, what it holds inside: tasks and
//! objects, the data of the chosen one, memory and palettes. It can be paused,
//! stepped frame by frame in both directions, run at another speed, hide
//! layers, force things and set stops.
//!
//! The port plays (with the ROM as a fallback) or, if chosen, the
//! original ROM instruction by instruction; it saves neither high scores nor
//! settings.

mod app;
mod channels;
mod code;
mod disasm;
mod machine;
mod memory;
mod objects;
mod sound;
mod sprites;
mod stops;

use anyhow::Result;
use clap::Parser;
use eframe::egui;
use mslug_game::boot::Boot;
use neogeo_hw::replay::Replay;
use std::path::PathBuf;

#[derive(Parser)]
#[command(about = "Debugger of the Metal Slug port")]
pub struct Cli {
    #[arg(long, default_value = "internal/mslug.zip")]
    rom: PathBuf,
    #[arg(long, default_value = "internal/bios.zip")]
    bios: PathBuf,
    /// Recording replayed at the start.
    #[arg(long)]
    replay: Option<PathBuf>,
    /// Where it boots: game, test, soundtest, scenes or mission2 to mission6.
    #[arg(long, default_value = "game")]
    boot: String,
    #[arg(long)]
    mute: bool,
    /// Advances without waiting up to this frame and stops there.
    #[arg(long)]
    goto: Option<u32>,
    /// Tests: saves the window in this PNG after a few refreshes (or after the
    /// last of `--press`) and exits.
    #[arg(long)]
    shot: Option<PathBuf>,
    /// Tests: keys and clicks, `REFRESH:KEY` or `REFRESH:@X/Y`, separated by
    /// commas.
    #[arg(long, value_delimiter = ',', value_parser = parse_press)]
    press: Vec<(u32, Press)>,
}

#[derive(Clone, Copy, Debug)]
pub enum Press {
    Key(egui::Key),
    Click(f32, f32),
}

fn parse_press(s: &str) -> Result<(u32, Press), String> {
    let bad = || format!("{s}: expected REFRESH:KEY or REFRESH:@X/Y");
    let (n, what) = s.split_once(':').ok_or_else(bad)?;
    let p = match what.strip_prefix('@') {
        Some(at) => {
            let (x, y) = at.split_once('/').ok_or_else(bad)?;
            Press::Click(x.parse().map_err(|_| bad())?, y.parse().map_err(|_| bad())?)
        }
        None => Press::Key(egui::Key::from_name(what).ok_or_else(bad)?),
    };
    Ok((n.parse().map_err(|_| bad())?, p))
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let boot = Boot::from_name(&cli.boot).ok_or_else(|| anyhow::anyhow!("unknown boot mode: {}", cli.boot))?;
    let replay = cli.replay.as_deref().map(Replay::load).transpose().map_err(anyhow::Error::msg)?;
    let machine = machine::Machine::new(&cli.rom, &cli.bios, boot, replay)?;
    let sound = if cli.mute { None } else { sound::Sound::open().inspect_err(|e| eprintln!("no sound: {e}")).ok() };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Metal Slug - debugger").with_inner_size([1440.0, 860.0]).with_maximized(cli.shot.is_none()),
        ..Default::default()
    };
    eframe::run_native("mslug-debug", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, machine, sound, boot, cli.goto, cli.shot, cli.press)))))
        .map_err(|e| anyhow::anyhow!("{e}"))
}

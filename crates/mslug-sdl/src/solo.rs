//! "Port only" executable: `mslug-sdl` built without the `completo` feature
//! (`tools/port/solo.sh`). It does not carry the 68000 interpreter: only the
//! hand-written port.
//!
//! It always records the inputs, in a new file. If the game reaches an unported
//! routine it stops there and leaves, next to the recording, a report (which
//! routine, on which frame and how to repeat it) and a capture. The normal
//! `mslug-sdl` replays that recording and goes past that point.

use crate::Cli;
use anyhow::{Context, Result};
use mslug_core::takes::{create, next_file};
use std::path::Path;

/// Is this the "port only" executable?
pub const ON: bool = !mslug_code::HAS_GAME;

/// Folder of the automatic recordings.
const DIR: &str = "records/solo";

/// Adjusts the options: only the port and always recording in a new file.
pub fn prepare(cli: &mut Cli) -> Result<()> {
    let missing = [
        ("--original", cli.original),
        ("--manual", cli.manual),
        ("--keep-going", cli.keep_going),
        ("--make-preview", cli.make_preview.is_some()),
        ("--net-host", cli.net_host),
        ("--net-join", cli.net_join.is_some()),
        ("--net-browse", cli.net_browse),
    ];
    if let Some((name, _)) = missing.iter().find(|(_, on)| *on) {
        anyhow::bail!("{name}: not in the \"port only\" executable; use the normal mslug-sdl");
    }
    cli.only_manual = true;
    cli.no_bios_code = true;
    cli.record = Some(match cli.record.take() {
        Some(p) => {
            create(&p).with_context(|| format!("{}: the recording must be a new file", p.display()))?;
            p
        }
        None => next_file(Path::new(DIR), "partida")?,
    });
    Ok(())
}

/// Saves the report and the capture of the stop next to the recording.
pub fn save_halt(record: &Path, report: &str, png: &[u8]) -> Result<()> {
    let tweaks = mslug_game::tweaks::get();
    let text = format!(
        "{report}\n\nTo repeat it (the normal mslug-sdl goes on past the stop):\n  \
         mslug-sdl --keep-going --replay {}\n\n\
         Cheats of the game (they must be the same when repeating it):\n  {tweaks:?}\n",
        record.display()
    );
    let (txt, shot) = (record.with_extension("parada.txt"), record.with_extension("parada.png"));
    std::fs::write(&txt, text).with_context(|| format!("saving {}", txt.display()))?;
    std::fs::write(&shot, png).with_context(|| format!("saving {}", shot.display()))?;
    eprintln!("  report and capture: {} and {}", txt.display(), shot.display());
    Ok(())
}

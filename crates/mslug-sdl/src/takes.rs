//! Recording and replaying games from the `DEBUG` tab ([`crate::debug`]).
//!
//! The recordings are the same as those of `--record` and `--replay`
//! ([`neogeo_hw::replay`]). They go in `records/` if it exists in the folder
//! the program starts from and, otherwise, in `records/` next to `input.cfg`;
//! always in a new file. Both start with the machine just turned on and nothing
//! saved, so that the game repeats exactly.

use anyhow::Result;
use mslug_core::debug::boot_label;
use mslug_core::lang::tr;
use mslug_core::takes::next_file;
pub use mslug_core::takes::{clock, name, start_of, write_start, Take};
use mslug_core::trf;
use neogeo_hw::replay::Replay;
use std::path::{Path, PathBuf};

/// Commands of the tab.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    /// Choose the next (1) or the previous (-1) recording.
    Pick(i32),
    /// Replay the chosen one.
    Play,
    /// Start a new game, recording it.
    Record,
    /// Stop recording or replaying; the game goes on.
    Stop,
}

/// What the tab shows.
#[derive(Clone, Default)]
pub struct View {
    /// Chosen recording and its data (empty = there is none).
    pub name: String,
    pub info: String,
    /// Recording or replaying.
    pub busy: bool,
    /// What became of the last recording.
    pub last: String,
}

pub struct Takes {
    dir: PathBuf,
    /// From newest to oldest.
    files: Vec<PathBuf>,
    cur: usize,
    view: View,
}

impl Takes {
    /// `cfg` = controls file (the fallback folder goes next to it).
    pub fn new(cfg: &Path) -> Self {
        let here = PathBuf::from("records");
        let dir = if here.is_dir() { here } else { cfg.with_file_name("records") };
        let mut t = Takes { dir, files: Vec::new(), cur: 0, view: View::default() };
        t.scan();
        t
    }

    /// Reads the folder again and chooses the newest one.
    fn scan(&mut self) {
        let mut v: Vec<_> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "txt") && !p.to_string_lossy().ends_with(".parada.txt"))
            .map(|p| (std::fs::metadata(&p).and_then(|m| m.modified()).ok(), p))
            .collect();
        v.sort_by(|a, b| b.cmp(a));
        self.files = v.into_iter().map(|(_, p)| p).collect();
        self.cur = 0;
        self.describe();
    }

    fn describe(&mut self) {
        let (name, info) = match self.files.get(self.cur) {
            Some(p) => (name(p), Replay::load(p).map_or_else(|e| e, |r| describe(&r))),
            None => Default::default(),
        };
        (self.view.name, self.view.info) = (name, info);
    }

    pub fn pick(&mut self, d: i32) {
        if !self.files.is_empty() {
            self.cur = (self.cur as i32 + d).rem_euclid(self.files.len() as i32) as usize;
            self.describe();
        }
    }

    /// Loads the chosen one.
    pub fn load(&self) -> Option<(PathBuf, Result<Replay, String>)> {
        self.files.get(self.cur).map(|p| (p.clone(), Replay::load(p)))
    }

    /// Reserves a new file.
    pub fn new_file(&self) -> Result<PathBuf> {
        next_file(&self.dir, "partida")
    }

    /// Reserves a new file for an online game.
    pub fn new_net_file(&self) -> Result<PathBuf> {
        next_file(&self.dir, "red")
    }

    /// Finished recording: it becomes the chosen one.
    pub fn saved(&mut self, p: &Path, frames: u32) {
        self.scan();
        self.view.last = trf!("Última grabación: {} ({}).", "Last recording: {} ({}).", p.display(), clock(frames));
    }

    pub fn failed(&mut self, e: String) {
        eprintln!("{e}");
        self.view.last = e;
    }

    pub fn view(&self, busy: bool) -> View {
        View { busy, ..self.view.clone() }
    }
}

fn describe(r: &Replay) -> String {
    let mut s = trf!("Dura {} ({} frames).", "{} long ({} frames).", clock(r.frames), r.frames);
    s += "\n";
    s += if r.cpu > 1 { tr("Velocidad fluida.", "Smooth speed.") } else { tr("Velocidad precisa.", "Accurate speed.") };
    if let Some(n) = r.region {
        s += &trf!(" Región: {}.", " Region: {}.", [tr("Japón", "Japan"), tr("EE. UU.", "USA"), tr("Europa", "Europe")][usize::from(n.min(2))]);
    }
    s += "\n";
    match start_of(r) {
        Some((b, _)) => {
            s += &trf!("Arranca en: {}.", "Starts in: {}.", boot_label(b));
            if let Some(t) = r.tweaks.as_deref().filter(|t| !t.is_empty()) {
                s += &trf!("\nTrucos: {t}.", "\nCheats: {t}.");
            }
        }
        None => s += tr("Es antigua y no dice en qué modo arranca ni qué trucos llevaba: se usan los que tengas puestos ahora.", "It is an old one and does not say the start mode or the cheats: the ones you have set now are used."),
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use mslug_game::boot::Boot;
    use mslug_game::tweaks::Tweaks;
    use neogeo_hw::replay::Recorder;

    #[test]
    fn record_then_list() {
        let dir = std::env::temp_dir().join(format!("mslug-takes-{}", std::process::id()));
        let mut t = Takes::new(&dir.join("input.cfg"));
        t.dir = dir.join("records");
        assert!(t.view(false).name.is_empty() || t.files.iter().all(|p| p.exists()));
        let p = t.new_file().unwrap();
        let tw = Tweaks { infinite_ammo: true, ..Tweaks::default() };
        let mut r = Recorder::create(&p, 2, false, None, true).unwrap();
        write_start(&mut r, Boot::Scenes, &tw).unwrap();
        let n = r.finish().unwrap();
        t.saved(&p, n);
        assert_eq!(t.files, [p.clone()]);
        assert_eq!(start_of(&t.load().unwrap().1.unwrap()), Some((Boot::Scenes, tw)));
        // The same room over another path: the first address stays.
        assert_ne!(t.new_file().unwrap(), p);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

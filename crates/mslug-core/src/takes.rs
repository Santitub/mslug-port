//! Recording games from any frontend: where the files go, what is noted at the
//! start and the recording in progress ([`Take`]). The format is that of
//! [`neogeo_hw::replay`]; they are replayed with
//! `mslug-sdl --only-manual --keep-going --replay FILE` (or from its `DEBUG`
//! tab).

use anyhow::{Context, Result};
use mslug_code::Program;
use mslug_game::boot::{self, Boot};
use mslug_game::tweaks::{self, Tweaks};
use neogeo_hw::replay::{Inputs, Recorder, Replay};
use neogeo_hw::System;
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};

/// Creates the empty file; fails if it already exists.
pub fn create(p: &Path) -> std::io::Result<()> {
    if let Some(d) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(d)?;
    }
    OpenOptions::new().write(true).create_new(true).open(p).map(drop)
}

/// Reserves the first free `BASE-NNNN.txt` of `dir`.
pub fn next_file(dir: &Path, base: &str) -> Result<PathBuf> {
    for n in 1..10_000 {
        let p = dir.join(format!("{base}-{n:04}.txt"));
        match create(&p) {
            Ok(()) => return Ok(p),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e).with_context(|| format!("creating {}", p.display())),
        }
    }
    anyhow::bail!("{}: no free numbers left", dir.display())
}

/// Name without the extension.
pub fn name(p: &Path) -> String {
    p.file_stem().map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// Duration in minutes and seconds.
pub fn clock(frames: u32) -> String {
    let s = (f64::from(frames) / crate::FPS) as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Notes in the recording how the game starts.
pub fn write_start(r: &mut Recorder, boot: Boot, t: &Tweaks) -> std::io::Result<()> {
    r.start_info(boot.name(), &t.to_line())
}

/// How the recorded game started; `None` if it predates that note.
pub fn start_of(r: &Replay) -> Option<(Boot, Tweaks)> {
    let b = Boot::from_name(r.boot.as_deref()?)?;
    Some((b, Tweaks::from_line(r.tweaks.as_deref().unwrap_or("")).unwrap_or_default()))
}

/// A game recorded from power-on. The file is started on the first frame: until
/// then the speed, the region and the cheats (online, the characters) may
/// change. If something fails it is reported and recording stops, but the game
/// goes on.
pub struct Take {
    path: PathBuf,
    rec: Option<Recorder>,
    error: Option<String>,
}

impl Take {
    /// `path` is a file reserved with [`next_file`].
    pub fn new(path: PathBuf) -> Take {
        Take { path, rec: None, error: None }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn run(&mut self, f: impl FnOnce(&mut Self) -> std::io::Result<()>) {
        if self.error.is_none() {
            if let Err(e) = f(self) {
                eprintln!("cannot record in {}: {e}", self.path.display());
                self.error = Some(e.to_string());
            }
        }
    }

    /// Notes the inputs in the machine, right before running `frame` (0 is the
    /// power-on one). `region`: chosen country.
    pub fn frame(&mut self, frame: u32, sys: &System, prog: &Program, region: Option<u8>) {
        self.run(|t| {
            if t.rec.is_none() {
                let mut r = Recorder::create(&t.path, prog.cpu_speed(), sys.bus.memcard_protected, region, prog.is_live())?;
                write_start(&mut r, boot::get(), &tweaks::get())?;
                t.rec = Some(r);
            }
            t.rec.as_mut().map_or(Ok(()), |r| r.frame(frame, Inputs::read(sys)))
        });
    }

    /// Notes something forced right before `frame`.
    pub fn force(&mut self, frame: u32, line: &str) {
        self.run(|t| t.rec.as_mut().map_or(Ok(()), |r| r.force(frame, line)));
    }

    /// Closes the recording: the file and its frames, or what failed. Without
    /// any frame no file is left (`None`).
    pub fn finish(mut self) -> Option<Result<(PathBuf, u32), String>> {
        let done = self.rec.take().map(Recorder::finish);
        if let Some(e) = self.error.take() {
            return Some(Err(e));
        }
        match done {
            Some(r) => Some(r.map(|n| (self.path.clone(), n)).map_err(|e| e.to_string())),
            None => {
                // It is the empty file reserved by `next_file`.
                if std::fs::metadata(&self.path).is_ok_and(|m| m.len() == 0) {
                    let _ = std::fs::remove_file(&self.path);
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_overwrites() {
        let dir = std::env::temp_dir().join(format!("mslug-takes-core-{}", std::process::id()));
        let a = next_file(&dir, "partida").unwrap();
        std::fs::write(&a, "algo").unwrap();
        let b = next_file(&dir, "partida").unwrap();
        assert_ne!(a, b);
        assert!(create(&a).is_err());
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "algo");
        // Without frames, the reserved file is not left; one with something in
        // it is.
        assert!(Take::new(b.clone()).finish().is_none() && !b.exists());
        assert!(Take::new(a.clone()).finish().is_none() && a.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}

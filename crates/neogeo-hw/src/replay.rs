//! Recording and replaying of the Neo Geo inputs, frame by frame.
//!
//! The four input registers are saved as the game reads them (active-low):
//! stick and buttons of P1 and P2, START/SELECT and coins / service. This way
//! only what reaches the game through the configured controls goes in, and the
//! same recording works in the SDL window and in the windowless tools
//! (`mslug play` / `verify-system`).
//!
//! Text format, one line for each frame on which something changes:
//!
//! ```text
//! # mslug: recorded inputs (frame p1 p2 start_select coin, active-low hex)
//! cpu 2
//! 0 FF FF 0F 07
//! 412 F7 FF 0F 07
//! end 9310
//! ```
//!
//! `end N` marks the number of frames recorded (the last state holds until
//! then). `cpu N` (optional, 1 if missing) is the CPU speed it was recorded
//! with (`Program::set_cpu_speed`): the game only repeats the same with that
//! one. `card 1` (optional) says that it was recorded with the memory card
//! unprotected, empty at the start; without that line (old recordings) the card
//! is write-protected. `region N` (optional) is the country chosen for the BIOS
//! (0 Japan, 1 USA, 2 Europe) if it was not its own. `boot MODE` and
//! `tweaks ...` (optional) are the boot mode and the port's cheats it started
//! with (`mslug_game::boot` and `mslug_game::tweaks`); without `boot`, they are
//! unknown. `vblank 1` (optional) says that the vblank interrupt came in on
//! time, also halfway through a ported routine; without that line (old
//! recordings) it waited for it to end, and they only repeat the same that way
//! (`Program::set_live`). `force FRAME ...` is something forced before that
//! frame from the `DEBUG` tab (`mslug_bridge::force`).

use crate::System;
use std::io::Write;
use std::path::Path;

/// State of the four input registers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Inputs {
    pub p1: u8,
    pub p2: u8,
    pub start_select: u8,
    pub coin: u8,
}

impl Inputs {
    /// Reads the registers of the system.
    pub fn read(sys: &System) -> Self {
        let b = &sys.bus;
        Inputs { p1: b.p1_input, p2: b.p2_input, start_select: b.start_select, coin: b.coin_inputs }
    }

    /// Writes the registers of the system.
    pub fn write(self, sys: &mut System) {
        let b = &mut sys.bus;
        b.p1_input = self.p1;
        b.p2_input = self.p2;
        b.start_select = self.start_select;
        b.coin_inputs = self.coin;
    }
}

/// Records the inputs to a file, writing only the changes.
pub struct Recorder {
    out: std::io::BufWriter<std::fs::File>,
    last: Option<Inputs>,
    frames: u32,
    finished: bool,
}

impl Recorder {
    /// Starts a recording made with the CPU at speed `cpu` (1 = the machine's),
    /// with the memory card protected or not, the BIOS country if it was
    /// changed, and whether the vblank comes in on time.
    pub fn create(path: &Path, cpu: u32, card_protected: bool, region: Option<u8>, live: bool) -> std::io::Result<Self> {
        if let Some(d) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(d)?;
        }
        let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
        writeln!(out, "# mslug: recorded inputs (frame p1 p2 start_select coin, active-low hex)")?;
        if cpu != 1 {
            writeln!(out, "cpu {cpu}")?;
        }
        if !card_protected {
            writeln!(out, "card 1")?;
        }
        if let Some(r) = region {
            writeln!(out, "region {r}")?;
        }
        if live {
            writeln!(out, "vblank 1")?;
        }
        Ok(Recorder { out, last: None, frames: 0, finished: false })
    }

    /// Notes the boot mode and the cheats, before the first frame.
    pub fn start_info(&mut self, boot: &str, tweaks: &str) -> std::io::Result<()> {
        writeln!(self.out, "boot {boot}")?;
        if !tweaks.is_empty() {
            writeln!(self.out, "tweaks {tweaks}")?;
        }
        Ok(())
    }

    /// Notes the inputs with which frame `frame` is about to run.
    pub fn frame(&mut self, frame: u32, i: Inputs) -> std::io::Result<()> {
        if self.last != Some(i) {
            writeln!(self.out, "{frame} {:02X} {:02X} {:02X} {:02X}", i.p1, i.p2, i.start_select, i.coin)?;
            self.last = Some(i);
            self.out.flush()?;
        }
        self.frames = frame + 1;
        Ok(())
    }

    /// Notes something forced right before frame `frame`.
    pub fn force(&mut self, frame: u32, what: &str) -> std::io::Result<()> {
        writeln!(self.out, "force {frame} {what}")?;
        self.out.flush()
    }

    /// Closes the recording with the end mark. Returns the frames recorded.
    pub fn finish(mut self) -> std::io::Result<u32> {
        self.finished = true;
        self.mark_end()?;
        Ok(self.frames)
    }

    /// Writes the end mark now, without closing the recording (on reading, the
    /// last one counts), in case the program does not get to close properly.
    pub fn mark_end(&mut self) -> std::io::Result<()> {
        writeln!(self.out, "end {}", self.frames)?;
        self.out.flush()
    }
}

/// If the program fails mid-game, the recording is closed too.
impl Drop for Recorder {
    fn drop(&mut self) {
        if !self.finished {
            let _ = self.mark_end();
        }
    }
}

/// Loaded recording.
#[derive(Clone, Debug)]
pub struct Replay {
    /// (frame, inputs) in increasing order of frame.
    changes: Vec<(u32, Inputs)>,
    /// Frames grabados.
    pub frames: u32,
    /// CPU speed it was recorded with (1 = the machine's).
    pub cpu: u32,
    /// It was recorded with the memory card write-protected.
    pub card_protected: bool,
    /// Country chosen for the BIOS (`None` = its own).
    pub region: Option<u8>,
    /// The vblank came in on time (false in old ones).
    pub live: bool,
    /// Boot mode (`None` = recording from before it was noted) and cheats.
    pub boot: Option<String>,
    pub tweaks: Option<String>,
    /// Things forced during the game: before which frame and what.
    pub forces: Vec<(u32, String)>,
    pos: usize,
}

impl Replay {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut changes: Vec<(u32, Inputs)> = Vec::new();
        let mut end = None;
        let mut cpu = 1;
        let mut card_protected = true;
        let mut region = None;
        let mut live = false;
        let (mut boot, mut tweaks) = (None, None);
        let mut forces = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let bad = || format!("{}:{}: invalid line: {line}", path.display(), n + 1);
            let f: Vec<&str> = line.split_whitespace().collect();
            if f[0] == "end" {
                end = Some(f.get(1).and_then(|v| v.parse().ok()).ok_or_else(bad)?);
                continue;
            }
            if f[0] == "cpu" {
                cpu = f.get(1).and_then(|v| v.parse().ok()).filter(|&n: &u32| (1..=8).contains(&n)).ok_or_else(bad)?;
                continue;
            }
            if f[0] == "card" {
                card_protected = match f.get(1) {
                    Some(&"0") => true,
                    Some(&"1") => false,
                    _ => return Err(bad()),
                };
                continue;
            }
            if f[0] == "region" {
                region = Some(f.get(1).and_then(|v| v.parse().ok()).filter(|&n: &u8| n <= 2).ok_or_else(bad)?);
                continue;
            }
            if f[0] == "vblank" {
                live = match f.get(1) {
                    Some(&"0") => false,
                    Some(&"1") => true,
                    _ => return Err(bad()),
                };
                continue;
            }
            if f[0] == "boot" {
                boot = Some(f.get(1).ok_or_else(bad)?.to_string());
                continue;
            }
            if f[0] == "tweaks" {
                tweaks = Some(f[1..].join(" "));
                continue;
            }
            if f[0] == "force" {
                let at = f.get(1).and_then(|v| v.parse().ok()).ok_or_else(bad)?;
                forces.push((at, f[2..].join(" ")));
                continue;
            }
            if f.len() != 5 {
                return Err(bad());
            }
            let frame: u32 = f[0].parse().map_err(|_| bad())?;
            let h = |s: &str| u8::from_str_radix(s, 16).map_err(|_| bad());
            let i = Inputs { p1: h(f[1])?, p2: h(f[2])?, start_select: h(f[3])?, coin: h(f[4])? };
            if changes.last().is_some_and(|(g, _)| *g >= frame) {
                return Err(format!("{}:{}: frames must be in increasing order", path.display(), n + 1));
            }
            changes.push((frame, i));
        }
        // Without `end` (recording cut short): up to the last change.
        let frames = end.unwrap_or_else(|| changes.last().map_or(0, |(f, _)| f + 1));
        Ok(Replay { changes, frames, cpu, card_protected, region, live, boot, tweaks, forces, pos: 0 })
    }

    /// Inputs of frame `frame` (`None` if the recording is over). The frames
    /// are requested in increasing order.
    pub fn inputs(&mut self, frame: u32) -> Option<Inputs> {
        if frame >= self.frames {
            return None;
        }
        while self.pos + 1 < self.changes.len() && self.changes[self.pos + 1].0 <= frame {
            self.pos += 1;
        }
        self.changes.get(self.pos).filter(|(f, _)| *f <= frame).map(|(_, i)| *i)
    }

    /// Applies the inputs of frame `frame` to the system. `false` if the
    /// recording is over (and then nothing is touched).
    pub fn apply(&mut self, sys: &mut System, frame: u32) -> bool {
        if frame >= self.frames {
            return false;
        }
        sys.bus.memcard_protected = self.card_protected;
        if let (0, Some(r)) = (frame, self.region) {
            sys.bus.set_bios_region(r);
        }
        if let Some(i) = self.inputs(frame) {
            i.write(sys);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let dir = std::env::temp_dir().join(format!("mslug-replay-{}", std::process::id()));
        let p = dir.join("r.txt");
        let a = Inputs { p1: 0xFF, p2: 0xFF, start_select: 0x0F, coin: 0x07 };
        let b = Inputs { p1: 0xF7, ..a };
        let mut r = Recorder::create(&p, 2, false, Some(1), true).unwrap();
        r.start_info("scenes", "lives=9 invincible").unwrap();
        for f in 0..10 {
            r.frame(f, if (3..6).contains(&f) { b } else { a }).unwrap();
        }
        r.force(10, "flip 100001 01").unwrap();
        assert_eq!(r.finish().unwrap(), 10);
        let mut rp = Replay::load(&p).unwrap();
        assert_eq!(rp.frames, 10);
        assert_eq!(rp.cpu, 2);
        assert!(!rp.card_protected);
        assert_eq!(rp.region, Some(1));
        assert!(rp.live);
        assert_eq!((rp.boot.as_deref(), rp.tweaks.as_deref()), (Some("scenes"), Some("lives=9 invincible")));
        assert_eq!(rp.forces, [(10, "flip 100001 01".to_string())]);
        // An old recording (without the `card` and `vblank` lines): protected
        // card and vblank at the end of each routine.
        let old = std::fs::read_to_string(&p).unwrap().replace("card 1\n", "").replace("vblank 1\n", "");
        std::fs::write(dir.join("old.txt"), old).unwrap();
        let old = Replay::load(&dir.join("old.txt")).unwrap();
        assert!(old.card_protected && !old.live);
        let got: Vec<_> = (0..11).map(|f| rp.inputs(f)).collect();
        assert_eq!(got[2], Some(a));
        assert_eq!(got[4], Some(b));
        assert_eq!(got[9], Some(a));
        assert_eq!(got[10], None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

//! Scores: the arcade's battery-backed RAM, saved in a file, and the high score
//! table inside it. It also holds the BIOS settings and bookkeeping (test
//! mode). Next to it, in `memcard.bin`, the player's memory card (the mission
//! they had reached).
//!
//! The game saves nothing by itself: as on the real machine, the BIOS copies
//! the table to the battery-backed RAM when a game ends and restores it on
//! power-on. Keeping that RAM is enough. It is **not** used online, when
//! recording or when replaying (the two machines, or the recording and its
//! replay, must start the same).

use chrono::{Datelike, Timelike};
use mslug_game::layout::hiscore as L;
use neogeo_hw::System;
use std::path::{Path, PathBuf};

/// Where the BIOS leaves this game's table in the battery-backed RAM.
const IN_BACKUP: usize = 0x0322;
/// Default table in the ROM (`DEFAULT_HISCORES`, in the file).
const IN_ROM: usize = (mslug_game::layout::system::DEFAULT_HISCORES - 0x10_0000) as usize;
const IN_RAM: usize = (L::TABLE - 0x10_0000) as usize;
const ENTRY: usize = L::ENTRY_LEN as usize;
const ROWS: usize = L::ENTRIES as usize;
const LEN: usize = ENTRY * ROWS;

/// Bytes of the battery-backed RAM that change by themselves with the machine
/// idle: the frame's coins, the counter's pulse, the play time and the clock.
/// They are saved with the rest, but are no reason to save.
const RUNNING: [std::ops::Range<usize>; 4] = [0x20..0x24, 0x38..0x3A, 0x48..0x50, 0x5A..0x5E];

/// The battery-backed RAM without what changes by itself.
fn settled(backup: &[u8]) -> Vec<u8> {
    let mut b = backup.to_vec();
    RUNNING.into_iter().for_each(|r| b[r].fill(0));
    b
}

/// A rank of the high score table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Score {
    pub rank: u8,
    pub points: u32,
    pub name: String,
}

/// Letter of an 8×16 character of the fix layer (they go in ASCII order: the
/// rows of 16 tiles, by halves on two pages).
fn letter(code: u16) -> char {
    let page = code & 0xFF00;
    let low = code & 0xFF;
    if !matches!(page, 0x0B00 | 0x0C00) || low & 1 != 0 || low & 0x10 != 0 {
        return ' ';
    }
    let c = (low >> 5) << 4 | u16::from(page == 0x0C00) << 3 | (low & 0xF) >> 1;
    char::from_u32(u32::from(c)).filter(|c| c.is_ascii_graphic()).unwrap_or(' ')
}

/// Reads a table; `None` if there is none there (ranks 1 to 10 in order and
/// decimal scores from highest to lowest).
fn parse(b: &[u8]) -> Option<Vec<Score>> {
    let mut out: Vec<Score> = Vec::with_capacity(ROWS);
    for (i, e) in b.get(..LEN)?.chunks_exact(ENTRY).enumerate() {
        let rank = e[L::E_RANK as usize];
        if usize::from(rank) != i + 1 {
            return None;
        }
        let mut points = 0u32;
        for &d in &e[L::E_SCORE as usize..][..4] {
            if d & 0xF > 9 || d >> 4 > 9 {
                return None;
            }
            points = points * 100 + u32::from(d >> 4) * 10 + u32::from(d & 0xF);
        }
        if out.last().is_some_and(|p| p.points < points) {
            return None;
        }
        let name: String = L::E_NAME.iter().map(|&o| letter(u16::from_be_bytes([e[o as usize], e[o as usize + 1]]))).collect();
        out.push(Score { rank, points, name: name.trim_end().to_string() });
    }
    Some(out)
}

/// Default table (the ROM's).
pub fn factory(sys: &System) -> Option<Vec<Score>> {
    parse(sys.bus.p_rom.get(IN_ROM..)?)
}

/// Table saved in the battery-backed RAM `backup`.
pub fn saved(backup: &[u8]) -> Option<Vec<Score>> {
    parse(backup.get(IN_BACKUP..)?)
}

/// Is `new` the table `old` with high scores added (or the same)? A table with
/// a new high score never has fewer points at any rank; the default one, which
/// the game sets at boot, does.
fn extends(new: &[Score], old: &[Score]) -> bool {
    new.iter().zip(old).all(|(n, o)| n.points >= o.points)
}

/// The scores file.
pub struct Keeper {
    path: PathBuf,
    /// RAM already saved, without what changes by itself ([`settled`]).
    last: Option<Vec<u8>>,
    /// Memory card file and contents already saved (`None`: no machine yet,
    /// nothing to save).
    card_path: PathBuf,
    card: Option<Vec<u8>>,
}

/// Writes to a separate file and then over the real one: being cut off halfway
/// does not break the good one.
fn write_file(path: &Path, b: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    path.parent().map_or(Ok(()), std::fs::create_dir_all)?;
    std::fs::write(&tmp, b)?;
    std::fs::rename(&tmp, path)
}

impl Keeper {
    pub fn new(path: PathBuf) -> Keeper {
        Keeper { card_path: path.with_file_name("memcard.bin"), path, last: None, card: None }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Contents of the file, if it exists and has the size of the RAM.
    fn read(&self, size: usize) -> Option<Vec<u8>> {
        std::fs::read(&self.path).ok().filter(|b| b.len() == size)
    }

    /// Puts the saved RAM and card into the machine just turned on (before the
    /// first frame), and sets its clock: the BIOS bookkeeping goes by dates.
    pub fn restore(&mut self, sys: &mut System) {
        let t = chrono::Local::now();
        let year = t.year_ce().1;
        sys.bus.upd4990a.set_clock(year, t.month(), t.day(), t.weekday().num_days_from_sunday(), t.hour(), t.minute(), t.second());
        let card = &mut sys.bus.memcard_ram;
        if let Some(b) = std::fs::read(&self.card_path).ok().filter(|b| b.len() == card.len()) {
            card.copy_from_slice(&b);
        }
        self.card = Some(card.to_vec());
        if let Some(b) = self.read(sys.bus.backup_ram.len()) {
            sys.bus.backup_ram.copy_from_slice(&b);
        }
        self.last = saved(&sys.bus.backup_ram[..]).map(|_| settled(&sys.bus.backup_ram[..]));
    }

    /// RAM to save: the machine's, with the high scores the game already has in
    /// its table and the BIOS has not copied yet (it does so when the game
    /// ends: leaving earlier would lose them).
    fn snapshot(sys: &System) -> Option<Vec<u8>> {
        let mut b = sys.bus.backup_ram.to_vec();
        let old = saved(&b);
        if let Some(now) = parse(&sys.bus.work_ram[IN_RAM..]) {
            if old.as_ref().is_some_and(|o| extends(&now, o)) {
                b[IN_BACKUP..][..LEN].copy_from_slice(&sys.bus.work_ram[IN_RAM..][..LEN]);
            }
        }
        // Until the BIOS prepares its RAM there is nothing to save.
        old.map(|_| b)
    }

    /// Saves the card if it has changed.
    fn save_card(&mut self, sys: &System) {
        let now = &sys.bus.memcard_ram[..];
        if self.card.as_deref().is_none_or(|c| c == now) {
            return;
        }
        match write_file(&self.card_path, now) {
            Ok(()) => self.card = Some(now.to_vec()),
            Err(e) => eprintln!("could not save the memory card in {}: {e}", self.card_path.display()),
        }
    }

    /// Saves the battery-backed RAM (high scores, settings and bookkeeping) and
    /// the card if they have changed. Cheap: it can be called every few
    /// seconds, and must be called on leaving the game.
    pub fn save(&mut self, sys: &System) {
        self.save_card(sys);
        let Some(b) = Self::snapshot(sys) else { return };
        let block = settled(&b);
        if self.last.as_ref() == Some(&block) {
            return;
        }
        match write_file(&self.path, &b) {
            Ok(()) => self.last = Some(block),
            Err(e) => eprintln!("could not save the scores in {}: {e}", self.path.display()),
        }
    }

    /// The table to show: the saved one or, if there is none, the default one.
    pub fn table(&self, sys: &System) -> Vec<Score> {
        self.read(sys.bus.backup_ram.len()).and_then(|b| saved(&b)).or_else(|| factory(sys)).unwrap_or_default()
    }

    /// Deletes the scores (back to the default table).
    pub fn clear(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        self.last = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(points: [u8; 10]) -> Vec<u8> {
        (0..10).flat_map(|i| [0, i as u8 + 1, 0, points[i], 0, 0, 0x0B, 0x82, 0x0C, 0x80, 0x0B, 0x40]).collect()
    }

    #[test]
    fn letters_and_rows() {
        assert_eq!([0x0B82, 0x0C80, 0x0CA4, 0x0B60, 0x0C62, 0x0C6E, 0x0B42, 0x0C4C, 0x0B40].map(letter), ['A', 'H', 'Z', '0', '9', '?', '!', '.', ' ']);
        let a = parse(&table([0x99, 9, 8, 7, 6, 5, 4, 3, 2, 1])).unwrap();
        assert_eq!(a[0], Score { rank: 1, points: 990_000, name: "AH".into() });
        assert!(parse(&[0; LEN]).is_none());
        assert!(parse(&table([1, 9, 8, 7, 6, 5, 4, 3, 2, 1])).is_none());
        let b = parse(&table([0x99, 0x50, 9, 8, 7, 6, 5, 4, 3, 2])).unwrap();
        assert!(extends(&b, &a) && !extends(&a, &b));
    }

    #[test]
    fn settings_and_books_are_kept() {
        let dir = std::env::temp_dir().join(format!("mslug-books-{}", std::process::id()));
        let file = dir.join("scores.bin");
        let mut a = System::new(Default::default());
        a.bus.backup_ram[IN_BACKUP..][..LEN].copy_from_slice(&table([0x10, 9, 8, 7, 6, 5, 4, 3, 2, 1]));
        let mut k = Keeper::new(file.clone());
        k.save(&a);
        let first = std::fs::read(&file).unwrap();
        // The clock alone does not trigger a save; a setting does.
        a.bus.backup_ram[0x5C] = 7;
        k.save(&a);
        assert_eq!(std::fs::read(&file).unwrap(), first);
        a.bus.backup_ram[0x3A] = 2;
        k.save(&a);
        let mut b = System::new(Default::default());
        Keeper::new(file).restore(&mut b);
        assert_eq!((b.bus.backup_ram[0x3A], b.bus.backup_ram[0x5C]), (2, 7));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn card_is_kept() {
        let dir = std::env::temp_dir().join(format!("mslug-card-{}", std::process::id()));
        let mut a = System::new(Default::default());
        let mut k = Keeper::new(dir.join("scores.bin"));
        // If the machine has not been turned on, or without changes, nothing is
        // written.
        k.save(&a);
        k.restore(&mut a);
        k.save(&a);
        assert!(!dir.join("memcard.bin").exists());
        a.bus.memcard_ram[0x155] = 3;
        k.save(&a);
        let mut b = System::new(Default::default());
        Keeper::new(dir.join("scores.bin")).restore(&mut b);
        assert_eq!(b.bus.memcard_ram[0x155], 3);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

//! Preferences remembered between games: cheats, difficulty, speed (smooth or
//! accurate), full screen, window size, filter, aspect, frame, language, volume
//! and the chosen ROM and BIOSes. They are saved in `prefs.cfg`, next to the
//! controls file (`input::default_path()`), each time they change from the
//! start screen and on closing.
//!
//! The command line options (`--lives`, `--invincible`, `--scale`...) override
//! what is saved for that session.

use mslug_core::bezel::Bezel;
use mslug_core::skins::Style;
use mslug_core::lang::Choice;
use mslug_core::post::{Preset, Quality};
use mslug_game::tweaks::Tweaks;
use std::path::{Path, PathBuf};

/// BIOS country: changes the boot notice, the language, the blood, the credits
/// and the ending.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Region {
    #[value(name = "japon")]
    Japan,
    #[value(name = "eeuu")]
    Usa,
    #[default]
    #[value(name = "europa")]
    Europe,
}

impl Region {
    pub const ALL: [Region; 3] = [Region::Europe, Region::Usa, Region::Japan];

    /// Value of `$C00401`.
    pub fn code(self) -> u8 {
        self as u8
    }

    pub fn id(self) -> &'static str {
        match self {
            Region::Japan => "japon",
            Region::Usa => "eeuu",
            Region::Europe => "europa",
        }
    }

    pub fn from_id(v: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.id() == v)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prefs {
    pub tweaks: Tweaks,
    pub fullscreen: bool,
    /// Window size (without full screen).
    pub window: Option<(u32, u32)>,
    /// Post-processing filter (`mslug_core::post`).
    pub filter: Preset,
    /// Quality of the "Tube with a frame" filter.
    pub quality: Quality,
    /// Pixels with the original aspect (45:44) instead of square.
    pub original_aspect: bool,
    /// ROM chosen on the start screen.
    pub rom: Option<PathBuf>,
    /// Zip with the Neo Geo BIOSes.
    pub bios: Option<PathBuf>,
    /// Master volume, from 0 to 100.
    pub volume: u8,
    /// Sound muted (without losing the chosen volume).
    pub muted: bool,
    /// Smooth speed (CPU at double, without slowdowns) instead of the accurate
    /// one (the arcade's).
    pub fluid: bool,
    /// BIOS country (online, that of the loaded BIOS).
    pub region: Region,
    /// Language of the menus (automatic = the system's).
    pub lang: Choice,
    /// Frame of the black bars.
    pub bezel: Bezel,
    /// Look of the soldiers on the bars and in the online selection.
    pub skin: Style,
    /// Record online games.
    pub record_net: bool,
    /// Look for a new version on opening.
    pub updates: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            tweaks: Tweaks::default(),
            fullscreen: false,
            window: None,
            filter: Preset::default(),
            quality: Quality::default(),
            original_aspect: false,
            rom: None,
            bios: None,
            volume: 100,
            muted: false,
            fluid: true,
            region: Region::default(),
            lang: Choice::default(),
            bezel: Bezel::default(),
            skin: Style::default(),
            record_net: false,
            updates: true,
        }
    }
}

/// `prefs.cfg` in the same directory as the controls file.
pub fn path_near(input_cfg: &Path) -> PathBuf {
    input_cfg.with_file_name("prefs.cfg")
}

fn flag(v: &str) -> Option<bool> {
    match v {
        "1" | "si" | "sí" | "true" => Some(true),
        "0" | "no" | "false" => Some(false),
        _ => None,
    }
}

impl Prefs {
    /// Reads the file; what is missing or not understood keeps its default (and
    /// is reported).
    pub fn load(path: &Path) -> Prefs {
        let mut p = Prefs::default();
        let Ok(text) = std::fs::read_to_string(path) else { return p };
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let ok = line.split_once('=').is_some_and(|(k, v)| {
                let (k, v) = (k.trim(), v.trim());
                let t = &mut p.tweaks;
                let set = |b: &mut bool| flag(v).map(|f| *b = f).is_some();
                match k {
                    "lives" => v == "bios" || v.parse().ok().filter(|n| (1..=99).contains(n)).map(|n| t.lives = Some(n)).is_some(),
                    "difficulty" => {
                        v == "bios" || v.parse::<u8>().ok().filter(|n| (1..=8).contains(n)).map(|n| t.difficulty = Some(n - 1)).is_some()
                    }
                    "infinite_lives" => set(&mut t.infinite_lives),
                    "infinite_bombs" => set(&mut t.infinite_bombs),
                    "infinite_ammo" => set(&mut t.infinite_ammo),
                    "invincible" => set(&mut t.invincible),
                    "weapon" => v.parse::<u8>().ok().filter(|&w| w <= 4).map(|w| t.weapon = (w != 0).then_some(w)).is_some(),
                    "player2" => set(&mut t.swap_players),
                    "fullscreen" => set(&mut p.fullscreen),
                    "filter" => Preset::from_id(v).map(|f| p.filter = f).is_some(),
                    "quality" => Quality::from_id(v).map(|q| p.quality = q).is_some(),
                    "original_aspect" => set(&mut p.original_aspect),
                    "volume" => v.parse::<u8>().ok().filter(|&n| n <= 100).map(|n| p.volume = n).is_some(),
                    "muted" => set(&mut p.muted),
                    "speed" => match v {
                        "fluida" => {
                            p.fluid = true;
                            true
                        }
                        "precisa" => {
                            p.fluid = false;
                            true
                        }
                        _ => false,
                    },
                    "region" => Region::from_id(v).map(|r| p.region = r).is_some(),
                    "lang" => Choice::from_id(v).map(|l| p.lang = l).is_some(),
                    "bezel" => Bezel::from_id(v).map(|b| p.bezel = b).is_some(),
                    "skin" => Style::from_key(v).map(|k| p.skin = k).is_some(),
                    "record_net" => set(&mut p.record_net),
                    "updates" => set(&mut p.updates),
                    "bios" => {
                        p.bios = full_path(v);
                        true
                    }
                    "rom" => {
                        p.rom = full_path(v);
                        true
                    }
                    "window" => v
                        .split_once('x')
                        .and_then(|(w, h)| Some((w.trim().parse().ok()?, h.trim().parse().ok()?)))
                        .filter(|&(w, h): &(u32, u32)| w >= 100 && h >= 100)
                        .map(|wh| p.window = Some(wh))
                        .is_some(),
                    _ => false,
                }
            });
            if !ok {
                eprintln!("{}:{}: line not recognised: {line}", path.display(), n + 1);
            }
        }
        p
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let t = &self.tweaks;
        let b = |v: bool| if v { "1" } else { "0" };
        let mut s = String::from("# mslug-sdl: preferences (rewritten when changed from the start screen).\n");
        s += &format!("lives = {}\n", t.lives.map_or("bios".to_string(), |n| n.to_string()));
        s += &format!("difficulty = {}\n", t.difficulty.map_or("bios".to_string(), |n| (n + 1).to_string()));
        s += &format!("infinite_lives = {}\n", b(t.infinite_lives));
        s += &format!("infinite_bombs = {}\n", b(t.infinite_bombs));
        s += &format!("infinite_ammo = {}\n", b(t.infinite_ammo));
        s += &format!("invincible = {}\n", b(t.invincible));
        s += &format!("weapon = {}\n", t.weapon.unwrap_or(0));
        s += &format!("player2 = {}\n", b(t.swap_players));
        s += &format!("fullscreen = {}\n", b(self.fullscreen));
        s += &format!("filter = {}\n", self.filter.id());
        s += &format!("quality = {}\n", self.quality.id());
        s += &format!("original_aspect = {}\n", b(self.original_aspect));
        s += &format!("volume = {}\n", self.volume);
        s += &format!("muted = {}\n", b(self.muted));
        s += &format!("speed = {}\n", if self.fluid { "fluida" } else { "precisa" });
        s += &format!("region = {}\n", self.region.id());
        s += &format!("lang = {}\n", self.lang.id());
        s += &format!("bezel = {}\n", self.bezel.id());
        s += &format!("skin = {}\n", self.skin.key());
        s += &format!("record_net = {}\n", b(self.record_net));
        s += &format!("updates = {}\n", b(self.updates));
        if let Some(r) = &self.rom {
            s += &format!("rom = {}\n", r.display());
        }
        if let Some(b) = &self.bios {
            s += &format!("bios = {}\n", b.display());
        }
        if let Some((w, h)) = self.window {
            s += &format!("window = {w}x{h}\n");
        }
        std::fs::write(path, s)
    }

    /// Saves, and reports if it cannot.
    pub fn store(&self, path: &Path) {
        if let Err(e) = self.save(path) {
            eprintln!("could not save the preferences in {}: {e}", path.display());
        }
    }
}

/// Path of a chosen file. The ones chosen in the menu are complete: a relative one
/// (such as the old default, `internal/bios.zip`) counts as not chosen.
fn full_path(v: &str) -> Option<PathBuf> {
    Some(PathBuf::from(v)).filter(|p| p.has_root())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_full_paths() {
        assert_eq!(full_path("internal/bios.zip"), None);
        assert_eq!(full_path(""), None);
        assert!(full_path("/a/neogeo.zip").is_some());
    }

    #[test]
    fn round_trip() {
        let p = Prefs {
            tweaks: Tweaks { lives: Some(9), difficulty: Some(7), infinite_bombs: true, invincible: true, weapon: Some(3), swap_players: true, ..Tweaks::default() },
            fullscreen: true,
            window: Some((912, 698)),
            filter: Preset::Arcade,
            quality: Quality::High,
            original_aspect: true,
            rom: Some(PathBuf::from("/ruta con espacios/mslug.zip")),
            bios: Some(PathBuf::from("/otra ruta/neogeo.zip")),
            volume: 40,
            muted: true,
            fluid: false,
            region: Region::Japan,
            lang: Choice::En,
            bezel: Bezel::Plate,
            skin: Style::Christmas,
            record_net: true,
            updates: false,
        };
        let f = std::env::temp_dir().join(format!("mslug-prefs-test-{}.cfg", std::process::id()));
        p.save(&f).unwrap();
        assert_eq!(Prefs::load(&f), p);
        let _ = std::fs::remove_file(&f);
    }
}

//! Cheats for testing the port, without touching the ROM: the ported
//! functions look them up where the original reads the value.
//!
//! They only act on the hand-ported code (`--only-manual`): with the original
//! game nothing in Rust reads them. Off by default (and verification never
//! turns them on). To change them: edit [`DEFAULT`] here, call [`set`] or use
//! the options of `mslug-sdl` (`--lives`, `--difficulty`,
//! `--infinite-lives`...).

use crate::layout::{bios_ram, PLAYER_ENTITY};
use crate::mem::Memory;
use std::sync::RwLock;

/// What changes from the original game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tweaks {
    /// Lives at the start (instead of the BIOS setting; the HUD shows one
    /// fewer).
    pub lives: Option<u8>,
    /// Difficulty 0-7 (the game shows it as level 1-8) instead of the BIOS
    /// setting.
    pub difficulty: Option<u8>,
    /// No lives are lost on dying.
    pub infinite_lives: bool,
    /// No bombs are used up.
    pub infinite_bombs: bool,
    /// Heavy weapons use up no ammo.
    pub infinite_ammo: bool,
    /// Attacks do not reach the players (pits and whatever does not go through
    /// the hit boxes still do).
    pub invincible: bool,
    /// Weapon each life starts with (id of `player::weapons::Weapon`; `None` or
    /// 0 = the pistol, like the original), with [`START_AMMO`].
    pub weapon: Option<u8>,
    /// Plays with player 2 (Tarma): each player's start counts as the other's
    /// (`boot::player_start`) and the frontend (`mslug-sdl`) swaps the stick
    /// and buttons A-D of both pads.
    pub swap_players: bool,
    /// Both players with the same character (online only, a cheat of the room):
    /// 0 = both Marco, 1 = both Tarma. Each keeps their slot (1UP / 2UP); only
    /// their look changes ([`look_of`]).
    pub look: Option<u8>,
}

/// Ammo given by the initial weapon cheat for each weapon (by id). Ids: 1
/// shotgun, 2 flamethrower, 3 rocket launcher, 4 heavy machine gun.
pub const START_AMMO: [u16; 5] = [0, 30, 30, 30, 200];

/// Values at start: everything as in the original. Change here to test without
/// options, e.g. `lives: Some(9)`.
pub const DEFAULT: Tweaks = Tweaks {
    lives: None,
    difficulty: None,
    infinite_lives: false,
    infinite_bombs: false,
    infinite_ammo: false,
    invincible: false,
    weapon: None,
    swap_players: false,
    look: None,
};

impl Tweaks {
    /// The cheats in use, on one line (`lives=9 invincible`), for the
    /// recordings.
    pub fn to_line(&self) -> String {
        let values = [("lives", self.lives), ("difficulty", self.difficulty), ("weapon", self.weapon), ("look", self.look)];
        let flags = [
            ("infinite_lives", self.infinite_lives),
            ("infinite_bombs", self.infinite_bombs),
            ("infinite_ammo", self.infinite_ammo),
            ("invincible", self.invincible),
            ("swap_players", self.swap_players),
        ];
        let mut v: Vec<String> = values.iter().filter_map(|(k, x)| x.map(|x| format!("{k}={x}"))).collect();
        v.extend(flags.iter().filter(|(_, on)| *on).map(|(k, _)| k.to_string()));
        v.join(" ")
    }

    /// The opposite of [`Tweaks::to_line`]; `None` if something is not
    /// understood.
    pub fn from_line(s: &str) -> Option<Tweaks> {
        let mut t = Tweaks::default();
        for w in s.split_whitespace() {
            match w.split_once('=') {
                Some(("lives", v)) => t.lives = Some(v.parse().ok()?),
                Some(("difficulty", v)) => t.difficulty = Some(v.parse().ok()?),
                Some(("weapon", v)) => t.weapon = Some(v.parse().ok()?),
                Some(("look", v)) => t.look = Some(v.parse().ok()?),
                None if w == "infinite_lives" => t.infinite_lives = true,
                None if w == "infinite_bombs" => t.infinite_bombs = true,
                None if w == "infinite_ammo" => t.infinite_ammo = true,
                None if w == "invincible" => t.invincible = true,
                None if w == "swap_players" => t.swap_players = true,
                _ => return None,
            }
        }
        Some(t)
    }
}

static CURRENT: RwLock<Tweaks> = RwLock::new(DEFAULT);

/// Cheats in force.
pub fn get() -> Tweaks {
    CURRENT.read().map(|t| *t).unwrap_or(DEFAULT)
}

/// Changes the cheats (for the whole game).
pub fn set(t: Tweaks) {
    if let Ok(mut c) = CURRENT.write() {
        *c = t;
    }
}

/// Initial lives: the cheat or the BIOS setting.
pub fn starting_lives(m: &mut impl Memory) -> u8 {
    get().lives.unwrap_or_else(|| m.read_u8(bios_ram::SOFT_DIP_LIVES))
}

/// Difficulty: the cheat or the BIOS setting.
pub fn difficulty(m: &mut impl Memory) -> u8 {
    get().difficulty.unwrap_or_else(|| m.read_u8(bios_ram::SOFT_DIP_DIFFICULTY))
}

/// Initial weapon of the cheat, if not the pistol: (id, ammo).
pub fn start_weapon() -> Option<(u8, u16)> {
    get().weapon.filter(|&w| w != 0).and_then(|w| Some((w, *START_AMMO.get(usize::from(w))?)))
}

/// Soldier player `p` looks like (0 Marco, 1 Tarma). Marco and Tarma share
/// scripts: they differ in the palette (the normal one, through the graphics of
/// [`player_gfx`], and the alternative one in `+$1C`, entries `$1B`/`$1C`) and,
/// on the arm (upper body with the head), in the second player bit of `+$12`.
pub fn look_of(p: usize) -> usize {
    get().look.map_or(p, usize::from).min(1)
}

/// Each soldier's own palettes (Marco, Tarma), in pairs: those of the body and
/// those of the arm (`player::RESPAWN_GFX`, `player_arm::GFX`).
pub const PLAYER_GFX: [[u16; 2]; 2] = [[0x176, 0x177], [0x191, 0x192]];

/// Palette used instead of `gfx` with the [`Tweaks::look`] cheat: that of the
/// other soldier becomes that of the chosen one.
pub fn player_gfx(gfx: u16) -> u16 {
    match get().look {
        Some(c) => PLAYER_GFX.iter().find(|p| p.contains(&gfx)).map_or(gfx, |p| p[usize::from(c.min(1))]),
        None => gfx,
    }
}

/// Is `v` safe from attacks through the invincibility cheat?
pub fn shielded(v: u32) -> bool {
    get().invincible && PLAYER_ENTITY.contains(&v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_original() {
        assert_eq!(DEFAULT, Tweaks::default());
    }

    #[test]
    fn line_round_trip() {
        let t = Tweaks {
            lives: Some(9),
            difficulty: Some(7),
            infinite_lives: true,
            infinite_bombs: true,
            infinite_ammo: true,
            invincible: true,
            weapon: Some(4),
            swap_players: true,
            look: Some(1),
        };
        assert_eq!(Tweaks::from_line(&t.to_line()), Some(t));
        assert_eq!(Tweaks::from_line(""), Some(Tweaks::default()));
        assert_eq!(Tweaks::from_line("turbo"), None);
    }
}

//! Controls: keyboard and pads (SDL GameController: XInput, DualShock, Switch
//! and any pad with a mapping in SDL's database).
//!
//! Each action of each player has a list of bindings (key, pad button or
//! direction of an axis). On each frame the state of all of them is queried and
//! the Neo Geo registers (active-low) are written, so keyboard and pad combine
//! without getting in each other's way. Pad *n* (by connection order) is that
//! of player *n*.
//!
//! The bindings are saved in a text file (`input.cfg` in the user's
//! configuration directory), one line per action:
//! `p1.up = key:Up, pad:dpup, axis:lefty-`.

use neogeo_hw::System;
use sdl2::controller::{Axis, Button, GameController};
use sdl2::keyboard::{KeyboardState, Scancode};
use std::path::{Path, PathBuf};

/// A binding.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bind {
    Key(Scancode),
    Button(Button),
    /// Axis and direction (`true` = positive).
    Axis(Axis, bool),
}

/// Threshold for an axis to count as pressed (out of 32767).
pub const AXIS_ON: i16 = 16_000;
/// Threshold to bind an axis in the menu (higher so as not to pick up noise).
pub const AXIS_CAPTURE: i16 = 24_000;
/// Maximum bindings per action.
pub const MAX_BINDS: usize = 4;

impl Bind {
    fn parse(s: &str) -> Option<Bind> {
        let (kind, v) = s.trim().split_once(':')?;
        match kind.trim() {
            "key" => Scancode::from_name(v.trim()).map(Bind::Key),
            "pad" => Button::from_string(v.trim()).map(Bind::Button),
            "axis" => {
                let v = v.trim();
                let (name, pos) = match v.strip_suffix('+') {
                    Some(n) => (n, true),
                    None => (v.strip_suffix('-')?, false),
                };
                Axis::from_string(name).map(|a| Bind::Axis(a, pos))
            }
            _ => None,
        }
    }

    fn to_cfg(self) -> String {
        match self {
            Bind::Key(k) => format!("key:{}", k.name()),
            Bind::Button(b) => format!("pad:{}", b.string()),
            Bind::Axis(a, p) => format!("axis:{}{}", a.string(), if p { '+' } else { '-' }),
        }
    }

    /// Short text for the menu.
    pub fn label(self) -> String {
        match self {
            Bind::Key(k) => k.name().to_uppercase(),
            Bind::Button(b) => format!("({})", b.string().to_uppercase()),
            Bind::Axis(a, p) => format!("({}{})", a.string().to_uppercase(), if p { '+' } else { '-' }),
        }
    }

    fn is_pad(self) -> bool {
        !matches!(self, Bind::Key(_))
    }

    fn active(self, kb: &KeyboardState, pad: Option<&GameController>) -> bool {
        match self {
            Bind::Key(k) => kb.is_scancode_pressed(k),
            Bind::Button(b) => pad.is_some_and(|p| p.button(b)),
            Bind::Axis(a, pos) => pad.is_some_and(|p| {
                let v = p.axis(a);
                if pos { v > AXIS_ON } else { v < -AXIS_ON }
            }),
        }
    }
}

/// Actions of a player: identifier in the file and name in the menu.
pub const ACTIONS: [(&str, &str); 12] = [
    ("up", "ARRIBA"),
    ("down", "ABAJO"),
    ("left", "IZQUIERDA"),
    ("right", "DERECHA"),
    ("a", "A DISPARO"),
    ("b", "B SALTO"),
    ("c", "C GRANADA"),
    ("d", "D"),
    ("start", "START"),
    ("select", "SELECT"),
    ("coin", "MONEDA"),
    ("service", "SERVICIO"),
];

/// Name of action `a` in the language of the menus.
pub fn action_name(a: usize) -> &'static str {
    const EN: [&str; ACTIONS.len()] = ["UP", "DOWN", "LEFT", "RIGHT", "A SHOOT", "B JUMP", "C GRENADE", "D", "START", "SELECT", "COIN", "SERVICE"];
    mslug_core::lang::tr(ACTIONS[a].1, EN[a])
}

pub type Player = [Vec<Bind>; ACTIONS.len()];

#[derive(Clone, PartialEq, Debug)]
pub struct Config {
    pub players: [Player; 2],
}

fn keys(names: &[&str]) -> Vec<Bind> {
    names.iter().filter_map(|n| Scancode::from_name(n)).map(Bind::Key).collect()
}

/// Default bindings of player `p` (0 or 1).
pub fn default_player(p: usize) -> Player {
    let k: [&[&str]; 12] = if p == 0 {
        [&["Up"], &["Down"], &["Left"], &["Right"], &["Z"], &["X"], &["C"], &["V"], &["Return", "1"], &[], &["5"], &["F2"]]
    } else {
        [&["I"], &["K"], &["J"], &["L"], &["Q"], &["W"], &["E"], &["R"], &["2"], &[], &["6"], &[]]
    };
    let pad: [&[Bind]; 12] = [
        &[Bind::Button(Button::DPadUp), Bind::Axis(Axis::LeftY, false)],
        &[Bind::Button(Button::DPadDown), Bind::Axis(Axis::LeftY, true)],
        &[Bind::Button(Button::DPadLeft), Bind::Axis(Axis::LeftX, false)],
        &[Bind::Button(Button::DPadRight), Bind::Axis(Axis::LeftX, true)],
        &[Bind::Button(Button::A)],
        &[Bind::Button(Button::B)],
        &[Bind::Button(Button::X)],
        &[Bind::Button(Button::Y)],
        &[Bind::Button(Button::Start)],
        &[],
        &[Bind::Button(Button::Back)],
        &[],
    ];
    std::array::from_fn(|i| {
        let mut v = keys(k[i]);
        v.extend_from_slice(pad[i]);
        v
    })
}

impl Default for Config {
    fn default() -> Self {
        Config { players: [default_player(0), default_player(1)] }
    }
}

/// Default configuration file: `$XDG_CONFIG_HOME/mslug-sdl/input.cfg` (or
/// `~/.config/...`; on Windows `%APPDATA%\mslug-sdl\input.cfg`).
pub fn default_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("mslug-sdl").join("input.cfg")
}

impl Config {
    /// Reads the file; actions that do not appear keep their default, and lines
    /// that are not understood are reported and ignored.
    pub fn load(path: &Path) -> Config {
        let mut c = Config::default();
        let Ok(text) = std::fs::read_to_string(path) else { return c };
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let parsed = line.split_once('=').and_then(|(k, v)| {
                let (p, a) = k.trim().split_once('.')?;
                let p = match p { "p1" => 0, "p2" => 1, _ => return None };
                let a = ACTIONS.iter().position(|(id, _)| *id == a)?;
                Some((p, a, v))
            });
            let Some((p, a, v)) = parsed else {
                eprintln!("{}:{}: line not recognised: {line}", path.display(), n + 1);
                continue;
            };
            let mut binds = Vec::new();
            for b in v.split(',').filter(|s| !s.trim().is_empty()) {
                match Bind::parse(b) {
                    Some(b) if binds.len() < MAX_BINDS && !binds.contains(&b) => binds.push(b),
                    Some(_) => {}
                    None => eprintln!("{}:{}: binding not recognised: {}", path.display(), n + 1, b.trim()),
                }
            }
            c.players[p][a] = binds;
        }
        c
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let mut s = String::from(
            "# mslug-sdl: controls (rewritten on closing the F1 menu).\n\
             # key:<SDL key>  pad:<SDL button>  axis:<SDL axis>+|-\n",
        );
        for (p, pl) in self.players.iter().enumerate() {
            for (i, (id, _)) in ACTIONS.iter().enumerate() {
                let v: Vec<String> = pl[i].iter().map(|b| b.to_cfg()).collect();
                s += &format!("p{}.{id} = {}\n", p + 1, v.join(", "));
            }
        }
        std::fs::write(path, s)
    }

    /// Adds a binding to an action. If already there, does nothing; if the
    /// action has the maximum, it replaces the oldest of the same kind (key or
    /// pad) or, if there is none, the first.
    pub fn add(&mut self, p: usize, a: usize, b: Bind) {
        let v = &mut self.players[p][a];
        if v.contains(&b) {
            return;
        }
        if v.len() >= MAX_BINDS {
            let i = v.iter().position(|x| x.is_pad() == b.is_pad()).unwrap_or(0);
            v.remove(i);
        }
        v.push(b);
    }

    /// Writes the Neo Geo input registers with the current state. Without the
    /// focus (`focused` = false) everything counts as released: whatever is
    /// pressed outside the window reaches neither the game nor the recording.
    /// With `swap` ("play as player 2" cheat) each player's stick and buttons
    /// go to the other one's port; START, SELECT and coins do not (the game
    /// itself changes who starts).
    pub fn apply(&self, sys: &mut System, kb: &KeyboardState, pads: &[GameController], focused: bool, swap: bool) {
        let mut on = [[false; ACTIONS.len()]; 2];
        for (p, pl) in self.players.iter().enumerate().filter(|_| focused) {
            let pad = pads.get(p);
            for (i, binds) in pl.iter().enumerate() {
                on[p][i] = binds.iter().any(|b| b.active(kb, pad));
            }
        }
        let b = &mut sys.bus;
        for (p, reg) in [&mut b.p1_input, &mut b.p2_input].into_iter().enumerate() {
            let mut v = 0xFF;
            let from = if swap { 1 - p } else { p };
            for (bit, _) in on[from][..8].iter().enumerate().filter(|(_, d)| **d) {
                v &= !(1u8 << bit);
            }
            *reg = v;
        }
        // Indices of ACTIONS: 8 start, 9 select, 10 coin, 11 service.
        set(&mut b.start_select, 0x01, on[0][8]);
        set(&mut b.start_select, 0x02, on[0][9]);
        set(&mut b.start_select, 0x04, on[1][8]);
        set(&mut b.start_select, 0x08, on[1][9]);
        set(&mut b.coin_inputs, 0x01, on[0][10]);
        set(&mut b.coin_inputs, 0x02, on[1][10]);
        set(&mut b.coin_inputs, 0x04, on[0][11] || on[1][11]);
    }
}

/// Active-low pad: pressed = bit at 0.
pub fn set(reg: &mut u8, mask: u8, down: bool) {
    if down {
        *reg &= !mask;
    } else {
        *reg |= mask;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_round_trip() {
        let c = Config::default();
        assert_eq!(c.players[0][0], vec![Bind::Key(Scancode::Up), Bind::Button(Button::DPadUp), Bind::Axis(Axis::LeftY, false)]);
        assert_eq!(c.players[0][8].len(), 3, "Enter, 1 y Start");
        let dir = std::env::temp_dir().join(format!("mslug-input-{}", std::process::id()));
        let p = dir.join("input.cfg");
        let mut m = c.clone();
        m.add(1, 4, Bind::Axis(Axis::TriggerRight, true));
        m.players[0][9].clear();
        m.save(&p).unwrap();
        assert_eq!(Config::load(&p), m);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn add_caps_and_replaces_same_kind() {
        let mut c = Config::default();
        for b in [Button::LeftShoulder, Button::RightShoulder, Button::LeftStick] {
            c.add(0, 4, Bind::Button(b));
        }
        let v = &c.players[0][4];
        assert_eq!(v.len(), MAX_BINDS);
        assert!(v.contains(&Bind::Key(Scancode::Z)), "the key is kept");
        assert!(!v.contains(&Bind::Button(Button::A)), "the oldest button is replaced");
    }
}

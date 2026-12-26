//! What the debug options of the frontends share (`mslug-sdl --debug-menu` and
//! the Android debug app): time speeds, names of the boot modes and the data
//! panel.

use crate::lang::tr;
use crate::trf;
use mslug_bridge::symbols::{describe, short};
use mslug_game::boot::Boot;
use mslug_live::unported::Hits;

/// Time speeds: game frames per so many refreshes.
pub const SPEEDS: [(u32, u32); 7] = [(1, 8), (1, 4), (1, 2), (1, 1), (2, 1), (4, 1), (8, 1)];

pub fn speed_label((n, d): (u32, u32)) -> String {
    if d == 1 { format!("x{n}") } else { format!("x{n}/{d}") }
}

pub fn boot_label(b: Boot) -> &'static str {
    match b {
        Boot::Game => tr("Juego", "Game"),
        Boot::BiosTest => tr("Modo test de la BIOS", "BIOS test mode"),
        Boot::SoundTest => tr("Test de sonido", "Sound test"),
        Boot::Scenes => tr("Selector de escenas", "Scene selector"),
        Boot::Mission2 => tr("Misión 2", "Mission 2"),
        Boot::Mission3 => tr("Misión 3", "Mission 3"),
        Boot::Mission4 => tr("Misión 4", "Mission 4"),
        Boot::Mission5 => tr("Misión 5", "Mission 5"),
        Boot::Mission6 => tr("Misión 6 (la última)", "Mission 6 (the last one)"),
    }
}

/// Are high scores, settings and card saved? Not in games that go to places the
/// game does not reach by itself.
pub fn keeps(b: Boot) -> bool {
    matches!(b, Boot::Game | Boot::BiosTest)
}

/// How a line of the panel is painted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Plain,
    Title,
    Good,
    Dim,
}

/// Data of the panel.
pub struct Stats<'a> {
    pub frame: u32,
    pub fps: f64,
    pub speed: (u32, u32),
    pub paused: bool,
    /// How long it takes to emulate a refresh.
    pub emu_ms: f64,
    pub cpu_debt: u64,
    pub pc: u32,
    /// Instructions done by the port.
    pub native: u64,
    pub unported: &'a Hits,
    pub halted: Option<u32>,
    /// What is being recorded or replayed.
    pub take: Option<String>,
    /// The last thing forced.
    pub forced: Option<String>,
}

/// The lines of the panel right now.
pub fn panel(s: &Stats) -> Vec<(String, Tone)> {
    let missing = mslug_bridge::unported(s.unported);
    let total = s.native + missing.values().map(|h| h.ins).sum::<u64>();
    let pct = if total == 0 { 100.0 } else { 100.0 * s.native as f64 / total as f64 };
    let mut lines = vec![
        (trf!("Frame {}   {:.1} fps   {}{}", "Frame {}   {:.1} fps   {}{}", s.frame, s.fps, speed_label(s.speed), if s.paused { tr("   PAUSA", "   PAUSED") } else { "" }), Tone::Title),
        (trf!("Emulación: {:.1} ms por refresco", "Emulation: {:.1} ms per refresh", s.emu_ms), Tone::Plain),
        (trf!("CPU: debe {} ciclos ({:.2} frames)", "CPU: owes {} cycles ({:.2} frames)", s.cpu_debt, s.cpu_debt as f64 / 202_752.0), Tone::Plain),
        (format!("PC ${:06X} {}", s.pc, short(&describe(s.pc))), Tone::Plain),
        (trf!("Port: {:.2} %   sin portar: {}", "Port: {:.2} %   not ported: {}", pct, missing.len()), if missing.is_empty() { Tone::Good } else { Tone::Title }),
    ];
    if let Some(t) = &s.take {
        lines.insert(1, (t.clone(), Tone::Title));
    }
    if let Some(t) = &s.forced {
        lines.push((t.clone(), Tone::Title));
    }
    // The last unported routines that have appeared.
    let mut last: Vec<_> = missing.iter().collect();
    last.sort_by_key(|(_, h)| std::cmp::Reverse(h.frame));
    for (&pc, h) in last.into_iter().take(4) {
        lines.push((trf!("  ${pc:06X} {} (frame {}, x{})", "  ${pc:06X} {} (frame {}, x{})", short(&describe(pc)), h.frame, h.calls), Tone::Dim));
    }
    if let Some(pc) = s.halted {
        lines.push((trf!("PARADO en {}", "HALTED at {}", describe(pc)), Tone::Title));
    }
    lines
}

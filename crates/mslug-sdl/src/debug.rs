//! Debug build: `mslug-sdl` with the `debug-menu` feature
//! (`./build.sh pc --debug-menu`). Adds the `DEBUG` tab to the settings:
//! which mode the machine boots in, how fast time goes and a panel with data of
//! the port over the game; it also records and replays games ([`crate::takes`])
//! and forces things in the running one ([`mslug_bridge::force`]). The other
//! builds neither show it nor respond to its keys.
//!
//! Keys in the game: F4 = force the chosen thing again, F6 = panel, F7 = pause
//! and advance one frame (held down, one after another), F8 / F9 = slower /
//! faster, P = go on.

use crate::ui::{theme, Face, Ui};
use mslug_core::debug::Tone;
pub use mslug_core::debug::{boot_label, speed_label, SPEEDS};
use mslug_core::lang::tr;
use mslug_bridge::force::list::{self, FORCED, PLACES};
use mslug_bridge::force::Force;
use mslug_game::boot::{self, Boot};
use neogeo_hw::System;
use sdl2::pixels::Color;
use sdl2::rect::Rect;
use sdl2::render::{BlendMode, WindowCanvas};

/// Is it the debug build?
pub const ON: bool = cfg!(feature = "debug-menu");

const NORMAL: (u32, u32) = (1, 1);

/// What is chosen in the tab. Not saved: it always starts in the normal state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opts {
    pub boot: Boot,
    pub speed: (u32, u32),
    pub overlay: bool,
    /// What is forced (index of [`FORCED`]) and where (of [`PLACES`]).
    pub force: usize,
    pub place: usize,
}

impl Opts {
    /// What is chosen in "Force".
    pub fn forced(&self) -> Force {
        list::pick(self.force, self.place)
    }

    pub fn force_label(&self) -> &'static str {
        let (es, en, _) = FORCED[self.force];
        tr(es, en)
    }

    pub fn place_label(&self) -> &'static str {
        let (es, en, ..) = PLACES[self.place];
        tr(es, en)
    }

    /// Does the chosen thing appear somewhere?
    pub fn placed(&self) -> bool {
        list::placed(self.force)
    }
}

impl Default for Opts {
    fn default() -> Self {
        Opts { boot: Boot::Game, speed: NORMAL, overlay: false, force: 0, place: 0 }
    }
}

/// State in the main loop.
pub struct Debug {
    pub opts: Opts,
    /// Frames requested with F7 while paused.
    step: bool,
    /// Refreshes accumulated in slow motion.
    acc: u32,
    pub panel: Panel,
}

impl Debug {
    pub fn new() -> Self {
        // With `MSLUG_BOOT`, the mode it says.
        Debug { opts: Opts { boot: boot::get(), overlay: ON, ..Opts::default() }, step: false, acc: 0, panel: Panel::default() }
    }

    /// Next (`d` = 1) or previous (-1) speed, without wrapping around.
    pub fn change_speed(&mut self, d: i32) {
        let i = SPEEDS.iter().position(|&s| s == self.opts.speed).unwrap_or(3) as i32;
        self.opts.speed = SPEEDS[(i + d).clamp(0, SPEEDS.len() as i32 - 1) as usize];
    }

    /// Requests a single frame.
    pub fn request_step(&mut self) {
        self.step = true;
    }

    pub fn stepping(&self) -> bool {
        self.step
    }

    /// Game frames due on this refresh.
    pub fn due(&mut self) -> u32 {
        if std::mem::take(&mut self.step) {
            return 1;
        }
        let (n, d) = self.opts.speed;
        self.acc += n;
        let due = self.acc / d;
        self.acc %= d;
        due
    }

    /// Silent if time is off its pace (it would come out in pieces).
    pub fn silent(&self) -> bool {
        self.opts.speed != NORMAL
    }

    /// Are high scores, settings and card saved?
    pub fn keeps(&self) -> bool {
        mslug_core::debug::keeps(self.opts.boot)
    }
}

/// Data of the panel that are not in the machine.
pub struct Stats<'a> {
    pub frame: u32,
    pub fps: f64,
    /// How long the last refresh took to emulate.
    pub emu_us: u128,
    pub cpu_debt: u64,
    /// Instructions done by the port.
    pub native: u64,
    pub unported: &'a mslug_live::unported::Hits,
    pub halted: Option<u32>,
    pub paused: bool,
    /// What is being recorded or replayed.
    pub take: Option<String>,
    /// The last thing forced.
    pub forced: Option<String>,
}

/// Refreshes between two readings of the panel: half a second, to leave time to
/// read it.
const HOLD: u32 = 30;

/// What the panel shows, still between readings.
#[derive(Default)]
pub struct Panel {
    lines: Vec<(String, Color)>,
    /// What is shown without waiting if it changes.
    key: (bool, u32, (u32, u32), Option<String>, Option<u32>),
    left: u32,
    /// Since the last reading: mean time taken and maximum owed.
    emu_us: u128,
    refreshes: u32,
    cpu_debt: u64,
    width: i32,
}

impl Panel {
    /// Is it time to read again? While paused, on every change of frame.
    fn due(&mut self, opts: &Opts, s: &Stats) -> bool {
        self.emu_us += s.emu_us;
        self.refreshes += 1;
        self.cpu_debt = self.cpu_debt.max(s.cpu_debt);
        let key = (s.paused, if s.paused { s.frame } else { 0 }, opts.speed, s.forced.clone(), s.halted);
        self.left = self.left.saturating_sub(1);
        if self.left > 0 && key == self.key {
            return false;
        }
        (self.key, self.left) = (key, HOLD);
        true
    }
}

/// Data panel, at the top left of the game.
pub fn draw_overlay(canvas: &mut WindowCanvas, ui: &mut Ui, game: Rect, sys: &System, opts: &Opts, s: &Stats, panel: &mut Panel) {
    if panel.due(opts, s) {
        panel.lines = read(sys, opts, s, panel);
        (panel.emu_us, panel.refreshes, panel.cpu_debt) = (0, 0, 0);
    }
    let lines = &panel.lines;
    let size = ui.px(14.0) as u32;
    let (lh, _) = ui.line_at(Face::Regular, size);
    let (pad, w) = (ui.px(8.0), lines.iter().map(|(t, _)| ui.width_at(Face::Regular, size, t)).max().unwrap_or(0));
    // Not shrunk, so that the box does not jump (except on making the window
    // smaller).
    panel.width = w.max(panel.width.min(ui.px(330.0)));
    let r = Rect::new(game.x() + pad, game.y() + pad, (panel.width + 2 * pad) as u32, (lh * lines.len() as i32 + 2 * pad) as u32);
    canvas.set_blend_mode(BlendMode::Blend);
    ui.round_rect(canvas, r, ui.px(6.0), Color::RGBA(20, 16, 10, 200));
    for (i, (t, c)) in lines.iter().enumerate() {
        ui.text_at(canvas, Face::Regular, size, r.x() + pad, r.y() + pad + lh * i as i32, t, *c);
    }
}

/// The lines of the panel right now.
fn read(sys: &System, opts: &Opts, s: &Stats, panel: &Panel) -> Vec<(String, Color)> {
    let data = mslug_core::debug::Stats {
        frame: s.frame,
        fps: s.fps,
        speed: opts.speed,
        paused: s.paused,
        emu_ms: panel.emu_us as f64 / 1000.0 / f64::from(panel.refreshes.max(1)),
        cpu_debt: panel.cpu_debt,
        pc: sys.m68k.pc,
        native: s.native,
        unported: s.unported,
        halted: s.halted,
        take: s.take.clone(),
        forced: s.forced.clone(),
    };
    let color = |t| match t {
        Tone::Plain => theme::TEXT,
        Tone::Title => theme::ACCENT,
        Tone::Good => theme::OK,
        Tone::Dim => theme::HINT,
    };
    mslug_core::debug::panel(&data).into_iter().map(|(l, t)| (l, color(t))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything on the list can be noted in a recording.
    #[test]
    fn forced_lines() {
        for force in 0..list::FORCED_LEN {
            for place in 0..list::PLACES_LEN {
                let f = Opts { force, place, ..Opts::default() }.forced();
                assert_eq!(Force::from_line(&f.to_line()), Some(f));
            }
        }
    }

    /// The data stay still for half a second, unless something worth seeing at
    /// once changes.
    #[test]
    fn panel_holds() {
        let hits = Default::default();
        let stats = |frame, paused| Stats { frame, fps: 60.0, emu_us: 1, cpu_debt: 0, native: 0, unported: &hits, halted: None, paused, take: None, forced: None };
        let (mut p, o) = (Panel::default(), Opts::default());
        let reads = (0..90).filter(|&f| p.due(&o, &stats(f, false))).count();
        assert_eq!(reads, 3);
        assert!(p.due(&o, &stats(90, true)) && !p.due(&o, &stats(90, true)));
        assert!(p.due(&o, &stats(91, true)));
    }

    #[test]
    fn time_steps() {
        let mut d = Debug::new();
        assert_eq!((0..4).map(|_| d.due()).collect::<Vec<_>>(), [1; 4]);
        d.change_speed(-1);
        assert_eq!((0..4).map(|_| d.due()).sum::<u32>(), 2);
        d.change_speed(-9);
        assert_eq!((0..16).map(|_| d.due()).sum::<u32>(), 2);
        d.request_step();
        assert!(d.stepping() && d.due() == 1 && !d.stepping());
        d.opts.speed = SPEEDS[6];
        d.change_speed(1);
        assert_eq!(d.due(), 8);
        assert!(d.silent());
    }
}

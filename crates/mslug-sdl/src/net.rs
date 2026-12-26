//! Online game (beta) in the SDL window.
//!
//! At the start the user's own settings (cheats and speed) and the program in
//! use are kept aside, and the port's program is set
//! ([`mslug_core::port_program`], the same as on Android) with the room's
//! settings: this way both machines do exactly the same. At the end everything
//! of the user's comes back.
//!
//! Before turning on the machine a soldier is chosen on a separate screen
//! ([`Phase::Pick`]); then the start (logo, coins and automatic START) goes by
//! fast and without sound behind "MISSION START!" ([`Phase::Boot`]) and the game
//! appears already started.

use mslug_code::Program;
use mslug_core::lan::{Joined, TcpTransport};
use mslug_core::lang::tr;
use mslug_core::netplay::{Peer, RoomSettings, Transport, AUTO_END, CHARACTERS};
use mslug_core::{skins, trf, FrameInputs, Pad};
use mslug_game::tweaks::{self, Tweaks};
use crate::launcher::{stencil_title, Metrics};
use crate::ui::{ease, fade, theme, Face, Ui};
use neogeo_hw::System;
use sdl2::pixels::Color;
use sdl2::rect::Rect;
use sdl2::render::WindowCanvas;
use std::time::{Duration, Instant};

/// The user's own state, to restore it on leaving.
pub struct Saved {
    pub prog: Program,
    pub tweaks: Tweaks,
}

/// What point the game is at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// Choosing a soldier, with the machine off.
    Pick,
    /// The machine boots fast until the mission starts.
    Boot,
    Play,
}

/// Minimum duration of "MISSION START!", so that the assignment can be seen.
const MIN_BOOT: f32 = 1.6;

pub struct NetMatch {
    phase: Phase,
    /// When the phase started.
    phase_t: Instant,
    /// Cards of the last drawing (for the mouse).
    cards: [Option<Rect>; 2],

    peer: Peer<TcpTransport>,
    pub settings: RoomSettings,
    pub other: String,
    saved: Option<Saved>,
    /// Since when the other one's inputs have not arrived.
    stalled: Option<Instant>,
    pub desync: Option<u32>,
    pub started: Instant,
}

/// How the game is going on this refresh.
pub enum Status {
    Playing,
    /// The other one left or the connection was cut.
    Ended(String),
}

impl NetMatch {
    /// Starts: keeps the user's own state and sets the room's program and
    /// settings. The caller turns the machine on again.
    pub fn start(j: Joined, prog: &mut Program) -> NetMatch {
        let mut port = mslug_core::port_program();
        port.set_cpu_speed(j.settings.cpu_speed());
        // Whatever it has halfway belongs to the machine about to be turned
        // off, and it cannot be moved with it.
        prog.set_timing((0, 0));
        let saved = Saved { prog: std::mem::replace(prog, port), tweaks: tweaks::get() };
        tweaks::set(j.settings.tweaks);
        let other = j.other.map_or("?".to_string(), |a| a.ip().to_string());
        eprintln!(
            "network: game with {} (you are player {}), settings {:?}",
            other,
            j.player + 1,
            j.settings
        );
        NetMatch {
            phase: Phase::Pick,
            phase_t: Instant::now(),
            cards: [None; 2],
            settings: j.settings,
            other,
            peer: j.peer,
            saved: Some(saved),
            stalled: None,
            desync: None,
            started: Instant::now(),
        }
    }

    /// A refresh: sends the local pad and runs the frame if both inputs are in.
    pub fn tick(&mut self, pad: Pad, step: impl FnMut(FrameInputs) -> u64) -> Status {
        match self.phase {
            Phase::Pick => {
                if self.peer.tick_pick(pad) {
                    return self.ended();
                }
                if self.peer.started() {
                    self.set_phase(Phase::Boot);
                }
                return Status::Playing;
            }
            Phase::Boot => {
                // As many frames as fit in the refresh.
                let until = Instant::now() + Duration::from_millis(12);
                let done = self.peer.boot(|| Instant::now() < until, step);
                if self.peer.left || self.peer.net.closed() {
                    return self.ended();
                }
                if done && self.phase_t.elapsed().as_secs_f32() >= MIN_BOOT {
                    self.set_phase(Phase::Play);
                    self.started = Instant::now();
                }
                return Status::Playing;
            }
            Phase::Play => {}
        }
        let t = self.peer.tick(pad, step);
        if t.stepped == 0 {
            self.stalled.get_or_insert_with(Instant::now);
        } else {
            self.stalled = None;
        }
        if t.desync.is_some() && self.desync.is_none() {
            eprintln!("network: the machines lost sync at frame {}", t.desync.unwrap_or(0));
        }
        self.desync = t.desync;
        if t.ended {
            return self.ended();
        }
        Status::Playing
    }

    fn set_phase(&mut self, p: Phase) {
        self.phase = p;
        self.phase_t = Instant::now();
    }

    /// Is the game stopped because the other one's input is missing?
    pub fn waiting(&self) -> bool {
        self.phase == Phase::Play && self.stalled.is_some()
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    fn ended(&self) -> Status {
        let other = 2 - self.peer.lock.player;
        Status::Ended(if self.peer.left { trf!("P{} ha salido de la partida.", "P{} has left the match.", other) } else { trf!("Se ha cortado la conexión con P{}.", "The connection with P{} was lost.", other) })
    }

    /// Chooses a character (0 Marco, 1 Tarma) and, with `ready`, confirms.
    pub fn choose(&mut self, c: u8, ready: bool) {
        self.peer.choose(c);
        if ready {
            self.peer.set_ready(true);
        }
    }

    /// Click on the selection screen: the first time chooses the soldier and
    /// the second confirms.
    pub fn click(&mut self, x: i32, y: i32) {
        if self.phase != Phase::Pick {
            return;
        }
        let me = usize::from(self.peer.lock.player);
        if let Some(c) = self.cards.iter().position(|r| r.is_some_and(|r| r.contains_point((x, y)))) {
            let s = self.peer.selection();
            if s.ready[me] {
                self.peer.set_ready(false);
            } else if usize::from(s.choice[me]) == c {
                self.peer.set_ready(true);
            }
            self.peer.choose(c as u8);
        }
    }

    /// Seconds without the other one's inputs (to show "waiting").
    pub fn stalled_secs(&self) -> f32 {
        self.stalled.map_or(0.0, |t| t.elapsed().as_secs_f32())
    }

    /// Notices over the game: who is who at the start, "waiting" if the other
    /// one is late, and desynchronisation.
    pub fn draw(&self, canvas: &mut WindowCanvas, ui: &mut Ui, w: u32) {
        let mut lines: Vec<(String, Color)> = Vec::new();
        if self.started.elapsed().as_secs_f32() < 8.0 {
            let me = CHARACTERS[usize::from(self.peer.character())];
            lines.push((trf!("EN RED · P{} · {} · con {} · retraso {}", "ONLINE · P{} · {} · with {} · delay {}", self.peer.lock.player + 1, me, self.other, self.settings.delay), theme::TEXT));
        }
        if self.stalled_secs() > 0.3 {
            lines.push((trf!("Esperando a P{}…", "Waiting for P{}…", 2 - self.peer.lock.player), theme::ACCENT));
        }
        if let Some(f) = self.desync {
            lines.push((trf!("Desincronizados desde el frame {f}: las partidas ya no son iguales", "Out of sync since frame {f}: the two games are no longer the same"), Color::RGB(240, 110, 80)));
        }
        let (lh, _) = ui.line();
        let mut y = ui.px(14.0);
        for (t, c) in lines {
            let tw = ui.width(&t);
            let r = Rect::new(w as i32 - tw - ui.px(40.0), y, (tw + ui.px(24.0)) as u32, (lh + ui.px(10.0)) as u32);
            ui.round_rect(canvas, r, ui.px(8.0), Color::RGBA(20, 16, 10, 210));
            ui.text(canvas, r.x() + ui.px(12.0), r.y() + ui.px(5.0), &t, c);
            y += lh + ui.px(16.0);
        }
    }

    /// Leaves (tells the other one) and restores the user's own state.
    pub fn leave(mut self) -> Saved {
        self.peer.leave();
        self.restore()
    }

    /// Restores the user's own state without telling (the game is already
    /// over).
    pub fn restore(mut self) -> Saved {
        let f = self.peer.lock.next_frame();
        match self.desync {
            None => eprintln!("network: {f} frames played, both machines equal"),
            Some(d) => eprintln!("network: {f} frames played, out of sync from frame {d}"),
        }
        let s = self.saved.take().expect("own settings kept");
        tweaks::set(s.tweaks);
        s
    }
}

impl NetMatch {
    /// Full screen of the soldier selection and, on starting, "MISSION START!" (the
    /// background is already painted).
    pub fn draw_pick(&mut self, canvas: &mut WindowCanvas, ui: &mut Ui, w: u32, h: u32, sys: &System, skin: skins::Style) {
        let m = Metrics::new(w, h);
        let s = *self.peer.selection();
        let me = usize::from(self.peer.lock.player);
        let cast = s.cast_now();
        let t = self.phase_t.elapsed().as_secs_f32();
        let secs = self.started.elapsed().as_secs_f32();
        let boot = self.phase == Phase::Boot;
        canvas.set_draw_color(Color::RGBA(10, 10, 6, 150));
        let _ = canvas.fill_rect(Rect::new(0, 0, w, h));

        // Title.
        let (ww, hh) = (w as i32, h as i32);
        let title = if boot { tr("¡A LA MISIÓN!", "MISSION START!") } else { tr("ELIGE SOLDADO", "CHOOSE YOUR SOLDIER") };
        let mut ts = m.size(72.0);
        while ts > 20 && ui.width_at(Face::Stencil, ts, title) > ww - 2 * m.px(40.0) {
            ts -= 2;
        }
        let (tl, _) = ui.line_at(Face::Stencil, ts);
        let top = (hh / 18).max(m.px(20.0));
        let k = ease(if boot { t } else { secs }, 0.35);
        let tw = ui.width_at(Face::Stencil, ts, title);
        stencil_title(canvas, ui, (ww - tw) / 2, top - ((1.0 - k) * m.px(30.0) as f32) as i32, ts, title, k);

        // Cards, one per soldier.
        let foot = m.px(90.0);
        let y = top + tl + m.px(24.0);
        let ch = (hh - y - foot).max(m.px(220.0));
        let gap = m.px(36.0);
        let cw = ((ww - 2 * m.px(40.0) - gap) / 2).min(m.px(430.0)).min(ch * 9 / 10);
        let x0 = (ww - 2 * cw - gap) / 2;
        for c in 0..2usize {
            let q = ease(secs - 0.1 - 0.08 * c as f32, 0.35);
            let r = Rect::new(x0 + c as i32 * (cw + gap), y + ((1.0 - q) * m.px(40.0) as f32) as i32, cw as u32, ch as u32);
            self.cards[c] = Some(r);
            // Before starting, each token goes on that player's choice; then,
            // on the final assignment.
            let on: Vec<usize> = (0..2).filter(|&p| usize::from(if boot { cast[p] } else { s.choice[p] }) == c).collect();
            let mine = on.contains(&me);
            ui.plate(canvas, r, m.px(3.0).max(2), if mine { theme::ACCENT } else { theme::BORDER }, if mine { Color::RGBA(58, 50, 22, 244) } else { Color::RGBA(28, 30, 20, 244) });
            // Name at the bottom and the soldier, animated, with their feet on
            // the ground.
            let ns = m.size(40.0);
            let (nl, _) = ui.line_at(Face::Stencil, ns);
            let chips_h = m.px(44.0);
            let ny = r.bottom() - m.px(14.0) - nl;
            let name = CHARACTERS[c];
            let nw = ui.width_at(Face::Stencil, ns, name);
            ui.text_at(canvas, Face::Stencil, ns, r.x() + (cw - nw) / 2, ny, name, if on.is_empty() { theme::HINT } else { theme::TEXT });
            let area_top = r.y() + m.px(22.0) + chips_h;
            let room = (ny - m.px(14.0) - area_top).max(1);
            let scale = (room / skins::H as i32).min((cw - m.px(40.0)) / skins::W as i32).max(1);
            let (iw, ih) = (skins::W as i32 * scale, skins::H as i32 * scale);
            let floor = ny - m.px(10.0);
            canvas.set_draw_color(Color::RGBA(0, 0, 0, 90));
            let _ = canvas.fill_rect(Rect::new(r.x() + (cw - iw) / 2, floor - scale, iw as u32, (2 * scale) as u32));
            let pose = if on.is_empty() { 0 } else { skins::pose_at(secs) };
            let dst = Rect::new(r.x() + (cw - iw) / 2, floor - ih, iw as u32, ih as u32);
            let dim = if on.is_empty() { 120 } else { 255 };
            ui.image(canvas, &format!("skin{}{c}{pose}", skin.key()), dst, (dim as f32 * q) as u8, || {
                (skins::W as u32, skins::H as u32, skins::render_style(sys, c as u8, pose, skin).unwrap_or_else(|| vec![0; skins::W * skins::H * 4]))
            });
            // P1 / P2 tokens, with "READY" on confirming.
            let cs = m.size(24.0);
            let (cl, _) = ui.line_at(Face::Bold, cs);
            let texts: Vec<(usize, String)> = on
                .iter()
                .map(|&p| (p, if s.ready[p] || boot { trf!("P{} · LISTO", "P{} · READY", p + 1) } else { format!("P{}", p + 1) }))
                .collect();
            let widths: Vec<i32> = texts.iter().map(|(_, t)| ui.width_at(Face::Bold, cs, t) + m.px(24.0)).collect();
            let mut x = r.x() + (cw - widths.iter().sum::<i32>() - m.px(10.0) * (widths.len() as i32 - 1).max(0)) / 2;
            for ((p, text), bw) in texts.iter().zip(widths) {
                let chip = Rect::new(x, r.y() + m.px(18.0), bw as u32, chips_h as u32);
                let col = if *p == me { theme::ACCENT } else { theme::KHAKI };
                if s.ready[*p] || boot {
                    canvas.set_draw_color(col);
                    let _ = canvas.fill_rect(chip);
                } else {
                    ui.outline(canvas, chip, m.px(2.0).max(1), fade(col, 0.6 + 0.4 * (secs * 4.0).sin().abs()));
                }
                ui.text_at(canvas, Face::Bold, cs, x + m.px(12.0), chip.y() + (chips_h - cl) / 2, text, if s.ready[*p] || boot { theme::INK } else { col });
                x += bw + m.px(10.0);
            }
        }

        // Footer: what to do now, or how the start is going.
        let fy = y + ch + m.px(20.0);
        if boot {
            let done = 1.0 - self.peer.lock.boot_left() as f32 / AUTO_END as f32;
            let bw = 2 * cw + gap;
            let bar = Rect::new(x0, fy, bw as u32, m.px(14.0).max(5) as u32);
            canvas.set_draw_color(theme::INK);
            let _ = canvas.fill_rect(bar);
            let fw = (bw as f32 * done.min(t / MIN_BOOT).clamp(0.0, 1.0)) as u32;
            if fw > 0 {
                ui.hazard_shift(canvas, Rect::new(bar.x(), bar.y(), fw, bar.height()), m.px(12.0), theme::ACCENT, theme::INK, (t * m.px(60.0) as f32) as i32);
            }
            ui.outline(canvas, bar, m.px(2.0).max(1), theme::BORDER);
            return;
        }
        let other = 1 - me;
        let text = if s.ready[me] {
            trf!("Esperando a P{}…  ·  B  cambiar de soldado", "Waiting for P{}…  ·  B  change soldier", other + 1)
        } else if !s.same_chars && s.choice[0] == s.choice[1] && me == 1 {
            trf!("P1 también quiere a {}: si confirma, te toca {}", "P1 wants {} too: if they confirm, you get {}", CHARACTERS[usize::from(s.choice[1])], CHARACTERS[usize::from(cast[1])])
        } else {
            tr("‹ ›  elegir    ·    A o START  listo", "‹ ›  choose    ·    A or START  ready").to_string()
        };
        let fs = m.size(26.0);
        let mut y = fy;
        for line in ui.wrap(Face::Bold, fs, &text, ww - 2 * m.px(30.0)) {
            let lw = ui.width_at(Face::Bold, fs, &line);
            ui.text_at(canvas, Face::Bold, fs, (ww - lw) / 2, y, &line, theme::TEXT);
            y += ui.line_at(Face::Bold, fs).0;
        }
    }
}

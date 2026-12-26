//! Controls menu (F1, the pad's Guide button or `SETTINGS > CONTROLS`): an
//! illustration of the Neo Geo stick controller (four-way stick, buttons A, B,
//! C and D in a curved recess, SELECT and START) and the coin box of the MVS
//! cabinet (COIN and SERVICE). Each control is joined by a line to its card
//! with the player's keyboard and pad bindings; they are chosen with the
//! cursors or the mouse and changed with Enter. The game is paused while it is
//! open.

use crate::input::{self, Bind, Config, ACTIONS};
use crate::pad_art as art;
use crate::ui::{disc, ease, fade, ring, theme, Face, Ui};
use mslug_core::lang::tr;
use mslug_core::trf;
use sdl2::controller::{Button, GameController};
use sdl2::event::Event;
use sdl2::keyboard::Keycode;
use sdl2::mouse::MouseButton;
use sdl2::pixels::Color;
use sdl2::rect::{Point, Rect};
use sdl2::render::{BlendMode, WindowCanvas};
use std::time::Instant;

/// Cards of the left and right columns (indices of `ACTIONS`), from top to
/// bottom. The order keeps the lines from crossing.
const LEFT: [usize; 6] = [9, 0, 2, 1, 3, 10];
const RIGHT: [usize; 6] = [8, 7, 6, 5, 4, 11];

/// Size of the drawing in design units (scaled to the area).
const W: f32 = 1100.0;
const H: f32 = 740.0;

#[derive(Default)]
pub struct Menu {
    pub open: bool,
    player: usize,
    sel: usize,
    capturing: bool,
    /// Configuration on opening, to know whether to save on closing.
    before: Option<Config>,
    /// When it was opened, the current action chosen and the player changed
    /// (and which way), for the animations.
    opened: Option<Instant>,
    picked: Option<Instant>,
    switched: Option<(Instant, i32)>,
    /// Areas of the last drawing: cards and controls (action) and players.
    hits: Vec<(Rect, usize)>,
    chips: [Option<Rect>; 2],
    mouse: (i32, i32),
}

/// What the main loop must do after an event.
pub enum Outcome {
    /// The menu was not open: the event is for the game.
    Ignored,
    Consumed,
    /// It has been closed: save if `changed`.
    Closed { changed: bool },
}

/// Where an action is: column (0 left) and row.
fn place(a: usize) -> (usize, usize) {
    if let Some(r) = LEFT.iter().position(|&x| x == a) {
        (0, r)
    } else {
        (1, RIGHT.iter().position(|&x| x == a).unwrap_or(0))
    }
}

fn at(col: usize, row: usize) -> usize {
    if col == 0 { LEFT[row] } else { RIGHT[row] }
}

impl Menu {
    pub fn toggle(&mut self, cfg: &Config) -> Outcome {
        if self.open {
            self.close(cfg)
        } else {
            self.open = true;
            self.capturing = false;
            self.before = Some(cfg.clone());
            self.opened = None;
            self.picked = None;
            self.switched = None;
            Outcome::Consumed
        }
    }

    fn close(&mut self, cfg: &Config) -> Outcome {
        self.open = false;
        self.capturing = false;
        let changed = self.before.take().is_some_and(|b| b != *cfg);
        Outcome::Closed { changed }
    }

    fn capture(&mut self, cfg: &mut Config, b: Bind) -> Outcome {
        cfg.add(self.player, self.sel, b);
        self.capturing = false;
        self.picked = Some(Instant::now());
        Outcome::Consumed
    }

    fn select(&mut self, a: usize) {
        if a != self.sel {
            self.sel = a;
            self.picked = Some(Instant::now());
        }
    }

    /// Up/down within the column (wraps around).
    fn step(&mut self, d: isize) {
        let (c, r) = place(self.sel);
        let r = (r as isize + d).rem_euclid(LEFT.len() as isize) as usize;
        self.select(at(c, r));
    }

    /// Changes column on the same row.
    fn side(&mut self) {
        let (c, r) = place(self.sel);
        self.select(at(1 - c, r));
    }

    fn set_player(&mut self, p: usize) {
        if p != self.player {
            self.switched = Some((Instant::now(), if p > self.player { 1 } else { -1 }));
            self.player = p;
        }
    }

    fn hit(&self, x: i32, y: i32) -> Option<usize> {
        self.hits.iter().find(|(r, _)| r.contains_point((x, y))).map(|&(_, a)| a)
    }

    /// Handles an event with the menu open.
    pub fn event(&mut self, ev: &Event, cfg: &mut Config) -> Outcome {
        if !self.open {
            return Outcome::Ignored;
        }
        if self.capturing {
            return match *ev {
                Event::KeyDown { keycode: Some(Keycode::Escape), .. } => {
                    self.capturing = false;
                    Outcome::Consumed
                }
                Event::KeyDown { scancode: Some(sc), repeat: false, .. } => self.capture(cfg, Bind::Key(sc)),
                Event::ControllerButtonDown { button, .. } => self.capture(cfg, Bind::Button(button)),
                Event::ControllerAxisMotion { axis, value, .. } if value.unsigned_abs() > input::AXIS_CAPTURE as u16 => {
                    self.capture(cfg, Bind::Axis(axis, value > 0))
                }
                _ => Outcome::Consumed,
            };
        }
        match *ev {
            Event::KeyDown { keycode: Some(k), .. } => match k {
                Keycode::Escape | Keycode::F1 => return self.close(cfg),
                Keycode::Up => self.step(-1),
                Keycode::Down => self.step(1),
                Keycode::Left | Keycode::Right => self.side(),
                Keycode::PageUp => self.set_player(0),
                Keycode::PageDown => self.set_player(1),
                Keycode::Tab => self.set_player(self.player ^ 1),
                Keycode::Return | Keycode::KpEnter | Keycode::Space => self.capturing = true,
                Keycode::Delete | Keycode::Backspace => cfg.players[self.player][self.sel].clear(),
                Keycode::F9 => cfg.players[self.player] = input::default_player(self.player),
                _ => {}
            },
            Event::ControllerButtonDown { button, .. } => match button {
                Button::B | Button::Guide => return self.close(cfg),
                Button::DPadUp => self.step(-1),
                Button::DPadDown => self.step(1),
                Button::DPadLeft | Button::DPadRight => self.side(),
                Button::LeftShoulder => self.set_player(0),
                Button::RightShoulder => self.set_player(1),
                Button::A => self.capturing = true,
                Button::X => cfg.players[self.player][self.sel].clear(),
                _ => {}
            },
            Event::MouseMotion { x, y, .. } => {
                self.mouse = (x, y);
                if let Some(a) = self.hit(x, y) {
                    self.select(a);
                }
            }
            Event::MouseButtonDown { mouse_btn, x, y, .. } => {
                if let Some(p) = self.chips.iter().position(|r| r.is_some_and(|r| r.contains_point((x, y)))) {
                    self.set_player(p);
                } else if let Some(a) = self.hit(x, y) {
                    self.select(a);
                    match mouse_btn {
                        MouseButton::Left => self.capturing = true,
                        MouseButton::Right => cfg.players[self.player][a].clear(),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        Outcome::Consumed
    }

    /// Draws the menu centred in `area` (the game's picture or the window, in
    /// real pixels).
    pub fn draw(&mut self, canvas: &mut WindowCanvas, ui: &mut Ui, area: Rect, cfg: &Config, pads: &[GameController]) {
        let now = Instant::now();
        let t_open = self.opened.get_or_insert(now).elapsed().as_secs_f32();
        let k_in = ease(t_open, 0.35);
        canvas.set_blend_mode(BlendMode::Blend);
        canvas.set_draw_color(Color::RGBA(0, 0, 0, (170.0 * k_in) as u8));
        let _ = canvas.fill_rect(area);

        // Scale: the 1100×740 drawing fits in the area with a margin.
        let u = ((area.width() as f32 - 16.0) / W).min((area.height() as f32 - 16.0) / H).max(0.2);
        let ox = area.x() + ((area.width() as f32 - W * u) / 2.0) as i32;
        let oy = area.y() + ((area.height() as f32 - H * u) / 2.0) as i32 + ((1.0 - k_in) * 30.0 * u) as i32;
        let g = G { ox, oy, u };
        let b = g.s(2.0).max(1);

        ui.plate(canvas, g.rect(0.0, 0.0, W, H), b, theme::BORDER, fade(Color::RGBA(24, 26, 18, 248), k_in));

        // Header: title and players.
        canvas.set_draw_color(Color::RGB(14, 15, 10));
        let _ = canvas.fill_rect(g.rect(0.0, 0.0, W, 70.0).intersection(g.rect(2.0, 2.0, W - 4.0, 68.0)).unwrap_or(g.rect(0.0, 0.0, W, 70.0)));
        canvas.set_draw_color(theme::BORDER);
        let _ = canvas.fill_rect(g.rect(0.0, 70.0, W, 2.0));
        ui.hazard(canvas, g.rect(2.0, 2.0, 12.0, 68.0), g.s(8.0), theme::ACCENT, theme::INK);
        let ts = g.size(34.0);
        let (tl, _) = ui.line_at(Face::Stencil, ts);
        ui.text_at(canvas, Face::Stencil, ts, g.x(34.0), g.y(35.0) - tl / 2, tr("CONTROLES", "CONTROLS"), theme::TEXT);
        let cs = g.size(20.0);
        let (cl, _) = ui.line_at(Face::Bold, cs);
        let mut cx = g.x(W - 24.0);
        for p in [1usize, 0] {
            let label = trf!("JUGADOR {}", "PLAYER {}", p + 1);
            let tw = ui.width_at(Face::Bold, cs, &label) + g.s(28.0);
            cx -= tw;
            let r = Rect::new(cx, g.y(17.0), tw as u32, g.s(36.0) as u32);
            self.chips[p] = Some(r);
            if p == self.player {
                canvas.set_draw_color(theme::ACCENT);
                let _ = canvas.fill_rect(r);
            } else {
                let hot = r.contains_point(self.mouse);
                ui.outline(canvas, r, b, if hot { theme::TEXT } else { theme::BORDER });
            }
            let c = if p == self.player { theme::INK } else { theme::HINT };
            ui.text_at(canvas, Face::Bold, cs, r.x() + g.s(14.0), r.y() + (r.height() as i32 - cl) / 2, &label, c);
            cx -= g.s(10.0);
        }

        // Subtitle: connected pad and what is drawn.
        let ss = g.size(18.0);
        let pad_name = match pads.get(self.player) {
            Some(p) => trf!("MANDO: {}", "GAMEPAD: {}", p.name().to_uppercase()),
            None => tr("MANDO: NINGUNO CONECTADO (SÓLO TECLADO)", "GAMEPAD: NONE CONNECTED (KEYBOARD ONLY)").to_string(),
        };
        ui.text_at(canvas, Face::Bold, ss, g.x(34.0), g.y(86.0), &pad_name, fade(theme::KHAKI, k_in));
        let note = tr("MANDO NEO GEO  ·  MONEDERO DEL MUEBLE MVS", "NEO GEO PAD  ·  MVS CABINET COIN SLOT");
        let nw = ui.width_at(Face::Regular, ss, note);
        ui.text_at(canvas, Face::Regular, ss, g.x(W - 34.0) - nw, g.y(86.0), note, fade(theme::HINT, k_in));

        // Controller and coin box: illustrations painted once per size.
        let k_pad = ease(t_open - 0.05, 0.35);
        let alpha = (255.0 * k_pad) as u8;
        for (name, area, make) in [("pad", art::PAD_AREA, art::pad as fn(f32) -> _), ("coin", art::COIN_AREA, art::coin)] {
            let dst = Rect::new(g.x(area.0), g.y(area.1), (area.2 * u).ceil().max(1.0) as u32, (area.3 * u).ceil().max(1.0) as u32);
            ui.image(canvas, name, dst, alpha, || make(u));
        }

        // Lettering printed on the plastic, as on the controller: "PAD A"... at
        // the top left of each button and SELECT and START below their keys.
        let print = Color::RGBA(226, 224, 216, (230.0 * k_pad) as u8);
        let ls = g.size(11.0);
        let (ll, _) = ui.line_at(Face::Bold, ls);
        // Labels to the left of each button, each one higher (as on the
        // controller).
        const OFF: [(f32, f32); 4] = [(-40.0, -3.0), (-45.0, -9.0), (-48.0, -10.0), (-53.0, -17.0)];
        for (k, &(bx, by)) in art::BUTTONS.iter().enumerate() {
            let label = ["PAD A", "PAD B", "PAD C", "PAD D"][k];
            let tw = ui.width_at(Face::Bold, ls, label);
            ui.text_at(canvas, Face::Bold, ls, g.x(bx + OFF[k].0) - tw / 2, g.y(by + OFF[k].1) - ll / 2, label, print);
        }
        let ps = g.size(11.0);
        for (k, &(px, py)) in art::PILLS.iter().enumerate() {
            let name = if k == 0 { "SELECT" } else { "START" };
            let tw = ui.width_at(Face::Bold, ps, name);
            ui.text_at(canvas, Face::Bold, ps, g.x(px) - tw / 2, g.y(py + 12.0), name, print);
        }
        // Marks of the four directions on the dust cover.
        for a in 0..4 {
            let (mx, my, dir) = marker(a);
            let c = if a == self.sel { theme::ACCENT } else { Color::RGBA(150, 150, 156, (220.0 * k_pad) as u8) };
            triangle(canvas, g.x(mx), g.y(my), g.s(6.0).max(3), dir, c);
        }

        // Lines from each card to its control, thin, as in a manual. They are
        // traced on opening and on choosing an action.
        let t_pick = self.picked.map_or(10.0, |t| t.elapsed().as_secs_f32());
        for a in 0..ACTIONS.len() {
            let path = leader(a);
            let sel = a == self.sel;
            let i = place(a).1;
            let grow = ease(t_open - 0.3 - i as f32 * 0.04, 0.4);
            let (grow, c, w) = if sel {
                (grow.min(ease(t_pick, 0.25)), theme::ACCENT, 2.0)
            } else {
                (grow, Color::RGBA(150, 140, 104, 200), 1.0)
            };
            if sel && grow < 1.0 {
                g.path(canvas, &path, 1.0, 1.0, Color::RGBA(150, 140, 104, 110));
            }
            g.path(canvas, &path, grow, w, c);
        }

        // Thin frame around the chosen control.
        let line = g.s(2.0).max(1);
        match self.sel {
            4..=7 => {
                let (bx, by) = art::BUTTONS[self.sel - 4];
                ring(canvas, g.x(bx), g.y(by), g.s(art::BUTTON_R + 6.0), line, theme::ACCENT);
            }
            8 | 9 => {
                let (px, py) = art::PILLS[9 - self.sel];
                let (hx, hy) = art::PILL_HALF;
                ui.outline(canvas, g.rect(px - hx - 6.0, py - hy - 6.0, 2.0 * hx + 12.0, 2.0 * hy + 12.0), line, theme::ACCENT);
            }
            10 => {
                let (sx, sy) = art::SLOT;
                let (hx, hy) = art::SLOT_HALF;
                ui.outline(canvas, g.rect(sx - hx - 5.0, sy - hy - 5.0, 2.0 * hx + 10.0, 2.0 * hy + 10.0), line, theme::ACCENT);
            }
            11 => {
                let (sx, sy) = art::SERVICE;
                ring(canvas, g.x(sx), g.y(sy), g.s(art::SERVICE_R + 7.0), line, theme::ACCENT);
            }
            _ => {}
        }

        // Areas for the mouse.
        let mut hits: Vec<(Rect, usize)> = Vec::new();
        let around = |x: f32, y: f32, r: f32| g.rect(x - r, y - r, 2.0 * r, 2.0 * r);
        for a in 0..4 {
            let (mx, my, _) = marker(a);
            hits.push((around(mx, my, 14.0), a));
        }
        for (k, &(bx, by)) in art::BUTTONS.iter().enumerate() {
            hits.push((around(bx, by, art::BUTTON_R + 4.0), 4 + k));
        }
        for (k, &(px, py)) in art::PILLS.iter().enumerate() {
            hits.push((g.rect(px - 26.0, py - 12.0, 52.0, 34.0), 9 - k));
        }
        hits.push((around(art::SLOT.0, art::SLOT.1, 32.0), 10));
        hits.push((around(art::SERVICE.0, art::SERVICE.1, 18.0), 11));

        // Cards: they come in from their side; on changing player, the text
        // comes in from the side of the new player.
        let (ns, vs) = (g.size(20.0), g.size(17.0));
        let (vl, _) = ui.line_at(Face::Regular, vs);
        let sw = self.switched.map_or((0, 1.0), |(t, d)| {
            let e = ease(t.elapsed().as_secs_f32(), 0.25);
            (((1.0 - e) * 40.0 * u * d as f32) as i32, e)
        });
        let blink = (t_open * 3.0).fract() < 0.6;
        for col in 0..2 {
            let list = if col == 0 { LEFT } else { RIGHT };
            for (row, &a) in list.iter().enumerate() {
                let q = ease(t_open - 0.12 - row as f32 * 0.04, 0.3);
                let dir = if col == 0 { -1.0 } else { 1.0 };
                let x0 = if col == 0 { 30.0 } else { 800.0 } + (1.0 - q) * 40.0 * dir;
                let r = g.rect(x0, slot_y(row) - 36.0, 270.0, 72.0);
                hits.push((r, a));
                let sel = a == self.sel;
                canvas.set_draw_color(fade(if sel { Color::RGB(64, 58, 26) } else { Color::RGB(34, 37, 26) }, q));
                let _ = canvas.fill_rect(r);
                ui.outline(canvas, r, b, fade(if sel { theme::ACCENT } else { Color::RGB(78, 76, 52) }, q));
                if sel {
                    canvas.set_draw_color(theme::ACCENT);
                    let nx = if col == 0 { r.x() } else { r.right() - g.s(7.0) };
                    let _ = canvas.fill_rect(Rect::new(nx, r.y(), g.s(7.0).max(3) as u32, r.height()));
                }
                let pad = g.s(18.0);
                let tx = r.x() + pad;
                let name = input::action_name(a);
                ui.text_at(canvas, Face::Bold, ns, tx, r.y() + g.s(10.0), name, fade(if sel { theme::ACCENT } else { theme::TEXT }, q));
                let binds = &cfg.players[self.player][a];
                let (mut text, color) = if self.capturing && sel {
                    (if blink { tr("PULSA TECLA, BOTÓN O EJE…", "PRESS A KEY, BUTTON OR AXIS…") } else { "" }.to_string(), theme::ACCENT)
                } else if binds.is_empty() {
                    (tr("SIN ASIGNAR", "NOT ASSIGNED").to_string(), theme::DISABLED)
                } else {
                    (binds.iter().map(|b| b.label()).collect::<Vec<_>>().join("  ·  "), theme::TEXT)
                };
                let room = r.width() as i32 - 2 * pad;
                while ui.width_at(Face::Regular, vs, &text) > room && text.chars().count() > 1 {
                    text.pop();
                    text.pop();
                    text.push('…');
                }
                let (dx, e) = if self.capturing && sel { (0, 1.0) } else { sw };
                ui.text_at(canvas, Face::Regular, vs, r.x() + pad + dx, r.bottom() - g.s(10.0) - vl, &text, fade(color, q * e));
            }
        }
        self.hits = hits;

        // Help.
        canvas.set_draw_color(Color::RGB(66, 66, 44));
        let _ = canvas.fill_rect(g.rect(24.0, 664.0, W - 48.0, 2.0));
        let hs = g.size(17.0);
        let (hl2, _) = ui.line_at(Face::Regular, hs);
        let help = if self.capturing {
            tr("Pulsa la tecla, botón o eje que quieras añadir    ·    Esc  cancelar", "Press the key, button or axis you want to add    ·    Esc  cancel")
        } else {
            tr("cursores / ratón  elegir   ·   Enter / (A)  añadir   ·   Supr / (X)  borrar   ·   F9  por defecto   ·   Tab / LB RB  jugador   ·   Esc / (B)  guardar y salir", "arrows / mouse  choose   ·   Enter / (A)  add   ·   Del / (X)  clear   ·   F9  defaults   ·   Tab / LB RB  player   ·   Esc / (B)  save and exit")
        };
        let hw = ui.width_at(Face::Regular, hs, help);
        ui.text_at(canvas, Face::Regular, hs, g.x(W / 2.0) - hw / 2, g.y(702.0) - hl2 / 2, help, fade(theme::HINT, k_in));
    }
}

/// Row of the cards (centre, in design units).
fn slot_y(row: usize) -> f32 {
    151.0 + 86.0 * row as f32
}

/// Mark of a stick direction (`a` = 0..4) inside the edge of the bowl: position
/// and where it points (0 up, 1 down, 2 left, 3 right).
fn marker(a: usize) -> (f32, f32, u8) {
    let (sx, sy) = art::STICK;
    let d = art::DISH - 8.0;
    match a {
        0 => (sx, sy - d, 0),
        1 => (sx, sy + d, 1),
        2 => (sx - d, sy, 2),
        _ => (sx + d, sy, 3),
    }
}

/// Path of the line from the card of `a` to the edge of its control (design
/// units): horizontal and vertical stretches that neither cross each other nor
/// go over other controls or labels.
fn leader(a: usize) -> Vec<(f32, f32)> {
    let (col, row) = place(a);
    let y = slot_y(row);
    let x = if col == 0 { 300.0 } else { 800.0 };
    let (sx, sy) = art::STICK;
    let r0 = art::DISH;
    let to = |tx: f32, ty: f32| vec![(x, y), (tx, y), (tx, ty)];
    let (b, r) = (art::BUTTONS, art::BUTTON_R);
    let (phx, phy) = art::PILL_HALF;
    match a {
        // Up: rises outside the bowl and arrives next to the arrow.
        0 => vec![(x, y), (sx - r0 - 28.0, y), (sx - r0 - 28.0, sy - r0 + 8.0), (sx - 10.0, sy - r0 + 8.0)],
        2 => vec![(x, y), (sx - r0 - 14.0, y), (sx - r0 - 14.0, sy), (sx - r0, sy)],
        1 => to(sx, sy + r0),
        3 => vec![(x, y), (sx + r0 + 8.0, y), (sx + r0 + 8.0, sy), (sx + r0, sy)],
        // A, B and C from below; D from the right.
        4 => to(b[0].0, b[0].1 + r),
        5 => to(b[1].0, b[1].1 + r),
        6 => to(b[2].0, b[2].1 + r),
        7 => vec![(x, y), (b[3].0 + r + 28.0, y), (b[3].0 + r + 28.0, b[3].1), (b[3].0 + r, b[3].1)],
        // SELECT from the left and START from above.
        9 => {
            let (px, py) = art::PILLS[0];
            vec![(x, y), (px - phx - 10.0, y), (px - phx - 10.0, py), (px - phx, py)]
        }
        8 => {
            let (px, py) = art::PILLS[1];
            to(px, py - phy)
        }
        10 => vec![(x, y), (art::SLOT.0 - art::SLOT_HALF.0, y)],
        _ => vec![(x, y), (art::SERVICE.0 + art::SERVICE_R + 3.0, y)],
    }
}

/// Conversion from design units to pixels.
struct G {
    ox: i32,
    oy: i32,
    u: f32,
}

impl G {
    fn x(&self, v: f32) -> i32 {
        self.ox + (v * self.u).round() as i32
    }
    fn y(&self, v: f32) -> i32 {
        self.oy + (v * self.u).round() as i32
    }
    fn s(&self, v: f32) -> i32 {
        (v * self.u).round() as i32
    }
    fn size(&self, v: f32) -> u32 {
        self.s(v).max(9) as u32
    }
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::new(self.x(x), self.y(y), self.s(w).max(1) as u32, self.s(h).max(1) as u32)
    }

    /// Draws fraction `k` (0..1) of the path, `w` units thick, with a dot at
    /// the start.
    fn path(&self, canvas: &mut WindowCanvas, pts: &[(f32, f32)], k: f32, w: f32, c: Color) {
        if k <= 0.0 {
            return;
        }
        let len: f32 = pts.windows(2).map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1)).sum();
        let mut left = len * k.min(1.0);
        let t = self.s(w).max(1);
        canvas.set_draw_color(c);
        disc(canvas, self.x(pts[0].0), self.y(pts[0].1), t + self.s(2.0), c);
        for p in pts.windows(2) {
            let ((x0, y0), (x1, y1)) = (p[0], p[1]);
            let l = (x1 - x0).hypot(y1 - y0);
            if left <= 0.0 || l == 0.0 {
                break;
            }
            let f = (left / l).min(1.0);
            let (x1, y1) = (x0 + (x1 - x0) * f, y0 + (y1 - y0) * f);
            left -= l;
            let (a, b) = ((self.x(x0), self.y(y0)), (self.x(x1), self.y(y1)));
            canvas.set_draw_color(c);
            if a.0 == b.0 || a.1 == b.1 {
                let r = Rect::new(a.0.min(b.0) - t / 2, a.1.min(b.1) - t / 2, ((a.0 - b.0).abs() + t) as u32, ((a.1 - b.1).abs() + t) as u32);
                let _ = canvas.fill_rect(r);
            } else {
                for o in -(t / 2)..=((t - 1) / 2) {
                    let _ = canvas.draw_line(Point::new(a.0, a.1 + o), Point::new(b.0, b.1 + o));
                    let _ = canvas.draw_line(Point::new(a.0 + o, a.1), Point::new(b.0 + o, b.1));
                }
            }
        }
    }
}

/// Filled triangle `h` pixels high that points up (0), down (1), left (2) or
/// right (3).
fn triangle(canvas: &mut WindowCanvas, cx: i32, cy: i32, h: i32, dir: u8, c: Color) {
    canvas.set_draw_color(c);
    for i in 0..=h {
        let half = i * 9 / 10;
        let (off, w) = (i - h / 2, 2 * half + 1);
        let r = match dir {
            0 => Rect::new(cx - half, cy + off, w as u32, 1),
            1 => Rect::new(cx - half, cy - off, w as u32, 1),
            2 => Rect::new(cx + off, cy - half, 1, w as u32),
            _ => Rect::new(cx - off, cy - half, 1, w as u32),
        };
        let _ = canvas.fill_rect(r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_has_a_place() {
        let mut all: Vec<usize> = LEFT.iter().chain(&RIGHT).copied().collect();
        all.sort();
        assert_eq!(all, (0..ACTIONS.len()).collect::<Vec<_>>());
        for a in 0..ACTIONS.len() {
            let (c, r) = place(a);
            assert_eq!(at(c, r), a);
            assert!(leader(a).len() >= 2);
        }
    }

    #[test]
    fn cursor_moves_inside_columns() {
        let mut m = Menu { sel: 0, ..Menu::default() };
        m.step(-1);
        assert_eq!(m.sel, 9); // UP → SELECT
        m.side();
        assert_eq!(m.sel, 8); // SELECT → START
        m.step(1);
        assert_eq!(m.sel, 7); // START → D
        m.step(-1);
        m.step(-1);
        assert_eq!(m.sel, 11); // START → SERVICE (wraps around)
    }
}

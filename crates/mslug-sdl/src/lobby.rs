//! `MULTIPLAYER` screen (beta): games for two over the local network.
//!
//! - List: the rooms found on the network by themselves (`mslug_core::lan`)
//!   and, on the right, the settings of the chosen one. `JOIN` enters with
//!   those settings; on leaving the game the user's own come back.
//! - `CREATE ROOM` opens the window to configure it: name, speed, lives,
//!   difficulty, weapon, cheats and network delay.
//! - Open room: waits for the second player.
//!
//! It only proposes; the main loop starts the game when [`Lobby::poll`] returns
//! a [`Joined`].

use crate::launcher::{cycle, stencil_title, Metrics, ValueAt, LEVELS, LIVES, WEAPONS};
use crate::ui::{ease, fade, theme, Face, Ui};
use mslug_core::lang::tr;
use mslug_core::trf;
use mslug_core::lan::{self, Browser, Host, JoinState, Joined, Joining};
use mslug_core::netplay::{region_name, weapon_name, RoomSettings, DELAYS, REGIONS};
use sdl2::keyboard::Keycode;
use sdl2::pixels::Color;
use sdl2::rect::Rect;
use sdl2::render::WindowCanvas;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum View {
    List,
    Config,
    Hosting,
    Joining,
}

/// Rows of the configuration window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CRow {
    Name,
    Speed,
    Region,
    Lives,
    Difficulty,
    Weapon,
    InfLives,
    InfBombs,
    InfAmmo,
    Invincible,
    SameChars,
    Delay,
}

const CROWS: [CRow; 12] = [
    CRow::Name,
    CRow::Speed,
    CRow::Region,
    CRow::Lives,
    CRow::Difficulty,
    CRow::Weapon,
    CRow::InfLives,
    CRow::InfBombs,
    CRow::InfAmmo,
    CRow::Invincible,
    CRow::SameChars,
    CRow::Delay,
];

fn crow_label(r: CRow) -> &'static str {
    match r {
        CRow::Name => tr("Nombre de la sala", "Room name"),
        CRow::Speed => tr("Velocidad", "Speed"),
        CRow::Region => tr("Región", "Region"),
        CRow::Lives => tr("Vidas al empezar", "Starting lives"),
        CRow::Difficulty => tr("Dificultad", "Difficulty"),
        CRow::Weapon => tr("Arma al empezar", "Starting weapon"),
        CRow::InfLives => tr("Vidas infinitas", "Infinite lives"),
        CRow::InfBombs => tr("Bombas infinitas", "Infinite bombs"),
        CRow::InfAmmo => tr("Munición infinita", "Infinite ammo"),
        CRow::Invincible => tr("Invencible", "Invincible"),
        CRow::SameChars => tr("Mismo personaje", "Same character"),
        CRow::Delay => tr("Retraso de red", "Network delay"),
    }
}

fn crow_help(r: CRow) -> &'static str {
    match r {
        CRow::Name => tr("Así aparece la sala al que busca. Escribe para cambiarlo.", "How the room appears to others. Type to change it."),
        CRow::Speed => tr("Fluida: CPU al doble, sin ralentizaciones. Precisa: la de la recreativa.", "Smooth: double CPU, no slowdowns. Accurate: the arcade speed."),
        CRow::Region => tr("País de la máquina para los dos: idioma, sangre, créditos y final. «BIOS» deja el de la BIOS cargada. En Japón hay sangre y un final distinto para dos jugadores.", "Machine country for both: language, blood, credits and ending. “BIOS” keeps the loaded BIOS one. Japan has blood and a different two-player ending."),
        CRow::Lives => tr("Vidas con las que empieza cada jugador. «BIOS» deja el ajuste de la máquina.", "Lives each player starts with. “BIOS” keeps the machine setting."),
        CRow::Difficulty => tr("Nivel de 1 (fácil) a 8 (difícil). «BIOS» deja el ajuste de la máquina.", "Level from 1 (easy) to 8 (hard). “BIOS” keeps the machine setting."),
        CRow::Weapon => tr("Arma con la que se empieza cada vida.", "Weapon you start each life with."),
        CRow::InfLives | CRow::InfBombs | CRow::InfAmmo | CRow::Invincible => tr("Truco para los dos jugadores.", "Cheat for both players."),
        CRow::SameChars => tr("Truco: al empezar, los dos pueden elegir el mismo soldado (dos Marco o dos Tarma). Sin él, si coinciden, se lo queda quien crea la sala.", "Cheat: both players can pick the same soldier (two Marcos or two Tarmas). Without it, if both want the same one, player 1 keeps it."),
        CRow::Delay => tr("Frames de margen para la red: más, más tolerante a una red lenta pero los mandos responden más tarde. En casa basta con 2-3.", "Frames of margin for the network: higher tolerates a slower network, but the controls respond later. At home 2-3 is enough."),
    }
}

/// What the screen asks of the launcher.
pub enum Out {
    Consumed,
    /// Go back to the main page.
    Back,
}

pub struct Lobby {
    view: View,
    view_t: Instant,
    browser: Option<Browser>,
    host: Option<Host>,
    joining: Option<Joining>,
    /// Name of the room being joined (to show it).
    joining_name: String,
    /// List: chosen room.
    sel: usize,
    /// The focus is on the buttons at the bottom, and on which one.
    on_buttons: bool,
    btn: usize,
    /// Configuration of the room being created. `--net-same`: the quick room
    /// allows choosing the same character.
    pub same_chars_default: bool,
    cfg: RoomSettings,
    cfg_set: bool,
    name: String,
    row: usize,
    note: Option<(String, Instant)>,
    mouse: (i32, i32),
    /// The user's own (game) settings as a starting point for the room.
    pub base: RoomSettings,
    /// Digests of the loaded ROM and of the port's code.
    pub rom: u64,
    pub code: u64,
    /// Address of this machine (on opening the room).
    ip: String,
}

impl Default for Lobby {
    fn default() -> Self {
        let who = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_default();
        let name = if who.is_empty() { tr("Sala de PC", "PC room").to_string() } else { trf!("Sala de {who}", "{who}'s room") };
        Lobby {
            view: View::List,
            view_t: Instant::now(),
            browser: None,
            host: None,
            joining: None,
            joining_name: String::new(),
            sel: 0,
            on_buttons: false,
            btn: 0,
            cfg: RoomSettings::default(),
            same_chars_default: false,
            cfg_set: false,
            name: lan::truncate(&name, lan::NAME_MAX).to_string(),
            row: 0,
            note: None,
            mouse: (-1, -1),
            base: RoomSettings::default(),
            rom: 0,
            code: 0,
            ip: String::new(),
        }
    }
}

/// Positions of the screen.
struct Layout {
    panel: Rect,
    header: Rect,
    /// List or rows of the configuration.
    rows: Vec<Rect>,
    /// Details column (list) or help column (configuration).
    side: Option<Rect>,
    buttons: Vec<Rect>,
    footer: Rect,
}

impl Lobby {
    /// On entering the screen: starts searching.
    pub fn open(&mut self) {
        self.set_view(View::List);
        self.on_buttons = false;
        self.btn = 0;
        if self.browser.is_none() {
            match Browser::new() {
                Ok(b) => self.browser = Some(b),
                Err(e) => self.note(trf!("No se puede buscar salas: {e}", "Cannot search for rooms: {e}")),
            }
        }
    }

    /// Closes everything (rooms, search and connections).
    pub fn close(&mut self) {
        self.browser = None;
        self.host = None;
        self.joining = None;
        self.view = View::List;
    }

    fn set_view(&mut self, v: View) {
        self.view = v;
        self.view_t = Instant::now();
        self.on_buttons = matches!(v, View::Hosting | View::Joining);
        self.btn = 0;
    }

    pub fn note(&mut self, msg: impl Into<String>) {
        self.note = Some((msg.into(), Instant::now()));
    }

    /// Opens the room with the user's own settings (`--net-host`).
    pub fn host_now(&mut self) {
        self.cfg = self.base;
        self.cfg.same_chars = self.same_chars_default;
        self.open_room();
    }

    /// Joins the room at `addr` (`--net-join`), without searching for it.
    pub fn join_addr(&mut self, addr: &str) {
        use std::net::ToSocketAddrs;
        let a = if addr.contains(':') { addr.to_string() } else { format!("{addr}:{}", lan::GAME_PORT) };
        match a.to_socket_addrs().ok().and_then(|mut i| i.next()) {
            Some(sa) => match Joining::start(sa, self.rom, self.code) {
                Ok(j) => {
                    self.joining = Some(j);
                    self.joining_name = sa.to_string();
                    self.set_view(View::Joining);
                }
                Err(e) => self.note(trf!("No se puede conectar con {sa}: {e}", "Cannot connect to {sa}: {e}")),
            },
            None => self.note(trf!("Dirección no válida: {addr}", "Invalid address: {addr}")),
        }
    }

    /// Network: search, room and join. Returns the game when it starts.
    pub fn poll(&mut self) -> Option<Joined> {
        if self.view == View::List {
            if let Some(b) = &mut self.browser {
                b.poll();
                self.sel = self.sel.min(b.rooms().len().saturating_sub(1));
            }
        }
        if let Some(h) = &mut self.host {
            if let Some(j) = h.poll() {
                self.host = None;
                self.set_view(View::List);
                return Some(j);
            }
        }
        if let Some(j) = self.joining.take() {
            let (next, st) = j.poll();
            self.joining = next;
            match st {
                JoinState::Waiting => {}
                JoinState::Joined(j) => {
                    self.set_view(View::List);
                    return Some(j);
                }
                JoinState::Rejected(r) => {
                    self.note(r.text());
                    self.set_view(View::List);
                }
                JoinState::Failed(e) => {
                    self.note(e);
                    self.set_view(View::List);
                }
            }
        }
        None
    }

    fn rooms(&self) -> &[lan::Found] {
        self.browser.as_ref().map_or(&[], |b| b.rooms())
    }

    fn buttons(&self) -> Vec<&'static str> {
        match self.view {
            View::List => vec![tr("CREAR SALA", "CREATE ROOM"), tr("UNIRSE", "JOIN"), tr("VOLVER", "BACK")],
            View::Config => vec![tr("ABRIR SALA", "OPEN ROOM"), tr("CANCELAR", "CANCEL")],
            View::Hosting => vec![tr("CERRAR SALA", "CLOSE ROOM")],
            View::Joining => vec![tr("CANCELAR", "CANCEL")],
        }
    }

    fn button_ok(&self, i: usize) -> bool {
        match (self.view, i) {
            (View::List, 1) => self.rooms().get(self.sel).is_some_and(|r| r.info.problem(self.rom, self.code).is_none()),
            _ => true,
        }
    }

    fn join(&mut self) {
        let Some(r) = self.rooms().get(self.sel).cloned() else { return };
        if let Some(p) = r.info.problem(self.rom, self.code) {
            self.note(p.text());
            return;
        }
        match Joining::start(r.addr, self.rom, self.code) {
            Ok(j) => {
                self.joining = Some(j);
                self.joining_name = r.info.name.clone();
                self.set_view(View::Joining);
            }
            Err(e) => self.note(trf!("No se puede conectar con {}: {e}", "Cannot connect to {}: {e}", r.addr)),
        }
    }

    fn open_config(&mut self) {
        if !self.cfg_set {
            self.cfg = self.base;
        }
        self.row = 0;
        self.set_view(View::Config);
    }

    fn open_room(&mut self) {
        self.cfg_set = true;
        if self.name.trim().is_empty() {
            self.name = tr("Sala", "Room").to_string();
        }
        match Host::open(&self.name, self.cfg, self.rom, self.code) {
            Ok(h) => {
                self.host = Some(h);
                self.ip = lan::local_ip().map_or(tr("esta máquina", "this machine").to_string(), |ip| ip.to_string());
                self.set_view(View::Hosting);
            }
            Err(e) => self.note(trf!("No se puede abrir la sala (puerto {}): {e}", "Cannot open the room (port {}): {e}", lan::GAME_PORT)),
        }
    }

    fn press(&mut self, i: usize) -> Out {
        if !self.button_ok(i) {
            if self.view == View::List && i == 1 {
                if let Some(r) = self.rooms().get(self.sel) {
                    if let Some(p) = r.info.problem(self.rom, self.code) {
                        let t = p.text();
                        self.note(t);
                    }
                } else {
                    self.note(tr("Elige antes una sala de la lista.", "Choose a room from the list first."));
                }
            }
            return Out::Consumed;
        }
        match (self.view, i) {
            (View::List, 0) => self.open_config(),
            (View::List, 1) => self.join(),
            (View::List, _) => return Out::Back,
            (View::Config, 0) => self.open_room(),
            (View::Config, _) => {
                self.cfg_set = true;
                self.set_view(View::List);
            }
            (View::Hosting, _) => {
                self.host = None;
                self.set_view(View::List);
            }
            (View::Joining, _) => {
                self.joining = None;
                self.set_view(View::List);
            }
        }
        Out::Consumed
    }

    /// Changes the value of a configuration row.
    fn change(&mut self, r: CRow, d: i32) {
        let t = &mut self.cfg.tweaks;
        match r {
            CRow::Name => {}
            CRow::Speed => self.cfg.fluid ^= true,
            CRow::Region => self.cfg.region = cycle(&REGIONS, self.cfg.region, d),
            CRow::Lives => t.lives = cycle(&LIVES, t.lives, d),
            CRow::Difficulty => t.difficulty = cycle(&LEVELS, t.difficulty, d),
            CRow::Weapon => {
                let w = cycle(&WEAPONS, t.weapon.unwrap_or(0), d);
                t.weapon = (w != 0).then_some(w);
            }
            CRow::InfLives => t.infinite_lives ^= true,
            CRow::InfBombs => t.infinite_bombs ^= true,
            CRow::InfAmmo => t.infinite_ammo ^= true,
            CRow::Invincible => t.invincible ^= true,
            CRow::SameChars => self.cfg.same_chars ^= true,
            CRow::Delay => self.cfg.delay = cycle(&DELAYS, self.cfg.delay, d),
        }
    }

    fn crow_value(&self, r: CRow) -> String {
        let t = &self.cfg.tweaks;
        let yes = |b: bool| if b { tr("Sí", "Yes") } else { "No" }.to_string();
        match r {
            CRow::Name => self.name.clone(),
            CRow::Speed => if self.cfg.fluid { tr("Fluida", "Smooth") } else { tr("Precisa", "Accurate") }.to_string(),
            CRow::Region => region_name(self.cfg.region).to_string(),
            CRow::Lives => t.lives.map_or("BIOS".to_string(), |n| n.to_string()),
            CRow::Difficulty => t.difficulty.map_or("BIOS".to_string(), |n| trf!("Nivel {}", "Level {}", n + 1)),
            CRow::Weapon => weapon_name(t.weapon.unwrap_or(0)).to_string(),
            CRow::InfLives => yes(t.infinite_lives),
            CRow::InfBombs => yes(t.infinite_bombs),
            CRow::InfAmmo => yes(t.infinite_ammo),
            CRow::Invincible => yes(t.invincible),
            CRow::SameChars => yes(self.cfg.same_chars),
            CRow::Delay => format!("{} frames", self.cfg.delay),
        }
    }

    /// Number of elements in the view's list (rooms or rows).
    fn count(&self) -> usize {
        match self.view {
            View::List => self.rooms().len(),
            View::Config => CROWS.len(),
            _ => 0,
        }
    }

    /// Key (or pad button already translated).
    pub fn key(&mut self, k: Keycode) -> Out {
        let n = self.count();
        let nb = self.buttons().len();
        match k {
            Keycode::Escape => {
                return match self.view {
                    View::List => Out::Back,
                    _ => self.press(nb - 1),
                }
            }
            Keycode::Backspace if self.view == View::Config && !self.on_buttons && CROWS[self.row] == CRow::Name => {
                self.name.pop();
            }
            Keycode::Backspace if self.view == View::List => return Out::Back,
            Keycode::Up => {
                if self.on_buttons {
                    if n > 0 && matches!(self.view, View::List | View::Config) {
                        self.on_buttons = false;
                    }
                } else {
                    self.cur_step(-1);
                }
            }
            Keycode::Down => {
                if !self.on_buttons {
                    let i = self.cur();
                    if i + 1 >= n {
                        self.on_buttons = true;
                    } else {
                        self.cur_step(1);
                    }
                }
            }
            Keycode::Left | Keycode::Right => {
                let d = if k == Keycode::Left { -1 } else { 1 };
                if self.on_buttons {
                    self.btn = (self.btn as i32 + d).rem_euclid(nb as i32) as usize;
                } else if self.view == View::Config {
                    self.change(CROWS[self.row], d);
                }
            }
            Keycode::Return | Keycode::KpEnter | Keycode::Space => {
                if self.on_buttons || n == 0 {
                    let b = if self.on_buttons { self.btn } else { 0 };
                    return self.press(b);
                }
                match self.view {
                    View::List => self.join(),
                    View::Config if CROWS[self.row] != CRow::Name => self.change(CROWS[self.row], 1),
                    // On the name, Enter goes to "OPEN ROOM".
                    View::Config => {
                        self.on_buttons = true;
                        self.btn = 0;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        Out::Consumed
    }

    fn cur(&self) -> usize {
        if self.view == View::Config {
            self.row
        } else {
            self.sel
        }
    }

    fn cur_step(&mut self, d: i32) {
        let n = self.count() as i32;
        if n == 0 {
            return;
        }
        let v = (self.cur() as i32 + d).clamp(0, n - 1) as usize;
        if self.view == View::Config {
            self.row = v;
        } else {
            self.sel = v;
        }
    }

    /// Typed text (for the room's name).
    pub fn text(&mut self, s: &str) {
        if self.view == View::Config && !self.on_buttons && CROWS[self.row] == CRow::Name {
            for c in s.chars().filter(|c| !c.is_control()) {
                let mut t = self.name.clone();
                t.push(c);
                if t.len() <= lan::NAME_MAX {
                    self.name = t;
                }
            }
        }
    }

    pub fn mouse_move(&mut self, p: (i32, i32), ui: &mut Ui, w: u32, h: u32) {
        self.mouse = p;
        let l = self.layout(ui, w, h);
        if let Some(i) = l.rows.iter().position(|r| r.contains_point(p)) {
            self.on_buttons = false;
            if self.view == View::Config {
                self.row = i;
            } else {
                self.sel = i;
            }
        } else if let Some(i) = l.buttons.iter().position(|r| r.contains_point(p)) {
            self.on_buttons = true;
            self.btn = i;
        }
    }

    pub fn click(&mut self, p: (i32, i32), right: bool, ui: &mut Ui, w: u32, h: u32) -> Out {
        let l = self.layout(ui, w, h);
        if right {
            return match self.view {
                View::Config => {
                    if let Some(i) = l.rows.iter().position(|r| r.contains_point(p)) {
                        self.row = i;
                        self.change(CROWS[i], -1);
                        return Out::Consumed;
                    }
                    self.key(Keycode::Escape)
                }
                _ => self.key(Keycode::Escape),
            };
        }
        if let Some(i) = l.buttons.iter().position(|r| r.contains_point(p)) {
            self.on_buttons = true;
            self.btn = i;
            return self.press(i);
        }
        if let Some(i) = l.rows.iter().position(|r| r.contains_point(p)) {
            self.on_buttons = false;
            match self.view {
                View::Config => {
                    self.row = i;
                    let d = if CROWS[i] == CRow::Name { 1 } else { self.arrow_dir(ui, &Metrics::new(w, h), l.rows[i], CROWS[i], p.0) };
                    self.change(CROWS[i], d);
                }
                View::List => {
                    // Click on the chosen one: join.
                    if self.sel == i {
                        self.join();
                    }
                    self.sel = i;
                }
                _ => {}
            }
            return Out::Consumed;
        }
        if !l.panel.contains_point(p) && self.view == View::List {
            return Out::Back;
        }
        Out::Consumed
    }

    /// Where the value of a configuration row goes with its arrows.
    fn value_at(&self, ui: &mut Ui, m: &Metrics, rc: Rect, r: CRow) -> ValueAt {
        let size = m.size(20.0);
        let lw = ui.width_at(Face::Bold, size, &crow_label(r).to_uppercase());
        ValueAt::place(ui, m, rc, lw, size, self.crow_value(r))
    }

    /// Direction of a click at `x`: -1 on ‹ or next to it, +1 elsewhere.
    fn arrow_dir(&self, ui: &mut Ui, m: &Metrics, rc: Rect, r: CRow, x: i32) -> i32 {
        let v = self.value_at(ui, m, rc, r);
        if (v.left..v.mid).contains(&x) {
            -1
        } else {
            1
        }
    }

    fn layout(&self, ui: &mut Ui, w: u32, h: u32) -> Layout {
        let m = Metrics::new(w, h);
        let small = matches!(self.view, View::Config | View::Hosting | View::Joining);
        let pw = if small { m.px(1000.0).min(w as i32 - m.px(60.0)) } else { m.px(1240.0).min(w as i32 - m.px(60.0)) };
        let ph = (h as i32 - m.px(60.0)).max(m.px(300.0));
        let ph = if self.view == View::Joining { m.px(360.0).min(ph) } else { ph };
        let panel = Rect::new((w as i32 - pw) / 2, (h as i32 - ph) / 2, pw as u32, ph as u32);
        let b = m.px(2.0).max(1);
        let header = Rect::new(panel.x() + b, panel.y() + b, panel.width() - 2 * b as u32, m.px(72.0) as u32);
        let footer_h = m.px(78.0);
        let footer = Rect::new(header.x(), panel.bottom() - b - footer_h, header.width(), footer_h as u32);
        // Buttons to the right of the footer.
        let bs = m.size(22.0);
        let bh = m.px(48.0);
        let mut x = footer.right() - m.px(24.0);
        let mut buttons: Vec<Rect> = self
            .buttons()
            .iter()
            .rev()
            .map(|t| {
                let bw = ui.width_at(Face::Bold, bs, t) + m.px(48.0);
                x -= bw;
                let r = Rect::new(x, footer.y() + (footer_h - bh) / 2, bw as u32, bh as u32);
                x -= m.px(12.0);
                r
            })
            .collect();
        buttons.reverse();
        let top = header.bottom() + m.px(20.0);
        let left = panel.x() + m.px(28.0);
        let inner = panel.width() as i32 - m.px(56.0);
        let avail = footer.y() - top - m.px(12.0);
        let (rows, side) = match self.view {
            View::List => {
                let lw = inner * 52 / 100;
                let rh = m.px(70.0);
                let rows = (0..self.rooms().len())
                    .map(|i| Rect::new(left, top + m.px(34.0) + i as i32 * (rh + m.px(8.0)), lw as u32, rh as u32))
                    .filter(|r| r.bottom() <= footer.y())
                    .collect();
                let sx = left + lw + m.px(40.0);
                (rows, Some(Rect::new(sx, top, (panel.right() - m.px(28.0) - sx) as u32, avail.max(10) as u32)))
            }
            View::Config => {
                let lw = inner * 60 / 100;
                let rh = (avail / CROWS.len() as i32 - m.px(6.0)).clamp(m.px(30.0), m.px(46.0));
                let rows = (0..CROWS.len()).map(|i| Rect::new(left, top + i as i32 * (rh + m.px(6.0)), lw as u32, rh as u32)).collect();
                let sx = left + lw + m.px(36.0);
                (rows, Some(Rect::new(sx, top, (panel.right() - m.px(28.0) - sx) as u32, avail.max(10) as u32)))
            }
            _ => (Vec::new(), Some(Rect::new(left, top, inner as u32, avail.max(10) as u32))),
        };
        Layout { panel, header, rows, side, buttons, footer }
    }

    pub fn draw(&mut self, canvas: &mut WindowCanvas, ui: &mut Ui, w: u32, h: u32) {
        let m = Metrics::new(w, h);
        let l = self.layout(ui, w, h);
        let t_in = self.view_t.elapsed().as_secs_f32();
        let k = ease(t_in, 0.3);
        canvas.set_draw_color(Color::RGBA(0, 0, 0, (130.0 * k) as u8));
        let _ = canvas.fill_rect(Rect::new(0, 0, w, h));
        let lift = ((1.0 - k) * m.px(36.0) as f32) as i32;
        canvas.set_viewport(Rect::new(0, lift, w, h));
        let b = m.px(2.0).max(1);
        ui.plate(canvas, l.panel, b, theme::BORDER, Color::RGBA(24, 26, 18, 248));
        canvas.set_draw_color(Color::RGBA(14, 15, 10, 255));
        let _ = canvas.fill_rect(l.header);
        let march = (t_in * m.px(12.0) as f32) as i32;
        ui.hazard_shift(canvas, Rect::new(l.header.x(), l.header.bottom() - m.px(6.0), l.header.width(), m.px(6.0).max(3) as u32), m.px(10.0), theme::ACCENT, theme::INK, march);
        let title = match self.view {
            View::List => tr("MULTIJUGADOR", "MULTIPLAYER"),
            View::Config => tr("CONFIGURAR SALA", "ROOM SETUP"),
            View::Hosting => tr("SALA ABIERTA", "ROOM OPEN"),
            View::Joining => tr("ENTRANDO", "JOINING"),
        };
        let ts = m.size(40.0);
        let (tl, _) = ui.line_at(Face::Stencil, ts);
        stencil_title(canvas, ui, l.header.x() + m.px(24.0), l.header.y() + (l.header.height() as i32 - m.px(6.0) - tl) / 2, ts, title, k);
        // "BETA" label.
        let bs = m.size(16.0);
        let tw = ui.width_at(Face::Stencil, ts, title);
        let (bl, _) = ui.line_at(Face::Bold, bs);
        let bw = ui.width_at(Face::Bold, bs, "BETA") + m.px(16.0);
        let br = Rect::new(l.header.x() + m.px(40.0) + tw, l.header.y() + (l.header.height() as i32 - bl) / 2 - m.px(4.0), bw as u32, (bl + m.px(6.0)) as u32);
        canvas.set_draw_color(theme::ACCENT);
        let _ = canvas.fill_rect(br);
        ui.text_at(canvas, Face::Bold, bs, br.x() + m.px(8.0), br.y() + m.px(3.0), "BETA", theme::INK);

        match self.view {
            View::List => self.draw_list(canvas, ui, &m, &l),
            View::Config => self.draw_config(canvas, ui, &m, &l),
            View::Hosting => self.draw_hosting(canvas, ui, &m, &l),
            View::Joining => self.draw_joining(canvas, ui, &m, &l),
        }

        // Footer with the buttons.
        canvas.set_draw_color(Color::RGB(66, 66, 44));
        let _ = canvas.fill_rect(Rect::new(l.footer.x(), l.footer.y(), l.footer.width(), b as u32));
        let hs = m.size(17.0);
        let (hl, _) = ui.line_at(Face::Regular, hs);
        let help = match self.view {
            View::List => tr("cursores  elegir    ·    Enter  aceptar    ·    Esc  volver", "arrows  choose    ·    Enter  accept    ·    Esc  back"),
            View::Config => tr("cursores  elegir y cambiar    ·    escribe  nombre    ·    Esc  cancelar", "arrows  choose and change    ·    type  name    ·    Esc  cancel"),
            _ => tr("Esc  cancelar", "Esc  cancel"),
        };
        if l.buttons.first().is_none_or(|r| l.footer.x() + m.px(24.0) + ui.width_at(Face::Regular, hs, help) < r.x()) {
            ui.text_at(canvas, Face::Regular, hs, l.footer.x() + m.px(24.0), l.footer.y() + (l.footer.height() as i32 - hl) / 2, help, theme::HINT);
        }
        let bs = m.size(22.0);
        let (bl, _) = ui.line_at(Face::Bold, bs);
        for (i, (t, r)) in self.buttons().iter().zip(&l.buttons).enumerate() {
            let ok = self.button_ok(i);
            let sel = self.on_buttons && self.btn == i;
            let hot = r.contains_point(self.mouse);
            if sel && ok {
                canvas.set_draw_color(theme::ACCENT);
                let _ = canvas.fill_rect(*r);
            } else {
                ui.outline(canvas, *r, b, if !ok { theme::DISABLED } else if hot || sel { theme::ACCENT } else { theme::BORDER });
            }
            let c = if !ok {
                theme::DISABLED
            } else if sel {
                theme::INK
            } else {
                theme::TEXT
            };
            let tw = ui.width_at(Face::Bold, bs, t);
            ui.text_at(canvas, Face::Bold, bs, r.x() + (r.width() as i32 - tw) / 2, r.y() + (r.height() as i32 - bl) / 2, t, c);
        }

        // Notice at the bottom, above the footer.
        if let Some((n, t0)) = &self.note {
            let e = t0.elapsed().as_secs_f32();
            if e < 7.0 {
                let ns = m.size(19.0);
                let (nl, _) = ui.line_at(Face::Regular, ns);
                let maxw = (l.panel.width() as i32 - m.px(120.0)).min(m.px(760.0));
                let lines = ui.wrap(Face::Regular, ns, n, maxw);
                let tw = lines.iter().map(|t| ui.width_at(Face::Regular, ns, t)).max().unwrap_or(0);
                let bw = tw + m.px(44.0);
                let bh = nl * lines.len() as i32 + m.px(20.0);
                let a = ease(e, 0.25) * (1.0 - ((e - 6.5) / 0.5).clamp(0.0, 1.0));
                let r = Rect::new(l.panel.x() + (l.panel.width() as i32 - bw) / 2, l.footer.y() - m.px(14.0) - bh, bw as u32, bh as u32);
                canvas.set_draw_color(fade(Color::RGB(20, 21, 14), a));
                let _ = canvas.fill_rect(r);
                ui.outline(canvas, r, b, fade(theme::ACCENT, a));
                ui.hazard(canvas, Rect::new(r.x(), r.y(), m.px(8.0).max(4) as u32, r.height()), m.px(6.0), fade(theme::ACCENT, a), fade(theme::INK, a));
                for (i, t) in lines.iter().enumerate() {
                    ui.text_at(canvas, Face::Regular, ns, r.x() + m.px(26.0), r.y() + m.px(10.0) + i as i32 * nl, t, fade(theme::TEXT, a));
                }
            }
        }
        canvas.set_viewport(None);
    }

    /// Settings in two columns ("label value") from `y`; returns the final y.
    fn draw_settings(&self, canvas: &mut WindowCanvas, ui: &mut Ui, m: &Metrics, s: &RoomSettings, x: i32, mut y: i32, w: i32, a: f32) -> i32 {
        let ls = m.size(19.0);
        let (ll, _) = ui.line_at(Face::Regular, ls);
        for (k, v) in s.describe() {
            ui.text_at(canvas, Face::Regular, ls, x, y, k, fade(theme::HINT, a));
            let vw = ui.width_at(Face::Bold, ls, &v);
            ui.text_at(canvas, Face::Bold, ls, x + w - vw, y, &v, fade(theme::TEXT, a));
            y += ll + m.px(6.0);
            canvas.set_draw_color(fade(Color::RGB(48, 50, 34), a));
            let _ = canvas.fill_rect(Rect::new(x, y - m.px(3.0), w as u32, 1));
        }
        y
    }

    fn draw_list(&mut self, canvas: &mut WindowCanvas, ui: &mut Ui, m: &Metrics, l: &Layout) {
        let b = m.px(2.0).max(1);
        let t = self.view_t.elapsed().as_secs_f32();
        let ss = m.size(20.0);
        let lx = l.rows.first().map_or(l.panel.x() + m.px(28.0), |r| r.x());
        let top = l.header.bottom() + m.px(20.0);
        ui.text_at(canvas, Face::Stencil, ss, lx, top, tr("SALAS EN LA RED", "ROOMS ON THE NETWORK"), theme::KHAKI);
        let rooms: Vec<lan::Found> = self.rooms().to_vec();
        if rooms.is_empty() {
            let dots = ".".repeat(1 + (t * 2.0) as usize % 3);
            let fs = m.size(22.0);
            let mut y = top + m.px(60.0);
            ui.text_at(canvas, Face::Bold, fs, lx, y, &trf!("Buscando salas{dots}", "Searching for rooms{dots}"), theme::TEXT);
            y += m.px(44.0);
            let lw = l.side.map_or(m.px(500.0), |s| s.x() - lx - m.px(40.0));
            for line in ui.wrap(Face::Regular, m.size(19.0), tr("Las salas de esta red aparecen solas (también la de otra ventana de este PC o la del PC desde el emulador de Android). Para jugar, uno crea la sala y el otro se une.", "Rooms on this network show up by themselves (also one from another window on this PC, or the PC's from the Android emulator). To play, one creates the room and the other joins."), lw) {
                ui.text_at(canvas, Face::Regular, m.size(19.0), lx, y, &line, theme::HINT);
                y += ui.line_at(Face::Regular, m.size(19.0)).0 + m.px(4.0);
            }
        }
        let ns = m.size(23.0);
        let is = m.size(17.0);
        let (nl, _) = ui.line_at(Face::Bold, ns);
        let (il, _) = ui.line_at(Face::Regular, is);
        for (i, (f, r)) in rooms.iter().zip(&l.rows).enumerate() {
            let q = ease(t - 0.05 * i as f32, 0.25);
            let sel = i == self.sel && !self.on_buttons;
            canvas.set_draw_color(fade(if sel { Color::RGBA(242, 190, 44, 34) } else { Color::RGB(34, 37, 26) }, q));
            let _ = canvas.fill_rect(*r);
            ui.outline(canvas, *r, b, fade(if sel { theme::ACCENT } else { Color::RGB(66, 66, 44) }, q));
            if sel {
                canvas.set_draw_color(theme::ACCENT);
                let _ = canvas.fill_rect(Rect::new(r.x(), r.y(), m.px(7.0).max(3) as u32, r.height()));
            }
            let problem = f.info.problem(self.rom, self.code);
            let y0 = r.y() + (r.height() as i32 - nl - il - m.px(2.0)) / 2;
            ui.text_at(canvas, Face::Bold, ns, r.x() + m.px(22.0), y0, &f.info.name, fade(if sel { theme::ACCENT } else { theme::TEXT }, q));
            let sub = format!("{} · {}", f.addr.ip(), if f.info.settings.fluid { tr("Fluida", "Smooth") } else { tr("Precisa", "Accurate") });
            ui.text_at(canvas, Face::Regular, is, r.x() + m.px(22.0), y0 + nl + m.px(2.0), &sub, fade(theme::HINT, q));
            let (chip, c) = match problem {
                None => (tr("LIBRE", "OPEN"), theme::OK),
                Some(mslug_core::netplay::Reject::Full) => (tr("LLENA", "FULL"), theme::DISABLED),
                Some(mslug_core::netplay::Reject::Rom) => (tr("OTRA ROM", "OTHER ROM"), theme::RED),
                Some(_) => (tr("OTRA VERSIÓN", "OTHER VERSION"), theme::RED),
            };
            let cs = m.size(15.0);
            let (cl, _) = ui.line_at(Face::Bold, cs);
            let cw = ui.width_at(Face::Bold, cs, chip) + m.px(16.0);
            let cr = Rect::new(r.right() - m.px(16.0) - cw, r.y() + (r.height() as i32 - cl - m.px(6.0)) / 2, cw as u32, (cl + m.px(6.0)) as u32);
            canvas.set_draw_color(fade(c, q));
            let _ = canvas.fill_rect(cr);
            ui.text_at(canvas, Face::Bold, cs, cr.x() + m.px(8.0), cr.y() + m.px(3.0), chip, fade(theme::INK, q));
        }
        // Details of the chosen one.
        let Some(d) = l.side else { return };
        canvas.set_draw_color(theme::BORDER);
        let _ = canvas.fill_rect(Rect::new(d.x() - m.px(20.0), l.header.bottom(), b as u32, (l.footer.y() - l.header.bottom()) as u32));
        let Some(f) = rooms.get(self.sel) else {
            let mut y = d.y();
            ui.text_at(canvas, Face::Stencil, m.size(24.0), d.x(), y, tr("AJUSTES DE LA SALA", "ROOM SETTINGS"), theme::TEXT);
            y += m.px(46.0);
            for line in ui.wrap(Face::Regular, m.size(19.0), tr("Al elegir una sala aparecen aquí sus ajustes. Al unirte juegas con ellos; al salir de la partida vuelves a tener los tuyos.", "When you choose a room its settings appear here. You play with them when you join, and get yours back when you leave."), d.width() as i32) {
                ui.text_at(canvas, Face::Regular, m.size(19.0), d.x(), y, &line, theme::HINT);
                y += ui.line_at(Face::Regular, m.size(19.0)).0 + m.px(4.0);
            }
            return;
        };
        let mut y = d.y();
        let hs = m.size(26.0);
        for line in ui.wrap(Face::Stencil, hs, &f.info.name.to_uppercase(), d.width() as i32) {
            ui.text_at(canvas, Face::Stencil, hs, d.x(), y, &line, theme::TEXT);
            y += ui.line_at(Face::Stencil, hs).0;
        }
        ui.text_at(canvas, Face::Bold, m.size(18.0), d.x(), y + m.px(4.0), &format!("{}  ·  {}", f.addr, if f.info.full { tr("2/2 jugadores", "2/2 players") } else { tr("1/2 jugadores", "1/2 players") }), theme::KHAKI);
        y += m.px(40.0);
        y = self.draw_settings(canvas, ui, m, &f.info.settings, d.x(), y, d.width() as i32, 1.0);
        y += m.px(10.0);
        let msg = match f.info.problem(self.rom, self.code) {
            Some(p) => (p.text(), theme::ACCENT),
            None => (tr("Al unirte juegas con estos ajustes; al salir vuelves a tener los tuyos.", "You play with these settings when you join, and get yours back when you leave."), theme::HINT),
        };
        for line in ui.wrap(Face::Regular, m.size(18.0), msg.0, d.width() as i32) {
            if y > l.footer.y() - m.px(30.0) {
                break;
            }
            ui.text_at(canvas, Face::Regular, m.size(18.0), d.x(), y, &line, msg.1);
            y += ui.line_at(Face::Regular, m.size(18.0)).0 + m.px(2.0);
        }
    }

    fn draw_config(&mut self, canvas: &mut WindowCanvas, ui: &mut Ui, m: &Metrics, l: &Layout) {
        let b = m.px(2.0).max(1);
        let t = self.view_t.elapsed().as_secs_f32();
        let ls = m.size(20.0);
        let (ll, _) = ui.line_at(Face::Bold, ls);
        for (i, (&r, rc)) in CROWS.iter().zip(&l.rows).enumerate() {
            let q = ease(t - 0.03 * i as f32, 0.25);
            let sel = i == self.row && !self.on_buttons;
            canvas.set_draw_color(fade(if sel { Color::RGBA(242, 190, 44, 34) } else { Color::RGB(34, 37, 26) }, q));
            let _ = canvas.fill_rect(*rc);
            ui.outline(canvas, *rc, b, fade(if sel { theme::ACCENT } else { Color::RGB(66, 66, 44) }, q));
            if sel {
                canvas.set_draw_color(theme::ACCENT);
                let _ = canvas.fill_rect(Rect::new(rc.x(), rc.y(), m.px(7.0).max(3) as u32, rc.height()));
            }
            let ty = rc.y() + (rc.height() as i32 - ll) / 2;
            let tc = if sel { theme::ACCENT } else { theme::TEXT };
            ui.text_at(canvas, Face::Bold, ls, rc.x() + m.px(20.0), ty, &crow_label(r).to_uppercase(), fade(tc, q));
            let mut v = self.crow_value(r);
            let right = rc.right() - m.px(18.0);
            if r == CRow::Name {
                if sel && (t * 2.0) as i32 % 2 == 0 {
                    v.push('_');
                }
                let vw = ui.width_at(Face::Regular, ls, &v);
                ui.text_at(canvas, Face::Regular, ls, right - vw, ty, &v, fade(tc, q));
            } else if sel {
                let at = self.value_at(ui, m, *rc, r);
                ui.text_at(canvas, Face::Regular, ls, at.next, ty, "›", tc);
                ui.text_at(canvas, Face::Regular, ls, at.x, ty, &at.text, tc);
                ui.text_at(canvas, Face::Regular, ls, at.prev, ty, "‹", tc);
            } else {
                let vw = ui.width_at(Face::Regular, ls, &v);
                ui.text_at(canvas, Face::Regular, ls, right - vw, ty, &v, fade(theme::TEXT, q));
            }
        }
        let Some(d) = l.side else { return };
        canvas.set_draw_color(theme::BORDER);
        let _ = canvas.fill_rect(Rect::new(d.x() - m.px(18.0), l.header.bottom(), b as u32, (l.footer.y() - l.header.bottom()) as u32));
        let mut y = d.y();
        let r = CROWS[self.row];
        let hs = m.size(24.0);
        for line in ui.wrap(Face::Stencil, hs, &crow_label(r).to_uppercase(), d.width() as i32) {
            ui.text_at(canvas, Face::Stencil, hs, d.x(), y, &line, theme::TEXT);
            y += ui.line_at(Face::Stencil, hs).0;
        }
        y += m.px(12.0);
        let bs = m.size(19.0);
        let lh = ui.line_at(Face::Regular, bs).0 + m.px(3.0);
        let help = if self.on_buttons {
            tr("ABRIR SALA la anuncia en la red; quien se una jugará con estos ajustes (y al salir recuperará los suyos).", "OPEN ROOM announces it on the network; whoever joins plays with these settings (and gets their own back on leaving).")
        } else {
            crow_help(r)
        };
        for line in ui.wrap(Face::Regular, bs, help, d.width() as i32) {
            ui.text_at(canvas, Face::Regular, bs, d.x(), y, &line, Color::RGB(214, 206, 180));
            y += lh;
        }
        y += m.px(16.0);
        for line in ui.wrap(Face::Regular, m.size(17.0), &trf!("La sala usa el puerto TCP {} y responde en el UDP {}.", "The room uses TCP port {} and answers on UDP {}.", lan::GAME_PORT, lan::FIND_PORT), d.width() as i32) {
            if y > l.footer.y() - m.px(30.0) {
                break;
            }
            ui.text_at(canvas, Face::Regular, m.size(17.0), d.x(), y, &line, theme::HINT);
            y += ui.line_at(Face::Regular, m.size(17.0)).0;
        }
    }

    fn draw_hosting(&mut self, canvas: &mut WindowCanvas, ui: &mut Ui, m: &Metrics, l: &Layout) {
        let Some(d) = l.side else { return };
        let Some(h) = &self.host else { return };
        let t = self.view_t.elapsed().as_secs_f32();
        let mut y = d.y();
        let ns = m.size(30.0);
        ui.text_at(canvas, Face::Stencil, ns, d.x(), y, &h.info.name.to_uppercase(), theme::TEXT);
        y += ui.line_at(Face::Stencil, ns).0 + m.px(10.0);
        let dots = ".".repeat(1 + (t * 2.0) as usize % 3);
        let pulse = 0.6 + 0.4 * (t * 3.0).sin().abs();
        ui.text_at(canvas, Face::Bold, m.size(24.0), d.x(), y, &trf!("Esperando al jugador 2{dots}", "Waiting for player 2{dots}"), fade(theme::ACCENT, pulse));
        y += m.px(40.0);
        let addr = trf!("Dirección: {} (puerto {})", "Address: {} (port {})", self.ip, lan::GAME_PORT);
        ui.text_at(canvas, Face::Regular, m.size(19.0), d.x(), y, &addr, theme::KHAKI);
        y += m.px(36.0);
        let half = (d.width() as i32 - m.px(40.0)) / 2;
        let y_end = self.draw_settings(canvas, ui, m, &h.info.settings, d.x(), y, half, 1.0);
        let mut ty = y;
        let txt = tr("Tú eres P1 y quien se una, P2. Cuando entre, cada uno elige soldado y la partida empieza al estar los dos listos. Los dos jugáis con vuestros controles de jugador 1.", "You are P1 and whoever joins is P2. When they join, each one picks a soldier and the match starts once both are ready. Both play with their own player 1 controls.");
        for line in ui.wrap(Face::Regular, m.size(19.0), txt, half) {
            ui.text_at(canvas, Face::Regular, m.size(19.0), d.x() + half + m.px(40.0), ty, &line, Color::RGB(214, 206, 180));
            ty += ui.line_at(Face::Regular, m.size(19.0)).0 + m.px(3.0);
        }
        if let Some((r, from)) = h.last_reject {
            ty += m.px(16.0);
            let who = from.map_or(String::new(), |a| format!(" ({})", a.ip()));
            for line in ui.wrap(Face::Regular, m.size(18.0), &trf!("Alguien intentó entrar{who}: {}", "Someone tried to join{who}: {}", r.text()), half) {
                ui.text_at(canvas, Face::Regular, m.size(18.0), d.x() + half + m.px(40.0), ty, &line, theme::ACCENT);
                ty += ui.line_at(Face::Regular, m.size(18.0)).0;
            }
        }
        let _ = y_end;
    }

    fn draw_joining(&mut self, canvas: &mut WindowCanvas, ui: &mut Ui, m: &Metrics, l: &Layout) {
        let Some(d) = l.side else { return };
        let t = self.view_t.elapsed().as_secs_f32();
        let ns = m.size(28.0);
        ui.text_at(canvas, Face::Stencil, ns, d.x(), d.y(), &self.joining_name.to_uppercase(), theme::TEXT);
        let dots = ".".repeat(1 + (t * 2.0) as usize % 3);
        ui.text_at(canvas, Face::Bold, m.size(22.0), d.x(), d.y() + m.px(56.0), &trf!("Conectando{dots}", "Connecting{dots}"), theme::ACCENT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_cycles_and_name() {
        let mut l = Lobby::default();
        l.open_config();
        assert_eq!(l.view, View::Config);
        l.name.clear();
        l.text("Sala ñ");
        assert_eq!(l.name, "Sala ñ");
        l.key(Keycode::Backspace);
        assert_eq!(l.name, "Sala ");
        l.key(Keycode::Down);
        let fluid = l.cfg.fluid;
        l.key(Keycode::Right);
        assert_ne!(l.cfg.fluid, fluid);
        // The end of the list leads down to the buttons; Esc cancels.
        for _ in 0..20 {
            l.key(Keycode::Down);
        }
        assert!(l.on_buttons);
        assert!(matches!(l.key(Keycode::Escape), Out::Consumed));
        assert_eq!(l.view, View::List);
        assert!(matches!(l.key(Keycode::Escape), Out::Back));
    }
}

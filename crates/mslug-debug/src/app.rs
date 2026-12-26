//! The window.

use crate::channels::Channels;
use crate::code::{Action, Code, Goal};
use crate::machine::{Machine, SPRITES, TEXTS};
use crate::memory::{self, Memory, Ram};
use crate::objects::{self, Kind, Object};
use crate::sound::Sound;
use crate::sprites::{self, Sprite};
use crate::stops::{Hit, Stops, What};
use crate::Press;
use eframe::egui::{self, Color32, Key, RichText, Sense, Stroke, TextureHandle, TextureOptions, Vec2};
use mslug_bridge::force::list::{self, FORCED, PLACES};
use mslug_game::boot::Boot;
use neogeo_hw::replay::Inputs;
use neogeo_hw::video::{SCREEN_H, SCREEN_W};
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

const FRAME: f64 = 1.0 / 59.185_606;
const SPEEDS: [(f64, &str); 8] =
    [(0.125, "x1/8"), (0.25, "x1/4"), (0.5, "x1/2"), (1.0, "x1"), (2.0, "x2"), (4.0, "x4"), (8.0, "x8"), (16.0, "x16")];
const NORMAL: usize = 3;
const CROP: f32 = 8.0;
/// How often the figures at the top change.
const READ_EVERY: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Detail,
    Sprites,
    Memory,
    Palettes,
    Stops,
    Code,
    Sound,
}

pub struct App {
    m: Machine,
    sound: Option<Sound>,
    boot: Boot,
    paused: bool,
    speed: usize,
    /// Frames owed (real time by speed).
    owed: f64,
    last: Instant,
    screen: TextureHandle,
    /// Frame and instruction being shown.
    drawn: Option<(u32, Option<u32>)>,
    objects: Vec<Object>,
    selected: Option<u32>,
    hovered: Option<u32>,
    /// Which object classes are shown.
    kinds: [bool; Kind::ALL.len()],
    only_visible: bool,
    boxes: bool,
    filter: String,
    tab: Tab,
    force: usize,
    place: usize,
    message: String,
    stops: Stops,
    code: Code,
    channels: Channels,
    /// How far it goes by instructions.
    goal: Option<Goal>,
    /// Why it stopped by itself.
    hit: Option<Hit>,
    memory: Memory,
    ram: Ram,
    sprites: Vec<Sprite>,
    /// First strip of the chosen sprite and its drawing.
    sprite: Option<usize>,
    hovered_sprite: Option<usize>,
    picture: TextureHandle,
    palette: usize,
    goto: String,
    /// Frame being gone to.
    target: Option<u32>,
    /// Figures at the top: since when, frames and time emulating.
    count: (Instant, u32, Duration),
    fps: f64,
    ms: f64,
    shot: Option<PathBuf>,
    press: Vec<(u32, Press)>,
    passes: u32,
}

fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 24) as u8, (c >> 16) as u8, (c >> 8) as u8)
}

impl App {
    pub fn new(cc: &eframe::CreationContext, mut m: Machine, sound: Option<Sound>, boot: Boot, goto: Option<u32>, shot: Option<PathBuf>, press: Vec<(u32, Press)>) -> Self {
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        let idle = Inputs { p1: 0xFF, p2: 0xFF, start_select: 0xFF, coin: 0xFF };
        for _ in 0..goto.unwrap_or(0) {
            m.step(idle);
        }
        m.sys.audio_buffer.clear();
        let black = egui::ColorImage::filled([SCREEN_W, SCREEN_H], Color32::BLACK);
        let mut app = App {
            m,
            sound,
            boot,
            paused: goto.is_some(),
            speed: NORMAL,
            owed: 0.0,
            last: Instant::now(),
            screen: cc.egui_ctx.load_texture("game", black, TextureOptions::NEAREST),
            drawn: None,
            objects: Vec::new(),
            selected: None,
            hovered: None,
            kinds: [true; Kind::ALL.len()],
            only_visible: true,
            boxes: true,
            filter: String::new(),
            tab: Tab::Detail,
            force: 0,
            place: 0,
            message: String::new(),
            stops: Stops::new(),
            code: Code::new(),
            channels: Channels::default(),
            goal: None,
            hit: None,
            memory: Memory::new(),
            ram: Ram::default(),
            sprites: Vec::new(),
            sprite: None,
            hovered_sprite: None,
            picture: cc.egui_ctx.load_texture("sprite", egui::ColorImage::filled([1, 1], Color32::BLACK), TextureOptions::NEAREST),
            palette: 0,
            goto: String::new(),
            target: None,
            count: (Instant::now(), 0, Duration::ZERO),
            fps: 0.0,
            ms: 0.0,
            shot,
            press,
            passes: 0,
        };
        app.refresh();
        // In the tests, something chosen so that the detail is visible.
        if app.shot.is_some() {
            app.selected = Some(mslug_game::layout::events::PLAYERS[0]);
        }
        app
    }

    /// Keys of the game, as in `mslug-sdl`.
    fn inputs(ctx: &egui::Context) -> Inputs {
        const PAD: [(Key, u8); 8] = [
            (Key::ArrowUp, 0x01),
            (Key::ArrowDown, 0x02),
            (Key::ArrowLeft, 0x04),
            (Key::ArrowRight, 0x08),
            (Key::Z, 0x10),
            (Key::X, 0x20),
            (Key::C, 0x40),
            (Key::V, 0x80),
        ];
        let writing = ctx.text_edit_focused();
        ctx.input(|i| {
            let down = |k| !writing && i.focused && i.key_down(k);
            let p1 = PAD.iter().fold(0xFF, |v, &(k, bit)| if down(k) { v & !bit } else { v });
            Inputs {
                p1,
                p2: 0xFF,
                start_select: if down(Key::Enter) || down(Key::Num1) { 0xFE } else { 0xFF },
                coin: if down(Key::Num5) { 0xFE } else { 0xFF },
            }
        })
    }

    fn advance(&mut self, n: u32, inputs: Inputs) {
        let t = Instant::now();
        self.hit = None;
        let from = self.m.frame;
        for _ in 0..n {
            for &f in &self.memory.held {
                self.m.force(f);
            }
            // The game runs with one press per frame even if it goes fast.
            self.hit = self.stops.step(&mut self.m, inputs, self.goal);
            self.channels.listen(&self.m);
            if self.speed == NORMAL && !self.paused {
                if let Some(s) = &self.sound {
                    s.push(&self.m.sys.audio_buffer);
                }
            }
            self.m.sys.audio_buffer.clear();
            if let Some(h) = &self.hit {
                self.paused = true;
                (self.target, self.goal) = (None, None);
                if self.m.in_rom() && self.m.done().is_some() {
                    self.code.follow();
                    if !h.text.is_empty() && self.tab == Tab::Stops {
                        self.tab = Tab::Code;
                    }
                }
                if h.task.is_some_and(|at| objects::list(&self.m.sys).iter().any(|o| o.at == at)) {
                    self.selected = h.task;
                }
                break;
            }
            if t.elapsed() > Duration::from_millis(40) {
                break;
            }
        }
        self.count.1 += self.m.frame - from;
        self.count.2 += t.elapsed();
    }

    fn back(&mut self, n: u32) {
        self.paused = true;
        (self.hit, self.goal) = (None, None);
        // Halfway through a frame, the first step back goes to its start.
        let half = u32::from(self.m.done().is_some());
        self.m.back_to((self.m.frame + half).saturating_sub(n));
        self.drawn = None;
    }

    fn pause(&mut self) {
        // While going to an instruction it already counts as paused: it stays
        // there.
        self.paused = self.goal.take().is_some() || !self.paused;
    }

    /// Step by step with the original ROM.
    fn go(&mut self, ctx: &egui::Context, goal: Goal) {
        self.code.follow();
        self.paused = true;
        self.m.use_rom = true;
        self.m.begin_here(Self::inputs(ctx));
        self.goal = Some(goal);
    }

    fn back_instruction(&mut self) {
        self.paused = true;
        (self.hit, self.goal) = (None, None);
        self.code.follow();
        self.m.back_instruction();
        self.drawn = None;
    }

    fn force_now(&mut self) {
        self.m.force(list::pick(self.force, self.place));
        self.message = format!("Forzado: {}{}", FORCED[self.force].0, if self.paused { " (appears on resuming)" } else { "" });
    }

    fn keys(&mut self, ctx: &egui::Context) {
        if ctx.text_edit_focused() {
            return;
        }
        // Arrows and Enter belong to the game and must not move the focus.
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        let hit = |k| ctx.input(|i| i.key_pressed(k));
        if hit(Key::Space) || hit(Key::P) {
            self.pause();
        }
        if hit(Key::F7) {
            self.paused = true;
            self.advance(1, Self::inputs(ctx));
        }
        if hit(Key::F6) {
            self.back(1);
        }
        if hit(Key::F8) {
            self.speed = self.speed.saturating_sub(1);
        }
        if hit(Key::F9) {
            self.speed = (self.speed + 1).min(SPEEDS.len() - 1);
        }
        if hit(Key::F4) {
            self.force_now();
        }
        if self.m.use_rom {
            if hit(Key::F11) {
                self.go(ctx, Goal::Into);
            }
            if hit(Key::F10) {
                let goal = Goal::over(&mut self.m);
                self.go(ctx, goal);
            }
            if hit(Key::F12) {
                self.go(ctx, Goal::Out { sp: self.m.sys.m68k.a[7] });
            }
            if hit(Key::F5) {
                self.back_instruction();
            }
        }
    }

    /// Reads the picture and the objects again if the frame has changed.
    fn refresh(&mut self) {
        let now = Some((self.m.frame, self.m.done()));
        if self.drawn == now {
            return;
        }
        self.drawn = now;
        let px: Vec<Color32> = self.m.sys.render_frame_pixels().iter().map(|&p| rgb(p)).collect();
        self.screen.set(egui::ColorImage::new([SCREEN_W, SCREEN_H], px), TextureOptions::NEAREST);
        self.objects = objects::list(&self.m.sys);
        self.sprites = sprites::list(&self.m.sys);
        self.ram.before = std::mem::replace(&mut self.ram.now, self.m.sys.bus.work_ram.to_vec());
        if mslug_bridge::force::refused() {
            self.message = "Could not force it: a player in a mission is needed".into();
        }
    }

    fn shown(&self, o: &Object) -> bool {
        let k = Kind::ALL.iter().position(|&k| k == o.kind).unwrap_or(0);
        self.kinds[k]
            && (!self.only_visible || o.on_screen())
            && (self.filter.is_empty() || o.label().to_lowercase().contains(&self.filter.to_lowercase()) || format!("{:06X}", o.at).contains(&self.filter.to_uppercase()))
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button(if self.paused { "Resume" } else { "Pause" }).on_hover_text("Space or P").clicked() {
                self.pause();
            }
            if ui.button("<< 1 s").on_hover_text("Goes back one second").clicked() {
                self.back(60);
            }
            if ui.button("< Frame").on_hover_text("F6: one frame back").clicked() {
                self.back(1);
            }
            if ui.button("Frame >").on_hover_text("F7: one frame forward").clicked() {
                self.paused = true;
                self.advance(1, Self::inputs(ui.ctx()));
            }
            ui.separator();
            egui::ComboBox::from_id_salt("speed").width(64.0).selected_text(SPEEDS[self.speed].1).show_ui(ui, |ui| {
                for (i, (_, name)) in SPEEDS.iter().enumerate() {
                    ui.selectable_value(&mut self.speed, i, *name);
                }
            });
            ui.separator();
            let name = |b: Boot| match b {
                Boot::Game => "Game".to_string(),
                Boot::BiosTest => "Test mode".to_string(),
                Boot::SoundTest => "Sound test".to_string(),
                Boot::Scenes => "Scene selector".to_string(),
                b => format!("Mission {}", b.mission().unwrap_or(0) + 1),
            };
            egui::ComboBox::from_id_salt("boot").selected_text(name(self.boot)).show_ui(ui, |ui| {
                for b in Boot::ALL {
                    ui.selectable_value(&mut self.boot, b, name(b));
                }
            });
            if ui.button("Power on").on_hover_text("Turns the machine off and boots in the chosen mode").clicked() {
                self.hit = None;
                self.m.power_on(self.boot);
                self.goal = None;
                self.drawn = None;
                self.paused = false;
            }
            ui.separator();
            ui.label("Ir al frame");
            let r = ui.add(egui::TextEdit::singleline(&mut self.goto).desired_width(56.0));
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                match self.goto.trim().parse::<u32>() {
                    Ok(f) if f <= self.m.frame && f >= self.m.oldest() => self.back(self.m.frame - f),
                    Ok(f) if f < self.m.frame => self.message = format!("It can only go back to frame {}", self.m.oldest()),
                    Ok(f) => self.target = Some(f),
                    Err(_) => self.message = "Type a frame number".into(),
                }
            }
            ui.separator();
            for (layer, name) in [(&SPRITES, "Sprites"), (&TEXTS, "Texts")] {
                let mut on = layer.load(Relaxed);
                if ui.checkbox(&mut on, name).changed() {
                    layer.store(on, Relaxed);
                    if self.paused {
                        self.m.redraw();
                        self.drawn = None;
                    }
                }
            }
            ui.checkbox(&mut self.boxes, "Marks");
        });
    }

    fn status(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let missing = mslug_bridge::unported(self.m.prog.unported.hits()).len();
            ui.monospace(match self.m.done() {
                Some(n) => format!("Frame {} + {n}", self.m.frame),
                None => format!("Frame {}", self.m.frame),
            });
            ui.separator();
            if self.m.in_rom() {
                ui.colored_label(Color32::from_rgb(255, 214, 64), "original ROM");
            } else {
                ui.label("port");
            }
            ui.separator();
            ui.monospace(format!("{:.1} fps · {:.1} ms per frame", self.fps, self.ms));
            ui.separator();
            ui.monospace(format!("can go back to {}", self.m.oldest()));
            ui.separator();
            ui.monospace(format!("unported routines: {missing}"));
            if let Some(n) = self.m.replaying() {
                ui.separator();
                ui.colored_label(Color32::from_rgb(242, 190, 44), format!("Recording ({n} frames)"));
                if ui.small_button("Take the controls").clicked() {
                    self.m.release();
                }
            }
            if !self.message.is_empty() {
                ui.separator();
                ui.colored_label(Color32::from_rgb(242, 190, 44), &self.message);
            }
        });
    }

    fn list(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Tasks and objects");
            ui.weak(format!("{} running", self.objects.len()));
        });
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Search").desired_width(120.0));
            ui.checkbox(&mut self.only_visible, "Only on screen");
        });
        ui.horizontal_wrapped(|ui| {
            for (k, on) in Kind::ALL.iter().zip(&mut self.kinds) {
                let (r, g, b) = k.rgb();
                let text = RichText::new(k.name()).color(if *on { Color32::from_rgb(r, g, b) } else { Color32::DARK_GRAY });
                if ui.selectable_label(*on, text).clicked() {
                    *on ^= true;
                }
            }
        });
        ui.separator();
        let rows: Vec<Object> = self.objects.iter().filter(|o| self.shown(o)).cloned().collect();
        if rows.is_empty() {
            ui.weak("Nothing to show with these filters.");
        }
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for o in rows {
                let (r, g, b) = o.kind.rgb();
                let text = RichText::new(format!("{:06X}  {}", o.at, o.label())).monospace().color(Color32::from_rgb(r, g, b));
                let r = ui.add(egui::Button::selectable(self.selected == Some(o.at), text).truncate());
                let r = r.on_hover_text(objects::original_name(o.handler));
                if r.hovered() {
                    self.hovered = Some(o.at);
                }
                if r.clicked() {
                    self.selected = Some(o.at);
                    self.tab = Tab::Detail;
                }
            }
        });
    }

    fn detail(&mut self, ui: &mut egui::Ui) {
        let Some(at) = self.selected else {
            ui.weak("Click an object in the list or in the picture.");
            return;
        };
        let Some(o) = self.objects.iter().find(|o| o.at == at).cloned() else {
            ui.label(format!("Task ${at:06X} no longer exists."));
            return;
        };
        let (r, g, b) = o.kind.rgb();
        ui.label(RichText::new(format!("{} ${:06X}", o.kind.name(), o.at)).color(Color32::from_rgb(r, g, b)).strong());
        egui::Grid::new("campos").num_columns(2).striped(true).show(ui, |ui| {
            ui.label("Rust function");
            ui.add(egui::Label::new(RichText::new(objects::rust_name(o.handler).unwrap_or("(not ported)")).monospace()).truncate());
            ui.end_row();
            ui.label("Original");
            ui.add(egui::Label::new(RichText::new(objects::original_name(o.handler)).monospace()).truncate());
            ui.end_row();
            ui.label("Address");
            ui.horizontal(|ui| {
                ui.monospace(format!("${:06X}", o.handler));
                if ui.small_button("Stop here").on_hover_text("Stops when a task starts this routine").clicked() {
                    self.stops.add(What::Routine(o.handler));
                    self.tab = Tab::Stops;
                }
                if ui.small_button("See code").on_hover_text("The original routine, disassembled").clicked() {
                    self.code.open(o.handler);
                    self.tab = Tab::Code;
                }
            });
            ui.end_row();
            ui.label("Owner");
            if ui.link(RichText::new(format!("${:06X}", o.owner)).monospace()).clicked() {
                self.selected = Some(o.owner);
            }
            ui.end_row();
            for (k, v) in o.fields(&self.m.sys) {
                ui.label(k);
                ui.monospace(v);
                ui.end_row();
            }
        });
        ui.separator();
        ui.label("Task data (in yellow, what has changed)");
        if let Some(a) = memory::hex(ui, &self.ram, o.at, 10, 16, None) {
            self.memory.open(a);
            self.tab = Tab::Memory;
        }
    }

    fn game(&mut self, ui: &mut egui::Ui) {
        let space = ui.available_size();
        // Without the 8 dots on each side, not visible on a TV.
        let (w, h) = (SCREEN_W as f32 - 2.0 * CROP, SCREEN_H as f32);
        let k = (space.x / w).min(space.y / h);
        // In steps of a half, so that the dots come out alike.
        let k = if k >= 1.0 { (k * 2.0).floor() / 2.0 } else { k };
        let rect = egui::Align2::CENTER_CENTER.align_size_within_rect(Vec2::new(w * k, h * k), ui.available_rect_before_wrap());
        let r = ui.allocate_rect(rect, Sense::click());
        let p = ui.painter_at(rect);
        let side = CROP / SCREEN_W as f32;
        let uv = egui::Rect::from_min_max(egui::pos2(side, 0.0), egui::pos2(1.0 - side, 1.0));
        p.image(self.screen.id(), rect, uv, Color32::WHITE);
        let at = |o: &Object| rect.min + Vec2::new(o.x as f32 - CROP, o.y as f32) * k;
        if let (true, Some(pos)) = (r.clicked(), r.interact_pointer_pos()) {
            let dot = (pos - rect.min) / k + Vec2::new(CROP, 0.0);
            let (dx, dy) = (dot.x as i32, dot.y as i32);
            if self.tab == Tab::Sprites {
                // The topmost one with a painted dot there.
                let hit = |p: &&Sprite| (p.x..p.x + p.w).contains(&dx) && (p.y..p.y + p.h).contains(&dy);
                let colors = self.colors();
                let solid = |p: &&Sprite| {
                    let (w, h, px) = sprites::picture(&self.m.sys, p, &colors);
                    let (x, y) = ((dx - p.x) as usize * w / p.w as usize, (dy - p.y) as usize);
                    px[y.min(h - 1) * w + x.min(w - 1)] != 0
                };
                self.sprite = self.sprites.iter().rev().filter(hit).find(solid).map(|p| p.first);
            }
            let near = self.objects.iter().filter(|o| o.on_screen() && self.shown(o)).min_by_key(|o| ((at(o).distance(pos) / (6.0 * k)) as u32, o.kind as u8));
            let near = near.filter(|o| at(o).distance(pos) < 40.0 * k).map(|o| o.at);
            if self.tab != Tab::Sprites {
                self.selected = near;
                if near.is_some() {
                    self.tab = Tab::Detail;
                }
            }
        }
        for s in self.sprites.iter().filter(|s| self.hovered_sprite == Some(s.first) || self.tab == Tab::Sprites && self.sprite == Some(s.first)) {
            let min = rect.min + Vec2::new(s.x as f32 - CROP, s.y as f32) * k;
            let area = egui::Rect::from_min_size(min, Vec2::new(s.w as f32, s.h as f32) * k);
            p.rect_stroke(area, 0.0, Stroke::new(2.0, Color32::from_rgb(255, 214, 64)), egui::StrokeKind::Inside);
        }
        self.hovered_sprite = None;
        // The most interesting ones on top; the chosen one, last.
        let mut marks: Vec<&Object> = self.objects.iter().filter(|o| o.on_screen()).collect();
        marks.sort_by_key(|o| (self.selected == Some(o.at), std::cmp::Reverse(o.kind as u8)));
        for o in marks {
            let chosen = self.selected == Some(o.at) || self.hovered == Some(o.at);
            // When looking at the sprites, the marks are in the way.
            if self.tab == Tab::Sprites || !chosen && !(self.boxes && self.shown(o)) {
                continue;
            }
            let (r, g, b) = o.kind.rgb();
            let (c, color) = (at(o), Color32::from_rgb(r, g, b));
            if chosen {
                p.circle_stroke(c, 18.0 * k / 2.0, Stroke::new(2.0, Color32::WHITE));
                let text = p.layout_no_wrap(o.label(), egui::FontId::monospace(13.0), Color32::WHITE);
                let min = c + Vec2::new(-text.size().x / 2.0, 10.0 * k);
                p.rect_filled(egui::Rect::from_min_size(min, text.size()).expand(3.0), 3.0, Color32::from_black_alpha(190));
                p.galley(min, text, Color32::WHITE);
            }
            p.circle_filled(c, 4.0, Color32::BLACK);
            p.circle_filled(c, 3.0, color);
        }
        if let (true, Some(h)) = (self.paused, self.hit.as_ref().filter(|h| !h.text.is_empty())) {
            let text = p.layout(format!("Parado: {}", h.text), egui::FontId::proportional(14.0), Color32::BLACK, rect.width() - 20.0);
            let min = egui::pos2(rect.center().x - text.size().x / 2.0, rect.top() + 8.0);
            p.rect_filled(egui::Rect::from_min_size(min, text.size()).expand(5.0), 3.0, Color32::from_rgb(255, 214, 64));
            p.galley(min, text, Color32::BLACK);
        }
        self.hovered = None;
    }

    fn force_bar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.strong("Force");
            egui::ComboBox::from_id_salt("force").width(230.0).height(480.0).selected_text(FORCED[self.force].0).show_ui(ui, |ui| {
                for (i, f) in FORCED.iter().enumerate() {
                    ui.selectable_value(&mut self.force, i, f.0);
                }
            });
            ui.add_enabled_ui(list::placed(self.force), |ui| {
                for (i, p) in PLACES.iter().enumerate() {
                    ui.radio_value(&mut self.place, i, p.0);
                }
            });
            if ui.button("Force it (F4)").clicked() {
                self.force_now();
            }
        });
        ui.add_space(4.0);
    }

    fn side(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            ui.spacing_mut().button_padding.x = 5.0;
            for (t, name) in [(Tab::Detail, "Object"), (Tab::Sprites, "Sprites"), (Tab::Memory, "Memory"), (Tab::Palettes, "Palettes"), (Tab::Stops, "Stops"), (Tab::Code, "Code"), (Tab::Sound, "Sound")] {
                ui.selectable_value(&mut self.tab, t, RichText::new(name).size(14.0));
            }
        });
        ui.separator();
        match self.tab {
            Tab::Detail => self.detail(ui),
            Tab::Sprites => self.sprite_tab(ui),
            Tab::Memory => {
                if let Some(at) = self.memory.at() {
                    if ui.button(format!("Stop when ${at:06X} changes")).clicked() {
                        self.stops.open(at);
                        self.stops.add(What::Memory { at, wide: false, test: crate::stops::Test::Changes });
                        self.tab = Tab::Stops;
                    }
                }
                if let Some(f) = self.memory.show(ui, &self.ram) {
                    self.m.force(f);
                    self.message = format!("Written{}", if self.paused { " (takes effect on resuming)" } else { "" });
                }
            }
            Tab::Palettes => self.palette_tab(ui),
            Tab::Stops => self.stops.show(ui, &self.m),
            Tab::Sound => self.channels.show(ui, &mut self.m),
            Tab::Code => {
                let breaks = self.stops.instructions();
                match self.code.show(ui, &mut self.m, &breaks, self.paused) {
                    Some(Action::Go(g)) => self.go(&ui.ctx().clone(), g),
                    Some(Action::Back) => self.back_instruction(),
                    Some(Action::Toggle(a)) => self.stops.toggle(a),
                    None => {}
                }
            }
        }
    }

    fn colors(&self) -> Vec<u32> {
        let bank = usize::from(self.m.sys.bus.systemlatch >> 7) * 0x2000;
        mslug_video::colors(&self.m.sys.bus.palette_ram[bank..bank + 0x2000]).to_vec()
    }

    fn sprite_tab(&mut self, ui: &mut egui::Ui) {
        let chosen = self.sprite.and_then(|n| self.sprites.iter().find(|p| p.first == n)).cloned();
        // Fixed place for the drawing, so that the list does not move.
        let (area, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 230.0), Sense::hover());
        ui.painter().rect_filled(area, 4.0, Color32::from_gray(48));
        if let Some(p) = &chosen {
            let (w, h, px) = sprites::picture(&self.m.sys, p, &self.colors());
            let px = px.iter().map(|&c| if c == 0 { Color32::TRANSPARENT } else { rgb(c) }).collect();
            self.picture.set(egui::ColorImage::new([w, h], px), TextureOptions::NEAREST);
            let k = ((area.width() - 16.0) / w as f32).min((area.height() - 16.0) / h as f32).min(8.0);
            let to = egui::Align2::CENTER_CENTER.align_size_within_rect(Vec2::new(w as f32, h as f32) * k, area);
            ui.painter().image(self.picture.id(), to, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
            ui.monospace(format!("Strips {} to {} · {}x{} dots at ({}, {}){}", p.first, p.first + p.strips - 1, p.w, p.h, p.x, p.y, if p.shrunk { " · shrunk" } else { "" }));
            ui.horizontal(|ui| {
                ui.monospace(format!("First tile ${:05X} · palette", p.code));
                if ui.link(RichText::new(format!("${:02X}", p.palette)).monospace()).clicked() {
                    self.palette = p.palette.into();
                    self.tab = Tab::Palettes;
                }
            });
        } else {
            ui.weak("Click a sprite in the picture or in the list.");
            ui.label("");
        }
        ui.separator();
        ui.label(format!("{} sprites on screen; the lower ones cover the upper ones", self.sprites.len()));
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for p in &self.sprites {
                let text = format!("{:>3}  {:>3}x{:<3}  ({:>4},{:>4})  palette {:02X}", p.first, p.w, p.h, p.x, p.y, p.palette);
                let r = ui.selectable_label(self.sprite == Some(p.first), RichText::new(text).monospace());
                if r.hovered() {
                    self.hovered_sprite = Some(p.first);
                }
                if r.clicked() {
                    self.sprite = Some(p.first);
                }
            }
        });
    }

    fn palette_tab(&mut self, ui: &mut egui::Ui) {
        let colors = self.colors();
        ui.strong(format!("Palette ${:02X}", self.palette));
        for row in 0..2 {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for n in row * 8..row * 8 + 8 {
                    let c = colors[self.palette * 16 + n];
                    let (r, _) = ui.allocate_exact_size(Vec2::new(46.0, 34.0), Sense::hover());
                    ui.painter().rect_filled(r, 3.0, rgb(c));
                    let light = (c >> 24 & 0xFF) * 3 + (c >> 16 & 0xFF) * 6 + (c >> 8 & 0xFF) > 1300;
                    let ink = if light { Color32::BLACK } else { Color32::WHITE };
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, format!("{:06X}", c >> 8), egui::FontId::monospace(10.0), ink);
                }
            });
        }
        ui.separator();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            // Two columns of 128 palettes, with their number.
            const NUMBER: f32 = 26.0;
            let col = ui.available_width() / 2.0;
            let cell = ((col - NUMBER - 10.0) / 16.0).floor();
            let (rect, r) = ui.allocate_exact_size(Vec2::new(2.0 * col, 128.0 * (cell + 2.0)), Sense::click());
            let p = ui.painter_at(rect);
            for pal in 0..256 {
                let min = rect.min + Vec2::new((pal / 128) as f32 * col, (pal % 128) as f32 * (cell + 2.0));
                if !ui.is_rect_visible(egui::Rect::from_min_size(min, Vec2::new(col, cell))) {
                    continue;
                }
                let ink = if pal == self.palette { Color32::WHITE } else { Color32::GRAY };
                p.text(min, egui::Align2::LEFT_TOP, format!("{pal:02X}"), egui::FontId::monospace(cell.min(12.0)), ink);
                for n in 0..16 {
                    let at = min + Vec2::new(NUMBER + n as f32 * cell, 0.0);
                    p.rect_filled(egui::Rect::from_min_size(at, Vec2::splat(cell)), 0.0, rgb(colors[pal * 16 + n]));
                }
                if pal == self.palette {
                    let row = egui::Rect::from_min_size(min + Vec2::new(NUMBER, 0.0), Vec2::new(16.0 * cell, cell));
                    p.rect_stroke(row, 0.0, Stroke::new(2.0, Color32::WHITE), egui::StrokeKind::Outside);
                }
            }
            if let (true, Some(pos)) = (r.clicked(), r.interact_pointer_pos()) {
                let d = pos - rect.min;
                self.palette = ((d.x / col) as usize * 128 + (d.y / (cell + 2.0)) as usize).min(255);
            }
        });
    }

    /// Tests: saves the window and closes.
    fn take_shot(&mut self, ctx: &egui::Context) {
        let end = self.press.iter().map(|p| p.0).max().unwrap_or(0) + 5;
        let Some(path) = self.shot.clone().filter(|_| self.passes == end) else { return };
        let done = ctx.clone();
        ctx.request_screenshot(move |img| {
            let px: Vec<u32> = img.pixels().iter().map(|c| u32::from_be_bytes([c.r(), c.g(), c.b(), 255])).collect();
            if let Err(e) = std::fs::write(&path, neogeo_hw::video::frame_to_png(&px, img.resolution()[0], img.resolution()[1])) {
                eprintln!("{}: {e}", path.display());
            }
            done.send_viewport_cmd(egui::ViewportCommand::Close);
        });
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
        self.passes += 1;
        for &(n, p) in &self.press {
            // Released on the next refresh.
            let pressed = n == self.passes;
            if !pressed && n + 1 != self.passes {
                continue;
            }
            let modifiers = egui::Modifiers::NONE;
            match p {
                Press::Key(key) => {
                    raw.events.push(egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
                    // Letters and numbers, also as text.
                    if pressed && key.name().len() == 1 {
                        raw.events.push(egui::Event::Text(key.name().into()));
                    }
                }
                Press::Click(x, y) => {
                    let pos = egui::pos2(x, y);
                    raw.events.push(egui::Event::PointerMoved(pos));
                    raw.events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers });
                }
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.keys(&ctx);
        let now = Instant::now();
        let real = (now - self.last).as_secs_f64().min(0.1);
        self.last = now;
        if self.goal.is_some() {
            // `advance` removes it on arrival.
            self.advance(20, Self::inputs(&ctx));
        } else if let Some(f) = self.target {
            // On the way to a requested frame: as fast as possible.
            let left = f.saturating_sub(self.m.frame).min(20);
            self.advance(left, Self::inputs(&ctx));
            if self.m.frame >= f {
                (self.target, self.paused) = (None, true);
            }
        } else if self.paused {
            self.owed = 0.0;
        } else {
            self.owed = (self.owed + real * SPEEDS[self.speed].0 / FRAME).min(32.0);
            let n = self.owed as u32;
            self.owed -= f64::from(n);
            self.advance(n, Self::inputs(&ctx));
        }
        if self.count.0.elapsed() > READ_EVERY {
            let (t, n, busy) = self.count;
            self.fps = f64::from(n) / t.elapsed().as_secs_f64();
            if n > 0 {
                self.ms = busy.as_secs_f64() * 1000.0 / f64::from(n);
            }
            self.count = (Instant::now(), 0, Duration::ZERO);
        }
        self.refresh();
        egui::Panel::top("bar").show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("state").show(ui, |ui| self.status(ui));
        egui::Panel::left("list").default_size(300.0).show(ui, |ui| self.list(ui));
        egui::Panel::right("detail").exact_size((ui.available_width() * 0.29).clamp(420.0, 560.0)).show(ui, |ui| self.side(ui));
        egui::Panel::bottom("force").show(ui, |ui| self.force_bar(ui));
        egui::CentralPanel::default().show(ui, |ui| self.game(ui));
        self.take_shot(&ctx);
        if self.paused && self.shot.is_none() {
            ctx.request_repaint_after(Duration::from_millis(100));
        } else {
            ctx.request_repaint();
        }
    }
}

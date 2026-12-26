//! Memory tab: view, write, hold and search values in RAM.

use eframe::egui::{self, Color32, RichText, TextStyle};
use mslug_bridge::force::Force;

const FIRST: u32 = 0x10_0000;
const CHANGED: Color32 = Color32::from_rgb(255, 214, 64);
/// Results shown.
const SHOWN: usize = 300;

/// RAM on this frame and on the previous one.
#[derive(Default)]
pub struct Ram {
    pub now: Vec<u8>,
    pub before: Vec<u8>,
}

pub fn read(ram: &[u8], at: u32, wide: bool) -> u16 {
    let i = (at & 0xFFFF) as usize;
    if wide { u16::from_be_bytes([ram[i], ram[i + 1]]) } else { ram[i].into() }
}

#[derive(Clone, Copy)]
enum Test {
    Equal,
    Changed,
    Same,
    Up,
    Down,
}

pub struct Memory {
    address: String,
    value: String,
    /// Written again on every frame.
    pub held: Vec<Force>,
    wanted: String,
    wide: bool,
    /// Addresses left and the RAM they were compared with.
    found: Option<(Vec<u32>, Vec<u8>)>,
    error: &'static str,
}

impl Memory {
    pub fn new() -> Self {
        Memory { address: "100440".into(), value: String::new(), held: Vec::new(), wanted: String::new(), wide: false, found: None, error: "" }
    }

    /// Shows `at`.
    pub fn open(&mut self, at: u32) {
        self.address = format!("{at:06X}");
    }

    /// Address typed, if in RAM.
    pub fn at(&self) -> Option<u32> {
        u32::from_str_radix(self.address.trim().trim_start_matches('$'), 16).ok().filter(|a| (FIRST..FIRST + 0x1_0000).contains(a))
    }

    /// Draws the tab; returns whatever must be written.
    pub fn show(&mut self, ui: &mut egui::Ui, ram: &Ram) -> Option<Force> {
        let mut write = None;
        egui::Grid::new("write").num_columns(2).show(ui, |ui| {
            ui.label("Address");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.address).desired_width(64.0).font(TextStyle::Monospace));
                ui.weak("100000 a 10FFFF");
            });
            ui.end_row();
            ui.label("Write");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.value).desired_width(110.0).font(TextStyle::Monospace).hint_text("hex: 00 3C"));
                let once = ui.button("Once").clicked();
                let hold = ui.button("Hold").on_hover_text("Writes it on every frame, like a cheat").clicked();
                if once || hold {
                    let bytes: String = self.value.split_whitespace().collect();
                    match Force::from_line(&format!("poke {} {bytes}", self.address.trim().trim_start_matches('$'))) {
                        Some(f) if hold => self.held.push(f),
                        Some(f) => write = Some(f),
                        None => self.error = "1 to 8 bytes in hexadecimal, inside the RAM",
                    }
                    if write.is_some() || hold && self.held.last().is_some() {
                        self.error = "";
                    }
                }
            });
            ui.end_row();
        });
        if !self.error.is_empty() {
            ui.colored_label(CHANGED, self.error);
        }
        let mut drop = None;
        for (i, f) in self.held.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button("Remove").clicked() {
                    drop = Some(i);
                }
                ui.monospace(f.to_line().replacen("poke", "holds", 1));
            });
        }
        if let Some(i) = drop {
            self.held.remove(i);
        }
        ui.separator();
        match self.at() {
            Some(a) => {
                let start = (a & !0xF).min(0x10_FF00);
                if let Some(a) = hex(ui, ram, start, 16, 16, Some(a)) {
                    self.open(a);
                }
            }
            None => {
                ui.weak("Type a RAM address in hexadecimal.");
            }
        }
        ui.separator();
        self.search(ui, ram);
        write
    }

    fn search(&mut self, ui: &mut egui::Ui, ram: &Ram) {
        ui.strong("Search for a value");
        let mut test = None;
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.wanted).desired_width(70.0).hint_text("10 o $0A"));
            if ui.button("Is equal").clicked() {
                test = Some(Test::Equal);
            }
            ui.add_enabled_ui(self.found.is_none(), |ui| {
                ui.radio_value(&mut self.wide, false, "8 bits");
                ui.radio_value(&mut self.wide, true, "16 bits");
            });
        });
        ui.horizontal(|ui| {
            if self.found.is_none() {
                if ui.button("Start without knowing the value").clicked() {
                    self.found = Some((all(self.wide), ram.now.clone()));
                }
                return;
            }
            for (t, name) in [(Test::Changed, "Changed"), (Test::Same, "Unchanged"), (Test::Up, "Went up"), (Test::Down, "Went down")] {
                if ui.button(name).on_hover_text("Since the last search").clicked() {
                    test = Some(t);
                }
            }
            if ui.button("Start again").clicked() {
                self.found = None;
            }
        });
        if let Some(t) = test {
            self.narrow(t, &ram.now);
        }
        let Some((found, old)) = &self.found else { return };
        ui.label(format!("{} addresses{}", found.len(), if found.len() > SHOWN { format!(" ({SHOWN} shown)") } else { String::new() }));
        let mut go = None;
        egui::ScrollArea::vertical().id_salt("resultados").auto_shrink(false).show(ui, |ui| {
            for &a in found.iter().take(SHOWN) {
                let (was, now) = (read(old, a, self.wide), read(&ram.now, a, self.wide));
                let text = RichText::new(format!("{a:06X}   {now:>5}  (before {was})")).monospace();
                if ui.selectable_label(false, if was != now { text.color(CHANGED) } else { text }).clicked() {
                    go = Some(a);
                }
            }
        });
        if let Some(a) = go {
            self.open(a);
        }
    }

    fn narrow(&mut self, t: Test, now: &[u8]) {
        let value = number(&self.wanted);
        if let (Test::Equal, None) = (t, value) {
            self.error = "Type the value to look for (10 or $0A)";
            return;
        }
        self.error = "";
        let wide = self.wide;
        let (mut found, old) = self.found.take().unwrap_or_else(|| (all(wide), now.to_vec()));
        found.retain(|&a| {
            let (was, is) = (read(&old, a, wide), read(now, a, wide));
            match t {
                Test::Equal => Some(is) == value,
                Test::Changed => is != was,
                Test::Same => is == was,
                Test::Up => is > was,
                Test::Down => is < was,
            }
        });
        self.found = Some((found, now.to_vec()));
    }
}

/// A number in decimal, or in hexadecimal with `$`.
pub fn number(s: &str) -> Option<u16> {
    let s = s.trim();
    s.strip_prefix('$').map_or_else(|| s.parse().ok(), |h| u16::from_str_radix(h, 16).ok())
}

fn all(wide: bool) -> Vec<u32> {
    (FIRST..FIRST + 0x1_0000).step_by(if wide { 2 } else { 1 }).collect()
}

/// `rows` rows of `width` bytes from `at`, with `mark` boxed. Returns the
/// clicked byte.
pub fn hex(ui: &mut egui::Ui, ram: &Ram, at: u32, rows: u32, width: u32, mark: Option<u32>) -> Option<u32> {
    let mut clicked = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 2.0);
        for row in 0..rows {
            let base = at + row * width;
            ui.horizontal(|ui| {
                ui.monospace(RichText::new(format!("{base:06X}")).weak());
                for a in base..base + width {
                    let i = (a & 0xFFFF) as usize;
                    let v = ram.now[i];
                    let color = match ram.before.get(i) {
                        Some(&o) if o != v => CHANGED,
                        _ if v == 0 => Color32::DARK_GRAY,
                        _ => Color32::LIGHT_GRAY,
                    };
                    let mut text = RichText::new(format!("{v:02X}")).monospace().color(color);
                    if mark == Some(a) {
                        text = text.background_color(Color32::from_rgb(0, 92, 128));
                    }
                    let r = ui.add(egui::Label::new(text).selectable(false).sense(egui::Sense::click()));
                    if r.on_hover_text(format!("${a:06X} = {v}")).clicked() {
                        clicked = Some(a);
                    }
                }
            });
        }
    });
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrowing() {
        let mut m = Memory::new();
        let mut ram = vec![0u8; 0x1_0000];
        ram[0x4C0] = 10;
        ram[0x500] = 10;
        m.wanted = "10".into();
        m.narrow(Test::Equal, &ram);
        assert_eq!(m.found.as_ref().unwrap().0, [0x10_04C0, 0x10_0500]);
        ram[0x4C0] = 9;
        m.narrow(Test::Down, &ram);
        assert_eq!(m.found.as_ref().unwrap().0, [0x10_04C0]);
        m.narrow(Test::Same, &ram);
        assert_eq!(m.found.as_ref().unwrap().0.len(), 1);
        m.wanted = "x".into();
        m.narrow(Test::Equal, &ram);
        assert!(!m.error.is_empty() && m.found.unwrap().0.len() == 1);
    }
}

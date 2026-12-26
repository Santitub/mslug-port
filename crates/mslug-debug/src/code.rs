//! "Code" tab: the original game disassembled and, if the ROM is driving, the
//! registers and stepping.

use crate::disasm::{self, Line};
use crate::machine::{Look, Machine};
use crate::objects;
use eframe::egui::{self, Color32, RichText, ScrollArea};
use mslug_bridge::symbols;
use neogeo_hw::cpu::m68k::{Condition, Cpu, StatusRegister as S};
use neogeo_hw::NeoGeoBus;

const YELLOW: Color32 = Color32::from_rgb(255, 214, 64);
const RED: Color32 = Color32::from_rgb(255, 96, 80);
const RTS: u16 = 0x4E75;
const RTE: u16 = 0x4E73;

/// How far to go on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Goal {
    /// The next instruction.
    Into,
    /// The one after, without entering the subroutine.
    Over { next: u32, sp: u32 },
    /// The return from the subroutine.
    Out { sp: u32 },
    To(u32),
}

impl Goal {
    pub fn over(m: &mut Machine) -> Goal {
        let c = &m.sys.m68k;
        let (pc, sp) = (c.pc & 0xFF_FFFF, c.a[7]);
        let l = line(&m.sys.bus, pc);
        if l.steps_over { Goal::Over { next: l.next(), sp } } else { Goal::Into }
    }

    pub fn reached(self, l: &Look) -> bool {
        let c = &l.sys.m68k;
        let pc = c.pc & 0xFF_FFFF;
        match self {
            Goal::Into => true,
            Goal::Over { next, sp } => pc == next && c.a[7] >= sp,
            Goal::Out { sp } => matches!(c.ir, RTS | RTE) && c.a[7] > sp,
            Goal::To(a) => pc == a,
        }
    }
}

pub enum Action {
    Go(Goal),
    Back,
    Toggle(u32),
}

/// Word at `a` without touching the hardware.
fn word(bus: &NeoGeoBus, a: u32) -> u16 {
    let a = a & 0xFF_FFFE;
    let (from, at): (&[u8], usize) = match a {
        0..0x10_0000 => (&bus.p_rom, a as usize),
        0x10_0000..0x20_0000 => (&bus.work_ram[..], a as usize & 0xFFFF),
        0x20_0000..0x30_0000 => (&bus.p_rom, bus.p_rom_bank_offset + (a as usize & 0xF_FFFF)),
        0xC0_0000..0xD0_0000 => (&bus.system_rom, a as usize & 0x1_FFFF),
        _ => return 0,
    };
    from.get(at..at + 2).map_or(0, |b| u16::from_be_bytes([b[0], b[1]]))
}

fn line(bus: &NeoGeoBus, at: u32) -> Line {
    disasm::line(at, &mut |a| word(bus, a))
}

/// The previous instruction, or the word if it is not known.
fn previous(m: &Machine, at: u32) -> u32 {
    let start = |d: &u32| at.checked_sub(*d).is_some_and(|a| m.rom.get(a).is_some() && line(&m.sys.bus, a).next() == at);
    at.saturating_sub([2, 4, 6, 8, 10].into_iter().find(start).unwrap_or(2))
}

/// Return addresses on the stack.
fn calls(m: &Machine) -> Vec<u32> {
    let sp = m.sys.m68k.a[7];
    let call = |a: u32| {
        [2, 4, 6].into_iter().any(|d| {
            let from = a.wrapping_sub(d);
            m.rom.get(from).is_some() && {
                let l = line(&m.sys.bus, from);
                l.next() == a && (l.text.starts_with("jsr") || l.text.starts_with("bsr"))
            }
        })
    };
    let ram = 0x10_0000..0x11_0000;
    (0..64)
        .map(|i| sp.wrapping_add(2 * i))
        .filter(|a| ram.contains(a))
        .map(|a| u32::from(word(&m.sys.bus, a)) << 16 | u32::from(word(&m.sys.bus, a + 2)))
        .filter(|&v| v & 1 == 0 && v > 0x100 && v < 0xD0_0000 && call(v))
        .take(6)
        .collect()
}

fn name(a: u32) -> String {
    objects::rust_name(a).map_or_else(|| symbols::describe(a), str::to_string)
}

pub struct Code {
    /// What is being looked at if the PC is not followed.
    at: Option<u32>,
    chosen: Option<u32>,
    address: String,
    /// Registers now and before the last step.
    now: Vec<u32>,
    before: Vec<u32>,
    when: (u32, Option<u32>),
}

fn registers(c: &Cpu) -> Vec<u32> {
    c.d.iter().chain(&c.a).copied().chain([u32::from(c.sr.0)]).collect()
}

impl Code {
    pub fn new() -> Self {
        Code { at: None, chosen: None, address: String::new(), now: Vec::new(), before: Vec::new(), when: (0, None) }
    }

    /// Shows what is at `at`.
    pub fn open(&mut self, at: u32) {
        (self.at, self.chosen) = (Some(at), Some(at));
    }

    pub fn follow(&mut self) {
        self.at = None;
    }

    pub fn show(&mut self, ui: &mut egui::Ui, m: &mut Machine, breaks: &[u32], paused: bool) -> Option<Action> {
        let when = (m.frame, m.done());
        if self.when != when {
            self.when = when;
            self.before = std::mem::replace(&mut self.now, registers(&m.sys.m68k));
        }
        let mut action = None;
        ui.horizontal(|ui| {
            ui.checkbox(&mut m.use_rom, RichText::new("Play with the original ROM").strong())
                .on_hover_text("The original game drives the 68000, instruction by instruction, instead of the port. It can be changed while running: the game goes on from where it was.");
            if m.use_rom != m.in_rom() {
                ui.colored_label(YELLOW, "(on resuming)");
            }
        });
        if m.use_rom {
            ui.horizontal(|ui| {
                for (text, hint, goal) in [
                    ("Step in", "F11: one instruction", Goal::Into),
                    ("Step over", "F10: one instruction, without entering subroutines", Goal::over(m)),
                    ("Step out", "F12: until the subroutine returns", Goal::Out { sp: m.sys.m68k.a[7] }),
                ] {
                    if ui.button(text).on_hover_text(hint).clicked() {
                        action = Some(Action::Go(goal));
                    }
                }
                if ui.button("Back").on_hover_text("F5: undoes the last instruction").clicked() {
                    action = Some(Action::Back);
                }
            });
        }
        if m.in_rom() {
            self.registers(ui, m);
        }
        ui.separator();
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.address).desired_width(70.0).font(egui::TextStyle::Monospace).hint_text("034704"));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                if let Ok(a) = u32::from_str_radix(self.address.trim().trim_start_matches('$'), 16) {
                    self.open(a & 0xFF_FFFE);
                }
            }
            if m.in_rom() && ui.selectable_label(self.at.is_none(), "Follow the PC").clicked() {
                self.at = None;
            }
            if let Some(a) = self.chosen {
                if ui.button(if breaks.contains(&a) { "Remove stop" } else { "Stop here" }).on_hover_text("Double click on the line").clicked() {
                    action = Some(Action::Toggle(a));
                }
                if m.use_rom && ui.button("Run to here").clicked() {
                    action = Some(Action::Go(Goal::To(a)));
                }
            }
        });
        if let Some(a) = self.chosen {
            let l = line(&m.sys.bus, a);
            ui.horizontal(|ui| {
                match l.target.filter(|t| t & 1 == 0 && m.rom.get(*t).is_some()) {
                    Some(t) => {
                        ui.label("Va a");
                        if ui.add(egui::Link::new(RichText::new(format!("${t:06X} {}", name(t))).monospace())).clicked() {
                            self.open(t);
                        }
                    }
                    None => {
                        ui.weak(format!("${a:06X}"));
                    }
                }
            });
        } else {
            ui.label("");
        }
        let pc = m.in_rom().then_some(m.sys.m68k.pc & 0xFF_FFFF);
        let Some(center) = self.at.or(pc) else {
            ui.weak("Type an address, or click \"See code\" on an object. To see the registers and go step by step, play with the original ROM.");
            return action;
        };
        let calls = if m.in_rom() && paused { calls(m) } else { Vec::new() };
        let below = if calls.is_empty() { 0.0 } else { 44.0 + 20.0 * calls.len() as f32 };
        let row = ui.text_style_height(&egui::TextStyle::Monospace) + 4.0;
        let rows = ((ui.available_height() - below) / row).max(8.0) as usize;
        let mut at = center;
        for _ in 0..rows / 3 {
            at = previous(m, at);
        }
        ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.spacing_mut().button_padding = egui::vec2(2.0, 0.0);
            let mut n = 0;
            while n < rows {
                if let Some((_, original)) = symbols::containing(at).filter(|l| l.0 == at) {
                    let rust = objects::rust_name(at).map(|r| format!("  ({r})")).unwrap_or_default();
                    ui.add_space(3.0);
                    ui.add(egui::Label::new(RichText::new(format!("{original}:{rust}")).monospace().color(YELLOW)).truncate());
                    n += 1;
                }
                let known = m.rom.get(at).is_some() || Some(at) == pc;
                let l = if known { line(&m.sys.bus, at) } else { Line { at, words: vec![word(&m.sys.bus, at)], text: format!("dc.w ${:04x}", word(&m.sys.bus, at)), target: None, steps_over: false } };
                self.row(ui, m, &l, pc, breaks.contains(&at), row, &mut action);
                n += 1;
                at = l.next();
            }
        });
        if !calls.is_empty() {
            ui.separator();
            ui.strong("Called from");
            ScrollArea::vertical().show(ui, |ui| {
                for a in calls {
                    if ui.add(egui::Link::new(RichText::new(format!("${a:06X} {}", symbols::describe(a))).monospace())).clicked() {
                        self.open(a);
                    }
                }
            });
        }
        action
    }

    #[allow(clippy::too_many_arguments)]
    fn row(&mut self, ui: &mut egui::Ui, m: &Machine, l: &Line, pc: Option<u32>, stop: bool, height: f32, action: &mut Option<Action>) {
        let here = pc == Some(l.at);
        let mut text = format!("{}{} {:06X}  {}", if stop { "●" } else { " " }, if here { ">" } else { " " }, l.at, l.text);
        if here && word(&m.sys.bus, l.at) >> 12 == 6 {
            let cc = word(&m.sys.bus, l.at) >> 8 & 0xF;
            if cc > 1 {
                text += if m.sys.m68k.sr.evaluate(Condition::from_bits(cc)) { "  (jumps)" } else { "  (does not jump)" };
            }
        } else if let Some((_, n)) = l.target.and_then(|t| symbols::containing(t).filter(|s| s.0 == t && t & 1 == 0)) {
            text += &format!("  ; {}", symbols::short(n));
        }
        let mut rich = RichText::new(text).monospace();
        if stop {
            rich = rich.color(RED);
        }
        if here {
            rich = rich.color(Color32::BLACK).background_color(YELLOW);
        } else if l.text.starts_with("dc.w") {
            rich = rich.weak();
        }
        let r = ui.add(egui::Button::selectable(self.chosen == Some(l.at), rich).truncate().min_size(egui::vec2(0.0, height)));
        let hex: Vec<String> = l.words.iter().map(|w| format!("{w:04X}")).collect();
        let r = r.on_hover_text(format!("{}\n{}\n{}", symbols::describe(l.at), l.text, hex.join(" ")));
        if r.clicked() {
            self.chosen = Some(l.at);
        }
        if r.double_clicked() {
            *action = Some(Action::Toggle(l.at));
        }
    }

    fn registers(&self, ui: &mut egui::Ui, m: &Machine) {
        let changed = |i: usize| self.before.get(i).is_some_and(|b| Some(b) != self.now.get(i));
        egui::Grid::new("registers").spacing([12.0, 2.0]).show(ui, |ui| {
            for row in 0..4 {
                for i in [row, row + 4, row + 8, row + 12] {
                    let text = RichText::new(format!("{}{} {:08X}", if i < 8 { 'D' } else { 'A' }, i % 8, self.now[i])).monospace();
                    ui.label(if changed(i) { text.color(YELLOW) } else { text });
                }
                ui.end_row();
            }
        });
        let c = &m.sys.m68k;
        ui.horizontal(|ui| {
            ui.monospace(format!("PC {:06X}  SR {:04X} ", c.pc & 0xFF_FFFF, c.sr.0));
            for (bit, n, hint) in [(S::X, "X", "extended carry"), (S::N, "N", "negative"), (S::Z, "Z", "zero"), (S::V, "V", "overflow"), (S::C, "C", "carry")] {
                let t = RichText::new(n).monospace();
                ui.label(if c.sr.get(bit) { t.strong().color(YELLOW) } else { t.weak() }).on_hover_text(hint);
            }
            if c.stopped {
                ui.colored_label(YELLOW, "waiting for an interrupt");
            }
        });
    }
}

//! Stops: the game stops by itself when something of the list happens.
//!
//! With the port, the game stops at the end of the frame where it happened (a
//! ported routine is a single step and cannot be left halfway), but which
//! routine and which task did it is known. With the original ROM it stops at
//! the very instruction. "< Frame" shows the state right before.

use crate::code::Goal;
use crate::machine::{Change, Machine, Ran};
use crate::objects::{self, Kind, Object};
use eframe::egui::{self, Color32, RichText, TextStyle};
use std::collections::HashSet;

const YELLOW: Color32 = Color32::from_rgb(255, 214, 64);
/// Routines shown on searching.
const SHOWN: usize = 200;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Test {
    Changes,
    Up,
    Down,
    Equals(u16),
}

impl Test {
    fn holds(self, c: &Change) -> bool {
        match self {
            Test::Changes => true,
            Test::Up => c.to > c.from,
            Test::Down => c.to < c.from,
            Test::Equals(v) => c.to == v,
        }
    }

    fn name(self) -> String {
        match self {
            Test::Changes => "changes".into(),
            Test::Up => "goes up".into(),
            Test::Down => "goes down".into(),
            Test::Equals(v) => format!("becomes {v}"),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum What {
    /// A task starts running this routine (on the previous round it did not).
    Routine(u32),
    /// An object of this class, or with this in its name, appears.
    Appears(Option<Kind>, String),
    Memory { at: u32, wide: bool, test: Test },
    /// Before this instruction (only with the original ROM).
    Instruction(u32),
}

impl What {
    fn name(&self) -> String {
        match self {
            What::Instruction(a) => format!("ROM ${a:06X} {}", mslug_bridge::symbols::describe(*a)),
            What::Routine(a) => format!("Starts {}", objects::label(*a)),
            What::Appears(Some(k), t) if t.is_empty() => format!("Aparece: {}", k.name()),
            What::Appears(Some(k), t) => format!("Appears: {} \"{t}\"", k.name()),
            What::Appears(None, t) => format!("Appears: \"{t}\""),
            What::Memory { at, wide, test } => format!("${at:06X}{} {}", if *wide { " (16 bits)" } else { "" }, test.name()),
        }
    }

    fn matches(&self, o: &Object) -> bool {
        let What::Appears(kind, text) = self else { return false };
        kind.is_none_or(|k| k == o.kind) && o.label().to_lowercase().contains(&text.to_lowercase())
    }
}

struct Stop {
    what: What,
    on: bool,
    hits: u32,
}

/// Why it stopped.
pub struct Hit {
    pub text: String,
    pub task: Option<u32>,
}

pub struct Stops {
    list: Vec<Stop>,
    kind: Option<Kind>,
    text: String,
    address: String,
    wide: bool,
    test: Test,
    value: String,
    search: String,
    error: &'static str,
}

impl Stops {
    pub fn new() -> Self {
        Stops {
            list: Vec::new(),
            kind: None,
            text: String::new(),
            address: String::new(),
            wide: false,
            test: Test::Changes,
            value: String::new(),
            search: String::new(),
            error: "",
        }
    }

    pub fn add(&mut self, what: What) {
        match self.list.iter_mut().find(|s| s.what == what) {
            Some(s) => s.on = true,
            None => self.list.push(Stop { what, on: true, hits: 0 }),
        }
    }

    /// Prepares the memory form with `at`.
    pub fn open(&mut self, at: u32) {
        self.address = format!("{at:06X}");
    }

    /// Instructions it stops at.
    pub fn instructions(&self) -> Vec<u32> {
        self.list.iter().filter(|s| s.on).filter_map(|s| if let What::Instruction(a) = s.what { Some(a) } else { None }).collect()
    }

    pub fn toggle(&mut self, a: u32) {
        let what = What::Instruction(a);
        if self.list.iter().any(|s| s.on && s.what == what) {
            self.list.retain(|s| s.what != what);
        } else {
            self.add(what);
        }
    }

    /// Advances to the end of the frame; returns what made it stop, if
    /// anything. With the ROM it stops at the very instruction, and also at
    /// `goal` (which has no text).
    pub fn step(&mut self, m: &mut Machine, inputs: neogeo_hw::replay::Inputs, goal: Option<Goal>) -> Option<Hit> {
        let looking = self.list.iter().any(|s| s.on && matches!(s.what, What::Appears(..)));
        let before = if looking { objects::list(&m.sys) } else { Vec::new() };
        m.watch = self
            .list
            .iter()
            .filter(|s| s.on)
            .filter_map(|s| match s.what {
                What::Memory { at, wide, .. } => Some((at, wide)),
                _ => None,
            })
            .collect();
        m.begin(inputs);
        let breaks = self.instructions();
        let list = &self.list;
        let mut at = None;
        let ended = m.go(|l| {
            let pc = l.sys.m68k.pc & 0xFF_FFFF;
            let hit = breaks.contains(&pc)
                || (!l.changes.is_empty() || !l.started.is_empty())
                    && list.iter().filter(|s| s.on).any(|s| match &s.what {
                        What::Routine(a) => l.started.iter().any(|r| r.pc == *a),
                        What::Memory { at, wide, test } => l.changes.iter().any(|c| (c.at, c.wide) == (*at, *wide) && test.holds(c)),
                        _ => false,
                    });
            if hit {
                at = Some(pc);
            }
            hit || goal.is_some_and(|g| g.reached(l))
        });
        let after = if looking { objects::list(&m.sys) } else { Vec::new() };
        let hit = self.check(&m.turns.started, &before, &after, m.changes(), at);
        if ended { hit } else { hit.or(Some(Hit { text: String::new(), task: None })) }
    }

    fn check(&mut self, started: &[Ran], before: &[Object], after: &[Object], changes: &[Change], pc: Option<u32>) -> Option<Hit> {
        let mut hits: Vec<Hit> = Vec::new();
        for s in self.list.iter_mut().filter(|s| s.on) {
            let hit = match &s.what {
                What::Instruction(a) => (pc == Some(*a)).then(|| Hit { text: s.what.name(), task: None }),
                What::Routine(a) => started.iter().find(|r| r.pc == *a).map(|r| Hit {
                    text: format!("{} (task ${:06X})", s.what.name(), r.task),
                    task: Some(r.task),
                }),
                What::Appears(..) => {
                    let old: HashSet<u32> = before.iter().filter(|o| s.what.matches(o)).map(|o| o.at).collect();
                    after.iter().find(|o| s.what.matches(o) && !old.contains(&o.at)).map(|o| Hit {
                        text: format!("{} appears (task ${:06X})", o.label(), o.at),
                        task: Some(o.at),
                    })
                }
                What::Memory { at, wide, test } => {
                    changes.iter().find(|c| (c.at, c.wide) == (*at, *wide) && test.holds(c)).map(|c| Hit {
                        text: format!("${at:06X} goes from {} to {} in {} (task ${:06X})", c.from, c.to, objects::label(c.by.pc), c.by.task),
                        task: Some(c.by.task),
                    })
                }
            };
            if let Some(h) = hit {
                s.hits += 1;
                hits.push(h);
            }
        }
        let task = hits.first()?.task;
        Some(Hit { text: hits.into_iter().map(|h| h.text).collect::<Vec<_>>().join("\n"), task })
    }

    pub fn show(&mut self, ui: &mut egui::Ui, m: &Machine) {
        if self.list.is_empty() {
            ui.weak("The game stops by itself when something you add here happens.");
        }
        let mut drop = None;
        for (i, s) in self.list.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button("Remove").clicked() {
                    drop = Some(i);
                }
                ui.checkbox(&mut s.on, "");
                let text = if s.hits > 0 { format!("{}  · {}", s.what.name(), s.hits) } else { s.what.name() };
                ui.add(egui::Label::new(RichText::new(text).monospace()).truncate()).on_hover_text("The number is how many times it has stopped");
            });
        }
        if let Some(i) = drop {
            self.list.remove(i);
        }
        ui.separator();
        ui.strong("When an object appears");
        ui.horizontal(|ui| {
            let name = |k: Option<Kind>| k.map_or("Any", Kind::name);
            egui::ComboBox::from_id_salt("class").width(100.0).selected_text(name(self.kind)).show_ui(ui, |ui| {
                for k in std::iter::once(None).chain(Kind::ALL.map(Some)) {
                    ui.selectable_value(&mut self.kind, k, name(k));
                }
            });
            ui.add(egui::TextEdit::singleline(&mut self.text).desired_width(150.0).hint_text("nombre: tank, pow..."));
            if ui.add_enabled(self.kind.is_some() || !self.text.trim().is_empty(), egui::Button::new("Add")).clicked() {
                self.add(What::Appears(self.kind, self.text.trim().into()));
            }
        });
        ui.separator();
        ui.strong("When memory changes");
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.address).desired_width(64.0).font(TextStyle::Monospace).hint_text("1004C0"));
            ui.radio_value(&mut self.wide, false, "8 bits");
            ui.radio_value(&mut self.wide, true, "16 bits");
        });
        ui.horizontal(|ui| {
            for (t, name) in [(Test::Changes, "Changes"), (Test::Up, "Goes up"), (Test::Down, "Goes down")] {
                ui.radio_value(&mut self.test, t, name);
            }
            if ui.radio(matches!(self.test, Test::Equals(_)), "Is").clicked() {
                self.test = Test::Equals(0);
            }
            ui.add_enabled(matches!(self.test, Test::Equals(_)), egui::TextEdit::singleline(&mut self.value).desired_width(60.0).hint_text("10 o $0A"));
            if ui.button("Add").clicked() {
                self.add_memory();
            }
        });
        if !self.error.is_empty() {
            ui.colored_label(YELLOW, self.error);
        }
        ui.separator();
        self.routines(ui, m);
    }

    fn add_memory(&mut self) {
        let last = if self.wide { 0x10_FFFE } else { 0x10_FFFF };
        let at = u32::from_str_radix(self.address.trim().trim_start_matches('$'), 16).ok().filter(|a| (0x10_0000..=last).contains(a));
        let Some(at) = at else {
            self.error = "Type a RAM address (100000 to 10FFFF)";
            return;
        };
        let test = match self.test {
            Test::Equals(_) => match crate::memory::number(&self.value).filter(|&v| self.wide || v < 256) {
                Some(v) => Test::Equals(v),
                None => {
                    self.error = "Type the value (10 or $0A)";
                    return;
                }
            },
            t => t,
        };
        self.error = "";
        self.add(What::Memory { at, wide: self.wide, test });
    }

    fn routines(&mut self, ui: &mut egui::Ui, m: &Machine) {
        ui.strong("When a routine starts");
        ui.add(egui::TextEdit::singleline(&mut self.search).desired_width(260.0).hint_text("Rust name, original name or address"));
        let search = self.search.trim().to_lowercase();
        let rows: Vec<u32> = if search.is_empty() {
            let mut seen = HashSet::new();
            m.turns.before.iter().map(|r| r.pc).filter(|&a| objects::rust_name(a).is_some() && seen.insert(a)).collect()
        } else {
            objects::routines().iter().filter(|r| r.text.contains(&search)).map(|r| r.entry).collect()
        };
        ui.weak(match (search.is_empty(), rows.len()) {
            (true, n) => format!("{n} in the last round, in order. Click one to stop there."),
            (false, n) if n > SHOWN => format!("{n} ({SHOWN} shown). Click one to stop there."),
            (false, n) => format!("{n} found. Click one to stop there."),
        });
        let mut add = None;
        egui::ScrollArea::vertical().id_salt("rutinas").auto_shrink(false).show(ui, |ui| {
            for a in rows.into_iter().take(if search.is_empty() { usize::MAX } else { SHOWN }) {
                let on = self.list.iter().any(|s| s.on && s.what == What::Routine(a));
                let text = RichText::new(format!("{a:06X}  {}", objects::label(a))).monospace();
                let r = ui.add(egui::Button::selectable(on, text).truncate());
                if r.on_hover_text(objects::original_name(a)).clicked() {
                    add = Some((a, on));
                }
            }
        });
        match add {
            Some((a, true)) => self.list.retain(|s| s.what != What::Routine(a)),
            Some((a, false)) => self.add(What::Routine(a)),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: u32 = 0x03_4704;

    #[test]
    fn routine_can_be_switched_off() {
        let mut s = Stops::new();
        s.add(What::Routine(R));
        let ran = [Ran { pc: R, task: 0x10_0440 }];
        assert_eq!(s.check(&ran, &[], &[], &[], None).unwrap().task, Some(0x10_0440));
        assert!(s.check(&[], &[], &[], &[], None).is_none());
        s.list[0].on = false;
        assert!(s.check(&ran, &[], &[], &[], None).is_none());
    }

    #[test]
    fn memory_tests() {
        let c = [Change { at: 0x10_04C0, wide: false, from: 9, to: 8, by: Ran { pc: R, task: 0x10_0440 } }];
        for (test, fires) in [(Test::Changes, true), (Test::Up, false), (Test::Down, true), (Test::Equals(8), true), (Test::Equals(9), false)] {
            let mut s = Stops::new();
            s.add(What::Memory { at: 0x10_04C0, wide: false, test });
            assert_eq!(s.check(&[], &[], &[], &c, None).is_some(), fires, "{test:?}");
        }
    }

    #[test]
    fn appears_once() {
        let o = |at| Object { at, handler: R, owner: 0, x: 0, y: 0, kind: Kind::Player };
        let mut s = Stops::new();
        s.add(What::Appears(Some(Kind::Player), "GROUND".into()));
        assert!(s.check(&[], &[], &[o(1)], &[], None).is_some());
        assert!(s.check(&[], &[o(1)], &[o(1)], &[], None).is_none());
        assert_eq!(s.check(&[], &[o(1)], &[o(1), o(2)], &[], None).unwrap().task, Some(2));
    }
}

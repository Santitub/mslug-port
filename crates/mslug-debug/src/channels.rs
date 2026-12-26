//! "Sound" tab: what each channel plays, how loud it is, and muting them.

use crate::machine::Machine;
use eframe::egui::{self, Color32, RichText, Sense, Vec2};
use mslug_sound::view::{self, Kind};
use neogeo_hw::audio::ym2610::CHANNELS;

const MUSIC: Color32 = Color32::from_rgb(120, 190, 255);
const EFFECT: Color32 = Color32::from_rgb(255, 190, 90);
const ALL: u16 = (1 << CHANNELS) - 1;

#[derive(Default)]
pub struct Channels {
    /// Bars, from 0 to 1; they go down gradually.
    level: [f32; CHANNELS],
}

fn name(i: usize) -> String {
    match i {
        0..=2 => format!("SSG {}", i + 1),
        3..=6 => format!("FM {}", i - 2),
        7..=12 => format!("ADPCM-A {}", i - 6),
        _ => "ADPCM-B".into(),
    }
}

/// `C4`, `F#3`... (note 0 is a C).
fn key(n: u8) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", NAMES[usize::from(n % 12)], n / 12)
}

impl Channels {
    /// Notes what sounded on the last frame.
    pub fn listen(&mut self, m: &Machine) {
        for (l, &p) in self.level.iter_mut().zip(&m.sys.audio.ym.mixer.peak) {
            // In decibels, 48 below the maximum of a channel.
            let v = if p > 0 { 1.0 + (p as f32 / 16_384.0).log10() * 20.0 / 48.0 } else { 0.0 };
            *l = v.clamp(0.0, 1.0).max(*l - 0.04);
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, m: &mut Machine) {
        let ram = &m.sys.audio.ram[..];
        let channels = view::channels(ram);
        ui.horizontal(|ui| {
            if ui.button("Hear all").clicked() {
                m.muted = 0;
            }
            if ui.button("Mute all").clicked() {
                m.muted = ALL;
            }
            for (music, text) in [(true, "Music only"), (false, "Effects only")] {
                let hint = "Mutes the channels now playing something else (channels are allocated on the fly)";
                if ui.button(text).on_hover_text(hint).clicked() {
                    m.muted = (0..).zip(&channels).filter(|(_, c)| c.note.is_none_or(|n| n.music != music)).fold(0, |v, (i, _)| v | 1 << i);
                }
            }
        });
        ui.horizontal(|ui| {
            ui.colored_label(MUSIC, "music");
            ui.colored_label(EFFECT, "effect");
            ui.weak(format!("· music volume {}", view::music_volume(ram)));
        });
        ui.separator();
        for (i, c) in channels.iter().enumerate() {
            if matches!(i, 3 | 7 | 13) {
                ui.add_space(6.0);
            }
            let bit = 1 << i;
            ui.horizontal(|ui| {
                let mut on = m.muted & bit == 0;
                if ui.checkbox(&mut on, "").on_hover_text("Hear this channel").changed() {
                    m.muted ^= bit;
                }
                let alone = m.muted == ALL & !bit;
                if ui.selectable_label(alone, "Solo").on_hover_text("Hear only this one; again, all").clicked() {
                    m.muted = if alone { 0 } else { ALL & !bit };
                }
                let title = RichText::new(format!("{:<9}", name(i))).monospace();
                ui.label(if on { title.strong() } else { title.weak().strikethrough() });
                let (r, _) = ui.allocate_exact_size(Vec2::new(70.0, 12.0), Sense::hover());
                let color = match c.note {
                    _ if !on => Color32::DARK_GRAY,
                    Some(n) if !n.music => EFFECT,
                    _ => MUSIC,
                };
                ui.painter().rect_filled(r, 2.0, Color32::from_gray(48));
                ui.painter().rect_filled(egui::Rect::from_min_size(r.min, Vec2::new(r.width() * self.level[i], r.height())), 2.0, color);
                let Some(n) = c.note else { return };
                let what = if c.kind == Kind::AdpcmA { format!("n{:<3}", n.key) } else { format!("{:<4}", key(n.key)) };
                let text = format!("{what} v{:<3} ${:04X}", n.volume, n.code);
                ui.label(RichText::new(text).monospace().color(if n.music { MUSIC } else { EFFECT })).on_hover_text(format!(
                    "{}, track {}\nRequested with code ${:04X}\nNote {} ({}), volume {}\nInstrument {} of bank {}",
                    if n.music { "Music" } else { "Effect" },
                    n.track + 1,
                    n.code,
                    n.key,
                    if c.kind == Kind::AdpcmA { "chooses the sample".into() } else { key(n.key) },
                    n.volume,
                    n.instrument & 0xFF,
                    n.instrument >> 8,
                ));
            });
        }
        ui.separator();
        ui.weak("For each channel: note, volume and code with which the game requested it. Muting a channel only changes what is heard: the game goes on the same.");
    }
}

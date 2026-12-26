//! Reading the game's tasks: each player, enemy, bullet or effect is a task
//! with its routine and its data in RAM.

use mslug_bridge::symbols;
use mslug_bridge::system::{SystemPort, SYSTEM_PORTS};
use mslug_game::layout::{entity as N, events as E, task as T};
use neogeo_hw::System;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Health field of the enemies (`HP` in almost all the modules).
pub const HP: u32 = 0x66;

#[derive(Clone)]
pub struct Object {
    pub at: u32,
    pub handler: u32,
    pub owner: u32,
    /// Position on the screen (it may be outside).
    pub x: i32,
    pub y: i32,
    pub kind: Kind,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Player,
    Slug,
    Enemy,
    Shot,
    Item,
    Effect,
    Scene,
    Other,
}

impl Kind {
    pub const ALL: [Kind; 8] =
        [Kind::Player, Kind::Slug, Kind::Enemy, Kind::Shot, Kind::Item, Kind::Effect, Kind::Scene, Kind::Other];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Player => "Player",
            Kind::Slug => "Slug",
            Kind::Enemy => "Enemy",
            Kind::Shot => "Shot",
            Kind::Item => "Object",
            Kind::Effect => "Effect",
            Kind::Scene => "Scene",
            Kind::Other => "Other",
        }
    }

    pub fn rgb(self) -> (u8, u8, u8) {
        match self {
            Kind::Player => (90, 200, 255),
            Kind::Slug => (120, 230, 200),
            Kind::Enemy => (255, 96, 80),
            Kind::Shot => (255, 214, 64),
            Kind::Item => (130, 220, 90),
            Kind::Effect => (200, 140, 255),
            Kind::Scene => (150, 160, 175),
            Kind::Other => (190, 190, 190),
        }
    }

    /// By the port's module that moves it.
    fn of(module: &str) -> Kind {
        match module {
            m if m.starts_with("player") => Kind::Player,
            m if m.starts_with("slug") => Kind::Slug,
            "bullet" | "grenade" | "enemy_grenade" | "heavy_shot" | "homing_rocket" | "bazooka" | "thrown" | "frag"
            | "shrapnel" | "mortar" => Kind::Shot,
            "items" | "pickup" | "food" | "drops" | "dropped_weapon" | "prisoner" | "pow" => Kind::Item,
            "explosion" | "smoke" | "debris" | "muzzle_flash" | "ground_fx" | "burst" | "bounce" | "wreck"
            | "human_death" => Kind::Effect,
            "soldier" | "soldier_climb" | "grunt" | "gunner" | "tank" | "rebel_tank" | "heli" | "gunship" | "walker"
            | "shield" | "sniper" | "camper" | "crew" | "crab" | "charger" | "enemy46" | "paratrooper" | "allen"
            | "falling_soldier" | "window_soldier" | "tower_soldier" | "bazooka_squad" | "rescue_squad" | "squad"
            | "flying_squad" | "mob" | "turret" | "aim_turret" | "turret_car" | "armored_car" | "airship" | "blimp"
            | "boat" | "cannon" | "convoy" | "carrier" | "squad_carrier" | "rocket_vehicle" | "m2_boss" | "m4_carrier"
            | "m5_boss" | "m5_tank" | "final_boss" | "boss_part" | "melee_guard" | "mounted_gun" | "gun_platform"
            | "struck_figure" => Kind::Enemy,
            "scene" | "scenery" | "scroll" | "layer" | "props" | "mission_props" | "quad_prop" | "burst_prop"
            | "scripted_prop" | "destructible" | "breakable" | "obstacle" | "barrel" | "barricade" | "hut" | "fort"
            | "fortress" | "tower" | "tower_port" | "bridge_plank" | "platforms" | "m5_scenery" | "critters" | "zone"
            | "nest" | "roller" | "sign" => Kind::Scene,
            _ => Kind::Other,
        }
    }
}

pub fn u8_at(s: &System, at: u32) -> u8 {
    s.bus.work_ram[(at & 0xFFFF) as usize]
}

pub fn u16_at(s: &System, at: u32) -> u16 {
    u16::from_be_bytes([u8_at(s, at), u8_at(s, at + 1)])
}

pub fn u32_at(s: &System, at: u32) -> u32 {
    u32::from(u16_at(s, at)) << 16 | u32::from(u16_at(s, at + 2))
}

fn port(entry: u32) -> Option<&'static SystemPort> {
    static BY_ENTRY: OnceLock<HashMap<u32, &'static SystemPort>> = OnceLock::new();
    BY_ENTRY.get_or_init(|| SYSTEM_PORTS.iter().map(|p| (p.entry, p)).collect()).get(&entry).copied()
}

/// Rust function of a routine (`soldier::spawn`).
pub fn rust_name(handler: u32) -> Option<&'static str> {
    let rust = port(handler).map(|p| p.rust).or_else(|| mslug_bridge::index().get(&handler).map(|p| p.rust))?;
    Some(rust.trim_start_matches("system::"))
}

/// The name in Rust or, if not ported, the original one.
pub fn label(handler: u32) -> String {
    rust_name(handler).map_or_else(|| original_name(handler), str::to_string)
}

pub struct Routine {
    pub entry: u32,
    /// Address and names in lower case, for searching.
    pub text: String,
}

/// All those that can be stopped at, by address.
pub fn routines() -> &'static [Routine] {
    static ALL: OnceLock<Vec<Routine>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut entries: Vec<u32> = SYSTEM_PORTS.iter().map(|p| p.entry).chain(mslug_bridge::index().keys().copied()).collect();
        entries.sort_unstable();
        entries.dedup();
        let text = |a| format!("{a:06x} {} {}", label(a), original_name(a)).to_lowercase();
        entries.into_iter().map(|entry| Routine { entry, text: text(entry) }).collect()
    })
}

/// Name of the routine in the decompilation.
pub fn original_name(handler: u32) -> String {
    let original = port(handler).map(|p| p.original).or_else(|| mslug_bridge::index().get(&handler).map(|p| p.original));
    original.map_or_else(|| symbols::describe(handler), str::to_string)
}

/// Running tasks, in the order the game runs them.
pub fn list(s: &System) -> Vec<Object> {
    let ram = |a: u32| (0x10_0000..0x10_7000).contains(&a);
    let mut out = Vec::new();
    let mut at = T::ARENA;
    // The fixed ones and all those of the pool, in case the list is halfway.
    for _ in 0..(T::POOL_COUNT + 32) {
        let handler = u32_at(s, at) & 0xFF_FFFF;
        if handler > E::IDLE {
            let module = rust_name(handler).and_then(|n| n.split("::").next()).unwrap_or("");
            let kind = if E::PLAYERS.contains(&at) { Kind::Player } else { Kind::of(module) };
            let signed = |v: u16| i32::from(v as i16);
            out.push(Object {
                at,
                handler,
                owner: u32_at(s, at + T::OWNER) & 0xFF_FFFF,
                x: signed(u16_at(s, at + E::X)),
                y: SCREEN_BOTTOM - signed(u16_at(s, at + E::Y)),
                kind,
            });
        }
        at = u32_at(s, at + T::NEXT) & 0xFF_FFFF;
        if at == T::ARENA || !ram(at) {
            break;
        }
    }
    out
}

/// Row of the picture that corresponds to height 0 (Y goes up).
const SCREEN_BOTTOM: i32 = 0x200 - 0x10;

impl Object {
    pub fn on_screen(&self) -> bool {
        (-16..336).contains(&self.x) && (0..240).contains(&self.y) && !(self.x == 0 && self.y == 0)
    }

    pub fn label(&self) -> String {
        label(self.handler)
    }

    /// Named single data, for the detail panel.
    pub fn fields(&self, s: &System) -> Vec<(&'static str, String)> {
        let world = |field, camera| u16_at(s, self.at + field).wrapping_add(u16_at(s, camera)) as i16;
        let mut v = vec![
            ("Position on screen", format!("{}, {}", self.x, self.y)),
            ("Position in the world", format!("{}, {}", world(E::X, E::CAMERA_X), world(E::Y, E::CAMERA_Y))),
            ("Speed (+$28)", format!("{}, {}", u16_at(s, self.at + 0x28) as i16, u16_at(s, self.at + 0x2A) as i16)),
            ("Facing", if u8_at(s, self.at + N::FACING_FLAGS) & N::FACING_LEFT != 0 { "left" } else { "right" }.into()),
        ];
        match self.kind {
            Kind::Player => v.extend([
                ("Weapon", u8_at(s, self.at + N::WEAPON).to_string()),
                ("Ammo", u16_at(s, self.at + N::AMMO).to_string()),
                ("Bombas", u8_at(s, self.at + N::BOMBS).to_string()),
                ("Invulnerable", format!("{} frames", u8_at(s, self.at + N::INVULN_TIMER))),
            ]),
            Kind::Enemy | Kind::Slug => v.push(("Life (+$66)", (u16_at(s, self.at + HP) as i16).to_string())),
            _ => {}
        }
        v
    }
}

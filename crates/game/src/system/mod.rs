//! What makes the machine run: boot, interrupts, task scheduler, frame loop,
//! sound queue, palette and video.
//!
//! Rewritten from `asm/boot/`, `asm/kernel/` and `asm/video/` of the
//! decompilation. These routines work with the hardware (video registers,
//! sound, watchdog) and some do not "return" like a normal function: they end
//! an interrupt, jump to the BIOS or yield to the scheduler. That is why they
//! return a [`Flow`](crate::Flow).

pub mod aim_turret;
pub mod crew;
pub mod crouch_zone;
pub mod paratrooper;
pub mod zone;
pub mod muzzle_flash;
pub mod boat;
pub mod screen_nuke;
pub mod destructible;
pub mod enemy_grenade;
pub mod anim;
pub mod attract;
pub mod autopilot;
pub mod banner;
pub mod boot;
pub mod bullet;
pub mod carrier;
pub mod burst;
pub mod charger;
pub mod collision;
pub mod debris;
pub mod debug_coll;
pub mod events;
pub mod falling_soldier;
pub mod food;
pub mod fort;
pub mod frame;
pub mod game_over;
pub mod go_arrow;
pub mod grenade;
pub mod critters;
pub mod burst_prop;
pub mod wreck;
pub mod struck_figure;
pub mod slug_rider;
pub mod gunner;
pub mod grunt;
pub mod crab;
pub mod gun_platform;
pub mod gunship;
pub mod ground_fx;
pub mod contact;
pub mod heavy_shot;
pub mod heli;
pub mod hiscore;
pub mod hits;
pub mod human_death;
pub mod hut;
pub mod hud;
pub mod icons;
pub mod irq;
pub mod items;
pub mod layer;
pub mod lists;
pub mod m2_boss;
pub mod m5_boss;
pub mod m5_scenery;
pub mod bridge_plank;
pub mod soldier_climb;
pub mod manual;
pub mod manual_icons;
pub mod bios;
pub mod bios_books;
pub mod bios_boot;
pub mod bios_card;
pub mod bios_eyecatcher;
pub mod bios_fault;
pub mod bios_main;
pub mod bios_setup;
pub mod bios_service;
pub mod bios_test;
pub mod boss_part;
pub mod final_boss;
pub mod m5_tank;
pub mod mortar;
pub mod convoy;
pub mod homing_rocket;
pub mod barricade;
pub mod blimp;
pub mod tower_port;
pub mod mounted_gun;
pub mod sound_test;
pub mod options_menu;
pub mod memcard;
pub mod mission;
pub mod mission_props;
pub mod msg_select;
pub mod motion;
pub mod obstacle;
pub mod pads;
pub mod pickup;
pub mod platforms;
pub mod pow;
pub mod quad_prop;
pub mod mob;
pub mod shield;
pub mod shrapnel;
pub mod sniper;
pub mod breakable;
pub mod armored_car;
pub mod rescue_squad;
pub mod prisoner;
pub mod player;
pub mod player_air;
pub mod player_fire;
pub mod player_ground;
pub mod player_arm;
pub mod player_hud;
pub mod player_ride;
pub mod props;
pub mod rank;
pub mod palette;
pub mod parachute;
pub mod render;
pub mod rng;
pub mod roller;
pub mod scene;
pub mod script;
pub mod score;
pub mod scenery;
pub mod scroll;
pub mod slope;
pub mod slug;
pub mod slug_arm;
pub mod slug_drive;
pub mod slug_fire;
pub mod slug_hit;
pub mod slug_attack;
pub mod slug_crouch;
pub mod slug_death;
pub mod spawner;
pub mod explosion;
pub mod slug_shell;
pub mod slug_hunker;
pub mod slug_idle;
pub mod results;
pub mod slug_jump;
pub mod soldier;
pub mod sprite;
pub mod sound;
pub mod title;
pub mod trig;
pub mod turret;
pub mod turret_car;
pub mod tank;
pub mod tasks;
pub mod thrown;
pub mod barrel;
pub mod bazooka;
pub mod bazooka_squad;
pub mod camper;
pub mod rebel_tank;
pub mod ending;
pub mod cutscene;
pub mod cannon;
pub mod bazooka_weapon;
pub mod smoke;
pub mod tower;
pub mod tower_soldier;
pub mod player_death;
pub mod frag;
pub mod rocket_vehicle;
pub mod scripted_prop;
pub mod window_soldier;
pub mod continue_count;
pub mod dropped_weapon;
pub mod drops;
pub mod bounce;
pub mod squad_carrier;
pub mod miniboss_finale;
pub mod miniboss_stage;
pub mod sign;
pub mod enemy46;
pub mod melee_guard;
pub mod nest;
pub mod fortress;
pub mod video;
pub mod walker;
pub mod wheels;
pub mod squad;
pub mod flying_squad;
pub mod path_script;
pub mod formation;
pub mod airship;
pub mod m4_carrier;
pub mod allen;

use crate::mem::Memory;

/// Decrement that stops at 0.
pub(crate) fn dec_to_zero(m: &mut impl Memory, addr: u32) {
    let v = m.read_u8(addr);
    if v != 0 {
        m.write_u8(addr, v - 1);
    }
}

pub(crate) fn inc_u8(m: &mut impl Memory, addr: u32) {
    let v = m.read_u8(addr);
    m.write_u8(addr, v.wrapping_add(1));
}

pub(crate) fn inc_u16(m: &mut impl Memory, addr: u32) {
    let v = m.read_u16(addr);
    m.write_u16(addr, v.wrapping_add(1));
}

pub(crate) fn fill(m: &mut impl Memory, addr: u32, len: u32, v: u8) {
    for i in 0..len {
        m.write_u8(addr + i, v);
    }
}

pub(crate) fn copy(m: &mut impl Memory, src: u32, dst: u32, len: u32) {
    for i in 0..len {
        let b = m.read_u8(src + i);
        m.write_u8(dst + i, b);
    }
}

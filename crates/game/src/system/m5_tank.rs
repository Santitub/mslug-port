//! Mission 5 tank: advances and turns around at the edges; with little health
//! backs to its place, stops and keeps watch while its parts attack: turret
//! (with flash), cabin cannon (casings and shrapnel), rocket launcher (rockets
//! that follow a path) and crewman.
//!
//! The parts follow the tank by copying its position, its shake (`+$77`,
//! `+$78`) and its pose (`+$76`, script from table `+$8C`).
//! Original: `M5Tank_Tmpl76_072fc8` … `M5Tank_SpawnDebrisD_0745b0`
//! (`asm/enemies/bosses/m5tank_finalboss_scriptedprop_071ffc.s`).

use super::boss_part::parent_gone;
use super::{
    anim, collision, contact, events, explosion, final_boss, fort, hits, items, m5_boss, motion,
    path_script, pickup, platforms, scroll, slug, soldier, sound, spawner, tasks, walker,
};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{m5_tank as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a);
    m.write_u16(a, v.wrapping_add(d));
}

fn set_bits(m: &mut impl Memory, a: u32, bits: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v | bits);
}

fn clear_bits(m: &mut impl Memory, a: u32, bits: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v & !bits);
}

/// Subtracts 1 from word `a` and tells whether it is 0 or less.
fn tick(m: &mut impl Memory, a: u32) -> bool {
    add16(m, a, 0xFFFF);
    m.read_u16(a) as i16 <= 0
}

fn attr_layer(m: &mut impl Memory, t: u32, attr: u16, layer: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::LAYER_KEEP) | layer);
}

fn child(m: &mut impl Memory, t: u32, h: u32) -> u32 {
    let c = tasks::spawn(m, h, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

/// Script `table[i]` if not `-1`.
fn start_from(m: &mut impl Memory, t: u32, table: u32, i: u32) {
    let s = m.read_u32(table + i * 4);
    if taken(m, s != L::NONE, 16) {
        anim::start(m, t, s);
    }
}

fn by_diff(m: &mut impl Memory, t: u32, table: u32) -> u16 {
    soldier::by_difficulty(m, t, table)
}

/// Copies bit 7 of the parent's `+$5A` to its own bit 0.
fn inherit_flash(m: &mut impl Memory, t: u32) {
    let p = owner(m, t);
    let on = m.read_u8(p + L::FLAGS3) & 0x80 != 0;
    if taken(m, on, 16) {
        set_bits(m, t + L::FLAGS3, 1);
    }
}

fn parent_tail(m: &mut impl Memory, t: u32) -> Flow {
    m.spend(16);
    let go = parent_gone(m, t);
    when(m, t, go, L::FINISH);
    m.spend(16);
    Flow::Return
}

// --- Tank ---------------------------------------------------------------

/// Setup of the tank and its parts. Original: `M5Tank_Tmpl76_072fc8`.
pub fn tank(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(628);
    sound::play(m, L::SND_START);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u16(t + L::TIMER_1C, 0x16);
    slug::add_timer(m, t);
    m.write_u32(t + L::ATTACKS_B, L::ATTACKS_IDLE);
    m.write_u32(t + L::ATTACKS, L::TANK_ATTACKS);
    m.write_u32(t + L::HITBOX, L::TANK_HITBOX);
    attr_layer(m, t, 0x4000, 0x14);
    let hp = by_diff(m, t, L::TANK_HP);
    m.write_u16(t + L::HP, hp);
    let r = by_diff(m, t, L::TANK_HP_RETREAT);
    m.write_u16(t + L::HP_RETREAT, r);
    collision::snap_to_ground(m, t);
    let c = child(m, t, L::PART);
    m.write_u16(c + L::AMMO, 0x3C);
    let c = child(m, t, L::HULL);
    m.write_u16(c + L::PRIO_ADD, 0);
    let c = child(m, t, L::CABIN);
    m.write_u16(c + L::PRIO_ADD, 0xFFFF);
    let c = child(m, t, L::LAUNCHER);
    m.write_u16(c + L::PRIO_ADD, 0xFFFF);
    child(m, t, L::GUN);
    m.write_u8(t + L::DIR, 0);
    m.write_u8(t + L::PHASE, 0);
    m.write_u16(t + L::SPEED, L::START_SPEED);
    sound::play(m, L::SND_ENGINE);
    drive(m)
}

/// Advances; when hurt, goes back. Original: `M5Tank_Drive_0730bc`.
pub fn drive(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let hurt = m.read_u8(t + L::PHASE) != 0;
    if branch(m, hurt) {
        return retreat(m);
    }
    m.spend(16);
    let edge = in_screen(m, t);
    if branch(m, edge) {
        return turn(m);
    }
    let mut v = m.read_u16(t + L::SPEED);
    let mut k = 4;
    m.spend(32 + 74 + 44);
    let left = m.read_u8(t + L::DIR) & 1 == 0;
    if taken(m, left, 8) {
        k = 0;
        v = v.wrapping_neg();
    }
    m.write_u16(t + L::VEL_X, v);
    let i = u32::from(m.read_u8(t + L::VARIANT) & 3) + k;
    start_from(m, t, L::DRIVE_ANIMS, i);
    m.write_u32(t + L::ATTACKS_B, L::ATTACKS_DRIVE);
    set_handler(m, t, L::DRIVE_LOOP);
    drive_loop(m)
}

/// Original: `M5Tank_Drive_0730bc` (`$07311A`).
pub fn drive_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    contact::touch_players(m, t);
    let go = motion::walk_c(m, t);
    when(m, t, go, L::TURN_STATE);
    m.spend(16);
    let go = must_turn(m, t);
    when(m, t, go, L::TURN_STATE);
    m.spend(26);
    anim::step(m, t);
    hit_tail(m)
}

/// About-turn while stopped. Original: `M5Tank_Turn_073148`.
pub fn turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(142);
    let d = m.read_u8(t + L::DIR);
    m.write_u8(t + L::DIR, d ^ 1);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::TIMER, 0x3C);
    let i = u32::from(m.read_u8(t + L::VARIANT) & 7);
    start_from(m, t, L::TURN_ANIMS, i);
    m.write_u32(t + L::ATTACKS_B, L::ATTACKS_IDLE);
    set_handler(m, t, L::TURN_LOOP);
    turn_loop(m)
}

/// Original: `M5Tank_Turn_073148` (`$07318A`).
pub fn turn_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let go = tick(m, t + L::TIMER);
    when(m, t, go, L::DRIVE);
    m.spend(10);
    hit_tail(m)
}

/// Goes back to its place at half speed. Original: `M5Tank_Retreat_0731b4`.
pub fn retreat(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    let (gx, _) = anim::world_to_screen(m, L::GOAL_WORLD.0, L::GOAL_WORLD.1);
    m.write_u16(t + L::GOAL_X, gx);
    let mut v = ((m.read_u16(t + L::SPEED) as i16) >> 1) as u16;
    let mut k = 4;
    m.write_u8(t + L::DIR, 1);
    let left = (gx as i16) < m.read_u16(t + L::X) as i16;
    m.spend(74 + 56);
    if taken(m, left, 20) {
        k = 0;
        v = v.wrapping_neg();
        m.write_u8(t + L::DIR, 0);
    }
    m.write_u16(t + L::VEL_X, v);
    let i = u32::from(m.read_u8(t + L::VARIANT) & 3) + k;
    start_from(m, t, L::RETREAT_ANIMS, i);
    m.write_u32(t + L::ATTACKS_B, L::ATTACKS_DRIVE);
    m.write_u16(t + L::TIMER, 0xB4);
    set_handler(m, t, L::RETREAT_LOOP);
    retreat_loop(m)
}

/// Original: `M5Tank_Retreat_0731b4` (`$073226`).
pub fn retreat_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    contact::touch_players(m, t);
    // The original does not check the result.
    motion::walk_c(m, t);
    let go = at_goal_x(m, t);
    when(m, t, go, L::PAUSE);
    m.spend(44);
    anim::step(m, t);
    let go = tick(m, t + L::TIMER);
    when(m, t, go, L::PAUSE);
    m.spend(10);
    hit_tail(m)
}

/// Stop before phase 2. Original: `M5Tank_Pause_07325e`.
pub fn pause(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    m.write_u16(t + L::TIMER, 0x14);
    m.write_u8(t + L::PHASE, 2);
    m.write_u32(t + L::ATTACKS_B, L::ATTACKS_IDLE);
    set_handler(m, t, L::PAUSE_LOOP);
    pause_loop(m)
}

/// Counts and goes on with the body of the phase 2 loop. Original:
/// `M5Tank_Pause_07325e` (`$073278`).
pub fn pause_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let go = tick(m, t + L::TIMER);
    when(m, t, go, L::PHASE2);
    m.spend(10);
    phase2_loop(m)
}

/// Original: `M5Tank_Phase2_073290`.
pub fn phase2(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    sound::play(m, L::SND_PHASE2);
    anim::start(m, t, L::ANIM_PHASE2);
    set_handler(m, t, L::PHASE2_LOOP);
    phase2_loop(m)
}

/// Original: `M5Tank_Phase2_073290` (`$0732AC`).
pub fn phase2_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::PHASE3);
    m.spend(16);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 52) {
        clear_bits(m, t + L::FLAGS2, L::HIT);
        fort::hit_sound(m, t, L::HIT_SOUNDS);
    }
    m.spend(10);
    dead_tail(m)
}

/// Keeps watch with the turret; immortal until the wait ends. Original:
/// `M5Tank_Phase3_0732e8`.
pub fn phase3(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    let w = by_diff(m, t, L::WATCH_TIME);
    m.write_u16(t + L::WATCH_TIMER, w);
    m.write_u8(t + L::WATCH, 0);
    events::spawn_watch(m, L::WATCH_LIST, L::WATCH_FLAG);
    set_handler(m, t, L::PHASE3_LOOP);
    phase3_loop(m)
}

/// Original: `M5Tank_Phase3_0732e8` (`$073312`).
pub fn phase3_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 52) {
        clear_bits(m, t + L::FLAGS2, L::HIT);
        fort::hit_sound(m, t, L::HIT_SOUNDS);
    }
    add16(m, t + L::WATCH_TIMER, 0xFFFF);
    let over = m.read_u16(t + L::WATCH_TIMER) as i16 <= -1;
    m.spend(28);
    if taken(m, over, 12) {
        m.write_u16(t + L::WATCH_TIMER, 0xFFFF);
    }
    m.spend(16);
    let dead = fort::dead(m, t);
    if taken(m, dead, 16) {
        let early = m.read_u16(t + L::WATCH_TIMER) as i16 > 0;
        let cost = if branch(m, early) { 28 } else { 38 };
        m.spend(cost);
        if early {
            clear_bits(m, t + L::FLAGS2, L::DEAD);
            m.write_u16(t + L::HP, L::REVIVE_HP);
        } else {
            set_handler(m, t, L::DIE);
        }
    }
    m.spend(10);
    attack_tail(m)
}

/// Hits: with little health starts to back off. Original: `$073382`.
fn hit_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 64) {
        clear_bits(m, t + L::FLAGS2, L::HIT);
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        let hp = m.read_u16(t + L::HP) as i16;
        let fresh = m.read_u8(t + L::PHASE) == 0;
        let low = hp <= m.read_u16(t + L::HP_RETREAT) as i16;
        if taken(m, fresh, 24) && taken(m, low, 96) {
            m.write_u8(t + L::PHASE, 1);
            spawner::install(m, t, L::RETREAT_SPAWN);
            sound::play(m, L::SND_RETREAT);
            set_handler(m, t, L::RETREAT);
        }
    }
    dead_tail(m)
}

/// Out of health too early: revives with a little. Original: `$0733D4`.
fn dead_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let dead = fort::dead(m, t);
    if taken(m, dead, 80) {
        m.write_u16(t + L::HP, L::REVIVE_HP);
        clear_bits(m, t + L::FLAGS2, L::DEAD);
        set_bits(m, t + L::FLAGS3, 1);
        fort::hit_sound(m, t, L::HIT_SOUNDS);
    }
    attack_tail(m)
}

/// Original: `$0733FC`.
fn attack_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    Flow::Return
}

/// Death. Original: `M5Tank_Die_07340a`.
pub fn die(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    cells_die(m, t);
    m.write_u8(L::SCRATCH_FLAG, 0);
    sound::play(m, L::SND_DIE);
    m.write_u8(t + L::PHASE, 6);
    anim::start(m, t, L::ANIM_DIE);
    set_handler(m, t, L::DIE_LOOP);
    die_loop(m)
}

/// Original: `M5Tank_Die_07340a` (`$073436`).
pub fn die_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let ended = anim::step(m, t);
    if taken(m, ended, 44) {
        m.write_u8(L::BOSS_FLAG, 0);
        set_handler(m, t, L::SINK);
    }
    m.spend(16);
    Flow::Return
}

/// Original: `M5Tank_Sink_073454`.
pub fn sink(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::ANIM_SINK);
    set_handler(m, t, L::SINK_LOOP);
    sink_loop(m)
}

/// Original: `M5Tank_Sink_073454` (`$073466`).
pub fn sink_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::EXPLODE);
    m.spend(28);
    m.write_u8(t + L::WATCH, 0xFF);
    Flow::Return
}

/// Three explosions and smoke. Original: `M5Tank_Explode_073484`.
pub fn explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(296);
    add16(m, t + L::Y, 0x20);
    sound::play(m, L::SND_EXPLODE);
    for dx in L::EXPLOSION_DX {
        let c = child(m, t, L::EXPLOSION_B);
        add16(m, c + L::X, dx);
    }
    smoke_column(m, t);
    add16(m, t + L::Y, 0xFFE0);
    anim::step(m, t);
    tasks::finish(m)
}

/// Original: `JmpToScheduler_0734f4`.
pub fn finish(m: &mut impl Machine) -> Flow {
    m.spend(8);
    tasks::finish(m)
}

/// Kills the children and ends. Original: `Jsr5B6ThenJmpScheduler_0734fc`.
pub fn gone(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

// --- Piezas ---------------------------------------------------------------

/// Hull. Original: `M5Tank_Hull_07350a`.
pub fn hull(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(156);
    m.write_u32(t + L::POSE_SCRIPTS, L::HULL_SCRIPTS);
    m.write_u32(t + L::ATTACKS, L::HULL_ATTACKS);
    m.write_u16(t + L::HP, L::HULL_HP);
    anim::alloc_entry(m, t, L::GFX_B);
    m.write_u16(t + L::TIMER_1C, 0x17);
    slug::add_timer(m, t);
    anim::start(m, t, L::ANIM_HULL);
    set_handler(m, t, L::HULL_LOOP);
    hull_loop(m)
}

/// Original: `M5Tank_Hull_07350a` (`$073548`).
pub fn hull_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    follow_sprite(m, t);
    anim::step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 52) {
        clear_bits(m, t + L::FLAGS2, L::HIT);
        fort::hit_sound(m, t, L::HIT_SOUNDS);
    }
    m.spend(16);
    let go = fort::dead(m, t);
    when(m, t, go, L::PART_EXPLODE);
    let p = owner(m, t);
    m.spend(28);
    let go = m.read_u8(p + L::PHASE) != 0;
    when(m, t, go, L::PART_EXPLODE);
    m.spend(32);
    let go = m.read_u8(p + L::POSE) == 6;
    when(m, t, go, L::PART_EXPLODE);
    m.spend(16);
    Flow::Return
}

/// Original: `M5Tank_PartExplode_0735a6`.
pub fn part_explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(42);
    m.write_u32(t + L::ATTACKS, L::NONE);
    add16(m, t + L::Y, 0x40);
    explosion::start(m, 8)
}

/// Cabin with its crewman. Original: `M5Tank_Cabin_0735b8`.
pub fn cabin(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(280);
    m.write_u8(t + L::SIGNAL, 0);
    let c = child(m, t, L::CREW_TASK);
    m.write_u32(t + L::CREW, c);
    m.write_u16(c + 0x98, 0x120);
    m.write_u8(c + 0x9A, 0xE0);
    m.write_u8(c + 0x9B, 0x38);
    m.write_u8(c + 0x9C, 0xFF);
    m.write_u8(c + 0x9D, 0);
    m.write_u8(c + 0x9E, 1);
    m.write_u32(t + L::POSE_SCRIPTS, L::CABIN_SCRIPTS);
    anim::alloc_entry(m, t, L::GFX_B);
    m.write_u16(t + L::TIMER_1C, 0x17);
    slug::add_timer(m, t);
    anim::start(m, t, L::ANIM_CABIN);
    set_handler(m, t, L::CABIN_LOOP);
    cabin_loop(m)
}

/// With pose 5 kills the crewman. Original: `M5Tank_Cabin_0735b8` (`$073624`).
pub fn cabin_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let wrecked = m.read_u8(t + L::POSE) == 5;
    if taken(m, wrecked, 60) {
        let c = m.read_u32(t + L::CREW);
        set_bits(m, c + L::FLAGS2, L::DEAD);
        set_handler(m, t, L::CABIN_LOOP_B);
    }
    cabin_loop_b(m)
}

/// Original: `M5Tank_Cabin_0735b8` (`$07363E`).
pub fn cabin_loop_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    follow_sprite(m, t);
    inherit_flash(m, t);
    anim::step(m, t);
    let whole = m.read_u8(t + L::POSE) != 5;
    m.spend(32);
    if taken(m, whole, 48) {
        let c = m.read_u32(t + L::CREW);
        m.write_u8(c + L::ANIM_RATE_2, 2);
        let v = m.read_u8(t + 0x9B);
        m.write_u8(c + 0x9B, v);
    }
    parent_tail(m, t)
}

/// Rocket launcher: rocket bursts. Original: `M5Tank_Launcher_073688`.
pub fn launcher(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(236);
    m.write_u8(t + L::SHOT_ID, 0);
    let n = by_diff(m, t, L::SALVO);
    m.write_u8(t + L::COUNT, n as u8);
    let w = by_diff(m, t, L::SALVO_WAIT);
    m.write_u16(t + L::TIMER, w);
    m.write_u32(t + L::POSE_SCRIPTS, L::LAUNCHER_SCRIPTS);
    anim::alloc_entry(m, t, L::LAUNCHER_GFX);
    m.write_u16(t + L::TIMER_1C, 0x18);
    slug::add_timer(m, t);
    anim::start(m, t, L::ANIM_LAUNCHER);
    set_handler(m, t, L::LAUNCHER_LOOP);
    launcher_loop(m)
}

/// Original: `M5Tank_Launcher_073688` (`$0736DC`).
pub fn launcher_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    follow_sprite(m, t);
    inherit_flash(m, t);
    anim::step(m, t);
    m.spend(44);
    let over = tick(m, t + L::TIMER);
    if taken(m, over, 92) {
        spawn_rocket(m, t);
        let w = by_diff(m, t, L::ROCKET_WAIT);
        m.write_u16(t + L::TIMER, w);
        let n = m.read_u8(t + L::COUNT).wrapping_sub(1);
        m.write_u8(t + L::COUNT, n);
        if taken(m, n as i8 <= 0, 96) {
            let n = by_diff(m, t, L::SALVO);
            m.write_u8(t + L::COUNT, n as u8);
            let w = by_diff(m, t, L::SALVO_WAIT);
            m.write_u16(t + L::TIMER, w);
        }
    }
    parent_tail(m, t)
}

/// Torreta. Original: `M5Tank_Turret_07375c`.
pub fn turret(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(192);
    cells_turret(m, t);
    let hp = by_diff(m, t, L::TURRET_HP);
    m.write_u16(t + L::HP, hp);
    m.write_u32(t + L::HITBOX, L::TURRET_HITBOX);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u16(t + L::TIMER_1C, 0x17);
    slug::add_timer(m, t);
    anim::start(m, t, L::ANIM_TURRET);
    set_handler(m, t, L::TURRET_LOOP);
    turret_loop(m)
}

/// Original: `M5Tank_Turret_07375c` (`$0737A0`).
pub fn turret_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::TURRET_FIRE);
    turret_tail(m)
}

/// Hits and death of the turret. Original: `$0737BC`.
fn turret_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 68) {
        super::score::award_by_attack(m, t);
        clear_bits(m, t + L::FLAGS2, L::HIT);
        fort::hit_sound(m, t, L::HIT_SOUNDS);
    }
    m.spend(16);
    let go = fort::dead(m, t);
    when(m, t, go, L::TURRET_DIE);
    m.spend(32);
    let p = owner(m, t);
    let go = m.read_u8(p + L::POSE) == 5;
    when(m, t, go, L::TURRET_WRECK);
    m.spend(16);
    Flow::Return
}

/// Flash, and on to aim. Original: `M5Tank_TurretFire_073804`.
pub fn turret_fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    child(m, t, L::MUZZLE);
    aim(m)
}

/// Original: `M5Tank_TurretAim_073814`.
pub fn aim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(124);
    m.write_u8(t + L::SIGNAL, 0);
    let w = by_diff(m, t, L::AIM_TIME);
    m.write_u16(t + L::TIMER, w);
    anim::start(m, t, L::ANIM_AIM);
    set_handler(m, t, L::AIM_LOOP);
    aim_loop(m)
}

/// Original: `M5Tank_TurretAim_073814` (`$07383C`).
pub fn aim_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let go = tick(m, t + L::TIMER);
    when(m, t, go, L::RECOIL);
    m.spend(10);
    turret_tail(m)
}

/// Original: `M5Tank_TurretRecoil_073866`.
pub fn recoil(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    m.write_u8(t + L::SIGNAL_DONE, 0);
    let w = by_diff(m, t, L::RECOIL_TIME);
    m.write_u16(t + L::TIMER, w);
    set_handler(m, t, L::RECOIL_LOOP);
    recoil_loop(m)
}

/// Waits and fires; goes on in the body of the firing loop. Original:
/// `M5Tank_TurretRecoil_073866` (`$073880`).
pub fn recoil_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let over = tick(m, t + L::TIMER);
    if taken(m, over, 76) {
        m.write_u8(t + L::SIGNAL, 1);
        anim::start(m, t, L::ANIM_RECOIL);
        set_handler(m, t, L::RECOIL_LOOP_B);
    }
    recoil_loop_b(m)
}

/// At the end of the burst aims again; tells the cannon. Original:
/// `M5Tank_TurretRecoil_073866` (`$0738A8`).
pub fn recoil_loop_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let go = m.read_u8(t + L::SIGNAL_DONE) != 0;
    when(m, t, go, L::AIM);
    m.spend(38);
    let p = owner(m, t);
    m.write_u8(p + L::RELOAD, 1);
    turret_tail(m)
}

/// Original: `M5Tank_TurretDie_0738d6`.
pub fn turret_die(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    spawn_scrap(m, t);
    turret_wreck(m)
}

/// Turret destroyed: the tank goes to phase 5. Original:
/// `M5Tank_TurretWreck_0738da`.
pub fn turret_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(166);
    let p = owner(m, t);
    m.write_u8(p + L::PHASE, 5);
    m.write_u32(t + L::HITBOX, L::NONE);
    sound::play(m, L::SND_TURRET_DIE);
    m.write_u32(t + L::ATTACKS, L::NONE);
    anim::start(m, t, L::ANIM_TURRET_WRECK);
    set_handler(m, t, L::TURRET_WATCH);
    m.write_u8(t + L::WATCH, 0xFF);
    turret_wreck_loop(m)
}

/// Original: `M5Tank_TurretWreck_Watch_07391a`.
pub fn turret_watch(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    m.write_u8(t + L::WATCH, 0);
    events::spawn_watch(m, L::TURRET_WATCH_LIST, L::WATCH_FLAG);
    set_handler(m, t, L::TURRET_WRECK_LOOP);
    turret_wreck_loop(m)
}

/// Original: `M5Tank_TurretWreck_Watch_07391a` (`$073934`).
pub fn turret_wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    parent_tail(m, t)
}

/// Cabin cannon. Original: `M5Tank_Gun_073952`.
pub fn gun(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(228);
    let w = by_diff(m, t, L::GUN_WAIT);
    m.write_u16(t + L::TIMER, w);
    let n = by_diff(m, t, L::GUN_BURSTS);
    m.write_u8(t + L::COUNT, n as u8);
    m.write_u8(t + L::SHOT_ID, 0);
    let a = by_diff(m, t, L::GUN_AMMO);
    m.write_u8(t + L::AMMO, a as u8);
    anim::alloc_entry(m, t, L::GFX_B);
    m.write_u32(t + L::POSE_SCRIPTS, L::GUN_SCRIPTS);
    anim::start(m, t, L::ANIM_GUN);
    gun_arm(m)
}

/// Original: `M5Tank_Gun_073952` (`$0739A4`).
pub fn gun_arm(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::GUN_LOOP);
    gun_loop(m)
}

/// Reloads when the turret fires; otherwise, waits to fire. Original:
/// `M5Tank_Gun_073952` (`$0739AA`).
pub fn gun_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    follow_sprite_b(m, t, true);
    let p = owner(m, t);
    let reload = m.read_u8(p + L::RELOAD);
    m.write_u8(p + L::RELOAD, 0);
    if !branch(m, reload == 0) {
        m.spend(70);
        m.write_u8(t + L::SHOT_ID, 0);
        let a = by_diff(m, t, L::GUN_AMMO);
        m.write_u8(t + L::AMMO, a as u8);
    } else {
        let ph = m.read_u8(p + L::PHASE);
        m.spend(32);
        if !branch(m, ph == 2) {
            m.spend(16);
            if taken(m, ph != 3, 32) {
                let go = tick(m, t + L::TIMER);
                when(m, t, go, L::GUN_FIRE);
            }
        }
    }
    m.spend(16);
    anim::step(m, t);
    gun_tail(m)
}

/// Original: `$073A0C`.
fn gun_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let p = owner(m, t);
    let go = m.read_u8(p + L::PHASE) == 6;
    when(m, t, go, L::FINISH);
    parent_tail(m, t)
}

/// Cannon shot (script by the tank's pose). Original: `M5Tank_GunFire_073a32`.
pub fn gun_fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(134);
    let p = owner(m, t);
    let k = usize::from(m.read_u8(p + L::PHASE) as i8 > 2);
    let cost = if branch(m, k == 0) { 48 } else { 58 };
    m.spend(cost);
    let w = by_diff(m, t, L::GUN_FIRE_WAIT[k]);
    m.write_u16(t + L::TIMER, w);
    let p = owner(m, t);
    let i = u32::from(m.read_u8(p + L::POSE) & 0x1F);
    start_from(m, t, L::GUN_FIRE_ANIMS, i);
    set_handler(m, t, L::GUN_FIRE_LOOP);
    gun_fire_loop(m)
}

/// Original: `M5Tank_GunFire_073a32` (`$073A92`).
pub fn gun_fire_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    follow_sprite_b(m, t, false);
    let ended = anim::step(m, t);
    if taken(m, ended, 60) {
        set_handler(m, t, L::GUN_ARM);
        let n = m.read_u8(t + L::COUNT).wrapping_sub(1);
        m.write_u8(t + L::COUNT, n);
        if taken(m, n as i8 <= 0, 156) {
            m.write_u8(t + L::SHOT_ID, 0);
            let a = by_diff(m, t, L::GUN_AMMO);
            m.write_u8(t + L::AMMO, a as u8);
            let w = by_diff(m, t, L::GUN_WAIT);
            m.write_u16(t + L::TIMER, w);
            let n = by_diff(m, t, L::GUN_BURSTS);
            m.write_u8(t + L::COUNT, n as u8);
        }
    }
    m.spend(10);
    gun_tail(m)
}

/// Cannon casing. Original: `M5Tank_Casing_073aee`.
pub fn casing(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(164);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u16(t + L::TIMER_1C, 0x16);
    slug::add_timer(m, t);
    attr_layer(m, t, L::CASING_ATTR, 0x14);
    anim::start(m, t, L::ANIM_CASING);
    set_handler(m, t, L::CASING_LOOP);
    casing_loop(m)
}

/// Original: `M5Tank_Casing_073aee` (`$073B2C`).
pub fn casing_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    inherit_flash(m, t);
    m.spend(48);
    anim::step(m, t);
    let p = owner(m, t);
    let go = m.read_u8(p + L::POSE) == 5;
    when(m, t, go, L::CASING_GROUND);
    m.spend(16);
    Flow::Return
}

/// Original: `M5Tank_CasingGround_073b62`.
pub fn casing_ground(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::ANIM_CASING_GROUND);
    set_handler(m, t, L::CASING_GROUND_LOOP);
    casing_ground_loop(m)
}

/// Original: `M5Tank_CasingGround_073b62` (`$073B74`).
pub fn casing_ground_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    parent_tail(m, t)
}

/// Original: `M5Tank_CasingExplode_073b92`.
pub fn casing_explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(62);
    attr_layer(m, t, 0x4000, 0);
    explosion::start(m, 5)
}

/// Rocket in the tube. Original: `M5Tank_Rocket_Launch_073bac`.
pub fn rocket(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(124);
    set_bits(m, t + L::FLAGS_6B, 0x10);
    anim::alloc_entry(m, t, L::ROCKET_GFX);
    m.write_u16(t + L::DIRECTION, 0x10);
    m.write_u16(t + L::PRIO_ADD, 0);
    anim::start(m, t, L::ANIM_ROCKET);
    set_handler(m, t, L::ROCKET_LOOP);
    rocket_loop(m)
}

/// Original: `M5Tank_Rocket_Launch_073bac` (`$073BD8`).
pub fn rocket_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    follow_gun(m, t);
    let ended = anim::step(m, t);
    if taken(m, ended, 48) {
        sound::play(m, L::SND_ROCKET);
        set_handler(m, t, L::ROCKET_FLY);
    }
    rocket_view(m)
}

/// Original: `$073BF6`.
fn rocket_view(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let p = owner(m, t);
    let go = m.read_u8(p + L::POSE) == 5;
    when(m, t, go, L::ROCKET_EXPLODE);
    m.spend(40);
    let go = items::out_of_view_seen(m, t, Some(L::ROCKET_MARGINS));
    when(m, t, go, L::GONE);
    m.spend(16);
    Flow::Return
}

/// Flies off along one of the paths. Original: `M5Tank_Rocket_Fly_073c28`.
pub fn rocket_fly(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(346);
    m.write_u16(t + L::TURN, 0);
    m.write_u16(t + L::HP, 0x14);
    m.write_u16(t + L::SPEED, L::ROCKET_SPEED);
    add16(m, t + L::X, 0xFFC8);
    add16(m, t + L::Y, 0xF);
    let mut table = L::ROCKET_PATHS[0];
    let aimed = m.read_u8(t + L::AMMO) == 0;
    if taken(m, aimed, 48) {
        let p = owner(m, t);
        let gp = owner(m, p);
        let last = m.read_u8(gp + L::PHASE) == 5;
        if taken(m, last, 20) {
            table = L::ROCKET_PATHS[1];
        }
    }
    let i = u32::from(m.read_u8(t + L::SHOT_ID) & 0xF) * 2;
    let k = u32::from(m.read_u16(table + i) & 0xF);
    let path = m.read_u32(L::PATHS + k * 4);
    m.write_u32(t + L::PATH, path);
    m.write_u16(t + L::PATH_POS, 0);
    m.write_u8(t + L::PATH_STEP, 0);
    attr_layer(m, t, 0xD000, 0x14);
    anim::start(m, t, L::ANIM_ROCKET_FLY);
    set_handler(m, t, L::ROCKET_FLY_LOOP);
    rocket_fly_loop(m)
}

/// Original: `M5Tank_Rocket_Fly_073c28` (`$073CBA`).
pub fn rocket_fly_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = path_script::step_ctx(m, t);
    when(m, t, go, L::ROCKET_EXPLODE);
    m.spend(60);
    let d = u16::from(m.read_u8(t + L::ANGLE)) >> 3;
    m.write_u16(t + L::DIRECTION, d);
    anim::step(m, t);
    rocket_tail(m)
}

/// Original: `$073CDE`.
fn rocket_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    hits::run_attack_list(m, t);
    let go = m.read_u8(t + L::FLAGS2) & L::BLAST != 0;
    when(m, t, go, L::CASING_EXPLODE);
    m.spend(16);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 52) {
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        clear_bits(m, t + L::FLAGS2, L::HIT);
    }
    m.spend(16);
    let go = fort::dead(m, t);
    when(m, t, go, L::ROCKET_EXPLODE);
    m.spend(10);
    rocket_view(m)
}

/// Original: `M5Tank_Rocket_Explode_073d76`.
pub fn rocket_explode(m: &mut impl Machine) -> Flow {
    m.spend(30);
    sound::play(m, L::SND_ROCKET_HIT);
    casing_explode(m)
}

/// Ground missile: goes straight up and falls on passing its destination X
/// (`+$98` speed, `+$99` destination, in 1/16). Original:
/// `M5Missile_Tmpl77_073fca`.
pub fn missile(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(208);
    let v = u16::from(m.read_u8(t + L::AMMO)) << 4;
    m.write_u16(t + L::SPEED, v);
    m.write_u16(t + L::VEL_X, v.wrapping_neg());
    let g = u16::from(m.read_u8(t + L::AMMO + 1)) << 4;
    m.write_u16(t + L::GOAL_X, g);
    anim::alloc_entry(m, t, L::ROCKET_GFX);
    set_bits(m, t + L::FLAGS_6B, 0x10);
    anim::start(m, t, L::ANIM_ROCKET_FLY);
    set_handler(m, t, L::MISSILE_LOOP);
    missile_loop(m)
}

/// Original: `M5Missile_Tmpl77_073fca` (`$07400E`).
pub fn missile_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    let passed = m.read_u16(t + L::GOAL_X) as i16 >= m.read_u16(t + L::X) as i16;
    if taken(m, passed, 40) {
        m.write_u16(t + L::ACC_Y, 0xFFE0);
        set_handler(m, t, L::MISSILE_FALL);
    }
    missile_fall(m)
}

/// Original: `M5Missile_Tmpl77_073fca` (`$074026`).
pub fn missile_fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    let go = motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
    when(m, t, go, L::ROCKET_EXPLODE);
    m.spend(126);
    let vx = ((m.read_u16(t + L::VEL_X) as i16) >> 4) as u16;
    let vy = ((m.read_u16(t + L::VEL_Y) as i16) >> 4) as u16;
    let a = super::banner::atan2(m, vx, vy);
    m.write_u16(t + L::DIRECTION, u16::from(a >> 3) & 0x1F);
    anim::step(m, t);
    rocket_tail(m)
}

/// Turret flash, state `k` (0..5). Original: `M5Tank_Muzzle_073e5c`
/// (`$073E66`), `M5Tank_MuzzleB_073ed0` … `M5Tank_MuzzleE_073f9a`.
pub fn muzzle_state(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend([80, 64, 148, 108, 80][k]);
    match k {
        0 => m.write_u32(t + L::ATTACKS_B, L::MUZZLE_ATTACKS[0]),
        2 => {
            sound::play(m, L::SND_MUZZLE);
            m.write_u32(t + L::ATTACKS_B, L::MUZZLE_ATTACKS[1]);
            let n = by_diff(m, t, L::MUZZLE_BURSTS);
            m.write_u8(t + L::COUNT, n as u8);
        }
        3 => {
            let p = owner(m, t);
            m.write_u8(p + L::SIGNAL_DONE, 0xFF);
            m.write_u32(t + L::ATTACKS_B, L::NONE);
        }
        4 => m.write_u32(t + L::ATTACKS_B, L::NONE),
        _ => {}
    }
    // MuzzleD and MuzzleE share a script.
    anim::start(m, t, L::ANIM_MUZZLE[if k >= 3 { 4 } else { k }]);
    set_handler(m, t, L::MUZZLE_LOOPS[k]);
    muzzle_loop(m, k)
}

/// Original: `M5Tank_Muzzle_073e5c`.
pub fn muzzle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    anim::alloc_entry(m, t, L::MUZZLE_GFX);
    muzzle_state(m, 0)
}

/// Loop of state `k` of the flash.
pub fn muzzle_loop(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 0 { 64 } else { 32 });
    follow_muzzle(m, t);
    let done = anim::step(m, t);
    match k {
        0 => {
            let p = owner(m, t);
            let go = m.read_u8(p + L::SIGNAL) == 1;
            when(m, t, go, L::MUZZLE_STATES[1]);
        }
        2 => {
            if taken(m, done, 64) {
                anim::start(m, t, L::ANIM_MUZZLE[3]);
                let n = m.read_u8(t + L::COUNT).wrapping_sub(1);
                m.write_u8(t + L::COUNT, n);
                when(m, t, n as i8 <= 0, L::MUZZLE_STATES[3]);
            }
        }
        1 | 3 => when(m, t, done, L::MUZZLE_STATES[if k == 1 { 2 } else { 0 }]),
        4 => {
            when(m, t, done, L::GONE);
            m.spend(16);
            return Flow::Return;
        }
        _ => {}
    }
    m.spend(if k == 0 { 64 } else { 74 });
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    let p = owner(m, t);
    let go = m.read_u32(p + T::HANDLER) == L::TURRET_WATCH;
    when(m, t, go, L::MUZZLE_STATES[4]);
    m.spend(16);
    let go = parent_gone(m, t);
    when(m, t, go, L::MUZZLE_STATES[4]);
    m.spend(16);
    Flow::Return
}

/// Cannon shrapnel (speed from the table by ammunition and phase). Original:
/// `M5Tank_Frag_07405c`.
pub fn frag(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(278);
    attr_layer(m, t, 0xD000, 0x14);
    let p = owner(m, t);
    let ammo = u32::from(m.read_u8(p + L::AMMO));
    let gp = owner(m, p);
    let k = usize::from(m.read_u8(gp + L::PHASE) as i8 > 3);
    taken(m, k == 1, 20);
    let table = m.read_u32(L::FRAG_TABLES[k] + ammo * 4);
    let i = u32::from(m.read_u8(t + L::SHOT_ID) & 7) * 4;
    let vx = m.read_u16(table + i);
    m.write_u16(t + L::VEL_X, vx);
    let ay = m.read_u16(table + i + 2);
    m.write_u16(t + L::ACC_Y, ay);
    m.write_u16(t + L::VEL_Y, 0x100);
    walker::debris(m)
}

/// Smoke of the shot. Original: `M5Tank_SmokeB_0740c4`.
pub fn smoke(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::alloc_entry(m, t, L::SMOKE_GFX);
    anim::start(m, t, L::ANIM_SMOKE);
    set_handler(m, t, L::SMOKE_LOOP);
    smoke_loop(m)
}

/// Original: `M5Tank_SmokeB_0740c4` (`$0740E0`).
pub fn smoke_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::GONE);
    m.spend(20);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::GONE);
    m.spend(16);
    Flow::Return
}

// --- Auxiliares -----------------------------------------------------------

/// Has it reached the edge it is heading for? Original:
/// `M5Tank_InScreen_074122` (C).
pub fn in_screen(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16 + 16 + 36);
    let x = m.read_u16(t + L::X) as i16;
    let right = m.read_u8(t + L::DIR) & 1 != 0;
    if !branch(m, right) {
        let out = branch(m, x < L::EDGE_X.0);
        m.spend(if out { 0 } else { 10 });
        return out;
    }
    if branch(m, x > L::EDGE_X.1) {
        return true;
    }
    m.spend(36);
    let (gx, _) = anim::world_to_screen(m, L::GOAL_WORLD.0, L::GOAL_WORLD.1);
    branch(m, (gx as i16) < x)
}

/// [`in_screen`] or [`target_near`]. Original: `M5Tank_InScreenSetC_07410e`
/// (C).
pub fn must_turn(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16);
    let edge = in_screen(m, t);
    if branch(m, edge) {
        m.spend(36);
        return true;
    }
    m.spend(32);
    target_near(m, t)
}

/// Is a player close ahead (when going left)? Original:
/// `M5Tank_TargetNear_074166` (C).
pub fn target_near(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16);
    m.spend(36);
    let right = m.read_u8(t + L::DIR) & 1 != 0;
    if branch(m, right) {
        return false;
    }
    m.spend(16);
    let near = pickup::nearest_player_x(m, t);
    branch(m, near.is_none());
    let Some(p) = near else { return false };
    m.spend(32);
    let d = m.read_u16(t + L::X).wrapping_sub(m.read_u16(p + L::X)) as i16;
    branch(m, d < L::NEAR_X)
}

/// Is it within 16 pixels of its place? Original: `M5Tank_AtGoalX_074196` (C).
pub fn at_goal_x(m: &mut impl Memory, t: u32) -> bool {
    m.spend(44);
    let g = m.read_u16(t + L::GOAL_X);
    let x = m.read_u16(t + L::X) as i16;
    let (lo, hi) = (g.wrapping_sub(0x10) as i16, g.wrapping_add(0x10) as i16);
    m.spend(36);
    taken(m, lo < x, 12) && !branch(m, hi <= x)
}

/// Follows the tank with its shake. Original: `M5Tank_FollowParent_0741c0`
/// (returns the parent, which the original leaves in `a0`).
pub fn follow_parent(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(44);
    let p = m5_boss::copy_parent(m, t);
    let mut d = m.read_u16(t + L::PRIO_ADD);
    let up = m.read_u8(p + L::PHASE) >= 3;
    m.spend(108);
    if taken(m, up, 4) {
        d = d.wrapping_add(2);
    }
    add16(m, t + L::ATTR, d);
    let (dx, dy) = (m.read_u8(p + L::SHAKE[0]), m.read_u8(p + L::SHAKE[1]));
    m.write_u8(t + L::SHAKE[0], dx);
    m.write_u8(t + L::SHAKE[1], dy);
    add16(m, t + L::X, dx as i8 as u16);
    add16(m, t + L::Y, dy as i8 as u16);
    p
}

/// Also copies the parent's pose (and its script from `+$8C`). Original:
/// `M5Tank_FollowParentSprite_0741f8`.
pub fn follow_sprite(m: &mut impl Memory, t: u32) {
    m.spend(40);
    let p = follow_parent(m, t);
    let v = m.read_u8(p + L::POSE);
    m.spend(16);
    let same = v == m.read_u8(t + L::POSE);
    if branch(m, same) {
        return;
    }
    m.spend(70);
    m.write_u8(t + L::POSE, v);
    let table = m.read_u32(t + L::POSE_SCRIPTS);
    start_from(m, t, table, u32::from(v & 0x1F));
}

/// Position of the cannon on the cabin (`pose`: copying the pose). Original:
/// `M5Tank_FollowParentSpriteB_07422c` / `$074234`.
pub fn follow_sprite_b(m: &mut impl Memory, t: u32, pose: bool) {
    if pose {
        follow_sprite(m, t);
    } else {
        follow_parent(m, t);
    }
    let p = owner(m, t);
    m.spend(if pose { 26 } else { 16 } + 36 + 56);
    let up = m.read_u8(p + L::PHASE) as i8 >= 4;
    let dy = if taken(m, up, 4) { 0x76 } else { 0x58 };
    add16(m, t + L::Y, dy);
    add16(m, t + L::X, 0xFFE0);
    m.write_u16(t + L::ATTR, 0xC000);
}

/// Rocket in one of the two tubes. Original: `M5Tank_FollowParentGun_074260`.
pub fn follow_gun(m: &mut impl Memory, t: u32) {
    m.spend(48);
    let p = follow_parent(m, t);
    let odd = m.read_u8(t + L::SHOT_ID) & 1 != 0;
    m.spend(48);
    let (dy, dx) = if taken(m, odd, 16) {
        (m.read_u8(p + L::GUN_Y[1]), 0xFFF6)
    } else {
        (m.read_u8(p + L::GUN_Y[0]), 2)
    };
    add16(m, t + L::Y, u16::from(dy));
    add16(m, t + L::X, dx);
}

/// Original: `M5Tank_FollowParentMuzzle_07428c`.
pub fn follow_muzzle(m: &mut impl Memory, t: u32) {
    m.spend(60);
    m5_boss::copy_parent(m, t);
    add16(m, t + L::X, 0xFFD0);
    add16(m, t + L::Y, 0xFFF8);
}

/// New rocket (only from phase 5 on). Returns the child. Original:
/// `M5Tank_SpawnRocket_074336`.
pub fn spawn_rocket(m: &mut impl Memory, t: u32) -> Option<u32> {
    m.spend(16);
    m.spend(16);
    let wrecked = m.read_u8(t + L::POSE) == 5;
    if branch(m, wrecked) {
        return None;
    }
    m.spend(44);
    m.write_u8(t + L::ROCKET_KIND, 0);
    let p = owner(m, t);
    let ph = m.read_u8(p + L::PHASE);
    if branch(m, (ph as i8) < 5) {
        return None;
    }
    m.spend(32);
    if branch(m, ph == 2) {
        return None;
    }
    m.spend(16);
    if branch(m, ph == 3) {
        return None;
    }
    m.spend(16 + 100);
    if taken(m, ph == 4, 12) {
        m.write_u8(t + L::ROCKET_KIND, 0);
    }
    let c = child(m, t, L::ROCKET);
    let k = m.read_u8(t + L::ROCKET_KIND);
    m.write_u8(c + L::AMMO, k);
    let n = m.read_u8(t + L::SHOT_ID);
    m.write_u8(c + L::SHOT_ID, n);
    m.write_u8(t + L::SHOT_ID, n.wrapping_add(1));
    Some(c)
}

// --- Calls from the scripts ------------------------------------------------

/// Original: `M5Tank_SpawnCasing_07439a`.
pub fn spawn_casing(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(64);
    child(m, t, L::CASING)
}

/// New turret (and the tank's hit box). Original: `M5Tank_SpawnTurret_0743ac`.
pub fn spawn_turret(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(92);
    m.write_u32(t + L::HITBOX, L::TANK_HITBOX_B);
    let c = child(m, t, L::TURRET);
    m.write_u16(c + L::PRIO_ADD, 0);
    c
}

/// Original: `M5Tank_SpawnExplosion_0743ca`.
pub fn spawn_explosion(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(68);
    child(m, t, L::EXPLOSION_A)
}

/// Original: `M5Tank_SpawnExplosionB_0743de`.
pub fn spawn_explosion_b(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(124);
    sound::play(m, L::SND_EXPLOSION_B);
    child(m, t, L::EXPLOSION_B);
    spawner::install(m, t, L::EXPLOSION_SPAWN)
}

/// Original: `M5Tank_SpawnDebrisB_074408`.
pub fn spawn_debris_b(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(52);
    spawner::install(m, t, L::DEBRIS_SPAWN)
}

/// Smoke and shrapnel of the cannon. Original:
/// `M5Tank_SpawnSmokeAndFrag_074416`.
pub fn spawn_smoke_and_frag(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(216);
    sound::play(m, L::SND_FRAG);
    child(m, t, L::SMOKE);
    let c = child(m, t, L::FRAG);
    add16(m, c + L::X, 0xFFE4);
    add16(m, c + L::Y, 0xFFFC);
    let n = m.read_u8(t + L::SHOT_ID);
    m.write_u8(c + L::SHOT_ID, n);
    m.write_u8(t + L::SHOT_ID, n.wrapping_add(1) & 7);
    c
}

/// Three pieces of turret scrap. Original: `M5Tank_SpawnScrap3_0744aa`.
pub fn spawn_scrap(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(468);
    let mut c = 0;
    for (b, cc, d, dx, rate) in L::SCRAP {
        c = child(m, t, L::SCRAP_TASK);
        m.write_u8(c + 0x98, 0);
        m.write_u8(c + 0x9A, 0);
        m.write_u8(c + 0x9B, b);
        m.write_u8(c + 0x9C, cc);
        m.write_u8(c + 0x9D, d);
        add16(m, c + L::Y, 0x20);
        add16(m, c + L::X, dx);
        if let Some(r) = rate {
            m.write_u8(c + L::ANIM_RATE, r);
        }
    }
    c
}

/// Column of smoke on exploding (the same as the final boss's). Original:
/// `M5Tank_SpawnSmokeColumn_07455a`.
pub fn smoke_column(m: &mut impl Memory, t: u32) -> u32 {
    final_boss::smoke_column(m, t)
}

/// Original: `M5Tank_SetPrioD000_07458a`.
pub fn set_prio_d000(m: &mut impl Memory, t: u32) {
    m.spend(68);
    attr_layer(m, t, 0xD000, 0x1C);
}

/// The turret's mark on the scenery. Original: `M5Tank_SpawnDebrisC_0745a2`.
pub fn cells_turret(m: &mut impl Memory, t: u32) {
    m.spend(52);
    scroll::blit_cells(m, t, L::CELLS_TURRET);
}

/// Original: `M5Tank_SpawnDebrisD_0745b0`.
pub fn cells_die(m: &mut impl Memory, t: u32) {
    m.spend(52);
    scroll::blit_cells(m, t, L::CELLS_DIE);
}

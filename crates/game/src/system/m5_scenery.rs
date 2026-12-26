//! Mission 5 scenery: fixed props, bunker, camp (depot and three tents),
//! crates, row of barrels, rain of rocks, the two towers that collapse in
//! phases, their lights and the projectiles they throw or drop.
//!
//! Nearly all follow the prop pattern: placed by their spawn record, they move
//! with the scene, each hit sounds and, when out of health, they drop debris
//! and become a wreck; removed on leaving by the left.
//!
//! Original: `asm/enemies/bosses/scene5_airship_088a64.s`
//! (`S5_PropStatic_A_088f74` … `S5_PropStatic_C_089e2c`,
//! `S5_BarrelRow_Spawn_089e8e` … `S5_TowerB_Destroy_08ac92`,
//! `Proj_Thrown_08b258` … `Proj_Drop_Common_08b3b4`, `SprCb_Lamp2On_08b45c` …
//! `SprCb_Lamp3Off_08b50e`, `S5_Tent_BlitRowByIdx_08b8f4` and
//! `S5_Bunker_BlitByIdx_08b90e`).

use super::{anim, events, fort, grunt, hits, items, layer, manual_icons, motion, platforms, rng, score, scroll, slug, soldier, sound, spawner, tasks, video, walker};
use crate::cycles::{branch, taken, RTS};
use crate::layout::{m5_scenery as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a).wrapping_add(d);
    m.write_u16(a, v);
}

fn clear13(m: &mut impl Memory, t: u32, bit: u8) {
    let f = m.read_u8(t + L::FLAGS13);
    m.write_u8(t + L::FLAGS13, f & !bit);
}

fn place(m: &mut impl Memory, t: u32) {
    let rec = m.read_u32(t + L::REC_PTR);
    fort::place_from_record(m, t, rec);
}

fn plain(m: &mut impl Memory, t: u32) {
    m.write_u8(t + L::SHRINK_Y, 0xFF);
    m.write_u8(t + L::SHRINK_X, 0xFF);
    m.write_u8(t + L::FACING, 0);
}

/// Script `k` of `table` (if not `NO_SCRIPT`).
fn start_from(m: &mut impl Memory, t: u32, table: u32, k: u32) {
    let s = m.read_u32(table + k * 4);
    if taken(m, s != L::NO_SCRIPT, 16) {
        anim::start(m, t, s);
    }
}

/// A hit: its sound, and clears the mark.
fn hit(m: &mut impl Memory, t: u32) -> bool {
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 52) {
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        clear13(m, t, L::HIT);
        return true;
    }
    false
}

fn tail(m: &mut impl Machine, t: u32) -> Flow {
    let out = fort::off_left(m, t);
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Paint order `cmd` (with `a2` like the original).
fn blit(m: &mut impl Machine, cmd: u32) {
    let mut r = m.regs();
    r.a[2] = cmd;
    m.set_regs(r);
    layer::blit(m, cmd);
}

/// `$027CEE` with the column and row left in the registers.
fn probe_move(m: &mut impl Machine, t: u32) {
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
}

/// Creates `routine` as a child placed on the task with an offset.
fn child(m: &mut impl Memory, t: u32, routine: u32, dx: u16, dy: u16) -> u32 {
    let c = tasks::spawn(m, routine, t);
    fort::place_child(m, t, c);
    add16(m, c + L::X, dx);
    add16(m, c + L::Y, dy);
    c
}

fn camera_x(m: &mut impl Memory) -> i16 {
    m.read_u16(L::CAMERA_X) as i16
}

fn camera_y(m: &mut impl Memory) -> i16 {
    m.read_u16(L::CAMERA_Y) as i16
}

fn quick_scene(m: &mut impl Memory) -> bool {
    m.read_u8(L::SCENE) == L::QUICK_SCENE
}

/// With the scene, animating and out on the left. Original: the wreck loops of
/// this batch (`$088FD6`, `$089272`, `$089D70`, `$089E70`).
pub fn scene_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    tail(m, t)
}

// --- Props fijos (`$088F74`…`$088FF2`) ----------------------------------

/// Fixed prop `k` (A or B). Original: `S5_PropStatic_A_088f74`,
/// `S5_PropStatic_B_088f8e` y `S5_PropStatic_Common_088fa8`.
pub fn static_prop(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(186);
    place(m, t);
    anim::start(m, t, L::STATIC_SCRIPTS[k]);
    anim::alloc_entry(m, t, L::STATIC_GFX);
    m.write_u16(t + L::MARGIN, L::STATIC_MARGIN);
    plain(m, t);
    m.write_u16(t + L::PRIO, L::STATIC_PRIO);
    set_handler(m, t, L::STATIC_LOOP);
    scene_loop(m)
}

// --- Bunker (`$088FF4`…`$0890CA`) ---------------------------------------

/// Bunker: its variant comes from the parameter. Original: `S5_Bunker_088ff4`.
pub fn bunker(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(216);
    anim::alloc_entry(m, t, L::BUNKER_GFX);
    let v = m.read_u8(t + L::PARAM);
    m.write_u8(t + L::VARIANT, v);
    m.write_u16(t + L::MARGIN, L::BUNKER_MARGIN);
    plain(m, t);
    m.write_u16(t + L::HP, L::BUNKER_HP);
    m.write_u16(t + L::PRIO, 0);
    anim::start(m, t, L::BUNKER_SCRIPT);
    m.write_u32(t + L::HITBOX, L::BUNKER_HITBOX);
    set_handler(m, t, L::BUNKER_LOOP);
    bunker_loop(m)
}

/// On dying paints its wreck, drops debris and is removed. Original:
/// `S5_Bunker_088ff4+$52`.
pub fn bunker_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 88) {
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        anim::start(m, t, L::HIT_ANIM);
        clear13(m, t, L::HIT);
    }
    m.spend(16);
    let dead = fort::dead(m, t);
    if taken(m, dead, 154 + 8) {
        sound::play(m, L::BUNKER_SND);
        spawner::install(m, t, L::BUNKER_DEBRIS[0]);
        bunker_blit(m, t);
        scroll::blit_cells(m, t, L::BUNKER_CELLS);
        spawner::install(m, t, L::BUNKER_DEBRIS[1]);
        return tasks::finish(m);
    }
    m.spend(16);
    tail(m, t)
}

/// Paints the bunker's wreck by variant. Original:
/// `S5_Bunker_BlitByIdx_08b90e`.
pub fn bunker_blit(m: &mut impl Machine, t: u32) {
    m.spend(80);
    let v = u32::from(m.read_u8(t + L::VARIANT));
    let cmd = m.read_u32(L::BUNKER_BLITS + v * 4);
    blit(m, cmd);
    m.spend(16);
}

// --- Camp (`$0890CC`…`$0893AA`) ----------------------------------

/// Creates the depot and the three tents and is removed. Original:
/// `S5_Camp_Spawn_0890cc`.
pub fn camp(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(408);
    place(m, t);
    let (c, _) = tasks::spawn_last(m, L::DEPOT, t);
    anim::copy_sprite_pos(m, t, c);
    add16(m, c + L::X, L::DEPOT_OFFSET.0);
    add16(m, c + L::Y, L::DEPOT_OFFSET.1);
    for (v, dx) in L::TENTS {
        let (c, _) = tasks::spawn_last(m, L::TENT, t);
        anim::copy_sprite_pos(m, t, c);
        m.write_u8(c + L::VARIANT, v);
        if dx != 0 {
            add16(m, c + L::X, dx);
        }
        add16(m, c + L::Y, L::TENT_DY);
    }
    set_handler(m, t, L::CAMP_DONE);
    tasks::finish(m)
}

/// Original: `S5_Camp_Spawn_0890cc+$8C` (`jmp $518`).
pub fn camp_done(m: &mut impl Machine) -> Flow {
    m.spend(8);
    tasks::finish(m)
}

/// Camp tent `VARIANT`. Original: `S5_Tent_089160`.
pub fn tent(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(154);
    anim::alloc_entry(m, t, L::TENT_GFX);
    m.write_u16(t + L::MARGIN, L::TENT_MARGIN);
    plain(m, t);
    m.write_u16(t + L::PRIO, 0);
    m.write_u16(t + L::HP, L::TENT_HP);
    let v = u32::from(m.read_u8(t + L::VARIANT));
    start_from(m, t, L::TENT_SCRIPTS, v * 2);
    m.spend(28);
    set_handler(m, t, L::TENT_LOOP);
    tent_loop(m)
}

/// On dying drops debris and a camper and paints its wreck. Original:
/// `S5_Tent_089160+$58`.
pub fn tent_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    hit(m, t);
    m.spend(16);
    let dead = fort::dead(m, t);
    if taken(m, dead, 192) {
        sound::play(m, L::TENT_SND);
        spawner::install(m, t, L::TENT_DEBRIS);
        let c = tasks::spawn(m, L::CAMPER_DEBRIS, t);
        fort::place_child(m, t, c);
        let (x, y) = (m.read_u16(t + L::HIT_X), m.read_u16(t + L::HIT_Y));
        m.write_u16(c + L::X, x);
        m.write_u16(c + L::Y, y);
        tent_blit(m, t);
        set_handler(m, t, L::TENT_RUIN);
    }
    m.spend(16);
    tail(m, t)
}

/// Paints the cells of the wrecked tent by variant. Original:
/// `S5_Tent_BlitRowByIdx_08b8f4`.
pub fn tent_blit(m: &mut impl Memory, t: u32) {
    m.spend(96);
    let v = u32::from(m.read_u8(t + L::VARIANT));
    let list = m.read_u32(L::TENT_CELLS + v * 4);
    scroll::blit_cells(m, t, list);
}

/// Tent wreck: points and its script. Original: `S5_Tent_Ruin_08923a`.
pub fn tent_ruin(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(86);
    score::award_attacker(m, t, L::TENT_POINTS);
    let v = u32::from(m.read_u8(t + L::VARIANT));
    start_from(m, t, L::TENT_SCRIPTS, v * 2 + 1);
    m.spend(28);
    set_handler(m, t, L::TENT_RUIN_LOOP);
    scene_loop(m)
}

/// Ammunition depot. Original: `S5_Depot_089290`.
pub fn depot(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(156);
    anim::alloc_entry(m, t, L::DEPOT_GFX);
    m.write_u16(t + L::MARGIN, L::DEPOT_MARGIN);
    plain(m, t);
    m.write_u16(t + L::HP, L::DEPOT_HP);
    m.write_u16(t + L::PRIO, 0);
    anim::start(m, t, L::DEPOT_SCRIPT);
    set_handler(m, t, L::DEPOT_LOOP);
    depot_loop(m)
}

/// On dying explodes, gives points and starts its event list. Original:
/// `S5_Depot_089290+$40`.
pub fn depot_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    hit(m, t);
    m.spend(16);
    let dead = fort::dead(m, t);
    if taken(m, dead, 258) {
        score::award_attacker(m, t, L::DEPOT_POINTS);
        sound::play(m, L::DEPOT_SND);
        let c = spawner::install(m, t, L::DEPOT_DEBRIS);
        m.write_u16(c + L::PRIO, L::DEPOT_PRIO);
        let e = child(m, t, L::EXPLOSION, 0, 0);
        m.write_u16(e + L::PRIO, L::DEPOT_PRIO);
        m.write_u8(t + L::WATCH_BYTE, 0);
        events::spawn_watch(m, L::DEPOT_WATCH, L::WATCH_FLAG);
        set_handler(m, t, L::DEPOT_WRECK);
        return Flow::Return;
    }
    m.spend(16);
    tail(m, t)
}

/// The depot's explosion hits whatever is near (two frames). Original:
/// `S5_Depot_Wreck_089374`.
pub fn depot_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    m.write_u32(t + L::ATTACKS, L::DEPOT_ATTACKS);
    slug::clear_flags13(m, t);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    set_handler(m, t, L::DEPOT_IDLE);
    Flow::Return
}

/// Original: `S5_Depot_Idle_089398`.
pub fn depot_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    tasks::finish(m)
}

// --- Cajas (`$089C08`…`$089D8C`) ----------------------------------------

/// Crate of variant `v` (0 to 4). Original: `S5_Crate_089c08` and its entries
/// `+$14`, `+$28`, `+$3C`, `+$50`.
pub fn crate_box(m: &mut impl Machine, v: u8) -> Flow {
    let t = m.task_register();
    m.spend(232);
    place(m, t);
    m.write_u8(t + L::VARIANT, v);
    anim::alloc_entry(m, t, L::CRATE_GFX);
    m.write_u16(t + L::MARGIN, L::CRATE_MARGIN);
    plain(m, t);
    m.write_u16(t + L::HP, L::CRATE_HP);
    m.write_u16(t + L::PRIO, L::CRATE_PRIO);
    manual_icons::stop_motion(m, t);
    probe_move(m, t);
    start_from(m, t, L::CRATE_SCRIPTS, u32::from(v));
    m.spend(28);
    set_handler(m, t, L::CRATE_LOOP);
    crate_loop(m)
}

/// Original: `S5_Crate_089c08+$C6`.
pub fn crate_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    hit(m, t);
    m.spend(16);
    let dead = fort::dead(m, t);
    if taken(m, dead, 96) {
        sound::play(m, L::CRATE_SND);
        let c = spawner::install(m, t, L::CRATE_DEBRIS);
        m.write_u16(c + L::PRIO, L::CRATE_DEBRIS_PRIO);
        set_handler(m, t, L::CRATE_WRECK);
    }
    m.spend(16);
    tail(m, t)
}

/// Broken crate: points, no hit box. Original: `S5_Crate_089c08+$12C`.
pub fn crate_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(106);
    score::award_attacker(m, t, L::CRATE_POINTS);
    let v = u32::from(m.read_u8(t + L::VARIANT));
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    start_from(m, t, L::CRATE_WRECK_SCRIPTS, v);
    m.spend(28);
    set_handler(m, t, L::CRATE_WRECK_LOOP);
    scene_loop(m)
}

// --- Indestructible props and fixed C (`$089D8E`…`$089E8C`) -------------

/// Indestructible prop `k`: hits take no health. Original: `$089D8E` /
/// `$089DA8` (common `$089DC2`).
pub fn solid_prop(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(218);
    place(m, t);
    anim::start(m, t, L::SOLID_SCRIPTS[k]);
    anim::alloc_entry(m, t, L::SOLID_GFX);
    m.write_u16(t + L::MARGIN, L::SOLID_MARGIN);
    plain(m, t);
    m.write_u16(t + L::PRIO, L::SOLID_PRIO);
    manual_icons::stop_motion(m, t);
    probe_move(m, t);
    set_handler(m, t, L::SOLID_LOOP);
    solid_loop(m)
}

/// Original: `$089DFC`.
pub fn solid_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    clear13(m, t, L::HIT);
    clear13(m, t, L::DEAD);
    m.write_u16(t + L::HP, L::SOLID_HP);
    tail(m, t)
}

/// Original: `S5_PropStatic_C_089e2c`.
pub fn static_prop_c(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(176);
    place(m, t);
    anim::start(m, t, L::STATIC_C_SCRIPT);
    anim::alloc_entry(m, t, L::STATIC_C_GFX);
    m.write_u16(t + L::MARGIN, L::STATIC_C_MARGIN);
    plain(m, t);
    m.write_u16(t + L::PRIO, 0);
    set_handler(m, t, L::STATIC_C_LOOP);
    scene_loop(m)
}

// --- Row of barrels (`$089E8E`…`$08A004`) -------------------------------

/// Creates five barrels; as soon as one bursts, they all do. Original:
/// `S5_BarrelRow_Spawn_089e8e`.
pub fn barrel_row(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(424);
    place(m, t);
    m.write_u8(t + L::VARIANT, 0);
    for (dx, dy) in L::BARRELS {
        let c = tasks::spawn(m, L::BARREL, t);
        fort::place_child(m, t, c);
        add16(m, c + L::X, dx);
        if dy != 0 {
            add16(m, c + L::Y, dy);
        }
    }
    set_handler(m, t, L::ROW_LOOP);
    barrel_row_loop(m)
}

/// Original: `S5_BarrelRow_Spawn_089e8e+$90`.
pub fn barrel_row_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    m.write_u8(L::FRAME_FLAG, 0);
    platforms::move_with_scene(m, t);
    let blown = m.read_u8(t + L::VARIANT) == L::ROW_BLOWN;
    if taken(m, blown, 28) {
        sound::play(m, L::ROW_SND);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Barrel: waits to come on screen. Original: `S5_Barrel_089f46`.
pub fn barrel(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let near = m.read_u16(t + L::X) as i16 <= L::BARREL_WAKE_X;
    if !branch(m, near) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(156);
    anim::alloc_entry(m, t, L::BARREL_GFX);
    m.write_u16(t + L::MARGIN, L::BARREL_MARGIN);
    plain(m, t);
    m.write_u16(t + L::HP, L::BARREL_HP);
    m.write_u16(t + L::PRIO, 0);
    m.write_u32(t + L::HITBOX, L::BARREL_HITBOX);
    set_handler(m, t, L::BARREL_LOOP);
    barrel_loop(m)
}

/// Bursts when it dies or when the row has already burst (and then marks the
/// row). Original: `S5_Barrel_089f46+$50`.
pub fn barrel_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    let row = m.read_u32(t + T::OWNER);
    let blown = m.read_u8(row + L::VARIANT) == L::ROW_BLOWN;
    if !branch(m, blown) {
        m.spend(16);
        let hit = fort::hit_side(m, t).is_some();
        if taken(m, hit, 88) {
            fort::hit_sound(m, t, L::HIT_SOUNDS);
            anim::start(m, t, L::HIT_ANIM);
            clear13(m, t, L::HIT);
        }
        m.spend(16);
        let dead = fort::dead(m, t);
        if !taken(m, dead, 28) {
            m.spend(16);
            return Flow::Return;
        }
        let row = m.read_u32(t + T::OWNER);
        m.write_u8(row + L::VARIANT, L::ROW_BLOWN);
    }
    m.spend(80);
    for d in L::BARREL_DEBRIS {
        spawner::install(m, t, d);
    }
    tasks::finish(m)
}

// --- Rain of rocks (`$08A006`…`$08A10A`) --------------------------------

/// Waits for the camera to come down. Original: `S5_RockRain_Spawn_08a006`.
pub fn rock_rain(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    place(m, t);
    set_handler(m, t, L::RAIN_WAIT);
    rock_rain_wait(m)
}

/// Original: `S5_RockRain_Spawn_08a006+$10`.
pub fn rock_rain_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    let low = camera_y(m) > L::RAIN_START_Y;
    if !branch(m, low) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(40);
    m.write_u16(t + L::TIMER, L::RAIN_PERIOD);
    set_handler(m, t, L::RAIN_LOOP);
    rock_rain_loop(m)
}

/// One rock every `RAIN_PERIOD` frames until the camera passes `RAIN_END_Y`.
/// Original: `S5_RockRain_Spawn_08a006+$2A`.
pub fn rock_rain_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if taken(m, n == 0, 44) {
        tasks::spawn(m, L::ROCK, t);
        m.write_u16(t + L::TIMER, L::RAIN_PERIOD);
    }
    m.spend(20);
    let end = camera_y(m) > L::RAIN_END_Y;
    if taken(m, end, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Rock that falls in a random column with a random script. Original:
/// `S5_FallingRock_08a05e`.
pub fn rock(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(266);
    anim::alloc_entry(m, t, L::ROCK_GFX);
    plain(m, t);
    m.write_u16(t + L::PRIO, L::ROCK_PRIO[0]);
    m.write_u16(t + L::X, L::ROCK_START.0);
    m.write_u16(t + L::Y, L::ROCK_START.1);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::PRIO, L::ROCK_PRIO[1]);
    let f = m.read_u8(t + L::FLAGS12);
    m.write_u8(t + L::FLAGS12, f | L::FLAG12_6);
    let r = rng::next(m).0 & 0xFF;
    add16(m, t + L::X, r);
    let k = r & 3;
    m.write_u16(t + L::VEL_Y, k + L::ROCK_SPEED);
    start_from(m, t, L::ROCK_SCRIPTS, u32::from(k));
    m.spend(68);
    let f = m.read_u8(t + L::FACING) | (k as u8 & 1);
    m.write_u8(t + L::FACING, f);
    set_handler(m, t, L::ROCK_LOOP);
    rock_loop(m)
}

/// Original: `S5_FallingRock_08a05e+$8E`.
pub fn rock_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    let v = m.read_u16(t + L::VEL_Y);
    add16(m, t + L::Y, v);
    anim::step(m, t);
    let end = m.read_u16(t + L::Y) as i16 > L::ROCK_END_Y;
    if taken(m, end, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

// --- Towers (`$08A10C`…`$08AE0A`) ---------------------------------------
//
// `k` = 0 for tower A and 1 for B. B also stores in `TOWER_87` whether it is on
// the hit script, and also breaks with attacks of type 2.

/// Tower setup: two sprite entries, the event list (except in the fast scene),
/// its embrasures and the cornice. Original: `S5_TowerA_Init_08a10c` /
/// `S5_TowerB_Init_08a74e`.
pub fn tower(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(164);
    place(m, t);
    anim::alloc_entry(m, t, L::TOWER_GFX[0]);
    anim::alloc_entry(m, t, L::TOWER_GFX[1]);
    plain(m, t);
    m.write_u8(t + L::BROKEN, 0);
    m.write_u16(t + L::HP, L::TOWER_HP);
    m.write_u16(t + L::PRIO, L::TOWER_PRIO);
    let slow = !quick_scene(m);
    if taken(m, slow, 52) {
        m.write_u8(t + L::WATCH_BYTE, 0);
        events::spawn_watch(m, L::TOWER_WATCH[k], L::WATCH_FLAG);
    }
    m.spend([604, 824][k]);
    let ports: &[(u8, u16, u32, u32)] = if k == 0 { &L::PORTS_A } else { &L::PORTS_B };
    for &(v, dx, a, b) in ports {
        let c = tasks::spawn(m, L::TOWER_PORT, t);
        fort::place_child(m, t, c);
        m.write_u8(c + L::VARIANT, v);
        add16(m, c + L::X, dx);
        m.write_u32(c + L::CHILD_CELLS[0], a);
        m.write_u32(c + L::CHILD_CELLS[1], b);
    }
    m.write_u8(t + L::TOWER_86, 0);
    let (dx, up, params) = L::TOWER_LEDGE[k];
    let c = child(m, t, L::LEDGE, dx, up.wrapping_neg());
    m.write_u8(c + L::LEDGE_PARAMS[0], params[0]);
    m.write_u8(c + L::LEDGE_PARAMS[1], params[1]);
    anim::start(m, t, L::TOWER_SCRIPT[k]);
    m.write_u32(t + L::HITBOX, L::TOWER_HITBOX[0]);
    if k == 1 {
        m.write_u8(t + L::TOWER_87, 0);
    }
    set_handler(m, t, L::TOWER_LOOP[k]);
    tower_loop(m, k)
}

/// Hit script of phase `stage` when the script ends and it is hit.
fn tower_hit_script(m: &mut impl Machine, t: u32, k: usize, stage: usize) {
    let ended = anim::step(m, t);
    if !taken(m, ended, 16) {
        return;
    }
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, [52, 64][k]) {
        anim::start(m, t, L::TOWER_HIT_SCRIPTS[k][stage]);
        if k == 1 {
            m.write_u8(t + L::TOWER_87, 0xFF);
        }
        anim::step(m, t);
    }
}

/// Phase change explosion and on to `next`.
fn tower_blast(m: &mut impl Machine, t: u32, next: u32) {
    m.spend(132);
    sound::play(m, L::TOWER_SND_STAGE);
    let (dx, up) = L::TOWER_BLAST;
    child(m, t, L::EXPLOSION, dx, up.wrapping_neg());
    set_handler(m, t, next);
}

/// Phase 1: the first hit (not of type 1, nor 2 for B) breaks it; in the fast
/// scene it collapses entirely. Original: `S5_TowerA_Init_08a10c+$13A` /
/// `S5_TowerB_Init_08a74e+$176` (and `S5_TowerA_Hit_08a2ec` /
/// `S5_TowerB_Hit_08a980`).
pub fn tower_loop(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(48);
    m.write_u8(L::FRAME_FLAG, 0);
    platforms::move_with_scene(m, t);
    let near = m.read_u16(t + L::X) as i16 <= L::TOWER_NEAR_X;
    if taken(m, near, [16, 28][k]) {
        if k == 1 {
            m.write_u8(t + L::TOWER_87, 0);
        }
        tower_hit_script(m, t, k, 0);
    }
    m.spend(16);
    let hit = fort::hit_side(m, t).is_some();
    if !taken(m, hit, 32) {
        m.spend(16);
        return Flow::Return;
    }
    clear13(m, t, L::HIT);
    let kind = m.read_u8(t + L::ATTACK_KIND);
    let mut immune = branch(m, kind == 1);
    if !immune && k == 1 {
        m.spend(16);
        immune = branch(m, kind == 2);
    }
    if immune {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(20);
    let quick = quick_scene(m);
    if taken(m, quick, 0) {
        for c in L::TOWER_QUICK_CELLS {
            m.spend(36);
            scroll::blit_cells(m, t, c);
        }
        for cmd in L::TOWER_STAGE_BLITS[k][2] {
            m.spend(36);
            blit(m, cmd);
        }
        m.spend(44);
        set_handler(m, t, L::TOWER_DOWN[k]);
        return Flow::Return;
    }
    tower_blast(m, t, L::TOWER_STAGE2[k]);
    m.spend(16);
    Flow::Return
}

/// Phase 2: paints the first damage and waits for the camera. Original:
/// `S5_TowerA_Stage2_08a31c` / `S5_TowerB_Stage2_08a9b0` (`jsr $0434DC` is an
/// `rts`).
pub fn tower_stage2(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(32 + RTS);
    platforms::move_with_scene(m, t);
    for cmd in L::TOWER_STAGE_BLITS[k][0] {
        m.spend(36);
        blit(m, cmd);
    }
    m.spend(36);
    scroll::blit_cells(m, t, L::TOWER_QUICK_CELLS[0]);
    m.spend([100, 112][k]);
    spawner::install(m, t, L::TOWER_DEBRIS);
    m.write_u32(t + L::HITBOX, L::TOWER_HITBOX[1]);
    if k == 1 {
        m.write_u8(t + L::TOWER_87, 0);
    }
    set_handler(m, t, L::TOWER_WAIT[k]);
    tower_wait(m, k)
}

/// Invulnerable until the camera arrives; then health by difficulty. Original:
/// `S5_TowerA_Stage2_08a31c+$4C` / `S5_TowerB_Stage2_08a9b0+$52`.
pub fn tower_wait(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let awake = camera_x(m) >= L::TOWER_WAKE_CAMERA[k];
    if !branch(m, awake) {
        m.spend(64);
        m.write_u8(L::FRAME_FLAG, 0);
        platforms::move_with_scene(m, t);
        anim::step(m, t);
        let hit = fort::hit_side(m, t).is_some();
        if taken(m, hit, 36) {
            fort::hit_sound(m, t, L::HIT_SOUNDS);
        }
        m.spend(48);
        clear13(m, t, L::HIT);
        clear13(m, t, L::DEAD);
        return Flow::Return;
    }
    m.spend(76);
    let hp = soldier::by_difficulty(m, t, L::TOWER_LIFE);
    m.write_u16(t + L::HP, hp);
    set_handler(m, t, L::TOWER_RUN2[k]);
    tower_run(m, k, 1)
}

/// Phases 2 to 4 (`stage` = 1, 2, 3): hits until below its health threshold (or
/// dead in the last). Original: `S5_TowerA_Stage2_08a31c+$A8`,
/// `S5_TowerA_Stage3_08a44c+$42`, `S5_TowerA_Stage4_08a516+$4E` and those of B.
pub fn tower_run(m: &mut impl Machine, k: usize, stage: usize) -> Flow {
    let t = m.task_register();
    m.spend([48, 60][k]);
    m.write_u8(L::FRAME_FLAG, 0);
    platforms::move_with_scene(m, t);
    if k == 1 {
        m.write_u8(t + L::TOWER_87, 0);
    }
    tower_hit_script(m, t, k, stage);
    m.spend(16);
    hit(m, t);
    m.spend(16);
    if stage == 3 {
        let dead = fort::dead(m, t);
        if !taken(m, dead, 20) {
            m.spend(16);
            return Flow::Return;
        }
        score::award_attacker(m, t, L::TOWER_POINTS);
        return tower_down(m, k);
    }
    let strong = m.read_u16(t + L::HP) as i16 > L::TOWER_STAGE_HP[stage - 1];
    if branch(m, strong) {
        m.spend(16);
        return Flow::Return;
    }
    let next = if stage == 1 { L::TOWER_STAGE3[k] } else { L::TOWER_STAGE4[k] };
    tower_blast(m, t, next);
    m.spend(16);
    Flow::Return
}

/// Phases 3 and 4 (`stage` = 2, 3): paints the next damage. Original:
/// `S5_TowerA_Stage3_08a44c`, `S5_TowerA_Stage4_08a516`,
/// `S5_TowerB_Stage3_08aaf2` y `S5_TowerB_Stage4_08abd4`.
pub fn tower_stage(m: &mut impl Machine, k: usize, stage: usize) -> Flow {
    let t = m.task_register();
    m.spend(32 + RTS);
    platforms::move_with_scene(m, t);
    for cmd in L::TOWER_STAGE_BLITS[k][stage - 1] {
        m.spend(36);
        blit(m, cmd);
    }
    m.spend(36);
    scroll::blit_cells(m, t, L::TOWER_QUICK_CELLS[stage - 1]);
    m.spend(if (k, stage) == (0, 2) { 64 } else { 100 });
    let script = L::TOWER_STAGE_SCRIPTS[k][stage - 2];
    // A starts the phase 4 script before the debris; B, after.
    if k == 0 {
        if let Some(s) = script {
            anim::start(m, t, s);
        }
    }
    spawner::install(m, t, L::TOWER_DEBRIS);
    if k == 1 {
        if let Some(s) = script {
            anim::start(m, t, s);
        }
    }
    let run = if stage == 2 { L::TOWER_RUN3[k] } else { L::TOWER_RUN4[k] };
    set_handler(m, t, run);
    tower_run(m, k, stage)
}

/// Collapses: six explosions, painted wreck, debris, lights off. Original:
/// `S5_TowerA_Destroy_08a5c8` / `S5_TowerB_Destroy_08ac92` (`jsr $0434CE` is an
/// `rts`).
pub fn tower_down(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(576 + RTS);
    sound::play(m, L::TOWER_SND_DOWN);
    for (dx, up) in L::TOWER_BLASTS {
        child(m, t, L::EXPLOSION, dx, up.wrapping_neg());
    }
    spawner::install(m, t, L::TOWER_DEBRIS);
    for cmd in L::TOWER_DOWN_BLITS[k] {
        m.spend(36);
        blit(m, cmd);
    }
    let cells: &[u32] = if k == 0 { &L::TOWER_DOWN_CELLS_A } else { &L::TOWER_DOWN_CELLS_B };
    for &c in cells {
        m.spend(36);
        scroll::blit_cells(m, t, c);
    }
    m.spend(216);
    m.write_u8(t + L::WATCH_BYTE, 0xFF);
    m.write_u8(t + L::TOWER_86, 0xFF);
    let c = tasks::spawn(m, L::TOWER_WRECK_A, t);
    fort::place_child(m, t, c);
    add16(m, c + L::X, L::TOWER_WRECK_A_DX);
    let (dx, up) = L::TOWER_WRECK_B_OFFSET;
    let c = child(m, t, L::TOWER_WRECK_B, dx, up.wrapping_neg());
    m.write_u8(c + L::VARIANT, k as u8);
    m.write_u8(t + L::BROKEN, 0xFF);
    if k == 0 {
        lamps(m, t, &L::LAMPS2_OFF, false);
    } else {
        lamps(m, t, &L::LAMPS3_OFF, false);
    }
    tasks::finish(m)
}

/// Turns the tower's lights on or off: animates each entry's palette and picks
/// the lit or unlit sprite. Returns the last `(entry, step)`. Original:
/// `SprCb_Lamp2On_08b45c`, `SprCb_Lamp2Off_08b490`, `SprCb_Lamp3On_08b4c4` y
/// `SprCb_Lamp3Off_08b50e`.
pub fn lamps(m: &mut impl Memory, t: u32, list: &[(u16, u16)], on: bool) -> (u16, u16) {
    m.spend(36 + 32 * list.len() as u32);
    for &(i, first) in list {
        video::start_high_entry_anim(m, i, first, L::LAMP_LEN, L::LAMP_MODE);
    }
    let s = m.read_u16(t + if on { L::SPRITE_ON } else { L::SPRITE_OFF });
    m.write_u16(t + L::SPRITE_ENTRY, s);
    list[list.len() - 1]
}

// --- Proyectiles (`$08B258`…`$08B45A`) ----------------------------------

/// Thrown projectile: graphics, priority and script from its parameters.
/// Original: `Proj_Thrown_08b258`.
pub fn thrown(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let kind = usize::from(m.read_u8(t + L::P_KIND) != 0);
    let cost = if branch(m, kind != 0) { 20 } else { 30 };
    m.spend(cost + 88);
    anim::alloc_entry(m, t, L::THROWN_GFX[kind]);
    m.write_u8(t + L::SHRINK_Y, 0xFF);
    m.write_u8(t + L::SHRINK_X, 0xFF);
    manual_icons::stop_motion(m, t);
    grunt::facing_from_param(m, t);
    grunt::vel_x_from_param(m, t);
    let small = m.read_u8(t + L::P_SHRINK) == 1;
    if taken(m, small, 38) {
        let f = m.read_u8(t + L::FLAGS12);
        m.write_u8(t + L::FLAGS12, f | L::FLAG12_6);
        m.write_u16(t + L::PRIO, L::THROWN_PRIO[1]);
    } else {
        m.spend(12);
        m.write_u16(t + L::PRIO, L::THROWN_PRIO[0]);
    }
    m.spend(54);
    let a = u32::from(m.read_u8(t + L::P_ANIM));
    start_from(m, t, L::THROWN_SCRIPTS, a);
    m.spend(28);
    set_handler(m, t, L::THROWN_LOOP);
    thrown_loop(m)
}

/// Flies; armed, hits what it touches; otherwise it has no hit box. Original:
/// `Proj_Thrown_08b258+$88`.
pub fn thrown_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    probe_move(m, t);
    anim::step(m, t);
    let armed = m.read_u8(t + L::P_ARMED) != 0;
    if taken(m, !armed, 32) {
        m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    }
    m.spend(16);
    if hit(m, t) {
        m.spend(16);
        thrown_hit(m, t);
    }
    let armed = m.read_u8(t + L::P_ARMED) != 0;
    m.spend(16);
    if taken(m, armed, 32) {
        slug::clear_flags13(m, t);
        hits::run_attack_list(m, t);
    }
    m.spend(36);
    let out = items::out_of_view(m, t, Some(L::THROWN_VIEW));
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Quirk of the original: an attack of type 1 gives it health (and revives it)
/// and, on odd frames, drops a piece. Original: `$08B558`.
fn thrown_hit(m: &mut impl Machine, t: u32) {
    m.spend(16);
    let heals = m.read_u8(t + L::ATTACK_KIND) == L::THROWN_HEAL_KIND;
    if !taken(m, heals, 32) {
        m.spend(16);
        return;
    }
    add16(m, t + L::HP, L::THROWN_HEAL);
    let dead = fort::dead(m, t);
    if taken(m, dead, 16) {
        clear13(m, t, L::DEAD);
    }
    let odd = m.read_u8(L::FRAME_COUNTER) & 1;
    m.spend(24);
    if taken(m, odd != 0, 16) {
        walker::piece(m, t, L::WALKER_PIECE, odd);
    }
    m.spend(16);
}

/// Falling projectile, variant `k` (0 to 3): its script and margins. Original:
/// `Proj_Drop_V0_08b34c` … `Proj_Drop_V3_08b39a` y `Proj_Drop_Common_08b3b4`.
pub fn drop(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(210);
    anim::start(m, t, L::DROP_SCRIPTS[k]);
    m.write_u32(t + L::VIEW_BOX, L::DROP_VIEWS[k]);
    let s = m.read_u8(t + L::P_SHRINK);
    m.write_u8(t + L::SHRINK_Y, s);
    m.write_u8(t + L::SHRINK_X, s);
    manual_icons::stop_motion(m, t);
    grunt::facing_from_param(m, t);
    grunt::vel_x_from_param(m, t);
    let near = usize::from(camera_x(m) <= L::DROP_FAR_CAMERA);
    let armed = usize::from(m.read_u8(t + L::P_ARMED) != 0);
    branch(m, armed == 1);
    m.spend(20);
    let cost = if branch(m, near == 1) { 20 } else { 30 };
    m.spend(cost + if armed == 0 { 10 } else { 0 } + 28);
    m.write_u16(t + L::PRIO, L::DROP_PRIO[armed]);
    anim::alloc_entry(m, t, L::DROP_GFX[armed][near]);
    set_handler(m, t, L::DROP_LOOP);
    drop_loop(m)
}

/// Original: `Proj_Drop_Common_08b3b4+$86`.
pub fn drop_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    probe_move(m, t);
    anim::step(m, t);
    let view = m.read_u32(t + L::VIEW_BOX);
    let out = items::out_of_view(m, t, (view != L::NO_SCRIPT).then_some(view));
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

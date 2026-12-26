//! Rebel tank (template `$35`).
//!
//! - Enters from one side, falls to the ground if needed and patrols between
//!   its position and `+$72`, with the engine sounding: advances, brakes,
//!   turns, stops and, when its wait (`+$76`) ends while on screen, aims and
//!   fires bursts (`+$7A` shots, `+$78` frames between them).
//! - It carries a driver (who jumps out and becomes a soldier when the tank
//!   breaks) and a turret with its own health: when that is destroyed the tank
//!   starts dying. Hits push it back (harder with heavy weapons).
//! - Broken, its scripts release smoke, missiles that chase a player, debris
//!   and, if `+$7D`, a large explosion with a column of smoke.
//!
//! The poses of the driver and the turret are picked by index with a range
//! check that never triggers in the original (the indices are constant): it is
//! not reproduced.
//!
//! Original: `Tank_Tmpl35_068c1e` … `Tank_SetSnd1A_06a050`
//! (`asm/enemies/soldiers/barrel_paratrooper_shield_tank_066000.s` and
//! `bazooka_rocketvehicle_walker_06a000.s`).

use super::{anim, banner, collision, contact, fort, hits, human_death, items, manual_icons, motion, platforms, player_death, rng, scroll, slug, soldier, sound, tank, tasks, video};
use super::m5_boss;
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{rebel_tank as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a).wrapping_add(d);
    m.write_u16(a, v);
}

fn by_difficulty(m: &mut impl Memory, t: u32, table: u32) -> u16 {
    soldier::by_difficulty(m, t, table)
}

fn child(m: &mut impl Memory, t: u32, h: u32) -> u32 {
    let c = tasks::spawn(m, h, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

fn layer(m: &mut impl Memory, t: u32, attr: u16, bits: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_MASK) | bits);
}

fn clear13(m: &mut impl Memory, t: u32, bit: u8) {
    let f = m.read_u8(t + L::FLAGS13);
    m.write_u8(t + L::FLAGS13, f & !bit);
}

/// Pose of the turret (if any) and the driver, and the tank's script (the
/// original repeats this code in every routine; it checks two fixed indices
/// that are never out of range).
fn pose(m: &mut impl Memory, t: u32, turret: u8, driver: u8, script: u32) {
    m.spend(20 + 12 + 10 + 88);
    let tu = m.read_u32(t + L::TURRET);
    if taken(m, tu != L::NONE, 12 + 10 + 52) {
        set_pose(m, tu, L::TURRET_POSES, turret);
    }
    let d = m.read_u32(t + L::DRIVER);
    set_pose(m, d, L::DRIVER_POSES, driver);
    anim::start(m, t, script);
}

// --- Alta (`$068C1E`…`$068D48`) ------------------------------------------

/// Setup: `k` = 0 normal, 1 with cells B, 2 with explosion on breaking.
/// Original: `Tank_Tmpl35_068c1e` (and its entries `+$0C` and `+$1A`).
pub fn start(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend((if k == 2 { 24 } else { 34 }) + 376 + 24 + 180);
    m.write_u8(t + L::BLAST_ON_WRECK, u8::from(k == 2));
    m.write_u8(t + L::CELLS_B, u8::from(k == 1));
    alloc_gfx(m, t);
    collision::snap_to_ground(m, t);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::TIMER_1C, L::TIMER_1C_INIT);
    slug::add_timer(m, t);
    let v = by_difficulty(m, t, L::T_COOLDOWN);
    m.write_u16(t + L::COOLDOWN, v);
    let v = by_difficulty(m, t, L::T_SHOT_TIMER);
    m.write_u16(t + L::SHOT_TIMER, v);
    layer(m, t, L::ATTR_INIT, L::LAYER_14);
    m.write_u16(t + L::HP, L::HP_INIT);
    m.write_u32(t + L::HITBOX, L::HITBOX_INIT);
    m.write_u32(t + L::FIELD_60, L::FIELD_60_INIT);
    m.write_u8(t + L::SHOTS, 0);
    let d = child(m, t, L::DRIVER_TASK);
    m.write_u32(t + L::DRIVER, d);
    let k = m.read_u8(t + L::KIND);
    m.write_u8(d + L::KIND, k);
    let turret = m.read_u8(t + L::NO_TURRET) == 0;
    if taken(m, turret, 84) {
        let c = child(m, t, L::TURRET_TASK);
        let g = m.read_u8(t + L::GFX_B);
        m.write_u8(c + L::GFX_B, g);
        m.write_u32(t + L::TURRET, c);
    }
    let left = (m.read_u16(t + L::X) as i16) <= L::SIDE_X;
    taken(m, left, 8);
    let (dir, range) = L::SIDES[usize::from(left)];
    m.write_u8(t + L::FACING, dir);
    m.write_u8(t + L::DIR, dir);
    m.write_u16(t + L::RANGE, range);
    let c = child(m, t, L::PIECE);
    m.write_u16(c + L::KIND, 0);
    child(m, t, L::DUST);
    m.write_u32(t + L::ATTACKS, L::ATTACKS_INIT);
    let go = m.read_u8(t + L::START_IDLE) == 0;
    if branch(m, go) {
        drive(m)
    } else {
        m.spend(10);
        idle(m)
    }
}

// --- Patrol (`$068D4C`…`$0694DA`) --------------------------------------

/// Falls to the ground. Original: `Tank_Fall_068d4c`.
pub fn fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 28);
    manual_icons::stop_motion(m, t);
    pose(m, t, 0, 0, L::S_STILL);
    set_handler(m, t, L::FALL_LOOP);
    fall_loop(m)
}

/// Original: `Tank_Fall_068d4c+$70`.
pub fn fall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 26);
    contact::touch_players(m, t);
    let go = collision::fall(m, t);
    when(m, t, go, L::IDLE);
    anim::step(m, t);
    hit_tail(m)
}

/// Advances along its route (in reverse if that is not where the tank faces).
/// Original: `Tank_Drive_068ddc`.
pub fn drive(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let still = m.read_u8(t + L::START_IDLE) != 0;
    if branch(m, still) {
        return idle(m);
    }
    m.spend(96 + 44);
    sound::play(m, L::SND_ENGINE);
    manual_icons::stop_motion(m, t);
    let (v, _) = mirror_dir(m, t, L::DRIVE_SPEED);
    m.write_u16(t + L::VEL_X, v);
    m.write_u16(t + L::TREAD_STEP, 0);
    let back = !facing_matches(m, t);
    branch(m, back);
    m.spend(if back { 16 } else { 26 });
    pose(m, t, if back { 2 } else { 1 }, 1, L::S_DRIVE[usize::from(back)]);
    m.write_u32(t + L::TREADS, L::TREAD_TABLES[usize::from(back)]);
    tread_frame(m, t);
    set_handler(m, t, L::DRIVE_LOOP);
    drive_loop(m)
}

/// Original: `Tank_Drive_068ddc+$116`.
pub fn drive_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 32 + 16 + 42);
    contact::touch_players(m, t);
    let go = motion::walk_c(m, t);
    when(m, t, go, L::BRAKE);
    anim::step(m, t);
    let go = past_range(m, t);
    when(m, t, go, L::TURN);
    let go = cooldown_tick(m, t);
    when(m, t, go, L::BRAKE);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    tail(m)
}

/// Stopped for a while; then starts again or, if due, aims. Original:
/// `Tank_Idle_068f3a`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12 + 28);
    m.write_u16(t + L::TIMER, L::IDLE_FRAMES);
    pose(m, t, 0, 0, L::S_STILL);
    set_handler(m, t, L::IDLE_LOOP);
    idle_loop(m)
}

/// Original: `Tank_Idle_068f3a+$70`.
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60 + 16 + 10);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let timed = m.read_u8(t + L::START_IDLE) == 0;
    if taken(m, timed, 12) {
        let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
        m.write_u16(t + L::TIMER, n);
        when(m, t, n == 0, L::RESUME);
    }
    let go = cooldown_tick(m, t);
    when(m, t, go, L::AIM);
    tail(m)
}

/// End of the route: turns around and brakes. Original: `Tank_Turn_068fe4`.
pub fn turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(26);
    set_treads(m, t);
    let d = m.read_u8(t + L::DIR);
    m.write_u8(t + L::DIR, d ^ 1);
    brake_from(m)
}

/// Brakes: decelerates by 1/16 of its speed. Original: `Tank_Brake_06900a`.
pub fn brake(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    set_treads(m, t);
    brake_from(m)
}

fn set_treads(m: &mut impl Memory, t: u32) {
    m.spend(16);
    let back = !facing_matches(m, t);
    branch(m, back);
    m.spend(if back { 16 } else { 26 });
    m.write_u32(t + L::TREADS, L::TREAD_TABLES[usize::from(back)]);
}

fn brake_from(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(102);
    let d = ((m.read_u16(t + L::VEL_X) as i16) >> 4) as u16;
    m.write_u16(t + L::TREAD_STEP, 0);
    m.write_u16(t + L::ACC_X, d.wrapping_neg());
    sound::stop(m, L::SND_ENGINE);
    set_handler(m, t, L::BRAKE_LOOP);
    brake_loop(m)
}

/// Once fully stopped, braking pose; when that ends, still. Original:
/// `Tank_Brake_06900a+$3C`.
pub fn brake_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 32 + 26);
    contact::touch_players(m, t);
    motion::walk_c(m, t);
    let braking = m.read_u16(t + L::ACC_X) != 0;
    let still = m.read_u16(t + L::VEL_X) == 0;
    if taken(m, braking, 16) && taken(m, still, 12) {
        m.write_u16(t + L::ACC_X, 0);
        pose(m, t, 3, 2, L::S_BRAKE);
    }
    tread_frame(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::IDLE);
    // The original does not check the result.
    cooldown_tick(m, t);
    tail(m)
}

/// Starts again (or aims if due). Original: `Tank_Resume_0690ea`.
pub fn resume(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let still = m.read_u8(t + L::START_IDLE) != 0;
    if branch(m, still) {
        return idle(m);
    }
    m.spend(16);
    let due = cooldown_tick(m, t);
    if branch(m, due) {
        return aim(m);
    }
    m.spend(28);
    pose(m, t, 4, 3, L::S_RESUME);
    set_handler(m, t, L::RESUME_LOOP);
    resume_loop(m)
}

/// Original: `Tank_Resume_0690ea+$7A`.
pub fn resume_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 42);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::DRIVE);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    tail(m)
}

/// Aims before a round of bursts (if shots are left, fires at once). The
/// distance check to the player at `$0691A2` is unreachable: the original
/// always sets `+$7B` = 1. Original: `Tank_AimPlayer_069190`.
pub fn aim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let loaded = m.read_u8(t + L::SHOTS) != 0;
    if branch(m, loaded) {
        return fire(m);
    }
    m.write_u8(t + L::AIMED, 1);
    m.spend(14 + 12 + 8 + 10 + 40);
    pose(m, t, 5, 5, L::S_AIM[1]);
    m.write_u16(t + L::TIMER, L::AIM_FRAMES);
    set_handler(m, t, L::AIM_LOOP);
    aim_loop(m)
}

/// Original: `Tank_AimPlayer_069190+$11C`.
pub fn aim_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60 + 26);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    let go = n == 0;
    when(m, t, go, L::RELOAD);
    clear13(m, t, L::HIT);
    tail(m)
}

/// Loads the shots of the round. Original: `Tank_RngReload_0692d6`.
pub fn reload(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let v = by_difficulty(m, t, L::T_SHOTS);
    m.write_u8(t + L::SHOTS, v as u8);
    fire(m)
}

/// A burst. Original: `Tank_FireBurst_0692e6`.
pub fn fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64 + 28);
    let v = by_difficulty(m, t, L::T_SHOT_TIMER);
    m.write_u16(t + L::SHOT_TIMER, v);
    let aimed = m.read_u8(t + L::AIMED) != 0;
    branch(m, aimed);
    m.spend(if aimed { 0 } else { 10 });
    pose(m, t, if aimed { 9 } else { 8 }, 6, L::S_FIRE[usize::from(aimed)]);
    set_handler(m, t, L::FIRE_LOOP);
    fire_loop(m)
}

/// Original: `Tank_FireBurst_0692e6+$EC`.
pub fn fire_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 16 + 26);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    let left = (m.read_u8(t + L::SHOTS) as i8) > 0;
    if taken(m, done, 16) {
        when(m, t, !left, L::FIRE_DONE);
    }
    if taken(m, left, 28) {
        let n = m.read_u16(t + L::SHOT_TIMER).wrapping_sub(1);
        m.write_u16(t + L::SHOT_TIMER, n);
        if taken(m, (n as i16) <= 0, 28) {
            let s = m.read_u8(t + L::SHOTS).wrapping_sub(1);
            m.write_u8(t + L::SHOTS, s);
            when(m, t, (s as i8) > 0, L::FIRE);
        }
    }
    clear13(m, t, L::HIT);
    tail(m)
}

/// End of the round: new wait, and lowers the cannon. Original:
/// `Tank_FireDone_06942e`.
pub fn fire_done(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u8(t + L::SHOTS, 0);
    let v = by_difficulty(m, t, L::T_COOLDOWN);
    m.write_u16(t + L::COOLDOWN, v);
    let low = m.read_u8(t + L::AIMED) == 0;
    if branch(m, low) {
        return idle(m);
    }
    m.write_u8(t + L::AIMED, 0);
    m.spend(12 + 28);
    pose(m, t, 7, 0, L::S_LOWER);
    set_handler(m, t, L::FIRE_DONE_LOOP);
    fire_done_loop(m)
}

/// Original: `Tank_FireDone_06942e+$8E`.
pub fn fire_done_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 10);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::IDLE);
    tail(m)
}

// --- Hits and wreck (`$0694DC`…`$0697D8`) --------------------------------

/// The turret has fallen: flash in front and a hard recoil. Original:
/// `Tank_Die_0694dc`.
pub fn die(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84 + 10);
    let c = child(m, t, L::DIE_FLASH);
    let (dx, _) = mirror_face(m, t, L::DIE_FLASH_DX);
    add16(m, c + L::X, dx);
    pose(m, t, 0xD, 8, L::S_HIT_HEAVY);
    recoil(m)
}

/// Recoil from a hit. Original: `Tank_Die_0694dc+$86`.
pub fn hit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(10);
    pose(m, t, 0xA, 8, L::S_HIT);
    recoil(m)
}

/// Recoil from a heavy weapon. Original: `Tank_Die_0694dc+$EE`.
pub fn hit_heavy(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    pose(m, t, 0xB, 8, L::S_HIT_HEAVY);
    recoil(m)
}

fn recoil(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    clear13(m, t, L::HIT);
    sound::stop(m, L::SND_ENGINE);
    set_handler(m, t, L::HIT_LOOP);
    hit_loop(m)
}

/// When the recoil ends starts again. Original: `Tank_Die_0694dc+$168`.
pub fn hit_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 48 + 16 + 10);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::RESUME);
    item_flag(m, t);
    cooldown_tick(m, t);
    let go = collision::probe_floor_regs(m);
    when(m, t, go, L::FALL);
    let go = fort::hit_side(m, t).is_some();
    if taken(m, go, 52) {
        clear13(m, t, L::HIT);
        fort::hit_sound(m, t, L::HIT_SOUNDS);
    }
    death_tail(m)
}

/// Out of health: the driver jumps out and the tank is left a wreck. Original:
/// `Tank_Wreck_069698`.
pub fn wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 10);
    let d = m.read_u32(t + L::DRIVER);
    set_handler_if_valid(m, d, L::BAIL);
    pose(m, t, 0xC, 0xA, L::S_WRECK);
    wreck_from(m)
}

/// Out of health from a heavy weapon: the driver stays inside. Original:
/// `Tank_Wreck_069698+$74`.
pub fn wreck_heavy(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let d = m.read_u32(t + L::DRIVER);
    set_handler_if_valid(m, d, L::DRIVER_WRECK);
    pose(m, t, 0xD, 0xA, L::S_WRECK_HEAVY);
    wreck_from(m)
}

fn wreck_from(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    m.write_u16(t + L::RECOIL, 0);
    let f = m.read_u8(t + L::FLAGS12);
    m.write_u8(t + L::FLAGS12, f & !L::BIT12_1);
    set_handler(m, t, L::WRECK_LOOP);
    wreck_loop(m)
}

/// Original: `Tank_Wreck_069698+$F6`.
pub fn wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 40 + 16);
    platforms::move_with_scene(m, t);
    recoil_tick(m, t);
    let done = anim::step(m, t);
    let blast = m.read_u8(t + L::BLAST_ON_WRECK) != 0;
    if taken(m, done, 12) {
        when(m, t, blast, L::WRECK_BLAST);
    }
    let go = items::out_of_view(m, t, Some(L::MARGINS));
    when(m, t, go, L::FINISH);
    Flow::Return
}

/// Large explosion, and removed. Original: `Tank_WreckBlast_0697ce`.
pub fn wreck_blast(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    death_blast(m, t);
    tasks::finish(m)
}

/// End of every state: ground, hits and death. Original: `Tank_Tail_0697da`.
pub fn tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = collision::probe_floor_regs(m);
    when(m, t, go, L::FALL);
    hit_tail(m)
}

/// Original: `Tank_Tail_0697da+$10`.
pub fn hit_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    item_flag(m, t);
    let go = fort::hit_side(m, t).is_some();
    if taken(m, go, 132) {
        // The original sounds twice.
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        clear13(m, t, L::HIT);
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        set_handler(m, t, L::HIT_STATE);
        let heavy = tank::heavy_attack(m, t);
        when(m, t, heavy, L::HIT_HEAVY);
    }
    death_tail(m)
}

fn death_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 40 + 16);
    let go = fort::dead(m, t);
    if taken(m, go, 44) {
        set_handler(m, t, L::WRECK);
        let heavy = tank::heavy_attack(m, t);
        when(m, t, heavy, L::WRECK_HEAVY);
    }
    let go = items::out_of_view(m, t, Some(L::MARGINS));
    when(m, t, go, L::FINISH);
    Flow::Return
}

/// With all its children. Original: `Jsr5B6ThenJmpScheduler_069872`.
pub fn gone(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

// --- Conductor (`$069880`…`$069A30`) -------------------------------------

/// Follows the tank, leaning out. Original: `Tank_Driver_069880`.
pub fn driver(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    anim::alloc_entry(m, t, L::DRIVER_GFX);
    set_handler(m, t, L::DRIVER_LOOP);
    driver_loop(m)
}

/// Original: `Tank_Driver_069880+$10`.
pub fn driver_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    follow_prio(m, t);
    offset_above(m, t);
    let p = m.read_u32(t + L::PARENT);
    let s = m.read_u32(p + L::SPRITE);
    m.write_u32(t + L::SPRITE, s);
    anim::step(m, t);
    Flow::Return
}

/// Leaves the broken tank (to a random side if `+$98` ≥ 2). Original:
/// `Tank_DriverBail_0698aa`.
pub fn bail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20 + 28 + 28);
    let mut k = m.read_u8(t + L::KIND);
    if taken(m, (k as i8) >= 2, 16) {
        k = rng::next(m).0 as u8;
    }
    k &= 1;
    m.write_u8(t + L::KIND, k);
    let other = branch(m, k != 0);
    m.spend(if other { 36 } else { 46 });
    anim::start(m, t, L::S_BAIL[usize::from(k != 0)]);
    set_handler(m, t, L::BAIL_LOOP);
    bail_loop(m)
}

/// Original: `Tank_DriverBail_0698aa+$44`.
pub fn bail_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60 + 16 + 16);
    follow_prio(m, t);
    offset_above(m, t);
    m.write_u8(t + L::FRAME, 0);
    let go = anim::step(m, t);
    when(m, t, go, L::TO_SOLDIER);
    let go = fort::hit_side(m, t).is_some();
    if taken(m, go, 44) {
        set_handler(m, t, L::DRIVER_HIT);
        super::score::award_by_attack(m, t);
    }
    Flow::Return
}

/// Hit while leaving. Original: `Tank_DriverHit_069924`.
pub fn driver_hit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::RANGE, 0);
    anim::start(m, t, L::S_DRIVER_HIT);
    set_handler(m, t, L::DRIVER_HIT_LOOP);
    driver_hit_loop(m)
}

/// When the tank stops recoiling, dies. Original: `Tank_DriverHit_069924+$18`.
pub fn driver_hit_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76 + 32);
    follow_prio(m, t);
    offset_above(m, t);
    let p = m.read_u32(t + L::PARENT);
    m.write_u8(t + L::FRAME, 0);
    let go = m.read_u16(p + L::RECOIL) == 0;
    when(m, t, go, L::DRIVER_DIE);
    anim::step(m, t);
    Flow::Return
}

/// Original: `Tank_DriverDie_069966`.
pub fn driver_die(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    human_death::body_gfx(m, t);
    manual_icons::stop_motion(m, t);
    anim::start(m, t, L::S_DRIVER_DIE);
    set_handler(m, t, L::DRIVER_DIE_LOOP);
    driver_die_loop(m)
}

/// Original: `Tank_DriverDie_069966+$1E`.
pub fn driver_die_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 20 + 16);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::GONE);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::GONE);
    Flow::Return
}

/// Becomes a soldier: the one with `+$98` = 0 jumps backwards and flees.
/// Original: `Tank_DriverToSoldier_0699b2`.
pub fn to_soldier(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    layer(m, t, L::ATTR_INIT, L::LAYER_18);
    add16(m, t + L::Y, 8);
    let other = m.read_u8(t + L::KIND) != 0;
    if !branch(m, other) {
        m.spend(108);
        let f = m.read_u8(t + L::FACING);
        m.write_u8(t + L::FACING, f ^ 1);
        let (vx, vy, ay) = L::JUMP;
        let v = player_death::set_vx_facing(m, t, vx);
        m.write_u16(t + L::VEL_X, v);
        m.write_u16(t + L::VEL_Y, vy);
        m.write_u16(t + L::ACC_Y, ay);
        m.write_u16(t + L::ACC_X, 0);
        human_death::body_gfx(m, t);
        return Flow::Goto(L::SOLDIER_FLEE);
    }
    m.spend(36);
    human_death::body_gfx(m, t);
    add16(m, t + L::Y, 4);
    Flow::Goto(L::SOLDIER)
}

/// Dies inside: one frame following the tank, then becomes a corpse. Original:
/// `Tank_DriverWreck_069a18`.
pub fn driver_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92 + 44);
    follow_prio(m, t);
    offset_above(m, t);
    anim::step(m, t);
    set_handler(m, t, L::CORPSE);
    add16(m, t + L::ATTR, 2);
    Flow::Return
}

// --- Torreta (`$069A32`…`$069AF6`) ---------------------------------------

/// Original: `Tank_Turret_069a32`.
pub fn turret(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    alloc_gfx(m, t);
    m.write_u16(t + L::TIMER_1C, L::TIMER_1C_INIT);
    slug::add_timer(m, t);
    let v = by_difficulty(m, t, L::T_TURRET_HP);
    m.write_u16(t + L::HP, v);
    set_handler(m, t, L::TURRET_LOOP);
    turret_loop(m)
}

/// Follows the tank and takes hits; out of health, makes the tank die.
/// Original: `Tank_Turret_069a32+$26`.
pub fn turret_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80 + 16 + 16 + 16 + 16);
    follow(m, t);
    anim::step(m, t);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    let go = fort::hit_side(m, t).is_some();
    if taken(m, go, 68) {
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        clear13(m, t, L::HIT);
        clear13(m, t, L::BIT13_0);
    }
    let s = m.read_u8(t + L::STATE);
    let out = (m.read_u16(t + L::HP) as i16) <= 0;
    let dies = !branch(m, s == L::PRIO_DEAD) && {
        m.spend(16);
        !branch(m, s == L::PRIO_FREE)
    } && {
        m.spend(16);
        !branch(m, !out)
    };
    if dies {
        m.spend(64);
        m.write_u8(t + L::STATE, L::PRIO_DEAD);
        sound::play(m, L::SND_TURRET_DEAD);
        set_parent_handler(m, t, L::DIE);
    }
    let go = m.read_u8(t + L::STATE) == L::PRIO_FREE;
    when(m, t, go, L::TURRET_FREE);
    let go = super::boss_part::parent_gone(m, t);
    when(m, t, go, L::GONE);
    Flow::Return
}

/// Comes off the tank. Original: `Tank_TurretFree_069ae8`.
pub fn turret_free(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(42);
    let p = m.read_u32(t + L::PARENT);
    m.write_u32(p + L::TURRET, L::NONE);
    gone(m)
}

// --- Debris, smoke and missile (`$069AF8`…`$069D5C`) ---------------------

/// Debris with the speed from its table (`k`) by difficulty. Original:
/// `Tank_Debris_069af8` (and `+$0A`).
pub fn debris(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(170 + if k == 0 { 30 } else { 20 });
    m.write_u32(t + L::SPRITE, L::DEBRIS_TABLES[k]);
    let i = u32::from(by_difficulty(m, t, L::T_DEBRIS) & 3) * 6;
    let table = m.read_u32(t + L::SPRITE);
    for (j, f) in [L::VEL_X, L::ACC_Y, L::VEL_Y].into_iter().enumerate() {
        let v = m.read_u16(table + i + j as u32 * 2);
        m.write_u16(t + f, v);
    }
    Flow::Goto(L::FRAG_DEBRIS)
}

/// Smoke (B, flipped). Original: `Tank_Smoke_069b40` (and `+$1A`).
pub fn smoke(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(80 + if k == 0 { 66 } else { 72 });
    if k == 1 {
        let f = m.read_u8(t + L::FACING);
        m.write_u8(t + L::FACING, f ^ 1);
    }
    anim::alloc_entry(m, t, L::SMOKE_GFX);
    anim::start(m, t, L::S_SMOKE[k]);
    layer(m, t, L::FX_ATTR, L::LAYER_1C);
    set_handler(m, t, L::SMOKE_LOOP);
    smoke_loop(m)
}

/// Original: `Tank_Smoke_069b40+$52`.
pub fn smoke_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::GONE);
    Flow::Return
}

/// Bursts in an explosion. Original: `Tank_SmokeExplode_069baa`.
pub fn smoke_explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    layer(m, t, L::FX_ATTR, 0);
    m.write_u32(t + L::HITBOX, L::NONE);
    Flow::Goto(L::EXPLOSION_STD)
}

/// Missile: speed, turn and delay by difficulty. Original:
/// `Tank_Missile_069bce`.
pub fn missile(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(362);
    let f = m.read_u8(t + L::FLAGS_6B);
    m.write_u8(t + L::FLAGS_6B, f | L::BIT6B_4);
    anim::alloc_entry(m, t, L::MISSILE_GFX);
    m.write_u16(t + L::ANGLE, L::MISSILE_ANGLE);
    m.write_u16(t + L::HP, L::MISSILE_HP);
    layer(m, t, L::MISSILE_ATTR, L::LAYER_14);
    let v = by_difficulty(m, t, L::T_MISSILE_SPEED);
    m.write_u16(t + L::SPEED, v);
    let i = u32::from(v >> 8);
    let r = m.read_u8(L::TURN_RATES + i);
    m.write_u8(t + L::TURN_RATE, r);
    let d = m.read_u16(L::HOME_DELAYS + i * 2);
    m.write_u16(t + L::COOLDOWN, d);
    m.write_u16(t + L::TIMER, L::MISSILE_LIFE);
    anim::start(m, t, L::S_MISSILE);
    vel_from_angle(m, t);
    set_handler(m, t, L::MISSILE_LOOP);
    missile_loop(m)
}

/// Straight until it starts chasing. Original: `Tank_Missile_069bce+$7A`.
pub fn missile_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let n = m.read_u16(t + L::COOLDOWN).wrapping_sub(1);
    m.write_u16(t + L::COOLDOWN, n);
    let go = (n as i16) <= 0;
    when(m, t, go, L::HOME);
    missile_fly(m)
}

/// Flight: bursts on a collision, on hitting something or out of health.
/// Original: `Tank_MissileFly_069c5c`.
pub fn missile_fly(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28 + 16 + 48 + 32 + 40 + 16);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    let go = (n as i16) <= 0;
    when(m, t, go, L::MISSILE_FLY);
    let at = {
        let r = m.regs();
        (r.d[3] as u16, r.d[4] as u16)
    };
    let go = motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    when(m, t, go, L::MISSILE_EXPLODE);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let go = m.read_u8(t + L::FLAGS13) & L::BIT13_1 != 0;
    when(m, t, go, L::MISSILE_EXPLODE);
    clear13(m, t, L::HIT);
    let go = fort::dead(m, t);
    when(m, t, go, L::MISSILE_EXPLODE);
    let go = items::out_of_view_seen(m, t, Some(L::MISSILE_MARGINS));
    when(m, t, go, L::GONE);
    Flow::Return
}

/// Picks a player and chases them. Original: `Tank_MissileHome_069cd0`.
pub fn home(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    m.write_u16(t + L::COOLDOWN, L::HOME_RESET);
    let (_, e) = tasks::pick_random_alive(m);
    m.write_u32(t + L::TARGET, e);
    set_handler(m, t, L::HOME_LOOP);
    home_loop(m)
}

/// Every `+$7F` frames turns one step (of 32) towards the player. Original:
/// `Tank_MissileHome_069cd0+$16`.
pub fn home_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36);
    let n = m.read_u16(t + L::COOLDOWN).wrapping_add(1);
    m.write_u16(t + L::COOLDOWN, n);
    // `cmp.b`: only the low byte, signed.
    m.spend(10);
    let turn = (n as u8 as i8) > (m.read_u8(t + L::TURN_RATE) as i8);
    if taken(m, turn, 80 + 80 + 32) {
        m.write_u16(t + L::COOLDOWN, 0);
        let p = m.read_u32(t + L::TARGET);
        let dx = m.read_u16(p + L::X).wrapping_sub(m.read_u16(t + L::X));
        let dy = m.read_u16(p + L::Y).wrapping_sub(m.read_u16(t + L::Y));
        let a = banner::atan2(m, dx, dy);
        let want = ((u16::from(a) + 8) & 0xFF) >> 3;
        let cur = m.read_u16(t + L::ANGLE);
        if taken(m, want != cur, 16 + 12) {
            taken(m, want < cur, 4);
            let step: u16 = if want < cur { 0xFFFF } else { 1 };
            m.write_u16(t + L::ANGLE, cur.wrapping_add(step));
        }
        let a = m.read_u16(t + L::ANGLE) & 0x1F;
        m.write_u16(t + L::ANGLE, a);
        vel_from_angle(m, t);
    }
    missile_fly(m)
}

/// Original: `Tank_MissileExplode_069d34`.
pub fn missile_explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    video::release_task_entries(m, t);
    layer(m, t, L::FX_ATTR, 0);
    m.write_u32(t + L::HITBOX, L::NONE);
    Flow::Goto(L::EXPLOSION_FIRE)
}

// --- Auxiliares (`$069D5E`…`$06A060`) -----------------------------------

/// Graphics of the tank (or of variant B). Original: `Tank_EngineSound_069d5e`.
pub fn alloc_gfx(m: &mut impl Memory, t: u32) {
    m.spend(16 + 32);
    let b = m.read_u8(t + L::GFX_B) != 0;
    taken(m, b, 4);
    let g = L::GFX[usize::from(b)];
    anim::alloc_entry(m, t, g);
}

/// Starts on `e` script `i` of the table (nothing if `e` or the script is
/// missing). Original: `Tank_SetSpriteByIndex_069d76`.
pub fn set_pose(m: &mut impl Memory, e: u32, table: u32, i: u8) {
    m.spend(12 + 16);
    if !taken(m, e != L::NONE, 60 + 12) {
        return;
    }
    let s = m.read_u32(table + u32::from(i) * 4);
    if taken(m, s != L::NONE, 16) {
        anim::start(m, e, s);
    }
}

/// Original: `Tank_SetHandlerIfValid_069da4`.
pub fn set_handler_if_valid(m: &mut impl Memory, e: u32, h: u32) {
    m.spend(8 + 16);
    if taken(m, e != L::NONE, 16) {
        set_handler(m, e, h);
    }
}

/// Original: `Tank_SetParentHandler_069db4`.
pub fn set_parent_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.spend(44);
    let p = m.read_u32(t + L::PARENT);
    set_handler(m, p, h);
}

/// `v` reversed unless facing right (`+$3A` = 1); C = it reversed it. Original:
/// `Tank_MirrorByFacing_069dbc`.
pub fn mirror_face(m: &mut impl Memory, t: u32, v: u16) -> (u16, bool) {
    m.spend(16);
    let keep = m.read_u8(t + L::FACING) == 1;
    mirror_if(m, keep, v)
}

/// Like [`mirror_face`] with the direction of travel (`+$70`). Original:
/// `Tank_MirrorByDir_069dd4`.
pub fn mirror_dir(m: &mut impl Memory, t: u32, v: u16) -> (u16, bool) {
    m.spend(26);
    let keep = m.read_u8(t + L::DIR) == 1;
    mirror_if(m, keep, v)
}

fn mirror_if(m: &mut impl Memory, keep: bool, v: u16) -> (u16, bool) {
    if branch(m, keep) {
        m.spend(36);
        (v, false)
    } else {
        m.spend(40);
        (v.wrapping_neg(), true)
    }
}

/// Is it facing its direction of travel? Original:
/// `Tank_FacingMatchesDir_069ddc` (C = no).
pub fn facing_matches(m: &mut impl Memory, t: u32) -> bool {
    m.spend(24 + 36);
    let same = m.read_u8(t + L::FACING) == m.read_u8(t + L::DIR);
    !branch(m, !same)
}

/// Has it passed the limit of its route (unsigned)? Original:
/// `Tank_PastRangeX_069df4` (C).
pub fn past_range(m: &mut impl Memory, t: u32) -> bool {
    m.spend(32 + 32);
    let x = m.read_u16(t + L::X);
    let range = m.read_u16(t + L::RANGE);
    let (_, back) = mirror_dir(m, t, 0);
    if branch(m, back) {
        x < range
    } else {
        x > range
    }
}

/// Counts the wait; at the end, C if on screen. Original:
/// `Tank_CooldownTick_069e14`.
pub fn cooldown_tick(m: &mut impl Memory, t: u32) -> bool {
    m.spend(12 + 36);
    let n = m.read_u16(t + L::COOLDOWN).wrapping_sub(1);
    m.write_u16(t + L::COOLDOWN, n);
    if branch(m, (n as i16) > 0) {
        return false;
    }
    m.write_u16(t + L::COOLDOWN, 0);
    m.spend(28);
    let far = (m.read_u16(t + L::X) as i16) > L::SCREEN_X;
    !branch(m, far)
}

/// Frame of the tracks (every 16 frames, up to the fourth). Original:
/// `Tank_AnimFrame_069e36`.
pub fn tread_frame(m: &mut impl Memory, t: u32) {
    m.spend(50 + 72);
    let n = m.read_u16(t + L::TREAD_STEP);
    m.write_u16(t + L::TREAD_STEP, n.wrapping_add(1));
    taken(m, n >> 4 > 3, 4);
    let i = u32::from((n >> 4).min(3)) * 4;
    let table = m.read_u32(t + L::TREADS);
    let s = m.read_u32(table + i);
    m.write_u32(t + L::SPRITE, s);
}

/// Speed of angle `+$82` (of 32) times rate `+$36`. Original:
/// `Tank_VelFromAngle_069e5c`.
pub fn vel_from_angle(m: &mut impl Memory, t: u32) {
    m.spend(338);
    let i = u32::from(m.read_u16(t + L::ANGLE) & 0x1F) << 4;
    let c = m.read_u16(L::COS + i) as i16;
    let s = m.read_u16(L::SIN + i) as i16;
    let v = i32::from(m.read_u16(t + L::SPEED) as i16);
    m.write_u16(t + L::VEL_X, ((i32::from(c) * v) >> 8) as u16);
    m.write_u16(t + L::VEL_Y, ((i32::from(s) * v) >> 8) as u16);
}

/// Counts the recoil and advances the frame. Original:
/// `Tank_RecoilTick_069e90`.
pub fn recoil_tick(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16 + 16);
    let on = (m.read_u16(t + L::RECOIL) as i16) > 0;
    if !taken(m, on, 48) {
        return false;
    }
    let n = m.read_u16(t + L::RECOIL).wrapping_sub(1);
    m.write_u16(t + L::RECOIL, n);
    let f = m.read_u8(t + L::FRAME).wrapping_add(1);
    m.write_u8(t + L::FRAME, f);
    true
}

/// Copies position, frame and sprite from the tank. Original:
/// `Tank_CopyParentAnim_069eaa`.
pub fn follow(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(80);
    let p = m5_boss::copy_parent(m, t);
    let f = m.read_u8(p + L::FRAME);
    m.write_u8(t + L::FRAME, f);
    let s = m.read_u32(p + L::SPRITE);
    m.write_u32(t + L::SPRITE, s);
    p
}

/// Copies position and frame from the tank, with its priority plus `+$72`.
/// Original: `Tank_CopyParentAnimPrio_069ebe`.
pub fn follow_prio(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(76);
    let p = m5_boss::copy_parent(m, t);
    let d = m.read_u16(t + L::RANGE);
    add16(m, t + L::ATTR, d);
    let f = m.read_u8(p + L::FRAME);
    m.write_u8(t + L::FRAME, f);
    p
}

/// Original: `Tank_OffsetAbove_069ed4`.
pub fn offset_above(m: &mut impl Memory, t: u32) {
    m.spend(64);
    add16(m, t + L::Y, L::DRIVER_DY);
    let (dx, _) = mirror_face(m, t, L::DRIVER_DX);
    add16(m, t + L::X, dx);
}

/// If it carries an item, stops blocking item spawns. Original:
/// `Tank_ItemFlag_069ee8`.
pub fn item_flag(m: &mut impl Memory, t: u32) {
    m.spend(12 + 16);
    let item = m.read_u8(t + L::ITEM_FLAG) != 0;
    if taken(m, item, 16) {
        m.write_u8(L::ITEM_GATE, 0);
    }
}

/// Original: `Tank_SpawnExplosion_069ef8`.
pub fn spawn_blast(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(80);
    let c = child(m, t, L::DIE_FLASH);
    m.write_u16(c + L::ATTR, L::BLAST_ATTR);
    c
}

/// Explosion and a column of 17 puffs of smoke. Original:
/// `Tank_DeathBlast_069f12`.
pub fn death_blast(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(76 + 16);
    sound::play(m, L::SND_DEATH);
    let mut c = child(m, t, L::DIE_FLASH);
    for i in 0..L::SMOKE_COLUMN_N {
        m.spend(112);
        branch(m, i + 1 < L::SMOKE_COLUMN_N);
        c = child(m, t, L::SMOKE_COLUMN);
        add16(m, c + L::Y, L::SMOKE_COLUMN_DY);
    }
    c
}

/// Original: `Tank_DropItem_069f58`.
pub fn drop_item(m: &mut impl Memory, t: u32) -> Option<u32> {
    m.spend(48);
    let k = m.read_u8(t + L::ITEM_KIND);
    items::spawn_here(m, t, k, L::ITEM_FIELD)
}

/// Smoke and missile in front. Original: `Tank_SpawnSmokeMissile_069f68`.
pub fn smoke_missile(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(228);
    sound::play(m, L::SND_SMOKE);
    let mut c = 0;
    for (h, dy) in [(L::SMOKE_B, L::MISSILE_SMOKE_DY), (L::MISSILE, L::MISSILE_DY)] {
        c = child(m, t, h);
        add16(m, c + L::Y, dy);
        let (dx, _) = mirror_face(m, t, L::MISSILE_DX);
        add16(m, c + L::X, dx);
    }
    c
}

/// Smoke and debris. Original: `Tank_SpawnSmokeDebris_069fb8`.
pub fn smoke_debris(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(180);
    sound::play(m, L::SND_SMOKE);
    child(m, t, L::SMOKE);
    let c = child(m, t, L::DEBRIS);
    add16(m, c + L::Y, L::DEBRIS_DY);
    let (dx, _) = mirror_face(m, t, L::DEBRIS_DX);
    add16(m, c + L::X, dx);
    c
}

/// Effect priority and [`attack_cells`]. Original: `Tank_SetPrio4000_069ff6`.
pub fn prio_attack(m: &mut impl Memory, t: u32) {
    m.spend(20);
    anim::set_attr(m, t, L::FX_ATTR);
    attack_cells(m, t);
}

/// Layer; if it does not explode on breaking, one pass of its fire attack, and
/// repaints its cells. Original: `Tank_SetAttackByVariant_06a000`.
pub fn attack_cells(m: &mut impl Memory, t: u32) {
    m.spend(44 + 16);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_MASK) | L::LAYER_14);
    let plain = m.read_u8(t + L::BLAST_ON_WRECK) != 0;
    if branch(m, plain) {
        return;
    }
    m.spend(80 + 16);
    m.write_u32(t + L::ATTACKS, L::ATTACKS_FIRE);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    let b = m.read_u8(t + L::CELLS_B) != 0;
    taken(m, b, 20);
    let cells = L::CELLS[usize::from(b)];
    scroll::blit_cells(m, t, cells);
}

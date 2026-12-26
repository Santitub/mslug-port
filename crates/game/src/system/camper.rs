//! Camp: the tent and its campers.
//!
//! - The tent (child of the staged prop, [`super::mission_props`]) sends out a
//!   camper every `$2D` frames while none is coming out, until its count (by
//!   difficulty) runs out.
//! - The camper waits to enter the screen, jumps out of the tent, stands up and
//!   looks around; when the player is in the direction he looks he fires (the
//!   scripts create grenades, sparks and smoke with the group helpers);
//!   otherwise he turns. Every hit makes him shake; if the tent blows up with
//!   him inside, he is thrown out.
//!
//! In the decompilation, `MultiStage_Decal` is the tent and
//! `MultiStage_DecalIdle` the waiting camper.
//!
//! Original (`asm/enemies/soldiers/sniper_camper_mortar_062008.s`):
//! `MultiStage_Decal_06293e`, `MultiStage_DecalIdle_062a10`,
//! `Camper_Init_062a4e` … `Camper_Attack_0635d8` and `Tent_Debris_0631d0` …
//! `Tent_SparkB_06331a`.

use super::{anim, fort, hits, human_death, items, manual_icons, motion, pickup, platforms, rng, scroll, slug, soldier, sound, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{camper as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a).wrapping_add(d);
    m.write_u16(a, v);
}

fn parent(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + L::PARENT)
}

fn parent_dead(m: &mut impl Memory, t: u32) -> bool {
    let p = parent(m, t);
    m.read_u8(p + L::STATE) == L::DEAD
}

fn by_difficulty(m: &mut impl Memory, t: u32, table: u32) -> u16 {
    soldier::by_difficulty(m, t, table)
}

fn enter(m: &mut impl Memory, t: u32, script: u32, lp: u32) {
    anim::start(m, t, script);
    set_handler(m, t, lp);
}

/// Child at `t`'s position.
fn child(m: &mut impl Memory, t: u32, h: u32) -> u32 {
    let c = tasks::spawn(m, h, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

/// Effect attributes: `attr` and the layer bits `bits`.
fn fx_attr(m: &mut impl Memory, t: u32, attr: u16, bits: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_MASK) | bits);
}

/// `$027CEE` / `$027D50` / `$027BC8` with what the registers hold.
fn regs_at(m: &mut impl Machine) -> (u16, u16) {
    let r = m.regs();
    (r.d[3] as u16, r.d[4] as u16)
}

/// Out of view (flagging itself as seen): `gone`.
fn view_tail(m: &mut impl Memory, t: u32, margins: Option<u32>, gone: u32) -> Flow {
    m.spend(if margins.is_some() { 40 } else { 20 });
    let go = items::out_of_view_seen(m, t, margins);
    when(m, t, go, gone);
    m.spend(16);
    Flow::Return
}

// --- Tienda (`$06293E`…`$062A0E`) ---------------------------------------

/// Sends out the first camper and counts how many more will come. Original:
/// `MultiStage_Decal_06293e`.
pub fn tent(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(208);
    let c = child(m, t, L::WAITING);
    m.write_u8(c + L::IN_TENT, 1);
    m.write_u8(t + L::GATE, 1);
    let k = u32::from(m.read_u8(t + L::RANGE) & 3);
    let table = m.read_u32(L::TENT_COUNT_TABLES + k * 4);
    let n = by_difficulty(m, t, table);
    m.write_u16(t + L::LEFT, n);
    m.write_u16(t + L::TIMER, L::TENT_PERIOD);
    set_handler(m, t, L::TENT_LOOP);
    tent_loop(m)
}

/// Copies the prop's state; if no camper is coming out (`+$21`), counts and
/// sends another (inside the tent if it still stands). Original:
/// `MultiStage_Decal_06293e+$46`.
pub fn tent_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    platforms::move_with_scene(m, t);
    let p = parent(m, t);
    let s = m.read_u8(p + L::STATE);
    m.write_u8(t + L::STATE, s);
    let go = m.read_u8(t + L::GATE) == 0;
    if taken(m, go, 28) {
        let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
        m.write_u16(t + L::TIMER, n);
        let go = (n as i16) <= 0;
        if taken(m, go, 28) {
            let left = m.read_u16(t + L::LEFT).wrapping_sub(1);
            m.write_u16(t + L::LEFT, left);
            if branch(m, (left as i16) < 0) {
                m.spend(8);
                return tasks::finish(m);
            }
            m.spend(104);
            m.write_u16(t + L::TIMER, L::TENT_PERIOD);
            let c = child(m, t, L::WAITING);
            m.write_u8(c + L::IN_TENT, 0);
            let go = !parent_dead(m, t);
            if taken(m, go, 12) {
                m.write_u8(c + L::IN_TENT, 1);
            }
        }
    }
    m.write_u8(t + L::GATE, 0);
    m.spend(52);
    let go = items::out_of_view(m, t, Some(L::MARGINS));
    when(m, t, go, L::GONE);
    m.spend(16);
    Flow::Return
}

// --- Camper waiting and coming out (`$062A10`…`$062B82`) -----------------

/// Original: `MultiStage_DecalIdle_062a10`.
pub fn waiting(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u8(t + L::STATE, 0);
    set_handler(m, t, L::WAITING_LOOP);
    waiting_loop(m)
}

/// Comes out on entering the screen; removed if left behind. Original:
/// `MultiStage_DecalIdle_062a10+$0C`.
pub fn waiting_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let go = parent_dead(m, t);
    if taken(m, go, 12) {
        m.write_u8(t + L::IN_TENT, 0);
    }
    gate(m, t);
    let x = m.read_u16(t + L::X) as i16;
    m.spend(32);
    if branch(m, x <= L::WAIT_X_GONE) {
        return gone(m);
    }
    m.spend(16);
    if branch(m, x <= L::WAIT_X_START) {
        return emerge(m);
    }
    m.spend(32);
    platforms::move_with_scene(m, t);
    Flow::Return
}

/// Comes out of the tent: health, random wait and sparks, and a jump (stronger
/// if the tent has blown up). Original: `Camper_Init_062a4e`.
pub fn emerge(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(328 + 88);
    let f = m.read_u8(t + L::FLAGS12);
    m.write_u8(t + L::FLAGS12, f | L::BIT12_1);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u16(t + L::TIMER_1C, L::TIMER_1C_INIT);
    slug::add_timer(m, t);
    let v = by_difficulty(m, t, L::T_HP);
    m.write_u16(t + L::HP, v);
    reset_wait(m, t);
    let (r, _) = rng::next(m);
    m.write_u8(t + L::SPARKS, (r as u8 & 1) + L::SPARKS_BASE);
    m.write_u16(t + L::ATTR, L::PRIO);
    m.write_u16(t + L::DIR, L::DIR_INIT);
    let k = usize::from(parent_dead(m, t));
    let (vx, vy, n) = L::EMERGE[0];
    m.write_u16(t + L::VEL_X, vx);
    m.write_u16(t + L::VEL_Y, vy);
    m.write_u16(t + L::TIMER, n);
    if taken(m, k == 1, 36) {
        let (vx, vy, n) = L::EMERGE[1];
        m.write_u16(t + L::VEL_X, vx);
        m.write_u16(t + L::VEL_Y, vy);
        m.write_u16(t + L::TIMER, n);
    }
    m.write_u8(t + L::SHAKE, 0);
    m.write_u8(t + L::SHAKE_STEP, 0);
    enter(m, t, L::S_EMERGE, L::EMERGE_LOOP);
    emerge_loop(m)
}

/// Wait before looking: from its table, plus some randomness.
fn reset_wait(m: &mut impl Memory, t: u32) {
    let v = by_difficulty(m, t, L::T_WAIT);
    m.write_u16(t + L::WAIT, v);
    let (r, _) = rng::next(m);
    add16(m, t + L::WAIT, r & L::WAIT_RNG);
}

/// With `$30` frames left, the exit sound plays (once). Original:
/// `Camper_Init_062a4e+$B2`.
pub fn emerge_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = m.read_u16(t + L::TIMER) < L::EMERGE_SND_AT;
    if taken(m, go, 48) {
        sound::play(m, L::SND_EMERGE);
        set_handler(m, t, L::EMERGE_LOOP_B);
    }
    emerge_loop_b(m)
}

/// Sparks on even frames; rises (every four frames, with the jump reversed)
/// and, when the time is up, stands. Original: `Camper_Init_062a4e+$CC`.
pub fn emerge_loop_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    let go = m.read_u8(L::FRAME_COUNTER) & 1 == 0;
    if taken(m, go, 64) {
        let c = child(m, t, L::TENT_SPARK_B);
        add16(m, c + L::Y, L::SPARK_DY);
    }
    let at = regs_at(m);
    m.spend(24);
    let back = m.read_u8(L::FRAME_COUNTER) & 3 == 0;
    if taken(m, back, 50) {
        let vy = m.read_u16(t + L::VEL_Y);
        m.write_u16(t + L::VEL_Y, vy.wrapping_neg());
        motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
        let vy = m.read_u16(t + L::VEL_Y);
        m.write_u16(t + L::VEL_Y, vy.wrapping_neg());
    } else {
        m.spend(16);
        motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    }
    m.spend(44);
    anim::step(m, t);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    let go = (n as i16) <= 0;
    when(m, t, go, L::STAND);
    m.spend(32);
    gate(m, t);
    Flow::Return
}

// --- Standing, looking, turning and firing (`$062B84`…`$062D70`) --------

/// Original: `Camper_Idle_062b84`.
pub fn stand(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    sound::stop(m, L::SND_EMERGE);
    m.write_u32(t + L::HITBOX, L::STAND_HITBOX);
    manual_icons::stop_motion(m, t);
    enter(m, t, L::S_STAND, L::STAND_LOOP);
    stand_loop(m)
}

/// Original: `Camper_Idle_062b84+$2A`.
pub fn stand_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::WATCH);
    m.spend(10);
    hit_tail(m)
}

/// Looks for a while; then, if the player is where he looks (and he is on
/// screen), fires; otherwise turns to the player. Original:
/// `Camper_Watch_062bc8`.
pub fn watch(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    let d = m.read_u16(t + L::DIR) & 3;
    m.write_u16(t + L::DIR, d);
    enter(m, t, L::S_WATCH, L::WATCH_LOOP);
    watch_loop(m)
}

/// Original: `Camper_Watch_062bc8+$18`.
pub fn watch_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let n = m.read_u16(t + L::WAIT).wrapping_sub(1);
    m.write_u16(t + L::WAIT, n);
    if taken(m, (n as i16) <= 0, 16) {
        let side = player_side(m, t);
        branch(m, side.is_none());
        if let Some(side) = side {
            m.spend(16);
            let dir = m.read_u16(t + L::DIR) as i16;
            if branch(m, side as i16 == dir) {
                m.spend(16);
                let go = !off_screen(m, t);
                when(m, t, go, L::FIRE);
            } else {
                m.spend(50);
                taken(m, (side as i16) < dir, 4);
                let step: u16 = if (side as i16) > dir { 1 } else { 0xFFFF };
                m.write_u16(t + L::TURN_STEP, step);
                set_handler(m, t, L::TURN);
            }
        }
    }
    m.spend(10);
    hit_tail(m)
}

/// Turns to the player in three half steps. Original: `Camper_Alert_062c36`.
pub fn turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    let pose = m.read_u16(t + L::DIR) << 1;
    m.write_u16(t + L::POSE, pose);
    m.write_u16(t + L::TIMER, 0);
    m.write_u8(t + L::TURNS, 0);
    m.write_u16(t + L::POSE, pose & 7);
    enter(m, t, L::S_TURN, L::TURN_LOOP);
    turn_loop(m)
}

/// Original: `Camper_Alert_062c36+$2A`.
pub fn turn_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    platforms::move_with_scene(m, t);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    let go = (n as i16) <= 0;
    if taken(m, go, 28) {
        let k = m.read_u8(t + L::TURNS).wrapping_add(1);
        m.write_u8(t + L::TURNS, k);
        if branch(m, k == L::TURN_TIMES) {
            return watch(m);
        }
        m.spend(116);
        let v = by_difficulty(m, t, L::T_TURN);
        m.write_u16(t + L::TIMER, v);
        let pose = m.read_u16(t + L::TURN_STEP).wrapping_add(m.read_u16(t + L::POSE)) & 7;
        m.write_u16(t + L::POSE, pose);
        m.write_u16(t + L::DIR, pose >> 1);
    }
    m.spend(26);
    anim::step(m, t);
    hit_tail(m)
}

/// Fires a few times (by difficulty). Original: `Camper_Rearm_062cb4`.
pub fn fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let v = by_difficulty(m, t, L::T_SHOTS);
    m.write_u16(t + L::SHOTS, v);
    fire_again(m)
}

/// One shot: off screen, goes back to looking; otherwise the script for his
/// direction (the fast one if shots remain and the delay is short). Original:
/// `Camper_Fire_062cc4`.
pub fn fire_again(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let out = off_screen(m, t);
    if branch(m, out) {
        return watch(m);
    }
    m.spend(112);
    let v = by_difficulty(m, t, L::T_AIM);
    m.write_u16(t + L::WAIT, v);
    let d = m.read_u16(t + L::DIR) & 3;
    m.write_u16(t + L::DIR, d);
    let more = (m.read_u16(t + L::SHOTS) as i16) >= 1;
    let short = (m.read_u16(t + L::WAIT) as i16) < L::FIRE_QUICK;
    let quick = taken(m, more, 16) && taken(m, short, 20);
    m.spend(34);
    let table = L::FIRE_SCRIPTS[usize::from(quick)];
    let s = m.read_u32(table + u32::from(d) * 4);
    if taken(m, s != L::NO_SCRIPT, 16) {
        anim::start(m, t, s);
    }
    m.spend(28);
    set_handler(m, t, L::FIRE_LOOP);
    fire_loop(m)
}

/// Original: `Camper_Fire_062cc4+$5E`.
pub fn fire_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    aim_timer(m, t);
    let go = anim::step(m, t);
    if taken(m, go, 56) {
        set_handler(m, t, L::FIRE_AGAIN);
        let n = m.read_u16(t + L::SHOTS).wrapping_sub(1);
        m.write_u16(t + L::SHOTS, n);
        let go = (n as i16) <= 0;
        if taken(m, go, 112) {
            reset_wait(m, t);
            set_handler(m, t, L::WATCH);
        }
    }
    m.spend(10);
    hit_tail(m)
}

// --- Tent blown up, thrown, landing and dying (`$062D72`…`$062EDE`) -----

/// The tent blows up with him inside. Original: `Camper_Die_062d72`.
pub fn collapse(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(100);
    sound::play(m, L::SND_COLLAPSE);
    manual_icons::stop_motion(m, t);
    enter(m, t, L::S_COLLAPSE, L::COLLAPSE_LOOP);
    collapse_loop(m)
}

/// Original: `Camper_Die_062d72+$22`.
pub fn collapse_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    gate(m, t);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::THROWN);
    view_tail(m, t, Some(L::MARGINS), L::GONE)
}

/// Thrown into the air, falls. Original: `Camper_Bullet_062dcc`.
pub fn thrown(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    m.write_u16(t + L::ATTR, L::THROWN_PRIO);
    manual_icons::stop_motion(m, t);
    add16(m, t + L::Y, L::THROWN_DY.wrapping_neg());
    enter(m, t, L::S_THROWN, L::THROWN_LOOP);
    thrown_loop(m)
}

/// Original: `Camper_Bullet_062dcc+$24`.
pub fn thrown_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    gate(m, t);
    let row = regs_at(m).1;
    let go = motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row));
    when(m, t, go, L::LAND);
    m.spend(64);
    anim::step(m, t);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    let go = m.read_u8(t + L::FLAGS13) & L::BIT13_1 != 0;
    when(m, t, go, L::DIE);
    view_tail(m, t, Some(L::MARGINS), L::GONE)
}

/// Original: `Camper_Flash_062e44`.
pub fn land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    enter(m, t, L::S_LAND, L::LAND_LOOP);
    land_loop(m)
}

/// Original: `Camper_Flash_062e44+$12`.
pub fn land_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    if taken(m, go, 16) {
        let f = m.read_u8(t + L::FLAGS12);
        m.write_u8(t + L::FLAGS12, f & !L::BIT12_1);
    }
    view_tail(m, t, Some(L::MARGINS), L::GONE)
}

/// Original: `Camper_Smoke_062e8a`.
pub fn die(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    let f = m.read_u8(t + L::FLAGS12);
    m.write_u8(t + L::FLAGS12, f & !L::BIT12_1);
    manual_icons::stop_motion(m, t);
    enter(m, t, L::S_DIE, L::DIE_LOOP);
    die_loop(m)
}

/// Original: `Camper_Smoke_062e8a+$1E`.
pub fn die_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    gate(m, t);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::GONE);
    view_tail(m, t, Some(L::MARGINS), L::GONE)
}

/// End: hits (shakes for `$0A` frames), tent blown up with him inside, death
/// and out of view. Original: `Camper_HitCheck_062ee0`.
pub fn hit_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    gate(m, t);
    fort::hit_sound(m, t, L::HIT_SOUNDS);
    let go = fort::hit_side(m, t).is_some();
    if taken(m, go, 28) {
        let f = m.read_u8(t + L::FLAGS13);
        m.write_u8(t + L::FLAGS13, f & !L::HIT);
        m.write_u8(t + L::SHAKE, L::SHAKE_FRAMES);
    }
    let s = m.read_u8(t + L::SHAKE).wrapping_sub(1);
    m.spend(28 + 16 + 16);
    taken(m, (s as i8) <= 0, 12);
    m.write_u8(t + L::SHAKE, if (s as i8) <= 0 { 0 } else { s });
    let go = m.read_u8(t + L::SHAKE) != 0;
    if taken(m, go, 82) {
        let k = m.read_u8(t + L::SHAKE_STEP).wrapping_add(1);
        m.write_u8(t + L::SHAKE_STEP, k);
        let dy = m.read_u16(L::SHAKE_DY + u32::from(k & 3) * 2);
        add16(m, t + L::Y, dy);
    }
    let inside = m.read_u8(t + L::IN_TENT) != 0;
    if taken(m, inside, 32) {
        let go = parent_dead(m, t);
        when(m, t, go, L::COLLAPSE);
    }
    m.spend(16);
    let go = fort::dead(m, t);
    when(m, t, go, L::DIE);
    view_tail(m, t, Some(L::MARGINS), L::GONE)
}

/// Removed with its children. Original: `Jsr5B6ThenJmpScheduler_062f8c` (and
/// the copy at `$062F9A`).
pub fn gone(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

// --- Grenade and effects (`$062FA8`…`$06315A`) --------------------------

/// Bursts: effect attributes, no box, explosion. Original:
/// `Camper_Explode_062fa8`.
pub fn explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    fx_attr(m, t, L::FX_ATTR, L::EXPLODE_BITS);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    Flow::Goto(L::EXPLOSION)
}

/// Grenade: flies with the table for its direction and bursts on the ground or
/// on hitting something. Original: `Camper_Grenade_062fcc`.
pub fn grenade(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    let f = m.read_u8(t + L::FLAGS_6B);
    m.write_u8(t + L::FLAGS_6B, f | L::BIT6B_4);
    anim::alloc_entry(m, t, L::GRENADE_GFX);
    m.write_u16(t + L::ATTR, L::GRENADE_PRIO);
    throw_speed(m, t);
    enter(m, t, L::S_GRENADE, L::GRENADE_LOOP);
    grenade_loop(m)
}

/// Original: `Camper_Grenade_062fcc+$2C`.
pub fn grenade_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let at = regs_at(m);
    let go = motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
    when(m, t, go, L::GRENADE_LAND);
    m.spend(64);
    anim::step(m, t);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    let go = m.read_u8(t + L::FLAGS13) & L::BIT13_1 != 0;
    when(m, t, go, L::EXPLODE);
    view_tail(m, t, Some(L::GRENADE_MARGINS), L::FX_GONE)
}

/// Sounds and bursts. Original: `Camper_Music_063048`.
pub fn grenade_land(m: &mut impl Machine) -> Flow {
    m.spend(30);
    sound::play(m, L::SND_GRENADE);
    explode(m)
}

/// Throw speeds: table by difficulty and row by direction (`+$7C`); X reversed
/// when facing left. Original: `Camper_RngHP_063342`.
pub fn throw_speed(m: &mut impl Memory, t: u32) {
    m.spend(238 + 16);
    let k = u32::from(by_difficulty(m, t, L::T_THROW) & 3);
    let table = m.read_u32(L::THROW_TABLES + k * 4);
    m.write_u32(t + L::THROW_TABLE, table);
    let row = u32::from(m.read_u16(t + L::DIR) & 3) * 6;
    let table = m.read_u32(t + L::THROW_TABLE);
    for (i, f) in [L::VEL_X, L::ACC_Y, L::VEL_Y].into_iter().enumerate() {
        let v = m.read_u16(table + row + i as u32 * 2);
        m.write_u16(t + f, v);
    }
    let go = m.read_u8(t + L::FACING) & 1 != 0;
    if taken(m, go, 12) {
        let v = m.read_u16(t + L::VEL_X);
        m.write_u16(t + L::VEL_X, v.wrapping_neg());
    }
}

/// Muzzle flash. Original: `Camper_Burst_063056`.
pub fn burst(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(152);
    fx_attr(m, t, L::FX_ATTR, 0);
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::FACING, f ^ 1);
    anim::alloc_entry(m, t, L::BURST_GFX);
    enter(m, t, L::S_BURST, L::BURST_LOOP);
    fx_loop(m)
}

/// Effect that goes when its script ends or it leaves the view. Original:
/// `Camper_Burst_063056+$38` (and the identical loops of the other effects).
pub fn fx_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::FX_GONE);
    view_tail(m, t, None, L::FX_GONE)
}

/// Spark; drops an item at the end. Original: `Camper_Spark_0630bc`.
pub fn spark(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::alloc_entry(m, t, L::SPARK_GFX);
    enter(m, t, L::S_SPARK, L::SPARK_LOOP);
    spark_loop(m)
}

/// Original: `Camper_Spark_0630bc+$1C`.
pub fn spark_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::DROP_ITEM);
    view_tail(m, t, None, L::FX_GONE)
}

/// Creates a task marked with a handler from the table and leaves. The index
/// comes from `d1`, which the RNG does not touch: it is the caller's (the
/// random number is asked for and not used). Original:
/// `Camper_DropItem_063106`.
pub fn drop_item(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(212);
    let d1 = m.regs().d[1] as u16;
    rng::next(m);
    let k = u32::from((d1 & 3) << 2);
    let c = tasks::spawn_marked(m, L::FX_GONE);
    anim::copy_sprite_pos(m, t, c);
    let h = m.read_u32(L::DROP_HANDLERS + k);
    m.write_u32(c + T::HANDLER, h);
    set_handler(m, t, L::FX_GONE);
    Flow::Return
}

/// Turns into a soldier. Original: `$06313C`.
pub fn to_soldier_random(m: &mut impl Machine) -> Flow {
    m.spend(8);
    Flow::Goto(L::SOLDIER_RANDOM)
}

/// Body graphics, then turns into a soldier. Original:
/// `Camper_ToSoldier_063142`.
pub fn to_soldier(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    human_death::body_gfx(m, t);
    Flow::Goto(L::SOLDIER)
}

/// Like [`to_soldier`], the fleeing one. Original:
/// `Camper_ToSoldierFlee_06314e`.
pub fn to_soldier_flee(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    human_death::body_gfx(m, t);
    Flow::Goto(L::SOLDIER_FLEE)
}

/// Flare-up. Original: `Camper_Fire2_06315a`.
pub fn fire2(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(188);
    fx_attr(m, t, L::FX_ATTR, L::EXPLODE_BITS);
    fx_attr(m, t, L::FIRE2_ATTR, L::EXPLODE_BITS);
    anim::start(m, t, L::S_FIRE2);
    anim::alloc_entry(m, t, L::FIRE2_GFX);
    set_handler(m, t, L::FIRE2_LOOP);
    fx_loop(m)
}

// --- Tent remains (`$0631D0`…`$063334`) ---------------------------------

/// Original: `Tent_Debris_0631d0`.
pub fn debris(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    m.write_u16(t + L::ATTR, L::DEBRIS_PRIO);
    anim::alloc_entry(m, t, L::GFX);
    manual_icons::stop_motion(m, t);
    enter(m, t, L::S_DEBRIS, L::DEBRIS_LOOP);
    fx_loop(m)
}

/// Smoke that is thrown out. Original: `Tent_SmokeA_063226`.
pub fn smoke_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96 + 20);
    fx_attr(m, t, L::FIRE2_ATTR, 0);
    anim::alloc_entry(m, t, L::SMOKE_A_GFX);
    let (r, _) = rng::next(m);
    let cost = if branch(m, r & 1 == 0) { 36 } else { 46 };
    m.spend(cost);
    anim::start(m, t, L::S_SMOKE_A[usize::from(r & 1)]);
    m.write_u16(t + L::SPEED, L::SMOKE_SPEED);
    Flow::Goto(L::SCATTER)
}

/// Other thrown smoke (two graphics at random). Original: `Tent_SmokeB_06327c`.
pub fn smoke_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76 + 24);
    fx_attr(m, t, L::FIRE2_ATTR, 0);
    let (r, _) = rng::next(m);
    let (s, g) = L::SMOKE_B[usize::from(r & 1)];
    let cost = if branch(m, r & 1 == 0) { 40 } else { 50 };
    m.spend(cost);
    anim::start(m, t, s);
    anim::alloc_entry(m, t, g);
    Flow::Goto(L::SCATTER)
}

/// Original: `Tent_Spark_0632d0`.
pub fn tent_spark(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::alloc_entry(m, t, L::TENT_SPARK_GFX);
    enter(m, t, L::S_TENT_SPARK, L::TENT_SPARK_LOOP);
    fx_loop(m)
}

/// Original: `Tent_SparkB_06331a`.
pub fn tent_spark_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::alloc_entry(m, t, L::TENT_SPARK_GFX);
    anim::start(m, t, L::S_TENT_SPARK_B);
    Flow::Goto(L::SMOKE_REPOSITION)
}

// --- Auxiliares (`$063336`…`$063600`) -----------------------------------

/// Tells the tent there is an active camper (it sends no other). Original:
/// `Camper_ScrollGate_063336`.
pub fn gate(m: &mut impl Memory, t: u32) {
    m.spend(44);
    let p = parent(m, t);
    m.write_u8(p + L::GATE, 1);
}

/// The next sector limit: `addq`, `cmpi` and `bgt`.
fn later(m: &mut impl Memory, beyond: bool) -> bool {
    m.spend(12);
    branch(m, beyond)
}

/// Sector of the nearest player relative to where he looks (0 = far ahead … 3 =
/// far behind); `None` if there is no player. Original:
/// `Camper_PlayerSide_063396` (C = no player).
pub fn player_side(m: &mut impl Memory, t: u32) -> Option<u16> {
    m.spend(16);
    let near = pickup::nearest_player_x(m, t);
    m.spend(36);
    branch(m, near.is_none());
    let p = near?;
    m.spend(40 + 12);
    let mut d = m.read_u16(t + L::X).wrapping_sub(m.read_u16(p + L::X)) as i16;
    let left = m.read_u8(t + L::FACING) & 1 != 0;
    if taken(m, left, 4) {
        d = d.wrapping_neg();
    }
    Some(if branch(m, d > L::SIDE_DX) {
        0
    } else if later(m, d > 0) {
        1
    } else if later(m, d > -L::SIDE_DX) {
        2
    } else {
        m.spend(4);
        3
    })
}

/// Counts the aiming delay; while any is left, `+$44` = 1. Original:
/// `Camper_SetFacing_0633e0`.
pub fn aim_timer(m: &mut impl Memory, t: u32) {
    m.spend(28 + 16);
    let n = m.read_u16(t + L::WAIT).wrapping_sub(1);
    m.write_u16(t + L::WAIT, n);
    if taken(m, (n as i16) > 0, 12) {
        m.write_u8(t + L::BYTE_44, 1);
    }
}

/// `dx` reversed when facing left. Original: `Camper_Offset_0633f6` (C = it was
/// reversed).
pub fn mirror(m: &mut impl Memory, t: u32, dx: u16) -> (u16, bool) {
    m.spend(16);
    let left = m.read_u8(t + L::FACING) & 1 != 0;
    if taken(m, left, 40) {
        (dx.wrapping_neg(), true)
    } else {
        m.spend(36);
        (dx, false)
    }
}

/// Outside the screen band in X? Original: `Camper_Timer_06340e` (C).
pub fn off_screen(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16 + 36);
    let x = m.read_u16(t + L::X) as i16;
    if branch(m, x < L::SCREEN_X.0) {
        return true;
    }
    m.spend(16);
    branch(m, x > L::SCREEN_X.1)
}

/// Two tent sparks, one on each side (the second one mirrored). Original:
/// `Camper_SpawnPair_06342e`.
pub fn spark_pair(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(240);
    let mut c = 0;
    for (i, dx) in L::PAIR_DX.into_iter().enumerate() {
        c = child(m, t, L::TENT_SPARK);
        let (dx, _) = mirror(m, t, dx);
        add16(m, c + L::X, dx);
        add16(m, c + L::Y, L::PAIR_DY);
        if i == 0 {
            add16(m, c + L::ATTR, 1);
        } else {
            let f = m.read_u8(c + L::FACING);
            m.write_u8(c + L::FACING, f ^ 1);
            add16(m, c + L::ATTR, 0xFFFF);
        }
    }
    c
}

/// Throws: flash and grenade from the point for his direction, and the debris.
/// Original: `Camper_SpawnGroup_06347e`.
pub fn throw_group(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(410);
    sound::play(m, L::SND_THROW);
    let k = u32::from(m.read_u16(t + L::DIR) & 3) * 4;
    let dx = m.read_u16(L::THROW_OFFSETS + k);
    let (dx, _) = mirror(m, t, dx);
    let dy = m.read_u16(L::THROW_OFFSETS + k + 2);
    for h in [L::BURST, L::GRENADE] {
        let c = child(m, t, h);
        add16(m, c + L::X, dx);
        add16(m, c + L::Y, dy);
        let d = m.read_u16(t + L::DIR);
        m.write_u16(c + L::DIR, d);
    }
    debris_pair(m, t)
}

/// Two pieces of the tent. Original: `Camper_SpawnPairB_0634f6`.
pub fn debris_pair(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(144);
    let mut c = 0;
    for dx in L::DEBRIS_DX {
        c = child(m, t, L::DEBRIS);
        add16(m, c + L::X, dx);
    }
    c
}

/// Flare and a column of 17 puffs of smoke. Original:
/// `Camper_SpawnPairC_063524`.
pub fn fire_column(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(52);
    child(m, t, L::FIRE2);
    smoke_column(m, t, L::SMOKE_A)
}

/// Explosion and a column of 17 puffs of smoke. Original:
/// `Camper_SpawnPairD_06355c`.
pub fn blast_column(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(76);
    sound::play(m, L::SND_BLAST);
    child(m, t, L::BLAST);
    smoke_column(m, t, L::SMOKE_B_TASK)
}

fn smoke_column(m: &mut impl Memory, t: u32, h: u32) -> u32 {
    m.spend(16);
    let mut c = 0;
    for i in 1..=L::SMOKE_COUNT {
        m.spend(108);
        branch(m, i < L::SMOKE_COUNT);
        c = child(m, t, h);
        add16(m, c + L::Y, L::SMOKE_DY);
    }
    c
}

/// While any are left, a spark ahead (mirrored). Original:
/// `Camper_SpawnChild_0635a0`.
pub fn spark_child(m: &mut impl Memory, t: u32) -> Option<u32> {
    m.spend(28 + 16);
    let n = m.read_u8(t + L::SPARKS).wrapping_sub(1);
    m.write_u8(t + L::SPARKS, n);
    if branch(m, (n as i8) < 0) {
        return None;
    }
    m.spend(112);
    let c = child(m, t, L::SPARK);
    let (dx, _) = mirror(m, t, L::SPARK_DX);
    add16(m, c + L::X, dx);
    add16(m, c + L::Y, L::SPARK_DY);
    let f = m.read_u8(c + L::FACING);
    m.write_u8(c + L::FACING, f ^ 1);
    Some(c)
}

/// Melee hit: one pass of his attack list, then redraws. Original:
/// `Camper_Attack_0635d8`.
pub fn attack(m: &mut impl Memory, t: u32) {
    m.spend(116);
    m.write_u32(t + L::ATTACKS, L::ATTACK_LIST);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    m.write_u32(t + L::ATTACKS, L::NO_ATTACKS);
    scroll::blit_cells(m, t, L::ATTACK_CELLS);
}

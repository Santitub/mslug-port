//! Paratroopers: a launcher that, until the camera passes its threshold, drops
//! parachuting soldiers at a rate by difficulty. Each soldier comes down, lands
//! and strolls to one side or the other (or approaches the player); after some
//! strolls, or when the launcher ends, leaves. Dies when hit. Their animation
//! scripts release the parachute and, on dying, smoke and shrapnel that
//! explodes on touching something.
//!
//! The launcher waits until no soldier is left alive (each adds 1 to its
//! `ALIVE` per frame) before being removed.
//! Original: `asm/enemies/soldiers/barrel_paratrooper_shield_tank_066000.s`
//! (`Paratrooper_Spawner_Tmpl5E_0666ae`, `Paratrooper_Spawner_Done_0667a4`,
//! `Paratrooper_Init_0667c4`, `Paratrooper_Land_066860`,
//! `Paratrooper_PickWalk_066896`, `Paratrooper_WalkA_0668d4`,
//! `Paratrooper_WalkB_06695a`, `Paratrooper_Leave_0669c0`,
//! `Paratrooper_Die_0669ea`, `Paratrooper_FragExplode_066a9c`,
//! `Paratrooper_Frag_066ab8`, `Paratrooper_Smoke_066b6c`,
//! `Paratrooper_Approach_066bca`, `Paratrooper_TimerInBounds_066c12`,
//! `Paratrooper_SpawnPairA_066c40`, `Paratrooper_SpawnPairB_066c80`,
//! `Paratrooper_SpawnChute_066cc0`).

use super::{anim, explosion, hits, items, manual_icons, motion, pickup, platforms, score, soldier, sound, tasks, trig, video};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{paratrooper as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

fn x(m: &mut impl Memory, t: u32) -> i16 {
    m.read_u16(t + L::X) as i16
}

fn add_x(m: &mut impl Memory, t: u32, d: u16) {
    let v = m.read_u16(t + L::X);
    m.write_u16(t + L::X, v.wrapping_add(d));
}

/// Drawing attribute `a` with plane `PLANE` in bits 2–4.
fn set_attr(m: &mut impl Memory, t: u32, a: u16) {
    anim::set_attr(m, t, a);
    let w = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (w & L::ATTR_MASK) | L::PLANE);
}

fn scene_step(m: &mut impl Machine, t: u32) -> bool {
    platforms::move_with_scene(m, t);
    anim::step(m, t)
}

// --- launcher -----------------------------------------------------------

/// Normal launcher (`chase` = 0) or one that drops the soldiers on a random
/// player (`chase` = 1). `COUNT` and `PATIENCE` at 0 become `$FF` (no limit).
/// Original: `Paratrooper_Spawner_Tmpl5E_0666ae` (`+$00` y `+$08`).
pub fn spawner(m: &mut impl Machine, chase: u8) -> Flow {
    let t = m.task_register();
    m.spend(if chase == 0 { 22 } else { 12 } + 100);
    m.write_u8(t + L::CHASE, chase);
    for f in [L::COUNT, L::PATIENCE] {
        m.spend(12);
        let zero = m.read_u8(t + f) == 0;
        if taken(m, zero, 12) {
            m.write_u8(t + f, L::UNLIMITED);
        }
    }
    let at = u16::from(m.read_u8(t + L::SCROLL_PARAM)) << 5;
    m.write_u16(t + L::SCROLL_LIMIT, at);
    m.write_u8(t + L::ALIVE, 0);
    m.write_u8(t + L::DONE, 0);
    set_handler(m, t, L::SPAWNER_LOOP);
    spawner_loop(m)
}

/// Past the camera threshold, or without soldiers left to drop, ends. If no
/// soldier is left alive, counts the rate and drops one (inheriting `CHASE`,
/// `APPROACH`, `PATIENCE` and `DELAY`). Also ends on reaching the left edge or
/// leaving the view. Original: `Paratrooper_Spawner_Tmpl5E_0666ae+$46`.
pub fn spawner_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    platforms::move_with_scene(m, t);
    let past = (m.read_u16(t + L::SCROLL_LIMIT) as i16) < m.read_u16(L::SCROLL) as i16;
    if branch(m, past) {
        m.spend(44);
        set_handler(m, t, L::SPAWNER_DONE);
        return Flow::Return;
    }
    m.spend(12);
    let none = m.read_u8(t + L::ALIVE) == 0;
    if taken(m, none, 12) {
        let count = m.read_u8(t + L::COUNT);
        if branch(m, count == 0) {
            m.spend(44);
            set_handler(m, t, L::SPAWNER_DONE);
            return Flow::Return;
        }
        let left = m.read_u16(t + L::TIMER).wrapping_sub(1);
        m.write_u16(t + L::TIMER, left);
        m.spend(28);
        if taken(m, left as i16 <= 0, 192) {
            let v = soldier::by_difficulty(m, t, L::CADENCE);
            m.write_u16(t + L::TIMER, v);
            let c = tasks::spawn(m, L::INIT, t);
            anim::copy_sprite_pos(m, t, c);
            for f in [L::CHASE, L::APPROACH, L::PATIENCE, L::DELAY] {
                let v = m.read_u8(t + f);
                m.write_u8(c + f, v);
            }
            if taken(m, count != L::UNLIMITED, 12) {
                m.write_u8(t + L::COUNT, count - 1);
            }
        }
    }
    m.write_u8(t + L::ALIVE, 0);
    m.spend(28 + 36 + 16);
    let edge = x(m, t) <= L::LEFT_EDGE;
    when(m, t, edge, L::SPAWNER_DONE);
    let out = items::out_of_view(m, t, Some(L::VIEW_BOX));
    when(m, t, out, L::SPAWNER_DONE);
    Flow::Return
}

/// Tells the soldiers (`DONE`) and waits until none is left. Original:
/// `Paratrooper_Spawner_Done_0667a4`.
pub fn spawner_done(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u8(t + L::DONE, 1);
    set_handler(m, t, L::SPAWNER_DONE_LOOP);
    spawner_done_loop(m)
}

/// Original: `Paratrooper_Spawner_Done_0667a4+$0C`.
pub fn spawner_done_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12 + 28);
    let go = m.read_u8(t + L::ALIVE) == 0;
    when(m, t, go, L::FINISH);
    m.write_u8(t + L::ALIVE, 0);
    Flow::Return
}

// --- soldier ------------------------------------------------------------

/// End of every state: tells the launcher it is still alive and, past the left
/// edge, is removed on the next frame. Original: `Paratrooper_Die_0669ea+$82`.
fn alive_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(44 + 16);
    let o = owner(m, t);
    let n = m.read_u8(o + L::ALIVE);
    m.write_u8(o + L::ALIVE, n.wrapping_add(1));
    let go = x(m, t) <= 0;
    when(m, t, go, L::FINISH);
    Flow::Return
}

/// End with a hit: if hit, dies. Original: `Paratrooper_Die_0669ea+$72`.
fn hit_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16);
    let go = super::fort::hit_side(m, t).is_some();
    when(m, t, go, L::DIE);
    alive_tail(m, t)
}

/// End on the ground: if the launcher has ended or patience has run out,
/// leaves. Original: `Paratrooper_Die_0669ea+$52`.
fn ground_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(28 + 12);
    let o = owner(m, t);
    let go = m.read_u8(o + L::DONE) != 0;
    when(m, t, go, L::LEAVE);
    let go = m.read_u8(t + L::PATIENCE) == 0;
    when(m, t, go, L::LEAVE);
    hit_tail(m, t)
}

/// Comes down with the parachute; with `CHASE`, over a random player if between
/// `MIN_X` and `MAX_X` (otherwise, in the centre). Original:
/// `Paratrooper_Init_0667c4`.
pub fn init(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    anim::alloc_entry(m, t, L::GFX);
    manual_icons::stop_motion(m, t);
    set_attr(m, t, L::ATTR_BODY);
    let mut delay = u16::from(m.read_u8(t + L::DELAY));
    if taken(m, delay == 0, 36) {
        delay = soldier::by_difficulty(m, t, L::IDLE_TIME);
    }
    m.write_u16(t + L::TIMER, delay);
    m.spend(24 + 60);
    let chase = m.read_u8(t + L::CHASE) != 0;
    if taken(m, chase, 28) {
        m.write_u16(t + L::X, L::CENTER_X);
        let (k, e) = tasks::pick_random_alive(m);
        if taken(m, k != 0, 20) {
            let px = x(m, e);
            if taken(m, px >= L::MIN_X, 8) && taken(m, px <= L::MAX_X, 12) {
                m.write_u16(t + L::X, px as u16);
            }
        }
    }
    anim::start(m, t, L::S_DESCEND);
    set_handler(m, t, L::DESCEND);
    descend(m)
}

/// Original: `Paratrooper_Init_0667c4+$82`.
pub fn descend(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 10);
    let go = scene_step(m, t);
    when(m, t, go, L::LAND);
    alive_tail(m, t)
}

/// Has `TIMER` run out while between `MIN_X` and `MAX_X`? (it always counts
/// down). Original: `Paratrooper_TimerInBounds_066c12` (C = yes).
pub fn timer_in_bounds(m: &mut impl Memory, t: u32) -> bool {
    m.spend(28 + 36);
    let left = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, left);
    let x = x(m, t);
    taken(m, x >= L::MIN_X, 16) && taken(m, x <= L::MAX_X, 16) && taken(m, left as i16 <= 0, 0)
}

/// On the ground, still until `TIMER` runs out. Original:
/// `Paratrooper_Land_066860`.
pub fn land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u32(t + L::HITBOX, L::HITBOX_BODY);
    anim::start(m, t, L::S_STAND);
    set_handler(m, t, L::LAND_LOOP);
    land_loop(m)
}

/// Original: `Paratrooper_Land_066860+$18`.
pub fn land_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 10);
    scene_step(m, t);
    let go = timer_in_bounds(m, t);
    when(m, t, go, L::PICK_WALK);
    ground_tail(m, t)
}

/// Must they go straight on? Yes if the nearest player is within `NEAR` in X or
/// if, 24 px further back, no player is left ahead. Original:
/// `Paratrooper_Approach_066bca` (C = yes; the original does not check whether
/// there is a player and uses 2P's entity).
pub fn approach(m: &mut impl Memory, t: u32) -> bool {
    m.spend(48 + 8);
    let p = pickup::nearest_player_x(m, t).unwrap_or(crate::layout::PLAYER_ENTITY[1]);
    let d = m.read_u16(p + L::X).wrapping_sub(m.read_u16(t + L::X)) as i16;
    let d = if taken(m, d <= 0, 4) { d.wrapping_neg() } else { d };
    if branch(m, d < L::NEAR) {
        m.spend(36);
        return true;
    }
    add_x(m, t, L::BACK_DX.wrapping_neg());
    m.spend(32);
    let r = !pickup::any_player_ahead_timed(m, t);
    let cost = if branch(m, !r) { 52 } else { 16 + 36 };
    m.spend(cost);
    add_x(m, t, L::BACK_DX);
    r
}

/// Spends patience and picks a stroll: B if approaching the player and not
/// having to go straight on, otherwise A; with a random number of steps and
/// duration by difficulty. Original: `Paratrooper_PickWalk_066896`.
pub fn pick_walk(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let p = m.read_u8(t + L::PATIENCE);
    if taken(m, p != L::UNLIMITED, 12) {
        m.write_u8(t + L::PATIENCE, p.wrapping_sub(1));
    }
    m.spend(12 + 96);
    let near = m.read_u8(t + L::APPROACH) != 0;
    let b = taken(m, near, 16) && {
        let ahead = approach(m, t);
        branch(m, !ahead)
    };
    let n = soldier::by_difficulty(m, t, L::WALK_COUNT);
    m.write_u16(t + L::WALKS, n);
    let d = soldier::by_difficulty(m, t, L::WALK_TIME);
    m.write_u16(t + L::WALK_LEN, d);
    if b { walk_b(m) } else { walk_a(m) }
}

/// Step of a stroll: when the script ends goes back to the still pose; when the
/// duration runs out, another identical step (`again`) and, without steps left,
/// back to standing with a new wait.
fn walk_loop(m: &mut impl Machine, again: u32) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16 + 10);
    let done = scene_step(m, t);
    if taken(m, done, 32) {
        anim::start(m, t, L::S_STAND);
    }
    let over = timer_in_bounds(m, t);
    if taken(m, over, 56) {
        set_handler(m, t, again);
        let n = m.read_u16(t + L::WALKS).wrapping_sub(1);
        m.write_u16(t + L::WALKS, n);
        if taken(m, n as i16 <= 0, 76) {
            set_handler(m, t, L::LAND);
            let v = soldier::by_difficulty(m, t, L::IDLE_TIME);
            m.write_u16(t + L::TIMER, v);
        }
    }
    ground_tail(m, t)
}

/// Original: `Paratrooper_WalkA_0668d4`.
pub fn walk_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    let d = m.read_u16(t + L::WALK_LEN);
    m.write_u16(t + L::TIMER, d);
    anim::start(m, t, L::S_WALK_A);
    set_handler(m, t, L::WALK_A_LOOP);
    walk_a_loop(m)
}

/// Original: `Paratrooper_WalkA_0668d4+$16`.
pub fn walk_a_loop(m: &mut impl Machine) -> Flow {
    walk_loop(m, L::WALK_A)
}

/// Original: `Paratrooper_WalkB_06695a`.
pub fn walk_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    let d = m.read_u16(t + L::WALK_LEN);
    m.write_u16(t + L::TIMER, d);
    anim::start(m, t, L::S_WALK_B);
    set_handler(m, t, L::WALK_B_LOOP);
    walk_b_loop(m)
}

/// Original: `Paratrooper_WalkB_06695a+$16`.
pub fn walk_b_loop(m: &mut impl Machine) -> Flow {
    walk_loop(m, L::WALK_B)
}

/// Leaves; when the script ends, removed. Original: `Paratrooper_Leave_0669c0`.
pub fn leave(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    anim::start(m, t, L::S_LEAVE);
    set_handler(m, t, L::LEAVE_LOOP);
    leave_loop(m)
}

/// Original: `Paratrooper_Leave_0669c0+$10`.
pub fn leave_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 10);
    let go = scene_step(m, t);
    when(m, t, go, L::FINISH);
    hit_tail(m, t)
}

/// Dies: releases the graphics, takes the death ones (with or without blood),
/// screams and, when the script ends, removed. Original:
/// `Paratrooper_Die_0669ea`.
pub fn die(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36 + 96);
    video::release_task_entries(m, t);
    let clean = m.read_u8(L::BLOOD) == 0;
    let gfx = if taken(m, clean, 4) { L::GFX_NO_BLOOD } else { L::GFX };
    anim::alloc_entry(m, t, gfx);
    sound::play(m, L::SND_DIE);
    anim::start(m, t, L::S_DIE);
    set_handler(m, t, L::DIE_LOOP);
    die_loop(m)
}

/// Original: `Paratrooper_Die_0669ea+$38`.
pub fn die_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 10);
    let go = scene_step(m, t);
    when(m, t, go, L::FINISH);
    alive_tail(m, t)
}

// --- parts of the scripts ----------------------------------------------

/// Smoke and shrapnel from `(dx, dy)` with the shrapnel at angle `angle`.
fn spawn_pair(m: &mut impl Memory, t: u32, (dx, dy): (u16, u16), angle: u8) -> u32 {
    m.spend(188);
    let mut c = 0;
    for h in [L::SMOKE, L::FRAG] {
        c = tasks::spawn(m, h, t);
        anim::copy_sprite_pos(m, t, c);
        add_x(m, c, dx);
        let y = m.read_u16(c + L::Y);
        m.write_u16(c + L::Y, y.wrapping_add(dy));
    }
    m.write_u8(c + L::ANGLE, angle);
    c
}

/// Returns the shrapnel. Original: `Paratrooper_SpawnPairA_066c40`.
pub fn spawn_pair_a(m: &mut impl Memory, t: u32) -> u32 {
    spawn_pair(m, t, L::PAIR_A_AT, L::PAIR_A_ANGLE)
}

/// Returns the shrapnel. Original: `Paratrooper_SpawnPairB_066c80`.
pub fn spawn_pair_b(m: &mut impl Memory, t: u32) -> u32 {
    spawn_pair(m, t, L::PAIR_B_AT, L::PAIR_B_ANGLE)
}

/// Loose parachute, one plane behind; returned. Original:
/// `Paratrooper_SpawnChute_066cc0`.
pub fn spawn_chute(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(80);
    let c = tasks::spawn(m, L::CHUTE, t);
    anim::copy_sprite_pos(m, t, c);
    let p = m.read_u16(c + L::ATTR);
    m.write_u16(c + L::ATTR, p.wrapping_sub(1));
    c
}

/// Shrapnel: leaves at its angle with speed by difficulty and explodes on
/// touching something or falling below `FRAG_FLOOR`. Original:
/// `Paratrooper_Frag_066ab8`.
pub fn frag(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(200);
    let v = soldier::by_difficulty(m, t, L::FRAG_SPEED);
    let angle = u16::from(m.read_u8(t + L::ANGLE));
    let (vx, vy) = trig::polar(m, angle, v as i16);
    m.write_u16(t + L::VEL_X, vx as u16);
    m.write_u16(t + L::VEL_Y, vy as u16);
    set_attr(m, t, L::ATTR_FRAG);
    anim::alloc_entry(m, t, L::GFX_FRAG);
    anim::start(m, t, L::S_FRAG);
    set_handler(m, t, L::FRAG_LOOP);
    // The original reaches the loop with `d3` = angle × 2.
    let d4 = m.regs().d[4] as u16;
    frag_step(m, t, (angle * 2, d4))
}

/// Original: `Paratrooper_Frag_066ab8+$6A`.
pub fn frag_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let r = m.regs();
    frag_step(m, t, (r.d[3] as u16, r.d[4] as u16))
}

fn frag_step(m: &mut impl Machine, t: u32, at: (u16, u16)) -> Flow {
    m.spend(64 + 16 + 20 + 16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    anim::step(m, t);
    let d1 = m.regs().d[1] as u8;
    hits::run_attack_list_d1(m, t, d1);
    let go = m.read_u8(t + L::FLAGS2) & L::CONTACT != 0;
    when(m, t, go, L::FRAG_EXPLODE);
    let go = m.read_u16(t + L::Y) as i16 >= L::FRAG_FLOOR;
    when(m, t, go, L::FRAG_EXPLODE);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::FREE);
    Flow::Return
}

/// The shrapnel turns into an explosion. Original:
/// `Paratrooper_FragExplode_066a9c`.
pub fn frag_explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    set_attr(m, t, L::ATTR_SMOKE);
    explosion::start(m, L::FRAG_BLAST)
}

/// Death smoke. Original: `Paratrooper_Smoke_066b6c`.
pub fn smoke(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(132);
    set_attr(m, t, L::ATTR_SMOKE);
    anim::alloc_entry(m, t, L::GFX_SMOKE);
    anim::start(m, t, L::S_SMOKE);
    set_handler(m, t, L::SMOKE_LOOP);
    smoke_loop(m)
}

/// Original: `Paratrooper_Smoke_066b6c+$30`.
pub fn smoke_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let go = scene_step(m, t);
    when(m, t, go, L::FREE);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::FREE);
    m.spend(20 + 16);
    Flow::Return
}

/// Original: `$066A86` (`jmp $518`).
pub fn finish(m: &mut impl Machine) -> Flow {
    m.spend(8);
    tasks::finish(m)
}

/// Original: `Jsr5B6ThenJmpScheduler_066a8e`.
pub fn free(m: &mut impl Machine) -> Flow {
    score::free(m)
}

//! Gunners that can be captured and the soldier who grabs a ring.
//!
//! - Gunner: fixed cannon with a ring. If a player grabs it, its figure changes
//!   to that player's and it fires bursts of shells.
//! - Gunner2: turning cannon. Captured, it aims with the player's stick (or on
//!   its own, at the nearest player) and fires shells.
//! - Walker: soldier who patrols and hangs from the first ring in reach.
//!
//! Original: `Gunner_*` (`$059BEE`–`$059E32`), `Gunner2_*`
//! (`$05A1B6`–`$05A690`) and `Walker_*` (`$05A72E`–`$05A802`) in
//! `asm/mission/result_ending_gunner_walker_05934e.s`.

use super::{anim, collision, fort, go_arrow, hits, items, motion, pickup, platforms, player_air, player_ground, slug, soldier, sound, tasks, trig, turret, video};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{gunner as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Step with collision ignoring the result (`$027CEE`), with the incoming
/// `d3`/`d4`.
fn probe_move(m: &mut impl Machine, t: u32) {
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
}

/// Owner of ring `id` offered at (`x`, `y`). If nobody had it, the original
/// leaves in `d4` what the animation left: byte `+$32`.
fn ring_owner(m: &mut impl Memory, t: u32, x: u16, y: u16, id: u8) -> u8 {
    match player_air::register_ring(m, t, x, y, id) {
        Some(o) => o,
        None => m.read_u8(t + L::SCALE),
    }
}

/// Sprite of the figure by who captures it (1P, 2P or other). Original:
/// `Turret8_SndByState_08f69c`.
pub fn rider_gfx(m: &mut impl Memory, owner: u8) -> u16 {
    m.spend(8);
    if !branch(m, owner == 0) {
        m.spend(8);
        taken(m, owner != 1, 4);
    }
    m.spend(16);
    match owner {
        0 => L::RIDER_GFX[0],
        1 => L::RIDER_GFX[1],
        _ => L::RIDER_GFX[2],
    }
}

/// Out of view (box `bbox`) is removed with its children. Original:
/// `Gunner_ProbeOrDie_059c10` / `Gunner2_ProbeOrDie_05a23e`.
fn probe_or_die(m: &mut impl Machine, t: u32, bbox: u32) -> Flow {
    let mut r = m.regs();
    r.a[0] = bbox;
    m.set_regs(r);
    m.spend(if bbox == L::G_BOX { 36 } else { 32 });
    if items::out_of_view(m, t, Some(bbox)) {
        m.spend(8 + 24);
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(10 + 16);
    Flow::Return
}

// ---------------------------------------------------------------- Gunner

/// Original: `Gunner_Boot_059c2e` (with `Gunner_InitShadeRingId_059bee`).
pub fn boot(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96 + 94);
    anim::set_attr(m, t, L::ATTR);
    let a = m.read_u16(t + L::ATTR_FIELD);
    m.write_u16(t + L::ATTR_FIELD, (a & L::ATTR_KEEP) | L::G_PRIORITY);
    let id = player_air::new_ring_id(m);
    m.write_u8(t + L::G_RING, id);
    let c = tasks::spawn(m, L::G_CHILD, t);
    let mut r = m.regs();
    r.d[0] = (r.d[0] & !0xFF) | u32::from(id);
    r.a[0] = c;
    m.set_regs(r);
    set_handler(m, t, L::G_SEARCH);
    Flow::Return
}

/// Waits for someone to grab the ring. Original: `Gunner_Search_059c42`.
pub fn search(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::G_A_IDLE);
    set_handler(m, t, L::G_SEARCH_LOOP);
    search_loop(m)
}

/// Original: `Gunner_Search_059c42+$12`.
pub fn search_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let x = m.read_u16(t + L::X);
    if taken(m, x as i16 > L::MIN_X, 44) {
        let (y, id) = (m.read_u16(t + L::Y), m.read_u8(t + L::G_RING));
        let o = ring_owner(m, t, x, y, id);
        if taken(m, (o as i8) >= 0, 94) {
            video::release_task_entries(m, t);
            let gfx = rider_gfx(m, o);
            anim::alloc_entry(m, t, gfx);
            set_handler(m, t, L::G_FIRE);
        }
    }
    m.spend(10);
    probe_or_die(m, t, L::G_BOX)
}

/// Burst of three. Original: `Gunner_Fire_059ca0`.
pub fn fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    anim::start(m, t, L::G_A_FIRE);
    m.write_u8(t + L::G_COUNT, L::G_BURST);
    set_handler(m, t, L::G_FIRE_LOOP);
    fire_loop(m)
}

/// Original: `Gunner_Fire_059ca0+$18`.
pub fn fire_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let end = anim::step(m, t);
    if taken(m, end, 12) {
        let n = m.read_u8(t + L::G_COUNT).wrapping_sub(1);
        m.write_u8(t + L::G_COUNT, n);
        if branch(m, n == 0) {
            m.spend(28);
            set_handler(m, t, L::G_RELOAD);
        } else {
            m.spend(46);
            anim::start(m, t, L::G_A_FIRE);
        }
    }
    m.spend(10);
    still_held(m, t)
}

/// Recarga. Original: `Gunner_Reload_059cea`.
pub fn reload(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u8(t + L::G_COUNT, L::G_RELOAD_FRAMES);
    anim::start(m, t, L::G_A_RELOAD);
    set_handler(m, t, L::G_RELOAD_LOOP);
    reload_loop(m)
}

/// Original: `Gunner_Reload_059cea+$18`.
pub fn reload_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let n = m.read_u8(t + L::G_COUNT).wrapping_sub(1);
    m.write_u8(t + L::G_COUNT, n);
    let go = n == 0;
    when(m, t, go, L::G_FIRE);
    still_held(m, t)
}

/// If the ring is released (or it nears the edge) waits again. Original:
/// `Gunner_Reload_059cea+$32`.
fn still_held(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(20);
    let x = m.read_u16(t + L::X);
    if !branch(m, x as i16 <= L::MIN_X) {
        m.spend(44 + 10);
        let (y, id) = (m.read_u16(t + L::Y), m.read_u8(t + L::G_RING));
        let lost = (ring_owner(m, t, x, y, id) as i8) < 0;
        when(m, t, lost, L::G_SEARCH);
    } else {
        m.spend(28);
        set_handler(m, t, L::G_SEARCH);
    }
    m.spend(10);
    probe_or_die(m, t, L::G_BOX)
}

/// Child: the cannon. Original: `Gunner_Child_Init_059d50`.
pub fn child(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::alloc_entry(m, t, L::CHILD_GFX);
    set_handler(m, t, L::G_CHILD_SYNC);
    Flow::Return
}

/// Original: `Gunner_Child_Sync_059d62`.
pub fn child_sync(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    let p = m.read_u32(t + T::OWNER);
    for f in [L::X, L::Y] {
        let v = m.read_u16(p + f);
        m.write_u16(t + f, v);
    }
    let a = m.read_u16(p + L::ATTR_FIELD);
    m.write_u16(t + L::ATTR_FIELD, a);
    let g = m.read_u32(p + L::G_CHILD_FRAMES);
    m.write_u32(t + L::FRAMES, g);
    turret::draw(m, t);
    Flow::Return
}

/// Fires a shell from cannon `t` (called by the script). Returns the task.
/// Original: `Gunner_SpawnShell_059d84`.
pub fn spawn_shell(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(134);
    let s = tasks::spawn(m, L::G_SHELL, L::SHOT_OWNER);
    for f in [L::X, L::Y] {
        let v = m.read_u16(t + f);
        m.write_u16(s + f, v);
    }
    s
}

/// The Gunner's shell. Original: `Gunner_Shell_059da6`.
pub fn shell(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(228);
    sound::play(m, L::G_SHELL_SND);
    anim::alloc_entry(m, t, L::SHELL_GFX);
    m.write_u16(t + L::ATTR_FIELD, L::SHELL_ATTR);
    let x = m.read_u16(t + L::X).wrapping_add(L::G_SHELL_DX);
    m.write_u16(t + L::X, x);
    let y = m.read_u16(t + L::Y).wrapping_add(L::G_SHELL_DY);
    m.write_u16(t + L::Y, y);
    m.write_u16(t + L::VEL_X, L::G_SHELL_VX);
    anim::start(m, t, L::G_A_SHELL);
    m.write_u32(t + L::ATTACKS, L::G_SHELL_ATTACKS);
    slug::clear_flags13(m, t);
    slug::clear_flags13(m, t);
    set_handler(m, t, L::G_SHELL_LOOP);
    shell_loop(m)
}

/// Original: `Gunner_Shell_059da6+$54`.
pub fn shell_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    probe_move(m, t);
    let out = m.read_u16(t + L::X).wrapping_add(L::EDGE_PAD) >= L::VIEW_W;
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(48);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let hit = m.read_u8(t + L::FLAGS_13) & L::HIT_DONE != 0;
    if taken(m, hit, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

// --------------------------------------------------------------- Gunner2

/// Pose by angle `+$70` (script from `table`, seen from behind on the left
/// half) and points of the ring (`+$76`) and the muzzle (`+$78`/`+$7A`).
/// Original: `Gunner2_AimFromAngle_05a1b6`.
fn aim(m: &mut impl Machine, t: u32, table: u32) {
    m.spend(50);
    let hi = m.read_u8(t + L::G2_ANGLE) >> 4;
    let mut k = hi & 7;
    if taken(m, k >= 5, 8) {
        k = 8u8.wrapping_sub(k);
    }
    let flip = (hi.wrapping_add(3) & 0xF) < 7;
    m.spend(20);
    let turn = if branch(m, !flip) { 16 } else { 26 };
    m.spend(turn + 138);
    let f = m.read_u8(t + L::FLIP);
    m.write_u8(t + L::FLIP, if flip { f | 1 } else { f & !1 });
    let off = u32::from(k) * 4;
    m.write_u16(t + L::G2_POSE, off as u16);
    let a = m.read_u32(table + off);
    anim::start(m, t, a);
    let mut dx = m.read_u32(L::G2_RING_DX + off);
    let mut d = m.read_u32(L::G2_MUZZLE + off);
    if taken(m, flip, 8) {
        dx = (dx & 0xFFFF_0000) | u32::from((dx as u16).wrapping_neg());
        d = (d & 0xFFFF_0000) | u32::from((d as u16).wrapping_neg());
    }
    m.spend(84);
    let x = m.read_u16(t + L::X);
    m.write_u16(t + L::G2_RING_X, (dx as u16).wrapping_add(x));
    m.write_u16(t + L::G2_MUZZLE_X, (d as u16).wrapping_add(x));
    let y = m.read_u16(t + L::Y);
    m.write_u16(t + L::G2_MUZZLE_Y, ((d >> 16) as u16).wrapping_add(y));
}

/// Original: `Gunner2_Init_05a25a`.
pub fn g2_init(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(152);
    // Quirk: reads the ROM word at `$4000` (not the constant).
    let a = m.read_u16(L::G2_ATTR_FROM) | L::G_PRIORITY;
    m.write_u16(t + L::ATTR_FIELD, a);
    let id = !player_air::new_ring_id(m);
    m.write_u8(t + L::G2_RING, id);
    let c = tasks::spawn(m, L::G2_CHILD, t);
    let mut r = m.regs();
    r.d[0] = (r.d[0] & !0xFF) | u32::from(id);
    r.a[0] = c;
    m.set_regs(r);
    m.write_u16(t + L::G2_ANGLE, L::G2_ANGLE0);
    set_handler(m, t, L::G2_SEARCH);
    Flow::Return
}

/// Waits for the ring to be grabbed. Original: `Gunner2_Search_05a28a`.
pub fn g2_search(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(122);
    aim(m, t, L::G2_A_IDLE);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let held = (g2_owner(m, t) as i8) >= 0;
    if taken(m, held, 40) {
        // Quirk: always aims as 1P, whoever the owner is.
        m.write_u8(t + L::G2_OWNER, 0);
        set_handler(m, t, L::G2_ACQUIRE);
    }
    m.spend(10);
    probe_or_die(m, t, L::G2_BOX)
}

fn g2_owner(m: &mut impl Machine, t: u32) -> u8 {
    let (x, y, id) = (m.read_u16(t + L::G2_RING_X), m.read_u16(t + L::Y), m.read_u8(t + L::G2_RING));
    ring_owner(m, t, x, y, id)
}

/// Captured: the owner's figure. Original: `Gunner2_Acquire_05a2c6`.
pub fn g2_acquire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    video::release_task_entries(m, t);
    let o = m.read_u8(t + L::G2_OWNER);
    let gfx = rider_gfx(m, o);
    anim::alloc_entry(m, t, gfx);
    g2_track(m)
}

/// Original: `Gunner2_Track_05a2dc`.
pub fn g2_track(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + L::G2_TIMER, L::G2_AUTO_FRAMES);
    set_handler(m, t, L::G2_TRACK_LOOP);
    g2_track_loop(m)
}

fn ease_angle(m: &mut impl Memory, t: u32, goal: u16) {
    let a = m.read_u16(t + L::G2_ANGLE);
    let d = (goal.wrapping_sub(a) as i16 >> 4) as u16;
    m.write_u16(t + L::G2_ANGLE, a.wrapping_add(d));
}

/// Aims (on its own or with the owner's stick) and fires. Original:
/// `Gunner2_Track_05a2dc+$C`.
pub fn g2_track_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let o = m.read_u8(t + L::G2_OWNER);
    if !branch(m, o != L::G2_AUTO) {
        m.spend(92);
        let a = pickup::angle_to_nearest(m, t).map_or(0, |(a, _)| a);
        ease_angle(m, t, u16::from(a) << 8);
        let any = go_arrow::players_mask(m) != 0;
        if taken(m, any, 12) {
            let n = m.read_u16(t + L::G2_TIMER).wrapping_sub(1);
            m.write_u16(t + L::G2_TIMER, n);
            when(m, t, n == 0, L::G2_FIRE);
        }
        m.spend(10);
    } else {
        m.spend(16);
        let side = if branch(m, o != 0) { 20 } else { 30 };
        m.spend(side + 66);
        let pad = L::PADS[usize::from(o != 0)];
        let dir = u32::from(m.read_u8(pad + L::PAD_DIR) & 0xF) * 2;
        let goal = m.read_u16(L::AIM_ANGLES + dir);
        if taken(m, goal != L::NO_ANGLE, 38) {
            ease_angle(m, t, goal);
        }
        m.spend(16);
        let go = m.read_u8(pad + L::PAD_PRESSED) & L::PAD_FIRE != 0;
        when(m, t, go, L::G2_FIRE);
    }
    m.spend(76);
    platforms::move_with_scene(m, t);
    aim(m, t, L::G2_A_AIM);
    anim::step(m, t);
    g2_tail(m, t)
}

/// Original: `Gunner2_Fire_05a388`.
pub fn g2_fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(62);
    aim(m, t, L::G2_A_FIRE);
    set_handler(m, t, L::G2_FIRE_LOOP);
    g2_fire_loop(m)
}

/// When the shot ends the shell leaves the muzzle. Original:
/// `Gunner2_Fire_05a388+$E`.
pub fn g2_fire_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let end = anim::step(m, t);
    if taken(m, end, 190) {
        let s = tasks::spawn(m, L::G2_SHELL, L::SHOT_OWNER);
        let o = m.read_u8(t + L::G2_OWNER);
        m.write_u8(s + L::SHELL_OWNER, o);
        let x = m.read_u16(t + L::G2_MUZZLE_X);
        m.write_u16(s + L::X, x);
        let y = m.read_u16(t + L::G2_MUZZLE_Y);
        m.write_u16(s + L::Y, y);
        let f = m.read_u8(t + L::FLIP);
        m.write_u8(s + L::FLIP, f);
        let p = m.read_u16(t + L::G2_POSE);
        m.write_u16(s + L::SHELL_POSE, p);
        let mut a = m.read_u16(t + L::G2_ANGLE);
        m.spend(40);
        if taken(m, a as i16 > 0, 4) {
            a = a.wrapping_neg();
        }
        m.write_u16(s + L::SHELL_ANGLE, a);
        let mut r = m.regs();
        r.a[0] = s;
        m.set_regs(r);
        set_handler(m, t, L::G2_TRACK);
    }
    g2_tail(m, t)
}

/// If the ring is released waits again. Original: `Gunner2_Fire_05a388+$64`.
fn g2_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(56);
    let lost = (g2_owner(m, t) as i8) < 0;
    when(m, t, lost, L::G2_SEARCH);
    m.spend(10);
    probe_or_die(m, t, L::G2_BOX)
}

/// The Gunner2's shell (the automatic mode's is slower and has another box).
/// Original: `Gunner2_Shell_05a55a`.
pub fn g2_shell(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let auto = m.read_u8(t + L::SHELL_OWNER) == L::G2_AUTO;
    let set = if branch(m, !auto) { 92 } else { 102 };
    m.spend(set + 234);
    let k = usize::from(!auto);
    m.write_u32(t + L::HITBOX, L::G2_SHELL_HITBOX[k]);
    m.write_u32(t + L::ATTACKS, L::G2_SHELL_ATTACKS[k]);
    slug::clear_flags13(m, t);
    m.write_u16(t + L::SHELL_SPEED, L::G2_SHELL_SPEED[k]);
    sound::play(m, L::G2_SHELL_SND);
    anim::alloc_entry(m, t, L::SHELL_GFX);
    let f = m.read_u8(t + L::STATE_6B);
    m.write_u8(t + L::STATE_6B, f | L::SHOT_FLAG);
    m.write_u16(t + L::ATTR_FIELD, L::SHELL_ATTR);
    let speed = m.read_u16(t + L::SHELL_SPEED) as i16;
    let angle = u16::from(m.read_u8(t + L::SHELL_ANGLE) & 0xF0);
    let (vx, vy) = trig::polar(m, angle, speed);
    m.write_u16(t + L::VEL_X, vx as u16);
    m.write_u16(t + L::VEL_Y, vy as u16);
    let p = u32::from(m.read_u16(t + L::SHELL_POSE));
    let a = m.read_u32(L::G2_A_SHELL.wrapping_add(p as i16 as u32));
    anim::start(m, t, a);
    set_handler(m, t, L::G2_SHELL_LOOP);
    g2_shell_loop(m)
}

/// Original: `Gunner2_Shell_05a55a+$9A`.
pub fn g2_shell_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    probe_move(m, t);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let hit = m.read_u8(t + L::FLAGS_13) & L::HIT_DONE != 0;
    if branch(m, hit) || {
        m.spend(16);
        let shot = fort::hit_side(m, t).is_some();
        branch(m, shot)
    } {
        return g2_shell_explode(m);
    }
    let out_x = m.read_u16(t + L::X).wrapping_add(L::EDGE_PAD) >= L::VIEW_W;
    let out_y = m.read_u16(t + L::Y).wrapping_sub(L::VIEW_Y0) >= L::VIEW_H;
    m.spend(28);
    if branch(m, out_x) || {
        m.spend(28);
        branch(m, out_y)
    } {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Original: `Gunner2_Shell_Explode_05a642`.
pub fn g2_shell_explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    sound::play(m, L::EXPLODE_SND);
    video::release_task_entries(m, t);
    set_handler(m, t, L::EXPLODE);
    Flow::Return
}

/// Child: the cannon. Original: `Gunner2_Child_Init_05a65c`.
pub fn g2_child(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::alloc_entry(m, t, L::CHILD_GFX);
    set_handler(m, t, L::G2_CHILD_SYNC);
    Flow::Return
}

/// Original: `Gunner2_Child_Sync_05a66e`.
pub fn g2_child_sync(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(132);
    let p = m.read_u32(t + T::OWNER);
    let f = m.read_u8(p + L::FLIP);
    m.write_u8(t + L::FLIP, f);
    for f in [L::X, L::Y] {
        let v = m.read_u16(p + f);
        m.write_u16(t + f, v);
    }
    let a = m.read_u16(p + L::ATTR_FIELD);
    m.write_u16(t + L::ATTR_FIELD, a);
    let g = m.read_u32(p + L::G2_CHILD_FRAMES);
    m.write_u32(t + L::FRAMES, g);
    turret::draw(m, t);
    Flow::Return
}

// ---------------------------------------------------------------- Walker

/// Original: `Walker_Init_05a72e`.
pub fn walker(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(160);
    anim::alloc_entry(m, t, L::W_GFX);
    anim::set_attr(m, t, L::ATTR);
    let a = m.read_u16(t + L::ATTR_FIELD);
    m.write_u16(t + L::ATTR_FIELD, (a & L::ATTR_KEEP) | L::W_PRIORITY);
    anim::start(m, t, L::W_ANIM);
    m.write_u16(t + L::VEL_X, 0);
    set_handler(m, t, L::W_PATROL);
    Flow::Return
}

/// Walks (falling if not on ground) and grabs the first ring in reach; turns
/// around on bumping. Original: `Walker_Patrol_05a764`.
pub fn walker_patrol(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let air = collision::probe_floor_regs(m);
    let step = if branch(m, !air) { 16 } else { 26 };
    m.spend(step + 16);
    if air {
        collision::fall(m, t);
    } else {
        player_ground::move_ground(m, t);
    }
    let near = player_air::ring_near(m, t);
    let some = near.is_some();
    taken(m, some, 4);
    if let Some((id, reach)) = near {
        taken(m, reach, 56);
        let mut r = m.regs();
        r.d[2] = 0xFFFF_FF00 | u32::from(id);
        if reach {
            r.d[2] &= 0xFFFF_00FF;
        }
        m.set_regs(r);
        if reach {
            m.write_u8(t + L::W_RING, id);
            set_handler(m, t, L::W_CLAIMED);
            player_air::take_ring(m, t, id);
        }
    }
    m.spend(16);
    let bump = m.read_u8(t + L::W_BUMP) & L::W_BUMPED != 0;
    if taken(m, bump, 28) {
        let f = m.read_u8(t + L::FLIP);
        m.write_u8(t + L::FLIP, f ^ 1);
        let v = m.read_u16(t + L::VEL_X).wrapping_neg();
        m.write_u16(t + L::VEL_X, v);
    }
    m.spend(40);
    anim::step(m, t);
    walker_end(m, t)
}

/// Hanging: follows the ring; if it is gone, walks again. Original:
/// `Walker_Claimed_05a7ca`.
pub fn walker_claimed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    m.write_u32(t + L::HITBOX, L::W_HANG_HITBOX);
    set_handler(m, t, L::W_CLAIMED_LOOP);
    walker_claimed_loop(m)
}

/// Original: `Walker_Claimed_05a7ca+$10`.
pub fn walker_claimed_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let id = m.read_u8(t + L::W_RING);
    match player_air::claim_ring(m, t, id) {
        Some((x, y)) => {
            m.spend(10 + 24 + 24);
            m.write_u16(t + L::X, x);
            m.write_u16(t + L::Y, y);
            walker_end(m, t)
        }
        None => {
            m.spend(8 + 44);
            set_handler(m, t, L::W_PATROL);
            Flow::Return
        }
    }
}

/// Original: `Walker_Tail_05a7f0`.
pub fn walker_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(10 + 24);
    walker_end(m, t)
}

fn walker_end(m: &mut impl Machine, t: u32) -> Flow {
    soldier::check_death(m, t);
    soldier::despawn(m, t)
}

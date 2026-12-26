//! Final phases of the miniboss: the scenery parts that break when shot
//! (armoured ones, panels with a blit, the shooter, the row of windows that
//! tells its neighbours, signs and roof tiles), the boss with its 45 parts that
//! blink when hit, the end of the phase and the four toppings (the falling
//! piece, `$083BE2`/`$083C02`, is `destructible::one_hit`). Includes the
//! `Boss_*` setups of `m4_carrier_boss_helpers_085134.s`.
//!
//! Original: `asm/enemies/bosses/miniboss_finale_083be2.s`
//! (`TaskHandler_083be2` … `TaskHandler_0846e0`) and
//! `Boss_Spawn45Children_0860e4` … `Boss_BlitTable_F_086538`.

use super::{anim, fort, layer, manual_icons, motion, platforms, rng, score, scroll, sound, spawner,
            tasks, video};
use crate::layout::{miniboss_finale as L, task as T};
use crate::mem::{Flow, Machine, Memory};

use super::tasks::when;
use crate::cycles::{branch, taken, JSR};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn parent(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + L::PARENT)
}

fn bclr(m: &mut impl Memory, a: u32, b: u8) {
    let v = m.read_u8(a) & !(1 << b);
    m.write_u8(a, v);
}

fn add_w(m: &mut impl Memory, a: u32, v: u16) {
    let x = m.read_u16(a).wrapping_add(v);
    m.write_u16(a, x);
}

fn full_size(m: &mut impl Memory, t: u32) {
    m.write_u8(t + L::SHRINK_H, L::FULL);
    m.write_u8(t + L::SHRINK_V, L::FULL);
}

/// Placed by its script's record. Original: `$02942A` with a1 = `+$3C`.
fn place(m: &mut impl Memory, t: u32) {
    let rec = m.read_u32(t + L::SCRIPT);
    fort::place_from_record(m, t, rec);
}

/// Hit: sound by attack type, and clears the mark.
fn hit_with_sound(m: &mut impl Memory, t: u32) -> bool {
    let hit = fort::hit_side(m, t).is_some();
    if !taken(m, hit, 52) {
        return false;
    }
    fort::hit_sound(m, t, L::HIT_SOUNDS);
    bclr(m, t + L::FLAGS_13, 3);
    true
}

/// Out on the left: ends. Original: `$04FA70` + `jmp $518`.
fn leave_if_off(m: &mut impl Machine, t: u32) -> Flow {
    let off = fort::off_left(m, t);
    if taken(m, off, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Creates a child placed with the camera (`$05DD22`).
fn spawn_placed(m: &mut impl Memory, t: u32, h: u32) -> u32 {
    let c = tasks::spawn(m, h, t);
    fort::place_child(m, t, c);
    c
}

/// [`blit_from`] as a routine of its own (`$0864B6` and siblings), with its
/// cycles.
fn blit_call(m: &mut impl Memory, t: u32, table: u32, shift: u32, off: u32) {
    m.spend(match shift {
        4 => 84,
        2 => 80,
        _ => 82,
    });
    blit_from(m, t, table, shift, off);
    m.spend(16);
}

/// Blit order `table[idx << shift + off]`.
fn blit_from(m: &mut impl Memory, t: u32, table: u32, shift: u32, off: u32) {
    let k = u32::from(m.read_u8(t + L::INDEX)) << shift;
    let cmd = m.read_u32(table + k + off);
    layer::blit(m, cmd);
}

// ---------------------------------------------------------------------------
// Altas (`Boss_*`).

/// The boss's 45 parts. Original: `Boss_Spawn45Children_0860e4`.
pub fn spawn_parts(m: &mut impl Memory, t: u32) {
    m.spend(20);
    for i in 0..L::PARTS {
        m.spend(112);
        branch(m, i + 1 < L::PARTS);
        let (c, _) = tasks::spawn_last(m, L::PART, t);
        anim::copy_sprite_pos(m, t, c);
        m.write_u8(c + L::INDEX, i);
    }
}

/// The four toppings. Original: `Boss_Spawn4Finale_086300`.
pub fn spawn_finales(m: &mut impl Memory, t: u32) {
    m.spend(20);
    for i in 0..L::FINALE_COUNT {
        m.spend(112);
        branch(m, i + 1 < L::FINALE_COUNT);
        let (c, _) = tasks::spawn_last(m, L::FINALE, t);
        anim::copy_sprite_pos(m, t, c);
        m.write_u8(c + L::INDEX, i);
    }
}

/// Row of children `h` spaced `dx` from its own X. Original:
/// `Boss_SpawnRow8_086328` / `Boss_SpawnRow9_086364`.
fn spawn_row(m: &mut impl Memory, t: u32, h: u32, (n, dx): (u8, u16)) {
    m.spend(32);
    let mut x = m.read_u16(t + L::X);
    for i in 0..n {
        m.spend(172);
        branch(m, i + 1 < n);
        let c = spawn_placed(m, t, h);
        m.write_u8(c + L::INDEX, i);
        m.write_u16(c + L::X, x);
        x = x.wrapping_add(dx);
    }
}

/// Ten explosions at fixed positions. Original: `Boss_SpawnTenEscorts_086196`.
pub fn spawn_escorts(m: &mut impl Memory, t: u32) {
    m.spend(976);
    for (dx, dy) in L::ESCORTS {
        let c = spawn_placed(m, t, L::FLASH_BLAST);
        add_w(m, c + L::X, dx);
        add_w(m, c + L::Y, dy);
        m.write_u16(c + L::ATTR, L::ESCORT_ATTR);
    }
}

/// Rescued prisoners by the step list (the first 7 behind their siblings,
/// without the camera). Original: `Boss_SpawnStepList_08610c`.
pub fn spawn_step_list(m: &mut impl Memory, t: u32) {
    m.spend(40);
    let mut k = 0u32;
    loop {
        m.spend(8 + 148);
        let c = if !branch(m, k >= L::STEP_LIST_LAST) {
            m.spend(138);
            let (c, _) = tasks::spawn_last(m, L::RESCUE, t);
            anim::copy_sprite_pos(m, t, c);
            c
        } else {
            m.spend(128);
            spawn_placed(m, t, L::RESCUE)
        };
        let e = L::STEP_LIST + k;
        let dx = m.read_u16(e);
        add_w(m, c + L::X, dx);
        let dy = m.read_u16(e + 2);
        add_w(m, c + L::Y, dy);
        let a = m.read_u16(e + 4);
        m.write_u16(c + L::ATTR, a);
        let i = m.read_u8(e + 6);
        m.write_u8(c + L::INDEX, i);
        let f = m.read_u8(c + L::FLIP) | m.read_u8(e + 7);
        m.write_u8(c + L::FLIP, f);
        k += 8;
        let end = m.read_u16(L::STEP_LIST + k) == L::STEP_LIST_END;
        if !branch(m, !end) {
            break;
        }
    }
}

/// Row of 8 windows. Original: `Boss_SpawnRow8_086328`.
pub fn spawn_windows(m: &mut impl Memory, t: u32) {
    spawn_row(m, t, L::WINDOW, L::ROW);
}

/// Row of 9 roof tiles. Original: `Boss_SpawnRow9_086364`.
pub fn spawn_tiles(m: &mut impl Memory, t: u32) {
    spawn_row(m, t, L::TILE, L::ROW9);
}

/// Blit from the window / tile / part table by `+$21`. Original:
/// `Boss_BlitTable_A_0864b6` (`k` = 0), `_B_0864d0` (1), `_C_0864ea` (2),
/// `_E_08651e` (3), `_F_086538` (4).
pub fn blit_table(m: &mut impl Memory, t: u32, k: usize) {
    let (table, shift, off) = [
        (L::WINDOW_BLITS, 4, 4),
        (L::WINDOW_BLITS, 4, 0xC),
        (L::TILE_BLITS, 2, 0),
        (L::PART_BLITS, 3, 0),
        (L::PART_BLITS, 3, 4),
    ][k];
    blit_call(m, t, table, shift, off);
}

// ---------------------------------------------------------------------------
// Armoured part.

/// Original: `TaskHandler_083c92`.
pub fn armor(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(176);
    place(m, t);
    anim::alloc_entry(m, t, L::ARMOR_ENTRY);
    m.write_u16(t + L::TIMER, L::ARMOR_TIME);
    full_size(m, t);
    m.write_u8(t + L::FLIP, 0);
    m.write_u16(t + L::HP, L::ARMOR_HP);
    anim::start(m, t, L::ARMOR_SCRIPT);
    set_handler(m, t, L::ARMOR_RUN);
    armor_run(m)
}

/// Original: `TaskHandler_083c92+$44`.
pub fn armor_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    hit_with_sound(m, t);
    let dead = fort::dead(m, t);
    if taken(m, dead, 48) {
        sound::play(m, L::ARMOR_SOUND);
        set_handler(m, t, L::ARMOR_DEAD);
    }
    leave_if_off(m, t)
}

/// Broken. Original: `TaskHandler_083d2a`.
pub fn armor_dead(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(132);
    m.write_u32(t + L::ATTACKS, L::NONE);
    spawner::install(m, t, L::ARMOR_LIST);
    anim::start(m, t, L::ARMOR_DEAD_SCRIPT);
    set_handler(m, t, L::ARMOR_DEAD_RUN);
    still_run(m)
}

/// Only animates until it leaves. Original: `TaskHandler_083d2a+$26` (and the
/// identical loops of `$0841BE`).
pub fn still_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    leave_if_off(m, t)
}

// ---------------------------------------------------------------------------
// Panels with a blit.

/// Panel 0. Original: `TaskHandler_083d6e`.
pub fn panel(m: &mut impl Machine) -> Flow {
    panel_k(m, 0)
}

/// Panel 1. Original: `TaskHandler_083d6e+$1E`.
pub fn panel_b(m: &mut impl Machine) -> Flow {
    panel_k(m, 1)
}

fn panel_k(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 0 { 154 } else { 144 });
    place(m, t);
    anim::start(m, t, L::PANEL_SCRIPTS[k]);
    m.write_u8(t + L::INDEX, k as u8);
    m.write_u16(t + L::TIMER, L::ARMOR_TIME);
    m.write_u8(t + L::FLIP, 0);
    m.write_u16(t + L::HP, L::ARMOR_HP);
    set_handler(m, t, L::PANEL_RUN);
    panel_run(m)
}

/// On breaking draws its gap and drops debris. Original:
/// `TaskHandler_083d6e+$54`.
pub fn panel_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    hit_with_sound(m, t);
    let dead = fort::dead(m, t);
    if taken(m, dead, 36) {
        sound::play(m, L::PANEL_SOUND);
        let first = m.read_u8(t + L::INDEX) == 0;
        branch(m, !first);
        m.spend(52);
        if first {
            layer::blit(m, L::PANEL_BLITS[0]);
            m.spend(70);
        } else {
            layer::blit(m, L::PANEL_BLITS[1]);
            m.spend(86);
            add_w(m, t + L::Y, L::PANEL_DY.wrapping_neg());
        }
        spawner::install(m, t, L::PANEL_LIST);
        return tasks::finish(m);
    }
    m.spend(16);
    leave_if_off(m, t)
}

// ---------------------------------------------------------------------------
// Shooter.

/// Original: `TaskHandler_083e48`.
pub fn gunner(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(168);
    place(m, t);
    anim::alloc_entry(m, t, L::GUNNER_ENTRY);
    anim::start(m, t, L::GUNNER_SCRIPT);
    m.write_u16(t + L::TIMER, L::GUNNER_TIME);
    m.write_u8(t + L::FLIP, 0);
    m.write_u16(t + L::HP, L::GUNNER_HP);
    m.write_u16(t + L::ATTR, L::GUNNER_ATTR);
    manual_icons::stop_motion(m, t);
    motion::walk_c(m, t);
    gunner_loop(m)
}

/// Original: `TaskHandler_083e8c`.
pub fn gunner_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::GUNNER_RUN);
    gunner_run(m)
}

/// Original: `TaskHandler_083e8c+$6`.
pub fn gunner_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    if hit_with_sound(m, t) {
        m.spend(28);
        set_handler(m, t, L::GUNNER_HIT);
    }
    let dead = fort::dead(m, t);
    if taken(m, dead, 48) {
        sound::play(m, L::GUNNER_SOUND);
        set_handler(m, t, L::GUNNER_DEAD);
    }
    leave_if_off(m, t)
}

/// Takes the hit. Original: `TaskHandler_083eec`.
pub fn gunner_hit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::GUNNER_HIT_SCRIPT);
    set_handler(m, t, L::GUNNER_HIT_RUN);
    gunner_hit_run(m)
}

/// Original: `TaskHandler_083eec+$12`.
pub fn gunner_hit_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::GUNNER_LOOP);
    leave_if_off(m, t)
}

/// Dead: points, debris and jumps upwards. Original: `TaskHandler_083f26`.
pub fn gunner_dead(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(228);
    score::award_attacker(m, t, L::GUNNER_POINTS);
    m.write_u32(t + L::ATTACKS, L::NONE);
    for list in L::GUNNER_LISTS {
        spawner::install(m, t, list);
    }
    anim::start(m, t, L::GUNNER_DEAD_SCRIPT);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::VEL_Y, L::GUNNER_JUMP.0);
    m.write_u16(t + L::ACCEL_Y, L::GUNNER_JUMP.1);
    set_handler(m, t, L::GUNNER_DEAD_RUN);
    gunner_dead_run(m)
}

/// Falls until it settles. Original: `TaskHandler_083f26+$50`.
pub fn gunner_dead_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    let landed = motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    let down = m.read_u16(t + L::VEL_Y) as i16 <= 0;
    if taken(m, landed, 16) && taken(m, down, 16) {
        manual_icons::stop_motion(m, t);
    }
    anim::step(m, t);
    leave_if_off(m, t)
}

// ---------------------------------------------------------------------------
// Row of windows.

/// Creates the 8 windows and ends. Original: `TaskHandler_083fa8`.
pub fn row(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    place(m, t);
    m.write_u16(t + L::TIMER, L::ROW_TIME);
    m.write_u8(t + L::INDEX, 0);
    spawn_windows(m, t);
    set_handler(m, t, L::ROW_END);
    tasks::finish(m)
}

/// Waits to come on screen. Original: `TaskHandler_083fd0`.
pub fn window_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let inside = m.read_u16(t + L::X) as i16 <= L::EDGE_X;
    if branch(m, inside) {
        return window(m);
    }
    m.spend(16);
    Flow::Return
}

/// Original: `TaskHandler_083fe2`.
pub fn window(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    m.write_u16(t + L::TIMER, L::WINDOW_TIME);
    m.write_u16(t + L::HP, L::WINDOW_HP);
    anim::start(m, t, L::WINDOW_SCRIPT);
    set_handler(m, t, L::WINDOW_RUN);
    window_run(m)
}

/// Original: `TaskHandler_083fe2+$1E`.
pub fn window_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 52) {
        fort::hit_sound_always(m, t, L::HIT_SOUNDS);
        bclr(m, t + L::FLAGS_13, 3);
    }
    let dead = fort::dead(m, t);
    if taken(m, dead, 84) {
        scroll::blit_cells(m, t, L::WINDOW_CELLS);
        sound::play(m, L::WINDOW_SOUND);
        set_handler(m, t, L::WINDOW_BROKEN);
    }
    leave_if_off(m, t)
}

/// Broken: marked in the parent and draws its gap. Original:
/// `TaskHandler_084060`.
pub fn window_broken(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(4 + JSR);
    score::award_attacker(m, t, L::WINDOW_POINTS);
    m.spend(112);
    m.write_u32(t + L::ATTACKS, L::NONE);
    let i = m.read_u8(t + L::INDEX);
    let p = parent(m, t);
    let v = m.read_u8(p + L::INDEX) | (1 << (i & 7));
    m.write_u8(p + L::INDEX, v);
    spawner::install(m, t, L::WINDOW_LIST);
    m.spend(124);
    blit_from(m, t, L::WINDOW_BLITS, 4, 0);
    m.spend(74);
    blit_from(m, t, L::WINDOW_BLITS, 4, 8);
    m.spend(40);
    m.write_u8(t + L::STATE, 0);
    set_handler(m, t, L::WINDOW_BROKEN_RUN);
    window_broken_run(m)
}

/// When the neighbour on either side breaks, redraws the shared edge. Ends with
/// `+$21` = `$11` (never, with 8 windows). Original: `TaskHandler_084060+$6A`.
pub fn window_broken_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let i = m.read_u8(t + L::INDEX);
    let state = t + L::STATE;
    let done_left = m.read_u8(state) & L::WINDOW_LEFT_DONE != 0;
    if !branch(m, done_left) {
        m.spend(24);
        let left = i.wrapping_sub(1);
        if !branch(m, !((left as i8) < 0)) {
            m.spend(26);
            let s = m.read_u8(state) | L::WINDOW_LEFT_DONE;
            m.write_u8(state, s);
        } else if broken_timed(m, t, left) {
            blit_call(m, t, L::WINDOW_BLITS, 4, 4);
            m.spend(16);
            let s = m.read_u8(state) | L::WINDOW_LEFT_DONE;
            m.write_u8(state, s);
        }
    }
    m.spend(16);
    let done_right = m.read_u8(state) & L::WINDOW_RIGHT_DONE != 0;
    if !branch(m, done_right) {
        m.spend(24);
        let right = i.wrapping_add(1);
        if !branch(m, !((right as i8) > L::WINDOW_LAST)) {
            m.spend(26);
            let s = m.read_u8(state) | L::WINDOW_RIGHT_DONE;
            m.write_u8(state, s);
        } else if broken_timed(m, t, right) {
            blit_call(m, t, L::WINDOW_BLITS, 4, 0xC);
            m.spend(16);
            let s = m.read_u8(state) | L::WINDOW_RIGHT_DONE;
            m.write_u8(state, s);
        }
    }
    m.spend(16);
    let end = m.read_u8(t + L::INDEX) == L::WINDOW_END;
    if taken(m, end, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// [`neighbour_broken`] with its cycles and, if so, those of the redraw.
fn broken_timed(m: &mut impl Memory, t: u32, k: u8) -> bool {
    m.spend(32);
    let broken = neighbour_broken(m, t, k);
    taken(m, broken, 16)
}

fn neighbour_broken(m: &mut impl Memory, t: u32, k: u8) -> bool {
    let p = parent(m, t);
    m.read_u8(p + L::INDEX) & (1 << (k & 7)) != 0
}

// ---------------------------------------------------------------------------
// Sign, loose parts, roof tiles and core.

/// Original: `TaskHandler_08414c`.
pub fn sign(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(176);
    place(m, t);
    anim::alloc_entry(m, t, L::SIGN_ENTRY);
    m.write_u16(t + L::TIMER, L::SIGN_TIME);
    full_size(m, t);
    m.write_u8(t + L::FLIP, 0);
    m.write_u16(t + L::HP, 1);
    anim::start(m, t, L::SIGN_SCRIPT);
    set_handler(m, t, L::SIGN_RUN);
    sign_run(m)
}

/// One hit brings it down. Original: `TaskHandler_08414c+$44`.
pub fn sign_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let go = fort::hit_side(m, t).is_some();
    when(m, t, go, L::SIGN_DEAD);
    leave_if_off(m, t)
}

/// Original: `TaskHandler_0841be`.
pub fn sign_dead(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    m.write_u32(t + L::ATTACKS, L::NONE);
    anim::start(m, t, L::SIGN_DEAD_SCRIPT);
    set_handler(m, t, L::SIGN_DEAD_RUN);
    still_run(m)
}

/// Original: `TaskHandler_0841f6`.
pub fn loose(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    place(m, t);
    m.write_u16(t + L::TIMER, L::LOOSE_TIME);
    m.write_u16(t + L::HP, 1);
    anim::start(m, t, L::LOOSE_SCRIPT);
    set_handler(m, t, L::LOOSE_RUN);
    loose_run(m)
}

/// Original: `TaskHandler_0841f6+$28`.
pub fn loose_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let go = fort::hit_side(m, t).is_some();
    when(m, t, go, L::LOOSE_DEAD);
    leave_if_off(m, t)
}

/// Draws the gap and ends. Original: `TaskHandler_08424c`.
pub fn loose_dead(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    m.write_u32(t + L::ATTACKS, L::NONE);
    layer::blit(m, L::LOOSE_BLIT);
    m.spend(52);
    set_handler(m, t, L::LOOSE_END);
    tasks::finish(m)
}

/// Creates the 9 roof tiles and ends. Original: `TaskHandler_084266`.
pub fn tiles(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    place(m, t);
    spawn_tiles(m, t);
    set_handler(m, t, L::ROW9_END);
    tasks::finish(m)
}

/// Original: `TaskHandler_084282`.
pub fn tile(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    m.write_u16(t + L::TIMER, 0);
    m.write_u16(t + L::HP, 1);
    anim::start(m, t, L::TILE_SCRIPT);
    set_handler(m, t, L::TILE_RUN);
    tile_run(m)
}

/// One hit draws its gap and it ends. Original: `TaskHandler_084282+$1E`.
pub fn tile_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 16) {
        blit_call(m, t, L::TILE_BLITS, 2, 0);
        m.spend(10 + 8);
        return tasks::finish(m);
    }
    m.spend(16);
    leave_if_off(m, t)
}

/// Original: `TaskHandler_0842d0`.
pub fn core(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    place(m, t);
    m.write_u16(t + L::TIMER, L::CORE_TIME);
    m.write_u16(t + L::HP, 1);
    anim::start(m, t, L::CORE_SCRIPT);
    set_handler(m, t, L::CORE_RUN);
    core_run(m)
}

/// Original: `TaskHandler_0842d0+$28`.
pub fn core_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    hit_with_sound(m, t);
    let dead = fort::dead(m, t);
    if taken(m, dead, 40) {
        score::award_attacker(m, t, L::CORE_POINTS);
        sound::play(m, L::WINDOW_SOUND);
        m.write_u32(t + L::ATTACKS, L::NONE);
        for (b, (before, after)) in L::CORE_BLITS.into_iter().zip([(84, 16), (52, 88)]) {
            m.spend(before);
            layer::blit(m, b);
            m.spend(after);
        }
        for list in L::CORE_LISTS {
            spawner::install(m, t, list);
        }
        for cells in L::CORE_CELLS {
            m.spend(36);
            scroll::blit_cells(m, t, cells);
        }
        m.spend(10 + 8);
        return tasks::finish(m);
    }
    m.spend(16);
    leave_if_off(m, t)
}

// ---------------------------------------------------------------------------
// Boss.

/// Creates the parts, the toppings and the rescued prisoner. Original:
/// `TaskHandler_084396`.
pub fn boss(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(220);
    place(m, t);
    anim::alloc_entry(m, t, L::BOSS_ENTRY);
    m.write_u16(t + L::ATTR, L::BOSS_ATTR);
    spawn_parts(m, t);
    spawn_finales(m, t);
    spawn_placed(m, t, L::RESCUE_LEAD);
    m.write_u8(t + L::INDEX, 0);
    anim::start(m, t, L::BOSS_SCRIPT);
    set_handler(m, t, L::BOSS_RUN);
    boss_run(m)
}

/// Invulnerable until someone sets `+$21` = `$FF`. Original:
/// `TaskHandler_084396+$4A`.
pub fn boss_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    m.write_u8(L::PHASE, 0);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    m.write_u16(t + L::HP, L::HP_MAX);
    let down = m.read_u8(t + L::INDEX) == L::FULL;
    if !taken(m, down, 40) {
        return Flow::Return;
    }
    m.write_u8(t + L::DONE_74, L::FULL);
    set_handler(m, t, L::BOSS_DOWN);
    Flow::Return
}

/// Brought down: blinking, screen explosion, escorts and rescued prisoners.
/// Original: `TaskHandler_084410`.
pub fn boss_down(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(144);
    m.write_u8(L::PHASE_B, L::BOSS_PHASE_B);
    let c = tasks::spawn(m, L::BLINKER, t);
    m.write_u16(c + L::COUNT, L::BLINK_COUNT);
    m.write_u32(t + L::ATTACKS, L::NONE);
    sound::play(m, L::BOSS_SOUND);
    let (i, g, n, md) = L::BOSS_ENTRY_ANIM;
    video::start_high_entry_anim(m, i, g, n, md);
    m.spend(72);
    tasks::spawn(m, L::NUKE, t);
    layer::blit(m, L::BOSS_BLIT);
    m.spend(156);
    spawn_escorts(m, t);
    spawner::install(m, t, L::BOSS_LISTS[0]);
    let c = spawner::install(m, t, L::BOSS_LISTS[1]);
    m.write_u16(c + L::ATTR, L::BOSS_LIST_ATTR);
    spawn_step_list(m, t);
    m.write_u8(t + L::INDEX, 0);
    set_handler(m, t, L::BOSS_DOWN_RUN);
    boss_down_run(m)
}

/// Waits for 9 rescued prisoners to arrive. Original: `TaskHandler_084410+$8A`.
pub fn boss_down_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    m.write_u8(L::PHASE, 0);
    platforms::move_with_scene(m, t);
    let done = (m.read_u8(t + L::INDEX) as i8) >= L::BOSS_STEPS_DONE;
    if !taken(m, done, 44) {
        return Flow::Return;
    }
    m.write_u8(L::PHASE, L::BOSS_PHASE_END);
    set_handler(m, t, L::BOSS_END);
    Flow::Return
}

/// Original: `TaskHandler_0844c0`.
pub fn boss_end(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    platforms::move_with_scene(m, t);
    scroll::blit_cells(m, t, L::BOSS_END_CELLS);
    anim::start(m, t, L::BOSS_END_SCRIPT);
    set_handler(m, t, L::BOSS_END_RUN);
    boss_end_run(m)
}

/// When the animation ends and without children, closes the phase. Original:
/// `TaskHandler_0844c0+$24`.
pub fn boss_end_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    m.write_u8(L::PHASE, 0);
    platforms::move_with_scene(m, t);
    let ended = anim::step(m, t);
    if !taken(m, ended, 16 + 56) {
        return Flow::Return;
    }
    let children = tasks::has_children(m, t);
    if !taken(m, !children, 28) {
        return Flow::Return;
    }
    set_handler(m, t, L::BOSS_CLOSE);
    Flow::Return
}

/// Original: `TaskHandler_08450c`.
pub fn boss_close(m: &mut impl Machine) -> Flow {
    m.spend(40);
    m.write_u8(L::PHASE_B, 0);
    spawn_player_icons(m);
    tasks::finish(m)
}

/// 1UP/2UP indicator (`icons::player_start`) of each active player. Original:
/// `PlayerIcon_SpawnFreeFallBoth_0320d4`.
pub fn spawn_player_icons(m: &mut impl Memory) {
    m.spend(96);
    for (p, h) in (0u32..).zip(L::PLAYER_ICONS) {
        let e = tasks::player_task_if_alive(m, p);
        taken(m, e.is_some(), 36);
        if let Some(e) = e {
            tasks::spawn(m, h, e);
        }
    }
}

/// Invulnerable guardian that drops rubble with certain attacks. Original:
/// `TaskHandler_084520`.
pub fn guard(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::TIMER, L::GUARD_TIME);
    m.write_u32(t + L::ATTACKS, L::GUARD_ATTACKS);
    set_handler(m, t, L::GUARD_RUN);
    guard_run(m)
}

/// Original: `TaskHandler_084520+$16`.
pub fn guard_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    platforms::move_with_scene(m, t);
    m.write_u16(t + L::HP, L::HP_MAX);
    if hit_with_sound(m, t) {
        let frame = m.read_u8(L::FRAME);
        let class = m.read_u8(t + L::HIT_CLASS);
        m.spend(32);
        let known = branch(m, class == 1) || {
            m.spend(16);
            branch(m, class == 2)
        };
        m.spend(if known { 8 } else { 10 });
        if known && taken(m, frame & 1 == 0, 52) {
            spawn_placed(m, t, L::DEBRIS);
        }
    }
    let dead = fort::dead(m, t);
    if taken(m, dead, 16) {
        bclr(m, t + L::FLAGS_13, 0);
    }
    leave_if_off(m, t)
}

/// Blinking of `$10A2D1` for `+$72` frames. Original: `TaskHandler_0845b8`.
pub fn blinker(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    m.write_u8(L::BLINK, 1);
    set_handler(m, t, L::BLINKER_RUN);
    blinker_run(m)
}

/// Original: `TaskHandler_0845b8+$E`.
pub fn blinker_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let n = m.read_u16(t + L::COUNT).wrapping_sub(1);
    m.write_u16(t + L::COUNT, n);
    if branch(m, n == 0) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(20 + 16);
    if taken(m, n & 1 != 0, 16) {
        m.write_u8(L::BLINK, 1);
    }
    Flow::Return
}

// ---------------------------------------------------------------------------
// Parts of the boss.

/// Has the parent been hit on this part? Clears the mark and takes the attack.
fn parent_hit_here(m: &mut impl Memory, t: u32) -> bool {
    m.spend(32);
    let p = parent(m, t);
    let hit = m.read_u8(p + L::FLAGS_13) & (1 << 3) != 0;
    if !taken(m, hit, 24) {
        return false;
    }
    let here = m.read_u8(p + L::STATE) == m.read_u8(t + L::INDEX);
    if !taken(m, here, 16) {
        return false;
    }
    bclr(m, p + L::FLAGS_13, 3);
    true
}

fn parent_done(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(32);
    let p = parent(m, t);
    let done = m.read_u8(p + L::INDEX) == L::FULL;
    if taken(m, done, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Original: `TaskHandler_0845ec`.
pub fn part(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::PART_RUN);
    part_run(m)
}

/// First hit: draws the first damage. Original: `TaskHandler_0845ec+$6`.
pub fn part_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if parent_hit_here(m, t) {
        m.spend(64);
        let p = parent(m, t);
        let c = m.read_u8(p + L::HIT_CLASS);
        m.write_u8(t + L::HIT_CLASS, c);
        blit_call(m, t, L::PART_BLITS, 3, 0);
        set_handler(m, t, L::PART_HIT);
    }
    parent_done(m, t)
}

/// Original: `TaskHandler_084638`.
pub fn part_hit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    score::award_attacker(m, t, L::PART_POINTS);
    sound::play(m, L::PART_SOUND);
    set_handler(m, t, L::PART_HIT_RUN);
    part_hit_run(m)
}

/// Second hit: draws the second damage. Original: `TaskHandler_084638+$1C`.
pub fn part_hit_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if parent_hit_here(m, t) {
        m.spend(64);
        let p = parent(m, t);
        let c = m.read_u8(p + L::HIT_CLASS);
        m.write_u8(t + L::HIT_CLASS, c);
        blit_call(m, t, L::PART_BLITS, 3, 4);
        set_handler(m, t, L::PART_HIT2);
    }
    parent_done(m, t)
}

/// Original: `TaskHandler_08469a`.
pub fn part_hit2(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    sound::play(m, L::PART_SOUND);
    set_handler(m, t, L::PART_HIT2_RUN);
    part_hit2_run(m)
}

/// Broken: only absorbs the hits. Original: `TaskHandler_08469a+$10`.
pub fn part_hit2_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    parent_hit_here(m, t);
    parent_done(m, t)
}

// ---------------------------------------------------------------------------
// Remates.

/// Topping `+$21`: placed in its column, creates a random companion. Original:
/// `TaskHandler_0846e0`.
pub fn finale(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(426);
    anim::alloc_entry(m, t, L::BOSS_ENTRY);
    full_size(m, t);
    m.write_u8(t + L::FLIP, 0);
    add_w(m, t + L::Y, L::FINALE_DXY.1);
    add_w(m, t + L::X, L::FINALE_DXY.0);
    let i = m.read_u8(t + L::INDEX);
    taken(m, i != 0, 12);
    for k in 0..i {
        m.spend(20);
        branch(m, k + 1 < i);
        add_w(m, t + L::X, L::FINALE_STEP_X);
    }
    m.write_u16(t + L::HP, L::FINALE_HP);
    let s = m.read_u32(L::FINALE_ANIMS + u32::from(i) * 4);
    let has = s != L::NONE;
    if taken(m, has, 16) {
        anim::start(m, t, s);
    }
    let r = rng::next(m).0 & 0xF;
    let h = m.read_u32(L::FINALE_SPAWNS + u32::from(r) * 4);
    let c = tasks::spawn(m, h, t);
    // `d0` after `$05DD22`: the new X if it moved with the camera here; if it
    // had already moved this frame, what `Task_Alloc` leaves (priority + 1).
    let first_move = m.read_u8(t + L::FLAGS_13) & L::MOVED == 0;
    fort::place_child(m, t, c);
    let d0 = if first_move {
        m.read_u16(t + L::X) as u8
    } else {
        m.read_u8(t + L::PRIORITY).wrapping_add(1)
    };
    add_w(m, c + L::X, L::FINALE_CHILD_DXY.0);
    add_w(m, c + L::Y, L::FINALE_CHILD_DXY.1);
    let v = m.read_u8(c + L::ARG_98).wrapping_add(d0 & 1);
    m.write_u8(c + L::ARG_98, v);
    let v = m.read_u8(c + L::ARG_99).wrapping_add(0x7F);
    m.write_u8(c + L::ARG_99, v);
    m.write_u8(c + L::LAYER, 1);
    m.write_u16(t + L::ATTR, L::FINALE_ATTR);
    manual_icons::stop_motion(m, t);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    set_handler(m, t, L::FINALE_RUN);
    finale_run(m)
}

/// Original: `TaskHandler_0846e0+$C4`.
pub fn finale_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let far = m.read_u16(t + L::X) as i16 > L::FINAL_EDGE_X;
    if branch(m, far) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(48);
    anim::step(m, t);
    let p = parent(m, t);
    let done = m.read_u8(p + L::INDEX) == L::FULL;
    if branch(m, done) {
        m.spend(24);
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(20);
    let armed = m.read_u32(t + L::SCRIPT) != L::NONE;
    if taken(m, armed, 16 + 16) {
        hit_with_sound(m, t);
        let dead = fort::dead(m, t);
        if taken(m, dead, 98 + 16) {
            sound::play(m, L::ARMOR_SOUND);
            anim::start(m, t, L::NONE);
            spawner::install(m, t, L::FINALE_LIST);
            return Flow::Return;
        }
    }
    m.spend(16);
    let off = fort::off_left(m, t);
    if taken(m, off, 24) {
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

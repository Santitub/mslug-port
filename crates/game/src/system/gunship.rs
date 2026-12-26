//! Flying gunship: follows a path (`system::path_script`) with its pilot and a
//! hanging gunner. The gunner lets go, falls, brakes near the ground and flies
//! past (or falls with a bomb and rolls). Shot down, the ship falls forwards
//! damaging what it touches and explodes on the ground or in the water.
//!
//! The pilot (`$06E966`) and the mission 5 version (`$06E820`…) are in
//! `system::m5_boss`.
//! Original: `Gunship_*` (`$06E52A`–`$06F160`).

use super::{anim, contact, explosion, fort, hits, items, m5_boss, motion, path_script, platforms, player_ground, rng, shrapnel, slug, soldier, sound, spawner, tasks, turret};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{collision as C, fort::HIT_SOUNDS, gunship as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a);
    m.write_u16(a, v.wrapping_add(d));
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

/// Attributes and layer.
fn attr(m: &mut impl Memory, t: u32, (attr, layer): (u16, u16)) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | layer);
}

fn child(m: &mut impl Memory, t: u32, routine: u32) -> u32 {
    let c = tasks::spawn(m, routine, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

fn set_flag(m: &mut impl Memory, a: u32, bits: u8) {
    let f = m.read_u8(a);
    m.write_u8(a, f | bits);
}

fn clear_flag(m: &mut impl Memory, a: u32, bits: u8) {
    let f = m.read_u8(a);
    m.write_u8(a, f & !bits);
}

/// `v` signed by its facing (positive = bit 0 set).
fn forward(m: &mut impl Memory, t: u32, v: u16) -> u16 {
    let right = m.read_u8(t + L::FACING) & 1 != 0;
    if taken(m, !right, 4) { v.wrapping_neg() } else { v }
}

/// Column and row the original leaves if it does not look at the map; also sets
/// the work area in `a5`.
fn probe_regs(m: &mut impl Machine) -> (u16, u16) {
    let mut r = m.regs();
    r.a[5] = C::SCRATCH_BASE;
    m.set_regs(r);
    (r.d[3] as u16, r.d[4] as u16)
}

/// `$027D50`.
fn move_landing(m: &mut impl Machine, t: u32) -> bool {
    let at = probe_regs(m);
    motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at))
}

/// `$027CEE`.
fn move_free(m: &mut impl Machine, t: u32) -> bool {
    let at = probe_regs(m);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at))
}

/// `$027BC8`.
fn move_falling(m: &mut impl Machine, t: u32) -> bool {
    let (_, row) = probe_regs(m);
    motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row))
}

/// With its parameter set, the scene does not drag it.
fn free_move_by_param(m: &mut impl Memory, t: u32) {
    m.spend(12);
    let go = m.read_u8(t + L::P_FREE_MOVE) != 0;
    if taken(m, go, 16) {
        set_flag(m, t + L::FLAGS_13, L::FREE_MOVE);
    }
}

// --- Nave ---------------------------------------------------------------------

/// Setup (template `$4B`): speed and health by difficulty, the path, and the
/// tail, the pilot and the gunner as children. Original:
/// `Gunship_Tmpl4B_06e52a`.
pub fn spawn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(556);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u16(t + L::PRIO_TIMER, L::PRIO_SHIP);
    slug::add_timer(m, t);
    let k = u32::from(m.read_u8(t + L::P_SPEED) & 3);
    let speeds = m.read_u32(L::SPEEDS + k * 4);
    let v = soldier::by_difficulty(m, t, speeds);
    m.write_u16(t + L::BASE_SPEED, v);
    let h = soldier::by_difficulty(m, t, L::HEALTHS);
    m.write_u16(t + L::HEALTH, h);
    attr(m, t, L::FLY_ATTR);
    m.write_u32(t + L::HITBOX, L::HIT_SHIP);
    m.write_u8(t + L::STATE, 0);
    set_path(m, t);
    let part = child(m, t, L::PART_B);
    m.write_u16(part + L::PART_DY_FIELD, L::PART_DY);
    child(m, t, L::RIDER);
    let g = child(m, t, L::GUNNER);
    for f in [L::P_GUNNER, L::P_FIXED_Y, L::P_FREE_MOVE, L::P_BOMB] {
        let v = m.read_u8(t + f);
        m.write_u8(g + f, v);
    }
    set_handler(m, t, L::RUN);
    run(m)
}

/// Flight along the path; explodes when it ends. Original:
/// `Gunship_Tmpl4B_06e52a+$C0` (`$06E5EA`).
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    free_move_by_param(m, t);
    m.spend(32);
    speed_by_angle(m, t);
    let go = path_script::step_ctx(m, t);
    when(m, t, go, L::DIE);
    m.spend(48 + 16);
    anim::step(m, t);
    let go = fort::hit_side(m, t).is_some();
    if taken(m, go, 88) {
        clear_flag(m, t + L::FLAGS_13, L::HIT);
        anim::start(m, t, L::S_SHIP_HIT);
        fort::hit_sound(m, t, HIT_SOUNDS);
    }
    m.spend(16);
    let go = fort::dead(m, t);
    when(m, t, go, L::ATTACK_INIT);
    ship_cull(m, t)
}

fn ship_cull(m: &mut impl Memory, t: u32) -> Flow {
    m.spend(40);
    let go = items::out_of_view(m, t, Some(L::MARGINS));
    when(m, t, go, L::FREE);
    m.spend(16);
    Flow::Return
}

/// Shot down: by its parameter explodes in place or falls forwards. Original:
/// `Gunship_Attack_06e66c`.
pub fn fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    let mut how = m.read_u8(t + L::P_EXPLODE);
    if taken(m, how == L::RANDOM, 24) {
        how = rng::next(m).0 as u8 & 1;
    }
    m.write_u8(t + L::P_EXPLODE, how);
    m.spend(16);
    if branch(m, how != 0) {
        return die(m);
    }
    sound::play(m, L::FALL_SOUND);
    attr(m, t, L::FALL_ATTR);
    m.write_u32(t + L::ATTACK, L::ATK_SHIP);
    slug::clear_flags13(m, t);
    m.write_u16(t + L::VEL_Y, 0);
    m.write_u16(t + L::ACC_Y, L::FALL_GRAVITY);
    m.spend(148 + 16 + 76);
    let fast = m.read_u16(t + L::SPEED) as i16 > L::FALL_MAX_SPEED;
    taken(m, fast, 4);
    let v = (m.read_u16(t + L::SPEED) as i16).min(L::FALL_MAX_SPEED) as u16;
    let v = forward(m, t, v);
    m.write_u16(t + L::VEL_X, v);
    anim::start(m, t, L::S_SHIP_FALL);
    set_handler(m, t, L::FALL_RUN);
    fall_run(m)
}

/// Original: `Gunship_Attack_06e66c+$8A` (`$06E6F6`).
pub fn fall_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let floor = move_landing(m, t);
    when(m, t, floor, L::DIE);
    m.spend(76 + 16);
    anim::step(m, t);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    let fixed = m.read_u8(t + L::P_FIXED_Y) != 0;
    let low = m.read_u16(t + L::Y) as i16 <= L::WATER_Y as i16;
    if taken(m, fixed, 16) {
        when(m, t, low, L::DIE_WATER);
    }
    ship_cull(m, t)
}

/// Falls into the water: ripples and explodes. Original: `Gunship_Die_06e752`.
pub fn die_in_water(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::Y, L::WATER_Y);
    // Writes the ship's own attribute before copying it to the ripples.
    m.write_u16(t + L::ATTR, L::RING_ATTR);
    child(m, t, L::RING);
    die(m)
}

/// Explodes into pieces and is removed. Original: `Gunship_Die_06e752+$1E`
/// (falls into `Gunship_Free_06e80a`; with `P_EXPLODE` and `P_FIXED_Y` at 0
/// also calls `$0434DC`, which does nothing).
pub fn die(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let burst = m.read_u8(t + L::P_EXPLODE) != 0;
    if !branch(m, burst) {
        m.spend(12);
        let fixed = m.read_u8(t + L::P_FIXED_Y) != 0;
        // `jsr $0434DC` (empty).
        taken(m, !fixed, 16 + 16);
    }
    m.spend(368);
    attr(m, t, L::DIE_ATTR);
    sound::play(m, L::DIE_SOUND);
    child(m, t, L::EXPLOSION);
    spawner::install(m, t, L::DIE_FX);
    child(m, t, L::PIECES[0]);
    let c = child(m, t, L::PIECES[0]);
    let f = m.read_u8(c + L::FACING);
    m.write_u8(c + L::FACING, f ^ 1);
    child(m, t, L::PIECES[1]);
    child(m, t, L::PIECES[2]);
    m5_boss::carrier_free(m)
}

/// Piece `k` of the ship. Original: `Gunship_WreckPiece_06edfc` (three
/// entradas).
pub fn piece(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(80 + if k == 2 { 36 } else { 46 });
    anim::start(m, t, L::S_PIECES[k]);
    attr(m, t, L::PIECE_ATTR);
    anim::alloc_entry(m, t, L::GFX);
    shrapnel::slow(m)
}

/// Flash released by the path. Original: `Gunship_Shell_06ee4e`.
pub fn shell(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::alloc_entry(m, t, L::SHELL_GFX);
    anim::start(m, t, L::S_SHELL);
    set_handler(m, t, L::SHELL_RUN);
    shell_run(m)
}

/// Original: `Gunship_Shell_06ee4e+$1C` (`$06EE6A`).
pub fn shell_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::FINISH);
    m.spend(16);
    Flow::Return
}

// --- Gunner ------------------------------------------------------------------

/// Setup of the gunner, hanging from the ship. Original:
/// `Gunship_Gunner_06e9c0`.
pub fn gunner(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36 + 296);
    set_flag(m, t + L::FLAGS_6B, L::FLAG_6B_BIT4);
    let mut k = m.read_u8(t + L::P_GUNNER);
    if taken(m, k == L::RANDOM, 16) {
        k = rng::next(m).0 as u8;
    }
    m.write_u8(t + L::P_GUNNER, k & 1);
    anim::alloc_entry(m, t, L::GUNNER_GFX);
    m.write_u16(t + L::PRIO_TIMER, L::PRIO_GUNNER);
    slug::add_timer(m, t);
    let v = soldier::by_difficulty(m, t, L::GUNNER_SPEEDS);
    m.write_u16(t + L::SPEED, v);
    attr(m, t, L::GUNNER_ATTR);
    m.write_u32(t + L::HITBOX, L::HIT_GUNNER);
    let h = soldier::by_difficulty(m, t, L::GUNNER_HEALTHS);
    m.write_u16(t + L::HEALTH, h);
    anim::start(m, t, L::S_HANG);
    set_handler(m, t, L::GUNNER_RUN);
    gunner_run(m)
}

/// Hanging until the ship's path releases him. Original:
/// `Gunship_Gunner_06e9c0+$86` (`$06EA46`).
pub fn gunner_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    m5_boss::copy_parent(m, t);
    hang_offset(m, t);
    anim::step(m, t);
    let go = released(m, t);
    when(m, t, go, L::RELEASE);
    hang_tail(m, t)
}

/// If the ship ends or leaves the view, so does he.
fn hang_tail(m: &mut impl Memory, t: u32) -> Flow {
    m.spend(32 + 40);
    let p = owner(m, t);
    let go = m.read_u8(p + L::STATE) == L::ST_GONE;
    when(m, t, go, L::FINISH);
    let go = items::out_of_view(m, t, Some(L::MARGINS));
    when(m, t, go, L::FINISH);
    m.spend(16);
    Flow::Return
}

/// Comes loose. Original: `Gunship_GunnerAim_06ea96`.
pub fn release(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_RELEASE);
    set_handler(m, t, L::RELEASE_RUN);
    release_run(m)
}

/// Original: `Gunship_GunnerAim_06ea96+$12` (`$06EAA8`).
pub fn release_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    m5_boss::copy_parent(m, t);
    hang_offset(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 40) {
        let bomb = m.read_u8(t + L::P_BOMB) != 0;
        let h = if taken(m, bomb, 28) { L::BOMB } else { L::DROP };
        set_handler(m, t, h);
    }
    m.spend(10);
    hang_tail(m, t)
}

/// Original: `Gunship_GunnerFire_06ead2`.
pub fn drop_down(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    attr(m, t, L::GUNNER_ATTR);
    m.write_u16(t + L::ACC_Y, L::GUNNER_GRAVITY);
    anim::start(m, t, L::S_DROP);
    set_handler(m, t, L::DROP_RUN);
    drop_run(m)
}

/// Original: `Gunship_GunnerFire_06ead2+$2E` (`$06EB00`).
pub fn drop_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    move_landing(m, t);
    let go = near_stop(m, t, &L::STOPS_A);
    when(m, t, go, L::BRAKE);
    m.spend(16);
    anim::step(m, t);
    flying_tail(m, t)
}

/// Damages whoever he touches and explodes with the hit, or when out of health.
/// Original: `Gunship_GunnerFire_06ead2+$48` (`$06EB1A`).
fn flying_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(32 + 16 + 16);
    hits::run_attack_list(m, t);
    let go = m.read_u8(t + L::FLAGS_13) & L::SPENT != 0;
    when(m, t, go, L::EXPLODE);
    let go = fort::hit_side(m, t).is_some();
    if taken(m, go, 52) {
        clear_flag(m, t + L::FLAGS_13, L::HIT);
        fort::hit_sound(m, t, HIT_SOUNDS);
    }
    let go = fort::dead(m, t);
    if taken(m, go, 48) {
        sound::play(m, L::GUNNER_DIE_SOUND);
        set_handler(m, t, L::EXPLODE);
    }
    gunner_cull(m, t)
}

fn gunner_cull(m: &mut impl Memory, t: u32) -> Flow {
    m.spend(40);
    let go = items::out_of_view_seen(m, t, Some(L::MARGINS));
    when(m, t, go, L::FINISH);
    m.spend(16);
    Flow::Return
}

/// Brakes the fall. Original: `Gunship_Hitbox_06eb84+$4C` (`$06EBD0`).
pub fn brake(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(122);
    m.write_u32(t + L::CONTACT, L::CONTACT_TABLE);
    let v = (m.read_u16(t + L::VEL_Y) as i16 >> 4).wrapping_neg();
    m.write_u16(t + L::ACC_Y, v as u16);
    anim::start(m, t, L::S_RUN);
    set_handler(m, t, L::BRAKE_RUN);
    brake_run(m)
}

/// Original: `Gunship_Hitbox_06eb84+$72` (`$06EBF6`).
pub fn brake_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    free_move_by_param(m, t);
    m.spend(48 + 42);
    move_free(m, t);
    contact::touch_players(m, t);
    let go = near_stop(m, t, &L::STOPS_B);
    when(m, t, go, L::CRUISE);
    limit_speed(m, t);
    anim::step(m, t);
    flying_tail(m, t)
}

/// Goes on at the same height. Original: `Gunship_GunnerIdle_06ec2c`.
pub fn cruise(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    m.write_u16(t + L::VEL_Y, 0);
    m.write_u16(t + L::ACC_Y, 0);
    set_handler(m, t, L::CRUISE_RUN);
    cruise_run(m)
}

/// Original: `Gunship_GunnerIdle_06ec2c+$E` (`$06EC3A`).
pub fn cruise_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(74);
    move_free(m, t);
    contact::touch_players(m, t);
    limit_speed(m, t);
    anim::step(m, t);
    flying_tail(m, t)
}

/// Raises or lowers the drawing by `LIFT` around the animation: the collision
/// box goes lower.
fn step_lifted(m: &mut impl Machine, t: u32) {
    let d = m.read_u16(t + L::LIFT);
    add16(m, t + L::Y, d);
    anim::step(m, t);
    let d = m.read_u16(t + L::LIFT);
    add16(m, t + L::Y, d.wrapping_neg());
}

/// Falls with the bomb. Original: `Gunship_GunnerFireB_06ec54`.
pub fn bomb(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(188);
    attr(m, t, L::GUNNER_ATTR);
    m.write_u16(t + L::ACC_Y, L::GUNNER_GRAVITY);
    m.write_u32(t + L::ATTACK, L::ATK_BOMB);
    m.write_u32(t + L::HITBOX, L::HIT_BOMB);
    m.write_u16(t + L::LIFT, L::BOMB_LIFT);
    add16(m, t + L::Y, L::BOMB_LIFT.wrapping_neg());
    anim::start(m, t, L::S_BOMB);
    set_handler(m, t, L::BOMB_RUN);
    bomb_run(m)
}

/// On touching ground undoes the step, repeats it without resting on it and
/// goes on to roll. Original: `Gunship_GunnerFireB_06ec54+$4A` (`$06EC9E`).
pub fn bomb_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    let vy = m.read_u16(t + L::VEL_Y);
    m.write_u16(t + L::SAVED_VEL_Y, vy);
    let y = m.read_u16(t + L::Y);
    m.write_u16(t + L::SAVED_Y, y);
    let sub = m.read_u8(t + L::SUB_Y);
    m.write_u8(t + L::SAVED_SUB_Y, sub);
    m.spend(64);
    let floor = move_falling(m, t);
    if taken(m, floor, 116) {
        m.write_u16(t + L::ACC_Y, L::GUNNER_GRAVITY);
        m.write_u16(t + L::VEL_Y, vy);
        m.write_u16(t + L::Y, y);
        m.write_u8(t + L::SUB_Y, sub);
        move_free(m, t);
        set_handler(m, t, L::ROLL);
    }
    step_lifted(m, t);
    bomb_tail(m, t)
}

/// Explodes on damaging someone or on any hit. Original:
/// `Gunship_GunnerFireB_06ec54+$A0` (`$06ECF4`).
fn bomb_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(32 + 16);
    hits::run_attack_list(m, t);
    let go = m.read_u8(t + L::FLAGS_13) & L::SPENT != 0;
    when(m, t, go, L::EXPLODE_LIFTED);
    let go = fort::hit_side(m, t).is_some();
    if taken(m, go, 48) {
        sound::play(m, L::GUNNER_DIE_SOUND);
        set_handler(m, t, L::EXPLODE_LIFTED);
    }
    gunner_cull(m, t)
}

/// Rolls: other boxes and the height of the drawing. Original:
/// `Gunship_GunnerReload_06ed42`.
pub fn roll(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(164);
    let d = m.read_u16(t + L::LIFT);
    add16(m, t + L::Y, d);
    m.write_u32(t + L::ATTACK, L::ATK_ROLL);
    m.write_u32(t + L::HITBOX, L::HIT_ROLL);
    m.write_u16(t + L::LIFT, L::ROLL_LIFT);
    add16(m, t + L::Y, L::ROLL_LIFT.wrapping_neg());
    m.write_u16(t + L::ACC_Y, L::GUNNER_GRAVITY);
    anim::start(m, t, L::S_RUN);
    set_handler(m, t, L::ROLL_RUN);
    roll_run(m)
}

/// Original: `Gunship_GunnerReload_06ed42+$3E` (`$06ED80`).
pub fn roll_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    free_move_by_param(m, t);
    m.spend(16 + 90);
    let go = move_falling(m, t);
    when(m, t, go, L::GROUND);
    limit_speed(m, t);
    step_lifted(m, t);
    bomb_tail(m, t)
}

/// Once on the ground, follows it. Original: `Gunship_GunnerWait_06edbc`.
pub fn ground(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    m.write_u16(t + L::ACC_Y, 0);
    m.write_u16(t + L::VEL_Y, 0);
    set_handler(m, t, L::GROUND_RUN);
    ground_run(m)
}

/// Original: `Gunship_GunnerWait_06edbc+$E` (`$06EDCA`).
pub fn ground_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    free_move_by_param(m, t);
    m.spend(106);
    probe_regs(m);
    player_ground::move_ground(m, t);
    limit_speed(m, t);
    step_lifted(m, t);
    bomb_tail(m, t)
}

/// Explodes where the drawing is. Original: `Gunship_Explode_06ee82`.
pub fn explode_lifted(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    let d = m.read_u16(t + L::LIFT);
    add16(m, t + L::Y, d);
    explode(m)
}

/// Original: `Gunship_Explode_06ee82+$8` (`$06EE8A`).
pub fn explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    attr(m, t, L::GUNNER_DIE_ATTR);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    explosion::start(m, L::EXPLOSION_KIND)
}

// --- Auxiliares -------------------------------------------------------------------

/// Path by parameter. Original: `Gunship_SetPathByParam98_06eeae`.
pub fn set_path(m: &mut impl Memory, t: u32) {
    m.spend(120);
    let k = u32::from(m.read_u8(t + L::P_PATH) & 7);
    let s = m.read_u32(L::PATHS + k * 4);
    m.write_u32(t + L::PATH, s);
    m.write_u16(t + L::PATH_DIST, 0);
    m.write_u8(t + L::PATH_FRAC, 0);
}

/// Sound of the ship by its height and facing (requested by the path).
/// Original: `Gunship_HeightClass_06eece`.
pub fn height_sound(m: &mut impl Memory, t: u32) {
    m.spend(24 + 16 + 70);
    let y = m.read_u16(t + L::Y) as i16;
    let k = if branch(m, y > L::HIGH_Y) {
        2
    } else {
        m.spend(12);
        u32::from(!taken(m, y <= L::MID_Y, 4))
    };
    let right = m.read_u8(t + L::FACING) & 1 != 0;
    let k = k + if taken(m, right, 8) { 3 } else { 0 };
    let s = m.read_u16(L::HEIGHT_SOUNDS + k * 2);
    sound::play(m, s);
}

/// Vertical shake of 4 frames. Original: `Gunship_AddDepthOffset_06ef10`.
pub fn shake(m: &mut impl Memory, t: u32) {
    m.spend(90);
    let k = u32::from(m.read_u8(L::FRAME_COUNT) & 3);
    let d = m.read_u16(L::SHAKE + k * 2);
    add16(m, t + L::Y, d);
}

/// Places the gunner where he hangs by the ship's pose. Original:
/// `Gunship_CrewOffsetByParent7D_06ef2c`.
pub fn hang_offset(m: &mut impl Memory, t: u32) {
    m.spend(150 + 28);
    let p = owner(m, t);
    let row = L::GUNNER_OFFSETS + u32::from(m.read_u8(p + L::POSE) & 7) * 8;
    let layer = m.read_u16(row + 4);
    add16(m, t + L::ATTR, layer);
    let dy = m.read_u16(row + 2);
    add16(m, t + L::Y, dy);
    let dx = m.read_u16(row);
    let right = m.read_u8(t + L::FACING) & 1 != 0;
    let dx = if taken(m, right, 4) { dx.wrapping_neg() } else { dx };
    add16(m, t + L::X, dx);
}

/// Has the ship released the gunner yet? Original:
/// `Gunship_ParentFlag7F_06ef66` (C).
pub fn released(m: &mut impl Memory, t: u32) -> bool {
    m.spend(32 + 36);
    let p = owner(m, t);
    let free = m.read_u8(p + L::HOLD_GUNNER) == 0;
    branch(m, free)
}

/// Is it within `STOP_HEIGHT` of the ground? Goes down 8 pixels at a time
/// looking at the map; the ground is the first non-empty tile that is "soft" or
/// solid. Original: `Gunship_InScreen_06ef80` (C).
pub fn near_floor(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16 + 28 + 36);
    let y = m.read_u16(t + L::Y);
    let mut at = y;
    loop {
        m.spend(12);
        if branch(m, (at as i16) < L::SCAN_MIN_Y) {
            break;
        }
        m.spend(72);
        let x = m.read_u16(t + L::X);
        let kind = turret::kind_at(m, t, x, at);
        if !branch(m, kind == 0) {
            m.spend(12);
            if branch(m, kind & L::KIND_MASK == 0) {
                break;
            }
            m.spend(8);
            if !branch(m, kind & L::KIND_MASK != L::KIND_SOLID) {
                break;
            }
        }
        at = at.wrapping_sub(L::SCAN_STEP);
    }
    let far = y.wrapping_sub(at) as i16 > m.read_u16(t + L::STOP_HEIGHT) as i16;
    !branch(m, far)
}

/// Is it below its fixed Y? Original: `Gunship_BelowY_06efd0` (C; both Ys in
/// `d2` and `d3`).
pub fn below_y(m: &mut impl Memory, t: u32, first: u16, other: u16) -> bool {
    m.spend(16 + 12 + 36);
    let other_y = m.read_u8(t + L::P_FIXED_Y) != 1;
    let y = if taken(m, other_y, 4) { other } else { first };
    let below = y as i16 > m.read_u16(t + L::Y) as i16;
    branch(m, below)
}

/// Has it reached the height in `stops` for its class? (a fixed Y if its
/// parameter says so; otherwise, above the ground). Original:
/// `Gunship_InScreenByMode_06eff0` y `Gunship_InScreenByModeB_06f020` (C).
pub fn near_stop(m: &mut impl Memory, t: u32, stops: &[(u16, u16, u16); 2]) -> bool {
    m.spend(28 + 12);
    let k = m.read_u8(t + L::P_GUNNER) != 0;
    taken(m, k, 12);
    let (height, first, other) = stops[usize::from(k)];
    let fixed = m.read_u8(t + L::P_FIXED_Y) != 0;
    if branch(m, fixed) {
        return below_y(m, t, first, other);
    }
    m.spend(22);
    m.write_u16(t + L::STOP_HEIGHT, height);
    near_floor(m, t)
}

/// On reaching its speed stops accelerating, and on ceasing to fall stays at
/// that height. The comparison is unsigned and with the sign of the speed
/// reversed, so as soon as it moves forwards it counts as reached. Original:
/// `Gunship_SpeedReached_06f050`.
pub fn limit_speed(m: &mut impl Memory, t: u32) {
    m.spend(28 + 12 + 16 + 16);
    let right = m.read_u8(t + L::FACING) & 1 != 0;
    let v = m.read_u16(t + L::VEL_X);
    let v = if taken(m, right, 4) { v.wrapping_neg() } else { v };
    let max = m.read_u16(t + L::SPEED);
    if taken(m, v >= max, 28 + 24) {
        let v = forward(m, t, max);
        m.write_u16(t + L::VEL_X, v);
        m.write_u16(t + L::ACC_X, 0);
    }
    let go = m.read_u16(t + L::VEL_Y) as i16 >= 0;
    if taken(m, go, 24) {
        m.write_u16(t + L::ACC_Y, 0);
        m.write_u16(t + L::VEL_Y, 0);
    }
}

/// Speed along the path: the base by a factor of the heading. Original:
/// `Gunship_SpeedByAngle_06f094`.
pub fn speed_by_angle(m: &mut impl Memory, t: u32) {
    m.spend(206);
    let k = u32::from(m.read_u8(t + L::ANGLE) >> 3);
    let f = m.read_u16(L::ANGLE_SPEEDS + k * 2) as i16;
    let v = m.read_u16(t + L::BASE_SPEED) as i16;
    m.write_u16(t + L::SPEED, ((i32::from(f) * i32::from(v)) >> 8) as u16);
}

/// X acceleration = speed / 2^`shift` in its facing (requested by the path).
/// Original: `Gunship_SpeedDiv128_06f10c` (7) y `Gunship_SpeedDiv16_06f124`
/// (4).
pub fn accel_from_speed(m: &mut impl Memory, t: u32, shift: u32) {
    m.spend(28 + if shift == 7 { 48 } else { 42 });
    let a = (m.read_u16(t + L::SPEED) as i16 >> shift) as u16;
    let a = forward(m, t, a);
    m.write_u16(t + L::ACC_X, a);
}

/// Creates the flash behind the ship. Returns the task. Original:
/// `Gunship_SpawnShell_06f13c`.
pub fn spawn_shell(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(68 + 28);
    let c = child(m, t, L::SHELL);
    let right = m.read_u8(t + L::FACING) & 1 != 0;
    let dx = if taken(m, right, 4) { L::SHELL_DX.wrapping_neg() } else { L::SHELL_DX };
    add16(m, c + L::X, dx);
    c
}

//! Patrolling tank: goes back and forth along its route (`RANGE` either side of
//! `$88`) with the engine sounding, stops now and then (wait and tracks by
//! difficulty), releases bursts of debris and, when hit, sparks (harder with
//! heavy weapons). Out of health, fires a last flash, is left a wreck and
//! bursts in smoke. It has a piece that follows it (`boss_part`) and the dust
//! of the tracks.
//!
//! Includes its effects (falling gunner, piece with turret, flash, spark) and
//! the calls of its scripts (turret cells, debris, smokes, sniper…).
//!
//! Original: `GroundNest_Tmpl32_0619ca` … `LateProp_TakeHitB_062084`,
//! `JmpScheduler_0620a0`, `Rts_0620a6`, `Jsr5B6ThenJmpScheduler_0620a8`,
//! `TurretCar_SetHP_0620b6`, `TurretCar_Gunner_0620da`, `Sniper_Flash_0625da`,
//! `Sniper_Spark_06263a` and the helpers `Facing_SignDelta_0626b8` …
//! `LateProp_SpawnChildD_062910` (`asm/props/late_props_turrets_05e000.s` and
//! `asm/enemies/soldiers/sniper_camper_mortar_062008.s`), with
//! `Attack_IsHeavyType_05e844`.

use super::{anim, collision, contact, fort, gun_platform, hits, items, manual_icons, motion, pickup, platforms, scroll, slug, sound, soldier, spawner, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{tank as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a);
    m.write_u16(a, v.wrapping_add(d));
}

fn clear8(m: &mut impl Memory, a: u32, bit: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v & !bit);
}

fn facing_left(m: &mut impl Memory, t: u32) -> bool {
    m.read_u8(t + L::FACING) & 1 != 0
}

fn layer(m: &mut impl Memory, t: u32, attr: u16, bits: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | bits);
}

/// Creates child `handler` at `t`'s position.
fn spawn_here(m: &mut impl Memory, t: u32, handler: u32) -> u32 {
    let c = tasks::spawn(m, handler, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

/// Attack of a heavy class? Original: `Attack_IsHeavyType_05e844` (C).
pub fn heavy_attack(m: &mut impl Memory, t: u32) -> bool {
    let class = m.read_u8(t + L::ATTACK_CLASS);
    m.spend(36);
    L::HEAVY.into_iter().any(|h| {
        m.spend(16);
        branch(m, class == h)
    })
}

/// `d` with the sign of the facing (positive facing left). Original:
/// `Facing_SignDelta_0626b8`.
fn sign_by_facing(m: &mut impl Memory, t: u32, d: u16) -> u16 {
    m.spend(16);
    let left = facing_left(m, t);
    let left = branch(m, left);
    m.spend(if left { 36 } else { 40 });
    if left { d } else { d.wrapping_neg() }
}

/// Is it facing away from its direction of travel? Original:
/// `Facing_Matches77_0626d8` (C).
fn facing_against(m: &mut impl Memory, t: u32) -> bool {
    m.spend(24 + 36);
    let against = m.read_u8(t + L::FACING) != m.read_u8(t + L::DIR);
    branch(m, against)
}

/// Has it reached the end of the route in its direction of travel? Original:
/// `LateProp_XPastThreshold_0626f0` (with `Facing_SignDelta77_0626d0`).
fn at_end(m: &mut impl Memory, t: u32) -> bool {
    m.spend(32 + 26 + 32);
    let x = m.read_u16(t + L::X);
    let range = m.read_u16(t + L::RANGE);
    let back = m.read_u8(t + L::DIR) & 1 == 0;
    branch(m, !back);
    m.spend(if back { 40 } else { 36 });
    if branch(m, back) {
        x < L::TURN_MARGIN.wrapping_neg().wrapping_add(range)
    } else {
        L::TURN_MARGIN.wrapping_add(range) < x
    }
}

/// Countdown to the next stop (only once left of `STOP_X`). Original:
/// `LateProp_StepX_062710` (C).
fn stop_due(m: &mut impl Memory, t: u32) -> bool {
    m.spend(12);
    let n = m.read_u16(t + L::TIMER);
    m.write_u16(t + L::TIMER, n.wrapping_sub(1));
    let far = m.read_u16(t + L::X) as i16 > L::STOP_X;
    let wait = branch(m, n as i16 > 1) || {
        m.spend(16);
        branch(m, far)
    };
    m.spend(if wait { 36 } else { 48 });
    if wait {
        return false;
    }
    m.write_u16(t + L::TIMER, 0);
    true
}

/// Track boxes by the distance covered (every 16 frames, up to the fourth).
/// Original: `LateProp_ClampX_062732`.
fn tracks_step(m: &mut impl Memory, t: u32) {
    m.spend(50 + 72);
    let n = m.read_u16(t + L::TRACK_TICKS);
    m.write_u16(t + L::TRACK_TICKS, n.wrapping_add(1));
    taken(m, n >> 4 > 3, 4);
    let k = u32::from((n >> 4).min(3)) * 4;
    let table = m.read_u32(t + L::TRACK_TABLE);
    let v = m.read_u32(table + k);
    m.write_u32(t + L::TRACKS, v);
}

/// Wait over and some player ahead: time to stop. Original:
/// `LateProp_StepAnim_062758` (C).
fn idle_due(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16);
    let w = m.read_u16(t + L::WAIT);
    if !branch(m, w as i16 <= 0) {
        m.spend(48);
        m.write_u16(t + L::WAIT, w - 1);
        return false;
    }
    m.spend(32);
    !pickup::any_player_ahead_timed(m, t)
}

/// Setup, variant `k` (0 normal, 1 with the second cell list, 2 without cells):
/// to the ground, graphics, health and wait by difficulty, boxes, following
/// piece and dust; then starts. Original: `GroundNest_Tmpl32_0619ca` (and its
/// entries `+$0C` / `+$1A`).
pub fn start(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend((if k == 2 { 24 } else { 34 }) + 48 + 396);
    m.write_u8(t + L::NO_CELLS, u8::from(k == 2));
    m.write_u8(t + L::ALT_CELLS, u8::from(k == 1));
    collision::snap_to_ground(m, t);
    manual_icons::stop_motion(m, t);
    let big = m.read_u8(t + L::BIG_GFX) != 0;
    m.spend(if big { 8 + 4 } else { 10 });
    anim::alloc_entry(m, t, L::GFX[usize::from(big)]);
    m.write_u16(t + L::SPRITE_W, L::SPRITE_W_INIT);
    slug::add_timer(m, t);
    layer(m, t, L::INIT_ATTR, L::INIT_LAYER);
    let hp = soldier::by_difficulty(m, t, L::HP_BY_DIFF);
    m.write_u16(t + L::HP, hp);
    let n = soldier::by_difficulty(m, t, L::TIMER_BY_DIFF);
    m.write_u16(t + L::TIMER, n);
    m.write_u32(t + L::HITBOX, L::HITBOX_INIT);
    m.write_u32(t + L::CONTACT, L::CONTACT_INIT);
    m.write_u16(t + L::RANGE, L::RANGE_INIT);
    m.write_u8(t + L::DIR, 0);
    let part = spawn_here(m, t, L::PART);
    m.write_u16(part + L::PART_DY, 0);
    spawn_here(m, t, L::DUST);
    let f = m.read_u8(t + L::FLAGS_6B);
    m.write_u8(t + L::FLAGS_6B, f | L::FLAG_6B_BIT2);
    m.write_u32(t + L::ATTACKS, L::ATTACKS_INIT);
    drive(m)
}

/// Moving in its direction (forwards or in reverse by its facing). Original:
/// `LateProp_Init_061aa2`.
pub fn drive(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let piece = m.read_u8(t + L::PIECE) != 0;
    if branch(m, piece) {
        return hit(m);
    }
    m.spend(52 + 16 + 84);
    sound::play(m, L::SND_ENGINE);
    manual_icons::stop_motion(m, t);
    let against = facing_against(m, t);
    branch(m, against);
    m.spend(if against { 44 } else { 54 });
    let (script, v, table) = if against { L::DRIVE_BACK } else { L::DRIVE_FWD };
    anim::start(m, t, script);
    let left = facing_left(m, t);
    let v = if taken(m, left, 4) { v.wrapping_neg() } else { v };
    m.write_u32(t + L::TRACK_TABLE, table);
    m.write_u16(t + L::VEL_X, v);
    m.write_u16(t + L::TRACK_TICKS, 0);
    tracks_step(m, t);
    set_handler(m, t, L::DRIVE_LOOP);
    drive_loop(m)
}

/// Original: `LateProp_Init_061aa2+$72`.
pub fn drive_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    contact::touch_players(m, t);
    let go = motion::walk_c(m, t);
    when(m, t, go, L::BRAKE);
    m.spend(32);
    anim::step(m, t);
    let go = at_end(m, t);
    when(m, t, go, L::TURN);
    m.spend(16);
    let go = stop_due(m, t);
    when(m, t, go, L::BRAKE);
    m.spend(16);
    let go = idle_due(m, t);
    when(m, t, go, L::BRAKE);
    m.spend(42);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    take_hit(m)
}

/// Stopped: wait and tracks by difficulty. Original: `LateProp_Idle_061b6a`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(220);
    sound::play(m, L::SND_ENGINE);
    let w = soldier::by_difficulty(m, t, L::WAIT_BY_DIFF);
    m.write_u16(t + L::WAIT, w);
    let k = u32::from(soldier::by_difficulty(m, t, L::TRACKS_BY_DIFF) & 3) * 4;
    let v = m.read_u32(L::IDLE_TRACKS + k);
    m.write_u32(t + L::TRACKS, v);
    anim::start(m, t, L::IDLE_SCRIPT);
    set_handler(m, t, L::IDLE_LOOP);
    idle_loop(m)
}

/// Original: `LateProp_Idle_061b6a+$4A`.
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::HIT_R);
    m.spend(94);
    // Without checking for a hit: the sound uses the last attack class every
    // frame (quirk of the original).
    clear8(m, t + L::FLAGS2, L::HIT);
    fort::hit_sound(m, t, L::HIT_SOUNDS);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    hp_check(m)
}

/// Shaking (also on starting as a piece). Original: `LateProp_Hit_061bf2`.
pub fn hit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::HIT_SCRIPT);
    set_handler(m, t, L::HIT_LOOP);
    hit_loop(m)
}

/// Original: `LateProp_Hit_061bf2+$12`.
pub fn hit_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 40) {
        set_handler(m, t, L::PIECE_R);
        let piece = m.read_u8(t + L::PIECE) != 0;
        when(m, t, piece, L::HIT_R);
    }
    m.spend(16 + 16 + 10);
    let go = stop_due(m, t);
    when(m, t, go, L::PIECE_IDLE);
    let go = idle_due(m, t);
    when(m, t, go, L::IDLE);
    take_hit(m)
}

/// Reverses the direction of travel and brakes. Original:
/// `LateProp_Rts_061c4e`.
pub fn turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let d = m.read_u8(t + L::DIR);
    m.write_u8(t + L::DIR, d ^ 1);
    brake(m)
}

/// Braking: script by the direction of the speed, and deceleration of 1/32 of
/// it. Original: `LateProp_Die_061c54`.
pub fn brake(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28 + 8 + 120);
    let v = m.read_u16(t + L::VEL_X);
    let left = facing_left(m, t);
    let ahead = if taken(m, left, 4) { v.wrapping_neg() } else { v };
    let (script, table) = if branch(m, ahead as i16 > 0) {
        m.spend(40);
        (L::BRAKE_SCRIPTS[1], L::TRACKS_BACK)
    } else {
        m.spend(50);
        (L::BRAKE_SCRIPTS[0], L::TRACKS_FWD)
    };
    anim::start(m, t, script);
    m.write_u32(t + L::TRACK_TABLE, table);
    let v = m.read_u16(t + L::VEL_X) as i16 >> 5;
    m.write_u16(t + L::TRACK_TICKS, 0);
    m.write_u16(t + L::ACC_X, (v as u16).wrapping_neg());
    sound::stop(m, L::SND_ENGINE);
    set_handler(m, t, L::BRAKE_LOOP);
    brake_loop(m)
}

/// Original: `LateProp_Die_061c54+$64`.
pub fn brake_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    contact::touch_players(m, t);
    motion::walk_c(m, t);
    // Stopped: no longer decelerates (the later comparison decides nothing).
    let acc = m.read_u16(t + L::ACC_X);
    let still = m.read_u16(t + L::VEL_X) == 0;
    if taken(m, acc != 0, 12) && taken(m, still, 32) {
        m.write_u16(t + L::ACC_X, 0);
        taken(m, acc as i16 >= 0, 10);
    }
    m.spend(32 + 26);
    tracks_step(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::HIT_R);
    stop_due(m, t);
    take_hit(m)
}

/// Start as a piece: in its direction, accelerating. Original:
/// `LateProp_Piece_061d04`.
pub fn piece(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let stop = stop_due(m, t);
    if branch(m, stop) {
        return piece_idle(m);
    }
    m.spend(12);
    let whole = m.read_u8(t + L::PIECE) != 0;
    if branch(m, whole) {
        return hit(m);
    }
    m.spend(16 + 16 + 56);
    let against = facing_against(m, t);
    branch(m, against);
    m.spend(if against { 40 } else { 50 });
    let (script, v) = if against {
        (L::PIECE_SCRIPTS[1], 0x100u16)
    } else {
        (L::PIECE_SCRIPTS[0], 0xFF00)
    };
    anim::start(m, t, script);
    let left = facing_left(m, t);
    let v = if taken(m, left, 4) { v.wrapping_neg() } else { v };
    m.write_u16(t + L::ACC_X, (v as i16 >> 5) as u16);
    set_handler(m, t, L::PIECE_LOOP);
    piece_loop(m)
}

/// Original: `LateProp_Piece_061d04+$54`.
pub fn piece_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    contact::touch_players(m, t);
    motion::walk_c(m, t);
    m.spend(42);
    let go = anim::step(m, t);
    when(m, t, go, L::DRIVE);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    take_hit(m)
}

/// Still before the bursts. Original: `LateProp_PieceIdle_061d84`.
pub fn piece_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::PIECE_IDLE_SCRIPT);
    set_handler(m, t, L::PIECE_IDLE_LOOP);
    piece_idle_loop(m)
}

/// Original: `LateProp_PieceIdle_061d84+$12`.
pub fn piece_idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    m.spend(10);
    let go = anim::step(m, t);
    when(m, t, go, L::VOLLEY_START);
    take_hit_b(m)
}

/// Number of bursts by difficulty. Original: `LateProp_RngHP_061db6`.
pub fn volley_start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let n = soldier::by_difficulty(m, t, L::VOLLEYS_BY_DIFF);
    m.write_u8(t + L::VOLLEYS, n as u8);
    volley(m)
}

/// A burst (the short one if several are left and little time); at the end of
/// the bursts, shaking and a new wait. Original: `LateProp_Debris_061dc6`.
pub fn volley(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64 + 28);
    let n = soldier::by_difficulty(m, t, L::VOLLEY_TIMER_BY_DIFF);
    m.write_u16(t + L::TIMER, n);
    let several = m.read_u8(t + L::VOLLEYS) as i8 > 1;
    let short = !branch(m, !several) && {
        m.spend(16);
        !branch(m, n as i16 > L::VOLLEY_SHORT)
    };
    m.spend(if short { 46 } else { 36 });
    anim::start(m, t, L::VOLLEY_SCRIPTS[usize::from(short)]);
    set_handler(m, t, L::VOLLEY_LOOP);
    volley_loop(m)
}

/// Original: `LateProp_Debris_061dc6+$46`.
pub fn volley_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    m.spend(16 + 10);
    let done = anim::step(m, t);
    let none = m.read_u8(t + L::VOLLEYS) as i8 <= 0;
    if taken(m, done, 16) && taken(m, none, 76) {
        set_handler(m, t, L::HIT_R);
        let n = soldier::by_difficulty(m, t, L::TIMER_BY_DIFF);
        m.write_u16(t + L::TIMER, n);
    }
    let left = m.read_u8(t + L::VOLLEYS) as i8 > 0;
    if taken(m, left, 28) {
        let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
        m.write_u16(t + L::TIMER, n);
        if taken(m, n as i16 <= 0, 28) {
            let v = m.read_u8(t + L::VOLLEYS).wrapping_sub(1);
            m.write_u8(t + L::VOLLEYS, v);
            when(m, t, v as i8 > 0, L::VOLLEY);
        }
    }
    take_hit_b(m)
}

/// Spark from a light hit. Original: `LateProp_Spark_061e72`.
pub fn spark(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    sound::stop(m, L::SND_ENGINE);
    clear8(m, t + L::FLAGS2, L::HIT);
    manual_icons::stop_motion(m, t);
    anim::start(m, t, L::SPARK_SCRIPT);
    set_handler(m, t, L::SPARK_LOOP);
    spark_loop(m)
}

/// Original: `LateProp_Spark_061e72+$28`.
pub fn spark_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    m.spend(26);
    let go = anim::step(m, t);
    when(m, t, go, L::PIECE_R);
    stop_due(m, t);
    take_hit(m)
}

/// Spark from a heavy hit. Original: `LateProp_SparkHit_061ebe`.
pub fn spark_heavy(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    clear8(m, t + L::FLAGS2, L::HIT);
    manual_icons::stop_motion(m, t);
    sound::stop(m, L::SND_ENGINE);
    anim::start(m, t, L::SPARK_HEAVY_SCRIPT);
    set_handler(m, t, L::SPARK_HEAVY_LOOP);
    spark_heavy_loop(m)
}

/// Original: `LateProp_SparkHit_061ebe+$28`.
pub fn spark_heavy_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    m.spend(32 + 10);
    let go = anim::step(m, t);
    when(m, t, go, L::PIECE_R);
    stop_due(m, t);
    let go = fort::hit_side(m, t).is_some();
    if taken(m, go, 52) {
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        clear8(m, t + L::FLAGS2, L::HIT);
    }
    hp_check(m)
}

fn gone_if_out(m: &mut impl Memory, t: u32) {
    m.spend(40 + 16);
    let go = items::out_of_view(m, t, Some(L::VIEW_MARGINS));
    when(m, t, go, L::GONE);
}

/// Last shot: flash in front of the cannon and its script. Original:
/// `LateProp_Shot_061f26`.
pub fn shot(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(176);
    manual_icons::stop_motion(m, t);
    let c = spawn_here(m, t, L::SHOT_FLASH);
    let dx = sign_by_facing(m, t, L::SHOT_DX);
    add16(m, c + L::X, dx);
    m.write_u8(t + L::SHOT_BUSY, 0xFF);
    anim::start(m, t, L::SHOT_SCRIPT);
    set_handler(m, t, L::SHOT_LOOP);
    shot_loop(m)
}

/// Original: `LateProp_Shot_061f26+$3C`.
pub fn shot_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    let free = m.read_u8(t + L::SHOT_BUSY) == 0;
    if taken(m, done, 12) {
        when(m, t, free, L::WRECK);
    }
    gone_if_out(m, t);
    Flow::Return
}

/// Wreck (variant `heavy` after a heavy weapon): not solid; those of the tank
/// without cells end up bursting. Original: `LateProp_ShotB_061f9e` (and
/// `$061FAE`).
pub fn wreck(m: &mut impl Machine, heavy: bool) -> Flow {
    let t = m.task_register();
    m.spend(60 + if heavy { 36 } else { 46 });
    anim::start(m, t, L::WRECK_SCRIPTS[usize::from(heavy)]);
    clear8(m, t + L::FLAGS, L::SOLID);
    manual_icons::stop_motion(m, t);
    set_handler(m, t, L::WRECK_LOOP);
    wreck_loop(m)
}

/// Original: `LateProp_ShotB_061f9e+$2E`.
pub fn wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    let plain = m.read_u8(t + L::NO_CELLS) != 0;
    if taken(m, done, 12) {
        when(m, t, plain, L::BLOW_UP);
    }
    gone_if_out(m, t);
    Flow::Return
}

/// Bursts in smoke and goes. Original: `LateProp_HitThenDie_062008`.
pub fn blow_up(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    blast(m, t);
    set_handler(m, t, L::GONE);
    Flow::Return
}

/// Hit taken: spark (heavy or light) and health check; without a hit, only
/// checks whether it is out of view. Original: `LateProp_TakeHit_062014`.
pub fn take_hit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let none = fort::hit_side(m, t).is_none();
    if branch(m, none) {
        gone_if_out(m, t);
        return Flow::Return;
    }
    m.spend(96);
    clear8(m, t + L::FLAGS2, L::HIT);
    fort::hit_sound(m, t, L::HIT_SOUNDS);
    set_handler(m, t, L::SPARK);
    let heavy = heavy_attack(m, t);
    when(m, t, heavy, L::SPARK_HEAVY);
    hp_check(m)
}

/// Out of health: last shot. Original: `LateProp_HPCheck_062046`.
pub fn hp_check(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let dead = fort::dead(m, t);
    if taken(m, dead, 44) {
        set_handler(m, t, L::SHOT);
        let heavy = heavy_attack(m, t);
        when(m, t, heavy, L::WRECK_HEAVY);
    }
    gone_if_out(m, t);
    Flow::Return
}

/// Hit without a spark. Original: `LateProp_TakeHitB_062084`.
pub fn take_hit_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = fort::hit_side(m, t).is_some();
    if taken(m, go, 62) {
        fort::hit_sound(m, t, L::HIT_SOUNDS);
        clear8(m, t + L::FLAGS2, L::HIT);
    }
    hp_check(m)
}

/// Original: `JmpScheduler_0620a0`.
pub fn gone(m: &mut impl Machine) -> Flow {
    m.spend(8);
    tasks::finish(m)
}

/// Empty routine. Original: `Rts_0620a6`.
pub fn idle_task(m: &mut impl Machine) -> Flow {
    m.spend(16);
    Flow::Return
}

/// Kills its children and is removed. Original:
/// `Jsr5B6ThenJmpScheduler_0620a8`.
pub fn gone_kill(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

/// Piece with the turret thrown off: speed by difficulty. Original:
/// `TurretCar_SetHP_0620b6`.
pub fn turret_part(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60 + 8);
    let v = soldier::by_difficulty(m, t, L::PART_SPEED_BY_DIFF);
    m.write_u16(t + L::SPEED, v);
    let crewed = m.read_u8(t + L::GUNNER_KIND) != 0;
    if branch(m, crewed) {
        gun_platform::part(m)
    } else {
        gun_platform::part_by_speed(m)
    }
}

/// Gunner who falls from the tank. Original: `TurretCar_Gunner_0620da`.
pub fn gunner(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(152);
    anim::alloc_entry(m, t, L::GUNNER_GFX);
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::FACING, f ^ 1);
    layer(m, t, L::GUNNER_ATTR, L::GUNNER_LAYER);
    anim::start(m, t, L::GUNNER_SCRIPT);
    set_handler(m, t, L::GUNNER_LOOP);
    effect_loop(m, false)
}

/// With the scene until the script ends (and, if `view`, until out of view).
/// Original: `$062112`, `$06260C`, `$062656`.
fn effect_loop(m: &mut impl Machine, view: bool) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    when(m, t, done, L::GONE_KILL);
    if view {
        m.spend(20);
        let out = items::out_of_view_seen(m, t, None);
        when(m, t, out, L::GONE_KILL);
    }
    Flow::Return
}

/// Original: `TurretCar_Gunner_0620da+$38`.
pub fn gunner_loop(m: &mut impl Machine) -> Flow {
    effect_loop(m, false)
}

/// Muzzle flash. Original: `Sniper_Flash_0625da`.
pub fn flash(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    layer(m, t, L::FLASH_ATTR, L::FLASH_LAYER);
    anim::alloc_entry(m, t, L::FLASH_GFX);
    anim::start(m, t, L::FLASH_SCRIPT);
    set_handler(m, t, L::FLASH_LOOP);
    effect_loop(m, true)
}

/// Spark. Original: `Sniper_Spark_06263a`.
pub fn spark_fx(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::alloc_entry(m, t, L::SPARK_FX_GFX);
    anim::start(m, t, L::SPARK_FX_SCRIPT);
    set_handler(m, t, L::SPARK_FX_LOOP);
    effect_loop(m, true)
}

/// Loop of the flash and the spark. Original: `Sniper_Flash_0625da+$32` /
/// `Sniper_Spark_06263a+$1C`.
pub fn effect_view_loop(m: &mut impl Machine) -> Flow {
    effect_loop(m, true)
}

// ---- Calls of the scripts (with `a6` = the tank) ----

/// Layer of the turret and, if it has cells, paints them (without attack
/// meanwhile) and tests its attack list. Original: `LateProp_Register_062774`.
pub fn draw_cells(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64 + 16);
    layer(m, t, L::CELLS_ATTR, L::CELLS_LAYER);
    let plain = m.read_u8(t + L::NO_CELLS) != 0;
    if branch(m, plain) {
        return Flow::Return;
    }
    m.write_u32(t + L::ATTACKS, L::NO_ATTACKS);
    m.spend(48 + 64);
    let alt = m.read_u8(t + L::ALT_CELLS) != 0;
    taken(m, alt, 20);
    scroll::blit_cells(m, t, L::CELLS[usize::from(alt)]);
    m.write_u32(t + L::ATTACKS, L::CELLS_ATTACKS);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    Flow::Return
}

/// Breaks: piece with the turret, and the falling gunner. Original:
/// `LateProp_SpawnDebris2_0627ca`.
pub fn break_apart(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104 + 92);
    sound::play(m, L::SND_BREAK);
    let (c, _) = tasks::spawn_last(m, L::TURRET_PART, t);
    anim::copy_sprite_pos(m, t, c);
    add16(m, c + L::Y, L::TURRET_PART_DY);
    let left = facing_left(m, t);
    let dx = if taken(m, left, 4) { L::TURRET_PART_DX.wrapping_neg() } else { L::TURRET_PART_DX };
    add16(m, c + L::X, dx);
    let (g, _) = tasks::spawn_last(m, L::GUNNER, t);
    anim::copy_sprite_pos(m, t, g);
    add16(m, g + L::Y, L::GUNNER_DY);
    Flow::Return
}

/// Explosion with debris. Original: `LateProp_RegisterB_062816`.
pub fn blast_debris(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    sound::play(m, L::SND_BLAST);
    spawner::install(m, t, L::BLAST_DEBRIS);
    Flow::Return
}

/// Explosion and 17 high smokes. Original: `LateProp_SpawnPair_06282e`.
fn blast(m: &mut impl Machine, t: u32) {
    m.spend(76 + 16);
    sound::play(m, L::SND_BLAST);
    spawn_here(m, t, L::SHOT_FLASH);
    for i in 0..=0x10 {
        m.spend(108);
        branch(m, i < 0x10);
        let c = spawn_here(m, t, L::SMOKE_A);
        add16(m, c + L::Y, L::SMOKE_DY);
    }
}

/// Original: `LateProp_SpawnPair_06282e`.
pub fn blast_smoke(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    blast(m, t);
    Flow::Return
}

/// Sniper who inherits the variant. Original: `LateProp_SpawnChild_062872`.
pub fn spawn_sniper(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    let c = spawn_here(m, t, L::SNIPER);
    let k = m.read_u8(t + L::SNIPER_KIND);
    m.write_u8(c + L::SNIPER_KIND, k);
    Flow::Return
}

/// Muzzle flash. Original: `LateProp_SpawnChildB_06288a`.
pub fn spawn_flash(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    spawn_here(m, t, L::FLASH);
    Flow::Return
}

/// Drops the item of its type. Original: `LateProp_Sound9C_06289c`.
pub fn drop_item(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let k = m.read_u8(t + L::DROP_KIND);
    items::spawn_here(m, t, k, L::DROP_FIELD);
    Flow::Return
}

/// Flash of the sniper and his grenade, in front. Original:
/// `LateProp_SpawnPairB_0628ac`.
pub fn sniper_shot(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(180);
    sound::play(m, L::SND_SNIPER);
    spawn_here(m, t, L::SNIPER_MUZZLE);
    let c = spawn_here(m, t, L::SNIPER_GRENADE);
    add16(m, c + L::Y, L::SNIPER_GRENADE_D);
    let dx = sign_by_facing(m, t, L::SNIPER_GRENADE_D);
    add16(m, c + L::X, dx);
    Flow::Return
}

/// 16 flat smokes, one layer below. Original: `LateProp_SpawnChildC_0628ea`.
pub fn smoke_burst(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(4 + 16);
    for i in 0..0x10 {
        m.spend(90);
        branch(m, i < 0xF);
        let c = spawn_here(m, t, L::SMOKE_B);
        add16(m, c + L::ATTR, 1);
    }
    Flow::Return
}

/// Spark. Original: `LateProp_SpawnChildD_062910`.
pub fn spawn_spark(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    spawn_here(m, t, L::SPARK_FX);
    Flow::Return
}

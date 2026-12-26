//! Suicide attack of the Slug (A + B without a driver to save it): it is
//! destroyed, shoots forwards hitting whatever it catches (or rolls downhill if
//! not level) and, when the fuse ends, it reaches the edge or the damage script
//! ends, explodes with a wave that hits the whole screen.
//!
//! Original: `Slug_DestroyedSlideInit_02bbf2` (and `$02BC56`),
//! `Slug_DestroyedSlide_02bba4`, `Slug_DestroyedSlide_Loop_02bc78`
//! (`asm/slug/states_02ae3e.s`), `Slug_Destroyed_02fc70` (`$02FC8E`, `$02FC98`,
//! loop `$02FD1A`), `Slug_SelfDestructAttack_02fe6a` (loop `$02FE76`),
//! `Slug_BlastAttack_02ff4a`, `Slug_ClampField92_02ffb0`,
//! `Slug_UpdateDamageSprite_02fae4__L02fb04` (`asm/slug/vehicle_02dd20.s`),
//! `Slug_PhysicsB_02a760` and `Slug_PhysicsC_02a766`.

use super::{anim, hits, items, player, slug, slug_death, slug_drive, slug_hunker, slug_idle, slug_jump, sound, tasks, turret};
use crate::cycles::{branch, BRA, JSR, RTS};
use crate::layout::{slug_attack as L, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

fn set_bits(m: &mut impl Memory, a: u32, bits: u8, on: bool) {
    let v = m.read_u8(a);
    m.write_u8(a, if on { v | bits } else { v & !bits });
}

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Physics C: level bits, stop against walls, step with the base Y, arrows and,
/// with bit 5 of `+$5A`, the base Y goes down a little. Returns whether the
/// wheels are still level (the original leaves C = no). Original:
/// `Slug_PhysicsC_02a766` (and `Slug_PhysicsB_02a760`, which only clears C
/// first).
pub fn physics_c(m: &mut impl Machine, t: u32) -> bool {
    m.spend(JSR);
    slug_idle::update_level_bits(m, t);
    slug::block_walls(m, t);
    m.spend(48);
    slug_idle::step_on_base(m, t);
    player::dir_flags(m, t);
    let soft = m.read_u8(t + L::FLAGS_5A) & L::BIT_5A_5 != 0;
    if !branch(m, !soft) {
        m.spend(16);
        let y = m.read_u16(t + L::BASE_Y);
        m.write_u16(t + L::BASE_Y, y.wrapping_add(L::BASE_Y_DROP));
    }
    m.spend(JSR);
    slug_idle::level_result(m, t)
}

/// Clears C and goes on in [`physics_c`]. Original: `Slug_PhysicsB_02a760`.
pub fn physics_b(m: &mut impl Machine, t: u32) -> bool {
    m.spend(slug::CLEAR_CARRY + JSR);
    physics_c(m, t)
}

/// Damage script of the destruction. Returns whether it has ended. Original:
/// `Slug_UpdateDamageSprite_02fae4__L02fb04`.
pub fn damage_step(m: &mut impl Memory, t: u32) -> bool {
    m.spend(slug::DAMAGE_ENTRY);
    slug::damage_script(m, t, L::DAMAGE_SCRIPT_C)
}

/// Near the right edge and out of view, the fuse does not exceed `NEAR_EDGE`.
/// Returns whether it was cut. Original: `Slug_ClampField92_02ffb0`.
pub fn clamp_fuse(m: &mut impl Memory, t: u32) -> bool {
    const NO: u32 = 20 + RTS;
    let far = (m.read_u16(t + L::X) as i16) < L::NEAR_EDGE_X;
    m.spend(16);
    if branch(m, far) {
        m.spend(NO);
        return false;
    }
    m.spend(4 + JSR);
    let out = items::out_of_view_seen(m, t, None);
    if branch(m, !out) {
        m.spend(NO);
        return false;
    }
    let short = (m.read_u8(t + L::FUSE) as i8) <= L::NEAR_EDGE;
    m.spend(16);
    if branch(m, short) {
        m.spend(NO);
        return false;
    }
    m.spend(12 + NO);
    m.write_u8(t + L::FUSE, L::NEAR_EDGE as u8);
    true
}

/// Script by slope, `+$20` and the sliding sound.
fn slide_pose(m: &mut impl Memory, t: u32) {
    let idx = slug::slope_anim_idx(m, t);
    let script = m.read_u32(L::SLIDE_SCRIPTS + u32::from(idx) * 4);
    slug::start_script(m, t, script);
    m.write_u8(t + L::BYTE_20, L::SLIDE_BYTE_20.wrapping_add(idx as u8));
    sound::play(m, L::SLIDE_SOUND);
}

/// Sprite tilted by the stored slope `angle`.
fn roll_pose(m: &mut impl Memory, t: u32, angle: u16) {
    let k = slug::tilt_script(m, t, angle, L::ANGLE_SCRIPTS);
    m.write_u8(t + L::BYTE_20, (k >> 2) as u8);
    m.write_u32(t + L::HITBOX_CB, L::NIL);
}

/// On even frames activates the ramming boxes.
fn ram_attacks(m: &mut impl Memory, t: u32) -> bool {
    let odd = m.read_u8(L::FRAME_COUNTER) & 1 != 0;
    m.spend(16 + 8);
    if branch(m, odd) {
        return false;
    }
    m.spend(16 + 16 + 2 * JSR);
    m.write_u32(t + L::ATTACKS, L::ATTACKS_RAM);
    slug::clear_flags13(m, t);
    slug::clear_flags13(m, t);
    true
}

/// Explodes if the fuse has ended (or was cut and reached 0) or it has passed
/// the right edge; no vertical movement.
fn fuse_and_edge(m: &mut impl Memory, t: u32) {
    let n = m.read_u8(t + L::FUSE);
    m.spend(12);
    if !branch(m, n == 0) {
        m.spend(16);
        m.write_u8(t + L::FUSE, n - 1);
    }
    slug::go_if(m, t, n <= 1, L::SELF_DESTRUCT);
    edge_and_stop(m, t);
}

fn edge_and_stop(m: &mut impl Memory, t: u32) {
    let edge = (m.read_u16(t + L::X) as i16) >= L::MAX_X;
    m.spend(16);
    slug::go_if(m, t, edge, L::SELF_DESTRUCT);
    m.spend(12 + 12 + JSR + RTS);
    m.write_u16(t + L::VEL_Y, 0);
    m.write_u16(t + L::ACC_Y, 0);
    slug_drive::left_alone(m, t);
}

/// Starts the attack: music, destroyed, exit speed, fuse, pose and extra
/// routine. Original: `Slug_DestroyedSlideInit_02bbf2`.
pub fn slide_init(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(118 + 106);
    sound::play(m, L::START_MUSIC);
    slug_death::kill_init(m, t);
    m.write_u16(t + L::VEL_X, L::SLIDE_VEL_X);
    m.write_u8(t + L::FUSE, L::FUSE_FRAMES);
    slide_pose(m, t);
    m.write_u32(t + L::HANDLER_60, L::SLIDE_HANDLER_60);
    set_handler(m, t, L::SLIDE_START);
    slide_start(m)
}

/// No hit box; when the fuse goes below `SLIDE_RESET` goes back to the exit
/// speed and stays in the loop. Original: `$02BC56`.
pub fn slide_start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    m.write_u32(t + L::HITBOX_CB, L::NIL);
    let early = m.read_u8(t + L::FUSE) > L::SLIDE_RESET;
    if !branch(m, early) {
        m.spend(52);
        m.write_u16(t + L::VEL_X, L::SLIDE_VEL_X);
        m.write_u16(t + L::ACC_X, 0);
        set_handler(m, t, L::SLIDE_LOOP);
    }
    slide_loop(m)
}

/// From rolling to sliding. Original: `Slug_DestroyedSlide_02bba4`.
pub fn slide(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(78 + 100);
    m.write_u16(t + L::VEL_X, L::SLIDE_VEL_X);
    m.write_u16(t + L::ACC_X, 0);
    slide_pose(m, t);
    set_handler(m, t, L::SLIDE_LOOP);
    slide_loop(m)
}

/// Slides, ramming; when no longer level starts rolling. Original:
/// `Slug_DestroyedSlide_Loop_02bc78`.
pub fn slide_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    slide_frame(m, t, false)
}

/// One frame of the slide; `mark` = sets bit 4 of `+$8D` after animating (the
/// crouched ramming, `Slug_Knocked_02f0dc+$92`).
pub fn slide_frame(m: &mut impl Machine, t: u32, mark: bool) -> Flow {
    m.spend(2 * JSR);
    slug::update_anim(m, t);
    if mark {
        m.spend(16 + JSR + slug::CLEAR_CARRY);
        let b = m.read_u8(t + L::FLAGS_8D);
        m.write_u8(t + L::FLAGS_8D, b | L::BIT_8D_4);
    }
    let level = slug_hunker::physics(m, t);
    slug::go_if(m, t, !level, L::ROLL);
    m.spend(JSR);
    anim::step(m, t);
    ram_attacks(m, t);
    m.spend(2 * JSR);
    hits::run_attack_list(m, t);
    let burnt = damage_step(m, t);
    slug::go_if(m, t, burnt, L::SELF_DESTRUCT);
    m.spend(JSR);
    clamp_fuse(m, t);
    fuse_and_edge(m, t);
    Flow::Return
}

/// Child of `t` with routine `routine`; at its position if `follow`. Original:
/// `Slug_Destroyed_02fc70`.
pub fn destroyed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    sound::play(m, L::START_MUSIC);
    slug_death::kill_init(m, t);
    m.write_u8(t + L::FUSE, L::FUSE_FRAMES);
    sound::play(m, L::ROLL_SOUND);
    roll(m, L::SLIDE_VEL_X)
}

/// Starts rolling at speed `speed` (`$02FC8E` with `SLIDE_VEL_X`, `$02FC98`
/// stopped).
pub fn roll(m: &mut impl Machine, speed: u16) -> Flow {
    let t = m.task_register();
    m.spend(if speed == 0 { 12 } else { 12 + BRA } + 88 + 154);
    m.write_u16(t + L::SPEED, speed);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    m.write_u16(t + L::ACC_X, 0);
    let angle = slug::terrain_slope(m, t).2;
    m.write_u16(t + L::SLOPE, angle);
    roll_pose(m, t, angle);
    m.write_u32(t + L::HANDLER_60, L::SLIDE_HANDLER_60);
    set_handler(m, t, L::ROLL_LOOP);
    roll_loop(m)
}

/// Rolls following the terrain (with setting `LAYOUT_BOOST`, faster downhill),
/// ramming; on the flat with fuse left and moving forwards slides again.
/// Original: `Slug_Destroyed_02fc70+$AA` (`$02FD1A`).
pub fn roll_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    set_bits(m, t + L::FLAGS_8D, L::BIT_8D_2, true);
    slug::update_anim(m, t);
    let v = m.read_u16(t + L::SPEED);
    let v = slug::boost(m, t, v);
    m.spend(72);
    m.write_u16(t + L::VEL_X, v);
    slug::update_steering(m, t);
    physics_b(m, t);
    let angle = slug::terrain_slope(m, t).2;
    let old = m.read_u16(t + L::SLOPE);
    if !branch(m, angle == old) {
        m.spend(44 + 94);
        m.write_u16(t + L::SLOPE, angle);
        roll_pose(m, t, angle);
    }
    m.spend(JSR);
    anim::step(m, t);
    if ram_attacks(m, t) {
        m.spend(JSR);
        hits::run_attack_list(m, t);
    }
    m.spend(JSR);
    let hill = slug_jump::stored_slope_is_hill(m, t);
    if !branch(m, hill) {
        let burning = m.read_u8(t + L::FUSE) != 0;
        m.spend(BRA + 12);
        if !branch(m, !burning) {
            let forward = (m.read_u16(t + L::SPEED) as i16) > 0;
            m.spend(12);
            slug::go_if(m, t, forward, L::SLIDE);
        }
    }
    let attacks = m.read_u8(t + L::STEPS) == 0;
    m.spend(12);
    if !branch(m, !attacks) {
        m.spend(JSR);
        hits::run_attack_list(m, t);
    }
    m.spend(JSR);
    let burnt = damage_step(m, t);
    slug::go_if(m, t, burnt, L::SELF_DESTRUCT);
    m.spend(JSR + 12);
    clamp_fuse(m, t);
    let n = m.read_u8(t + L::FUSE);
    if !branch(m, n != 0) {
        m.spend(62);
        m.write_u16(t + L::SPEED, 0);
        set_handler(m, t, L::SELF_DESTRUCT);
    } else {
        m.spend(16);
        m.write_u8(t + L::FUSE, n - 1);
    }
    edge_and_stop(m, t);
    Flow::Return
}

/// Explodes: hit all around, effects, the wave that sweeps the screen, and
/// fades out. Original: `Slug_SelfDestructAttack_02fe6a`.
pub fn self_destruct(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    set_handler(m, t, L::SELF_DESTRUCT_LOOP);
    self_destruct_loop(m)
}

/// Original: `$02FE76`.
pub fn self_destruct_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(332);
    slug::update_anim(m, t);
    set_bits(m, t + L::FLAGS_8D, L::BIT_8D_4, true);
    m.write_u8(L::EXPLODED, 1);
    m.write_u32(t + L::ATTACKS, L::ATTACKS_BOOM);
    slug::clear_flags13(m, t);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    m.write_u32(t + L::ATTACKS, L::NIL);
    slug::clear_flags13(m, t);
    slug_death::explode_fx(m, t);
    let c = tasks::spawn(m, L::BLAST, t);
    turret::copy_pilot(m, t, c);
    slug_death::physics_a(m, t);
    anim::step(m, t);
    set_handler(m, t, L::DEATH_FADE);
    slug_drive::left_alone(m, t);
    Flow::Return
}

/// The wave: a large box in the centre that hits once and goes on the next
/// frame. Original: `Slug_BlastAttack_02ff4a` (and `$02FF86`).
pub fn blast(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(196);
    m.write_u16(t + L::X, L::BLAST_POS.0);
    m.write_u16(t + L::Y, L::BLAST_POS.1);
    m.write_u32(t + L::ATTACKS, L::ATTACKS_BLAST);
    slug::clear_flags13(m, t);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    m.write_u32(t + L::ATTACKS, L::NIL);
    slug::clear_flags13(m, t);
    set_handler(m, t, L::BLAST_END);
    Flow::Return
}

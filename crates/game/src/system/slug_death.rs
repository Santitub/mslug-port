//! Has the flyer changed direction (order in the parent's `+$82`)? If it turns,
//! so does the pilot.

use super::{anim, hits, items, manual_icons, platforms, slug, slug_drive, slug_idle, sound, spawner, tasks, video};
use crate::cycles::{branch, BRA, JMP_ABS, JSR, RTS};
use crate::layout::{slug_death as L, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

fn set_bits(m: &mut impl Memory, a: u32, bits: u8, on: bool) {
    let v = m.read_u8(a);
    m.write_u8(a, if on { v | bits } else { v & !bits });
}

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Left without health, destroyed and with the explosion sprites. Original:
/// `Slug_KillInit_02feda`.
pub fn kill_init(m: &mut impl Memory, t: u32) {
    m.spend(180);
    m.write_u8(t + L::TIMER_59, 0);
    m.write_u8(t + L::TIMER_45, L::KILL_TIMER_45);
    m.write_u16(t + L::HP, 0);
    set_bits(m, t + L::FLAGS_13, L::DESTROYED, true);
    video::release_task_entries(m, t);
    for gfx in L::KILL_GFX {
        anim::alloc_entry(m, t, gfx);
    }
    slug::reset_damage(m, t);
}

/// Sound, smoke, pieces and splinters. Original: `Slug_ExplodeFx_02ff22`.
pub fn explode_fx(m: &mut impl Memory, t: u32) {
    m.spend(116);
    sound::play(m, L::EXPLODE_SOUND);
    let c = tasks::spawn(m, L::SMOKE, t);
    anim::copy_sprite_pos(m, t, c);
    spawner::slug_debris(m, t);
    spawner::shards(m, t);
}

/// The explosion's box hits once all around and the effects come out.
fn blast(m: &mut impl Memory, t: u32) {
    m.write_u32(t + L::ATTACKS, L::BLAST_ATTACKS);
    slug::clear_flags13(m, t);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    m.write_u32(t + L::ATTACKS, T::NIL);
    slug::clear_flags13(m, t);
    explode_fx(m, t);
}

/// Moves with the camera using the base Y. Original: `Slug_PhysicsA_02a752` (→
/// `$02785C`).
pub fn physics_a(m: &mut impl Memory, t: u32) {
    m.spend(48 + slug::CLEAR_CARRY);
    platforms::move_base_with_scene(m, t);
}

/// Shaking script by the side it was hit from (impact point `+$54` relative to
/// the centre of its box), `+$20` and no movement.
fn hit_pose(m: &mut impl Memory, t: u32) {
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    set_bits(m, t + L::FLAGS_13, L::DESTROYED, true);
    let hb = m.read_u32(t + L::HITBOX_CB);
    let mut behind = false;
    if !branch(m, hb == T::NIL) {
        m.spend(84);
        let x = m.read_u16(t + L::X);
        let l = m.read_u16(hb + L::BOX_LEFT).wrapping_add(x);
        let r = m.read_u16(hb + L::BOX_LEFT + 2).wrapping_add(x);
        let center = (l.wrapping_add(r) as i16 >> 1) as u16;
        behind = m.read_u16(t + L::HIT_X) < center;
    }
    m.spend(4 + 54);
    let forward = !branch(m, behind);
    let scripts = L::POSE_SCRIPTS[usize::from(behind)];
    let idx = slug::slope_anim_idx(m, t);
    let s = m.read_u32(scripts + u32::from(idx) * 4);
    slug::start_script(m, t, s);
    if forward {
        m.spend(BRA);
    }
    m.write_u8(t + L::BYTE_20, L::BYTE_20_HIT);
    manual_icons::stop_motion(m, t);
}

fn tail(m: &mut impl Machine, t: u32) -> Flow {
    anim::step(m, t);
    let gone = items::out_of_view_seen(m, t, Some(L::MARGINS));
    if !branch(m, !gone) {
        m.spend(2 * JMP_ABS);
        return finish(m);
    }
    m.spend(JSR + RTS);
    slug_drive::left_alone(m, t);
    Flow::Return
}

/// Explodes on the ground. Original: `Slug_DeathExplode_02da38`.
pub fn explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(74 + 90);
    kill_init(m, t);
    hit_pose(m, t);
    set_handler(m, t, L::EXPLODE_LOOP);
    explode_loop(m)
}

/// Original: `$02DAE4`.
pub fn explode_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + slug::DAMAGE_ENTRY + 72);
    slug::update_anim(m, t);
    set_bits(m, t + L::FLAGS_8D, L::BIT_8D_4, true);
    let burnt = slug::damage_script(m, t, L::DAMAGE_SCRIPT_B);
    if !branch(m, !burnt) {
        m.spend(172);
        set_handler(m, t, L::FADE);
        blast(m, t);
    }
    physics_a(m, t);
    tail(m, t)
}

/// Thrown into the air; on landing explodes. Original:
/// `Slug_DeathLaunch_02db52`.
pub fn launch(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(58 + 126);
    hit_pose(m, t);
    m.write_u16(t + L::VEL_Y, L::LAUNCH_VEL_Y);
    m.write_u16(t + L::ACC_Y, L::LAUNCH_GRAVITY);
    m.write_u8(t + L::FADE_TIMER, L::LAUNCH_FRAMES);
    set_handler(m, t, L::LAUNCH_LOOP);
    launch_loop(m)
}

/// Original: `$02DC0C`.
pub fn launch_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92 + 56);
    slug::update_anim(m, t);
    slug_idle::leave_chassis_regs(m, t);
    set_bits(m, t + L::FLAGS_8D, L::BIT_8D_4, true);
    let v = slug::clamp(m, t + L::VEL_Y, L::MAX_VEL_Y);
    m.write_u16(t + L::VEL_Y, v);
    let row = m.regs().d[4] as u16;
    let landed = slug::physics_air(m, t, row);
    slug::go_if(m, t, landed, L::EXPLODE);
    tail(m, t)
}

/// Without box or extra routine, fades out over a few frames. Original:
/// `Slug_DeathFade_02dc5c`.
pub fn fade(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    set_bits(m, t + L::FLAGS_8C, L::BIT_8C_5, false);
    m.write_u8(t + L::FADE_TIMER, L::FADE_FRAMES);
    m.write_u32(t + L::HITBOX_CB, T::NIL);
    m.write_u32(t + L::HANDLER_60, T::NIL);
    set_handler(m, t, L::FADE_LOOP);
    fade_loop(m)
}

/// Original: `$02DC7E`.
pub fn fade_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    physics_a(m, t);
    let n = m.read_u8(t + L::FADE_TIMER).wrapping_sub(1);
    m.write_u8(t + L::FADE_TIMER, n);
    if !branch(m, n != 0) {
        return finish(m);
    }
    m.spend(JSR + RTS);
    slug_drive::left_alone(m, t);
    Flow::Return
}

/// End: no children or sprites; empty on the next frame. Original:
/// `Slug_DeathFade_02dc5c__L02dc8c` (and `$02DCBC`).
pub fn finish(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76 + JSR + RTS);
    tasks::kill_children(m, t);
    set_bits(m, t + L::FLAGS_5B, L::BIT_5B_7, false);
    video::release_task_entries(m, t);
    set_handler(m, t, L::SET_IDLE);
    slug_drive::left_alone(m, t);
    Flow::Return
}

/// The task is left empty and as new. Original:
/// `Slug_DeathSetHandler400_02dcaa`.
pub fn set_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    set_handler(m, t, L::IDLE);
    tasks::reset_in_place(m, t);
    Flow::Return
}

/// Destroyed without a driver: immediate explosion. Original:
/// `Slug_DeathStart_02dcc0`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(260);
    blast(m, t);
    set_handler(m, t, L::FADE);
    slug::update_anim(m, t);
    physics_a(m, t);
    tail(m, t)
}

/// From the explosion scripts: if destroyed, the loss music and the bubble of
/// the driver getting out. Original: `Slug_DestroyedMusicAndBubble_02a638`.
pub fn lost_music_and_bubble(m: &mut impl Memory, t: u32) {
    // The original checks the mark twice, once per effect.
    let dead = m.read_u8(t + L::FLAGS_13) & L::DESTROYED != 0;
    m.spend(2 * 16 + RTS);
    if !branch(m, !dead) {
        m.spend(4 + JSR);
        sound::play(m, L::LOST_MUSIC);
    }
    if !branch(m, !dead) {
        m.spend(20 + JSR);
        tasks::spawn(m, L::BUBBLE, t);
    }
}

/// Smoke of the Slug (`k` = 0 the small one, 1 the explosion's): sprite, script
/// and attributes; moves with the scene and goes at the end or on leaving.
/// Original: `SlugFx_Smoke_02f64c` y `$02F672`.
pub fn smoke(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend([106, 92][k]);
    let (gfx, script, attr) = L::SMOKES[k];
    anim::alloc_entry(m, t, gfx);
    anim::start(m, t, script);
    m.write_u16(t + L::ATTR, attr);
    set_handler(m, t, L::SMOKE_RUN);
    smoke_run(m)
}

/// Original: `$02F692`.
pub fn smoke_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(JMP_ABS);
        return tasks::finish(m);
    }
    m.spend(4 + JSR);
    let gone = items::out_of_view_seen(m, t, None);
    if !branch(m, !gone) {
        m.spend(JMP_ABS);
        return tasks::finish(m);
    }
    m.spend(RTS);
    Flow::Return
}

//! Crew of an enemy vehicle (templates 127/128): a "group" task creates three
//! children in a row —driver, captor (who in turn creates the hostage) and
//! gunner— and watches the `CMD` order and the group's death flag. With
//! `LINKED` (template 127) the group copies the vehicle's state (two levels up)
//! and the captor tells it about his taunts and death.
//!
//! - Driver and gunner: still with the scene; they flee as soldiers
//!   ([`super::soldier::spawn_variant`]) when the group dies or surrenders. The
//!   driver turns on order 2.
//! - Captor: taunts (order 1 or 2), dies from one hit (music, flag and
//!   explosion) and also tells the group when he leaves the view.
//! - Hostage: crouches while there is an order and fades away when the group
//!   falls.
//!
//! The decompilation's names are shifted: `Crew_Hostage_Idle` is the driver,
//! `Crew_Hostage_Init` the captor and `Crew_Hostage_Dying` the hostage.
//!
//! Original: `Crew_Tmpl127_079eb8`, `Crew_Tmpl128_079ec2`,
//! `Crew_Gunner_079f48`, `Crew_Gunner_Run_079f6a`, `Crew_Driver_079fe8`
//! (`asm/props/fx_explosions_platforms_crew_076000.s`) and `Crew_Hostage_*` /
//! `Crew_Captor_*` (`$07A00A`–`$07A43A`,
//! `asm/enemies/bosses/boss2_crab_carrier_07a00a.s`).

use super::{anim, collision, explosion, fort, items, platforms, rng, score, soldier, sound, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{crew as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

/// The vehicle group `g` is attached to (two levels up).
fn vehicle(m: &mut impl Memory, g: u32) -> u32 {
    let o = owner(m, g);
    owner(m, o)
}

fn linked(m: &mut impl Memory, g: u32) -> bool {
    m.read_u16(g + L::LINKED) != 0
}

fn toggle_facing(m: &mut impl Memory, t: u32) {
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::FACING, f ^ 1);
}

/// Moves with the scene and animates; returns the script's C flag.
fn scene_step(m: &mut impl Machine, t: u32) -> bool {
    platforms::move_with_scene(m, t);
    anim::step(m, t)
}

fn off_view(m: &mut impl Memory, t: u32, margins: u32) -> bool {
    items::out_of_view(m, t, Some(margins))
}

/// The group is dead or has surrendered.
fn group_down(m: &mut impl Memory, g: u32) -> bool {
    m.spend(32);
    let dead = m.read_u8(g + L::DEAD) == 0xFF;
    if branch(m, dead) {
        return true;
    }
    m.spend(16);
    let gone = m.read_u8(g + L::GONE) == 0xFF;
    !branch(m, !gone)
}

/// Ground and sprite attribute of the crew (`up` = one level in front).
fn stand(m: &mut impl Machine, t: u32, up: bool) {
    collision::snap_to_ground(m, t);
    anim::set_attr(m, t, L::ATTR_INIT);
    let a = (m.read_u16(t + L::ATTR) & L::ATTR_MASK) | L::ATTR_BITS;
    m.write_u16(t + L::ATTR, if up { a.wrapping_add(1) } else { a });
}

/// Graphics and initial state of a crew member.
fn member_init(m: &mut impl Memory, t: u32, gfx: u16, next: u32) {
    anim::alloc_entry(m, t, gfx);
    m.write_u8(t + L::DEAD, 0);
    m.write_u8(t + L::GONE, 0);
    m.write_u16(t + L::VISIBLE, 1);
    set_handler(m, t, next);
}

/// Group attached to the vehicle. Original: `Crew_Tmpl127_079eb8`.
pub fn group_linked(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(22);
    m.write_u16(t + L::LINKED, 0xFFFF);
    group_start(m, t)
}

/// Loose group. Original: `Crew_Tmpl128_079ec2`.
pub fn group(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    m.write_u16(t + L::LINKED, 0);
    group_start(m, t)
}

fn group_start(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(248);
    m.write_u8(t + L::DEAD, 0);
    m.write_u8(t + L::GONE, 0);
    for (h, dx) in [(L::DRIVER, Some(L::DRIVER_DX)), (L::CAPTOR, Some(L::CAPTOR_DX)), (L::GUNNER, None)] {
        let c = tasks::spawn(m, h, t);
        anim::copy_sprite_pos(m, t, c);
        if let Some(dx) = dx {
            let x = m.read_u16(c + L::X);
            m.write_u16(c + L::X, x.wrapping_sub(dx));
        }
    }
    let b = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, b & !L::BIT_12_1);
    set_handler(m, t, L::GROUP_LOOP);
    group_loop(m)
}

/// Copies the vehicle's state, leaves on surrender and clears the order.
/// Original: `Crew_Tmpl128_079ec2+$58`.
pub fn group_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12 + 16);
    let on = linked(m, t);
    if taken(m, on, 52) {
        let v = vehicle(m, t);
        let d = m.read_u8(v + L::DEAD);
        m.write_u8(t + L::DEAD, d);
    }
    let gone = m.read_u8(t + L::GONE) == 0xFF;
    if taken(m, gone, 8) {
        return tasks::finish(m);
    }
    m.spend(28);
    m.write_u16(t + L::CMD, 0);
    Flow::Return
}

/// Original: `Crew_Gunner_079f48`.
pub fn gunner(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    member_init(m, t, L::GFX, L::GUNNER_RUN);
    Flow::Return
}

/// Original: `Crew_Gunner_Run_079f6a`.
pub fn gunner_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(132);
    stand(m, t, false);
    anim::start(m, t, L::S_GUNNER);
    set_handler(m, t, L::GUNNER_LOOP);
    gunner_loop(m)
}

/// Original: `Crew_Gunner_Run_079f6a+$2E`.
pub fn gunner_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 56 + 16);
    scene_step(m, t);
    let g = owner(m, t);
    if group_down(m, g) {
        m.spend(32);
        set_handler(m, t, L::FLEE);
    }
    soldier::check_death(m, t);
    let go = off_view(m, t, L::MARGINS);
    when(m, t, go, L::FREE);
    Flow::Return
}

/// Original: `Crew_Driver_079fe8`.
pub fn driver(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    member_init(m, t, L::GFX, L::DRIVER_RUN);
    Flow::Return
}

/// End of the driver states: flees if the group falls; when killed he turns
/// every frame (jump to `$07A0B0`, which does `rts`), otherwise out-of-view
/// check.
fn driver_tail(m: &mut impl Machine, t: u32) -> Flow {
    let g = owner(m, t);
    if group_down(m, g) {
        m.spend(48);
        toggle_facing(m, t);
        set_handler(m, t, L::FLEE);
    }
    soldier::check_death(m, t);
    m.spend(32);
    let dying = m.read_u8(t + L::FLAGS_13) & L::DYING != 0;
    if branch(m, dying) {
        m.spend(32);
        toggle_facing(m, t);
        return Flow::Return;
    }
    m.spend(40 + 16);
    let go = off_view(m, t, L::MARGINS);
    when(m, t, go, L::FREE);
    Flow::Return
}

/// Original: `Crew_Hostage_Idle_07a00a` (it is the driver).
pub fn driver_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    stand(m, t, true);
    driver_idle(m)
}

/// Original: `Crew_Hostage_Idle_07a00a__L07a02a`.
pub fn driver_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_DRIVER);
    set_handler(m, t, L::DRIVER_IDLE_LOOP);
    driver_idle_loop(m)
}

/// Original: `Crew_Hostage_Idle_07a00a+$32`.
pub fn driver_idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    m.spend(32);
    scene_step(m, t);
    let g = owner(m, t);
    let go = m.read_u16(g + L::CMD) == L::CMD_TURN;
    when(m, t, go, L::DRIVER_TURN);
    driver_tail(m, t)
}

/// Original: `Crew_Hostage_ToggleFacing_07a0b0` (only turns).
pub fn driver_toggle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    toggle_facing(m, t);
    Flow::Return
}

/// Original: `Crew_Hostage_ToggleFacing_07a0b0__L07a0b8`.
pub fn driver_turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_DRIVER_TURN);
    set_handler(m, t, L::DRIVER_TURN_LOOP);
    driver_turn_loop(m)
}

/// Original: `Crew_Hostage_ToggleFacing_07a0b0+$1A`.
pub fn driver_turn_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let go = scene_step(m, t);
    when(m, t, go, L::DRIVER_IDLE);
    driver_tail(m, t)
}

/// Original: `Crew_Hostage_Dying_07a132` (it is the hostage).
pub fn hostage(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::alloc_entry(m, t, L::HOSTAGE_GFX);
    anim::start(m, t, L::S_HOSTAGE);
    set_handler(m, t, L::HOSTAGE_LOOP);
    hostage_loop(m)
}

/// Crouched (hidden) while there is an order; fades away when the captor dies.
/// Original: `Crew_Hostage_Dying_07a132+$1C`.
pub fn hostage_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72 + 16 + 40 + 16);
    scene_step(m, t);
    m.write_u8(t + L::SHOWN, 1);
    let c = owner(m, t);
    let order = m.read_u16(c + L::CMD) != 0;
    if taken(m, order, 12) {
        m.write_u8(t + L::SHOWN, 0);
    }
    let go = m.read_u8(c + L::DEAD) == 0xFF;
    when(m, t, go, L::FADE_OUT);
    let go = off_view(m, t, L::MARGINS);
    when(m, t, go, L::FREE);
    Flow::Return
}

/// Original: `Crew_Hostage_Init_07a19e` (it is the captor).
pub fn captor(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    member_init(m, t, L::CAPTOR_GFX, L::CAPTOR_RUN);
    Flow::Return
}

/// Settles on the ground, creates the hostage and waits. Original:
/// `Crew_Captor_Idle_07a1c0`.
pub fn captor_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(138);
    stand(m, t, true);
    let h = tasks::spawn(m, L::HOSTAGE, t);
    anim::copy_sprite_pos(m, t, h);
    captor_idle_anim(m, t)
}

/// Back to waiting after the taunt (tells the vehicle with 2). Original:
/// `Crew_Captor_Idle_07a1c0__L07a1f4`.
pub fn captor_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let g = owner(m, t);
    let on = linked(m, g);
    if taken(m, on, 44) {
        let v = vehicle(m, g);
        m.write_u8(v + L::GONE, L::TAUNT_DONE);
    }
    captor_idle_anim(m, t)
}

fn captor_idle_anim(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(64);
    anim::start(m, t, L::S_CAPTOR);
    set_handler(m, t, L::CAPTOR_LOOP);
    captor_loop(m)
}

/// Captor's hits and out-of-view check.
fn captor_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16 + 40 + 16);
    let go = fort::hit_side(m, t).is_some();
    when(m, t, go, L::CAPTOR_DEATH);
    let go = off_view(m, t, L::CAPTOR_MARGINS);
    when(m, t, go, L::CAPTOR_GONE);
    Flow::Return
}

/// On order 1 or 2 from the group, taunts. Original:
/// `Crew_Captor_Idle_07a1c0+$60`.
pub fn captor_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    scene_step(m, t);
    let g = owner(m, t);
    let cmd = m.read_u16(g + L::CMD);
    let go = branch(m, cmd == 1) || {
        m.spend(8);
        !branch(m, cmd != 2)
    };
    if go {
        m.spend(40);
        m.write_u16(t + L::CMD, cmd);
        set_handler(m, t, L::CAPTOR_TAUNT);
    }
    captor_tail(m, t)
}

/// Taunt (tells the vehicle with 1); the script depends on the order. Original:
/// `Crew_Captor_Taunt_07a27c`.
pub fn captor_taunt(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28 + 16 + 28);
    let g = owner(m, t);
    let on = linked(m, g);
    if taken(m, on, 44) {
        let v = vehicle(m, g);
        m.write_u8(v + L::GONE, L::TAUNTING);
    }
    let one = m.read_u16(t + L::CMD) == 1;
    let cost = if branch(m, one) { 36 } else { 46 };
    m.spend(cost);
    let s = if one { L::S_TAUNT_1 } else { L::S_TAUNT_2 };
    anim::start(m, t, s);
    set_handler(m, t, L::CAPTOR_TAUNT_LOOP);
    captor_taunt_loop(m)
}

/// Original: `Crew_Captor_Taunt_07a27c+$46`.
pub fn captor_taunt_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let go = scene_step(m, t);
    when(m, t, go, L::CAPTOR_IDLE);
    captor_tail(m, t)
}

/// Turns around and goes into the hut. Original: `Crew_Captor_ToHut_07a306`.
pub fn captor_to_hut(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    toggle_facing(m, t);
    anim::start(m, t, L::S_TO_HUT);
    set_handler(m, t, L::TO_HUT_LOOP);
    captor_to_hut_loop(m)
}

/// Original: `Crew_Captor_ToHut_07a306+$18`.
pub fn captor_to_hut_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16);
    let done = scene_step(m, t);
    if taken(m, done, 32) {
        set_handler(m, t, L::HUT_OCCUPANT);
    }
    Flow::Return
}

/// Flags the group (and the vehicle) as fallen.
fn mark_group_down(m: &mut impl Memory, t: u32) {
    let g = owner(m, t);
    m.write_u8(g + L::GONE, 0xFF);
    let on = linked(m, g);
    if taken(m, on, 44) {
        let v = vehicle(m, g);
        m.write_u8(v + L::VEHICLE_ALERT, 0xFF);
    }
}

/// Captor's death: flags, music and fire explosion. Original:
/// `Crew_Captor_Death_07a338`.
pub fn captor_death(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52 + 28);
    m.write_u8(t + L::DEAD, 0xFF);
    mark_group_down(m, t);
    sound::play(m, L::SND_DEATH);
    // `Explosion_Fire_077f6a` (variant 5 of `layout::explosion::KINDS`).
    explosion::start(m, 5)
}

/// Original: `Crew_Hostage_FadeOut_07a36e`.
pub fn fade_out(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    m.write_u8(t + L::SHOWN, 0);
    m.write_u8(t + L::FADE, L::FADE_FRAMES as u8);
    m.write_u16(t + L::FADE_TIMER, L::FADE_FRAMES);
    set_handler(m, t, L::FADE_LOOP);
    fade_loop(m)
}

/// Original: `Crew_Hostage_FadeOut_07a36e+$16`.
pub fn fade_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72 + 12);
    scene_step(m, t);
    let go = off_view(m, t, L::MARGINS);
    when(m, t, go, L::FREE);
    let n = m.read_u16(t + L::FADE_TIMER).wrapping_sub(1);
    m.write_u16(t + L::FADE_TIMER, n);
    if taken(m, n == 0, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Original: `Crew_Hostage_WaitOffWorld_07a3bc`.
pub fn wait_off_view(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72 + 16);
    scene_step(m, t);
    let go = off_view(m, t, L::MARGINS);
    when(m, t, go, L::FREE);
    Flow::Return
}

/// The captor leaves the view: reports it and is freed. Original:
/// `Crew_Captor_MarkParentDead_07a3ee`.
pub fn captor_gone(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    mark_group_down(m, t);
    score::free(m)
}

/// Random order for the group (from the scripts). Original:
/// `Crew_Captor_PickRandCmd_07a41c`.
pub fn pick_command(m: &mut impl Memory, t: u32) {
    m.spend(102);
    let (v, _) = rng::next(m);
    let k = u32::from(v & 3) * 2;
    let cmd = m.read_u16(L::COMMANDS + k);
    let g = owner(m, t);
    m.write_u16(g + L::CMD, cmd);
}

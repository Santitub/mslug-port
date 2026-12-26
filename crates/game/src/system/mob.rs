//! Extras of the scenes (templates 195–222): standing people who walk on the
//! ground and fall if off it, the one who appears with an animation and then
//! stands, the sitting one who gives a little jump when touched, those who run
//! to the left and stop, and those who only animate. All follow the scene or
//! walk on the ground and are removed off screen.
//!
//! Original: `asm/frontend/hiscore_memcard_options_09773c.s`
//! (`Mob_Tmpl195_Init_098f40` … `Mob_PhysLoop_09976a`).
//!
//! The setups have several consecutive entries, one per variant, that only
//! change the graphic (and in template 222 the animation too).

use super::{anim, collision, fort, grunt, human_death, items, manual_icons, platforms, prisoner, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{mob as L, platforms as P, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Follows the scene (`$02783A`), which leaves `a5` at the work area.
fn scene(m: &mut impl Machine, t: u32) {
    platforms::move_with_scene(m, t);
    let mut r = m.regs();
    r.a[5] = P::SCRATCH_BASE;
    m.set_regs(r);
}

/// Common end of the loops: if off screen, removed on the next frame
/// (`$099794`).
fn tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(40 + 16);
    let mut r = m.regs();
    r.a[0] = L::MARGINS;
    m.set_regs(r);
    let out = items::out_of_view_seen(m, t, Some(L::MARGINS));
    when(m, t, out, L::GONE);
    Flow::Return
}

/// Starts the animation of `table` by variant (`+$70`), unless the entry is
/// `$FFFFFFFF`.
fn variant_anim(m: &mut impl Machine, t: u32, table: u32) {
    let v = u32::from(m.read_u16(t + L::VARIANT));
    let a = m.read_u32(table.wrapping_add(v << 2));
    let mut r = m.regs();
    r.a[0] = a;
    m.set_regs(r);
    if taken(m, a != L::NO_ANIM, 16) {
        anim::start(m, t, a);
    }
}

/// Sprite attribute, priority 4 and end of the setup (`+$12` bit 1).
fn finish_setup(m: &mut impl Memory, t: u32, attr: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | L::PRIORITY);
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f & !L::SPAWNING);
}

/// Usual setup: graphic, still, onto the ground and facing by the parameter.
fn ground_setup(m: &mut impl Machine, t: u32, gfx: u16) {
    human_death::alloc_regs(m, t, gfx);
    manual_icons::stop_motion(m, t);
    collision::snap_to_ground(m, t);
    grunt::facing_from_param(m, t);
}

// ---------------------------------------------------------------------------
// Standing / appearing (templates 195, 196, 201 and 202).
// ---------------------------------------------------------------------------

/// Templates 195 (`variant` 1) and 196 (0): standing from the start. Original:
/// `Mob_Tmpl195_Init_098f40` / `Mob_Tmpl196_Init_098fa2`.
pub fn stand_init(m: &mut impl Machine, k: usize, variant: u16) -> Flow {
    let t = m.task_register();
    init_with(m, t, k, variant);
    set_handler(m, t, L::STAND);
    Flow::Return
}

/// Templates 201 (`variant` 1) and 202 (0): appear with an animation. Original:
/// `Mob_Tmpl201_Init_0990bc` / `Mob_Tmpl202_Init_09911e`.
pub fn appear_init(m: &mut impl Machine, k: usize, variant: u16) -> Flow {
    let t = m.task_register();
    init_with(m, t, k, variant);
    set_handler(m, t, L::APPEAR);
    Flow::Return
}

fn init_with(m: &mut impl Machine, t: u32, k: usize, variant: u16) {
    m.spend(if k < 2 { 30 } else { 20 } + 172);
    human_death::alloc_regs(m, t, L::GFX[k]);
    manual_icons::stop_motion(m, t);
    collision::snap_to_ground(m, t);
    grunt::facing_from_param(m, t);
    m.write_u16(t + L::VARIANT, variant);
    finish_setup(m, t, L::ATTR_BACK);
}

/// Walks on the ground; off it, falls. Original: `Mob_Stand_099004`.
pub fn stand(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(78 + 28);
    grunt::vel_x_from_param(m, t);
    m.write_u16(t + L::HP, 1);
    variant_anim(m, t, L::STAND_ANIMS);
    set_handler(m, t, L::STAND_LOOP);
    stand_loop(m)
}

/// Original: `Mob_Stand_099004__L099036`.
pub fn stand_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16);
    prisoner::move_ground(m, t);
    let go = prisoner::probe(m, t);
    when(m, t, go, L::FALL);
    anim::step(m, t);
    tail(m, t)
}

/// Falls until on ground and stands again. Original: `Mob_Flee2_099070`.
pub fn fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::VEL_Y, L::FALL_VEL);
    set_handler(m, t, L::FALL_LOOP);
    fall_loop(m)
}

/// Original: `Mob_Flee2_099070__L099082`.
pub fn fall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16);
    collision::fall(m, t);
    let go = !prisoner::probe(m, t);
    when(m, t, go, L::STAND);
    anim::step(m, t);
    tail(m, t)
}

/// Entrance animation; at the end stays standing. Original:
/// `Mob_Appear_099180`.
pub fn appear(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(50 + 28);
    variant_anim(m, t, L::APPEAR_ANIMS);
    set_handler(m, t, L::APPEAR_LOOP);
    appear_loop(m)
}

/// Original: `Mob_Appear_099180__L0991a6`.
pub fn appear_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::STAND);
    tail(m, t)
}

// ---------------------------------------------------------------------------
// The sitting one (template 207).
// ---------------------------------------------------------------------------

/// Original: `Mob_Tmpl207_Init_0991da`.
pub fn sit_init(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(180);
    human_death::alloc_regs(m, t, L::GFX_ONE);
    collision::snap_to_ground(m, t);
    manual_icons::stop_motion(m, t);
    grunt::facing_from_param(m, t);
    finish_setup(m, t, L::ATTR_FRONT);
    set_handler(m, t, L::SIT);
    Flow::Return
}

/// Sitting; after a while, gives a little jump when hit. The hits are discarded
/// every frame. Original: `Mob_Sit_09921a`.
pub fn sit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    m.write_u16(t + L::TIMER, L::SIT_WAIT);
    m.write_u16(t + L::HP, 1);
    anim::start(m, t, L::A_SIT);
    set_handler(m, t, L::SIT_LOOP);
    sit_loop(m)
}

/// Original: `Mob_Sit_09921a__L099238`.
pub fn sit_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44 + 16);
    scene(m, t);
    anim::step(m, t);
    let n = m.read_u16(t + L::TIMER);
    let waiting = taken(m, n != 0, 12) && {
        m.write_u16(t + L::TIMER, n - 1);
        branch(m, n - 1 != 0)
    };
    if !waiting {
        // `$02870A` leaves in `d0` the side of the impact.
        m.spend(16);
        let side = fort::hit_side(m, t);
        let mut r = m.regs();
        r.d[0] = (r.d[0] & 0xFFFF_0000) | u32::from(side.unwrap_or(0));
        m.set_regs(r);
        when(m, t, side.is_some(), L::SIT_HOP);
    }
    let f = m.read_u8(t + L::FLAGS_13);
    m.write_u8(t + L::FLAGS_13, f & !L::HIT);
    tail(m, t)
}

/// Original: `Mob_Sit_Hop_099288`.
pub fn sit_hop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::TIMER, L::HOP_FRAMES);
    anim::start(m, t, L::A_SIT_HOP);
    set_handler(m, t, L::SIT_HOP_LOOP);
    sit_hop_loop(m)
}

/// Original: `Mob_Sit_Hop_099288__L0992a0`.
pub fn sit_hop_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    scene(m, t);
    anim::step(m, t);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    let go = n == 0;
    when(m, t, go, L::SIT);
    tail(m, t)
}

// ---------------------------------------------------------------------------
// Those who only animate (templates 208 and 222).
// ---------------------------------------------------------------------------

/// Original: `Mob_Tmpl208_Init_0992d8`.
pub fn idle_init(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k < 2 { 30 } else { 20 } + 208);
    human_death::alloc_regs(m, t, L::GFX[k]);
    manual_icons::stop_motion(m, t);
    collision::snap_to_ground(m, t);
    grunt::facing_from_param(m, t);
    anim::set_attr(m, t, L::ATTR_BACK);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | L::PRIORITY);
    m.write_u16(t + L::HP, 1);
    anim::start(m, t, L::A_LOOP208);
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f & !L::SPAWNING);
    set_handler(m, t, L::LOOP);
    Flow::Return
}

/// Template 222: five variants of graphic and animation. Original:
/// `Mob_Tmpl222_Init_0996b6`.
pub fn loop_init(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k < 4 { 66 } else { 56 } + 160);
    human_death::alloc_regs(m, t, L::GFX_LOOP[k]);
    anim::start(m, t, L::A_LOOP222[k]);
    manual_icons::stop_motion(m, t);
    collision::snap_to_ground(m, t);
    grunt::facing_from_param(m, t);
    finish_setup(m, t, L::ATTR_BACK);
    set_handler(m, t, L::LOOP);
    Flow::Return
}

/// Vehicle setup, entry `e` (0..4: class 0 with gunner, class 1 that flees,
/// class 1 with gunner, class 1 without). With `keep_facing` (the `+6` entries
/// in the template table) it is not turned to the left. Original:
/// `Hostage_Tmpl4C_0645a8` (`+$00`, `+$50`, `+$74`, `+$84` and each one `+6`).
/// Original: `Mob_PhysLoop_09976a`.
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scene(m, t);
    anim::step(m, t);
    tail(m, t)
}

// ---------------------------------------------------------------------------
// The walkers (templates 209, 210 and 211).
// ---------------------------------------------------------------------------

/// Template 209. Original: `Mob_Tmpl209_Init_099346`.
pub fn walker_init(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k < 2 { 30 } else { 20 });
    human_death::alloc_regs(m, t, L::GFX[k]);
    walker_reset(m)
}

/// Settles on the ground again and walks. Original: `Mob_Tmpl209_Reset_09936c`.
pub fn walker_reset(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(164);
    anim::start(m, t, L::A_WALKER);
    anim::set_attr(m, t, L::ATTR_BACK);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | L::PRIORITY);
    collision::snap_to_ground(m, t);
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f & !L::SPAWNING);
    set_handler(m, t, L::WALKER);
    Flow::Return
}

/// Templates 210 and 211: like 209 with another animation. Original:
/// `Mob_Tmpl210_Init_099446` / `Mob_Tmpl211_Init_0994a2`.
pub fn walker_init_with(m: &mut impl Machine, k: usize, script: u32) -> Flow {
    let t = m.task_register();
    m.spend(if k < 2 { 30 } else { 20 } + 164);
    human_death::alloc_regs(m, t, L::GFX[k]);
    collision::snap_to_ground(m, t);
    anim::set_attr(m, t, L::ATTR_BACK);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | L::PRIORITY);
    anim::start(m, t, script);
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f & !L::SPAWNING);
    set_handler(m, t, L::WALKER);
    Flow::Return
}

/// Template 210. Original: `Mob_Tmpl210_Init_099446`.
pub fn walker210_init(m: &mut impl Machine, k: usize) -> Flow {
    walker_init_with(m, k, L::A_WALKER210)
}

/// Template 211. Original: `Mob_Tmpl211_Init_0994a2`.
pub fn walker211_init(m: &mut impl Machine, k: usize) -> Flow {
    walker_init_with(m, k, L::A_WALKER211)
}

/// Walks on the ground; off it, settles again. Original:
/// `Mob_Tmpl209_Body_0993a2`.
pub fn walker(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    manual_icons::stop_motion(m, t);
    grunt::facing_from_param(m, t);
    grunt::vel_x_from_param(m, t);
    m.write_u16(t + L::HP, 1);
    set_handler(m, t, L::WALKER_LOOP);
    walker_loop(m)
}

/// Original: `Mob_Tmpl209_Body_0993a2__L0993c0`.
pub fn walker_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16);
    prisoner::move_ground(m, t);
    let go = prisoner::probe(m, t);
    when(m, t, go, L::WALKER_RESET);
    anim::step(m, t);
    tail(m, t)
}

/// Falls until on ground. Original: `Mob_Flee3_0993fa`.
pub fn walker_fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::VEL_Y, L::FALL_VEL);
    set_handler(m, t, L::WALKER_FALL_LOOP);
    walker_fall_loop(m)
}

/// Original: `Mob_Flee3_0993fa__L09940c`.
pub fn walker_fall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16);
    collision::fall(m, t);
    let go = !prisoner::probe(m, t);
    when(m, t, go, L::WALKER_RESET);
    anim::step(m, t);
    tail(m, t)
}

// ---------------------------------------------------------------------------
// Those who run to the left (templates 220 and 221).
// ---------------------------------------------------------------------------

/// Original: `Mob_Tmpl220_Init_0994fe`.
pub fn runner_init(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(180);
    ground_setup(m, t, L::GFX_ONE);
    finish_setup(m, t, L::ATTR_BACK);
    set_handler(m, t, L::RUN);
    Flow::Return
}

/// Runs to X `RUN_STOP_X` and stops. Original: `Mob_RunLeft_09953e`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::HP, 1);
    anim::start(m, t, L::A_RUN);
    set_handler(m, t, L::RUN_LOOP);
    run_loop(m)
}

fn reached_stop(m: &mut impl Memory, t: u32) -> bool {
    m.read_u16(t + L::X) as i16 <= L::RUN_STOP_X
}

/// The `bgt` of [`reached_stop`].
fn past_stop(m: &mut impl Memory, t: u32) -> bool {
    let past = !reached_stop(m, t);
    branch(m, past)
}

/// Original: `Mob_RunLeft_09953e__L099556`.
pub fn run_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene(m, t);
    anim::step(m, t);
    let go = reached_stop(m, t);
    when(m, t, go, L::RUN_STOP);
    tail(m, t)
}

/// Original: `Mob_RunLeft_Stop_099590`.
pub fn run_stop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::A_RUN_STOP);
    set_handler(m, t, L::RUN_STOP_LOOP);
    idle_loop(m)
}

/// Original: `Mob_Tmpl221_Init_0995cc`.
pub fn runner2_init(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(192);
    ground_setup(m, t, L::GFX_RUNNER2);
    m.write_u8(t + L::STOPPED, 0);
    finish_setup(m, t, L::ATTR_BACK);
    set_handler(m, t, L::RUN2);
    Flow::Return
}

/// Runs; the first time it reaches `RUN_STOP_X` stops for a moment. Original:
/// `Mob_RunLeft2_099610`.
pub fn run2(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::HP, 1);
    anim::start(m, t, L::A_RUN2);
    set_handler(m, t, L::RUN2_LOOP);
    run2_loop(m)
}

/// Original: `Mob_RunLeft2_099610__L099628`.
pub fn run2_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    scene(m, t);
    anim::step(m, t);
    let first = m.read_u8(t + L::STOPPED) == 0;
    if taken(m, first, 16) && !past_stop(m, t) {
        m.spend(40);
        m.write_u8(t + L::STOPPED, 0xFF);
        set_handler(m, t, L::RUN2_WAIT);
    }
    tail(m, t)
}

/// Original: `Mob_RunLeft2_Wait_099670`.
pub fn run2_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::A_RUN2_WAIT);
    set_handler(m, t, L::RUN2_WAIT_LOOP);
    run2_wait_loop(m)
}

/// Original: `Mob_RunLeft2_Wait_099670__L099682`.
pub fn run2_wait_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::RUN2);
    tail(m, t)
}

/// Removed (`$099794`, jump to the scheduler).
pub fn gone(m: &mut impl Machine) -> Flow {
    m.spend(8);
    tasks::finish(m)
}

// ---------------------------------------------------------------------------
// Walkers who react to hits (templates 174–179).
// ---------------------------------------------------------------------------

/// Back-facing attribute and priority 4 (without touching `+$12`).
fn attr_back(m: &mut impl Memory, t: u32) {
    anim::set_attr(m, t, L::ATTR_BACK);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | L::PRIORITY);
}

fn clear_spawning(m: &mut impl Memory, t: u32) {
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, f & !L::SPAWNING);
}

fn clear_hit(m: &mut impl Memory, t: u32) {
    let f = m.read_u8(t + L::FLAGS_13);
    m.write_u8(t + L::FLAGS_13, f & !L::HIT);
}

/// `$02870A` leaving in `d0` the side of the impact (used by the caller).
fn hit_side_d0(m: &mut impl Machine, t: u32) -> Option<u16> {
    let side = fort::hit_side(m, t);
    let mut r = m.regs();
    r.d[0] = (r.d[0] & 0xFFFF_0000) | u32::from(side.unwrap_or(0));
    m.set_regs(r);
    side
}

/// Template 174: walks from the start. Original: `Mob_Tmpl174_Init_0989bc`.
pub fn walk_init(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    human_death::alloc_regs(m, t, L::WALK_GFX);
    m.write_u16(t + L::LAND_KIND, 0);
    grunt::facing_from_param(m, t);
    clear_spawning(m, t);
    set_handler(m, t, L::WALK);
    Flow::Return
}

/// Walks on the ground; falls when off it and, when hit, cowers. Original:
/// `Mob_Walk_0989e0`.
pub fn walk(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    m.write_u8(t + L::STRUCK, 0);
    manual_icons::stop_motion(m, t);
    collision::snap_to_ground(m, t);
    attr_back(m, t);
    walk_go(m)
}

/// Original: `Mob_Walk_0989e0+$28`.
pub fn walk_go(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    m.write_u16(t + L::HP, 1);
    grunt::vel_x_from_param(m, t);
    clear_hit(m, t);
    anim::start(m, t, L::A_WALK);
    set_handler(m, t, L::WALK_LOOP);
    walk_loop(m)
}

/// Original: `Mob_Walk_0989e0+$4C`.
pub fn walk_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 28);
    prisoner::move_ground(m, t);
    let air = prisoner::probe(m, t);
    when(m, t, air, L::FLEE);
    anim::step(m, t);
    let struck = m.read_u8(t + L::STRUCK) != 0;
    if taken(m, struck, 26) {
        clear_hit(m, t);
    } else {
        m.spend(16);
        let hit = hit_side_d0(m, t).is_some();
        when(m, t, hit, L::HIT_STATE);
    }
    tail(m, t)
}

/// Hit: cowers and walks again (no longer minding hits). Original:
/// `Mob_Hit_098a88`.
pub fn hit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u8(t + L::STRUCK, 0xFF);
    anim::start(m, t, L::A_HIT);
    set_handler(m, t, L::HIT_LOOP);
    hit_loop(m)
}

/// Original: `Mob_Hit_098a88+$18`.
pub fn hit_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::WALK_GO);
    tail(m, t)
}

/// Template 175: waits still for one cycle and starts walking. Original:
/// `Mob_Tmpl175_Init_098ad4`.
pub fn idle175_init(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(124);
    human_death::alloc_regs(m, t, L::WALK_GFX);
    manual_icons::stop_motion(m, t);
    grunt::facing_from_param(m, t);
    m.write_u16(t + L::LAND_KIND, 0);
    clear_spawning(m, t);
    set_handler(m, t, L::IDLE175);
    Flow::Return
}

/// Original: `Mob_Tmpl175_Idle_098afe`.
pub fn idle175(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(144);
    collision::snap_to_ground(m, t);
    attr_back(m, t);
    m.write_u16(t + L::HP, 1);
    anim::start(m, t, L::A_IDLE175);
    set_handler(m, t, L::IDLE175_LOOP);
    idle175_loop(m)
}

/// Original: `Mob_Tmpl175_Idle_098afe+$34`.
pub fn idle175_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::WALK);
    tail(m, t)
}

/// Falls until on ground and goes back to the state in its table (`+$80`).
/// Original: `Mob_Flee_098b66`.
pub fn flee(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::VEL_Y, L::FALL_VEL);
    set_handler(m, t, L::FLEE_LOOP);
    flee_loop(m)
}

/// Original: `Mob_Flee_098b66+$12`.
pub fn flee_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16);
    collision::fall(m, t);
    let go = !prisoner::probe(m, t);
    when(m, t, go, L::LAND);
    anim::step(m, t);
    tail(m, t)
}

/// Jumps (without setting it as state) to entry `+$80` of the return table on
/// touching ground. Original: `Mob_DispatchBy80_098bb2`.
pub fn land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(66);
    let k = m.read_u16(t + L::LAND_KIND).wrapping_mul(4);
    let h = m.read_u32(L::LAND_TABLE.wrapping_add(k as i16 as u32));
    let mut r = m.regs();
    r.d[0] = (r.d[0] & 0xFFFF_0000) | u32::from(k);
    r.a[0] = h;
    m.set_regs(r);
    Flow::Goto(h)
}

/// Templates 176 (`hits` = None) and 177 (takes `HITS_176` hits from behind).
/// Original: `Mob_Tmpl176_Init_098bc6`.
pub fn body_init(m: &mut impl Machine, hits: Option<u16>) -> Flow {
    let t = m.task_register();
    init_variant(m, t, hits);
    set_handler(m, t, L::BODY);
    Flow::Return
}

/// `+$70` = variant, `+$72` = hits, graphic and end of the setup.
fn init_variant(m: &mut impl Machine, t: u32, hits: Option<u16>) {
    m.spend(if hits.is_none() { 22 } else { 24 } + 104);
    match hits {
        None => m.write_u16(t + L::VARIANT, 0),
        Some(n) => {
            m.write_u16(t + L::VARIANT, 1);
            m.write_u16(t + L::HITS_LEFT, n);
        }
    }
    human_death::alloc_regs(m, t, L::BODY_GFX);
    m.write_u16(t + L::LAND_KIND, 1);
    m.write_u8(t + L::STRUCK, 0);
    clear_spawning(m, t);
}

/// Onto the ground and walk. Original: `Mob_Tmpl176_Body_098c00`.
pub fn body(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(126);
    manual_icons::stop_motion(m, t);
    collision::snap_to_ground(m, t);
    grunt::facing_from_param(m, t);
    grunt::vel_x_from_param(m, t);
    attr_back(m, t);
    body_go(m)
}

/// Return after falling (entry 1 of the table at `+$80`). Original:
/// `Mob_Tmpl176_Body_098c00+$32`.
pub fn body_land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(26);
    grunt::vel_x_from_param(m, t);
    body_go(m)
}

/// Turns around and steps 8 pixels aside. Original:
/// `Mob_Tmpl176_Body_098c00+$3C`.
pub fn body_turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48 + 12);
    let f = m.read_u8(t + L::FACING) ^ 1;
    m.write_u8(t + L::FACING, f);
    let v = m.read_u16(t + L::VEL_X).wrapping_neg();
    m.write_u16(t + L::VEL_X, v);
    taken(m, f & 1 == 0, 4);
    let d = if f & 1 != 0 { L::TURN_STEP } else { L::TURN_STEP.wrapping_neg() };
    let x = m.read_u16(t + L::X).wrapping_add(d);
    m.write_u16(t + L::X, x);
    body_go(m)
}

/// Original: `Mob_Tmpl176_Body_098c00+$5A`.
pub fn body_go(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(62 + 44);
    m.write_u16(t + L::HP, 1);
    variant_anim(m, t, L::BODY_ANIMS);
    clear_hit(m, t);
    set_handler(m, t, L::BODY_LOOP);
    body_loop(m)
}

/// Walks; hit from the front cowers (and drops what he carries), from behind
/// takes `+$72` hits with a pause. Original: `Mob_Tmpl176_Body_098c00+$8C`.
pub fn body_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32 + 16 + 28);
    prisoner::move_ground(m, t);
    let knock = m.read_u8(t + L::FLAGS_5A) & L::KNOCK != 0;
    when(m, t, knock, L::HIT2);
    let air = prisoner::probe(m, t);
    when(m, t, air, L::FLEE);
    anim::step(m, t);
    let struck = m.read_u8(t + L::STRUCK) != 0;
    if taken(m, struck, 26) {
        clear_hit(m, t);
        return tail(m, t);
    }
    m.spend(16);
    let side = hit_side_d0(m, t);
    if taken(m, side.is_some(), 12) {
        let side = side.unwrap_or(0);
        let armored = m.read_u16(t + L::VARIANT) != 0;
        let from_back = taken(m, armored, 28)
            && {
                let back = side.wrapping_sub(1) == u16::from(m.read_u8(t + L::FACING) & 1);
                taken(m, back, 12)
            }
            && {
                let n = m.read_u16(t + L::HITS_LEFT).wrapping_sub(1);
                m.write_u16(t + L::HITS_LEFT, n);
                taken(m, n != 0, 38)
            };
        if !from_back {
            m.spend(28);
        }
        set_handler(m, t, if from_back { L::PAUSE } else { L::HIT2 });
    }
    tail(m, t)
}

/// Hit: the first time drops what he carries; cowers and turns around.
/// Original: `Mob_Hit2_098d22`.
pub fn hit2(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24 + 64);
    m.write_u8(t + L::STRUCK, 0xFF);
    let carries = m.read_u16(t + L::VARIANT) != 0;
    if taken(m, carries, 60) {
        let d = tasks::spawn(m, L::DROP, t);
        anim::copy_sprite_pos(m, t, d);
        m.write_u16(t + L::VARIANT, 0);
    }
    anim::start(m, t, L::A_HIT2);
    set_handler(m, t, L::HIT2_LOOP);
    hit2_loop(m)
}

/// Original: `Mob_Hit2_098d22+$36`.
pub fn hit2_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::BODY_TURN);
    tail(m, t)
}

/// Templates 178 (`hits` = None) and 179 (takes `HITS_178`): like 176 with an
/// entrance script. Original: `Mob_Tmpl178_Init_098d8c`.
pub fn body178_init(m: &mut impl Machine, hits: Option<u16>) -> Flow {
    let t = m.task_register();
    init_variant(m, t, hits);
    set_handler(m, t, L::BODY178);
    Flow::Return
}

/// Original: `Mob_Tmpl178_Body_098dc6`.
pub fn body178(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(166 + 28);
    manual_icons::stop_motion(m, t);
    collision::snap_to_ground(m, t);
    grunt::facing_from_param(m, t);
    grunt::vel_x_from_param(m, t);
    attr_back(m, t);
    variant_anim(m, t, L::BODY178_ANIMS);
    set_handler(m, t, L::BODY178_LOOP);
    body178_loop(m)
}

/// Original: `Mob_Tmpl178_Body_098dc6+$54`.
pub fn body178_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::BODY_GO);
    tail(m, t)
}

/// Pause after a hit from behind. Original: `Mob_Pause_098e4e`.
pub fn pause(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::A_PAUSE);
    set_handler(m, t, L::PAUSE_LOOP);
    pause_loop(m)
}

/// Original: `Mob_Pause_098e4e+$12`.
pub fn pause_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene(m, t);
    clear_hit(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::BODY_GO);
    tail(m, t)
}

/// What he drops on the first hit: thrown in his facing. Original:
/// `Mob_Drop_098e9a`.
pub fn drop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(224 + 64);
    human_death::alloc_regs(m, t, L::BODY_GFX);
    attr_back(m, t);
    manual_icons::stop_motion(m, t);
    let v = super::player_death::set_vx_facing(m, t, L::DROP_VX);
    m.write_u16(t + L::VEL_X, v);
    m.write_u16(t + L::VEL_Y, L::DROP_VY);
    m.write_u16(t + L::ACC_Y, L::DROP_ACC_Y);
    m.write_u16(t + L::ACC_X, 0);
    // The original asks for a random number and does not use it.
    super::rng::next(m);
    let v = m.read_u16(t + L::VEL_X).wrapping_add(L::DROP_VX_ADD);
    m.write_u16(t + L::VEL_X, v);
    let left = m.read_u8(t + L::FACING) & 1 != 0;
    if taken(m, left, 12) {
        m.write_u16(t + L::VEL_X, v.wrapping_neg());
    }
    let mut r = m.regs();
    r.d[0] = (r.d[0] & 0xFFFF_0000) | u32::from(v);
    m.set_regs(r);
    anim::start(m, t, L::A_DROP);
    set_handler(m, t, L::DROP_LOOP);
    drop_loop(m)
}

/// Original: `Mob_Drop_098e9a+$7C`.
pub fn drop_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let mut r = m.regs();
    r.a[5] = crate::layout::collision::SCRATCH_BASE;
    m.set_regs(r);
    let at = (r.d[3] as u16, r.d[4] as u16);
    super::motion::on_entity_pos(m, t, |m| super::motion::move_e(m, t, at));
    anim::step(m, t);
    tail(m, t)
}

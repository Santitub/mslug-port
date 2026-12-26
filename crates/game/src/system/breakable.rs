//! Breakable objects (templates $1F, $22, $23 and $24).
//!
//! They do not start until they enter from the right of the screen (X < $140).
//! They follow the scene, face the player and react with an animation when the
//! player comes near (or, template $1F, stands in front). When hit they give
//! points by attack class, play a breaking animation and drop pieces, which are
//! smaller template $1F objects themselves (`+$99` counts how many are left).
//! Scripts can also drop splinters that fly, do damage and explode on the
//! ground.
//! Original: `asm/props/late_props_turrets_05e000.s` (`Breakable_Tmpl1F_05fd78`
//! … `Breakable_PieceRng_0603c4`).

use super::{anim, banner, fort, hits, items, manual_icons, motion, pickup, platforms, rng, slug, soldier, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{breakable as L, collision as C, platforms as P, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn scene(m: &mut impl Machine, t: u32) {
    platforms::move_with_scene(m, t);
    let mut r = m.regs();
    r.a[5] = P::SCRATCH_BASE;
    m.set_regs(r);
}

/// Nearest player in X (or the second one, like the original, if there is
/// none), leaving a0 pointing at them. Returns their X minus its own.
fn player_dx(m: &mut impl Machine, t: u32) -> u16 {
    let p = pickup::nearest_player_x(m, t).unwrap_or(crate::layout::PLAYER_ENTITY[1]);
    let mut r = m.regs();
    r.a[0] = p;
    m.set_regs(r);
    m.read_u16(p + L::X).wrapping_sub(m.read_u16(t + L::X))
}

/// Common end: breaks if hit; removed if out of view. Original: the end of each
/// loop, with `Offworld_Box2C21BC_06037c`.
fn tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16);
    let side = fort::hit_side(m, t);
    let mut r = m.regs();
    r.d[0] = (r.d[0] & 0xFFFF_0000) | u32::from(side.unwrap_or(0));
    r.a[0] = L::MARGINS;
    m.set_regs(r);
    when(m, t, side.is_some(), L::BREAK);
    // `jsr $06037C`: margins, query and C flag.
    m.spend(16 + 36 + 36);
    let out = items::out_of_view_seen(m, t, Some(L::MARGINS));
    branch(m, !out);
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Loop that waits for the script to end and looks at the player again.
fn script_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::IDLE);
    tail(m, t)
}

// ---------------------------------------------------------------------------
// Altas.
// ---------------------------------------------------------------------------

/// Waits to enter the screen; meanwhile it only follows the scene.
fn wait_entry(m: &mut impl Machine, t: u32) -> bool {
    m.spend(16);
    let inside = (m.read_u16(t + L::X) as i16) < L::START_X;
    if branch(m, inside) {
        return true;
    }
    m.spend(32);
    scene(m, t);
    false
}

/// Common setup: graphic, full size, orientation from the parameter, attribute,
/// health 1, still.
fn setup(m: &mut impl Machine, t: u32) {
    anim::alloc_entry(m, t, L::GFX);
    for off in L::SHRINK {
        m.write_u8(t + off, L::FULL);
    }
    let f = m.read_u8(t + L::PARAM) & 1;
    m.write_u8(t + L::FACING, f);
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    m.write_u16(t + L::HP, 1);
    manual_icons::stop_motion(m, t);
}

/// Template $1F (and the pieces): variant `v` of the initial script. Original:
/// `Breakable_Tmpl1F_05fd78` (+$0, +$10, +$20) y `Breakable_Init_05fdb6`.
pub fn init(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(if v == 2 { 36 } else { 46 });
    anim::start(m, t, L::S_1F[v]);
    if !wait_entry(m, t) {
        return Flow::Return;
    }
    m.spend(144);
    setup(m, t);
    set_handler(m, t, L::INIT_LOOP);
    init_loop(m)
}

pub fn init_loop(m: &mut impl Machine) -> Flow {
    script_loop(m)
}

/// Templates $22 (`k` = 0) and $23 (1): react when the player comes near.
/// Original: `Breakable_Tmpl22_05ff64` / `Breakable_Tmpl23_060050`.
pub fn init_near(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    if !wait_entry(m, t) {
        return Flow::Return;
    }
    start_near(m, k)
}

/// Setup of templates $22/$23 without waiting to enter the screen. Original:
/// `Breakable22_Init_05ff76` / `Breakable23_Init_060062`.
pub fn start_near(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(180);
    setup(m, t);
    if let Some(s) = L::S_NEAR[k] {
        anim::start(m, t, s);
    }
    set_handler(m, t, L::NEAR_LOOP[k]);
    near_loop(m, k)
}

/// Template $24 (`k` = 2): variant `v` of the initial script. Original:
/// `Breakable_Tmpl24_06013c` (+$0, +$10, +$20, +$30).
pub fn init_24(m: &mut impl Machine, v: usize) -> Flow {
    let t = m.task_register();
    m.spend(if v == 3 { 36 } else { 46 });
    anim::start(m, t, L::S_24[v]);
    if !wait_entry(m, t) {
        return Flow::Return;
    }
    m.spend(144);
    setup(m, t);
    set_handler(m, t, L::NEAR_LOOP[2]);
    near_loop(m, 2)
}

/// With the player within 32 pixels, goes to its reaction. Original:
/// `Breakable22_Init_05ff76+$46`, `Breakable23_Init_060062+$46`,
/// `Breakable24_Init_06018a+$3A`.
pub fn near_loop(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(96 + 34 + 16);
    scene(m, t);
    anim::step(m, t);
    let dx = player_dx(m, t) as i16;
    // Absolute value (`$0603B4`).
    taken(m, dx < 0, 4);
    when(m, t, dx.wrapping_abs() <= L::NEAR, L::NEAR_NEXT[k]);
    tail(m, t)
}

// ---------------------------------------------------------------------------
// Estados.
// ---------------------------------------------------------------------------

/// Watches the player; when the count ends it turns and, if the player is in
/// front, reacts. Original: `Breakable_Idle_05fe26`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    let n = soldier::by_difficulty(m, t, L::D_IDLE);
    m.write_u16(t + L::TIMER, n);
    anim::start(m, t, L::S_IDLE);
    set_handler(m, t, L::IDLE_LOOP);
    idle_loop(m)
}

pub fn idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    scene(m, t);
    anim::step(m, t);
    let timed = m.read_u16(t + L::TIMER) != L::NO_TIMER;
    if taken(m, timed, 0) && countdown(m, t) {
        m.spend(28);
        set_handler(m, t, L::TURN);
    }
    m.spend(80);
    let behind = player_dx(m, t) >> 15;
    let ahead = u16::from(m.read_u8(t + L::FACING) & 1) == behind;
    when(m, t, ahead, L::REACT[0]);
    tail(m, t)
}

/// Takes two from the count (checking for zero after each one).
fn countdown(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16);
    let a = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, a);
    if branch(m, a == 0) {
        return true;
    }
    m.spend(16);
    let b = a.wrapping_sub(1);
    m.write_u16(t + L::TIMER, b);
    !branch(m, b != 0)
}

/// Turns to the player. Original: `Breakable_Turn_05fec0`.
pub fn turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(124);
    let dx = player_dx(m, t);
    m.write_u16(t + L::VEL_X, dx << 1);
    anim::start(m, t, L::S_TURN);
    set_handler(m, t, L::TURN_LOOP);
    turn_loop(m)
}

pub fn turn_loop(m: &mut impl Machine) -> Flow {
    script_loop(m)
}

/// Reaction of template `k` ($1F, $22, $23). Original:
/// `Breakable_Destroyed_05ff1c`, `Breakable22_Destroyed_060008`,
/// `Breakable23_Destroyed_0600f4`.
pub fn react(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_REACT[k]);
    set_handler(m, t, L::REACT_LOOP[k]);
    react_loop(m)
}

pub fn react_loop(m: &mut impl Machine) -> Flow {
    script_loop(m)
}

/// Hit: points, a random breaking script and, at the end, a piece. Original:
/// `Breakable_SpawnPiece_060210`.
pub fn shatter(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(74);
    hits::award_own_points(m, t);
    let (i, _) = rng::below(m, 2);
    let s = m.read_u32(L::BREAK_SCRIPTS + (u32::from(i) << 2));
    let mut r = m.regs();
    r.a[0] = s;
    m.set_regs(r);
    m.spend(28);
    if taken(m, s != L::NO_SCRIPT, 16) {
        anim::start(m, t, s);
    }
    set_handler(m, t, L::BREAK_LOOP);
    shatter_loop(m)
}

pub fn shatter_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    scene(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 24) {
        spawn_piece(m, t);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Drops a random piece (one of the three scripts of template $1F) if any are
/// left. Original: `Breakable_PieceRng_0603c4`.
fn spawn_piece(m: &mut impl Machine, t: u32) {
    m.spend(12 + 16);
    let n = m.read_u8(t + L::PIECES).wrapping_sub(1);
    m.write_u8(t + L::PIECES, n);
    if branch(m, n & 0x80 != 0) {
        return;
    }
    m.spend(32 + 100);
    let (v, _) = rng::next(m);
    taken(m, v & 3 == 3, 4);
    let k = u32::from(v & 3).min(2);
    let h = m.read_u32(L::PIECE_HANDLERS + (k << 2));
    let o = tasks::spawn(m, h, t);
    anim::copy_sprite_pos(m, t, o);
    m.write_u8(o + L::PIECES, n);
    let mut r = m.regs();
    r.a[0] = o;
    r.a[1] = h;
    m.set_regs(r);
}

// ---------------------------------------------------------------------------
// Esquirlas.
// ---------------------------------------------------------------------------

/// Drops a splinter (called by a script). Original:
/// `Breakable_SpawnShards_06034c`.
pub fn spawn_shard(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(140);
    let o = tasks::spawn(m, L::SHARD, t);
    anim::copy_sprite_pos(m, t, o);
    let y = m.read_u16(o + L::Y).wrapping_add(L::SHARD_DY);
    m.write_u16(o + L::Y, y);
    let vx = m.read_u16(t + L::VEL_X);
    m.write_u16(o + L::VEL_X, vx);
    m.write_u16(o + L::VEL_Y, L::SHARD_VY);
    m.write_u16(o + L::ACC_X, 0);
    let ay = m.read_u16(o + L::ACC_Y).wrapping_add(L::SHARD_AY);
    m.write_u16(o + L::ACC_Y, ay);
    let mut r = m.regs();
    r.a[0] = o;
    m.set_regs(r);
    Flow::Return
}

/// Splinter that spins through the air, does damage and explodes. Original:
/// `Breakable_Shard_06025e`.
pub fn shard(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(252);
    for g in L::SHARD_GFX {
        anim::alloc_entry(m, t, g);
    }
    for off in L::SHRINK {
        m.write_u8(t + off, L::FULL);
    }
    m.write_u16(t + L::ATTR, L::ATTR_SHARD);
    m.write_u8(t + L::FACING, 0);
    m.write_u32(t + L::ATTACKS, L::SHARD_ATTACKS);
    let mut r = m.regs();
    r.a[0] = L::SHARD_ATTACKS;
    m.set_regs(r);
    slug::clear_flags13(m, t);
    m.write_u16(t + L::TIMER, 0);
    anim::start(m, t, L::S_SHARD);
    set_handler(m, t, L::SHARD_LOOP);
    shard_loop(m)
}

pub fn shard_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let mut r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    r.a[5] = C::SCRATCH_BASE;
    m.set_regs(r);
    let landed = motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    if branch(m, landed) {
        return boom(m, t);
    }
    m.spend(156);
    cycle_color(m, t);
    let vx = ((m.read_u16(t + L::VEL_X) as i16) >> 4) as u16;
    let vy = ((m.read_u16(t + L::VEL_Y) as i16) >> 4) as u16;
    let a = u16::from(banner::atan2(m, vx, vy)) >> 3;
    m.write_u16(t + L::ANGLE, a);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let spent = m.read_u8(t + L::FLAGS_13) & L::SPENT != 0;
    if branch(m, spent) {
        return boom(m, t);
    }
    let mut r = m.regs();
    r.a[0] = L::SHARD_MARGINS;
    m.set_regs(r);
    // `jsr $060398`.
    m.spend(16 + 36 + 36);
    let out = items::out_of_view(m, t, Some(L::SHARD_MARGINS));
    branch(m, !out);
    if !branch(m, !out) {
        return boom(m, t);
    }
    m.spend(16);
    Flow::Return
}

/// Rotates the colour among the three stored. Original:
/// `Breakable_ShardVel_060322`.
fn cycle_color(m: &mut impl Memory, t: u32) {
    m.spend(82 + 16);
    let i = u32::from(m.read_u16(t + L::TIMER) & 3) * 2;
    let c = m.read_u16(t + L::COLORS + i);
    m.write_u16(t + L::COLOR, c);
    let n = m.read_u16(t + L::TIMER).wrapping_add(1);
    let wrap = (n as i16) >= L::COLOR_COUNT as i16;
    let n = if taken(m, wrap, 12) { 0 } else { n };
    m.write_u16(t + L::TIMER, n);
}

/// Explodes and is removed.
fn boom(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(72);
    let o = tasks::spawn(m, L::BOOM, t);
    anim::copy_sprite_pos(m, t, o);
    m.write_u16(o + L::ATTR, L::ATTR_BOOM);
    let mut r = m.regs();
    r.a[0] = o;
    m.set_regs(r);
    tasks::finish(m)
}

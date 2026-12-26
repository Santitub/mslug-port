//! Formation of flyers: a manager that first releases some jumpers and then
//! keeps up to eight slots of flyers that follow a path (`path_script`), each
//! with its pilot, shadow and an accompanying part. When shot down they fall in
//! one of several ways (by attack type, at random) and explode into pieces and
//! shrapnel; the pilot jumps or escapes.
//!
//! Task hierarchy:
//!
//! - manager (`STATE` = jumpers finished): creates `COUNT` jumpers and, when
//!   all have finished, becomes the slot manager: every `PERIOD_SPAWN` frames
//!   it fills a free slot with a flyer, up to `MAX_ACTIVE` at a time and `LEFT`
//!   in total;
//! - slot flyer: picks place and path (`place`) and creates a fixed-path flyer
//!   that tells it when done (`STATE`); then creates the part, the lights and
//!   the pilot and flies its path;
//! - pilot: follows the flyer with an offset per pose; if the flyer turns or is
//!   hit, he jumps and falls; crushed or hit, he escapes.
//!
//! Original: `Squad_MgrInit_0800a6` … `LeaSprite_08185e`
//! (`asm/enemies/squad/deploy_module_07fbd2.s`, `death_handlers_080736.s`,
//! `para_squad_module_081816.s`) and `Entity_SetField14By106F28_05e81e`. The
//! decompilation's names speak of a squad; here each part is named for what it
//! does.

use super::{anim, explosion, fort, hits, items, manual_icons, motion, path_script, prisoner, rng, shrapnel, slug, soldier, sound, spawner, tasks, trig, turret, video};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{formation as L, task as T};
use crate::mem::{Flow, Machine, Memory};
use L::h as H;

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

fn layer(m: &mut impl Memory, t: u32, attr: u16, bits: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | bits);
}

fn spawn_here(m: &mut impl Memory, t: u32, handler: u32) -> u32 {
    let c = tasks::spawn(m, handler, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

fn copy_shade(m: &mut impl Memory, from: u32, to: u32) {
    for f in L::SHADE {
        let v = m.read_u8(from + f);
        m.write_u8(to + f, v);
    }
}

fn copy_aim(m: &mut impl Memory, from: u32, to: u32) {
    let a = m.read_u8(from + L::ANGLE);
    m.write_u8(to + L::ANGLE, a);
    let s = m.read_u16(from + L::SPEED);
    m.write_u16(to + L::SPEED, s);
}

fn set_bits(m: &mut impl Memory, a: u32, bits: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v | bits);
}

fn clear_bits(m: &mut impl Memory, a: u32, bits: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v & !bits);
}

fn add_u8(m: &mut impl Memory, a: u32, d: u8) -> u8 {
    let v = m.read_u8(a).wrapping_add(d);
    m.write_u8(a, v);
    v
}

fn add_u16(m: &mut impl Memory, a: u32, d: u16) -> u16 {
    let v = m.read_u16(a).wrapping_add(d);
    m.write_u16(a, v);
    v
}

fn x(m: &mut impl Memory, t: u32) -> i16 {
    m.read_u16(t + L::X) as i16
}

fn y(m: &mut impl Memory, t: u32) -> i16 {
    m.read_u16(t + L::Y) as i16
}

/// Cell the original leaves in `d3`/`d4` for the movement with collision.
fn cell(m: &mut impl Machine) -> (u16, u16) {
    let r = m.regs();
    (r.d[3] as u16, r.d[4] as u16)
}

fn move_probe(m: &mut impl Machine, t: u32) -> bool {
    let at = cell(m);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at))
}

fn move_land(m: &mut impl Machine, t: u32) -> bool {
    let at = cell(m);
    motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at))
}

fn polar_vel(m: &mut impl Memory, t: u32, angle: u16, r: i16) {
    let (vx, vy) = trig::polar(m, angle, r);
    m.write_u16(t + L::VEL_X, vx as u16);
    m.write_u16(t + L::VEL_Y, vy as u16);
}

fn reset_path(m: &mut impl Memory, t: u32, script: u32) {
    m.write_u32(t + L::SCRIPT, script);
    m.write_u16(t + L::DIST, 0);
    m.write_u8(t + L::DIST_FRAC, 0);
}

fn facing_bit0(m: &mut impl Memory, t: u32) -> usize {
    usize::from(m.read_u8(t + L::FACING) & 1)
}

/// Word of slot `k` (depth) in manager `mgr`.
fn slot(mgr: u32, k: u16) -> u32 {
    mgr + L::SLOTS + u32::from(k) * 2
}

/// `+$14` = one of the task's words `+$16`/`+$18`/`+$1A` by frame. Original:
/// `Entity_SetField14By106F28_05e81e` (`$05E826`).
pub fn spin(m: &mut impl Memory, t: u32) {
    m.spend(104);
    let i = u32::from(m.read_u8(L::FRAME_COUNTER) & 3) * 2;
    let off = m.read_u16(L::SPIN_FIELDS + i);
    let w = m.read_u16(t.wrapping_add(off as i16 as i32 as u32));
    m.write_u16(t + L::SPIN, w);
}

/// Speed by heading (bell curve from `W72`), with the sector of 16 in `W76`.
/// Original: `Sub_0008179E`.
fn speed_from_angle(m: &mut impl Memory, t: u32) {
    m.spend(250);
    let a = u32::from(m.read_u8(t + L::ANGLE));
    let bell = m.read_u16(L::BELL + (a >> 3) * 2) as i16;
    let k = m.read_u16(t + L::W72) as i16;
    m.write_u16(t + L::SPEED, ((i32::from(bell) * i32::from(k)) >> 8) as u16);
    m.write_u16(t + L::W76, (a >> 4) as u16);
}

/// Out of bounds (left, right or far up)? Original: `Squad_BoundsCheck_080efa`
/// (C).
fn out_of_bounds(m: &mut impl Memory, t: u32) -> bool {
    let (px, py) = (x(m, t), y(m, t));
    m.spend(16);
    let mut out = branch(m, px <= L::BOUNDS_X.0);
    if !out {
        m.spend(16);
        out = branch(m, px >= L::BOUNDS_X.1);
    }
    if !out {
        m.spend(16);
        out = branch(m, py >= L::BOUNDS_Y);
    }
    m.spend(if out { 36 } else { 10 + 36 });
    out
}

/// Has it come down to the ground? Original: `$080F1C` (C).
fn low(m: &mut impl Memory, t: u32) -> bool {
    let low = y(m, t) <= L::LOW_Y;
    m.spend(16);
    branch(m, low);
    m.spend(36);
    low
}

/// Has it touched a tile of the first 16 types?
fn touches_ground(m: &mut impl Memory, t: u32) -> bool {
    let (px, py) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    let k = turret::kind_at(m, t, px, py);
    if branch(m, k == 0) {
        return false;
    }
    m.spend(8);
    !branch(m, k & 0xF0 != 0)
}

// --- Manager -----------------------------------------------------------------

/// Creates the jumpers (all of the same random type) or becomes the slot
/// manager if there are none. Original: `Squad_MgrInit_0800a6`.
pub fn manager(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::STATE_21, 0);
    let kind = rng::next_regs(m) & 3;
    let n = m.read_u8(t + L::COUNT);
    if !branch(m, n != 0) {
        m.spend(44);
        set_handler(m, t, H::SLOTS);
        return Flow::Return;
    }
    m.spend(8 + crate::cycles::dbra(u32::from(n)));
    for i in 0..u16::from(n) {
        m.spend(116);
        let c = spawn_here(m, t, H::JUMPER);
        m.write_u16(c + L::KIND, kind);
        m.write_u16(c + L::INDEX, i);
    }
    m.spend(28);
    set_handler(m, t, H::MGR_WAIT);
    manager_wait(m)
}

/// Waits for all the jumpers to finish. Original:
/// `Squad_MgrSpawnLoop_0800cc+$30`.
pub fn manager_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    let go = m.read_u8(t + L::COUNT) == m.read_u8(t + L::STATE);
    when(m, t, go, H::SLOTS);
    m.spend(16);
    Flow::Return
}

/// The child tells its parent and goes. Original: `Squad_NotifyParent_0803d2`.
pub fn notify(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    let p = owner(m, t);
    add_u8(m, p + L::STATE, 1);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

/// Becomes the slot manager: empties the slots and reads the periods. Original:
/// `Squad_Mgr8Slots_0803e8`.
pub fn slots(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(324);
    for k in 0..L::SLOT_COUNT {
        m.write_u16(slot(t, k), L::FREE_SLOT);
    }
    m.write_u16(t + L::TIMER, 0);
    m.write_u8(t + L::ACTIVE_N, 0);
    m.write_u8(t + L::BUSY, 0);
    m.write_u8(t + L::USED, 0);
    for (f, table) in [(L::PERIOD_IDLE, L::T_PERIOD_IDLE), (L::PERIOD_SPAWN, L::T_PERIOD_SPAWN), (L::DEPTH, L::T_DEPTH)] {
        let v = soldier::by_difficulty(m, t, table);
        m.write_u16(t + f, v);
    }
    set_handler(m, t, H::SLOTS_LOOP);
    slots_loop(m)
}

/// With no flyers left to create, the manager ends. Original:
/// `TaskHandler_0811cc+$0A`.
fn manager_done(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(24);
    clear_bits(m, t + L::FLAGS_12, L::FLAGS_12_ACTIVE);
    crash_end(m)
}

/// Next slot: the first one used and free or, if none, the first never used.
/// Original: the two loops at `$08047E` and `$080498`.
fn free_slot(m: &mut impl Memory, used: u8, busy: u8) -> Option<u16> {
    for k in 0..8u16 {
        m.spend(16);
        if !branch(m, used & (1 << k) == 0) {
            m.spend(16);
            if branch(m, busy & (1 << k) == 0) {
                return Some(k);
            }
        }
        m.spend(12);
        branch(m, k < 7);
    }
    m.spend(4);
    for k in 0..8u16 {
        m.spend(16);
        if branch(m, used & (1 << k) == 0) {
            return Some(k);
        }
        m.spend(12);
        branch(m, k < 7);
    }
    None
}

/// Every `PERIOD_SPAWN` frames fills a slot (used and free ones first, then
/// those never used). Original: `Squad_Mgr8Slots_0803e8+$6C`.
pub fn slots_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let left = m.read_u8(t + L::LEFT) != 0;
    if !branch(m, left) {
        return manager_done(m, t);
    }
    let n = add_u16(m, t + L::TIMER, 1);
    let period = m.read_u16(t + L::PERIOD_SPAWN) as i16;
    m.spend(36);
    if branch(m, (n as i16) < period) {
        m.spend(16);
        return Flow::Return;
    }
    m.write_u16(t + L::TIMER, 0);
    let used = m.read_u8(t + L::USED);
    let busy = m.read_u8(t + L::BUSY);
    m.spend(16);
    let k = free_slot(m, used, busy);
    let Some(k) = k else {
        m.spend(10 + 28 + 16);
        set_handler(m, t, H::SLOTS_IDLE);
        return Flow::Return;
    };
    m.spend(148);
    let c = spawn_here(m, t, H::FLYER);
    m.write_u16(c + L::INDEX, k);
    set_bits(m, t + L::USED, 1 << k);
    set_bits(m, t + L::BUSY, 1 << k);
    let empty = m.read_u16(slot(t, k)) == L::FREE_SLOT;
    if taken(m, empty, 22) {
        let d = m.read_u16(t + L::DEPTH);
        m.write_u16(slot(t, k), d);
    }
    let d = m.read_u16(t + L::DEPTH);
    m.write_u16(c + L::DEPTH, d);
    let active = add_u8(m, t + L::ACTIVE_N, 1) as i8;
    let (left, max) = (m.read_u8(t + L::LEFT) as i8, m.read_u8(t + L::MAX_ACTIVE) as i8);
    m.spend(56);
    if !branch(m, active >= left) {
        m.spend(12);
        if branch(m, active < max) {
            m.spend(16);
            return Flow::Return;
        }
    }
    m.spend(28 + 16);
    set_handler(m, t, H::SLOTS_IDLE);
    Flow::Return
}

/// Waits until none is left in play, and then `PERIOD_IDLE` frames. Original:
/// `Squad_MgrIdle_080508`.
pub fn slots_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let left = m.read_u8(t + L::LEFT) != 0;
    if !branch(m, left) {
        return manager_done(m, t);
    }
    let busy = m.read_u8(t + L::ACTIVE_N) != 0;
    m.spend(12);
    if branch(m, busy) {
        m.spend(16);
        return Flow::Return;
    }
    let n = add_u16(m, t + L::TIMER, 1);
    let period = m.read_u16(t + L::PERIOD_IDLE) as i16;
    m.spend(36);
    if branch(m, (n as i16) < period) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(40 + 16);
    m.write_u16(t + L::TIMER, 0);
    set_handler(m, t, H::SLOTS_LOOP);
    Flow::Return
}

// --- Saltadores -------------------------------------------------------------

/// Jumper: placed by its type and index, moves left. Original:
/// `Squad_ChildInitTableA_080110`.
pub fn jumper(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(344);
    anim::alloc_entry(m, t, L::JUMPER_GFX);
    let row = L::JUMPER_TABLE + u32::from(m.read_u16(t + L::KIND) << 3);
    let offsets = m.read_u32(row);
    let shades = m.read_u32(row + 4);
    let i = m.read_u16(t + L::INDEX);
    let s = m.read_u8(shades + u32::from(i));
    for f in L::SHADE {
        m.write_u8(t + f, s);
    }
    let o = offsets + u32::from(i.wrapping_mul(4));
    let dx = m.read_u16(o);
    add_u16(m, t + L::X, dx);
    let dy = m.read_u16(o + 2);
    add_u16(m, t + L::Y, dy);
    m.write_u8(t + L::STATE_21, 0);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::VEL_X, L::JUMPER_VX);
    layer(m, t, 0x1000, 0x08);
    let first = m.read_u16(t + L::INDEX) == 0;
    if taken(m, first, 20) {
        sound::play(m, L::JUMPER_SOUND);
    }
    m.spend(128);
    anim::start(m, t, L::S_JUMPER);
    clear_bits(m, t + L::FLAGS_13, L::FLAGS_13_IDLE);
    spawn_here(m, t, H::SHADOW);
    set_handler(m, t, H::JUMPER_LOOP);
    jumper_loop(m)
}

/// Original: `Squad_ChildInitTableA_080110+$AA`.
pub fn jumper_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    move_probe(m, t);
    anim::step(m, t);
    let go = x(m, t) < L::JUMPER_TURN_X;
    when(m, t, go, H::JUMPER_TURN);
    m.spend(20);
    let go = items::out_of_view(m, t, None);
    when(m, t, go, H::NOTIFY);
    m.spend(16);
    Flow::Return
}

/// Turns and, when the script ends, jumps. Original:
/// `Squad_ChildAltSprite_0801ee`.
pub fn jumper_turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_JUMPER_TURN);
    set_handler(m, t, H::JUMPER_TURN_LOOP);
    jumper_turn_loop(m)
}

/// Original: `Squad_ChildAltSprite_0801ee+$12`.
pub fn jumper_turn_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    move_probe(m, t);
    let go = anim::step(m, t);
    when(m, t, go, H::JUMPER_LEAP);
    m.spend(20);
    let go = items::out_of_view(m, t, None);
    when(m, t, go, H::NOTIFY);
    m.spend(16);
    Flow::Return
}

/// Backwards jump, fading until it disappears. Original:
/// `Squad_ChildLeap_08022e`.
pub fn jumper_leap(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    polar_vel(m, t, L::JUMPER_LEAP.0, L::JUMPER_LEAP.1);
    m.write_u8(t + L::STATE_21, 0);
    m.write_u16(t + L::ACC_X, L::JUMPER_LEAP_AX);
    let first = m.read_u16(t + L::INDEX) == 0;
    if taken(m, first, 20) {
        sound::play(m, L::JUMPER_LEAP_SOUND);
    }
    m.spend(28);
    set_handler(m, t, H::JUMPER_LEAP_LOOP);
    jumper_leap_loop(m)
}

/// Original: `Squad_ChildLeap_08022e+$38`.
pub fn jumper_leap_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    move_probe(m, t);
    let waiting = m.read_u8(t + L::STATE_21) == 0;
    let bright = m.read_u8(t + L::SHADE[0]) >= 0x80;
    if taken(m, waiting, 16) && taken(m, bright, 64) {
        m.write_u8(t + L::STATE_21, 0xFF);
        layer(m, t, 0x1000, 0x0C);
    }
    m.spend(32);
    anim::step(m, t);
    let fading = m.read_u8(t + L::SHADE[0]) != 0xFF;
    if taken(m, fading, 40) {
        let s = add_u8(m, t + L::SHADE[0], 3);
        add_u8(m, t + L::SHADE[1], 3);
        if taken(m, s <= 2, 24) {
            for f in L::SHADE {
                m.write_u8(t + f, 0xFF);
            }
        }
    }
    m.spend(20);
    let go = items::out_of_view(m, t, None);
    when(m, t, go, H::NOTIFY);
    m.spend(16);
    Flow::Return
}

/// Jumper's shadow: follows the parent with its brightness. Original:
/// `TaskHandler_080996`.
pub fn shadow(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::alloc_entry(m, t, L::FLYER_GFX);
    anim::start(m, t, L::S_SHADOW);
    set_handler(m, t, H::SHADOW_LOOP);
    shadow_loop(m)
}

/// Original: `TaskHandler_080996+$1C`.
pub fn shadow_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    let p = prisoner::follow_parent(m, t);
    copy_shade(m, p, t);
    anim::step(m, t);
    Flow::Return
}

// --- Fixed-path flyer -------------------------------------------------------

/// Flyer that follows its type's path and tells the slot when done. Original:
/// `Squad_ChildInitFixed_0802e0`.
pub fn runner(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(472);
    anim::alloc_entry(m, t, L::RUNNER_GFX);
    manual_icons::stop_motion(m, t);
    let kind = m.read_u16(t + L::KIND);
    let row = L::RUNNER_POS + u32::from(kind << 3);
    for (k, f) in [L::X, L::Y, L::W72].into_iter().enumerate() {
        let v = m.read_u16(row + 2 * k as u32);
        m.write_u16(t + f, v);
    }
    for f in L::SHADE {
        m.write_u8(t + f, 0x80);
    }
    m.write_u8(t + L::STATE_21, 0xFF);
    layer(m, t, 0x1000, 0x0C);
    let script = m.read_u32(L::RUNNER_SCRIPTS + u32::from(kind.wrapping_mul(4)));
    reset_path(m, t, script);
    m.write_u8(t + L::POSE, 0);
    sound::play(m, L::JUMPER_SOUND);
    let c = spawn_here(m, t, H::BOSS_PART);
    m.write_u16(c + L::PART_DY, L::RUNNER_PART_DY);
    // The original sets the handler and returns (`rts`): the loop starts on the
    // next frame.
    set_handler(m, t, H::RUNNER_RUN);
    Flow::Return
}

/// Takes the depth of its slot (in the manager, its grandparent). Original:
/// `Squad_ChildRun_080382`.
pub fn runner_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(106);
    let k = m.read_u16(t + L::INDEX);
    let p = owner(m, t);
    let mgr = owner(m, p);
    let d = m.read_u16(slot(mgr, k));
    m.write_u16(t + L::DEPTH, d);
    set_handler(m, t, H::RUNNER_LOOP);
    runner_loop(m)
}

/// Original: `Squad_ChildRun_080382+$1E`.
pub fn runner_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    speed_from_angle(m, t);
    let go = path_script::step_ctx(m, t);
    when(m, t, go, H::NOTIFY);
    m.spend(36);
    anim::step(m, t);
    let go = items::out_of_view(m, t, None);
    when(m, t, go, H::NOTIFY);
    m.spend(16);
    Flow::Return
}

// --- Slot flyer --------------------------------------------------------------

/// Picks place (by the player's side), height, mirroring, path and speed.
/// Original: `Sub_0008169A`.
fn place(m: &mut impl Machine, t: u32) {
    m.spend(72);
    let (_, target) = tasks::pick_random_alive(m);
    m.write_u32(t + L::TARGET, target);
    let tx = x(m, target);
    let mut d2 = 0u16;
    let places = if branch(m, tx > L::PLACE_RIGHT_X) {
        L::PLACES_RIGHT
    } else if {
        m.spend(36);
        branch(m, tx <= L::PLACE_LEFT_X)
    } {
        L::PLACES_LEFT
    } else {
        m.spend(44);
        d2 = (rng::next_regs(m) & 1) << 5;
        L::PLACES_LEFT
    };
    let p = owner(m, t);
    let level = m.read_u8(p + L::LEVEL);
    m.spend(36);
    let v = if taken(m, level >= 3, 42) { rng::next_regs(m) } else { u16::from(level) };
    m.spend(358);
    let k = v & 3;
    let dy = m.read_u8(p + L::Y_TABLE + u32::from(k)) as i8;
    m.write_u16(t + L::Y, dy as i16 as u16);
    let e = places + u32::from(d2.wrapping_add(k << 3));
    let px = m.read_u16(e);
    m.write_u16(t + L::X, px);
    let dy = m.read_u16(e + 2);
    add_u16(m, t + L::Y, dy);
    let f = m.read_u16(e + 4) as u8;
    m.write_u8(t + L::FACING, f);
    let kind = m.read_u16(e + 6);
    m.write_u16(t + L::KIND, kind);
    let script = m.read_u32(L::SCRIPTS + u32::from(kind.wrapping_mul(4)));
    m.write_u32(t + L::SCRIPT, script);
    m.write_u16(t + L::DIST, 0);
    m.write_u8(t + L::DIST_FRAC, 0);
    let table = m.read_u32(L::SPEEDS + u32::from(kind.wrapping_mul(4)));
    let s = soldier::by_difficulty(m, t, table);
    m.write_u16(t + L::W72, s);
    m.write_u8(t + L::POSE, 0);
    m.write_u8(t + L::RIDER, 0xFF);
}

/// Slot flyer: creates the fixed-path flyer and waits for it. Original:
/// `Squad_ChildSpawnInit_080540`.
pub fn flyer(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(280);
    anim::alloc_entry(m, t, L::FLYER_GFX);
    m.write_u16(t + L::TIMER_KIND, L::FLYER_TIMER);
    slug::add_timer(m, t);
    set_bits(m, t + L::FLAGS_12, L::FLAGS_12_ACTIVE);
    layer(m, t, 0xC000, 0x14);
    m.write_u32(t + L::HITBOX, L::FLYER_HITBOX);
    m.write_u8(t + L::STATE, 0);
    place(m, t);
    let c = tasks::spawn(m, H::RUNNER, t);
    for f in [L::INDEX, L::KIND, L::DEPTH] {
        let v = m.read_u16(t + f);
        m.write_u16(c + f, v);
    }
    set_handler(m, t, H::FLYER_WAIT);
    flyer_wait(m)
}

/// When told, creates the part, the lights and the pilot. Original:
/// `Squad_ChildSpawnInit_080540+$64`.
pub fn flyer_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let ready = m.read_u8(t + L::STATE) != 0;
    if !branch(m, ready) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(204);
    let c = spawn_here(m, t, H::BOSS_PART);
    m.write_u16(c + L::PART_DY, L::FLYER_PART_DY);
    spawn_here(m, t, H::LIGHT);
    spawn_here(m, t, H::CMDR);
    set_handler(m, t, H::FLYER_RUN);
    Flow::Return
}

/// Original: `Squad_ChildActive_0805ee`.
pub fn flyer_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(90);
    let k = m.read_u16(t + L::INDEX);
    let p = owner(m, t);
    let d = m.read_u16(slot(p, k));
    m.write_u16(t + L::DEPTH, d);
    set_handler(m, t, H::FLYER_LOOP);
    flyer_loop(m)
}

/// Follows the path; blinks when hurt; when killed picks a fall. Original:
/// `Squad_ChildActive_0805ee+$1A`.
pub fn flyer_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    speed_from_angle(m, t);
    let go = path_script::step_ctx(m, t);
    when(m, t, go, H::PATH_DONE);
    m.spend(32);
    anim::step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 28) {
        clear_bits(m, t + L::FLAGS_13, L::FLAGS_13_IDLE);
        let plain = m.read_u8(t + L::STATE_21) == 0;
        if taken(m, plain, 36) {
            anim::start(m, t, L::S_FLYER_HIT);
        }
    }
    m.spend(52);
    fort::hit_sound(m, t, L::HIT_SOUNDS);
    let dead = fort::dead(m, t);
    if taken(m, dead, 16) {
        die(m, t);
    }
    m.spend(40);
    let go = items::out_of_view(m, t, Some(L::FLYER_BOX));
    when(m, t, go, H::LEFT_VIEW);
    m.spend(16);
    Flow::Return
}

/// Frees the slot in the manager (without counting the flyer as lost).
fn release_slot(m: &mut impl Memory, t: u32) {
    clear_bits(m, t + L::FLAGS_12, L::FLAGS_12_ACTIVE);
    let p = owner(m, t);
    let k = m.read_u16(t + L::INDEX);
    clear_bits(m, p + L::BUSY, 1 << (k & 7));
    let d = m.read_u16(t + L::DEPTH);
    m.write_u16(slot(p, k), d);
    add_u8(m, p + L::ACTIVE_N, 0xFF);
    m.write_u8(t + L::STATE, L::DEAD);
}

/// Shot down: frees the slot and picks the fall by attack type (`STATE`) and at
/// random. Original: `Sub_00080AAA`.
fn die(m: &mut impl Machine, t: u32) {
    m.spend(64);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    clear_bits(m, t + L::FLAGS_12, L::FLAGS_12_ACTIVE);
    let ridden = m.read_u8(t + L::RIDER) == 1;
    if taken(m, ridden, 12) {
        m.write_u8(t + L::RIDER, 0xFF);
    }
    m.spend(276);
    let p = owner(m, t);
    add_u8(m, p + L::LEFT, 0xFF);
    let k = m.read_u16(t + L::INDEX);
    clear_bits(m, p + L::USED, 1 << (k & 7));
    clear_bits(m, p + L::BUSY, 1 << (k & 7));
    m.write_u16(slot(p, k), L::FREE_SLOT);
    add_u8(m, p + L::ACTIVE_N, 0xFF);
    let kind = u32::from(m.read_u8(t + L::STATE));
    let table = m.read_u32(L::DEATHS + kind * 4);
    let r = u32::from(rng::next_regs(m) & 7);
    let h = m.read_u32(table + r * 4);
    set_handler(m, t, h);
}

/// Original: `$081196`.
pub fn path_done(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(142);
    release_slot(m, t);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

/// Original: `$0811E4`.
pub fn left_view(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(126);
    release_slot(m, t);
    tasks::finish(m)
}

/// Flyer lights: follow the parent and change to the other variant by the
/// parent's `STATE_21`. Original: `TaskHandler_0809cc`.
pub fn light(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    anim::alloc_entry(m, t, L::FLYER_GFX);
    m.write_u16(t + L::TIMER_KIND, L::FLYER_TIMER);
    slug::add_timer(m, t);
    anim::start(m, t, L::S_SHADOW);
    set_handler(m, t, H::LIGHT_LOOP);
    light_loop(m)
}

/// Copies from the parent what both light variants share.
fn light_follow(m: &mut impl Machine, t: u32) -> u32 {
    prisoner::follow_parent(m, t);
    let p = owner(m, t);
    let s = m.read_u16(p + L::W76);
    m.write_u16(t + L::W76, s);
    copy_shade(m, p, t);
    p
}

/// If the parent is flagged in bit 0 of `+$5A`, so is it.
fn light_tail(m: &mut impl Machine, t: u32) -> Flow {
    let p = owner(m, t);
    let marked = m.read_u8(p + L::FLAGS_5A) & 1 != 0;
    m.spend(32);
    if taken(m, marked, 16) {
        set_bits(m, t + L::FLAGS_5A, 1);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Original: `TaskHandler_0809cc+$28`.
pub fn light_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    let p = light_follow(m, t);
    let other = m.read_u8(p + L::STATE_21) == 1;
    if branch(m, other) {
        return light_b(m);
    }
    let dead = m.read_u8(p + L::STATE) == L::DEAD;
    m.spend(16);
    if branch(m, dead) {
        m.spend(8);
        return tasks::finish(m);
    }
    light_tail(m, t)
}

/// Original: `Squad_ChildInitVar2_080a40`.
pub fn light_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::alloc_entry(m, t, L::FLYER_GFX);
    anim::start(m, t, L::S_SHADOW_B);
    set_handler(m, t, H::LIGHT_B_LOOP);
    light_b_loop(m)
}

/// Original: `Squad_ChildInitVar2_080a40+$1C`.
pub fn light_b_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    prisoner::follow_parent(m, t);
    m.write_u8(t + L::FACING, 0);
    let p = owner(m, t);
    let s = m.read_u16(p + L::W76);
    m.write_u16(t + L::W76, s);
    copy_shade(m, p, t);
    let other = m.read_u8(p + L::STATE_21) == 0;
    if branch(m, other) {
        return light(m);
    }
    let dead = m.read_u8(p + L::STATE) == L::DEAD;
    m.spend(16);
    if branch(m, dead) {
        m.spend(8);
        return tasks::finish(m);
    }
    light_tail(m, t)
}

// --- Pilot -------------------------------------------------------------------

/// Has the flyer changed direction (order in the parent's `+$82`)? If it turns,
/// so does the pilot. Original: `$0808E8` (C = sigue girando).
fn turning(m: &mut impl Memory, t: u32) -> bool {
    m.spend(28);
    let p = owner(m, t);
    let order = m.read_u8(p + L::TURN);
    if branch(m, order == 0) {
        m.spend(36);
        return false;
    }
    m.write_u8(p + L::POSE, 0);
    let sector = m.read_u16(p + L::W76);
    m.spend(24);
    let flip = if branch(m, sector == 0) {
        m.spend(16);
        !branch(m, order == 2)
    } else {
        m.spend(8);
        if branch(m, sector != 8) {
            m.spend(36);
            return true;
        }
        m.spend(16);
        let go = order != 1;
        taken(m, go, 10)
    };
    m.spend(36);
    if flip {
        m.spend(16);
        let f = m.read_u8(t + L::FACING);
        m.write_u8(t + L::FACING, f ^ 3);
    }
    false
}

/// Pilot's offset by the parent's pose (and mirroring). Original:
/// `Sub_000808A0`.
fn pose_offset(m: &mut impl Memory, t: u32) {
    m.spend(128);
    let p = owner(m, t);
    let e = L::CMDR_POSES + u32::from(m.read_u8(p + L::POSE) & 7) * 8;
    let a = m.read_u16(e + 4);
    add_u16(m, t + L::ATTR, a);
    let f = m.read_u8(t + L::FACING);
    let mut dy = m.read_u16(e + 2);
    if taken(m, f & 2 != 0, 4) {
        dy = dy.wrapping_neg();
    }
    add_u16(m, t + L::Y, dy);
    let mut dx = m.read_u16(e);
    m.spend(36);
    if taken(m, f & 1 != 0, 4) {
        dx = dx.wrapping_neg();
    }
    m.spend(28);
    add_u16(m, t + L::X, dx);
}

/// Is the flyer alone (no pilot flagged)? Original: `Sub_00080932` (C).
fn riderless(m: &mut impl Memory, t: u32) -> bool {
    m.spend(28);
    let p = owner(m, t);
    let alone = m.read_u8(p + L::RIDER) == 0;
    branch(m, alone);
    m.spend(36);
    alone
}

/// Is the target player within `CMDR_NEAR` ahead? Original: `Sub_0008094A` with
/// `Squad_ProbeLeaderNear/Far`.
fn target_near(m: &mut impl Memory, t: u32) -> bool {
    let p = owner(m, t);
    m.spend(32);
    let ready = m.read_u8(p + L::RIDER) == 1;
    if !branch(m, ready) {
        m.spend(36);
        return false;
    }
    let target = m.read_u32(p + L::TARGET);
    let far = m.read_u16(p + L::KIND) as i16 >= L::CMDR_FAR_KIND;
    m.spend(32);
    branch(m, far);
    m.spend(32);
    let d = if far {
        x(m, target).wrapping_sub(x(m, t))
    } else {
        x(m, t).wrapping_sub(x(m, target))
    };
    let near = d <= L::CMDR_NEAR;
    branch(m, near != far);
    m.spend(36);
    near
}

/// Common end of the riding pilot: ends when the flyer is dead or out of view.
/// Original: `Squad_CmdrInit_08067e+$86`.
fn cmdr_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(32);
    let p = owner(m, t);
    let go = m.read_u8(p + L::STATE) == L::DEAD;
    when(m, t, go, H::FINISH);
    m.spend(40);
    let go = items::out_of_view(m, t, Some(L::FLYER_BOX));
    when(m, t, go, H::FINISH);
    m.spend(16);
    Flow::Return
}

/// Pilot. Original: `Squad_CmdrInit_08067e`.
pub fn cmdr(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(200);
    for g in L::CMDR_GFX {
        anim::alloc_entry(m, t, g);
    }
    m.write_u16(t + L::TIMER_KIND, L::CMDR_TIMER);
    slug::add_timer(m, t);
    let s = soldier::by_difficulty(m, t, L::T_CMDR_SPEED);
    m.write_u16(t + L::SPEED, s);
    anim::start(m, t, L::S_CMDR);
    set_handler(m, t, H::CMDR_LOOP);
    cmdr_loop(m)
}

/// Original: `Squad_CmdrInit_08067e+$4C`.
pub fn cmdr_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    prisoner::follow_parent(m, t);
    let turning = turning(m, t);
    if taken(m, !turning, 48) {
        pose_offset(m, t);
        spin(m, t);
        anim::step(m, t);
    }
    m.spend(16);
    let go = riderless(m, t);
    when(m, t, go, H::CMDR_JUMP);
    m.spend(16);
    let go = target_near(m, t);
    when(m, t, go, H::CMDR_JUMP);
    cmdr_tail(m, t)
}

/// Jumps off the flyer in the direction it is going. Original:
/// `TaskHandler_080736`.
pub fn cmdr_jump(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    m.write_u8(t + L::CMDR_FACING, 1);
    let p = owner(m, t);
    let mut vx = (m.read_u16(p + L::SPEED) as i16) >> 1;
    let a = m.read_u8(p + L::ANGLE);
    if taken(m, a > 0x40, 16) && taken(m, a <= 0xC0, 16) {
        m.write_u8(t + L::CMDR_FACING, 0);
        vx = vx.wrapping_neg();
    }
    m.spend(120);
    m.write_u16(t + L::VEL_X, vx as u16);
    set_bits(m, t + L::FLAGS_6B, 1 << 4);
    let p = owner(m, t);
    m.write_u8(p + L::RIDER, 0);
    anim::start(m, t, L::S_CMDR_JUMP);
    set_handler(m, t, H::CMDR_JUMP_LOOP);
    cmdr_jump_loop(m)
}

/// Original: `TaskHandler_080736+$4E`.
pub fn cmdr_jump_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    prisoner::follow_parent(m, t);
    turning(m, t);
    pose_offset(m, t);
    spin(m, t);
    let go = anim::step(m, t);
    when(m, t, go, H::CMDR_FALL);
    m.spend(10);
    cmdr_tail(m, t)
}

/// Falls loose. Original: `TaskHandler_080736+$76`.
pub fn cmdr_fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(204);
    let f = m.read_u8(t + L::CMDR_FACING);
    m.write_u8(t + L::FACING, f);
    m.write_u8(t + L::STATE, 0);
    m.write_u16(t + L::GRAVITY, L::CMDR_FALL_G);
    layer(m, t, L::CMDR_FALL_ATTR, 0);
    m.write_u16(t + L::DEPTH, 1);
    m.write_u32(t + L::HITBOX, L::CMDR_HITBOX);
    clear_bits(m, t + L::FLAGS_13, L::FLAGS_13_IDLE);
    anim::start(m, t, L::S_CMDR_FALL);
    set_handler(m, t, H::CMDR_FALL_LOOP);
    cmdr_fall_loop(m)
}

/// Original: `TaskHandler_080736+$C4`.
pub fn cmdr_fall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = move_land(m, t);
    when(m, t, go, H::CMDR_ESCAPE);
    m.spend(12);
    let high = m.read_u8(t + L::STATE) == 0;
    let sunk = taken(m, high, 16) && low(m, t);
    if high && taken(m, sunk, 60) {
        m.write_u8(t + L::STATE, 0xFF);
        let p = owner(m, t);
        let mgr = owner(m, p);
        let smoke = m.read_u8(mgr + L::FLAGS_9F) as i8 >= L::BIG_SMOKE_LEVEL;
        if taken(m, smoke, 76) {
            let c = spawn_here(m, t, H::BIG_SMOKE);
            m.write_u16(c + L::ATTR, L::SMOKE_ATTR);
            m.write_u16(c + L::Y, L::SMOKE_Y);
        }
    }
    m.spend(64);
    spin(m, t);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let go = m.read_u8(t + L::FLAGS_13) & L::FLAGS_13_CRUSHED != 0;
    when(m, t, go, H::CMDR_CRUSHED);
    m.spend(16);
    let go = fort::hit_side(m, t).is_some();
    when(m, t, go, H::CMDR_ESCAPE);
    m.spend(40);
    let go = items::out_of_view_seen(m, t, Some(L::FLYER_BOX));
    when(m, t, go, H::FINISH);
    m.spend(16);
    Flow::Return
}

/// Original: `Squad_CmdrEscapeInit_08166e`.
pub fn cmdr_escape(m: &mut impl Machine) -> Flow {
    m.spend(20);
    sound::play(m, L::CMDR_ESCAPE_SOUND);
    cmdr_crushed(m)
}

/// Estalla. Original: `Squad_CmdrEscapeNoCry_081678`.
pub fn cmdr_crushed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    layer(m, t, 0x2000, 0x14);
    video::release_task_entries(m, t);
    explosion::start(m, 5)
}

// --- Falls
// ----------------------------------------------------------------------

/// Common fall: out of bounds, into pieces; at the bottom, explodes; out of
/// view, crashes.
fn fall_checks(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16);
    let go = out_of_bounds(m, t);
    when(m, t, go, H::GIBS);
    m.spend(16);
    let go = low(m, t);
    when(m, t, go, H::WRECK_LOW);
    m.spend(40);
    let go = items::out_of_view(m, t, Some(L::FLYER_BOX));
    when(m, t, go, H::CRASH);
    m.spend(16);
    Flow::Return
}

/// Falls in a parabola for a while and may explode in the air. Original:
/// `$080B1A`.
pub fn fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    m.write_u16(t + L::VEL_Y, L::FALL_VY);
    m.write_u16(t + L::GRAVITY, L::FALL_G);
    let mut s = m.read_u16(t + L::SPEED);
    let left = m.read_u8(t + L::FACING) & 1 == 0;
    if taken(m, left, 4) {
        s = s.wrapping_neg();
    }
    m.spend(128);
    m.write_u16(t + L::VEL_X, ((s as i16) >> 1) as u16);
    let r = rng::next_regs(m);
    m.write_u16(t + L::TIMER, (r & 0x3F) + 0x3C);
    anim::start(m, t, L::S_FALL);
    set_handler(m, t, H::FALL_LOOP);
    fall_loop(m)
}

/// Original: `$080B60`.
pub fn fall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let over = add_u16(m, t + L::TIMER, 0xFFFF) == 0;
    if taken(m, over, 60) {
        set_handler(m, t, H::FALL_MOVE);
        let burst = (rng::next_regs(m) & 0xF) as i16 <= 5;
        when(m, t, burst, H::GIBS);
    }
    fall_move(m)
}

/// Original: `$080B86`.
pub fn fall_move(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = move_land(m, t);
    when(m, t, go, H::WRECK);
    m.spend(32);
    anim::step(m, t);
    let go = out_of_bounds(m, t);
    when(m, t, go, H::GIBS);
    m.spend(16);
    let go = low(m, t);
    when(m, t, go, H::WRECK_LOW);
    m.spend(40);
    let go = items::out_of_view(m, t, Some(L::FLYER_BOX));
    when(m, t, go, H::CRASH);
    m.spend(16);
    Flow::Return
}

/// Falls tumbling along a path. Original: `Squad_DeathTumble_080bd6`.
pub fn tumble(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let side = facing_bit0(m, t);
    taken(m, side != 0, 16);
    let s = L::TUMBLE[side];
    m.write_u32(t + L::SCRIPT, s);
    m.spend(78);
    m.write_u8(t + L::STATE, 0);
    m.write_u16(t + L::DIST, 0);
    m.write_u8(t + L::DIST_FRAC, 0);
    set_handler(m, t, H::TUMBLE_LOOP);
    tumble_loop(m)
}

/// Like [`tumble`], with the path by heading. Original:
/// `Squad_DeathTumbleMid_080c08`.
pub fn tumble_mid(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let a = m.read_u8(t + L::ANGLE) as i8;
    let mid = taken(m, a >= 0x18, 16) && branch(m, a <= 0x68);
    let (table, extra) = if mid { (L::TUMBLE_MID, 16) } else { (L::TUMBLE_LOW, 26) };
    let side = facing_bit0(m, t);
    m.spend(32);
    taken(m, side != 0, extra);
    m.spend(68);
    let s = table[side];
    m.write_u32(t + L::SCRIPT, s);
    m.write_u8(t + L::STATE, 0);
    m.write_u16(t + L::DIST, 0);
    m.write_u8(t + L::DIST_FRAC, 0);
    set_handler(m, t, H::TUMBLE_LOOP);
    tumble_loop(m)
}

/// Original: `Squad_DeathTumbleMid_080c08+$60`.
pub fn tumble_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    speed_from_angle(m, t);
    let go = path_script::step_ctx(m, t);
    when(m, t, go, H::CRASH);
    m.spend(56);
    anim::step(m, t);
    if touches_ground(m, t) {
        m.spend(28);
        set_handler(m, t, H::WRECK);
    }
    fall_checks(m, t)
}

/// Skids along a path, slowing down. Original: `Squad_DeathSkid_080cdc`.
pub fn skid(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let side = facing_bit0(m, t);
    taken(m, side != 0, 16);
    m.spend(84);
    let s = L::SKID[side];
    m.write_u32(t + L::SCRIPT, s);
    m.write_u8(t + L::STATE, 0);
    m.write_u16(t + L::DIST, 0);
    m.write_u8(t + L::DIST_FRAC, 0);
    let k = m.read_u16(t + L::W72);
    m.write_u16(t + L::W72, k << 1);
    set_handler(m, t, H::SKID_LOOP);
    skid_loop(m)
}

/// Original: `Squad_DeathSkid_080cdc+$32`.
pub fn skid_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    let mut k = m.read_u16(t + L::W72).wrapping_sub(m.read_u16(t + L::GRAVITY));
    if taken(m, (k as i16) < 0, 44) {
        k = 0;
        m.write_u16(t + L::GRAVITY, L::SKID_G);
        set_handler(m, t, H::SKID_BRAKE);
    }
    m.spend(28);
    m.write_u16(t + L::W72, k);
    speed_from_angle(m, t);
    skid_tail(m, t)
}

/// Original: `Squad_DeathSkidTick_080d30`.
fn skid_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16);
    let go = path_script::step_ctx(m, t);
    when(m, t, go, H::CRASH);
    m.spend(56);
    anim::step(m, t);
    if touches_ground(m, t) {
        m.spend(28);
        set_handler(m, t, H::WRECK);
    }
    m.spend(16);
    let go = low(m, t);
    when(m, t, go, H::WRECK_LOW);
    m.spend(40);
    let go = items::out_of_view(m, t, Some(L::FLYER_BOX));
    when(m, t, go, H::CRASH);
    m.spend(16);
    Flow::Return
}

/// Original: `Squad_DeathSkidTick_080d30` as an entry.
pub fn skid_tick(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    skid_tail(m, t)
}

/// Stopped, falls with collision. Original: `Squad_DeathSkidBrake_080d92`.
pub fn skid_brake(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = move_land(m, t);
    when(m, t, go, H::WRECK);
    m.spend(8);
    skid_tail(m, t)
}

/// Thrown in an arc. Original: `Squad_DeathArcJump_080e48`.
pub fn arc(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    anim::start(m, t, L::S_ARC[0]);
    let right = m.read_u8(t + L::FACING) & 1 != 0;
    if taken(m, right, 36) {
        anim::start(m, t, L::S_ARC[1]);
    }
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::STATE_21, 1);
    let a = u16::from(m.read_u8(t + L::ANGLE));
    m.spend(52);
    let sector = if taken(m, a >= 0xF8, 4) { 0 } else { a };
    m.spend(122);
    m.write_u16(t + L::W76, sector >> 4);
    let s = m.read_u16(t + L::SPEED) as i16;
    let r = s.wrapping_add(s >> 1);
    polar_vel(m, t, a, r);
    set_handler(m, t, H::ARC_LOOP);
    arc_loop(m)
}

/// Original: `Squad_DeathArcJump_080e48+$62`.
pub fn arc_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = move_probe(m, t);
    when(m, t, go, H::WRECK);
    m.spend(32);
    anim::step(m, t);
    let go = low(m, t);
    when(m, t, go, H::WRECK_LOW);
    m.spend(16);
    let go = out_of_bounds(m, t);
    when(m, t, go, H::GIBS);
    m.spend(40);
    let go = items::out_of_view(m, t, Some(L::FLYER_BOX));
    when(m, t, go, H::CRASH);
    m.spend(16);
    Flow::Return
}

// --- Estallidos -----------------------------------------------------------------

/// Explodes on the ground. Original: `Squad_DeathPieces_080f32`.
pub fn wreck(m: &mut impl Machine) -> Flow {
    // `jsr $0434DC` is an `rts`.
    let t = m.task_register();
    m.spend(42);
    wreck_pieces(m, t)
}

/// Explodes at the bottom with smoke if the manager asks for it. Original:
/// `$080F3C`.
pub fn wreck_low(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let p = owner(m, t);
    let smoke = m.read_u8(p + L::FLAGS_9F) as i8 >= L::BIG_SMOKE_LEVEL;
    if taken(m, smoke, 76) {
        let c = spawn_here(m, t, H::SMOKE_RING);
        m.write_u16(c + L::ATTR, L::SMOKE_ATTR);
        m.write_u16(c + L::Y, L::SMOKE_Y);
    }
    wreck_pieces(m, t)
}

/// Original: `$080F68`.
fn wreck_pieces(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(546);
    let c = spawn_here(m, t, L::FLASH);
    copy_shade(m, t, c);
    let c = spawner::install(m, t, L::DEBRIS_A);
    copy_shade(m, t, c);
    let c = spawn_here(m, t, H::SHARD[0]);
    copy_shade(m, t, c);
    let c = spawn_here(m, t, H::SHARD[0]);
    let f = m.read_u8(c + L::FACING);
    m.write_u8(c + L::FACING, f ^ 1);
    copy_shade(m, t, c);
    let c = spawn_here(m, t, H::SHARD[1]);
    copy_shade(m, t, c);
    let c = spawn_here(m, t, H::SHARD[2]);
    copy_shade(m, t, c);
    crash(m)
}

/// Explodes in the air: pieces (if the scroll allows) and shrapnel in its
/// direction of travel. Original: `$081018`.
pub fn gibs(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let p = owner(m, t);
    let whole = m.read_u8(p + L::FLAGS_9F) & 1 == 0;
    let pieces = taken(m, whole, 16) && !shrapnel::before_quarter(m);
    if whole && taken(m, pieces, 352) {
        for h in H::GIB {
            let c = spawn_here(m, t, h);
            copy_shade(m, t, c);
        }
    }
    m.spend(766);
    sound::stop(m, L::ENGINE_SOUND);
    let c = spawn_here(m, t, L::FLASH);
    copy_shade(m, t, c);
    let c = spawner::install(m, t, L::DEBRIS_B);
    copy_shade(m, t, c);
    copy_aim(m, t, c);
    for (k, h) in [H::SHARD_AIMED[0], H::SHARD_AIMED[0], H::SHARD_AIMED[1], H::SHARD_AIMED[2]].into_iter().enumerate() {
        let c = spawn_here(m, t, h);
        copy_shade(m, t, c);
        copy_aim(m, t, c);
        if k == 1 {
            let f = m.read_u8(c + L::FACING);
            m.write_u8(c + L::FACING, f ^ 1);
        }
    }
    crash(m)
}

/// Original: `TaskHandler_0811cc`.
pub fn crash(m: &mut impl Machine) -> Flow {
    m.spend(20);
    sound::play(m, L::CRASH_SOUND);
    crash_end(m)
}

/// Original: `TaskHandler_0811cc+$0A`.
pub fn crash_end(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    m.write_u8(t + L::STATE, L::DEAD);
    tasks::finish(m)
}

/// Called by the path: sometimes explodes into pieces. Original: `$081332`.
pub fn maybe_gibs(m: &mut impl Machine, t: u32) {
    m.spend(32);
    let burst = ((rng::next_regs(m) & 0xF) as i16) < 6;
    when(m, t, burst, H::GIBS);
    m.spend(16);
}

/// Random speed, sometimes multiplied by 1..2.5.
fn shard_scale(m: &mut impl Machine, t: u32) {
    let boost = rng::next_regs(m) as u8 as i8 <= 0;
    if taken(m, boost, 260) {
        for f in [L::VEL_X, L::VEL_Y] {
            let k = (rng::next_regs(m) & 3) + 2;
            let v = m.read_u16(t + f) as i16;
            let p = (i32::from(k as i16) * i32::from(v)) as u16;
            m.write_u16(t + f, ((p as i16) >> 1) as u16);
        }
    }
    let mut vy = m.read_u16(t + L::VEL_Y) as i16;
    m.spend(20);
    if taken(m, vy > L::SHARD_MAX_VY, 4) {
        vy = L::SHARD_MAX_VY;
    }
    m.write_u16(t + L::W74, vy as u16);
    m.write_u16(t + L::GRAVITY, L::SHARD_G);
    set_handler(m, t, H::SHARD_LOOP);
}

/// Without a speed from the parent, a default one.
fn default_speed(m: &mut impl Memory, t: u32) {
    let still = m.read_u16(t + L::SPEED) as i16 <= 0;
    m.spend(16);
    if taken(m, still, 12) {
        m.write_u16(t + L::SPEED, L::SHARD_SPEED);
    }
}

fn shard_setup(m: &mut impl Memory, t: u32) {
    m.spend(82);
    layer(m, t, L::SHARD_ATTR, 0x1C);
    anim::alloc_entry(m, t, L::SHARD_GFX);
}

/// Shrapnel `k` in a random direction. Original: `Squad_ShardSprites_08134c`
/// and the entries `$08135C`/`$08136C`.
pub fn shard(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 2 { 36 } else { 46 });
    anim::start(m, t, L::S_SHARD[k]);
    shard_setup(m, t);
    default_speed(m, t);
    m.spend(444);
    let r = rng::next_regs(m);
    let i = u32::from(((r & 0x1E) + 0x30) * 2);
    let s = m.read_u16(crate::layout::trig::SIN + i) as i16;
    let c = m.read_u16(crate::layout::trig::COS + i) as i16;
    let n = (r & 7) + 1;
    // `muls` + `asr.w #2`: only the low word is shifted.
    let sy = ((i32::from(s) * i32::from(n as i16)) as u16 as i16) >> 2;
    let speed = m.read_u16(t + L::SPEED) as i16;
    let vy = (i32::from(sy) * i32::from(speed)) >> 8;
    let vx = (i32::from(c) * i32::from(speed)) >> 8;
    m.write_u16(t + L::VEL_Y, vy as u16);
    m.write_u16(t + L::VEL_X, vx as u16);
    shard_scale(m, t);
    m.spend(62);
    shard_loop(m)
}

/// Shrapnel `k` in the direction of travel (± 16). Original:
/// `$08139C`/`$0813AC`/`Squad_ShardSpriteD2_0813dc`.
pub fn shard_aimed(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend([46, 64, 36][k]);
    anim::start(m, t, L::S_SHARD[k]);
    if k == 1 {
        let a = m.read_u8(t + L::ANGLE);
        let left = taken(m, a > 0x40, 16) && taken(m, a <= 0xC0, 22);
        let f = u8::from(!left);
        m.write_u8(t + L::FACING, f);
    }
    shard_setup(m, t);
    aimed_tail(m, t)
}

/// Speed towards angle `+$34` (± 16) at twice the rate, random scale, and
/// flight. Original: `Squad_ShardSpriteD2_0813dc+$16E`.
fn aimed_tail(m: &mut impl Machine, t: u32) -> Flow {
    default_speed(m, t);
    m.spend(148);
    let r = rng::next_regs(m);
    let a = ((r & 0x1F).wrapping_sub(0x10).wrapping_add(u16::from(m.read_u8(t + L::ANGLE)))) & 0xFF;
    let s = m.read_u16(t + L::SPEED) << 1;
    polar_vel(m, t, a, s as i16);
    shard_scale(m, t);
    m.spend(52);
    shard_loop(m)
}

/// Piece `k` (0–4) of the broken vehicle: its script and graphics, the parent
/// task's speed and angle; leaves like the directed shrapnel. Original: the
/// entries `$08140C`/`$08141E`/`$081430`/`$081442`/`$081454` (inside
/// `Squad_ShardSpriteD2_0813dc`).
pub fn piece(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 4 { 40 } else { 50 } + 134);
    anim::start(m, t, L::PIECE_SCRIPTS[k]);
    anim::alloc_entry(m, t, L::PIECE_GFX[k]);
    let p = m.read_u32(t + T::OWNER);
    for f in [L::SPEED, L::ANGLE] {
        let v = m.read_u16(p + f);
        m.write_u16(t + f, v);
    }
    layer(m, t, L::SHARD_ATTR, 0x1C);
    aimed_tail(m, t)
}

/// On touching ground bounces, slowing down, and ends. Original:
/// `Squad_ShardSpriteD2_0813dc+$20C`.
pub fn shard_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let land = move_land(m, t);
    if taken(m, land, 118) {
        m.write_u16(t + L::GRAVITY, L::SHARD_G);
        let vx = m.read_u16(t + L::VEL_X) as i16 >> 2;
        m.write_u16(t + L::VEL_X, vx as u16);
        let vy = (m.read_u16(t + L::W74) as i16 >> 1) as u16;
        m.write_u16(t + L::VEL_Y, vy);
        m.write_u16(t + L::W74, vy);
        set_handler(m, t, H::FINISH);
    }
    m.spend(56);
    anim::step(m, t);
    let go = items::out_of_view_seen(m, t, Some(L::SHARD_BOX));
    when(m, t, go, H::FINISH);
    m.spend(16);
    Flow::Return
}

// --- Calls from the paths
// -----------------------------------------------------------

/// Doubles the speed. Original: `Squad_SpeedTailFrags_0817d0`.
pub fn double_speed(m: &mut impl Memory, t: u32) {
    m.spend(32);
    let s = m.read_u16(t + L::SPEED);
    m.write_u16(t + L::SPEED, s << 1);
}

/// Original: `$0817D6`.
pub fn set_gravity(m: &mut impl Memory, t: u32) {
    m.spend(28);
    m.write_u16(t + L::GRAVITY, L::CALL_G);
}

/// Sets one of the paths' scripts. Original: `$0817DE`,
/// `Squad_LeaSprite_0817ec`/`0817fa`/`081808` y `LeaSprite_081816`.
pub fn call_script(m: &mut impl Memory, t: u32, k: usize) {
    m.spend(52);
    anim::start(m, t, L::S_CALL[k]);
}

/// Script by whether it carries a pilot. Original:
/// `LeaSpriteAlt_081824`/`081848` (with `LeaSprite_08183a`/`08185e` when it
/// does).
pub fn call_script_rider(m: &mut impl Memory, t: u32, k: usize, rider: Option<bool>) {
    let r = rider.unwrap_or_else(|| {
        let ridden = m.read_u8(t + L::RIDER) != 0;
        m.spend(12);
        branch(m, ridden)
    });
    m.spend(52);
    anim::start(m, t, L::S_CALL_RIDER[k][usize::from(r)]);
}

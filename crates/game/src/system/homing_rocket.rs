//! Homing rockets of mission 3: they fly turning towards a point (random the
//! first time, then the player) at a speed by angle; on hitting something or
//! dying they explode. Also the shell that falls in a parabola and the launch
//! sparks.
//!
//! The decompilation calls them `Scene3Prop_*`.
//!
//! Original: `Scene3Prop_Init_065668` … `Scene3Prop_Shell_065964`,
//! `Hostage_SinCos_065c64` and `Hostage_SpawnAtAngle_065ce8`.

use super::{anim, convoy, fort, hits, items, pickup, player_death, rng, sound, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{convoy as C, homing_rocket as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a);
    m.write_u16(a, v.wrapping_add(d));
}

fn attr_layer(m: &mut impl Memory, t: u32, attr: u16, layer: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + C::ATTR);
    m.write_u16(t + C::ATTR, (a & 0xFFE3) | layer);
}

fn frame(m: &mut impl Memory) -> u8 {
    m.read_u8(crate::layout::system::FRAME_COUNTER)
}

/// Rocket without graphics of its own. Original: `Scene3Prop_Init_065668`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(34);
    m.write_u16(t + L::TURN, 0);
    // Quirk of the original: writes `+$8A` of whatever task is in `a0` on
    // entry, not its own.
    let a0 = m.regs().a[0];
    m.write_u16(a0.wrapping_add(L::FUEL), 0x7FFF);
    arm(m)
}

/// Original: `Scene3Prop_Init_065668` (`$065676`).
pub fn start_gfx(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    anim::alloc_entry(m, t, L::GFX);
    anim::start(m, t, L::ANIM);
    arm(m)
}

/// Original: `Scene3Prop_Init_065668` (`$06568C`).
fn arm(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(192);
    let f = m.read_u8(t + L::FLAGS_6B);
    m.write_u8(t + L::FLAGS_6B, f | 0x10);
    sound::play(m, L::SND);
    m.write_u16(t + L::TIMER, 0);
    m.write_u16(t + L::LEG, 0);
    m.write_u8(t + L::FACING, 0);
    m.write_u16(t + L::HP, 5);
    m.write_u16(t + L::SPEED, 0x200);
    let d = m.read_u16(t + L::DIRECTION);
    m.write_u16(t + L::DIRECTION, d & 0x1F);
    attr_layer(m, t, 0xD000, 0x1C);
    set_handler(m, t, L::LOOP);
    fly(m)
}

/// Turns while it has fuel left. Original: `Scene3Prop_Init_065668` (`$0656D6`).
pub fn fly(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    add16(m, t + L::FUEL, 0xFFFF);
    let burning = m.read_u16(t + L::FUEL) as i16 > 0;
    if taken(m, burning, 64) {
        pick_goal(m, t);
        steer(m, t);
        near_goal(m, t);
        vel_by_angle(m, t);
    }
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    m.spend(16);
    let hit = super::motion::on_entity_pos(m, t, |m| super::motion::move_e_probe(m, t, at));
    when(m, t, hit, C::BOOM);
    // The original checks `+$88 < $20` here with a `trap #15`.
    m.spend(16);
    branch(m, true);
    m.spend(68);
    let d = m.read_u16(t + L::DIRECTION);
    m.write_u16(t + L::ANGLE, d);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let go = m.read_u8(t + L::FLAGS_13) & C::BLAST != 0;
    when(m, t, go, C::BOOM_D);
    m.spend(16);
    let go = fort::dead(m, t);
    when(m, t, go, C::BOOM);
    let f = m.read_u8(t + L::FLAGS_13);
    m.write_u8(t + L::FLAGS_13, f & !C::HIT);
    m.spend(36);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, C::GONE);
    m.spend(16);
    Flow::Return
}

/// Picks a destination at the end of each leg: random for the first, then the
/// player (near them for legs 2 and 3). Original: `Scene3Prop_Move_06576c`.
pub fn pick_goal(m: &mut impl Machine, t: u32) {
    m.spend(28);
    add16(m, t + L::TIMER, 0xFFFF);
    let more = m.read_u16(t + L::TIMER) as i16 > 0;
    if branch(m, more) {
        m.spend(16);
        return;
    }
    m.spend(72);
    let r = rng::next_regs(m);
    m.write_u16(t + L::TIMER, (r & 0x1F) + 0x30);
    add16(m, t + L::LEG, 1);
    let first = m.read_u16(t + L::LEG) as i16 <= 1;
    if !branch(m, !first) {
        m.spend(152);
        let i = u32::from(rng::next_regs(m) & 0xF) * 4;
        let gx = m.read_u16(L::GOALS + i);
        m.write_u16(t + L::GOAL.0, gx);
        let gy = m.read_u16(L::GOALS + i + 2);
        m.write_u16(t + L::GOAL.1, gy);
        let r = rng::next_regs(m);
        m.write_u16(t + L::SPEED, (r & 0x1F0) + 0x100);
    } else {
        m.spend(84);
        // Without players, the original uses 2P.
        let p = pickup::nearest_player_x(m, t).unwrap_or(crate::layout::PLAYER_ENTITY[1]);
        let (x, y) = (m.read_u16(p + L::X), m.read_u16(p + L::Y));
        m.write_u16(t + L::GOAL.0, x);
        m.write_u16(t + L::GOAL.1, y);
        m.write_u16(t + L::SPEED, 0x300);
        let straight = m.read_u16(t + L::LEG) as i16 > 3;
        if branch(m, straight) {
            m.spend(16);
            return;
        }
    }
    m.spend(72 + 16);
    let r = rng::next_regs(m);
    add16(m, t + L::GOAL.0, r & 0x1F);
    let r = rng::next_regs(m);
    add16(m, t + L::GOAL.1, r & 0x1F);
}

/// Turns a step towards the destination every 4 frames; C = it turned.
/// Original: `Scene3Prop_Aim_06580e` (with `Scene3Prop_Rng_065866`).
pub fn steer(m: &mut impl Machine, t: u32) -> bool {
    m.spend(24);
    let now = frame(m) & 3 == 0;
    if taken(m, now, 92) {
        let dx = m.read_u16(t + L::GOAL.0).wrapping_sub(m.read_u16(t + L::X));
        let dy = m.read_u16(t + L::GOAL.1).wrapping_sub(m.read_u16(t + L::Y));
        let want = u16::from(super::banner::atan2(m, dx, dy)) >> 3;
        let cur = m.read_u16(t + L::DIRECTION);
        if branch(m, want == cur) {
            m.spend(32);
            let v = m.read_u16(t + L::TIMER) as i16;
            m.write_u16(t + L::TIMER, (v >> 1) as u16);
        } else {
            let back = (want as i16) < cur as i16;
            taken(m, back, 4);
            m.spend(16);
            let mut d: u16 = if back { 0xFFFF } else { 1 };
            let turn = m.read_u16(t + L::TURN);
            if taken(m, turn != 0, 12) {
                d = turn;
            }
            m.spend(64);
            m.write_u16(t + L::DIRECTION, cur.wrapping_add(d) & 0x1F);
            return true;
        }
    }
    flip_turn(m, t);
    false
}

/// One time in 32 reverses the forced turn. Original: `$065870`.
fn flip_turn(m: &mut impl Machine, t: u32) {
    m.spend(24);
    let flip = rng::next_regs(m) & 0x1F == 0;
    if taken(m, flip, 12) {
        let v = m.read_u16(t + L::TURN);
        m.write_u16(t + L::TURN, v.wrapping_neg());
    }
    m.spend(36);
}

/// Near the destination the leg ends. Original: `Scene3Prop_Clamp_065888`.
pub fn near_goal(m: &mut impl Memory, t: u32) {
    m.spend(56);
    let dx = m.read_u16(t + L::X).wrapping_sub(m.read_u16(t + L::GOAL.0)) as i16;
    let dy = m.read_u16(t + L::Y).wrapping_sub(m.read_u16(t + L::GOAL.1)) as i16;
    // Four comparisons in a row; the first that fails exits.
    let far = [dx < -0x10, dx > 0x10, dy < -0x10, dy > 0x10];
    let mut near = true;
    for (i, out) in far.into_iter().enumerate() {
        m.spend(if i == 0 { 0 } else { 8 });
        if branch(m, out) {
            near = false;
            break;
        }
    }
    if near {
        m.spend(12);
        m.write_u16(t + L::TIMER, 0);
    }
    m.spend(16);
}

/// Rocket launched with initial heading `k` (0..4) and the grandparent's fuel.
/// Original: `Scene3Prop_Sound_0658be` (`+$00`, `+$0C`, `+$18`, `+$24`).
pub fn launch(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k < 3 { 18 } else { 8 } + 16);
    let (a, b) = L::HEADINGS[k];
    let left = m.read_u8(t + L::FACING) & 1 != 0;
    taken(m, left, 4);
    m.spend(146);
    let d = if left { b } else { a };
    m.write_u16(t + L::DIRECTION, d);
    let p = owner(m, t);
    let i = u32::from(m.read_u16(p + L::TURN) & 3) * 2;
    let turn = m.read_u16(L::TURNS + i);
    m.write_u16(t + L::TURN, turn);
    let gp = owner(m, p);
    let mut fuel = u16::from(m.read_u8(gp + L::STOPPED));
    if taken(m, fuel == 0, 4) {
        fuel = 0x7FFF;
    }
    m.write_u16(t + L::FUEL, fuel);
    m.spend(22);
    start_gfx(m)
}

/// Launch spark. Original: `Scene3Prop_Spark_065934`.
pub fn spark(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(118);
    anim::alloc_entry(m, t, L::SPARK_GFX);
    anim::start(m, t, L::ANIM_SPARK);
    attr_layer(m, t, 0x4000, 0x1C);
    convoy::piece_arm(m)
}

/// Shell in a parabola (flatter if it comes from below). Original:
/// `Scene3Prop_Shell_065964`.
pub fn bomb(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    let f = m.read_u8(t + L::FLAGS_6B);
    m.write_u8(t + L::FLAGS_6B, f | 0x10);
    for g in L::BOMB_GFX {
        anim::alloc_entry(m, t, g);
    }
    m.write_u8(t + L::FLICKER, 0);
    m.write_u16(t + L::HP, 8);
    let k = usize::from(m.read_u16(t + L::Y) as i16 >= L::BOMB_LOW_Y);
    let set = if branch(m, k == 0) { 68 } else { 78 };
    m.spend(set + 116);
    let (vx, vy, ay) = L::BOMB_VEL[k];
    let vx = player_death::set_vx_facing(m, t, vx);
    m.write_u16(t + L::VEL_X, vx);
    m.write_u16(t + L::VEL_Y, vy);
    m.write_u16(t + L::ACC_Y, ay);
    m.write_u16(t + L::ACC_X, 0);
    attr_layer(m, t, 0xD000, 0);
    anim::start(m, t, L::ANIM_BOMB);
    set_handler(m, t, L::BOMB_LOOP);
    bomb_loop(m)
}

/// Original: `Scene3Prop_Shell_065964` (`$065A08`).
pub fn bomb_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    let even = frame(m) & 1 == 0;
    if taken(m, even, 104) {
        let n = m.read_u8(t + L::FLICKER);
        m.write_u8(t + L::FLICKER, n.wrapping_add(1));
        let i = u32::from(n & 3) * 2;
        let k = u32::from(m.read_u16(L::FLICKER_TABLE + i) & 3) * 2;
        let p = m.read_u16(t + L::PALETTES + k);
        m.write_u16(t + L::PALETTE, p);
    }
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    m.spend(16);
    let hit = super::motion::on_entity_pos(m, t, |m| super::motion::move_e(m, t, at));
    when(m, t, hit, C::BOOM_B);
    m.spend(48);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let go = m.read_u8(t + L::FLAGS_13) & C::BLAST != 0;
    when(m, t, go, C::BOOM_D);
    m.spend(48);
    fort::hit_side(m, t);
    let f = m.read_u8(t + L::FLAGS_13);
    m.write_u8(t + L::FLAGS_13, f & !C::HIT);
    let go = fort::dead(m, t);
    when(m, t, go, C::BOOM_C);
    m.spend(56);
    fort::hit_sound(m, t, C::HIT_SOUNDS);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, C::GONE);
    m.spend(16);
    Flow::Return
}

/// Speed by heading `+$88` and `+$36`. Original: `Hostage_SinCos_065c64`.
pub fn vel_by_angle(m: &mut impl Memory, t: u32) {
    m.spend(330);
    let i = u32::from(m.read_u16(t + L::DIRECTION) << 4);
    let s = m.read_u16(L::SIN + i) as i16 as i32;
    let c = m.read_u16(L::COS + i) as i16 as i32;
    let v = m.read_u16(t + L::SPEED) as i16 as i32;
    m.write_u16(t + L::VEL_Y, ((s * v) >> 8) as u16);
    m.write_u16(t + L::VEL_X, ((c * v) >> 8) as u16);
}

/// Spark at the mouth of the tube, by heading. Original:
/// `Hostage_SpawnAtAngle_065ce8`.
pub fn spawn_spark(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(252);
    let c = tasks::spawn(m, L::SPARK, t);
    anim::copy_sprite_pos(m, t, c);
    let i = u32::from((m.read_u16(t + L::DIRECTION) << 3) & 0xFF) * 2;
    let s = (m.read_u16(L::SIN + i) as i16) >> 4;
    let co = (m.read_u16(L::COS + i) as i16) >> 4;
    let dy = s.wrapping_add(s >> 1);
    let dx = co.wrapping_add(co >> 1);
    add16(m, c + L::Y, (dy as u16).wrapping_neg());
    add16(m, c + L::X, (dx as u16).wrapping_neg());
    c
}


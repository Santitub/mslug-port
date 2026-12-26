//! Transport with a squad: a vehicle (leader) that comes and goes across the
//! screen following the player, with six pieces attached, a smoking piece that
//! drops parachuting troops and two side pieces that fire and bomb. They are
//! coordinated through the command bits in the leader's `+$72`. Includes the
//! troops, the projectiles, the escort and the wreckage. Original:
//! `asm/enemies/squad/para_squad_module_081816.s` (`TaskHandler_081908` …
//! `$083254`).

use super::{anim, banner, bounce, explosion, fort, go_arrow, hits, items, m5_boss, manual_icons, motion, pickup,
            platforms, rng, shrapnel, slug, soldier, sound, spawner, tasks, video};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{squad_carrier as L, task as T, PLAYER_ENTITY};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn parent(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + L::PARENT)
}

fn bset(m: &mut impl Memory, a: u32, b: u8) {
    let v = m.read_u8(a) | (1 << b);
    m.write_u8(a, v);
}

fn bclr(m: &mut impl Memory, a: u32, b: u8) {
    let v = m.read_u8(a) & !(1 << b);
    m.write_u8(a, v);
}

fn btst(m: &mut impl Memory, a: u32, b: u8) -> bool {
    m.read_u8(a) & (1 << b) != 0
}

fn add_w(m: &mut impl Memory, a: u32, v: u16) {
    let x = m.read_u16(a).wrapping_add(v);
    m.write_u16(a, x);
}

/// `base + off.w` (signed word offset, like `(a0,d0.w)`).
fn word_index(base: u32, off: u16) -> u32 {
    base.wrapping_add(off as i16 as i32 as u32)
}

fn flipped(m: &mut impl Memory, t: u32) -> bool {
    btst(m, t + L::FLIP, 0)
}

/// Countdown of `+$70` (signed); returns the new value.
fn tick(m: &mut impl Memory, t: u32) -> i16 {
    let v = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, v);
    v as i16
}

/// Value by difficulty from the normal or the "hard" table (`+$73`).
fn by_hard(m: &mut impl Memory, t: u32, tables: [u32; 2]) -> u16 {
    let k = usize::from(m.read_u8(t + L::HARD) != 0);
    taken(m, k == 1, 20);
    soldier::by_difficulty(m, t, tables[k])
}

/// Attribute with bits 2–4 of `+$38` set to `bits`.
fn set_attr_bits(m: &mut impl Memory, t: u32, attr: u16, bits: u16) {
    anim::set_attr(m, t, attr);
    let a = (m.read_u16(t + L::ATTR) & L::ATTR_MASK) | bits;
    m.write_u16(t + L::ATTR, a);
}

/// Script `k` of table `table` (unless null).
fn start_from(m: &mut impl Memory, t: u32, table: u32, k: u32) {
    let s = m.read_u32(table + k * 4);
    if taken(m, s != L::NONE, 16) {
        anim::start(m, t, s);
    }
}

/// Creates a child at `t`'s position.
fn spawn_here(m: &mut impl Memory, t: u32, h: u32) -> u32 {
    let c = tasks::spawn(m, h, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

/// Step of movement with collision that leaves the original's `d3`/`d4`.
fn move_probe(m: &mut impl Machine, t: u32) -> bool {
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at))
}

fn move_e(m: &mut impl Machine, t: u32) -> bool {
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at))
}

fn move_stop(m: &mut impl Machine, t: u32) -> bool {
    let row = m.regs().d[4] as u16;
    motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row))
}

fn clear_hit(m: &mut impl Memory, t: u32) -> bool {
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 16) {
        bclr(m, t + L::FLAGS_13, 3);
    }
    hit
}

// ---------------------------------------------------------------------------
// Auxiliares comunes.

/// Wobble: anchor Y = Y + `table[+$7E & 15]`; C every 16 steps. Original:
/// `Sub_00082C7C`.
fn bob(m: &mut impl Memory, t: u32, table: u32) -> bool {
    m.spend(110);
    let k = m.read_u8(t + L::BOB);
    m.write_u8(t + L::BOB, k.wrapping_add(1));
    let x = m.read_u16(t + L::X);
    m.write_u16(t + L::ANCHOR_X, x);
    let y = m.read_u16(t + L::Y).wrapping_add(m.read_u16(table + u32::from(k & 0xF) * 2));
    m.write_u16(t + L::ANCHOR_Y, y);
    let k = m.read_u8(t + L::BOB) & 0xF;
    m.write_u8(t + L::BOB, k);
    branch(m, k == 0);
    m.spend(36);
    k == 0
}

/// Anchor = position. Original: `Sub_00082CB2`.
fn reset_anchor(m: &mut impl Memory, t: u32) {
    m.spend(68);
    m.write_u8(t + L::BOB, 0);
    let x = m.read_u16(t + L::X);
    m.write_u16(t + L::ANCHOR_X, x);
    let y = m.read_u16(t + L::Y);
    m.write_u16(t + L::ANCHOR_Y, y);
}

/// At the parent's anchor. Original: `Sub_00082CC4`.
fn follow_parent(m: &mut impl Memory, t: u32) {
    m.spend(112);
    let p = parent(m, t);
    let a = m.read_u16(p + L::ATTR);
    m.write_u16(t + L::ATTR, a);
    let x = m.read_u16(p + L::ANCHOR_X);
    m.write_u16(t + L::X, x);
    let y = m.read_u16(p + L::ANCHOR_Y);
    m.write_u16(t + L::Y, y);
    let h = m.read_u8(p + L::HARD);
    m.write_u8(t + L::HARD, h);
}

/// At the parent's anchor plus its own. Original: `Sub_00082CE2`.
fn follow_offset(m: &mut impl Memory, t: u32) {
    m.spend(172);
    let p = parent(m, t);
    let g = m.read_u32(p + L::TARGET);
    m.write_u32(t + L::TARGET, g);
    let a = m.read_u16(p + L::ATTR);
    m.write_u16(t + L::ATTR, a);
    let x = m.read_u16(p + L::ANCHOR_X).wrapping_add(m.read_u16(t + L::ANCHOR_X));
    m.write_u16(t + L::X, x);
    let y = m.read_u16(p + L::ANCHOR_Y).wrapping_add(m.read_u16(t + L::ANCHOR_Y));
    m.write_u16(t + L::Y, y);
    let h = m.read_u8(p + L::HARD);
    m.write_u8(t + L::HARD, h);
}

/// Link bits of the leader: bit 6 of `+$72` (requested by a piece) goes to bit
/// 0 of `+$5A`, which is reflected in bit 7. Original: `Sub_00082D12`.
fn link_in(m: &mut impl Memory, t: u32) {
    m.spend(16);
    let asked = btst(m, t + L::ORDERS, 6);
    if taken(m, asked, 16) {
        bset(m, t + L::LINK_5A, 0);
    }
    bclr(m, t + L::ORDERS, 6);
    bclr(m, t + L::ORDERS, 7);
    m.spend(48);
    let linked = btst(m, t + L::LINK_5A, 0);
    if taken(m, linked, 16) {
        bset(m, t + L::ORDERS, 7);
    }
    m.spend(16);
}

/// Side of the piece: passes its bit 0 of `+$5A` to the parent's bit 6 and
/// takes the parent's bit 7. Original: `Sub_00082D40`.
fn link_out(m: &mut impl Memory, t: u32) {
    m.spend(16);
    let linked = btst(m, t + L::LINK_5A, 0);
    if taken(m, linked, 48) {
        bclr(m, t + L::LINK_5A, 0);
        let p = parent(m, t);
        bset(m, p + L::ORDERS, 6);
    }
    let p = parent(m, t);
    m.spend(32);
    let on = btst(m, p + L::ORDERS, 7);
    if taken(m, on, 16) {
        bset(m, t + L::LINK_5A, 0);
    }
    m.spend(16);
}

/// Goes "hard" with few side pieces left or little health. Original:
/// `Sub_00082D70`.
fn hard_check(m: &mut impl Memory, t: u32) {
    m.spend(12 + 16);
    let hard = m.read_u8(t + L::HARD) != 0;
    if branch(m, hard) {
        return;
    }
    let sides = m.read_u8(t + L::SIDES) & 3;
    m.spend(20);
    if !branch(m, sides == 0) {
        m.spend(28);
        taken(m, sides != 3, 20);
        let table = L::HARD_TABLES[usize::from(sides != 3)];
        let v = soldier::by_difficulty(m, t, table) as i16;
        m.spend(28);
        let healthy = v < m.read_u16(t + L::HP) as i16;
        if branch(m, healthy) {
            return;
        }
    }
    m.spend(12);
    m.write_u8(t + L::HARD, 0xFF);
}

fn target_x(m: &mut impl Memory, t: u32) -> i16 {
    let g = m.read_u32(t + L::TARGET);
    m.read_u16(g + L::X) as i16
}

/// Must it turn? Sets direction `+$74` (0 = to the right). Original:
/// `Sub_00082DAE`.
fn edge_check(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16);
    let held = btst(m, t + L::ORDERS, 5);
    if branch(m, held) {
        m.spend(36);
        return false;
    }
    let x = m.read_u16(t + L::X) as i16;
    m.spend(16);
    let right = if branch(m, x < L::EDGE_LEFT) {
        false
    } else {
        m.spend(16);
        if branch(m, x > L::EDGE_RIGHT) {
            true
        } else {
            m.spend(12);
            let hold = m.read_u8(t + L::HOLD) != 0;
            if branch(m, hold) {
                m.spend(36);
                return false;
            }
            m.spend(40);
            let ahead = target_x(m, t) > x;
            if !branch(m, ahead) {
                m.spend(10);
            }
            !ahead
        }
    };
    m.spend(48);
    m.write_u8(t + L::TURN, u8::from(right));
    true
}

/// Must it brake? Original: `Sub_00082E04` (C).
fn stop_check(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16 + 36);
    let held = btst(m, t + L::ORDERS, 5);
    if branch(m, held) {
        return true;
    }
    let x = m.read_u16(t + L::X) as i16;
    m.spend(16);
    if !branch(m, x < L::EDGE_LEFT) {
        m.spend(16);
        if !branch(m, x > L::EDGE_RIGHT) {
            m.spend(12);
            let hold = m.read_u8(t + L::HOLD) != 0;
            if branch(m, hold) {
                return true;
            }
        }
    }
    m.spend(12);
    let right = m.read_u8(t + L::TURN) == 0;
    branch(m, right);
    m.spend(16);
    if branch(m, if right { x > L::EDGE_RIGHT } else { x < L::TURN_LEFT }) {
        return true;
    }
    m.spend(40);
    let g = target_x(m, t);
    let passed = branch(m, if right { g < x } else { g > x });
    if !passed {
        m.spend(10);
    }
    passed
}

/// Decides the next command to the pieces. Original: `Sub_00082E7A` (C).
fn decide(m: &mut impl Memory, t: u32) -> bool {
    m.spend(20 + 36);
    let busy = m.read_u8(t + L::ORDERS) & 7 != 0;
    if branch(m, busy) {
        return false;
    }
    m.spend(16);
    let asked = btst(m, t + L::ORDERS, 4);
    if taken(m, asked, 12) {
        let hold = m.read_u8(t + L::HOLD) != 0;
        if taken(m, hold, 26) {
            bset(m, t + L::ORDERS, 2);
            return true;
        }
    }
    m.spend(16);
    let ready = btst(m, t + L::ORDERS, 3);
    if !taken(m, ready, 16) {
        return false;
    }
    let any = tasks::any_player_probe_6b(m, t);
    let walk = branch(m, any) || {
        m.spend(24);
        let r = rng::next(m).0 & 7;
        branch(m, r != 0)
    };
    m.spend(if walk { 16 } else { 26 });
    bset(m, t + L::ORDERS, u8::from(!walk));
    true
}

/// Has the parent changed state? Original: `Sub_00082EE0` (C).
fn parent_state(m: &mut impl Memory, t: u32) -> bool {
    let p = parent(m, t);
    m.spend(28 + 36);
    let changed = m.read_u8(p + L::STATE) != 0;
    branch(m, changed)
}

/// Command from the parent to the side pieces (0, 1 or 2). Original:
/// `Sub_00082EF8`.
fn parent_mode(m: &mut impl Memory, t: u32) -> u16 {
    let p = parent(m, t);
    m.spend(32 + 20);
    let first = btst(m, p + L::ORDERS, 0);
    if branch(m, first) {
        return 1;
    }
    m.spend(32);
    let second = btst(m, p + L::ORDERS, 1);
    if branch(m, second) {
        2
    } else {
        0
    }
}

/// Aiming step towards the target: `Some(d)` (−1, 0 or +1) if not aimed yet
/// (and releases the parent), `None` if already aimed (and holds it). Original:
/// `Sub_00082F24` (C; the step in `d0`).
fn aim(m: &mut impl Memory, t: u32) -> Option<u16> {
    m.spend(176);
    let g = m.read_u32(t + L::TARGET);
    add_w(m, t + L::Y, L::AIM_DY);
    let dx = m.read_u16(g + L::X).wrapping_sub(m.read_u16(t + L::X));
    let dy = m.read_u16(g + L::Y).wrapping_sub(m.read_u16(t + L::Y));
    let a = u16::from(banner::atan2(m, dx, dy));
    add_w(m, t + L::Y, L::AIM_DY.wrapping_neg());
    let want = (a.wrapping_sub(L::AIM_BASE) as i16) >> 3;
    let step = m.read_u16(t + L::STEP) as i16;
    let p = parent(m, t);
    if branch(m, want == step) {
        m.spend(68);
        m.write_u8(p + L::HOLD, 1);
        return None;
    }
    m.spend(16);
    let d: i16 = if taken(m, want <= step, 4) { -1 } else { 1 };
    let next = d.wrapping_add(step);
    m.spend(24);
    taken(m, next < 0, 4);
    m.spend(8);
    taken(m, next > L::AIM_MAX, 4);
    m.spend(64);
    let d = if !(0..=L::AIM_MAX).contains(&next) { 0 } else { d };
    m.write_u8(p + L::HOLD, 0);
    Some(d as u16)
}

/// If the target is no longer valid, takes the nearest player (its own if
/// `+$7C` = `$FF`, otherwise the parent's). Original: `Sub_00082F90`.
fn retarget(m: &mut impl Memory, t: u32) {
    m.spend(20);
    let own = m.read_u8(t + L::SLOT) == 0xFF;
    let owner = if taken(m, !own, 16) { parent(m, t) } else { t };
    m.spend(32);
    let g = m.read_u32(owner + L::TARGET);
    let lost = tasks::player_target_lost(m, t, g);
    m.spend(16);
    if branch(m, !lost) {
        return;
    }
    let g = pickup::nearest_player_x(m, t).unwrap_or(PLAYER_ENTITY[1]);
    m.spend(36);
    taken(m, !own, 16);
    m.spend(16);
    m.write_u32(owner + L::TARGET, g);
}

/// Drops a soldier from the side piece. Original: `Sub_00082FCA`.
fn spawn_soldiers(m: &mut impl Memory, t: u32) {
    m.spend(150);
    let step = u32::from(m.read_u16(t + L::STEP));
    let flip = flipped(m, t);
    let c = spawn_here(m, t, L::SMALL_BLAST);
    let mut dx = m.read_u16(L::SOLDIER_DXY + step * 4);
    let dy = m.read_u16(L::SOLDIER_DXY + step * 4 + 2);
    add_w(m, c + L::Y, dy);
    if taken(m, flip, 4) {
        dx = dx.wrapping_neg();
    }
    m.spend(256);
    add_w(m, c + L::X, dx);
    let c = spawn_here(m, t, L::RUNNER);
    let mut dx = m.read_u16(L::SOLDIER_DXY + step * 4);
    let dy = m.read_u16(L::SOLDIER_DXY + step * 4 + 2);
    add_w(m, c + L::Y, dy);
    let row = L::SOLDIER_VEL + step * 6;
    let ay = m.read_u16(row + 2);
    m.write_u16(c + L::ACCEL_Y, ay);
    let vy = m.read_u16(row + 4);
    m.write_u16(c + L::VEL_Y, vy);
    let mut vx = m.read_u16(row);
    m.spend(40);
    if taken(m, flip, 8) {
        dx = dx.wrapping_neg();
        vx = vx.wrapping_neg();
    }
    add_w(m, c + L::X, dx);
    m.write_u16(c + L::VEL_X, vx);
}

/// Shot of the side piece: shell and bomb. Original: `Sub_00083064`.
fn fire(m: &mut impl Memory, t: u32) {
    m.spend(244);
    let sub = u32::from(m.read_u16(t + L::SUB));
    let flip = flipped(m, t);
    let c = spawn_here(m, t, L::SHELL);
    let mut dx = m.read_u16(L::FIRE_DXY + sub * 4);
    let dy = m.read_u16(L::FIRE_DXY + sub * 4 + 2);
    add_w(m, c + L::Y, dy);
    let row = L::FIRE_VEL + sub * 6;
    let ay = m.read_u16(row + 2);
    m.write_u16(c + L::ACCEL_Y, ay);
    let vy = m.read_u16(row + 4);
    m.write_u16(c + L::VEL_Y, vy);
    let mut vx = m.read_u16(row);
    if taken(m, flip, 8) {
        dx = dx.wrapping_neg();
        vx = vx.wrapping_neg();
    }
    add_w(m, c + L::X, dx);
    add_w(m, c + L::VEL_X, vx);
    m.spend(148);
    sound::play(m, L::SND_FIRE);
    let c = spawn_here(m, t, L::BOMB);
    m.write_u16(c + L::STEP, sub as u16);
    let angle = (sub as u16).wrapping_shl(3).wrapping_add(0x20);
    taken(m, angle >= L::BOMB_ANGLE_MAX, 4);
    m.spend(98 + 28);
    let angle = angle.min(L::BOMB_ANGLE_MAX);
    m.write_u16(c + L::ANGLE, angle);
    let dy = m.read_u16(L::BOMB_DXY + sub * 4 + 2);
    add_w(m, c + L::Y, dy);
    let mut dx = m.read_u16(L::BOMB_DXY + sub * 4);
    if taken(m, flip, 4) {
        dx = dx.wrapping_neg();
    }
    add_w(m, c + L::X, dx);
}

/// Drops the ten troops. Original: `Sub_00083122`.
fn drop_troops(m: &mut impl Memory, t: u32) {
    m.spend(12);
    m.write_u8(t + L::COUNT, L::TROOPS);
    loop {
        m.spend(128);
        let n = m.read_u8(t + L::COUNT).wrapping_sub(1);
        m.write_u8(t + L::COUNT, n);
        let c = spawn_here(m, t, L::TROOP);
        m.write_u16(c + L::SUB, u16::from(n & 0xF));
        let s = m.read_u16(t + L::STEP);
        m.write_u16(c + L::STEP, s);
        if !branch(m, n as i8 > 0) {
            m.spend(16);
            break;
        }
    }
}

/// Three scattered troops (except with `+$7A` = 3); the `+$5E` that changes is
/// the task's own, not the children's. Original: `$083158`.
pub fn scatter_three(m: &mut impl Memory, t: u32) {
    m.spend(16);
    let full = m.read_u8(t + L::COUNT) == 3;
    if !branch(m, !full) {
        m.spend(16);
        return;
    }
    scatter_now(m, t);
}

/// The three troops, without checking `+$7A` (the original's own entry).
/// Original: `$083164`.
pub fn scatter_now(m: &mut impl Memory, t: u32) {
    m.spend(256);
    for k in 0..3u16 {
        let c = spawn_here(m, t, L::SCATTER);
        let s = m.read_u16(t + L::STEP);
        m.write_u16(c + L::STEP, s);
        m.write_u16(t + L::SUB, k);
    }
}

/// Marks the boss as shot down. Original: `$0831B8`.
pub fn mark_down(m: &mut impl Memory) {
    m.spend(32);
    m.write_u8(L::BOSS_DOWN, 1);
}

/// Creates the escape. Original: `$0831C2`.
pub fn spawn_escape(m: &mut impl Memory, t: u32) {
    m.spend(84);
    let c = spawn_here(m, t, L::ESCAPE);
    let s = m.read_u16(t + L::STEP);
    m.write_u16(c + L::STEP, s);
}

/// Wreckage of piece `+$7C`. Original: `Sub_000831DA`.
fn spawn_pair(m: &mut impl Memory, t: u32) {
    m.spend(208);
    let k = u32::from(m.read_u8(t + L::SLOT) & 7);
    for table in [L::PAIR_A, L::PAIR_B] {
        let list = m.read_u32(table + k * 4);
        let c = spawner::install(m, t, list);
        m.write_u16(c + L::ATTR, L::PAIR_ATTR);
    }
}

/// Explosion with a random offset. Original: `$08321C`.
pub fn random_blast(m: &mut impl Memory, t: u32) {
    m.spend(156);
    let c = spawn_here(m, t, L::FLASH_BLAST);
    let dx = (rng::next(m).0 & 0x1F).wrapping_sub(0x10);
    add_w(m, c + L::X, dx);
    let dy = (rng::next(m).0 & 0x3F).wrapping_sub(0x10);
    add_w(m, c + L::Y, dy);
}

/// Restos sueltos. Original: `LeaList_083254`.
pub fn scrap(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(52);
    spawner::install(m, t, L::SCRAP_LIST)
}

// ---------------------------------------------------------------------------
// Leader.

/// Vehicle setup: creates the escort, the pieces and the six attached pieces.
/// Original: `TaskHandler_081908`.
pub fn leader(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(224);
    sound::play(m, L::SND_START);
    manual_icons::stop_motion(m, t);
    tasks::spawn(m, L::ESCORT, t);
    spawn_here(m, t, L::SMOKE);
    spawn_here(m, t, L::SIDE_R);
    spawn_here(m, t, L::SIDE_L);
    m.write_u8(t + L::STEP, L::CHILDREN);
    loop {
        let c = spawn_here(m, t, L::PIECE);
        let n = m.read_u8(t + L::STEP).wrapping_sub(1);
        m.write_u8(t + L::STEP, n);
        m.write_u8(c + L::SLOT, n);
        m.spend(92);
        if !branch(m, n != 0) {
            break;
        }
    }
    m.spend(268);
    m.write_u8(t + L::HOLD, 0);
    m.write_u16(t + L::STEP, 0);
    m.write_u8(t + L::ORDERS, 0);
    m.write_u8(t + L::HARD, 0);
    m.write_u8(t + L::STATE, 0);
    m.write_u8(t + L::SIDES, L::LEADER_SIDES);
    m.write_u32(t + L::ATTACKS, L::LEADER_ATTACKS);
    set_attr_bits(m, t, 0x8000, 0x14);
    anim::alloc_entry(m, t, L::LEADER_ENTRY);
    m.write_u16(t + L::TIMER_1C, L::LEADER_TIMER);
    slug::add_timer(m, t);
    let hp = soldier::by_difficulty(m, t, L::LEADER_HP);
    m.write_u16(t + L::HP, hp);
    let g = pickup::nearest_player_x(m, t).unwrap_or(PLAYER_ENTITY[1]);
    m.write_u32(t + L::TARGET, g);
    leader_a(m)
}

fn leader_anim(m: &mut impl Memory, t: u32) {
    let k = u32::from(m.read_u16(t + L::STEP));
    start_from(m, t, L::LEADER_ANIMS, k);
}

/// End of every leader frame: commands, hardness, hits and death. Original:
/// `Sub_00081CAC`.
fn leader_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(48);
    decide(m, t);
    hard_check(m, t);
    clear_hit(m, t);
    m.spend(16);
    let go = fort::dead(m, t);
    when(m, t, go, L::LEADER_DEATH);
    m.spend(16);
    Flow::Return
}

/// Original: `TaskHandler_081908+$D8`.
pub fn leader_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(66);
    retarget(m, t);
    leader_anim(m, t);
    m.spend(28);
    set_handler(m, t, L::LEADER_A_RUN);
    leader_a_run(m)
}

/// Still until it must turn. Original: `TaskHandler_081908+$102`.
pub fn leader_a_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    platforms::move_with_scene(m, t);
    link_in(m, t);
    reset_anchor(m, t);
    anim::step(m, t);
    let go = edge_check(m, t);
    when(m, t, go, L::LEADER_B);
    m.spend(10);
    leader_tail(m, t)
}

/// Original: `TaskHandler_081908+$128`.
pub fn leader_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(62);
    m.write_u8(t + L::BOB, 0);
    leader_anim(m, t);
    m.spend(28);
    set_handler(m, t, L::LEADER_B_RUN);
    leader_b_run(m)
}

/// Wobble before starting. Original: `TaskHandler_081908+$152`.
pub fn leader_b_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    platforms::move_with_scene(m, t);
    link_in(m, t);
    let go = bob(m, t, L::BOB_A);
    when(m, t, go, L::LEADER_C);
    anim::step(m, t);
    m.spend(26);
    leader_tail(m, t)
}

/// Starts in direction `+$74`. Original: `TaskHandler_081908+$17A`.
pub fn leader_c(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    retarget(m, t);
    let s = by_hard(m, t, L::SPEED_TABLE);
    m.write_u16(t + L::SPEED, s);
    m.write_u16(t + L::VEL_X, 0);
    m.spend(56);
    let left = btst(m, t + L::TURN, 0);
    if !branch(m, !left) {
        m.spend(88);
        m.write_u16(t + L::SPEED, s.wrapping_neg());
        m.write_u16(t + L::ACCEL_X, L::TURN_ACCEL.wrapping_neg());
        anim::start(m, t, L::SCRIPT_TURN_LEFT);
        set_handler(m, t, L::LEADER_ACCEL_L);
    } else {
        m.spend(76);
        m.write_u16(t + L::ACCEL_X, L::TURN_ACCEL);
        anim::start(m, t, L::SCRIPT_TURN_RIGHT);
        set_handler(m, t, L::LEADER_ACCEL_R);
    }
    accel(m)
}

/// Accelerates to the cruising speed. Original: `TaskHandler_081908+$1C6` y
/// `+$1F4` (iguales).
pub fn accel(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    let s = m.read_u16(t + L::SPEED) as i16;
    let go = s >= m.read_u16(t + L::VEL_X) as i16;
    when(m, t, go, L::LEADER_CRUISE);
    m.spend(10);
    drive(m)
}

/// Original: `TaskHandler_081908+$20A`.
pub fn cruise(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    m.write_u16(t + L::ACCEL_X, 0);
    let s = m.read_u16(t + L::SPEED);
    m.write_u16(t + L::VEL_X, s);
    set_handler(m, t, L::LEADER_DRIVE);
    drive(m)
}

/// Moving; brakes when due. Original: `TaskHandler_081908+$21A`.
pub fn drive(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = stop_check(m, t);
    when(m, t, go, L::LEADER_BRAKE);
    drive_step(m, t)
}

/// Original: `TaskHandler_081908+$228`.
fn drive_step(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(94);
    move_probe(m, t);
    link_in(m, t);
    bob(m, t, L::BOB_B);
    anim::step(m, t);
    leader_tail(m, t)
}

/// Original: `TaskHandler_081908+$246`.
pub fn brake(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    let left = btst(m, t + L::TURN, 0);
    if !branch(m, !left) {
        m.write_u16(t + L::ACCEL_X, L::BRAKE_ACCEL);
        set_handler(m, t, L::LEADER_BRAKE_L);
    } else {
        m.write_u16(t + L::ACCEL_X, L::BRAKE_ACCEL.wrapping_neg());
        set_handler(m, t, L::LEADER_BRAKE_R);
    }
    braking(m)
}

/// Brakes until speed ≥ 0. Original: `TaskHandler_081908+$25C` y `+$27A`.
pub fn braking(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = m.read_u16(t + L::VEL_X) as i16 >= 0;
    when(m, t, go, L::LEADER_STOP);
    m.spend(10);
    drive_step(m, t)
}

/// Original: `TaskHandler_081908+$28C`.
pub fn stop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(86);
    m.write_u8(t + L::BOB, 0);
    m.write_u16(t + L::ACCEL_X, 0);
    m.write_u16(t + L::VEL_X, 0);
    leader_anim(m, t);
    m.spend(28);
    set_handler(m, t, L::LEADER_STOP_RUN);
    stop_run(m)
}

/// Wobble on stopping; then waits again. Original: `TaskHandler_081908+$2BE`.
pub fn stop_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    platforms::move_with_scene(m, t);
    link_in(m, t);
    let go = bob(m, t, L::BOB_C);
    when(m, t, go, L::LEADER_A);
    anim::step(m, t);
    m.spend(26);
    leader_tail(m, t)
}

/// Shot down: stops the music, blocks input and explodes in parts. Original:
/// `TaskHandler_081bee`.
pub fn leader_death(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(250);
    sound::stop(m, L::SND_DEATH_STOP);
    m.write_u8(t + L::ORDERS, 0);
    m.write_u8(L::INPUT_LOCK, 0);
    m.write_u8(t + L::STATE, 1);
    m.write_u16(t + L::TIMER, L::DEATH_TIME);
    m.write_u32(t + L::ATTACKS, L::NONE);
    m.write_u8(L::BOSS_DOWN, 1);
    spawn_here(m, t, L::PUFF);
    leader_anim(m, t);
    sound::play(m, L::SND_DEATH);
    set_handler(m, t, L::LEADER_DEATH_RUN);
    leader_death_run(m)
}

/// Original: `TaskHandler_081bee+$70`.
pub fn leader_death_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    platforms::move_with_scene(m, t);
    reset_anchor(m, t);
    anim::step(m, t);
    let n = tick(m, t) as u16;
    if taken(m, n == L::DEATH_WRECK_AT, 36) {
        spawner::install(m, t, L::DEATH_WRECK);
    }
    m.spend(16);
    if taken(m, n == L::DEATH_SOUND_AT, 20) {
        sound::play(m, L::SND_DEATH_B);
    }
    m.spend(12);
    if taken(m, n == 0, 16) {
        m.write_u8(L::SCENE_LOCK, 0);
    }
    m.spend(16);
    Flow::Return
}

// ---------------------------------------------------------------------------
// Piezas pegadas.

/// Original: `TaskHandler_081cd6`.
pub fn piece(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(182);
    anim::alloc_entry(m, t, L::PIECE_ENTRY);
    m.write_u16(t + L::TIMER_1C, L::PIECE_TIMER);
    slug::add_timer(m, t);
    let hp = soldier::by_difficulty(m, t, L::PIECE_HP);
    m.write_u16(t + L::HP, hp);
    let k = u32::from(m.read_u8(t + L::SLOT) & 7);
    start_from(m, t, L::PIECE_ANIMS, k);
    set_handler(m, t, L::PIECE_RUN);
    piece_run(m)
}

/// Original: `TaskHandler_081cd6+$50`.
pub fn piece_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    link_out(m, t);
    follow_parent(m, t);
    anim::step(m, t);
    clear_hit(m, t);
    m.spend(16);
    let go = fort::dead(m, t);
    when(m, t, go, L::PIECE_DEAD);
    m.spend(16);
    let go = parent_state(m, t);
    when(m, t, go, L::PIECE_DEAD);
    m.spend(16);
    Flow::Return
}

/// Broken: releases the wreckage and stays attached. Original:
/// `TaskHandler_081d64`.
pub fn piece_dead(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(134);
    spawn_pair(m, t);
    bclr(m, t + L::FLAGS_13, 0);
    m.write_u32(t + L::ATTACKS, L::NONE);
    let k = u32::from(m.read_u8(t + L::SLOT) & 7);
    start_from(m, t, L::PIECE_DEAD_ANIMS, k);
    set_handler(m, t, L::PIECE_DEAD_RUN);
    piece_dead_run(m)
}

/// Original: `TaskHandler_081d64+$3C`.
pub fn piece_dead_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    link_out(m, t);
    follow_parent(m, t);
    anim::step(m, t);
    Flow::Return
}

// ---------------------------------------------------------------------------
// Smoking piece (drops the troops).

/// Original: `TaskHandler_081db0`.
pub fn smoke(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(140);
    anim::alloc_entry(m, t, L::PIECE_ENTRY);
    m.write_u16(t + L::TIMER_1C, L::PIECE_TIMER);
    slug::add_timer(m, t);
    m.write_u8(t + L::SLOT, 0);
    m.write_u8(t + L::STATE, 0);
    m.write_u16(t + L::ANCHOR_X, 0);
    m.write_u16(t + L::ANCHOR_Y, L::SMOKE_ANCHOR_Y);
    m.write_u16(t + L::STEP, L::SMOKE_STEP);
    let v = by_hard(m, t, L::SMOKE_TIME);
    m.spend(28);
    m.write_u16(t + L::TIMER, v);
    smoke_start(m, t)
}

/// Original: `TaskHandler_081db0+$4C`.
fn smoke_start(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(64);
    anim::start(m, t, L::SMOKE_SCRIPT);
    set_handler(m, t, L::SMOKE_RUN);
    smoke_run(m)
}

fn frame_gate(m: &mut impl Memory, mask: u8) -> bool {
    m.read_u8(L::FRAME) & mask == 0
}

/// Aims and waits for the drop command. Original: `TaskHandler_081db0+$5E`.
pub fn smoke_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    follow_offset(m, t);
    link_out(m, t);
    anim::step(m, t);
    let step = aim(m, t);
    taken(m, step.is_some(), 24);
    if let Some(d) = step {
        let gate = frame_gate(m, 7);
        if taken(m, gate, 12) {
            add_w(m, t + L::STEP, d);
        }
    }
    m.spend(32);
    let p = parent(m, t);
    let go = btst(m, p + L::ORDERS, 2);
    when(m, t, go, L::SMOKE_DROP);
    m.spend(10);
    smoke_tail(m, t)
}

/// Drops the troops. Original: `TaskHandler_081db0+$9E`.
pub fn smoke_drop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(172);
    let v = by_hard(m, t, L::SMOKE_DROP_TIME);
    m.write_u16(t + L::TIMER, v);
    drop_troops(m, t);
    spawn_here(m, t, L::DROPPER);
    sound::play(m, L::SND_DROP);
    set_handler(m, t, L::SMOKE_DROP_RUN);
    smoke_drop_run(m)
}

/// Original: `TaskHandler_081db0+$E0`.
pub fn smoke_drop_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let step = aim(m, t);
    taken(m, step.is_some(), 12);
    if let Some(d) = step {
        let hard = m.read_u8(t + L::HARD) != 0;
        let gate = frame_gate(m, 7);
        if taken(m, hard, 24) && taken(m, gate, 28) {
            add_w(m, t + L::STEP, d);
            let any = tasks::any_player_probe_6b(m, t);
            if taken(m, any, 38) {
                set_handler(m, t, L::SMOKE_DROP_AIM);
            }
        }
    }
    smoke_drop_body(m, t)
}

/// Original: `TaskHandler_081db0+$116`.
pub fn smoke_drop_aim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    aim(m, t);
    smoke_drop_body(m, t)
}

/// Original: `TaskHandler_081db0+$11A`.
fn smoke_drop_body(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(76);
    follow_offset(m, t);
    link_out(m, t);
    anim::step(m, t);
    let n = tick(m, t);
    if taken(m, n <= 0, 40) {
        m.write_u8(t + L::STATE, 1);
        set_handler(m, t, L::SMOKE_EMPTY);
    }
    m.spend(16);
    if taken(m, n <= L::SMOKE_NOTIFY_AT, 32) {
        let p = parent(m, t);
        bset(m, p + L::ORDERS, 5);
    }
    m.spend(10);
    smoke_tail(m, t)
}

/// Empty: tells the parent and creates the bouncing one. Original:
/// `TaskHandler_081db0+$15A`.
pub fn smoke_empty(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(180);
    m.write_u8(t + L::STATE, 0);
    let p = parent(m, t);
    m.write_u8(p + L::HOLD, 1);
    bset(m, p + L::ORDERS, 5);
    m.write_u8(t + L::DONE, 0);
    let c = spawn_here(m, t, L::BOUNCER);
    let s = m.read_u16(t + L::STEP);
    m.write_u16(c + L::STEP, s);
    set_handler(m, t, L::SMOKE_WAIT);
    smoke_wait(m)
}

/// Original: `TaskHandler_081db0+$192`.
pub fn smoke_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    m.write_u16(t + L::TIMER, 2);
    follow_offset(m, t);
    link_out(m, t);
    anim::step(m, t);
    let go = m.read_u8(t + L::DONE) != 0;
    when(m, t, go, L::SMOKE_RESET);
    m.spend(10);
    smoke_tail(m, t)
}

/// Original: `TaskHandler_081db0+$1B8`.
pub fn smoke_reset(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    let p = parent(m, t);
    for b in [2, 4, 5] {
        bclr(m, p + L::ORDERS, b);
    }
    let v = by_hard(m, t, L::SMOKE_TIME);
    m.write_u16(t + L::TIMER, v);
    m.spend(54);
    retarget(m, t);
    smoke_start(m, t)
}

/// The parent has fallen: waits for it to end. Original: `TaskHandler_081fac`.
pub fn smoke_down(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    let p = parent(m, t);
    bclr(m, p + L::ORDERS, 2);
    bclr(m, p + L::ORDERS, 4);
    m.write_u8(t + L::STATE, 1);
    set_handler(m, t, L::SMOKE_DOWN_RUN);
    smoke_down_run(m)
}

/// Original: `TaskHandler_081fac+$20`.
pub fn smoke_down_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    follow_offset(m, t);
    link_out(m, t);
    anim::step(m, t);
    let p = parent(m, t);
    let go = m.read_u8(p + L::STATE) == L::STATE_DOWN;
    when(m, t, go, L::SMOKE_DEAD);
    m.spend(16);
    Flow::Return
}

/// Original: `TaskHandler_081ff0`.
pub fn smoke_dead(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    spawner::install(m, t, L::SMOKE_LIST_A);
    spawner::install(m, t, L::SMOKE_LIST_B);
    anim::start(m, t, L::SMOKE_DOWN_SCRIPT);
    set_handler(m, t, L::SMOKE_DEAD_RUN);
    smoke_dead_run(m)
}

/// Original: `TaskHandler_081ff0+$2A`.
pub fn smoke_dead_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    follow_offset(m, t);
    link_out(m, t);
    anim::step(m, t);
    Flow::Return
}

/// Countdown (tells the parent at the end) and fall of the parent. Original:
/// `Sub_0008202A`.
fn smoke_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(28);
    let over = tick(m, t) <= 0;
    if taken(m, over, 32) {
        let p = parent(m, t);
        bset(m, p + L::ORDERS, 4);
    }
    m.spend(16);
    let go = parent_state(m, t);
    when(m, t, go, L::SMOKE_DOWN);
    m.spend(16);
    Flow::Return
}

// ---------------------------------------------------------------------------
// Piezas laterales.

/// Right. Original: `TaskHandler_082052`.
pub fn side_r(m: &mut impl Machine) -> Flow {
    m.spend(34);
    side(m, 0)
}

/// Left (mirrored). Original: `TaskHandler_082062`.
pub fn side_l(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36);
    m.write_u8(t + L::FLIP, 1);
    side(m, 1)
}

fn side(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(156);
    let (ax, ay) = L::SIDE_ANCHOR[k];
    m.write_u16(t + L::ANCHOR_X, ax);
    m.write_u16(t + L::ANCHOR_Y, ay);
    anim::alloc_entry(m, t, L::PIECE_ENTRY);
    m.write_u16(t + L::TIMER_1C, L::SIDE_TIMER);
    slug::add_timer(m, t);
    let hp = soldier::by_difficulty(m, t, L::SIDE_HP);
    m.write_u16(t + L::HP, hp);
    m.write_u8(t + L::SLOT, 0);
    m.write_u32(t + L::ATTACKS, L::SIDE_ATTACKS);
    let v = by_hard(m, t, L::SIDE_TIME);
    m.write_u16(t + L::TIMER, v);
    m.spend(28);
    side_idle(m, t)
}

/// Original: `TaskHandler_082052+$72`.
fn side_idle(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(76);
    m.write_u16(t + L::STEP, 0);
    anim::start(m, t, L::SIDE_SCRIPT);
    set_handler(m, t, L::SIDE_RUN);
    side_run(m)
}

/// Waits for the parent's command. Original: `TaskHandler_082052+$88`.
pub fn side_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(98);
    follow_offset(m, t);
    anim::step(m, t);
    let mode = parent_mode(m, t);
    tasks::goto_by_table(m, t, L::SIDE_MODES, mode, None);
    side_tail(m, t)
}

/// Command 1: moves (when "hard", drops soldiers directly). Original:
/// `TaskHandler_082052+$AC`.
pub fn side_walk(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let hard = m.read_u8(t + L::HARD) != 0;
    if branch(m, hard) {
        return side_drop(m);
    }
    m.spend(12);
    m.write_u16(t + L::TIMER, L::SIDE_WALK_TIME);
    side_walk_anim(m)
}

/// Original: `TaskHandler_082052+$BA`.
pub fn side_walk_anim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::SIDE_SCRIPT);
    set_handler(m, t, L::SIDE_WALK_RUN);
    side_walk_run(m)
}

/// Original: `TaskHandler_082052+$CC`.
pub fn side_walk_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    let p = parent(m, t);
    bset(m, p + L::ORDERS, 0);
    follow_offset(m, t);
    anim::step(m, t);
    let over = tick(m, t) <= 0;
    if taken(m, over, 44) {
        add_w(m, t + L::STEP, 1);
        m.write_u16(t + L::TIMER, L::SIDE_WALK_TIME);
        let go = m.read_u16(t + L::STEP) & 1 == 0;
        when(m, t, go, L::SIDE_DROP);
    }
    m.spend(10);
    side_tail(m, t)
}

/// Drops a soldier. Original: `TaskHandler_082052+$10E`.
pub fn side_drop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(94);
    spawn_soldiers(m, t);
    let k = u32::from(m.read_u16(t + L::STEP));
    start_from(m, t, L::SIDE_ANIMS, k);
    set_handler(m, t, L::SIDE_DROP_RUN);
    side_drop_run(m)
}

/// Original: `TaskHandler_082052+$138`.
pub fn side_drop_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    let p = parent(m, t);
    bset(m, p + L::ORDERS, 0);
    follow_offset(m, t);
    let ended = anim::step(m, t);
    if taken(m, ended, 44) {
        set_handler(m, t, L::SIDE_WALK_ANIM);
        let go = m.read_u16(t + L::STEP) as i16 >= L::SIDE_LAST_STEP;
        when(m, t, go, L::SIDE_BACK);
    }
    m.spend(10);
    side_tail(m, t)
}

/// Original: `TaskHandler_082052+$16A`.
pub fn side_back(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::SIDE_SCRIPT);
    set_handler(m, t, L::SIDE_BACK_RUN);
    side_back_run(m)
}

/// Goes back step by step every 16 frames. Original: `TaskHandler_082052+$17C`.
pub fn side_back_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    follow_offset(m, t);
    anim::step(m, t);
    let gate = frame_gate(m, 0xF);
    if taken(m, gate, 24) {
        add_w(m, t + L::STEP, 0xFFFF);
        let go = m.read_u16(t + L::STEP) == 0;
        when(m, t, go, L::SIDE_RESET);
    }
    m.spend(10);
    side_tail(m, t)
}

/// Command 2: pause and bursts. Original: `TaskHandler_082052+$1AA`.
pub fn side_pause(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::SIDE_PAUSE_SCRIPT);
    set_handler(m, t, L::SIDE_PAUSE_RUN);
    side_pause_run(m)
}

/// Original: `TaskHandler_082052+$1BC`.
pub fn side_pause_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    follow_offset(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::SIDE_FIRE);
    m.spend(10);
    side_tail(m, t)
}

/// Original: `TaskHandler_082052+$1D4`.
pub fn side_fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(256);
    let b = by_hard(m, t, L::SIDE_BURSTS);
    m.write_u8(t + L::BURSTS, b as u8);
    let v = by_hard(m, t, L::SIDE_RATE);
    m.write_u16(t + L::TIMER, v);
    m.write_u16(t + L::SUB, 0);
    m.write_u8(t + L::STATE, 0);
    spawn_here(m, t, L::MUZZLE);
    anim::start(m, t, L::SIDE_FIRE_SCRIPT);
    set_handler(m, t, L::SIDE_FIRE_RUN);
    side_fire_run(m)
}

/// Fires bursts of 5 rounds. Original: `TaskHandler_082052+$23A`.
pub fn side_fire_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    let p = parent(m, t);
    bset(m, p + L::ORDERS, 1);
    follow_offset(m, t);
    anim::step(m, t);
    let over = tick(m, t) <= 0;
    if taken(m, over, 48 + 56) {
        fire(m, t);
        let v = by_hard(m, t, L::SIDE_RATE);
        m.write_u16(t + L::TIMER, v);
        let b = m.read_u8(t + L::BURSTS).wrapping_sub(1);
        m.write_u8(t + L::BURSTS, b);
        if taken(m, b as i8 <= 0, 32 + 56) {
            let b = by_hard(m, t, L::SIDE_BURSTS);
            m.write_u8(t + L::BURSTS, b as u8);
            add_w(m, t + L::SUB, 1);
            let go = m.read_u16(t + L::SUB) == L::SIDE_ROUNDS;
            when(m, t, go, L::SIDE_END);
        }
    }
    m.spend(10);
    side_tail(m, t)
}

/// Original: `TaskHandler_082052+$2C2`.
pub fn side_end(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u8(t + L::STATE, 1);
    anim::start(m, t, L::SIDE_END_SCRIPT);
    set_handler(m, t, L::SIDE_END_RUN);
    side_end_run(m)
}

/// Original: `TaskHandler_082052+$2DA`.
pub fn side_end_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    follow_offset(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::SIDE_RESET);
    m.spend(10);
    side_tail(m, t)
}

/// Original: `TaskHandler_082052+$2F2`.
pub fn side_reset(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(182);
    let p = parent(m, t);
    for b in [0, 1, 3] {
        bclr(m, p + L::ORDERS, b);
    }
    let v = by_hard(m, t, L::SIDE_TIME);
    m.write_u16(t + L::TIMER, v);
    retarget(m, t);
    side_idle(m, t)
}

/// Broken: tells the parent (side in bit `+$7D`) and explodes. Original:
/// `TaskHandler_082388`.
pub fn side_death(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    let p = parent(m, t);
    for b in [0, 1, 3] {
        bclr(m, p + L::ORDERS, b);
    }
    let left = flipped(m, t);
    taken(m, left, 4);
    m.spend(192);
    let side = u8::from(left);
    bclr(m, p + L::SIDES, side);
    m.write_u8(t + L::STATE, 1);
    m.write_u32(t + L::ATTACKS, L::NONE);
    let c = spawn_here(m, t, L::FLASH_BLAST);
    add_w(m, c + L::Y, L::SIDE_WRECK_DY);
    anim::start(m, t, L::SIDE_WRECK_SCRIPT);
    set_handler(m, t, L::SIDE_DEATH_RUN);
    side_death_run(m)
}

/// Original: `TaskHandler_082388+$6E`.
pub fn side_death_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    follow_offset(m, t);
    anim::step(m, t);
    Flow::Return
}

/// Countdown (tells the parent), hits and death. Original: `Sub_00082402`.
fn side_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(28);
    let over = tick(m, t) <= 0;
    if taken(m, over, 32) {
        let p = parent(m, t);
        bset(m, p + L::ORDERS, 3);
    }
    m.spend(16);
    if clear_hit(m, t) {
        m.spend(36);
        fort::hit_sound(m, t, L::SIDE_HIT_SOUNDS);
    }
    m.spend(16);
    let go = parent_state(m, t);
    when(m, t, go, L::SIDE_DEATH);
    m.spend(16);
    let go = fort::dead(m, t);
    when(m, t, go, L::SIDE_DEATH);
    m.spend(16);
    Flow::Return
}

// ---------------------------------------------------------------------------
// Finales comunes.

/// Original: `Jsr5B6ThenJmpScheduler_082456`.
pub fn kill(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

/// Original: `JmpToScheduler_082464`.
pub fn finish(m: &mut impl Machine) -> Flow {
    m.spend(8);
    tasks::finish(m)
}

/// Burns: releases its graphics and becomes a fire explosion. Original:
/// `TaskHandler_08246c`.
pub fn burn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    video::release_task_entries(m, t);
    m.write_u32(t + L::ATTACKS, L::NONE);
    explosion::start(m, 5)
}

// ---------------------------------------------------------------------------
// Troops and projectiles.

/// Hanging trooper: follows the parent with an offset from the table. Original:
/// `TaskHandler_08246c+$14`.
pub fn troop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(232);
    anim::alloc_entry(m, t, L::TROOP_ENTRY);
    let step = u32::from(m.read_u16(t + L::STEP));
    let sub = u32::from(m.read_u16(t + L::SUB));
    let row = m.read_u32(L::TROOP_PATHS + step * 4);
    let dx = m.read_u16(row + sub * 4);
    let dy = m.read_u16(row + sub * 4 + 2);
    m.write_u16(t + L::ANCHOR_X, dx);
    m.write_u16(t + L::ANCHOR_Y, dy);
    start_from(m, t, L::TROOP_ANIMS, sub);
    set_handler(m, t, L::TROOP_RUN);
    troop_run(m)
}

/// Original: `TaskHandler_08246c+$6A`.
pub fn troop_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    m5_boss::copy_parent(m, t);
    let dx = m.read_u16(t + L::ANCHOR_X);
    let dy = m.read_u16(t + L::ANCHOR_Y);
    add_w(m, t + L::X, dx);
    add_w(m, t + L::Y, dy);
    let go = anim::step(m, t);
    when(m, t, go, L::KILL);
    m.spend(20);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::KILL);
    m.spend(16);
    Flow::Return
}

/// The hatch that drops the troops. Original: `TaskHandler_082514`.
pub fn dropper(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    let mask = go_arrow::players_mask(m);
    m.write_u8(t + L::COUNT, mask as u8);
    anim::alloc_entry(m, t, L::TROOP_ENTRY);
    anim::start(m, t, L::DROPPER_SCRIPT);
    set_handler(m, t, L::DROPPER_RUN);
    dropper_run(m)
}

/// Original: `TaskHandler_082514+$26`.
pub fn dropper_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    let p = m5_boss::copy_parent(m, t);
    let s = m.read_u16(p + L::STEP);
    m.write_u16(t + L::STEP, s);
    add_w(m, t + L::Y, L::DROPPER_DY.wrapping_neg());
    anim::step(m, t);
    let go = parent_state(m, t);
    when(m, t, go, L::FINISH);
    m.spend(16);
    Flow::Return
}

/// Scattered trooper with a random speed from the table. Original:
/// `TaskHandler_082562`.
pub fn scatter(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(432);
    // Index as a signed word (`d0.w`): `+$5E` may be `$FFFF` (the original does
    // not initialise it in these children).
    let step = m.read_u16(t + L::STEP);
    let sub = m.read_u16(t + L::SUB);
    let off = step.wrapping_shl(3).wrapping_add(sub.wrapping_mul(2));
    let dx = m.read_u16(word_index(L::SCATTER_DX, off));
    let step = u32::from(step);
    add_w(m, t + L::X, dx);
    add_w(m, t + L::Y, L::SCATTER_DY.wrapping_neg());
    let k = u32::from(rng::next(m).0 & 0xF) * 6;
    let row = m.read_u32(L::SCATTER_VEL + step * 4);
    let vx = m.read_u16(row + k);
    m.write_u16(t + L::VEL_X, vx);
    let ay = m.read_u16(row + k + 2);
    m.write_u16(t + L::ACCEL_Y, ay);
    let vy = m.read_u16(row + k + 4);
    m.write_u16(t + L::VEL_Y, vy);
    let vy = m.read_u16(t + L::VEL_Y).wrapping_neg();
    m.write_u16(t + L::VEL_Y, vy);
    let ay = m.read_u16(t + L::ACCEL_Y).wrapping_neg();
    m.write_u16(t + L::ACCEL_Y, ay);
    anim::alloc_entry(m, t, L::SCATTER_ENTRY);
    set_attr_bits(m, t, 0xC000, 0x14);
    anim::start(m, t, L::SCATTER_SCRIPT);
    set_handler(m, t, L::SCATTER_RUN);
    scatter_run(m)
}

/// Original: `TaskHandler_082562+$90`.
pub fn scatter_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    move_e(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::KILL);
    m.spend(40);
    let go = items::out_of_view_seen(m, t, Some(L::SCATTER_VIEW));
    when(m, t, go, L::KILL);
    m.spend(16);
    Flow::Return
}

/// Original: `TaskHandler_082626`.
pub fn bouncer(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::alloc_entry(m, t, L::BOUNCER_ENTRY);
    anim::start(m, t, L::BOUNCER_SCRIPT);
    set_handler(m, t, L::BOUNCER_RUN);
    bouncer_run(m)
}

/// At the end tells the parent (`+$21`). Original: `TaskHandler_082626+$1C`.
pub fn bouncer_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    m5_boss::copy_parent(m, t);
    add_w(m, t + L::ATTR, 0xFFFF);
    let ended = anim::step(m, t);
    if taken(m, ended, 56) {
        let p = parent(m, t);
        m.write_u8(p + L::DONE, 1);
        set_handler(m, t, L::FINISH);
    }
    m.spend(32);
    hits::run_attack_list(m, t);
    let go = parent_state(m, t);
    when(m, t, go, L::FINISH);
    m.spend(16);
    Flow::Return
}

/// Final escape: two explosions per step of the list. Original:
/// `TaskHandler_08267c`.
pub fn escape(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(124);
    m.write_u16(t + L::TIMER, 0);
    let step = u32::from(m.read_u16(t + L::STEP));
    let list = m.read_u32(L::ESCAPE_PATHS + step * 4);
    m.write_u32(t + L::STEP, list);
    m.write_u8(t + L::COUNT, L::ESCAPE_JUMPS);
    set_handler(m, t, L::ESCAPE_RUN);
    escape_run(m)
}

/// Every other frame. Original: `TaskHandler_08267c+$22`.
pub fn escape_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let even = m.read_u8(t + L::TIMER) & 1 == 0;
    if taken(m, even, 64) {
        set_attr_bits(m, t, L::ESCAPE_ATTR, 0x14);
        let n = m.read_u8(t + L::COUNT).wrapping_sub(1);
        m.write_u8(t + L::COUNT, n);
        let go = n == 0;
        when(m, t, go, L::FINISH);
        m.spend(244);
        for dx_at in [0u32, 2] {
            let c = spawn_here(m, t, L::STD_BLAST);
            let a = m.read_u32(t + L::STEP);
            let dx = m.read_u16(a + dx_at);
            let dy = m.read_u16(a + 4);
            add_w(m, c + L::X, dx);
            add_w(m, c + L::Y, dy);
        }
        let a = m.read_u32(t + L::STEP).wrapping_add(6);
        m.write_u32(t + L::STEP, a);
    }
    m.spend(28);
    let v = m.read_u8(t + L::TIMER).wrapping_add(1);
    m.write_u8(t + L::TIMER, v);
    Flow::Return
}

/// Soldier who jumps from the side piece. Original: `TaskHandler_082720`.
pub fn runner(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(184);
    anim::alloc_entry(m, t, L::RUNNER_ENTRY);
    set_attr_bits(m, t, L::RUNNER_ATTR, 0x14);
    let hp = soldier::by_difficulty(m, t, L::RUNNER_HP);
    m.write_u16(t + L::HP, hp);
    anim::start(m, t, L::RUNNER_SCRIPT);
    set_handler(m, t, L::RUNNER_RUN);
    runner_run(m)
}

/// Falls; a hit of certain classes throws him at the attacker's speed.
/// Original: `TaskHandler_082720+$42`.
pub fn runner_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = move_stop(m, t);
    when(m, t, go, L::RUNNER_BURN);
    anim::step(m, t);
    m.spend(32);
    if clear_hit(m, t) {
        m.spend(16);
        let class = m.read_u8(t + L::HIT_CLASS);
        let knocked = branch(m, class == 0x20) || {
            m.spend(16);
            !branch(m, class != 1)
        };
        if knocked {
            let a = m.read_u32(t + L::ATTACKER);
            let vx = m.read_u16(a + L::VEL_X).wrapping_add(m.read_u16(t + L::VEL_X));
            m.write_u16(t + L::VEL_X, vx);
            // The original compares word `+$58` here (not the byte).
            let word = m.read_u16(t + L::HIT_CLASS);
            m.spend(16 + 92);
            let dvy = if !branch(m, word != 0x20) {
                m.spend(90);
                L::RUNNER_KNOCK_DY
            } else {
                m.spend(88);
                m.read_u16(a + L::VEL_Y)
            };
            let vy = dvy.wrapping_add(m.read_u16(t + L::VEL_Y));
            m.write_u16(t + L::VEL_Y, vy);
            bclr(m, t + L::FLAGS_13, 0);
            let hp = soldier::by_difficulty(m, t, L::RUNNER_HP);
            m.write_u16(t + L::HP, hp);
            set_handler(m, t, L::RUNNER_FLY);
        }
    }
    runner_tail(m, t)
}

/// Attack, death and leaving the view. Original: `TaskHandler_082720+$DE`.
fn runner_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(32);
    hits::run_attack_list(m, t);
    let go = btst(m, t + L::FLAGS_13, 1);
    when(m, t, go, L::BURN);
    m.spend(16);
    let go = fort::dead(m, t);
    when(m, t, go, L::RUNNER_DEATH);
    m.spend(20);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::KILL);
    m.spend(16);
    Flow::Return
}

/// Thrown by the hit. Original: `TaskHandler_08283c`.
pub fn runner_fly(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    bset(m, t + L::FLAGS_6B, 4);
    m.write_u16(t + L::ACCEL_Y, L::RUNNER_FLY_VY);
    anim::start(m, t, L::RUNNER_FLY_SCRIPT);
    set_handler(m, t, L::RUNNER_FLY_RUN);
    runner_fly_run(m)
}

/// Original: `TaskHandler_08283c+$1E`.
pub fn runner_fly_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = move_e(m, t);
    when(m, t, go, L::RUNNER_BURN);
    m.spend(32);
    anim::step(m, t);
    clear_hit(m, t);
    m.spend(10);
    runner_tail(m, t)
}

/// On the ground: small explosion, and bursts. Original: `TaskHandler_082884`.
pub fn runner_burn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    spawn_here(m, t, L::SMALL_BLAST);
    anim::start(m, t, L::RUNNER_BURN_SCRIPT);
    set_handler(m, t, L::RUNNER_BURN_RUN);
    runner_burn_run(m)
}

/// Original: `TaskHandler_082884+$24`.
pub fn runner_burn_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::RUNNER_BLAST);
    m.spend(16);
    clear_hit(m, t);
    m.spend(10);
    runner_tail(m, t)
}

/// Original: `TaskHandler_082884+$4E`.
pub fn runner_blast(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    m.write_u32(t + L::ATTACKS, L::NONE);
    bounce::explode(m)
}

/// Original: `TaskHandler_0828e0`.
pub fn runner_death(m: &mut impl Machine) -> Flow {
    m.spend(30);
    sound::play(m, L::SND_RUNNER_DEATH);
    burn(m)
}

/// Flash of the side shot. Original: `TaskHandler_0828ee`.
pub fn muzzle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::alloc_entry(m, t, L::MUZZLE_ENTRY);
    anim::start(m, t, L::MUZZLE_SCRIPT);
    set_handler(m, t, L::MUZZLE_RUN);
    muzzle_run(m)
}

/// Original: `TaskHandler_0828ee+$1C`.
pub fn muzzle_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    let p = m5_boss::copy_parent(m, t);
    let s = m.read_u16(p + L::SUB);
    m.write_u16(t + L::SUB, s);
    anim::step(m, t);
    let go = parent_state(m, t);
    when(m, t, go, L::FINISH);
    m.spend(16);
    Flow::Return
}

/// Shell with a random deviation. Original: `TaskHandler_08292c`.
pub fn shell(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(216);
    anim::alloc_entry(m, t, L::SHELL_ENTRY);
    set_attr_bits(m, t, L::SHELL_ATTR, 0x14);
    let dvx = (rng::next(m).0 & 0x7F).wrapping_sub(0x40);
    add_w(m, t + L::VEL_X, dvx);
    let dvy = rng::next(m).0 & 0x3F;
    add_w(m, t + L::VEL_Y, dvy);
    anim::start(m, t, L::SHELL_SCRIPT);
    set_handler(m, t, L::SHELL_RUN);
    shell_run(m)
}

/// Original: `TaskHandler_08292c+$52`.
pub fn shell_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = move_stop(m, t);
    when(m, t, go, L::KILL);
    anim::step(m, t);
    m.spend(36);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::KILL);
    m.spend(16);
    Flow::Return
}

/// Impact on the ground. Original: `TaskHandler_0829ac`.
pub fn impact(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(86);
    anim::alloc_entry(m, t, L::IMPACT_ENTRY);
    let step = u32::from(m.read_u16(t + L::STEP));
    let mut dx = m.read_u16(L::IMPACT_DX + step * 2);
    let left = flipped(m, t);
    m.spend(252);
    if taken(m, left, 4) {
        dx = dx.wrapping_neg();
    }
    let x = dx.wrapping_add(m.read_u16(t + L::SUB));
    m.write_u16(t + L::X, x);
    let (_, y) = anim::world_to_screen(m, L::IMPACT_GROUND.0, L::IMPACT_GROUND.1);
    m.write_u16(t + L::Y, y);
    let jx = (rng::next(m).0 & 7).wrapping_sub(4);
    add_w(m, t + L::X, jx);
    let jy = rng::next(m).0 & 3;
    add_w(m, t + L::Y, jy.wrapping_neg());
    set_attr_bits(m, t, L::IMPACT_ATTR, 0x14);
    anim::start(m, t, L::IMPACT_SCRIPT);
    set_handler(m, t, L::IMPACT_RUN);
    impact_run(m)
}

/// Original: `TaskHandler_0829ac+$86`.
pub fn impact_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::KILL);
    hits::run_attack_list(m, t);
    m.spend(36);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::KILL);
    m.spend(16);
    Flow::Return
}

/// Bomb launched at angle `+$34`. Original: `TaskHandler_082a66`.
pub fn bomb(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(288);
    let k = u32::from(m.read_u16(t + L::ANGLE)).wrapping_mul(2) & 0xFFFF;
    let scale = |v: u16| ((i32::from(v as i16) * L::BOMB_SPEED) >> 8) as u16;
    let mut vx = scale(m.read_u16(L::BOMB_COS + k));
    let vy = scale(m.read_u16(L::BOMB_SIN + k));
    let left = flipped(m, t);
    m.spend(208);
    if taken(m, left, 4) {
        vx = vx.wrapping_neg();
    }
    m.write_u16(t + L::VEL_X, vx);
    m.write_u16(t + L::VEL_Y, vy);
    m.write_u16(t + L::ANGLE, 0);
    let x = m.read_u16(t + L::X);
    m.write_u16(t + L::SUB, x);
    anim::alloc_entry(m, t, L::BOMB_ENTRY);
    bset(m, t + L::FLAGS_6B, 4);
    set_attr_bits(m, t, L::BOMB_ATTR, 0x14);
    anim::start(m, t, L::BOMB_SCRIPT);
    set_handler(m, t, L::BOMB_RUN);
    bomb_run(m)
}

/// On reaching the ground, impact. Original: `TaskHandler_082a66+$7C`.
pub fn bomb_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let go = move_probe(m, t);
    if taken(m, go, 32) {
        set_handler(m, t, L::BOMB_BURST);
    }
    m.spend(52);
    anim::step(m, t);
    let (_, y) = anim::world_to_screen(m, L::IMPACT_GROUND.0, L::IMPACT_GROUND.1);
    let go = y as i16 <= m.read_u16(t + L::Y) as i16;
    when(m, t, go, L::IMPACT);
    m.spend(32);
    hits::run_attack_list(m, t);
    let go = btst(m, t + L::FLAGS_13, 1);
    if taken(m, go, 32) {
        set_handler(m, t, L::BOMB_BURST);
    }
    m.spend(20);
    let go = items::out_of_view_seen(m, t, None);
    when(m, t, go, L::KILL);
    m.spend(16);
    Flow::Return
}

/// Shell casing. Original: `TaskHandler_082b46`.
pub fn casing(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(160);
    anim::alloc_entry(m, t, L::CASING_ENTRY);
    set_attr_bits(m, t, L::BOMB_ATTR, 0x1C);
    m.write_u16(t + L::VEL_X, L::CASING_VEL.0);
    m.write_u16(t + L::VEL_Y, L::CASING_VEL.1);
    anim::start(m, t, L::CASING_SCRIPT);
    set_handler(m, t, L::CASING_RUN);
    casing_run(m)
}

/// Original: `TaskHandler_082b46+$3E`.
pub fn casing_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    move_probe(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::KILL);
    m.spend(40);
    let go = items::out_of_view_seen(m, t, Some(L::SCATTER_VIEW));
    when(m, t, go, L::KILL);
    m.spend(16);
    Flow::Return
}

/// Smoke of the downing. Original: `TaskHandler_082bb8`.
pub fn puff(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    set_attr_bits(m, t, L::SMOKE_ATTR, 0x1C);
    anim::start(m, t, L::SMOKE_PUFF_SCRIPT);
    set_handler(m, t, L::PUFF_RUN);
    puff_run(m)
}

/// Original: `TaskHandler_082bb8+$28`.
pub fn puff_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::FINISH);
    m.spend(16);
    let go = super::boss_part::parent_gone(m, t);
    when(m, t, go, L::KILL);
    m.spend(16);
    Flow::Return
}

/// Random splinter (one of 8 graphics) that leaves as slow shrapnel. Original:
/// `TaskHandler_082c08`.
pub fn shard(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(160);
    let k = rng::next(m).0 & 7;
    m.write_u16(t + L::STEP, k);
    let e = m.read_u16(L::SHARD_ENTRIES + u32::from(k) * 2);
    anim::alloc_entry(m, t, e);
    start_from(m, t, L::SHARD_ANIMS, u32::from(k));
    m.write_u16(t + L::SPEED, L::SHARD_SPEED);
    shrapnel::slow(m)
}

/// Escort: while the parent is to the right of the screen keeps its `+$45` at
/// 2; otherwise, clears it and ends. Original: `TaskHandler_082c54`.
pub fn escort(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let p = parent(m, t);
    let ahead = m.read_u16(p + L::X) as i16 > L::ESCORT_X;
    if !branch(m, ahead) {
        m.spend(20);
        m.write_u8(p + L::ESCORT_FLAG, 0);
        return tasks::finish(m);
    }
    m.spend(44);
    m.write_u8(p + L::ESCORT_FLAG, 2);
    m.write_u8(L::ESCORT_FLAG_G, 0);
    Flow::Return
}

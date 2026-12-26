//! Allen O'Neil (boss on foot): his AI (find a target, walk, back off, jump,
//! taunt, fire the machine gun, stab and throw grenades), damage with the
//! health bar, death, the four touch sensors he carries, muzzle flashes,
//! grenade and bullet. Bullets and grenade hang from the mission task.
//! Original: `asm/enemies/bosses/allen_oneil_04fa58.s`
//! (`Entity_StepMoveWithProbe_05029c`,
//! `Allen_*_050360`..`Allen_Bullet_05148c`).

use super::{anim, banner, fort, fortress, hits, human_death, items, platforms, player_death,
            player_ground, collision, motion, pickup, rng, slug, soldier, sound, tasks, trig,
            turret, video};
use crate::layout::{allen as L, anim as A, task as T};
use crate::mem::{Flow, Machine, Memory};

use super::tasks::when;
use crate::cycles::{branch, taken};

fn set_a0(m: &mut impl Machine, a0: u32, a1: u32) {
    let mut r = m.regs();
    r.a[0] = a0;
    r.a[1] = a1;
    m.set_regs(r);
}

/// Machine gun flash (`second`: the second model). Original:
/// `Allen_SpawnMuzzleFlashA_05080a` / `Allen_SpawnMuzzleFlashB_050816`.
pub fn spawn_muzzle(m: &mut impl Machine, t: u32, second: bool) {
    m.spend(48);
    let h = if second { L::MUZZLE_B } else { L::MUZZLE_A };
    let c = tasks::spawn(m, h, t);
    set_a0(m, c, h);
}

/// Bullet (straight, or diagonal with `diag`), with sound, in front of Allen.
/// Original: `Allen_SpawnBulletLevel_050822` / `Allen_SpawnBulletDiag_05087c`.
pub fn spawn_bullet(m: &mut impl Machine, t: u32, diag: bool) {
    m.spend(210);
    let (dx, right, left, dy) = if diag { L::DIAG } else { L::LEVEL };
    sound::play(m, L::BULLET_SOUND);
    let c = tasks::spawn(m, L::BULLET, L::MISSION_TASK);
    let f = m.read_u8(t + L::FACING);
    m.write_u8(c + L::FACING, f);
    let right_side = branch(m, f & 1 != 0);
    m.spend(if right_side { 12 } else { 26 });
    let (dx, angle) = if f & 1 != 0 { (dx, right) } else { (dx.wrapping_neg(), left) };
    m.write_u16(c + L::ANGLE, angle);
    let x = m.read_u16(t + A::X).wrapping_add(dx);
    m.write_u16(c + A::X, x);
    let y = m.read_u16(t + A::Y).wrapping_add(dy);
    m.write_u16(c + A::Y, y);
    set_a0(m, c, L::BULLET);
}

/// Grenade at the target (if any), with ±16 px of spread in X. Original:
/// `Allen_ThrowGrenade_05063e`.
pub fn throw_grenade(m: &mut impl Machine, t: u32) {
    m.spend(16);
    let target = m.read_u32(t + L::TARGET);
    if branch(m, (target as i32) < 0) {
        m.spend(16);
        return;
    }
    m.spend(306 + 16);
    let c = tasks::spawn(m, L::GRENADE, L::MISSION_TASK);
    let x = m.read_u16(t + A::X);
    m.write_u16(c + A::X, x);
    let y = m.read_u16(t + A::Y).wrapping_add(L::GRENADE_DY);
    m.write_u16(c + A::Y, y);
    let (r, _) = rng::next(m);
    let spread = (r & L::GRENADE_SPREAD).wrapping_sub(L::GRENADE_SPREAD_BIAS);
    let dx = spread
        .wrapping_add(m.read_u16(target + A::X))
        .wrapping_sub(m.read_u16(c + A::X));
    let dy = m.read_u16(target + A::Y).wrapping_sub(m.read_u16(c + A::Y));
    let a = banner::atan2(m, dx, dy);
    m.write_u16(c + L::ANGLE, u16::from(a));
    set_a0(m, c, target);
}

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn flag(b: bool) -> u8 {
    if b { 0xFF } else { 0 }
}

fn at(m: &mut impl Machine) -> (u16, u16) {
    let r = m.regs();
    (r.d[3] as u16, r.d[4] as u16)
}

/// Probe of [`step_move`]: `$027BC8` (falls and stops) or `$027D50` (collision
/// "E").
#[derive(Clone, Copy, PartialEq)]
pub enum Probe {
    Stop,
    Climb,
}

/// Moves the entity by its speed in steps of `$800` (per axis), testing
/// collision after each step until it hits or finishes; then adds the
/// acceleration to the speed. Returns the result of the last probe. Original:
/// `Entity_StepMoveWithProbe_05029c` (`Probe::Stop`) and its entry `$0502A6`
/// (`Probe::Climb`).
pub fn step_move(m: &mut impl Machine, t: u32, probe: Probe) -> bool {
    m.spend(114 + 18 + 124 + if probe == Probe::Stop { 24 } else { 14 });
    let vx = m.read_u16(t + L::VEL_X);
    let vy = m.read_u16(t + L::VEL_Y);
    let ax = m.read_u16(t + L::ACC_X);
    let ay = m.read_u16(t + L::ACC_Y);
    m.write_u16(t + L::ACC_X, 0);
    m.write_u16(t + L::ACC_Y, 0);
    let mut rem = [vx, vy];
    for (k, f) in [L::VEL_X, L::VEL_Y].into_iter().enumerate() {
        let neg = branch(m, (rem[k] as i16) < 0);
        m.spend(if neg { 12 } else { 22 });
        m.write_u16(t + f, if neg { 0xF800 } else { 0x0800 });
    }
    let (mut at, row) = { let a = at(m); (a, a.1) };
    let c = loop {
        for (k, f) in [L::VEL_X, L::VEL_Y].into_iter().enumerate() {
            let step = m.read_u16(t + f);
            let d = rem[k].wrapping_sub(step);
            // If the remainder changes sign, the last step is what was left.
            m.spend([36, 44][k]);
            let last = ((rem[k] as i16) < 0) != ((d as i16) < 0);
            rem[k] = if taken(m, last, 16) {
                m.write_u16(t + f, step.wrapping_add(d));
                0
            } else {
                d
            };
        }
        m.spend(46);
        let c = match probe {
            Probe::Stop => motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row)),
            Probe::Climb => {
                let mut next = at;
                let c = motion::on_entity_pos(m, t, |m| {
                    let (c, a) = motion::move_e_at(m, t, at);
                    next = a;
                    c
                });
                at = next;
                c
            }
        };
        // Continues while there is no hit and both remainders are left (`and`
        // of both).
        if branch(m, c) || {
            m.spend(20);
            !branch(m, rem[0] & rem[1] != 0)
        } {
            break c;
        }
    };
    m.write_u16(t + L::ACC_X, ax);
    m.write_u16(t + L::ACC_Y, ay);
    m.write_u16(t + L::VEL_X, ax.wrapping_add(vx));
    m.write_u16(t + L::VEL_Y, ay.wrapping_add(vy));
    c
}

fn screen_y(m: &mut impl Memory, t: u32) -> i16 {
    let y = m.read_u16(t + A::Y);
    fortress::to_screen(m, 0, y).1 as i16
}

/// Physics: airborne, moves in steps (falls ignoring the map if it has left
/// through the bottom or got inside a wall); on the ground, walks on it and
/// starts falling when it runs out. Original: `Allen_Physics_050360`.
pub fn physics(m: &mut impl Machine, t: u32) {
    m.spend(12 + 16);
    let airborne = m.read_u8(t + L::AIRBORNE) != 0;
    if !branch(m, !airborne) {
        m.spend(36 + 12 + 10);
        let low = screen_y(m, t) >= L::FLOOR_SCREEN_Y;
        if taken(m, low, 12) {
            m.write_u8(t + L::FREE_FALL, 0xFF);
        }
        let probing = m.read_u8(t + L::FREE_FALL) == 0;
        let landed = if !branch(m, probing) {
            m.spend(38);
            step_move(m, t, Probe::Stop)
        } else {
            m.spend(40 + 28);
            let (x, y) = (m.read_u16(t + A::X), m.read_u16(t + A::Y));
            let inside = turret::kind_at(m, t, x, y) != 0;
            if taken(m, inside, 44) {
                let covered = turret::kind_at(m, t, x, y.wrapping_sub(8)) != 0;
                if taken(m, !covered, 12) {
                    m.write_u8(t + L::FREE_FALL, 0xFF);
                }
            }
            let a = at(m);
            motion::on_entity_pos(m, t, |m| motion::move_e(m, t, a))
        };
        m.write_u8(t + L::AIRBORNE, flag(!landed));
    } else {
        m.spend(32);
        player_ground::move_ground(m, t);
        let a = at(m);
        let in_air = collision::probe_floor(m, t, a).in_air;
        if taken(m, in_air, 24) {
            m.write_u16(t + L::ACC_Y, L::FALL_ACC);
            m.write_u8(t + L::AIRBORNE, 0xFF);
        }
    }
}

/// Finds a target (or keeps it) and checks which side it is on. Original:
/// `Allen_AcquireTarget_0503ea+$8`.
pub fn acquire_target(m: &mut impl Memory, t: u32) {
    m.spend(28);
    let cd = m.read_u8(t + L::FIRE_COOLDOWN);
    if taken(m, cd != 0, 16) {
        m.write_u8(t + L::FIRE_COOLDOWN, cd - 1);
    }
    let cur = m.read_u32(t + L::TARGET);
    let mut keep = !branch(m, (cur as i32) < 0);
    if keep && {
        m.spend(20);
        let lost = tasks::player_target_lost(m, t, cur);
        !branch(m, !lost)
    } {
        m.spend(26);
        m.write_u32(t + L::TARGET, 0xFFFF_FFFF);
        keep = false;
    }
    m.spend(44);
    let seen = pickup::player_in_box(m, t, L::VISION_BOX);
    m.write_u8(t + L::SEES, flag(seen.is_some()));
    branch(m, seen.is_none());
    m.spend(match (seen.is_some(), keep) {
        (true, true) => 16 + 10,
        (true, false) => 26,
        (false, true) => 10,
        (false, false) => 16,
    });
    if let Some(p) = seen {
        m.write_u32(t + L::TARGET, p);
    } else if !keep {
        let near = pickup::nearest_player_x(m, t);
        taken(m, near.is_some(), 16);
        if let Some(p) = near {
            m.write_u32(t + L::TARGET, p);
        }
    }
    let tg = m.read_u32(t + L::TARGET);
    m.spend(16 + 16);
    let behind = if branch(m, (tg as i32) < 0) {
        m.spend(12);
        0xFF
    } else {
        m.spend(78);
        let left = (m.read_u16(tg + A::X).wrapping_sub(m.read_u16(t + A::X)) as i16) < 0;
        let facing = m.read_u8(t + L::FACING) & 1 != 0;
        flag(left) ^ flag(facing)
    };
    m.write_u8(t + L::BEHIND, behind);
}

/// On screen (`x - $20` unsigned below `$100`).
fn in_screen(m: &mut impl Memory, t: u32) -> bool {
    m.read_u16(t + A::X).wrapping_sub(0x20) < 0x100
}

/// Target ahead and diagonally below (high machine gun)? Original:
/// `Allen_CheckTargetAbove_050490` (C).
pub fn check_target_above(m: &mut impl Memory, t: u32) -> bool {
    // Both exits (`rts` with the C of the `cmpi` or 0) cost the same.
    m.spend(28 + 36);
    let outside = !in_screen(m, t);
    if branch(m, outside) {
        return false;
    }
    m.spend(12);
    let cooling = m.read_u8(t + L::FIRE_COOLDOWN) != 0;
    if branch(m, cooling) {
        return false;
    }
    m.spend(16);
    let tg = m.read_u32(t + L::TARGET);
    if branch(m, (tg as i32) < 0) {
        return false;
    }
    m.spend(56);
    let dx = m.read_u16(tg + A::X).wrapping_sub(m.read_u16(t + A::X));
    let ahead = (flag((dx as i16) < 0) ^ m.read_u8(t + L::FACING)) & 1 != 0;
    if branch(m, !ahead) {
        return false;
    }
    m.spend(4 + 24);
    taken(m, (dx as i16) < 0, 4);
    let dx = (dx as i16).wrapping_abs() as u16;
    let dy = m.read_u16(tg + A::Y).wrapping_sub(m.read_u16(t + A::Y));
    if branch(m, (dy as i16) < 0) {
        return false;
    }
    dy.wrapping_sub(dx).wrapping_sub(0x10) < 0x20
}

/// Visible target ahead (level machine gun)? Original:
/// `Allen_CheckTargetFront_0504f0` (C).
pub fn check_target_front(m: &mut impl Memory, t: u32) -> bool {
    m.spend(28 + 36);
    let outside = !in_screen(m, t);
    if branch(m, outside) {
        return false;
    }
    m.spend(12);
    let cooling = m.read_u8(t + L::FIRE_COOLDOWN) != 0;
    if branch(m, cooling) {
        return false;
    }
    m.spend(24);
    let ahead = m.read_u8(t + L::BEHIND) & m.read_u8(t + L::SEES) != 0;
    !branch(m, !ahead)
}

/// Reached the screen edge he is walking to? Original:
/// `Allen_CheckScreenEdge_050520` (C).
pub fn check_screen_edge(m: &mut impl Memory, t: u32) -> bool {
    m.spend(12 + 16 + 36);
    let x = m.read_u16(t + A::X);
    let left = (m.read_u16(t + L::VEL_X) as i16) < 0;
    if !branch(m, left) {
        let edge = branch(m, x.wrapping_sub(0x110) as i16 >= 0);
        if !edge {
            m.spend(10);
        }
        edge
    } else {
        branch(m, (x.wrapping_sub(0x30) as i16) < 0)
    }
}

/// Jump (high on the screen and sensor 3 not touched)? Always if he sees the
/// target and a front sensor is touched; otherwise at random, more likely the
/// more times he has backed off. Original: `Allen_CheckJumpRandom_05054c` (C).
pub fn check_jump_random(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16 + 36);
    let none = (m.read_u32(t + L::TARGET) as i32) < 0;
    if branch(m, none) {
        return false;
    }
    m.spend(36);
    let out = screen_y(m, t) <= L::LOW_SCREEN_Y;
    if branch(m, out) {
        return false;
    }
    m.spend(12);
    let blocked = m.read_u8(t + L::TOUCH[2]) != 0;
    if branch(m, blocked) {
        return false;
    }
    touch_or_random(m, t)
}

fn touch_or_random(m: &mut impl Memory, t: u32) -> bool {
    m.spend(12);
    let blind = m.read_u8(t + L::SEES) == 0;
    if !branch(m, blind) {
        m.spend(24);
        let touch = m.read_u8(t + L::TOUCH[0]) | m.read_u8(t + L::TOUCH[1]);
        if branch(m, touch != 0) {
            return true;
        }
    }
    m.spend(36);
    let r = (rng::next(m).0 as u8) & 0xF;
    let go = r < m.read_u8(t + L::RETREATS);
    branch(m, go)
}

/// Target behind and diagonally lower (taunts)? Counts down the taunt delay
/// first. Original: `Allen_CheckTargetFar_0505a0` (C).
pub fn check_target_far(m: &mut impl Memory, t: u32) -> bool {
    m.spend(12 + 16 + 36);
    let w = m.read_u8(t + L::TAUNT_WAIT);
    if taken(m, w != 0, 12) {
        m.write_u8(t + L::TAUNT_WAIT, w - 1);
    }
    let tg = m.read_u32(t + L::TARGET);
    if branch(m, (tg as i32) < 0) {
        return false;
    }
    m.spend(12);
    let ahead = m.read_u8(t + L::BEHIND) == 0;
    if branch(m, ahead) {
        return false;
    }
    m.spend(28);
    let dy = m.read_u16(t + A::Y).wrapping_sub(m.read_u16(tg + A::Y));
    if branch(m, dy == 0) || branch(m, (dy as i16) < 0) {
        return false;
    }
    m.spend(24 + 8);
    let dx = m.read_u16(t + A::X).wrapping_sub(m.read_u16(tg + A::X)) as i16;
    taken(m, dx < 0, 4);
    let dx = dx.wrapping_abs() as u16;
    !branch(m, dx.wrapping_add(dx) < dy)
}

/// Tries the knife: did its attack list hit? Original:
/// `Allen_KnifeHitCheck_0505f0` (C).
pub fn knife_hit_check(m: &mut impl Memory, t: u32) -> bool {
    m.spend(12 + 36);
    let guarded = m.read_u8(t + L::GUARD) != 0;
    if branch(m, guarded) {
        return false;
    }
    m.spend(20);
    let x = m.read_u16(t + A::X);
    if branch(m, (x.wrapping_sub(0x20) as i16) < 0) {
        return false;
    }
    m.spend(8);
    if branch(m, x.wrapping_sub(0x300) as i16 >= 0) {
        return false;
    }
    m.spend(100);
    m.write_u32(t + L::ATTACKS, L::KNIFE_ATTACKS);
    slug::clear_flags13(m, t);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    let hit = m.read_u8(t + L::FLAGS13) & 2 != 0;
    !branch(m, !hit)
}

/// High jump (low on the screen and sensor 4 not touched)? Original:
/// `Allen_CheckJumpHigh_0506a2` (C).
pub fn check_jump_high(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16 + 36);
    let none = (m.read_u32(t + L::TARGET) as i32) < 0;
    if branch(m, none) {
        return false;
    }
    m.spend(36);
    let out = screen_y(m, t) >= L::FLOOR_SCREEN_Y;
    if branch(m, out) {
        return false;
    }
    m.spend(12);
    let blocked = m.read_u8(t + L::TOUCH[3]) != 0;
    if branch(m, blocked) {
        return false;
    }
    touch_or_random(m, t)
}

/// Is the sensor on the side he walks to touched? Original:
/// `Allen_CheckTouchKnife_0506f6` (C).
pub fn check_touch_knife(m: &mut impl Memory, t: u32) -> bool {
    m.spend(12 + 36);
    let guarded = m.read_u8(t + L::GUARD) != 0;
    if branch(m, guarded) {
        return false;
    }
    m.spend(12 + 12);
    let ahead = m.read_u8(t + L::RETREAT) == 0;
    let k = usize::from(branch(m, ahead));
    let touch = m.read_u8(t + L::TOUCH[k]) != 0;
    if !branch(m, touch) && k == 0 {
        m.spend(10);
    }
    touch
}

/// Common tick of all living states: damage (blood, health lost capped at `$32`
/// per frame, health bar), death and off-screen cleanup. Original:
/// `Allen_CommonTick_050726+$8`.
pub fn common_tick(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(44);
    let w = m.read_u8(t + L::BLOOD_WAIT);
    if taken(m, w != 0, 12) {
        m.write_u8(t + L::BLOOD_WAIT, w - 1);
    }
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 28 + 36 + 12 + 16 + 36) {
        let f = m.read_u8(t + L::FLAGS13) & !(1 << 3);
        m.write_u8(t + L::FLAGS13, f);
        let dry = m.read_u8(t + L::BLOOD_WAIT) == 0;
        if taken(m, dry, 28) {
            human_death::spawn_blood(m, t, 1);
            m.write_u8(t + L::BLOOD_WAIT, 0xC);
        }
        let mut hp = m.read_u16(t + L::HP);
        let floor = m.read_u16(t + L::HP_PREV).wrapping_sub(0x32);
        if taken(m, (hp as i16) < floor as i16, 16) {
            hp = floor;
            m.write_u16(t + L::HP, floor);
        }
        let next = m.read_u16(t + L::BAR_NEXT);
        if taken(m, hp < next, 150) {
            let n = next.wrapping_sub(m.read_u16(t + L::BAR_STEP_HP));
            m.write_u16(t + L::BAR_NEXT, n);
            let k = m.read_u8(t + L::BAR_STEP);
            let first = m.read_u16(L::BAR_FIX + u32::from(k) * 2);
            let i = m.read_u16(t + L::SPRITE_ENTRY);
            video::start_entry_anim(m, i, first, 0xFFFF, 0xFF);
            if taken(m, k < 4, 16) {
                m.write_u8(t + L::BAR_STEP, k + 1);
            }
        }
        let alive = m.read_u16(t + L::HP) as i16 > 0;
        if taken(m, alive, 16) {
            let f = m.read_u8(t + L::FLAGS13) & !1;
            m.write_u8(t + L::FLAGS13, f);
        }
        fort::hit_sound(m, t, L::HIT_SOUNDS);
    }
    let go = fort::dead(m, t);
    when(m, t, go, L::H_DEATH);
    tick_tail(m, t)
}

/// End of the tick (also used by the death states): stores the health and
/// cleans up off screen. Original: `Allen_CommonTick_050726__L0507ee`.
pub fn tick_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(52);
    let hp = m.read_u16(t + L::HP);
    m.write_u16(t + L::HP_PREV, hp);
    let out = items::out_of_view_seen(m, t, Some(L::MARGINS));
    if !branch(m, !out) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// What nearly every state does each frame before deciding.
fn think(m: &mut impl Machine, t: u32) -> bool {
    acquire_target(m, t);
    physics(m, t);
    anim::step(m, t)
}

/// Starts a state: script, loop handler and its first frame.
fn enter(m: &mut impl Machine, t: u32, script: u32, run: u32) {
    anim::start(m, t, script);
    set_handler(m, t, run);
}

fn walk_speed(m: &mut impl Memory, t: u32) {
    let ahead = m.read_u8(t + L::RETREAT) == 0;
    let back = !branch(m, ahead);
    m.spend(if back { 22 } else { 12 });
    m.write_u16(t + L::VEL_X, if back { 0xFA00 } else { 0x0600 });
}

/// Setup: health by difficulty (and bar segments), graphics, the four sensors,
/// facing and first target. Original: `Allen_Init_0508d6`.
pub fn init(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(534);
    let hp = soldier::by_difficulty(m, t, L::HP_TABLE);
    m.write_u16(t + L::HP, hp);
    m.write_u16(t + L::HP_PREV, hp);
    branch(m, hp != 0);
    // With health 0 the original stops at a debug `trap #15`.
    let step = hp / 5;
    m.write_u16(t + L::BAR_STEP_HP, step);
    m.write_u16(t + L::BAR_NEXT, hp.wrapping_sub(step));
    anim::alloc_new_entry(m, t, L::BAR_GFX);
    m.write_u8(t + L::BAR_STEP, 0);
    for h in L::SENSOR_SPAWN {
        tasks::spawn(m, h, t);
    }
    for f in [L::FIRE_COOLDOWN, L::RETREATS, L::TAUNT_WAIT, L::BLOOD_WAIT] {
        m.write_u8(t + f, 0);
    }
    let left = (m.read_u16(t + A::X).wrapping_sub(0xA0) as i16) < 0;
    if taken(m, left, 28) {
        let f = m.read_u8(t + L::FACING) | 1;
        m.write_u8(t + L::FACING, f);
        m.write_u8(t + L::RETREAT, 0);
    }
    acquire_target(m, t);
    set_handler(m, t, L::H_SPAWN);
    Flow::Return
}

/// Walks in until on screen. Original: `Allen_Spawn_050976`.
pub fn spawn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    m.write_u32(t + L::HITBOX, 0xFFFF_FFFF);
    anim::start(m, t, L::S_WALK);
    walk_speed(m, t);
    set_handler(m, t, L::H_SPAWN_RUN);
    spawn_run(m)
}

/// Original: `Allen_Spawn_050976+$32`.
pub fn spawn_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(102);
    m.write_u8(t + L::GUARD, 0x1E);
    think(m, t);
    let go = m.read_u16(t + A::X).wrapping_sub(0x30) < 0xE0;
    when(m, t, go, L::H_INTRO);
    common_tick(m, t)
}

/// Introduction pause (`$5A` frames). Original: `Allen_Intro_0509de`.
pub fn intro(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    anim::start(m, t, L::S_IDLE);
    m.write_u16(t + L::TIMER, 0x5A);
    m.write_u16(t + L::VEL_X, 0);
    set_handler(m, t, L::H_INTRO_RUN);
    intro_run(m)
}

/// Original: `Allen_Intro_0509de+$1C`.
pub fn intro_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(86);
    m.write_u8(t + L::GUARD, 0x1E);
    think(m, t);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if taken(m, n == 0, 64) {
        m.write_u32(t + L::HITBOX, L::IDLE_HITBOX);
        set_handler(m, t, L::H_MAIN);
    }
    common_tick(m, t)
}

/// Main state: walks (forwards or backwards) and picks the next action; the
/// last check that passes wins. Original: `Allen_Main_050a2a`.
pub fn main(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    walk_speed(m, t);
    let back = (m.read_u8(t + L::RETREAT) ^ m.read_u8(t + L::FACING)) & 1 != 0;
    branch(m, !back);
    m.spend(if back { 46 } else { 36 });
    anim::start(m, t, if back { L::S_WALK } else { L::S_WALK_BACK });
    set_handler(m, t, L::H_MAIN_RUN);
    main_run(m)
}

/// Original: `Allen_Main_050a2a+$4C`.
pub fn main_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(230);
    think(m, t);
    let alone = (m.read_u32(t + L::TARGET) as i32) < 0;
    when(m, t, alone, L::H_IDLE);
    let turn = m.read_u8(t + L::BEHIND) == 0;
    when(m, t, turn, L::H_TURN);
    let checks: [(fn(&mut _, u32) -> bool, u32); 8] = [
        (check_target_above, L::H_MG_LEVEL),
        (check_target_front, L::H_MG_HIGH),
        (knife_hit_check, L::H_KNIFE),
        (check_target_far, L::H_TAUNT),
        (check_screen_edge, L::H_RETREAT),
        (check_jump_random, L::H_JUMP_TOWARD),
        (check_jump_high, L::H_JUMP_HIGH),
        (check_touch_knife, L::H_RETREAT),
    ];
    for (f, h) in checks {
        let go = f(m, t);
        when(m, t, go, h);
    }
    let airborne = m.read_u8(t + L::AIRBORNE) != 0;
    when(m, t, airborne, L::H_JUMP_DECIDE);
    common_tick(m, t)
}

/// Original: `Allen_Turn_050b22`.
pub fn turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    m.write_u8(t + L::TAUNT_WAIT, 0);
    anim::start(m, t, L::S_TURN);
    m.write_u16(t + L::VEL_X, 0);
    set_handler(m, t, L::H_TURN_RUN);
    turn_run(m)
}

/// Original: `Allen_Turn_050b22+$1A`.
pub fn turn_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(62);
    let done = think(m, t);
    if taken(m, done, 44) {
        let f = m.read_u8(t + L::FACING) ^ 1;
        m.write_u8(t + L::FACING, f);
        set_handler(m, t, L::H_MAIN);
    }
    common_tick(m, t)
}

/// Reverses the walking direction and goes back to the main state. Original:
/// `Allen_ToggleRetreat_050b5e`.
pub fn toggle_retreat(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(34);
    let n = m.read_u8(t + L::RETREATS).wrapping_add(1);
    m.write_u8(t + L::RETREATS, n);
    let r = !m.read_u8(t + L::RETREAT);
    m.write_u8(t + L::RETREAT, r);
    main(m)
}

/// Taunt (with one of four voices if the delay is over). Original:
/// `Allen_Taunt_050b6a`.
pub fn taunt(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    let ready = m.read_u8(t + L::TAUNT_WAIT) == 0;
    if taken(m, ready, 82) {
        m.write_u8(t + L::TAUNT_WAIT, 0x1E);
        let k = u32::from(rng::next(m).0 & 6);
        let v = m.read_u16(L::TAUNT_VOICES + k);
        sound::play(m, v);
    }
    anim::start(m, t, L::S_TAUNT);
    m.write_u16(t + L::VEL_X, 0);
    set_handler(m, t, L::H_TAUNT_RUN);
    to_main_when_done(m)
}

/// Loop of the states that go back to the main one when the script ends.
/// Original: `Allen_Taunt_050b6a+$3C`, `Allen_Land_050c4e+$1E`.
pub fn to_main_when_done(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(62);
    let go = think(m, t);
    when(m, t, go, L::H_MAIN);
    common_tick(m, t)
}

/// Machine gun (`high`: diagonal). Original: `Allen_FireMGHigh_050bc2` /
/// `Allen_FireMGLevel_050bd2`.
pub fn fire_mg(m: &mut impl Machine, high: bool) -> Flow {
    let t = m.task_register();
    m.spend(if high { 46 + 52 } else { 36 + 52 });
    anim::start(m, t, if high { L::S_MG_HIGH } else { L::S_MG_LEVEL });
    m.write_u8(t + L::TAUNT_WAIT, 0);
    m.write_u16(t + L::VEL_X, 0);
    set_handler(m, t, L::H_MG_RUN);
    fire_mg_run(m)
}

/// When done, waits according to the difficulty before firing again. Original:
/// `Allen_FireMGLevel_050bd2+$1A`.
pub fn fire_mg_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(62);
    let done = think(m, t);
    if taken(m, done, 76) {
        let cd = soldier::by_difficulty(m, t, L::COOLDOWN_TABLE);
        m.write_u8(t + L::FIRE_COOLDOWN, cd as u8);
        set_handler(m, t, L::H_MAIN);
    }
    common_tick(m, t)
}

/// No target: stands still until there is one. Original:
/// `Allen_IdleNoTarget_050c18`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::VEL_X, 0);
    enter(m, t, L::S_IDLE, L::H_IDLE_RUN);
    idle_run(m)
}

/// Original: `Allen_IdleNoTarget_050c18+$16`.
pub fn idle_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(78);
    think(m, t);
    let go = (m.read_u32(t + L::TARGET) as i32) >= 0;
    when(m, t, go, L::H_MAIN);
    common_tick(m, t)
}

/// Aterriza. Original: `Allen_Land_050c4e`.
pub fn land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(100);
    m.write_u8(t + L::TAUNT_WAIT, 0);
    anim::start(m, t, L::S_LAND);
    m.write_u8(t + L::RETREATS, 0);
    m.write_u16(t + L::VEL_X, 0);
    set_handler(m, t, L::H_LAND_RUN);
    to_main_when_done(m)
}

fn jump_script(m: &mut impl Machine, t: u32) {
    anim::start(m, t, L::S_JUMP);
}

fn to_airborne(m: &mut impl Machine, t: u32) -> Flow {
    set_handler(m, t, L::H_AIRBORNE);
    airborne(m)
}

/// Falls off the ground (or decides to jump). Original:
/// `Allen_JumpDecide_050c88`.
pub fn jump_decide(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36);
    let tg = m.read_u32(t + L::TARGET);
    let high = screen_y(m, t) <= L::LOW_SCREEN_Y;
    let aimed = !branch(m, high) && {
        m.spend(16);
        !branch(m, (tg as i32) < 0)
    };
    let seen = m.read_u8(t + L::SEES) != 0;
    if aimed {
        m.spend(28);
        let above = m.read_u16(tg + A::Y) < m.read_u16(t + A::Y);
        if branch(m, above) {
            return jump_toward(m);
        }
        m.spend(10);
    } else if {
        m.spend(12);
        !branch(m, seen)
    } {
        m.spend(76 + 62);
        jump_script(m, t);
        m.write_u16(t + L::VEL_Y, L::HOP.0);
        m.write_u16(t + L::ACC_Y, L::HOP.1);
        let back = m.read_u8(t + L::RETREAT) != 0;
        taken(m, back, 4);
        let v = if back { L::HOP.2.wrapping_neg() } else { L::HOP.2 };
        m.write_u16(t + L::VEL_X, v);
        m.write_u8(t + L::AIRBORNE, 0xFF);
        return to_airborne(m, t);
    }
    m.spend(110);
    jump_script(m, t);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::VEL_Y, 0);
    m.write_u16(t + L::ACC_Y, L::FALL_ACC);
    to_airborne(m, t)
}

/// Jump speeds towards the centre, computed like the original with `$1111`
/// fixed-point products.
const fn toward_speeds() -> (u16, u16) {
    let d0 = 0x1111u32;
    let d1 = ((0x180 * d0) >> 8) & 0xFFFF;
    let ay = (((d1 * d0) >> 16) as u16).wrapping_neg();
    let vy = ((0xF0 * d0) >> 8) as u16;
    (ay, vy)
}

/// Jumps to the opposite side of the screen. Original:
/// `Allen_JumpToward_050d1a`.
pub fn jump_toward(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(520);
    jump_script(m, t);
    let (ay, vy) = toward_speeds();
    m.write_u16(t + L::ACC_Y, ay);
    m.write_u16(t + L::VEL_Y, vy);
    let high = screen_y(m, t) <= L::MID_SCREEN_Y;
    let mut d: u16 = if !branch(m, high) {
        m.spend(14);
        0x30
    } else {
        m.spend(4);
        0x60
    };
    let right = m.read_u16(t + A::X).wrapping_sub(0xA0) as i16 >= 0;
    if taken(m, right, 12) {
        d = 0x140u16.wrapping_sub(d);
    }
    let d = d.wrapping_sub(m.read_u16(t + A::X));
    m.write_u16(t + L::VEL_X, (d as i16).wrapping_mul(0x11) as u16);
    m.write_u8(t + L::AIRBORNE, 0xFF);
    to_airborne(m, t)
}

/// Airborne: lands on the ground and stabs if in reach. Original:
/// `Allen_Airborne_050d90`.
pub fn airborne(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(90);
    think(m, t);
    let go = m.read_u8(t + L::AIRBORNE) == 0;
    when(m, t, go, L::H_LAND);
    let go = knife_hit_check(m, t);
    when(m, t, go, L::H_KNIFE);
    common_tick(m, t)
}

/// High jump on the spot. Original: `Allen_JumpHigh_050dbe`.
pub fn jump_high(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(166);
    jump_script(m, t);
    player_death::set_vx_facing(m, t, 0);
    m.write_u16(t + L::VEL_Y, L::HIGH_JUMP.0);
    m.write_u16(t + L::ACC_Y, L::HIGH_JUMP.1);
    m.write_u16(t + L::ACC_X, 0);
    m.write_u8(t + L::AIRBORNE, 0xFF);
    m.write_u8(t + L::FREE_FALL, 0);
    to_airborne(m, t)
}

/// Knife attack. Original: `Allen_KnifeAttack_050dfc`.
pub fn knife(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    m.write_u8(t + L::TAUNT_WAIT, 0);
    anim::start(m, t, L::S_KNIFE);
    slug::clear_flags13(m, t);
    set_handler(m, t, L::H_KNIFE_RUN);
    knife_run(m)
}

/// Original: `Allen_KnifeAttack_050dfc+$1C`.
pub fn knife_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(74);
    let go = think(m, t);
    when(m, t, go, L::H_MAIN);
    let landed = m.read_u8(t + L::AIRBORNE) == 0;
    if taken(m, landed, 12) {
        m.write_u16(t + L::VEL_X, 0);
    }
    common_tick(m, t)
}

/// Dies: blood, scream, empty bar and fall (standing or through the air).
/// Original: `Allen_Death_050e40`.
pub fn death(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    human_death::spawn_blood(m, t, 0);
    sound::play(m, L::DEATH_SOUND);
    let i = m.read_u16(t + L::SPRITE_ENTRY);
    video::start_entry_anim(m, i, L::BAR_GFX, 1, 1);
    let airborne = m.read_u8(t + L::AIRBORNE) != 0;
    if !branch(m, airborne) {
        m.spend(76);
        anim::start(m, t, L::S_DEATH);
        m.write_u16(t + L::VEL_X, 0);
        set_handler(m, t, L::H_DEATH_FALL);
        return death_fall(m);
    }
    m.spend(132);
    anim::start(m, t, L::S_DEATH_AIR);
    player_death::set_vx_facing(m, t, 0);
    m.write_u16(t + L::VEL_Y, L::DEATH_JUMP.0);
    m.write_u16(t + L::ACC_Y, L::DEATH_JUMP.1);
    m.write_u16(t + L::ACC_X, 0);
    set_handler(m, t, L::H_DEATH_AIR);
    death_air(m)
}

/// Original: `Allen_DeathFall_050e84`.
pub fn death_fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    m.write_u8(t + L::GUARD, 2);
    physics(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::H_FADE);
    tick_tail(m, t)
}

/// Original: `Allen_DeathFall_050e84+$50`.
pub fn death_air(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(66);
    m.write_u8(t + L::GUARD, 2);
    physics(m, t);
    anim::step(m, t);
    let go = m.read_u8(t + L::AIRBORNE) == 0;
    when(m, t, go, L::H_DEATH_LAND);
    tick_tail(m, t)
}

/// Original: `Allen_DeathLand_050ef6`.
pub fn death_land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(86);
    anim::start(m, t, L::S_DEATH_LAND);
    m.write_u16(t + L::VEL_X, 0);
    set_handler(m, t, L::H_DEATH_FALL);
    death_fall(m)
}

/// Stagger (invulnerable while it lasts). Original: `Allen_Stagger_050f10`.
pub fn stagger(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    anim::start(m, t, L::S_STAGGER);
    m.write_u16(t + L::VEL_X, 0);
    set_handler(m, t, L::H_STAGGER_RUN);
    stagger_run(m)
}

/// Original: `Allen_Stagger_050f10+$16`.
pub fn stagger_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    m.write_u8(t + L::GUARD, 2);
    physics(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 76) {
        m.write_u8(t + L::GUARD, 0xF);
        m.write_u8(t + L::BLINK, 0xF);
        let f = m.read_u8(t + L::FLAGS13) & !(1 << 3);
        m.write_u8(t + L::FLAGS13, f);
        set_handler(m, t, L::H_MAIN);
    }
    tick_tail(m, t)
}

/// Blinks for `$1E` frames and disappears. Original: `Allen_DeathFade_050f56`.
pub fn death_fade(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u8(t + L::BLINK, 0x1E);
    set_handler(m, t, L::H_FADE_RUN);
    death_fade_run(m)
}

/// Original: `Allen_DeathFade_050f56+$C`.
pub fn death_fade_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(46);
    physics(m, t);
    anim::step(m, t);
    let blinking = m.read_u8(t + L::BLINK) != 0;
    if !branch(m, blinking) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(10);
    tick_tail(m, t)
}

/// Touch sensor `k` (Allen's box and field). Original:
/// `Allen_TouchSensor_050f7e` and its entries `$050F92`/`$050FA6`/`$050FBA`.
pub fn sensor(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    let (bbox, field) = L::SENSORS[k];
    // `lea`, `move.l`, `move.w` (and `bra` except in the last one),
    // `lea`/`move.l` of the loop.
    m.spend(20 + 16 + 12 + if k < 3 { crate::cycles::BRA } else { 0 } + 16 + 12);
    m.write_u32(t + L::HITBOX, bbox);
    m.write_u16(t + L::SENSOR_FIELD, field);
    set_handler(m, t, L::H_SENSOR_RUN);
    sensor_run(m)
}

/// Follows Allen and writes to his field whether it was hit (except while Allen
/// bleeds). Original: `Allen_TouchSensor_050f7e+$52`.
pub fn sensor_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let p = m.read_u32(t + L::PARENT);
    for f in [A::X, A::Y] {
        let v = m.read_u16(p + f);
        m.write_u16(t + f, v);
    }
    use crate::cycles::{BRA, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JSR, RTS};
    // `movea.l`, dos `move.w`, `tst.b` + `bne`.
    m.spend(16 + 20 + 20 + 12);
    let v = if m.read_u8(p + L::BLOOD_WAIT) == 0 {
        // `jsr Hitbox_SideOfImpact`, `movea`, `adda`, `scs`, `bra`.
        m.spend(BN + JSR + 16 + 16 + 8 + BRA);
        flag(fort::hit_side(m, t).is_some())
    } else {
        // `movea`, `adda`, `clr.b`.
        m.spend(BT + 16 + 16 + 8);
        0
    };
    // `bclr` + `rts`.
    m.spend(16 + RTS);
    let field = m.read_u16(t + L::SENSOR_FIELD) as i16 as i32 as u32;
    let p = m.read_u32(t + L::PARENT);
    m.write_u8(p.wrapping_add(field), v);
    let f = m.read_u8(t + L::FLAGS13) & !(1 << 3);
    m.write_u8(t + L::FLAGS13, f);
    Flow::Return
}

/// Machine gun flash (`second`: the diagonal one). Original:
/// `Allen_MuzzleFlash_05100e` / `$05101E`.
pub fn muzzle(m: &mut impl Machine, second: bool) -> Flow {
    let t = m.task_register();
    m.spend(if second { 36 + 48 } else { 46 + 48 });
    anim::start(m, t, L::S_MUZZLE[usize::from(second)]);
    anim::alloc_entry(m, t, L::MUZZLE_GFX);
    set_handler(m, t, L::H_MUZZLE_RUN);
    muzzle_run(m)
}

/// Follows Allen until the script ends. Original:
/// `Allen_MuzzleFlash_05100e+$2C`.
pub fn muzzle_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    let p = m.read_u32(t + L::PARENT);
    let f = m.read_u8(p + L::FACING);
    m.write_u8(t + L::FACING, f);
    for f in [L::ATTR, A::X, A::Y] {
        let v = m.read_u16(p + f);
        m.write_u16(t + f, v);
    }
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Speed from the angle `+$34` with the magnitude from the `speed` table.
fn launch(m: &mut impl Memory, t: u32, speed: u32) {
    let r = soldier::by_difficulty(m, t, speed);
    let a = m.read_u16(t + L::ANGLE);
    let (x, y) = trig::polar(m, a, r as i16);
    m.write_u16(t + L::VEL_X, x as u16);
    m.write_u16(t + L::VEL_Y, y as u16);
}

/// Grenade: leaves at the angle given by Allen. Original:
/// `Allen_Grenade_051208+$AC`.
pub fn grenade(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(312);
    let f = m.read_u8(t + L::STATE_6B) | (1 << 4);
    m.write_u8(t + L::STATE_6B, f);
    m.write_u16(t + L::ATTR, L::G_ATTR);
    launch(m, t, L::G_SPEED);
    m.write_u16(t + L::ACC_X, 0);
    m.write_u16(t + L::ACC_Y, 0);
    for g in L::G_GFX {
        anim::alloc_entry(m, t, g);
    }
    anim::start(m, t, L::G_SCRIPT);
    m.write_u32(t + L::ATTACKS, L::G_ATTACKS);
    slug::clear_flags13(m, t);
    set_handler(m, t, L::H_G_RUN);
    grenade_run(m)
}

/// Flies (spinning: changes sprite entry with the frame) until it hits
/// something or leaves the view; the state change applies to the next frame.
/// Original: `Allen_Grenade_051208+$11C`.
pub fn grenade_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(208);
    let go = step_move(m, t, Probe::Climb);
    when(m, t, go, L::H_G_EXPLODE);
    let k = u32::from(m.read_u8(L::FRAME_COUNTER) & 3) * 2;
    let off = m.read_u16(L::G_FRAME_OFFSETS + k) as i16 as i32 as u32;
    let e = m.read_u16(t.wrapping_add(off));
    m.write_u16(t + L::SPRITE_ENTRY, e);
    anim::step(m, t);
    let go = m.read_u8(t + L::FLAGS13) & 2 != 0;
    when(m, t, go, L::H_G_SPENT);
    let go = fort::hit_side(m, t).is_some();
    when(m, t, go, L::H_G_HIT);
    let go = items::out_of_view_seen(m, t, Some(L::G_MARGINS));
    when(m, t, go, L::H_G_GONE);
    Flow::Return
}

/// Explodes (`k`: 0 on collision, 1 when hit, 2 when it lands). Original:
/// `Allen_GrenadeExplode_051392` and its entries `$0513B6`/`$0513DA`.
pub fn grenade_explode(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 2 { 72 + 260 } else { 82 + 260 });
    let (attr, bits, snd) = L::G_BLASTS[k];
    anim::set_attr(m, t, attr);
    let a = (m.read_u16(t + L::ATTR) & L::G_ATTR_MASK) | bits;
    m.write_u16(t + L::ATTR, a);
    sound::play(m, snd);
    m.write_u32(t + L::HITBOX, 0xFFFF_FFFF);
    let f = m.read_u8(t + L::FLAGS13) & !((1 << 1) | (1 << 3) | 1);
    m.write_u8(t + L::FLAGS13, f);
    video::release_task_entries(m, t);
    anim::alloc_entry(m, t, L::G_BLAST_GFX);
    anim::start(m, t, L::G_BLAST_SCRIPT);
    m.write_u32(t + L::ATTACKS, L::G_BLAST_ATTACKS);
    slug::clear_flags13(m, t);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    set_handler(m, t, L::H_G_TICK);
    Flow::Return
}

/// The explosion moves with the scenery; it only damages on the first frame.
/// Original: `Allen_GrenadeExplodeTick_051452`.
pub fn grenade_explode_tick(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(24);
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(64);
    m.write_u32(t + L::ATTACKS, 0xFFFF_FFFF);
    slug::clear_flags13(m, t);
    Flow::Return
}

/// Out of view: removed with its children. Original: `$05147E`.
pub fn grenade_gone(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

/// Bullet: leaves at the angle given by Allen. Original:
/// `Allen_Bullet_05148c+$A4`.
pub fn bullet(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(224);
    anim::alloc_entry(m, t, L::MUZZLE_GFX);
    anim::start(m, t, L::B_SCRIPT);
    launch(m, t, L::B_SPEED);
    m.write_u32(t + L::ATTACKS, L::B_ATTACKS);
    slug::clear_flags13(m, t);
    set_handler(m, t, L::H_B_RUN);
    bullet_run(m)
}

/// Flies until it leaves the screen. The original jumps to an impact
/// (`$0515B0`) if the attack list returns C, but `Hitbox_RunAttackList` always
/// returns C = 0: that path never runs. Original: `Allen_Bullet_05148c+$EE`.
pub fn bullet_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    step_move(m, t, Probe::Climb);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let out_x = m.read_u16(t + A::X).wrapping_add(0x10) >= 0x160;
    let out_y = m.read_u16(t + A::Y).wrapping_sub(0xF0) >= 0x120;
    if branch(m, out_x) || {
        m.spend(28);
        branch(m, out_y)
    } {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

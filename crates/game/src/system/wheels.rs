//! Wheels of the Slug: the three links of the chassis chain (front, rear and
//! middle). Each one follows the Slug's X at its fixed distance and looks for
//! the ground under it: if on it, rolls on the slopes with engine B
//! ([`slope::move_b_entity`]); otherwise, falls (or rises, if the chassis
//! pushes it up) until back on ground. The chassis is then placed between them
//! (`system::slug`).
//!
//! The middle one has no physics of its own: it copies the Slug's X and base Y
//! and only checks whether it is on ground.
//! Original: `Chain3_Init_030002`, `Chain3_TplA_030068`, `Chain3_TplB_0300ba`,
//! `Chain3_TplC_03010c`, `Chain3_Follow_0301f0`, `Chain3_YDelta_030392`,
//! `Chain3_Step_0303ee`, `Chain3_VelY_030416`, `Chain3_VelX_030462`,
//! `Chain3_CheckSyncB_03050c`, `Chain3_DebugHud_030554`
//! (`asm/slug/vehicle_02dd20.s`).

use super::{anim, collision, hud, motion, platforms, slope, slug, turret};
use crate::cycles::{branch, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, BSR, JSR, RTS};
use crate::layout::{task as T, wheels as L};
use crate::mem::{Machine, Memory};
use crate::Flow;

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

fn set_bits(m: &mut impl Memory, a: u32, bits: u8, on: bool) {
    let v = m.read_u8(a);
    m.write_u8(a, if on { v | bits } else { v & !bits });
}

/// Leftovers of `d3`/`d4` with which the original probes if it does not look at
/// the map.
fn leftover(m: &mut impl Machine) -> (u16, u16) {
    let r = m.regs();
    (r.d[3] as u16, r.d[4] as u16)
}

/// Common preparation: flags, sprite attributes, speeds to zero, whether on
/// ground, and the animation script. Original: `Chain3_Init_030002`.
pub fn init(m: &mut impl Machine, t: u32) {
    let top = m.read_u8(t + L::KIND) == 0;
    m.spend(12);
    if !branch(m, !top) {
        m.spend(16);
        set_bits(m, t + L::FLAGS_5B, L::PASS_TOP, true);
    }
    m.spend(148);
    set_bits(m, t + L::IGNORE, L::IGNORE_INIT, true);
    set_bits(m, t + T::FLAGS, L::FLAGS_INIT, true);
    anim::set_attr(m, t, L::ATTR_INIT);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | L::ATTR_DEPTH);
    m.write_u16(t + L::ACC_X, 0);
    m.write_u16(t + L::ACC_Y, 0);
    m.write_u16(t + L::PUSH, 0);
    m.write_u8(t + L::RISING, 0);
    let at = leftover(m);
    let on = !collision::probe_floor(m, t, at).in_air;
    m.write_u8(t + L::ON_GROUND, u8::from(on));
    m.spend(if on { BT + 12 } else { BN + 12 + BRA } + 20 + JSR + RTS);
    anim::start(m, t, L::SCRIPT);
}

/// Sprites of a wheel and its distance to the Slug's centre (added to X).
/// Returns the distance.
fn place(m: &mut impl Machine, t: u32, table: u32) -> u16 {
    for g in L::GFX {
        anim::alloc_entry(m, t, g);
    }
    let dx = m.read_u16(table + L::TABLE_DX);
    m.write_u16(t + L::OFFSET, dx);
    let x = m.read_u16(t + L::X).wrapping_add(dx);
    m.write_u16(t + L::X, x);
    dx
}

/// Setup of the front / rear (`rear`) wheel: its sprites, distance, facing and
/// with which direction of travel it takes the Slug's climbing permissions.
/// Original: `Chain3_TplA_030068` / `Chain3_TplB_0300ba`.
pub fn start(m: &mut impl Machine, rear: bool) -> Flow {
    let t = m.task_register();
    m.spend(198);
    for g in L::GFX {
        anim::alloc_entry(m, t, g);
    }
    init(m, t);
    let k = usize::from(rear);
    let dx = m.read_u16(L::TABLES[k] + L::TABLE_DX);
    m.write_u16(t + L::OFFSET, dx);
    let x = m.read_u16(t + L::X).wrapping_add(dx);
    m.write_u16(t + L::X, x);
    m.write_u8(t + L::FACING, L::FACINGS[k]);
    m.write_u16(t + L::CLIMB_SIDE, L::CLIMB_SIDES[k]);
    m.spend(16 + 12);
    m.write_u32(t + T::HANDLER, L::RUN);
    run(m)
}

/// Setup of the middle wheel. Original: `Chain3_TplC_03010c`.
pub fn middle_start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(200);
    place(m, t, L::TABLES[2]);
    init(m, t);
    let v = m.read_u16(t + L::FIELD_16);
    m.write_u16(t + L::FIELD_14, v);
    m.write_u32(t + T::HANDLER, L::MIDDLE_RUN);
    middle_run(m)
}

/// If the Slug has stopped dead, the pending push is dropped.
fn drop_push_if_stopped(m: &mut impl Memory, t: u32) {
    let o = owner(m, t);
    let stopped = m.read_u8(o + L::OWNER_FLAGS_13) & L::OWNER_STOPPED != 0;
    m.spend(16 + 16 + if stopped { BN + 12 } else { BT });
    if stopped {
        m.write_u16(t + L::PUSH, 0);
    }
}

/// Y of the ground under the wheel (plus the pending push, which is used up).
fn apply_push(m: &mut impl Memory, t: u32) {
    let y = m.read_u16(t + L::Y);
    m.write_u16(t + L::GROUND_Y, y);
    let push = m.read_u16(t + L::PUSH);
    m.spend(20 + 12);
    if push == 0 {
        m.spend(BT);
        return;
    }
    let ground = m.read_u16(L::PUSH_GROUND_ONLY) == 0;
    m.spend(BN + 20 + if ground { BN + 12 + BRA } else { BT + 12 } + 12);
    if ground {
        m.write_u16(t + L::GROUND_Y, y.wrapping_add(push));
    } else {
        m.write_u16(t + L::Y, y.wrapping_add(push));
    }
}

/// With debug mode, the sprite is painted on top of everything and its
/// animation advances.
fn debug_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(20);
    if m.read_u8(L::DEBUG) & L::DEBUG_WHEELS != 0 {
        m.spend(BN + 12 + JSR);
        m.write_u16(t + L::ATTR, L::DEBUG_ATTR);
        anim::step(m, t);
    } else {
        m.spend(BT);
    }
    m.spend(RTS);
    Flow::Return
}

/// Middle wheel: goes with the Slug, checks whether on ground and records the Y
/// of the other two. Original: `Chain3_TplC_03010c` (loop `$030156`).
pub fn middle_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    drop_push_if_stopped(m, t);
    remember_pos(m, t);
    m.spend(96);
    let o = owner(m, t);
    let (y, x) = (m.read_u16(o + L::OWNER_BASE_Y), m.read_u16(o + L::X));
    m.write_u16(t + L::Y, y);
    m.write_u16(t + L::X, x);
    let at = leftover(m);
    let on = !collision::probe_floor(m, t, at).in_air;
    m.write_u8(t + L::ON_GROUND, u8::from(on));
    apply_push(m, t);
    for (f, w) in [(L::FRONT_Y, L::LINKS[0]), (L::REAR_Y, L::LINKS[1])] {
        let wheel = m.read_u32(t + w);
        let v = m.read_u16(wheel + L::Y);
        m.write_u16(t + f, v);
    }
    m.spend(88);
    debug_hud(m, t);
    m.spend(12);
    m.write_u16(t + L::PUSH, 0);
    debug_tail(m, t)
}

fn remember_pos(m: &mut impl Memory, t: u32) {
    m.spend(20 + 20);
    let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    m.write_u16(t + L::PREV_X, x);
    m.write_u16(t + L::PREV_Y, y);
}

/// Front / rear wheel, every frame. Original: `Chain3_Follow_0301f0` (loop
/// `$0301F6`).
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    drop_push_if_stopped(m, t);
    remember_pos(m, t);
    // `jsr $02ABCC` (always C = 0) and so always `jsr $02783A`.
    m.spend(JSR + 20 + RTS + BN + JSR);
    platforms::move_with_scene(m, t);
    m.spend(JSR);
    follow_x(m, t);
    let mut grounded = m.read_u8(t + L::ON_GROUND) != 0;
    m.spend(12);
    if grounded {
        m.spend(BN + 20 + BSR);
        let v = m.read_u16(t + L::FIELD_16);
        m.write_u16(t + L::FIELD_14, v);
        sync_climb(m, t);
        m.spend(JSR);
        let at = leftover(m);
        let changed = slope::move_b_entity(m, t, at);
        m.spend(if changed { BN + 16 } else { BT } + JSR);
        if changed {
            set_bits(m, t + L::STATE, L::SURFACE_CHANGED, true);
        }
        let at = leftover(m);
        let in_air = collision::probe_floor(m, t, at).in_air;
        m.spend(if in_air { BN + 12 } else { BT } + 16 + 16);
        if in_air {
            m.write_u8(t + L::ON_GROUND, 0);
        }
        let o = owner(m, t);
        let flying = m.read_u16(o + L::GRAVITY) == L::NO_SLOPE;
        m.spend(if flying { BN + 12 } else { BT } + BSR);
        if flying {
            m.write_u8(t + L::ON_GROUND, 0);
        }
        let far = too_far(m, t);
        m.spend(if far { BN + 3 * 12 } else { BT } + 12);
        if far {
            m.write_u16(t + L::VEL_Y, 0);
            m.write_u8(t + L::ON_GROUND, 0);
            m.write_u8(t + L::RISING, L::RISING_ON);
        }
        grounded = m.read_u8(t + L::ON_GROUND) != 0;
        m.spend(if grounded { BT + BRA } else { BN + 12 + BRA });
        if !grounded {
            m.write_u16(t + L::VEL_X, 0);
        }
    } else {
        m.spend(BT);
    }
    if !grounded {
        airborne(m, t);
    }
    apply_push(m, t);
    m.write_u16(t + L::PUSH, 0);
    debug_tail(m, t)
}

/// In the air: with the Slug in the air too, follows its vertical speed;
/// otherwise, a spring to the Y where it should be. Then falls (or rises) until
/// on ground.
fn airborne(m: &mut impl Machine, t: u32) {
    let o = owner(m, t);
    let base = m.read_u16(o + L::OWNER_BASE_Y);
    let g = m.read_u16(o + L::GRAVITY);
    m.spend(16 + 12 + 12 + 8);
    if g == L::NO_SLOPE {
        m.spend(BN + 20 + BSR);
        let v = m.read_u16(t + L::FIELD_18);
        m.write_u16(t + L::FIELD_14, v);
        vel_y(m, t);
        let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
        // `$0280C6` at the feet and 4 higher (C = not empty).
        m.spend(12 + 12 + JSR);
        let clear = if turret::kind_at(m, t, x, y) & L::KIND_MASK == 0 {
            m.spend(BN + 12 + 12 + 4 + JSR);
            let c = turret::kind_at(m, t, x, y.wrapping_sub(L::HEAD_ROOM)) & L::KIND_MASK == 0;
            m.spend(if c { BN + 12 } else { BT });
            c
        } else {
            m.spend(BT);
            false
        };
        m.spend(BRA);
        if clear {
            m.write_u8(t + L::RISING, 0);
        }
    } else {
        m.spend(BT + 20 + BSR);
        let v = m.read_u16(t + L::FIELD_1A);
        m.write_u16(t + L::FIELD_14, v);
        let d = step(m, t, base, g).wrapping_sub(m.read_u16(t + L::Y));
        m.spend(12 + if (d as i16) >= 0 { BN + 12 } else { BT } + 18 + 12 + 8 + 4 + 12);
        if (d as i16) >= 0 {
            m.write_u8(t + L::RISING, 0);
        }
        let vy = m.read_u16(t + L::VEL_Y);
        let d = (d << 6).wrapping_sub(((vy as i16) >> 1) as u16);
        m.write_u16(t + L::VEL_Y, vy.wrapping_add(d));
    }
    let at = leftover(m);
    m.spend(12);
    let landed = if m.read_u8(t + L::RISING) != 0 {
        m.spend(BN + JSR);
        let l = motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
        m.spend(BRA);
        l
    } else {
        m.spend(BT + JSR);
        motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, at.1))
    };
    if landed {
        m.spend(BN + 12 + 12 + BRA);
        m.write_u8(t + L::ON_GROUND, 1);
        m.write_u8(t + L::RISING, 0);
    } else if m.read_u16(t + L::VEL_Y) < L::SLOW_FALL {
        m.spend(BT + 12 + 8 + BN + JSR);
        let at = leftover(m);
        let in_air = collision::probe_floor(m, t, at).in_air;
        m.spend(if in_air { BT } else { BN + 12 + 12 });
        if !in_air {
            m.write_u8(t + L::ON_GROUND, 1);
            m.write_u8(t + L::RISING, 0);
        }
    } else {
        m.spend(BT + 12 + 8 + BT);
    }
}

/// Has the wheel moved too far from the Slug's base Y? In the air: below (or,
/// if going to the side opposite its facing, above or equal); on the ground:
/// more than `MAX_GAP` up or down. Original: `Chain3_YDelta_030392` (C).
pub fn too_far(m: &mut impl Memory, t: u32) -> bool {
    let o = owner(m, t);
    let d = m.read_u16(t + L::Y).wrapping_sub(m.read_u16(o + L::OWNER_BASE_Y)) as i16;
    // `andi`/`ori` of CCR + `rts`.
    const EXIT: u32 = 20 + RTS;
    m.spend(16 + 12 + 12 + 16);
    let far = if m.read_u16(o + L::GRAVITY) == L::NO_SLOPE {
        let vx = m.read_u16(t + L::VEL_X);
        m.spend(BN + 12);
        let against = vx != 0 && {
            m.spend(BN + 12 + 4);
            ((m.read_u16(t + L::OFFSET) ^ vx) as i16) < 0
        };
        if against {
            m.spend(BN + 8 + if d >= 0 { BT } else { BN + BRA + BRA });
            d >= 0
        } else {
            m.spend(BT + 8 + if d >= L::AIR_GAP { BT } else { BN + BRA });
            d >= L::AIR_GAP
        }
    } else {
        m.spend(BT + 8);
        if d > L::MAX_GAP {
            m.spend(BT);
            true
        } else {
            m.spend(BN + 8);
            let f = d < -L::MAX_GAP;
            m.spend(if f { BT } else { BN });
            f
        }
    };
    m.spend(EXIT);
    far
}

/// Y where the wheel should be on the Slug's slope `g`, from base Y `y`.
/// Original: `Chain3_Step_0303ee`.
pub fn step(m: &mut impl Memory, t: u32, y: u16, g: u16) -> u16 {
    m.spend(4);
    if g == 0 {
        m.spend(BT + RTS);
        return y;
    }
    let mut d = m.read_u16(t + L::OFFSET);
    m.spend(BN + 12 + 4 + if (g as i16) < 0 { BN + 4 } else { BT } + 4 + 8
        + if g == L::STEEP_UP { BT + 10 } else if g == L::STEEP_DOWN { BN + 8 + BN + 10 } else { BN + 8 + BT }
        + 4 + RTS);
    if (g as i16) < 0 {
        d = d.wrapping_neg();
    }
    d = d.wrapping_sub(1);
    if g == L::STEEP_UP || g == L::STEEP_DOWN {
        d = ((d as i16) >> 2) as u16;
    }
    y.wrapping_add(d)
}

/// Vertical speed in the air: if the Slug rests on the wheels, gravity;
/// otherwise, the Slug's plus a spring to its base Y (only if the other two
/// wheels are at almost the same height). Original: `Chain3_VelY_030416`.
pub fn vel_y(m: &mut impl Memory, t: u32) {
    let o = owner(m, t);
    m.spend(16 + 16);
    if m.read_u8(o + L::FLAGS_5B) & L::OWNER_ON_WHEELS != 0 {
        m.spend(BN + 16 + BRA + RTS);
        let v = m.read_u16(t + L::VEL_Y).wrapping_sub(L::GRAVITY_STEP);
        m.write_u16(t + L::VEL_Y, v);
        return;
    }
    let v = m.read_u16(o + L::VEL_Y);
    m.write_u16(t + L::VEL_Y, v);
    let a = m.read_u32(t + L::LINKS[1]);
    let b = m.read_u32(t + L::LINKS[0]);
    let diff = m.read_u16(a + L::Y).wrapping_sub(m.read_u16(b + L::Y)) as i16;
    let gap = diff.unsigned_abs();
    m.spend(BT + 20 + 16 + 16 + 12 + 12 + if diff >= 0 { BT } else { BN + 4 } + 8
        + if gap < L::LEVEL_GAP { BN + 12 + 12 + 14 + 12 } else { BT } + RTS);
    if gap < L::LEVEL_GAP {
        let d = m.read_u16(o + L::OWNER_BASE_Y).wrapping_sub(m.read_u16(t + L::Y));
        m.write_u16(t + L::VEL_Y, v.wrapping_add(d << 4));
    }
}

/// X speed to get to its distance from the Slug, and climbing permissions
/// (ramps / steps): the Slug's if that goes in this wheel's direction;
/// otherwise, those given by the wheels' synchrony. Original:
/// `Chain3_VelX_030462`.
pub fn follow_x(m: &mut impl Memory, t: u32) {
    let o = owner(m, t);
    let d = m.read_u16(o + L::X).wrapping_add(m.read_u16(t + L::OFFSET)).wrapping_sub(m.read_u16(t + L::X));
    m.write_u16(t + L::VEL_X, d << 8);
    let side = m.read_u16(t + L::CLIMB_SIDE);
    let f = m.read_u8(t + L::FLAGS_13);
    let same = side != L::ANY_SIDE && m.read_u16(o + L::VEL_X) & 0x8000 == side;
    const OWN: u32 = 12 + 4 + 4 + 4 + 12 + 12;
    m.spend(16 + 12 + 12 + 12 + 22 + 12 + 16 + if side == L::ANY_SIDE {
        BT + OWN
    } else {
        BN + 12 + 8 + 12 + 4 + if same { BN + 12 + 8 + 4 + 4 + 12 + 12 + BRA } else { BT + OWN }
    } + RTS);
    if same {
        let climb = m.read_u8(o + L::FLAGS_13) & L::CLIMB_BITS;
        m.write_u8(t + L::FLAGS_13, (f & !L::CLIMB_BITS) | climb);
    } else {
        // The original clears more bits here than it sets (`neg` instead of
        // `not`): it only keeps bits 7, 6 and 4.
        let climb = m.read_u8(t + L::FLAGS_5B) & L::CLIMB_BITS;
        m.write_u8(t + L::FLAGS_13, (f & L::CLIMB_BITS.wrapping_neg()) | climb);
    }
}

/// Permission to climb even when going backwards: only if both wheels are at
/// the same base Y, or if no wheel has a pending push. Original:
/// `Chain3_CheckSyncB_03050c`.
pub fn sync_climb(m: &mut impl Memory, t: u32) {
    let [a, b, c] = L::LINKS.map(|f| m.read_u32(t + f));
    let level = m.read_u16(a + L::PREV_Y) == m.read_u16(b + L::PREV_Y);
    let pushed = (m.read_u16(c + L::PUSH) | m.read_u16(a + L::PUSH) | m.read_u16(b + L::PUSH)) != 0;
    m.spend(16 + 16 + 12 + 12 + if level {
        BT + 16 + 16 + BRA
    } else {
        BN + 16 + 12 + 12 + 12 + 4 + if pushed { BN + 16 + 16 + BRA } else { BT + 16 + 16 }
    } + RTS);
    set_bits(m, t + L::FLAGS_5B, L::CLIMB_BITS, !level && !pushed);
}

/// With debug mode, writes on the fix layer the pushes, X and Y of the wheels.
/// Original: `Chain3_DebugHud_030554`.
pub fn debug_hud(m: &mut impl Memory, t: u32) {
    let on = m.read_u8(L::DEBUG) & L::DEBUG_WHEELS != 0;
    m.spend(20);
    if branch(m, !on) {
        m.spend(RTS);
        return;
    }
    let [a, b] = [L::LINKS[0], L::LINKS[1]].map(|f| m.read_u32(t + f));
    let rows = [
        (a, L::PUSH), (b, L::PUSH),
        (a, L::X), (t, L::X), (b, L::X),
        (a, L::Y), (t, L::Y), (b, L::Y),
    ];
    for (k, ((e, f), at)) in rows.into_iter().zip(L::DEBUG_AT).enumerate() {
        // The task's row does not load the wheel's pointer first.
        m.spend(if k == 3 || k == 6 { 36 } else { 52 });
        let v = m.read_u16(e + f);
        hud::put_hex4(m, at, v);
    }
    m.spend(RTS);
}

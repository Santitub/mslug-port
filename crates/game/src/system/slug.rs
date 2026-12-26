//! Slug (SV-001): the tank's fixed task and the tasks that drop it into the
//! scene.
//!
//! Original: `Slug_IsAlive_02acfc`, `Slug_SpawnDrop_02ae50`,
//! `Slug_SpawnDropB_02aea4`, `Slug_Init_02a0f8` (with its helpers) and the
//! entry of `Slug_DropVariant0_02aef8` … `Slug_DropVariant4_02af88`, the fall
//! and the descent to the ground (`$02B004`, `Slug_DropDescend_02b05e`) and the
//! physics of the chassis on its three wheels (`Slug_PhysicsAir_02a878`,
//! `Slug_GroundContact_02a8c0`, `Slug_TerrainSlope_02a958`,
//! `Slug_UpdateAnimAndChassis_02aa24`, `Slug_UpdateDamageSprite_02fae4`…).
//!
//! The Slug rests on three wheels (chain tasks). Each one knows the Y of the
//! ground under it; the chassis is placed between the front and the rear one
//! and tilts by the slope they form.

use super::{anim, collision, hits, motion, tasks};
use crate::cycles::{branch, BRA, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JMP_ABS, JSR, RTS};
use crate::entity::Entity;
use crate::input::{self, Buttons, Edge};
use crate::layout::{motion as M, slug as L, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

/// Is the Slug running? (its task has a routine other than free, removed,
/// waiting or destroyed). Counts no time.
pub fn alive_now(m: &mut impl Memory) -> bool {
    let h = m.read_u32(T::SLUG + T::HANDLER);
    !L::INACTIVE_HANDLERS.contains(&h)
}

/// Same as [`alive_now`], with its time. Original: `Slug_IsAlive_02acfc` (C =
/// yes).
pub fn is_alive(m: &mut impl Memory) -> bool {
    let h = m.read_u32(T::SLUG + T::HANDLER);
    m.spend(20);
    for inactive in L::INACTIVE_HANDLERS {
        m.spend(16);
        if branch(m, h == inactive) {
            m.spend(20 + RTS);
            return false;
        }
    }
    m.spend(20 + RTS);
    true
}

/// Drops the Slug (if not already running) with the variant asked for by byte
/// `DROP_KIND` of the current task, at its position, and the task is removed.
/// With `always_finish` (variant B) it is removed even if the Slug was already
/// there. Original: `Slug_SpawnDrop_02ae50` / `Slug_SpawnDropB_02aea4`.
pub fn spawn_drop(m: &mut impl Machine, always_finish: bool) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    let alive = is_alive(m);
    if branch(m, alive) {
        m.spend(if always_finish { JMP_ABS } else { RTS });
        return if always_finish { tasks::finish(m) } else { Flow::Return };
    }
    let kind = m.read_u8(t + L::DROP_KIND);
    m.spend(40);
    if !branch(m, kind <= L::DROP_KIND_MAX) {
        m.spend(4);
    }
    let kind = kind.min(L::DROP_KIND_MAX);
    m.spend(104);
    m.write_u32(T::SLUG + T::HANDLER, L::DROP_VARIANTS[kind as usize]);
    anim::copy_sprite_pos(m, t, T::SLUG);
    let y = m.read_u16(t + L::Y);
    m.write_u16(T::SLUG + L::DROP_Y, y);
    tasks::finish(m)
}

/// Prepares the Slug's task: graphics, flags, timers, damage to zero, its box
/// task and the three-link chain. Original: `Slug_Init_02a0f8`.
pub fn init(m: &mut impl Memory, t: u32, gfx: u16) {
    m.spend(460);
    anim::alloc_entry(m, t, gfx);
    anim::alloc_entry(m, t, L::EXTRA_GFX);
    m.write_u16(t + L::TIMER_1C, L::TIMER_1C_INIT);
    add_timer(m, t);
    let v = m.read_u16(t + L::FIELD_16);
    m.write_u16(t + L::FIELD_14, v);
    set_bits(m, t + L::FLAGS_12, 1 << 4);
    set_bits(m, t + L::FLAGS_5B, 1 << 2);
    set_bits(m, t + L::FLAGS_6B, 1 << 0);
    for l in L::LEVELS {
        m.write_u8(t + l, 0xFF);
    }
    m.write_u8(t + L::BYTE_3A, 0);
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    mark_timer_max(m, t);
    m.write_u8(t + L::BYTE_8C, 0);
    m.write_u32(t + L::HANDLER_60, L::HANDLER_60_INIT);
    mask_players(m, t);
    m.write_u16(t + L::FIELD_66, L::FIELD_66_INIT);
    reset_damage(m, t);
    for w in L::CLEAR_WORDS {
        m.write_u16(t + w, 0);
    }
    for b in L::CLEAR_BYTES {
        m.write_u8(t + b, 0);
    }
    m.write_u8(t + L::BYTE_90, L::BYTE_90_INIT);
    let f = m.read_u8(t + L::FLAGS_13);
    m.write_u8(t + L::FLAGS_13, f & !(1 << 3));
    let shadow = tasks::spawn(m, L::SHADOW_TASK, t);
    anim::copy_sprite_pos(m, t, shadow);
    build_chain(m, t);
    m.write_u32(t + L::FIELD_98_LONG, L::FIELD_98_INIT);
}

fn set_bits(m: &mut impl Memory, a: u32, bits: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v | bits);
}

/// Adds `$74` to timer `+$1C`. Original: `Entity_AddTimer0_74_0138FE`.
pub fn add_timer(m: &mut impl Memory, t: u32) {
    m.spend(16 + crate::cycles::RTS);
    let v = m.read_u16(t + L::TIMER_1C).wrapping_add(L::TIMER_1C_ADD);
    m.write_u16(t + L::TIMER_1C, v);
}

/// Sets bit 2 of `+$12` and timer `+$30` to the maximum. Original:
/// `Entity_MarkFlag2TimerMax_05e98a`.
pub fn mark_timer_max(m: &mut impl Memory, t: u32) {
    m.spend(16 + 12 + crate::cycles::RTS);
    set_bits(m, t + L::FLAGS_12, 1 << 2);
    m.write_u16(t + L::TIMER_30, 0xFFFF);
}

/// Default player mask. Original: `PlayerSlot_MaskF0F0_08f6d2`.
pub fn mask_players(m: &mut impl Memory, t: u32) {
    m.spend(12 + crate::cycles::RTS);
    m.write_u16(t + L::PLAYER_MASK, L::PLAYER_MASK_INIT);
}

/// Damage to zero. Original: `Slug_ResetDamageIdx_02fada`.
pub fn reset_damage(m: &mut impl Memory, t: u32) {
    m.spend(12 + 12 + RTS);
    m.write_u8(t + L::DAMAGE_IDX, 0);
    m.write_u16(t + L::DAMAGE, 0);
}

/// Creates three child tasks at height `DROP_Y` and links them in a circle
/// (each one points at all three). Returns the first. Original:
/// `Entity_Build3ChainCircular_03060A`.
pub fn build_chain(m: &mut impl Memory, t: u32) -> u32 {
    build_chain_kind(m, t, 0)
}

/// Like [`build_chain`], for the rocket launcher vehicle: starts on wheels
/// (`ON_WHEELS`) and the wheels are of class 1. Original:
/// `Chain3_InitAlt_030696`.
pub fn build_chain_alt(m: &mut impl Memory, t: u32) -> u32 {
    let f = m.read_u8(t + L::FLAGS_5B);
    m.write_u8(t + L::FLAGS_5B, f | L::ON_WHEELS);
    build_chain_kind(m, t, 1)
}

fn build_chain_kind(m: &mut impl Memory, t: u32, kind: u8) -> u32 {
    // Variant 1 also sets `ON_WHEELS`, uses `move.b #1` and jumps.
    m.spend(if kind == 0 { 288 } else { 314 } + 208);
    for (routine, field) in L::CHAIN {
        let c = tasks::spawn(m, routine, t);
        anim::copy_sprite_pos(m, t, c);
        m.write_u32(t + field, c);
        let y = m.read_u16(t + L::DROP_Y);
        m.write_u16(c + L::Y, y);
        m.write_u8(c + L::CHAIN_KIND, kind);
    }
    // Links: +$70 → second, +$74 → third, +$78 → first.
    let links = [m.read_u32(t + 0x74), m.read_u32(t + 0x78), m.read_u32(t + 0x7C)];
    for c in [links[0], links[1], links[2]] {
        for (field, to) in L::CHAIN_LINKS.iter().zip(links) {
            m.write_u32(c + field, to);
        }
    }
    links[2]
}

/// Clears bits 1 and 2 of `+$13`. Original: `Entity_ClearFlags13Bits12`.
pub fn clear_flags13(m: &mut impl Memory, t: u32) {
    m.spend(16 + 16 + crate::cycles::RTS);
    let f = m.read_u8(t + L::FLAGS_13);
    m.write_u8(t + L::FLAGS_13, f & !0b110);
}

/// Entrance to the scene with variant `k` (0–4): prepares the Slug, its
/// companion task and the common ones, the script and the boxes, and goes on in
/// the falling loop. Original: `Slug_DropVariant0_02aef8` …
/// `Slug_DropVariant4_02af88`.
pub fn drop_in(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(98 + 280);
    init(m, t, L::DROP_GFX);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, a | L::ATTR_DROP);
    let c = tasks::spawn(m, L::DROP_COMPANIONS[k], t);
    anim::copy_sprite_pos(m, t, c);
    tasks::spawn(m, L::DROP_TASKS[0], t);
    let c = tasks::spawn(m, L::DROP_TASKS[1], t);
    anim::copy_sprite_pos(m, t, c);
    anim::start(m, t, L::DROP_ANIM);
    for w in L::DROP_CLEAR_WORDS {
        m.write_u16(t + w, 0);
    }
    for b in L::DROP_CLEAR_BYTES {
        m.write_u8(t + b, 0);
    }
    m.write_u32(t + L::HITBOX, L::DROP_HITBOX);
    clear_flags13(m, t);
    m.write_u32(t + T::HANDLER, L::DROP_FALL);
    Flow::Goto(L::DROP_FALL)
}

fn wheel(m: &mut impl Memory, t: u32, k: usize) -> u32 {
    m.read_u32(t + L::WHEELS[k])
}

fn set_bits8(m: &mut impl Memory, a: u32, bits: u8, on: bool) {
    let v = m.read_u8(a);
    m.write_u8(a, if on { v | bits } else { v & !bits });
}

/// Wheel (front or rear) that has hit a wall, and direction of the collision (1
/// in front, -1 behind). Original: `$030704` (Z = none).
pub fn wheel_against_wall(m: &mut impl Memory, t: u32) -> Option<(u32, i16)> {
    m.spend(60);
    for (k, dir) in [(0, 1), (1, -1)] {
        let w = wheel(m, t, k);
        let hit = m.read_u8(w + L::WHEEL_STATE) & L::WHEEL_HIT_WALL != 0;
        if branch(m, hit) {
            m.spend(6 + RTS);
            return Some((w, dir));
        }
        m.spend(if k == 0 { 28 } else { 4 + 4 + RTS });
    }
    None
}

/// Blocks movement in X in direction `dir` during this frame. Original:
/// `$0281B0`.
pub fn latch_x(m: &mut impl Memory, dir: u16) {
    m.spend(12 + 4 + RTS);
    m.write_u16(M::LATCH[0], dir);
}

/// Movement with collision using the base Y (`+$82`) instead of the sprite's.
/// Returns whether it has touched ground (and then stops the fall). Original:
/// `$027A18` (with `$027444`).
pub fn move_on_base(m: &mut impl Memory, t: u32, row: u16) -> bool {
    use crate::layout::collision as C;
    let x = m.read_u16(t + C::X);
    let y = m.read_u16(t + M::BASE_Y);
    m.write_u16(C::WORK_POS[0], x);
    m.write_u16(C::WORK_POS[1], y);
    for (w, f) in C::WORK_SUB.into_iter().zip([C::SUB_X, C::SUB_Y]) {
        let v = m.read_u8(t + f);
        m.write_u8(w, v);
    }
    m.spend(100);
    let landed = move_and_stop(m, t, row);
    m.spend(if landed { BN + 156 } else { BT + 132 });
    let (x, y) = (m.read_u16(C::WORK_POS[0]), m.read_u16(C::WORK_POS[1]));
    m.write_u16(t + C::X, x);
    m.write_u16(t + M::BASE_Y, y & M::BASE_Y_MASK);
    for (w, f) in C::WORK_SUB.into_iter().zip([C::SUB_X, C::SUB_Y]) {
        let v = m.read_u8(w);
        m.write_u8(t + f, v);
    }
    if landed {
        m.write_u16(t + C::ACC_Y, 0);
        m.write_u16(t + C::VEL_Y, 0);
    }
    landed
}

/// [`motion::move_and_collide`] and, if it lands, stops the fall. Original:
/// `$027444`.
pub fn move_and_stop(m: &mut impl Memory, t: u32, row: u16) -> bool {
    use crate::layout::collision as C;
    m.spend(crate::cycles::JSR);
    let landed = motion::move_and_collide(m, t, row);
    m.spend(if landed { crate::cycles::BRANCH_NOT_TAKEN + 12 + 12 } else { crate::cycles::BRANCH_TAKEN } + 20 + crate::cycles::RTS);
    if landed {
        m.write_u16(t + C::ACC_Y, 0);
        m.write_u16(t + C::VEL_Y, 0);
    }
    landed
}

/// `jsr $028992`, which only clears C: `andi #$EE,ccr` and `rts`.
pub(super) const CLEAR_CARRY: u32 = 20 + RTS;

/// Blocks movement if some wheel has hit a wall (`jsr $030704`, `beq`,
/// `jsr $0281B0`).
pub(super) fn block_walls(m: &mut impl Memory, t: u32) {
    m.spend(JSR);
    let hit = wheel_against_wall(m, t);
    branch(m, hit.is_none());
    if let Some((_, dir)) = hit {
        m.spend(JSR);
        latch_x(m, dir as u16);
    }
}

/// One frame's physics in the air: stop against walls, movement with the base Y
/// and ground contact. Returns whether it is on ground (and updates the "in the
/// air" bit). `row` = row the original leaves in `d4`. Original:
/// `Slug_PhysicsAir_02a878`.
pub fn physics_air(m: &mut impl Machine, t: u32, row: u16) -> bool {
    m.spend(JSR + CLEAR_CARRY);
    block_walls(m, t);
    m.spend(JSR);
    let mut landed = move_on_base(m, t, row);
    if !branch(m, landed) {
        let vy = m.read_u16(t + L::VEL_Y) as i16;
        m.spend(12);
        if !branch(m, vy >= 0) {
            m.spend(JSR);
            landed = !ground_contact(m, t).in_air;
            branch(m, landed);
        }
    }
    m.spend(16 + 20 + RTS);
    set_bits8(m, t + L::FLAGS_8D, L::AIRBORNE, !landed);
    landed
}

/// Result of [`ground_contact`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Contact {
    pub in_air: bool,
    /// What the original leaves in `d1`: wheels on ground (3 if the chassis
    /// itself is).
    pub wheels: i8,
}

/// Is the Slug on ground? First under the chassis (at the base Y); otherwise,
/// it counts as on ground if at least two wheels are, and then the base Y
/// becomes the sprite's. The wheels keep the on-screen Y. Original:
/// `Slug_GroundContact_02a8c0` (C = in the air).
pub fn ground_contact(m: &mut impl Machine, t: u32) -> Contact {
    let r = m.regs();
    let frac = (r.d[3] as u16, r.d[4] as u16);
    let plain = m.read_u8(t + L::FLAGS_6B) & L::PLAIN_FLOOR != 0;
    m.spend(16);
    if !branch(m, !plain) {
        m.spend(JMP_ABS);
        let f = collision::probe_floor(m, t, frac);
        let x = m.read_u16(t + L::X);
        return Contact { in_air: f.in_air, wheels: x as u8 as i8 };
    }
    let f5b = m.read_u8(t + L::FLAGS_5B);
    m.write_u8(t + L::FLAGS_5B, f5b & !L::ON_WHEELS);
    let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + M::BASE_Y));
    m.spend(56);
    let air = collision::probe_at(m, t, x, y, frac).in_air;
    let contact = if !branch(m, air) {
        m.spend(62);
        Contact { in_air: false, wheels: 3 }
    } else {
        m.spend(96);
        let mut n = 0u8;
        for k in [2, 0, 1] {
            let w = wheel(m, t, k);
            n = n.wrapping_add(m.read_u8(w + L::WHEEL_ON_GROUND));
        }
        let in_air = (n as i8) < L::WHEELS_TO_LAND as i8;
        if branch(m, !in_air) {
            m.spend(16 + 20);
            let f5b = m.read_u8(t + L::FLAGS_5B);
            m.write_u8(t + L::FLAGS_5B, f5b | L::ON_WHEELS);
            let y = m.read_u16(t + L::Y);
            m.write_u16(t + M::BASE_Y, y);
        }
        Contact { in_air, wheels: n as i8 }
    };
    m.spend(84);
    for k in 0..3 {
        let w = wheel(m, t, k);
        let y = m.read_u16(w + L::WHEEL_Y);
        m.write_u16(w + L::WHEEL_Y, y & L::WHEEL_Y_MASK);
    }
    contact
}

/// Slope between the front and rear wheels: (dx, dx·dy, dy capped at
/// ±`MAX_SLOPE`), like the original's `d0`, `d1` and `d2`. Original:
/// `Slug_TerrainSlope_02a958`.
pub fn terrain_slope(m: &mut impl Memory, t: u32) -> (u16, u32, u16) {
    let (a, b) = (wheel(m, t, 0), wheel(m, t, 1));
    let dx = m.read_u16(a + L::WHEEL_X).wrapping_sub(m.read_u16(b + L::WHEEL_X));
    let dy = m.read_u16(a + L::WHEEL_GROUND).wrapping_sub(m.read_u16(b + L::WHEEL_GROUND));
    m.spend(92);
    let n = if branch(m, dy != 0) { 70 } else { 4 + BRA };
    m.spend(n);
    let prod = if dy == 0 { 0 } else { (i32::from(dy as i16) * i32::from(dx as i16)) as u32 };
    m.spend(8);
    if !branch(m, (dy as i16) >= -L::MAX_SLOPE) {
        m.spend(4 + BRA);
    } else {
        m.spend(8);
        if !branch(m, (dy as i16) <= L::MAX_SLOPE) {
            m.spend(4);
        }
    }
    m.spend(RTS);
    let dy = (dy as i16).clamp(-L::MAX_SLOPE, L::MAX_SLOPE) as u16;
    (dx, prod, dy)
}

/// Animation index by slope (0 flat, 1/2 gentle up or down, 3/4 steep).
/// Original: `Slug_SlopeToAnimIdx_02a9a0`.
pub fn slope_anim_idx(m: &mut impl Memory, t: u32) -> u16 {
    m.spend(BRA + JSR);
    let p = terrain_slope(m, t).1 as u16 as i16;
    m.spend(4);
    let tests = [
        (p >= L::STEEP_SLOPE, 3),
        (p <= -L::STEEP_SLOPE, 4),
        (p >= L::GENTLE_SLOPE, 1),
        (p <= -L::GENTLE_SLOPE, 2),
    ];
    for (hit, idx) in tests {
        m.spend(8);
        if branch(m, hit) {
            m.spend(4 + BRA + RTS);
            return idx;
        }
    }
    m.spend(RTS);
    0
}

/// Animation and chassis of a frame: driver, damage sprite, index by slope,
/// counter and the chassis Y between both wheels. Original:
/// `Slug_UpdateAnimAndChassis_02aa24`.
pub fn update_anim(m: &mut impl Memory, t: u32) {
    m.spend(JSR);
    clear_flags13(m, t);
    let pilot = m.read_u8(t + L::PILOT);
    m.spend(16);
    let mut keep = branch(m, pilot == 0);
    if !keep {
        m.spend(16);
        keep = !branch(m, pilot != 1);
    }
    if keep {
        m.spend(20);
        m.write_u8(t + L::LAST_PILOT, pilot);
    }
    m.write_u8(t + L::TURN_TIMER, 0);
    // `jsr $02A4A2`, which clears `+$84`, and the `btst`.
    m.spend(JSR + 12 + RTS + 16);
    let hidden = m.read_u8(t + L::FLAGS_13) & L::NO_DAMAGE_SPRITE != 0;
    if !branch(m, hidden) {
        m.spend(JSR);
        damage_anim(m, t);
    }
    m.spend(132);
    let idx = slope_anim_idx(m, t);
    m.write_u16(t + L::ANIM_IDX, idx);
    let p = m.read_u8(t + L::PULSE);
    m.write_u8(t + L::PULSE, p.saturating_sub(1));
    let y = chassis_y(m, t);
    m.write_u16(t + L::Y, y);
}

/// Chassis Y: that of the ground at the lowest wheel plus half the rise of the
/// line between both wheels (in 1/32).
fn chassis_y(m: &mut impl Memory, t: u32) -> u16 {
    let (a, b) = (wheel(m, t, 0), wheel(m, t, 1));
    let (ga, gb) = (m.read_u16(a + L::WHEEL_GROUND), m.read_u16(b + L::WHEEL_GROUND));
    let d = ga.wrapping_sub(gb) as i16;
    if !branch(m, d >= 0) {
        m.spend(12 + 4);
    }
    m.spend(40);
    let (base, neg) = if d < 0 { (ga, true) } else { (gb, false) };
    let num = d.wrapping_shl(5);
    let dx = m.read_u16(a + L::WHEEL_X).wrapping_sub(m.read_u16(b + L::WHEEL_X)) as i16;
    let mut q = if branch(m, dx == 0) {
        m.spend(4);
        0
    } else {
        m.spend(172);
        // `divs.w`: if the quotient does not fit in 16 bits nothing changes.
        let q = i32::from(num) / i32::from(dx);
        if (-0x8000..=0x7FFF).contains(&q) { q as i16 } else { num }
    };
    m.spend(48);
    q >>= 1;
    if neg {
        q = q.wrapping_neg();
    }
    (q as u16).wrapping_add(base)
}

/// Like [`update_anim`] but without changing the animation index. Original:
/// `Slug_UpdateAnimKeepIdx_02aa0e`.
pub fn update_anim_keep_idx(m: &mut impl Memory, t: u32) {
    m.spend(96);
    let idx = m.read_u16(t + L::ANIM_IDX);
    update_anim(m, t);
    m.write_u16(t + L::ANIM_IDX, idx);
}

/// Script of the damage sprite (only with health at 1 or less): 4-byte commands
/// — 0 = set the damage bit and wait, 1 = copy a field to `+$14`, 2 = jump, 3 =
/// end. Returns whether it has reached the end. Original:
/// `Slug_UpdateDamageSprite_02fae4`.
pub fn damage_anim(m: &mut impl Memory, t: u32) -> bool {
    let hp = m.read_u16(t + L::FIELD_66);
    m.spend(16);
    if branch(m, hp > L::DAMAGE_HP) {
        m.spend(20 + RTS);
        return false;
    }
    m.spend(DAMAGE_ENTRY);
    damage_script(m, t, L::DAMAGE_SCRIPT)
}

/// `lea` of the table and `bra` of the entries of [`damage_script`].
pub(super) const DAMAGE_ENTRY: u32 = 16 + BRA;

/// One step of damage script `script` (without checking health). Original:
/// `Slug_UpdateDamageSprite_02fae4+$28` (`$02FB0C`), reached from `$02FAFC` and
/// `$02FB04` with another table.
pub fn damage_script(m: &mut impl Memory, t: u32, script: u32) -> bool {
    loop {
        let at = script.wrapping_add(m.read_u16(t + L::DAMAGE) as i16 as u32);
        let skip = u16::from(m.read_u8(at + 1));
        m.spend(42 + BT + 60);
        match m.read_u8(at) {
            0 => {
                let f = m.read_u8(t + L::FLAGS_12) & !L::DAMAGE_BIT;
                let bits = m.read_u8(at + 3);
                m.write_u8(t + L::FLAGS_12, f | bits);
                let n = m.read_u8(t + L::DAMAGE_IDX).wrapping_add(1);
                m.write_u8(t + L::DAMAGE_IDX, n);
                m.spend(80);
                let more = (n as i8) < (m.read_u8(at + 2) as i8);
                if !branch(m, more) {
                    m.spend(38);
                    m.write_u8(t + L::DAMAGE_IDX, 0);
                    let i = m.read_u16(t + L::DAMAGE);
                    m.write_u16(t + L::DAMAGE, i.wrapping_add(skip));
                }
                m.spend(20 + RTS);
                return false;
            }
            1 => {
                m.spend(72);
                let field = m.read_u16(at + 2) as i16 as u32;
                let v = m.read_u16(t.wrapping_add(field));
                m.write_u16(t + L::FIELD_14, v);
                let i = m.read_u16(t + L::DAMAGE);
                m.write_u16(t + L::DAMAGE, i.wrapping_add(skip));
            }
            2 => {
                m.spend(36);
                let to = m.read_u16(at + 2);
                m.write_u16(t + L::DAMAGE, to);
            }
            _ => {
                m.spend(20 + RTS);
                return true;
            }
        }
    }
}

/// Records in `+$12` whether left or right is being pressed. Original:
/// `Slug_UpdateAirFlag_02a478`.
pub fn update_steering(m: &mut impl Memory, t: u32) {
    m.spend(JSR);
    let on = input::pressed(m, Entity::from_raw(t), Buttons::LEFT_OR_RIGHT, Edge::Held);
    // Otherwise, `bclr`, `jsr $02ABCC` (which always says no) and `bcc`.
    m.spend(if on { BN + 16 + BRA } else { BT + 32 + CLEAR_CARRY + BT } + RTS);
    set_bits8(m, t + L::FLAGS_12, L::STEERING, on);
}

/// If condition `cond` (from an already counted call) holds, changes routine:
/// the skipping `bcc` and `lea`+`move.l a1,(a6)`.
pub(super) fn go_if(m: &mut impl Memory, t: u32, cond: bool, handler: u32) {
    if !branch(m, !cond) {
        m.spend(16 + 12);
        m.write_u32(t + T::HANDLER, handler);
    }
}

/// `jsr` to `$000772` with routine `idx` of `table`: besides the `jsr` that
/// gives the index, `lea`, `movea.l #-1,a1` and `jsr`.
pub(super) fn go_table(m: &mut impl Memory, t: u32, table: u32, idx: u16) {
    m.spend(16 + 4 + JSR);
    tasks::goto_by_table(m, t, table, idx, None);
}

/// Sets the tilted sprite for slope `angle` (which it stores) from script table
/// `scripts`; returns the tilt (0–`ANGLE_MAX`). Counts from `move.w d2,d0` to
/// the script.
pub(super) fn tilt_script(m: &mut impl Memory, t: u32, angle: u16, scripts: u32) -> u16 {
    let k = L::ANGLE_CENTER.wrapping_sub((angle as i16) >> 1) as u16;
    if !branch(m, k <= L::ANGLE_MAX) {
        m.spend(4);
    }
    let k = k.min(L::ANGLE_MAX);
    m.spend(74);
    let sprite = angle_sprite(m, k);
    let script = m.read_u32(scripts.wrapping_add((sprite << 2) as i16 as u32));
    start_script(m, t, script);
    k
}

/// With setting `LAYOUT_BOOST`, the requested speed `v` gets half as much added
/// downhill (`cmpi` counted by the caller).
pub(super) fn boost(m: &mut impl Memory, t: u32, v: u16) -> u16 {
    use crate::layout::slug_idle as I;
    let layout = m.read_u8(I::CONTROL_LAYOUT);
    if branch(m, layout != I::LAYOUT_BOOST) {
        return v;
    }
    m.spend(40);
    let d = terrain_slope(m, t).2.wrapping_sub(m.read_u16(t + L::ANGLE));
    if branch(m, (d ^ v) & 0x8000 != 0) {
        return v;
    }
    m.spend(16);
    v.wrapping_add(((v as i16) >> 1) as u16)
}

/// The damage tick decides the hit state (table `table`).
pub(super) fn damage_table(m: &mut impl Memory, t: u32, table: u32) {
    m.spend(JSR);
    let side = super::slug_hunker::damage_check(m, t).unwrap_or(0);
    go_table(m, t, table, side);
}

/// End of the states: [`damage_table`] and `rts`.
pub(super) fn damage_tail(m: &mut impl Memory, t: u32) {
    damage_table(m, t, crate::layout::slug_idle::HIT_HANDLERS);
    m.spend(RTS);
}

/// End of the states removed out of view: with `margins` counts `movea`, `lea`,
/// `jsr`, the `bcc` and `jmp $02DCBC` or `rts`.
pub(super) fn view_tail(m: &mut impl Memory, t: u32, margins: u32) -> Flow {
    m.spend(4 + 20 + JSR);
    let gone = super::items::out_of_view_seen(m, t, Some(margins));
    if !branch(m, !gone) {
        m.spend(JMP_ABS);
        return Flow::Goto(crate::layout::slug_idle::DEATH_FINISH);
    }
    m.spend(RTS);
    Flow::Return
}

/// Like [`view_tail`], with the margins by `VIEW_FLAG`.
pub(super) fn view_tail_flagged(m: &mut impl Memory, t: u32) -> Flow {
    use crate::layout::slug_idle as I;
    let flagged = m.read_u8(I::VIEW_FLAG) != 0;
    m.spend(20);
    if branch(m, !flagged) {
        return view_tail(m, t, I::MARGINS);
    }
    let f = view_tail(m, t, I::MARGINS_FLAGGED);
    if f == Flow::Return {
        m.spend(BRA);
    }
    f
}

/// Starts `script` if it is not `NO_SCRIPT` (`beq` and `jsr`).
pub(super) fn start_script(m: &mut impl Memory, t: u32, script: u32) {
    if !branch(m, script == L::NO_SCRIPT) {
        m.spend(JSR);
        anim::start(m, t, script);
    }
}

fn air_attr(m: &mut impl Memory, t: u32) {
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::AIR_ATTR_KEEP) | L::AIR_ATTR);
}

/// Row left in `d4` by the slope measurement (ground of the rear wheel), with
/// which the physics is called.
fn rear_ground(m: &mut impl Memory, t: u32) -> u16 {
    let b = wheel(m, t, 1);
    let y = m.read_u16(b + L::WHEEL_GROUND);
    m.note_d3_d4(None, Some((u32::from(y), 0xFFFF)));
    y
}

/// Fall from above: invulnerable, fixed speed, animation and hits; on going
/// below `DESCEND_Y` or touching ground starts the descent. Original:
/// `Slug_DropVariant4_02af88__L02b004`.
pub fn fall_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(168);
    m.write_u8(t + L::INVULNERABLE, L::DROP_INVULNERABLE);
    update_anim_keep_idx(m, t);
    m.write_u16(t + L::VEL_Y, L::DROP_VEL_Y);
    let row = rear_ground(m, t);
    physics_air(m, t, row);
    update_steering(m, t);
    air_attr(m, t);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let low = (m.read_u16(t + L::Y) as i16) <= L::DESCEND_Y;
    go_if(m, t, low, L::DROP_DESCEND);
    m.spend(JSR);
    let air = ground_contact(m, t).in_air;
    m.spend(RTS);
    if !branch(m, air) {
        m.spend(16 + 12);
        // With ground: the descent starts on the next frame.
        m.write_u32(t + T::HANDLER, L::DROP_DESCEND);
    }
    Flow::Return
}

/// Starts the descent to the ground. Original: `Slug_DropDescend_02b05e`.
pub fn descend(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    anim::start(m, t, L::DROP_ANIM);
    let base = m.read_u16(t + M::BASE_Y).wrapping_add(L::DESCEND_STEP);
    m.write_u16(t + M::BASE_Y, base);
    let y = m.read_u16(t + L::Y);
    if !branch(m, (y as i16) <= (base as i16)) {
        m.spend(12);
        m.write_u16(t + M::BASE_Y, y);
    }
    m.spend(JSR + 12);
    let angle = terrain_slope(m, t).2;
    let old = m.read_u16(t + L::ANGLE);
    if !branch(m, angle == old) {
        m.spend(12);
    }
    m.spend(56);
    m.write_u16(t + L::ANGLE, angle);
    update_steering(m, t);
    m.write_u16(t + L::VEL_Y, L::DROP_VEL_Y);
    m.write_u32(t + T::HANDLER, L::DESCEND_RUN);
    descend_run(m)
}

/// Descent: until on ground (and going to the stopped state) tilts the sprite
/// with the slope and, if any wheels are on ground, stops the forward movement.
/// Original: `Slug_DropDescend_02b05e__L02b09e`.
pub fn descend_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    m.write_u8(t + L::INVULNERABLE, L::DESCEND_INVULNERABLE);
    set_bits8(m, t + L::FLAGS_8D, L::AIRBORNE, true);
    update_anim_keep_idx(m, t);
    let vy = clamp(m, t + L::VEL_Y, L::MAX_FALL);
    m.write_u16(t + L::VEL_Y, vy);
    let row = rear_ground(m, t);
    let landed = physics_air(m, t, row);
    go_if(m, t, landed, L::IDLE_ENTER);
    m.spend(108);
    update_steering(m, t);
    air_attr(m, t);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let vy = m.read_u16(t + L::VEL_Y) as i16;
    if branch(m, vy > 0) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(JSR + 8);
    let wheels = ground_contact(m, t).wheels;
    if !branch(m, wheels <= 0) {
        m.spend(24);
        m.write_u16(t + L::VEL_X, 0);
        m.write_u16(t + L::ACC_X, 0);
    }
    tilt(m, t);
    m.spend(RTS);
    Flow::Return
}

/// If the slope has changed, sets the matching tilted sprite.
fn tilt(m: &mut impl Memory, t: u32) {
    m.spend(JSR + 12);
    let angle = terrain_slope(m, t).2;
    let old = m.read_u16(t + L::ANGLE);
    if branch(m, angle == old) {
        return;
    }
    m.spend(44);
    m.write_u16(t + L::ANGLE, angle);
    tilt_script(m, t, angle, L::ANGLE_SCRIPTS);
    m.spend(32);
    m.write_u8(t + L::BYTE_20, L::BYTE_20_TILT);
}

/// Speed at `at` limited to ±`max` (`jsr $0267F4`, the `jsr` counted by the
/// caller).
pub(super) fn clamp(m: &mut impl Memory, at: u32, max: u16) -> u16 {
    let v = m.read_u16(at);
    m.spend(BRA);
    collision::spend_clamp(m, v, max);
    collision::clamp_velocity(v, max).0
}

/// Sprite index for tilt `k` (0–`ANGLE_MAX`). Original:
/// `Slug_AngleToSpriteIdx_0295a6`.
pub fn angle_sprite(m: &mut impl Memory, k: u16) -> u16 {
    m.spend(54);
    m.read_u8(L::ANGLE_SPRITES.wrapping_add(u32::from(k))) as i8 as i16 as u16
}

/// Task `t` is placed where its owner is (attributes and position) and marked
/// as just placed. Original: `$05E4B2` (with `$05E4CA`).
pub fn follow_owner(m: &mut impl Memory, t: u32) -> (u16, u16, u16) {
    let f = m.read_u8(t + T::FLAGS2);
    m.write_u8(t + T::FLAGS2, f | T::FLAGS2_FRESH);
    m.spend(16 + crate::cycles::JSR);
    let p = owner_pos(m, t);
    m.spend(12 + 12 + 12 + crate::cycles::RTS);
    m.write_u16(t + L::ATTR, p.0);
    m.write_u16(t + L::X, p.1);
    m.write_u16(t + L::Y, p.2);
    p
}

/// Attributes and position of `t`'s owner. Original: `$05E4CA`.
pub fn owner_pos(m: &mut impl Memory, t: u32) -> (u16, u16, u16) {
    m.spend(16 + 12 + 12 + 12 + crate::cycles::RTS);
    let o = m.read_u32(t + T::OWNER);
    (m.read_u16(o + L::ATTR), m.read_u16(o + L::X), m.read_u16(o + L::Y))
}

/// Setup of the tracks: their four sprites and on to the loop. Original:
/// `Slug_WheelAnim_02fb92__L02fb9a`.
pub fn track_start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    m.write_u16(t + L::TRACK_FRAME, 0);
    for g in L::TRACK_GFX {
        anim::alloc_entry(m, t, g);
    }
    m.write_u32(t + T::HANDLER, L::TRACK_RUN);
    track_run(m)
}

/// Tracks: while the Slug is damaged (low health) and the damage script asks
/// for it, advance one frame and follow the chassis; if the Slug no longer has
/// a damage sprite they go to the simple loop. When the Slug is destroyed, they
/// are removed. Original: `$02FBCC`.
pub fn track_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let o = m.read_u32(t + T::OWNER);
    let hit = m.read_u8(o + L::FLAGS_13) & L::NO_DAMAGE_SPRITE != 0;
    m.spend(16 + 16);
    if !branch(m, !hit) {
        m.write_u32(t + T::HANDLER, L::TRACK_RUN_PLAIN);
        m.write_u16(t + L::TRACK_FRAME, 0);
        m.spend(16 + 12 + 12 + BRA);
        track_step(m, t);
    } else {
        let hp = m.read_u16(o + L::FIELD_66);
        m.spend(16);
        if branch(m, hp > L::TRACK_MAX_HP) {
            m.spend(JMP_ABS);
        } else {
            m.spend(BRA);
            track_step(m, t);
        }
    }
    track_end(m, t)
}

/// Tracks with the Slug without a damage sprite. Original: `$02FC6A`.
pub fn track_run_plain(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + BRA);
    track_step(m, t);
    track_end(m, t)
}

fn track_step(m: &mut impl Machine, t: u32) {
    let o = m.read_u32(t + T::OWNER);
    let damaged = m.read_u8(o + L::FLAGS_12) & L::DAMAGE_BIT != 0;
    m.spend(16);
    if branch(m, !damaged) {
        return;
    }
    let f = m.read_u16(t + L::TRACK_FRAME).wrapping_add(2) & L::TRACK_FRAME_MASK;
    m.write_u16(t + L::TRACK_FRAME, f);
    let v = m.read_u16(t + L::TRACK_FIELDS[usize::from(f / 2)]);
    m.write_u16(t + L::FIELD_14, v);
    let last = m.read_u16(o + L::LAST_SPRITE);
    m.spend(12 + 16 + 4 + 4 + 12 + 16 + 14 + 22 + 16);
    let cursor = if branch(m, last != L::NO_SPRITE) {
        m.spend(16);
        m.read_u32(o + L::LAST_SPRITE)
    } else {
        m.spend(16 + BRA);
        m.read_u32(o + L::SCRIPT_CURSOR)
    };
    m.write_u32(t + L::SCRIPT_CURSOR, cursor);
    m.write_u32(t + L::LAST_SPRITE, cursor);
    m.spend(16 + 16 + JSR);
    follow_owner(m, t);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, a.wrapping_sub(L::TRACK_DEPTH));
    m.spend(16 + JSR);
    anim::step(m, t);
}

fn track_end(m: &mut impl Machine, t: u32) -> Flow {
    let o = m.read_u32(t + T::OWNER);
    let handler = m.read_u32(o + T::HANDLER);
    m.spend(16 + 16);
    if !branch(m, handler != L::DESTROYED) {
        m.spend(JMP_ABS);
        return tasks::finish(m);
    }
    m.spend(RTS);
    Flow::Return
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestRam;

    #[test]
    fn alive_unless_inactive_handler() {
        let mut m = TestRam::default();
        for h in L::INACTIVE_HANDLERS {
            m.write_u32(T::SLUG + T::HANDLER, h);
            assert!(!is_alive(&mut m));
        }
        m.write_u32(T::SLUG + T::HANDLER, L::DROP_VARIANTS[0]);
        assert!(is_alive(&mut m));
    }
}

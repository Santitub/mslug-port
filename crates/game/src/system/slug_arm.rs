//! Arm of the player riding the Slug: a child task that draws the player
//! leaning out of the hatch while the Slug crouches. Follows the Slug with an
//! offset by its tilt and ends with its script.
//!
//! Original: `SlugCannon_ArmOverlay_03d944`, `$03DA2A`, `$03DA4C`
//! (`asm/player/fire_shells_03c62a.s`), `Slug_IsRiddenByPlayer_02ac0e`,
//! `Slug_TestField100609_02ac4c` and `$02FF8E` (`asm/slug/helpers_0295a6.s`,
//! `asm/slug/states_02ae3e.s`).

use super::{anim, platforms, slug, sound, tasks};
use crate::cycles::{branch, BRA, JMP_ABS, JSR, RTS};
use crate::layout::{slug_arm as L, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

/// Is `soldier` one of the two players, driving the Slug, and can it be ridden?
/// If so, task `t` copies its driver. Original: `Slug_IsRiddenByPlayer_02ac0e`
/// (a0 = soldier).
pub fn ridden_by_soldier(m: &mut impl Memory, t: u32, soldier: u32) -> bool {
    for (p, &e) in L::PLAYERS.iter().enumerate() {
        m.spend(6);
        if !branch(m, soldier != e) {
            m.spend(4 + BRA);
            return ridden_by(m, t, p);
        }
    }
    m.spend(BRA + 20 + RTS);
    false
}

/// Like [`ridden_by_soldier`], with player `p` (0 or 1) already chosen.
/// Original: `Slug_IsRiddenByPlayer_02ac0e` (from `$02AC32`).
pub fn ridden_by(m: &mut impl Memory, t: u32, p: usize) -> bool {
    m.spend(20 + 12);
    let other = m.read_u8(L::SLUG + L::CONTROLLER) != p as u8 + 1;
    if branch(m, other) {
        m.spend(20 + RTS);
        return false;
    }
    m.spend(JSR + RTS);
    take_pilot(m, t, L::PLAYERS[p])
}

/// Is player `p` in the Slug? Only the answer of [`ridden_by`]: neither copies
/// the driver nor counts cycles.
pub fn is_ridden_by(m: &mut impl Memory, p: usize) -> bool {
    m.read_u8(L::SLUG + L::CONTROLLER) == p as u8 + 1 && m.read_u8(L::RIDE_ENABLED) != 0
}

/// If it can be ridden, `t` copies `player`'s driver. Original:
/// `Slug_TestField100609_02ac4c` (C = yes).
pub fn take_pilot(m: &mut impl Memory, t: u32, player: u32) -> bool {
    m.spend(16);
    let enabled = m.read_u8(L::RIDE_ENABLED) != 0;
    if !branch(m, enabled) {
        m.spend(20 + RTS);
        return false;
    }
    m.spend(12 + 12 + 20 + RTS);
    let pilot = m.read_u8(player + L::PILOT);
    m.write_u8(t + L::PILOT, pilot);
    true
}

/// Tilt of the Slug converted to index 0..=`$40`. Original: `$02FF8E`.
pub fn slope_index(m: &mut impl Memory) -> u16 {
    let s = m.read_u16(L::SLUG + L::SLOPE) as i16;
    let d = 0x20i16.wrapping_sub(s >> 1) as u16;
    m.spend(64 + RTS);
    if !branch(m, d <= 0x40) {
        m.spend(4);
    }
    d.min(0x40)
}

/// Entry: by which player drives the Slug, their graphics, their character's
/// script and the offset; if nobody does, it ends. Original:
/// `SlugCannon_ArmOverlay_03d944`.
pub fn enter(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let mut rider = None;
    for p in 0..2 {
        m.spend(36);
        let on = ridden_by_soldier(m, t, L::PLAYERS[p]);
        if !branch(m, !on) {
            rider = Some(p);
            break;
        }
    }
    let Some(p) = rider else {
        m.spend(2 * JMP_ABS);
        return tasks::finish(m);
    };
    m.spend(134 + 22);
    if !branch(m, p == 0) {
        m.spend(4);
    }
    m.spend(70 + 122);
    for g in L::GFX[p] {
        anim::alloc_entry(m, t, g);
    }
    // Look of the soldier: their own or that of the online room's "same
    // character" cheat (`tweaks::look_of`).
    let look = crate::tweaks::look_of(p);
    m.write_u16(t + L::TIMER_1C, L::TIMER_1C_INIT[look]);
    slug::add_timer(m, t);
    let f = m.read_u8(t + L::FLAGS_12);
    m.write_u8(t + L::FLAGS_12, if look == 1 { f | L::PLAYER2 } else { f & !L::PLAYER2 });
    let k = u32::from(m.read_u8(L::PLAYERS[p] + L::CHARACTER)) + look as u32 * L::SCRIPTS_PER_PLAYER;
    let script = m.read_u32(L::SCRIPTS + k * 4);
    anim::start(m, t, script);
    let i = u32::from(slope_index(m)) * 4;
    let (dx, dy) = (m.read_u16(L::OFFSETS + i), m.read_u16(L::OFFSETS + i + 2));
    m.write_u16(t + L::OFFSET_X, dx);
    m.write_u16(t + L::OFFSET_Y, dy);
    m.write_u32(t + T::HANDLER, L::RUN);
    run(m)
}

/// Loop: moves with the scene, sticks to the Slug and animates; when the script
/// ends it sounds, and ends on the next frame. Original: `$03DA4C`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(180 + RTS);
    platforms::move_with_scene(m, t);
    let x = m.read_u16(L::SLUG + L::X).wrapping_add(m.read_u16(t + L::OFFSET_X));
    let y = m.read_u16(L::SLUG + L::Y).wrapping_add(m.read_u16(t + L::OFFSET_Y));
    let attr = m.read_u16(L::SLUG + L::ATTR);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    m.write_u16(t + L::ATTR, (attr & L::ATTR_KEEP) | L::ATTR_SET);
    let done = anim::step(m, t);
    if !branch(m, !done) {
        m.spend(48);
        m.write_u32(t + T::HANDLER, L::DONE);
        sound::play(m, L::DONE_SOUND);
    }
    Flow::Return
}

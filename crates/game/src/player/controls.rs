//! Player controls: aiming direction, jump and limits of shots/grenades on
//! screen.
//!
//! Based on `asm/player/core_032aa8.s` (input and action selection) in the
//! decompilation.

use crate::cycles::{branch, BRA, JMP_ABS, JSR, RTS};
use crate::entity::{Entity, PlayerId};
use crate::input::{self, Buttons, Edge};
use crate::layout::rom::MAX_LIVE_SHOTS;
use crate::mem::Memory;

/// Aiming direction (value of `AIM_DIR`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Aim {
    Forward = 1,
    Down = 2,
    Up = 4,
    /// Down while airborne (shoots/throws at the ground).
    DownAir = 8,
}

/// Is "forward" held (according to the facing)? Original:
/// `Input_ForwardByFacing`.
pub fn forward_held(m: &mut impl Memory, e: Entity) -> bool {
    let left = e.facing_left(m);
    m.spend(16);
    let b = if branch(m, left) { Buttons::LEFT } else { Buttons::RIGHT };
    m.spend(2 * JMP_ABS);
    input::pressed(m, e, b, Edge::Held)
}

/// Original: `Input_BackwardByFacing`.
pub fn backward_held(m: &mut impl Memory, e: Entity) -> bool {
    let left = e.facing_left(m);
    m.spend(16);
    let b = if branch(m, left) { Buttons::RIGHT } else { Buttons::LEFT };
    m.spend(2 * JMP_ABS);
    input::pressed(m, e, b, Edge::Held)
}

/// Original: `Input_DownPressed`.
pub fn down_held(m: &mut impl Memory, e: Entity) -> bool {
    m.spend(JSR + JMP_ABS);
    let on = input::pressed(m, e, Buttons::DOWN, Edge::Held);
    branch(m, !on);
    m.spend(20 + RTS);
    on
}

/// Stores this frame's aim and returns the history `(previous << 4) | current`.
fn push_aim(m: &mut impl Memory, e: Entity, prev: u8, aim: Aim) -> u8 {
    m.spend(20 + 14 + 12 + 12 + RTS);
    e.set_aim_dir(m, aim as u8);
    let hist = (prev << 4) | aim as u8;
    e.set_aim_history(m, hist);
    hist
}

/// Aim while airborne: up wins over down; otherwise forward. Original:
/// `Player_ReadDirNibble`.
pub fn read_aim_airborne(m: &mut impl Memory, e: Entity) -> u8 {
    let prev = e.aim_dir(m);
    m.spend(12 + 20 + 12 + JSR);
    // The original also queries "forward", with no effect on the result (it
    // aims forward either way).
    let ahead = forward_held(m, e);
    if !branch(m, !ahead) {
        m.spend(12);
    }
    let mut aim = Aim::Forward;
    for (b, a) in [(Buttons::DOWN, Aim::DownAir), (Buttons::UP, Aim::Up)] {
        m.spend(JSR);
        let on = input::pressed(m, e, b, Edge::Held);
        if !branch(m, !on) {
            m.spend(12);
            aim = a;
        }
    }
    push_aim(m, e, prev, aim)
}

/// Original: `Player_ReadFireNibble`.
pub fn read_aim_grounded(m: &mut impl Memory, e: Entity) -> u8 {
    let prev = e.aim_dir(m);
    m.spend(12 + 20 + JSR);
    let up = input::pressed(m, e, Buttons::UP, Edge::Held);
    let aim = if branch(m, !up) {
        m.spend(12);
        Aim::Forward
    } else {
        m.spend(12 + BRA);
        Aim::Up
    };
    push_aim(m, e, prev, aim)
}

/// Fire action from the aim: 1 up, 4 down while airborne, 2 down, 0 forward.
/// Original: `Player_DirNibbleToAction`.
pub fn shot_action_for_aim(m: &mut impl Memory, e: Entity) -> u8 {
    let aim = e.aim_dir(m);
    for (dir, action) in [(4, 1), (8, 4), (2, 2)] {
        m.spend(16);
        if !branch(m, aim != dir) {
            m.spend(4 + BRA + RTS);
            return action;
        }
    }
    m.spend(4 + RTS);
    0
}

/// With the "jump with up" setting: has a jump started? (up just pressed, or up
/// held and a direction just pressed). Original: `Input_JumpOrFire`.
pub fn up_jump_pressed(m: &mut impl Memory, e: Entity) -> bool {
    m.spend(JSR);
    let up = input::pressed(m, e, Buttons::UP, Edge::Pressed);
    if !branch(m, !up) {
        m.spend(RTS);
        return true;
    }
    m.spend(JSR);
    let held = input::pressed(m, e, Buttons::UP, Edge::Held);
    if branch(m, !held) {
        m.spend(RTS);
        return false;
    }
    m.spend(JMP_ABS);
    input::pressed(m, e, Buttons::LEFT_OR_RIGHT, Edge::Pressed)
}

/// Jumps with B depending on the control setting (0 or 4).
fn by_button(m: &mut impl Memory) -> bool {
    let layout = m.read_u8(crate::layout::input::CONTROL_LAYOUT);
    [0, 4].into_iter().any(|l| {
        m.spend(20);
        !branch(m, layout != l)
    })
}

/// End of both jump queries: with C, the direction.
fn jump_direction(m: &mut impl Memory, e: Entity, want: bool) -> Option<u8> {
    let d = if branch(m, want) {
        m.spend(JSR);
        Some(input::horizontal_held(m, e))
    } else {
        None
    };
    m.spend(4 + 20 + RTS);
    d
}

/// Is the player still asking to jump? (B just pressed, or up held with the
/// "jump with up" setting). Returns the horizontal direction of the jump (0
/// vertical, 1 left, 2 right). Original: `Input_FireByMode`.
pub fn jump_held(m: &mut impl Memory, e: Entity) -> Option<u8> {
    let button = by_button(m);
    m.spend(JSR);
    let want = if button {
        m.spend(BRA);
        input::pressed(m, e, Buttons::B, Edge::Pressed)
    } else {
        input::pressed(m, e, Buttons::UP, Edge::Held)
    };
    jump_direction(m, e, want)
}

/// Does a jump start this frame? Returns its horizontal direction. Original:
/// `Input_JumpByMode`.
pub fn jump_pressed(m: &mut impl Memory, e: Entity) -> Option<u8> {
    let button = by_button(m);
    m.spend(JSR);
    let want = if button {
        m.spend(BRA);
        input::pressed(m, e, Buttons::B, Edge::Pressed)
    } else {
        m.spend(JMP_ABS);
        up_jump_pressed(m, e)
    };
    jump_direction(m, e, want)
}

/// Live grenades allowed per player (above it, no throw).
pub const MAX_LIVE_GRENADES: u8 = 1;

/// Takes (and resets) this frame's count of live grenades; `true` if there are
/// too many to throw another. Original: `Player_ConsumeFlag81`.
pub fn grenade_limit_reached(m: &mut impl Memory, p: Entity) -> bool {
    let n = p.live_grenades(m);
    p.set_live_grenades(m, 0);
    m.spend(4 + 12 + 12 + 4 + RTS);
    n > MAX_LIVE_GRENADES
}

/// Same for shots, with the limit of the current weapon. Original:
/// `Player_ConsumeFireFlag84`.
pub fn shot_limit_reached(m: &mut impl Memory, p: Entity) -> bool {
    // The original table has 6 entries (5 weapons and padding).
    let max = MAX_LIVE_SHOTS.get(usize::from(p.weapon_id(m))).copied().unwrap_or(0xFF);
    let n = p.live_shots(m);
    p.set_live_shots(m, 0);
    m.spend(16 + 4 + 12 + 14 + 12 + 12 + 4 + RTS);
    n > max
}

/// A live grenade adds itself to its player's count. Original:
/// `Player_IncCounterAt81`.
pub fn count_live_grenade(m: &mut impl Memory, grenade: Entity) {
    let p = Entity::player(grenade.owning_player(m));
    let n = p.live_grenades(m).wrapping_add(1);
    p.set_live_grenades(m, n);
}

/// A live shot adds itself to its player's count. Original:
/// `Player_IncCounterAt84`.
pub fn count_live_shot(m: &mut impl Memory, shot: Entity) {
    let who = shot.owning_player(m);
    m.spend(16 + 32);
    let second = crate::cycles::branch(m, who != PlayerId::P1);
    m.spend(if second { 20 } else { 30 });
    let p = Entity::player(who);
    let n = p.live_shots(m).wrapping_add(1);
    p.set_live_shots(m, n);
}

pub fn player_of_entity(e: Entity) -> Option<PlayerId> {
    [PlayerId::P1, PlayerId::P2].into_iter().find(|&p| Entity::player(p) == e)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::input as L;
    use crate::mem::TestRam;

    fn setup() -> (TestRam, Entity) {
        let mut m = TestRam::default();
        let e = Entity::player(PlayerId::P1);
        e.set_controller(&mut m, 1);
        m.write_u32(L::PLAYER_TASK[0] + L::PAD_PTR, L::PAD_LIVE[0]);
        (m, e)
    }

    #[test]
    fn aim() {
        let (mut m, e) = setup();
        e.set_aim_dir(&mut m, 4);
        m.write_u8(L::PAD_LIVE[0] + L::PAD_HELD, Buttons::DOWN.0 | Buttons::UP.0);
        assert_eq!(read_aim_airborne(&mut m, e), 0x44);
        m.write_u8(L::PAD_LIVE[0] + L::PAD_HELD, Buttons::DOWN.0);
        assert_eq!(read_aim_airborne(&mut m, e), 0x48);
        assert_eq!(shot_action_for_aim(&mut m, e), 4);
        assert_eq!(read_aim_grounded(&mut m, e), 0x81);
    }

    #[test]
    fn limits() {
        let (mut m, e) = setup();
        let shot = Entity::from_raw(0x10_2000);
        shot.set_controller(&mut m, 1);
        count_live_grenade(&mut m, shot);
        assert!(!grenade_limit_reached(&mut m, e));
        count_live_grenade(&mut m, shot);
        count_live_grenade(&mut m, shot);
        assert!(grenade_limit_reached(&mut m, e));
        assert_eq!(e.live_grenades(&mut m), 0);
        e.set_weapon_id(&mut m, 1);
        count_live_shot(&mut m, shot);
        assert!(shot_limit_reached(&mut m, e));
    }
}

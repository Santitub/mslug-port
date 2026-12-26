//! Player character (Marco / Tarma): setup of the entity at the start of a life
//! and the common steps of every frame (invulnerability blinking, direction
//! buttons, direction history). Original: `PlayerEntitySpawn_0335A6`,
//! `PlayerEntity_InitAuxState_032A02`, `Player_SetIndexFromParent_0517aa`,
//! `Player_FrameCommon_032ff2`, `Player_FrameCommon_NoPrio_033016`,
//! `Player_InvulnBlinkStep_032cc8`, `Slug_UpdateInputFlags_02a720`,
//! `Player_ReadDirNibble_032f3c`, `Player_ReadFireNibble_032f88`,
//! `Player_CheckDeathOrState21_032aa8`, `Input_ForwardByFacing_032e48`,
//! `$027BC8`, `PlayerEntitySpawn_Alt_03364A`, `$0336DC`, `$032AC8`
//! (`asm/player/`).

use super::{anim, motion, slug, tasks, turret};
use crate::cycles::{branch, BRA, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JMP_ABS, JSR, RTS};
use crate::entity::Entity;
use crate::input::{self, Buttons, Edge};
use crate::layout::{player as L, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

fn set_bits(m: &mut impl Memory, a: u32, bits: u8, on: bool) {
    // One `bset`/`bclr` per bit.
    m.spend(16 * bits.count_ones());
    let v = m.read_u8(a);
    m.write_u8(a, if on { v | bits } else { v & !bits });
}

fn held(m: &mut impl Memory, t: u32, b: Buttons) -> bool {
    m.spend(JSR);
    input::pressed(m, Entity::from_raw(t), b, Edge::Held)
}

/// Setup of the player at the start of the mission: position, sprites,
/// auxiliary state, the arm (child task), zero speeds, the common step of the
/// first frame, landing and the first animation frame; then stays in the
/// waiting state. Original: `PlayerEntitySpawn_0335A6`.
pub fn spawn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(408 - 2 * 16);
    m.write_u16(t + L::X, L::SPAWN_X);
    m.write_u16(t + L::Y, L::SPAWN_Y);
    for g in L::SPAWN_GFX {
        anim::alloc_entry(m, t, g);
    }
    // With the "same character" cheat (`tweaks::look_of`), the palette of the
    // chosen one.
    m.write_u16(t + L::KIND, if crate::tweaks::look_of(0) == 1 { L::RESPAWN_KIND[1] } else { L::KIND_PLAYER });
    slug::add_timer(m, t);
    init_aux(m, t);
    set_bits(m, t + T::FLAGS, L::PAUSED, false);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, a | L::ATTR_SPAWNING);
    let arm = tasks::spawn(m, L::ARM_TASK, t);
    anim::copy_sprite_pos(m, t, arm);
    turret::copy_pilot(m, t, arm);
    for f in [L::VEL_X, L::VEL_Y, L::ACC_X, L::ACC_Y] {
        m.write_u16(t + f, 0);
    }
    m.write_u8(t + L::SUB_X, 0);
    m.write_u8(t + L::SUB_Y, 0);
    set_bits(m, t + T::FLAGS2, T::FLAGS2_FRESH, true);
    frame_common(m, t);
    let at = leftover(m);
    motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, at));
    anim_done(m, t);
    m.write_u32(t + T::HANDLER, L::IDLE);
    Flow::Return
}

/// Respawn position by the mission's marker: P1 to the right and P2 to the left
/// of the mark. Returns the type of entrance. Original: `$032AC8`.
pub fn place_at_mark(m: &mut impl Machine, t: u32) -> u16 {
    m.spend(JSR);
    let k = super::scroll::mission_mark(m);
    m.spend(6 + if t == L::P1_ENTITY { BN + 4 + BRA } else { BT + 4 } + 12 + 12 + RTS);
    let x = if t == L::P1_ENTITY { k.pos.0.wrapping_add(k.d3) } else { k.pos.0.wrapping_sub(k.d3) };
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, k.pos.1);
    k.d2
}

/// Setup of player `p` when respawning mid-mission: like [`spawn`], at the
/// place the mission marks; then goes on with the type of entrance the mark
/// says (by parachute, falling, on foot). Original:
/// `PlayerEntitySpawn_Alt_03364A` (P1) y `$0336DC` (P2).
pub fn respawn(m: &mut impl Machine, p: usize) -> Flow {
    let t = m.task_register();
    m.spend(264 - 16 + if p == 0 { BRA } else { 0 } + 120 + 28);
    m.write_u16(t + L::X, L::RESPAWN_X[p]);
    m.write_u16(t + L::Y, L::RESPAWN_Y[p]);
    let kind = place_at_mark(m, t);
    for g in L::RESPAWN_GFX[p] {
        anim::alloc_entry(m, t, g);
    }
    // Look: their own or that of the "same character" cheat.
    m.write_u16(t + L::KIND, L::RESPAWN_KIND[crate::tweaks::look_of(p)]);
    slug::add_timer(m, t);
    init_aux(m, t);
    set_bits(m, t + T::FLAGS, L::PAUSED, L::RESPAWN_PAUSED[p]);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, a | L::RESPAWN_ATTR[p]);
    let arm = tasks::spawn(m, L::RESPAWN_ARM[p], t);
    anim::copy_sprite_pos(m, t, arm);
    turret::copy_pilot(m, t, arm);
    for f in [L::VEL_X, L::VEL_Y, L::ACC_X, L::ACC_Y] {
        m.write_u16(t + f, 0);
    }
    m.write_u8(t + L::SUB_X, 0);
    m.write_u8(t + L::SUB_Y, 0);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::RESPAWN_ATTR_KEEP) | L::RESPAWN_ATTR_SET);
    // Jump by what the mark says (with 1, through another `jmp`).
    m.spend(match kind {
        2 => BN + 8,
        1 => BT + 8 + BN + 24 + 8 + 8,
        _ => BT + 8 + BT + 24 + 8,
    });
    if kind != 2 {
        for f in L::RESPAWN_WAIT {
            m.write_u8(t + f, L::RESPAWN_WAIT_FRAMES);
        }
    }
    let next = L::RESPAWN_NEXT[usize::from(kind.min(2))];
    let mut r = m.regs();
    r.a[1] = arm;
    m.set_regs(r);
    Flow::Goto(next)
}

fn leftover(m: &mut impl Machine) -> u16 {
    m.regs().d[4] as u16
}

/// Auxiliary state of a new life: flags, initial bombs and ammo, default
/// weapon, who it belongs to and the ground effect under the feet. Original:
/// `PlayerEntity_InitAuxState_032A02`.
pub fn init_aux(m: &mut impl Machine, t: u32) {
    // `set_bits` counts its own.
    m.spend(420 - 3 * 16);
    let v = m.read_u16(t + L::SPRITE_ATTR_BASE);
    m.write_u16(t + L::SPRITE_ATTR, v);
    set_bits(m, t + L::FLAGS_5B, L::PASS_TOP, true);
    set_bits(m, t + L::IGNORE, L::PLAIN_FLOOR, true);
    m.write_u32(t + L::HIT_HANDLER, L::HIT_ROUTINE);
    m.write_u8(t + L::LEVELS[0], 0xFF);
    m.write_u8(t + L::LEVELS[1], 0xFF);
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    slug::mark_timer_max(m, t);
    m.write_u8(t + L::BOMBS, L::START_BOMBS);
    m.write_u16(t + L::AMMO, 0);
    m.write_u8(t + L::BYTE_85, 1);
    m.write_u8(t + L::STATUS_FLAGS, 0);
    m.write_u8(t + L::INVULN_TIMER, 0);
    slug::mask_players(m, t);
    for f in L::CLEAR_WORDS {
        m.write_u16(t + f, 0);
    }
    for f in L::CLEAR_BYTES {
        m.write_u8(t + f, 0);
    }
    m.write_u8(t + L::AIM_DIR, L::AIM_FORWARD);
    m.write_u16(t + L::FIELD_7C, 0);
    m.write_u16(t + L::FIELD_7E, 0);
    set_bits(m, t + L::FLAGS_13, L::STOPPED, false);
    // Cheat: initial weapon (the original leaves the pistol, `CLEAR_BYTES`).
    if let Some((w, ammo)) = crate::tweaks::start_weapon() {
        m.write_u8(t + crate::layout::entity::WEAPON, w);
        m.write_u16(t + L::AMMO, ammo);
    }
    set_controller(m, t);
    let fx = tasks::spawn(m, L::GROUND_FX_TASK, t);
    anim::copy_sprite_pos(m, t, fx);
}

/// Driver and pad by the control task it hangs from. Original:
/// `Player_SetIndexFromParent_0517aa`.
pub fn set_controller(m: &mut impl Memory, t: u32) {
    let o = m.read_u32(t + T::OWNER);
    m.spend(16);
    match L::CONTROL_TASKS.iter().position(|&c| c == o) {
        Some(k) => {
            m.spend(k as u32 * (6 + BT) + 6 + BN + 12 + 12 + RTS);
            m.write_u8(t + L::PILOT, k as u8);
            m.write_u8(t + L::CONTROLLER, k as u8 + 1);
        }
        None => {
            m.spend(2 * (6 + BT) + 32 + BT + RTS);
            m.write_u8(t + L::CONTROLLER, L::NO_CONTROLLER);
        }
    }
}

/// Common step of every frame (with sprite priority 0). Original:
/// `Player_FrameCommon_032ff2`.
pub fn frame_common(m: &mut impl Machine, t: u32) {
    m.spend(JSR + RTS + JSR);
    slug::clear_flags13(m, t);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, a & L::ATTR_CLEAR_PRIO);
    m.spend(16 + JSR);
    invuln_blink(m, t);
    m.spend(JSR);
    dir_flags(m, t);
    m.spend(JSR + RTS + JSR);
    fire_nibble(m, t);
    m.spend(RTS);
}

/// Like [`frame_common`] without touching the priority and with the full
/// direction. Original: `Player_FrameCommon_NoPrio_033016`.
pub fn frame_common_no_prio(m: &mut impl Machine, t: u32) {
    m.spend(JSR + RTS + JSR);
    slug::clear_flags13(m, t);
    m.spend(JSR);
    invuln_blink(m, t);
    m.spend(JSR);
    dir_flags(m, t);
    m.spend(JSR + RTS + JSR);
    dir_nibble(m, t);
    m.spend(RTS);
}

/// Blinking while invulnerable: the sprite attribute comes from a table of
/// fields by counter; at the end, the usual one. Original:
/// `Player_InvulnBlinkStep_032cc8`.
pub fn invuln_blink(m: &mut impl Memory, t: u32) {
    let n = m.read_u8(t + L::INVULN_TIMER);
    m.spend(16);
    let v = if branch(m, n == 0) {
        m.spend(20 + RTS);
        m.read_u16(t + L::SPRITE_ATTR_BASE)
    } else {
        let n = n - 1;
        m.spend(16 + 4 + 12 + 8 + 8 + 16 + 14 + 14 + 12 + BRA + RTS);
        m.write_u8(t + L::INVULN_TIMER, n);
        // The table only makes sense in its first entries; the rest are code
        // bytes used as they are (signed offset).
        let field = m.read_u16(L::BLINK_FIELDS + u32::from(n & 0x0F) * 2);
        m.read_u16(t.wrapping_add(field as i16 as u32))
    };
    m.write_u16(t + L::SPRITE_ATTR, v);
}

/// Bits of `+$13`: up (4) and down (5) held. Original:
/// `Slug_UpdateInputFlags_02a720`.
pub fn dir_flags(m: &mut impl Memory, t: u32) {
    set_bits(m, t + L::FLAGS_13, L::UP_HELD | L::DOWN_HELD, false);
    let up = held(m, t, Buttons::UP);
    if !branch(m, !up) {
        set_bits(m, t + L::FLAGS_13, L::UP_HELD, true);
        m.spend(BRA);
    }
    let down = held(m, t, Buttons::DOWN);
    if !branch(m, !down) {
        set_bits(m, t + L::FLAGS_13, L::DOWN_HELD, true);
    }
    m.spend(RTS);
}

/// Stores the direction (forward, up or down) and the history (the previous one
/// in the high nibble). Original: `Player_ReadDirNibble_032f3c`.
pub fn dir_nibble(m: &mut impl Memory, t: u32) {
    let prev = m.read_u8(t + L::AIM_DIR);
    m.write_u8(t + L::AIM_DIR, L::AIM_FORWARD);
    m.spend(12 + 20 + 12 + JSR);
    let ahead = forward_held(m, t);
    if !branch(m, !ahead) {
        m.spend(12);
    }
    for (b, dir) in [(Buttons::DOWN, L::AIM_DOWN), (Buttons::UP, L::AIM_UP)] {
        let on = held(m, t, b);
        if !branch(m, !on) {
            m.write_u8(t + L::AIM_DIR, dir);
            m.spend(12);
        }
    }
    push_history(m, t, prev);
}

/// Like [`dir_nibble`] but only tells up from forward. Original:
/// `Player_ReadFireNibble_032f88`.
pub fn fire_nibble(m: &mut impl Memory, t: u32) {
    let prev = m.read_u8(t + L::AIM_DIR);
    m.spend(12 + 20);
    let up = held(m, t, Buttons::UP);
    let d = if !branch(m, !up) {
        m.spend(12 + BRA);
        L::AIM_UP
    } else {
        m.spend(12);
        L::AIM_FORWARD
    };
    m.write_u8(t + L::AIM_DIR, d);
    push_history(m, t, prev);
}

fn push_history(m: &mut impl Memory, t: u32, prev: u8) {
    m.spend(20 + 14 + 12 + 12 + RTS);
    let d = m.read_u8(t + L::AIM_DIR);
    m.write_u8(t + L::AIM_HISTORY, (prev << 4) | d);
}

/// Is the facing direction pressed? Original: `Input_ForwardByFacing_032e48`.
pub fn forward_held(m: &mut impl Memory, t: u32) -> bool {
    let left = m.read_u8(t + L::FACING_FLAGS) & L::FACING_LEFT != 0;
    m.spend(16);
    branch(m, left);
    m.spend(2 * JMP_ABS);
    input::pressed(m, Entity::from_raw(t), if left { Buttons::LEFT } else { Buttons::RIGHT }, Edge::Held)
}

/// Advances the animation: returns whether it has ended or `+$21` is 0.
/// Original: `Player_CheckDeathOrState21_032aa8` (C).
pub fn anim_done(m: &mut impl Machine, t: u32) -> bool {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JSR, RTS};
    m.spend(JSR);
    if anim::step(m, t) {
        m.spend(BT + 20 + RTS);
        return true;
    }
    let done = m.read_u8(t + L::BYTE_21) == 0;
    m.spend(BN + 16 + if done { BT } else { BN } + 20 + RTS);
    done
}

//! "GO" indicator on the fix layer: if the scroll has been still for a while,
//! there are no enemies, some player is active and the camera has not reached
//! the end of the scene, it blinks twice to say you must move on. It has three
//! drawings by variant (`VARIANT`).
//!
//! Original: `Cut_Watcher_Init_08c864`, `Cut_Watcher_Run_08c880`,
//! `Cut_Watcher_Play_08c8fa`, `Cut_InstallListByVariant_08c820`
//! (`asm/mission/cutscene_anim_08ba0c.s`) and `$05E1AA`.

use crate::cycles::{branch, BRA, BSR, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JSR, RTS};
use super::{hud, scroll, sound, tasks};
use crate::layout::{go_arrow as L, task as T};
use crate::mem::{Flow, Machine, Memory};

/// Active players as a mask (bit 0 = 1P, bit 1 = 2P). Original: `$05E1AA` (C =
/// none).
pub fn players_mask(m: &mut impl Memory) -> u16 {
    let mut k = 0;
    m.spend(4 + JSR);
    for p in 0..2 {
        if tasks::player_task_if_alive(m, p).is_some() {
            m.spend(BN + 4 + BRA);
            k |= 1 << p;
        } else {
            m.spend(BT + 4);
        }
        // The first mask is saved in between; then they are combined.
        m.spend(if p == 0 { 34 } else { 20 });
    }
    branch(m, k == 0);
    m.spend(20 + RTS);
    k
}

/// Original: `Cut_Watcher_Init_08c864`.
pub fn start(m: &mut impl Machine) -> Flow {
    m.spend(80);
    let t = m.task_register();
    m.write_u16(t + L::CELL, L::ARROW_CELL);
    m.write_u8(L::BLINKS, 0);
    m.write_u16(t + L::LAST_PROGRESS, 0xFFFF);
    m.write_u16(t + L::QUIET, 0);
    m.write_u32(t + T::HANDLER, L::RUN);
    run(m)
}

/// Original: `Cut_Watcher_Run_08c880`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let progress = m.read_u16(L::PROGRESS);
    let same = progress == m.read_u16(t + L::LAST_PROGRESS);
    m.spend(28);
    if !branch(m, same) {
        m.spend(34);
        m.write_u16(t + L::LAST_PROGRESS, progress);
        m.write_u16(t + L::QUIET, L::QUIET_FRAMES);
    } else {
        let q = m.read_u16(t + L::QUIET);
        m.spend(12);
        if !branch(m, q == 0) {
            m.spend(22);
            m.write_u16(t + L::QUIET, q - 1);
        } else if ready(m) {
            m.spend(28);
            m.write_u16(t + L::QUIET, L::QUIET_FRAMES);
            m.write_u8(L::BLINKS, L::BLINK_COUNT);
        }
    }
    let blink = m.read_u8(L::BLINKS) != 0;
    m.spend(16);
    if !branch(m, blink) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(28);
    m.write_u32(t + T::HANDLER, L::PLAY);
    play(m)
}

/// Can the players move on? No enemies, some player active, not at the edge,
/// scene loaded.
fn ready(m: &mut impl Memory) -> bool {
    let enemies = m.read_u16(L::ENEMIES[0]) | m.read_u16(L::ENEMIES[1]);
    m.spend(32);
    if branch(m, enemies != 0) {
        return false;
    }
    m.spend(JSR);
    let nobody = players_mask(m) == 0;
    if branch(m, nobody) {
        return false;
    }
    m.spend(JSR);
    let edge = scroll::edge_reached(m);
    if branch(m, edge) {
        return false;
    }
    let loading = m.read_u8(L::SCENE_LOADED) == 0;
    m.spend(16);
    !branch(m, loading)
}

/// Original: `Cut_InstallListByVariant_08c820`.
pub fn start_anim(m: &mut impl Memory, t: u32) {
    m.spend(20);
    let v = m.read_u8(L::VARIANT);
    let list = if !branch(m, v != 2) {
        L::ANIMS[2]
    } else {
        m.spend(20);
        L::ANIMS[usize::from(!branch(m, v != 1))]
    };
    m.spend(28);
    hud::fix_anim_start(m, t, list);
}

/// Original: `Cut_Watcher_Play_08c8fa`.
pub fn play(m: &mut impl Machine) -> Flow {
    m.spend(BSR);
    let t = m.task_register();
    start_anim(m, t);
    m.spend(4 + JSR);
    sound::play(m, L::SOUND);
    m.spend(16 + 12);
    m.write_u32(t + T::HANDLER, L::PLAY_RUN);
    play_run(m)
}

/// After each blink, another; after the last, back to watching. Original:
/// `$08C90E`.
pub fn play_run(m: &mut impl Machine) -> Flow {
    m.spend(16);
    let t = m.task_register();
    let over = hud::fix_anim_step(m, t);
    if branch(m, !over) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(16);
    let n = m.read_u8(L::BLINKS).wrapping_sub(1);
    m.write_u8(L::BLINKS, n);
    if branch(m, n != 0) {
        m.spend(28 + RTS);
        m.write_u32(t + T::HANDLER, L::PLAY);
        return Flow::Return;
    }
    m.spend(JSR);
    hud::fix_anim_erase(m, t);
    m.spend(16 + 12 + BRA + RTS);
    m.write_u32(t + T::HANDLER, L::RUN);
    Flow::Return
}

/// Picks the variant of the scene animation (`0` = none) and is removed.
/// Original: `$08C7F2`, `Cut_SetVariant1_08c800`, `Cut_SetVariant2_08c810`.
pub fn set_variant(m: &mut impl crate::mem::Machine, v: u8) -> crate::mem::Flow {
    m.write_u8(L::VARIANT, v);
    // `move.b #n,abs.l` + `jmp $518`.
    m.spend(16 + crate::cycles::JMP_ABS);
    super::tasks::finish(m)
}

/// Asks for the scene's blinks and is removed. Original: `$08C7E2`.
pub fn set_blinks(m: &mut impl crate::mem::Machine) -> crate::mem::Flow {
    m.write_u8(L::BLINKS, L::BLINK_COUNT);
    // `move.b #n,abs.l` + `jmp $518`.
    m.spend(16 + crate::cycles::JMP_ABS);
    super::tasks::finish(m)
}

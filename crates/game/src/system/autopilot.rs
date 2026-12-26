//! Autopilot of the guided mission sections: a task that, depending on the
//! requested section (`LEVEL`, 1–4), starts a script that writes synthetic
//! inputs to the players' pads (walk, jump). While it lasts, the players take
//! no damage (`+$45` = 2). Original: `AutoDemo_Tmpl_Driver_079298`,
//! `AutoDemo_StartLevelScript_07962c`
//! (`asm/props/fx_explosions_platforms_crew_076000.s`).

use super::tasks;
use crate::cycles::{branch, JSR, RTS};
use crate::layout::{autopilot as L, input as I, task as T};
use crate::mem::{Flow, Machine, Memory};

/// Releases the synthetic pads (held moves to "previous" and everything to 0).
pub fn release_pads(m: &mut impl Memory) {
    for pad in I::PAD_SCRIPTED {
        let held = m.read_u8(pad + L::PAD_NOW);
        m.write_u8(pad + L::PAD_BEFORE, held);
        for off in [L::PAD_BEFORE, L::PAD_NOW, L::PAD_PRESSED, L::PAD_EXTRA] {
            m.write_u8(pad + off, 0);
        }
    }
}

/// If a section other than the running one is requested, starts its script
/// (child of the current task). Returns whether it started one. Original:
/// `AutoDemo_StartLevelScript_07962c`.
pub fn start_level_script(m: &mut impl Memory, t: u32) -> bool {
    let level = m.read_u8(L::LEVEL);
    m.spend(16 + 8);
    if branch(m, level == 0) {
        m.write_u8(I::SCRIPTED_INPUT_ACTIVE, 0);
        m.spend(16 + 20 + RTS);
        return false;
    }
    // The original checks that the section is below 5.
    m.spend(8);
    branch(m, true);
    let running = m.read_u8(I::SCRIPTED_INPUT_ACTIVE);
    m.spend(16);
    if branch(m, level == running) {
        m.spend(20 + RTS);
        return false;
    }
    m.write_u8(I::SCRIPTED_INPUT_ACTIVE, level);
    let live = m.read_u8(I::PAD_LIVE[0]);
    for pad in I::PAD_SCRIPTED {
        m.write_u8(pad, live);
    }
    release_pads(m);
    m.write_u8(I::INPUT_HOLDOFF_TIMER, L::HOLDOFF);
    let script = m.read_u32(L::SCRIPTS + u32::from(level) * 4);
    m.spend(4 * 16 + 4 + 2 * 28 + 8 * 16 + 20 + 12 + 8 + 10 + 20 + 18 + 8);
    if branch(m, script == 0xFFFF_FFFF) {
        m.spend(20 + RTS);
        return false;
    }
    m.spend(4 + JSR);
    tasks::spawn(m, script, t);
    m.spend(20 + RTS);
    true
}

/// Original: `AutoDemo_Tmpl_Driver_079298`.
pub fn start(m: &mut impl Machine) -> Flow {
    release_pads(m);
    m.write_u8(L::LEVEL, 0);
    m.write_u8(I::SCRIPTED_INPUT_ACTIVE, 0);
    let t = m.task_register();
    m.write_u32(t + T::HANDLER, L::RUN);
    m.spend(4 + 2 * 28 + 8 * 16 + 16 + 16 + 16 + 12);
    run(m)
}

/// Every frame: starts the requested script and, during the section, makes the
/// players invulnerable. Original: `$0792F0`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(JSR);
    start_level_script(m, t);
    let level = m.read_u8(L::LEVEL);
    m.spend(16);
    if !branch(m, level == 0) {
        for p in 0..2 {
            m.spend(4 + JSR);
            let e = tasks::player_task_if_alive(m, p);
            if !branch(m, e.is_none()) {
                m.write_u8(e.unwrap_or(T::NIL) + L::SHIELD, L::SHIELD_ON);
                m.spend(12);
            }
        }
    }
    m.spend(RTS);
    Flow::Return
}

/// End of the script: no section requested or running. Original:
/// `AutoDemo_Stop_079326`.
pub fn stop(m: &mut impl Machine) -> Flow {
    m.spend(40);
    m.write_u8(I::SCRIPTED_INPUT_ACTIVE, 0);
    m.write_u8(L::LEVEL, 0);
    tasks::finish(m)
}

/// Is section `level` still requested? If not, the script ends.
fn still(m: &mut impl Memory, level: u8) -> bool {
    m.spend(20);
    let other = m.read_u8(I::SCRIPTED_INPUT_ACTIVE) != level;
    if branch(m, other) {
        return false;
    }
    m.spend(20);
    let over = m.read_u8(L::LEVEL) == 0;
    !branch(m, over)
}

/// Presses `bits` on the synthetic pad of player `p`.
fn press(m: &mut impl Memory, p: usize, bits: u8) {
    let a = I::PAD_SCRIPTED[p] + L::PAD_NOW;
    let v = m.read_u8(a) | bits;
    m.write_u8(a, v);
}

fn player_x(m: &mut impl Memory, p: usize) -> Option<i16> {
    m.spend(20);
    let e = tasks::player_task_if_alive(m, p as u32);
    if branch(m, e.is_none()) {
        return None;
    }
    e.map(|e| m.read_u16(e + L::POS[0]) as i16)
}

/// Section 4: the players walk right to X = $C0; once the camera is locked, the
/// script lasts `LEVEL4_TIME` more frames. Original:
/// `AutoDemo_Level4Script_07933a`.
pub fn level4(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.write_u16(t + L::TIMER, L::LEVEL4_TIME);
    release_pads(m);
    m.write_u32(t + T::HANDLER, L::LEVEL4_LOOP);
    m.spend(228);
    level4_loop(m)
}

/// Original: `$07938C`.
pub fn level4_loop(m: &mut impl Machine) -> Flow {
    if !still(m, 4) {
        return stop(m);
    }
    let t = m.task_register();
    release_pads(m);
    m.spend(188);
    for p in 0..2 {
        if let Some(x) = player_x(m, p) {
            m.spend(16);
            if !branch(m, x > L::LEVEL4_X) {
                m.spend(20);
                press(m, p, L::RIGHT);
            }
        }
    }
    m.spend(16 + RTS);
    let still_free = m.read_u16(L::CAMERA_PUSH) == 0;
    if !branch(m, still_free) {
        let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
        m.write_u16(t + L::TIMER, n);
        m.spend(28);
        if !branch(m, n as i16 > 0) {
            m.spend(28);
            // `SetTaskHandler_07943c`: the stop runs on the next frame.
            m.write_u32(t + T::HANDLER, L::STOP);
        }
    }
    Flow::Return
}

/// Section 3: releases the pads once and waits for the section to end.
/// Original: `AutoDemo_Level3Script_079444`.
pub fn level3(m: &mut impl Machine) -> Flow {
    release_pads(m);
    let t = m.task_register();
    m.write_u32(t + T::HANDLER, L::LEVEL3_LOOP);
    m.spend(216);
    level3_loop(m)
}

/// Original: `$079490`.
pub fn level3_loop(m: &mut impl Machine) -> Flow {
    if !still(m, 3) {
        return stop(m);
    }
    m.spend(RTS);
    Flow::Return
}

/// Section 1: each player walks until inside their X band. Original:
/// `AutoDemo_Level1Script_0794aa`.
pub fn level1(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.write_u32(t + T::HANDLER, L::LEVEL1_LOOP);
    m.spend(28);
    level1_loop(m)
}

/// Original: `$0794B0` (releases the pads before looking at the section).
pub fn level1_loop(m: &mut impl Machine) -> Flow {
    release_pads(m);
    m.spend(188);
    if !still(m, 1) {
        return stop(m);
    }
    for p in 0..2 {
        let (lo, hi) = L::LEVEL1_BAND[p];
        let Some(x) = player_x(m, p) else { continue };
        m.spend(16);
        if branch(m, x < lo) {
            m.spend(20);
            press(m, p, L::RIGHT);
            continue;
        }
        m.spend(16);
        if !branch(m, x <= hi) {
            m.spend(30);
            press(m, p, L::LEFT);
        }
    }
    m.spend(RTS);
    Flow::Return
}

/// Section 2: the players step back for `LEVEL2_BACK` frames and then advance,
/// jumping once if there is an obstacle ahead. Original:
/// `AutoDemo_Level2Script_07957a`.
pub fn level2(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    for j in L::JUMPED {
        m.write_u8(t + j, 0);
    }
    m.write_u16(t + L::TIMER, L::LEVEL2_UNUSED);
    m.write_u16(t + L::BACK_TIMER, L::LEVEL2_BACK);
    m.write_u32(t + T::HANDLER, L::LEVEL2_LOOP);
    m.spend(76);
    level2_loop(m)
}

/// Original: `$079594`.
pub fn level2_loop(m: &mut impl Machine) -> Flow {
    if !still(m, 2) {
        return stop(m);
    }
    let t = m.task_register();
    release_pads(m);
    m.spend(204 + RTS);
    let back = m.read_u16(t + L::BACK_TIMER);
    if !branch(m, back as i16 > 0) {
        m.spend(66);
        press(m, 0, L::RIGHT);
        press(m, 1, L::RIGHT);
        jump_if_blocked(m, t);
    } else {
        m.spend(52);
        m.write_u16(t + L::BACK_TIMER, back.wrapping_sub(1));
        press(m, 0, L::LEFT);
        press(m, 1, L::LEFT);
    }
    Flow::Return
}

/// Makes the player jump (only once) if on the ground with a tile other than
/// `CLEAR_TILE` ahead. The tile is looked up with the script task as the entity
/// (quirk of the original). Original: `AutoDemo_JumpIfBlocked_0796f6`.
pub fn jump_if_blocked(m: &mut impl Machine, t: u32) {
    for p in 0..2 {
        m.spend(12);
        let jumped = m.read_u8(t + L::JUMPED[p]) != 0;
        if branch(m, jumped) {
            continue;
        }
        m.spend(20);
        let e = tasks::player_task_if_alive(m, p as u32);
        branch(m, e.is_none());
        let Some(e) = e else { continue };
        m.write_u32(t + L::PASS, e);
        m.spend(76);
        let in_air = super::slug::ground_contact(m, e).in_air;
        if branch(m, in_air) {
            continue;
        }
        m.spend(76);
        let e = m.read_u32(t + L::PASS);
        let x = m.read_u16(e + L::POS[0]).wrapping_add(L::AHEAD.0);
        let y = m.read_u16(e + L::POS[1]).wrapping_sub(L::AHEAD.1);
        let clear = super::collision::lookup_tile(m, t, x, y).raw == L::CLEAR_TILE;
        if branch(m, clear) {
            continue;
        }
        m.spend(72);
        m.write_u8(t + L::JUMPED[p], 1);
        let pad = I::PAD_SCRIPTED[p];
        for off in [L::PAD_NOW, L::PAD_PRESSED, L::PAD_EXTRA] {
            let v = m.read_u8(pad + off) | L::JUMP;
            m.write_u8(pad + off, v);
        }
    }
    m.spend(RTS);
}

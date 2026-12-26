//! Scripted building of mission 1 (template 151): scenery with children
//! (window, wall with flag, two roofs and the base) that takes hits and, on the
//! first one (or after 150 hits with the camera in place), runs its destruction
//! script: paints pieces of ruin on the layer by damage phase, sets signals for
//! the children, releases explosions and generators, and sinks when out of
//! health.
//!
//! The script is an interpreter of 8 commands over a cursor (`+$80`, with its
//! counter in `+$84`): 0 end, 1 set counter, 2 wait, 3 call the code that
//! follows and yield, 4 call and go on, 5/6 set/clear a byte of the task, 7
//! sound. The code of commands 3 and 4 is embedded in the script and advances
//! the cursor itself ([`crate::layout::scripted_prop::SCRIPT_STEPS`]).
//!
//! Also the calls of the window soldiers' animation script.
//!
//! Original: `MiniScript_Init_0745da`, `MiniScript_Step_0745e2` and its
//! commands, `ScriptedProp_Script_*` (`$0749E8`…`$074F58`),
//! `ScriptedProp_WarpOriginAndRunScript_0750a4`,
//! `ScriptedProp_ClampLocalX_0750c0`, `ScriptedProp_BlitParams_0750d4`,
//! `ClrRamWord_0750e2`, `ScriptedProp_SnapToAnchor_0750ea`,
//! `ScriptedProp_Tmpl97_075100`, `ScriptedProp_Run_0751a6`,
//! `ScriptedProp_Dead_07525c` and `ScriptedProp_SpriteTable_075270+$C78`
//! (`asm/enemies/bosses/m5tank_finalboss_scriptedprop_071ffc.s`).

use super::{anim, contact, events, explosion, fort, fortress, layer, scroll, soldier, sound, spawner, tasks, turret, video};
use super::tasks::when;
use crate::cycles::{branch, taken, JSR, RTS};
use crate::layout::{frag as F, scripted_prop as L, task as T};
use crate::layout::scripted_prop::Step;
use crate::mem::{Flow, Machine, Memory};

/// Starts script `script` on cursor `cur`. Original: `MiniScript_Init_0745da`.
pub fn script_init(m: &mut impl Memory, cur: u32, script: u32) {
    m.spend(40);
    m.write_u32(cur, script);
    m.write_u16(cur + L::CURSOR_TIMER, 0);
}

/// Calls code `code` of a script step with `a0` = cursor, like the original's
/// `jsr (a1)` (if ported, the bridge goes to [`script_code`]).
fn call_code(m: &mut impl Machine, t: u32, cur: u32, code: u32) {
    let mut r = m.regs();
    r.a[0] = cur;
    r.a[1] = code;
    r.a[6] = t;
    m.call_original(code, &mut r);
}

/// Runs commands of task `t`'s script until one yields. Returns the C flag:
/// `true` if it has reached the end (the cursor stays there). Original:
/// `MiniScript_Step_0745e2`.
pub fn script_step(m: &mut impl Machine, t: u32, cur: u32) -> bool {
    loop {
        let mut p = m.read_u32(cur);
        let op = m.read_u16(p);
        p += 2;
        // Dispatch: the `bra.w` table.
        m.spend(54 + 10);
        match op {
            0 => {
                m.spend(36);
                return true;
            }
            1 => {
                m.spend(38);
                let v = m.read_u16(p);
                m.write_u16(cur + L::CURSOR_TIMER, v);
                m.write_u32(cur, p + 2);
            }
            2 => {
                let n = m.read_u16(cur + L::CURSOR_TIMER);
                m.spend(12);
                if branch(m, n != 0) {
                    m.spend(52);
                    m.write_u16(cur + L::CURSOR_TIMER, n - 1);
                    return false;
                }
                m.spend(22);
                m.write_u32(cur, p);
            }
            3 => {
                m.spend(52);
                call_code(m, t, cur, p);
                return false;
            }
            4 => {
                m.spend(26);
                call_code(m, t, cur, p);
                if m.halted() {
                    return false;
                }
            }
            5 | 6 => {
                m.spend(44);
                let off = m.read_u16(p) as i16 as u32;
                m.write_u32(cur, p + 2);
                m.write_u8(t.wrapping_add(off), if op == 5 { 0xFF } else { 0 });
            }
            7 => {
                m.spend(86);
                let code = m.read_u16(p);
                m.write_u32(cur, p + 2);
                sound::play(m, code);
            }
            // The original jumps outside its table of 8 `bra.w`; the game's
            // scripts never do.
            _ => return true,
        }
    }
}

/// Code of a destruction script step (`code` = its address): does its work and,
/// if due, advances cursor `cur`. Original: `ScriptedProp_Script_*`
/// (`$0749E8`…`$074F58`).
pub fn script_code(m: &mut impl Machine, t: u32, cur: u32, code: u32) {
    let Some(&(_, step)) = L::SCRIPT_STEPS.iter().find(|(c, _)| *c == code) else {
        return;
    };
    // The others save `a0`/`a6`, load their data, call and advance.
    m.spend(match step {
        Step::Gate { .. } => 16,
        Step::Warp { .. } | Step::Release { .. } => 20 + JSR,
        Step::Nop { .. } => 84 + 16,
        _ => 20 + 20 + JSR,
    });
    let next = match step {
        Step::Watch { code, record, next } => {
            events::spawn_watch(m, record, code);
            Some(next)
        }
        Step::Gate { field, max, next } => {
            let go = m.read_u16(t + field) <= max;
            let go = taken(m, go, 12);
            m.spend(16);
            go.then_some(next)
        }
        Step::Blit { cmd, next } => {
            layer::blit(m, cmd);
            Some(next)
        }
        Step::Sound { code, next } => {
            sound::play(m, code);
            Some(next)
        }
        Step::Spawn { handler, next } => {
            tasks::spawn(m, handler, t);
            Some(next)
        }
        Step::Spawner { data, next } => {
            spawner::install(m, t, data);
            Some(next)
        }
        Step::Nop { next } => Some(next),
        Step::Clear { cmd, next } => {
            clear_tiles(m, cmd);
            Some(next)
        }
        Step::Warp { next } => {
            sink(m, t);
            Some(next)
        }
        Step::Release { next } => {
            release(m);
            Some(next)
        }
    };
    // Restores the registers, advances and returns.
    if !matches!(step, Step::Gate { .. } | Step::Nop { .. }) {
        m.spend(20 + 12 + RTS);
    }
    if let Some(n) = next {
        m.write_u32(cur, n);
    }
}

/// Placed at the screen origin (in layer coordinates), and clears its block of
/// the collision map. Original: `ScriptedProp_WarpOriginAndRunScript_0750a4`
/// (misnamed: `$074F5A` is a collision block, not a script).
pub fn sink(m: &mut impl Memory, t: u32) {
    m.spend(72);
    let (x, y) = fortress::from_screen(m, 0, 0);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    scroll::blit_cells(m, t, L::COLLISION_CLEAR);
}

/// Screen position of world point (`x`, `y`) with X capped at `MAX_SCREEN_X`.
/// Original: `ScriptedProp_ClampLocalX_0750c0`.
pub fn clamp_screen_x(m: &mut impl Memory, x: u16, y: u16) -> (u16, u16) {
    let (x, y) = anim::world_to_screen(m, x, y);
    m.spend(24 + 16);
    taken(m, x >= L::MAX_SCREEN_X, 4);
    (x.min(L::MAX_SCREEN_X), y)
}

/// Erases tiles of a layer by command `cmd` {layer.l, column, row, width,
/// height}. Original: `ScriptedProp_BlitParams_0750d4`.
pub fn clear_tiles(m: &mut impl Memory, cmd: u32) {
    m.spend(48);
    let cam = m.read_u32(cmd);
    let w: [u16; 4] = std::array::from_fn(|k| m.read_u16(cmd + 4 + 2 * k as u32));
    layer::clear_tiles(m, cam, (w[0], w[1]), (w[2], w[3]));
}

/// Frees the scene for the rest of the scenery. Original: `ClrRamWord_0750e2`.
pub fn release(m: &mut impl Memory) {
    m.spend(32);
    m.write_u8(L::SCENE_BUSY, 0);
}

/// Placed at its world anchor, converted to screen. Original:
/// `ScriptedProp_SnapToAnchor_0750ea`.
pub fn snap(m: &mut impl Memory, t: u32) {
    m.spend(64);
    let (x, y) = clamp_screen_x(m, L::ANCHOR.0, L::ANCHOR.1);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
}

/// Appears: health by difficulty, signals to 0, its five children, empty
/// script, boxes and sprite script. Starts running on the next frame. Original:
/// `ScriptedProp_Tmpl97_075100`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(534);
    let hp = soldier::by_difficulty(m, t, L::HP_TABLE);
    m.write_u16(t + L::HP, hp);
    m.write_u16(t + L::HP_MAX, hp);
    m.write_u16(t + L::HP_QUARTER, hp >> 2);
    for s in L::SIGNALS {
        m.write_u8(t + s, 0);
    }
    for h in L::CHILDREN {
        tasks::spawn(m, h, t);
    }
    m.write_u16(t + L::ATTR, L::ATTR_INIT);
    m.write_u8(t + L::HITS, L::HITS_START);
    script_init(m, t + L::CURSOR, L::IDLE_SCRIPT);
    m.write_u32(t + L::CONTACT_BOX, L::CONTACT_INIT);
    m.write_u32(t + L::HITBOX, L::HITBOX_INIT);
    anim::start(m, t, L::SPRITE_SCRIPT);
    m.write_u32(t + T::HANDLER, L::RUN);
    Flow::Return
}

/// Waiting: on the first hit, or after using up its hits with the camera in
/// place, changes box, sounds and starts the destruction script. Original:
/// `ScriptedProp_Run_0751a6`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let hit = fort::hit_side(m, t).is_some();
    let mut go = branch(m, hit);
    if !go {
        m.spend(20);
        let there = (m.read_u16(L::CAMERA_X) as i16) >= L::SCROLL_START as i16;
        if taken(m, there, 24) {
            let n = m.read_u8(t + L::HITS).wrapping_sub(1);
            m.write_u8(t + L::HITS, n);
            go = !branch(m, n != 0);
        }
    }
    if go {
        m.spend(128);
        m.write_u32(t + L::HITBOX, L::HITBOX_SCRIPT);
        sound::play(m, L::SCRIPT_SOUND);
        script_init(m, t + L::CURSOR, L::SCRIPT);
        m.write_u32(t + T::HANDLER, L::RUN_SCRIPT);
    }
    run_script(m)
}

/// One frame with the script running: is placed, pushes the players, works out
/// the damage phase, advances the script, takes hits and animates; out of
/// health it sinks. Original: `ScriptedProp_Run_0751a6+$46`.
pub fn run_script(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(54);
    snap(m, t);
    contact::touch_players(m, t);
    let right = m.read_u16(t + L::X) >= L::RIGHT_X;
    if taken(m, right, 12) {
        m.write_u8(t + L::FAR, L::FAR_ON);
    }
    m.spend(110 + 148);
    // `divu.w`: if the quotient does not fit in 16 bits the original leaves the
    // dividend as is (does not happen: health never exceeds the initial one).
    let n = u32::from(m.read_u16(t + L::HP)) << 8;
    let d = u32::from(m.read_u16(t + L::HP_MAX)).max(1);
    let q = n / d;
    m.write_u16(t + L::DAMAGE, if q > 0xFFFF { n as u16 } else { q as u16 });
    script_step(m, t, t + L::CURSOR);
    let hit = fort::hit_side(m, t).is_some();
    m.write_u8(t + L::HIT_NOW, if hit { 0xFF } else { 0 });
    if taken(m, hit, 32) {
        let f = m.read_u8(t + L::FLAGS_13) & !L::HIT_FLASH;
        m.write_u8(t + L::FLAGS_13, f);
        explosion::spawn_at_goal(m, t);
    }
    m.spend(32);
    anim::step(m, t);
    let dead = fort::dead(m, t);
    if taken(m, dead, 56) {
        m.write_u8(L::SCENE_LOADED, 0);
        m.write_u8(t + L::HIT_NOW, 0);
        m.write_u32(t + T::HANDLER, L::DEAD);
    }
    m.spend(16);
    Flow::Return
}

/// Out of health: just stays in place and finishes the script. Original:
/// `ScriptedProp_Dead_07525c`.
pub fn dead(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    m.write_u32(t + T::HANDLER, L::DEAD_LOOP);
    dead_loop(m)
}

/// Loop of [`dead`]. Original: `ScriptedProp_Dead_07525c+$06`.
pub fn dead_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(66);
    snap(m, t);
    script_step(m, t, t + L::CURSOR);
    Flow::Return
}

/// Throws a grenade ([`super::frag::launch`]) attached to the mission's task,
/// from the hand of soldier `t`. The aiming box depends on two fields of the
/// owner of the mission's task (the original reads them with `a6` still
/// pointing at it). Returns the grenade (left in `a0`). Original:
/// `ScriptedProp_SpriteTable_075270+$C78` (`$075EE8`).
pub fn throw_frag(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(106);
    let g = tasks::spawn(m, F::LAUNCH, L::MISSION_TASK);
    let o = m.read_u32(L::MISSION_TASK + T::OWNER);
    let lt = (m.read_u16(o + L::CMP_A) as i16) < (m.read_u16(o + L::CMP_B) as i16);
    let c = if branch(m, lt) { 16 } else { 26 };
    m.spend(c + 108);
    m.write_u32(g + F::TARGET_BOX, if lt { L::BOX_LT } else { L::BOX_GE });
    let x = m.read_u16(t + L::X).wrapping_sub(L::HAND_DX);
    m.write_u16(g + F::X, x);
    let y = m.read_u16(t + L::Y).wrapping_add(m.read_u16(t + L::HAND_DY));
    m.write_u16(g + F::Y, y);
    g
}

// --- pieces of the building

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn signal(m: &mut impl Memory, t: u32, field: u32) -> bool {
    let p = m.read_u32(t + T::OWNER);
    m.read_u8(p + field) != 0
}

fn place(m: &mut impl Memory, t: u32, at: (u16, u16)) {
    let (x, y) = clamp_screen_x(m, at.0, at.1);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
}

fn clear_hit_flash(m: &mut impl Memory, t: u32) {
    let f = m.read_u8(t + L::FLAGS_13) & !L::HIT_FLASH;
    m.write_u8(t + L::FLAGS_13, f);
}

/// Window: graphic and script. Original: `ScriptedProp_Window_Init_07690a`.
pub fn window(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    m.write_u16(t + L::ATTR, L::WINDOW_ATTR);
    anim::alloc_entry(m, t, L::WINDOW_GFX);
    anim::start(m, t, L::WINDOW_SCRIPT);
    set_handler(m, t, L::WINDOW_IDLE);
    Flow::Return
}

/// Window in place; when the building's signal comes on, falls (from the next
/// frame: this one is still being placed). Original:
/// `ScriptedProp_Window_Idle_07692c`.
pub fn window_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let go = signal(m, t, L::P_SIGNAL_WINDOW);
    when(m, t, go, L::WINDOW_FALL);
    m.spend(80);
    place(m, t, L::WINDOW_ANCHOR);
    anim::step(m, t);
    Flow::Return
}

/// The window falls, pushed (its script sets `+$20`), and leaves by the right.
/// Original: `ScriptedProp_Window_Fall_07695a`.
pub fn window_fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    anim::start(m, t, L::WINDOW_FALL_SCRIPT);
    m.write_u8(t + L::BYTE_20, 0);
    m.write_u16(t + L::VEL_X, 0);
    m.write_u16(t + L::VEL_Y, 0);
    set_handler(m, t, L::WINDOW_FALL_LOOP);
    window_fall_loop(m)
}

/// Loop of [`window_fall`]. Original: `ScriptedProp_Window_Fall_07695a+$1C`.
pub fn window_fall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let push = m.read_u8(t + L::BYTE_20) != 0;
    if taken(m, push, 16) {
        let v = m.read_u16(t + L::VEL_X).wrapping_add(L::WINDOW_PUSH);
        m.write_u16(t + L::VEL_X, v);
    }
    m.spend(48);
    super::window_soldier::move_probe(m, t);
    anim::step(m, t);
    let out = m.read_u16(t + L::X) >= L::WINDOW_OFF_X;
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Graphic, script and health of a roof. Original:
/// `ScriptedProp_Roof_SetSprite_076a0e`.
pub fn roof_init(m: &mut impl Memory, t: u32) {
    m.spend(80);
    anim::alloc_entry(m, t, L::ROOF_GFX);
    anim::start(m, t, L::ROOF_SCRIPT);
    m.write_u16(t + L::HP, L::ROOF_HP);
}

/// Left roof. Original: `ScriptedProp_RoofA_Run_076a2a`.
pub fn roof_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(46);
    roof_init(m, t);
    set_handler(m, t, L::ROOF_A_LOOP);
    roof_a_loop(m)
}

/// Loop of [`roof_a`]: takes hits (with sound) until it breaks or the
/// building's script breaks it. Original: `ScriptedProp_RoofA_Run_076a2a+$08`.
pub fn roof_a_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    place(m, t, L::ROOF_A_ANCHOR);
    anim::step(m, t);
    let broken = signal(m, t, L::P_SIGNAL_ROOF_A);
    if !branch(m, broken) {
        m.spend(16);
        let hit = fort::hit_side(m, t).is_some();
        if taken(m, hit, 52) {
            fort::hit_sound_always(m, t, L::ROOF_HIT_SOUNDS);
            clear_hit_flash(m, t);
        }
        m.spend(16);
        let dead = fort::dead(m, t);
        if branch(m, !dead) {
            m.spend(16);
            return Flow::Return;
        }
    }
    m.spend(60 + 16);
    spawner::install(m, t, L::ROOF_A_DEBRIS);
    set_handler(m, t, L::ROOF_A_WRECK);
    Flow::Return
}

/// Broken left roof: paints the ruin and goes with the signal. Original:
/// `ScriptedProp_RoofA_Debris_076a90`.
pub fn roof_a_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + JSR);
    anim::start(m, t, L::ROOF_WRECK_SCRIPT);
    for b in L::ROOF_A_WRECK_BLITS {
        m.spend(16 + JSR);
        layer::blit(m, b);
    }
    m.spend(16 + 12);
    set_handler(m, t, L::ROOF_A_WRECK_LOOP);
    roof_a_wreck_loop(m)
}

/// Loop of [`roof_a_wreck`]. Original: `ScriptedProp_RoofA_Debris_076a90+$1A`.
pub fn roof_a_wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    place(m, t, L::ROOF_A_ANCHOR);
    anim::step(m, t);
    let gone = signal(m, t, L::P_SIGNAL_ROOF_A_GONE);
    if taken(m, gone, 24) {
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Right roof. Original: `ScriptedProp_RoofB_Run_076ade`.
pub fn roof_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(46);
    roof_init(m, t);
    set_handler(m, t, L::ROOF_B_LOOP);
    roof_b_loop(m)
}

/// Loop of [`roof_b`] (like the left one, without a hit sound). Original:
/// `ScriptedProp_RoofB_Run_076ade+$0A`.
pub fn roof_b_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    place(m, t, L::ROOF_B_ANCHOR);
    anim::step(m, t);
    let broken = signal(m, t, L::P_SIGNAL_ROOF_B);
    if !branch(m, broken) {
        m.spend(16);
        let hit = fort::hit_side(m, t).is_some();
        if taken(m, hit, 16) {
            clear_hit_flash(m, t);
        }
        m.spend(16);
        let dead = fort::dead(m, t);
        if branch(m, !dead) {
            m.spend(16);
            return Flow::Return;
        }
    }
    m.spend(60 + 16);
    spawner::install(m, t, L::ROOF_B_DEBRIS);
    set_handler(m, t, L::ROOF_B_WRECK);
    Flow::Return
}

/// Broken right roof: paints the ruin; on the signal kills its children but
/// goes on (without checking the signal again). Original:
/// `ScriptedProp_RoofB_Debris_076b3a`.
pub fn roof_b_wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + JSR);
    anim::start(m, t, L::ROOF_WRECK_SCRIPT);
    for b in L::ROOF_B_WRECK_BLITS {
        m.spend(16 + JSR);
        layer::blit(m, b);
    }
    m.spend(16 + 12);
    set_handler(m, t, L::ROOF_B_WRECK_LOOP);
    roof_b_wreck_loop(m)
}

/// Loop of [`roof_b_wreck`]. Original: `ScriptedProp_RoofB_Debris_076b3a+$38`.
pub fn roof_b_wreck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let gone = signal(m, t, L::P_SIGNAL_ROOF_B_GONE);
    if taken(m, gone, 44) {
        tasks::kill_children(m, t);
        set_handler(m, t, L::ROOF_B_WRECK_IDLE);
    }
    roof_b_wreck_idle(m)
}

/// End of [`roof_b_wreck_loop`]: only placed and animated. Original:
/// `ScriptedProp_RoofB_Debris_076b3a+$50`.
pub fn roof_b_wreck_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    place(m, t, L::ROOF_B_ANCHOR);
    anim::step(m, t);
    Flow::Return
}

/// Open door (child of the building, created by the soldier). Original:
/// `ScriptedProp_Gate_Init_076ba6`.
pub fn gate(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    for g in L::GATE_GFX {
        anim::alloc_entry(m, t, g);
    }
    m.write_u16(t + L::ATTR, 0);
    m.write_u32(t + L::POSE, L::GATE_POSE);
    set_handler(m, t, L::GATE_IDLE);
    Flow::Return
}

/// Door in place. Original: `ScriptedProp_Gate_Idle_076bd0`.
pub fn gate_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    place(m, t, L::WINDOW_ANCHOR);
    draw_hit(m, t);
    Flow::Return
}

/// Drawn with the hit frame if the building was hit this frame. Original:
/// `ScriptedProp_Base_Run_076be8+$68` (`$076C50`).
pub fn draw_hit(m: &mut impl Memory, t: u32) {
    m.spend(28);
    let hit = signal(m, t, L::HIT_NOW);
    let c = if branch(m, hit) { 20 } else { 30 };
    m.spend(c + 32);
    let v = m.read_u16(t + if hit { L::SPRITE_HIT } else { L::SPRITE_IDLE });
    m.write_u16(t + L::SPRITE, v);
    turret::draw(m, t);
}

/// Base of the building with its light. Original:
/// `ScriptedProp_Base_Run_076be8`.
pub fn base(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    for g in L::BASE_GFX {
        anim::alloc_entry(m, t, g);
    }
    m.write_u32(t + L::POSE, L::BASE_POSE);
    m.write_u16(t + L::ATTR, L::BASE_ATTR);
    tasks::spawn(m, L::BASE_LIGHT, t);
    set_handler(m, t, L::BASE_LOOP);
    base_loop(m)
}

/// Loop of [`base`]: on the signal, kills the light and becomes an explosion
/// (on the next frame). Original: `ScriptedProp_Base_Run_076be8+$32`.
pub fn base_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let gone = signal(m, t, L::P_SIGNAL_BASE_GONE);
    if taken(m, gone, 80) {
        tasks::kill_children(m, t);
        video::release_task_entries(m, t);
        set_handler(m, t, L::BASE_EXPLODE);
        return Flow::Return;
    }
    m.spend(48);
    place(m, t, L::BASE_ANCHOR);
    draw_hit(m, t);
    Flow::Return
}

/// Light of the base. Original: `ScriptedProp_BaseSprites_076c74+$60`
/// (`$076CD4`: code inside the data block).
pub fn base_light(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    anim::alloc_entry(m, t, L::LIGHT_GFX);
    m.write_u16(t + L::ATTR, 0);
    m.write_u8(t + L::PRIO_5C, L::LIGHT_PRIO);
    anim::start(m, t, L::LIGHT_SCRIPT);
    set_handler(m, t, L::LIGHT_LOOP);
    base_light_loop(m)
}

/// Loop of [`base_light`]. Original: `$076CFA`.
pub fn base_light_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    place(m, t, L::BASE_ANCHOR);
    anim::step(m, t);
    Flow::Return
}

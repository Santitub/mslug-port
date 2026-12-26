//! Inter-mission scene "B": the forced scroll in sections, the capsule that
//! comes down and opens with its light, the mission exit (which pushes the
//! scroll and releases the last dropper) and the prisoner dropper, which falls
//! to the ground and, the last one, closes the scene with a fade. Also the
//! props that move with their layer's camera. Original: `SceneB_*`,
//! `Cut_Dropper_*` (`asm/mission/cutscene_anim_08ba0c.s`), `Capsule_*`,
//! `MissionEnd_*` (`asm/mission/grunts_capsule_08d184.s`),
//! `Static_Tmpl188_08ed82`, `CamProp_Tmpl189/190`, `Lob_Tmpl191_08ee16`
//! (`asm/mission/critters_rings_08e4e6.s`), `Cut_Fade_08c956`.

use super::{anim, collision, continue_count, critters, grunt, items, mission, motion, palette, platforms, scene, scroll, slug, sound, tasks};
use crate::cycles::{branch, taken, JSR, RTS};
use crate::layout::{cutscene as L, mission as M, scroll as S, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn vel_by_pal(m: &mut impl Memory, normal: u32, pal: u32) -> u32 {
    let is_pal = m.read_u8(L::IS_PAL) == 1;
    let time = if branch(m, !is_pal) { 20 } else { 30 };
    m.spend(time);
    if is_pal { pal } else { normal }
}

/// `jsr $08EFB0`: if out of view, removed with its children.
fn culled(m: &mut impl Machine, t: u32) -> Option<Flow> {
    if grunt::gone(m, t) {
        tasks::kill_children(m, t);
        return Some(tasks::finish(m));
    }
    None
}

/// Moves with its layer's camera. Original: `$04407A`.
pub fn follow_camera(m: &mut impl Memory, t: u32) {
    m.spend(72);
    let dx = m.read_u16(L::PROP_CAMERA);
    let x = m.read_u16(t + L::X).wrapping_sub(dx);
    m.write_u16(t + L::X, x);
    let dy = m.read_u16(L::PROP_CAMERA + 2);
    let y = m.read_u16(t + L::Y).wrapping_add(dy);
    m.write_u16(t + L::Y, y);
}

fn scale_add(m: &mut impl Memory, t: u32, d: u8) -> u8 {
    let mut first = 0;
    for (k, a) in L::SCALE.into_iter().enumerate() {
        let v = m.read_u8(t + a).wrapping_add(d);
        m.write_u8(t + a, v);
        if k == 0 {
            first = v;
        }
    }
    first
}

fn scale_set(m: &mut impl Memory, t: u32, v: u8) {
    for a in L::SCALE {
        m.write_u8(t + a, v);
    }
}

// --- scene B

/// Starts the scene: sound, scenery, forced scroll and the capsule. Original:
/// `SceneB_Init_08ce64`.
pub fn scene_b(m: &mut impl Machine) -> Flow {
    m.spend(64);
    let t = m.task_register();
    sound::play(m, L::B_SOUND);
    m.write_u16(t + M::CURSOR, 0);
    m.write_u8(t + M::INDEX, L::B_MISSION);
    scene::load(m, L::B_SCENE);
    m.spend(36);
    m.write_u16(S::SEED_LATCH, L::SEED_ON);
    let v = vel_by_pal(m, L::B_START_VEL.0, L::B_START_VEL.1);
    m.write_u32(S::SEED_VEL[0], v);
    m.write_u32(S::SEED_VEL[1], 0);
    m.spend(36);
    super::hud::clear_border_tall(m);
    m.spend(88);
    sound::lock(m, true);
    tasks::spawn(m, L::CAPSULE, t);
    m.write_u8(t + L::DONE, 0);
    set_handler(m, t, L::B_STAGES[0].0);
    scene_b_stage(m, 0)
}

/// Scene frame: scroll, spawns and debug HUD.
fn scene_b_frame(m: &mut impl Machine, t: u32) {
    m.spend(JSR);
    // The scroll uses the speed set; d0/d1 are whatever the task has.
    let r = m.regs();
    scroll::frame(m, (r.d[0], r.d[1]));
    m.spend(JSR);
    mission::spawn_due(m, t, M::CAMERA_B);
    m.spend(JSR);
    mission::debug_hud(m);
}

/// Section `k`: when the camera passes its X, changes the scroll speed.
/// Original: `SceneB_Init_08ce64+$74`, `SceneB_Stage2_08cf22` …
/// `SceneB_Stage6_08d04a`.
pub fn scene_b_stage(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    scene_b_frame(m, t);
    let (_, x, normal, pal, next) = L::B_STAGES[k];
    m.spend(20 + 16);
    let go = m.read_u16(L::CAMERA_B) >= x;
    if taken(m, go, 20 + 28) {
        let v = vel_by_pal(m, normal, pal);
        m.write_u32(S::SEED_VEL[0], v);
        set_handler(m, t, next);
    }
    Flow::Return
}

/// Last section. Original: `SceneB_Tail_08d094`.
pub fn scene_b_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    scene_b_frame(m, t);
    m.spend(RTS);
    Flow::Return
}

// --- scene C (two-player ending)

/// Japanese version: banner and text panel besides the rest. Original:
/// `SceneC_Init_08d0a8`.
pub fn scene_c_jp(m: &mut impl Machine) -> Flow {
    m.spend(128);
    let t = m.task_register();
    tasks::spawn(m, L::C_BANNER, t);
    tasks::spawn(m, L::C_TEXT, t);
    sound::play(m, L::C_SOUND);
    m.write_u16(t + M::CURSOR, 0);
    m.write_u8(t + M::INDEX, L::C_MISSION);
    scene::load(m, L::C_SCENE);
    m.spend(66);
    m.write_u16(S::SEED_LATCH, L::SEED_ON);
    m.write_u32(S::SEED_VEL[0], L::B_START_VEL.0);
    m.write_u32(S::SEED_VEL[1], 0);
    scene_c_start(m, t)
}

/// Other regions. Original: `SceneC_Init_08d0a8+$52` (`$08D0FA`).
pub fn scene_c(m: &mut impl Machine) -> Flow {
    m.spend(16);
    let t = m.task_register();
    super::hud::clear_border_tall(m);
    m.spend(64);
    sound::play(m, L::C_SOUND);
    m.write_u16(t + M::CURSOR, 0);
    m.write_u8(t + M::INDEX, L::C_MISSION);
    scene::load(m, L::C_SCENE);
    m.spend(56);
    m.write_u16(S::SEED_LATCH, L::SEED_ON);
    m.write_u32(S::SEED_VEL[1], 0);
    let v = vel_by_pal(m, L::B_START_VEL.0, L::B_START_VEL.1);
    m.write_u32(S::SEED_VEL[0], v);
    scene_c_start(m, t)
}

/// Common end: locks the music, launches the capsule and goes to the loop.
fn scene_c_start(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(88);
    sound::lock(m, true);
    tasks::spawn(m, L::CAPSULE, t);
    m.write_u8(t + L::DONE, 0);
    set_handler(m, t, L::C_LOOP);
    scene_c_loop(m)
}

/// Frame of scene C (the same as B's, without sections). Original:
/// `SceneC_Init_08d0a8+$C6` (`$08D16E`).
pub fn scene_c_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    scene_b_frame(m, t);
    m.spend(RTS);
    Flow::Return
}

/// Common sprite of the banner and the panel.
fn panel_sprite(m: &mut impl Machine, t: u32, anim_script: u32, pos: (u16, u16)) {
    m.write_u16(t + L::ATTR, L::NO_ATTR);
    let f = m.read_u8(t + T::FLAGS);
    m.write_u8(t + T::FLAGS, f | L::PANEL_FLAG);
    anim::alloc_entry(m, t, L::PANEL_GFX);
    anim::start(m, t, anim_script);
    m.write_u16(t + L::X, pos.0);
    m.write_u16(t + L::Y, pos.1);
    m.write_u16(t + L::SUB, 0);
}

/// Banner: shows for a while and, when removed, clears the frame. Original:
/// `Cut_Banner_08cc66`.
pub fn banner(m: &mut impl Machine) -> Flow {
    m.spend(160);
    let t = m.task_register();
    m.write_u16(t + L::TIMER, L::BANNER_TIME);
    panel_sprite(m, t, L::BANNER_ANIM, L::BANNER_POS);
    set_handler(m, t, L::BANNER_LOOP);
    banner_loop(m)
}

/// Original: `Cut_Banner_08cc66+$3E`.
pub fn banner_loop(m: &mut impl Machine) -> Flow {
    m.spend(28);
    let t = m.task_register();
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if taken(m, n as i16 <= 0, 16) {
        super::hud::clear_border_tall(m);
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Text panel. Original: `Cut_TextPanel_08cbc6`.
pub fn text_panel(m: &mut impl Machine) -> Flow {
    m.spend(200);
    let t = m.task_register();
    m.write_u32(t + L::TEXT_ROW, L::TEXT_SCRIPT);
    panel_sprite(m, t, L::TEXT_ANIM, L::TEXT_POS);
    m.write_u16(t + L::TEXT_VRAM, L::TEXT_VRAM_START);
    set_handler(m, t, L::TEXT_LOOP);
    text_panel_loop(m)
}

/// Without an answer from the sound driver, clears the box and writes the whole
/// next row; with answer `n` (up to `$20`), writes `n` characters of the
/// current row. Original: `Cut_TextPanel_08cbc6+$4A`.
pub fn text_panel_loop(m: &mut impl Machine) -> Flow {
    m.spend(32);
    let t = m.task_register();
    anim::step(m, t);
    let n = m.read_u8(L::SOUND_REPLY);
    if !branch(m, n != 0) {
        m.spend(32);
        let (at, ch, cols, rows, _) = L::TEXT_BOX;
        super::hud::fill_rect(m, at, ch, cols, rows);
        m.spend(16);
        text_row(m, t);
        m.spend(32);
        m.write_u16(t + L::TEXT_VRAM, L::TEXT_VRAM_START);
    } else {
        m.spend(8 + 16);
        if branch(m, n > L::TEXT_MAX_TYPED) {
            return Flow::Return;
        }
        m.spend(18 + 4);
        for _ in 0..n {
            branch(m, false);
            m.spend(16);
            text_type_one(m, t);
            m.spend(18);
        }
        branch(m, true);
    }
    Flow::Return
}

/// 2×2 tile character of the fix layer at `at`.
fn text_glyph(m: &mut impl Memory, at: u16, ch: u16) {
    super::hud::put_quad(m, at, ch);
}

fn text_pal(ch: u16) -> u16 {
    if L::TEXT_PAL_ALT_GROUPS.contains(&(ch & 0x0F00)) { ch | L::TEXT_PAL_ALT } else { ch | L::TEXT_PAL }
}

/// Picks the palette of `ch`, draws it at `at` and goes back to the loop.
fn row_glyph(m: &mut impl Memory, at: u16, ch: u16) {
    m.spend(24);
    for (k, g) in L::TEXT_PAL_ALT_GROUPS.into_iter().enumerate() {
        m.spend(if k == 0 { 0 } else { 8 });
        taken(m, ch & 0x0F00 == g, 4);
    }
    m.spend(4);
    text_glyph(m, at, text_pal(ch));
    m.spend(8 + 8 + crate::cycles::BRA);
}

/// Writes the whole current row and moves on to the next. Original:
/// `Fix_TextRow_Draw_08c9a6`.
fn text_row(m: &mut impl Memory, t: u32) {
    m.spend(42);
    let mut at = L::TEXT_VRAM_START;
    let mut p = m.read_u32(t + L::TEXT_ROW);
    m.write_u32(t + L::TEXT_NEXT, p);
    if !branch(m, p != 0) {
        m.spend(16);
        return;
    }
    loop {
        m.spend(16);
        let mut ch = m.read_u16(p);
        p += 2;
        if taken(m, ch == L::TEXT_ALT, 12) {
            at = L::TEXT_VRAM_ALT;
            ch = m.read_u16(p);
            p += 2;
        }
        m.spend(8);
        if !branch(m, ch != L::TEXT_END_ROW) {
            m.spend(32);
            m.write_u32(t + L::TEXT_ROW, p);
            return;
        }
        m.spend(8);
        if !branch(m, ch != L::TEXT_END) {
            m.spend(48);
            m.write_u32(t + L::TEXT_ROW, 0);
            m.write_u32(t + L::TEXT_NEXT, 0);
            return;
        }
        m.spend(8);
        if !branch(m, ch != L::TEXT_CLEAR) {
            m.spend(10);
            continue;
        }
        row_glyph(m, at, ch);
        at = at.wrapping_add(L::TEXT_STEP);
    }
}

/// Clears the box and writes the current row again up to the first mark,
/// without moving on. Original: `Fix_TextRow_Clear_08ca5e`.
fn text_clear(m: &mut impl Memory, t: u32) {
    m.spend(32);
    let (at0, ch0, cols, _, rows) = L::TEXT_BOX;
    super::hud::fill_rect(m, at0, ch0, cols, rows);
    m.spend(26);
    let mut at = L::TEXT_VRAM_START;
    let mut p = m.read_u32(t + L::TEXT_ROW);
    if !branch(m, p != 0) {
        m.spend(16);
        return;
    }
    loop {
        let ch = m.read_u16(p);
        p += 2;
        let mark = [L::TEXT_ALT, L::TEXT_END_ROW, L::TEXT_END, L::TEXT_CLEAR].iter().any(|&k| {
            m.spend(if k == L::TEXT_ALT { 16 } else { 8 });
            !branch(m, ch != k)
        });
        if mark {
            m.spend(16);
            return;
        }
        row_glyph(m, at, ch);
        at = at.wrapping_add(L::TEXT_STEP);
    }
}

/// Writes the next character (skipping the column and clear marks). Original:
/// `Fix_TextRow_DrawOne_08cb18`.
fn text_type_one(m: &mut impl Memory, t: u32) {
    loop {
        let p = m.read_u32(t + L::TEXT_NEXT);
        m.spend(20);
        if !branch(m, p != 0) {
            m.spend(16);
            return;
        }
        let ch = m.read_u16(p);
        m.spend(32);
        let end = !branch(m, ch != L::TEXT_END_ROW) || {
            m.spend(8);
            !branch(m, ch != L::TEXT_END)
        };
        if end {
            m.spend(16);
            return;
        }
        m.spend(8);
        if !branch(m, ch != L::TEXT_ALT) {
            m.spend(46);
            m.write_u16(t + L::TEXT_VRAM, L::TEXT_VRAM_ALT);
        } else if {
            m.spend(8);
            !branch(m, ch != L::TEXT_CLEAR)
        } {
            m.spend(46);
            text_clear(m, t);
        } else {
            m.spend(44);
            let at = m.read_u16(t + L::TEXT_VRAM);
            text_glyph(m, at, ch | L::TEXT_PAL_TYPED);
            m.spend(60);
            m.write_u16(t + L::TEXT_VRAM, at.wrapping_add(L::TEXT_STEP));
            m.write_u32(t + L::TEXT_NEXT, p + 2);
            return;
        }
        let p = m.read_u32(t + L::TEXT_NEXT);
        m.write_u32(t + L::TEXT_NEXT, p + 2);
    }
}

// --- prisoner dropper

/// Falls with speed `+$99` and script `+$98`. Original: `Cut_Dropper_08ccea`.
pub fn dropper(m: &mut impl Machine) -> Flow {
    m.spend(116 + 38 + 28);
    let t = m.task_register();
    m.write_u16(t + L::ATTR, L::DROPPER_ATTR);
    let f = m.read_u8(t + T::FLAGS);
    m.write_u8(t + T::FLAGS, f | L::DROPPER_FLAG);
    let vy = u16::from(m.read_u8(t + L::PARAM_B)) << 5;
    m.write_u16(t + L::VY, vy);
    anim::alloc_entry(m, t, L::DROPPER_GFX);
    let mut k = m.read_u8(t + L::PARAM_A);
    if taken(m, k > L::DROPPER_LAST, 4) {
        k = 0;
    }
    let script = m.read_u32(L::DROPPER_SCRIPTS + u32::from(k) * 4);
    if taken(m, script != T::NIL, 16) {
        anim::start(m, t, script);
    }
    set_handler(m, t, L::DROPPER_LOOP);
    dropper_loop(m)
}

/// Has been on screen and has now left (flagged the first time it enters).
/// Original: `$08D24C`.
pub fn left_view(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16);
    let x = m.read_u16(t + L::X) as i16;
    let y = m.read_u16(t + L::Y) as i16;
    let f = m.read_u8(t + L::FLAGS2);
    if !branch(m, f & L::SEEN_BIT == 0) {
        m.spend(16);
        let out = branch(m, y > L::VIEW_Y.1) || {
            m.spend(16);
            branch(m, y < L::VIEW_Y.0)
        };
        m.spend(36);
        return out;
    }
    let inside = [x < L::VIEW_X.1, x > L::VIEW_X.0, y < L::VIEW_Y.1, y > L::VIEW_Y.0].iter().all(|&ok| {
        m.spend(16);
        !branch(m, !ok)
    });
    m.spend(if inside { 52 } else { 36 });
    if inside {
        m.write_u8(t + L::FLAGS2, f | L::SEEN_BIT);
    }
    false
}

/// Original: `Cut_Dropper_08ccea+$56`.
pub fn dropper_loop(m: &mut impl Machine) -> Flow {
    m.spend(32);
    let t = m.task_register();
    grunt::integrate_axis(m, t, 1);
    let k = m.read_u8(t + L::PARAM_A);
    let landed = m.read_u16(t + L::Y) as i16 >= L::DROPPER_FLOOR;
    let b = m.read_u8(L::KEY) == L::KEY_B;
    let waits = !branch(m, k != 0) && {
        m.spend(20);
        !branch(m, !b)
    } && {
        m.spend(16);
        !branch(m, !landed)
    };
    if waits {
        m.spend(28);
        set_handler(m, t, L::DROPPER_WAIT);
    }
    m.spend(16);
    let last = !branch(m, k != L::DROPPER_FINAL) && {
        m.spend(16);
        !branch(m, !landed)
    };
    if last {
        m.spend(40);
        m.write_u16(t + L::TIMER, L::DROPPER_FINISH_FRAMES);
        set_handler(m, t, L::DROPPER_FINISH);
    }
    m.spend(16);
    let out = left_view(m, t);
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// On the ground until the scroll reaches the end. Original:
/// `Cut_Dropper_WaitScroll_08cda0`.
pub fn dropper_wait(m: &mut impl Machine) -> Flow {
    m.spend(36);
    let t = m.task_register();
    anim::step(m, t);
    let out = m.read_u16(L::CAMERA_B) >= L::DROPPER_SCROLL_END;
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// The last one: waits, asks for the sound setting (scene C) and the fade.
/// Original: `Cut_Dropper_Finish_08cdba`.
pub fn dropper_finish(m: &mut impl Machine) -> Flow {
    m.spend(28 + 32);
    let t = m.task_register();
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if taken(m, n as i16 <= 0, 20 + 60) {
        let go = m.read_u8(L::KEY) == L::KEY_C;
        if taken(m, go, 20) {
            sound::setting(m, false, L::DROPPER_SETTING);
        }
        palette::spawn_fade(m, 0, t, L::DROPPER_FADE);
        m.write_u16(t + L::TIMER, L::DROPPER_EXIT_FRAMES);
        set_handler(m, t, L::DROPPER_EXIT);
    }
    anim::step(m, t);
    Flow::Return
}

/// When the fade ends, marks the scene as finished. Original:
/// `Cut_Dropper_Exit_08cdfc`.
pub fn dropper_exit(m: &mut impl Machine) -> Flow {
    m.spend(28);
    let t = m.task_register();
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if taken(m, n as i16 <= 0, 24) {
        m.write_u8(L::SCENE_BUSY, 0);
        return tasks::finish(m);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

// --- capsule

/// Flies in from the right. Original: `Capsule_Fly_08d3b4`.
pub fn capsule(m: &mut impl Machine) -> Flow {
    m.spend(160);
    let t = m.task_register();
    m.write_u16(t + L::ATTR, L::CAPSULE_ATTR);
    anim::alloc_entry(m, t, L::CAPSULE_GFX);
    anim::start(m, t, L::CAPSULE_ANIM_FLY);
    m.write_u8(t + L::FLIP, 1);
    m.write_u16(t + L::X, L::CAPSULE_START.0);
    m.write_u16(t + L::Y, L::CAPSULE_START.1);
    m.write_u16(t + L::SUB, 0);
    collision::snap_to_ground(m, t);
    set_handler(m, t, L::CAPSULE_FLY_LOOP);
    capsule_fly(m)
}

/// Original: `Capsule_Fly_08d3b4+$3E`.
pub fn capsule_fly(m: &mut impl Machine) -> Flow {
    m.spend(48 + 16);
    let t = m.task_register();
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let go = m.read_u16(t + L::X) as i16 <= L::CAPSULE_STOP_X;
    if taken(m, go, 64) {
        anim::start(m, t, L::CAPSULE_ANIM_DESCEND);
        set_handler(m, t, L::CAPSULE_DESCEND);
    }
    Flow::Return
}

/// Comes down; opens when the script ends (launches the light). Original:
/// `Capsule_Descend_08d41c`.
pub fn capsule_descend(m: &mut impl Machine) -> Flow {
    m.spend(32 + 16);
    let t = m.task_register();
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    if taken(m, go, 112) {
        let o = tasks::spawn(m, L::CAPSULE_OPEN, t);
        anim::copy_sprite_pos(m, t, o);
        anim::start(m, t, L::CAPSULE_ANIM_GROUND);
        set_handler(m, t, L::CAPSULE_WAIT_GROUND);
    }
    Flow::Return
}

/// On the ground until out of view; then stays still. Original:
/// `Capsule_WaitGround_08d450`.
pub fn capsule_wait_ground(m: &mut impl Machine) -> Flow {
    m.spend(52 + 16);
    let t = m.task_register();
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let go = items::out_of_view(m, t, None);
    if taken(m, go, 28) {
        set_handler(m, t, L::CAPSULE_IDLE);
    }
    Flow::Return
}

/// Original: `Capsule_WaitGround_08d450+$22` (just `rts`).
pub fn capsule_idle(m: &mut impl Machine) -> Flow {
    m.spend(16);
    Flow::Return
}

/// Light of the open capsule. Original: `Capsule_Open_08d474`.
pub fn open(m: &mut impl Machine) -> Flow {
    m.spend(216);
    let t = m.task_register();
    m.write_u8(t + L::FLIP, 0);
    m.write_u16(t + L::ATTR, L::OPEN_ATTR);
    anim::alloc_entry(m, t, L::OPEN_GFX);
    anim::start(m, t, L::OPEN_ANIM);
    let x = m.read_u16(t + L::X).wrapping_add(L::OPEN_OFS.0);
    m.write_u16(t + L::X, x);
    let y = m.read_u16(t + L::Y).wrapping_add(L::OPEN_OFS.1);
    m.write_u16(t + L::Y, y);
    scale_set(m, t, 0xFF);
    m.write_u8(t + L::OUT_SCALE_STEP, 0);
    m.write_u16(t + L::VX, L::OPEN_VX);
    m.write_u16(t + L::TIMER, L::OPEN_FRAMES);
    set_handler(m, t, L::OPEN_FLASH);
    Flow::Return
}

/// Flash: after a few frames shrinks and grows. Original:
/// `Capsule_Flash_08d4c6`.
pub fn open_flash(m: &mut impl Machine) -> Flow {
    m.spend(60 + 16);
    let t = m.task_register();
    grunt::integrate_axis(m, t, 0);
    anim::step(m, t);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if taken(m, n as i16 <= 0, 88) {
        scale_set(m, t, L::FLASH_SCALE);
        anim::start(m, t, L::FLASH_ANIM);
        set_handler(m, t, L::FADE_IN);
    }
    Flow::Return
}

/// Grows to normal size as it advances. Original: `Capsule_FadeIn_08d4fe`.
pub fn fade_in(m: &mut impl Machine) -> Flow {
    m.spend(40 + 48 + 16);
    let t = m.task_register();
    let full = scale_add(m, t, L::SCALE_STEP) >= L::SCALE_FULL;
    if taken(m, full, 24) {
        scale_set(m, t, L::SCALE_FULL);
    }
    grunt::integrate_axis(m, t, 0);
    anim::step(m, t);
    let go = m.read_u16(t + L::X) as i16 >= L::FADE_IN_STOP_X;
    if taken(m, go, 28) {
        set_handler(m, t, L::GLOW_UP);
    }
    Flow::Return
}

/// If the scroll has reached the end of the scene, goes to its exit. Original:
/// `$08D804`.
pub fn glow_exit(m: &mut impl Memory, t: u32) {
    m.spend(16);
    for (key, x, next) in L::GLOW_EXITS {
        m.spend(20);
        let here = m.read_u8(L::KEY) == key;
        let go = !branch(m, !here) && {
            m.spend(20);
            let far = m.read_u16(L::CAMERA_B) >= x;
            !branch(m, !far)
        };
        if go {
            m.spend(28);
            set_handler(m, t, next);
        }
    }
}

/// Crece. Original: `Capsule_GlowUp_08d5a8`.
pub fn glow_up(m: &mut impl Machine) -> Flow {
    m.spend(40 + 48);
    let t = m.task_register();
    let go = scale_add(m, t, L::SCALE_STEP) >= L::SCALE_MAX;
    if taken(m, go, 28) {
        set_handler(m, t, L::GLOW);
    }
    anim::step(m, t);
    glow_exit(m, t);
    Flow::Return
}

/// Original: `Capsule_Glow_08d538`.
pub fn glow(m: &mut impl Machine) -> Flow {
    m.spend(64);
    let t = m.task_register();
    anim::start(m, t, L::GLOW_ANIM);
    set_handler(m, t, L::GLOW_LOOP);
    glow_loop(m)
}

/// Original: `Capsule_Glow_08d538+$12`.
pub fn glow_loop(m: &mut impl Machine) -> Flow {
    m.spend(16 + 16);
    let t = m.task_register();
    let go = anim::step(m, t);
    if taken(m, go, 28) {
        set_handler(m, t, L::GLOW_DOWN);
    }
    Flow::Return
}

/// Encoge. Original: `Capsule_GlowDown_08d55c`.
pub fn glow_down(m: &mut impl Machine) -> Flow {
    m.spend(40 + 48);
    let t = m.task_register();
    let go = scale_add(m, t, L::SCALE_STEP.wrapping_neg()) <= L::SCALE_FULL;
    if taken(m, go, 28) {
        set_handler(m, t, L::GLOW2);
    }
    glow_exit(m, t);
    anim::step(m, t);
    Flow::Return
}

/// Original: `Capsule_Glow2_08d580`.
pub fn glow2(m: &mut impl Machine) -> Flow {
    m.spend(64);
    let t = m.task_register();
    anim::start(m, t, L::GLOW2_ANIM);
    set_handler(m, t, L::GLOW2_LOOP);
    glow2_loop(m)
}

/// Original: `Capsule_Glow2_08d580+$12`.
pub fn glow2_loop(m: &mut impl Machine) -> Flow {
    m.spend(16 + 32);
    let t = m.task_register();
    let go = anim::step(m, t);
    if taken(m, go, 28) {
        set_handler(m, t, L::GLOW_UP);
    }
    glow_exit(m, t);
    Flow::Return
}

/// Fades (the scale drops to a minimum) until the camera reaches the end; then
/// falls. Original: `Capsule_DimWaitScroll_08d774`.
pub fn dim(m: &mut impl Machine) -> Flow {
    m.spend(40 + 36 + 16);
    let t = m.task_register();
    let s = m.read_u8(t + L::SCALE[0]).wrapping_sub(L::DIM_STEP);
    m.write_u8(t + L::SCALE[0], s);
    let s2 = m.read_u8(t + L::SCALE[1]).wrapping_sub(L::DIM_STEP);
    m.write_u8(t + L::SCALE[1], s2);
    if taken(m, s < L::DIM_FLOOR, 24) {
        m.write_u8(t + L::SCALE[0], L::DIM_FLOOR);
        m.write_u8(t + L::SCALE[1], L::DIM_FLOOR);
    }
    anim::step(m, t);
    let go = m.read_u16(L::CAMERA_B) >= L::DIM_UNTIL_X;
    if taken(m, go, 64) {
        m.write_u16(t + L::VX, L::DROP_VX);
        m.write_u16(t + L::VY, L::DROP_VY);
        m.write_u16(t + L::ACC_Y, L::DROP_AY);
        set_handler(m, t, L::DROP);
    }
    Flow::Return
}

/// Falls with the scene until it touches ground; then waits to disappear.
/// Original: `Capsule_FallToGround_08d7be`.
pub fn drop(m: &mut impl Machine) -> Flow {
    m.spend(32 + 32);
    let t = m.task_register();
    // The collision row is the `d4` the task enters with (the original does not
    // set it).
    let row = m.regs().d[4] as u16;
    platforms::move_with_scene(m, t);
    let go = motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row));
    if taken(m, go, 40) {
        m.write_u16(t + L::TIMER, L::VANISH_TIME);
        set_handler(m, t, L::VANISH);
    }
    anim::step(m, t);
    Flow::Return
}

/// Counts down on the ground and ends. Original: `Capsule_Vanish_08d7e2`.
pub fn vanish(m: &mut impl Machine) -> Flow {
    m.spend(28);
    let t = m.task_register();
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if taken(m, n as i16 <= 0, 8) {
        return tasks::finish(m);
    }
    m.spend(48);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    Flow::Return
}

// --- mission exit

/// Pushes the scroll with its speed (which increases) and shrinks; once small,
/// launches the final flash. Original: `MissionEnd_ScrollOut_08d670`.
pub fn scroll_out(m: &mut impl Machine) -> Flow {
    m.spend(140);
    let t = m.task_register();
    m.write_u8(t + L::OUT_SCALE_STEP, 0);
    for k in 0..2 {
        m.write_u32(t + L::OUT_VEL[k], L::OUT_VEL_INIT[k]);
        m.write_u32(t + L::OUT_ACC[k], 0);
    }
    anim::start(m, t, L::OUT_ANIM);
    set_handler(m, t, L::OUT_LOOP);
    scroll_out_loop(m)
}

/// Sets scroll speed `k` and increases it. Original: `$08CCC6` / `$08CCD8`.
pub fn push_scroll(m: &mut impl Memory, t: u32, k: usize) {
    m.spend(80);
    let v = m.read_u32(t + L::OUT_VEL[k]);
    m.write_u32(S::SEED_VEL[k], v);
    let a = m.read_u32(t + L::OUT_ACC[k]);
    m.write_u32(t + L::OUT_VEL[k], v.wrapping_add(a));
}

/// Original: `MissionEnd_ScrollOut_08d670+$38`.
pub fn scroll_out_loop(m: &mut impl Machine) -> Flow {
    m.spend(48);
    let t = m.task_register();
    push_scroll(m, t, 0);
    push_scroll(m, t, 1);
    if let Some(f) = culled(m, t) {
        return f;
    }
    m.spend(16);
    let small = m.read_u8(t + L::SCALE[0]) < L::OUT_MIN_SCALE;
    if !branch(m, small) {
        m.spend(46 + 32);
        let d = m.read_u8(t + L::OUT_SCALE_STEP);
        scale_add(m, t, d);
        anim::step(m, t);
        return Flow::Return;
    }
    m.spend(56);
    let o = tasks::spawn(m, L::END_FLASH, t);
    anim::copy_sprite_pos(m, t, o);
    tasks::finish(m)
}

/// Final flash. Original: `MissionEnd_Flash_08d6ec`.
pub fn end_flash(m: &mut impl Machine) -> Flow {
    m.spend(96);
    let t = m.task_register();
    anim::alloc_entry(m, t, L::END_FLASH_GFX);
    anim::start(m, t, L::END_FLASH_ANIM);
    m.write_u16(t + L::TIMER, L::END_FLASH_FRAMES);
    set_handler(m, t, L::END_FLASH_LOOP);
    end_flash_loop(m)
}

/// Original: `MissionEnd_Flash_08d6ec+$22`.
pub fn end_flash_loop(m: &mut impl Machine) -> Flow {
    m.spend(44 + 16);
    let t = m.task_register();
    follow_camera(m, t);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if taken(m, n as i16 <= 0, 28) {
        set_handler(m, t, L::END_SPAWN);
    }
    Flow::Return
}

/// When the script ends leaves a prop and the last dropper. Original:
/// `MissionEnd_SpawnDropper_08d72a`.
pub fn end_spawn(m: &mut impl Machine) -> Flow {
    m.spend(32);
    let t = m.task_register();
    follow_camera(m, t);
    let over = anim::step(m, t);
    if branch(m, !over) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(136);
    let o = tasks::spawn(m, L::CAM_PROP_189, t);
    anim::copy_sprite_pos(m, t, o);
    let d = tasks::spawn(m, L::DROPPER, t);
    m.write_u8(d + L::PARAM_A, L::END_DROPPER_PARAMS.0);
    m.write_u8(d + L::PARAM_B, L::END_DROPPER_PARAMS.1);
    m.write_u16(d + L::X, L::END_DROPPER_POS.0);
    m.write_u16(d + L::Y, L::END_DROPPER_POS.1);
    tasks::finish(m)
}

// --- props

/// Prop that follows its layer's camera until it leaves by one side. Original:
/// `CamProp_Tmpl189_08edc6` (`k` = 0) y `CamProp_Tmpl190_08edd6`.
pub fn cam_prop(m: &mut impl Machine, k: usize) -> Flow {
    m.spend([46, 36][k] + 60);
    let t = m.task_register();
    anim::start(m, t, L::CAM_PROP_ANIMS[k]);
    m.write_u16(t + L::ATTR, 0);
    anim::alloc_entry(m, t, L::PROP_GFX);
    set_handler(m, t, L::CAM_PROP_LOOP);
    cam_prop_loop(m)
}

/// Original: `CamProp_Tmpl190_08edd6+$22`.
pub fn cam_prop_loop(m: &mut impl Machine) -> Flow {
    m.spend(32);
    let t = m.task_register();
    follow_camera(m, t);
    let out = critters::out_x(m, t);
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Prop fixed to the scenery. Original: `Static_Tmpl188_08ed82`.
pub fn static_prop(m: &mut impl Machine) -> Flow {
    m.spend(112);
    let t = m.task_register();
    m.write_u16(t + L::ATTR, 0);
    grunt::facing_from_param(m, t);
    anim::alloc_entry(m, t, L::STATIC_GFX);
    anim::start(m, t, L::STATIC_ANIM);
    set_handler(m, t, L::STATIC_LOOP);
    static_prop_loop(m)
}

/// Original: `Static_Tmpl188_08ed82+$26`.
pub fn static_prop_loop(m: &mut impl Machine) -> Flow {
    m.spend(32);
    let t = m.task_register();
    platforms::move_with_scene(m, t);
    let out = critters::out_x(m, t);
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Object thrown upwards that falls and stays on the ground. Original:
/// `Lob_Tmpl191_08ee16`.
pub fn lob(m: &mut impl Machine) -> Flow {
    m.spend(176);
    let t = m.task_register();
    grunt::facing_from_param(m, t);
    grunt::vel_x_from_param(m, t);
    let vy = (u16::from(m.read_u8(t + L::PARAM_B)) << 5).wrapping_neg();
    m.write_u16(t + L::VY, vy);
    m.write_u16(t + L::ATTR, 0);
    anim::alloc_entry(m, t, L::PROP_GFX);
    anim::start(m, t, L::LOB_ANIM);
    set_handler(m, t, L::LOB_LOOP);
    lob_loop(m)
}

/// Original: `Lob_Tmpl191_08ee16+$38`.
pub fn lob_loop(m: &mut impl Machine) -> Flow {
    m.spend(32 + 16);
    let t = m.task_register();
    grunt::integrate(m, t);
    let go = m.read_u16(t + L::Y) as i16 <= L::LOB_FLOOR;
    if taken(m, go, 64) {
        anim::start(m, t, L::LOB_LAND_ANIM);
        set_handler(m, t, L::LOB_LANDED);
    }
    if let Some(f) = culled(m, t) {
        return f;
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// On the ground: follows the camera and ends with its script. Original:
/// `Lob_Landed_08ee7a`.
pub fn lob_landed(m: &mut impl Machine) -> Flow {
    m.spend(32);
    let t = m.task_register();
    follow_camera(m, t);
    if let Some(f) = culled(m, t) {
        return f;
    }
    m.spend(16);
    let over = anim::step(m, t);
    if taken(m, over, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Cut fade: big sign for `FADE_TIME` frames; then covers it, marks the scene
/// as finished and is removed. Original: `Cut_Fade_08c956`.
pub fn cut_fade(m: &mut impl Machine) -> Flow {
    m.spend(56);
    let t = m.task_register();
    m.write_u16(t + L::FADE_TIMER, L::FADE_TIME);
    continue_count::big_text(m, L::FADE_AT, L::FADE_TEXTS[0], L::FADE_PAL);
    m.spend(28);
    set_handler(m, t, L::FADE_LOOP);
    cut_fade_loop(m)
}

/// Original: `Cut_Fade_08c956` (`$08C976`).
pub fn cut_fade_loop(m: &mut impl Machine) -> Flow {
    m.spend(28);
    let t = m.task_register();
    let v = m.read_u16(t + L::FADE_TIMER).wrapping_sub(1);
    m.write_u16(t + L::FADE_TIMER, v);
    if branch(m, v as i16 >= 0) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(60);
    m.write_u8(L::FADE_SCENE_BUSY, 0);
    continue_count::big_text(m, L::FADE_AT, L::FADE_TEXTS[1], L::FADE_PAL);
    m.spend(8);
    tasks::finish(m)
}

// --- end of mission marker

/// Follows the scene and animates (`jsr $02783A; jsr $028D70`).
fn scene_step(m: &mut impl Machine, t: u32) {
    platforms::move_with_scene(m, t);
    anim::step(m, t);
}

/// End of mission marker: changes script when the camera reaches two fixed
/// positions and, at the end, raises the scroll and releases the last dropper.
/// Original: `MissionEnd_Marker_08d842`.
pub fn end_marker(m: &mut impl Machine) -> Flow {
    m.spend(36);
    let t = m.task_register();
    m.write_u16(t + L::X, L::END_MARKER_POS.0);
    m.write_u16(t + L::Y, L::END_MARKER_POS.1);
    m.write_u16(t + 0x26, 0);
    end_marker_placed(m)
}

/// Template 156: placed from its record. Original:
/// `MissionEnd_Marker_08d842+$10`.
pub fn end_marker_placed(m: &mut impl Machine) -> Flow {
    m.spend(84);
    let t = m.task_register();
    anim::alloc_entry(m, t, L::END_MARKER_GFX);
    anim::start(m, t, L::END_MARKER_ANIMS[0]);
    set_handler(m, t, L::END_MARKER_LOOP);
    end_marker_loop(m)
}

/// Original: `MissionEnd_Marker_08d842+$2C`.
pub fn end_marker_loop(m: &mut impl Machine) -> Flow {
    m.spend(20 + 48);
    let t = m.task_register();
    let go = m.read_u16(L::END_MARKER_PROGRESS) >= L::END_MARKER_AT[0];
    if taken(m, go, 64) {
        anim::start(m, t, L::END_MARKER_ANIMS[1]);
        set_handler(m, t, L::END_MARKER_2);
    }
    scene_step(m, t);
    Flow::Return
}

/// Original: `MissionEnd_Marker2_08d89a`.
pub fn end_marker2(m: &mut impl Machine) -> Flow {
    m.spend(20 + 48);
    let t = m.task_register();
    let go = m.read_u16(L::END_MARKER_PROGRESS) >= L::END_MARKER_AT[1];
    if taken(m, go, 64) {
        anim::start(m, t, L::END_MARKER_ANIMS[2]);
        set_handler(m, t, L::END_MARKER_3);
    }
    scene_step(m, t);
    Flow::Return
}

/// When the script ends starts raising the scroll. Original:
/// `MissionEnd_Marker3_08d8c6`.
pub fn end_marker3(m: &mut impl Machine) -> Flow {
    m.spend(32 + 16);
    let t = m.task_register();
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    if taken(m, go, 72) {
        m.write_u16(t + L::TIMER, L::END_MARKER_UP_FRAMES);
        m.write_u32(t + L::OUT_VEL[1], L::END_MARKER_UP_VEL);
        m.write_u32(t + L::OUT_ACC[1], 0);
        set_handler(m, t, L::END_MARKER_UP);
    }
    Flow::Return
}

/// Raises the scroll to the stopping camera Y. Original:
/// `MissionEnd_ScrollUp_08d8f4`.
pub fn end_marker_up(m: &mut impl Machine) -> Flow {
    m.spend(20 + 64);
    let t = m.task_register();
    let go = m.read_u16(L::END_MARKER_CAMERA_Y) <= L::END_MARKER_STOP_Y;
    if taken(m, go, 92) {
        m.write_u16(t + L::TIMER, L::END_MARKER_WAIT);
        m.write_u32(S::SEED_VEL[1], 0);
        m.write_u32(t + L::OUT_VEL[1], 0);
        m.write_u32(t + L::OUT_ACC[1], 0);
        set_handler(m, t, L::END_MARKER_WAIT_STATE);
    }
    push_scroll(m, t, 1);
    scene_step(m, t);
    Flow::Return
}

/// Waits and releases the final dropper. Original: `MissionEnd_Wait_08d938`.
pub fn end_marker_wait(m: &mut impl Machine) -> Flow {
    m.spend(28 + 48);
    let t = m.task_register();
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if taken(m, n as i16 <= 0, 128) {
        let d = tasks::spawn(m, L::DROPPER, t);
        m.write_u8(d + L::PARAM_A, L::END_MARKER_DROPPER.0);
        m.write_u8(d + L::PARAM_B, L::END_MARKER_DROPPER.1);
        m.write_u16(d + L::X, L::END_MARKER_DROPPER_POS.0);
        m.write_u16(d + L::Y, L::END_MARKER_DROPPER_POS.1);
        m.write_u32(S::SEED_VEL[1], 0);
        set_handler(m, t, L::END_MARKER_IDLE);
    }
    scene_step(m, t);
    Flow::Return
}

/// Original: `MissionEnd_Idle_08d986`.
pub fn end_marker_idle(m: &mut impl Machine) -> Flow {
    m.spend(48);
    let t = m.task_register();
    scene_step(m, t);
    Flow::Return
}

// --- cutscene object

/// Object that moves vertically for `+$99` frames and is removed. Original:
/// `Cut_Item_08ce1e`.
pub fn cut_item(m: &mut impl Machine) -> Flow {
    m.spend(112);
    let t = m.task_register();
    m.write_u16(t + L::ATTR, L::CUT_ITEM_ATTR);
    let f = m.read_u8(t + 0x12);
    m.write_u8(t + 0x12, f | L::CUT_ITEM_FLAG);
    anim::alloc_entry(m, t, L::CUT_ITEM_GFX);
    anim::start(m, t, L::CUT_ITEM_ANIM);
    set_handler(m, t, L::CUT_ITEM_LOOP);
    cut_item_loop(m)
}

/// Original: `Cut_Item_08ce1e+$28`.
pub fn cut_item_loop(m: &mut impl Machine) -> Flow {
    m.spend(28);
    let t = m.task_register();
    grunt::integrate_axis(m, t, 1);
    let n = m.read_u8(t + L::PARAM_B).wrapping_sub(1);
    m.write_u8(t + L::PARAM_B, n);
    if taken(m, n == 0, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    let f = grunt::cull_jsr(m, L::CUT_ITEM_CULL_RET);
    if f != Flow::Return {
        return f;
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

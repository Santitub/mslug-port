//! Attract mode tasks after the game: the white flash (fades to cyan, then to
//! white, and tells the scene) and the reload of scene C with its two fades.
//! Original: `Fade_WhiteFlash_Task_046608`, `Fade_WhiteFlash_Done_046664`,
//! `SceneC_Load_Task_046682`, `SceneC_Load_Spawn2_0466b4`,
//! `SceneC_Load_Finish_0466da`
//! (`asm/enemies/vehicles/enemy46_drops_banners_046260.s`).

use crate::cycles::branch;
use super::{palette, scene, scroll, sound, tasks};
use crate::layout::{attract as L, task as T};
use crate::mem::{Flow, Machine, Memory};

/// Counts down the timer `+$70`; `true` when it reaches 0 (or less). Otherwise
/// it also counts the caller's `rts`.
fn countdown(m: &mut impl Memory, t: u32) -> bool {
    m.spend(28);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if branch(m, (n as i16) > 0) {
        m.spend(16);
        return false;
    }
    true
}

/// Starts the flash: fades to cyan and waits. Original:
/// `Fade_WhiteFlash_Task_046608`.
pub fn white_flash(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    palette::spawn_to_color(m, t, L::FLASH_COLORS[0], L::FLASH_FRAMES);
    m.write_u8(L::MISSION_FLAG_B1, 0xFF);
    m.write_u16(t + L::TIMER, L::FLASH_WAIT);
    m.write_u32(t + T::HANDLER, L::WHITE_FLASH_LOOP);
    white_flash_loop(m)
}

/// When the wait ends, fades to white. Original:
/// `Fade_WhiteFlash_Task_046608+$2A`.
pub fn white_flash_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if !countdown(m, t) {
        return Flow::Return;
    }
    m.spend(88);
    palette::spawn_to_color(m, t, L::FLASH_COLORS[1], L::FLASH_FRAMES);
    m.write_u16(t + L::TIMER, L::FLASH_DONE_WAIT);
    m.write_u32(t + T::HANDLER, L::WHITE_FLASH_DONE);
    Flow::Return
}

/// After the white, tells its creator (`+$21` = 0) and ends. Original:
/// `Fade_WhiteFlash_Done_046664`.
pub fn white_flash_done(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if !countdown(m, t) {
        return Flow::Return;
    }
    m.spend(36);
    let owner = m.read_u32(t + T::OWNER);
    m.write_u8(owner + L::FLASH_PENDING, 0);
    tasks::finish(m)
}

/// Reloads scene C (sound reset, first scroll frame) and fades in from white.
/// Original: `SceneC_Load_Task_046682`.
pub fn scene_c(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36);
    sound::reset(m);
    scene::load(m, L::SCENE_C);
    m.spend(24);
    scroll::frame(m, (0, 0));
    m.spend(76);
    let (kind, param) = L::SCENE_C_FADES[0];
    palette::spawn_fade(m, kind, t, param);
    m.write_u16(t + L::TIMER, L::SCENE_C_WAITS[0]);
    m.write_u32(t + T::HANDLER, L::SCENE_C_FADE);
    Flow::Return
}

/// After a while, the second fade. Original: `SceneC_Load_Spawn2_0466b4`.
pub fn scene_c_fade(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if !countdown(m, t) {
        return Flow::Return;
    }
    m.spend(76);
    let (kind, param) = L::SCENE_C_FADES[1];
    palette::spawn_fade(m, kind, t, param);
    m.write_u16(t + L::TIMER, L::SCENE_C_WAITS[1]);
    m.write_u32(t + T::HANDLER, L::SCENE_C_FINISH);
    Flow::Return
}

/// Marks the scene as finished and ends. Original: `SceneC_Load_Finish_0466da`.
pub fn scene_c_finish(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    if !countdown(m, t) {
        return Flow::Return;
    }
    m.spend(24);
    m.write_u8(crate::layout::script::SCENE_BUSY, 0);
    tasks::finish(m)
}

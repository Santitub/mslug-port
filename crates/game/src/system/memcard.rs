//! Message scene at the end of the tutorial and the memory card load dialog:
//! with a card, asks whether to load (yes / no, with a time limit); without
//! one, clears the stored high scores and ends.
//!
//! Original: `BootScr_Message_Prepare_001416`, `BootScr_Message_WaitRun_001438`
//! (`asm/boot/`), `$0981FC`, `$05162C`, `$05164A`, `$044236`,
//! `MemCard_LoadDialog_Init_098288`, `MemCard_LoadDialog_Run_098308`,
//! `MemCard_Dialog_ClearAndExit_0983b0`, `MemCard_Dialog_ExitDelay_0983f6`,
//! `MemCard_BiosRead_098578`, `Fix_DrawGlyphList_09820e` and
//! `Input_EdgePressedPlayers_098232`
//! (`asm/frontend/hiscore_memcard_options_09773c.s`).
//!
//! Also the save scene at the end of the game: with a card, asks whether to
//! save ("no" by default) and writes it through the BIOS. Original:
//! `BootScr_MemCardSave_001526`, `BootScr_WaitHudDirty_001544` (`asm/boot/`),
//! `MemCard_DetectAndSave_051660`, `MemCard_Detect_09826e`,
//! `MemCard_SaveDialog_Init_09840c`, `MemCard_SaveDialog_Run_098482`,
//! `MemCard_BiosWrite_0985ca` and `MemCard_BiosCreate_09866a`.

use super::{hud, scene, script, scroll, tasks};
use crate::cycles::{branch, taken, BRA, BSR, JSR, RTS};
use crate::layout::{bios, memcard as L};
use crate::mem::{Machine, Memory};
use crate::Flow;

/// Preparation of the message scene. Original:
/// `BootScr_Message_Prepare_001416`.
pub fn prepare(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    m.call(bios::FIX_CLEAR);
    m.spend(JSR);
    hud::clear_border(m);
    m.write_u8(L::MESSAGE_INDEX, 0);
    m.spend(16 + JSR);
    copy_start_keys(m);
    m.spend(JSR);
    spawn_dialog(m);
    m.spend(BRA);
    script::next(m)
}

/// Waits for the dialog to end while moving the background scene. Original:
/// `BootScr_Message_WaitRun_001438`.
pub fn wait(m: &mut impl Machine) -> Flow {
    m.spend(BSR);
    hud::draw(m);
    m.spend(16);
    let busy = m.read_u8(L::BUSY) != 0;
    if branch(m, busy) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(JSR);
    idle_backdrop(m);
    m.spend(BRA);
    script::next(m)
}

/// Copies the BIOS start buttons. Original: `$0981FC`.
pub fn copy_start_keys(m: &mut impl Memory) {
    for k in 0..2 {
        let v = m.read_u8(L::START_KEYS_SRC + k);
        m.write_u8(L::START_KEYS + k, v);
    }
    m.spend(20 + 20 + 12 + 12 + RTS);
}

/// Creates the dialog (marks the scene busy). Original: `$05162C`.
pub fn spawn_dialog(m: &mut impl Machine) {
    m.spend(84);
    m.write_u8(L::BUSY, 1);
    let parent = m.task_register();
    let d = tasks::spawn(m, L::DIALOG, parent);
    m.write_u32(d + L::EXTRA, L::DIALOG_EXTRA);
}

/// Extra routine of the dialog: loads the background scene. Original:
/// `$05164A`.
pub fn backdrop(m: &mut impl Machine) {
    m.spend(50);
    scene::load_descriptor(m, L::BACKDROP);
    m.spend(16);
    scroll::frame(m, (0, 0));
}

/// Still scene after the dialog. Original: `$044236`.
pub fn idle_backdrop(m: &mut impl Machine) {
    m.spend(46);
    scene::load_descriptor(m, L::BACKDROP_IDLE);
    m.spend(16);
    scroll::frame(m, (0, 0));
}

/// Calls BIOS routine `routine` with the same stack frame as the original
/// (return address, 15 saved registers and `extra` more bytes): the BIOS stores
/// the stack pointer in its RAM.
fn call_bios(m: &mut impl Machine, routine: u32, extra: u32) {
    let r = m.regs();
    let sp = m.stack_pointer();
    m.set_stack_pointer(sp - L::CARD_FRAME - extra);
    m.call(routine);
    m.set_stack_pointer(sp);
    m.set_regs(r);
}

/// Prepares a card command (game mode, no option).
fn card_command(m: &mut impl Memory, command: u8) {
    m.write_u8(L::CARD_COMMAND, command);
    m.write_u16(L::CARD_MODE, L::CARD_MODE_GAME);
    m.write_u8(L::CARD_OPTION, 0);
}

/// Reads the memory card into `SAVE`. Returns whether it failed (no card or no
/// data on it). Original: `MemCard_BiosRead_098578` (C = error).
pub fn read(m: &mut impl Machine) -> bool {
    m.spend(136 + 56);
    card_command(m, L::CARD_READ);
    m.write_u32(L::CARD_BUFFER, L::SAVE);
    m.write_u16(L::CARD_SIZE, L::SAVE_LEN);
    call_bios(m, bios::CARD, 0);
    let failed = m.read_u8(L::CARD_ERROR) != 0;
    branch(m, !failed);
    failed
}

/// Creates the game's file on the card. Original: `MemCard_BiosCreate_09866a`.
pub fn create(m: &mut impl Machine) {
    m.spend(120);
    card_command(m, L::CARD_CREATE);
    call_bios(m, bios::CARD, 0);
}

/// Writes `SAVE` (preceded by the file name) to the card. Returns whether it
/// failed: then the error is still to be shown ([`show_error`]). Original:
/// start of `MemCard_BiosWrite_0985ca`.
fn write(m: &mut impl Machine) -> bool {
    m.spend(272);
    card_command(m, L::CARD_WRITE);
    for k in 0..L::FILE_NAME_LEN {
        let b = m.read_u8(L::FILE_NAME + k);
        m.write_u8(L::SAVE + k, b);
    }
    m.write_u32(L::CARD_BUFFER, L::SAVE);
    m.write_u16(L::CARD_SIZE, L::SAVE_LEN);
    call_bios(m, bios::CARD, 0);
    let ok = m.read_u8(L::CARD_ERROR) == 0;
    if branch(m, ok) {
        m.spend(56);
        return false;
    }
    true
}

/// Clears the screen and goes to the BIOS error screen, which waits for the
/// vblanks and the player (and can format the card). Leaves the stack like the
/// original: the return of the save (`ret`), the registers and the error mode.
/// At the end goes on in [`after_error`].
fn show_error(m: &mut impl Machine, ret: u32) -> Flow {
    m.spend(4 + 4 + 4 + 4 + JSR);
    hud::fill_rect(m, L::FIX_ORIGIN, L::BLANK, L::BG_SIZE.0, L::BG_SIZE.1);
    m.spend(22 + 16 + JSR);
    let r = m.regs();
    let mut sp = m.stack_pointer().wrapping_sub(L::CARD_FRAME);
    m.write_u32(sp + L::SAVED_REGS, ret);
    for (i, v) in r.d.iter().chain(r.a.iter()).enumerate() {
        m.write_u32(sp + i as u32 * 4, *v);
    }
    sp = sp.wrapping_sub(L::CARD_ERROR_FRAME);
    let mode = m.read_u8(L::CARD_ERROR_MODE);
    m.write_u8(sp, mode);
    m.write_u8(L::CARD_ERROR_MODE, 0);
    m.set_stack_pointer(sp);
    Flow::Call { routine: bios::CARD_ERROR, then: L::AFTER_ERROR }
}

/// The save as a routine (C = error). Original: `MemCard_BiosWrite_0985ca`.
pub fn write_routine(m: &mut impl Machine) -> Flow {
    // The return address is already on the stack.
    let sp = m.stack_pointer();
    let ret = m.read_u32(sp);
    m.set_stack_pointer(sp.wrapping_add(4));
    let failed = write(m);
    if failed {
        return show_error(m, ret);
    }
    m.set_stack_pointer(sp);
    let mut r = m.regs();
    r.carry = false;
    m.set_regs(r);
    Flow::Return
}

/// Return from the BIOS error screen: restores the mode and the registers and
/// says whether it still fails (C). Original: `MemCard_BiosWrite_0985ca+$7C`.
pub fn after_error(m: &mut impl Machine) -> Flow {
    m.spend(36 + 56);
    let mut sp = m.stack_pointer();
    let mode = m.read_u8(sp);
    m.write_u8(L::CARD_ERROR_MODE, mode);
    sp = sp.wrapping_add(L::CARD_ERROR_FRAME);
    let failed = m.read_u8(L::CARD_ERROR) != 0;
    branch(m, !failed);
    let mut r = m.regs();
    for (i, v) in r.d.iter_mut().chain(r.a.iter_mut()).enumerate() {
        *v = m.read_u32(sp + i as u32 * 4);
    }
    r.carry = failed;
    m.set_regs(r);
    m.set_stack_pointer(sp.wrapping_add(L::SAVED_REGS));
    Flow::Return
}

fn has_card(m: &mut impl Memory) -> bool {
    m.read_u8(L::CARD_STATUS) & L::CARD_ABSENT == 0
}

/// Is there a card in the slot? Original: `MemCard_Detect_09826e` (C = yes).
pub fn present(m: &mut impl Memory) -> bool {
    m.spend(24 + 36);
    let there = has_card(m);
    branch(m, there)
}

/// Writes a list of glyphs (2 × 2 tiles each, ended by `GLYPH_END`) from `at`.
/// Returns where it ends (position and list after the mark). Original:
/// `Fix_DrawGlyphList_09820e`.
pub fn draw_glyphs(m: &mut impl Memory, mut at: u16, list: u32) -> (u16, u32) {
    let mut p = list;
    loop {
        let g = m.read_u16(p);
        m.spend(16);
        if branch(m, g == L::GLYPH_END) {
            m.spend(16);
            return (at, p + 2);
        }
        m.spend(38);
        hud::fill_tiles(m, at, g, 2, 2);
        m.spend(30);
        at = at.wrapping_add(L::GLYPH_STEP);
        p += 2;
    }
}

/// Start buttons just pressed by the active players (1 or 2). Original:
/// `Input_EdgePressedPlayers_098232`.
pub fn pressed_keys(m: &mut impl Memory, t: u32) -> u8 {
    m.spend(32);
    let mut now = 0u8;
    for p in 0..2 {
        let plays = m.read_u8(L::START_KEYS + p).wrapping_sub(1) < 2;
        if taken(m, plays, 16) {
            now |= m.read_u8(L::PLAYER_KEYS[p as usize]);
        }
    }
    m.spend(28 + 48);
    let before = m.read_u8(t + L::KEYS);
    m.write_u8(t + L::KEYS, now);
    now & (now ^ before)
}

/// No card: clears the stored high scores and ends.
fn clear_and_exit(m: &mut impl Machine) -> Flow {
    for k in L::SAVE_SCORES {
        m.write_u8(L::SAVE + k, 0);
    }
    exit(m)
}

fn exit(m: &mut impl Machine) -> Flow {
    m.spend(24);
    m.write_u8(L::BUSY, 0);
    tasks::finish(m)
}

/// Entry of the load dialog. Original: `MemCard_LoadDialog_Init_098288`.
pub fn dialog(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let failed = read(m);
    if branch(m, failed) {
        m.spend(126);
        return clear_and_exit(m);
    }
    let extra = m.read_u32(t + L::EXTRA);
    m.spend(22);
    taken(m, extra != 0, 16);
    if extra == L::DIALOG_EXTRA {
        backdrop(m);
    } else if extra != 0 {
        let mut r = m.regs();
        m.call_original(extra, &mut r);
    }
    m.spend(4 + 4 + 4 + 4 + JSR);
    hud::fill_rect(m, L::FIX_ORIGIN, L::BLANK, L::BG_SIZE.0, L::BG_SIZE.1);
    for (at, text) in L::TEXTS {
        m.spend(4 + 16 + BSR);
        draw_glyphs(m, at, text);
    }
    m.write_u16(t + L::CHOICE, 0);
    m.spend(12 + JSR);
    pressed_keys(m, t);
    m.write_u16(t + L::TIMER, L::TIMEOUT);
    m.write_u32(t + crate::layout::task::HANDLER, L::RUN);
    m.spend(12 + 16 + 12 + RTS);
    Flow::Return
}

/// Question: blinking cursor, up/down picks, A or the time limit confirms;
/// "yes" reads the card and reports. Original: `MemCard_LoadDialog_Run_098308`.
pub fn dialog_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let choice = m.read_u16(t + L::CHOICE);
    for (k, at) in L::CURSORS.into_iter().enumerate() {
        let i = u32::from((choice.wrapping_add(k as u16)) & 1) * 2;
        let g = m.read_u16(L::CURSOR_GLYPHS + i);
        m.spend(if k == 0 { 82 } else { 86 });
        hud::fill_tiles(m, at, g, 2, 2);
    }
    m.spend(12);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if !branch(m, n == 0) {
        m.spend(26);
        let keys = pressed_keys(m, t);
        if !branch(m, keys & L::KEY_A != 0) {
            m.spend(8);
            if taken(m, keys & L::KEY_UP != 0, 12) {
                m.write_u16(t + L::CHOICE, 0);
            }
            m.spend(8);
            if taken(m, keys & L::KEY_DOWN != 0, 12) {
                m.write_u16(t + L::CHOICE, 1);
            }
            m.spend(16);
            return Flow::Return;
        }
    }
    m.spend(4 + 4 + 4 + 4 + JSR);
    hud::fill_rect(m, L::PROMPT, L::BLANK, L::PROMPT_SIZE.0, L::PROMPT_SIZE.1);
    m.spend(12);
    let no = m.read_u16(t + L::CHOICE) != 0;
    if branch(m, no) || {
        m.spend(16);
        let failed = read(m);
        !branch(m, !failed)
    } {
        m.spend(126);
        return clear_and_exit(m);
    }
    m.spend(4 + 16 + BSR);
    draw_glyphs(m, L::DONE_TEXT.0, L::DONE_TEXT.1);
    m.write_u16(t + L::TIMER, L::DONE_DELAY);
    m.write_u32(t + crate::layout::task::HANDLER, L::EXIT_DELAY);
    m.spend(12 + 16 + 12 + RTS);
    Flow::Return
}

/// Wait after loading, and ends. Original: `MemCard_Dialog_ExitDelay_0983f6`.
pub fn exit_delay(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    m.spend(12);
    if !branch(m, n != 0) {
        return exit(m);
    }
    m.spend(16);
    Flow::Return
}

/// Save scene at the end of the game: clears the screen, marks the scene busy
/// and, with a card, opens the dialog. Original: `BootScr_MemCardSave_001526`.
pub fn save_scene(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    m.call(bios::FIX_CLEAR);
    m.spend(JSR);
    hud::clear_border(m);
    m.write_u8(L::BUSY, 1);
    m.spend(16 + JSR);
    detect_and_save(m);
    m.spend(BRA);
    script::next(m)
}

/// Waits for the save dialog to end. Original: `BootScr_WaitHudDirty_001544`.
pub fn save_scene_wait(m: &mut impl Machine) -> Flow {
    m.spend(BSR);
    hud::draw(m);
    m.spend(16);
    let done = m.read_u8(L::BUSY) == 0;
    if branch(m, done) {
        return script::next(m);
    }
    m.spend(16);
    Flow::Return
}

/// With a card: loads the background scene, marks the data as pending and
/// launches the save dialog (which it returns); without one, the scene is
/// already over. Original: `MemCard_DetectAndSave_051660`.
pub fn detect_and_save(m: &mut impl Machine) -> Option<u32> {
    m.spend(16);
    let there = present(m);
    if !branch(m, there) {
        m.spend(26 + 16);
        m.write_u8(L::BUSY, 0);
        return None;
    }
    m.spend(32);
    m.write_u8(L::BUSY, 1);
    backdrop(m);
    m.spend(52 + 16);
    m.write_u8(L::SAVE_PENDING, 0xFF);
    let parent = m.task_register();
    Some(tasks::spawn(m, L::SAVE_DIALOG, parent))
}

/// Entry of the save dialog: without a card it ends; otherwise draws the
/// question with "no" selected and a time limit; the question starts running on
/// the next frame. Original: `MemCard_SaveDialog_Init_09840c`.
pub fn save_dialog(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let there = has_card(m);
    m.spend(16 + 8);
    if !branch(m, there) {
        m.spend(10);
        return exit(m);
    }
    m.spend(4 + 4 + 4 + 4 + JSR);
    hud::fill_rect(m, L::FIX_ORIGIN, L::BLANK, L::BG_SIZE.0, L::BG_SIZE.1);
    for (at, text) in L::SAVE_TEXTS {
        m.spend(4 + 16 + BSR);
        draw_glyphs(m, at, text);
    }
    m.write_u16(t + L::CHOICE, L::SAVE_CHOICE);
    m.write_u16(t + L::TIMER, L::TIMEOUT);
    // Unlike the load one, the loop starts on the next frame.
    m.write_u32(t + crate::layout::task::HANDLER, L::SAVE_RUN);
    m.spend(12 + 12 + 16 + 12 + RTS);
    Flow::Return
}

/// Save question: like the load one; "yes" opens the slot, creates the file,
/// writes it and reports. Original: `MemCard_SaveDialog_Run_098482`.
pub fn save_dialog_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let choice = m.read_u16(t + L::CHOICE);
    for ((at, c), prep) in L::CURSORS.into_iter().zip([choice, choice ^ 1]).zip([74, 82]) {
        let g = m.read_u16(L::CURSOR_GLYPHS + u32::from(c) * 2);
        m.spend(prep);
        hud::fill_tiles(m, at, g, 2, 2);
    }
    m.spend(12);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if !branch(m, n == 0) {
        m.spend(26);
        let keys = pressed_keys(m, t);
        if !branch(m, keys & L::KEY_A != 0) {
            m.spend(8);
            if taken(m, keys & L::KEY_UP != 0, 12) {
                m.write_u16(t + L::CHOICE, 0);
            }
            m.spend(8);
            if taken(m, keys & L::KEY_DOWN != 0, 12) {
                m.write_u16(t + L::CHOICE, 1);
            }
            m.spend(16);
            return Flow::Return;
        }
    }
    m.spend(4 + 4 + 4 + 4 + JSR);
    hud::fill_rect(m, L::PROMPT, L::BLANK, L::PROMPT_SIZE.0, L::PROMPT_SIZE.1);
    m.spend(12);
    let no = m.read_u16(t + L::CHOICE) != 0;
    if branch(m, no) {
        return exit(m);
    }
    m.spend(96);
    for r in L::CARD_UNLOCK {
        m.write_u8(r, 0);
    }
    create(m);
    if write(m) {
        return show_error(m, L::SAVED);
    }
    saved(m, false)
}

/// Return from the save in the save question (`C` = error): reports or, if it
/// failed, ends. Original: `MemCard_SaveDialog_Run_098482+$C2`.
pub fn saved_routine(m: &mut impl Machine) -> Flow {
    let failed = m.regs().carry;
    saved(m, failed)
}

fn saved(m: &mut impl Machine, failed: bool) -> Flow {
    let t = m.task_register();
    if branch(m, failed) {
        return exit(m);
    }
    m.spend(4 + 16 + BSR);
    draw_glyphs(m, L::SAVE_DONE_TEXT.0, L::SAVE_DONE_TEXT.1);
    m.write_u16(t + L::TIMER, L::DONE_DELAY);
    m.write_u32(t + crate::layout::task::HANDLER, L::SAVE_DELAY);
    m.spend(12 + 16 + 12);
    exit_delay(m)
}

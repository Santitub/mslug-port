//! Game ending: signs typed letter by letter ("MISSION ALL OVER", "PEACE
//! FOREVER"), their sweep to the left, each player's results panel (continues
//! and prisoners with rolling digits, score and high score entry), the sequence
//! that chains them and the ring of lights that turns behind.
//!
//! Original: `Ending_*`, `Result_*`, `EndingOrbit_*` (`$0593FA`–`$059BCC`), in
//! `asm/mission/result_ending_gunner_walker_05934e.s`, and `BigText_Typewriter`
//! (`$04737E`) in `asm/enemies/enemy46_drops_banners_046260.s`.

use super::{anim, continue_count, hiscore, hud, manual_icons, palette, player_hud, rng, sound, tasks, trig, turret, video};
use crate::cycles::{branch, dbra_step, BRA, BSR, JSR, RTS};
use crate::layout::{ending as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// `jsr $5B6` + `jmp $518`: kills the children and is removed.
fn exit(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

/// Kills the children and is removed. Original: `Ending_Exit_0594ba`,
/// `Ending_PeaceExit_059bc6` y `Jsr5B6ThenJmpScheduler_*`.
pub fn quit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    exit(m, t)
}

/// Sets the wait counter and goes on to its loop in the same frame.
fn wait(m: &mut impl Machine, t: u32, frames: u16, lp: u32, next: u32) -> Flow {
    m.spend(40);
    m.write_u16(t + L::COUNTER, frames);
    set_handler(m, t, lp);
    wait_loop(m, next)
}

/// Wait: when the count ends goes to `next`. Original: the `subq.w #1,$30(a6)`
/// / `bne` loops of the sequence and panels.
pub fn wait_loop(m: &mut impl Machine, next: u32) -> Flow {
    let t = m.task_register();
    let c = m.read_u16(t + L::COUNTER).wrapping_sub(1);
    m.write_u16(t + L::COUNTER, c);
    m.spend(12);
    if !branch(m, c != 0) {
        m.spend(28);
        set_handler(m, t, next);
    }
    m.spend(RTS);
    Flow::Return
}

/// Waits until it has no children left and goes to `next`. Original: the
/// `jsr $6F0` / `bcs` loops of the sequence.
pub fn children_loop(m: &mut impl Machine, next: u32) -> Flow {
    let t = m.task_register();
    m.spend(16 + 56);
    let busy = tasks::has_children(m, t);
    if !branch(m, busy) {
        m.spend(28);
        set_handler(m, t, next);
    }
    m.spend(RTS);
    Flow::Return
}

// --- typewriter

/// Sign typed letter by letter (every `TW_DELAY` + 1 frames). Original:
/// `BigText_Typewriter_04737e`.
pub fn typewriter(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let d = m.read_u16(t + L::TW_DELAY);
    m.write_u16(t + L::TW_RELOAD, d);
    set_handler(m, t, L::TYPEWRITER_LOOP);
    typewriter_loop(m)
}

/// Original: `BigText_Typewriter_04737e+$C`.
pub fn typewriter_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let d = m.read_u16(t + L::TW_DELAY) as i16;
    if !branch(m, d <= 0) {
        m.spend(28);
        m.write_u16(t + L::TW_DELAY, (d - 1) as u16);
        return Flow::Return;
    }
    m.spend(52);
    let r = m.read_u16(t + L::TW_RELOAD);
    m.write_u16(t + L::TW_DELAY, r);
    let p = m.read_u32(t + L::TW_TEXT);
    let end = m.read_u8(p) == L::TW_END;
    if !branch(m, !end) {
        return exit(m, t);
    }
    let at = m.read_u16(t + L::TW_AT);
    m.spend(18);
    if !branch(m, at >= L::TW_AREA.0) {
        return exit(m, t);
    }
    m.spend(6);
    if !branch(m, at <= L::TW_AREA.1) {
        return exit(m, t);
    }
    typewriter_glyph(m, t);
    Flow::Return
}

/// Original: `BigText_Typewriter_0473ec`.
pub fn typewriter_glyph(m: &mut impl Memory, t: u32) {
    m.spend(76);
    let p = m.read_u32(t + L::TW_TEXT);
    let c = m.read_u8(p);
    let at = m.read_u16(t + L::TW_AT);
    let pal = m.read_u8(t + L::TW_PALETTE);
    continue_count::big_glyph(m, at, u16::from(c), u16::from(pal));
    m.write_u32(t + L::TW_TEXT, p + 1);
    m.write_u16(t + L::TW_AT, at.wrapping_add(L::TW_STEP));
}

/// Launches the child typewriter with sign `k` of `LINES`.
fn spawn_line(m: &mut impl Memory, t: u32, k: usize) {
    let (at, text, _, _) = L::LINES[k];
    let o = tasks::spawn(m, L::TYPEWRITER, t);
    m.write_u16(o + L::TW_AT, at);
    m.write_u32(o + L::TW_TEXT, text);
    m.write_u16(o + L::TW_DELAY, 1);
    m.write_u8(o + L::TW_PALETTE, L::TW_PALETTE_INIT);
}

/// Types sign `k` and, when done, goes on to the next. Original:
/// `Ending_ShowMission_0593fa`, `Ending_ShowAll_05943a`,
/// `Ending_ShowOver_05947a`, `Ending_ShowPeaceForever_059b86`.
pub fn show_line(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(120);
    spawn_line(m, t, k);
    set_handler(m, t, L::LINES[k].2);
    children_loop(m, L::LINES[k].3)
}

/// Wait before "PEACE FOREVER". Original: `Ending_PeaceWait_059b6a`.
pub fn peace_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    wait(m, t, L::PEACE_FRAMES, L::PEACE_WAIT_LOOP, L::PEACE_SHOW)
}

// --- sweep

/// Moves the three signs left one column per frame. Original:
/// `Ending_WipeAllOver_0594c6`.
pub fn wipe(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + L::WIPE_COLUMN, L::WIPE_FROM);
    set_handler(m, t, L::WIPE_LOOP);
    wipe_loop(m)
}

fn wipe_row(m: &mut impl Memory, t: u32, row: u16, text: u32) {
    let col = m.read_u16(t + L::WIPE_COLUMN);
    let at = (row << 5).wrapping_add(col).wrapping_add(L::WIPE_BASE);
    continue_count::big_text(m, at, text, L::WIPE_PALETTE);
}

/// Original: `Ending_WipeAllOver_0594c6+$C`.
pub fn wipe_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    for (row, text) in L::WIPE_ROWS.into_iter().zip(L::WIPE_BLANKS) {
        m.spend(68);
        wipe_row(m, t, row, text);
    }
    m.spend(12);
    let c = m.read_u16(t + L::WIPE_COLUMN).wrapping_sub(1);
    m.write_u16(t + L::WIPE_COLUMN, c);
    for (row, text) in L::WIPE_ROWS.into_iter().zip(L::WIPE_TEXTS) {
        m.spend(68);
        wipe_row(m, t, row, text);
    }
    m.spend(16);
    if !branch(m, c != L::WIPE_UNTIL) {
        return exit(m, t);
    }
    m.spend(RTS);
    Flow::Return
}

// --- cifras

/// `n` digits (bytes of `src`) from `at`, with leading zeros blank except the
/// last one. Original: `Result_DrawDigits_0595ae` (d0, a0, d7).
pub fn draw_digits(m: &mut impl Memory, at: u16, src: u32, n: u32) {
    m.spend(4 + BRA);
    let mut shown = 0u8;
    let mut at = at;
    for k in 0..n {
        m.spend(dbra_step(k, n + 1));
        let d = m.read_u8(src + k);
        shown = put_digit(m, at, d, shown, k + 1 == n);
        at = at.wrapping_add(L::DIGIT_STEP);
    }
    m.spend(dbra_step(n, n + 1) + RTS);
}

/// A digit (blank if none but 0 has come out yet and it is not the last).
/// Returns the "already showing" flag.
fn put_digit(m: &mut impl Memory, at: u16, d: u8, shown: u8, last: bool) -> u8 {
    m.spend(16);
    let before = if branch(m, !last) {
        shown
    } else {
        m.spend(4);
        0xFF
    };
    let shown = before | d;
    m.spend(24);
    let ch = if branch(m, shown == 0) {
        m.spend(4);
        L::DIGIT_BLANK
    } else {
        m.spend(8);
        u16::from(d) + L::DIGIT_BASE
    };
    hud::put_then(m, at, ch, 4 + 8);
    hud::put_then(m, at.wrapping_add(1), ch.wrapping_add(L::DIGIT_LOW), if shown == 0 { 0 } else { BRA } + 28);
    shown
}

/// Three-digit number from `at`. Original: `Result_DrawDigits_0595ae+$64`.
pub fn draw_number(m: &mut impl Memory, at: u16, v: u8) {
    // Three `divu` and, like [`draw_digits`], the three-digit loop.
    m.spend(130 + 3 * 140 + 4 + BRA);
    let mut shown = 0u8;
    let mut at = at;
    for (k, d) in [v / 100 % 10, v / 10 % 10, v % 10].into_iter().enumerate() {
        m.spend(dbra_step(k as u32, 4));
        shown = put_digit(m, at, d, shown, k == 2);
        at = at.wrapping_add(L::DIGIT_STEP);
    }
    m.spend(dbra_step(3, 4) + RTS + 12 + RTS);
}

/// Ticking of the rolling digits (one of every four frames). Original:
/// `Result_TickSound_05964e`.
pub fn tick_sound(m: &mut impl Memory, t: u32) {
    let skip = m.read_u8(t + L::COUNTER) & L::TICK_MASK != 0;
    m.spend(20);
    if !branch(m, skip) {
        m.spend(20);
        sound::play(m, L::TICK_SOUND);
    }
    m.spend(RTS);
}

/// Icons (words up to `ICON_END`) from `at`.
/// Original: `$047888`.
pub fn draw_icons(m: &mut impl Memory, at: u16, list: u32, pal: u16) {
    m.spend(12);
    let (mut at, mut p) = (at, list);
    loop {
        let c = m.read_u16(p);
        p += 2;
        m.spend(16);
        if branch(m, c == L::ICON_END) {
            m.spend(RTS);
            return;
        }
        m.spend(24);
        manual_icons::glyph(m, at, c, pal);
        m.spend(26);
        at = at.wrapping_add(L::ICON_STEP);
    }
}

// --- results panel

fn base(m: &mut impl Memory, t: u32, ofs: u16) -> u16 {
    ofs.wrapping_add(m.read_u16(t + L::BASE))
}

/// Panel of player `+$98` (if playing): name and wait. Original:
/// `Result_PlayerPanel_Init_059666`.
pub fn panel(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let p = usize::from(m.read_u8(t + L::PLAYER) != 0);
    branch(m, p != 0);
    m.spend(20);
    let playing = m.read_u8(L::PLAYING[p]) == 1;
    if !branch(m, playing) {
        return exit(m, t);
    }
    m.spend([78, 68][p] + 24);
    branch(m, p != 0);
    m.spend([26, 16][p] + 40);
    m.write_u32(t + L::SCORE, L::SCORES[p]);
    let c = m.read_u8(L::CONTINUES_SRC[p]);
    m.write_u8(t + L::CONTINUES, c);
    let n = m.read_u8(L::PRISONERS_SRC[p]);
    m.write_u8(t + L::PRISONERS, n);
    m.write_u16(t + L::BASE, L::BASES[p]);
    let at = base(m, t, L::NAME_AT);
    player_hud::draw_big_text(m, at, L::NAMES[p], L::TEXT_PALETTE);
    wait(m, t, 0xF, L::PANEL_WAIT1, L::CONTINUE_LABEL_STATE)
}

/// Continues sign. Original: `Result_PrintContinueLabel_059722`.
pub fn continue_label(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    let at = base(m, t, L::CONTINUE_AT);
    player_hud::draw_big_text(m, at, L::CONTINUE_LABEL, L::TEXT_PALETTE);
    wait(m, t, 8, L::PANEL_WAIT2, L::ROLL_CONTINUES)
}

/// Digits that roll at random until they settle on `value`.
fn roll(m: &mut impl Machine, t: u32, at: u16, value: u32, next: u32) -> Flow {
    m.spend(30);
    tick_sound(m, t);
    let c = m.read_u8(t + L::COUNTER).wrapping_sub(1);
    m.write_u8(t + L::COUNTER, c);
    let v = if branch(m, c == 0) {
        m.spend(40);
        set_handler(m, t, next);
        m.read_u8(t + value)
    } else {
        m.spend(30);
        rng::next(m).0 as u8
    };
    m.spend(30);
    let at = base(m, t, at);
    draw_number(m, at, v);
    Flow::Return
}

/// Original: `Result_RollContinues_059756`.
pub fn roll_continues(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u8(t + L::COUNTER, L::ROLL_FRAMES);
    set_handler(m, t, L::ROLL_CONTINUES_LOOP);
    roll_continues_loop(m)
}

/// Original: `Result_RollContinues_059756+$C`.
pub fn roll_continues_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    roll(m, t, L::CONTINUE_NUM_AT, L::CONTINUES, L::PANEL_WAIT3)
}

/// Original: `Result_Wait15_059794`.
pub fn panel_wait3(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    wait(m, t, 0xF, L::PANEL_WAIT3_LOOP, L::PRISONER_LABEL_STATE)
}

/// Prisoners sign: with icons or text depending on the region. Original:
/// `Result_PrintPrisonerLabel_0597b0`.
pub fn prisoner_label(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let at = base(m, t, L::PRISONER_AT);
    let text = m.read_u8(L::BIOS_REGION) != 0;
    if !branch(m, text) {
        m.spend(66);
        draw_icons(m, at, L::PRISONER_ICONS, L::PRISONER_ICONS_PALETTE);
    } else {
        m.spend(56);
        hud::draw_text(m, at, L::PRISONER_TEXT, L::PRISONER_TEXT_ATTR);
    }
    wait(m, t, 8, L::PANEL_WAIT4, L::ROLL_PRISONERS)
}

/// Original: `Result_RollPrisoners_05980a`.
pub fn roll_prisoners(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u8(t + L::COUNTER, L::ROLL_FRAMES);
    set_handler(m, t, L::ROLL_PRISONERS_LOOP);
    roll_prisoners_loop(m)
}

/// Original: `Result_RollPrisoners_05980a+$C`.
pub fn roll_prisoners_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    roll(m, t, L::PRISONER_NUM_AT, L::PRISONERS, L::PANEL_WAIT5)
}

/// Original: `Result_Wait15_B_059848`.
pub fn panel_wait5(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    wait(m, t, 0xF, L::PANEL_WAIT5_LOOP, L::SCORE_STATE)
}

/// Original: `Result_PrintScore_059864`.
pub fn score(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(4 + 16 + 16 + 4 + JSR);
    let at = base(m, t, L::SCORE_AT);
    player_hud::draw_big_text(m, at, L::SCORE_LABEL, L::TEXT_PALETTE);
    m.spend(4 + 4 + 12 + 16 + 4 + BSR);
    let at = base(m, t, L::SCORE_NUM_AT);
    let src = m.read_u32(t + L::SCORE);
    draw_digits(m, at, src, L::SCORE_DIGITS);
    wait(m, t, 0x1E, L::PANEL_WAIT6, L::HISCORE_STATE)
}

/// High score entry; ends when it closes. Original:
/// `Result_HiScoreEntry_0598ae`.
pub fn hiscore_entry(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u8(t + L::PENDING, 0xFF);
    // The original computes the packed score and does not use it
    // (`HiScore_TryEnter` computes it again).
    let s = m.read_u32(t + L::SCORE);
    hiscore::packed_score(m, s);
    let vram = L::ENTRY_AT.wrapping_add(m.read_u16(t + L::BASE) as i16 as u32);
    let p = usize::from(m.read_u8(t + L::PLAYER) != 0);
    branch(m, p != 0);
    m.spend([26, 16][p] + 28);
    hiscore::try_enter(m, t, p, vram);
    set_handler(m, t, L::HISCORE_LOOP);
    hiscore_loop(m)
}

/// Original: `Result_HiScoreEntry_0598ae+$38`.
pub fn hiscore_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let open = m.read_u8(t + L::PENDING) != 0;
    if !branch(m, open) {
        return exit(m, t);
    }
    m.spend(RTS);
    Flow::Return
}

// --- sequence

/// Turns on the ring of lights, loads its palettes, fades and sounds; then
/// waits. Original: `Ending_SpawnOrbitFx_0598fc`.
pub fn start(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(150);
    tasks::spawn(m, L::ORBIT_PARENT, L::ORBIT_OWNER);
    video::load_high_entries(m, L::ORBIT_PALETTES);
    palette::spawn_fade(m, 1, t, L::ORBIT_FADE_PARAM);
    sound::play(m, L::ORBIT_SOUND);
    wait(m, t, 0x1E, L::SEQ_WAIT1, L::SEQ_SHOW)
}

/// Launches child `child` and waits for it to end.
fn spawn_and_wait(m: &mut impl Machine, child: u32, lp: u32, next: u32) -> Flow {
    let t = m.task_register();
    m.spend(60);
    tasks::spawn(m, child, t);
    set_handler(m, t, lp);
    children_loop(m, next)
}

/// Original: `Ending_Seq_ShowMission_05994a`.
pub fn seq_show(m: &mut impl Machine) -> Flow {
    spawn_and_wait(m, L::SHOW_MISSION, L::SEQ_SHOW_LOOP, L::SEQ_WAIT2)
}

/// Original: `Ending_Seq_Wait30_05996c`.
pub fn seq_wait2(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    wait(m, t, 0x1E, L::SEQ_WAIT2_LOOP, L::SEQ_WIPE)
}

/// Original: `Ending_Seq_Wipe_059988`.
pub fn seq_wipe(m: &mut impl Machine) -> Flow {
    spawn_and_wait(m, L::WIPE, L::SEQ_WIPE_LOOP, L::SEQ_WAIT3)
}

/// Original: `Ending_Seq_Wait15_0599aa`.
pub fn seq_wait3(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    wait(m, t, 0xF, L::SEQ_WAIT3_LOOP, L::SEQ_PANEL1)
}

/// Player 1's panel and, four frames later, player 2's. Original:
/// `Ending_Seq_PanelP1_0599c6`.
pub fn seq_panel1(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    let o = tasks::spawn(m, L::PANEL, t);
    m.write_u8(o + L::PLAYER, 0);
    wait(m, t, 4, L::SEQ_PANEL1_LOOP, L::SEQ_PANEL2)
}

/// Original: `Ending_Seq_PanelP2_0599f2`.
pub fn seq_panel2(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    let o = tasks::spawn(m, L::PANEL, t);
    m.write_u8(o + L::PLAYER, 1);
    set_handler(m, t, L::SEQ_PANEL2_LOOP);
    children_loop(m, L::SEQ_FADE_A)
}

/// Sound setting and long wait. Original: `Ending_Seq_FadeA0_059a1a`.
pub fn seq_fade_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    // The original loads `$A0` in d1 but `Sound_Push0A` reads d0: whatever the
    // scheduler left on entering the task.
    let v = m.regs().d[0] as u8;
    sound::setting(m, false, v);
    wait(m, t, L::SEQ_FADE_A_FRAMES, L::SEQ_FADE_A_LOOP, L::SEQ_FADE_B)
}

/// Fade and sound setting. Original: `Ending_Seq_Fade40_059a40`.
pub fn seq_fade_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    palette::spawn_fade(m, 0, t, L::SEQ_FADE_PARAM);
    sound::setting(m, false, L::SEQ_FADE_B_SETTING);
    wait(m, t, L::SEQ_FADE_B_FRAMES, L::SEQ_FADE_B_LOOP, L::SEQ_DONE)
}

/// Tells its owner and ends. Original: `Ending_Seq_Done_059a70`.
pub fn seq_done(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let o = m.read_u32(t + T::OWNER);
    m.write_u8(o + L::SEQ_DONE_FLAG, 0xFF);
    exit(m, t)
}

// --- ring of lights

/// Four lights spread around the angle; the ring turns. Original:
/// `EndingOrbit_Parent_059a86`.
pub fn orbit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(312);
    for (script, angle, flip) in L::ORBIT_CHILDREN {
        let o = tasks::spawn(m, L::ORBIT_CHILD, t);
        if flip {
            let f = m.read_u8(o + L::ORBIT_FLIP);
            m.write_u8(o + L::ORBIT_FLIP, f | 1);
        }
        m.write_u32(o + L::ORBIT_SCRIPT, script);
        m.write_u16(o + L::ORBIT_ANGLE, angle);
    }
    m.write_u16(t + L::ORBIT_ANGLE, L::ORBIT_START);
    set_handler(m, t, L::ORBIT_LOOP);
    orbit_loop(m)
}

/// Original: `EndingOrbit_Parent_059a86+$78`.
pub fn orbit_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let a = m.read_u16(t + L::ORBIT_ANGLE).wrapping_sub(L::ORBIT_SPEED);
    m.write_u16(t + L::ORBIT_ANGLE, a);
    Flow::Return
}

/// Original: `EndingOrbit_Child_059b06`.
pub fn orbit_child(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    anim::alloc_entry(m, t, L::ORBIT_GFX);
    m.write_u16(t + L::ORBIT_ZOOM, L::ORBIT_ZOOM_INIT);
    set_handler(m, t, L::ORBIT_CHILD_LOOP);
    orbit_child_loop(m)
}

/// Places the light at its angle (only on the front half) and draws it.
/// Original: `EndingOrbit_Child_059b06+$16`.
pub fn orbit_child_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    let o = m.read_u32(t + T::OWNER);
    let a = m.read_u16(o + L::ORBIT_ANGLE).wrapping_add(m.read_u16(t + L::ORBIT_ANGLE));
    if branch(m, a & 0x8000 != 0) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(128 + RTS);
    let a = a >> 8;
    let (_, y) = trig::polar(m, a, L::ORBIT_DEPTH_R);
    m.write_u8(t + L::ORBIT_DEPTH, y as u8);
    let (x, _) = trig::polar(m, a, L::ORBIT_X_R);
    m.write_u16(t + L::ORBIT_X, (x as u16).wrapping_add(L::ORBIT_X_CENTER));
    turret::draw(m, t);
    Flow::Return
}

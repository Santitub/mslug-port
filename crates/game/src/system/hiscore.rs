//! High score entry at the end of the game: packs the player's score, finds its
//! rank, shifts the ones below, writes it with a blank name and launches the
//! name entry task.
//!
//! Original: `HiScore_DrawHeaderA_097a48`, `HiScore_DrawHeaderB_097a54`,
//! `HiScore_TryEnter_P1_097a60`, `HiScore_TryEnter_P2_097a72`,
//! `HiScore_InsertScore_097aaa`, `HiScore_RankOfPlayer_098176` and the packing
//! at `$051AA4` (`asm/frontend/hiscore_memcard_options_09773c.s`).
//!
//! Also the table screen: logo that fades in, headers and the ten rows (rank,
//! score and name), one at a time or all at once. Original:
//! `HiScore_Tpl_Loader_0977ea`, `HiScore_Tpl_Common_097816`,
//! `HiScore_WaitLogo_097852` and its states, `HiScore_Logo_FadeIn_09794c`,
//! `HiScore_Logo_Static_097962`, `HiScore_DrawHeaders_0979f8`,
//! `HiScore_DrawRow_097b74` and `$097C02`.
//!
//! And the name task: enter it at the end of the game (letter by letter, with
//! "end", time limit and censorship) or make it blink in its row. Original:
//! `NameEntry_InitRow_097cc4`, `NameEntry_InitStandalone_097d24`,
//! `NameEntry_Run_097d78`, `NameEntry_Finish_098052`, `NameEntry_Blink_09806a`,
//! `NameEntry_ClearRow_0980ec`, `HiScore_DrawNameChars_097c5c`,
//! `NameEntry_CensorName_098144` and `HiScore_FindPlayerRow_0981ae`.

use super::{anim, hud, rng, scene, scroll, tasks};
use crate::cycles::{branch, dbra, dbra_step, taken, BRA, JSR, RTS};
use crate::layout::{hiscore as L, task as T};
use crate::mem::{Flow, Machine, Memory};

/// Packs the 8-digit score (one per byte) of `score` into 4 BCD bytes, also
/// left in `PACKED`. Original: `$051AA4` (with `$051862`).
pub fn packed_score(m: &mut impl Memory, score: u32) -> u32 {
    m.spend(114 + 184);
    let mut v = 0u32;
    for i in 0..4 {
        let hi = m.read_u8(score + 2 * i);
        let lo = m.read_u8(score + 2 * i + 1);
        let b = (hi << 4) | lo;
        m.write_u8(L::PACKED + i, b);
        v = (v << 8) | u32::from(b);
    }
    v
}

/// Address of entry `k` of the table.
fn entry(k: u32) -> u32 {
    L::TABLE + k * L::ENTRY_LEN
}

/// Rank of player `player` (1 or 2) in the table: that of their first entry or,
/// if none, one more than the last one's. Also returns the entry consulted.
/// Original: `HiScore_RankOfPlayer_098176`.
pub fn rank_of_player(m: &mut impl Memory, player: u8) -> (u8, u32) {
    m.spend(24);
    for k in 0..L::ENTRIES {
        let e = entry(k);
        m.spend(8);
        let here = m.read_u8(e + L::E_PLAYER) == player;
        if branch(m, here) {
            m.spend(36);
            return (m.read_u8(e + L::E_RANK), e);
        }
        m.spend(20);
        branch(m, k + 1 != L::ENTRIES);
    }
    m.spend(48);
    let e = entry(L::ENTRIES - 1);
    (m.read_u8(e + L::E_RANK).wrapping_add(1), e)
}

/// Puts score `score` of player `player` (1 or 2) into the table if it is high
/// enough: those below go down a place (their rank rises unless tied with the
/// new one) and the new one gets a blank name. Returns whether it got in. `t`
/// is the calling task: for each entry that already belongs to the player, the
/// original clears the first byte of the task (not the entry's). Original:
/// `HiScore_InsertScore_097aaa`.
pub fn insert_score(m: &mut impl Memory, t: u32, score: u32, player: u8) -> bool {
    m.spend(44);
    for k in 0..L::ENTRIES {
        m.spend(8 + 8);
        let mine = m.read_u8(entry(k) + L::E_PLAYER) == player;
        if taken(m, mine, 8) {
            m.write_u8(t, 0);
        }
    }
    m.spend(dbra(L::ENTRIES) + 28);
    // From the bottom: how many do not beat the new one (signed comparison).
    let mut below = 0;
    let mut pos = L::ENTRIES as i32 - 1;
    loop {
        m.spend(18);
        let less = (score as i32) < (m.read_u32(entry(pos as u32) + L::E_SCORE) as i32);
        if branch(m, less) {
            break;
        }
        below += 1;
        pos -= 1;
        m.spend(12);
        if branch(m, pos < 0) {
            break;
        }
        m.spend(10);
    }
    m.spend(4);
    if branch(m, below == 0) {
        m.spend(56);
        return false;
    }
    m.spend(4 + 172);
    if taken(m, below > 1, 8) {
        let mut src = L::ENTRIES as i32 - 2;
        while src != pos {
            let (d, s) = (entry(src as u32 + 1), entry(src as u32));
            let p = m.read_u8(s + L::E_PLAYER);
            m.write_u8(d + L::E_PLAYER, p);
            let mut rank = m.read_u8(s + L::E_RANK);
            let sc = m.read_u32(s + L::E_SCORE);
            m.spend(56 + 138);
            if taken(m, sc != score, 4) {
                rank = rank.wrapping_add(1);
            }
            m.write_u8(d + L::E_RANK, rank);
            m.write_u32(d + L::E_SCORE, sc);
            for f in L::E_NAME {
                let w = m.read_u16(s + f);
                m.write_u16(d + f, w);
            }
            src -= 1;
            branch(m, src != pos);
        }
    }
    let e = entry((pos + 1) as u32);
    m.write_u8(e + L::E_PLAYER, player);
    m.write_u32(e + L::E_SCORE, score);
    let (rank, _) = rank_of_player(m, player);
    m.write_u8(e + L::E_RANK, rank);
    for f in L::E_NAME {
        m.write_u16(e + f, L::NAME_BLANK);
    }
    true
}

/// Tries to put player `p` (0 or 1) into the table from task `t`: if it gets
/// in, launches the name task at position `vram` on the fix layer and returns
/// it; otherwise clears `t`'s `+$21`. Also returns the packed score. Original:
/// `HiScore_TryEnter_P1_097a60` / `HiScore_TryEnter_P2_097a72`.
pub fn try_enter(m: &mut impl Memory, t: u32, p: usize, vram: u32) -> (u32, Option<u32>) {
    m.spend([50, 40][p] + 16);
    let score = packed_score(m, L::SCORES[p]);
    let player = p as u8 + 1;
    let entered = insert_score(m, t, score, player);
    if branch(m, !entered) {
        m.spend(28);
        m.write_u8(t + L::PENDING, 0);
        return (score, None);
    }
    m.spend(116);
    let o = tasks::spawn(m, L::NAME_ENTRY, t);
    m.write_u32(o + L::NE_VRAM, vram);
    m.write_u16(o + L::NE_PLAYER, u16::from(player));
    (score, Some(o))
}

/// Entry of player `p` with the position of their header. Original:
/// `HiScore_DrawHeaderA_097a48` / `HiScore_DrawHeaderB_097a54`.
pub fn enter(m: &mut impl Memory, t: u32, p: usize) -> (u32, Option<u32>) {
    m.spend(36);
    try_enter(m, t, p, L::HEADER_VRAM[p])
}

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Adds one to counter `+$70`; `true` if it has reached `n`. Counts the branch.
fn tick(m: &mut impl Memory, t: u32, n: i16) -> bool {
    let c = m.read_u16(t + L::TIMER).wrapping_add(1);
    m.write_u16(t + L::TIMER, c);
    !branch(m, (c as i16) < n)
}

/// High score table screen: launches the logo and the final wait; the original
/// clears the same byte ten times (the player of the first entry). Original:
/// `HiScore_Tpl_Loader_0977ea` and its identical copy
/// `HiScore_Tpl_Frame_0977d6`.
pub fn table(m: &mut impl Machine) -> Flow {
    m.spend(44 + 104);
    let t = m.task_register();
    tasks::spawn(m, L::LOGO_FADE_IN, t);
    m.write_u16(t + L::HOLD, L::HOLD_FRAMES);
    for _ in 0..L::ENTRIES {
        m.write_u8(L::TABLE + L::E_PLAYER, 0);
    }
    table_common(m)
}

/// Like [`table`] but with the fixed logo and without clearing the table.
/// Original: `HiScore_Tpl_StaticLogo_0977c2`.
pub fn table_static(m: &mut impl Machine) -> Flow {
    m.spend(54);
    let t = m.task_register();
    tasks::spawn(m, L::LOGO_STATIC, t);
    m.write_u16(t + L::HOLD, L::HOLD_FRAMES);
    table_common(m)
}

/// Background scene, title and wait for the logo. Original:
/// `HiScore_Tpl_Common_097816`.
pub fn table_common(m: &mut impl Machine) -> Flow {
    m.spend(20);
    let t = m.task_register();
    scene::load(m, L::SCENE);
    m.spend(24);
    scroll::frame(m, (0, 0));
    m.write_u8(t + L::LOGO_STATE, 0);
    m.write_u16(t + L::TIMER, 0);
    m.spend(68);
    hud::draw_text(m, L::TITLE.0, L::TITLE.1, L::TITLE.2);
    m.spend(44);
    set_handler(m, t, L::WAIT_LOGO);
    Flow::Return
}

/// When the logo ends, prepares the rows: one at a time (fading logo) or all at
/// once. Original: `HiScore_WaitLogo_097852`.
pub fn wait_logo(m: &mut impl Machine) -> Flow {
    m.spend(12);
    let t = m.task_register();
    let state = m.read_u8(t + L::LOGO_STATE);
    if !branch(m, state != 0) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(64 + 44);
    m.write_u8(t + L::ROWS_PENDING, 0);
    m.write_u32(t + L::ROW_VRAM, L::FIRST_ROW_VRAM);
    m.write_u32(t + L::ROW_PTR, L::TABLE);
    branch(m, state != L::ONE_BY_ONE);
    set_handler(m, t, if state == L::ONE_BY_ONE { L::ROWS_DELAY } else { L::ROWS_ALL });
    Flow::Return
}

/// Waits a little, draws the headers and starts the rows. Original:
/// `HiScore_WaitLogo_097852+$3A`.
pub fn rows_delay(m: &mut impl Machine) -> Flow {
    m.spend(28);
    let t = m.task_register();
    if !tick(m, t, L::ROWS_START_DELAY) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(28);
    m.write_u16(t + L::TIMER, 0);
    draw_headers(m);
    m.spend(44);
    set_handler(m, t, L::ROWS_STEP);
    Flow::Return
}

/// One row every two frames; after the last, the final wait. Original:
/// `HiScore_WaitLogo_097852+$5A`.
pub fn rows_step(m: &mut impl Machine) -> Flow {
    m.spend(28);
    let t = m.task_register();
    if !tick(m, t, L::ROW_DELAY) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(68);
    let vram = m.read_u32(t + L::ROW_VRAM);
    let e = m.read_u32(t + L::ROW_PTR);
    draw_row(m, t, e, vram);
    m.spend(42);
    let (e, mut vram) = (e + L::ENTRY_LEN, vram + L::ROW_VRAM_STEP);
    if taken(m, e == L::TABLE_END, 28) {
        set_handler(m, t, L::HOLD_LOOP);
        // The original reuses the position's register for the new routine and
        // also stores it as the next position.
        vram = L::HOLD_LOOP;
    }
    m.spend(60);
    m.write_u16(t + L::TIMER, 0);
    m.write_u32(t + L::ROW_PTR, e);
    m.write_u32(t + L::ROW_VRAM, vram);
    Flow::Return
}

/// Headers and all ten rows at once. Original: `HiScore_WaitLogo_097852+$A8`.
pub fn rows_all(m: &mut impl Machine) -> Flow {
    m.spend(16);
    let t = m.task_register();
    draw_headers(m);
    m.spend(36);
    let vram = m.read_u32(t + L::ROW_VRAM);
    let e = m.read_u32(t + L::ROW_PTR);
    for k in 0..L::ENTRIES {
        m.spend(20 + JSR);
        draw_row(m, t, e + k * L::ENTRY_LEN, vram + k * L::ROW_VRAM_STEP);
        m.spend(20 + 8 + 8 + dbra_step(k, L::ENTRIES));
    }
    m.spend(16 + 12 + RTS);
    set_handler(m, t, L::HOLD_LOOP);
    Flow::Return
}

/// With no names left to enter, counts the wait and ends the scene. Original:
/// `HiScore_WaitLogo_097852+$DC`.
pub fn hold(m: &mut impl Machine) -> Flow {
    m.spend(12);
    let t = m.task_register();
    let pending = m.read_u8(t + L::ROWS_PENDING) != 0;
    if branch(m, pending) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(12);
    let n = m.read_u16(t + L::HOLD).wrapping_sub(1);
    m.write_u16(t + L::HOLD, n);
    if branch(m, n != 0) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(44 + 16);
    m.write_u8(crate::layout::script::SCENE_BUSY, 0);
    set_handler(m, t, L::DONE);
    Flow::Return
}

/// Logo of the table (`k` 0 = fading in, 1 = already visible): sprite in place
/// and one of its two scripts at random. Original: `HiScore_Logo_FadeIn_09794c`
/// / `HiScore_Logo_Static_097962`.
pub fn logo(m: &mut impl Machine, k: usize) -> Flow {
    m.spend([46, 36][k] + 118 + 28);
    let t = m.task_register();
    let (state, alpha, level) = L::LOGO_STARTS[k];
    m.write_u8(t + L::LOGO_STATE, state);
    m.write_u8(t + L::LOGO_ALPHA, alpha);
    m.write_u16(t + L::LOGO_LEVEL, level);
    anim::alloc_entry(m, t, L::LOGO_GFX);
    m.write_u16(t + L::X, L::LOGO_POS.0);
    m.write_u16(t + L::Y, L::LOGO_POS.1);
    m.write_u8(t + L::LOGO_DONE, 0);
    let (r, _) = rng::next(m);
    let script = m.read_u32(L::LOGO_SCRIPTS + u32::from(r & 1) * 4);
    if taken(m, script != L::NO_SCRIPT, 16) {
        anim::start(m, t, script);
    }
    set_handler(m, t, L::LOGO_LOOP);
    logo_loop(m)
}

/// Raises the opacity to the maximum; then passes its state to the table.
/// Original: `HiScore_Logo_Static_097962+$5A`.
pub fn logo_loop(m: &mut impl Machine) -> Flow {
    m.spend(12);
    let t = m.task_register();
    let growing = m.read_u8(t + L::LOGO_DONE) == 0;
    if taken(m, growing, 48) {
        let a = m.read_u8(t + L::LOGO_ALPHA).wrapping_add(L::LOGO_STEP);
        m.write_u8(t + L::LOGO_ALPHA, a);
        let v = m.read_u16(t + L::LOGO_LEVEL).wrapping_add(u16::from(L::LOGO_STEP));
        m.write_u16(t + L::LOGO_LEVEL, v);
        if taken(m, v >= L::LOGO_FULL, 60) {
            m.write_u8(t + L::LOGO_ALPHA, 0xFF);
            m.write_u8(t + L::LOGO_DONE, 0xFF);
            let owner = m.read_u32(t + T::OWNER);
            let state = m.read_u8(t + L::LOGO_STATE);
            m.write_u8(owner + L::LOGO_STATE, state);
        }
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Table headers. Original: `HiScore_DrawHeaders_0979f8`.
pub fn draw_headers(m: &mut impl Memory) {
    for (at, list) in L::HEADERS {
        m.spend(52);
        hud::draw_glyph_list(m, at, list, L::HEADER_ATTR, 2, 2);
    }
    m.spend(RTS);
}

/// Row of entry `e` at `vram`: if it belongs to a player launches the blinking
/// of their name (and table `t` waits for it); rank, score and name. Original:
/// `HiScore_DrawRow_097b74`.
pub fn draw_row(m: &mut impl Machine, t: u32, e: u32, vram: u32) {
    m.spend(16);
    let player = m.read_u8(e + L::E_PLAYER);
    if taken(m, player != 0, 122) {
        let o = tasks::spawn(m, L::NAME_BLINK, t);
        m.write_u16(o + L::NE_PLAYER, u16::from(player));
        let n = m.read_u8(t + L::ROWS_PENDING).wrapping_add(1);
        m.write_u8(t + L::ROWS_PENDING, n);
    }
    m.spend(24);
    let rank = m.read_u8(e + L::E_RANK);
    draw_rank(m, vram as u16, rank);
    m.spend(54);
    let at = vram + L::ROW_SCORE_DX;
    let score = m.read_u32(e + L::E_SCORE);
    hud::draw_number(m, at as u16, score, L::SCORE_DIGITS, L::SCORE_ATTR);
    let mut at = (at + L::ROW_NAME_DX) as u16;
    for (f, cost) in L::E_NAME.into_iter().zip([74, 74, 60]) {
        m.spend(cost);
        let g = m.read_u16(e + f) | L::NAME_ATTR;
        hud::fill_tiles(m, at, g, 2, 2);
        at = at.wrapping_add(L::NAME_STEP);
    }
    m.spend(RTS);
}

/// Glyph and text of rank `rank` (1–11) at `at`. Original: `$097C02`.
pub fn draw_rank(m: &mut impl Memory, at: u16, rank: u8) {
    m.spend(26);
    let k = u16::from(rank).wrapping_sub(1);
    let k = if branch(m, (k as i16) < 0) || {
        m.spend(8);
        !branch(m, (k as i16) <= L::RANK_MAX as i16)
    } {
        m.spend(4);
        0
    } else {
        u32::from(k)
    };
    m.spend(98);
    let g = m.read_u16(L::RANK_GLYPHS + k * 2) | L::RANK_ATTR;
    hud::fill_tiles(m, at, g, 2, 2);
    m.spend(98);
    let text = m.read_u32(L::RANK_TEXTS + k * 4);
    hud::draw_text(m, at.wrapping_add(L::RANK_TEXT_DX), text, L::RANK_TEXT_ATTR);
    m.spend(12 + 16);
}

/// Row (1–10) of player `player`'s first entry; 11 if none. Original:
/// `HiScore_FindPlayerRow_0981ae`.
pub fn find_player_row(m: &mut impl Memory, player: u8) -> u16 {
    m.spend(24 + 16);
    let last = L::ENTRIES as u16;
    for r in 1..=last {
        m.spend(8);
        let here = m.read_u8(entry(u32::from(r) - 1) + L::E_PLAYER) == player;
        if branch(m, here) {
            return r;
        }
        m.spend(20);
        branch(m, r != last);
    }
    last + 1
}

/// The first `n` letters (up to 3) of the name at `name` from `at`. Original:
/// `HiScore_DrawNameChars_097c5c`.
pub fn draw_name_chars(m: &mut impl Memory, at: u16, name: u32, n: u16) {
    m.spend(4);
    // After each one, `cmpi` + `beq` if none are left.
    for (k, cost) in [68, 80, 52].into_iter().enumerate() {
        let k = k as u16;
        if k > 0 {
            m.spend(32);
        }
        if branch(m, n == k) {
            break;
        }
        m.spend(cost);
        let g = m.read_u16(name + 2 * u32::from(k)) | L::NAME_ATTR;
        hud::fill_tiles(m, at.wrapping_add(k * L::NAME_STEP), g, 2, 2);
    }
    m.spend(RTS);
}

/// Changes the name "SEX" to "OH!". Original: `NameEntry_CensorName_098144`.
pub fn censor_name(m: &mut impl Memory, t: u32) {
    m.spend(16);
    let name = t + L::NE_NAME;
    let censored = (0..3).all(|k| {
        m.spend(16);
        let same = m.read_u16(name + 2 * k) == L::NAME_CENSORED[k as usize];
        !branch(m, !same)
    });
    if censored {
        m.spend(36);
        for (k, &c) in L::NAME_REPLACEMENT.iter().enumerate() {
            m.write_u16(name + 2 * k as u32, c);
        }
    }
}

fn ne_vram(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + L::NE_VRAM)
}

/// Where the name of task `t` goes.
fn ne_name_at(m: &mut impl Memory, t: u32) -> u32 {
    ne_vram(m, t).wrapping_add(m.read_u32(t + L::NE_NAME_OFF))
}

fn ne_row_mode(m: &mut impl Memory, t: u32) -> bool {
    m.read_u8(t + L::NE_ROW_MODE) != 0
}

/// Pending rows of the parent task.
fn ne_parent_rows(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER) + L::NE_PARENT_ROWS
}

/// Chosen letter (the "end" one or the matching one).
fn ne_char(m: &mut impl Memory, t: u32) -> u16 {
    let k = u32::from(m.read_u16(t + L::NE_CHAR));
    m.read_u16(L::NAME_CHARS + 2 * k)
}

/// Puts `c` at the cursor position (without checking that it is < 3, like the
/// original).
fn ne_put(m: &mut impl Memory, t: u32, c: u16) {
    let k = u32::from(m.read_u16(t + L::NE_CURSOR));
    m.write_u16(t + L::NE_NAME + 2 * k, c);
}

/// Score of row `row` (1–11) in the score column.
fn ne_draw_score(m: &mut impl Memory, t: u32, row: u16) {
    let score = m.read_u32(entry(u32::from(row.wrapping_sub(1))) + L::E_SCORE);
    let at = ne_vram(m, t) + L::ROW_SCORE_DX;
    hud::draw_number(m, at as u16, score, L::SCORE_DIGITS, L::SCORE_ATTR);
}

/// Common initial state (without the mode or the name's offset).
fn ne_reset(m: &mut impl Memory, t: u32) {
    for f in [L::NE_TIMER, L::NE_IDLE, L::NE_BLINK, L::NE_CHAR, L::NE_CURSOR] {
        m.write_u16(t + f, 0);
    }
    m.write_u8(t + L::NE_KEYS, 0);
    m.write_u8(t + L::NE_KEYS_B, 0);
}

fn ne_blank_name(m: &mut impl Memory, t: u32) {
    for k in 0..3 {
        m.write_u16(t + L::NE_NAME + 2 * k, L::NAME_BLANK);
    }
}

/// Name that blinks in a row of the table: finds the player's row and goes on
/// to the loop. Original: `NameEntry_InitRow_097cc4`.
pub fn name_row(m: &mut impl Machine) -> Flow {
    m.spend(324);
    let t = m.task_register();
    m.write_u8(t + L::NE_ROW_MODE, 0xFF);
    ne_reset(m, t);
    ne_blank_name(m, t);
    let player = m.read_u16(t + L::NE_PLAYER) as u8;
    let row = find_player_row(m, player);
    let vram = L::FIRST_ROW_VRAM + u32::from(row.wrapping_sub(1)) * L::ROW_VRAM_STEP;
    m.write_u32(t + L::NE_VRAM, vram);
    m.write_u32(t + L::NE_NAME_OFF, L::NE_NAME_OFF_ROW);
    set_handler(m, t, L::NE_RUN);
    name_run(m)
}

/// Entering the name at the end of the game: clears the area and goes on to the
/// loop. Original: `NameEntry_InitStandalone_097d24`.
pub fn name_alone(m: &mut impl Machine) -> Flow {
    m.spend(200);
    let t = m.task_register();
    m.write_u8(t + L::NE_ROW_MODE, 0);
    ne_reset(m, t);
    m.write_u32(t + L::NE_NAME_OFF, L::NE_NAME_OFF_ALONE);
    ne_blank_name(m, t);
    let at = ne_vram(m, t) as u16;
    // Without attribute `$4000` (the other blank letters have it).
    let (cols, rows) = L::NE_ALONE_CLEAR;
    hud::fill_rect(m, at, L::NAME_BLANK, cols, rows);
    m.spend(16 + 12);
    set_handler(m, t, L::NE_RUN);
    name_run(m)
}

/// One frame of name entry: rank, score (in the table, blinking), letters,
/// cursor and the keys (left/right pick a letter, A sets it, B deletes). Ends
/// with 3 letters, with "end", or untouched / when the time runs out; then
/// stores the name in the table and goes on to the final blinking. Original:
/// `NameEntry_Run_097d78`.
pub fn name_run(m: &mut impl Machine) -> Flow {
    m.spend(12 + JSR);
    let t = m.task_register();
    let player = m.read_u16(t + L::NE_PLAYER) as u8;
    let (rank, _) = rank_of_player(m, player);
    let vram = ne_vram(m, t);
    m.spend(16 + 4 + JSR);
    draw_rank(m, vram as u16, rank);
    m.spend(12);
    let row_mode = ne_row_mode(m, t);
    if branch(m, !row_mode) {
        // No score.
    } else {
        m.spend(42);
        let hide = (m.read_u16(t + L::NE_TIMER) >> 4) & 3 == 3;
        if branch(m, hide) {
            m.spend(52);
            let at = (vram + L::ROW_SCORE_DX) as u16;
            hud::fill_rect(m, at, L::NAME_BLANK, L::NE_SCORE_COLS, 2);
        } else {
            m.spend(12 + JSR);
            let row = find_player_row(m, player);
            m.spend(156);
            ne_draw_score(m, t, row);
            m.spend(BRA);
        }
    }
    m.spend(76);
    let name_at = ne_name_at(m, t);
    let cursor = m.read_u16(t + L::NE_CURSOR);
    draw_name_chars(m, name_at as u16, t + L::NE_NAME, cursor);
    m.spend(158);
    let cur_at = name_at.wrapping_add(u32::from(cursor) * u32::from(L::NAME_STEP)) as u16;
    let blink = m.read_u16(t + L::NE_BLINK).wrapping_add(1);
    m.write_u16(t + L::NE_BLINK, blink);
    let on = branch(m, blink & L::NE_CURSOR_BIT == 0);
    let g = if on {
        m.spend(82);
        ne_char(m, t)
    } else {
        m.spend(4 + 8 + 4 + 4 + JSR);
        L::NAME_BLANK
    };
    hud::fill_tiles(m, cur_at, g | L::NAME_ATTR, 2, 2);
    m.spend(if on { 0 } else { BRA });
    // The player's keys: just pressed or, otherwise, repeat.
    m.spend(78);
    // Signed word index, like `(a0,d1.w)`.
    let k = m.read_u16(t + L::NE_PLAYER).wrapping_sub(1).wrapping_mul(4) as i16 as i32 as u32;
    let p = m.read_u32(L::NE_PRESSED.wrapping_add(k));
    let mut keys = m.read_u8(p) & L::NE_PRESSED_MASK;
    if !branch(m, keys != 0) {
        m.spend(54);
        let p = m.read_u32(L::NE_REPEAT.wrapping_add(k));
        keys = m.read_u8(p) & L::NE_REPEAT_MASK;
        branch(m, keys != 0);
    }
    if keys == 0 {
        m.spend(28);
        let idle = m.read_u16(t + L::NE_IDLE).wrapping_add(1);
        m.write_u16(t + L::NE_IDLE, idle);
        if branch(m, idle >= L::NE_IDLE_LIMIT) {
            return name_timeout(m, t);
        }
        m.spend(10);
        return name_tick(m, t);
    }
    m.spend(72);
    m.write_u16(t + L::NE_IDLE, 0);
    m.write_u16(t + L::NE_BLINK, 0);
    m.write_u8(t + L::NE_KEYS_B, 0);
    m.write_u8(t + L::NE_KEYS, keys & L::NE_DIR_MASK);
    if taken(m, keys & L::NE_KEY_LEFT != 0, 12) {
        let c = m.read_u16(t + L::NE_CHAR).wrapping_sub(1);
        taken(m, (c as i16) < 0, 12);
        m.write_u16(t + L::NE_CHAR, if (c as i16) < 0 { L::NAME_CHARS_LEN - 1 } else { c });
    }
    m.spend(8);
    if taken(m, keys & L::NE_KEY_RIGHT != 0, 28) {
        let c = m.read_u16(t + L::NE_CHAR).wrapping_add(1);
        taken(m, (c as i16) >= L::NAME_CHARS_LEN as i16, 12);
        m.write_u16(t + L::NE_CHAR, if (c as i16) >= L::NAME_CHARS_LEN as i16 { 0 } else { c });
    }
    m.spend(8);
    if taken(m, keys & L::NE_KEY_A != 0, 74) {
        let c = ne_char(m, t);
        if !branch(m, c != L::NAME_END_CHAR) {
            m.spend(24);
            ne_put(m, t, L::NAME_BLANK);
            return name_store(m, t);
        }
        ne_put(m, t, c);
        m.spend(42);
        let n = m.read_u16(t + L::NE_CURSOR).wrapping_add(1);
        m.write_u16(t + L::NE_CURSOR, n);
        if branch(m, n == 3) {
            return name_store(m, t);
        }
    }
    m.spend(8);
    if taken(m, keys & L::NE_KEY_B != 0, 162) {
        let cursor = m.read_u16(t + L::NE_CURSOR);
        let at = ne_name_at(m, t).wrapping_add(u32::from(cursor) * u32::from(L::NAME_STEP)) as u16;
        hud::fill_tiles(m, at, L::NAME_BLANK | L::NAME_ATTR, 2, 2);
        m.spend(12);
        let c = cursor.wrapping_sub(1);
        taken(m, (c as i16) < 0, 12);
        m.write_u16(t + L::NE_CURSOR, if (c as i16) < 0 { 0 } else { c });
        m.spend(12 + 4 + 14);
        ne_put(m, t, L::NAME_BLANK);
    }
    name_tick(m, t)
}

/// Total time count; in the game, also ends if the parent task is no longer
/// waiting. Original: `NameEntry_Run_097d78+$1FA`.
fn name_tick(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(28);
    let n = m.read_u16(t + L::NE_TIMER).wrapping_add(1);
    m.write_u16(t + L::NE_TIMER, n);
    if branch(m, n >= L::NE_TIME_LIMIT) {
        return name_timeout(m, t);
    }
    m.spend(12);
    let row = ne_row_mode(m, t);
    if branch(m, row) {
        m.spend(16);
        return Flow::Return;
    }
    let rows = ne_parent_rows(m, t);
    m.spend(28);
    let over = m.read_u8(rows) == 0;
    if branch(m, over) {
        return name_timeout(m, t);
    }
    m.spend(16);
    Flow::Return
}

/// Out of time: the chosen letter is set ("end" = blank). Original:
/// `NameEntry_Run_097d78+$21E`.
fn name_timeout(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(74 + 24);
    let mut c = ne_char(m, t);
    if taken(m, c == L::NAME_END_CHAR, 4) {
        c = L::NAME_BLANK;
    }
    ne_put(m, t, c);
    name_store(m, t)
}

/// Stores the name in the player's entry (and its rank), draws it and goes on
/// to the final blinking. Original: `NameEntry_Run_097d78+$248`.
fn name_store(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(52);
    censor_name(m, t);
    let player = m.read_u16(t + L::NE_PLAYER) as u8;
    let mut row = find_player_row(m, player);
    if taken(m, row != L::ENTRIES as u16 + 1, 210) {
        let e = entry(u32::from(row - 1));
        let (rank, _) = rank_of_player(m, player);
        m.write_u8(e + L::E_RANK, rank);
        m.write_u8(e + L::E_PLAYER, 0);
        for (k, f) in L::E_NAME.iter().enumerate() {
            let w = m.read_u16(t + L::NE_NAME + 2 * k as u32);
            m.write_u16(e + f, w);
        }
        row = u16::from(rank);
    }
    m.write_u16(t + L::NE_RANK, row);
    let vram = ne_vram(m, t);
    m.spend(48);
    draw_rank(m, vram as u16, row as u8);
    // The original passes to the letters the `d0` left by `$097C02` (`$4300`):
    // always all three.
    let at = ne_name_at(m, t) as u16;
    m.spend(64);
    draw_name_chars(m, at, t + L::NE_NAME, 3);
    m.spend(12);
    let rows = ne_parent_rows(m, t);
    let row_mode = ne_row_mode(m, t);
    if !branch(m, !row_mode) {
        m.spend(38);
        let n = m.read_u8(rows).wrapping_sub(1);
        m.write_u8(rows, n);
    } else {
        m.spend(28);
        let over = m.read_u8(rows) == 0;
        if branch(m, over) {
            return name_finish(m, t);
        }
    }
    m.spend(56);
    m.write_u16(t + L::NE_TIMER, 0);
    set_handler(m, t, L::NE_BLINK_LOOP);
    Flow::Return
}

/// End of the task; in the game, tells the parent. Original:
/// `NameEntry_Finish_098052`.
fn name_finish(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(12 + 8);
    let alone = !ne_row_mode(m, t);
    if taken(m, alone, 28) {
        let parent = m.read_u32(t + T::OWNER);
        m.write_u8(parent + L::PENDING, 0);
    }
    tasks::finish(m)
}

/// Blinking of the finished name (rank, score in the table and letters) for
/// `NE_BLINK_END` frames. Original: `NameEntry_Blink_09806a` y
/// `NameEntry_ClearRow_0980ec`.
pub fn name_blink(m: &mut impl Machine) -> Flow {
    m.spend(12);
    let t = m.task_register();
    let row_mode = ne_row_mode(m, t);
    if !branch(m, row_mode) {
        m.spend(28);
        let rows = ne_parent_rows(m, t);
        let over = m.read_u8(rows) == 0;
        if branch(m, over) {
            return name_finish(m, t);
        }
    }
    m.spend(32);
    let n = m.read_u16(t + L::NE_TIMER).wrapping_add(1);
    m.write_u16(t + L::NE_TIMER, n);
    let n = n as i16;
    if branch(m, n >= L::NE_BLINK_END) {
        return name_finish(m, t);
    }
    let vram = ne_vram(m, t);
    let name_at = ne_name_at(m, t) as u16;
    m.spend(8);
    let clear = !branch(m, n >= L::NE_BLINK_STEADY) && {
        m.spend(8);
        branch(m, n as u16 & L::NE_BLINK_BIT != 0)
    };
    if clear {
        m.spend(52);
        let blank = L::NAME_BLANK | L::NAME_ATTR;
        hud::fill_rect(m, vram as u16, blank, L::NE_ROW_COLS, 2);
        m.spend(12);
        if taken(m, row_mode, 60) {
            hud::fill_rect(m, (vram + L::ROW_SCORE_DX) as u16, blank, L::NE_SCORE_COLS, 2);
        }
        m.spend(72);
        hud::fill_rect(m, name_at, blank, L::NE_ROW_COLS, 2);
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(44);
    let row = m.read_u16(t + L::NE_RANK);
    draw_rank(m, vram as u16, row as u8);
    m.spend(12);
    if taken(m, row_mode, 168) {
        ne_draw_score(m, t, row);
    }
    m.spend(68);
    draw_name_chars(m, name_at, t + L::NE_NAME, 3);
    m.spend(RTS);
    Flow::Return
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestRam;

    fn fill(m: &mut TestRam) {
        for k in 0..L::ENTRIES {
            let e = entry(k);
            m.write_u8(e + L::E_PLAYER, 0);
            m.write_u8(e + L::E_RANK, k as u8 + 1);
            m.write_u32(e + L::E_SCORE, 0x1000 * (10 - k));
        }
    }

    #[test]
    fn inserts_in_order_and_shifts() {
        let mut m = TestRam::default();
        fill(&mut m);
        assert!(insert_score(&mut m, 0x10_0800, 0x5500, 1));
        assert_eq!(m.read_u32(entry(5) + L::E_SCORE), 0x5500);
        assert_eq!(m.read_u8(entry(5) + L::E_PLAYER), 1);
        assert_eq!(m.read_u8(entry(5) + L::E_RANK), 6);
        assert_eq!(m.read_u32(entry(6) + L::E_SCORE), 0x5000);
        assert_eq!(m.read_u8(entry(6) + L::E_RANK), 7);
        assert_eq!(m.read_u32(entry(9) + L::E_SCORE), 0x2000);
        assert_eq!(m.read_u16(entry(5) + L::E_NAME[0]), L::NAME_BLANK);
    }

    #[test]
    fn last_place_replaces_without_shift() {
        let mut m = TestRam::default();
        fill(&mut m);
        assert!(insert_score(&mut m, 0x10_0800, 0x1800, 2));
        assert_eq!(m.read_u32(entry(9) + L::E_SCORE), 0x1800);
        assert_eq!(m.read_u32(entry(8) + L::E_SCORE), 0x2000);
    }

    #[test]
    fn too_low_does_not_enter() {
        let mut m = TestRam::default();
        fill(&mut m);
        assert!(!insert_score(&mut m, 0x10_0800, 0x0500, 1));
    }
}

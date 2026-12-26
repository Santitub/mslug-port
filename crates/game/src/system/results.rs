//! Mission results screen: after a fade, one column per player counts their
//! rescued prisoners (each one drops as a prize and adds a name to the list),
//! adds the bonus per rescue, rewards whoever kept the Slug and shows the final
//! sign (record, none or tie). Holding button B on any pad speeds it up.
//!
//! Original: `asm/pow/results_squadleader_03daa8.s` (`$03DBC8…$03EE1C`), the
//! large digits `Fix_DrawBigNumber2Digit_04768a`/`_NoLeadZero_04772a`,
//! `Counters_AddSaturate_0516da`, `Slug_MarkRidden_02a252`, the Slug queries
//! `Slug_GetRiderAndField98_02ad36`/`Slug_SpawnRiderMarker_02ad70` and its
//! marker `SlugRiderMarker_Task_18dd3c` (on the CPU, `$28DD3C`). Several names
//! of the decompilation do not match what the code does.

use super::tasks::when;
use crate::cycles::{branch, taken, BRA, JMP_ABS, JSR, RTS};
use super::{anim, banner, continue_count, grunt, hud, manual_icons, palette, player_hud, rng, score, slug, sound, tasks, trig};
use crate::layout::{anim as A, results as L, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Takes one from the task's counter and returns it (signed).
fn tick(m: &mut impl Memory, t: u32) -> i16 {
    let v = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, v);
    v as i16
}

fn parent(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

fn add_u8(m: &mut impl Memory, a: u32, d: u8) {
    let v = m.read_u8(a).wrapping_add(d);
    m.write_u8(a, v);
}

fn stage_delay(m: &mut impl Memory, table: u32) -> u16 {
    let s = m.read_u8(L::STAGE) & L::STAGE_MASK;
    m.read_u16(table + u32::from(s) * 2)
}

/// 2×2 character written directly on the fix layer (without clipping).
fn glyph(m: &mut impl Memory, at: u16, ch: u16) {
    hud::put_quad(m, at, ch);
}

/// Two-digit large number (99 at most) at `at`; without `lead_zero`, a tens
/// digit of 0 is not drawn. Returns the characters of the units and the tens.
/// Original: `Fix_DrawBigNumber2Digit_04768a` /
/// `Fix_DrawBigNumber2Digit_NoLeadZero_04772A`.
pub fn big_number(m: &mut impl Memory, n: u16, at: u16, lead_zero: bool) -> (u16, u16) {
    m.spend(8);
    taken(m, n > L::MAX_NUMBER, 4);
    m.spend(16);
    let (tens, units) = player_hud::tens_units(m, n.min(L::MAX_NUMBER));
    let u = m.read_u16(L::DIGITS + u32::from(units) * 2);
    let d = m.read_u16(L::DIGITS + u32::from(tens) * 2);
    let zero = d == m.read_u16(L::DIGITS);
    m.spend(64);
    // Without a leading zero, `cmp` and `beq`.
    let show = lead_zero || {
        m.spend(16);
        !branch(m, zero)
    };
    if show {
        m.spend(8);
        glyph(m, at, d);
        m.spend(8);
    }
    m.spend(16);
    glyph(m, at.wrapping_add(L::DIGIT_STEP), u);
    m.spend(8 + 16);
    (u, d)
}

/// Adds (capping at `$FF`) this mission's rescues to the game totals. Original:
/// `Counters_AddSaturate_0516da`.
pub fn add_totals(m: &mut impl Memory, p1: u8, p2: u8) {
    m.spend(36);
    for (a, v, after) in [(L::TOTALS[0], p1, 32), (L::TOTALS[1], p2, 52)] {
        let old = m.read_u8(a);
        taken(m, old.checked_add(v).is_none(), 4);
        m.spend(after);
        let s = old.saturating_add(v);
        m.write_u8(a, s);
    }
}

/// Sets byte `SLUG_FRAME_FLAG` (`$106F4B`) to `$FF`. The mission clears it at
/// the start and nothing in the game reads it: what it marks is unknown, and
/// the decompilation's name is a guess. Original: `Slug_MarkRidden_02a252`.
pub fn set_slug_flag(m: &mut impl Memory) {
    m.spend(32);
    m.write_u8(crate::layout::script::SLUG_FRAME_FLAG, 0xFF);
}

/// If the Slug is running and driven by `t`'s player (`+$6E`), returns its
/// health (`+$98`; empty counts as full). Original:
/// `Slug_GetRiderAndField98_02ad36`.
pub fn slug_kept(m: &mut impl Memory, t: u32) -> Option<u32> {
    m.spend(16);
    let alive = slug::is_alive(m);
    if branch(m, !alive) || {
        m.spend(24);
        let other = m.read_u8(T::SLUG + L::SLUG_RIDER) != m.read_u8(t + L::PLAYER);
        branch(m, other)
    } {
        m.spend(44);
        return None;
    }
    m.spend(24);
    let h = m.read_u32(T::SLUG + L::SLUG_HEALTH);
    taken(m, h == L::SLUG_HEALTH_NONE, 4);
    m.spend(36);
    Some(if h == L::SLUG_HEALTH_NONE { L::SLUG_HEALTH_FULL } else { h })
}

/// Puts the Slug's marker over the column of whoever drives it (player 0 or 1).
/// Returns the created marker. Original: `Slug_SpawnRiderMarker_02ad70`.
pub fn spawn_slug_marker(m: &mut impl Memory, t: u32) -> Option<u32> {
    m.spend(16);
    let alive = slug::is_alive(m);
    if branch(m, !alive) {
        m.spend(16);
        return None;
    }
    let r = m.read_u8(T::SLUG + L::SLUG_RIDER);
    m.spend(20);
    if branch(m, r != 0) {
        m.spend(20);
        branch(m, r != 1);
    }
    m.spend(if r < 2 { 86 + 16 } else { 16 });
    let x = *L::MARKER_X.get(usize::from(r))?;
    let c = tasks::spawn(m, L::MARKER, t);
    anim::copy_sprite_pos(m, t, c);
    m.write_u16(c + A::X, x);
    m.write_u16(c + A::Y, L::MARKER_Y);
    Some(c)
}

/// Slug marker: its own entry and script, and goes when that ends. Original:
/// `SlugRiderMarker_Task_18dd3c`.
pub fn slug_marker(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(176);
    anim::alloc_new_entry(m, t, L::MARKER_GFX);
    for f in L::MARKER_SHRINK {
        m.write_u8(t + f, L::MARKER_SHRINK_V);
    }
    anim::set_attr(m, t, L::MARKER_ATTR);
    let a = m.read_u16(t + A::ATTR) & L::MARKER_ATTR_MASK | L::MARKER_ATTR_BITS;
    m.write_u16(t + A::ATTR, a);
    anim::start(m, t, L::MARKER_SCRIPT);
    manual_icons::stop_motion(m, t);
    set_handler(m, t, L::MARKER_LOOP);
    slug_marker_loop(m)
}

/// Original: `SlugRiderMarker_Task_18dd3c+$42`.
pub fn slug_marker_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    anim::step(m, t);
    let out = m.read_u8(t + L::MARKER_FRAME) > L::MARKER_LAST;
    if taken(m, out, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

// --- main task

/// Without players there is no screen; otherwise, waits by mission. Original:
/// `Results_Entry_03dbc8`.
pub fn entry(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    let p1 = m.read_u8(L::PLAYER_ON[0]) == 1;
    let any = branch(m, p1) || {
        m.spend(20);
        let p2 = m.read_u8(L::PLAYER_ON[1]) == 1;
        branch(m, p2)
    };
    if !any {
        m.spend(40);
        m.write_u8(L::SCENE_BUSY, 0);
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(122);
    let d = stage_delay(m, L::START_DELAYS);
    m.write_u16(t + L::TIMER, d);
    set_handler(m, t, L::ENTRY_WAIT);
    Flow::Return
}

/// Original: `Results_Countdown_03dc16`.
pub fn entry_wait(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let go = tick(m, t) <= 0;
    when(m, t, go, L::FADE_IN_TASK);
    m.spend(16);
    Flow::Return
}

/// Music and fade. Original: `Results_FadeInit_03dc2c`.
pub fn fade_in(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    sound::reset(m);
    sound::setting(m, false, L::MUSIC);
    palette::spawn_to_color(m, t, L::FADE_IN, L::FADE_IN_FRAMES);
    m.write_u16(t + L::TIMER, L::FADE_IN_WAIT);
    set_handler(m, t, L::FADE_IN_LOOP);
    fade_in_loop(m)
}

/// Original: `Results_FadeInit_03dc2c+$32`.
pub fn fade_in_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let go = tick(m, t) <= 0;
    when(m, t, go, L::SETUP);
    m.spend(16);
    Flow::Return
}

/// Creates the column of each active player, adds the totals, decides who
/// rescued more and draws the title. Original: `Results_SetupPlayers_03dc74`.
pub fn setup(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(100);
    for c in L::COLUMNS {
        m.write_u32(t + c, 0);
    }
    for f in [L::COUNTING, L::SKIP, L::BONUS_LEFT, L::DONE] {
        m.write_u8(t + f, 0);
    }
    let mut n = [0u16; 2];
    for p in 0..2 {
        if p == 1 {
            m.spend(20);
        }
        let on = m.read_u8(L::PLAYER_ON[p]) == 1;
        if taken(m, on, 98) {
            let c = tasks::spawn(m, L::COLUMN[p], t);
            m.write_u32(t + L::COLUMNS[p], c);
            add_u8(m, t + L::COUNTING, 1);
            add_u8(m, t + L::BONUS_LEFT, 1);
            n[p] = m.read_u16(L::RESCUED[p]);
        } else {
            m.spend(4);
        }
    }
    m.spend(20);
    add_totals(m, n[0] as u8, n[1] as u8);
    let cost = if branch(m, n[1] >= n[0]) { 12 } else { 22 } + 4;
    m.spend(cost);
    taken(m, n[0] == n[1], 12);
    m.spend(36);
    let w = if n[0] == n[1] { L::TIE } else { u16::from(n[1] >= n[0]) };
    m.write_u16(t + L::WINNER, w);
    let k = m.read_u8(t + L::COUNTING);
    m.write_u8(t + L::ACTIVE, k);
    if taken(m, k == 0, 44) {
        set_handler(m, t, L::FADE_OUT);
        return Flow::Return;
    }
    m.spend(20);
    let normal = m.read_u8(L::ALT_MODE) == 0;
    if taken(m, normal, 730) {
        for (at, ch) in L::TITLE {
            glyph(m, at, ch | L::TITLE_PAL);
        }
    } else {
        m.spend(44);
        player_hud::draw_big_text(m, L::TITLE_ALT_AT, L::TITLE_ALT, L::TITLE_ALT_PAL);
    }
    set_handler(m, t, L::WAIT_DONE);
    m.spend(44);
    Flow::Return
}

/// `SKIP` = 1 if some player holds button B (not START, as the original name
/// says; it looks at both pads). Original: `Results_PollStartP1_03edd2`.
pub fn poll_skip(m: &mut impl Memory, t: u32) -> bool {
    m.spend(24);
    let first = m.read_u8(L::PADS[0]) & L::SKIP_BIT != 0;
    let on = branch(m, first) || {
        m.spend(22 + 24);
        let second = m.read_u8(L::PADS[1]) & L::SKIP_BIT != 0;
        branch(m, second)
    };
    m.spend(48);
    m.write_u8(t + L::SKIP, u8::from(on));
    on
}

/// Waits for the columns to end. Original: `Results_WaitDone_03dea8`.
pub fn wait_done(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    poll_skip(m, t);
    let done = m.read_u8(t + L::DONE) != 0;
    when(m, t, done, L::FADE_OUT);
    m.spend(16);
    Flow::Return
}

/// Original: `Results_FadeOut_03debe`.
pub fn fade_out(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    palette::spawn_to_color(m, t, (0, 0, 0), L::FADE_OUT_FRAMES);
    m.write_u16(t + L::TIMER, L::FADE_OUT_WAIT);
    set_handler(m, t, L::TEARDOWN);
    Flow::Return
}

/// Clears the fix layer and the children. Original: `Results_Teardown_03dee2`.
pub fn teardown(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let more = tick(m, t) > 0;
    if branch(m, more) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(16 + 4 + 4 + 4 + 4 + JSR);
    hud::fill_rect(m, L::CLEAR_AT, L::CLEAR_CH, L::CLEAR_COLS, L::CLEAR_ROWS);
    m.spend(JSR);
    tasks::kill_children(m, t);
    m.spend(122);
    let d = stage_delay(m, L::END_DELAYS);
    m.write_u16(t + L::TIMER, d);
    set_handler(m, t, L::TO_BANNER);
    Flow::Return
}

/// Original: `Results_ToBanner_03df32`.
pub fn to_banner(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let more = tick(m, t) > 0;
    if branch(m, more) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(80);
    tasks::spawn(m, L::BANNER, t);
    set_handler(m, t, L::IDLE);
    Flow::Return
}

/// Original: `Results_ToBanner_03df32+$22`.
pub fn idle(m: &mut impl Machine) -> Flow {
    m.spend(16);
    Flow::Return
}

// --- one player's column

/// Column of player `p`: list, sprite, frame, label, and starts counting.
/// Original: `Results_PlayerColumn_03df56` (P2 at `$03DFDC`).
pub fn column(m: &mut impl Machine, p: usize) -> Flow {
    let t = m.task_register();
    m.spend(320);
    let pv = p as u8;
    m.write_u8(t + L::REFRESH, 0);
    let r = tasks::spawn(m, L::ROSTER, t);
    m.write_u8(r + L::PLAYER_68, pv);
    m.write_u8(r + L::PLAYER, pv);
    anim::alloc_new_entry(m, t, L::COLUMN_GFX);
    let e = m.read_u16(t + A::SPRITE_ENTRY);
    continue_count::pin_sprite(m, e);
    m.write_u16(t + L::SIDE, u16::from(pv));
    m.write_u8(t + L::PLAYER_68, pv);
    m.write_u8(t + L::PLAYER, pv);
    m.write_u16(t + A::X, L::COLUMN_X[p]);
    m.write_u16(t + A::Y, L::COLUMN_Y);
    m.write_u16(t + L::Z, 0);
    m.write_u16(t + L::OFFSET, L::COLUMN_OFFSET[p]);
    let n = m.read_u16(L::RESCUED[p]);
    m.write_u16(t + L::TOTAL, n);
    let f = tasks::spawn(m, L::FRAME_TASK, t);
    let off = m.read_u16(t + L::OFFSET);
    m.write_u16(f + L::OFFSET, off);
    continue_count::big_text(m, L::LABEL_AT[p], L::LABEL[p], L::BIG_PAL);
    m.spend(if p == 0 { BRA } else { 0 } + 124);
    m.write_u16(t + L::COUNT, n);
    m.write_u16(t + A::ATTR, L::COLUMN_ATTR);
    anim::start(m, t, L::COLUMN_SCRIPT);
    m.write_u16(t + L::TIMER, 5);
    set_handler(m, t, L::COL_SCORE);
    Flow::Return
}

fn offset(m: &mut impl Memory, t: u32) -> u16 {
    m.read_u16(t + L::OFFSET)
}

/// With the speed-up button, the counter jumps to 1. Also counts the
/// subtraction of the counter that follows ([`tick`]).
fn skip(m: &mut impl Memory, t: u32) {
    m.spend(32);
    let p = parent(m, t);
    let on = m.read_u8(p + L::SKIP) == 1;
    let short = (m.read_u16(t + L::TIMER) as i16) <= 1;
    if !branch(m, !on) && {
        m.spend(16);
        !branch(m, short)
    } {
        m.spend(12);
        m.write_u16(t + L::TIMER, 1);
    }
    m.spend(28);
}

/// Original: `Results_ColPhaseScore_03e084`.
pub fn col_score(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    skip(m, t);
    let more = tick(m, t) >= 0;
    if branch(m, more) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(4 + 4 + 12 + JSR);
    let at = L::COUNT_AT.wrapping_add(offset(m, t));
    big_number(m, 0, at, false);
    m.spend(16 + 12 + 12 + RTS);
    set_handler(m, t, L::COL_COUNT);
    m.write_u16(t + L::TIMER, 0x1E);
    Flow::Return
}

/// Drops one prize per rescue (taking it from the player's counter) until done.
/// Original: `Results_ColPhaseWait_03e0d0` (and its continuation
/// `Results_ColCommitScore_03e126`).
pub fn col_count(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    skip(m, t);
    let go = tick(m, t) < 0;
    if taken(m, go, 16) {
        let n = m.read_u16(t + L::COUNT);
        if taken(m, n == 0, 112) {
            m.write_u16(t + L::COUNT, 0);
            let p = parent(m, t);
            add_u8(m, p + L::COUNTING, 0xFF);
            m.write_u16(t + L::TIMER, 0x1E);
            set_handler(m, t, L::COL_WAIT_OTHER);
            anim::step(m, t);
            return Flow::Return;
        }
        m.spend(28);
        let n = n - 1;
        m.write_u16(t + L::COUNT, n);
        let side = usize::from(m.read_u16(t + L::SIDE) != 0);
        let second = branch(m, side != 0);
        m.spend(if second { 24 } else { 34 } + 140);
        m.write_u16(L::RESCUED[side], n);
        let c = tasks::spawn(m, L::PRIZE, t);
        for f in [L::SIDE, L::OFFSET] {
            let v = m.read_u16(t + f);
            m.write_u16(c + f, v);
        }
        let total = m.read_u16(t + L::TOTAL);
        m.write_u16(c + L::TOTAL, total.wrapping_sub(n));
        m.write_u16(c + L::COUNT, n);
        m.write_u16(t + L::TIMER, 0xA);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Original: `Results_ColWaitOther_03e17e`.
pub fn col_wait_other(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let p = parent(m, t);
    let go = m.read_u8(p + L::COUNTING) == 0;
    if taken(m, go, 40) {
        m.write_u16(t + L::TIMER, 0x14);
        set_handler(m, t, L::COL_BONUS);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Bonus text. Original: `Results_ColPhaseBonus_03e1a0`.
pub fn col_bonus(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    skip(m, t);
    let go = tick(m, t) < 0;
    if taken(m, go, 60) {
        let off = offset(m, t);
        hud::draw_text(m, L::BONUS_TEXT_AT.wrapping_add(off), L::BONUS_TEXT, L::BONUS_TEXT_ATTR);
        m.spend(12 + 4 + 4 + 12 + JSR);
        m.write_u16(t + L::COUNT, 0);
        big_number(m, 0, L::BONUS_AT.wrapping_add(off), false);
        set_handler(m, t, L::COL_TOTAL);
        m.spend(16 + 12);
    }
    m.spend(JSR);
    anim::step(m, t);
    m.spend(RTS);
    Flow::Return
}

/// Adds the bonus of each rescue. Original: `Results_ColPhaseTotal_03e208`.
pub fn col_total(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    skip(m, t);
    let go = tick(m, t) < 0;
    if taken(m, go, 24) {
        m.write_u16(t + L::TIMER, 3);
        let n = m.read_u16(t + L::COUNT);
        let off = offset(m, t);
        if taken(m, n != 0, 20) {
            sound::play(m, L::TICK);
            m.spend(4 + JSR);
            score::award(m, t, L::BONUS_POINTS);
            m.spend(4 + 4 + 12 + JSR);
            big_number(m, 0, L::LEFT_AT.wrapping_add(off), false);
            m.spend(4 + 4 + 12 + JSR);
            big_number(m, 0, L::BONUS_AT.wrapping_add(off), true);
            m.spend(12 + 4 + 12 + JSR);
            big_number(m, n, L::BONUS_COUNT_AT.wrapping_add(off), false);
        }
        let n = n.wrapping_add(1);
        m.write_u16(t + L::COUNT, n);
        m.spend(36);
        let over = m.read_u16(t + L::TOTAL) < n;
        if taken(m, over, 56) {
            let p = parent(m, t);
            add_u8(m, p + L::BONUS_LEFT, 0xFF);
            set_handler(m, t, L::COL_PAUSE);
        }
    }
    m.spend(JSR);
    anim::step(m, t);
    m.spend(RTS);
    Flow::Return
}

/// Original: `Results_ColPause_03e2b4`.
pub fn col_pause(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + L::TIMER, 0xA);
    set_handler(m, t, L::COL_PAUSE_LOOP);
    col_pause_loop(m)
}

/// Original: `Results_ColPause_03e2b4+$0C`.
pub fn col_pause_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let go = tick(m, t) < 0;
    if taken(m, go, 28) {
        set_handler(m, t, L::COL_WAIT_ALL);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Original: `Results_ColWaitAll_03e2dc`.
pub fn col_wait_all(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let p = parent(m, t);
    let go = m.read_u8(p + L::BONUS_LEFT) == 0;
    if taken(m, go, 40) {
        m.write_u16(t + L::TIMER, 0x1E);
        set_handler(m, t, L::COL_WINNER);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Prize for whoever kept the Slug (and medals if they rescued nobody).
/// Original: `Results_ColWinner_03e2fe`.
pub fn col_winner(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let kept = slug_kept(m, t).is_some();
    if taken(m, kept, 20) {
        score::award(m, t, L::SLUG_POINTS);
        m.spend(4 + JSR);
        sound::play(m, L::TICK);
        m.spend(JSR);
        spawn_slug_marker(m, t);
        let off = offset(m, t);
        let n = m.read_u16(t + L::TOTAL);
        m.spend(12 + 8 + 4 + 12 + JSR);
        big_number(m, n.wrapping_add(0xA), L::BONUS_COUNT_AT.wrapping_add(off), false);
        m.spend(16);
        if !branch(m, n != 0) {
            for at in L::MEDAL_AT {
                m.spend(4 + 12 + 4 + 8 + 8);
                glyph(m, at.wrapping_add(off), L::MEDAL);
                m.spend(8);
            }
        }
    }
    m.spend(28);
    set_handler(m, t, L::COL_WINNER_LOOP);
    col_winner_loop(m)
}

/// Original: `Results_ColWinner_03e2fe+$E4`.
pub fn col_winner_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let go = tick(m, t) < 0;
    if taken(m, go, 56) {
        set_handler(m, t, L::COL_BANNER);
        m.write_u16(t + L::TIMER, 0x1E);
        set_slug_flag(m);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

fn spawn_banner(m: &mut impl Memory, t: u32, h: u32) -> u32 {
    let b = tasks::spawn(m, h, t);
    let off = offset(m, t);
    m.write_u16(b + L::OFFSET, off);
    b
}

/// Picks the sign: none rescued (B), two-player tie (C), record (A, with `MANY`
/// or more, or for the winner of a two-player game) or nothing. Original:
/// `Results_ColSpawnPrize_03e40a` (creates no prizes: it picks the sign).
pub fn col_banner(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let total = m.read_u16(t + L::TOTAL);
    if taken(m, total == 0, 124) {
        spawn_banner(m, t, L::BANNER_B);
        m.write_u16(t + L::TIMER, 0x3C);
        anim::step(m, t);
        set_handler(m, t, L::COL_FINISH);
        return Flow::Return;
    }
    m.spend(32);
    let p = parent(m, t);
    let two = m.read_u8(p + L::ACTIVE) == 2;
    if taken(m, two, 36) {
        let w = m.read_u16(p + L::WINNER);
        if taken(m, w == L::TIE, 124) {
            spawn_banner(m, t, L::BANNER_C);
            m.write_u16(t + L::TIMER, 0x3C);
            anim::step(m, t);
            set_handler(m, t, L::COL_FINISH);
            return Flow::Return;
        }
        m.spend(12);
        let other = w != m.read_u16(t + L::SIDE);
        if taken(m, other, 60) {
            anim::step(m, t);
            set_handler(m, t, L::COL_IDLE);
            return Flow::Return;
        }
        m.spend(10);
    } else if {
        m.spend(16);
        taken(m, total < L::MANY, 72)
    } {
        anim::step(m, t);
        m.write_u16(t + L::TIMER, 0x3C);
        set_handler(m, t, L::COL_FINISH);
        return Flow::Return;
    }
    m.spend(172);
    let b = spawn_banner(m, t, L::BANNER_A);
    // The original copies `+$68` and `+$6E` as words (with the following byte).
    for f in [L::PLAYER_68, L::PLAYER, L::TOTAL, L::SIDE] {
        let v = m.read_u16(t + f);
        m.write_u16(b + f, v);
    }
    m.write_u16(t + L::TIMER, 0x64);
    set_handler(m, t, L::COL_FINISH);
    col_finish(m)
}

/// Original: `Results_ColFinish_03e4e6`.
pub fn col_finish(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let go = tick(m, t) <= 0;
    if taken(m, go, 56) {
        let p = parent(m, t);
        m.write_u8(p + L::DONE, 1);
        set_handler(m, t, L::COL_IDLE);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Original: `Results_ColFinish_03e4e6+$26`.
pub fn col_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Frame of the column; removed. Original: `Results_DrawLabels_03ecac`.
pub fn frame(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let off = offset(m, t);
    for (at, ch, cols, rows) in L::FRAME {
        m.spend(4 + 16 + 4 + 4 + 4 + JSR);
        hud::fill_rect(m, at.wrapping_add(off), ch, cols, rows);
    }
    m.spend(JMP_ABS);
    tasks::finish(m)
}

// --- list of names

/// Original: `Results_PowRoster_03e514`.
pub fn roster(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(244);
    for k in 0..12 {
        m.write_u32(t + L::ROSTER_ENTRIES + k * 4, 0);
    }
    m.write_u16(t + L::COUNT, 0);
    m.write_u8(t + L::ROSTER_FULL, 0);
    set_handler(m, t, L::ROSTER_LOOP);
    roster_loop(m)
}

/// When a prize drops (the column's `REFRESH`), adds a random name (scrolling
/// the list if full) and redraws it. Original: `Results_PowRoster_03e514+$3E`.
pub fn roster_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let p = parent(m, t);
    let none = m.read_u8(p + L::REFRESH) == 0;
    if branch(m, none) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(28);
    m.write_u8(p + L::REFRESH, 0);
    let full = m.read_u8(t + L::ROSTER_FULL) != 0;
    if taken(m, full, 476) {
        for k in 0..7 {
            let v = m.read_u32(t + L::ROSTER_ENTRIES + (k + 1) * 4);
            m.write_u32(t + L::ROSTER_ENTRIES + k * 4, v);
        }
        for base in [L::ROSTER_LENS, L::ROSTER_STYLES] {
            for k in 0..7 {
                let v = m.read_u8(t + base + k + 1);
                m.write_u8(t + base + k, v);
            }
        }
    }
    m.spend(20);
    let normal = m.read_u8(L::ALT_MODE) == 0;
    let names = if taken(m, normal, 26) {
        L::NAMES
    } else {
        m.spend(16);
        L::NAMES_ALT
    };
    pick_name(m, t, names);
    m.spend(28);
    let n = m.read_u16(t + L::COUNT).wrapping_add(1);
    m.write_u16(t + L::COUNT, n);
    if taken(m, n > L::ROSTER_LAST, 24) {
        m.write_u8(t + L::ROSTER_FULL, 0xFF);
        m.write_u16(t + L::COUNT, L::ROSTER_LAST);
    }
    // With `+$68` other than 0 and 1 the original erases from the address of
    // the parent task (what was left in a1).
    let side = m.read_u8(t + L::PLAYER_68);
    m.spend(16);
    taken(m, side == 0, 4);
    m.spend(16);
    taken(m, side == 1, 4);
    m.spend(4 + 4 + 4 + JSR);
    let at = match side {
        0 => L::ROSTER_AT[0],
        1 => L::ROSTER_AT[1],
        _ => p as u16,
    };
    hud::fill_rect(m, at, L::CLEAR_CH, L::ROSTER_COLS, L::ROSTER_ROWS);
    for k in 0..u32::from(L::ROSTER_ROWS) {
        let entry = m.read_u32(t + L::ROSTER_ENTRIES + k * 4);
        let len = m.read_u8(t + L::ROSTER_LENS + k);
        let style = m.read_u8(t + L::ROSTER_STYLES + k);
        m.spend(16 + 12 + 12 + 4 + JSR);
        draw_name(m, t, entry, len, style, L::ROSTER_FIRST_ROW + k as u16);
    }
    m.spend(16);
    Flow::Return
}

/// Random name in row `COUNT`: style, length and a name of that length. `names`
/// = (how many indices, lengths, table by length, length of the first entry).
/// Original: `Results_RosterPickA_03e6da` / `Results_RosterPickB_03e740`.
pub fn pick_name(m: &mut impl Memory, t: u32, names: (u16, u32, u32, u16)) {
    m.spend(380);
    let (n, lens, table, base) = names;
    let row = u32::from(m.read_u16(t + L::COUNT));
    let (style, _) = rng::below(m, L::STYLE_COUNT);
    m.write_u8(t + L::ROSTER_STYLES + row, style as u8);
    let (i, _) = rng::below(m, n);
    let len = m.read_u8(lens + u32::from(i));
    m.write_u8(t + L::ROSTER_LENS + row, len);
    let e = table.wrapping_add((u16::from(len).wrapping_sub(base) << 3) as i16 as u32);
    let first = m.read_u32(e);
    let count = m.read_u32(e + 4) as u16;
    let (r, _) = rng::below(m, count);
    let a = first.wrapping_add(u32::from(r) * u32::from(len));
    m.write_u32(t + L::ROSTER_ENTRIES + row * 4, a);
}

/// One row of the list (empty if there is no name). Original:
/// `Results_RosterDrawDispatch_03e7a6` (`Results_RosterDrawA_03e7c0` normal,
/// `Results_RosterDrawB_03e84c` alternative).
pub fn draw_name(m: &mut impl Memory, t: u32, entry: u32, len: u8, style: u8, at: u16) {
    m.spend(20);
    let normal = m.read_u8(L::ALT_MODE) == 0;
    branch(m, !normal);
    // `bra` (only in the first branch) and the caller's `rts`.
    let tail = if normal { BRA + RTS } else { RTS };
    m.spend(JSR + 6);
    if !branch(m, entry != 0) {
        m.spend(RTS + tail);
        return;
    }
    let right = m.read_u8(t + L::PLAYER_68) == 1;
    let mut p = entry;
    let mut at = at;
    if normal {
        m.spend(66);
        at = at.wrapping_add(m.read_u16(L::NAME_INDENT + u32::from(len) * 2));
        if taken(m, right, 8) {
            at = at.wrapping_add(L::COLUMN_OFFSET[1]);
        }
        let mut k = len as i8;
        loop {
            m.spend(20);
            let c = m.read_u8(p);
            p += 1;
            let ch = if branch(m, c >= L::NAME_HIGH) {
                m.spend(16);
                u16::from(c - L::NAME_HIGH) | L::NAME_CH_HIGH
            } else {
                m.spend(18);
                u16::from(c) | L::NAME_CH
            };
            hud::put_then(m, at, ch, 8 + 4 + 8);
            at = at.wrapping_add(0x20);
            k = k.wrapping_sub(1);
            if !branch(m, k > 0) {
                break;
            }
        }
        m.spend(4);
        hud::put_then(m, at, L::CLEAR_CH, 8 + 4 + 20 + 4 + 4 + 8 + 14 + 4 + 4 + JSR);
        at = at.wrapping_add(0x20);
        let ch = m.read_u16(L::RANK_TILES + u32::from(style) * 2);
        hud::fill_tiles(m, at, ch, L::RANK_COLS, 1);
        m.spend(RTS);
    } else {
        m.spend(16);
        if taken(m, right, 8) {
            at = at.wrapping_add(L::COLUMN_OFFSET[1]);
        }
        m.spend(20 + 4 + 4 + 10 + 8);
        let rank = L::RANK_ALT + u32::from(style) * L::RANK_ALT_LEN;
        for k in 0..L::RANK_ALT_LEN {
            let c = m.read_u8(rank + k);
            m.spend(4 + 8);
            hud::put_then(m, at, L::NAME_CH | u16::from(c), 8);
            at = at.wrapping_add(0x20);
        }
        let mut k = len as i8;
        loop {
            let c = m.read_u8(p);
            p += 1;
            m.spend(4 + 8);
            hud::put_then(m, at, L::NAME_CH | u16::from(c), 8 + 4 + 8);
            at = at.wrapping_add(0x20);
            k = k.wrapping_sub(1);
            if !branch(m, k > 0) {
                break;
            }
        }
        m.spend(RTS);
    }
    m.spend(tail);
}

// --- dropping prize

/// Prize of a rescue: leaves its cell and flies to the column. Original:
/// `Results_PrizeSprite_03e91c`.
pub fn prize(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(156);
    anim::alloc_new_entry(m, t, L::PRIZE_GFX);
    let e = m.read_u16(t + A::SPRITE_ENTRY);
    continue_count::pin_sprite(m, e);
    m.write_u16(t + A::ATTR, L::PRIZE_ATTR);
    let f = m.read_u8(t + T::FLAGS);
    m.write_u8(t + T::FLAGS, f | L::PRIZE_FLAG);
    anim::start(m, t, L::PRIZE_SCRIPT);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + A::Y, L::PRIZE_Y);
    let side = usize::from(m.read_u16(t + L::SIDE) != 0);
    let second = branch(m, side != 0);
    m.spend(if second { 24 } else { 34 } + 28);
    let slot = m.read_u16(t + L::COUNT);
    taken(m, slot > L::PRIZE_SLOTS, 4);
    m.spend(150);
    let slot = slot.min(L::PRIZE_SLOTS);
    let x = m.read_u16(L::PRIZE_X[side] + u32::from(slot) * 2);
    m.write_u16(t + A::X, x);
    let angle = u16::from(banner::atan2(m, L::PRIZE_TARGET_X[side].wrapping_sub(x), L::PRIZE_DY));
    m.write_u16(t + L::ANGLE, angle);
    let (vx, vy) = trig::polar(m, angle, L::PRIZE_SPEED);
    m.write_u16(t + L::VEL_X, vx as u16);
    m.write_u16(t + L::VEL_Y, vy as u16);
    set_handler(m, t, L::PRIZE_LOOP);
    prize_loop(m)
}

/// Flies to the ground (or lands at once when sped up). Original:
/// `Results_PrizeSprite_03e91c+$A0` / `Results_PrizeFall_03e9dc`.
pub fn prize_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let p = parent(m, t);
    let gp = parent(m, p);
    let skip = m.read_u8(gp + L::SKIP) == 1;
    if taken(m, skip, 60) {
        set_handler(m, t, L::PRIZE_LAND);
    } else {
        m.spend(32);
        grunt::integrate(m, t);
        let landed = (m.read_u16(t + A::Y) as i16) > L::PRIZE_FLOOR;
        when(m, t, landed, L::PRIZE_LAND);
        m.spend(32);
    }
    anim::step(m, t);
    Flow::Return
}

/// Sounds, tells the list, updates the digit and goes. Original:
/// `Results_PrizeLand_03e9fa`.
pub fn prize_land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(4 + JSR);
    sound::play(m, L::PRIZE_SOUND);
    let p = parent(m, t);
    m.write_u8(p + L::REFRESH, 0xFF);
    let n = m.read_u16(t + L::TOTAL);
    let at = L::COUNT_AT.wrapping_add(offset(m, t));
    m.spend(16 + 12 + 12 + 4 + 12 + JSR);
    big_number(m, n, at, false);
    m.spend(JSR);
    tasks::kill_children(m, t);
    m.spend(JMP_ABS);
    tasks::finish(m)
}

// --- letreros finales

#[derive(Clone, Copy)]
enum Banner {
    A,
    B,
    C,
}

impl Banner {
    fn texts(self) -> [u32; 2] {
        match self {
            Banner::A => L::BANNER_A_TEXT,
            Banner::B => L::BANNER_B_TEXT,
            Banner::C => L::BANNER_C_TEXT,
        }
    }

    fn handlers(self) -> (u32, u32, u32) {
        match self {
            Banner::A => (L::BANNER_A_LOOP, L::BANNER_A_FINAL, L::BANNER_A_IDLE),
            Banner::B => (L::BANNER_B_LOOP, L::BANNER_B_FINAL, L::BANNER_B_IDLE),
            Banner::C => (L::BANNER_C_LOOP, L::BANNER_C_FINAL, L::BANNER_C_IDLE),
        }
    }

    /// B uses the score's large text; A and C, the continue one.
    fn draw(self, m: &mut impl Memory, t: u32, text: u32) {
        let off = offset(m, t);
        match self {
            Banner::A => continue_count::big_text(m, L::BANNER_AT.wrapping_add(off), text, L::BIG_PAL),
            Banner::B => player_hud::draw_big_text(m, L::BANNER_AT.wrapping_add(off), text, L::BIG_PAL as u8),
            Banner::C => continue_count::big_text(m, L::BANNER_C_AT.wrapping_add(off), text, L::BIG_PAL),
        }
    }
}

fn banner_start(m: &mut impl Machine, b: Banner) -> Flow {
    let t = m.task_register();
    m.spend(64);
    m.write_u16(t + L::BLINKS, L::BLINK_COUNT);
    m.write_u16(t + L::TIMER, 0);
    m.write_u8(t + L::PHASE, 0);
    set_handler(m, t, b.handlers().0);
    banner_loop(m, b)
}

fn banner_loop(m: &mut impl Machine, b: Banner) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let more = tick(m, t) > 0;
    if branch(m, more) {
        m.spend(16);
        return Flow::Return;
    }
    let blinks = m.read_u16(t + L::BLINKS);
    m.spend(16);
    if taken(m, blinks as i16 <= 0, 44) {
        set_handler(m, t, b.handlers().1);
        return Flow::Return;
    }
    let phase = m.read_u8(t + L::PHASE);
    m.spend(16);
    let second = branch(m, phase != 0);
    m.spend(if second { 20 } else { 30 } + 40);
    let text = b.texts()[usize::from(phase != 0)];
    b.draw(m, t, text);
    m.spend(52);
    m.write_u16(t + L::TIMER, L::BLINK_FRAMES);
    m.write_u8(t + L::PHASE, !phase);
    m.write_u16(t + L::BLINKS, blinks.wrapping_sub(1));
    Flow::Return
}

fn banner_final(m: &mut impl Machine, b: Banner) -> Flow {
    let t = m.task_register();
    m.spend(60);
    let text = b.texts()[0];
    b.draw(m, t, text);
    m.spend(44);
    set_handler(m, t, b.handlers().2);
    Flow::Return
}

/// Record sign. Original: `Results_BannerA_03ea2e`.
pub fn banner_a(m: &mut impl Machine) -> Flow {
    banner_start(m, Banner::A)
}

/// Original: `Results_BannerA_03ea2e+$18`.
pub fn banner_a_loop(m: &mut impl Machine) -> Flow {
    banner_loop(m, Banner::A)
}

/// End of the blinking: sound, points, medal (and another if they rescued fewer
/// than `MANY` without keeping the Slug) and the fixed text. Original:
/// `Results_BannerAFinal_03eaa2`.
pub fn banner_a_final(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(220);
    sound::play(m, L::BANNER_A_SOUND);
    score::award(m, t, L::BANNER_A_POINTS);
    let off = offset(m, t);
    glyph(m, L::BANNER_A_MEDAL_AT.wrapping_add(off), L::MEDAL + 2);
    let many = m.read_u16(t + L::TOTAL) >= L::MANY;
    if !branch(m, many) && {
        m.spend(28);
        let kept = slug_kept(m, t).is_some();
        !branch(m, kept)
    } {
        m.spend(164);
        glyph(m, L::BANNER_A_MEDAL2_AT.wrapping_add(off), L::MEDAL);
    }
    banner_final(m, Banner::A)
}

/// Sign for none rescued. Original: `Results_BannerB_03eb84`.
pub fn banner_b(m: &mut impl Machine) -> Flow {
    banner_start(m, Banner::B)
}

/// Original: `Results_BannerB_03eb84+$18`.
pub fn banner_b_loop(m: &mut impl Machine) -> Flow {
    banner_loop(m, Banner::B)
}

/// Original: `Results_BannerBDraw_03ebf8`.
pub fn banner_b_final(m: &mut impl Machine) -> Flow {
    banner_final(m, Banner::B)
}

/// Tie sign. Original: `Results_BannerC_03ec18`.
pub fn banner_c(m: &mut impl Machine) -> Flow {
    banner_start(m, Banner::C)
}

/// Original: `Results_BannerC_03ec18+$18`.
pub fn banner_c_loop(m: &mut impl Machine) -> Flow {
    banner_loop(m, Banner::C)
}

/// Original: `Results_BannerCDraw_03ec8c`.
pub fn banner_c_final(m: &mut impl Machine) -> Flow {
    banner_final(m, Banner::C)
}

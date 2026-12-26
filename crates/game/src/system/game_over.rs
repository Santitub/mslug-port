//! Game Over / Continue scene. Shown at the end of the game and, in the attract
//! mode, without credits. The main task falls from the top at its own speed. On
//! passing two heights it "hits" (sound and effects); on the ground it settles
//! the scene and waits for credits; then launches the CONTINUE text and its
//! path. Original: `GameOver_Boot_08f91a` … `GameOver_ContinueEnd_08feb6`.

use crate::cycles::{branch, taken, RTS};
use super::{anim, hud, palette, rng, scene, scroll, sound, tasks, video};
use crate::layout::{game_over as L, task as T};
use crate::mem::{Machine, Memory};
use crate::Flow;

/// Prepares the scene (background, sprites, position, speed and fade) and goes
/// on to create the figures. Original: `GameOver_Boot_08f91a`.
pub fn boot(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    scene::load(m, L::SCENE);
    m.spend(200);
    video::load_high_entries(m, L::ENTRIES);
    m.write_u16(t + L::X, L::START.0);
    m.write_u16(t + L::Y, L::START.1);
    m.write_u16(t + L::VEL_Y, L::START.2);
    for s in L::STATE {
        m.write_u8(t + s, 0);
    }
    m.write_u16(t + L::TIMER, L::START_TIMER);
    m.write_u16(t + L::COUNT, 0);
    m.write_u16(t + L::FIELD_84, 0);
    palette::spawn_fade(m, L::FADE.0, t, L::FADE.1);
    m.write_u32(t + T::HANDLER, L::SPAWN);
    Flow::Return
}

/// Child of `t` with routine `routine`; at its position if `follow`.
fn child(m: &mut impl Memory, t: u32, routine: u32, follow: bool) -> u32 {
    let c = tasks::spawn(m, routine, t);
    if follow {
        anim::copy_sprite_pos(m, t, c);
    }
    c
}

/// Creates the continue text and all the figures (letters, parts, backgrounds)
/// and starts falling. Original: `GameOver_Spawn_08f96a`.
pub fn spawn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(1628);
    child(m, t, L::CONTINUE_TEXT, false);
    for (routine, param) in L::FIGURES {
        let c = child(m, t, routine, true);
        if let Some(p) = param {
            m.write_u16(c + L::CHILD_PARAM, p);
        }
    }
    sound::play(m, L::SOUND_HIT);
    m.write_u32(t + T::HANDLER, L::FALL);
    fall(m)
}

/// Moves Y by the speed (8.8, with a fraction byte) while above `MOVE_FLOOR`.
/// Original: `GameOver_IntegrateY_08fcaa`.
pub fn integrate_y(m: &mut impl Memory, t: u32) {
    m.spend(16);
    let stop = (m.read_u16(t + L::Y) as i16) <= L::MOVE_FLOOR;
    if branch(m, stop) {
        m.spend(RTS);
        return;
    }
    m.spend(70 + RTS);
    let v = m.read_u16(t + L::VEL_Y);
    let frac = m.read_u8(t + L::Y_FRAC);
    let (f, carry) = frac.overflowing_add(v as u8);
    m.write_u8(t + L::Y_FRAC, f);
    let step = ((v as i16) >> 8) as u16;
    let y = m.read_u16(t + L::Y).wrapping_add(step).wrapping_add(carry as u16);
    m.write_u16(t + L::Y, y);
}

/// Children of a hit, each with timer `timer`.
fn hit_fx(m: &mut impl Memory, t: u32, fx: ([u32; 3], u16)) {
    m.spend(212);
    m.write_u8(t + L::STATE[1], 2);
    sound::stop(m, L::SOUND_HIT);
    for r in fx.0 {
        let c = child(m, t, r, true);
        m.write_u16(c + L::CHILD_TIMER, fx.1);
    }
}

/// Falls (every other frame); hits at both heights; on the ground goes to
/// [`landed`]. Original: `$08FBA2`.
pub fn fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let n = m.read_u16(t + L::COUNT).wrapping_add(1);
    m.write_u16(t + L::COUNT, n);
    let moves = !branch(m, n & 1 == 0) && {
        m.spend(16);
        let down = (m.read_u16(t + L::Y) as i16) <= L::GROUND;
        !branch(m, down)
    };
    if moves {
        m.spend(16);
        integrate_y(m, t);
        for (height, fx) in [(L::HIT_HIGH, L::HIT_HIGH_FX), (L::HIT_LOW, L::HIT_LOW_FX)] {
            m.spend(16);
            let here = m.read_u16(t + L::Y) == height;
            if branch(m, !here) {
                continue;
            }
            m.spend(16);
            let done = m.read_u8(t + L::STATE[1]) == 2;
            if !branch(m, done) {
                hit_fx(m, t, fx);
            }
        }
    }
    m.spend(16);
    let down = (m.read_u16(t + L::Y) as i16) <= L::GROUND;
    if taken(m, down, 52) {
        m.write_u8(t + L::STATE[1], 1);
        m.write_u16(t + L::TIMER, L::LANDED_TIMER);
        m.write_u32(t + T::HANDLER, L::LANDED);
    }
    m.spend(RTS);
    Flow::Return
}

/// Takes one from the timer; `true` on reaching 0. Counts the branch, not the
/// subtraction.
fn tick(m: &mut impl Memory, t: u32) -> bool {
    let v = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, v);
    !branch(m, v != 0)
}

/// On the ground: when the wait ends, one frame of scroll and the settling
/// effects. Original: `GameOver_Wait_08fcca`.
pub fn landed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    integrate_y(m, t);
    if tick(m, t) {
        m.spend(240);
        sound::stop(m, L::SOUND_HIT);
        m.write_u8(t + L::STATE[1], 2);
        scroll::frame(m, (0, 0));
        m.write_u16(t + L::TIMER, L::SETTLE_TIMER);
        for r in L::LANDED_FX {
            child(m, t, r, true);
        }
        m.write_u32(t + T::HANDLER, L::SETTLE);
    }
    m.spend(16);
    Flow::Return
}

/// Original: `GameOver_Wait2_08fd2e`.
pub fn settle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    integrate_y(m, t);
    if tick(m, t) {
        m.spend(120);
        sound::play(m, L::SOUND_HIT);
        m.write_u8(t + L::STATE[0], 3);
        m.write_u8(t + L::STATE[1], 0);
        m.write_u16(t + L::TIMER, L::FINAL_TIMER);
        scene::hide_layer_sprites(m, L::CAMERA);
        m.write_u32(t + T::HANDLER, L::FINAL);
    }
    m.spend(16);
    Flow::Return
}

/// Original: `GameOver_Final_08fd68`.
pub fn final_phase(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    integrate_y(m, t);
    let mark = m.read_u16(t + L::TIMER) == L::FINAL_MARK_AT;
    if taken(m, mark, 28) {
        m.write_u8(L::FINAL_MARK, 1);
        m.write_u8(t + L::STATE[1], 4);
    }
    m.spend(12);
    if tick(m, t) {
        m.spend(72);
        sound::play(m, L::SOUND_END);
        m.write_u8(t + L::STATE[1], 3);
        m.write_u16(t + L::TIMER, L::WAIT_TIMER);
        m.write_u32(t + T::HANDLER, L::WAIT_CREDIT);
    }
    m.spend(16);
    Flow::Return
}

/// Waits for credits; then removes the figures and launches the CONTINUE text.
/// Original: `GameOver_WaitCredit_08fdaa`.
pub fn wait_credit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let none = m.read_u8(L::CREDIT_READY) == 0;
    if branch(m, none) || {
        m.spend(12);
        !tick(m, t)
    } {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(184 + RTS);
    tasks::kill_children(m, t);
    m.write_u8(t + L::STATE[0], 0);
    child(m, t, L::CONTINUE_TEXT, false);
    for r in L::CONTINUE_FX {
        child(m, t, r, true);
    }
    m.write_u32(t + T::HANDLER, L::CONTINUE);
    Flow::Return
}

/// Original: `GameOver_Continue_08fdf8`.
pub fn continue_phase(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let other = m.read_u8(t + L::STATE[0]) != 1;
    if branch(m, other) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(140 + RTS);
    child(m, t, L::CONTINUE_MID, true);
    for (o, f) in L::ORIGIN.iter().zip([L::X, L::Y]) {
        let v = m.read_u16(t + f);
        m.write_u16(t + o, v);
    }
    m.write_u16(t + L::TIMER, L::PATH_TIMER);
    m.write_u16(t + L::COUNT, 0);
    m.write_u32(t + T::HANDLER, L::PATH);
    Flow::Return
}

/// Follows the offset table from the origin. Original:
/// `GameOver_ContinuePath_08fe32`.
pub fn path(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let i = m.read_u16(t + L::COUNT);
    if taken(m, (i as i16) < L::PATH_LEN, 128) {
        let e = L::PATH_TABLE.wrapping_add(((i.wrapping_mul(4)) as i16) as u32);
        for (k, (o, f)) in L::ORIGIN.iter().zip([L::X, L::Y]).enumerate() {
            let v = m.read_u16(e + 2 * k as u32).wrapping_add(m.read_u16(t + o));
            m.write_u16(t + f, v);
        }
        m.write_u16(t + L::COUNT, i.wrapping_add(1));
    }
    m.spend(12);
    if tick(m, t) {
        m.spend(136);
        m.write_u16(t + L::TIMER, L::SETTLE_TIMER);
        for r in L::PATH_FX {
            child(m, t, r, true);
        }
        m.write_u32(t + T::HANDLER, L::HOLD);
    }
    m.spend(16);
    Flow::Return
}

/// Original: `GameOver_ContinueHold_08fe9c` (+ `Continue_Text_DrawTitle_091618`).
pub fn hold(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    if tick(m, t) {
        m.spend(56);
        m.write_u16(t + L::TIMER, L::HOLD_TIMER);
        draw_title(m);
        m.write_u32(t + T::HANDLER, L::END);
    }
    m.spend(16);
    Flow::Return
}

/// "CONTINUE?" on the fix layer. Original: `Continue_Text_DrawTitle_091618`.
pub fn draw_title(m: &mut impl Memory) -> u32 {
    m.spend(44);
    let end = hud::draw_text(m, L::TITLE.0, L::TITLE.1, L::TITLE.2);
    m.spend(16);
    end
}

/// When the wait ends, the scene stops waiting and the task stays still.
/// Original: `GameOver_ContinueEnd_08feb6`.
pub fn end(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    if tick(m, t) {
        m.spend(44);
        m.write_u8(L::SCENE_WAIT, 0);
        m.write_u32(t + T::HANDLER, L::IDLE);
    }
    m.spend(16);
    Flow::Return
}

/// Is `t`'s parent in state `v` (byte `STATE[k]`)? Original:
/// `GO_ParentState21Is2_0910a2` … `GO_ParentState21Is4_09110a`.
pub fn parent_state_is(m: &mut impl Memory, t: u32, k: usize, v: u8) -> bool {
    let mother = m.read_u32(t + T::OWNER);
    let same = m.read_u8(mother + L::STATE[k]) == v;
    m.spend(32);
    branch(m, !same);
    m.spend(20 + RTS);
    same
}

/// Same as [`parent_state_is`], read inline (counts nothing).
fn mother_in(m: &mut impl Memory, t: u32, k: usize, v: u8) -> bool {
    let mother = m.read_u32(t + T::OWNER);
    m.read_u8(mother + L::STATE[k]) == v
}

/// Setup of letter `k` of "GAME OVER" and first frame. Original:
/// `GO_Letter_V0_090728` … `GO_Letter_V13_090ac6`.
pub fn letter(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(52 + if k == 13 { 156 } else if L::LETTERS[k].7 != 0 { 178 } else { 166 });
    let (_, gfx, prio, state, index, hit_gfx, fall_gfx, wait, script) = L::LETTERS[k];
    anim::alloc_entry(m, t, gfx);
    anim::set_attr(m, t, L::LETTER_ATTR);
    let a = m.read_u16(t + L::ATTR) & L::ATTR_PRIO_MASK;
    m.write_u16(t + L::ATTR, a | prio);
    m.write_u8(t + L::STATE[1], state);
    m.write_u16(t + L::LETTER_INDEX, index);
    m.write_u16(t + L::LETTER_HIT_GFX, hit_gfx);
    m.write_u16(t + L::LETTER_FALL_GFX, fall_gfx);
    if wait != 0 {
        m.write_u16(t + L::LETTER_WAIT, wait);
    }
    anim::start(m, t, script);
    m.write_u8(t + L::STATE[0], 0);
    m.write_u16(t + L::LETTER_TIMER, 1);
    m.write_u32(t + T::HANDLER, L::LETTER_RUN);
    letter_run(m)
}

/// Every frame of a letter: follows the parent with its offset, animates
/// (except while waiting), animates its palette on the hit, changes graphics on
/// falling, then fades and is removed. Original: `GO_Letter_Common_090b08` (+
/// `GO_Letter_FadeOut_090c12`).
pub fn letter_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let still = parent_state_is(m, t, 1, 2);
    if !branch(m, still) {
        m.spend(226);
        let mother = m.read_u32(t + T::OWNER);
        let index = u32::from(m.read_u16(t + L::LETTER_INDEX));
        let table = m.read_u32(L::LETTER_OFFSETS + index * 4);
        let off = table + u32::from(m.read_u16(mother + L::PHASE)) * 4;
        for (k, f) in [L::X, L::Y].into_iter().enumerate() {
            let k = 2 * k as u32;
            let v = m
                .read_u16(L::LETTER_BASE + k)
                .wrapping_add(m.read_u16(off + k))
                .wrapping_add(m.read_u16(mother + f));
            m.write_u16(t + f, v);
        }
        let now = m.read_u8(t + L::STATE[1]) == 0;
        let waiting = !branch(m, now) && {
            m.spend(12);
            let over = m.read_u16(t + L::LETTER_WAIT) == 0;
            !branch(m, over)
        };
        if waiting {
            m.spend(22);
            let w = m.read_u16(t + L::LETTER_WAIT) - 1;
            m.write_u16(t + L::LETTER_WAIT, w);
        } else {
            m.spend(16);
            anim::step(m, t);
        }
        m.spend(32);
        let hit = mother_in(m, t, 1, 1);
        let done = m.read_u8(t + L::STATE[0]) != 0;
        if !branch(m, !hit) && {
            m.spend(12);
            !branch(m, done)
        } {
            m.spend(60);
            m.write_u8(t + L::STATE[0], 0x80);
            let entry = m.read_u16(t + L::SPRITE_ENTRY);
            let first = m.read_u16(t + L::LETTER_HIT_GFX);
            video::start_entry_anim(m, entry, first, L::LETTER_PAL_ANIM.0, L::LETTER_PAL_ANIM.1);
        }
    }
    m.spend(16);
    let falling = parent_state_is(m, t, 1, 3);
    let changed = m.read_u8(t + L::STATE[0]) == 0xFF;
    if !branch(m, !falling) && {
        m.spend(16);
        !branch(m, changed)
    } {
        m.spend(40);
        m.write_u8(t + L::STATE[0], 0xFF);
        let g = m.read_u16(t + L::LETTER_FALL_GFX);
        anim::alloc_entry(m, t, g);
    }
    m.spend(16);
    let falling = parent_state_is(m, t, 1, 3);
    if branch(m, !falling) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(12);
    let out = m.read_u16(t + L::LETTER_TIMER) == 0;
    if branch(m, out) {
        return letter_fade(m, t);
    }
    let left = m.read_u16(t + L::LETTER_TIMER) - 1;
    m.write_u16(t + L::LETTER_TIMER, left);
    m.spend(12);
    if taken(m, left == 0, 40) {
        for l in L::LEVELS {
            m.write_u8(t + l, L::LETTER_DIM);
        }
        let glows = m.read_u16(t + L::LETTER_INDEX) == L::GLOW_LETTER;
        if taken(m, glows, 48) {
            child(m, t, L::GLOW, true);
        }
    }
    m.spend(RTS);
    Flow::Return
}

fn letter_fade(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(48);
    for l in L::LEVELS {
        let v = m.read_u8(t + l).wrapping_sub(L::LETTER_FADE_STEP);
        m.write_u8(t + l, v);
    }
    let more = m.read_u8(t + L::LEVELS[0]) > L::LETTER_FADE_END;
    if branch(m, more) {
        m.spend(RTS);
        Flow::Return
    } else {
        m.spend(8);
        tasks::finish(m)
    }
}

/// The glow that comes off a letter: goes up a level little by little.
/// Original: `GO_Glow_090c30`.
pub fn glow(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(236);
    anim::alloc_entry(m, t, L::GLOW_GFX);
    let x = m.read_u16(t + L::X).wrapping_sub(L::GLOW_OFFSET.0);
    m.write_u16(t + L::X, x);
    let y = m.read_u16(t + L::Y).wrapping_add(L::GLOW_OFFSET.1);
    m.write_u16(t + L::Y, y);
    for l in L::LEVELS {
        m.write_u8(t + l, L::GLOW_LEVEL);
    }
    m.write_u16(t + L::GLOW_RATE, 1);
    m.write_u16(t + L::GLOW_WAIT, 1);
    palette::spawn_fade(m, L::GLOW_FADE.0, t, L::GLOW_FADE.1);
    anim::set_attr(m, t, L::GLOW_ATTR);
    let a = m.read_u16(t + L::ATTR) & L::ATTR_PRIO_MASK;
    m.write_u16(t + L::ATTR, a);
    anim::start(m, t, L::GLOW_ANIM);
    m.write_u32(t + T::HANDLER, L::GLOW_RUN);
    glow_run(m)
}

/// Original: `$090C8E` (inside `GO_Glow_090c30`).
pub fn glow_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    anim::step(m, t);
    let w = m.read_u16(t + L::GLOW_WAIT).wrapping_sub(1);
    m.write_u16(t + L::GLOW_WAIT, w);
    if branch(m, w != 0) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(36);
    let r = m.read_u16(t + L::GLOW_RATE);
    m.write_u16(t + L::GLOW_WAIT, r);
    let full = m.read_u8(t + L::LEVELS[0]) == 0xFF;
    if taken(m, !full, 32) {
        for l in L::LEVELS {
            let v = m.read_u8(t + l).wrapping_add(L::LETTER_FADE_STEP);
            m.write_u8(t + l, v);
        }
    }
    m.spend(RTS);
    Flow::Return
}

/// Glow that drifts to a point and fades; then sets the parent to state 1.
/// Original: `GO_Glow_Drift_090cba`.
pub fn glow_drift(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(296);
    anim::alloc_entry(m, t, L::GLOW_GFX);
    let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    m.write_u16(t + L::GLOW_DRIFT_TARGET_POS[0], x.wrapping_add(L::GLOW_DRIFT_TARGET.0));
    m.write_u16(t + L::GLOW_DRIFT_TARGET_POS[1], y.wrapping_add(L::GLOW_DRIFT_TARGET.1));
    m.write_u16(t + L::X, x.wrapping_sub(L::GLOW_DRIFT_START.0));
    m.write_u16(t + L::Y, y.wrapping_add(L::GLOW_DRIFT_START.1));
    for l in L::LEVELS {
        m.write_u8(t + l, 0xFF);
    }
    m.write_u16(t + L::GLOW_RATE, 1);
    m.write_u16(t + L::GLOW_WAIT, 1);
    palette::spawn_fade(m, L::GLOW_DRIFT_FADE.0, t, L::GLOW_DRIFT_FADE.1);
    anim::set_attr(m, t, L::GLOW_ATTR);
    set_priority(m, t, 0);
    anim::start(m, t, L::GLOW_ANIM);
    m.write_u32(t + T::HANDLER, L::GLOW_DRIFT_RUN);
    glow_drift_run(m)
}

/// Original: `$090D2E` (inside `GO_Glow_Drift_090cba`).
pub fn glow_drift_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    anim::step(m, t);
    // Covers half the remaining distance (at least +1 in X and -1 in Y).
    for (k, f) in [L::X, L::Y].into_iter().enumerate() {
        let target = m.read_u16(t + L::GLOW_DRIFT_TARGET_POS[k]);
        let pos = m.read_u16(t + f);
        if k == 1 {
            m.spend(24);
        }
        if taken(m, target != pos, 36) {
            let mut d = ((target.wrapping_sub(pos) as i16) >> 1) as u16;
            if taken(m, d == 0, 4) {
                d = if k == 0 { 1 } else { 0xFFFF };
            }
            m.spend(12);
            m.write_u16(t + f, pos.wrapping_add(d));
        }
    }
    m.spend(12);
    let w = m.read_u16(t + L::GLOW_WAIT).wrapping_sub(1);
    m.write_u16(t + L::GLOW_WAIT, w);
    if branch(m, w != 0) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(68);
    let r = m.read_u16(t + L::GLOW_RATE);
    m.write_u16(t + L::GLOW_WAIT, r);
    for l in L::LEVELS {
        let v = m.read_u8(t + l).wrapping_sub(L::GLOW_DRIFT_DIM);
        m.write_u8(t + l, v);
    }
    let more = m.read_u8(t + L::LEVELS[0]) > L::GLOW_DRIFT_END;
    if branch(m, more) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(36);
    let mother = m.read_u32(t + T::OWNER);
    m.write_u8(mother + L::STATE[0], 1);
    tasks::finish(m)
}

/// Sprite priority: bits 2–4 of `ATTR`.
fn set_priority(m: &mut impl Memory, t: u32, prio: u16) {
    let a = m.read_u16(t + L::ATTR) & L::ATTR_PRIO_MASK;
    m.write_u16(t + L::ATTR, a | prio);
}

/// On the hit (parent in state 1) animates its entry's palette once. The caller
/// counts reading the parent's state.
fn flash_on_hit(m: &mut impl Memory, t: u32) {
    let hit = mother_in(m, t, 1, 1);
    let done = m.read_u8(t + L::STATE[1]) != 0;
    if !branch(m, !hit) && {
        m.spend(12);
        !branch(m, done)
    } {
        m.spend(60);
        m.write_u8(t + L::STATE[1], 0xFF);
        let entry = m.read_u16(t + L::SPRITE_ENTRY);
        let first = m.read_u16(t + L::LETTER_HIT_GFX);
        video::start_entry_anim(m, entry, first, L::LETTER_PAL_ANIM.0, L::LETTER_PAL_ANIM.1);
    }
}

/// When the scene ends (parent in state 4) goes on to be removed.
fn finish_when_done(m: &mut impl Memory, t: u32) {
    m.spend(16);
    let done = parent_state_is(m, t, 1, 4);
    if taken(m, done, 28) {
        m.write_u32(t + T::HANDLER, L::FINISH);
    }
    m.spend(RTS);
}

/// Big figure (`b` = the second). Original: `GO_Figure_A_090db0`,
/// `GO_Figure_B_090de2`.
pub fn figure(m: &mut impl Machine, b: bool) -> Flow {
    let t = m.task_register();
    m.spend(if b { 172 } else { 150 });
    let (gfx, attr, prio, script) = if b { L::FIGURE_B } else { L::FIGURE_A };
    anim::alloc_entry(m, t, gfx);
    m.write_u8(t + L::STATE[1], 0);
    m.write_u8(t + L::STATE[0], 0);
    anim::set_attr(m, t, attr);
    if let Some(p) = prio {
        set_priority(m, t, p);
    }
    m.write_u16(t + L::LETTER_HIT_GFX, L::FIGURE_HIT_GFX);
    anim::start(m, t, script);
    m.write_u32(t + T::HANDLER, L::FIGURE_RUN);
    figure_run(m)
}

/// Follows the parent and animates. Original: `GO_Figure_Run_090e1c`.
pub fn figure_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let still = parent_state_is(m, t, 1, 2);
    if !branch(m, still) {
        m.spend(104);
        let mother = m.read_u32(t + T::OWNER);
        for f in [L::X, L::Y] {
            let v = m.read_u16(mother + f);
            m.write_u16(t + f, v);
        }
        anim::step(m, t);
        flash_on_hit(m, t);
    }
    finish_when_done(m, t);
    Flow::Return
}

/// Final routine: removed. Original: `$090E7E`.
pub fn finish(m: &mut impl Machine) -> Flow {
    m.spend(8);
    tasks::finish(m)
}

/// Part `+$80` of the figure. Original: `GO_Figure_Part_090e86`.
pub fn part(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(172);
    anim::alloc_entry(m, t, L::PART.0);
    m.write_u8(t + L::STATE[1], 0);
    m.write_u8(t + L::STATE[0], 0);
    anim::set_attr(m, t, 0);
    set_priority(m, t, 0);
    m.write_u16(t + L::LETTER_HIT_GFX, L::PART.1);
    anim::start(m, t, L::PART.2);
    m.write_u32(t + T::HANDLER, L::PART_RUN);
    part_run(m)
}

/// Original: `$090EC6` (inside `GO_Figure_Part_090e86`).
pub fn part_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let still = parent_state_is(m, t, 1, 2);
    if branch(m, still) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(148 + RTS);
    let mother = m.read_u32(t + T::OWNER);
    let e = L::PART_OFFSETS + u32::from(m.read_u16(t + L::CHILD_PARAM)) * 4;
    for (k, f) in [L::X, L::Y].into_iter().enumerate() {
        let v = m.read_u16(e + 2 * k as u32).wrapping_add(m.read_u16(mother + f));
        m.write_u16(t + f, v);
    }
    anim::step(m, t);
    Flow::Return
}

/// Scrolling background `k` (0 or 1). Original: `GO_Scroller_A_090f00`,
/// `GO_Scroller_B_090f68`.
pub fn scroller(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 0 { 280 } else { 270 });
    let (gfx, state, prio, vel, xs, script) = L::SCROLLERS[k];
    anim::alloc_entry(m, t, gfx);
    m.write_u8(t + L::STATE[1], state);
    m.write_u8(t + L::STATE[0], 0);
    anim::set_attr(m, t, 0);
    set_priority(m, t, prio);
    m.write_u16(t + L::VEL_X, vel);
    let i = u32::from(m.read_u16(t + L::CHILD_PARAM)) * 2;
    let x = m.read_u16(xs + i).wrapping_add(m.read_u16(t + L::X));
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::LETTER_HIT_GFX, L::FIGURE_HIT_GFX);
    m.write_u16(t + L::CHILD_TIMER, L::SCROLLER_WAIT);
    anim::start(m, t, script);
    m.write_u32(t + T::HANDLER, L::SCROLLER_RUN);
    scroller_run(m)
}

/// Adds the 8.8 speed `vel` to position `pos` with the fraction byte.
fn integrate(m: &mut impl Memory, t: u32, vel: u16, frac: u32, pos: u32) {
    let (f, carry) = m.read_u8(t + frac).overflowing_add(vel as u8);
    m.write_u8(t + frac, f);
    let step = (((vel as i16) >> 8) as u16).wrapping_add(carry as u16);
    let v = m.read_u16(t + pos).wrapping_add(step);
    m.write_u16(t + pos, v);
}

/// At the parent's height; darkens as it advances, goes back to the left on
/// leaving, animates after the wait and animates the palette on the hit.
/// Original: `GO_Scroller_Run_090fce`.
pub fn scroller_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let still = parent_state_is(m, t, 1, 2);
    if !branch(m, still) {
        m.spend(68);
        let mother = m.read_u32(t + T::OWNER);
        let y = m.read_u16(mother + L::Y).wrapping_add(L::SCROLLER_Y_OFFSET);
        m.write_u16(t + L::Y, y);
        let x = m.read_u16(t + L::X) as i16;
        let dark = (m.read_u8(t + L::LEVELS[0]) as i8) <= L::SCROLLER_DIM_FROM;
        if !branch(m, dark)
            && {
                m.spend(20);
                !branch(m, x < L::SCROLLER_DIM_X)
            }
            && {
                m.spend(8);
                !branch(m, x & 1 == 0)
            }
        {
            m.spend(24);
            for l in L::LEVELS {
                let v = m.read_u8(t + l).wrapping_sub(2);
                m.write_u8(t + l, v);
            }
        }
        m.spend(86);
        let vel = m.read_u16(t + L::VEL_X);
        integrate(m, t, vel, L::X_FRAC, L::X);
        let wraps = (m.read_u16(t + L::X) as i16) > L::SCROLLER_WRAP.0;
        if taken(m, wraps, 48) {
            for l in L::LEVELS {
                m.write_u8(t + l, 0xFF);
            }
            m.write_u16(t + L::X, L::SCROLLER_WRAP.1);
            m.write_u16(t + L::X_FRAC, 0);
        }
        let w = m.read_u16(t + L::CHILD_TIMER);
        m.spend(12);
        if !branch(m, w == 0) {
            m.spend(22);
            m.write_u16(t + L::CHILD_TIMER, w - 1);
        } else {
            m.spend(16);
            anim::step(m, t);
        }
        m.spend(32);
        flash_on_hit(m, t);
    }
    finish_when_done(m, t);
    Flow::Return
}

/// The parent copies its phase to its own. Original: `GO_CopyParam84_091096`
/// (command of an animation script).
pub fn copy_phase(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(52);
    let mother = m.read_u32(t + T::OWNER);
    let v = m.read_u16(t + L::PHASE);
    m.write_u16(mother + L::PHASE, v);
    mother
}

/// Adds a spark after `t`'s children; returns the same as
/// [`tasks::spawn_last`]. Original: `GO_Particle_Add_091124`.
pub fn add_particle(m: &mut impl Memory, t: u32) -> (u32, u32) {
    m.spend(48);
    tasks::spawn_last(m, L::PARTICLE, t)
}

/// Spark with random speed and direction. Original: `GO_Particle_091130`.
pub fn particle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    let kind = (rng::next(m).0 & 1) as usize;
    branch(m, kind == 0);
    m.spend(288);
    let (vel_x, gravity, script) = L::PARTICLE_KINDS[kind];
    anim::alloc_entry(m, t, L::PARTICLE_GFX);
    m.write_u16(t + L::X, L::PARTICLE_POS.0);
    m.write_u16(t + L::Y, L::PARTICLE_POS.1);
    let dx = (rng::next(m).0 & 0xF).wrapping_sub(8);
    let x = m.read_u16(t + L::X).wrapping_add(dx);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::VEL_X, vel_x);
    m.write_u16(t + L::VEL_Y, L::PARTICLE_VEL_Y);
    m.write_u16(t + L::GRAVITY, gravity);
    m.write_u16(t + L::CHILD_TIMER, 0);
    let a = (rng::next(m).0 & 0xF0).wrapping_sub(0x80);
    let b = rng::next(m).0 & 0x30;
    let v = m.read_u16(t + L::VEL_X).wrapping_add(a).wrapping_add(b);
    m.write_u16(t + L::VEL_X, v);
    anim::set_attr(m, t, L::PARTICLE_ATTR);
    set_priority(m, t, 0);
    let rare = rng::next(m).0 & 3 == 0;
    let s = if branch(m, rare) {
        m.spend(36);
        L::PARTICLE_RARE
    } else {
        m.spend(46);
        script
    };
    m.spend(if kind == 1 { 38 } else { 28 });
    anim::start(m, t, s);
    m.write_u32(t + T::HANDLER, L::PARTICLE_RUN);
    particle_run(m)
}

/// Moves at double speed with gravity, fades and is removed on falling (or if
/// the scene ends). Original: `GO_Particle_Run_09128a`.
pub fn particle_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let mother = m.read_u32(t + T::OWNER);
    let scene = m.read_u32(mother + T::OWNER);
    let over = m.read_u8(scene + L::STATE[0]) == 2;
    if branch(m, over) {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(372);
    for _ in 0..2 {
        let vel = m.read_u16(t + L::VEL_X);
        integrate(m, t, vel, L::X_FRAC, L::X);
    }
    for _ in 0..2 {
        let g = m.read_u16(t + L::GRAVITY);
        let v = m.read_u16(t + L::VEL_Y).wrapping_sub(g);
        m.write_u16(t + L::VEL_Y, v);
        integrate(m, t, v, L::Y_FRAC, L::Y);
    }
    anim::step(m, t);
    let n = m.read_u16(t + L::CHILD_TIMER).wrapping_add(1);
    m.write_u16(t + L::CHILD_TIMER, n);
    if taken(m, (n as i16) >= 1, 36) {
        m.write_u16(t + L::CHILD_TIMER, 0);
        for l in L::LEVELS {
            let v = m.read_u8(t + l).wrapping_sub(L::PARTICLE_FADE);
            m.write_u8(t + l, v);
        }
    }
    m.spend(16);
    let above = (m.read_u16(t + L::Y) as i16) > L::PARTICLE_FLOOR;
    if branch(m, above) {
        m.spend(RTS);
        Flow::Return
    } else {
        m.spend(8);
        tasks::finish(m)
    }
}


/// Adds entry `i` (4 bytes: dX, dY) of `table` to the position.
fn add_table_offset(m: &mut impl Memory, t: u32, table: u32, i: u16) {
    let e = table.wrapping_add(i32::from(i.wrapping_mul(4) as i16) as u32);
    for (k, f) in [L::X, L::Y].into_iter().enumerate() {
        let v = m.read_u16(t + f).wrapping_add(m.read_u16(e + 2 * k as u32));
        m.write_u16(t + f, v);
    }
}

/// Sprite that slides in (`k`: 0 = right, 1 = left). Original:
/// `GO_Sprite_Right_08fecc`, `GO_Sprite_Left_08ff2c`.
pub fn slider(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 0 { 238 } else { 228 });
    let (gfx, x, y, offset, step, column, attr, script) = L::SLIDERS[k];
    anim::alloc_entry(m, t, gfx);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    m.write_u16(t + L::ORIGIN[0], x);
    m.write_u16(t + L::SLIDE_OFFSET, offset);
    m.write_u16(t + L::SLIDE_STEP, step);
    m.write_u16(t + L::SLIDE_COLUMN, column);
    m.write_u16(t + L::COUNT, 0);
    anim::set_attr(m, t, attr);
    set_priority(m, t, 0);
    anim::start(m, t, script);
    m.write_u32(t + T::HANDLER, L::SLIDE);
    slide(m)
}

/// Approaches the origin and on arriving bounces following a table (the first
/// time flags the scene and sounds). Original: `GO_Sprite_Slide_08ff88`.
pub fn slide(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let offset = m.read_u16(t + L::SLIDE_OFFSET);
    let x = m.read_u16(t + L::ORIGIN[0]).wrapping_add(offset);
    m.write_u16(t + L::X, x);
    if !branch(m, offset == 0) {
        m.spend(34);
        let v = offset.wrapping_add(m.read_u16(t + L::SLIDE_STEP));
        m.write_u16(t + L::SLIDE_OFFSET, v);
    } else {
        let n = m.read_u16(t + L::COUNT);
        m.spend(16);
        if taken(m, (n as i16) < L::SLIDE_STEPS, 12) {
            if taken(m, n == 0, 36) {
                m.write_u8(L::FINAL_MARK, L::SLIDE_MARK);
                sound::play(m, L::SOUND_SLIDE);
            }
            m.spend(102);
            let col = m.read_u16(t + L::SLIDE_COLUMN);
            let e = L::SLIDE_TABLE + u32::from(n) * 4;
            let a = e.wrapping_add(i32::from(col as i16) as u32);
            let x = m.read_u16(t + L::X).wrapping_add(m.read_u16(a));
            m.write_u16(t + L::X, x);
            m.write_u16(t + L::COUNT, n.wrapping_add(1));
        }
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Sprite that follows the parent at a fixed distance (`k` = 0 or 1). Original:
/// `GO_Sprite_Mid_08fff6`, `GO_Sprite_MidB_09004c`.
pub fn follower(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 0 { 220 } else { 200 });
    let (gfx, dx, dy, no_pal, attr, snd, script) = L::FOLLOWERS[k];
    anim::alloc_entry(m, t, gfx);
    m.write_u16(t + L::FOLLOW_OFFSET[0], dx);
    m.write_u16(t + L::FOLLOW_OFFSET[1], dy);
    m.write_u16(t + L::FOLLOW_NO_PAL, no_pal);
    m.write_u16(t + L::FOLLOW_PAL_DONE, 0);
    anim::set_attr(m, t, attr);
    set_priority(m, t, 0);
    if let Some(c) = snd {
        sound::play(m, c);
    }
    anim::start(m, t, script);
    m.write_u32(t + T::HANDLER, L::FOLLOW);
    Flow::Return
}

/// Follows the parent, animates and (if due) animates its palette once.
/// Original: `GO_Sprite_FollowParent_090098`.
pub fn follow(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    let mother = m.read_u32(t + T::OWNER);
    for (k, f) in [L::X, L::Y].into_iter().enumerate() {
        let v = m.read_u16(mother + f).wrapping_add(m.read_u16(t + L::FOLLOW_OFFSET[k]));
        m.write_u16(t + f, v);
    }
    anim::step(m, t);
    let never = m.read_u16(t + L::FOLLOW_NO_PAL) != 0;
    let done = m.read_u16(t + L::FOLLOW_PAL_DONE) != 0;
    if !branch(m, never) && {
        m.spend(12);
        !branch(m, done)
    } {
        m.spend(52);
        m.write_u16(t + L::FOLLOW_PAL_DONE, 0xFFFF);
        let entry = m.read_u16(t + L::SPRITE_ENTRY);
        let (first, len, mode) = L::FOLLOW_PAL;
        video::start_entry_anim(m, entry, first, len, mode);
    }
    m.spend(16);
    Flow::Return
}

/// Common setup of parts A, B and C.
fn prop(m: &mut impl Machine, t: u32, p: (u16, u16, u16, u16, u32, u32)) {
    let (gfx, x, y, attr, _, _) = p;
    anim::alloc_entry(m, t, gfx);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    anim::set_attr(m, t, attr);
    set_priority(m, t, 0);
}

/// Piece A. Original: `GO_Prop_A_0900e4`.
pub fn prop_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(172);
    prop(m, t, L::PROP_A);
    m.write_u16(t + L::TIMER, 0);
    anim::start(m, t, L::PROP_A.4);
    m.write_u32(t + T::HANDLER, L::PROP_A.5);
    prop_a_run(m)
}

/// Thrown off following a table; removed when the scene ends. Original:
/// `$090128`.
pub fn prop_a_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let over = parent_state_is(m, t, 0, 3);
    if taken(m, over, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    let n = m.read_u16(t + L::TIMER);
    if taken(m, (n as i16) < L::PROP_STEPS, 104) {
        add_table_offset(m, t, L::PROP_A_TABLE, n);
        m.write_u16(t + L::TIMER, n.wrapping_add(1));
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Piece B. Original: `GO_Prop_B_09016c`.
pub fn prop_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(184);
    prop(m, t, L::PROP_B);
    m.write_u16(t + L::TIMER, 0);
    m.write_u16(t + L::COUNT, 0);
    anim::start(m, t, L::PROP_B.4);
    m.write_u32(t + T::HANDLER, L::PROP_B.5);
    prop_b_run(m)
}

/// Animates the palette of part B and its three upper entries.
fn prop_b_flash(m: &mut impl Memory, t: u32, (len, mode): (u16, u8)) {
    let entry = m.read_u16(t + L::SPRITE_ENTRY);
    let (first, high) = L::PROP_B_PAL;
    video::start_entry_anim(m, entry, first, len, mode);
    for (i, g) in high {
        video::start_high_entry_anim(m, i, g, len, mode);
    }
}

/// Thrown off with a table, then bounces with another (at its start creates
/// part C and changes graphic). Original: `$0901B6`.
pub fn prop_b_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let over = parent_state_is(m, t, 0, 3);
    if taken(m, over, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    let n = m.read_u16(t + L::TIMER);
    if !branch(m, (n as i16) >= L::PROP_STEPS) {
        m.spend(16);
        if taken(m, n as i16 == L::PROP_B_FLASH_AT, 136) {
            prop_b_flash(m, t, L::PROP_B_PAL_MODES[0]);
        }
        m.spend(114);
        add_table_offset(m, t, L::PROP_B_TABLE, n);
        m.write_u16(t + L::TIMER, n.wrapping_add(1));
    } else {
        let k = m.read_u16(t + L::COUNT);
        m.spend(16);
        if taken(m, (k as i16) < L::PROP_B_STEPS2, 16) {
            if taken(m, k == 0, 104) {
                child(m, t, L::PROP_C_TASK, true);
                anim::alloc_entry(m, t, L::PROP_B_GFX2);
                video::load_high_entries(m, L::PROP_B_ENTRIES);
            }
            m.spend(16);
            if taken(m, k == 2, 136) {
                prop_b_flash(m, t, L::PROP_B_PAL_MODES[1]);
            }
            m.spend(104);
            add_table_offset(m, t, L::PROP_B_TABLE2, k);
            m.write_u16(t + L::COUNT, k.wrapping_add(1));
        }
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Part C (comes out of B). Original: `GO_Prop_C_0902fe`.
pub fn prop_c(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(160);
    prop(m, t, L::PROP_C);
    anim::start(m, t, L::PROP_C.4);
    m.write_u32(t + T::HANDLER, L::PROP_C.5);
    prop_c_run(m)
}

/// Animates and is removed when the animation ends. Original: `$09033C`.
pub fn prop_c_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let done = anim::step(m, t);
    if taken(m, done, 8) {
        return tasks::finish(m);
    }
    m.spend(16);
    Flow::Return
}

/// Effects sprite of the hits with its animation script.
fn fx_sprite(m: &mut impl Machine, t: u32, gfx: u16, attr: u16, script: u32) {
    anim::alloc_entry(m, t, gfx);
    anim::set_attr(m, t, attr);
    set_priority(m, t, L::FX_SPRITE.2);
    let _ = script;
}

/// Takes one from the timer; at zero is removed with its children, otherwise
/// animates.
fn animate_until_timer(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(12);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if taken(m, n == 0, 24) {
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Original: `$0905BA`, `$090628`, `$090684`, `$0906E0`.
fn animate_only(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(32);
    anim::step(m, t);
    Flow::Return
}

/// Takes from `field` half (`shift` = 1) or a quarter (2) of itself, at least
/// one; returns whether it went negative (and sets it to 0).
fn shrink(m: &mut impl Memory, t: u32, field: u32, shift: u32) -> bool {
    let v = m.read_u16(t + field);
    m.spend(if shift == 1 { 24 } else { 26 });
    taken(m, v >> shift == 0, 4);
    let d = (v >> shift).max(1);
    let r = v.wrapping_sub(d);
    m.spend(12);
    if taken(m, (r as i16) < 0, 24) {
        m.write_u16(t + field, 0);
        true
    } else {
        m.write_u16(t + field, r);
        false
    }
}

/// Zoom of the high hit: closes in from large and shrinks at the end. Original:
/// `GO_Zoom_09034e`.
pub fn zoom(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(224);
    let (gfx, attr, _) = L::FX_SPRITE;
    fx_sprite(m, t, gfx, attr, L::ZOOM_SCRIPT);
    m.write_u8(t + L::STATE[1], 0);
    m.write_u8(t + L::STATE[0], 0);
    m.write_u16(t + L::ORIGIN[0], L::ZOOM_CENTER.0);
    m.write_u16(t + L::ORIGIN[1], L::ZOOM_CENTER.1);
    m.write_u16(t + L::ZOOM_SIZE, L::ZOOM_START_SIZE);
    m.write_u16(t + L::ZOOM_SIZE_Y, 0);
    m.write_u16(t + L::COUNT, 0);
    anim::start(m, t, L::ZOOM_SCRIPT);
    m.write_u32(t + T::HANDLER, L::ZOOM_RUN);
    zoom_run(m)
}

/// Original: `$0903A4` (inside `GO_Zoom_09034e`).
pub fn zoom_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    for (k, f) in [L::X, L::Y].into_iter().enumerate() {
        let size = [L::ZOOM_SIZE, L::ZOOM_SIZE_Y][k];
        let v = m.read_u16(t + L::ORIGIN[k]).wrapping_sub(m.read_u16(t + size));
        m.write_u16(t + f, v);
    }
    anim::step(m, t);
    let early = (m.read_u16(t + L::TIMER) as i16) > L::ZOOM_SHRINK_AT;
    if !branch(m, early) {
        m.spend(16);
        let (drop_at, y, size_y) = L::ZOOM_DROP;
        let far = (m.read_u16(t + L::ZOOM_SIZE) as i16) >= drop_at;
        let done = m.read_u8(t + L::STATE[1]) != 0;
        if !branch(m, far) && {
            m.spend(12);
            !branch(m, done)
        } {
            m.spend(36);
            m.write_u8(t + L::STATE[1], 0xFF);
            m.write_u16(t + L::ORIGIN[1], y);
            m.write_u16(t + L::ZOOM_SIZE_Y, size_y);
        }
        if shrink(m, t, L::ZOOM_SIZE, 1) {
            m.write_u16(t + L::X, L::ZOOM_REST.0);
        }
        if shrink(m, t, L::ZOOM_SIZE_Y, 2) {
            m.write_u16(t + L::Y, L::ZOOM_REST.1);
        }
        m.spend(12);
        let dropped = m.read_u8(t + L::STATE[1]) != 0;
        if taken(m, dropped, 28) {
            let n = m.read_u16(t + L::COUNT).wrapping_add(1);
            m.write_u16(t + L::COUNT, n);
            if taken(m, (n as i16) >= L::ZOOM_SETTLE_FRAMES, 28) {
                m.write_u32(t + T::HANDLER, L::ZOOM_PATH);
            }
        }
    }
    dec_timer(m, t);
    Flow::Return
}

/// Last step of the zoom routines: takes one from the timer and returns.
fn dec_timer(m: &mut impl Memory, t: u32) {
    m.spend(28);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
}

/// Bounces following a table and tells the parent. Original:
/// `GO_Zoom_Path_090452`.
pub fn zoom_path(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::alloc_entry(m, t, L::FX_SPRITE.0);
    m.write_u16(t + L::X, L::ZOOM_REST.0);
    m.write_u16(t + L::Y, L::ZOOM_REST.1);
    m.write_u16(t + L::COUNT, 0);
    m.write_u32(t + T::HANDLER, L::ZOOM_PATH_RUN);
    zoom_path_run(m)
}

/// Original: `$090474` (inside `GO_Zoom_Path_090452`).
pub fn zoom_path_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let n = m.read_u16(t + L::COUNT);
    if taken(m, (n as i16) < L::ZOOM_PATH_STEPS, 92) {
        let e = L::ZOOM_PATH_TABLE.wrapping_add(i32::from(n.wrapping_mul(4) as i16) as u32);
        for (k, f) in [L::X, L::Y].into_iter().enumerate() {
            let v = m.read_u16(t + f).wrapping_add(m.read_u16(e + 2 * k as u32));
            m.write_u16(t + f, v);
        }
    }
    m.spend(44);
    anim::step(m, t);
    let n = m.read_u16(t + L::COUNT).wrapping_add(1);
    m.write_u16(t + L::COUNT, n);
    if taken(m, (n as i16) >= L::ZOOM_PATH_END, 56) {
        let mother = m.read_u32(t + T::OWNER);
        m.write_u8(mother + L::STATE[0], 1);
        m.write_u32(t + T::HANDLER, L::ZOOM_WAIT);
    }
    dec_timer(m, t);
    Flow::Return
}

/// Original: `GO_Zoom_Wait_0904c6`, `GO_Banner_Tick_0906ca`.
pub fn wait_timer(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    animate_until_timer(m, t)
}

/// Shake of the low hit, with a flash. Original: `GO_Shake_0904e4`.
pub fn shake(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(260);
    let (gfx, attr, _) = L::FX_SPRITE;
    fx_sprite(m, t, gfx, attr, L::SHAKE_SCRIPT);
    m.write_u16(t + L::X, L::SHAKE_POS.0);
    m.write_u16(t + L::Y, L::SHAKE_POS.1);
    m.write_u16(t + L::ORIGIN[0], L::SHAKE_POS.0);
    m.write_u16(t + L::ORIGIN[1], L::SHAKE_POS.1);
    m.write_u16(t + L::COUNT, 0);
    child(m, t, L::FLASH, true);
    anim::start(m, t, L::SHAKE_SCRIPT);
    m.write_u32(t + T::HANDLER, L::SHAKE_RUN);
    shake_run(m)
}

/// Original: `$090544`, `GO_Shake_Step_09055a`.
pub fn shake_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if taken(m, n == 0, 24) {
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(176);
    let i = m.read_u16(t + L::COUNT);
    let e = L::SHAKE_TABLE.wrapping_add(i32::from(i.wrapping_mul(4) as i16) as u32);
    for (k, f) in [L::X, L::Y].into_iter().enumerate() {
        let v = m.read_u16(e + 2 * k as u32).wrapping_add(m.read_u16(t + L::ORIGIN[k]));
        m.write_u16(t + f, v);
    }
    m.write_u16(t + L::COUNT, i.wrapping_add(2) & 7);
    anim::step(m, t);
    Flow::Return
}

/// Flash of the shake. Original: `GO_Flash_090592`.
pub fn flash(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(108);
    let (gfx, x, y, script) = L::FLASH_SPRITE;
    anim::alloc_entry(m, t, gfx);
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, y);
    anim::start(m, t, script);
    m.write_u32(t + T::HANDLER, L::FLASH_RUN);
    animate_only(m, t)
}

/// Original: `$0905BA`, `$090628`, `$090684`, `$0906E0` (only animate).
pub fn flash_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    animate_only(m, t)
}

/// Cartel `k` (A–D). Original: `GO_Banner_0905c2`, `GO_Banner_B_090630`,
/// `GO_Banner_C_09068c`, `GO_Banner_D_0906e8`.
pub fn banner(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 3 { 170 } else { 160 });
    let (gfx, attr, script, run) = L::BANNERS[k];
    fx_sprite(m, t, gfx, attr, script);
    m.write_u16(t + L::X, L::BANNER_POS.0);
    m.write_u16(t + L::Y, L::BANNER_POS.1);
    anim::start(m, t, script);
    m.write_u32(t + T::HANDLER, run);
    match k {
        0 => banner_run(m),
        1 => banner_b_run(m),
        _ => wait_timer(m),
    }
}

/// When the timer ends the hit sounds, the parent is told and it is removed;
/// otherwise animates. Original: `$090600`.
pub fn banner_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
    m.write_u16(t + L::TIMER, n);
    if branch(m, n != 0) {
        return animate_only(m, t);
    }
    m.spend(72);
    sound::play(m, L::SOUND_HIT);
    let mother = m.read_u32(t + T::OWNER);
    m.write_u8(mother + L::STATE[1], 0);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

/// Until the parent goes to state 3. Original: `$09066E`.
pub fn banner_b_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let over = parent_state_is(m, t, 0, 3);
    if taken(m, over, 24) {
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    animate_only(m, t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestRam;

    #[test]
    fn integrate_carries_fraction() {
        let mut m = TestRam::default();
        let t = 0x10_0500;
        m.write_u16(t + L::Y, 0x1C0);
        m.write_u16(t + L::VEL_Y, 0xFF80);
        m.write_u8(t + L::Y_FRAC, 0x80);
        integrate_y(&mut m, t);
        // 0x80 + 0x80 = 0x100: carries 1; integer part -1 → Y does not change.
        assert_eq!(m.read_u16(t + L::Y), 0x1C0);
        assert_eq!(m.read_u8(t + L::Y_FRAC), 0);
        integrate_y(&mut m, t);
        assert_eq!(m.read_u16(t + L::Y), 0x1BF);
        m.write_u16(t + L::Y, 0x140);
        integrate_y(&mut m, t);
        assert_eq!(m.read_u16(t + L::Y), 0x140);
    }
}

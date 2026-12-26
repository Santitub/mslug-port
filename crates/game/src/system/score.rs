//! Floating score marker: on picking up or destroying something the amount
//! appears over the object (adding the points to the player), its digits jump
//! and fall, stack up and, after a while, blink and disappear.
//!
//! Original: `Score_Popup_Value_09b51e` (with `Score_Popup_Run_09b5e4` and its
//! loop), `Score_Digit_09b66a`, `Score_Digit_Lift_09b75a` and its states,
//! `Jsr5B6ThenJmpScheduler_09b47c`, `Item_SelectAnimParity_09bb22`, `$05E45A`
//! and the points addition `$051A44` (`asm/props/items_score_crates_09a0bc.s`).

use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, BSR, RTS};
use super::{anim, hits, manual_icons, motion, platforms, rng, tasks};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{score as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Adds BCD points `points` to `t`'s player (`+$6E`; negative = nobody).
/// Original: `$051A44`.
pub fn award(m: &mut impl Memory, t: u32, points: u32) {
    m.spend(20);
    award_rest(m, t, points);
}

/// [`award`] from `$051A48` (without the entry `movem`).
fn award_rest(m: &mut impl Memory, t: u32, points: u32) {
    let player = m.read_u8(t + L::LAST_PLAYER);
    m.spend(12);
    if player & 0x80 != 0 {
        m.spend(BT + 20 + RTS);
        return;
    }
    m.spend(BN + if player != 0 { BT + 20 } else { BN + 20 + BRA } + 20 + 20 + 12 + 8 + 8 + 3 * BSR + 20 + RTS);
    m.write_u32(L::SCORE_POINTS, points);
    hits::add_score(m, L::SCORES[usize::from(player != 0)], L::SCORE_POINTS);
}

/// Adds to `t`'s player the points of the last attack's type (`+$58`), unless
/// `t` gives no points (bit 1 of `+$12`) or there is no player. Original:
/// `Player_StateDispatch_0519BE`.
pub fn award_by_attack(m: &mut impl Memory, t: u32) {
    m.spend(16);
    if m.read_u8(t + L::FLAGS12) & L::NO_POINTS != 0 {
        m.spend(BT + RTS);
        return;
    }
    let player = m.read_u8(t + L::LAST_PLAYER);
    m.spend(BN + 12);
    if player & 0x80 != 0 {
        m.spend(BT + RTS);
        return;
    }
    m.spend(hits::own_points_glue(player));
    let k = u32::from(m.read_u8(t + L::ATTACK_KIND) & 0x1F);
    hits::add_score(m, L::SCORES[usize::from(player != 0)], L::POINTS_BY_ATTACK + k * 4);
}

/// Like [`award`], but first takes as player the owner of the last attack that
/// hit it. If nobody has hit it (empty `+$50`) nothing is added: the original
/// routine exits without going through the addition. Original: `$051A28`.
pub fn award_attacker(m: &mut impl Memory, t: u32, points: u32) {
    let a = m.read_u32(t + L::ATTACKER);
    m.spend(20 + 16 + 6);
    if a == L::NO_ATTACKER {
        m.spend(BT + 20 + RTS);
        return;
    }
    m.spend(BN + 20 + BRA);
    let p = m.read_u8(a + L::PLAYER);
    m.write_u8(t + L::LAST_PLAYER, p);
    award_rest(m, t, points);
}

/// Marker with an amount: adds the points of its type (`+$98`, from the normal
/// or alternative table by `+$9C`), works out how many digits it has, is placed
/// to the right of the last one and slightly lower at random, and creates one
/// task per digit, from last to first. Original: `Score_Popup_Value_09b51e`.
pub fn popup_value(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64 + 112 + 196);
    let player = m.read_u8(t + L::PLAYER);
    m.write_u8(t + L::LAST_PLAYER, player);
    let kind = u32::from(m.read_u8(t + L::KIND) & 0xF);
    let alt = usize::from(m.read_u8(t + L::ALT) != 0);
    // The alternative table is chosen twice (value and number of digits).
    for _ in 0..2 {
        taken(m, alt != 0, 20);
    }
    let points = m.read_u32(L::VALUES[alt] + kind * 4);
    m.write_u32(t + L::PENDING, points);
    award(m, t, points);
    let n = m.read_u8(L::COUNTS[alt] + kind);
    m.write_u8(t + L::DIGITS_LEFT, n);
    m.write_u8(t + L::FALLING, n);
    let x = m.read_u16(t + L::X).wrapping_add(L::DIGIT_STEP * u16::from(n & 0xF));
    m.write_u16(t + L::X, x);
    let (r, _) = rng::next(m);
    let y = m.read_u16(t + L::Y).wrapping_add((r & L::Y_JITTER) + L::Y_BASE);
    m.write_u16(t + L::Y, y);
    m.write_u8(t + L::FACING, 0);
    loop {
        m.spend(218);
        let d = tasks::spawn(m, L::DIGIT, t);
        anim::copy_sprite_pos(m, t, d);
        m.write_u8(d + L::PLAYER, player);
        let x = m.read_u16(t + L::X).wrapping_sub(L::DIGIT_STEP);
        m.write_u16(t + L::X, x);
        let pending = m.read_u32(t + L::PENDING);
        m.write_u32(t + L::PENDING, pending >> 4);
        m.write_u16(d + L::DIGIT_VALUE, (pending & 0xF) as u16);
        let left = m.read_u8(t + L::DIGITS_LEFT);
        m.write_u16(d + L::DIGIT_DELAY, u16::from(left & 7) * 2);
        let left = left.wrapping_sub(1);
        m.write_u8(t + L::DIGITS_LEFT, left);
        if !branch(m, (left as i8) > 0) {
            break;
        }
    }
    popup_run(m, t)
}

/// Table marker: like [`popup_value`], but without adding points; the digits
/// come from the table of type `+$98` (the first one is how many there are).
/// Original: `Score_Popup_Table_09b48a`.
pub fn popup_table(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(294 + 10);
    let player = m.read_u8(t + L::PLAYER);
    m.write_u8(t + L::LAST_PLAYER, player);
    let kind = u32::from(m.read_u8(t + L::KIND) & L::TABLE_KIND_MASK);
    let table = m.read_u32(L::TABLE_DIGITS + kind * 4);
    let n = m.read_u8(table);
    m.write_u32(t + L::DIGIT_PTR, table + 1);
    m.write_u8(t + L::DIGITS_LEFT, n);
    m.write_u8(t + L::FALLING, n);
    let x = m.read_u16(t + L::X).wrapping_add(L::DIGIT_STEP * u16::from(n & 0xF));
    m.write_u16(t + L::X, x);
    m.write_u8(t + L::FACING, 0);
    let (r, _) = rng::next(m);
    let y = m.read_u16(t + L::Y).wrapping_add((r & L::Y_JITTER) + L::Y_BASE);
    m.write_u16(t + L::Y, y);
    loop {
        m.spend(200);
        let d = tasks::spawn(m, L::DIGIT, t);
        anim::copy_sprite_pos(m, t, d);
        m.write_u8(d + L::PLAYER, player);
        let x = m.read_u16(t + L::X).wrapping_sub(L::DIGIT_STEP);
        m.write_u16(t + L::X, x);
        let ptr = m.read_u32(t + L::DIGIT_PTR);
        m.write_u32(t + L::DIGIT_PTR, ptr + 1);
        let value = m.read_u8(ptr);
        m.write_u16(d + L::DIGIT_VALUE, u16::from(value));
        let left = m.read_u8(t + L::DIGITS_LEFT);
        m.write_u16(d + L::DIGIT_DELAY, u16::from(left & 7) * 2);
        let left = left.wrapping_sub(1);
        m.write_u8(t + L::DIGITS_LEFT, left);
        if !branch(m, (left as i8) > 0) {
            break;
        }
    }
    popup_run(m, t)
}

/// Creates over `t` a table marker of type `kind` for player `player`. Returns
/// the new task.
pub fn table_popup(m: &mut impl Memory, t: u32, player: u8, kind: u8) -> u32 {
    let o = tasks::spawn(m, L::TABLE_POPUP, t);
    anim::copy_sprite_pos(m, t, o);
    m.write_u8(o + L::PLAYER, player);
    m.write_u8(o + L::KIND, kind);
    o
}

/// Creates over `t` the points marker of type 3 (normal table) for player
/// `player`. Returns the new task.
fn kind3_popup(m: &mut impl Memory, t: u32, player: u8) -> u32 {
    popup_kind(m, t, player, L::KIND_POINTS)
}

fn popup_kind(m: &mut impl Memory, t: u32, player: u8, kind: u8) -> u32 {
    let o = tasks::spawn(m, L::VALUE_POPUP, t);
    anim::copy_sprite_pos(m, t, o);
    m.write_u8(o + L::PLAYER, player);
    m.write_u8(o + L::KIND, kind);
    m.write_u8(o + L::ALT, 0);
    o
}

/// Marker of type 4 (bonus) for the player in `t`'s `+$6E`. Original:
/// `Score_Popup_Kind4_09ba56`.
pub fn bonus_popup(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(108);
    let player = m.read_u8(t + L::BONUS_PLAYER);
    popup_kind(m, t, player, L::KIND_BONUS)
}

/// Points marker of type 3 for `t`'s player (`+$68`). Original:
/// `Score_Popup_Kind3_09ba34`.
pub fn points_popup(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(108);
    let player = m.read_u8(t + L::PLAYER);
    kind3_popup(m, t, player)
}

/// Index of the player whose entity is `e`, if it is one of the two.
fn player_of(m: &mut impl Memory, e: u32) -> Option<u8> {
    m.spend(16);
    if branch(m, e == L::PLAYERS[0]) {
        return Some(0);
    }
    m.spend(12);
    (e == L::PLAYERS[1]).then_some(1)
}

/// Ammo marker (table, type 2) over `t` for the player of entity `e` (nothing
/// if not a player). Original: `Score_Popup_ForPlayer_09b9ba`.
pub fn ammo_popup_for(m: &mut impl Memory, t: u32, e: u32) -> Option<u32> {
    let p = player_of(m, e);
    if p != Some(0) {
        branch(m, p.is_some());
    }
    m.spend(if p.is_some() { 114 } else { RTS });
    let p = p?;
    Some(table_popup(m, t, p, L::KIND_AMMO))
}

/// Points marker of type 3 over `t` for the player of entity `e` (nothing if
/// not a player). Original: `Entity_AllocByPlayerSlot_09B9F6`.
pub fn points_popup_for(m: &mut impl Memory, t: u32, e: u32) -> Option<u32> {
    let p = player_of(m, e);
    if p != Some(0) {
        branch(m, p.is_none());
    }
    m.spend(if p.is_some() { 110 } else { 0 } + RTS);
    let p = p?;
    Some(kind3_popup(m, t, p))
}

/// Waits for the digits to fall and then counts a while before they blink;
/// there is also a maximum life. Original: `Score_Popup_Run_09b5e4`.
fn popup_run(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(52);
    m.write_u16(t + L::TIMER, L::HOLD_FRAMES);
    m.write_u16(t + L::LIFETIME, L::LIFE_FRAMES);
    set_handler(m, t, L::RUN_LOOP);
    popup_loop(m)
}

/// Marker loop: with the digits in place (`+$21` = 0) counts and starts
/// blinking (`+$21` = $FF); at the end of the blinking, or of its life, or out
/// of view, goes with its digits. Original: `Score_Popup_Run_09b5e4+$12`.
pub fn popup_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let falling = m.read_u8(t + L::FALLING);
    let mut counts = branch(m, falling == L::BLINKING);
    if !counts {
        m.spend(12);
        counts = !branch(m, falling != 0);
    }
    if counts {
        m.spend(28);
        let n = m.read_u16(t + L::TIMER).wrapping_sub(1);
        m.write_u16(t + L::TIMER, n);
        if taken(m, (n as i16) <= 0, 12) {
            if branch(m, falling != 0) {
                m.spend(28);
                set_handler(m, t, L::FREE);
            } else {
                m.spend(34);
                m.write_u8(t + L::FALLING, L::BLINKING);
                m.write_u16(t + L::TIMER, L::BLINK_FRAMES);
            }
        }
    }
    m.spend(28);
    let n = m.read_u16(t + L::LIFETIME).wrapping_sub(1);
    m.write_u16(t + L::LIFETIME, n);
    let go = (n as i16) <= 0;
    when(m, t, go, L::FREE);
    m.spend(36);
    let go = super::items::out_of_view_seen(m, t, Some(L::MARGINS));
    when(m, t, go, L::FREE);
    m.spend(16);
    Flow::Return
}

/// Goes with all its children. Original: `Jsr5B6ThenJmpScheduler_09b47c`.
pub fn free(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

/// Is the marker (parent) gone? Original: `$05E45A`.
fn parent_gone(m: &mut impl Memory, t: u32) -> bool {
    super::boss_part::parent_gone(m, t)
}

/// Sprite of the frame: the even or odd one by the frame counter. Original:
/// `Item_SelectAnimParity_09bb22`.
fn parity(m: &mut impl Memory, t: u32) {
    m.spend(32 + 28);
    let odd = m.read_u8(L::FRAME_COUNTER) & 1 != 0;
    taken(m, odd, 12);
    let s = m.read_u16(t + if odd { L::SPRITE_ODD } else { L::SPRITE_EVEN });
    m.write_u16(t + L::SPRITE, s);
}

/// Step with collision (the original ignores the result). Original: `$027CEE`.
fn move_step(m: &mut impl Machine, t: u32) {
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
}

/// A digit: its graphics (by player), high priority, jumps upwards with
/// gravity, and the script of its value. Original: `Score_Digit_09b66a`.
pub fn digit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    let second = m.read_u8(t + L::PLAYER) != 0;
    let c = if branch(m, second) { 40 } else { 50 };
    m.spend(c + 178 + 28);
    let (a, b) = L::DIGIT_GFX[usize::from(second)];
    anim::alloc_entry(m, t, a);
    anim::alloc_entry(m, t, b);
    anim::set_attr(m, t, L::DIGIT_ATTR);
    let attr = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (attr & L::ATTR_KEEP) | L::DIGIT_PRIORITY);
    super::player_death::set_vx_facing(m, t, 0);
    m.write_u16(t + L::VEL_Y, L::DIGIT_VEL_Y);
    m.write_u16(t + L::ACC_Y, L::DIGIT_ACC_Y);
    m.write_u16(t + L::ACC_X, 0);
    let v = u32::from(m.read_u16(t + L::DIGIT_VALUE) & 0x1F);
    let script = m.read_u32(L::DIGIT_SCRIPTS + v * 4);
    if taken(m, script != T::NIL, 16) {
        anim::start(m, t, script);
    }
    set_handler(m, t, L::DIGIT_LOOP);
    digit_loop(m)
}

/// Digit loop: after its delay it jumps; on coming down to the marker's height
/// it stays on top (and takes one from the falling ones). Original:
/// `Score_Digit_09b66a+$98`.
pub fn digit_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    platforms::move_with_scene(m, t);
    let n = m.read_u16(t + L::DIGIT_DELAY).wrapping_sub(1);
    m.write_u16(t + L::DIGIT_DELAY, n);
    if taken(m, (n as i16) <= 0, 56) {
        move_step(m, t);
        let p = m.read_u32(t + L::PARENT);
        let py = m.read_u16(p + L::Y);
        let landed = (py as i16) > (m.read_u16(t + L::Y) as i16);
        if taken(m, landed, 60) {
            m.write_u16(t + L::Y, py.wrapping_add(L::LIFT_DY));
            let f = m.read_u8(p + L::FALLING);
            m.write_u8(p + L::FALLING, f.wrapping_sub(1));
            set_handler(m, t, L::LIFT);
        }
        m.spend(32);
        parity(m, t);
        anim::step(m, t);
    }
    m.spend(16);
    let go = parent_gone(m, t);
    when(m, t, go, L::FREE);
    m.spend(16);
    Flow::Return
}

/// On top of the marker: a small upward bounce. Original:
/// `Score_Digit_Lift_09b75a`.
pub fn lift(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::VEL_Y, L::LIFT_VEL);
    m.write_u16(t + L::DIGIT_DELAY, L::LIFT_FRAMES);
    set_handler(m, t, L::LIFT_LOOP);
    lift_loop(m)
}

/// Blinks along with the marker, or goes still if the bounce ends.
fn follow(m: &mut impl Memory, t: u32) {
    m.spend(32);
    let p = m.read_u32(t + L::PARENT);
    let go = m.read_u8(p + L::FALLING) == L::BLINKING;
    when(m, t, go, L::BLINK);
    m.spend(16 + 16);
    let go = parent_gone(m, t);
    when(m, t, go, L::FREE);
}

/// Original: `Score_Digit_Lift_09b75a+$18`.
pub fn lift_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    move_step(m, t);
    parity(m, t);
    anim::step(m, t);
    let n = m.read_u16(t + L::DIGIT_DELAY).wrapping_sub(1);
    m.write_u16(t + L::DIGIT_DELAY, n);
    let go = (n as i16) <= 0;
    when(m, t, go, L::HOLD);
    follow(m, t);
    Flow::Return
}

/// Still on top of the marker. Original: `$09B7BC` (and its loop `$09B7C2`).
pub fn hold(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::HOLD_LOOP);
    hold_loop(m)
}

pub fn hold_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    parity(m, t);
    anim::step(m, t);
    follow(m, t);
    Flow::Return
}

/// Blinks: only animated on odd frames. Original: `$09B7F8` (and its loop
/// `$09B7FE`).
pub fn blink(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, L::BLINK_LOOP);
    blink_loop(m)
}

pub fn blink_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36);
    platforms::move_with_scene(m, t);
    let odd = m.read_u8(L::FRAME_COUNTER) & 1 != 0;
    if taken(m, odd, 32) {
        parity(m, t);
        anim::step(m, t);
    }
    m.spend(16);
    let go = parent_gone(m, t);
    when(m, t, go, L::FREE);
    m.spend(16);
    Flow::Return
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestRam;

    const T0: u32 = 0x10_2000;
    const A0: u32 = 0x10_2100;

    fn score_of(m: &mut TestRam, p: usize) -> [u8; 8] {
        let mut d = [0; 8];
        for (i, v) in d.iter_mut().enumerate() {
            *v = m.read_u8(L::SCORES[p] + i as u32);
        }
        d
    }

    #[test]
    fn award_attacker_credits_attacker_owner() {
        let mut m = TestRam::default();
        m.write_u8(T0 + L::LAST_PLAYER, 0);
        m.write_u32(T0 + L::ATTACKER, A0);
        m.write_u8(A0 + L::PLAYER, 1);
        award_attacker(&mut m, T0, 0x0000_1000);
        assert_eq!(m.read_u8(T0 + L::LAST_PLAYER), 1);
        assert_eq!(score_of(&mut m, 1), [0, 0, 0, 0, 1, 0, 0, 0]);
        assert_eq!(score_of(&mut m, 0), [0; 8]);
    }

    #[test]
    fn award_attacker_without_attacker_awards_nothing() {
        let mut m = TestRam::default();
        m.write_u8(T0 + L::LAST_PLAYER, 0);
        m.write_u32(T0 + L::ATTACKER, L::NO_ATTACKER);
        award_attacker(&mut m, T0, 0x0000_1000);
        assert_eq!(score_of(&mut m, 0), [0; 8]);
        assert_eq!(score_of(&mut m, 1), [0; 8]);
    }

    #[test]
    fn award_skips_nobody() {
        let mut m = TestRam::default();
        m.write_u8(T0 + L::LAST_PLAYER, 0x80);
        award(&mut m, T0, 0x0000_0100);
        assert_eq!(score_of(&mut m, 0), [0; 8]);
    }
}

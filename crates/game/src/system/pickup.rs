//! Item pickup by the players: which player touches an item's box and the
//! points for food (with the pickup streak).
//!
//! Original: `$03EE48` (player touching), `$03EF5C` (box against box),
//! `$05E086` / `$05E260` (player inside a relative box), `$09A836` / `$09A84E`
//! (item boxes), `Item_Food_Pickup_09b920`.

use super::{anim, sound, tasks};
use crate::layout::{pickup as L, task as T};
use crate::cycles::{branch, RTS};
use crate::mem::{Flow, Machine, Memory};

/// Does entity `e` touch `t`'s box `bbox` = {dx, width, dy, height} (words)?
/// Entities with bits 0 or 3 of `FLAGS2` do not touch. Original: `$03EF5C`.
pub fn touches(m: &mut impl Memory, t: u32, e: u32, bbox: u32) -> bool {
    let flags = m.read_u8(e + T::FLAGS2) & L::UNTOUCHABLE;
    for bit in [1 << 3, 1 << 0] {
        m.spend(16);
        if branch(m, flags & bit != 0) {
            m.spend(20 + RTS);
            return false;
        }
    }
    let dx = m.read_u16(e + L::X).wrapping_sub(m.read_u16(t + L::X)).wrapping_add(m.read_u16(bbox));
    let width = m.read_u16(bbox + 2);
    m.spend(44);
    if branch(m, dx >= width) {
        m.spend(RTS);
        return false;
    }
    let dy = m.read_u16(e + L::Y).wrapping_sub(m.read_u16(t + L::Y)).wrapping_add(m.read_u16(bbox + 4));
    m.spend(48 + RTS);
    dy < m.read_u16(bbox + 6)
}

/// Is player `p` inside box `bbox` = {min x, max x, min y, max y} (signed
/// words) relative to `t`, mirrored by `t`'s flips (`+$3A` bits 0 and 1)?
/// Original: `$05E260` (C = outside).
pub fn in_box(m: &mut impl Memory, t: u32, p: u32, bbox: u32) -> bool {
    use crate::cycles::BRA;
    let flip = m.read_u8(t + L::FLIP);
    // Both endings set or clear the carry.
    const END: u32 = 20 + RTS;
    // Cost of the first comparison: `(a1)` in X, `4(a1)` in Y.
    for (f, mirror, at, first) in [(L::X, L::FLIP_X, bbox, 8), (L::Y, L::FLIP_Y, bbox + 4, 12)] {
        let d = m.read_u16(p + f).wrapping_sub(m.read_u16(t + f));
        m.spend(12 + 12 + 16);
        let mirrored = branch(m, flip & mirror != 0);
        let d = if mirrored { d.wrapping_neg() } else { d } as i16;
        m.spend(if mirrored { 4 } else { 0 } + first);
        let below = d < m.read_u16(at) as i16;
        if branch(m, below) {
            m.spend(END);
            return false;
        }
        m.spend(12);
        let above = d > m.read_u16(at + 2) as i16;
        if branch(m, above) {
            m.spend(END);
            return false;
        }
        if !mirrored {
            m.spend(BRA);
        }
    }
    m.spend(END);
    true
}

/// Active player inside `t`'s box `bbox` (see [`in_box`]); if both are, the
/// nearest in X (1 on a tie). Original: `$05E086` (C = none; the entity in
/// `a0`).
pub fn player_in_box(m: &mut impl Memory, t: u32, bbox: u32) -> Option<u32> {
    use crate::cycles::{BRA, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT};
    m.spend(30);
    let mut k = super::go_arrow::players_mask(m);
    if k == 0 {
        m.spend(BT + 22);
        return nearest_of(m, t, 0);
    }
    m.spend(BN + 60 - 8);
    for (p, e) in crate::layout::PLAYER_ENTITY.into_iter().enumerate() {
        m.spend(8);
        if !branch(m, k & (1 << p) == 0) {
            m.spend(20);
            let inside = in_box(m, t, e, bbox);
            if !branch(m, inside) {
                m.spend(8);
                k ^= 1 << p;
            }
        }
    }
    m.spend(BRA);
    nearest_of(m, t, k)
}

/// Of the players in mask `k`, the nearest in X (1 on a tie). Original:
/// `$05E0D8`.
fn nearest_of(m: &mut impl Memory, t: u32, k: u16) -> Option<u32> {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT};
    let [p1, p2] = crate::layout::PLAYER_ENTITY;
    // Endings with player 1, 2 (one more `movea`) or none.
    const END: u32 = 20 + RTS;
    m.spend(4);
    match k {
        0 => {
            m.spend(BT + 20 + END);
            None
        }
        1 => {
            m.spend(BN + 48 + BT + END);
            Some(p1)
        }
        2 => {
            m.spend(BN + 48 + BN + 8 + BT + 4 + END);
            Some(p2)
        }
        _ => {
            let x = m.read_u16(t + L::X);
            let d1 = m.read_u16(p1 + L::X).wrapping_sub(x) as i16;
            let d2 = m.read_u16(p2 + L::X).wrapping_sub(x) as i16;
            let abs = |d: i16| if d >= 0 { BT } else { BN + 4 };
            m.spend(BN + 48 + BN + 8 + BN + 40 + abs(d1) + 4 + abs(d2) + 4);
            let second = d2.wrapping_abs() < d1.wrapping_abs();
            m.spend(if second { BT + 4 } else { BN } + END);
            Some(if second { p2 } else { p1 })
        }
    }
}

/// Is `p` on the side of `t` given by its X flip? Without flip, if `t` is not
/// to the left of `p`; with flip, if it is not to its right. Original:
/// `Target_IsAhead_05e618` (C = no).
pub fn player_ahead(m: &mut impl Memory, t: u32, p: u32) -> bool {
    let d = m.read_u16(t + L::X).wrapping_sub(m.read_u16(p + L::X)) as i16;
    if m.read_u8(t + L::FLIP) & L::FLIP_X == 0 { d >= 0 } else { d <= 0 }
}

/// Does any active player meet [`player_ahead`]? Tries 1 and then 2. Original:
/// `ProbeTwoAttemptsCcr_05E5A8` (C = none).
pub fn any_player_ahead(m: &mut impl Memory, t: u32) -> bool {
    (0..2).any(|p| super::tasks::player_task_if_alive(m, p).is_some_and(|e| player_ahead(m, t, e)))
}

/// [`player_ahead`] as an entry point of its own, counting the original's
/// cycles. Original: `Target_IsAhead_05e618`.
pub fn player_ahead_timed(m: &mut impl Memory, t: u32, p: u32) -> bool {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, RTS};
    let ahead = player_ahead(m, t, p);
    let flipped = m.read_u8(t + L::FLIP) & L::FLIP_X != 0;
    // `move.w`, `sub.w`, `btst`, branch by flip, `cmpi.w`, branch by side and
    // `andi`/`ori` of CCR + `rts`.
    m.spend(12 + 12 + 16 + if flipped { BT } else { BN } + 8 + if ahead { BN } else { BT } + 20 + RTS);
    ahead
}

/// [`any_player_ahead`] as an entry point of its own, counting the original's
/// cycles (`ProbeTwoAttemptsCcr_05E5A8` with `Player_GetEntity_05e3a2` and
/// `Target_IsAhead_05e618`). Only for the bridge: those using it as a helper do
/// not count its time.
pub fn any_player_ahead_timed(m: &mut impl Memory, t: u32) -> bool {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JSR, RTS};
    use crate::layout::{pads, routine, task as T};
    // `andi.b #$EE,ccr` / `ori.b #$11,ccr`.
    const CCR_OP: u32 = 20;
    // `clr.w d0`; then `move.w #1,d0` on the second try.
    m.spend(4);
    for p in 0..2u32 {
        if p == 1 {
            m.spend(4);
        }
        // `Player_GetEntity_05e3a2`: index, table, task and alive.
        m.spend(JSR + 8 + 16 + 10 + 18 + 16);
        let e = m.read_u32(routine::PLAYER_TASKS + p * 4);
        let mut alive = m.read_u8(e + pads::PLAYER_TASK_ALIVE) & 0x80 != 0;
        if alive {
            m.spend(BN);
            let h = m.read_u32(e + T::HANDLER);
            for &inactive in &pads::INACTIVE_HANDLERS {
                m.spend(16);
                if h == inactive {
                    m.spend(BT);
                    alive = false;
                    break;
                }
                m.spend(BN);
            }
        } else {
            m.spend(BT);
        }
        // Alive: `ori #$11` (C); otherwise, `movea.l #-1,a0` + `andi #$EE`.
        m.spend(if alive { CCR_OP + RTS } else { 4 + CCR_OP + RTS });
        if !alive {
            m.spend(BT);
            continue;
        }
        m.spend(BN + JSR);
        let ahead = player_ahead_timed(m, t, e);
        if ahead {
            m.spend(BN + CCR_OP + RTS);
            return true;
        }
        m.spend(BT);
    }
    m.spend(CCR_OP + RTS);
    false
}

/// Active player nearest to `t` in X (1 on a tie); `None` if there is none.
/// Original: `$05E0D4` (C = none; the entity in `a0`).
pub fn nearest_player_x(m: &mut impl Memory, t: u32) -> Option<u32> {
    m.spend(16);
    let k = super::go_arrow::players_mask(m);
    nearest_of(m, t, k)
}

/// Angle (0–255) to the nearest player in X, and the player; `None` if there is
/// none. Original: `Target_AngleToPlayer_05e136` (C = none).
pub fn angle_to_nearest(m: &mut impl Memory, t: u32) -> Option<(u8, u32)> {
    m.spend(16);
    let near = nearest_player_x(m, t);
    let cost = if crate::cycles::branch(m, near.is_none()) { 36 } else { 140 };
    m.spend(cost);
    let p = near?;
    let dx = m.read_u16(p + L::X).wrapping_sub(m.read_u16(t + L::X));
    let dy = m.read_u16(p + L::Y).wrapping_sub(m.read_u16(t + L::Y));
    Some((super::banner::atan2(m, dx, dy), p))
}

/// Player (index and entity) touching `t`'s box `bbox`; if both touch it, the
/// rightmost one (2 on a tie). Only while pickup is allowed (`ENABLED`).
/// Original: `$03EE48`.
pub fn toucher(m: &mut impl Memory, t: u32, bbox: u32) -> Option<(u8, u32)> {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BSR, JSR, RTS};
    let mut c = 16;
    if m.read_u8(L::ENABLED) == 0 {
        m.spend(c + BN + 20 + RTS);
        return None;
    }
    c += BT + 14 + 4 + JSR;
    let mut prev: Option<u32> = None;
    if let Some(e) = tasks::player_task_if_alive(m, 0) {
        let hit = touches(m, t, e, bbox);
        c += BN + BSR + if hit { BN + 12 } else { BT };
        if hit {
            prev = Some(e);
        }
    } else {
        c += BT;
    }
    c += 4 + JSR;
    let mut found = prev;
    if let Some(e) = tasks::player_task_if_alive(m, 1) {
        let hit = touches(m, t, e, bbox);
        c += BN + BSR;
        if hit {
            c += BN + 12;
            found = Some(match prev {
                None => {
                    c += BT + 12;
                    e
                }
                Some(p) => {
                    let keep = m.read_u16(e + L::X) < m.read_u16(p + L::X);
                    c += BN + 4 + 12 + 12 + if keep { BN + 4 + 12 } else { BT + 12 };
                    if keep { p } else { e }
                }
            });
        } else {
            c += BT;
        }
    } else {
        c += BT;
    }
    c += 4 + 4 + 12 + match found {
        Some(e) => BT + 8 + if e == L::PLAYER_ONE { BT } else { BN + 4 + 4 } + 20 + RTS,
        None => BN + 20 + RTS,
    };
    m.spend(c);
    found.map(|e| (u8::from(e != L::PLAYER_ONE), e))
}

/// Player touching item `t` with box `bbox`, unless the item cannot be picked
/// up yet (`+$45`). Original: `$09A836` / `$09A84E`.
pub fn item_toucher(m: &mut impl Memory, t: u32, bbox: u32) -> Option<(u8, u32)> {
    let held = m.read_u8(t + L::NO_PICKUP) != 0;
    // The second box enters by jumping to the first.
    m.spend(if bbox == L::FOOD_BOX { 26 } else { 16 } + 12);
    if !branch(m, !held) {
        m.spend(20 + RTS);
        return None;
    }
    m.spend(crate::cycles::JMP_ABS);
    toucher(m, t, bbox)
}

/// If a player touches food `t`: sounds, the points marker appears and the
/// streak is recorded. Returns whether it was picked up. Original:
/// `Item_Food_Pickup_09b920`.
pub fn food(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16);
    let got = item_toucher(m, t, L::FOOD_BOX);
    if branch(m, got.is_none()) {
        m.spend(36);
        return false;
    }
    let Some((p, _)) = got else { return false };
    m.spend(140);
    m.write_u8(t + L::PLAYER, p);
    sound::play(m, L::FOOD_SOUND);
    let popup = tasks::spawn(m, L::SCORE_POPUP, t);
    anim::copy_sprite_pos(m, t, popup);
    m.write_u8(popup + L::PLAYER, p);
    let kind = m.read_u8(t + L::KIND);
    m.write_u8(popup + L::KIND, kind);
    let plain = branch(m, kind == 0);
    let mut value = m.read_u8(t + L::VALUE) as i8;
    let mut capped = plain;
    match kind {
        0 => {}
        L::KIND_BIG => {
            m.spend(8 + 46);
            branch(m, false);
            value = L::BIG_VALUE;
            m.write_u8(L::STREAK, L::MAX_VALUE as u8);
            m.write_u8(L::STREAK_TIMER, L::STREAK_FRAMES);
        }
        _ => {
            // Streak: each pickup in a row is worth one more.
            m.spend(8 + 20 + 40);
            branch(m, true);
            let streak = m.read_u8(L::STREAK) as i8;
            crate::cycles::taken(m, streak > value, 4);
            value = value.max(streak);
            m.write_u8(L::STREAK, (value as u8).wrapping_add(1));
            m.write_u8(L::STREAK_TIMER, L::STREAK_FRAMES);
            capped = true;
        }
    }
    if capped {
        m.spend(8);
        crate::cycles::taken(m, value > L::MAX_VALUE, 4);
        value = value.min(L::MAX_VALUE);
    }
    m.spend(48);
    m.write_u8(popup + L::VALUE, value as u8);
    true
}

/// Pickup streak task (template 316): clears it and maintains it. Original:
/// `Item_Tmpl316_ComboTimer_09b82c`.
pub fn streak_start(m: &mut impl Machine) -> Flow {
    m.spend(60);
    m.write_u8(L::STREAK_TIMER, 0);
    m.write_u8(L::STREAK, 0);
    let t = m.task_register();
    m.write_u32(t + T::HANDLER, L::STREAK_RUN);
    streak_run(m)
}

/// Every frame: countdown of the streak (back to 0 when it ends) and cap of the
/// value. Original: `$09B83E`.
pub fn streak_run(m: &mut impl Machine) -> Flow {
    use crate::cycles::{branch, RTS};
    let n = m.read_u8(L::STREAK_TIMER).wrapping_sub(1);
    m.write_u8(L::STREAK_TIMER, n);
    m.spend(16 + 20);
    if !branch(m, n as i8 > 0) {
        m.write_u8(L::STREAK_TIMER, 0);
        m.write_u8(L::STREAK, 0);
        m.spend(16 + 16);
    }
    let over = m.read_u8(L::STREAK) as i8 > L::MAX_VALUE;
    m.spend(20);
    if !branch(m, !over) {
        m.write_u8(L::STREAK, L::MAX_VALUE as u8);
        m.spend(16);
    }
    m.spend(RTS);
    Flow::Return
}

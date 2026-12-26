//! Hits between entities: each attacking entity has a list of attack boxes
//! (`+$4C`, records of `$50` bytes ended by `$FF`). Each box says who it is for
//! (players, Slug, enemies of either layer) and is tested against the victims'
//! hit boxes (`+$48`): on a touch, the victim takes the damage, who hit it and
//! with what is stored, and the attacker knows it has hit.
//!
//! Also the score for damage (enemies give points to the player who hits them)
//! and the boxes' "on screen" test.
//!
//! Original: `Hitbox_RunAttackList_0283d8` (`$0283D8`…`$02856A`),
//! `Hitbox_TestVictim_028576`, `Hitbox_TestShape_028594`,
//! `Hitbox_SubtractHP_0286ec`, `Hitbox_OverlapRect_02876e`,
//! `Hitbox_OverlapPoint_028886`, `Hitbox_OnScreen_028930` and `$051914`
//! (`asm/entity/collmap_hitbox_script_ops_027400.s`,
//! `asm/player/dispatch_cluster_051914.s`).

use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, BSR, JSR, RTS};
use crate::layout::{hits as L, task as T, PLAYER_ENTITY};
use crate::mem::Memory;

/// Exit of the tests with the result in the flags (`andi`/`ori #..,ccr` +
/// `rts`).
const CCR_RTS: u32 = 20 + RTS;
/// "Miss" exit of `Hitbox_TestShape_028594` (`$028686`).
const MISS: u32 = 4 + CCR_RTS;

/// Result of the attack list, as the original leaves it in `d7`: who it hit in
/// a player's lists (-1 = nothing or not applicable, 0 = player 1 hit the Slug,
/// 1 = player 2).
pub type Outcome = i8;

/// Attack list and, on a hit ("spent" bit of `FLAGS3`), the hit sound.
/// Original: `Attack_ApplyThenSound10FA_05e8da`.
pub fn run_attack_list_sound(m: &mut impl Memory, t: u32, d1_in: u8) -> (Outcome, u32, u8) {
    m.spend(32 + 16);
    let r = run_attack_list_d1(m, t, d1_in);
    let spent = m.read_u8(t + L::FLAGS3) & L::SPENT != 0;
    if !crate::cycles::branch(m, !spent) {
        m.spend(20);
        super::sound::play(m, L::HIT_SOUND);
    }
    r
}

/// Runs `t`'s list of attack boxes. Original: `Hitbox_RunAttackList_0283d8`.
/// Returns the result and the final address of the cursor (what is left in
/// `a0`).
pub fn run_attack_list(m: &mut impl Memory, t: u32) -> (Outcome, u32) {
    let (o, a, _) = run_attack_list_d1(m, t, 0xFF);
    (o, a)
}

/// Like [`run_attack_list`], also returning the low byte of `d1` the original
/// leaves (the hardness of the box hit after a damaging hit, `$FF` on the other
/// exits; `d1_in` if it tests nothing).
pub fn run_attack_list_d1(m: &mut impl Memory, t: u32, d1_in: u8) -> (Outcome, u32, u8) {
    let (o, a, d1, _) = run_attack_list_a1(m, t, d1_in, L::NONE);
    (o, a, d1)
}

/// Like [`run_attack_list_d1`], also returning the last victim tested (what the
/// original leaves in `a1`; `a1_in` if it tests none). After hitting an enemy
/// layer it is the victim hit: the rocket's seekers use it to aim.
pub fn run_attack_list_a1(m: &mut impl Memory, t: u32, d1_in: u8, a1_in: u32) -> (Outcome, u32, u8, u32) {
    let list = m.read_u32(t + L::ATTACKS);
    let mut out: Outcome = -1;
    let mut d1 = d1_in;
    let mut a1 = a1_in;
    m.spend(4 + 16 + 20);
    if list == L::NONE {
        m.spend(BN + RTS);
        return (out, list, d1, a1);
    }
    m.spend(BT);
    let mut a = list;
    loop {
        let kind = m.read_u8(a);
        m.spend(8 + 8);
        if kind == L::END {
            m.spend(BN + 8 + RTS);
            return (out, a.wrapping_sub(L::ATTACK_LEN), d1, a1);
        }
        // Type in range, jump through the table and, on return, the next one.
        m.spend(BT + 8 + BT + 4 + 10 + 16 + 18 + JSR + 8 + BRA);
        out = match kind {
            0 => {
                for v in [PLAYER_ENTITY[0], PLAYER_ENTITY[1], L::SLUG] {
                    m.spend(20 + JSR);
                    d1 = victim(m, t, a, v).1;
                }
                a1 = L::SLUG;
                m.spend(4 + RTS);
                -1
            }
            1 | 2 => {
                m.spend(20 + JSR);
                victim(m, t, a, PLAYER_ENTITY[usize::from(kind - 1)]);
                // Has it already hit that player ("spent" bit of `FLAGS3`)?
                let hit_player = m.read_u8(t + L::FLAGS3) & L::SPENT != 0;
                m.spend(16 + if hit_player { BT } else { BN } + 20 + JSR);
                d1 = victim(m, t, a, L::SLUG).1;
                a1 = L::SLUG;
                m.spend(4 + if hit_player { 0 } else { BRA } + RTS);
                if hit_player { (kind - 1) as i8 } else { -1 }
            }
            3 | 4 => {
                let root = L::ENEMY_ROOTS[usize::from(kind - 3)];
                (d1, a1) = test_layer(m, t, a, root, d1, a1);
                -1
            }
            // A type above 4 is a data error (`trap #15`).
            _ => -1,
        };
        a += L::ATTACK_LEN;
    }
}

/// Tests box `a` against all the child tasks of `root` (the enemies of a layer)
/// while not spent (bit 1 of `FLAGS2`). Returns the original's `d1` and `a1`
/// (last task visited).
fn test_layer(m: &mut impl Memory, t: u32, a: u32, root: u32, d1: u8, a1: u32) -> (u8, u32) {
    // Exit: `moveq #-1,d7` + `rts`.
    const OUT: u32 = 4 + RTS;
    let mut d1 = screen_d1(m, a).unwrap_or(d1);
    m.spend(4 + JSR);
    if !on_screen(m, t, a, None) {
        m.spend(BT + OUT);
        return (d1, a1);
    }
    m.spend(BN + 16);
    if spent(m, t) {
        m.spend(BT + OUT);
        return (d1, a1);
    }
    m.spend(BN + 20);
    let prio = m.read_u8(root + T::PRIORITY);
    let mut cur = root;
    let mut v = m.read_u32(root + T::NEXT);
    loop {
        m.spend(16 + 16 + 12);
        if prio >= m.read_u8(v + T::PRIORITY) {
            m.spend(BT + OUT);
            break;
        }
        cur = v;
        let boxes = m.read_u32(v + L::HITBOX);
        m.spend(BN + 4 + 16 + 6);
        if boxes == L::NONE {
            m.spend(BT);
        } else if v == t {
            m.spend(BN + 6 + BT);
        } else {
            m.spend(BN + 6 + BN + JSR);
            d1 = shape(m, t, a, v, boxes).1;
            m.spend(16);
            if spent(m, t) {
                m.spend(BT + OUT);
                return (d1, v);
            }
            m.spend(BN + BRA);
        }
        v = m.read_u32(v + T::NEXT);
    }
    (d1, cur)
}

/// `d1` left by [`on_screen`] with the default margins (nothing if the box is
/// always valid).
fn screen_d1(m: &mut impl Memory, a: u32) -> Option<u8> {
    if m.read_u8(a + L::ALWAYS) != 0 {
        return None;
    }
    Some(L::SCREEN.1.wrapping_add(m.read_u16(L::DEFAULT_MARGINS + 2)) as u8)
}

fn spent(m: &mut impl Memory, t: u32) -> bool {
    m.read_u8(t + L::FLAGS2) & L::SPENT != 0
}

/// Tests `t`'s attack box `a` against victim `v`. Original:
/// `Hitbox_TestVictim_028576`. Returns whether it hit.
pub fn test_victim(m: &mut impl Memory, t: u32, a: u32, v: u32) -> bool {
    victim(m, t, a, v).0
}

/// [`test_victim`] with the original's `d1`.
fn victim(m: &mut impl Memory, t: u32, a: u32, v: u32) -> (bool, u8) {
    m.spend(6);
    if v == t {
        m.spend(BT + MISS);
        return (false, 0xFF);
    }
    let boxes = m.read_u32(v + L::HITBOX);
    m.spend(BN + 16 + 6);
    if boxes == L::NONE {
        m.spend(BT + MISS);
        return (false, 0xFF);
    }
    m.spend(BN + 16);
    if spent(m, t) {
        m.spend(BT + MISS);
        return (false, 0xFF);
    }
    m.spend(BN);
    if crate::tweaks::shielded(v) {
        return (false, 0xFF);
    }
    shape(m, t, a, v, boxes)
}

/// Goes through victim `v`'s hit boxes `boxes` (see `layout::hits::BOX_LEN`)
/// testing attack box `a` with each one. Original: `Hitbox_TestShape_028594`.
pub fn test_shape(m: &mut impl Memory, t: u32, a: u32, v: u32, boxes: u32) -> bool {
    shape(m, t, a, v, boxes).0
}

/// [`test_shape`] with the original's `d1`.
fn shape(m: &mut impl Memory, t: u32, a: u32, v: u32, mut boxes: u32) -> (bool, u8) {
    loop {
        m.spend(16);
        if m.read_u32(boxes) == L::NONE {
            m.spend(BT + MISS);
            return (false, 0xFF);
        }
        m.spend(BN + 16);
        if m.read_u8(v + L::FLAGS2) & L::HIT != 0 {
            m.spend(BT + MISS);
            return (false, 0xFF);
        }
        let immune = match m.read_u32(boxes + L::IMMUNITY) {
            L::NONE => {
                m.spend(BN + 16 + 20 + 20 + BT);
                L::DEFAULT_IMMUNITY
            }
            p => {
                m.spend(BN + 16 + 20 + 20 + BN + 16);
                p
            }
        };
        let rect = boxes + L::BOX_HEADER;
        let class = m.read_u8(a + L::CLASS);
        m.spend(8 + 12 + 8 + 14 + 8);
        if m.read_u8(immune + u32::from(class)) != 1 {
            let shape = m.read_u8(a + L::SHAPE);
            m.spend(BN + 12 + 8 + BT + 8 + 18 + 8 + JSR);
            let hit = match shape {
                0 => overlap_point(m, t, a + L::BOX_HEADER, v, rect),
                4 => overlap_rect(m, t, a + L::BOX_HEADER, v, rect),
                // Any other shape is a data error (`trap #15`).
                _ => false,
            };
            if hit {
                m.spend(BT);
                return apply_hit(m, t, a, v, boxes);
            }
            m.spend(BN + 8);
        } else {
            m.spend(BT);
        }
        m.spend(8 + BRA);
        boxes += L::BOX_LEN;
    }
}

/// `t`'s attack box `a` has hit `v`. Original: the stretch `$028618`…`$0286E8`
/// of `Hitbox_TestShape_028594`.
fn apply_hit(m: &mut impl Memory, t: u32, a: u32, v: u32, boxes: u32) -> (bool, u8) {
    // Spent without damage (`$0286D4` and exit through `$028686`).
    const SPENT_MISS: u32 = 16 + 16 + 8 + MISS;
    m.spend(8 + 8 + 12);
    if m.read_u8(v + L::INVULNERABLE) != 0 {
        m.spend(BT + SPENT_MISS);
        set_bits(m, t + L::FLAGS2, L::SPENT);
        set_bits(m, t + L::FLAGS3, L::SPENT);
        return (false, 0xFF);
    }
    let class = m.read_u8(a + L::CLASS);
    m.write_u8(v + L::ATTACK_CLASS, class);
    m.write_u32(v + L::ATTACKER, t);
    let power = m.read_u8(a + L::POWER);
    m.spend(BN + 12 + 12 + 16 + 12 + 8);
    if power == 0 {
        m.spend(BT + SPENT_MISS);
        set_bits(m, t + L::FLAGS2, L::SPENT);
        set_bits(m, t + L::FLAGS3, L::SPENT);
        return (false, 0xFF);
    }
    // Class 0, or class `$0B` against someone who dodges it (bit 0 of `+$6B`):
    // hits without damage.
    let dodging = m.read_u8(v + L::DODGE) & 1 != 0;
    let dodges = dodging && class == L::DODGED_CLASS;
    m.spend(BN + 12 + 8 + BT + 8);
    if class == 0 {
        m.spend(BT);
    } else {
        m.spend(BN + 16 + if !dodging { BT } else { BN + 8 + if dodges { BT } else { BN } });
    }
    let mut d1 = 0xFF;
    if class != 0 && !dodges {
        m.spend(16 + 16 + BRA + 12 + JSR);
        set_bits(m, v + L::FLAGS2, L::HIT);
        set_bits(m, v + L::FLAGS3, L::HIT_FLASH);
        let damage = m.read_u16(a + L::DAMAGE);
        subtract_hp(m, t, v, damage);
        d1 = m.read_u8(boxes + L::TOUGHNESS);
        m.spend(12 + 12 + 4);
        if power as i8 > d1 as i8 {
            m.spend(BT + 16 + 16 + 8 + CCR_RTS);
            set_bits(m, t + L::FLAGS2, L::BLOCKED);
            set_bits(m, t + L::FLAGS3, L::BLOCKED);
            return (false, d1);
        }
        m.spend(BN);
    } else {
        // `$0286E4`: `move.b #-1,d1` + `jmp`.
        m.spend(4 + 8);
    }
    m.spend(4 * 16 + CCR_RTS);
    set_bits(m, t + L::FLAGS2, L::BLOCKED | L::SPENT);
    set_bits(m, t + L::FLAGS3, L::BLOCKED | L::SPENT);
    (true, d1)
}

fn set_bits(m: &mut impl Memory, a: u32, bits: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v | bits);
}

/// Subtracts `damage` from `v`'s health (at 0, it dies) and gives the points to
/// `t`'s player. Original: `Hitbox_SubtractHP_0286ec`.
pub fn subtract_hp(m: &mut impl Memory, t: u32, v: u32, damage: u16) {
    let old = m.read_u16(v + L::HP);
    let hp = old.wrapping_sub(damage);
    // `bgt` after the subtraction: signed comparison of the original values.
    let hp = if i32::from(old as i16) - i32::from(damage as i16) <= 0 {
        m.spend(12 + 4 + BN + 16 + 4);
        set_bits(m, v + L::FLAGS2, L::DEAD);
        0
    } else {
        m.spend(12 + 4 + BT);
        hp
    };
    m.write_u16(v + L::HP, hp);
    m.spend(12 + JSR + RTS);
    award_damage_points(m, t, v);
}

/// Points for hitting an enemy (not the players or the Slug): by attack class,
/// to the player who owns the attack (`t`'s `+$68`), if the enemy gives points
/// (bit 1 of `FLAGS`). Original: `$051914`.
pub fn award_damage_points(m: &mut impl Memory, t: u32, v: u32) {
    for (i, p) in [PLAYER_ENTITY[0], PLAYER_ENTITY[1], L::SLUG].into_iter().enumerate() {
        if v == p {
            m.spend(6 + BT + RTS);
            return;
        }
        m.spend(6 + BN);
        let _ = i;
    }
    let class = m.read_u8(v + L::ATTACK_CLASS);
    m.spend(12);
    if class == 0 {
        m.spend(BT + RTS);
        return;
    }
    let player = m.read_u8(t + L::OWNER_PLAYER);
    m.spend(BN + 12);
    if player & 0x80 != 0 {
        m.spend(BT + RTS);
        return;
    }
    m.write_u8(v + L::LAST_PLAYER, player);
    m.spend(BN + 12 + 16);
    if m.read_u8(v + T::FLAGS) & L::GIVES_POINTS == 0 {
        m.spend(BT + RTS);
        return;
    }
    let score = L::SCORES[usize::from(player != 0)];
    let points = L::DAMAGE_POINTS + u32::from(class & 0x1F) * 4;
    m.spend(BN + 20 + 4 + if player != 0 { BT + 20 } else { BN + 20 + BRA });
    m.spend(20 + 10 + 8 + 16 + 8 + 4 + 4 + 4 + 8 + 8 + 3 * BSR + 20 + RTS);
    add_score(m, score, points);
}

/// Points for breaking an object by the class of the attack that hit it, for
/// the last player who hit it (`+$6E`), unless the object gives no points
/// (`+$12` bit 1). Original: `$0519BE`.
pub fn award_own_points(m: &mut impl Memory, t: u32) {
    m.spend(16);
    if m.read_u8(t + T::FLAGS) & L::NO_OWN_POINTS != 0 {
        m.spend(BT + RTS);
        return;
    }
    let player = m.read_u8(t + L::LAST_PLAYER);
    m.spend(BN + 12);
    if player & 0x80 != 0 {
        m.spend(BT + RTS);
        return;
    }
    m.spend(own_points_glue(player));
    let class = m.read_u8(t + L::ATTACK_CLASS);
    let score = L::SCORES[usize::from(player != 0)];
    add_score(m, score, L::DAMAGE_POINTS + u32::from(class & 0x1F) * 4);
}

/// What `$0519BE` puts around the addition of points (without the three
/// subroutines, counted by [`add_score`]), after the checks.
pub fn own_points_glue(player: u8) -> u32 {
    BN + if player != 0 { BT + 20 } else { BN + 20 + BRA } + 20 + 16 + 12 + 8 + 4 + 4 + 4 + 8 + 8 + 3 * BSR + RTS
}

/// Adds to `score` (8 digits, one per byte) the BCD points of `points` (4
/// bytes), capped at 99,999,999. Original: `$051862` + `$051A10` + `$051828`.
pub fn add_score(m: &mut impl Memory, score: u32, points: u32) {
    let mut packed = [0u8; 4];
    for (i, p) in packed.iter_mut().enumerate() {
        let hi = m.read_u8(score + i as u32 * 2);
        let lo = m.read_u8(score + i as u32 * 2 + 1);
        *p = (hi << 4) | lo;
    }
    let mut carry = false;
    for i in (0..4).rev() {
        let (s, c) = bcd_add(packed[i], m.read_u8(points + i as u32), carry);
        packed[i] = s;
        carry = c;
    }
    // `$051862` (pack), `$051A10` (add) and `$051828` (unpack).
    m.spend(4 * 42 + RTS + 20 + 4 * 18 + if carry { BN + 12 } else { BT } + RTS + 4 * 50 + RTS);
    if carry {
        packed = [0x99; 4];
    }
    for (i, p) in packed.iter().enumerate() {
        m.write_u8(L::SCORE_SCRATCH + i as u32, *p);
    }
    for (i, p) in packed.iter().enumerate() {
        m.write_u8(score + i as u32 * 2, p >> 4);
        m.write_u8(score + i as u32 * 2 + 1, p & 0x0F);
    }
}

/// BCD addition of one byte (`abcd`).
pub fn bcd_add(a: u8, b: u8, carry: bool) -> (u8, bool) {
    let mut lo = (a & 0x0F) + (b & 0x0F) + u8::from(carry);
    let mut hi = (a >> 4) + (b >> 4);
    if lo > 9 {
        lo -= 10;
        hi += 1;
    }
    let c = hi > 9;
    if c {
        hi -= 10;
    }
    ((hi << 4) | (lo & 0x0F), c)
}

/// Horizontal extent (or vertical, `k` = 1) of a box {left, right} of entity
/// `e`, turned if it faces the other way.
fn span(m: &mut impl Memory, e: u32, rect: u32, k: u32) -> (u16, u16) {
    let lo = m.read_u16(rect + k * 4);
    let hi = m.read_u16(rect + k * 4 + 2);
    let flipped = m.read_u8(e + L::FLIP) & (1 << k) != 0;
    let (lo, hi) = if flipped { (hi.wrapping_neg(), lo.wrapping_neg()) } else { (lo, hi) };
    let base = m.read_u16(e + L::POS[k as usize]);
    (lo.wrapping_add(base), hi.wrapping_add(base))
}

/// Cycles of turning an extent of `e` (`btst` + `beq`, and if turned
/// `neg`/`neg`/`exg`) and checking it (`cmp` + a skipped `blt`: an empty box
/// would be a `trap #15`).
fn span_cycles(m: &mut impl Memory, e: u32, k: u32) -> u32 {
    let flipped = m.read_u8(e + L::FLIP) & (1 << k) != 0;
    16 + if flipped { BN + 4 + 4 + 6 } else { BT } + 4 + BT
}

/// Do `t`'s box `ra` and `v`'s `rv` overlap? If so, leaves the centre of the
/// overlap in the victim (`IMPACT`). Original: `Hitbox_OverlapRect_02876e`.
pub fn overlap_rect(m: &mut impl Memory, t: u32, ra: u32, v: u32, rv: u32) -> bool {
    let mut center = [0u16; 2];
    for k in 0..2 {
        // Both extents (the first read of X is `(a0)`, 8).
        let first = if k == 0 { 8 + 12 } else { 12 + 12 };
        let (st, sv) = (span_cycles(m, t, k), span_cycles(m, v, k));
        m.spend(first + st + first + sv + 4 * 12 + 4);
        let (a0, a1) = span(m, t, ra, k);
        let (v0, v1) = span(m, v, rv, k);
        m.note_d3_d4(Some((u32::from(v1), 0xFFFF)), None);
        if (v0 as i16) > (a1 as i16) {
            m.spend(BT + CCR_RTS);
            return false;
        }
        m.spend(BN + 4);
        if (a0 as i16) > (v1 as i16) {
            m.spend(BN + CCR_RTS);
            return false;
        }
        // The original's comparisons are unsigned here.
        let lo = if a0 < v0 { v0 } else { a0 };
        let hi = if a1 >= v1 { v1 } else { a1 };
        m.spend(BT + 4 + if a0 < v0 { BN + 4 } else { BT } + 4 + if a1 >= v1 { BN + 4 } else { BT } + 4 + 8);
        if k == 0 {
            m.spend(4); // `move.w d1,d7`
        }
        center[k as usize] = (lo.wrapping_add(hi) as i16 >> 1) as u16;
    }
    // Both writes and the exit.
    m.spend(12 + 12 + CCR_RTS);
    m.write_u16(v + L::IMPACT[0], center[0]);
    m.write_u16(v + L::IMPACT[1], center[1]);
    true
}

/// Does point {dx, -, dy} of `t` fall inside `v`'s box `rv`? Original:
/// `Hitbox_OverlapPoint_028886`.
pub fn overlap_point(m: &mut impl Memory, t: u32, pa: u32, v: u32, rv: u32) -> bool {
    let mut p = [0u16; 2];
    for k in 0..2 {
        // Point, the victim's extent and the three additions.
        let reads = if k == 0 { 8 + 8 + 12 } else { 12 + 12 + 12 };
        let sv = span_cycles(m, v, k);
        m.spend(reads + sv + 3 * 12 + 4);
        let x = m.read_u16(pa + k * 4).wrapping_add(m.read_u16(t + L::POS[k as usize]));
        let (v0, v1) = span(m, v, rv, k);
        m.note_d3_d4(Some((u32::from(v1), 0xFFFF)), None);
        if (v0 as i16) > (x as i16) {
            m.spend(BT + CCR_RTS);
            return false;
        }
        m.spend(BN + 4);
        if (x as i16) > (v1 as i16) {
            m.spend(BN + CCR_RTS);
            return false;
        }
        m.spend(BT + if k == 0 { 4 } else { 0 }); // `move.w d0,d7` after X
        p[k as usize] = x;
    }
    // Both writes and the exit.
    m.spend(12 + 12 + CCR_RTS);
    m.write_u16(v + L::IMPACT[0], p[0]);
    m.write_u16(v + L::IMPACT[1], p[1]);
    true
}

/// Like [`overlap_point`] but without storing the impact (and with the point in
/// `pa` and the box in `rv`, which the original takes from `a4` and `a3`). The
/// original stops with `trap #15` if the box is empty. Original:
/// `Hitbox_OverlapPointA4_028c20`.
pub fn overlap_point_quiet(m: &mut impl Memory, t: u32, pa: u32, v: u32, rv: u32) -> bool {
    for k in 0..2 {
        // Reads, the victim's extent, the three additions and `cmp`.
        let reads = if k == 0 { 8 + 8 + 12 } else { 4 + 12 + 12 + 12 };
        let sv = span_cycles(m, v, k);
        m.spend(reads + sv + 3 * 12 + 4);
        let x = m.read_u16(pa + k * 4).wrapping_add(m.read_u16(t + L::POS[k as usize]));
        let (v0, v1) = span(m, v, rv, k);
        if (v0 as i16) > (x as i16) {
            m.spend(BT + CCR_RTS);
            return false;
        }
        m.spend(BN + 4);
        if (x as i16) > (v1 as i16) {
            m.spend(BN + CCR_RTS);
            return false;
        }
        m.spend(BT);
    }
    m.spend(CCR_RTS);
    true
}

/// Is `t` inside the screen extended by margins `margins` ({left, right,
/// bottom, top}; 1 pixel by default)? Boxes with byte `+6` other than 0 are
/// always valid. Original: `Hitbox_OnScreen_028930`.
pub fn on_screen(m: &mut impl Memory, t: u32, a: u32, margins: Option<u32>) -> bool {
    m.spend(16);
    if m.read_u8(a + L::ALWAYS) != 0 {
        m.spend(BT + CCR_RTS);
        return true;
    }
    m.spend(BN + 6 + if margins.is_some() { BT } else { BN + 16 } + 4 * 4 + 8 + 3 * 12);
    let mg = margins.unwrap_or(L::DEFAULT_MARGINS);
    let left = m.read_u16(mg) as i16;
    let right = (L::SCREEN.1 as i16).wrapping_add(m.read_u16(mg + 2) as i16);
    let bottom = (L::SCREEN.2 as i16).wrapping_sub(m.read_u16(mg + 6) as i16);
    let top = (L::SCREEN.3 as i16).wrapping_sub(m.read_u16(mg + 4) as i16);
    m.note_d3_d4(Some((u32::from(top as u16), 0xFFFF)), None);
    let x = m.read_u16(t + L::POS[0]) as i16;
    let y = m.read_u16(t + L::POS[1]) as i16;
    let tests = [left > x, right < x, bottom > y, top < y];
    let failed = tests.iter().position(|&f| f);
    let checked = failed.map_or(4, |i| i as u32 + 1);
    m.spend(checked * 12 + (checked - u32::from(failed.is_some())) * BN + if failed.is_some() { BT } else { 0 } + CCR_RTS);
    (left..=right).contains(&x) && (bottom..=top).contains(&y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bcd() {
        assert_eq!(bcd_add(0x19, 0x01, false), (0x20, false));
        assert_eq!(bcd_add(0x99, 0x01, false), (0x00, true));
        assert_eq!(bcd_add(0x45, 0x54, true), (0x00, true));
    }
}

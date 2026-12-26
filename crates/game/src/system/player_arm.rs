//! The player's arm: a child task that draws the arm and the weapon above the
//! body. Every frame it sticks to the body (with the offset the body asks for),
//! copies its blinking and, by the body's state, runs the pose the body gives
//! it (`+$74`). Each pose picks a script from the table of the player's weapon
//! (10 entries: 5 weapons × 2 players) by firing mode, direction or a counter.
//!
//! Original: `PlayerArm_Spawn_0394a8` (and the second player's variant at
//! `$0394E6`), `PlayerArm_ResetState_0392f8`, `PlayerArm_FollowParent_03937c`,
//! `Entity_DispatchOpcodeNibble_032D00`, `PlayerArm_WeaponTableIndex_03933a`,
//! `PlayerArm_AnimStepToParentDeath_039354`,
//! `PlayerArm_CopyBit2ToParent_039416` and the 79 poses `PlayerArm_*`
//! (`asm/player/arm_weapon_fx_0388f0.s`,
//! `asm/player/arm_air_death_crouch_03a60a.s`).

use super::{anim, hits, rng, slug, sound};
use crate::layout::{player_arm as L, task as T};
use crate::cycles::{branch, BRA, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JSR, RTS};
use crate::mem::{Machine, Memory};
use crate::Flow;

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

fn set_bits(m: &mut impl Memory, a: u32, bits: u8, on: bool) {
    let v = m.read_u8(a);
    m.write_u8(a, if on { v | bits } else { v & !bits });
}

/// Setup of player `p`'s arm (0 or 1): sprites, clean state, the initial script
/// and on to the loop. Original: `PlayerArm_Spawn_0394a8` / `$0394E6`.
pub fn spawn(m: &mut impl Machine, p: usize) -> Flow {
    let t = m.task_register();
    // Up to the initial script and `move.l a1,(a6)`.
    m.spend(if p == 0 { 146 } else { 136 } + 20 + crate::cycles::JSR + 16 + 12);
    for g in L::GFX[p] {
        anim::alloc_entry(m, t, g);
    }
    // Look (palette and head): their own or that of the online room's "same
    // character" cheat (`tweaks::look_of`).
    let look = crate::tweaks::look_of(p);
    m.write_u16(t + L::KIND, L::KINDS[look]);
    slug::add_timer(m, t);
    // After allocating the sprites, the register used by the reset points at
    // the sprite table.
    let stray = (m.read_u16(t + T::PAL_SLOT_COUNT) != 0).then_some(L::SPRITE_TABLE);
    reset(m, t, stray);
    set_bits(m, t + L::FLAGS_12, L::SECOND, look == 1);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, a | L::ATTR_PRIO[p]);
    anim::start(m, t, L::START_SCRIPT);
    m.write_u32(t + T::HANDLER, L::RUN);
    run(m)
}

/// Initial state of the arm. Through an uninitialised register, the original
/// also clears byte `STRAY` of the area `stray` points at (if it is RAM).
/// Original: `PlayerArm_ResetState_0392f8`.
pub fn reset(m: &mut impl Memory, t: u32, stray: Option<u32>) {
    m.spend(200);
    let v = m.read_u16(t + L::SPRITE_ATTR_BASE);
    m.write_u16(t + L::SPRITE_ATTR, v);
    set_bits(m, t + L::IGNORE, L::PLAIN_FLOOR, true);
    for f in L::LEVELS {
        m.write_u8(t + f, 0xFF);
    }
    slug::mark_timer_max(m, t);
    if let Some(a) = stray {
        m.write_u8(a + L::STRAY, 0);
    }
    m.write_u8(t + L::STATUS, 0);
    m.write_u16(t + L::MODE, 0);
    m.write_u16(t + L::FIELD_36, 0);
    m.write_u8(t + L::BYTE_91, 0);
    set_bits(m, t + L::FLAGS_13, 1 << 3, false);
    m.write_u32(t + L::ATTACK, L::NO_ATTACK);
}

/// One frame of the arm: sticks to the body and, by its state, runs the pose it
/// asks for. Original: `PlayerArm_Spawn_0394a8__L039532`.
pub fn run(m: &mut impl Machine) -> Flow {
    // `movea.l $74(a0),a1` + `jsr (a1)` and, on return, copy of the mode.
    const POSE_CALL: u32 = 16 + JSR;
    const MODE_COPY: u32 = 16 + 12 + 12;
    let t = m.task_register();
    m.spend(JSR);
    follow(m, t);
    let o = owner(m, t);
    let state = m.read_u8(o + L::OWNER_STATE);
    let wants = m.read_u8(o + L::OWNER_FLAGS_69) & L::OWNER_WANTS_POSE != 0;
    let pose = m.read_u32(o + L::OWNER_POSE);
    let mode = m.read_u16(o + L::MODE);
    // `cmpi.b`/`beq` chain of the body's state.
    const CHAIN: [u8; 19] = [0x10, 0x21, 0x11, 0x22, 0x12, 0x23, 0x25, 0x27, 0x26, 0x28,
                             0x30, 0x31, 0x01, 0x32, 0x02, 0x03, 0x20, 0x04, 0x00];
    m.spend(16 + 12 + match CHAIN.iter().position(|&s| s == state) {
        Some(i) => i as u32 * (8 + BN) + 8 + BT,
        None => 19 * (8 + BN) + 8 + BT + BRA,
    });
    if let Some(&(_, pair)) = L::STATES_REPOSE.iter().find(|s| s.0 == state) {
        // Standing or walking: if the arm is not busy it follows the body; if
        // it is, it only repeats the standing/walking pose when the mode
        // changes.
        let busy = m.read_u8(t + L::STATUS) & L::STATUS_BIT2 != 0;
        // The copy of `$12` reads the body again before the `btst`.
        let reload = if state == L::STATES_REPOSE[2].0 { 16 } else { 0 };
        m.spend(16 + 16);
        let check_pair = if busy {
            m.spend(BN + BRA);
            true
        } else {
            m.spend(BT + reload + 16);
            if wants {
                m.spend(BN + POSE_CALL);
                take_pose(m, t, o, pose);
                m.spend(MODE_COPY + BRA);
                false
            } else {
                m.spend(BT);
                true
            }
        };
        if check_pair {
            m.spend(16 + 6 + if pose == pair[0] { BT } else { BN + 6 + if pose == pair[1] { BN } else { BT } });
            if pair.contains(&pose) {
                m.spend(12 + 12);
                if mode != m.read_u16(t + L::MODE) {
                    m.spend(BN + 12 + POSE_CALL);
                    m.write_u16(t + L::MODE, mode);
                    run_pose(m, t, pose);
                    m.spend(BRA);
                } else {
                    m.spend(BT);
                }
            }
        }
    } else if L::STATES_KEEP.contains(&state) {
        m.spend(16 + 16);
        if wants {
            m.spend(BN + POSE_CALL);
            take_pose(m, t, o, pose);
            m.spend(MODE_COPY + BRA);
        } else {
            m.spend(BT + BRA);
        }
    } else if let Some(&(_, air)) = L::STATES_AIR.iter().find(|s| s.0 == state) {
        // `$27`/`$28` first go through a `movea` + `bra` to the common copy.
        m.spend(if state == 0x27 || state == 0x28 { 16 + BRA } else { 0 } + 16 + 16);
        if wants {
            m.spend(BN + POSE_CALL);
            take_pose(m, t, o, pose);
            m.spend(MODE_COPY + BRA);
        } else {
            m.spend(BT + 16 + 6);
            if pose == air {
                m.spend(BN + 12 + 12);
                if mode != m.read_u16(t + L::MODE) {
                    m.spend(BN + 20 + POSE_CALL);
                    run_pose(m, t, pose);
                    m.spend(20 + 12 + BRA);
                    m.write_u16(t + L::MODE, mode);
                } else {
                    m.spend(BT);
                }
            } else {
                m.spend(BT);
            }
        }
    } else {
        // Other states (the valid ones are < $34; the original hangs with a
        // larger one): the pose, if requested, and the mode to 0.
        m.spend(16 + 16);
        if wants {
            m.spend(BN + POSE_CALL);
            take_pose(m, t, o, pose);
            m.spend(MODE_COPY);
        } else {
            m.spend(BT);
        }
        m.spend(12);
        m.write_u16(t + L::MODE, 0);
    }
    finish(m, t);
    Flow::Return
}

/// Runs the pose and copies the body's mode.
fn take_pose(m: &mut impl Machine, t: u32, o: u32, pose: u32) {
    run_pose(m, t, pose);
    let mode = m.read_u16(o + L::MODE);
    m.write_u16(t + L::MODE, mode);
}

/// End of every frame: advances the animation and passes bit 2 to the body.
fn finish(m: &mut impl Machine, t: u32) {
    m.spend(crate::cycles::JSR);
    step(m, t);
    m.spend(crate::cycles::JSR);
    copy_bit2(m, t);
    m.spend(crate::cycles::RTS);
}

/// Sticks to the body: position plus the arm's offset (mirrored if facing
/// left), facing, flags and sprite attribute. Original:
/// `PlayerArm_FollowParent_03937c`.
pub fn follow(m: &mut impl Memory, t: u32) {
    m.spend(JSR);
    slug::follow_owner(m, t);
    let o = owner(m, t);
    let dx = m.read_u16(o + L::OFFSET_X);
    let dy = m.read_u16(o + L::OFFSET_Y);
    let facing = m.read_u8(o + L::FACING);
    let flag7 = m.read_u8(o + L::FLAGS_5A) & L::FLAG_5A_7 != 0;
    m.spend(12 + 12 + 12 + 8 + if facing & L::FACING_LEFT == 0 { BN + 12 + BRA } else { BT + 12 }
        + 12 + 12 + 16 + if flag7 { BN + 16 } else { BT } + 16 + 20 + JSR + RTS);
    let x = m.read_u16(t + L::X);
    let x = if facing & L::FACING_LEFT == 0 { x.wrapping_add(dx) } else { x.wrapping_sub(dx) };
    m.write_u16(t + L::X, x);
    let y = m.read_u16(t + L::Y).wrapping_add(dy);
    m.write_u16(t + L::Y, y);
    m.write_u8(t + L::FACING, facing);
    if m.read_u8(o + L::FLAGS_5A) & L::FLAG_5A_7 != 0 {
        set_bits(m, t + L::FLAGS_5A, L::FLAG_5A_7, true);
    }
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, a & L::ATTR_CLEAR_PRIO);
    let b = m.read_u8(o + L::BYTE_59);
    m.write_u8(t + L::BYTE_59, b);
    copy_blink(m, t);
}

/// Copies the body's blink counter and picks the sprite attribute by its low
/// nibble. Original: `Entity_DispatchOpcodeNibble_032D00`.
pub fn copy_blink(m: &mut impl Memory, t: u32) {
    m.spend(16 + 20 + 4 + 12 + 8 + 8 + 16 + 14 + 14 + 12 + crate::cycles::RTS);
    let o = owner(m, t);
    let n = m.read_u8(o + L::INVULN);
    m.write_u8(t + L::INVULN, n);
    let field = m.read_u16(L::ATTR_FIELDS + u32::from(n & 0x0F) * 2);
    let v = m.read_u16(t.wrapping_add(field as i16 as u32));
    m.write_u16(t + L::SPRITE_ATTR, v);
}

/// Index (×4) into the script tables: the weapon, shifted for the second
/// player. Original: `PlayerArm_WeaponTableIndex_03933a`.
pub fn weapon_index(m: &mut impl Memory, t: u32) -> u16 {
    let o = owner(m, t);
    let mut w = u16::from(m.read_u8(o + L::OWNER_WEAPON));
    let second = o == L::SECOND_PLAYER;
    m.spend(38 + if second { BN + 4 } else { BT } + 10 + RTS);
    if second {
        w += L::SECOND_WEAPON_BASE;
    }
    w << 2
}

/// Advances the animation; the body's `+$21` says whether it goes on (FF) or
/// has ended (0). Original: `PlayerArm_AnimStepToParentDeath_039354` (C =
/// ended).
pub fn step(m: &mut impl Machine, t: u32) -> bool {
    m.spend(JSR);
    let done = anim::step(m, t);
    m.spend(if done { BN } else { BT } + 16 + 12 + 20 + RTS);
    let o = owner(m, t);
    m.write_u8(o + L::OWNER_BYTE_21, if done { 0 } else { 0xFF });
    done
}

/// Bit 2 of the arm's `+$8C` goes to the body. Original:
/// `PlayerArm_CopyBit2ToParent_039416`.
pub fn copy_bit2(m: &mut impl Memory, t: u32) {
    m.spend(16 + 12 + 8 + 16 + 12 + crate::cycles::RTS);
    let o = owner(m, t);
    let bit = m.read_u8(t + L::STATUS) & L::STATUS_BIT2;
    let v = m.read_u8(o + L::STATUS) & !L::STATUS_BIT2;
    m.write_u8(o + L::STATUS, v | bit);
}

/// How each pose picks its table.
#[derive(Clone, Copy)]
enum Rule {
    /// Always the first (the original clears bit 2 twice).
    Plain,
    /// The same, clearing it only once.
    Single,
    /// The first, then ends the frame (mode to 0, animation, bit 2).
    Finish,
    /// Marks the arm as dead.
    Death,
    /// By its own mode: that of the first matching value; if none, the last.
    Mode(&'static [u16]),
    /// Standing / walking: if the body's mode is `mode`, the twin pose `alt`;
    /// otherwise, the first if the direction history is `history` and the
    /// second if not.
    Stand { mode: u16, alt: u32, history: u8 },
    /// The second if the body aims up (the two poses ask in a different order).
    AimUp,
    AimUpFirst,
    /// The first, after asking for the pose variant.
    Variant,
    /// The second if the body has bombs.
    Bombs,
    /// Alternates between both each time and sets the close-combat hit list.
    Toggle,
}

const POSES: &[(L::Pose, Rule)] = &[
    (L::POSE00, Rule::Finish),
    (L::SLUG_RIDE_A, Rule::Plain),
    (L::SLUG_RIDE_B, Rule::Single),
    (L::FALL2, Rule::Plain),
    (L::CROUCH, Rule::Plain),
    (L::CROUCH_B, Rule::Plain),
    (L::IDLE, Rule::Plain),
    (L::CROUCH_WEAPON_EMPTY, Rule::Plain),
    (L::SPAWN_LAND, Rule::Plain),
    (L::SPAWN_LAND_B, Rule::Plain),
    (L::SHOOT_STAND_A, Rule::Single),
    (L::SHOOT_STAND_B, Rule::Plain),
    (L::SHOOT_STAND_C, Rule::Plain),
    (L::SHOOT_STAND_D, Rule::Single),
    (L::SHOOT_STAND_UP_A, Rule::AimUp),
    (L::SHOOT_STAND_UP_B, Rule::AimUpFirst),
    (L::MELEE_A, Rule::Single),
    (L::MELEE_B, Rule::Single),
    (L::POSE, Rule::Single),
    (L::STAND, Rule::Stand { mode: 1, alt: L::STAND_ALT.0, history: 0x41 }),
    (L::STAND_ALT, Rule::Stand { mode: 0, alt: L::STAND.0, history: 0x14 }),
    (L::WALK, Rule::Stand { mode: 1, alt: L::WALK_ALT.0, history: 0x41 }),
    (L::WALK_ALT, Rule::Stand { mode: 0, alt: L::WALK.0, history: 0x14 }),
    (L::WALK_LOOP, Rule::Stand { mode: 1, alt: L::WALK_LOOP_ALT.0, history: 0x41 }),
    (L::WALK_LOOP_ALT, Rule::Stand { mode: 0, alt: L::WALK_LOOP.0, history: 0x14 }),
    (L::WALK_SHOOT_A, Rule::Single),
    (L::WALK_SHOOT_B, Rule::Single),
    (L::WALK_SHOOT_C, Rule::Plain),
    (L::WALK_SHOOT_D, Rule::Plain),
    (L::WALK_SHOOT_E, Rule::Single),
    (L::WALK_SHOOT_F, Rule::Single),
    (L::TURN_A, Rule::Plain),
    (L::TURN_B, Rule::Plain),
    (L::JUMP_MELEE, Rule::Toggle),
    (L::JUMP, Rule::Plain),
    (L::FALL, Rule::Plain),
    (L::AIR_UNREF, Rule::Plain),
    (L::AIR_B, Rule::Plain),
    (L::AIR_SHOOT_A, Rule::Mode(&[1, 3])),
    (L::AIR_SHOOT_A2, Rule::Mode(&[1, 3])),
    (L::AIR_SHOOT_B, Rule::Mode(&[0, 1])),
    (L::AIR_SHOOT_C, Rule::Mode(&[0, 1])),
    (L::JUMP_SHOOT_A, Rule::Mode(&[1, 2, 3])),
    (L::FALL_SHOOT_A, Rule::Mode(&[1, 2, 3])),
    (L::JUMP_SHOOT_B, Rule::Mode(&[1, 2, 3])),
    (L::FALL_SHOOT_B, Rule::Mode(&[1, 2, 3])),
    (L::JUMP_SHOOT_C, Rule::Mode(&[1, 0, 3])),
    (L::FALL_SHOOT_C, Rule::Mode(&[1, 0, 3])),
    (L::JUMP_SHOOT_D, Rule::Mode(&[1, 0, 3])),
    (L::FALL_SHOOT_D, Rule::Mode(&[1, 0, 3])),
    (L::JUMP_SHOOT_DOWN_A, Rule::Mode(&[0, 2])),
    (L::FALL_SHOOT_DOWN_A, Rule::Mode(&[0, 2])),
    (L::JUMP_SHOOT_DOWN_B, Rule::Mode(&[0, 2])),
    (L::FALL_SHOOT_DOWN_B, Rule::Mode(&[0, 2])),
    (L::JUMP_SHOOT_DOWN_C, Rule::Mode(&[0, 2])),
    (L::FALL_SHOOT_DOWN_C, Rule::Mode(&[0, 2])),
    (L::SHOOT_DOWN_UNREF_A, Rule::Mode(&[0, 2])),
    (L::SHOOT_DOWN_UNREF_B, Rule::Mode(&[0, 2])),
    (L::DEATH_A, Rule::Death),
    (L::DEATH_B, Rule::Death),
    (L::DEATH_C, Rule::Death),
    (L::DEATH_D, Rule::Death),
    (L::DEATH_E, Rule::Death),
    (L::DEATH_F, Rule::Death),
    (L::DEATH_G, Rule::Death),
    (L::DEATH_H, Rule::Death),
    (L::SPAWN_FALL, Rule::Plain),
    (L::CROUCH_ENTER_A, Rule::Plain),
    (L::CROUCH_UNREF, Rule::Plain),
    (L::CROUCH_ENTER_B, Rule::Plain),
    (L::CROUCH_IDLE_A, Rule::Variant),
    (L::CROUCH_IDLE_B, Rule::Variant),
    (L::CROUCH_SHOOT, Rule::Variant),
    (L::CRAWL_A, Rule::Plain),
    (L::CRAWL_UNREF, Rule::Plain),
    (L::CRAWL_B, Rule::Plain),
    (L::CROUCH_GRENADE, Rule::Single),
    (L::MELEE_C, Rule::Bombs),
    (L::AIR_MELEE_A, Rule::Mode(&[1, 2])),
    (L::AIR_MELEE_B, Rule::Mode(&[1, 0])),
    (L::CROUCH_MELEE, Rule::Single),
    (L::CROUCH_RELOAD, Rule::Toggle),
];

/// Runs pose `routine` (or the original routine if it is not the arm's).
pub fn run_pose(m: &mut impl Machine, t: u32, routine: u32) {
    match POSES.iter().find(|((e, _), _)| *e == routine) {
        Some(&((_, tables), rule)) => pose(m, t, tables, rule),
        None => {
            let mut r = m.regs();
            r.a[1] = routine;
            m.call_original(routine, &mut r);
            m.set_regs(r);
        }
    }
}

/// A pose of the arm. Original: `PlayerArm_<pose>`.
pub fn pose_at(m: &mut impl Machine, routine: u32) -> Flow {
    let t = m.task_register();
    run_pose(m, t, routine);
    Flow::Return
}

/// `$02ABCC` (pose variant), which always says no.
const POSE_VARIANT: u32 = JSR + 20 + RTS + BN;

fn pose(m: &mut impl Machine, t: u32, tables: &[u32], rule: Rule) {
    set_bits(m, t + L::STATUS, L::STATUS_BIT2, false);
    let o = owner(m, t);
    let k = match rule {
        Rule::Single | Rule::Finish => 0,
        Rule::Plain => {
            m.spend(16);
            0
        }
        Rule::Variant => {
            m.spend(16 + POSE_VARIANT + BRA);
            0
        }
        Rule::Death => {
            m.spend(16 + 16);
            set_bits(m, t + L::FLAGS_13, L::DEAD, true);
            0
        }
        Rule::Mode(modes) => {
            let mode = m.read_u16(t + L::MODE);
            let k = modes.iter().position(|&v| v == mode).unwrap_or(modes.len());
            m.spend(k as u32 * (16 + BT) + if k < modes.len() { 16 + BN + BRA } else { 0 });
            k
        }
        Rule::Stand { mode, alt, history } => {
            m.spend(48);
            let m_o = m.read_u16(o + L::MODE);
            if !branch(m, m_o != mode) {
                m.spend(8);
                return run_pose(m, t, alt);
            }
            m.spend(16);
            let h = m.read_u8(o + L::OWNER_HISTORY);
            if branch(m, h != history) {
                // When standing there is a third table for the pose variant.
                m.spend(if tables.len() == 3 { POSE_VARIANT + BRA } else { 0 });
                1
            } else {
                m.spend(BRA);
                0
            }
        }
        Rule::AimUp | Rule::AimUpFirst => {
            let up = m.read_u8(o + L::OWNER_AIM) & L::OWNER_AIM_UP != 0;
            m.spend(32 + BRA + match (rule, up) {
                (Rule::AimUp, false) => BN + 16,
                (Rule::AimUp, true) => BT + 16 + POSE_VARIANT,
                (_, true) => BN + 16,
                (_, false) => BT + POSE_VARIANT,
            });
            usize::from(up)
        }
        Rule::Bombs => {
            m.spend(28);
            let some = m.read_u8(o + L::OWNER_BOMBS) != 0;
            if !branch(m, some) {
                m.spend(BRA);
            }
            usize::from(some)
        }
        Rule::Toggle => {
            m.spend(28);
            let n = m.read_u8(t + L::TOGGLE).wrapping_add(1);
            m.write_u8(t + L::TOGGLE, n);
            if !branch(m, n & 1 != 0) {
                m.spend(BRA);
            }
            usize::from(n & 1)
        }
    };
    // Weapon index, its script and starting it.
    m.spend(92);
    let i = weapon_index(m, t);
    let script = m.read_u32(tables[k] + u32::from(i));
    anim::start(m, t, script);
    match rule {
        Rule::Finish => {
            m.spend(BRA + 12);
            m.write_u16(t + L::MODE, 0);
            finish(m, t);
        }
        Rule::Toggle => {
            m.spend(64);
            m.write_u32(t + L::HIT_LIST, L::MELEE_HITS);
            slug::clear_flags13(m, t);
        }
        _ => m.spend(RTS),
    }
}

/// Script call: a random value (0, 2, 8 or 10) in `+$47`. Original:
/// `AnimCb_RandField47_039450`. Returns what the generator gives.
pub fn random_47(m: &mut impl Memory, t: u32) -> (u16, u16) {
    m.spend(JSR + 8 + 12 + RTS);
    let (v, j) = rng::next(m);
    m.write_u8(t + L::RAND_47, v as u8 & L::RAND_47_MASK);
    (v, j)
}

/// Script call: close-combat hit (clears the frame's flags and tests its hit
/// list); if it hits and is due, the impact sounds. Original:
/// `AnimCb_AttackProbeMusic_03942e`.
pub fn melee_probe(m: &mut impl Memory, t: u32) -> (hits::Outcome, u32) {
    m.spend(JSR);
    slug::clear_flags13(m, t);
    m.spend(JSR);
    let r = hits::run_attack_list(m, t);
    m.spend(16);
    let hit = m.read_u8(t + L::FLAGS_5A) & L::HIT_SOUND != 0;
    if !branch(m, !hit) {
        m.spend(4 + JSR);
        sound::play(m, L::MELEE_SOUND);
    }
    m.spend(RTS);
    r
}

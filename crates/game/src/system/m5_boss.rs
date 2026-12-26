//! Mission 5 boss: the troop helicopter and everything it drops.
//!
//! The boss enters from the left, parks and, when the door (`system::airship`)
//! tells it, alternates attacks picked from a table by time and damage phase
//! (`+$73`): swoops, hatches that drop bombs, missiles and shells (with their
//! own health and graphics by hits), rocket bursts, soldiers who jump to the
//! ground and a hanging grenadier picked up at the end by a light plane. The
//! movement towards point `TARGET` is picked by `+$8C` ([`dispatch`]).
//!
//! Original: `M5Boss_*` (`$06F17E`–`$07104C`) and the light plane
//! `Gunship_FlashCount5_06e820`…`Gunship_Crew_06e966`,
//! `asm/enemies/bosses/gunship_m5boss_finalboss_06dfe8.s`.

use super::{
    anim, banner, boss_part, collision, contact, explosion, fort, hits, human_death, items, manual_icons, motion,
    path_script, pickup, platforms, player_ground, rng, slug, slug_arm, soldier, sound, spawner, tank, tasks, trig,
    video,
};
use crate::layout::{m5_boss as L, task as T};
use crate::mem::{Flow, Machine, Memory};
use L::h as H;
use super::tasks::when;
use crate::cycles::{branch, taken};

// --- Field helpers
// ------------------------------------------------------------

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

fn add16(m: &mut impl Memory, a: u32, d: u16) -> u16 {
    let v = m.read_u16(a).wrapping_add(d);
    m.write_u16(a, v);
    v
}

/// Subtracts one from the word and says whether it reached zero or less.
fn dec16(m: &mut impl Memory, a: u32) -> bool {
    add16(m, a, 0xFFFF) as i16 <= 0
}

/// Subtracts one from the byte and says whether it reached zero or less.
fn dec8(m: &mut impl Memory, a: u32) -> bool {
    let v = m.read_u8(a).wrapping_sub(1);
    m.write_u8(a, v);
    v as i8 <= 0
}

fn bit(m: &mut impl Memory, a: u32, b: u8) -> bool {
    m.read_u8(a) & 1 << b != 0
}

fn set_bit(m: &mut impl Memory, a: u32, b: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v | 1 << b);
}

fn clear_bit(m: &mut impl Memory, a: u32, b: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v & !(1 << b));
}

fn sext(b: u8) -> u16 {
    b as i8 as u16
}

fn x(m: &mut impl Memory, t: u32) -> i16 {
    m.read_u16(t + L::X) as i16
}

fn y(m: &mut impl Memory, t: u32) -> i16 {
    m.read_u16(t + L::Y) as i16
}

fn spawn_here(m: &mut impl Memory, t: u32, handler: u32) -> u32 {
    let c = tasks::spawn(m, handler, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

fn layer(m: &mut impl Memory, t: u32, attr: u16, bits: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | bits);
}

fn start_unless_nil(m: &mut impl Memory, t: u32, table: u32, k: u16) {
    let s = m.read_u32(table + u32::from(k) * 4);
    let has = s != T::NIL;
    if taken(m, has, 16) {
        anim::start(m, t, s);
    }
}

/// Marks this frame's movement with collision (bit 6 of `+$13`).
fn flag_move(m: &mut impl Memory, t: u32) {
    set_bit(m, t + L::FLAGS_13, 6);
}

/// Cell the original leaves in `d3`/`d4` for the movement with collision.
fn cell(m: &mut impl Machine) -> (u16, u16) {
    let r = m.regs();
    (r.d[3] as u16, r.d[4] as u16)
}

fn move_probe(m: &mut impl Machine, t: u32) -> bool {
    let at = cell(m);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at))
}

fn move_land(m: &mut impl Machine, t: u32) -> bool {
    let at = cell(m);
    motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at))
}

fn move_stop(m: &mut impl Machine, t: u32) -> bool {
    let row = m.regs().d[4] as u16;
    motion::on_entity_pos(m, t, |m| slug::move_and_stop(m, t, row))
}

fn by_difficulty(m: &mut impl Memory, t: u32, table: u32) -> u16 {
    soldier::by_difficulty(m, t, table)
}

// --- Presentation entrance
// -------------------------------------------------------

/// Presentation pass: crosses the screen to the left (`right` = false) or to
/// the right. Quirk: the speed to the right is read from address `$400` (the
/// original meant `#$400`). Original: `M5Boss_Intro_Tmpl70_06f17e` (and its
/// entry `$06F198`).
pub fn intro(m: &mut impl Machine, right: bool) -> Flow {
    let t = m.task_register();
    m.spend(if right { 52 + 96 } else { 58 + 96 });
    if !right {
        sound::play(m, L::SND_INTRO[0]);
        let f = m.read_u8(t + L::FACING);
        m.write_u8(t + L::FACING, f | 1);
        m.write_u16(t + L::VEL_X, L::INTRO_VX);
    } else {
        sound::play(m, L::SND_INTRO[1]);
        m.write_u8(t + L::FACING, 0);
        let v = m.read_u16(L::INTRO_VX_BUG);
        m.write_u16(t + L::VEL_X, v);
    }
    m.write_u16(t + L::ATTR, 0);
    anim::alloc_entry(m, t, L::INTRO_GFX);
    anim::start(m, t, L::S_INTRO);
    set_handler(m, t, H::INTRO_LOOP);
    intro_loop(m)
}

/// Original: `M5Boss_Intro_Tmpl70_06f17e+$4E`.
pub fn intro_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    move_probe(m, t);
    anim::step(m, t);
    let go = items::out_of_view(m, t, Some(L::INTRO_BOX));
    when(m, t, go, H::GONE);
    Flow::Return
}

/// Removed with its children. Original: `Jsr5B6ThenJmpScheduler_06fb02`.
pub fn gone(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

// --- Auxiliares compartidos ------------------------------------------------------

/// Copies position, priority and mirroring from the parent; returns the parent.
/// Original: `Parent_CopyPosPrioFacing_05e506`.
pub fn copy_parent(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(152);
    let p = owner(m, t);
    for f in [L::X, L::Y] {
        let v = m.read_u16(p + f);
        m.write_u16(t + f, v);
    }
    for f in [L::SUB[0], L::SUB[1], L::FACING] {
        let v = m.read_u8(p + f);
        m.write_u8(t + f, v);
    }
    let a = m.read_u16(p + L::ATTR);
    m.write_u16(t + L::ATTR, a);
    p
}

/// Does either player drive the Slug? (copies its pilot to `+$68`). Original:
/// `Players_AnyHit2AC0E_05e896` (C).
pub fn slug_ridden(m: &mut impl Memory, t: u32) -> bool {
    m.spend(16);
    for p in 0..2 {
        m.spend(36);
        let ridden = slug_arm::ridden_by_soldier(m, t, L::PLAYERS[p]);
        if branch(m, ridden) {
            return true;
        }
    }
    false
}

/// Cycles of [`scale_index`] (with its `rts`).
pub fn scale_index_cycles(a: u16) -> u32 {
    let a = a as i16;
    let clamp = |on: bool| if on { 12 } else { 10 };
    let d = (a.clamp(0x70, 0xC0) - 0x68) >> 3;
    76 + clamp(a <= 0x70) + clamp(a >= 0xC0) + 10 + clamp(d >= 0xA)
}

/// Angle (1/256) clipped to an even index from 0 to 10 for the grenadier's
/// graphics. Original: `Squad_DepthToScaleIdx_04206A`.
pub fn scale_index(a: u16) -> u16 {
    let mut d = a as i16;
    if d <= 0x70 {
        d = 0x70;
    }
    if d >= 0xC0 {
        d = 0xC0;
    }
    let mut d = ((d - 0x68) as u16 >> 3) as i16;
    if d < 0 {
        d = 0;
    }
    if d >= 0xA {
        d = 0xA;
    }
    d as u16 & 0xFE
}

/// Animates with the drawing `$2C` lower (the original shifts Y while
/// animating). Original: `M5Boss_AnimStep_070ab0` (C = finished).
pub fn anim_step(m: &mut impl Machine, t: u32) -> bool {
    m.spend(84);
    add16(m, t + L::Y, L::ANIM_DY);
    let done = anim::step(m, t);
    branch(m, done);
    add16(m, t + L::Y, L::ANIM_DY.wrapping_neg());
    done
}

/// Goes to `TARGET` at `SPEED`; arrives if |dx + dy| ≤ `near` (quirk: the sum,
/// not each axis) or when `MOVE_TIME` runs out. Original:
/// `M5Boss_MoveByAngle_070aee` (C = arrived; with `$070B70` and `$070B78` for 8
/// and 1).
pub fn approach(m: &mut impl Machine, t: u32, near: u16) -> bool {
    m.spend(if near == L::ARRIVE[0] { 4 } else { 14 } + 64 + 4);
    let dx = m.read_u16(t + L::TARGET[0]).wrapping_sub(m.read_u16(t + L::X));
    let dy = m.read_u16(t + L::TARGET[1]).wrapping_sub(m.read_u16(t + L::Y));
    let mut d = dx.wrapping_add(dy) as i16;
    if taken(m, d < 0, 4) {
        d = d.wrapping_neg();
    }
    if !branch(m, d <= near as i16) {
        // Here the original does inline what `trig::polar` does.
        m.spend(100);
        let a = banner::atan2(m, dx, dy);
        let speed = m.read_u16(t + L::SPEED) as i16;
        let (vx, vy) = trig::polar(m, u16::from(a), speed);
        m.write_u16(t + L::VEL_Y, vy as u16);
        m.write_u16(t + L::VEL_X, vx as u16);
        flag_move(m, t);
        move_land(m, t);
        let late = dec16(m, t + L::MOVE_TIME);
        if !branch(m, late) {
            m.spend(36);
            return false;
        }
    }
    m.spend(48);
    m.write_u8(t + L::WAVE, 0);
    true
}

/// Goes up and down with the sine of `+$74` (half with `half`). Original:
/// `M5Boss_MoveSin_070b86` / `M5Boss_MoveSinB_070bc2` (C = 0).
pub fn wave(m: &mut impl Machine, t: u32, half: bool) -> bool {
    m.spend(if half { 134 } else { 122 } + 36);
    let ph = m.read_u8(t + L::WAVE);
    m.write_u8(t + L::WAVE, ph.wrapping_add(8));
    let mut v = m.read_u16(L::SIN + u32::from(ph) * 2);
    if half {
        v = ((v as i16) >> 1) as u16;
    }
    m.write_u16(t + L::VEL_Y, v);
    m.write_u16(t + L::VEL_X, 0);
    flag_move(m, t);
    let landed = move_land(m, t);
    if taken(m, landed, 24) {
        m.write_u16(t + L::ACC_Y, 0);
        m.write_u16(t + L::VEL_Y, 0);
    }
    false
}

/// Movement by `+$8C`. Original: `M5Boss_DispatchBy8C_070ad8` (C).
pub fn dispatch(m: &mut impl Machine, t: u32) -> bool {
    m.spend(76);
    match m.read_u8(t + L::MOVE) & 7 {
        0 => approach(m, t, L::ARRIVE[0]),
        1 => approach(m, t, L::ARRIVE[1]),
        2 => approach(m, t, L::ARRIVE[2]),
        4 => wave(m, t, false),
        5 => wave(m, t, true),
        _ => {
            m.spend(36);
            false
        }
    }
}

/// Attack countdown; at the end, the index of the next one in `ATTACKS` (2 in
/// phase ≥ 2, otherwise from a table by phase). Original:
/// `M5Boss_PickTimers_070c02` (C = due, `d0` = index).
pub fn pick_timers(m: &mut impl Memory, t: u32) -> (bool, u16) {
    m.spend(28);
    let due = dec16(m, t + L::TIMER);
    if branch(m, !due) {
        m.spend(40);
        return (false, 0);
    }
    let ph = m.read_u8(t + L::PHASE) as i8;
    m.spend(20 + 36);
    if branch(m, ph >= 2) {
        return (true, 2);
    }
    m.spend(52);
    let k = by_difficulty(m, t, L::T_NEXT[1]);
    if branch(m, ph == 1) {
        return (true, k);
    }
    m.spend(36);
    (true, by_difficulty(m, t, L::T_NEXT[0]))
}

/// Hit taken: sound and, when the health drops below `HP_NEXT`, next phase
/// (with smoke and sound the first time in each phase). Original:
/// `M5Boss_HitFlash_070c4e`.
pub fn hit_flash(m: &mut impl Machine, t: u32) {
    m.spend(16);
    m.spend(16);
    let hit = fort::hit_side(m, t).is_some();
    if !taken(m, hit, 76) {
        return;
    }
    clear_bit(m, t + L::FLAGS_13, 3);
    fort::hit_sound(m, t, L::HIT_SOUNDS);
    let above = m.read_u16(t + L::HP) as i16 > m.read_u16(t + L::HP_NEXT) as i16;
    if branch(m, above) {
        return;
    }
    m.spend(24 + 32 + 24);
    let ph = m.read_u8(t + L::PHASE);
    let fresh = ph != m.read_u8(t + L::LAST_PHASE);
    if taken(m, fresh, 68) {
        m.write_u8(t + L::LAST_PHASE, ph);
        sound::play(m, L::SND_PHASE);
        spawner::install(m, t, L::T_PHASE_FX);
    }
    let step = m.read_u16(t + L::HP_STEP);
    let first = step != m.read_u16(t + L::HP_NEXT);
    let (next, phase) = if taken(m, first, 8) { (step, 1) } else { (0, 2) };
    m.write_u16(t + L::HP_NEXT, next);
    m.write_u8(t + L::PHASE, phase);
}

/// [`hit_flash`] and, when dead, stays at 1 health in phase 2. Original:
/// `M5Boss_HitTest_06fac2`.
pub fn hit_test(m: &mut impl Machine, t: u32) {
    m.spend(48);
    hit_flash(m, t);
    let dead = fort::dead(m, t);
    if taken(m, dead, 40) {
        clear_bit(m, t + L::FLAGS_13, 0);
        m.write_u16(t + L::HP, 1);
        m.write_u8(t + L::PHASE, 2);
    }
}

/// [`hit_flash`] and, when dead, falls. Original: `M5Boss_HitTestB_06fae4`.
pub fn hit_test_b(m: &mut impl Machine, t: u32) {
    m.spend(48);
    hit_flash(m, t);
    let go = fort::dead(m, t);
    when(m, t, go, H::DIE);
}

fn pick_target(m: &mut impl Machine, t: u32, table: u32, mask: u16) {
    m.spend(114);
    let k = rng::next_regs(m) & mask;
    let at = table + u32::from(k) * 4;
    for (i, f) in L::TARGET.into_iter().enumerate() {
        let v = m.read_u16(at + i as u32 * 2);
        m.write_u16(t + f, v);
    }
}

/// Random destination point (8 rows). Original: `M5Boss_RandSprite54BE_070cbe`.
pub fn target_a(m: &mut impl Machine, t: u32) {
    pick_target(m, t, L::T_SPRITE_ROWS.0, 7);
}

/// Original: `M5Boss_RandSprite551E_070cde`.
pub fn target_b(m: &mut impl Machine, t: u32) {
    pick_target(m, t, L::T_SPRITE_ROWS.1, 3);
}

/// Original: `M5Boss_RandSprite54FE_070cfe`.
pub fn target_c(m: &mut impl Machine, t: u32) {
    pick_target(m, t, L::T_SPRITE_ROWS.2, 7);
}

/// Speed with heading `DIR` (1/32) and `SPEED`. Original:
/// `M5Boss_VelByAngle76_070e0c`.
pub fn vel_by_dir(m: &mut impl Memory, t: u32) {
    m.spend(62);
    let a = m.read_u16(t + L::DIR) << 3;
    let speed = m.read_u16(t + L::SPEED) as i16;
    let (vx, vy) = trig::polar(m, a, speed);
    m.write_u16(t + L::VEL_Y, vy as u16);
    m.write_u16(t + L::VEL_X, vx as u16);
}

/// Original: `M5Boss_AssertAngle_071038` (`trap #15` if `DIR` ≥ 11).
pub fn assert_dir(m: &mut impl Memory, t: u32) {
    m.spend(42);
    assert!(m.read_u16(t + L::DIR) < 0xB, "m5_boss: heading out of range");
}

// --- The boss
// ---------------------------------------------------------------------------

/// Touches the players and moves; with `arrive`, sets it in `MOVE` on arrival.
/// Returns whether it arrived.
fn touch_move(m: &mut impl Machine, t: u32, arrive: Option<u8>) -> bool {
    m.spend(32);
    contact::touch_players(m, t);
    let done = dispatch(m, t);
    if let Some(k) = arrive {
        if taken(m, done, 12) {
            m.write_u8(t + L::MOVE, k);
        }
    }
    done
}

/// Original: `M5Boss_Tmpl6F_06f1f6`.
pub fn boss(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(814);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u16(t + L::TIMER_KIND, L::TIMER_KIND_BOSS);
    slug::add_timer(m, t);
    m.write_u32(t + L::HITBOX, L::BOSS_HITBOX);
    layer(m, t, 0x4000, 0x14);
    let lv = by_difficulty(m, t, L::T_LEVEL);
    let row = L::T_HP.wrapping_add((lv << 3) as i16 as u32);
    for (i, f) in [L::HP, L::HP_NEXT, L::HP_STEP].into_iter().enumerate() {
        let v = m.read_u16(row + i as u32 * 2);
        m.write_u16(t + f, v);
    }
    m.write_u8(t + L::PHASE, 0);
    m.write_u8(t + L::LAST_PHASE, 0xFF);
    m.write_u8(t + L::ROTOR, 0);
    spawn_here(m, t, H::ROTOR);
    for k in 0..3 {
        let c = spawn_here(m, t, H::PART);
        m.write_u8(c + L::PART, k);
    }
    m.write_u8(t + L::LOW, 0);
    spawn_here(m, t, H::GATE);
    spawn_here(m, t, H::AIRSHIP);
    m.write_u16(t + L::SPEED, L::ENTER_SPEED);
    m.write_u8(t + L::FLAG_21, 0);
    m.write_u16(t + L::X, 0);
    m.write_u16(t + L::Y, L::ENTER_Y);
    m.write_u8(t + L::ROTOR, 1);
    m.write_u16(t + L::VEL_X, L::ENTER_VX);
    m.write_u8(t + L::HOLD, 0xFF);
    sound::play(m, L::SND_ENTER);
    target_a(m, t);
    anim::start(m, t, L::S_ENTER);
    set_handler(m, t, H::ENTER_LOOP);
    enter_loop(m)
}

/// Comes in until X = $198. Original: `M5Boss_Tmpl6F_06f1f6+$128`.
pub fn enter_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    move_probe(m, t);
    move_probe(m, t);
    anim_step(m, t);
    let go = x(m, t) >= L::PARK.0 as i16;
    when(m, t, go, H::PARK);
    Flow::Return
}

/// Parks and waits for the door. Original: `M5Boss_WaitScroll_06f340`.
pub fn park(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    m.write_u8(t + L::HOLD, 0);
    m.write_u16(t + L::TIMER, L::PARK_TIME);
    m.write_u16(t + L::X, L::PARK.0);
    m.write_u16(t + L::Y, L::PARK.1);
    m.write_u8(t + L::ROTOR, 1);
    manual_icons::stop_motion(m, t);
    m.write_u8(t + L::CREW, 2);
    set_handler(m, t, H::PARK_LOOP);
    park_loop(m)
}

/// Original: `M5Boss_WaitScroll_06f340+$2E`.
pub fn park_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let open = m.read_u8(t + L::FLAG_21) != 0;
    if taken(m, open, 28) {
        let due = dec16(m, t + L::TIMER);
        when(m, t, due, H::MUSIC);
    }
    Flow::Return
}

/// Original: `M5Boss_PlayMusic10BA_06f38c`.
pub fn music(m: &mut impl Machine) -> Flow {
    m.spend(20);
    sound::play(m, L::SND_MUSIC);
    idle(m)
}

/// Goes home and waits for the next attack. Original: `M5Boss_Idle_06f396`.
pub fn idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(220);
    m.write_u16(t + L::TARGET[0], L::HOME.0);
    m.write_u16(t + L::TARGET[1], L::HOME.1);
    let k = u32::from(m.read_u8(t + L::PHASE) & 3);
    let table = m.read_u32(L::T_IDLE_TIME + k * 4);
    let n = by_difficulty(m, t, table);
    m.write_u16(t + L::TIMER, n);
    m.write_u16(t + L::SPEED, L::ENTER_SPEED);
    m.write_u8(t + L::MOVE, 0);
    m.write_u16(t + L::MOVE_TIME, L::MOVE_LIMIT);
    anim::start(m, t, L::S_IDLE);
    set_handler(m, t, H::IDLE_LOOP);
    idle_loop(m)
}

/// Original: `M5Boss_Idle_06f396+$4E`.
pub fn idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(82);
    touch_move(m, t, Some(4));
    anim_step(m, t);
    let (_, k) = pick_timers(m, t);
    tasks::goto_by_table(m, t, L::ATTACKS, k, None);
    hit_test(m, t);
    Flow::Return
}

/// Swoop towards the player. Original: `M5Boss_PickAttack_06f416`.
pub fn swoop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(36);
    let k = rng::next_regs(m) as u8 & 3;
    m.write_u8(t + L::ATTACK, k);
    swoop_with(m)
}

/// Low dive (attack 4). Original: `M5Boss_Hover_06f51e+$72`.
pub fn swoop_low(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(22);
    m.write_u8(t + L::ATTACK, 4);
    swoop_with(m)
}

fn swoop_with(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(326);
    let (_, v) = tasks::pick_random_alive(m);
    m.write_u32(t + L::VICTIM, v);
    let right = x(m, v) >= x(m, t);
    taken(m, right, 24);
    m.write_u8(t + L::SIDE, right as u8);
    let table = L::TARGETS[right as usize];
    let mut k = m.read_u8(t + L::ATTACK);
    let low = y(m, v) >= L::LOW_PLAYER_Y;
    if taken(m, k != 3, 8) && taken(m, k != 4, 16) && taken(m, low, 8) {
        k = k.wrapping_add(5);
    }
    let at = table + u32::from(k & 7) * 4;
    for (i, f) in L::TARGET.into_iter().enumerate() {
        let w = m.read_u16(at + i as u32 * 2);
        m.write_u16(t + f, w);
    }
    let k = m.read_u8(t + L::ATTACK);
    if taken(m, k != 3, 8) && taken(m, k != 4, 24) && {
        let r = rng::next_regs(m);
        taken(m, r & 1 != 0, 16)
    } {
        add16(m, t + L::TARGET[1], L::RAISE);
    }
    sound::play(m, L::SND_SWOOP);
    m.write_u8(t + L::MOVE, 1);
    m.write_u16(t + L::MOVE_TIME, L::MOVE_LIMIT);
    m.write_u16(t + L::SPEED, L::ENTER_SPEED);
    anim::start(m, t, L::S_SWOOP[0]);
    let low = m.read_u8(t + L::LOW) != 0;
    if taken(m, low, 60) {
        let s = m.read_u8(t + L::SIDE).wrapping_add(2);
        m.write_u8(t + L::SIDE, s);
        m.write_u16(t + L::SPEED, 0x400);
        anim::start(m, t, L::S_SWOOP[1]);
    }
    set_handler(m, t, H::SWOOP_LOOP);
    swoop_loop(m)
}

/// Original: `M5Boss_PickAttack_06f416+$E2`.
pub fn swoop_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(26);
    touch_move(m, t, Some(3));
    let go = anim_step(m, t);
    when(m, t, go, H::HOVER);
    hit_test(m, t);
    Flow::Return
}

fn side_low(m: &mut impl Memory, t: u32) -> u16 {
    let d = u16::from(m.read_u8(t + L::SIDE) & 1);
    let low = m.read_u8(t + L::LOW) != 0;
    if taken(m, low, 4) { d + 2 } else { d }
}

/// Original: `M5Boss_Hover_06f51e`.
pub fn hover(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(134);
    m.write_u16(t + L::SPEED, 0x100);
    m.write_u8(t + L::MOVE, 2);
    m.write_u16(t + L::MOVE_TIME, L::MOVE_LIMIT);
    let k = side_low(m, t);
    start_unless_nil(m, t, L::S_HOVER, k);
    set_handler(m, t, H::HOVER_LOOP);
    hover_loop(m)
}

/// Original: `M5Boss_Hover_06f51e+$46`.
pub fn hover_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(26);
    touch_move(m, t, Some(3));
    let done = anim_step(m, t);
    if taken(m, done, 40) {
        m.write_u8(t + L::LOW, 1);
        set_handler(m, t, H::IDLE);
    }
    hit_test(m, t);
    Flow::Return
}

fn attack_open(m: &mut impl Machine, t: u32, script: u32, next: u32) -> Flow {
    m.write_u8(t + L::MOVE, 0);
    m.write_u16(t + L::MOVE_TIME, L::MOVE_LIMIT);
    sound::play(m, L::SND_HATCH);
    anim::start(m, t, script);
    set_handler(m, t, next);
    Flow::Return
}

/// Common loop: moves (4 on arrival), animates and, when the animation ends,
/// goes to `next`.
fn anim_then(m: &mut impl Machine, next: u32) -> Flow {
    let t = m.task_register();
    m.spend(26);
    touch_move(m, t, Some(4));
    let go = anim_step(m, t);
    when(m, t, go, next);
    hit_test(m, t);
    Flow::Return
}

/// Opens the bomb hatch. Original: `M5Boss_AttackA_06f59a`.
pub fn attack_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(136);
    m.write_u8(t + L::FLAG_20, 0xFF);
    target_c(m, t);
    attack_open(m, t, L::S_ATTACK_A[0], H::ATTACK_A_LOOP);
    attack_a_loop(m)
}

/// Original: `M5Boss_AttackA_06f59a+$32`.
pub fn attack_a_loop(m: &mut impl Machine) -> Flow {
    anim_then(m, H::ATTACK_A_HOLD)
}

/// Original: `M5Boss_AttackAHold_06f5f2`.
pub fn attack_a_hold(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + L::TIMER, L::HOLD_A);
    set_handler(m, t, H::ATTACK_A_HOLD_LOOP);
    attack_a_hold_loop(m)
}

/// Until the time runs out or the hatch reports (`+$20` = 0). Original:
/// `M5Boss_AttackAHold_06f5f2+$0C`.
pub fn attack_a_hold_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(66);
    touch_move(m, t, Some(4));
    anim_step(m, t);
    let go = dec16(m, t + L::TIMER);
    when(m, t, go, H::ATTACK_A_END);
    let go = m.read_u8(t + L::FLAG_20) == 0;
    when(m, t, go, H::ATTACK_A_END);
    hit_test(m, t);
    Flow::Return
}

/// Original: `M5Boss_AttackAEnd_06f63c`.
pub fn attack_a_end(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    sound::play(m, L::SND_HATCH);
    anim::start(m, t, L::S_ATTACK_A[1]);
    set_handler(m, t, H::ATTACK_A_END_LOOP);
    attack_a_end_loop(m)
}

/// Original: `M5Boss_AttackAEnd_06f63c+$1C`.
pub fn attack_a_end_loop(m: &mut impl Machine) -> Flow {
    anim_then(m, H::IDLE)
}

/// Approaches for the burst. Original: `M5Boss_Charge_06f67e`.
pub fn charge(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    target_b(m, t);
    m.write_u16(t + L::TIMER, L::CHARGE_TIME);
    m.write_u16(t + L::SPEED, L::ENTER_SPEED);
    m.write_u8(t + L::MOVE, 0);
    m.write_u16(t + L::MOVE_TIME, L::MOVE_LIMIT);
    anim::start(m, t, L::S_IDLE);
    set_handler(m, t, H::CHARGE_LOOP);
    charge_loop(m)
}

/// Original: `M5Boss_Charge_06f67e+$2E`.
pub fn charge_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(54);
    let go = touch_move(m, t, None);
    when(m, t, go, H::BARRAGE);
    anim_step(m, t);
    let go = dec16(m, t + L::TIMER);
    when(m, t, go, H::BARRAGE);
    hit_test(m, t);
    Flow::Return
}

/// Rocket burst (more if someone drives the Slug). Original:
/// `M5Boss_Barrage_06f6dc`.
pub fn barrage(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    let ridden = slug_ridden(m, t);
    let cost = if branch(m, ridden) { 96 } else { 106 };
    m.spend(cost);
    let k = ridden as usize;
    let n = by_difficulty(m, t, L::T_BARRAGE[k].0);
    m.write_u8(t + L::COUNT, n as u8);
    let w = by_difficulty(m, t, L::T_BARRAGE[k].1);
    m.write_u16(t + L::TIMER, w);
    let c = m.read_u8(t + L::COUNT) & 0x7F;
    taken(m, c == 0, 12);
    m.write_u8(t + L::COUNT, if c == 0 { 1 } else { c });
    m.write_u8(t + L::MOVE, 3);
    set_handler(m, t, H::BARRAGE_LOOP);
    barrage_loop(m)
}

/// Original: `M5Boss_Barrage_06f6dc+$6A`.
pub fn barrage_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(102);
    contact::touch_players(m, t);
    dispatch(m, t);
    anim_step(m, t);
    let due = dec16(m, t + L::TIMER);
    if taken(m, due, 108) {
        let w = by_difficulty(m, t, L::T_BARRAGE[0].1);
        m.write_u16(t + L::TIMER, w);
        let ridden = slug_ridden(m, t);
        if taken(m, ridden, 48) {
            let w = by_difficulty(m, t, L::T_BARRAGE[1].1);
            m.write_u16(t + L::TIMER, w);
        }
        spawn_rocket(m, t);
        let go = dec8(m, t + L::COUNT);
        when(m, t, go, H::BARRAGE_END);
    }
    let go = bit(m, t + L::FLAGS_13, 0);
    when(m, t, go, H::BARRAGE_END);
    hit_test(m, t);
    Flow::Return
}

/// Original: `M5Boss_BarrageEnd_06f7b8`.
pub fn barrage_end(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    m.write_u8(t + L::MOVE, 4);
    m.write_u16(t + L::TIMER, L::BARRAGE_END);
    set_handler(m, t, H::BARRAGE_END_LOOP);
    barrage_end_loop(m)
}

/// Original: `M5Boss_BarrageEnd_06f7b8+$12`.
pub fn barrage_end_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(86);
    contact::touch_players(m, t);
    dispatch(m, t);
    anim_step(m, t);
    let go = dec16(m, t + L::TIMER);
    when(m, t, go, H::IDLE);
    hit_test(m, t);
    Flow::Return
}

/// Opens the troop hatch. Original: `M5Boss_AttackB_06f7f0`.
pub fn attack_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(124);
    target_c(m, t);
    attack_open(m, t, L::S_ATTACK_B[0], H::ATTACK_B_LOOP);
    attack_b_loop(m)
}

/// Original: `M5Boss_AttackB_06f7f0+$2C`.
pub fn attack_b_loop(m: &mut impl Machine) -> Flow {
    anim_then(m, H::TROOPS)
}

/// Drops soldiers while the troop is unhurt. Original:
/// `M5Boss_AttackBLoop_06f842`.
pub fn troops(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(88);
    let n = by_difficulty(m, t, L::T_TROOPS);
    m.write_u8(t + L::COUNT, n as u8);
    m.write_u16(t + L::TIMER, L::TROOP_WAIT);
    set_handler(m, t, H::TROOPS_LOOP);
    troops_loop(m)
}

/// Original: `M5Boss_AttackBLoop_06f842+$1C`.
pub fn troops_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(74);
    touch_move(m, t, Some(4));
    anim_step(m, t);
    let left = m.read_u8(t + L::COUNT) as i8;
    let hit = m.read_u8(t + L::CREW) == 1;
    if taken(m, hit, 16) && taken(m, left > 0, 16) {
        spawn_jumper(m, t);
    }
    let none = m.read_u8(t + L::COUNT) as i8 <= 0;
    if taken(m, none, 28) {
        let due = dec16(m, t + L::TIMER);
        when(m, t, due, H::ATTACK_B_END);
    }
    let down = bit(m, t + L::FLAGS_13, 0);
    when(m, t, down, H::ATTACK_B_END);
    hit_test(m, t);
    Flow::Return
}

/// Original: `M5Boss_AttackBEnd_06f8c0`.
pub fn attack_b_end(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    sound::play(m, L::SND_HATCH);
    anim::start(m, t, L::S_ATTACK_B[1]);
    set_handler(m, t, H::ATTACK_B_END_LOOP);
    attack_b_end_loop(m)
}

/// Original: `M5Boss_AttackBEnd_06f8c0+$1C`.
pub fn attack_b_end_loop(m: &mut impl Machine) -> Flow {
    anim_then(m, H::IDLE)
}

/// Lowers the grenadier. Original: `M5Boss_AttackC_06f902`.
pub fn attack_c(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(124);
    target_a(m, t);
    attack_open(m, t, L::S_ATTACK_C, H::ATTACK_C_LOOP);
    attack_c_loop(m)
}

/// Original: `M5Boss_AttackC_06f902+$2C`.
pub fn attack_c_loop(m: &mut impl Machine) -> Flow {
    anim_then(m, H::ATTACK_C_HOLD)
}

/// Goes from one point to another with the grenadier hanging until he finishes
/// (`COUNT` = 0); in phase 2 it only gets the hit box back. Original:
/// `M5Boss_AttackCLoop_06f954`.
pub fn attack_c_hold(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u8(t + L::COUNT, 0x7F);
    m.write_u16(t + L::TIMER, L::TROOP_WAIT);
    m.write_u8(t + L::MOVE, 0);
    m.write_u16(t + L::MOVE_TIME, L::MOVE_LIMIT);
    set_handler(m, t, H::ATTACK_C_HOLD_LOOP);
    attack_c_hold_loop(m)
}

/// Original: `M5Boss_AttackCLoop_06f954+$1E`.
pub fn attack_c_hold_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(42);
    let there = touch_move(m, t, None);
    if taken(m, there, 40) {
        m.write_u8(t + L::MOVE, 0);
        m.write_u16(t + L::MOVE_TIME, L::MOVE_LIMIT);
        target_a(m, t);
    }
    anim_step(m, t);
    let last = m.read_u8(t + L::PHASE) as i8 >= 2;
    if taken(m, last, 26) {
        m.write_u32(t + L::HITBOX, L::BOSS_HITBOX);
    } else {
        m.spend(12);
        let none = m.read_u8(t + L::COUNT) == 0;
        if taken(m, none, 28) {
            let due = dec16(m, t + L::TIMER);
            when(m, t, due, H::ATTACK_B_END);
        }
    }
    hit_test_b(m, t);
    Flow::Return
}

/// Shot down: the scene ends and it falls spinning to the right. Original:
/// `M5Boss_Die_06f9ca`.
pub fn die(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(164);
    m.write_u8(L::SCENE_LOADED, 0);
    m.write_u16(t + L::VEL_X, L::DIE_VEL.0);
    m.write_u16(t + L::VEL_Y, L::DIE_VEL.1);
    m.write_u8(t + L::PHASE, 3);
    let c = spawner::install(m, t, L::T_DEBRIS);
    m.write_u16(c + L::ATTR, L::DEBRIS_ATTR);
    anim::start(m, t, L::S_DIE);
    set_handler(m, t, H::DIE_LOOP);
    die_loop(m)
}

/// Original: `M5Boss_Die_06f9ca+$3C`.
pub fn die_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    flag_move(m, t);
    let hit = move_probe(m, t);
    if taken(m, hit, 12) {
        m.write_u16(t + L::VEL_Y, 0);
    }
    let end = x(m, t) >= L::DIE_X;
    if taken(m, end, 44) {
        manual_icons::stop_motion(m, t);
        set_handler(m, t, H::EXPLODE);
    }
    let low = y(m, t) <= L::DIE_Y.0;
    if taken(m, low, 12) {
        m.write_u16(t + L::VEL_Y, L::DIE_VY.0);
    }
    let high = y(m, t) >= L::DIE_Y.1;
    if taken(m, high, 12) {
        m.write_u16(t + L::VEL_Y, L::DIE_VY.1);
    }
    let go = anim_step(m, t);
    when(m, t, go, H::EXPLODE);
    Flow::Return
}

/// Explodes (with X faked as $120 while creating the explosion and the smoke)
/// and signals the end of the mission. Original: `M5Boss_Explode_06fa60`.
pub fn explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(260);
    let saved = m.read_u16(t + L::X);
    m.write_u16(t + L::SAVE, saved);
    m.write_u16(t + L::X, L::EXPLODE_X);
    sound::play(m, L::SND_EXPLODE);
    m.write_u8(L::STAGE_END, 4);
    m.write_u8(L::BOSS_DOWN, 0);
    let c = spawn_here(m, t, H::EXPLOSION_FLASH);
    add16(m, c + L::ATTR, 1);
    tank::smoke_burst(m);
    tank::smoke_burst(m);
    let saved = m.read_u16(t + L::SAVE);
    m.write_u16(t + L::X, saved);
    set_handler(m, t, H::FINISH);
    anim_step(m, t);
    Flow::Return
}

/// Original: `JmpToScheduler_06faba` (and the boss's other `jmp $518`).
pub fn finish(m: &mut impl Machine) -> Flow {
    m.spend(8);
    tasks::finish(m)
}

// --- Parts and rotor
// ------------------------------------------------------------------------

/// Follows the parent $2C lower and inherits its blinking. Original:
/// `M5Boss_FollowParentY2C_070d5a`.
pub fn follow_low(m: &mut impl Memory, t: u32) {
    m.spend(80);
    let p = copy_parent(m, t);
    add16(m, t + L::Y, L::ANIM_DY);
    let lit = bit(m, p + L::FLAGS_5A, 7);
    if taken(m, lit, 16) {
        set_bit(m, t + L::FLAGS_5A, 0);
    }
}

/// Fuselage part. Original: `M5Boss_Part_06fb10`.
pub fn part(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u16(t + L::TIMER_KIND, L::TIMER_KIND_BOSS);
    slug::add_timer(m, t);
    m.write_u8(t + L::PHASE, 0);
    m.write_u8(t + L::LOW, 0);
    part_follow(m)
}

/// Drawing by part and phase. Original: `M5Boss_PartFollow_06fb2e`.
pub fn part_follow(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(120);
    let k = u16::from(m.read_u8(t + L::PART) & 3) * 4 + u16::from(m.read_u8(t + L::PHASE) & 3);
    start_unless_nil(m, t, L::PARTS, k);
    set_handler(m, t, H::PART_LOOP);
    part_loop(m)
}

/// Original: `M5Boss_PartFollow_06fb2e+$36`.
pub fn part_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(124);
    follow_low(m, t);
    anim::step(m, t);
    let p = owner(m, t);
    let low = m.read_u8(p + L::LOW);
    m.write_u8(t + L::LOW, low);
    let ph = m.read_u8(p + L::PHASE);
    let changed = ph != m.read_u8(t + L::PHASE);
    if taken(m, changed, 40) {
        m.write_u8(t + L::PHASE, ph);
        set_handler(m, t, H::PART_FOLLOW);
    }
    let go = boss_part::parent_gone(m, t);
    when(m, t, go, H::GONE);
    Flow::Return
}

/// Original: `M5Boss_Rotor_06fba0`.
pub fn rotor(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u16(t + L::TIMER_KIND, L::TIMER_KIND_BOSS);
    slug::add_timer(m, t);
    rotor_spin(m)
}

/// Original: `M5Boss_Rotor_06fba0+$16`.
pub fn rotor_spin(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    m.write_u16(t + L::TIMER, L::ROTOR_TIME);
    anim::start(m, t, L::S_ROTOR[0]);
    set_handler(m, t, H::ROTOR_LOOP);
    rotor_loop(m)
}

/// With the rotor running releases dust now and then; more often at higher
/// speed. Original: `M5Boss_Rotor_06fba0+$6C`.
fn rotor_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(64);
    let p = owner(m, t);
    let on = m.read_u8(p + L::ROTOR) != 0;
    if taken(m, on, 28) && {
        let due = dec16(m, t + L::TIMER);
        taken(m, due, 60)
    } {
        spawn_here(m, t, H::FX[2]);
        m.write_u16(t + L::TIMER, L::ROTOR_TIME);
    }
    let go = boss_part::parent_gone(m, t);
    when(m, t, go, H::GONE);
    Flow::Return
}

/// Original: `M5Boss_Rotor_06fba0+$2E`.
pub fn rotor_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    follow_low(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 36) {
        anim::start(m, t, L::S_ROTOR[0]);
    }
    let p = owner(m, t);
    let r = m.read_u8(p + L::ROTOR);
    let go = r == 2;
    when(m, t, go, H::ROTOR_A);
    let go = r == 3;
    when(m, t, go, H::ROTOR_B);
    rotor_tail(m, t)
}

/// Original: `M5Boss_RotorA_06fc50`.
pub fn rotor_a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_ROTOR[1]);
    set_handler(m, t, H::ROTOR_A_LOOP);
    rotor_a_loop(m)
}

/// Original: `M5Boss_RotorA_06fc50+$12`.
pub fn rotor_a_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(102);
    follow_low(m, t);
    let go = anim::step(m, t);
    when(m, t, go, H::ROTOR_A);
    let p = owner(m, t);
    let r = m.read_u8(p + L::ROTOR);
    let go = r == 1;
    when(m, t, go, H::ROTOR_SPIN);
    let go = r == 3;
    when(m, t, go, H::ROTOR_B);
    add16(m, t + L::TIMER, L::ROTOR_DRAIN[0].wrapping_neg());
    rotor_tail(m, t)
}

/// Original: `M5Boss_RotorB_06fca2`.
pub fn rotor_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_ROTOR[1]);
    set_handler(m, t, H::ROTOR_B_LOOP);
    rotor_b_loop(m)
}

/// Original: `M5Boss_RotorB_06fca2+$12`.
pub fn rotor_b_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(102);
    follow_low(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 36) {
        anim::start(m, t, L::S_ROTOR[1]);
    }
    let p = owner(m, t);
    let r = m.read_u8(p + L::ROTOR);
    let go = r == 1;
    when(m, t, go, H::ROTOR_SPIN);
    let go = r == 2;
    when(m, t, go, H::ROTOR_A);
    add16(m, t + L::TIMER, L::ROTOR_DRAIN[1].wrapping_neg());
    rotor_tail(m, t)
}

// --- Bombs, missiles and shells
// ---------------------------------------------------------------

/// Bomb in the hatch: its own health (three quarters and a quarter). Original:
/// `M5Boss_Bomb_06fcfa`.
pub fn bomb(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(308);
    sound::play(m, L::SND_BOMB);
    set_bit(m, t + L::FLAGS_6B, 4);
    let hp = by_difficulty(m, t, L::T_BOMB_HP);
    m.write_u16(t + L::HP, hp);
    let step = hp >> 2;
    m.write_u16(t + L::HP_STEP, step);
    m.write_u16(t + L::HP_NEXT, hp.wrapping_sub(step));
    anim::alloc_entry(m, t, L::BOMB_GFX);
    m.write_u16(t + L::TIMER_KIND, L::TIMER_KIND_BOSS);
    slug::add_timer(m, t);
    for f in [L::OFFSET[0], L::OFFSET[1], L::FX_BITS] {
        m.write_u8(t + f, 0);
    }
    let k = side_low(m, t);
    start_unless_nil(m, t, L::S_BOMB, k);
    set_handler(m, t, H::BOMB_LOOP);
    bomb_loop(m)
}

/// Attached to the parent until its animation ends; then falls (or, in attack
/// 4, leaves as a shell). Original: `M5Boss_Bomb_06fcfa+$84`.
pub fn bomb_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(172);
    let p = owner(m, t);
    let dx = sext(m.read_u8(t + L::OFFSET[0]));
    let dy = sext(m.read_u8(t + L::OFFSET[1]));
    let px = m.read_u16(p + L::X).wrapping_add(dx);
    let py = m.read_u16(p + L::Y).wrapping_add(dy).wrapping_add(L::ANIM_DY);
    m.write_u16(t + L::X, px);
    m.write_u16(t + L::Y, py);
    let a = m.read_u16(p + L::ATTR).wrapping_sub(2);
    m.write_u16(t + L::ATTR, a);
    let done = anim::step(m, t);
    if taken(m, done, 96) {
        set_handler(m, t, H::BOMB_FALL);
        let shell = m.read_u8(t + L::ATTACK) >= 4;
        when(m, t, shell, H::SHELL);
        layer(m, t, 0x8000, 0x1C);
    }
    Flow::Return
}

/// Falls along a path by attack and side. Original: `M5Boss_BombFall_06fde8`.
pub fn bomb_fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(268);
    manual_icons::stop_motion(m, t);
    let sp = by_difficulty(m, t, L::T_BOMB_SPEED);
    m.write_u16(t + L::SPEED, sp);
    let left = m.read_u8(t + L::ANGLE) != 0;
    taken(m, left, 4);
    taken(m, left, 20);
    m.write_u16(t + L::VEL_X, if left { sp.wrapping_neg() } else { sp });
    let k = u32::from(m.read_u8(t + L::ATTACK) & 3);
    let s = m.read_u32(L::BOMB_PATHS[left as usize] + k * 4);
    m.write_u32(t + L::SCRIPT, s);
    m.write_u16(t + L::MOVE_TIME, 0);
    m.write_u8(t + L::DIST_FRAC, 0);
    anim::start(m, t, L::S_SHELL);
    set_handler(m, t, H::BOMB_FALL_LOOP);
    bomb_fall_loop(m)
}

/// Original: `M5Boss_BombFall_06fde8+$62`.
pub fn bomb_fall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    path_script::step(m, t);
    let d = u16::from(m.read_u8(t + L::ANGLE) >> 3);
    m.write_u16(t + L::DIR, d);
    anim::step(m, t);
    proj_tail(m, t)
}

/// Common to the projectiles: attacks, hits that lower the phase (and graphic),
/// death and leaving the screen. Original: `M5Boss_BombFall_06fde8+$7C`.
pub fn proj_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(120);
    hits::run_attack_list(m, t);
    let go = bit(m, t + L::FLAGS_13, 1);
    when(m, t, go, H::PROJ_EXPLODE);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 40) {
        clear_bit(m, t + L::FLAGS_13, 3);
        let n = m.read_u16(t + L::HP_NEXT);
        let phase = n >= m.read_u16(t + L::HP);
        if taken(m, phase, 126) {
            let step = m.read_u16(t + L::HP_STEP);
            m.write_u16(t + L::HP_NEXT, n.wrapping_sub(step));
            video::release_task_entries(m, t);
            let ph = m.read_u8(t + L::PHASE).wrapping_add(1);
            m.write_u8(t + L::PHASE, ph);
            let gfx = m.read_u16(L::BOMB_GFX_BY_PHASE + u32::from(ph & 7) * 2);
            anim::alloc_entry(m, t, gfx);
        }
    }
    let go = fort::dead(m, t);
    when(m, t, go, H::PROJ_EXPLODE);
    let go = items::out_of_view_seen(m, t, Some(L::BOMB_BOX));
    when(m, t, go, H::FREE);
    Flow::Return
}

fn below_floor(m: &mut impl Memory, t: u32) -> bool {
    y(m, t) <= L::PROJ_FLOOR_Y
}

/// Original: `M5Boss_BombBounce_06fef0`.
pub fn bomb_bounce(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::ACC_Y, L::BOUNCE_AY);
    set_handler(m, t, H::BOMB_BOUNCE_LOOP);
    bomb_bounce_loop(m)
}

/// Original: `M5Boss_BombBounce_06fef0+$12`.
pub fn bomb_bounce_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(74);
    flag_move(m, t);
    let go = move_land(m, t);
    when(m, t, go, H::PROJ_EXPLODE);
    anim::step(m, t);
    let go = below_floor(m, t);
    when(m, t, go, H::PROJ_EXPLODE);
    proj_tail(m, t)
}

/// Original: `M5Boss_Missile_06ff32`.
pub fn missile(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, H::MISSILE_LOOP);
    missile_loop(m)
}

/// Flies straight until a player is within ±$40. Original:
/// `M5Boss_Missile_06ff32+$06`.
pub fn missile_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(106);
    flag_move(m, t);
    move_probe(m, t);
    anim::step(m, t);
    let (_, v) = tasks::pick_random_alive(m);
    let d = x(m, t).wrapping_sub(x(m, v));
    if taken(m, d <= L::HOME_RANGE, 8) && taken(m, d >= -L::HOME_RANGE, 28) {
        set_handler(m, t, H::MISSILE_HOME);
    }
    proj_tail(m, t)
}

/// Original: `M5Boss_MissileHome_06ff72`.
pub fn missile_home(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + L::ACC_Y, L::HOME_AY);
    set_handler(m, t, H::MISSILE_HOME_LOOP);
    missile_home_loop(m)
}

/// Falls, turning the drawing with the speed. Original:
/// `M5Boss_MissileHome_06ff72+$0C`.
pub fn missile_home_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(74);
    flag_move(m, t);
    let landed = move_land(m, t);
    if taken(m, landed, 38) {
        set_handler(m, t, H::PROJ_EXPLODE);
    } else {
        m.spend(92);
        let vx = ((m.read_u16(t + L::VEL_X) as i16) >> 4) as u16;
        let vy = ((m.read_u16(t + L::VEL_Y) as i16) >> 4) as u16;
        let a = banner::atan2(m, vx, vy);
        m.write_u16(t + L::DIR, u16::from(a >> 3));
    }
    anim::step(m, t);
    let go = below_floor(m, t);
    when(m, t, go, H::PROJ_EXPLODE);
    proj_tail(m, t)
}

/// Shell in a parabola. Original: `M5Boss_Shell_06ffca`.
pub fn shell(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(192);
    let r = (rng::next_regs(m) & 0x20) + 0x10;
    m.write_u16(t + L::TARGET[1], r);
    let left = m.read_u8(t + L::ANGLE) != 0;
    taken(m, left, 4);
    m.write_u16(t + L::VEL_X, if left { L::SHELL_VX.wrapping_neg() } else { L::SHELL_VX });
    let d = u16::from(m.read_u8(t + L::ANGLE) >> 3);
    m.write_u16(t + L::DIR, d);
    m.write_u16(t + L::VEL_Y, L::SHELL_VY);
    anim::start(m, t, L::S_SHELL);
    set_handler(m, t, H::SHELL_LOOP);
    shell_loop(m)
}

/// Original: `M5Boss_Shell_06ffca+$4C`.
pub fn shell_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(74);
    flag_move(m, t);
    let go = move_land(m, t);
    when(m, t, go, H::SHELL_FALL);
    anim::step(m, t);
    let go = below_floor(m, t);
    when(m, t, go, H::SHELL_FALL);
    proj_tail(m, t)
}

/// Rolls along the ground at 16 times the speed. Original:
/// `M5Boss_ShellFall_070046`.
pub fn shell_fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(90);
    m.write_u16(t + L::VEL_Y, 0);
    m.write_u16(t + L::ACC_Y, 0);
    let vx = m.read_u16(t + L::VEL_X) << 4;
    m.write_u16(t + L::VEL_X, vx);
    set_handler(m, t, H::SHELL_FALL_LOOP);
    shell_fall_loop(m)
}

/// Original: `M5Boss_ShellFall_070046+$18`.
pub fn shell_fall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(58);
    flag_move(m, t);
    move_probe(m, t);
    anim::step(m, t);
    proj_tail(m, t)
}

/// Original: `M5Boss_ProjExplode_070074`.
pub fn proj_explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(132);
    layer(m, t, 0x4000, 0);
    sound::play(m, L::SND_PROJ_EXPLODE);
    spawn_here(m, t, H::EXPLOSION_FLASH);
    tasks::finish(m)
}

// --- Efectos -----------------------------------------------------------------------------------

/// Glint attached to the parent, lit by bit `k` of its `FX_BITS`. Original:
/// `M5Boss_Fx2D78E8_0700ae` / `M5Boss_Fx2D6FCC_07010e`.
pub fn fx_bit(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::alloc_entry(m, t, L::FX_GFX);
    anim::start(m, t, L::S_FX_BASE);
    set_handler(m, t, H::FX_BIT_LOOP[k]);
    fx_bit_loop(m, k)
}

/// Original: `M5Boss_Fx2D78E8_0700ae+$1C` / `M5Boss_Fx2D6FCC_07010e+$1C`.
pub fn fx_bit_loop(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(104);
    let p = copy_parent(m, t);
    let d = m.read_u16(p + L::DIR);
    m.write_u16(t + L::DIR, d);
    let b = m.read_u8(p + L::FX_BITS);
    m.write_u8(t + L::FX_BITS, b);
    let done = anim::step(m, t);
    if taken(m, done, 16) && taken(m, b & 1 << k != 0, 36) {
        anim::start(m, t, L::S_FX_BITS[k]);
    }
    let go = boss_part::parent_gone(m, t);
    when(m, t, go, H::GONE);
    Flow::Return
}

/// Sparks of the bomb's trail (one every four frames while the parent does not
/// report). Original: `M5Boss_SparkBurst_07016e`.
pub fn spark_burst(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    let k = rng::next_regs(m) as u8 & 7;
    m.write_u8(t + L::SPARK, k);
    m.write_u16(t + L::TIMER, 0);
    set_handler(m, t, H::SPARK_BURST_LOOP);
    spark_burst_loop(m)
}

/// Original: `M5Boss_SparkBurst_07016e+$18`.
pub fn spark_burst_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    let p = owner(m, t);
    let on = m.read_u8(p + L::FLAG_20) == 0;
    if taken(m, on, 28) {
        let n = m.read_u16(t + L::TIMER).wrapping_add(1) & 3;
        m.write_u16(t + L::TIMER, n);
        if taken(m, n == 0, 222) {
            let p = copy_parent(m, t);
            let d = m.read_u16(p + L::DIR);
            m.write_u16(t + L::DIR, d);
            let at = L::SPARK_OFFSETS + u32::from(d & 0x1F) * 4;
            let dx = m.read_u16(at);
            let dy = m.read_u16(at + 2).wrapping_add(4);
            add16(m, t + L::X, dx);
            add16(m, t + L::Y, dy);
            let (c, _) = tasks::spawn_last(m, H::SPARK, t);
            anim::copy_sprite_pos(m, t, c);
            let s = m.read_u8(t + L::SPARK);
            m.write_u8(c + L::SPARK, s);
            let d = m.read_u16(t + L::DIR);
            m.write_u16(c + L::DIR, d);
        }
    }
    let go = boss_part::parent_gone(m, t);
    when(m, t, go, H::FREE);
    let p = owner(m, t);
    let go = m.read_u32(p + T::HANDLER) == H::BOMB_BOUNCE;
    when(m, t, go, H::FREE);
    Flow::Return
}

/// Spark backwards. Original: `M5Boss_Spark_07020e`.
pub fn spark(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(308);
    let i = u32::from(m.read_u16(t + L::DIR) << 4);
    let c = m.read_u16(L::COS + i) << 2;
    let s = m.read_u16(L::SIN + i) << 2;
    m.write_u16(t + L::VEL_X, c.wrapping_neg());
    m.write_u16(t + L::VEL_Y, s.wrapping_neg());
    add16(m, t + L::Y, 0xFFF8);
    let k = u32::from(m.read_u8(t + L::SPARK) & 7);
    let gfx = m.read_u16(L::SPARK_GFX + k * 2);
    anim::alloc_entry(m, t, gfx);
    m.write_u16(t + L::TIMER, L::SPARK_TIME);
    anim::start(m, t, L::S_SPARK);
    set_handler(m, t, H::SPARK_LOOP);
    spark_loop(m)
}

/// Original: `M5Boss_Spark_07020e+$60`.
pub fn spark_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    move_probe(m, t);
    anim::step(m, t);
    let go = dec16(m, t + L::TIMER);
    when(m, t, go, H::SPARK_END);
    Flow::Return
}

/// Original: `M5Boss_SparkEnd_070290`.
pub fn spark_end(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    set_handler(m, t, H::SPARK_END_LOOP);
    anim_then_gone(m)
}

/// Animates and is removed at the end. Original: `M5Boss_SparkEnd_070290+$06`
/// (and the loops of `$0708F4`).
pub fn anim_then_gone(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let go = anim::step(m, t);
    when(m, t, go, H::GONE);
    Flow::Return
}

/// Follows the parent with its priority plus `+$86`. Original:
/// `M5Boss_FollowParentPrio_070d9c`.
pub fn follow_prio(m: &mut impl Memory, t: u32) {
    m.spend(112);
    let p = owner(m, t);
    let a = sext(m.read_u8(t + L::OFFSET[2])).wrapping_add(m.read_u16(p + L::ATTR));
    m.write_u16(t + L::ATTR, a);
    for f in [L::X, L::Y] {
        let v = m.read_u16(p + f);
        m.write_u16(t + f, v);
    }
}

/// Flash (`k` = 0 with sound). Original: `M5Boss_Fx2D82BA_0702a8` /
/// `M5Boss_Fx2D8320_0702e4`.
pub fn flash(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 0 { 104 } else { 94 });
    if k == 0 {
        sound::play(m, L::SND_FLASH);
    }
    anim::alloc_entry(m, t, L::FX_GFX);
    anim::start(m, t, L::S_FLASH[k]);
    set_handler(m, t, H::FLASH_LOOP);
    flash_loop(m)
}

/// Original: `M5Boss_Fx2D82BA_0702a8+$26`.
pub fn flash_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    follow_prio(m, t);
    anim_then_gone(m)
}

/// Effect attached to the parent ($2C lower). Original:
/// `M5Boss_Fx2D8770_070878` / `M5Boss_Fx2D87AE_0708b2`.
pub fn fx(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 0 { 84 } else { 94 });
    anim::start(m, t, L::S_FX[k]);
    anim::alloc_entry(m, t, L::FX_GFX);
    set_handler(m, t, H::FX_LOOP[0]);
    fx_loop(m)
}

/// Original: `M5Boss_Fx2D8770_070878+$1C`.
pub fn fx_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    copy_parent(m, t);
    add16(m, t + L::Y, L::ANIM_DY);
    anim_then_gone(m)
}

/// Rotor dust. Original: `M5Boss_Fx2D87D8_0708c0`.
pub fn fx_dust(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::alloc_entry(m, t, L::FX_SMALL_GFX);
    anim::start(m, t, L::S_FX[2]);
    set_handler(m, t, H::FX_LOOP[1]);
    fx_dust_loop(m)
}

/// Original: `M5Boss_Fx2D87D8_0708c0+$1C`.
pub fn fx_dust_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    copy_parent(m, t);
    anim_then_gone(m)
}

/// Loose effect (`k` = 1 follows the scenery). Original:
/// `M5Boss_Fx2DD8B6_0708f4` / `M5Boss_Fx2DD944_070922`.
pub fn fx_free(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::alloc_entry(m, t, L::FX_GFX);
    anim::start(m, t, L::S_FX_FREE[k]);
    set_handler(m, t, H::FX_FREE_LOOP[k]);
    if k == 0 { anim_then_gone(m) } else { fx_scene_loop(m) }
}

/// Original: `M5Boss_Fx2DD944_070922+$1C`.
pub fn fx_scene_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    platforms::move_with_scene(m, t);
    anim_then_gone(m)
}

// --- Troops ----------------------------------------------------------------------------------------

/// Stands at the hatch (by the parent's `+$85`). Original:
/// `M5Boss_CopyParentPos_070d1e`.
pub fn crew_pos(m: &mut impl Memory, t: u32) {
    m.spend(196);
    let p = owner(m, t);
    for f in [L::X, L::Y] {
        let v = m.read_u16(p + f);
        m.write_u16(t + f, v);
    }
    for f in L::SUB {
        let v = m.read_u8(p + f);
        m.write_u8(t + f, v);
    }
    let a = m.read_u16(p + L::ATTR);
    m.write_u16(t + L::ATTR, a);
    let dy = sext(m.read_u8(p + L::OFFSET[1])).wrapping_add(0x2E);
    add16(m, t + L::Y, dy);
    add16(m, t + L::X, 0xFFDD);
    add16(m, t + L::ATTR, 2);
}

/// Hatch soldier. Original: `M5Boss_Soldier_0702fc`.
pub fn soldier(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let (_, v) = tasks::pick_random_alive(m);
    m.write_u32(t + L::VICTIM, v);
    human_death::set_gfx(m, t, L::SOLDIER_GFX);
    soldier_walk(m)
}

/// Original: `M5Boss_SoldierWalk_07030c`.
pub fn soldier_walk(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    let n = by_difficulty(m, t, L::T_WALK);
    m.write_u16(t + L::TIMER, n);
    anim::start(m, t, L::S_SOLDIER[0]);
    set_handler(m, t, H::SOLDIER_WALK_LOOP);
    soldier_walk_loop(m)
}

/// Original: `M5Boss_SoldierWalk_07030c+$22`.
pub fn soldier_walk_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(70);
    crew_pos(m, t);
    anim::step(m, t);
    let go = dec16(m, t + L::TIMER);
    when(m, t, go, H::SOLDIER_ACQUIRE);
    soldier_tail(m, t)
}

/// Original: `M5Boss_SoldierWalk_07030c+$44`.
pub fn soldier_turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::FACING, f ^ 1);
    anim::start(m, t, L::S_SOLDIER[1]);
    set_handler(m, t, H::SOLDIER_TURN_LOOP);
    soldier_turn_loop(m)
}

/// Original: `M5Boss_SoldierWalk_07030c+$5C`.
pub fn soldier_turn_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(42);
    crew_pos(m, t);
    let go = anim::step(m, t);
    when(m, t, go, H::SOLDIER_AIM);
    soldier_tail(m, t)
}

/// Picks a player and turns if they are not in front. Original:
/// `M5Boss_SoldierAcquire_070380`.
pub fn soldier_acquire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let (_, v) = tasks::pick_random_alive(m);
    m.write_u32(t + L::VICTIM, v);
    let ahead = pickup::player_ahead_timed(m, t, v);
    if branch(m, !ahead) {
        return soldier_turn(m);
    }
    soldier_aim(m)
}

/// Aims by distance (4 elevations). Original: `M5Boss_SoldierAim_070392`.
pub fn soldier_aim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(144);
    let v = m.read_u32(t + L::VICTIM);
    let mut d = x(m, v).wrapping_sub(x(m, t));
    if taken(m, d <= 0, 4) {
        d = d.wrapping_neg();
    }
    for (i, &r) in L::AIM_RANGES.iter().enumerate() {
        if branch(m, d < r) {
            break;
        }
        m.spend(if i < 2 { 12 } else { 4 });
    }
    let k = L::AIM_RANGES.iter().take_while(|&&r| d >= r).count() as u8;
    m.write_u8(t + L::SAVE, k + L::AIM_BASE);
    anim::start(m, t, L::S_SOLDIER[2]);
    set_handler(m, t, H::SOLDIER_AIM_LOOP);
    soldier_aim_loop(m)
}

/// Fires and takes one from the parent's count. Original:
/// `M5Boss_SoldierAim_070392+$56`.
pub fn soldier_aim_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(42);
    crew_pos(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 72) {
        set_handler(m, t, H::SOLDIER_WALK);
        let p = owner(m, t);
        let last = dec8(m, p + L::COUNT);
        when(m, t, last, H::SOLDIER_FIRE);
    }
    soldier_tail(m, t)
}

/// Original: `M5Boss_SoldierFire_070418`.
pub fn soldier_fire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_SOLDIER[0]);
    set_handler(m, t, H::SOLDIER_FIRE_LOOP);
    soldier_fire_loop(m)
}

/// Original: `M5Boss_SoldierFire_070418+$12`.
pub fn soldier_fire_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(42);
    crew_pos(m, t);
    anim::step(m, t);
    soldier_tail(m, t)
}

/// Soldier who jumps out of the hatch. Original:
/// `M5Boss_SoldierFire_070418+$20`.
pub fn soldier_jump(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    human_death::set_gfx(m, t, L::SOLDIER_GFX);
    anim::start(m, t, L::S_SOLDIER[3]);
    set_handler(m, t, H::SOLDIER_JUMP_LOOP);
    soldier_jump_loop(m)
}

/// Original: `M5Boss_SoldierFire_070418+$38`.
pub fn soldier_jump_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(42);
    crew_pos(m, t);
    let go = anim::step(m, t);
    when(m, t, go, H::SOLDIER_LAND);
    soldier_tail(m, t)
}

/// Original: `M5Boss_SoldierDie_070468`.
pub fn soldier_land(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_SOLDIER[4]);
    set_handler(m, t, H::SOLDIER_LAND_LOOP);
    soldier_land_loop(m)
}

/// Original: `M5Boss_SoldierDie_070468+$12`.
pub fn soldier_land_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(42);
    crew_pos(m, t);
    let go = anim::step(m, t);
    when(m, t, go, H::SOLDIER_ACQUIRE);
    soldier_tail(m, t)
}

/// Hit: tells the parent (troop hurt), passes in front and dies; otherwise,
/// [`wait_parent`]. Original: `M5Boss_SoldierDie_070468+$2A`.
pub fn soldier_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(16);
    let hit = fort::hit_side(m, t).is_some();
    if !taken(m, hit, 140) {
        wait_parent(m, t);
        return Flow::Return;
    }
    let p = owner(m, t);
    m.write_u8(p + L::CREW, 1);
    layer(m, t, 0x8000, 0x1C);
    let p = owner(m, t);
    dec8(m, p + L::COUNT);
    soldier::check_death(m, t);
    Flow::Return
}

/// Withdraws if the parent orders it or is gone. Original:
/// `M5Boss_SoldierWaitParent_0704cc`.
pub fn wait_parent(m: &mut impl Memory, t: u32) {
    m.spend(64);
    let p = owner(m, t);
    let go = m.read_u8(p + L::CREW) == 2;
    when(m, t, go, H::DISMISSED);
    let go = boss_part::parent_gone(m, t);
    when(m, t, go, H::DISMISSED);
}

/// Hangs from the parent (by its `+$85`). Original:
/// `M5Boss_FollowParent85_070d7c`.
pub fn hang_pos(m: &mut impl Memory, t: u32) {
    m.spend(96);
    let p = copy_parent(m, t);
    let dy = sext(m.read_u8(p + L::OFFSET[1])).wrapping_add(0x35);
    add16(m, t + L::Y, dy);
    add16(m, t + L::X, 0xFFF0);
    add16(m, t + L::ATTR, 2);
}

/// Hanging grenadier. Original: `M5Boss_Grenadier_0704fa`.
pub fn grenadier(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    anim::alloc_entry(m, t, L::GREN_GFX);
    m.write_u16(t + L::DIR, 2);
    gren_acquire(m)
}

/// Original: `M5Boss_GrenadierAcquire_07050a`.
pub fn gren_acquire(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    let (_, v) = tasks::pick_random_alive(m);
    m.write_u32(t + L::VICTIM, v);
    let n = by_difficulty(m, t, L::T_GREN_WAIT);
    m.write_u16(t + L::TIMER, n);
    gren_idle(m)
}

/// Original: `M5Boss_GrenadierIdle_070524`.
pub fn gren_idle(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::S_GREN);
    set_handler(m, t, H::GREN_IDLE_LOOP);
    gren_idle_loop(m)
}

/// Waits (if the parent does not hold it) and turns the body one step per frame
/// towards the player. Original: `M5Boss_GrenadierIdle_070524+$12`.
pub fn gren_idle_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(198);
    hang_pos(m, t);
    anim::step(m, t);
    let free = m.read_u8(t + L::HOLD) == 0;
    if taken(m, free, 28) && {
        let due = dec16(m, t + L::TIMER);
        taken(m, due, 44)
    } {
        set_handler(m, t, H::GREN_COUNT);
        let ready = m.read_u8(t + L::COUNT) as i8 <= 0;
        when(m, t, ready, H::GREN_THROW);
    }
    let v = m.read_u32(t + L::VICTIM);
    let dx = m.read_u16(v + L::X).wrapping_sub(m.read_u16(t + L::X)).wrapping_add(0x20);
    let dy = m.read_u16(v + L::Y).wrapping_sub(m.read_u16(t + L::Y));
    let a = banner::atan2(m, dx, dy);
    m.spend(scale_index_cycles(u16::from(a)));
    let want = scale_index(u16::from(a));
    m.write_u16(t + L::DIR_WANT, want);
    let cur = m.read_u16(t + L::DIR);
    if taken(m, want != cur, 12) {
        if !branch(m, want < cur) {
            m.spend(4);
        }
        add16(m, t + L::DIR, if want < cur { 0xFFFF } else { 1 });
    }
    gren_guard(m, t)
}

/// Original: `M5Boss_GrenadierCount_0705b2`.
pub fn gren_count(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    let n = by_difficulty(m, t, L::T_GREN_COUNT);
    m.write_u8(t + L::COUNT, n as u8);
    gren_throw(m)
}

/// Original: `M5Boss_GrenadierThrow_0705c2`.
pub fn gren_throw(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(166);
    let (_, v) = tasks::pick_random_alive(m);
    m.write_u32(t + L::VICTIM, v);
    let n = by_difficulty(m, t, L::T_GREN_THROW);
    m.write_u16(t + L::TIMER, n);
    let k = m.read_u16(t + L::DIR) >> 1;
    start_unless_nil(m, t, L::S_GREN_THROW, k);
    set_handler(m, t, H::GREN_THROW_LOOP);
    gren_throw_loop(m)
}

/// Throws; when the round is over, tells the parent (`COUNT` = 0). Original:
/// `M5Boss_GrenadierThrow_0705c2+$42`.
pub fn gren_throw_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(42);
    hang_pos(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 56) {
        set_handler(m, t, H::GREN_IDLE);
        let last = dec8(m, t + L::COUNT);
        if taken(m, last, 56) {
            set_handler(m, t, H::GREN_ACQUIRE);
            let p = owner(m, t);
            m.write_u8(p + L::COUNT, 0);
        }
    }
    gren_guard_b(m, t)
}

/// Original: `M5Boss_GrenadierHurt_070638`.
pub fn gren_hurt(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    add16(m, t + L::TIMER, L::GREN_HURT_TIME.wrapping_neg());
    anim::start(m, t, L::S_GREN_HURT);
    set_handler(m, t, H::GREN_HURT_LOOP);
    gren_hurt_loop(m)
}

/// Original: `M5Boss_GrenadierHurt_070638+$18`.
pub fn gren_hurt_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    hang_pos(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 44) {
        clear_bit(m, t + L::FLAGS_13, 3);
        set_handler(m, t, H::GREN_IDLE);
    }
    let p = owner(m, t);
    let go = m.read_u8(p + L::CREW) == 2;
    when(m, t, go, H::DISMISSED);
    let p = owner(m, t);
    let go = bit(m, p + L::FLAGS_13, 0);
    when(m, t, go, H::GREN_FALL);
    Flow::Return
}

/// With the boss down, the grenadier is thrown off and calls the light plane.
/// Original: `M5Boss_Grenade_070694`.
pub fn gren_fall(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(280);
    m.write_u8(t + L::FLAG_21, 0);
    layer(m, t, 0xD000, 0x18);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    m.write_u16(t + L::VEL_X, 0xF800);
    m.write_u16(t + L::ACC_X, 0x40);
    m.write_u16(t + L::VEL_Y, 0x200);
    m.write_u16(t + L::ACC_Y, 0xFFC0);
    anim::alloc_entry(m, t, L::GREN_GFX);
    set_bit(m, t + L::FLAGS_12, 6);
    spawn_here(m, t, H::CARRIER);
    anim::start(m, t, L::S_GREN_FALL[0]);
    set_handler(m, t, H::GREN_FALL_LOOP);
    gren_fall_loop(m)
}

/// Original: `M5Boss_Grenade_070694+$6E`.
pub fn gren_fall_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    flag_move(m, t);
    let go = move_land(m, t);
    when(m, t, go, H::GREN_BOUNCE);
    anim::step(m, t);
    let slow = m.read_u16(t + L::VEL_X) as i16 >= -0x80;
    if taken(m, slow, 12) {
        m.write_u16(t + L::ACC_X, 0);
    }
    let go = m.read_u8(t + L::FLAG_21) != 0;
    when(m, t, go, H::GREN_REST);
    Flow::Return
}

/// Original: `M5Boss_GrenadeBounce_07073c`.
pub fn gren_bounce(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(104);
    manual_icons::stop_motion(m, t);
    m.write_u16(t + L::VEL_Y, 0x21C);
    m.write_u16(t + L::ACC_Y, 0xFFDC);
    anim::start(m, t, L::S_GREN_FALL[1]);
    set_handler(m, t, H::GREN_BOUNCE_LOOP);
    gren_bounce_loop(m)
}

/// On touching ground stays on it (and frees the scene). Original:
/// `M5Boss_GrenadeBounce_07073c+$24`.
pub fn gren_bounce_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let landed = move_land(m, t);
    if taken(m, landed, 96) {
        m.write_u8(L::SCENE_BUSY, 0);
        anim::start(m, t, L::S_GREN_FALL[2]);
        set_handler(m, t, H::GREN_LANDED_LOOP);
        platforms::move_with_scene(m, t);
    }
    gren_landed_tail(m, t)
}

fn gren_landed_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(44);
    anim::step(m, t);
    let go = m.read_u8(t + L::FLAG_21) != 0;
    when(m, t, go, H::GREN_REST);
    Flow::Return
}

/// Original: `M5Boss_GrenadeBounce_07073c+$46`.
pub fn gren_landed_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    platforms::move_with_scene(m, t);
    gren_landed_tail(m, t)
}

/// Waits for the light plane to take him away. Original:
/// `M5Boss_GrenadeRest_07079e`.
pub fn gren_rest(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    m.write_u8(L::SCENE_BUSY, 0);
    manual_icons::stop_motion(m, t);
    set_handler(m, t, H::GREN_REST_LOOP);
    gren_rest_loop(m)
}

/// Original: `M5Boss_GrenadeRest_07079e+$12`.
pub fn gren_rest_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    platforms::move_with_scene(m, t);
    let go = m.read_u8(t + L::FLAG_21) != 1;
    when(m, t, go, H::GREN_GONE);
    Flow::Return
}

/// Withdrawal or hit of the grenadier while waiting. Original:
/// `M5Boss_GrenadeHit_0707d0`.
pub fn gren_guard(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(96);
    let p = owner(m, t);
    let go = m.read_u8(p + L::CREW) == 2;
    when(m, t, go, H::DISMISSED);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 56) {
        clear_bit(m, t + L::FLAGS_13, 0);
        m.write_u16(t + L::HP, 1);
        set_handler(m, t, H::GREN_HURT);
    }
    let p = owner(m, t);
    let go = bit(m, p + L::FLAGS_13, 0);
    when(m, t, go, H::GREN_FALL);
    Flow::Return
}

/// Like [`gren_guard`] while throwing (a hit does not interrupt him). Original:
/// `M5Boss_GrenadeHitB_070816`.
pub fn gren_guard_b(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(96);
    let p = owner(m, t);
    let go = m.read_u8(p + L::CREW) == 2;
    when(m, t, go, H::DISMISSED);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 44) {
        clear_bit(m, t + L::FLAGS_13, 3);
        clear_bit(m, t + L::FLAGS_13, 0);
        m.write_u16(t + L::HP, 1);
    }
    let p = owner(m, t);
    let go = bit(m, p + L::FLAGS_13, 0);
    when(m, t, go, H::GREN_FALL);
    Flow::Return
}

// --- Rocket --------------------------------------------------------------------------------------

/// Rocket explosion. Original: `M5Boss_GrenadeExplode_07085c`.
pub fn rocket_explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(62);
    sound::play(m, L::SND_GREN_EXPLODE);
    video::release_task_entries(m, t);
    m.write_u32(t + L::HITBOX, L::NO_HITBOX);
    explosion::start(m, 5)
}

/// Rocket of the burst. Original: `M5Boss_Rocket_070956`.
pub fn rocket(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(224);
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::FACING, f ^ 1);
    m.write_u16(t + L::VEL_X, 0xFE00);
    m.write_u16(t + L::HP, L::ROCKET_HP);
    anim::alloc_entry(m, t, L::ROCKET_GFX[0]);
    anim::alloc_entry(m, t, L::ROCKET_GFX[1]);
    set_bit(m, t + L::FLAGS_6B, 4);
    layer(m, t, 0xD000, 0x14);
    anim::start(m, t, L::S_ROCKET);
    m.write_u16(t + L::ACC_Y, 0xFFC0);
    set_handler(m, t, H::ROCKET_LOOP);
    rocket_loop(m)
}

/// Original: `M5Boss_Rocket_070956+$5A`.
pub fn rocket_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    flag_move(m, t);
    let go = move_stop(m, t);
    when(m, t, go, H::ROCKET_JITTER);
    rocket_tail(m, t)
}

/// Flame alternating every two frames; hits and leaving the screen (quirk: the
/// side of the hit is checked and ignored). Original:
/// `M5Boss_Rocket_070956+$70`.
pub fn rocket_tail(m: &mut impl Machine, t: u32) -> Flow {
    m.spend(164);
    let k = (m.read_u8(L::FRAME_COUNTER) & 2 != 0) as usize;
    let cost = if branch(m, k != 0) { 12 } else { 22 };
    m.spend(cost);
    let f = m.read_u16(t + L::ANIM_FRAMES[k]);
    m.write_u16(t + L::ANIM_FRAME, f);
    anim::step(m, t);
    hits::run_attack_list(m, t);
    let go = bit(m, t + L::FLAGS_13, 1);
    when(m, t, go, H::ROCKET_EXPLODE);
    fort::hit_side(m, t);
    clear_bit(m, t + L::FLAGS_13, 3);
    let go = fort::dead(m, t);
    when(m, t, go, H::ROCKET_EXPLODE);
    let go = items::out_of_view(m, t, None);
    when(m, t, go, H::GONE);
    Flow::Return
}

/// Original: `M5Boss_RocketGround_070a32`.
pub fn rocket_ground(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    m.write_u16(t + L::ACC_Y, 0);
    m.write_u16(t + L::VEL_Y, 0);
    set_handler(m, t, H::ROCKET_GROUND_LOOP);
    rocket_ground_loop(m)
}

/// Quirk: in the air it walks on the ground and on the ground it falls (the
/// reverse of what you would expect, like the original). Original:
/// `M5Boss_RocketGround_070a32+$0E`.
pub fn rocket_ground_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(42);
    flag_move(m, t);
    let air = collision::probe_floor_here(m);
    if taken(m, air, 26) {
        player_ground::move_ground(m, t);
    } else {
        m.spend(16);
        collision::fall(m, t);
    }
    rocket_tail(m, t)
}

/// Random bounce. Original: `M5Boss_RocketJitter_070a64`.
pub fn rocket_jitter(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(132);
    let r = rng::next_regs(m) & 0x700;
    m.write_u16(t + L::VEL_X, 0x280u16.wrapping_sub(r));
    let r = (rng::next_regs(m) & 0x700) + 0x400;
    m.write_u16(t + L::VEL_Y, r);
    m.write_u16(t + L::ACC_Y, 0xFFC0);
    set_handler(m, t, H::ROCKET_JITTER_LOOP);
    rocket_jitter_loop(m)
}

/// Original: `M5Boss_RocketJitter_070a64+$32`.
pub fn rocket_jitter_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(42);
    flag_move(m, t);
    let go = move_stop(m, t);
    when(m, t, go, H::ROCKET_EXPLODE);
    rocket_tail(m, t)
}

// --- Calls from the animation scripts
// ---------------------------------------------------

fn spawn_crew(m: &mut impl Memory, t: u32, h: u32) -> u32 {
    m.write_u8(t + L::CREW, 0);
    let c = spawn_here(m, t, h);
    set_bit(m, c + L::FLAGS_12, 1);
    c
}

/// Original: `M5Boss_SpawnSoldier_070e3c`.
pub fn spawn_soldier(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(92);
    spawn_crew(m, t, H::SOLDIER)
}

/// Original: `M5Boss_SpawnSoldierFire_070e5a`.
pub fn spawn_jumper(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(92);
    spawn_crew(m, t, H::SOLDIER_JUMP)
}

/// Original: `M5Boss_SpawnGrenadier_070e78`.
pub fn spawn_grenadier(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(132);
    let c = spawn_crew(m, t, H::GRENADIER);
    let h = m.read_u8(t + L::HOLD);
    m.write_u8(c + L::HOLD, h);
    let hp = m.read_u16(t + L::HP);
    m.write_u16(c + L::HP, hp);
    c
}

/// Original: `M5Boss_SpawnRocket_070ea2`.
pub fn spawn_rocket(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(92);
    let c = spawn_here(m, t, H::ROCKET);
    add16(m, c + L::Y, 8);
    add16(m, c + L::X, 0xFFC5);
    c
}

/// Original: `M5Boss_SpawnTurretCar_070ebe`.
pub fn spawn_turret_car(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(84);
    let c = spawn_here(m, t, H::TURRET_CAR);
    m.write_u32(t + L::SCRIPT, c);
    c
}

/// Original: `M5Boss_SpawnNone_070ed6`.
pub fn release_turret_car(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(44);
    let c = m.read_u32(t + L::SCRIPT);
    m.write_u8(c + L::TARGET[0], 0);
    c
}

/// Original: `M5Boss_SpawnFx8770_070ee0` / `M5Boss_SpawnFx87AE_070ef2`.
pub fn spawn_fx(m: &mut impl Memory, t: u32, k: usize) -> u32 {
    m.spend(64);
    spawn_here(m, t, H::FX[k])
}

/// Original: `M5Boss_SpawnFxD8B6_070f04`.
pub fn spawn_fx_free(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(96);
    let c = spawn_here(m, t, H::FX_FREE[0]);
    add16(m, c + L::X, 0xFFD4);
    add16(m, c + L::Y, 0xFFC8);
    c
}

/// Original: `M5Boss_SpawnBomb_070f22`.
pub fn spawn_bomb(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(144);
    let c = spawn_here(m, t, H::BOMB);
    for f in [L::LOW, L::PHASE, L::SIDE, L::ATTACK] {
        let v = m.read_u8(t + f);
        m.write_u8(c + f, v);
    }
    c
}

/// Flash `k` at the cannon's muzzle (`mirror` to the right). Original:
/// `M5Boss_SpawnFx82BA_070f4c`, `M5Boss_SpawnFx82BAB_070f70`,
/// `M5Boss_SpawnFx8320_070f9a`, `M5Boss_SpawnFx8320B_070fbe`.
pub fn spawn_flash(m: &mut impl Memory, t: u32, k: usize, mirror: bool) -> u32 {
    m.spend(if mirror { 116 } else { 100 });
    let c = spawn_here(m, t, H::FLASH[k]);
    if mirror {
        let f = m.read_u8(c + L::FACING);
        m.write_u8(c + L::FACING, f | 1);
    }
    m.write_u8(c + L::OFFSET[0], if mirror { 0xDF } else { 0xD7 });
    m.write_u8(c + L::OFFSET[1], 0xF1);
    m.write_u8(c + L::OFFSET[2], 1);
    c
}

/// Original: `M5Boss_SpawnSparkBurst_070fe8`.
pub fn spawn_spark_burst(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(160);
    spawn_here(m, t, H::SPARK_BURST);
    spawn_here(m, t, H::FX_BITS[0]);
    spawn_here(m, t, H::FX_BITS[1])
}

/// Original: `M5Boss_SpawnSmoke_07101a`.
pub fn spawn_smoke(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(96);
    let c = spawn_here(m, t, H::EXPLOSION_STD);
    add16(m, c + L::Y, 0x38);
    add16(m, c + L::ATTR, 4);
    c
}

// --- Light plane that picks up the grenadier
// ----------------------------------------------

/// Original: `Gunship_FlashCount5_06e820`.
pub fn carrier(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(220);
    anim::alloc_entry(m, t, L::CARRIER_GFX);
    m.write_u8(t + L::FLAG_20, 0);
    sound::play(m, L::SND_CARRIER);
    layer(m, t, 0xD000, 0x18);
    set_bit(m, t + L::FLAGS_12, 6);
    m.write_u16(t + L::ANGLE, L::CARRIER_ANGLE);
    anim::start(m, t, L::S_CARRIER);
    m.write_u16(t + L::TIMER, L::CARRIER_WAIT);
    m.write_u8(t + L::FLAG_7E, 0);
    set_handler(m, t, H::CARRIER_LOOP);
    carrier_loop(m)
}

/// Original: `Gunship_FlashCount5_06e820+$56`.
pub fn carrier_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    let go = dec16(m, t + L::TIMER);
    when(m, t, go, H::CARRIER_ARC);
    Flow::Return
}

/// Comes down in an arc (radius $100 around the parent) with its crewman;
/// halfway through tells the parent (`+$21` = 1). Original:
/// `Gunship_SpawnCrewArc_06e88c`.
pub fn carrier_arc(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    let c = spawn_here(m, t, H::CARRIER_RIDER);
    set_bit(m, c + L::FLAGS_12, 6);
    set_handler(m, t, H::CARRIER_ARC_LOOP);
    carrier_arc_loop(m)
}

/// Original: `Gunship_SpawnCrewArc_06e88c+$1C`.
pub fn carrier_arc_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(280);
    let p = owner(m, t);
    let a = u32::from(m.read_u8(t + L::ANGLE)) * 2;
    let c = m.read_u16(L::COS + a);
    let s = m.read_u16(L::SIN + a);
    let px = m.read_u16(p + L::X).wrapping_add(c);
    m.write_u16(t + L::X, px);
    let py = s.wrapping_add(0x100).wrapping_add(m.read_u16(p + L::Y));
    m.write_u16(t + L::Y, py);
    let near = x(m, t) <= 0x140;
    if taken(m, near, 16) {
        anim::step(m, t);
    }
    add16(m, t + L::ANGLE, 0xFF80);
    let a = m.read_u8(t + L::ANGLE);
    if taken(m, a == 0xC0, 28) {
        let p = owner(m, t);
        m.write_u8(p + L::FLAG_21, 1);
    }
    let go = u16::from(a) <= 0x80;
    when(m, t, go, H::CARRIER_LEAVE);
    let go = x(m, t) <= -0x20;
    when(m, t, go, H::CARRIER_LEAVE);
    Flow::Return
}

/// Leaves on the left. Original: `Gunship_FallToGround_06e932`.
pub fn carrier_leave(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    let p = owner(m, t);
    m.write_u8(p + L::FLAG_21, 2);
    m.write_u16(t + L::VEL_X, 0xFE00);
    set_handler(m, t, H::CARRIER_LEAVE_LOOP);
    carrier_leave_loop(m)
}

/// Original: `Gunship_FallToGround_06e932+$16`.
pub fn carrier_leave_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    move_probe(m, t);
    anim::step(m, t);
    let go = x(m, t) <= -0x20;
    when(m, t, go, H::CARRIER_GONE);
    Flow::Return
}

/// Crewman of the light plane. Original: `Gunship_Crew_06e966`.
pub fn carrier_rider(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(112);
    anim::alloc_entry(m, t, L::CARRIER_GFX);
    m.write_u16(t + L::TIMER_KIND, L::CARRIER_TIMER_KIND);
    slug::add_timer(m, t);
    anim::start(m, t, L::S_CARRIER_RIDER);
    set_handler(m, t, H::CARRIER_RIDER_LOOP);
    carrier_rider_loop(m)
}

/// Original: `Gunship_Crew_06e966+$28`.
pub fn carrier_rider_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let p = copy_parent(m, t);
    m.spend(32 + 32 + 32);
    let lit = bit(m, p + L::FLAGS_5A, 0);
    if taken(m, lit, 16) {
        set_bit(m, t + L::FLAGS_5A, 0);
    }
    let p = owner(m, t);
    let gone = m.read_u8(p + L::FLAG_20) == 1;
    when(m, t, gone, H::CARRIER_GONE);
    anim::step(m, t);
    Flow::Return
}

/// Tells the parent (`+$20` = 1) and ends. Original: `Gunship_Free_06e80a`.
pub fn carrier_free(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20);
    m.write_u8(t + L::FLAG_20, 1);
    tasks::finish(m)
}

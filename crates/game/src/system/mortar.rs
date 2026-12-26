//! Mission 3 mortar cart: advances to its stopping X with the crew (created
//! from a table of children) firing; on losing half its health changes script
//! and drops scrap. When dead, it explodes and the crew is thrown off and
//! become soldiers. Original: `Mortar_Tmpl3C_06361e` …
//! `Mortar_SpawnChild_063e92` (`asm/enemies/soldiers/...`,
//! `$06361E`–`$063EAA`).

use super::boss_part::parent_gone;
use super::soldier::Trait;
use super::{
    anim, bazooka_squad, collision, contact, explosion, fort, hits, human_death, items,
    m5_boss, manual_icons, motion, pickup, platforms, rng, scroll, slug, soldier, sound,
    spawner, tasks, walker,
};
use super::tasks::when;
use crate::cycles::{branch, taken};
use crate::layout::{mortar as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn owner(m: &mut impl Memory, t: u32) -> u32 {
    m.read_u32(t + T::OWNER)
}

fn add16(m: &mut impl Memory, a: u32, d: u16) {
    let v = m.read_u16(a);
    m.write_u16(a, v.wrapping_add(d));
}

fn set_bits(m: &mut impl Memory, a: u32, bits: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v | bits);
}

fn clear_bits(m: &mut impl Memory, a: u32, bits: u8) {
    let v = m.read_u8(a);
    m.write_u8(a, v & !bits);
}

fn attr_layer(m: &mut impl Memory, t: u32, attr: u16, layer: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & 0xFFE3) | layer);
}

fn child(m: &mut impl Memory, t: u32, h: u32) -> u32 {
    let c = tasks::spawn(m, h, t);
    anim::copy_sprite_pos(m, t, c);
    c
}

fn regs_at(m: &mut impl Machine) -> (u16, u16) {
    let r = m.regs();
    (r.d[3] as u16, r.d[4] as u16)
}

/// Has it left on the left or gone out of view? Also counts the change of
/// handler, which the original writes on every check.
fn off_screen(m: &mut impl Memory, t: u32) -> bool {
    let left = m.read_u16(t + L::X) as i16 <= L::LEFT_EDGE;
    m.spend(16);
    taken(m, left, 28);
    m.spend(40);
    let out = items::out_of_view(m, t, Some(L::MARGINS));
    taken(m, out, 28);
    left || out
}

// --- Carriage ----------------------------------------------------------------

/// Cart setup (`big`: large variant, entry `+$08`). Original:
/// `Mortar_Tmpl3C_06361e`.
pub fn start(m: &mut impl Machine, big: bool) -> Flow {
    let t = m.task_register();
    m.spend(if big { 12 } else { 22 } + 292 + 32 + 304);
    m.write_u8(t + L::BIG, u8::from(big));
    collision::snap_to_ground(m, t);
    manual_icons::stop_motion(m, t);
    child(m, t, L::CHILD);
    anim::alloc_entry(m, t, L::GFX);
    m.write_u16(t + L::TIMER_1C, 6);
    slug::add_timer(m, t);
    let hp = soldier::by_difficulty(m, t, L::HP_TABLE);
    m.write_u16(t + L::HP, hp);
    m.write_u16(t + L::HALF_HP, ((hp as i16) >> 1) as u16);
    m.write_u8(t + L::DAMAGED, 0);
    attr_layer(m, t, 0x8000, L::LAYER);
    let p = m.read_u8(t + L::PARAMS);
    taken(m, p & 1 != 0, 4);
    m.write_u8(t + L::FACING, p & 1);
    taken(m, p & 2 != 0, 4);
    m.write_u8(t + L::DIR, (p >> 1) & 1);
    let g = u16::from(m.read_u8(t + L::PARAMS + 1)) << 4;
    m.write_u16(t + L::GOAL_X, g);
    let k = u32::from(m.read_u8(t + L::PARAMS + 2) & 3);
    let table = m.read_u32(L::CREWS + k * 4);
    spawn_by_table(m, t, table);
    m.write_u8(t + L::SIGNAL, 0);
    m.write_u32(t + L::ATTACKS, L::ATTACK_LIST);
    m.write_u32(t + L::HITBOX, L::HITBOX_CART);
    let c = child(m, t, L::PART);
    m.write_u16(c + L::PARAMS, 0);
    m.write_u8(t + L::KILLS, 0);
    m.write_u8(t + L::FLASH, 0);
    sound::play(m, L::SND_ENGINE);
    advance(m)
}

/// Stopped at its place. Original: `Mortar_Active_063726`.
pub fn active(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(116);
    manual_icons::stop_motion(m, t);
    m.write_u32(t + L::DAMAGED_ANIM, L::ANIM_STOP[1]);
    let k = usize::from(m.read_u8(t + L::DAMAGED) != 0);
    taken(m, k != 0, 4);
    anim::start(m, t, L::ANIM_STOP[k]);
    set_handler(m, t, L::ACTIVE_LOOP);
    active_loop(m)
}

/// Original: `Mortar_Active_063726` (`$063754`).
pub fn active_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(74);
    flash(m, t);
    contact::touch_players(m, t);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    tail(m)
}

/// Advances to the stopping X. Original: `Mortar_Active_063726` (`$06376E`).
pub fn advance(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(148);
    m.write_u32(t + L::ATTACKS_B, L::ATTACKS_MOVE);
    let k = usize::from(m.read_u8(t + L::FACING) & 1 != 0);
    taken(m, k != 0, 4);
    m.write_u16(t + L::VEL_X, L::SPEED[k]);
    m.write_u32(t + L::DAMAGED_ANIM, L::ANIM_MOVE[1]);
    let k = usize::from(m.read_u8(t + L::DAMAGED) != 0);
    taken(m, k != 0, 4);
    anim::start(m, t, L::ANIM_MOVE[k]);
    set_handler(m, t, L::MOVE_LOOP);
    advance_loop(m)
}

/// Original: `Mortar_Active_063726` (`$0637B4`).
pub fn advance_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(80);
    flash(m, t);
    contact::touch_players(m, t);
    let at = regs_at(m);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    anim::step(m, t);
    let go = at_goal(m, t);
    when(m, t, go, L::ACTIVE);
    m.spend(42);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    tail(m)
}

/// Hits, damage at half health and death. Original: `$0637E8`.
fn tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    // The sound goes before checking the hit, as in the original.
    fort::hit_sound(m, t, L::HIT_SOUNDS);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 32) {
        clear_bits(m, t + L::FLAGS_13, 1 << 3);
        let grenade = m.read_u8(t + L::HIT_KIND) == L::HIT_GRENADE;
        if taken(m, grenade, 12) {
            let k = m.read_u8(t + L::KILLS);
            m.write_u8(t + L::KILLS, k.wrapping_add(1));
        }
        m.spend(16);
        let whole = m.read_u8(t + L::DAMAGED) == 0;
        let low = m.read_u16(t + L::HALF_HP) as i16 >= m.read_u16(t + L::HP) as i16;
        if taken(m, whole, 24) && taken(m, low, 60) {
            m.write_u8(t + L::DAMAGED, 1);
            let s = m.read_u32(t + L::DAMAGED_ANIM);
            anim::start(m, t, s);
            spawn_debris_b(m, t);
        }
    }
    m.spend(16);
    let go = m.read_u8(t + L::KILLS) as i8 >= 1;
    when(m, t, go, L::DIE);
    m.spend(16);
    let go = fort::dead(m, t);
    when(m, t, go, L::DIE);
    if off_screen(m, t) {
        set_handler(m, t, L::FINISH);
    }
    m.spend(16);
    Flow::Return
}

/// Original: `Mortar_Die_06388a`.
pub fn die(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(132);
    set_bits(m, t + L::FLAGS_13, 1);
    sound::stop(m, L::SND_ENGINE);
    clear_bits(m, t + L::FLAGS_12, 1 << 1);
    manual_icons::stop_motion(m, t);
    anim::start(m, t, L::ANIM_DIE);
    set_handler(m, t, L::DIE_LOOP);
    die_loop(m)
}

/// Original: `Mortar_Die_06388a` (`$0638B8`).
pub fn die_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if taken(m, done, 12) {
        let go = m.read_u8(t + L::STOPPED) != 0;
        when(m, t, go, L::WRECK);
    }
    if off_screen(m, t) {
        set_handler(m, t, L::FINISH);
    }
    m.spend(16);
    Flow::Return
}

/// Two explosions and smoke. Original: `Mortar_Wreck_063904`.
pub fn wreck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(180);
    sound::play(m, L::SND_WRECK);
    let c = child(m, t, L::EXPLOSION_B);
    add16(m, c + L::X, 0xFFE0);
    let c = child(m, t, L::EXPLOSION_B);
    add16(m, c + L::X, 0x20);
    spawn_smoke(m, t);
    tasks::finish(m)
}

/// Original: `JmpToScheduler_06394a` / `JmpScheduler_063942`.
pub fn finish(m: &mut impl Machine) -> Flow {
    m.spend(8);
    tasks::finish(m)
}

/// Original: `Jsr5B6ThenJmpScheduler_063952`.
pub fn gone(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

/// Bazooka man of the crew (parameters from his offset). Original:
/// `Mortar_ToJump6A7D6_063960`.
pub fn bazooka(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(128);
    let p = owner(m, t);
    m.write_u16(t + L::PARAMS, 0x120);
    let (dx, dy) = (m.read_u16(t + L::DX), m.read_u16(t + L::DY));
    m.write_u8(t + L::PARAMS + 2, dx as u8);
    m.write_u8(t + L::PARAMS + 3, dy as u8);
    m.write_u8(t + L::PARAMS + 4, 0xFF);
    m.write_u8(t + L::PARAMS + 6, 0);
    let d = m.read_u8(p + L::DIR);
    m.write_u8(t + L::PARAMS + 5, d);
    bazooka_squad::crew(m, 0)
}

/// Original: `Mortar_Explode_063990`.
pub fn explode(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(76);
    attr_layer(m, t, 0x4000, 0);
    m.write_u32(t + L::ATTACKS, L::NONE);
    explosion::start(m, 5)
}

// --- Crew -----------------------------------------------------------------

/// Gunner with a random delay. Original: `Mortar_RngDelay_0639b4`.
pub fn gunner(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(68);
    anim::alloc_entry(m, t, L::CREW_GFX);
    m.write_u16(t + L::PRIO_ADD, 0xFFFF);
    let r = rng::next_regs(m);
    m.write_u16(t + L::TIMER, r & 0xF);
    shell(m)
}

/// Waits to fire. Original: `Mortar_Shell_0639d2`.
pub fn shell(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(86);
    let i = u32::from(m.read_u8(t + L::INDEX) & 3);
    let s = m.read_u32(L::SHELL_ANIMS + i * 4);
    if taken(m, s != L::NONE, 16) {
        anim::start(m, t, s);
    }
    set_handler(m, t, L::SHELL_LOOP);
    shell_loop(m)
}

/// Original: `Mortar_Shell_0639d2` (`$0639FC`).
pub fn shell_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    follow_parent(m, t);
    offset_by_parent(m, t);
    anim::step(m, t);
    let go = timer(m, t);
    when(m, t, go, L::AIM);
    m.spend(10);
    crew_hit(m)
}

/// Original: `Mortar_ShellB_063a1c`.
pub fn turn(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    anim::start(m, t, L::ANIM_TURN);
    set_handler(m, t, L::TURN_LOOP);
    turn_loop(m)
}

/// Original: `Mortar_ShellB_063a1c` (`$063A2E`).
pub fn turn_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    follow_parent(m, t);
    offset_by_parent(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::SHELL);
    m.spend(10);
    crew_hit(m)
}

/// With the player behind turns around; otherwise fires. Original:
/// `Mortar_ShellAim_063a4a`.
pub fn aim(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16);
    let near = pickup::nearest_player_x(m, t);
    branch(m, near.is_none());
    if let Some(p) = near {
        m.spend(28 + 16);
        let behind = (m.read_u16(p + L::X) as i16) < m.read_u16(t + L::X) as i16;
        let left = m.read_u8(t + L::FACING) & 1 != 0;
        branch(m, behind);
        if branch(m, behind == left) {
            return turn(m);
        }
        if !behind {
            m.spend(10);
        }
    }
    m.spend(156);
    let w = soldier::by_difficulty(m, t, L::FIRE_WAIT);
    m.write_u16(t + L::TIMER, w);
    anim::start(m, t, L::ANIM_FIRE);
    let r = rng::next_regs(m) as u8;
    m.write_u8(t + L::SAVED, (r & 3).wrapping_add(0x14));
    set_handler(m, t, L::AIM_LOOP);
    aim_loop(m)
}

/// Original: `Mortar_ShellAim_063a4a` (`$063AA6`).
pub fn aim_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    follow_parent(m, t);
    offset_by_parent(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::SHELL);
    m.spend(10);
    crew_hit(m)
}

/// Gunner killed. Original: `Mortar_Crew_063ac2`.
pub fn crew_die(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    human_death::body_gfx(m, t);
    m.write_u16(t + L::TIMER, 0);
    anim::start(m, t, L::ANIM_CREW_DIE);
    set_handler(m, t, L::CREW_DIE_LOOP);
    crew_die_loop(m)
}

/// Blinks (odd frames without advancing the script) and goes. Original:
/// `Mortar_Crew_063ac2` (`$063AE0`).
pub fn crew_die_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(64);
    follow_parent(m, t);
    offset_by_parent(m, t);
    add16(m, t + L::TIMER, 1);
    let n = m.read_u16(t + L::TIMER);
    let mut step = true;
    if taken(m, n as i16 >= 0xA, 8) {
        step = !branch(m, n & 1 == 0);
        if step {
            m.spend(16);
            when(m, t, n as i16 >= 0x1E, L::GONE);
        }
    }
    // Quirk of the original: with the script running the count goes back to 0.
    if step {
        m.spend(16);
        let done = anim::step(m, t);
        if taken(m, !done, 12) {
            m.write_u16(t + L::TIMER, 0);
        }
    }
    m.spend(20);
    let go = items::out_of_view(m, t, None);
    when(m, t, go, L::GONE);
    m.spend(16);
    Flow::Return
}

/// With the cart dead, he is thrown off; when hit, falls. Original:
/// `Mortar_CrewHit_063b38`.
fn crew_hit(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    let p = owner(m, t);
    let flung = m.read_u8(p + L::SIGNAL) == 0xFF;
    if taken(m, flung, 94 + 84) {
        let i = u32::from(m.read_u8(t + L::INDEX) & 3) * 6;
        let vx = m.read_u16(L::FLING + i);
        m.write_u16(t + L::VEL_X, vx);
        let left = m.read_u8(t + L::FACING) & 1 != 0;
        if taken(m, left, 12) {
            m.write_u16(t + L::VEL_X, vx.wrapping_neg());
        }
        m.write_u16(t + L::ACC_X, 0);
        let ay = m.read_u16(L::FLING + i + 2);
        m.write_u16(t + L::ACC_Y, ay);
        let vy = m.read_u16(L::FLING + i + 4);
        m.write_u16(t + L::VEL_Y, vy);
        set_handler(m, t, L::CREW_FLUNG);
    }
    m.spend(16);
    let hit = fort::hit_side(m, t).is_some();
    if taken(m, hit, 44) {
        set_handler(m, t, L::CREW_DIE);
        super::score::award_by_attack(m, t);
    }
    m.spend(20);
    let go = items::out_of_view(m, t, None);
    when(m, t, go, L::GONE);
    m.spend(16);
    Flow::Return
}

/// Original: `Mortar_CrewHit_063b38` (`Mortar_CrewToSoldier_063bb6`).
pub fn crew_flung(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    human_death::body_gfx(m, t);
    soldier::spawn_preset(m, &[Trait::Random])
}

/// The cart's hit box and platforms. Original: `Mortar_Child_063bc2`.
pub fn deck(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(44);
    m.write_u32(t + L::HITBOX, L::CREW_HITBOX);
    set_handler(m, t, L::CHILD_LOOP);
    deck_loop(m)
}

/// Original: `Mortar_Child_063bc2` (`$063BD0`).
pub fn deck_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(96);
    m5_boss::copy_parent(m, t);
    contact::touch_players(m, t);
    points(m, t);
    anim::step(m, t);
    let p = owner(m, t);
    let go = m.read_u8(p + L::FLAGS_13) & 1 != 0;
    when(m, t, go, L::GONE);
    m.spend(16);
    let go = parent_gone(m, t);
    when(m, t, go, L::GONE);
    m.spend(16);
    Flow::Return
}

// --- Auxiliares -----------------------------------------------------------

/// `d0` negated if `+$3A` is not 1; C = negated. Original:
/// `Mortar_Stub_063c0c`.
pub fn neg_unless_facing(m: &mut impl Memory, t: u32, d0: u16) -> (u16, bool) {
    m.spend(16);
    let same = m.read_u8(t + L::FACING) == 1;
    let cost = if branch(m, same) { 36 } else { 40 };
    m.spend(cost);
    if same { (d0, false) } else { (d0.wrapping_neg(), true) }
}

/// The same with `+$72`. Original: `Mortar_StubB_063c24`.
pub fn neg_unless_dir(m: &mut impl Memory, t: u32, d0: u16) -> (u16, bool) {
    m.spend(26);
    let same = m.read_u8(t + L::DIR) == 1;
    let cost = if branch(m, same) { 36 } else { 40 };
    m.spend(cost);
    if same { (d0, false) } else { (d0.wrapping_neg(), true) }
}

/// Is it facing away from where it goes? Original: `Mortar_StubC_063c2c` (C).
pub fn facing_differs(m: &mut impl Memory, t: u32) -> bool {
    let d = m.read_u8(t + L::FACING) != m.read_u8(t + L::DIR);
    m.spend(24 + 36);
    branch(m, d)
}

/// Has it reached its stopping X? Original: `Mortar_HPStage_063c44` (C).
pub fn at_goal(m: &mut impl Memory, t: u32) -> bool {
    let x = m.read_u16(t + L::X) as i16;
    let g = m.read_u16(t + L::GOAL_X) as i16;
    m.spend(28);
    let right = m.read_u8(t + L::DIR) != 0;
    if branch(m, right) {
        m.spend(16 + 36);
        return branch(m, x >= g);
    }
    m.spend(16 + 36);
    // With `x <= g`, the branch is not taken and a `bra` follows.
    taken(m, x <= g, 10)
}

/// Creates the children of the table (handler, dx, dy; ended by `-1`) with
/// their index. Returns the last one. Original: `Mortar_SpawnByTable_063c76`.
pub fn spawn_by_table(m: &mut impl Memory, t: u32, table: u32) -> Option<u32> {
    let mut last = None;
    let (mut a, mut i) = (table, 0u8);
    m.spend(8);
    loop {
        m.spend(20);
        let h = m.read_u32(a);
        if branch(m, h == L::NONE) {
            m.spend(16);
            return last;
        }
        m.spend(158);
        let c = child(m, t, h);
        m.write_u8(c + L::INDEX, i);
        i = i.wrapping_add(1);
        let dx = m.read_u16(a + 4);
        m.write_u16(c + L::DX, dx);
        let dy = m.read_u16(a + 6);
        m.write_u16(c + L::DY, dy);
        a += 8;
        last = Some(c);
    }
}

/// Countdown; C at the end. Original: `Mortar_Timer_063cb4`.
pub fn timer(m: &mut impl Memory, t: u32) -> bool {
    add16(m, t + L::TIMER, 0xFFFF);
    m.spend(28);
    let more = m.read_u16(t + L::TIMER) as i16 > 0;
    if branch(m, more) {
        m.spend(36);
        return false;
    }
    m.spend(48);
    m.write_u16(t + L::TIMER, 0);
    true
}

/// Copies the parent without losing its own facing. Original:
/// `Mortar_FollowParent_063cd4`.
pub fn follow_parent(m: &mut impl Memory, t: u32) {
    m.spend(96);
    let f = m.read_u8(t + L::FACING);
    m.write_u8(t + L::SAVED_FACING, f);
    m5_boss::copy_parent(m, t);
    let f = m.read_u8(t + L::SAVED_FACING);
    m.write_u8(t + L::FACING, f);
    let d = m.read_u16(t + L::PRIO_ADD);
    add16(m, t + L::ATTR, d);
}

/// Takes its post by the cart's facing and pose. Original:
/// `Mortar_AnimByFacing_063cf0`.
pub fn offset_by_parent(m: &mut impl Memory, t: u32) {
    m.spend(166);
    let p = owner(m, t);
    let mut dx = m.read_u16(t + L::DX);
    let dy = m.read_u16(t + L::DY);
    let neg = m.read_u8(p + L::FACING) != 1;
    if taken(m, neg, 4) {
        dx = dx.wrapping_neg();
    }
    add16(m, t + L::X, dx);
    add16(m, t + L::Y, dy);
    let i = u32::from(m.read_u8(p + L::POSE) & 3) * 2;
    let d = m.read_u16(L::POSE_DY + i);
    add16(m, t + L::Y, d);
}

/// The cart's platforms. Original: `Mortar_Points_063d2a`.
pub fn points(m: &mut impl Memory, t: u32) {
    m.spend(20 + 124);
    let left = m.read_u8(t + L::FACING) & 1 != 0;
    let d = if taken(m, left, 4) { 0 } else { 0xFFE4 };
    let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    platforms::record(m, t, x.wrapping_add(d), y.wrapping_add(0x2C), 0x1C);
    let (x, y) = (m.read_u16(t + L::X), m.read_u16(t + L::Y));
    platforms::record(m, t, x.wrapping_add(0xFFD0), y.wrapping_add(0x1C), 0x60);
}

/// Flash requested through `+$91`. Original: `Mortar_Offset_063d6e`.
pub fn flash(m: &mut impl Memory, t: u32) {
    m.spend(12 + 28);
    let on = m.read_u8(t + L::FLASH) != 0;
    if taken(m, on, 16) {
        set_bits(m, t + L::FLAGS3, 1);
    }
    m.write_u8(t + L::FLASH, 0);
}

/// Shrapnel and 13 smokes. Original: `Mortar_SpawnSmoke_063d82`.
pub fn spawn_smoke(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(36);
    walker::spawn_shrapnel(m, t, L::SHRAPNEL, L::SHRAPNEL_COUNT);
    let mut c = 0;
    for i in 0..=L::SMOKE_COUNT {
        m.spend(112);
        branch(m, i < L::SMOKE_COUNT);
        c = child(m, t, L::SMOKE);
        add16(m, c + L::Y, L::SMOKE_DY);
    }
    c
}

/// Explosion on the cart's layer. Original: `Mortar_SpawnDebris_063db2`.
pub fn spawn_debris(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(180);
    sound::play(m, L::SND_DEBRIS);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::SAVED, a);
    attr_layer(m, t, 0x4000, L::LAYER);
    let c = child(m, t, L::EXPLOSION_B);
    let a = m.read_u16(t + L::SAVED);
    m.write_u16(t + L::ATTR, a);
    c
}

/// Scrap launcher. Original: `Mortar_SpawnDebrisB_063df2`.
pub fn spawn_debris_b(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(164);
    sound::play(m, L::SND_DEBRIS_B);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::SAVED, a);
    attr_layer(m, t, 0x4000, L::LAYER);
    let c = spawner::install(m, t, L::DEBRIS_SPAWN);
    let a = m.read_u16(t + L::SAVED);
    m.write_u16(t + L::ATTR, a);
    c
}

/// Tells the crew, attacks and leaves the mark. Original:
/// `Mortar_Register_063e2c`.
pub fn register(m: &mut impl Machine) {
    let t = m.task_register();
    m.spend(24);
    m.write_u8(t + L::SIGNAL, 0xFF);
    let stopped = m.read_u8(t + L::STOPPED) != 0;
    if !branch(m, !stopped) {
        m.spend(16);
        return;
    }
    m.spend(96);
    m.write_u32(t + L::ATTACKS_B, L::REGISTER_ATTACKS);
    slug::clear_flags13(m, t);
    hits::run_attack_list(m, t);
    m.write_u32(t + L::ATTACKS_B, L::NONE);
    let big = usize::from(m.read_u8(t + L::BIG) != 0);
    let left = usize::from(m.read_u8(t + L::FACING) & 1 != 0);
    taken(m, big != 0, 20);
    m.spend(16);
    if taken(m, left != 0, 32) {
        taken(m, big != 0, 20);
    }
    m.spend(32);
    scroll::blit_cells(m, t, L::CELLS[big][left]);
}

/// Explosion one plane in front. Original: `Mortar_SpawnChild_063e92`.
pub fn spawn_child(m: &mut impl Memory, t: u32) -> u32 {
    m.spend(80);
    let c = child(m, t, L::EXPLOSION_B);
    add16(m, c + L::ATTR, 0xFFFF);
    c
}

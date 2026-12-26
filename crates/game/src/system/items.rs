//! Common parts of ground items (food, weapons, crates...): the end of every
//! frame, which removes the item when it leaves the view, and the "out of view"
//! test used by many entities. Original: `Item_GroundTail_09a75a`, `$05DD56` /
//! `$05DD5C`.

use super::tasks::when;
use crate::cycles::{self, branch, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JMP_ABS, RTS};
use super::{anim, collision, contact, fort, pickup, platforms, sound, tasks};
use crate::entity::PlayerId;
use crate::player::weapons;
use crate::layout::{items as L, task as T};
use crate::mem::{Flow, Machine, Memory};

/// Has entity `t` left the view? `margins` = {left, right, bottom, top} (signed
/// words) that extend the screen, or `None` for the default ones. Until the
/// entity has been on screen (bit 7 of `FLAGS2`) it never leaves; it is marked
/// on entering or on being very far. Original: `$05DD5C`.
pub fn out_of_view(m: &mut impl Memory, t: u32, margins: Option<u32>) -> bool {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, RTS};
    // cmpa.l #-1,a0; bne (+ lea of the default margins)
    m.spend(6 + if margins.is_some() { BT } else { BN + 16 });
    let margins = margins.unwrap_or(L::DEFAULT_MARGINS);
    let x = m.read_u16(t + L::X) as i16;
    let y = m.read_u16(t + L::Y) as i16;
    let f = m.read_u8(t + T::FLAGS2);
    // btst #7; beq
    m.spend(16);
    if f & L::SEEN != 0 {
        let mut w = |k: u32| m.read_u16(margins + 2 * k) as i16;
        let (l, r, b, top) = (w(0), w(1), w(2), w(3));
        let left = L::VIEW_X.0.wrapping_add(l);
        let right = L::VIEW_X.1.wrapping_add(r);
        let bottom = L::VIEW_Y.0.wrapping_sub(top);
        let upper = L::VIEW_Y.1.wrapping_sub(b);
        m.note_d3_d4(Some((u32::from(upper as u16), 0xFFFF)), None);
        m.note_d0_d1(Some((left as u16, 0xFFFF)), Some((right as u16, 0xFFFF)));
        // Four comparisons; exits at the first that fails (ori/andi ccr).
        let tests = [x < left, x > right, y < bottom, y > upper];
        let k = tests.iter().position(|&o| o);
        let passed = k.unwrap_or(4) as u32;
        m.spend(BN + 60 + passed * (12 + BN) + if k.is_some() { 12 + BT } else { 0 } + 20 + RTS);
        return k.is_some();
    }
    let ons = [x < L::VIEW_X.1, x > L::VIEW_X.0, y < L::VIEW_Y.1, y > L::VIEW_Y.0];
    let fars = [x <= L::FAR_X.0, x >= L::FAR_X.1, y <= L::FAR_Y.0, y >= L::FAR_Y.1];
    let on_screen = ons.iter().all(|&c| c);
    let far = fars.iter().any(|&c| c);
    // On screen: four cmpi that do not branch. Otherwise branches to the far
    // ones at the first that fails, which branch to mark at the first that
    // matches.
    let mut c = BT;
    match ons.iter().position(|&o| !o) {
        None => c += 4 * (16 + BN),
        Some(i) => {
            c += i as u32 * (16 + BN) + 16 + BT;
            match fars.iter().position(|&o| o) {
                Some(j) => c += j as u32 * (16 + BN) + 16 + BT,
                None => c += 4 * (16 + BN),
            }
        }
    }
    // bset (if marked) + andi ccr + rts
    c += if on_screen || far { 16 } else { 0 } + 20 + RTS;
    m.spend(c);
    if on_screen || far {
        m.write_u8(t + T::FLAGS2, f | L::SEEN);
    }
    false
}

/// Like [`out_of_view`], first taking it as already seen. Original: `$05DD56`.
pub fn out_of_view_seen(m: &mut impl Memory, t: u32, margins: Option<u32>) -> bool {
    let f = m.read_u8(t + T::FLAGS2);
    m.write_u8(t + T::FLAGS2, f | L::SEEN);
    m.spend(16);
    out_of_view(m, t, margins)
}

/// End of every frame of a ground item: counts those on the ground and goes on
/// with [`cull`]. Original: `Item_GroundTail_09a75a`.
pub fn ground_tail(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let down = m.read_u8(t + L::STATE) == L::ON_GROUND;
    m.spend(16);
    if !branch(m, !down) {
        m.spend(16);
        let n = m.read_u8(L::ON_GROUND_COUNT);
        m.write_u8(L::ON_GROUND_COUNT, n.wrapping_add(1));
    }
    cull(m)
}

/// Removes the item if it leaves the view (if `+$9F`, even if it was never
/// seen). Original: `Item_GroundTail_09a75a+$10`.
pub fn cull(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let always = m.read_u8(t + L::ALWAYS_CULL) != 0;
    m.spend(12 + 36);
    let out = if !branch(m, !always) {
        out_of_view_seen(m, t, Some(L::MARGINS))
    } else {
        out_of_view(m, t, Some(L::MARGINS))
    };
    if out {
        m.spend(BN + JMP_ABS);
        return tasks::finish(m);
    }
    m.spend(BT + RTS);
    Flow::Return
}

/// Leaves a trail sample under the item (players can climb on it). Original:
/// `Item_TrailRecord_09b8ee`.
pub fn trail(m: &mut impl Memory, t: u32) {
    m.spend(76);
    let x = m.read_u16(t + L::X).wrapping_sub(L::TRAIL_DX);
    let y = m.read_u16(t + L::Y).wrapping_add(L::TRAIL_DY);
    platforms::record(m, t, x, y, L::TRAIL_W);
}

/// Tied-up prisoner (template 293): sprite, box and priority. Original:
/// `Item_Tmpl293_Pow_09b3c6`.
pub fn pow(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(152);
    anim::alloc_entry(m, t, L::POW_GFX);
    m.write_u32(t + L::HITBOX, L::POW_HITBOX);
    anim::set_attr(m, t, L::POW_ATTR);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, a & L::ATTR_KEEP);
    anim::start(m, t, L::S_POW);
    m.write_u32(t + T::HANDLER, L::POW_LOOP);
    pow_loop(m)
}

/// Falls, acts as a platform, notices contact with the players and is released
/// when hit. Original: `Item_Tmpl293_Pow_09b3c6+$3A`.
pub fn pow_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(92);
    platforms::item_physics(m, t);
    trail(m, t);
    contact::touch_players(m, t);
    m.write_u16(t + L::ATTR, L::POW_ATTR);
    anim::step(m, t);
    let hit = fort::hit_side(m, t).is_some();
    if cycles::taken(m, hit, 16) {
        let f = m.read_u8(t + L::FLAGS_13);
        m.write_u8(t + L::FLAGS_13, f & !L::HITTABLE);
    }
    m.spend(16);
    let go = fort::dead(m, t);
    when(m, t, go, L::POW_FREED);
    m.spend(10);
    cull(m)
}

/// Released: sound and animation of getting free. Original:
/// `Item_Pow_Die_09b43e`.
pub fn pow_freed(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    sound::play(m, L::SND_POW_FREED);
    anim::start(m, t, L::S_POW_FREED);
    m.write_u32(t + T::HANDLER, L::POW_FREED_LOOP);
    pow_freed_loop(m)
}

/// Original: `Item_Pow_Die_09b43e+$1C`.
pub fn pow_freed_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let go = anim::step(m, t);
    when(m, t, go, L::POW_GONE);
    m.spend(10);
    cull(m)
}

/// Drops the item of type `kind` (`t`'s byte in `field` and the next one become
/// its parameters) in front of `t`. `None` if `kind` = 0. Original:
/// `Item_SpawnFromParent_09a7cc` (C = 0 if created).
pub fn spawn_from(m: &mut impl Memory, t: u32, kind: u8, field: u16) -> Option<u32> {
    use crate::cycles::branch;
    m.spend(4);
    if branch(m, kind == 0) {
        m.spend(36);
        return None;
    }
    let mut k = kind & L::SPAWN_MASK;
    m.spend(26 + 144 + 96 + 36);
    if !branch(m, k < L::SPAWN_KINDS) {
        m.spend(4);
        k = L::SPAWN_DEFAULT;
    }
    let handler = m.read_u32(L::SPAWN_HANDLERS + u32::from(k) * 4);
    let o = tasks::spawn(m, handler, L::SPAWN_PARENT);
    let y = m.read_u16(t + L::Y);
    m.write_u16(o + L::Y, y);
    let left = m.read_u8(t + L::FACING) & 1 != 0;
    if !branch(m, left) {
        m.spend(4);
    }
    let dx = if left { L::SPAWN_DX } else { L::SPAWN_DX.wrapping_neg() };
    let x = m.read_u16(t + L::X).wrapping_add(dx);
    m.write_u16(o + L::X, x);
    let f = t + u32::from(field);
    let (a, b) = (m.read_u8(f), m.read_u8(f + 1));
    m.write_u8(o + L::P_KIND, a);
    m.write_u8(o + L::P_ARG, b);
    Some(o)
}

/// Like [`spawn_from`] but the item appears at `t`'s X. Original:
/// `Entity_ProbeMoveX_09A7AA`.
pub fn spawn_here(m: &mut impl Memory, t: u32, kind: u8, field: u16) -> Option<u32> {
    m.spend(16);
    let o = spawn_from(m, t, kind, field);
    branch(m, o.is_none());
    m.spend(RTS);
    let o = o?;
    let left = m.read_u8(t + L::FACING) & 1 != 0;
    m.spend(20 + 32);
    let dx = if cycles::taken(m, left, 4) { L::SPAWN_DX.wrapping_neg() } else { L::SPAWN_DX };
    let x = m.read_u16(o + L::X).wrapping_add(dx);
    m.write_u16(o + L::X, x);
    Some(o)
}

/// On disappearing, leaves the item it carries (slightly lower). Original:
/// `Item_RespawnBelow_09b90a`.
pub fn respawn_below(m: &mut impl Memory, t: u32) {
    m.spend(32 + RTS);
    let kind = m.read_u8(t + L::P_KIND);
    let o = spawn_here(m, t, kind, L::P_ARG as u16);
    branch(m, o.is_none());
    if let Some(o) = o {
        m.spend(12);
        let y = m.read_u16(o + L::Y).wrapping_add(L::RESPAWN_DY);
        m.write_u16(o + L::Y, y);
    }
}

/// Ammo crate (templates 284–287, `k` 0–3 gives weapon 4, 3, 1 or 2): sprite, a
/// few frames in which it cannot be picked up, priority, script and the loop.
/// Original: `Item_Tmpl284_Ammo4_09a918`, `Item_Tmpl285_Ammo3_09a976`,
/// `Item_Tmpl286_Ammo1_09a9d4`, `Item_Tmpl287_Ammo2_09aa32`.
pub fn ammo(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(148);
    anim::alloc_entry(m, t, L::AMMO_GFX);
    m.write_u8(t + L::NO_PICKUP, L::AMMO_NO_PICKUP);
    anim::set_attr(m, t, L::POW_ATTR);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, a & L::ATTR_KEEP);
    anim::start(m, t, L::AMMO_SCRIPTS[k]);
    m.write_u32(t + T::HANDLER, L::AMMO_LOOPS[k]);
    ammo_loop(m, k)
}

/// Ammo crate loop: falls, animates and, if a player touches it, gives them the
/// weapon with the item's amount and becomes picked up. Original:
/// `Item_Tmpl284_Ammo4_09a918+$38` (and the other three).
pub fn ammo_loop(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(48);
    collision::fall(m, t);
    anim::step(m, t);
    let got = pickup::item_toucher(m, t, L::PICKBOX_A);
    branch(m, got.is_none());
    if let Some((p, _)) = got {
        // `$09A854` also loads the item's amount.
        m.spend(48 + 12);
        let amount = m.read_u8(t + L::P_KIND);
        give_weapon(m, PlayerId::from_index(p), L::AMMO_WEAPONS[k], amount);
        m.write_u32(t + T::HANDLER, L::TAKEN[0]);
    }
    m.spend(10);
    ground_tail(m)
}

/// Weapon, weapon change or bombs (`k` 0–2, templates 289–291): sprites, a few
/// frames in which it cannot be picked up, priority, script, default amounts
/// and the loop. Original: `Item_Tmpl289_Weapon_09abc2`,
/// `Item_Tmpl290_WeaponSwap_09ac52`, `Item_Tmpl291_Bombs_09ad54`.
pub fn supply(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 2 { 168 } else { 152 + 12 + 28 });
    let (a, b) = L::KIND_GFX[k];
    anim::alloc_entry(m, t, a);
    anim::alloc_entry(m, t, b);
    m.write_u8(t + L::NO_PICKUP, L::AMMO_NO_PICKUP);
    anim::set_attr(m, t, L::POW_ATTR);
    let attr = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, attr & L::ATTR_KEEP);
    anim::start(m, t, L::KIND_SCRIPTS[k]);
    if let Some((kind, arg)) = L::KIND_DEFAULTS[k] {
        let none = m.read_u8(t + L::P_KIND) == 0;
        if cycles::taken(m, none, 12) {
            m.write_u8(t + L::P_KIND, kind);
        }
        let none = m.read_u8(t + L::P_ARG) == 0;
        if cycles::taken(m, none, 12) {
            m.write_u8(t + L::P_ARG, arg);
        }
    }
    m.write_u32(t + T::HANDLER, L::KIND_LOOPS[k]);
    supply_loop(m, k)
}

/// Loop of [`supply`]: falls, animates and, if a player touches it, gives them
/// what it carries (ammo; projectiles or bombs; Slug repair or points), shows
/// the marker and becomes picked up. Original: `Item_Tmpl289_Weapon_09abc2+$5E`
/// (and the other two).
pub fn supply_loop(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(48);
    collision::fall(m, t);
    anim::step(m, t);
    let got = pickup::item_toucher(m, t, L::PICKBOX_A);
    branch(m, got.is_none());
    if let Some((p, _)) = got {
        m.write_u8(t + L::ITEM_PLAYER, p);
        let in_slug = m.read_u8(L::PLAYERS[usize::from(p != 0)] + L::PLAYER_STATE) == L::IN_SLUG;
        if k == 0 {
            m.spend(76);
        } else {
            m.spend(8);
            let c = if branch(m, p != 0) { 20 } else { 30 };
            m.spend(c + if k == 1 { 16 } else { 28 });
            branch(m, !in_slug);
            m.spend(48);
        }
        match k {
            0 => give_ammo(m, t, p),
            1 if in_slug => {
                m.spend(138);
                let arg = m.read_u8(t + L::P_ARG);
                m.write_u8(t + L::P_KIND, arg);
                slug_add_shells(m, t);
                super::score::table_popup(m, t, p, L::POPUP_SHELLS);
            }
            1 => {
                m.spend(128);
                give_bombs(m, t, p);
                super::score::table_popup(m, t, p, L::POPUP_BOMBS);
            }
            _ => {
                let amount = u16::from(m.read_u8(t + L::P_KIND));
                let mut repaired = false;
                if in_slug {
                    m.spend(48);
                    repaired = !slug_repair(m, amount);
                    branch(m, repaired);
                    m.spend(if repaired { 80 } else { 26 } + 10);
                } else {
                    m.spend(16);
                }
                if repaired {
                    super::score::table_popup(m, t, p, L::POPUP_REPAIR);
                } else {
                    super::score::points_popup(m, t);
                }
            }
        }
        m.write_u32(t + T::HANDLER, L::TAKEN[[2, 1, 3][k]]);
        sound::play(m, L::SND_TAKEN);
    }
    m.spend(10);
    ground_tail(m)
}

/// Ammo for the weapon player `p` carries (`+$99` if it is 4, otherwise `+$98`;
/// $FF = nothing), up to 999, with its marker; with the pistol it only gives
/// points. Original: `Item_GiveAmmo_ToPlayer_032c12`.
pub fn give_ammo(m: &mut impl Memory, t: u32, p: u8) {
    m.spend(8);
    let c = if branch(m, p != 0) { 20 } else { 30 };
    m.spend(c + 20 + RTS);
    let e = L::PLAYERS[usize::from(p != 0)];
    let weapon = m.read_u8(e + L::PLAYER_WEAPON);
    let uses_arg = weapon == L::WEAPON_USES_ARG;
    let c = if branch(m, !uses_arg) { 12 } else { 22 };
    m.spend(c + 8);
    let field = if uses_arg { L::P_ARG } else { L::P_KIND };
    let amount = m.read_u8(t + field);
    if branch(m, amount == L::NO_AMOUNT) {
        return;
    }
    m.spend(8);
    if branch(m, weapon == L::WEAPON_PISTOL) {
        m.spend(16);
        super::score::points_popup_for(m, t, e);
        return;
    }
    let mut ammo = m.read_u16(e + L::PLAYER_AMMO).wrapping_add(u16::from(amount));
    m.spend(32 + 38);
    if cycles::taken(m, ammo as i16 > L::MAX_AMMO as i16, 4) {
        ammo = L::MAX_AMMO;
    }
    m.write_u16(e + L::PLAYER_AMMO, ammo);
    super::score::ammo_popup_for(m, t, e);
}

/// Adds `+$98` bombs to player `p` (unless $FF), up to 99. Original:
/// `Item_GiveBombs_ToPlayer_032c7e`.
pub fn give_bombs(m: &mut impl Memory, t: u32, p: u8) {
    use crate::cycles::{branch, BRA, RTS};
    m.spend(8);
    let second = branch(m, p != 0);
    m.spend(20 + if second { 0 } else { BRA } + 16);
    let e = L::PLAYERS[usize::from(p != 0)];
    let amount = m.read_u8(t + L::P_KIND);
    if branch(m, amount == L::NO_AMOUNT) {
        m.spend(RTS);
        return;
    }
    let n = m.read_u8(e + L::PLAYER_BOMBS).wrapping_add(amount);
    m.spend(32);
    let c = if branch(m, u16::from(n) <= L::MAX_BOMBS as u16) { 0 } else { 4 };
    m.spend(c + 12 + RTS);
    m.write_u8(e + L::PLAYER_BOMBS, n.min(L::MAX_BOMBS as u8));
}

/// Adds `+$98` projectiles to the Slug (unless $FF). Original:
/// `Slug_AddGaugeFromField98_02a28e`.
pub fn slug_add_shells(m: &mut impl Memory, t: u32) {
    m.spend(36 + RTS);
    let amount = m.read_u8(t + L::P_KIND);
    if branch(m, amount == L::NO_AMOUNT) {
        return;
    }
    m.spend(36);
    let n = m.read_u8(L::SLUG + L::SLUG_SHELLS).wrapping_add(amount);
    m.write_u8(L::SLUG + L::SLUG_SHELLS, n);
}

/// Repairs the Slug by `amount` points (up to $30) with its sound. Returns
/// `true` (C) if it was already whole and nothing is done. Original:
/// `Slug_AddHP_02a2ba`.
pub fn slug_repair(m: &mut impl Memory, amount: u16) -> bool {
    m.spend(36 + RTS);
    let hp = m.read_u16(L::SLUG + L::SLUG_HP) as i16;
    if branch(m, hp >= L::SLUG_MAX_HP) {
        m.spend(20);
        return true;
    }
    let hp = hp.wrapping_add(amount as i16);
    m.spend(24 + 62);
    cycles::taken(m, hp > L::SLUG_MAX_HP, 4);
    let hp = hp.min(L::SLUG_MAX_HP);
    m.write_u16(L::SLUG + L::SLUG_HP, hp as u16);
    sound::play(m, L::SND_REPAIR);
    false
}

/// Gives the player weapon `weapon` with `amount`; in state 2 the warning
/// sounds; and marks the new weapon with its blinking. Original:
/// `Item_GiveAmmo_09a858` (with `$032CBA`).
pub fn give_weapon(m: &mut impl Memory, p: PlayerId, weapon: u8, amount: u8) {
    // From `$09A858`; at the end, `$032CBA`.
    m.spend(32 + 32 + 44);
    weapons::set_weapon_and_ammo(m, p, weapon, amount);
    let e = L::PLAYERS[p.index()];
    let alert = m.read_u8(e + L::PLAYER_STATE) == L::PLAYER_STATE_ALERT;
    if cycles::taken(m, alert, 46) {
        sound::play(m, L::SND_WEAPON);
    }
    m.write_u8(e + L::PLAYER_FLASH, L::WEAPON_FLASH);
    let s = m.read_u8(e + L::PLAYER_STATUS);
    m.write_u8(e + L::PLAYER_STATUS, s | L::NEW_WEAPON);
}

/// Picked up (`k` 0–3, a different sprite each): a couple of frames with high
/// priority, then rises. Original: `Item_Taken_SndA_09ae26` …
/// `Item_Taken_SndD_09ae3e` (with `Item_Taken_Common_09ae42`).
pub fn taken(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(if k == 3 { 4 } else { 14 } + 108);
    anim::alloc_entry(m, t, L::TAKEN_GFX + k as u16);
    m.write_u16(t + L::TAKEN_TIMER, L::TAKEN_FRAMES);
    anim::set_attr(m, t, L::TAKEN_ATTR);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, a & L::ATTR_KEEP);
    m.write_u32(t + T::HANDLER, L::TAKEN_LOOP);
    taken_loop(m)
}

/// Original: `Item_Taken_Common_09ae42+$28`.
pub fn taken_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    let n = m.read_u16(t + L::TAKEN_TIMER).wrapping_sub(1);
    m.write_u16(t + L::TAKEN_TIMER, n);
    let go = (n as i16) <= 0;
    when(m, t, go, L::TAKEN_RISE);
    m.spend(10);
    cull(m)
}

/// Rises with its animation and ends when that does. Original:
/// `Item_Taken_Rise_09ae8e`.
pub fn taken_rise(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(84);
    anim::alloc_entry(m, t, L::RISE_GFX);
    anim::start(m, t, L::S_RISE);
    m.write_u32(t + T::HANDLER, L::RISE_LOOP);
    taken_rise_loop(m)
}

/// Original: `Item_Taken_Rise_09ae8e+$1C`.
pub fn taken_rise_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if cycles::taken(m, done, 8) {
        return tasks::finish(m);
    }
    m.spend(10);
    cull(m)
}

/// Item from the mission's debug marker: appears at the marker's position, with
/// its data, and the task ends. Original: `Item_SpawnAtOffset_09b872`.
pub fn spawn_at_mark(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28 + 96 + 8);
    let mark = super::scroll::mission_mark(m);
    let right = m.read_u16(t + L::P_KIND) == 0;
    let c = if branch(m, !right) { 4 } else { 14 };
    m.spend(c);
    let x = if right {
        mark.pos.0.wrapping_add(mark.d3)
    } else {
        mark.pos.0.wrapping_sub(mark.d3)
    };
    m.write_u16(t + L::X, x);
    m.write_u16(t + L::Y, mark.pos.1.wrapping_add(L::MARK_DY));
    for (f, b) in L::MARK_FIELDS.into_iter().zip(mark.bytes) {
        m.write_u8(t + f, b);
    }
    let kind = m.read_u8(t + L::P_KIND);
    let o = spawn_here(m, t, kind, L::MARK_ARG_FIELD);
    branch(m, o.is_none());
    if let Some(o) = o {
        m.spend(36);
        let h = m.read_u32(o + T::HANDLER);
        m.write_u32(o + L::NEXT_HANDLER, h);
        m.write_u32(o + T::HANDLER, L::APPEAR);
    }
    tasks::finish(m)
}

/// Appearance of the item (if there are not already too many on the ground);
/// when the animation ends goes on with its routine. Original: `$09A8BE`.
pub fn appear(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    m.write_u8(t + L::STATE, L::ON_GROUND);
    let full = m.read_u8(L::ON_GROUND_PREV) as i8 >= L::ON_GROUND_MAX;
    if cycles::taken(m, full, 24) {
        tasks::kill_children(m, t);
        return tasks::finish(m);
    }
    m.spend(84);
    anim::alloc_entry(m, t, L::APPEAR_GFX);
    anim::start(m, t, L::APPEAR_SCRIPT);
    m.write_u32(t + T::HANDLER, L::APPEAR_RUN);
    appear_run(m)
}

/// Original: `$09A8FA`.
pub fn appear_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(32);
    platforms::move_with_scene(m, t);
    let done = anim::step(m, t);
    if cycles::taken(m, done, 40) {
        super::video::release_task_entries(m, t);
        let h = m.read_u32(t + L::NEXT_HANDLER);
        m.write_u32(t + T::HANDLER, h);
    }
    m.spend(10);
    ground_tail(m)
}

// ---------------------------------------------------------------------------
// Ammo that keeps changing weapon (template 288) and fixed item (317).
// ---------------------------------------------------------------------------

/// Script of the current weapon in the sequence (`+$76`, index `+$7A`; $FF =
/// back to the start). Original: `Item_SetMapFromSeq_09a87e`.
fn seq_anim(m: &mut impl Memory, t: u32) {
    m.spend(50 + 46 + RTS);
    let seq = m.read_u32(t + L::SEQ);
    let pos = u32::from(m.read_u16(t + L::SEQ_POS));
    let mut k = m.read_u8(seq + pos);
    if cycles::taken(m, k == L::SEQ_END, 36) {
        m.write_u16(t + L::SEQ_POS, 0);
        k = m.read_u8(seq);
    }
    let a = m.read_u32(L::SEQ_SCRIPTS + u32::from(k & 3) * 4);
    if cycles::taken(m, a != T::NIL, 16) {
        anim::start(m, t, a);
    }
}

/// Template 288: ammo crate that alternates between the weapons of sequence
/// `+$98` (up to 10), fading between them. Original:
/// `Item_Tmpl288_AmmoSeq_09aa90`.
pub fn ammo_seq(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60 + 144);
    anim::alloc_entry(m, t, L::AMMO_GFX);
    let k = m.read_u8(t + L::P_KIND);
    cycles::taken(m, k > L::SEQ_LAST, 4);
    let k = k.min(L::SEQ_LAST) & 0xF;
    let seq = m.read_u32(L::SEQS + u32::from(k) * 4);
    m.write_u32(t + L::SEQ, seq);
    m.write_u16(t + L::SEQ_POS, 0);
    seq_anim(m, t);
    m.write_u8(t + L::NO_PICKUP, L::AMMO_NO_PICKUP);
    anim::set_attr(m, t, L::POW_ATTR);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, a & L::ATTR_KEEP);
    ammo_seq_show(m)
}

/// Shows the weapon for a while. Original: `Item_AmmoSeq_Show_09aae2`.
pub fn ammo_seq_show(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(52);
    m.write_u8(t + L::SEQ_SCALE, L::SEQ_FULL);
    m.write_u16(t + L::SEQ_TIMER, L::SEQ_SHOW_FRAMES);
    m.write_u32(t + T::HANDLER, L::SEQ_SHOW_LOOP);
    ammo_seq_show_loop(m)
}

/// Original: `Item_AmmoSeq_Show_09aae2+$12`.
pub fn ammo_seq_show_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(28);
    let n = m.read_u16(t + L::SEQ_TIMER).wrapping_sub(1);
    m.write_u16(t + L::SEQ_TIMER, n);
    let go = n as i16 <= 0;
    when(m, t, go, L::SEQ_FADE_OUT);
    ammo_seq_common(m)
}

/// Falls, animates and, if a player touches it, gives them the weapon it shows.
/// Original: `Item_AmmoSeq_Show_09aae2+$26`.
fn ammo_seq_common(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(48);
    collision::fall(m, t);
    anim::step(m, t);
    let got = pickup::item_toucher(m, t, L::PICKBOX_A);
    branch(m, got.is_none());
    if let Some((p, _)) = got {
        m.spend(174);
        let seq = m.read_u32(t + L::SEQ);
        let pos = u32::from(m.read_u16(t + L::SEQ_POS));
        let k = u32::from(m.read_u8(seq + pos) & 3);
        let weapon = m.read_u8(L::SEQ_WEAPONS + k);
        let amount = m.read_u8(L::SEQ_AMOUNTS + k);
        give_weapon(m, PlayerId::from_index(p), weapon, amount);
        m.write_u8(t + L::SEQ_SCALE, L::SEQ_FULL);
        m.write_u32(t + T::HANDLER, L::TAKEN[0]);
    }
    m.spend(10);
    ground_tail(m)
}

/// Shrinks. Original: `Item_AmmoSeq_FadeOut_09ab5c`.
pub fn ammo_seq_fade_out(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(40);
    m.write_u16(t + L::SEQ_TIMER, 0);
    m.write_u32(t + T::HANDLER, L::SEQ_FADE_OUT_LOOP);
    ammo_seq_fade_out_loop(m)
}

/// Original: `Item_AmmoSeq_FadeOut_09ab5c+$A`.
pub fn ammo_seq_fade_out_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(82);
    let i = m.read_u16(t + L::SEQ_TIMER);
    let s = m.read_u8(L::SEQ_RAMP.wrapping_add(i as i16 as u32));
    m.write_u8(t + L::SEQ_SCALE, s);
    m.write_u16(t + L::SEQ_TIMER, i.wrapping_add(1));
    let go = i.wrapping_add(1) == L::SEQ_RAMP_LEN;
    when(m, t, go, L::SEQ_FADE_IN);
    m.spend(10);
    ammo_seq_common(m)
}

/// Goes to the next weapon and grows. Original: `Item_AmmoSeq_FadeIn_09ab8e`.
pub fn ammo_seq_fade_in(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(56);
    let p = m.read_u16(t + L::SEQ_POS).wrapping_add(1);
    m.write_u16(t + L::SEQ_POS, p);
    seq_anim(m, t);
    m.write_u32(t + T::HANDLER, L::SEQ_FADE_IN_LOOP);
    ammo_seq_fade_in_loop(m)
}

/// Original: `Item_AmmoSeq_FadeIn_09ab8e+$E`.
pub fn ammo_seq_fade_in_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(78);
    let i = m.read_u16(t + L::SEQ_TIMER);
    let s = m.read_u8(L::SEQ_RAMP.wrapping_add(i as i16 as u32));
    m.write_u8(t + L::SEQ_SCALE, s);
    let i = i.wrapping_sub(1);
    m.write_u16(t + L::SEQ_TIMER, i);
    let go = i == 0;
    when(m, t, go, L::SEQ_SHOW);
    m.spend(10);
    ammo_seq_common(m)
}

/// Template 317: fixed item on the ground with its cell scenery. Original:
/// `Item_Tmpl317_Static_09bb56`.
pub fn static_prop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(132);
    collision::snap_to_ground(m, t);
    super::scroll::blit_cells(m, t, L::STATIC_CELLS);
    anim::alloc_entry(m, t, L::STATIC_GFX);
    anim::start(m, t, L::STATIC_ANIM);
    m.write_u32(t + T::HANDLER, L::STATIC_LOOP);
    static_prop_loop(m)
}

/// Original: `Item_Tmpl317_Static_09bb56+$2C`.
pub fn static_prop_loop(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(42);
    platforms::move_with_scene(m, t);
    anim::step(m, t);
    cull(m)
}

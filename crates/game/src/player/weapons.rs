//! Player weapons, ammo and bombs.
//!
//! Based on `asm/player/core_032aa8.s` ("Munición / armas" section) in the
//! decompilation.

use crate::entity::{Entity, PlayerId};
use crate::mem::Memory;

/// Player weapons (entity "weapon" field). Checked by playing with each id; the
/// code agrees: 4 gives the most ammo per pickup (`AMMO_PER_PICKUP`), fires
/// without waiting for the arm and takes the separate amount from crates
/// (`+$99`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Weapon {
    Pistol = 0,
    Shotgun = 1,
    FlameShot = 2,
    RocketLauncher = 3,
    HeavyMachineGun = 4,
}

impl Weapon {
    pub fn from_id(id: u8) -> Option<Self> {
        Some(match id {
            0 => Weapon::Pistol,
            1 => Weapon::Shotgun,
            2 => Weapon::FlameShot,
            3 => Weapon::RocketLauncher,
            4 => Weapon::HeavyMachineGun,
            _ => return None,
        })
    }
}

pub const MAX_AMMO: u16 = 999;
pub const MAX_BOMBS: u8 = 99;
/// Shown by the HUD as "∞" (pistol).
pub const INFINITE_AMMO: u16 = 0xFFFF;
/// In an item, the amount that means "gives nothing".
pub const ITEM_GIVES_NOTHING: u8 = 0xFF;

/// Ammo each weapon gives when picked up, by weapon id (the pistol's is
/// unused). Original: `Player_WeaponAmmoTbl`, 4-byte entries
/// `{maximum, per pickup}` of which the second word is used.
const AMMO_PER_PICKUP: [u16; 5] = [10, 10, 15, 20, 150];

fn ammo_per_pickup(weapon_id: u8) -> u16 {
    // The original table only covers 0..4; with higher ids the game would read
    // the data that follows. It does not happen in practice.
    AMMO_PER_PICKUP.get(usize::from(weapon_id)).copied().unwrap_or(0)
}

/// Changes the player's weapon and gives ammo.
///
/// * Different weapon: ammo is **replaced** by `amount`, or by the weapon's
///   default if `amount == 0`.
/// * Same weapon: the default is **added** if `amount != 0`, and nothing if
///   `amount == 0`. (The condition is inverted compared to the other case. That
///   is what the original does; it goes unnoticed because weapon crates always
///   pass `amount == 0` or the default amount.)
/// Original: `Player_SetWeaponAndAmmo` + `Player_SetAmmoForWeapon`.
pub fn set_weapon_and_ammo(m: &mut impl Memory, player: PlayerId, weapon_id: u8, amount: u8) {
    use crate::cycles::{branch, taken};
    let p = Entity::player(player);
    m.spend(84 + 16);
    let c = if branch(m, player.index() != 0) { 20 } else { 30 };
    m.spend(c + 36);
    let same = p.weapon_id(m) == weapon_id;
    branch(m, !same);
    m.spend(8 + 16 + if same { 38 } else { 12 });
    // Loads the default ammo: same weapon if `amount` is not 0, different
    // weapon if it is.
    taken(m, (amount != 0) == same, 24);
    if same {
        let extra = if amount != 0 { ammo_per_pickup(weapon_id) } else { 0 };
        let ammo = p.ammo(m).wrapping_add(extra);
        p.set_ammo(m, ammo);
    } else {
        let ammo = if amount == 0 { ammo_per_pickup(weapon_id) } else { u16::from(amount) };
        p.set_ammo(m, ammo);
    }
    p.set_weapon_id(m, weapon_id);
}

/// Reloads the current weapon with one pickup, up to 999. Does nothing with the
/// pistol. Original: `Player_RefillAmmoClamp999`.
pub fn refill_ammo(m: &mut impl Memory, player: PlayerId) {
    let p = Entity::player(player);
    let w = p.weapon_id(m);
    if w == Weapon::Pistol as u8 {
        return;
    }
    let ammo = clamp_ammo(p.ammo(m).wrapping_add(ammo_per_pickup(w)));
    p.set_ammo(m, ammo);
}

/// Adds up to [`MAX_AMMO`] (signed comparison, like the original).
fn clamp_ammo(v: u16) -> u16 {
    if (v as i16) > MAX_AMMO as i16 { MAX_AMMO } else { v }
}

/// What shows when picking up ammo/bombs (implemented by the item and score
/// systems).
pub trait PickupEffects<M: Memory> {
    /// Original: `Score_Popup_ForPlayer`.
    fn score_popup(&mut self, m: &mut M, player: PlayerId);
    /// Original: `Entity_AllocByPlayerSlot`.
    fn weapon_pickup_marker(&mut self, m: &mut M, player: PlayerId);
}

/// An ammo item (`item`) gives its amount to the player.
///
/// The heavy machine gun uses the item's alternative amount. With the pistol no
/// ammo is added: only the pickup indicator appears.
/// Original: `Item_GiveAmmo_ToPlayer`.
pub fn give_ammo_from_item<M: Memory>(
    m: &mut M,
    fx: &mut impl PickupEffects<M>,
    player: PlayerId,
    item: Entity,
) {
    let p = Entity::player(player);
    let w = p.weapon_id(m);
    let amount = if w == Weapon::HeavyMachineGun as u8 { item.item_amount_alt(m) } else { item.item_amount(m) };
    if amount == ITEM_GIVES_NOTHING {
        return;
    }
    if w == Weapon::Pistol as u8 {
        fx.weapon_pickup_marker(m, player);
        return;
    }
    let ammo = clamp_ammo(p.ammo(m).wrapping_add(u16::from(amount)));
    p.set_ammo(m, ammo);
    fx.score_popup(m, player);
}

/// A bomb item gives its amount to the player, up to 99. Original:
/// `Item_GiveBombs_ToPlayer`.
pub fn give_bombs_from_item(m: &mut impl Memory, player: PlayerId, item: Entity) {
    let amount = item.item_amount(m);
    if amount == ITEM_GIVES_NOTHING {
        return;
    }
    let p = Entity::player(player);
    let total = p.bombs(m).wrapping_add(amount);
    // The original compares the low word of d0, whose high byte is already 0 in
    // every call: same as comparing the byte unsigned.
    p.set_bombs(m, total.min(MAX_BOMBS));
}

/// Ammo for the HUD: [`INFINITE_AMMO`] with the pistol. Original:
/// `Player_GetAmmoOrFFFF`.
pub fn ammo_for_hud(m: &mut impl Memory, p: Entity) -> u16 {
    if p.weapon_id(m) == Weapon::Pistol as u8 { INFINITE_AMMO } else { p.ammo(m) }
}

/// Uses up a bomb if any are left; returns whether it could be thrown.
/// Original: `Player_DecBombs`.
pub fn use_bomb(m: &mut impl Memory, p: Entity) -> bool {
    let b = p.bombs(m);
    if b == 0 {
        return false;
    }
    p.set_bombs(m, b - 1);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestRam;

    struct NoFx;
    impl<M: Memory> PickupEffects<M> for NoFx {
        fn score_popup(&mut self, _: &mut M, _: PlayerId) {}
        fn weapon_pickup_marker(&mut self, _: &mut M, _: PlayerId) {}
    }

    #[test]
    fn pickup_same_weapon_adds() {
        let mut m = TestRam::default();
        let p = Entity::player(PlayerId::P1);
        set_weapon_and_ammo(&mut m, PlayerId::P1, Weapon::Shotgun as u8, 0);
        assert_eq!(p.ammo(&mut m), 10);
        set_weapon_and_ammo(&mut m, PlayerId::P1, Weapon::HeavyMachineGun as u8, 0);
        assert_eq!(p.ammo(&mut m), 150);
        refill_ammo(&mut m, PlayerId::P1);
        assert_eq!(p.ammo(&mut m), 300);
        p.set_ammo(&mut m, 900);
        refill_ammo(&mut m, PlayerId::P1);
        assert_eq!(p.ammo(&mut m), 999);
        set_weapon_and_ammo(&mut m, PlayerId::P1, Weapon::Shotgun as u8, 0);
        p.set_ammo(&mut m, 100);
        // Same weapon with an amount: adds the default (10), not 50.
        set_weapon_and_ammo(&mut m, PlayerId::P1, Weapon::Shotgun as u8, 50);
        assert_eq!(p.ammo(&mut m), 110);
        set_weapon_and_ammo(&mut m, PlayerId::P1, Weapon::Shotgun as u8, 0);
        assert_eq!(p.ammo(&mut m), 110);
        set_weapon_and_ammo(&mut m, PlayerId::P1, Weapon::FlameShot as u8, 30);
        assert_eq!(p.ammo(&mut m), 30);
        assert_eq!(p.weapon_id(&mut m), Weapon::FlameShot as u8);
    }

    #[test]
    fn bombs_clamp_and_use() {
        let mut m = TestRam::default();
        let p = Entity::player(PlayerId::P2);
        let item = Entity::from_raw(0x10_2000);
        item.set_item_amount(&mut m, 90);
        p.set_bombs(&mut m, 20);
        give_bombs_from_item(&mut m, PlayerId::P2, item);
        assert_eq!(p.bombs(&mut m), 99);
        assert!(use_bomb(&mut m, p));
        assert_eq!(p.bombs(&mut m), 98);
        p.set_bombs(&mut m, 0);
        assert!(!use_bomb(&mut m, p));
    }

    #[test]
    fn ammo_from_item() {
        let mut m = TestRam::default();
        let p = Entity::player(PlayerId::P1);
        let item = Entity::from_raw(0x10_2000);
        p.set_weapon_id(&mut m, Weapon::Shotgun as u8);
        p.set_ammo(&mut m, 990);
        item.set_item_amount(&mut m, 50);
        give_ammo_from_item(&mut m, &mut NoFx, PlayerId::P1, item);
        assert_eq!(p.ammo(&mut m), 999);
        assert_eq!(ammo_for_hud(&mut m, p), 999);
    }
}

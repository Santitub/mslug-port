//! Player voices and jingles.
//!
//! Based on `asm/player/core_032aa8.s` (`Player_PlayWeaponMusicIfFlag`,
//! `Player_PlayLifeMusic`).

use crate::entity::{Entity, PlayerId};
use crate::layout::{entity::STATUS_WEAPON_CHANGED, rom::WEAPON_VOICE};
use crate::mem::Memory;

/// Sound output (implemented by the sound system).
pub trait Sound<M: Memory> {
    /// Queues a sound code. Original: `InputGuardCall219c` ($2352), the common
    /// entry for requests to the sound driver.
    fn play(&mut self, m: &mut M, code: u16);
}

/// "No sound" code in the tables.
pub const NO_SOUND: u16 = 0xFFFF;

/// If the player has just changed weapon, announces the new one ("Heavy Machine
/// Gun!"...). Returns whether a change was pending. Original:
/// `Player_PlayWeaponMusicIfFlag`.
pub fn announce_new_weapon<M: Memory>(m: &mut M, snd: &mut impl Sound<M>, p: Entity) -> bool {
    let f = p.status_flags(m);
    if f & STATUS_WEAPON_CHANGED == 0 {
        return false;
    }
    p.set_status_flags(m, f & !STATUS_WEAPON_CHANGED);
    let voice = WEAPON_VOICE.get(usize::from(p.weapon_id(m))).copied().unwrap_or(NO_SOUND);
    if voice != NO_SOUND {
        snd.play(m, voice);
    }
    true
}

/// "Extra life" sound of each player.
pub const EXTRA_LIFE_SOUND: [u16; 2] = [0x1123, 0x1087];

/// Plays the sound of the player that owns `e` (P1, or anything else = P2).
/// Original: `Player_PlayLifeMusic`.
pub fn play_life_sound<M: Memory>(m: &mut M, snd: &mut impl Sound<M>, e: Entity) {
    let p = if e.owner(m) == Entity::player(PlayerId::P1) { PlayerId::P1 } else { PlayerId::P2 };
    snd.play(m, EXTRA_LIFE_SOUND[p.index()]);
}

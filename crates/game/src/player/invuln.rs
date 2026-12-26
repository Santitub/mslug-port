//! Player invulnerability (blinking after damage or respawn).
//!
//! Based on `asm/player/core_032aa8.s` ("Invulnerabilidad" section) in the
//! decompilation.

use crate::entity::Entity;
use crate::layout::{entity::STATUS_WEAPON_CHANGED, rom::BLINK_ATTR_FIELDS};
use crate::mem::Memory;

/// Blinking frames after picking up a weapon.
pub const PICKUP_BLINK_FRAMES: u8 = 5;

/// Starts the short pickup blink and flags that the weapon music must play.
/// Original: `Player_StartInvuln5`.
pub fn start_pickup_blink(m: &mut impl Memory, p: Entity) {
    p.set_invuln_timer(m, PICKUP_BLINK_FRAMES);
    let f = p.status_flags(m);
    p.set_status_flags(m, f | STATUS_WEAPON_CHANGED);
}

/// Advances the blink one frame: while it lasts, the sprite attribute
/// alternates following a table; at the end it goes back to normal. Original:
/// `Player_InvulnBlinkStep`.
pub fn blink_step(m: &mut impl Memory, p: Entity) {
    let t = p.invuln_timer(m);
    if t == 0 {
        let base = p.sprite_attr_base(m);
        p.set_sprite_attr(m, base);
        return;
    }
    let t = t - 1;
    p.set_invuln_timer(m, t);
    let field = BLINK_ATTR_FIELDS[usize::from(t & 15)];
    let attr = p.field_u16(m, field);
    p.set_sprite_attr(m, attr);
}

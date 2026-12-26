//! What the debug menus offer to force in the game.

use super::Force;

/// What can be forced.
#[derive(Clone, Copy)]
pub enum What {
    /// Mission template and its parameters (as in some spawn of the ROM lists),
    /// and how much higher it appears.
    Object(u16, [u8; 8], i16),
    Write(Force),
}

/// `RANK_TIMER`: seconds left on the HUD.
const fn time(v: u8) -> What {
    What::Write(Force::Poke { at: mslug_game::layout::script::RANK_TIMER, bytes: [0, v, 0, 0, 0, 0, 0, 0], len: 2 })
}

const fn object(kind: u16, a: u8, b: u8, c: u8, d: u8, e: u8) -> What {
    What::Object(kind, [a, b, c, d, e, 0, 0, 0], 0)
}

/// Name (Spanish, English) and what it is. The boxes carry the ammo in the
/// first byte.
pub const FORCED: &[(&str, &str, What)] = &[
    ("Ametralladora pesada", "Heavy machine gun", object(284, 200, 0, 0, 0, 0)),
    ("Lanzacohetes", "Rocket launcher", object(285, 30, 0, 0, 0, 0)),
    ("Escopeta", "Shotgun", object(286, 30, 0, 0, 0, 0)),
    ("Lanzallamas", "Flame shot", object(287, 30, 0, 0, 0, 0)),
    ("Bombas", "Bombs", object(290, 10, 10, 0, 0, 0)),
    ("Ammo", "Ammo", object(289, 10, 100, 0, 0, 0)),
    ("Gasolina (arregla el Slug)", "Gas (repairs the Slug)", object(291, 16, 0, 0, 0, 0)),
    ("Metal Slug", "Metal Slug", object(292, 3, 0, 0, 0, 0)),
    ("Comida", "Food", object(303, 0, 200, 0, 0, 0)),
    ("Prisionero", "Prisoner", object(107, 0, 0, 0, 0, 0)),
    ("Soldado", "Soldier", object(1, 0, 0x3C, 0x3C, 5, 0)),
    ("Soldado con escudo", "Shield soldier", object(108, 1, 1, 0, 0, 0)),
    ("Tanque", "Tank", object(55, 1, 0, 1, 1, 0)),
    ("Avión", "Plane", What::Object(75, [0, 0, 2, 0, 1, 0, 0, 0], 0x60)),
    ("Allen", "Allen", object(328, 0, 0, 0, 0, 0)),
    ("Reloj a 60", "Clock to 60", time(60)),
    ("Reloj a 1 (se acaba)", "Clock to 1 (time up)", time(1)),
    ("Datos de depuración del juego", "The game's debug data", What::Write(Force::Flip { at: mslug_game::layout::mission::DEBUG, bits: mslug_game::layout::mission::DEBUG_HUD })),
];
pub const FORCED_LEN: usize = FORCED.len();

/// Where the objects appear relative to the player.
pub const PLACES: [(&str, &str, i16, i16); 3] =
    [("A la derecha", "To the right", 0x60, 0x20), ("A la izquierda", "To the left", -0x60, 0x20), ("Encima", "Above", 0, 0x60)];
pub const PLACES_LEN: usize = PLACES.len();

/// Entry `force` of [`FORCED`] at place `place` of [`PLACES`].
pub fn pick(force: usize, place: usize) -> Force {
    let (_, _, dx, dy) = PLACES[place];
    match FORCED[force].2 {
        What::Object(kind, params, up) => Force::Spawn { kind, dx, dy: dy + up, params },
        What::Write(f) => f,
    }
}

/// Does it appear somewhere?
pub fn placed(force: usize) -> bool {
    matches!(FORCED[force].2, What::Object(..))
}

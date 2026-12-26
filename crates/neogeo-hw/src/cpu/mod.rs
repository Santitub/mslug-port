//! CPU layer: M68000 and Z80, the two processors of the Neo Geo.
//!
//! - `m68k`: main CPU at 12 MHz (game, logic, I/O of the 68k bus).
//! - `z80`: sound CPU at 4 MHz (YM2610 driver).
//!
//! They are the `m68k` and `z80` crates of the upstream project
//! `neogeo-rs v31`.

pub mod m68k;
pub mod z80;

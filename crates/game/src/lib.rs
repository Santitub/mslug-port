//! # Metal Slug in readable Rust
//!
//! **Hand-written** from the decompilation: each function
//! comes from understanding the original routine, with its own names and Rust
//! types, **without** 68000 registers or ROM addresses in the logic.
//!
//! * [`input`] — controllers
//! * [`player`] — the player (weapons, ammo, bombs, invulnerability...)
//! * [`system`] — everything else: boot, interrupts, task scheduler, sound
//!   queue, palettes, video, enemies, scenery, BIOS
//! * [`state`] / [`entity`] — global state and named entities
//!
//! State is read and written through the [`mem::Memory`] trait, so every
//! routine can be checked against the ROM; field offsets live **only** in
//! [`layout`].
//!
//! Rules for working on it: `docs/CONTRIBUTING.md`.

pub mod boot;
pub mod cycles;
pub mod entity;
pub mod input;
pub mod layout;
pub mod mem;
pub mod player;
pub mod state;
pub mod system;
pub mod tweaks;

pub use entity::{Entity, PlayerId};
pub use mem::{Flow, Machine, Memory, Regs};
pub use state::Game;

//! `pydmg-neogeo` — core of the Neo Geo emulator in Rust.
//!
//! This crate reorganises the upstream project `neogeo-rs v31` following the
//! hardware architecture of the Neo Geo:
//!
//! ```text
//! neogeo/
//!   audio/    YM2610 + Z80 audio bus
//!   cpu/      Motorola 68000 + Zilog Z80
//!   graphics/ LSPC + palette + scanline render
//!   memory/   68k bus + ROM loader + uPD4990A RTC
//!   neogeo/   System / SystemConfig (glue)
//! ```

#![forbid(unsafe_code)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::module_name_repetitions,
    clippy::cast_possible_truncation,
    clippy::cast_lossless
)]

pub mod audio;
pub mod cpu;
pub mod graphics;
pub mod memory;
pub mod neogeo;
pub mod native;
pub mod replay;

// Modules re-exported under the flat names of `neogeo_core`
// (`neogeo_core::{rom, system, video, ...}`), so that code written for it
// compiles unchanged.

/// Whether it includes the emulated processors. The "port only" executable does
/// not: whatever is not ported stops instead of going on emulated.
pub const HAS_INTERPRETER: bool = cfg!(feature = "interprete");

pub use memory::bus::NeoGeoBus;
pub use memory::rom::{Cartridge, RomSet};
pub use neogeo::system::{Hardware, System, SystemConfig};

/// Flat alias: `pydmg_neogeo::rom` ≡ `pydmg_neogeo::memory::rom`.
pub use memory::rom;
/// Flat alias: `pydmg_neogeo::bus` ≡ `pydmg_neogeo::memory::bus`.
pub use memory::bus;
/// Flat alias: `pydmg_neogeo::upd4990a` ≡ `pydmg_neogeo::memory::upd4990a`.
pub use memory::upd4990a;
/// Flat alias: `pydmg_neogeo::system` ≡ `pydmg_neogeo::neogeo::system`.
pub use neogeo::system;
/// Flat alias: `pydmg_neogeo::video` ≡ `pydmg_neogeo::graphics::video`.
pub use graphics::video;
/// Flat alias: `pydmg_neogeo::lspc` ≡ `pydmg_neogeo::graphics::lspc`.
pub use graphics::lspc;
/// Flat alias: `pydmg_neogeo::palette_lut` ≡ `pydmg_neogeo::graphics::palette_lut`.
pub use graphics::palette_lut;
/// Flat alias: `pydmg_neogeo::ym2610` ≡ `pydmg_neogeo::audio::ym2610`.
pub use audio::ym2610;

//! Neo Geo memory subsystem.
//!
//! - `bus`: `NeoGeoBus` — official 68k memory map, I/O `$300000`-`$3FFFFF`,
//!   watchdog, HC259 system latch, palette RAM, memory card, etc.
//! - `prot`: cartridge protection devices (ALPHA-8921 / fatfury2, KOF98, Metal
//!   Slug X, SMA) ported from MAME.
//! - `cmc`: NEO-CMC42/CMC50 decryption of graphics (C/S) and M1 (`cmc_tables` =
//!   tables extracted from prot_cmc.cpp).
//! - `rom`: `RomSet`/`Cartridge` loader (folder, MAME/FBNeo ZIP, separate BIOS,
//!   SFIX/SM1 fallbacks, swap detection, etc.).
//! - `upd4990a`: NEC uPD4990A — RTC mapped to the 68k I/O, used by the BIOS.
//!
//! From `neogeo-rs v31 / crates/neogeo-core/src/{bus.rs,rom.rs,upd4990a.rs}`.

pub mod bus;
pub mod cmc;
pub mod cmc_tables;
pub mod prot;
pub mod pcm2;
pub mod pvc;
pub mod rom;
pub mod upd4990a;

//! Central structure of the console: glue between CPUs, bus, video and audio.
//!
//! Re-exports `System` and `SystemConfig`. The `NeoGeo` facade (module
//! `neogeo`) builds and gathers the pieces so that `main.rs` need not know the
//! details of each subsystem.

pub mod system;

pub use system::{Hardware, System, SystemConfig};

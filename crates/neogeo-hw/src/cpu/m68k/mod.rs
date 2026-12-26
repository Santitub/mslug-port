//! Motorola 68000 (M68K) CPU core.
//!
//! Partial but verified implementation (SingleStepTests/m68000) that covers the
//! subset used by the Neo Geo BIOS and common cartridges. From
//! `neogeo-rs v31 / crates/m68k`, without functional changes.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_lossless,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::module_name_repetitions,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal,
    clippy::wildcard_imports
)]

pub mod bus;
pub mod cpu;
pub mod ea;
pub mod exec;

pub use bus::{Bus, FlatBus};
pub use cpu::{Condition, Cpu, Exception, Size, StatusRegister};

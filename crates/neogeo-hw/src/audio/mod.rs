//! Neo Geo audio subsystem.
//!
//! - `ym2610`: Yamaha YM2610 chip (FM 4 ch + SSG 3 ch + ADPCM-A 6 ch + ADPCM-B
//!   1 ch).
//! - `fm`: its FM synthesis.
//! - `audio_bus`: bus seen by the Z80 (memory map, M1 banking, I/O ports, sound
//!   latch, NMI enable).
//!
//! From `neogeo-rs v31 / crates/neogeo-core/src/{ym2610.rs,audio.rs}`.

pub mod audio_bus;
mod fm;
pub mod ym2610;

/// Marks the stops of the sound program among the 68000 addresses (the rest is
/// the Z80 address).
pub const SOUND_STOP: u32 = 0x0100_0000;

/// Sound program that replaces the emulated Z80.
///
/// It advances with the same granularity as [`crate::cpu::z80::Cpu::step`]: one
/// instruction of the original per call, so that the chip receives each write
/// at its moment.
pub trait SoundProgram: Send + Sync {
    fn reset(&mut self);
    /// Advances one step and returns the T-states it lasts.
    fn step(&mut self, bus: &mut audio_bus::AudioBus) -> u32;
    /// Pending command from the 68000.
    fn request_nmi(&mut self);
    /// YM2610 timer.
    fn request_irq(&mut self);
    /// Address where it stopped because a part is missing (only if there is no
    /// emulated Z80 to go on with).
    fn stopped(&self) -> Option<u16> {
        None
    }
    fn boxed_clone(&self) -> Box<dyn SoundProgram>;
}

impl Clone for Box<dyn SoundProgram> {
    fn clone(&self) -> Self {
        self.boxed_clone()
    }
}

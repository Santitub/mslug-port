//! How the machine boots. Not in the original: the retail game has no way into
//! the sound test or the scene selector, and the test mode needs the button or
//! switch on the board.
//!
//! Set with `MSLUG_BOOT=test|soundtest|scenes|mission2..mission6` (at build or
//! run time) or with [`set`] (debug build settings).

use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Boot {
    /// Same as the original.
    #[default]
    Game,
    /// BIOS test mode, as with switch 1, but only once per power-on: leaving
    /// the menu resets the machine and goes to the game.
    BiosTest,
    /// Demo, title and cold boot go to the sound test.
    SoundTest,
    /// Same, but moves on by itself to the scene selector that follows.
    Scenes,
    /// Normal boot, but games start at that mission (`msg_select::select`).
    Mission2,
    Mission3,
    Mission4,
    Mission5,
    Mission6,
}

impl Boot {
    pub const ALL: [Boot; 9] = [
        Boot::Game,
        Boot::BiosTest,
        Boot::SoundTest,
        Boot::Scenes,
        Boot::Mission2,
        Boot::Mission3,
        Boot::Mission4,
        Boot::Mission5,
        Boot::Mission6,
    ];

    /// Name used in `MSLUG_BOOT` and in recordings.
    pub fn name(self) -> &'static str {
        match self {
            Boot::Game => "game",
            Boot::BiosTest => "test",
            Boot::SoundTest => "soundtest",
            Boot::Scenes => "scenes",
            Boot::Mission2 => "mission2",
            Boot::Mission3 => "mission3",
            Boot::Mission4 => "mission4",
            Boot::Mission5 => "mission5",
            Boot::Mission6 => "mission6",
        }
    }

    pub fn from_name(s: &str) -> Option<Boot> {
        Boot::ALL.into_iter().find(|b| b.name() == s)
    }

    /// Mission games start at (0 = the first), if not the original one.
    pub fn mission(self) -> Option<u8> {
        (self as u8).checked_sub(Boot::Mission2 as u8).map(|n| n + 1)
    }
}

/// Not set yet: `MSLUG_BOOT` decides.
const UNSET: u8 = 0xFF;
/// The test mode has already been shown since power-on.
const TEST_DONE: u8 = 0x80;
static MODE: AtomicU8 = AtomicU8::new(UNSET);

fn raw() -> u8 {
    let v = MODE.load(Relaxed);
    if v != UNSET {
        return v;
    }
    let env = std::env::var("MSLUG_BOOT").ok().and_then(|v| Boot::from_name(&v));
    set(env.or_else(|| option_env!("MSLUG_BOOT").and_then(Boot::from_name)).unwrap_or_default());
    MODE.load(Relaxed)
}

pub fn get() -> Boot {
    Boot::ALL[usize::from(raw() & !TEST_DONE)]
}

/// Also call it when power cycling, so that [`Boot::BiosTest`] applies again.
pub fn set(b: Boot) {
    MODE.store(b as u8, Relaxed);
}

pub fn to_sound_test() -> bool {
    matches!(get(), Boot::SoundTest | Boot::Scenes)
}

/// True only once per power-on.
pub fn take_bios_test() -> bool {
    let go = raw() == Boot::BiosTest as u8;
    if go {
        MODE.store(Boot::BiosTest as u8 | TEST_DONE, Relaxed);
    }
    go
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_missions() {
        for (i, b) in Boot::ALL.into_iter().enumerate() {
            assert_eq!(b as usize, i);
            assert_eq!(Boot::from_name(b.name()), Some(b));
        }
        assert_eq!(Boot::Scenes.mission(), None);
        assert_eq!((Boot::Mission2.mission(), Boot::Mission6.mission()), (Some(1), Some(5)));
    }

    #[test]
    fn bios_test_once_per_power_on() {
        set(Boot::BiosTest);
        assert!(take_bios_test() && !take_bios_test());
        assert_eq!(get(), Boot::BiosTest);
        set(Boot::BiosTest);
        assert!(take_bios_test());
        set(Boot::Scenes);
        assert!(!take_bios_test() && to_sound_test());
        set(Boot::Game);
        assert!(!to_sound_test());
    }
}

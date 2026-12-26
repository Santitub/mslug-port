//! Memory of the sound program: variables, channels, tracks and tables.

/// Single variables of the Z80 RAM.
pub mod ram {
    /// Round counter of the main loop.
    pub const TICK: u16 = 0xF800;
    /// Unserved timer ticks (0-2).
    pub const TICK_PENDING: u16 = 0xF801;
    /// Ticks since the last round, and those of the previous round.
    pub const TICK_COUNT: u16 = 0xF802;
    pub const TICKS_ELAPSED: u16 = 0xF803;
    /// Master volume of the music, with decimals (the whole part, at `+1`).
    pub const MASTER_FADE: u16 = 0xF804;
    pub const MASTER_VOLUME: u16 = 0xF805;
    /// What the master volume changes each tick.
    pub const FADE_STEP: u16 = 0xF806;
    /// Whether the master volume goes down (otherwise, up).
    pub const FADE_DOWN: u16 = 0xF808;
    /// 1 if the music advances a step on this tick.
    pub const TEMPO_STEP: u16 = 0xF809;
    /// ADPCM samples that have ended.
    pub const ADPCM_ENDED: u16 = 0xF80A;
    /// Selected YM port and register.
    pub const YM_LATCH: u16 = 0xF80B;
    pub const RING_READ: u16 = 0xF80F;
    pub const RING_WRITE: u16 = 0xF810;
    /// ROM bank in the windows.
    pub const BANK: u16 = 0xF811;
    pub const TMP_PITCH: u16 = 0xF812;
    pub const TMP_LEVEL: u16 = 0xF814;
    /// Received command minus `$20`.
    pub const SOUND_ID: u16 = 0xF815;
    /// The next command stops an effect instead of playing it.
    pub const STOP_NEXT: u16 = 0xF816;
    pub const TEMPO_PARAM: u16 = 0xF817;
    /// Speed at which the volume of the next music rises.
    pub const FADE_IN: u16 = 0xF818;
    pub const COMMAND_COUNT: u16 = 0xF819;
    /// Requested effect: number and group.
    pub const SFX_ID: u16 = 0xF81B;
    pub const COMMAND_GROUP: u16 = 0xF81C;
    pub const RANDOM: u16 = 0xF81D;

    /// SSG noise requested and written, and mixer requested and written.
    pub const SSG_NOISE: u16 = 0xF903;
    pub const SSG_MIXER: u16 = 0xF905;
    /// FM LFO requested and written.
    pub const FM_LFO: u16 = 0xFAA3;
    pub const FM_LFO_SET: u16 = 0xFAA4;

    /// Note about to be played.
    pub const NOTE: u16 = 0xFBF5;
    pub const NOTE_WAIT: u16 = 0xFBF6;
    pub const NOTE_HOLD: u16 = 0xFBF7;
    pub const NOTE_VOLUME: u16 = 0xFBF8;
    pub const NOTE_PATCH: u16 = 0xFBF9;
    pub const NOTE_BANK: u16 = 0xFBFB;

    /// Tempo and its adjustment: value (with decimals), target and speed.
    pub const TEMPO: u16 = 0xFDE6;
    pub const TEMPO_ADJUST: u16 = 0xFDEA;
    /// Tempo ratio (`$40` = normal).
    pub const TEMPO_RATIO: u16 = 0xFDEE;
    pub const SONG_TEMPO: u16 = 0xFDEF;
    /// Tempo accumulator.
    pub const TEMPO_ACC: u16 = 0xFDF0;

    pub const FREE_TRACK: u16 = 0xFF0A;
    pub const REPLY_TOGGLE: u16 = 0xFF0C;
    /// Position of the track being read.
    pub const SEQ_PTR: u16 = 0xFF0D;
    /// Ring of 16 commands from the 68000.
    pub const RING: u16 = 0xFFF0;
}

/// Sound channels: address of the first and how many there are.
pub mod channels {
    pub const SSG: [u16; 3] = [0xF81F, 0xF86B, 0xF8B7];
    pub const FM: [u16; 4] = [0xF907, 0xF96E, 0xF9D5, 0xFA3C];
    pub const ADPCM_A: [u16; 6] = [0xFAA5, 0xFACE, 0xFAF7, 0xFB20, 0xFB49, 0xFB72];
    pub const ADPCM_B: u16 = 0xFB9B;
}

/// Fields of a channel.
pub mod ch {
    /// Track that uses it.
    pub const TRACK: u16 = 0x00;
    /// 0 SSG, 1 FM, 2 ADPCM-A, 3 ADPCM-B.
    pub const KIND: u16 = 0x02;
    /// Copy of the track's flags.
    pub const FLAGS: u16 = 0x03;
    pub const PRIORITY: u16 = 0x04;
    /// Steps left for the note, and steps since it started.
    pub const HOLD: u16 = 0x05;
    pub const AGE: u16 = 0x06;
    pub const WAIT: u16 = 0x07;
    pub const NOTE: u16 = 0x08;
    pub const PITCH: u16 = 0x09;
    pub const VOLUME: u16 = 0x0B;
    pub const INSTRUMENT: u16 = 0x0C;
    /// Last pitch and volume sent to the chip.
    pub const SENT_PITCH: u16 = 0x0E;
    pub const SENT_LEVEL: u16 = 0x10;

    /// SSG: tuning, whether it is noise, mixer bits and effects.
    pub const SSG_TUNE: u16 = 0x11;
    pub const SSG_NOISE: u16 = 0x13;
    pub const SSG_MASK: u16 = 0x14;
    pub const SSG_ENVELOPE: u16 = 0x15;
    pub const SSG_TREMOLO: u16 = 0x23;
    pub const SSG_VIBRATO: u16 = 0x31;
    pub const SSG_GLIDE: u16 = 0x3F;

    /// FM: extra octave, chip channel code, operators with a note...
    pub const FM_OCTAVE: u16 = 0x11;
    pub const FM_CODE: u16 = 0x12;
    pub const FM_SLOTS: u16 = 0x13;
    /// The four operators (see [`super::op`]).
    pub const FM_OPS: u16 = 0x14;
    /// Algorithm requested (bit 7: new instrument) and written.
    pub const FM_ALGO: u16 = 0x38;
    pub const FM_ALGO_SENT: u16 = 0x39;
    pub const FM_PAN: u16 = 0x3A;
    pub const FM_PAN_SENT: u16 = 0x3B;
    pub const FM_KEY: u16 = 0x3C;
    pub const FM_KEY_SENT: u16 = 0x3D;
    pub const FM_TREMOLO: u16 = 0x3E;
    pub const FM_VIBRATO: u16 = 0x4C;
    pub const FM_GLIDE: u16 = 0x5A;

    /// ADPCM: bank and address of the sample table.
    pub const PCM_BANK: u16 = 0x11;
    pub const PCM_TABLE: u16 = 0x12;
    /// ADPCM-A: side written, side of the sample, start, end and state.
    pub const A_PAN_SENT: u16 = 0x14;
    pub const A_PAN: u16 = 0x15;
    pub const A_START: u16 = 0x16;
    pub const A_END: u16 = 0x18;
    pub const A_STATE: u16 = 0x1A;
    pub const A_ENVELOPE: u16 = 0x1B;
    /// ADPCM-B: speed, base note and the three parts of the sample.
    pub const B_RATE: u16 = 0x14;
    pub const B_ROOT: u16 = 0x16;
    pub const B_START: u16 = 0x17;
    pub const B_ATTACK: u16 = 0x19;
    pub const B_LOOP: u16 = 0x1B;
    pub const B_TAIL: u16 = 0x1D;
    pub const B_STATE: u16 = 0x1F;
    pub const B_REPEATS: u16 = 0x20;
    pub const B_PAN: u16 = 0x21;
    pub const B_PAN_SENT: u16 = 0x22;
    pub const B_ENVELOPE: u16 = 0x23;
    pub const B_TREMOLO: u16 = 0x31;
    pub const B_VIBRATO: u16 = 0x3F;
    pub const B_GLIDE: u16 = 0x4D;
}

/// Fields of an FM operator (9 bytes): seven chip registers and two more.
pub mod op {
    pub const SIZE: u16 = 9;
    pub const MULTIPLE: u16 = 0;
    pub const LEVEL: u16 = 1;
    /// Registers pending to be written (one bit per register).
    pub const DIRTY: u16 = 7;
    /// Level of the instrument, without the volume.
    pub const BASE_LEVEL: u16 = 8;
}

/// Sequencer tracks.
pub mod track {
    pub const SIZE: u16 = 0x23;
    pub const MUSIC: u16 = 0xFBFC;
    pub const MUSIC_COUNT: u16 = 14;
    pub const SFX: u16 = 0xFDF2;
    pub const SFX_COUNT: u16 = 8;

    /// Channel it uses (0 = none).
    pub const CHANNEL: u16 = 0x00;
    pub const PRIORITY: u16 = 0x02;
    pub const GROUP: u16 = 0x03;
    pub const BANK: u16 = 0x04;
    /// Command that started it, and how many commands had come by then.
    pub const ID: u16 = 0x05;
    pub const STARTED: u16 = 0x07;
    pub const FLAGS: u16 = 0x09;
    pub const INSTRUMENT: u16 = 0x0A;
    pub const VIBRATO: u16 = 0x0C;
    pub const TREMOLO: u16 = 0x0D;
    pub const GLIDE: u16 = 0x0E;
    pub const PAN: u16 = 0x0F;
    pub const BEND: u16 = 0x10;
    pub const VOLUME: u16 = 0x12;
    pub const PORTAMENTO: u16 = 0x13;
    pub const PTR: u16 = 0x14;
    pub const WAIT: u16 = 0x16;
    /// Values the next note repeats if it does not bring them.
    pub const LAST_NOTE: u16 = 0x17;
    pub const LAST_WAIT: u16 = 0x18;
    pub const LAST_HOLD: u16 = 0x19;
    pub const LAST_VOLUME: u16 = 0x1A;
    pub const GLIDE_FROM: u16 = 0x1B;
    /// Stack of loops and subroutines (6 bytes) and its index.
    pub const STACK: u16 = 0x1C;
    pub const STACK_TOP: u16 = 0x22;

    /// Marcas (`FLAGS`).
    pub const KEEP_CHANNEL: u8 = 0x01;
    pub const IS_MUSIC: u8 = 0x02;
    pub const PLAYING: u8 = 0x04;
    /// Just started or stopped: its channels are emptied.
    pub const RESET: u8 = 0x08;
    pub const SUSTAIN: u8 = 0x10;
    pub const HAS_NOTE: u8 = 0x20;
    pub const PORTAMENTO_ON: u8 = 0x40;
}

/// Tables of the fixed ROM (256 bytes per page).
pub mod table {
    /// Addresses and banks of instruments, music and effect groups.
    pub const BANKS: u16 = 0x0080;
    /// Signed semitone → pitch (low byte; the high one, at `+$80`).
    pub const SEMITONE: u16 = 0x1100;
    /// Pitch within the octave → FM register (high and low byte).
    pub const FM_FREQ_HI: u16 = 0x1200;
    pub const FM_FREQ_LO: u16 = 0x1300;
    /// Logarithm and exponential (high and low): they multiply by adding.
    pub const LOG: u16 = 0x1400;
    pub const EXP: u16 = 0x1500;
    pub const EXP_LO: u16 = 0x1600;
    /// Fraction of an octave → ADPCM-B speed factor.
    pub const OCTAVE: u16 = 0x1700;
    /// Volume → SSG level (0-127) and FM level (128-255).
    pub const LEVEL: u16 = 0x1800;
    pub const LEVEL_ADPCM: u16 = 0x1900;
    pub const PORTAMENTO: u16 = 0x1A00;
    /// Envelope speeds.
    pub const ENV_RATE_LO: u16 = 0x1B00;
    pub const ENV_RATE_HI: u16 = 0x1C00;
    pub const DEFAULT_PATCHES: u16 = 0x2509;
    /// Tempo of each piece of music.
    pub const SONG_TEMPO: u16 = 0x4B84;
    /// Empty music and effect: playing them stops what is playing.
    pub const SILENT_SONG: u16 = 0x24DE;
    pub const SILENT_SFX: u16 = 0x24F7;
}

/// RAM of the BIOS sound program (`sm1`), the part the port uses. What only the
/// samples and the rest of the unported code touch is known to be 0.
pub mod bios {
    /// Stack on boot and on serving commands 1 and 3.
    pub const STACK: u16 = 0xFFFC;
    /// Where command 1 leaves a `jp` to itself written.
    pub const PARKED_AT: u16 = 0xFFFD;
    /// Timbre table and mask table per channel (in ROM).
    pub const TIMER_TABLE: u16 = 0x2A1E;
    pub const CHANNEL_MASKS: u16 = 0x2A6C;
    /// 9-byte records of channels 3-5, and 7-byte ones of all.
    pub const CHANNEL_SLOTS: u16 = 0xFBEC;
    pub const CHANNEL_VOICES: u16 = 0xFC07;
    /// 16-byte records of the tracks (the first is skipped) and their waits.
    pub const TRACKS: u16 = 0xFC80;
    pub const TRACK_WAITS: u16 = 0xFC3A;
    /// Value of timer A (`+4` low, `+5` high).
    pub const TIMER: u16 = 0xFACE;
    /// SP on entering the timer.
    pub const TIMER_SP: u16 = 0xFE20;
    /// 0xFF until timer A (or B) has done its work.
    pub const TICK_A: u16 = 0xFE2D;
    pub const TICK_B: u16 = 0xFE2E;
    pub const STATUS: u16 = 0xFE32;
    pub const ADPCM_ENDED: u16 = 0xFE33;
    /// Mode of the device; changes what is silenced on boot.
    pub const MODE: u16 = 0xFE40;
    /// Slot of the request queue to look at next, and the queue.
    pub const SLOT: u16 = 0xFE46;
    pub const QUEUE: u16 = 0xFE48;
    pub const SLOT_NOW: u16 = 0xFE5C;
    /// Slot where the next request is written.
    pub const SLOT_FREE: u16 = 0xFE47;
    /// Command being served and what each one is (in ROM).
    pub const COMMAND: u16 = 0xFE39;
    pub const COMMAND_KINDS: u16 = 0x51D4;
    /// If not 0, the main loop does not repeat (nobody sets it).
    pub const STAY: u16 = 0xFE65;

    /// Music and sounds: headers (in ROM, by command minus `$20`/`$60`),
    /// command that plays even if they are forbidden.
    pub const SONGS: u16 = 0x3F6C;
    pub const JINGLES: u16 = 0x3FEC;
    pub const ALWAYS: u16 = 0x5354;
    /// There is music (the previous byte, if it uses the YM), forbidden,
    /// fading.
    pub const SONG_ON: u16 = 0xFE29;
    pub const NO_MUSIC: u16 = 0xFE30;
    pub const FADING: u16 = 0xFE23;
    pub const SONG_VOLUME: u16 = 0xFABF;
    /// There is a sound, its priority (lowest wins), forbidden.
    pub const JINGLE_ON: u16 = 0xFE18;
    pub const JINGLE_PRIORITY: u16 = 0xFE19;
    pub const NO_SOUNDS: u16 = 0xFE31;
    pub const NOISE_MIX: u16 = 0xFE1A;

    /// Tracks of the music (voices 1-4 and 8-14) and (voice, track) of the
    /// sound.
    pub const SONG_TRACKS: u16 = 0xFCE8;
    pub const JINGLE_TRACKS: [(u8, u16); 4] = [(5, 0xFD98), (6, 0xFDA8), (7, 0xFDB8), (0, 0xFDC8)];
    /// Voice of the current track.
    pub const VOICE: u16 = 0xFE38;
    /// Per voice: part of the note that sounds (7, all of it) and, every 16
    /// bytes, stacks of repeats and of calls (how many and 3 bytes each).
    pub const GATES: u16 = 0xFCD9;
    pub const LOOPS: u16 = 0xF827;
    pub const CALLS: u16 = 0xF957;

    /// Key → semitone and semitone → note (in ROM).
    pub const KEY_STEPS: u16 = 0x1E75;
    pub const STEP_NOTES: u16 = 0x1E9D;
    /// Pitches of the notes (in ROM) and last ones set in the SSG.
    pub const FM_PITCHES: u16 = 0x5355;
    pub const SSG_PERIODS: u16 = 0x5395;
    pub const SSG_TONES: u16 = 0xF800;
    /// SSG slides, 11 bytes per channel.
    pub const SLIDES: u16 = 0xF806;
    /// 52-byte FM instruments and audible operators per algorithm.
    pub const PATCHES: u16 = 0x2A80;
    pub const AUDIBLE: u16 = 0x2A16;
    /// Copy of the FM registers of each part of the YM (from `$30`).
    pub const FM_SHADOW_A: u16 = 0xFADE;
    pub const FM_SHADOW_B: u16 = 0xFB65;

    /// Fields of a track. `+0`: playing (bits 0-1), rest (2), tied (3) and
    /// operators on (4-7).
    pub mod track {
        /// Active (bit 0) and sides it plays on (6-7).
        pub const PAN: u16 = 1;
        pub const VOLUME: u16 = 2;
        pub const ACCENT: u16 = 3;
        pub const LENGTH: u16 = 4;
        pub const TAIL: u16 = 5;
        pub const KEY: u16 = 6;
        pub const TRANSPOSE: u16 = 7;
        /// Where the script is at and where it starts.
        pub const NEXT: u16 = 9;
        pub const START: u16 = 0x0B;
        pub const OCTAVE: u16 = 0x0D;
        pub const OCTAVE_SHIFT: u16 = 0x0E;
        pub const DETUNE: u16 = 0x0F;
    }

    /// Command 1 has been served.
    pub const PARKED: u16 = 0xFE66;
    /// Command 3 has been served.
    pub const RESTARTED: u16 = 0xFE68;
}

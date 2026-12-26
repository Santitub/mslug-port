//! Layout of the original game's state in work RAM.
//!
//! **The only file of the crate with numbers of the original machine.** All the
//! rest of the game uses names (`Entity::ammo`, `Game::player`). The offsets
//! come from the decompilation (comments of `asm/player/core_032aa8.s`,
//! `asm/kernel/task_alloc_0004ae.s`, `internal/experiments/05_ram_map...`).

/// Start of work RAM.
pub const RAM_BASE: u32 = 0x10_0000;

/// End (exclusive) of work RAM.
pub const RAM_END: u32 = 0x11_0000;

/// `true` if `addr` is in work RAM (the original game's pointers can also point
/// at constant ROM tables).
pub fn is_ram(addr: u32) -> bool {
    (RAM_BASE..RAM_END).contains(&(addr & 0xFF_FFFF))
}

/// Fixed blocks of the player entities (P1, P2).
pub const PLAYER_ENTITY: [u32; 2] = [0x10_0440, 0x10_04E0];

/// Fields of an entity (offset within the block).
pub mod entity {
    /// Active sprite attribute (palette) — changed by the blinking.
    pub const SPRITE_ATTR: u32 = 0x14;
    /// Normal sprite attribute (restored when the blinking ends).
    pub const SPRITE_ATTR_BASE: u32 = 0x16;
    /// Player's current weapon (see `player::weapons::Weapon`).
    pub const WEAPON: u32 = 0x71;
    /// Bombas (granadas) restantes.
    pub const BOMBS: u32 = 0x80;
    /// Ammo of the current weapon.
    pub const AMMO: u32 = 0x82;
    /// Remaining frames of invulnerability/blinking.
    pub const INVULN_TIMER: u32 = 0x87;
    /// Player status flags.
    pub const STATUS_FLAGS: u32 = 0x8C;
    /// Bit of `STATUS_FLAGS`: the player has just changed weapon (the weapon's
    /// voice sounds).
    pub const STATUS_WEAPON_CHANGED: u8 = 1 << 4;
    /// Parameters of an item: main / alternative amount.
    pub const ITEM_AMOUNT: u32 = 0x98;
    pub const ITEM_AMOUNT_ALT: u32 = 0x99;
    /// Facing flags; bit 0 = facing left.
    pub const FACING_FLAGS: u32 = 0x3A;
    pub const FACING_LEFT: u8 = 1 << 0;
    /// Pad that controls the entity: 1 = P1, 2 = P2, other = none.
    pub const CONTROLLER: u32 = 0x6D;
    /// Aiming direction of the frame (see `player::controls::Aim`).
    pub const AIM_DIR: u32 = 0x78;
    /// Aiming history: `(previous << 4) | current`.
    pub const AIM_HISTORY: u32 = 0x79;
    /// Own live grenades counted this frame (each grenade adds 1 per frame; the
    /// player reads it and sets it to 0).
    pub const LIVE_GRENADES: u32 = 0x81;
    /// Own live shots counted this frame (likewise).
    pub const LIVE_SHOTS: u32 = 0x84;
    /// Task that owns the entity (pointer; the player's auxiliary entities
    /// point at the player's).
    pub const OWNER: u32 = 0x0C;
}

/// Input (pads).
pub mod input {
    /// Per-player copies of the pad state (6 bytes; +2 held, +3 just pressed).
    /// Original: `Input_RisingEdgeSnapshot`.
    pub const PAD_LIVE: [u32; 2] = [0x10_E200, 0x10_E206];
    /// Synthetic pads of the autopilot in mission stretches.
    pub const PAD_SCRIPTED: [u32; 2] = [0x10_E2E2, 0x10_E2E8];
    /// Nonzero: the autopilot drives the players.
    pub const SCRIPTED_INPUT_ACTIVE: u32 = 0x10_E39D;
    /// Control tasks of each player; in `+PAD_PTR` they keep the pad they read.
    pub const PLAYER_TASK: [u32; 2] = [0x10_0300, 0x10_03A0];
    pub const PAD_PTR: u32 = 0x72;
    /// Bit 7 = input is read even if the start timer has not ended.
    pub const INPUT_GATE: u32 = 0x10_0000;
    pub const INPUT_GATE_ALWAYS: u8 = 1 << 7;
    /// Timer (start task, field `+$44`) during which input is ignored.
    pub const INPUT_HOLDOFF_TIMER: u32 = 0x10_01C0 + 0x44;
    /// Control layout (0 and 4: jump with B; others: with up).
    pub const CONTROL_LAYOUT: u32 = 0x10_6F2A;
    /// Offsets within a pad.
    pub const PAD_HELD: u32 = 2;
    pub const PAD_PRESSED: u32 = 3;
}

/// ROM tables used by the ported code (copied as data).
pub mod rom {
    /// Field offsets (within the entity itself) from which the sprite attribute
    /// is taken on each blinking frame, indexed by `timer & 15`. Original:
    /// `OpcodeOffsetTable_0329EE`.
    pub const BLINK_ATTR_FIELDS: [u16; 16] = [
        0x16, 0x1A, 0x1A, 0x16, 0x18, 0x2D7C, 0xFFFF, 0xFFFF,
        0x48, 0x4E75, 0x3D6E, 0x16, 0x14, 0x08EE, 0x0002, 0x005B,
    ];
    /// Live shots allowed per weapon (more = cannot fire). Original:
    /// `Player_WeaponFlagTbl`.
    pub const MAX_LIVE_SHOTS: [u8; 6] = [0x14, 0x00, 0x00, 0x01, 0x14, 0xFF];
    /// Voice that announces each weapon (sound code; `0xFFFF` = none).
    /// Original: `Player_WeaponMusicTable`.
    pub const WEAPON_VOICE: [u16; 5] = [0xFFFF, 0x112F, 0x112C, 0x112E, 0x112D];
}

/// Neo Geo hardware (registers named after the neogeodev documentation).
pub mod hw {
    /// `REG_VRAMADDR`: VRAM address for the next access.
    pub const VRAM_ADDR: u32 = 0x3C_0000;
    /// `REG_VRAMRW`: reads/writes VRAM and advances `VRAM_ADDR` by `VRAM_MOD`.
    pub const VRAM_RW: u32 = 0x3C_0002;
    /// `REG_VRAMMOD`: increment of the VRAM address.
    pub const VRAM_MOD: u32 = 0x3C_0004;
    /// SCB3: the sprite is chained to the right of the previous one.
    pub const SCB3_STICKY: u16 = 0x40;
    /// SCB2: no shrinking.
    pub const SCB2_FULL_SIZE: u16 = 0x0FFF;
    /// `REG_LSPCMODE`: video chip mode (on reading: line, bit 3 = PAL).
    pub const LSPC_MODE: u32 = 0x3C_0006;
    /// Bit of `LSPC_MODE` (read): 50 Hz system.
    pub const LSPC_MODE_PAL: u16 = 1 << 3;
    /// Bit of `LSPC_MODE` (write) cleared while the BIOS is working.
    pub const LSPC_MODE_TIMER_IRQ: u16 = 1 << 4;
    /// `REG_IRQACK`: reconoce interrupciones.
    pub const IRQ_ACK: u32 = 0x3C_000C;
    pub const IRQ_ACK_TIMER: u16 = 2;
    pub const IRQ_ACK_VBLANK: u16 = 4;
    pub const IRQ_ACK_ALL: u16 = 7;
    /// Any write kicks the watchdog.
    pub const WATCHDOG: u32 = 0x30_0001;
    /// `REG_SOUND`: write = command to the Z80; read = reply from the Z80.
    pub const SOUND: u32 = 0x32_0000;
    /// Sound command: coin sound.
    pub const SOUND_CMD_COIN: u8 = 0x0F;
    /// Palette RAM (selected bank): 256 palettes of 16 colours.
    pub const PALETTE_RAM: u32 = 0x40_0000;
    /// Last colour of palette 255 (background colour of the screen).
    pub const BACKDROP_COLOR: u32 = 0x40_1FFE;
    /// `REG_PALBANK0` / `REG_PALBANK1`: pick the visible palette bank.
    pub const PAL_BANK0: u32 = 0x3A_001F;
    pub const PAL_BANK1: u32 = 0x3A_000F;
    /// `REG_NOSHADOW`: any write turns off shadow mode.
    pub const NO_SHADOW: u32 = 0x3A_0001;
}

/// BIOS routines (system calls).
pub mod bios {
    /// Vblank handling while the BIOS is in charge.
    pub const SYSTEM_INT1: u32 = 0xC0_0438;
    /// Returns control to the BIOS (end of a `USER` request).
    pub const SYSTEM_RETURN: u32 = 0xC0_0444;
    /// Reads pads, coins and start buttons.
    pub const SYSTEM_IO: u32 = 0xC0_044A;
    /// Clears the fix layer.
    pub const FIX_CLEAR: u32 = 0xC0_04C2;
    /// Memory card access (parameters in `bios_ram::CARD_*`).
    pub const CARD: u32 = 0xC0_0468;
    /// Shows the memory card error and waits.
    pub const CARD_ERROR: u32 = 0xC0_046E;
    /// BIOS messages on the fix layer.
    pub const MESS_OUT: u32 = 0xC0_04CE;
    /// Checks (or takes) credits by `bios_ram::CREDIT_REQUEST`.
    pub const CREDIT_CHECK: u32 = 0xC0_0450;
}

/// BIOS variables in work RAM.
pub mod bios_ram {
    /// Bit 7 = the game is running (it handles the vblank itself).
    pub const SYSTEM_MODE: u32 = 0x10_FD80;
    pub const SYSTEM_MODE_GAME: u8 = 1 << 7;
    /// 0 = console (AES), nonzero = arcade (MVS).
    pub const MVS_FLAG: u32 = 0x10_FD82;
    /// Nonzero = warm boot (only the timing changes).
    pub const WARM_BOOT: u32 = 0x10_FE80;
    /// What the BIOS asks for in `USER`: 0 = start, 1 = test, 2 = demo, 3 =
    /// title.
    pub const USER_REQUEST: u32 = 0x10_FDAE;
    /// Soft DIP settings the game leaves by default on console.
    pub const SOFT_DIP_LIVES: u32 = 0x10_FD88;
    pub const SOFT_DIP_DIFFICULTY: u32 = 0x10_FD8B;
    /// What the game is doing as told to the BIOS: 0 = starting, 1 = title /
    /// demo, 2 = game.
    pub const USER_MODE: u32 = 0x10_FDAF;
    pub const USER_MODE_ATTRACT: u8 = 1;
    pub const USER_MODE_GAME: u8 = 2;
    /// `USER` request for the title (see `USER_REQUEST`).
    pub const USER_REQUEST_TITLE: u8 = 3;
    /// Credit request to the BIOS: 4 bytes (players 1-4); after
    /// `bios::CREDIT_CHECK` it is nonzero if the player has credit.
    pub const CREDIT_REQUEST: [u32; 4] = [0x10_FDB0, 0x10_FDB1, 0x10_FDB2, 0x10_FDB3];
    /// Seconds left on the arcade title (BCD).
    pub const COMPULSION_TIMER: u32 = 0x10_FDDA;
    /// "Warm" boot (from the title with credits).
    pub const HARD_START: u32 = 0x10_FEC5;
}

/// Inside the BIOS (`asia-s3`; not part of the game): the routines called by
/// the game, ported in `system::bios`. Addresses of its code, its RAM
/// (`$10F300+`), the arcade's backup RAM (`$D00000+`) and the I/O registers it
/// touches.
pub mod bios_code {
    /// Base of the BIOS RAM (its `a5`).
    pub const RAM: u32 = 0x10_F300;
    // --- Code: implementations the `$C004xx` vectors jump to.
    pub const SYSTEM_INT1: u32 = 0xC1_0646;
    pub const SYSTEM_IO: u32 = 0xC1_067A;
    pub const CREDIT_CHECK: u32 = 0xC1_07CE;
    pub const CARD: u32 = 0xC1_231E;
    pub const CARD_ERROR: u32 = 0xC1_2392;
    pub const FIX_CLEAR: u32 = 0xC1_6ED0;
    pub const MESS_OUT: u32 = 0xC1_7290;
    /// Back to the BIOS main loop (`SYSTEM_RETURN`).
    pub const RETURN: u32 = 0xC1_02D2;
    /// Arcade test mode (test button).
    pub const TEST_MODE: u32 = 0xC1_7AE6;
    /// Body of `CARD` with a card inserted (dispatches by `CARD_COMMAND`).
    pub const CARD_BODY: u32 = 0xC1_2346;
    /// Card error screen.
    pub const CARD_ERROR_SHOW: u32 = 0xC1_23DC;
    /// Return addresses of the `jsr`s left through a jump (kept on the stack
    /// like the original).
    pub const RET_IO_COINS: u32 = 0xC1_0688;
    pub const RET_IO_START: u32 = 0xC1_06B2;
    pub const RET_COINS_CARD: u32 = 0xC1_16D6;
    pub const RET_INT1_IO: u32 = 0xC1_0668;
    /// That of the game's vblank (`$0008F6`).
    pub const RET_VBLANK_IO: u32 = 0x00_0946;
    pub const RET_CARD: u32 = 0xC1_238C;
    /// Credits asked for by each start button (`$C107C2`) and final value of
    /// the request (`$C107C6`; +4 = not enough credits).
    pub const START_CREDITS: [u8; 4] = [2, 1, 1, 2];
    pub const START_RESULT: [u8; 8] = [3, 1, 2, 3, 0, 0, 0, 0];

    // --- BIOS RAM.
    /// BIOS state (0 boot, 1 BIOS title, 2+ game; the BIOS uses it as an index
    /// on coming back with `RETURN`).
    pub const STATE: u32 = 0x10_FD81;
    pub const STATE_GAME_STARTED: u8 = 3;
    /// Pads as seen by the BIOS: 6 bytes per player (type, previous, current,
    /// just pressed, repeat, repeat timer).
    pub const PAD: [u32; 4] = [0x10_FD94, 0x10_FD9A, 0x10_FDA0, 0x10_FDA6];
    pub const PAD_STRIDE: u32 = 6;
    pub const PAD_PREV: u32 = 1;
    pub const PAD_CUR: u32 = 2;
    pub const PAD_PRESSED: u32 = 3;
    pub const PAD_REPEAT: u32 = 4;
    pub const PAD_TIMER: u32 = 5;
    /// "Mahjong / keyboard" pad type (read differently).
    pub const PAD_TYPE_MULTI: u8 = 3;
    pub const PAD_REPEAT_FIRST: u8 = 0x10;
    pub const PAD_REPEAT_NEXT: u8 = 8;
    /// Copies of pads 1 and 2 for the game.
    pub const PAD_COPY: [u32; 2] = [0x10_FEE8, 0x10_FEEE];
    /// START / SELECT: current and just pressed (only even bits).
    pub const STATUS_CUR: u32 = 0x10_FDAC;
    pub const STATUS_PRESSED: u32 = 0x10_FDAD;
    /// Players starting (one bit per player) after `SYSTEM_IO`.
    pub const START_FLAG: u32 = 0x10_FDB4;
    /// Players in game (4 bytes) and their copy from the previous frame.
    pub const PLAYER_MOD: u32 = 0x10_FDB6;
    pub const PLAYER_MOD_PREV: u32 = 0x10_FDBA;
    /// Message queue of `MESS_OUT`: end, queue, current one and subcall stack.
    pub const MESS_END: u32 = 0x10_FDBE;
    pub const MESS_QUEUE: u32 = 0x10_FF00;
    pub const MESS_BUSY: u32 = 0x10_FDC2;
    pub const MESS_STACK_PTR: u32 = 0x10_FEC6;
    pub const MESS_STACK: u32 = 0x10_FECA;
    /// Card: stack saved for the error, mark and reply.
    pub const CARD_SP: u32 = 0x10_FD00;
    pub const CARD_BUSY: u32 = 0x10_FCF4;
    pub const CARD_ANSWER: u32 = 0x10_FDC6;
    pub const CARD_ANSWER_COPY: u32 = 0x10_FDC7;
    pub const CARD_NONE: u8 = 0x80;
    pub const CARD_ERROR_FIRST: u8 = 0x81;
    pub const CARD_ERROR_COUNT: u8 = 5;
    /// Frames of the current second of `bios_ram::COMPULSION_TIMER`.
    pub const COMPULSION_FRAMES: u32 = 0x10_FDDB;
    pub const SECOND_FRAMES: u8 = 0x3B;
    pub const FRAME_COUNT: u32 = 0x10_FE88;
    pub const VBLANK_WAIT: u32 = 0x10_FE8C;
    pub const CREDIT_DISPLAY_P2: u32 = 0x10_FE8B;
    pub const SOUND_OFF: u32 = 0x10_FE8D;
    pub const NO_LEDS: u32 = 0x10_FEBB;
    pub const NO_BOOKKEEPING: u32 = 0x10_FEBC;
    pub const NO_SRAM_LOCK: u32 = 0x10_FEBF;
    pub const SOUND_BUSY: u32 = 0x10_FEDB;
    pub const STATUS_PREV: u32 = 0x10_FEDC;
    pub const STATUS_EDGE: u32 = 0x10_FEDD;
    pub const TEST_PREV: u32 = 0x10_FEDE;
    pub const TEST_EDGE: u32 = 0x10_FEDF;
    pub const TITLE_TIMEOUT: u32 = 0x10_FEE0;
    pub const START_LOCK: u32 = 0x10_FEE1;
    pub const COIN_SOUNDS: u32 = 0x10_FEE2;
    pub const INT1_OFF: u32 = 0x10_FEE3;
    pub const INT1_COUNT: u32 = 0x10_FEE4;

    // --- Backup RAM (arcade).
    pub const COIN_PREV2: u32 = 0xD0_0020;
    pub const COIN_PREV: u32 = 0xD0_0021;
    pub const COIN_EDGE: u32 = 0xD0_0022;
    pub const COIN_EDGE_SERVICE: u8 = 2;
    /// Coins inserted per slot (and their total, `+8`).
    pub const COINS: u32 = 0xD0_0024;
    pub const COINS_TOTAL: u32 = 8;
    /// Pending pulses of the coin counters.
    pub const COUNTER_PENDING: u32 = 0xD0_002C;
    /// Credits of players 1 and 2 (BCD).
    pub const CREDITS: u32 = 0xD0_0034;
    pub const CREDITS_MAX: u8 = 0x99;
    pub const COUNTER_PULSE: u32 = 0xD0_0038;
    pub const COUNTER_PULSE_FRAMES: u8 = 0x1F;
    pub const COUNTER_PULSE_ON: u8 = 0x10;
    pub const COUNTER_INDEX: u32 = 0xD0_0039;
    /// Coins per credit and credits per coin of each slot.
    pub const COIN_RATE: u32 = 0xD0_003A;
    pub const FREE_PLAY_A: u32 = 0xD0_0042;
    pub const FREE_PLAY_B: u32 = 0xD0_0043;
    pub const COMPULSION_RESET: u32 = 0xD0_0044;
    pub const PLAY_TIME: u32 = 0xD0_0048;
    pub const PLAY_FRAMES: u32 = 0xD0_004C;
    /// Clock: quarters of an hour (4 at a time), minutes, seconds, frames.
    pub const CLOCK: [u32; 4] = [0xD0_005A, 0xD0_005B, 0xD0_005C, 0xD0_005D];
    pub const CLOCK_HOURS_END: u8 = 0x60;
    pub const CLOCK_UNIT: u8 = 0x3C;
    pub const CARD_GAMES: u32 = 0xD0_0060;
    /// Pointers to the bookkeeping counters.
    pub const BOOK_PLAYS: [u32; 3] = [0xD0_010A, 0xD0_010E, 0xD0_01A4];
    pub const BOOK_COINS: [u32; 2] = [0xD0_0112, 0xD0_0116];
    pub const BOOK_COINS_PLAY: [u32; 2] = [0x240, 0xC0];
    pub const BOOK_HOURS: u32 = 0xD0_01A8;
    pub const BOOK_SERVICE: u32 = 0xC;

    // --- I/O registers.
    pub const P1: u32 = 0x30_0000;
    /// Read: DIP switches; write: watchdog.
    pub const DIPSW: u32 = 0x30_0001;
    pub const DIP_FREEZE: u8 = 0x80;
    pub const DIP_COIN_CHUTES: u8 = 0x40;
    pub const SYSTYPE: u32 = 0x30_0081;
    pub const SYSTYPE_TEST: u8 = 0x80;
    pub const SOUND: u32 = 0x32_0000;
    pub const SOUND_STOP: u8 = 0x7F;
    pub const STATUS_A: u32 = 0x32_0001;
    pub const P2: u32 = 0x34_0000;
    pub const STATUS_B: u32 = 0x38_0000;
    pub const STATUS_B_NO_CARD: u8 = 0x30;
    pub const POUTPUT: u32 = 0x38_0001;
    pub const PAD_SELECT: [u8; 2] = [0x12, 0x1B];
    pub const PAD_SELECT_MULTI: [u8; 2] = [0x24, 0x09];
    pub const LED_LATCH: u32 = 0x38_0031;
    pub const LED_DATA: u32 = 0x38_0041;
    pub const COUNTERS: [u32; 2] = [0x38_0061, 0x38_00E1];
    pub const SRAM_LOCK: u32 = 0x3A_000D;
    pub const SRAM_UNLOCK: u32 = 0x3A_001D;
    pub const CARD_LOCK: [u32; 2] = [0x3A_0007, 0x3A_0015];
    /// Values of `FIX_CLEAR`: visible area to `$FF` and edge columns to `$20`.
    pub const FIX_BODY: (u16, u16, u16) = (0x7020, 0xFF, 0x4C0);
    pub const FIX_EDGE: (u16, u16) = (0x7000, 0x20);
    pub const FIX_EDGE_LEN: u16 = 0x20;
}

/// Cold boot of the BIOS (`system::bios_boot`): addresses of its code (one for
/// each part run separately), of its tables and of what it tests.
pub mod bios_boot {
    // --- Code.
    pub const HW_TEST: u32 = 0xC1_0A84;
    pub const AFTER_WORK_RAM: u32 = 0xC1_0B04;
    pub const AFTER_SRAM: u32 = 0xC1_0B16;
    pub const AFTER_PALETTE1: u32 = 0xC1_0B2C;
    pub const AFTER_PALETTE0: u32 = 0xC1_0B3E;
    pub const AFTER_VRAM_SLOW: u32 = 0xC1_0B5C;
    pub const AFTER_VRAM_FAST: u32 = 0xC1_0B6A;
    /// Endless tests (all the switches on).
    pub const BURN_IN: u32 = 0xC1_0B7A;
    pub const CLOCK_TEST: u32 = 0xC1_0BD6;
    pub const CLOCK_EDGE1: u32 = 0xC1_0BDC;
    pub const CLOCK_EDGE2: u32 = 0xC1_0BE4;
    pub const CLOCK_STOP: u32 = 0xC1_0BFA;
    pub const CLOCK_CHECK: u32 = 0xC1_0C0A;
    pub const BIOS_SUM: u32 = 0xC1_0C4E;
    pub const CARD_TEST: u32 = 0xC1_0C66;
    pub const CARD_TESTED: u32 = 0xC1_0C82;
    pub const BOOKKEEPING_CALL: u32 = 0xC1_0D4A;
    pub const BOOKKEEPING_DONE: u32 = 0xC1_0D4E;
    /// No game inserted.
    pub const NO_GAME: u32 = 0xC1_0D66;
    pub const CLOCK_ERROR: u32 = 0xC1_0D8C;
    pub const WAIT_TP: u32 = 0xC1_0D94;
    pub const WAIT_TP_READ: u32 = 0xC1_0D9C;
    pub const BOOKKEEPING: u32 = 0xC1_0DB0;
    pub const SRAM_CHECK: u32 = 0xC1_1592;
    pub const AFTER_SRAM_TEST: u32 = 0xC1_15B4;
    pub const RTC_COMMAND: u32 = 0xC1_1D3A;
    pub const RTC_STROBE: u32 = 0xC1_1D5C;
    pub const RTC_STB_DONE: u32 = 0xC1_1D64;
    pub const RTC_SET_PINS: u32 = 0xC1_1D7E;
    pub const VRAM_TEST: u32 = 0xC1_207C;
    pub const VRAM_WRITE: [u32; 3] = [0xC1_2086, 0xC1_20B2, 0xC1_20DE];
    pub const VRAM_READ: [u32; 3] = [0xC1_2096, 0xC1_20C2, 0xC1_20F0];
    pub const RAM_TEST: u32 = 0xC1_2106;
    pub const RAM_WRITE: [u32; 3] = [0xC1_2118, 0xC1_213C, 0xC1_215E];
    pub const RAM_READ: [u32; 3] = [0xC1_2122, 0xC1_2146, 0xC1_2168];
    /// Fault screen (`d6` = what has failed).
    pub const ERROR: u32 = 0xC1_5AAC;
    pub const CLEAR: u32 = 0xC1_0028;
    pub const CLEAR_RAM: u32 = 0xC1_0050;
    pub const CLEAR_PALETTE1: u32 = 0xC1_0084;
    pub const CLEAR_PALETTE0: u32 = 0xC1_00AE;
    pub const CLEAR_VRAM_START: u32 = 0xC1_00CC;
    pub const CLEAR_VRAM: u32 = 0xC1_00E8;
    pub const CLEAR_DONE: u32 = 0xC1_0132;
    pub const SPRITES_CLEAR: u32 = 0xC1_6F0C;
    pub const MAIN_INIT: u32 = 0xC1_0136;
    pub const MAIN: u32 = 0xC1_0142;

    // --- BIOS data.
    /// Routine of each state of the main loop.
    pub const MAIN_TABLE: u32 = 0xC1_0168;
    /// Machine type (high byte) and region (low byte).
    pub const MACHINE_ID: u32 = 0xC0_0400;
    /// Reset entry, which tells whether the BIOS is the expected one.
    pub const BIOS_ID_AT: u32 = 0xC0_040A;
    pub const BIOS_ID: u32 = 0xC1_0002;
    /// Sum of the vectors of the cartridge and the BIOS from `BIOS_SUM_FROM`.
    pub const BIOS_SUM_AT: u32 = 0xC0_0080;
    pub const BIOS_SUM_FROM: u32 = 0xC0_0082;
    pub const BIOS_SUM_LEN: u32 = 0x1_FF7E;
    /// Signature and factory settings of the backup RAM.
    pub const SRAM_MAGIC_ROM: u32 = 0xC1_1582;
    pub const SRAM_SETTINGS_ROM: u32 = 0xC1_F800;
    pub const SRAM_SETTINGS_LEN: u32 = 13;

    // --- What it tests.
    pub const WORK_RAM: u32 = 0x10_0000;
    pub const WORK_RAM_END: u32 = 0x11_0000;
    pub const WORK_RAM_WORDS: u16 = 0x8000;
    pub const PALETTE_WORDS: u16 = 0x1000;
    pub const PALETTE_END: u32 = 0x40_2000;
    pub const VRAM_SLOW_WORDS: u16 = 0x8000;
    pub const VRAM_FAST: u32 = 0x8000;
    pub const VRAM_FAST_WORDS: u16 = 0x600;
    /// SCB3 of a sprite chained to the previous one.
    pub const CHAINED: u16 = 0x44;
    /// First control block of the sprites.
    pub const SCB2: u16 = 0x8000;
    pub const CARD_RAM: u32 = 0x80_0000;
    pub const CARD_RAM_WORDS: u32 = 0x800;

    // --- Backup RAM.
    pub const SRAM: u32 = 0xD0_0000;
    pub const SRAM_LEN: u32 = 0x1_0000;
    pub const SRAM_MAGIC: u32 = 0xD0_0010;
    pub const SRAM_MAGIC_LEN: u32 = 16;
    /// Game slots of the machine.
    pub const SLOT_COUNT: u32 = 0xD0_0047;
    pub const SLOTS: u32 = 8;
    /// Which game is in each slot (number and save block).
    pub const SLOT_TABLE: u32 = 0xD0_0124;
    pub const SLOT_EMPTY: u32 = 0xFFFF;
    /// Current bookkeeping day (0 to `$23`).
    pub const BOOK_DAY: u32 = 0xD0_0122;
    pub const BOOK_DAY_LAST: u8 = 0x23;
    pub const SRAM_TAIL: u32 = 0xD0_01AC;

    // --- Parameters of `bios::CARD`.
    pub const CARD_COMMAND: u32 = 0x10_FDC4;
    pub const CARD_COMMAND_CHECK: u8 = 5;
    pub const CARD_BUFFER: u32 = 0x10_FDC8;
    pub const CARD_SIZE: u32 = 0x10_FDCC;

    // --- Registros.
    pub const LSPC_MODE: u16 = 0x4000;
    /// Vectors and fix layer of the BIOS (instead of the cartridge's).
    pub const VECTOR_BIOS: u32 = 0x3A_0003;
    pub const FIX_BIOS: u32 = 0x3A_000B;
    pub const COIN_LOCKOUT: [u32; 2] = [0x38_0065, 0x38_0067];
    pub const CARD_ENABLE: [u32; 3] = [0x3A_0005, 0x3A_0017, 0x3A_0019];
    /// Pins of the uPD4990A clock and its pulse output (in `STATUS_A`).
    pub const RTC_PINS: u32 = 0x38_0051;
    pub const RTC_CLK: u8 = 2;
    pub const RTC_STB: u8 = 4;
    pub const RTC_TP: u8 = 0x40;
    /// Vblanks a second may last.
    pub const SECOND_MIN: u8 = 0x39;
    pub const SECOND_RANGE: u8 = 7;
    /// Switch of the mahjong pads (0 = connected).
    pub const DIP_MULTI: u8 = 4;
}

/// BIOS memory card (`system::bios_card`).
pub mod bios_card {
    // --- Code: commands and places where it goes on after another routine or a
    // wait.
    /// Routine of each command (`bios_code::CARD_COMMAND`).
    pub const COMMANDS: u32 = 0xC1_236C;
    /// Test of the card's RAM on formatting.
    pub const PROBE: u32 = 0xC1_3A0C;
    pub const PROBE_FILL: [u32; 2] = [0xC1_3AA8, 0xC1_3AD2];
    pub const PROBE_CHECK: [u32; 2] = [0xC1_3AB8, 0xC1_3AE2];
    pub const PROBE_ADDR_FILL: u32 = 0xC1_3AFE;
    pub const PROBE_ADDR_CHECK: u32 = 0xC1_3B16;
    pub const PROBED: u32 = 0xC1_2A5E;
    /// Dump of the backup RAM to a service card.
    pub const SERVICE_DUMP: u32 = 0xC1_1A38;
    pub const READ_PAD: u32 = 0xC1_2916;
    pub const READ_PAD_VBLANK: u32 = 0xC1_291A;
    pub const SCREEN_DONE: u32 = 0xC1_242C;
    pub const NOTICE_WAIT: u32 = 0xC1_24F8;
    pub const NOTICE_FRAME: u32 = 0xC1_24FC;
    pub const ASK_WAIT: u32 = 0xC1_2532;
    pub const ASK_FRAME: u32 = 0xC1_2536;
    pub const FORMATTED: u32 = 0xC1_2554;
    pub const RETRIED: u32 = 0xC1_256C;
    pub const FULL: u32 = 0xC1_2610;
    pub const COUNT: u32 = 0xC1_2632;
    pub const COUNTED: u32 = 0xC1_2644;
    pub const LIST: u32 = 0xC1_268E;
    pub const LISTED: u32 = 0xC1_26A6;
    pub const MENU_WAIT: u32 = 0xC1_2722;
    pub const MENU_FRAME: u32 = 0xC1_2726;
    pub const VICTIM_FOUND: u32 = 0xC1_27B2;
    pub const VICTIM_DELETED: u32 = 0xC1_27BC;
    pub const SAVED: u32 = 0xC1_27C4;

    // --- Data in the BIOS ROM.
    /// Which screen is due by the error and the command, and the routine of
    /// each.
    pub const SCREEN_OF: u32 = 0xC1_23B4;
    pub const SCREENS: u32 = 0xC1_2418;
    /// "NEO-GEO" + `$80`: what marks a formatted card.
    pub const SIGNATURE: u32 = 0xC1_34BA;
    /// Layout by size: single words, and pairs of bytes.
    pub const LAYOUTS: u32 = 0xC1_3D2A;
    pub const LAYOUTS_WIDE: u32 = 0xC1_3DC8;
    pub const BIOS_VERSION: u32 = 0xC1_0000;
    pub const BIOS_COUNTRY: u32 = 0xC0_0401;
    pub const MSG_NO_DATA: u32 = 0xC1_2454;
    pub const MSG_ERROR: u32 = 0xC1_2474;
    pub const MSG_PROTECTED: u32 = 0xC1_2492;
    pub const MSG_PUSH_BUTTON: u32 = 0xC1_24B8;
    pub const MSG_ASK_FORMAT: u32 = 0xC1_256E;
    pub const MSG_CANNOT_FORMAT: u32 = 0xC1_25DA;
    pub const MSG_FULL: u32 = 0xC1_2848;
    pub const MSG_PREVIOUS: u32 = 0xC1_28DE;
    pub const MSG_NEXT: u32 = 0xC1_28FC;

    // --- The card: header (offsets from its start).
    pub const BASE: u32 = 0x80_0000;
    pub const STRIDED: u32 = 0x0C;
    pub const VERSION: u32 = 0x10;
    pub const VERSION_LIMIT: u8 = 0x10;
    /// Bits 4 to 7 of the version: service card.
    pub const VERSION_SERVICE: u8 = 0x20;
    pub const WIDE: u32 = 0x12;
    pub const SIZE_HI: u32 = 0x14;
    pub const SIZE_LO: u32 = 0x16;
    pub const HDR_BIOS: u32 = 0x18;
    /// Checksums of the block table and its copy.
    pub const SUM: u32 = 0x1A;
    pub const SUM_COPY: u32 = 0x1C;
    /// User name: mark and 16 letters.
    pub const USER: u32 = 0x1E;
    pub const USER_TEXT: u32 = 0x20;
    pub const HDR_SIGNATURE: u32 = 0x40;
    pub const HDR_COUNTRY: u32 = 0x60;
    /// Block marked as the last one of a save; from here on, the next one.
    pub const BLOCK_LAST: u16 = 1;
    /// Block of the header and the tables.
    pub const BLOCK_SYSTEM: u16 = 2;
    pub const BLOCK_FIRST: u8 = 3;
    /// Free directory entry.
    pub const FREE: u8 = 0xFF;

    // --- BIOS RAM.
    pub const HDR_VERSION: u32 = 0x10_FCF4;
    /// Directory (and entries − 1), block table (and its size) and data.
    pub const DIR: u32 = 0x10_FD04;
    pub const DIR_LAST: u32 = 0x10_FD08;
    pub const TABLE: u32 = 0x10_FD0A;
    pub const TABLE_LEN: u32 = 0x10_FD0E;
    pub const DATA: u32 = 0x10_FD10;
    /// --- The platform
    /// -----------------------------------------------------------
    pub const WIRING: u32 = 0x10_FD14;
    pub const CARD_LEN: u32 = 0x10_FD16;
    /// Colours covered by the error screen.
    pub const SAVED_COLORS: [u32; 2] = [0x10_FD4E, 0x10_FD52];
    pub const COMMAND_SAVED: u32 = 0x10_FDC5;
    pub const GAME: u32 = 0x10_FDCE;
    pub const OPTION: u32 = 0x10_FDD0;
    pub const SAVED_MODE: u32 = 0x10_FE8E;
    pub const TIMEOUT: u32 = 0x10_FE90;
    pub const TIMEOUT_FRAMES: u16 = 0x384;
    /// The save request, set aside while choosing what to delete.
    pub const SAVED_BUFFER: u32 = 0x10_FE92;
    pub const SAVED_SIZE: u32 = 0x10_FE96;
    pub const SAVED_GAME: u32 = 0x10_FE98;
    pub const SAVED_OPTION: u32 = 0x10_FE9A;
    pub const TITLE: u32 = 0x10_FE9C;
    /// Menu of the full card: last save, the one being listed, row, chosen one
    /// and the one about to be chosen.
    pub const LAST: u32 = 0x10_FEB0;
    pub const LISTING: u32 = 0x10_FEB2;
    pub const ROW: u32 = 0x10_FEB4;
    pub const CURSOR: u32 = 0x10_FEB6;
    pub const CURSOR_NEXT: u32 = 0x10_FEB8;
    pub const SCREEN_TAKEN: u32 = 0x10_FEBA;
    pub const ROWS: u16 = 6;
    /// Fix layer address of the first row: title and bar.
    pub const TITLE_AT: u16 = 0x716F;
    pub const BAR_AT: u16 = 0x712F;
    pub const BAR_OFF: u16 = 0x20FF;
    pub const BAR_ON: u16 = 0x11FF;

    // --- Commands and errors.
    pub const CMD_FORMAT: u8 = 0;
    pub const CMD_DELETE: u8 = 4;
    pub const CMD_TITLE: u8 = 5;
    pub const UNFORMATTED: u8 = 0x81;
    pub const NO_DATA: u8 = 0x82;
    pub const DAMAGED: u8 = 0x83;
    pub const CARD_FULL: u8 = 0x84;
    pub const CANNOT: u8 = 0x85;

    // --- Registros.
    pub const PROTECTED: u8 = 0x40;
    pub const REGSEL: u32 = 0x3A_0019;
    pub const BANK: u32 = 0x38_0011;
    pub const UNLOCK: [u32; 2] = [0x3A_0005, 0x3A_0017];
    /// The two colours (text and background) of each palette of the screen.
    pub const COLORS: [(u32, u32); 2] = [(0x40_0002, 0x0EEE_0000), (0x40_0022, 0x0E00_0000)];
}

/// The BIOS between the boot and the game (`system::bios_main`).
pub mod bios_main {
    // --- Code: routines and places where it goes on after a wait.
    pub const CLOCK_READ: u32 = 0xC1_1C42;
    pub const CLOCK_HELD: u32 = 0xC1_1C48;
    pub const CLOCK_SHIFT: u32 = 0xC1_1C52;
    pub const BOOKKEEPING_DATE: u32 = 0xC1_0DF4;
    pub const REGISTER_GAMES: u32 = 0xC1_11A0;
    pub const NEW_GAME_SELECTED: u32 = 0xC1_124E;
    pub const GAME_BACK_SELECTED: u32 = 0xC1_12A0;
    pub const SLOT_SWITCH: u32 = 0xC1_0F90;
    pub const SLOT_READY: u32 = 0xC1_0F94;
    pub const SOUND_SYNC: u32 = 0xC1_0FAE;
    pub const SOUND_TRY: u32 = 0xC1_0FCE;
    pub const SOUND_ASK: u32 = 0xC1_0FD8;
    pub const SOUND_REPLY: u32 = 0xC1_0FE6;
    pub const SOUND_TIMEOUT: u32 = 0xC1_0FF0;
    pub const SOUND_READY: u32 = 0xC1_0FFE;
    /// Last return address left on the stack by wait `$C1705E`.
    pub const DELAY_INNER: u32 = 0xC1_7072;
    pub const WAIT_VBLANK: u32 = 0xC1_727E;
    pub const WAIT_VBLANK_TEST: u32 = 0xC1_7286;
    pub const WAIT_VBLANK_AGAIN: u32 = 0xC1_728C;
    pub const GAMES_REGISTERED: u32 = 0xC1_017E;
    pub const EYECATCHER: u32 = 0xC1_69B0;
    pub const SLOT_NOTICE: u32 = 0xC1_024E;
    pub const SLOT_NOTICE_FRAME: u32 = 0xC1_0252;
    pub const USER_SOUND: u32 = 0xC1_029A;
    pub const USER_ENTER: u32 = 0xC1_02A6;
    pub const RETURN_VBLANK: u32 = 0xC1_0300;
    pub const RETURN_PALETTE: u32 = 0xC1_0326;
    pub const NEXT_STATE: u32 = 0xC1_0368;
    pub const FIRST_SELECTED: u32 = 0xC1_0408;
    pub const START_DONE: u32 = 0xC1_0422;
    pub const AFTER_GAME_END: u32 = 0xC1_0498;
    pub const DEMO_SLOT: u32 = 0xC1_04AE;
    pub const SELECT_NEXT_END: u32 = 0xC1_04DC;
    pub const SELECT_PREV_END: u32 = 0xC1_04F6;
    pub const NEXT_SLOT: u32 = 0xC1_138E;
    pub const PREV_SLOT: u32 = 0xC1_133C;
    pub const SLOT_ENTERED: u32 = 0xC1_13E0;
    pub const CARD_LEFT: u32 = 0xC1_0504;
    pub const CARD_LEFT_SYNC: u32 = 0xC1_050C;
    pub const CARD_LEFT_SHOW: u32 = 0xC1_051A;
    pub const CARD_LEFT_WAIT: u32 = 0xC1_055E;
    pub const CARD_LEFT_FRAME: u32 = 0xC1_0562;
    pub const CARD_LEFT_END_SYNC: u32 = 0xC1_05A6;
    pub const CARD_LEFT_END: u32 = 0xC1_05B4;

    // --- BIOS data.
    /// Exit routine of each state.
    pub const NEXT_TABLE: u32 = 0xC1_037A;
    pub const BCD_TABLE: u32 = 0xC1_2186;
    /// What the cartridge must have in its header (`NEO-GEO`).
    pub const CART_NAME_ROM: u32 = 0xC1_1FFE;
    pub const MSG_SLOT: u32 = 0xC1_01DC;
    /// Accounts of each block: by month, by day and by hour.
    pub const BOOKS_GAME_MONTH_TABLE: u32 = 0xC1_14B0;
    pub const BOOKS_GAME_DAY_TABLE: u32 = 0xC1_14E8;
    pub const BOOKS_GAME_HOUR_TABLE: u32 = 0xC1_153C;

    // --- Cartridge header.
    pub const CART_NAME: u32 = 0x100;
    /// Game number.
    pub const CART_GAME: u32 = 0x108;
    /// RAM to be saved: address and size.
    pub const CART_BACKUP: u32 = 0x10E;
    pub const CART_BACKUP_LEN: u32 = 0x112;
    /// 0 = the BIOS provides the animation; 1 = the game does.
    pub const CART_EYECATCHER: u32 = 0x114;
    /// Texts and settings of each region.
    pub const CART_SOFT_DIPS: u32 = 0x116;
    pub const CART_USER: u32 = 0x122;
    /// Pointer to the security code.
    pub const CART_SECURITY: u32 = 0x182;

    // --- BIOS RAM.
    pub const TIMER: u32 = 0x10_FCD8;
    pub const COUNTER: u32 = 0x10_FCDC;
    pub const TITLE_SLOT: u32 = 0x10_FCEC;
    /// Games found at boot (like `SLOT_TABLE`, with the dates in `+$20`).
    pub const FOUND: u32 = 0x10_FD00;
    pub const DATE_CHANGED: u32 = 0x10_FD4E;
    /// Game number and its settings.
    pub const SOFT_DIPS: u32 = 0x10_FD84;
    /// Date and time read (BCD): year, month, day, day of the week, hour,
    /// minute and second.
    pub const DATE: u32 = 0x10_FDD2;
    pub const FRAME_COUNT_LOW: u32 = 0x10_FE8A;

    // --- Backup RAM.
    pub const BOOK_BASE: u32 = 0xD0_8000;
    pub const DEMO_SOUND_OFF: u32 = 0xD0_0046;
    /// First slot with the BIOS animation (`$FF` = none).
    pub const FIRST_SLOT: u32 = 0xD0_0058;
    pub const LAST_SLOT: u32 = 0xD0_005E;
    /// Date of the current accounts.
    pub const BOOK_DATE: u32 = 0xD0_0104;
    /// Slot set.
    pub const SLOT: u32 = 0xD0_0108;
    pub const SLOT_CURSOR: u32 = 0xD0_0109;
    /// Current day of each block's accounts.
    pub const GAME_DAY: u32 = 0xD0_011A;
    pub const SLOT_DATES: u32 = 0xD0_0144;
    /// Games that are gone (slot and date, 8 bytes).
    pub const MISSING: u32 = 0xD0_0164;
    pub const GAME_DAYS: u32 = 0xD0_0200;
    pub const GAME_DIPS: u32 = 0xD0_0220;
    pub const GAME_NAMES: u32 = 0xD0_02A0;
    pub const GAME_BACKUP: u32 = 0xD0_0320;
    pub const BOOKS_GAME_MONTH: u32 = 0xD0_9520;
    pub const BOOKS_GAME: u32 = 0xD0_9B20;

    // --- Registros.
    pub const SLOT_SELECT: u32 = 0x38_0021;
    pub const VECTOR_CART: u32 = 0x3A_0013;
    pub const FIX_CART: u32 = 0x3A_001B;
    pub const TEXT_COLOR: u32 = 0x40_0002;

    /// BIOS copy of the security code (start and end).
    pub const SECURITY_ROM: (u32, u32) = (0xC1_3674, 0xC1_36EE);
    /// "Remove the card", in Japanese and in English.
    pub const MSG_CARD_LEFT: [u32; 2] = [0xC1_05D2, 0xC1_05EC];
    pub const BOOKS_DAY: [u32; 2] = [0xD0_9DE0, 0xD0_9BA0];
    pub const BOOKS_MONTH: [u32; 2] = [0xD0_A0E0, 0xD0_A020];
    /// Days kept by the accounts.
    pub const BOOK_DAYS: u8 = 0x24;
    pub const COLOR_WHITE: u32 = 0x0EEE_0000;
    /// Commands to the Z80: prepare the cartridge change and go silent.
    pub const SOUND_PREPARE: u8 = 1;
    pub const SOUND_RESET: u8 = 3;
}

/// BIOS service card (`system::bios_service`).
pub mod bios_service {
    // --- Code: places where it goes on after a wait.
    pub const DUMP_DATED: u32 = 0xC1_1AD2;
    pub const DUMP_WAIT: u32 = 0xC1_1B48;
    pub const RESTORE_OPEN: u32 = 0xC1_A420;
    pub const RESTORE_ASK: u32 = 0xC1_A43C;
    pub const RESTORE_POLL: u32 = 0xC1_A442;
    pub const RESTORE_LOOP: u32 = 0xC1_A454;
    pub const RESTORE_FRAME: u32 = 0xC1_A45A;
    pub const RESTORE: u32 = 0xC1_A5E2;
    pub const RESTORED: u32 = 0xC1_A680;

    // --- Messages (the dump one, in Japanese and in English).
    pub const MSG_DUMPED: [u32; 2] = [0xC1_1B6A, 0xC1_1B7A];
    pub const MSG_INSERT: u32 = 0xC1_A504;
    pub const MSG_BACKUP: u32 = 0xC1_A522;
    pub const MSG_RESTORED: u32 = 0xC1_A692;
    pub const NUMBER_AT: u16 = 0x72C6;
    /// Position of the game list (command 3) and going down a line (command 5).
    pub const LIST_AT: u32 = 0x0003_70CA;
    pub const LINE_FEED: u32 = 0x0005_0001;

    // --- The card: which series it is, how many machines it holds and each
    // one's data (date and the three parts in `PARTS`).
    pub const CARD_MACHINE: u32 = 0x80_0070;
    pub const CARD_COUNT: u32 = 0x80_0074;
    pub const MACHINES: u16 = 10;
    pub const DUMPS: u32 = 0x80_0100;
    pub const DUMP_LEN: u32 = 0x2800;
    /// Within each one: inserted games and their names.
    pub const DUMP_SLOTS: u32 = 0x12;
    pub const DUMP_NAMES: u32 = 0xF2;

    // --- Backup RAM: identifier, place on the card (negative = none), date and
    // what is copied (address and words).
    pub const MACHINE: u32 = 0xD0_01AC;
    pub const PLACE: u32 = 0xD0_01B0;
    pub const DATE: u32 = 0xD0_0104;
    pub const PARTS: [(u32, u32); 3] = [(0xD0_011A, 0x25), (0xD0_0200, 0x90), (0xD0_8320, 0x10F0)];
    pub const SLOT_PENDING: u8 = 0x80;

    // --- BIOS RAM.
    pub const CHOSEN: u32 = 0x10_FCD8;
    /// Set to 1 on recovery; nobody looks at it.
    pub const SCREEN: u32 = 0x10_FEE6;
    /// Turns the dump notice lasts.
    pub const DUMP_DELAY: u32 = 1_000_000;
    pub const KEYS_ALL: u8 = 0xF0;
}

/// BIOS test mode (`system::bios_test`).
pub mod bios_test {
    // --- Code:
    // `[on entering the menu, in the machine test, on recovering a service card]`.
    pub const CLEAR_START: [u32; 3] = [0xC1_7AF8, 0xC1_6034, 0xC1_A328];
    pub const CLEAR_RAM: [u32; 3] = [0xC1_7B1C, 0xC1_605C, 0xC1_A34C];
    pub const CLEAR_PALETTE1: [u32; 3] = [0xC1_7B50, 0xC1_6090, 0xC1_A380];
    pub const CLEAR_PALETTE0: [u32; 3] = [0xC1_7B7A, 0xC1_60BA, 0xC1_A3AA];
    pub const CLEARED: [u32; 3] = [0xC1_7B8E, 0xC1_60CE, 0xC1_A3BE];
    pub const MENU_OPEN: u32 = 0xC1_7BE8;
    pub const MENU_BACK: u32 = 0xC1_7BEE;
    pub const MENU_DRAW: u32 = 0xC1_7BF6;
    pub const MENU_LOOP: u32 = 0xC1_7C56;
    pub const MENU_TIME: u32 = 0xC1_7C5C;
    pub const MENU_INPUT: u32 = 0xC1_7C98;
    pub const HARDWARE_FIRST: u32 = 0xC1_610A;
    pub const HARDWARE_LOOP: u32 = 0xC1_611C;
    pub const HARDWARE_FRAME: u32 = 0xC1_6120;
    pub const HARDWARE_AGAIN: u32 = 0xC1_6144;
    pub const BACKUP_WAIT: u32 = 0xC1_6672;
    pub const BACKUP_HELD: u32 = 0xC1_6676;
    pub const CLOCK_OPEN: u32 = 0xC1_66D6;
    pub const CLOCK_DRAW: u32 = 0xC1_66F2;
    pub const CLOCK_EDITED: u32 = 0xC1_67D4;
    pub const CLOCK_SLOT: u32 = 0xC1_683E;
    pub const CLOCK_CART: u32 = 0xC1_6848;
    pub const CLOCK_SET: u32 = 0xC1_6852;
    pub const CLOCK_IS_SET: u32 = 0xC1_6856;
    pub const SET_CLOCK: u32 = 0xC1_1CC0;
    pub const SET_CLOCK_BYTES: u32 = 0xC1_1CD6;
    pub const SET_CLOCK_HOLD: u32 = 0xC1_1D0C;
    pub const SET_CLOCK_END: u32 = 0xC1_1D12;
    pub const DATE_REFRESH: u32 = 0xC1_872E;
    pub const DATE_REFRESHED: u32 = 0xC1_8744;
    pub const CALENDAR: u32 = 0xC1_8686;
    pub const CALENDAR_DRAW: u32 = 0xC1_8698;
    pub const CALENDAR_LOOP: u32 = 0xC1_87C0;
    pub const CALENDAR_INPUT: u32 = 0xC1_87C4;
    pub const CALENDAR_EDITED: u32 = 0xC1_880E;
    pub const CALENDAR_SET: u32 = 0xC1_886C;
    pub const DIPS_LOOP: u32 = 0xC1_848C;
    pub const DIPS_INPUT: u32 = 0xC1_8490;
    pub const LEAVE_WAIT: u32 = 0xC1_842A;
    pub const RESET: u32 = 0xC1_0002;

    // --- BIOS data.
    /// Routine of each menu line and of each test state.
    pub const SCREENS: u32 = 0xC1_7FDC;
    pub const STATES: u32 = 0xC1_6146;
    /// Groups of switches and their meanings.
    pub const DIP_TABLE: u32 = 0xC1_8534;
    pub const WEEKDAYS: u32 = 0xC1_7E8E;
    /// Days of each month (0, a leap-year February).
    pub const MONTH_DAYS: u32 = 0xC1_1FBE;
    /// On which day of the week each year starts.
    pub const YEAR_FIRST_DAY: u32 = 0xC1_1F5A;
    /// Which byte of the date each number on screen is, and its limits.
    pub const DATE_FIELDS: u32 = 0xC1_67D6;
    pub const DATE_MAX: u32 = 0xC1_681E;
    pub const DATE_MIN: u32 = 0xC1_6826;
    pub const MSG_TITLE: u32 = 0xC1_7DEC;
    pub const MSG_VERSION: u32 = 0xC1_7E20;
    pub const MSG_MENU: u32 = 0xC1_7D44;
    /// With the text and blank.
    pub const MSG_RETURN: [u32; 2] = [0xC1_7EF0, 0xC1_7F18];
    pub const MSG_NEXT: [u32; 2] = [0xC1_7F82, 0xC1_7FA6];
    pub const MSG_COLORS: u32 = 0xC1_62AA;
    pub const MSG_INPUTS: u32 = 0xC1_6510;
    pub const MSG_BACKUP: u32 = 0xC1_6688;
    pub const MSG_CLOCK: u32 = 0xC1_68FC;
    pub const MSG_CALENDAR: u32 = 0xC1_88D6;
    pub const MSG_DIPS: u32 = 0xC1_85FC;
    pub const MSG_LEAVE: u32 = 0xC1_843C;
    /// "NEO-GEO" + `$80`: mark of the service card.
    pub const SERVICE_SIGNATURE: u32 = 0xC1_A4FC;

    // --- BIOS RAM.
    pub const MENU: u32 = 0x10_FCD8;
    pub const MENU_NEXT: u32 = 0x10_FCDA;
    /// Current test (same place as `MENU`).
    pub const STATE: u32 = 0x10_FCD8;
    /// Number of the date being changed.
    pub const FIELD: u32 = 0x10_FCDA;
    /// Interruptores pintados.
    pub const SHOWN: u32 = 0x10_FCDE;
    /// Year, month (with the day of the week) and day sent to the clock.
    pub const CLOCK_YEAR: u32 = 0x10_FD00;
    pub const CLOCK_MONTH: u32 = 0x10_FD01;
    pub const CLOCK_DAY: u32 = 0x10_FD02;
    pub const DATE_COPY: u32 = 0x10_FDDC;
    pub const BLINK: u32 = 0x10_FDE4;
    pub const BLINK_LEFT: u32 = 0x10_FDE5;

    // --- Messages: text attributes and cells of the pads.
    pub const TEXT: u16 = 0x0108;
    pub const TEXT_MARKED: u16 = 0x1108;
    pub const BIT_OFF: u16 = 0x0030;
    pub const BIT_ON: u16 = 0x1031;

    // --- Buttons.
    pub const KEY_VERTICAL: u8 = 3;
    pub const KEY_DOWN: u8 = 2;
    pub const KEY_SIDES: u8 = 0xC;
    pub const KEY_RIGHT: u8 = 8;
    pub const KEY_A: u8 = 0x10;
    pub const KEYS_AB: u8 = 0x30;
    pub const KEY_C: u8 = 0x40;
    pub const KEYS_ABC: u8 = 0x70;
    pub const KEY_D: u8 = 0x80;

    // --- Registros.
    pub const COLORS: [(u32, u32); 2] = [(0x40_0002, 0x0EEE_0000), (0x40_0022, 0x0E00_0000)];
    pub const CURSOR_COLOR: u32 = 0x40_01EA;
    /// First of the four colour bars.
    pub const BAR_COLOR: u32 = 0x40_0024;
    /// Picture at normal brightness.
    pub const SHADOW_OFF: u32 = 0x3A_0001;
    /// Clock the cartridge may have.
    pub const CART_CLOCK: u32 = 0x28_0051;
}

/// Settings of the test mode (`system::bios_setup`).
pub mod bios_setup {
    // --- Code.
    pub const SETUP_START: u32 = 0xC1_898E;
    pub const SETUP_LIST: u32 = 0xC1_89EE;
    pub const SETUP_LOOP: u32 = 0xC1_8A64;
    pub const SETUP_INPUT: u32 = 0xC1_8A68;
    pub const GAME: u32 = 0xC1_8F2C;
    pub const GAME_WAIT: u32 = 0xC1_8F32;
    pub const GAME_LOAD: u32 = 0xC1_8F36;
    pub const GAME_OPEN: u32 = 0xC1_9026;
    pub const GAME_PAGE: u32 = 0xC1_9056;
    pub const GAME_LOOP: u32 = 0xC1_914A;
    pub const GAME_INPUT: u32 = 0xC1_914E;
    pub const MACHINE: u32 = 0xC1_9EDC;
    pub const MACHINE_LOOP: u32 = 0xC1_9F2E;
    pub const MACHINE_INPUT: u32 = 0xC1_9F32;

    // --- BIOS data.
    pub const MSG_SETUP: u32 = 0xC1_8AEC;
    pub const MSG_MACHINE: u32 = 0xC1_A288;
    pub const MSG_FREE_PLAY: [u32; 2] = [0xC1_A0BE, 0xC1_A0DA];
    pub const MSG_NO_COMPULSION: u32 = 0xC1_A192;
    pub const MSG_DEMO_SOUND: [u32; 2] = [0xC1_A202, 0xC1_A1E6];

    // --- BIOS RAM.
    /// Inserted games: slot, block and name.
    pub const GAMES: u32 = 0x10_F300;
    pub const GAME_LEN: u32 = 20;
    /// Values and texts of the game settings.
    pub const TEXTS: u32 = 0x10_F500;
    pub const TEXT_LEN: u32 = 12;
    /// Per line: which setting it belongs to and in which byte it is.
    pub const ITEMS: u32 = 0x10_FC00;
    pub const LINE: u32 = 0x10_FCDE;
    pub const LINE_NEXT: u32 = 0x10_FCE0;
    pub const ITEM: u32 = 0x10_FCE2;
    pub const ITEM_NEXT: u32 = 0x10_FCE4;
    pub const GAME_COUNT: u32 = 0x10_FCE6;
    pub const LINE_COUNT: u32 = 0x10_FCE7;
    /// Chosen game (from `GAMES`)...
    pub const ENTRY: u32 = 0x10_FCE8;
    /// ...or which number of a price is changed (same place).
    pub const SIDE: u32 = 0x10_FCE8;
    pub const ITEM_COUNT: u32 = 0x10_FCEC;
    pub const PAGE: u32 = 0x10_FCEE;
    /// The seconds of a time are being changed (low byte of a word).
    pub const SECONDS: u32 = 0x10_FD01;

    /// Unlimited continues.
    pub const TIMES_ENDLESS: u8 = 100;
}

/// Bookkeeping of the test mode (`system::bios_books`).
pub mod bios_books {
    // --- Code. The tables are `[coins, games, one game]`.
    pub const BOOKS_LIST: u32 = 0xC1_9574;
    pub const BOOKS_LOOP: u32 = 0xC1_964A;
    pub const BOOKS_INPUT: u32 = 0xC1_964E;
    pub const PAGE: [u32; 3] = [0xC1_9732, 0xC1_985A, 0xC1_9A0A];
    pub const LOOP: [u32; 3] = [0xC1_977C, 0xC1_98A4, 0xC1_9A74];
    pub const INPUT: [u32; 3] = [0xC1_9780, 0xC1_98A8, 0xC1_9A78];

    // --- BIOS data.
    pub const MSG_BOOKS: u32 = 0xC1_96CE;
    pub const MSG_FRAME: u32 = 0xC1_9D5C;
    pub const MSG_HEADER: [u32; 3] = [0xC1_9CE4, 0xC1_9D20, 0xC1_9D34];
    pub const MONTHS: u32 = 0xC1_9AFA;

    /// Copy of the accounts: seven days, twelve months and the total.
    pub const ROWS: u32 = 0x10_F500;
    pub const BOOKS_GAME_DAY: u32 = 0xD0_8320;
    pub const NUMBER_MAX: u32 = 9_999_999;
    /// Seconds per game that fit (`999:00`).
    pub const AVERAGE_MAX: u32 = 59_940;
}

/// Fault screen and endless tests (`system::bios_fault`).
pub mod bios_fault {
    pub const STOP: u32 = 0xC1_5B74;
    pub const STOPPED: u32 = 0xC1_5B7C;
    pub const BURN_RAM: u32 = 0xC1_0BA8;
    pub const BURN_SRAM: u32 = 0xC1_0BB8;
    pub const BURN_AGAIN: u32 = 0xC1_0BCA;

    /// Colour (on a console) and text of each fault.
    pub const COLORS: u32 = 0xC1_5B84;
    pub const MESSAGES: u32 = 0xC1_5A88;
    pub const MSG_BURN_IN: u32 = 0xC1_0A6E;
    /// Faults below this one are of a memory.
    pub const MEMORY_CODES: u16 = 5;

    // --- Where it failed, what was written and what was read.
    pub const ADDRESS: u32 = 0x10_FD00;
    pub const WRITTEN: u32 = 0x10_FD04;
    pub const READ: u32 = 0x10_FD06;
    pub const CODE: u32 = 0x10_FD08;

    pub const FIX_WORDS: u32 = 0x500;
    pub const TEXT_COLOR: u32 = 0x40_01E2;
    pub const BURN_COLOR: (u32, u32) = (0x40_0002, 0x0EEE_0000);
}

/// NEO GEO animation (`system::bios_eyecatcher`).
pub mod bios_eyecatcher {
    // --- Code.
    pub const FRAME: u32 = 0xC1_69D6;
    pub const FRAME_VBLANK: u32 = 0xC1_69F0;
    pub const FRAME_AGAIN: u32 = 0xC1_6A50;
    pub const CLEAR_PALETTE1: u32 = 0xC1_6AB0;
    pub const CLEAR_PALETTE0: u32 = 0xC1_6AD4;
    pub const SETUP_SPRITES: u32 = 0xC1_6AF0;
    pub const JINGLE: u32 = 0xC1_6BB8;
    pub const NOTICE_SYNC: u32 = 0xC1_6DA2;
    pub const NOTICE_USA: u32 = 0xC1_6DA6;
    pub const LEAVE_SYNC: u32 = 0xC1_6E40;
    pub const LEAVE_END: u32 = 0xC1_6E44;

    // --- Datos.
    /// Routine of each step.
    pub const STEP_TABLE: u32 = 0xC1_6A52;
    /// Message that copies the sprite tables to VRAM.
    pub const MSG_TABLES: u32 = 0xC1_6A7A;
    pub const MSG_SPRITES: u32 = 0xC1_FB0E;
    pub const MSG_USA: u32 = 0xC1_FDAA;
    pub const MSG_JAPAN: u32 = 0xC1_FE52;
    /// Colour groups while it opens and of the flash.
    pub const LOGO_IN_COLORS: u32 = 0xC1_F80E;
    pub const FLASH_COLORS: u32 = 0xC1_F82E;
    /// Groups of five colours and that of the background.
    pub const COLOR_SETS: u32 = 0xC1_F83E;
    pub const LETTERS: u32 = 0xC1_FB4A;
    pub const NOTICE_COLORS: u32 = 0xC1_FD8A;
    /// Tile bank of the logo in the cartridge.
    pub const CART_LOGO_BANK: u32 = 0x115;

    // --- RAM: the step, its counts and the sprite tables (two sides of 18).
    pub const STEP: u32 = 0x10_FCD8;
    pub const INDEX: u32 = 0x10_FCDA;
    pub const LETTER: u32 = 0x10_FCDE;
    pub const LETTER_AT: u32 = 0x10_FCE0;
    pub const LETTER_FROM: u32 = 0x10_FCE2;
    pub const COLORS_PENDING: u32 = 0x10_FCE6;
    pub const COLORS: u32 = 0x10_FCE8;
    pub const LEFT_Y: u32 = 0x10_FC00;
    pub const RIGHT_Y: u32 = 0x10_FC24;
    pub const LEFT_X: u32 = 0x10_FC48;
    pub const RIGHT_X: u32 = 0x10_FC6C;
    pub const SHRINK: u32 = 0x10_FC90;
    pub const SHRINK_RIGHT: u32 = 0x10_FCB4;

    // --- Palette.
    pub const LOGO_COLORS: u32 = 0x40_01E2;
    pub const NOTICE_PALETTE: u32 = 0x40_0020;

    pub const LOGO_TILES: [u32; 2] = [0xC1_FA7E, 0xC1_FAC6];
    pub const SOUND_JINGLE: u8 = 2;
}

/// Boot, interrupts and frame loop.
pub mod system {
    /// Routine the timer interrupt jumps to.
    pub const TIMER_IRQ_HOOK: u32 = 0x10_6EA8;
    /// Copy of `REG_LSPCMODE` kept by the game.
    pub const LSPC_MODE_SHADOW: u32 = 0x10_6EAC;
    /// 1 = the machine is 50 Hz.
    pub const IS_PAL: u32 = 0x10_6EAE;
    /// Copy of `REG_VRAMADDR` restored at the end of each vblank.
    pub const VRAM_ADDR_SHADOW: u32 = 0x10_6EE4;
    /// Nonzero: the vblank work for this frame is done and the frame loop can
    /// go on.
    pub const FRAME_READY: u32 = 0x10_6ED8;
    /// Vblanks since the last game frame.
    pub const VBLANKS_THIS_FRAME: u32 = 0x10_6ED9;
    /// Vblanks still to be skipped doing nothing.
    pub const VBLANK_DELAY: u32 = 0x10_6EDA;
    /// The palette must be copied out on the next vblank.
    pub const PAL_FLUSH_REQUEST: u32 = 0x10_6EDB;
    /// Nonzero: do not copy the palette (it is being written).
    pub const PAL_FLUSH_BLOCK: u32 = 0x10_6EDC;
    /// Vblanks in a row without the frame loop advancing; from 10 on the
    /// watchdog is no longer kicked.
    pub const STALL_VBLANKS: u32 = 0x10_6EDD;
    /// The game has already completed some frame.
    pub const FRAME_STARTED: u32 = 0x10_6EDE;
    /// Waiting turns of the frame loop (word).
    pub const IDLE_SPINS: u32 = 0x10_6EE0;
    /// Vblanks without work (word).
    pub const SKIPPED_VBLANKS: u32 = 0x10_6EE2;
    /// Game frames (byte, wraps around).
    pub const FRAME_COUNTER: u32 = 0x10_6F28;
    /// Last reply of the sound driver read in the frame.
    pub const SOUND_REPLY_FRAME: u32 = 0x10_6F29;
    /// Parameters set by the frame loop at the start.
    pub const FRAME_PARAM_A: u32 = 0x10_6F2A;
    pub const FRAME_PARAM_B: u32 = 0x10_6F2B;
    /// Per-frame flag: the current one (set by the tasks) and the previous
    /// one's.
    pub const FRAME_FLAG: u32 = 0x10_E48B;
    pub const FRAME_FLAG_PREV: u32 = 0x10_E48A;
    /// Flag of the attract mode.
    pub const ATTRACT_FLAG: u32 = 0x10_E486;
    /// First word of the RAM (bit 7 of the first byte: always read the pads).
    pub const RAM_FIRST_WORD: u32 = 0x10_0000;
    /// Area of the game's RAM cleared on going back to the BIOS.
    pub const GAME_RAM: u32 = 0x10_0080;
    pub const GAME_RAM_LEN: u32 = 0xE40C;
    /// BIOS start: flag, nonzero if coming from a cold boot.
    pub const BIOS_START_FLAG: u32 = 0x10_FE80;
    /// Queue of calls deferred to the vblank: 8 entries of (routine, context)
    /// and read / write pointers.
    pub const DEFERRED_QUEUE: u32 = 0x10_6EE6;
    pub const DEFERRED_LEN: u8 = 8;
    pub const DEFERRED_READ: u32 = 0x10_6F26;
    pub const DEFERRED_WRITE: u32 = 0x10_6F27;
    /// Pair of flags initialised together (0 on arcade, 4 on console).
    pub const DUAL_FLAG: [u32; 2] = [0x10_81BF, 0x10_81C0];
    /// Title settings.
    pub const TITLE_FLAG_A: u32 = 0x10_6ECC;
    pub const TITLE_FLAG_B: u32 = 0x10_6ECD;
    pub const TITLE_FLAG_C: u32 = 0x10_007B;
    /// Vblanks since the last game frame.
    pub const HISCORES: u32 = 0x10_0002;
    pub const DEFAULT_HISCORES: u32 = 0x2F_53B2;
    pub const HISCORES_LEN: u32 = 120;
}

/// High score table: a player's entry at the end of the game.
pub mod hiscore {
    /// Score of each player (8 digits, one per byte).
    pub const SCORES: [u32; 2] = [0x10_6E94, 0x10_6E9C];
    /// Where the packed score goes (4 BCD bytes).
    pub const PACKED: u32 = 0x10_81B6;
    /// High score table: 10 entries of 12 bytes {player, rank, score (long),
    /// name (3 words)}.
    pub const TABLE: u32 = 0x10_0002;
    pub const ENTRIES: u32 = 10;
    pub const ENTRY_LEN: u32 = 12;
    pub const E_PLAYER: u32 = 0;
    pub const E_RANK: u32 = 1;
    pub const E_SCORE: u32 = 2;
    pub const E_NAME: [u32; 3] = [6, 8, 0xA];
    /// Blank letter of the newly entered name.
    pub const NAME_BLANK: u16 = 0x0B40;
    /// Name entry task and its fields.
    pub const NAME_ENTRY: u32 = 0x09_7D24;
    pub const NE_VRAM: u32 = 0x80;
    pub const NE_PLAYER: u32 = 0x88;
    /// Fix layer position of each player's header.
    pub const HEADER_VRAM: [u32; 2] = [0x7063, 0x7323];
    /// Field of the calling task cleared if there is no high score.
    pub const PENDING: u32 = 0x21;

    // --- name task (entering it at the end of the game, or making it blink on
    // the table)
    /// `$FF` = row of the table (`NAME_BLINK`); 0 = at the end of the game.
    pub const NE_ROW_MODE: u32 = 0x21;
    /// Letters already placed (0..3), chosen letter (index in `NAME_CHARS`),
    /// name (3 words), total count, idle count and cursor count.
    pub const NE_CURSOR: u32 = 0x70;
    pub const NE_CHAR: u32 = 0x72;
    pub const NE_NAME: u32 = 0x74;
    pub const NE_TIMER: u32 = 0x7A;
    pub const NE_IDLE: u32 = 0x7C;
    pub const NE_BLINK: u32 = 0x7E;
    /// Offset of the name from `NE_VRAM` (long).
    pub const NE_NAME_OFF: u32 = 0x84;
    pub const NE_RANK: u32 = 0x8A;
    /// Direction buttons of the last press, and a byte that is only cleared.
    pub const NE_KEYS: u32 = 0x8C;
    pub const NE_KEYS_B: u32 = 0x8D;
    /// Fields of the parent task: pending rows and its `PENDING`.
    pub const NE_PARENT_ROWS: u32 = 0x20;
    pub const NE_RUN: u32 = 0x09_7D78;
    pub const NE_BLINK_LOOP: u32 = 0x09_806A;
    pub const NE_NAME_OFF_ROW: u32 = 0x300;
    pub const NE_NAME_OFF_ALONE: u32 = 0xC0;
    /// On starting without a table a 14 × 2 rectangle is cleared.
    pub const NE_ALONE_CLEAR: (u16, u16) = (0xE, 2);
    /// Letters that can be chosen (41; the last one is "end").
    pub const NAME_CHARS: u32 = 0x2F_54B2;
    pub const NAME_CHARS_LEN: u16 = 0x29;
    pub const NAME_END_CHAR: u16 = 0x0CE6;
    /// Pointers (one per player) to the bytes of just-pressed and repeated
    /// buttons, and what is checked in each.
    pub const NE_PRESSED: u32 = 0x2F_552C;
    pub const NE_REPEAT: u32 = 0x2F_5534;
    pub const NE_PRESSED_MASK: u8 = 0x3C;
    pub const NE_REPEAT_MASK: u8 = 0x0C;
    pub const NE_DIR_MASK: u8 = 0x0C;
    pub const NE_KEY_LEFT: u8 = 1 << 2;
    pub const NE_KEY_RIGHT: u8 = 1 << 3;
    pub const NE_KEY_A: u8 = 1 << 4;
    pub const NE_KEY_B: u8 = 1 << 5;
    /// Idle frames and total frames before the name is accepted.
    pub const NE_IDLE_LIMIT: u16 = 0x12C;
    pub const NE_TIME_LIMIT: u16 = 0x384;
    /// Final blink: lasts `NE_BLINK_END` frames, blinks (bit 3) until
    /// `NE_BLINK_STEADY`.
    pub const NE_BLINK_END: i16 = 0x60;
    pub const NE_BLINK_STEADY: i16 = 0x48;
    pub const NE_BLINK_BIT: u16 = 1 << 3;
    /// The cursor shows blank when this bit of its count is set.
    pub const NE_CURSOR_BIT: u16 = 1 << 4;
    /// Width of the score being cleared and of the rank with the name.
    pub const NE_SCORE_COLS: u16 = 0x10;
    pub const NE_ROW_COLS: u16 = 6;
    /// The name "SEX" is changed to "OH!".
    pub const NAME_CENSORED: [u16; 3] = [0x0BA6, 0x0B8A, 0x0CA0];
    pub const NAME_REPLACEMENT: [u16; 3] = [0x0C8E, 0x0C80, 0x0B42];

    // --- high score table screen
    pub const TABLE_END: u32 = 0x10_007A;
    /// Task fields: rows with a name to be entered, logo state (copied by the
    /// logo at the end: `$FF` = rows one at a time), count, next row (entry and
    /// position) and final wait.
    pub const ROWS_PENDING: u32 = 0x20;
    pub const LOGO_STATE: u32 = 0x21;
    pub const ONE_BY_ONE: u8 = 0xFF;
    pub const TIMER: u32 = 0x70;
    pub const ROW_PTR: u32 = 0x72;
    pub const ROW_VRAM: u32 = 0x76;
    pub const HOLD: u32 = 0x80;
    pub const HOLD_FRAMES: u16 = 0x3C;
    pub const SCENE: u8 = 0xB;
    pub const TITLE: (u16, u32, u16) = (0x719B, 0x2F_54A0, 0x4300);
    pub const LOGO_FADE_IN: u32 = 0x09_794C;
    pub const LOGO_STATIC: u32 = 0x09_7962;
    pub const WAIT_LOGO: u32 = 0x09_7852;
    pub const ROWS_DELAY: u32 = 0x09_788C;
    pub const ROWS_STEP: u32 = 0x09_78AC;
    pub const ROWS_ALL: u32 = 0x09_78FA;
    pub const HOLD_LOOP: u32 = 0x09_792E;
    pub const DONE: u32 = 0x09_794A;
    pub const ROWS_START_DELAY: i16 = 0x10;
    pub const ROW_DELAY: i16 = 2;
    pub const FIRST_ROW_VRAM: u32 = 0x70A6;
    pub const ROW_VRAM_STEP: u32 = 2;
    /// Headers (position, glyph list) and their attributes.
    pub const HEADERS: [(u16, u32); 3] = [(0x7083, 0x2F_547C), (0x71A3, 0x2F_5486), (0x72C3, 0x2F_5490)];
    pub const HEADER_ATTR: u16 = 0x4000;
    /// Row: blinking task of the newly entered name, offsets of the score and
    /// of the name, and attributes.
    pub const NAME_BLINK: u32 = 0x09_7CC4;
    pub const ROW_SCORE_DX: u32 = 0xC0;
    pub const ROW_NAME_DX: u32 = 0x240;
    pub const NAME_ATTR: u16 = 0x4000;
    pub const NAME_STEP: u16 = 0x40;
    pub const SCORE_DIGITS: u32 = 8;
    pub const SCORE_ATTR: u16 = 0x4000;
    /// Rank: glyph and text (1st … 11th; any other value = the first).
    pub const RANK_GLYPHS: u32 = 0x2F_542A;
    pub const RANK_TEXTS: u32 = 0x2F_5440;
    pub const RANK_MAX: u16 = 10;
    pub const RANK_ATTR: u16 = 0x4000;
    pub const RANK_TEXT_DX: u16 = 0x41;
    pub const RANK_TEXT_ATTR: u16 = 0x4300;
    /// Table logo: sprite, position, scripts (one at random), loop and fields
    /// (finished, transparency and level, which go up `$20` at a time).
    pub const LOGO_GFX: u16 = 0x15F;
    pub const LOGO_POS: (u16, u16) = (0xA0, 0x180);
    pub const LOGO_SCRIPTS: u32 = 0x2F_5504;
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    pub const LOGO_LOOP: u32 = 0x09_79BC;
    pub const LOGO_DONE: u32 = 0x20;
    pub const LOGO_ALPHA: u32 = 0x32;
    pub const LOGO_LEVEL: u32 = 0x70;
    pub const LOGO_STEP: u8 = 0x20;
    pub const LOGO_FULL: u16 = 0xFF;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    /// Starting states of the logo (state, transparency, level): fading in and
    /// already visible.
    pub const LOGO_STARTS: [(u8, u8, u16); 2] = [(0xFF, 0, 0), (0x7F, 0xFF, 0xFF)];
}

/// Attract mode scenes after the game (flash and scene C).
pub mod attract {
    pub const TIMER: u32 = 0x70;
    /// Field of the script task the flash sets to 0 at the end.
    pub const FLASH_PENDING: u32 = 0x21;
    /// Timers of the script task during the wait.
    pub const TIMER_A: u32 = 0x44;
    pub const TIMER_B: u32 = 0x45;
    pub const TIMERS_START: u8 = 2;
    pub const FLASH_SOUND: u16 = 0x27;
    pub const WHITE_FLASH_TASK: u32 = 0x04_6608;
    pub const WHITE_FLASH_LOOP: u32 = 0x04_6632;
    pub const WHITE_FLASH_DONE: u32 = 0x04_6664;
    /// Colours of the flash (cyan and white) and frames of each fade.
    pub const FLASH_COLORS: [(u16, u16, u16); 2] = [(0, 0x1F, 0x1F), (0x1F, 0x1F, 0x1F)];
    pub const FLASH_FRAMES: u16 = 0x10;
    pub const FLASH_WAIT: u16 = 0x20;
    pub const FLASH_DONE_WAIT: u16 = 0x10;
    pub const MISSION_FLAG_B1: u32 = 0x10_81B1;
    pub const SCENE_C_TASK: u32 = 0x04_6682;
    pub const SCENE_C_FADE: u32 = 0x04_66B4;
    pub const SCENE_C_FINISH: u32 = 0x04_66DA;
    pub const SCENE_C: u8 = 0xC;
    /// Fades (type from `fade::SPAWNERS`, parameter) and waits.
    pub const SCENE_C_FADES: [(usize, u16); 2] = [(1, 3), (0, 2)];
    pub const SCENE_C_WAITS: [u16; 2] = [0x78, 0x3C];
    /// From this demo mission on, the ending wait is launched too.
    pub const PEACE_MIN_MISSION: u8 = 6;
    pub const PEACE_TASK: u32 = 0x05_9B6A;
}

/// Command queue to the sound driver (Z80).
pub mod sound {
    /// Requests the coin sound on the next vblank (requested by the BIOS
    /// through vector `COIN_SOUND` of the header).
    pub const COIN_SOUND_REQUEST: u32 = 0x10_007A;
    /// Circular queue of 32 commands.
    pub const QUEUE: u32 = 0x10_8184;
    pub const QUEUE_LEN: u16 = 32;
    pub const QUEUE_READ: u32 = 0x10_81A4;
    pub const QUEUE_WRITE: u32 = 0x10_81A6;
    /// Last reply of the Z80 and the last one processed.
    pub const REPLY: u32 = 0x10_81A8;
    pub const REPLY_SEEN: u32 = 0x10_81A9;
    pub const REPLY_AUX: u32 = 0x10_81AA;
    /// Extra life sound by the task's owner (`+$0C`): player 1's or, for any
    /// other, 2's.
    pub const EXTRA_LIFE_OWNER: u32 = 0x0C;
    pub const EXTRA_LIFE: [u16; 2] = [0x1123, 0x1087];
    /// Last system command (< `0x20`) queued; it is not repeated.
    pub const LAST_SYSTEM_CMD: u32 = 0x10_81AC;
    /// Commands below this value are system ones.
    pub const FIRST_SOUND_CODE: u8 = 0x20;
    /// Initial command queued at boot.
    pub const CMD_INIT: u8 = 4;
    /// System commands: restart the driver, prepare two voices, stop a sound,
    /// effect and music settings (with their value after them).
    pub const CMD_SILENCE: u8 = 5;
    pub const CMD_RESET: u8 = 6;
    pub const CMD_STOP: u8 = 0x0C;
    pub const CMD_EFFECT_SETTING: u8 = 0x0A;
    pub const CMD_MUSIC_SETTING: u8 = 0x0B;
    /// Sound codes (`hi << 8 | lo`): above `CODE_LIMIT` there is no sound;
    /// those with high byte 1, 2 or 3 are mute; those with high byte 0 or
    /// `>= MUSIC_FIRST` (music and voices) do not sound in the arcade demo with
    /// `DEMO_SOUND` off nor, if `SOUND_LOCK` is set, while the lock lasts.
    pub const CODE_LIMIT: u16 = 0x2000;
    pub const MUSIC_FIRST: u16 = 0x1000;
    /// Blocks music and voices (`REPLY_AUX`, shared with the driver).
    pub const SOUND_LOCK: u32 = REPLY_AUX;
    /// Arcade (`DEMO SOUND`) and cartridge setting: sound in the demo.
    pub const DEMO_SOUND: u32 = 0x10_FD8D;
    pub const MVS_DEMO_SOUND: u32 = 0xD0_0046;
}

/// Task scheduler.
pub mod task {
    /// The two tasks whose children are cleared by `Task_WalkTwoArenas_05DD2A`.
    pub const ARENAS: [u32; 2] = [0x10_0800, 0x10_08A0];
    /// Circular list of fixed tasks, starting at the first.
    pub const ARENA: u32 = 0x10_0080;
    /// Last fixed task.
    pub const LAST_FIXED: u32 = 0x10_0940;
    /// ROM table with the (block, routine) of each fixed task.
    pub const FIXED_TABLE: u32 = 0x27_8000;
    /// Free blocks for new tasks.
    pub const POOL: u32 = 0x10_0A80;
    pub const POOL_COUNT: u32 = 160;
    pub const SIZE: u32 = 0xA0;
    /// Head of the list of free blocks (`0xFFFFFFFF` = empty).
    pub const FREE_LIST: u32 = 0x10_6E80;
    pub const NIL: u32 = 0xFFFF_FFFF;
    /// Current task.
    pub const CURRENT: u32 = 0x10_6E84;
    /// Tasks marked on the previous frame / on this one, and total run.
    pub const MARKED_PREV: u32 = 0x10_6E88;
    pub const MARKED: u32 = 0x10_6E8A;
    pub const RUN_COUNT: u32 = 0x10_6E8C;
    /// Stack saved before calling each task.
    pub const SAVED_SP: u32 = 0x10_6E8E;
    /// Fields of a task.
    pub const HANDLER: u32 = 0x00;
    pub const PREV: u32 = 0x04;
    pub const NEXT: u32 = 0x08;
    pub const OWNER: u32 = 0x0C;
    pub const PRIORITY: u32 = 0x10;
    pub const FLAGS: u32 = 0x12;
    pub const FLAGS_MARKED: u8 = 1 << 1;
    pub const FLAGS2: u32 = 0x13;
    pub const FLAGS2_FRESH: u8 = 1 << 6;
    pub const TIMER_A: u32 = 0x44;
    pub const TIMER_B: u32 = 0x45;
    pub const TIMER_C: u32 = 0x59;
    pub const FLAGS3: u32 = 0x5A;
    pub const FLAGS4: u32 = 0x69;
    /// Task pointers set to "none" (`NIL`), 4 at a time.
    pub const PTR_SLOTS_FIRST: u32 = 0x10;
    pub const PTR_SLOTS_LAST: u32 = 0x9C;
    /// Block that new tasks point at when the pool is empty (the writes of a
    /// task that could not be created fall there).
    pub const OVERFLOW_BLOCK: u32 = 0x10_09E0;
    /// Boot task and the fixed tasks it gives a routine to.
    pub const BOOT: u32 = 0x10_0120;
    /// (task, routine) installed by the boot task, in order.
    pub const BOOT_INSTALL: [(u32, u32); 12] = [
        (0x10_08A0, super::routine::IDLE),
        (0x10_0800, super::routine::IDLE),
        (0x10_06C0, super::routine::PLAYERS_FRAME_TASK_88),
        (0x10_0440, super::routine::IDLE),
        (0x10_04E0, super::routine::IDLE),
        (0x10_0620, super::routine::PLAYERS_FRAME_TASK_8D),
        (0x10_0580, super::routine::IDLE),
        (0x10_0760, super::routine::SLUG_FRAME_TASK),
        (0x10_0300, super::routine::IDLE),
        (0x10_03A0, super::routine::IDLE),
        (0x10_0260, super::routine::IDLE),
        (0x10_01C0, super::routine::SCHEDULER_BOOTSTRAP),
    ];
    /// Tasks the boot one restarts afterwards (the player entities and
    /// another).
    pub const BOOT_RESET: [u32; 3] = [0x10_0440, 0x10_04E0, 0x10_0580];
    /// Fixed task of the Slug (SV-001).
    pub const SLUG: u32 = 0x10_0580;
    /// Bytes of the player and Slug entities that three fixed tasks clear every
    /// frame.
    pub const FRAME_FLAG_8D: u32 = 0x8D;
    pub const FRAME_FLAG_88: u32 = 0x88;
    /// Another task pointer set to `NIL` on removing it.
    pub const LINK: u32 = 0x48;
    /// Palette slots of the task: up to 4 indices (words) and how many are
    /// taken.
    pub const PAL_SLOTS: u32 = 0x16;
    pub const PAL_SLOT_COUNT: u32 = 0x1E;
    /// Sprite entry in use (index in the sprite table).
    pub const SPRITE_ENTRY: u32 = 0x14;
    /// Position (x, y), sprite attributes, orientation and layer.
    pub const POS_X: u32 = 0x22;
    pub const POS_Y: u32 = 0x24;
    pub const SPRITE_ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const LAYER: u32 = 0x11;
    /// Bits of `SPRITE_ATTR` cleared by the scenes.
    pub const SPRITE_ATTR_KEEP: u16 = 0xFFE3;
    /// Bits of `SPRITE_ATTR` recomputed with the depth (y).
    pub const SPRITE_ATTR_DEPTH_KEEP: u16 = 0xE01F;
    /// Scripted animation: cursor, start, counter, wait and loop.
    pub const ANIM_PC: u32 = 0x3C;
    pub const ANIM_START: u32 = 0x40;
    pub const ANIM_STEPS: u32 = 0x3B;
    pub const ANIM_WAIT: u32 = 0x46;
    pub const ANIM_LOOP: u32 = 0x47;
    /// Bit of `FLAGS4`: the animation has just started.
    pub const FLAGS4_ANIM_STARTED: u8 = 1 << 5;
    /// Cursor of the script run by the task (see `script`).
    pub const SCRIPT_CURSOR: u32 = 0x70;
    /// Initial values of a task's fields (offset, value). Original:
    /// `Entity_InitFields_05DC34`.
    pub const RESET_WORDS: [(u32, u16); 8] =
        [(0x14, 0), (0x16, 0xFFFF), (0x18, 0xFFFF), (0x1A, 0xFFFF), (0x1C, 0xFFFF), (0x1E, 0), (0x38, 0), (0x26, 0)];
    pub const RESET_BYTES: [(u32, u8); 13] = [
        (0x12, 0), (0x13, 0), (0x5A, 0), (0x69, 0), (0x5B, 0), (0x6B, 0), (0x32, 0xFF), (0x33, 0xFF),
        (0x3A, 0), (0x59, 0), (0x45, 0), (0x44, 0), (0x6A, 0),
    ];
    pub const RESET_LONGS: [u32; 2] = [0x28, 0x2C];
    /// Another flags byte of the task cleared by the frame loop.
    pub const FLAGS5: u32 = 0x5B;
    /// Flags that survive each pass of the scheduler.
    pub const FLAGS3_KEEP_BEFORE: u8 = 0x01;
    pub const FLAGS4_KEEP_BEFORE: u8 = 0x17;
    pub const FLAGS3_KEEP_AFTER: u8 = 0xFA;
    pub const FLAGS4_KEEP_AFTER: u8 = 0x68;
    /// Bit 0 of `FLAGS`: fixed task (not freed).
    pub const FLAGS_FIXED: u8 = 1 << 0;
}

/// Palette: RAM copy written out in the vblank.
pub mod palette {
    /// 256 palettes of 32 bytes; the first word of each is the "modified" mark
    /// (colour 0 is always transparent).
    pub const SHADOW: u32 = 0x10_A2D4;
    pub const COUNT: u32 = 256;
    pub const SIZE: u32 = 32;
    /// Palettes checked in the normal loop (255 goes separately).
    pub const SCANNED: u32 = 0xC4;
    pub const BACKDROP: u32 = 255;
    /// Nonzero: there are modified palettes.
    pub const ANY_DIRTY: u32 = 0x10_A2CE;
    /// Pending bank changes.
    pub const BANK_SWAP_PENDING: u32 = 0x10_A2D0;
    pub const BANK_SWAP_ACTIVE: u32 = 0x10_A2D1;
    pub const FADE_STEP: u32 = 0x10_A2D2;
    /// Other palette module variables cleared at start.
    pub const STATE_BYTES: [u32; 6] = [0x10_A2C8, 0x10_A2CA, 0x10_A2CB, 0x10_A2CC, 0x10_A2CF, 0x10_A2D0];
    /// Full-screen fade: mode (0 = no, `FADE_TO_WHITE`, other = to black), mode
    /// of the previous frame and level of each component (R, G, B).
    pub const FADE_MODE: u32 = 0x10_A2C8;
    pub const FADE_MODE_PREV: u32 = 0x10_A2C9;
    pub const FADE_TO_WHITE: u8 = 0xFF;
    /// Value of `FADE_MODE_PREV` that does not force the colours to be
    /// restored.
    pub const FADE_PREV_IGNORED: u8 = 0x80;
    pub const FADE_LEVEL: [u32; 3] = [0x10_A2CA, 0x10_A2CB, 0x10_A2CC];
    /// During the update: the pass of the background palette is done.
    pub const BACKDROP_PASS: u32 = 0x10_A2CD;
    /// `FADE_STEP` other than this value: the other palette RAM bank is being
    /// cleared to white (16 palettes per vblank).
    pub const FADE_STEP_DONE: u8 = 0xFF;
    pub const BANK_CLEAR_STEPS: u8 = 16;
    pub const BANK_CLEAR_PALETTES: u32 = 16;
    pub const WHITE: u16 = 0x7FFF;
    /// Colours per palette and bytes per colour in ROM (R, G, B, padding).
    pub const COLORS: u32 = 16;
    pub const SOURCE_COLOR_SIZE: u32 = 4;
    /// ROM table: RGB555 colour → Neo Geo colour.
    pub const RGB555_TO_NEOGEO: u32 = 0x00_2F30;
    /// ROM table with 32 pointers to tables of 32 steps: how far a component at
    /// distance `n` advances at step `k`.
    pub const STEP_TABLES: u32 = 0x01_2F30;
    pub const COMPONENT_MAX: u8 = 0x1F;
    /// Fields of a palette entry (the same entries as `sprites::TABLE`): flags,
    /// colours (ROM), fade period (`NO_FADE` = none), destination colours,
    /// step, step increment and timer.
    pub const ENTRY_COLORS: u32 = 0x02;
    pub const ENTRY_PERIOD: u32 = 0x08;
    pub const ENTRY_TARGET: u32 = 0x0A;
    pub const ENTRY_STEP: u32 = 0x0E;
    pub const ENTRY_STEP_INC: u32 = 0x0F;
    pub const ENTRY_TIMER: u32 = 0x10;
    pub const NO_FADE: u16 = 0xFFFF;
    pub const FADE_STEPS: i8 = 0x20;
    /// Flag bits of an entry.
    pub const E_LOAD: u8 = 1 << 0;
    pub const E_FADING: u8 = 1 << 1;
    pub const E_NO_SCREEN_FADE: u8 = 1 << 3;
    pub const E_CLEAR: u8 = 1 << 6;
    pub const E_SKIP: u8 = 1 << 7;
    /// Flags left in a cleared entry.
    pub const E_CLEARED: u8 = 0x80;
}

/// Sprite table of the game and draw queues.
pub mod sprites {
    /// 256 entries of 32 bytes; the first word of a free entry is `FREE_MARK`.
    pub const TABLE: u32 = 0x10_82C8;
    pub const COUNT: u32 = 256;
    pub const SIZE: u32 = 32;
    pub const FREE_MARK: u16 = 0x8800;
    /// Stack of free indices (0..`FREE_COUNT`) and its size.
    pub const FREE_STACK: u32 = 0x10_81C2;
    pub const FREE_COUNT: u16 = 0x30;
    pub const FREE_TOP: u32 = 0x10_82C2;
    pub const STATE_WORDS: [u32; 2] = [0x10_82C4, 0x10_82C6];
    /// Read position of the free ring (on allocating).
    pub const FREE_READ: u32 = 0x10_82C4;
    /// Task sprite entries: one with the same graphics is looked for among the
    /// `SEARCH_COUNT` entries from `FREE_INDEX_BASE`.
    pub const SEARCH_COUNT: u16 = 47;
    /// An entry with any of these bits is not shared.
    pub const NOT_SHARED: u8 = 0x84;
    /// First byte of a newly allocated entry.
    pub const TAKEN_MARK: u8 = 0x01;
    /// Bit of the task's first byte that prevents its entries from being
    /// reused.
    pub const TASK_NO_REUSE: u8 = 0x04;
    /// A task has at most this many entries.
    pub const TASK_MAX_ENTRIES: u16 = 3;
    /// The stack of free indices is really a ring of `FREE_COUNT`: write
    /// position (on freeing).
    pub const FREE_WRITE: u32 = 0x10_82C6;
    /// Freed entries go back to the ring minus this index.
    pub const FREE_INDEX_BASE: u16 = 0x94;
    /// First byte of a newly freed entry.
    pub const RELEASED_MARK: u8 = 0x88;
    /// Fields of an entry: graphics and references.
    pub const ENTRY_DATA: u32 = 0x02;
    pub const ENTRY_REFS: u32 = 0x06;
    pub const ENTRY_AUX: u32 = 0x08;
    /// First byte of an entry loaded empty.
    pub const EMPTY_MARK: u8 = 0x40;
    /// ROM lists with the fixed palettes loaded at the start of each scene:
    /// (mark << 8 | index, palette number) ended by `0xFFFF`. The low one
    /// starts at entry `LOW_LIST_FIRST` with its data at `LOW_LIST_DATA`; the
    /// high one does not shift the index.
    pub const LOW_LIST: u32 = 0x00_09FA;
    pub const LOW_LIST_FIRST: u32 = 0x74;
    pub const LOW_LIST_MAX: u32 = 0x20;
    pub const LOW_LIST_DATA: u32 = 0x01_4E00;
    pub const HIGH_LIST: u32 = 0x00_09B4;
    pub const HIGH_LIST_MAX: u32 = 0x74;
    pub const HIGH_LIST_DATA: u32 = 0x01_CE00;
    /// Palette animation of an entry (`$002C30`): data from `ANIM_DATA` (64
    /// bytes per step) and its fields.
    pub const ANIM_DATA: u32 = 0x01_4E00;
    pub const ENTRY_ANIM_DATA: u32 = 0x0A;
    pub const ENTRY_ANIM_LEN: u32 = 0x08;
    pub const ENTRY_ANIM_LEFT: u32 = 0x10;
    pub const ENTRY_ANIM_STEP: u32 = 0x0E;
    pub const ENTRY_ANIM_MODE: u32 = 0x0F;
    pub const ANIMATING: u8 = 1 << 1;
    pub const LIST_END: u16 = 0xFFFF;
    /// Sharing of the hardware sprites: start, end and cut of the game's area,
    /// and two variables set to 0.
    pub const BAND_FIRST: u32 = 0x10_E1F6;
    pub const BAND_END: u32 = 0x10_E1F8;
    pub const BAND_SPLIT: [u32; 2] = [0x10_E1FA, 0x10_E1FC];
    pub const BAND_CLEAR: [u32; 2] = [0x10_E1F4, 0x10_E1FE];
    pub const BAND_TOTAL: u16 = 0x17C;
    /// SCB3 (height/vertical position) of sprite 1: writing 0 hides it.
    pub const VRAM_SCB3_FIRST: u16 = 0x8201;
    pub const STATE_BYTES: [u32; 2] = [0x10_A2C9, 0x10_A2D1];
    /// Base of the renderer's variables (the original addresses them relative
    /// to it).
    pub const RENDER_BASE: u32 = 0x10_8080;
    /// There are sprite queues ready to be written out in the vblank.
    pub const FLUSH_PENDING: u32 = 0x10_E1EC;
    /// The two draw queues (a 12-byte descriptor each).
    pub const QUEUES: [u32; 2] = [0x10_E1CC, 0x10_E1D8];
    pub const QUEUE_ACTIVE: u32 = 0x08;
    pub const QUEUE_LIMIT: u32 = 0x04;
    pub const QUEUE_RESULT: u32 = 0x0A;
    /// More fields of the queue descriptor: first and last hardware sprite of
    /// the area and how far the writing of SCB1 got.
    pub const QUEUE_FIRST: u32 = 0x00;
    pub const QUEUE_LAST: u32 = 0x02;
    pub const QUEUE_REACHED: u32 = 0x06;
    /// Sort keys of the draw list (longs: high key, the record in the low
    /// word); `DRAW_LIST` points at those low words.
    pub const SORT_KEYS: u32 = 0x10_D4A8;
    pub const SORT_KEY_SIZE: u32 = 4;
    /// The second queue is only sorted if it starts before this.
    pub const SECOND_SORT_LIMIT: u16 = 0x344;
    /// Sprite column records (12 bytes): pointer to the tiles, attributes, SCB2
    /// (bit 15 = last record of the object, bit 12 = tiles reversed, low byte
    /// `FULL_HEIGHT` = no filler), SCB3 and SCB4 (low byte = number of tiles).
    pub const RECORDS: u32 = 0x10_C2D8;
    pub const RECORD_SIZE: u32 = 12;
    pub const R_TILES: u32 = 0x00;
    pub const R_ATTR: u32 = 0x04;
    pub const R_SCB2: u32 = 0x06;
    pub const R_SCB3: u32 = 0x08;
    pub const R_SCB4: u32 = 0x0A;
    pub const R_LAST: u8 = 0x80;
    pub const R_REVERSED: u16 = 1 << 12;
    pub const FULL_HEIGHT: u8 = 0xFF;
    pub const MAX_TILES: u8 = 0x1F;
    /// VRAM: SCB1 words per sprite and bases of SCB2 and SCB4.
    pub const SCB1_WORDS: u16 = 0x40;
    pub const SCB2: u16 = 0x8000;
    pub const SCB3: u16 = 0x8200;
    pub const SCB3_FIRST: u16 = 0x8201;
    pub const SCB4: u16 = 0x8400;
    /// Result of writing out each queue.
    pub const QUEUE_DONE: [u32; 2] = [0x10_E1E8, 0x10_E1EA];
    /// List of entries written out and length of each queue in it.
    pub const DRAW_LIST: u32 = 0x10_D4AA;
    pub const DRAW_LIST_SECOND: u32 = 0x348;
    pub const QUEUE_FILL: [u32; 2] = [0x10_E1C8, 0x10_E1CA];
    pub const DRAW_COUNT: u32 = 0x10_C2D4;
    /// Fix layer variables.
    pub const FIX_STATE: [u32; 3] = [0x10_E1FA, 0x10_E1F6, 0x10_E1F8];
    /// VRAM area of the fix layer and of the sprites cleared at start.
    pub const VRAM_FIX_CLEAR: u16 = 0x8200;
    pub const VRAM_FIX_CLEAR_WORDS: u32 = 0x17D;
    pub const VRAM_SCB1_CLEAR_WORDS: u32 = 0x5F40;
}

/// Pause.
pub mod pause {
    pub const ACTIVE: u32 = 0x10_E272;
    /// Blink counter of the pause text.
    pub const BLINK: u32 = 0x10_E273;
    pub const ENABLED: u32 = 0x10_E274;
    /// Bit of `pads::START_PRESSED` for each player's start button.
    pub const START_BIT: [u8; 2] = [0x02, 0x08];
    /// Pause and end of pause sounds.
    pub const SOUND_PAUSE: u16 = 0x10E0;
    pub const SOUND_UNPAUSE: u16 = 0x10E1;
    /// Pause text: "PAUSE" and its erasure (ROM strings ended by 0), its place
    /// on the fix layer, column step and attributes.
    pub const TEXT_SHOW: u32 = 0x01_3D32;
    pub const TEXT_HIDE: u32 = 0x01_3D38;
    pub const TEXT_AT: u16 = 0x725C;
    pub const TEXT_COLUMN: u16 = 0x20;
    pub const TEXT_ATTR: u16 = 0x2300;
    /// The text blinks with a period of 32 frames; erased on the 24th.
    pub const BLINK_PERIOD_MASK: u8 = 0x1F;
    pub const BLINK_HIDE_AT: u8 = 0x18;
}

/// Per-frame state of the pads.
pub mod pads {
    /// Working copies of the two pads (6 bytes each).
    pub const WORK: [u32; 2] = [0x10_6EB0, 0x10_6EB6];
    pub const REPEAT: u32 = 0x10_6EC8;
    pub const REPEAT_DEFAULT: u16 = 0x1002;
    pub const SNAPSHOT_FLAGS: u32 = 0x10_E20C;
    /// Recorded demo: mode (1 = playing), pointer and counters.
    pub const DEMO_MODE: u32 = 0x10_6ECA;
    pub const DEMO_PTR: u32 = 0x10_6EBE;
    pub const DEMO_WORDS: [u32; 3] = [0x10_6EC2, 0x10_6EC4, 0x10_6EBC];
    pub const DEMO_BYTE: u32 = 0x10_6EC6;
    /// Demo: position of the last change (its 4 high bits say which button
    /// changes), write / read position, frames of the current run and held
    /// buttons of each pad. With the demo over (or the buffer full) the mode
    /// becomes `DEMO_DONE` and the pads are left at zero.
    pub const DEMO_TOGGLE_POS: u32 = 0x10_6EC2;
    pub const DEMO_POS: u32 = 0x10_6EC4;
    pub const DEMO_RUN: u32 = 0x10_6EC6;
    pub const DEMO_HELD: [u32; 2] = [0x10_6EBC, 0x10_6EBD];
    pub const DEMO_PLAYING: u8 = 1;
    pub const DEMO_DONE: u8 = 2;
    /// Maximum frames of a run: 15 if it shares a byte with a change.
    pub const DEMO_RUN_SHARED: u8 = 0x0F;
    pub const DEMO_RUN_FULL: u8 = 0xFF;
    /// Bit 3 of the button number: it belongs to pad 2.
    pub const DEMO_P2_BIT: u8 = 8;
    /// ROM table with the demos and ROM flag that asks for them to be cleared.
    pub const DEMO_TABLE: u32 = 0x0E_7C00;
    pub const DEMO_CLEAR_FLAG: u32 = 0x02_5118;
    pub const DEMO_BUFFER_LEN: u32 = 0x200;
    /// Demo number passed to play none.
    pub const NO_DEMO: u16 = 0xFFFF;
    pub const DEMO_COUNT: u16 = 2;
    /// Task routines with which a player does not count as active.
    pub const INACTIVE_HANDLERS: [u32; 4] = [0xFFFF_FFFF, 0x52A, 0x400, 0x2_AE3E];
    /// Bit 7 of this byte of the player's task: playing.
    pub const PLAYER_TASK_ALIVE: u32 = 0x5B;
    /// Pads as left by the BIOS (held buttons of P1 and P2) and start/select
    /// buttons.
    pub const BIOS_P1: u32 = 0x10_FD96;
    pub const BIOS_P2: u32 = 0x10_FD9C;
    pub const BIOS_START: u32 = 0x10_FDAC;
    /// State of each player according to the BIOS (0 = not playing, 3 = out of
    /// credits / finished, 1 = playing).
    pub const BIOS_PLAYER_STATE: [u32; 2] = [0x10_FDB6, 0x10_FDB7];
    /// The four player state bytes of the BIOS (cleared together).
    pub const BIOS_PLAYER_STATE_ALL: [u32; 4] = [0x10_FDB6, 0x10_FDB7, 0x10_FDB8, 0x10_FDB9];
    pub const BIOS_PLAYER_PLAYING: u8 = 1;
    /// `PLAYER_START`: bits of the players who pressed start (set by the BIOS;
    /// the game leaves set the ones it accepts).
    pub const BIOS_START_FLAG: u32 = 0x10_FDB4;
    /// For each combination of `BIOS_START_FLAG` (bit 0 = player 1, bit 1 =
    /// player 2): new `USER_MODE`, (unused) and new state of each player (0 =
    /// unchanged).
    pub const START_TABLE: [[u8; 4]; 4] = [[0, 0, 0, 0], [2, 1, 1, 0], [2, 2, 0, 1], [2, 3, 1, 1]];
    pub const BIOS_PLAYER_OFF: u8 = 0;
    pub const BIOS_PLAYER_GAME_OVER: u8 = 3;
    /// Fields of a working pad (6 bytes).
    pub const PAD_PREV: u32 = 1;
    pub const PAD_HELD: u32 = 2;
    pub const PAD_PRESSED: u32 = 3;
    pub const PAD_REPEAT: u32 = 4;
    pub const PAD_REPEAT_TIMER: u32 = 5;
    /// Delay of the first repeat and of the following ones (the two bytes of
    /// `REPEAT`).
    pub const REPEAT_FIRST: u32 = 0x10_6EC8;
    pub const REPEAT_NEXT: u32 = 0x10_6EC9;
    /// Start buttons: held and just pressed.
    pub const START_HELD: u32 = 0x10_E20C;
    pub const START_PRESSED: u32 = 0x10_E20D;
    /// "In game" pads of each player (copy of `PAD_LIVE` if playing).
    pub const PAD_INGAME: [u32; 2] = [0x10_E212, 0x10_E218];
    /// Reading of the pads with the demo (record / play).
    pub const DEMO_READ: u32 = 0x02_511A;
    /// Active players on this frame.
    pub const ACTIVE_PLAYERS: u32 = 0x10_6ED1;
}

/// Original routines (entries that are called or jumped to).
pub mod routine {
    /// Lone `rts`: default hook of the timer interrupt.
    pub const NOP: u32 = 0x00_08F2;
    /// Task routine that does nothing (`rts`).
    pub const IDLE: u32 = 0x00_0400;
    pub const DEMO_TIMEOUT_RUN: u32 = 0x00_1C94;
    pub const CREDITS_WAIT: u32 = 0x00_1C74;
    /// `rts` left by the boot task when it ends.
    pub const BOOT_DONE: u32 = 0x00_0B90;
    /// Routine of the task that starts the game / the title.
    pub const SCHEDULER_BOOTSTRAP: u32 = 0x00_0E8E;
    pub const SCHEDULER: u32 = 0x00_0656;
    /// Point of the scheduler tasks return to.
    pub const SCHEDULER_AFTER_TASK: u32 = 0x00_06CA;
    /// Routine of a task being removed.
    pub const TASK_FINISHING: u32 = 0x00_052A;
    /// Clearing to white of 16 palettes of the other bank (deferred to the
    /// vblank).
    pub const PAL_BANK_CLEAR_STEP: u32 = 0x01_387E;
    /// Fixed tasks that clear a byte of the entities every frame
    /// (`task::FRAME_FLAG_*`): the Slug's and both players'.
    pub const SLUG_FRAME_TASK: u32 = 0x02_9582;
    pub const PLAYERS_FRAME_TASK_8D: u32 = 0x03_2406;
    pub const PLAYERS_FRAME_TASK_88: u32 = 0x03_240C;
    /// Frame loop: preparation (once) and wait of each frame (the routine left
    /// in the frame task).
    pub const FRAME_LOOP: u32 = 0x00_1F84;
    pub const FRAME_WAIT: u32 = 0x00_1FE2;
    /// Initialisation of the subsystems and start of the scheduler (`USER`
    /// requests for demo and title).
    pub const INIT_SUBSYSTEMS: u32 = 0x00_097A;
    /// `USER` requests 0 (start) and 1 (test mode).
    pub const USER_INIT: u32 = 0x00_080C;
    pub const USER_TEST: u32 = 0x00_0832;
    /// Back to the BIOS (clears the game's RAM).
    pub const RETURN_TO_BIOS: u32 = 0x00_085E;
    /// Reading of the frame's pads.
    pub const INPUT_READ_FRAME: u32 = 0x05_CC1A;
    /// Pause button; C = the game is paused.
    pub const PAUSE_POLL: u32 = 0x01_3C3C;
    /// Entity of a player if alive (d0 = player; C = yes).
    pub const PLAYER_ENTITY_IF_ALIVE: u32 = 0x05_E3A2;
    /// ROM table with the control tasks of each player.
    pub const PLAYER_TASKS: u32 = 0x05_E3F4;
    /// Entries of the Neo Geo header the BIOS jumps to.
    pub const HEADER_USER: u32 = 0x00_0122;
    pub const HEADER_PLAYER_START: u32 = 0x00_0128;
    pub const HEADER_DEMO_END: u32 = 0x00_012E;
    pub const HEADER_COIN_SOUND: u32 = 0x00_0134;
    /// `USER` request of the BIOS and jump table by type of request.
    pub const USER_REQUEST: u32 = 0x00_07CC;
    pub const USER_REQUEST_TABLE: u32 = 0x00_07FC;
    /// Vblank (level 1 interrupt on MVS, vector 2 in the table).
    pub const VBLANK_IRQ: u32 = 0x00_08F6;
    /// Timer interrupt.
    pub const TIMER_IRQ: u32 = 0x00_08D6;
    /// Startup script: start entries (full, game, title), the common sharing
    /// out, the dispatch and the advance.
    pub const SCRIPT_GAME: u32 = 0x00_0EF0;
    pub const SCRIPT_START_PRESSED: u32 = 0x00_0F76;
    pub const SCRIPT_TITLE: u32 = 0x00_0F1A;
    pub const SCRIPT_DISPATCH: u32 = 0x00_0FC6;
    pub const SCRIPT_NEXT: u32 = 0x00_0FE0;
}

/// The game's random number generator: a table of 32 values filled from a seed.
pub mod rng {
    pub const TABLE: u32 = 0x10_E230;
    pub const LEN: u32 = 32;
    pub const INDEX: u32 = 0x10_E270;
    pub const INDEX_MASK: u16 = 0x3E;
    pub const LAG: u16 = 0x15;
    pub const MUL: u16 = 0xB7C7;
    pub const ADD: u16 = 0x81F5;
    /// Counter that advances on each scene of the script and serves as the
    /// seed.
    pub const SEED_COUNTER: u32 = 0x10_007C;
}

/// Camera limits.
pub mod camera {
    pub const LIMIT_X: u32 = 0x10_E1E4;
    pub const LIMIT_Y: u32 = 0x10_E1E6;
    pub const DEFAULT_LIMITS: (u16, u16) = (0xA0, 0x178);
    /// Those left by the startup script.
    pub const BOOT_LIMITS: (u16, u16) = (0xF0, 0x1E8);
}

/// Startup script: task `TASK` goes through a ROM list of routines (one per
/// scene: logo, demo, title, game...). Each does its work over several frames
/// and, at the end, jumps to `routine::SCRIPT_NEXT`, which advances the cursor.
/// `END` followed by an address goes on in another list.
pub mod script {
    // --- end of the game and scenes between missions
    pub const ENDING_SEQ_TASK: u32 = 0x05_98FC;
    pub const ENDING_KEY_LATCH: u8 = 0xD;
    /// The ending sequence sets it to `0xFF` when it finishes.
    pub const ENDING_DONE: u32 = 0x20;
    /// Lists that follow the end: if not both players are playing, or (with
    /// both) by the BIOS region (0 / other).
    pub const ENDING_LIST_ONE: u32 = 0x00_0D62;
    pub const ENDING_LIST_REGION0: u32 = 0x00_0D76;
    pub const ENDING_LIST_OTHER: u32 = 0x00_0D8A;
    pub const BIOS_REGION: u32 = 0x10_FD83;
    /// Game record of the players (`+$16`/`+$17`: in game, `+$18`/`+$19`:
    /// continues).
    pub const GAME_RECORD: u32 = 0x10_E3A2;
    pub const RECORD_PLAYING: [u32; 2] = [0x16, 0x17];
    pub const RECORD_CONTINUES: [u32; 2] = [0x18, 0x19];
    /// Scenes between missions: fixed task that runs them, routine of each and
    /// value of the key.
    pub const CUTSCENE_TASK: u32 = 0x10_0260;
    pub const CUTSCENES: [(u32, u8); 3] = [(0x08_CE64, 0xB), (0x08_D0FA, 0xC), (0x08_D0A8, 0xC)];
    pub const SCENE_TIMERS: u8 = 2;
    // --- playable demo (attract scene after the Game Over)
    /// Set to 0 when the demo starts.
    pub const DEMO_FRAME: u32 = super::system::FRAME_COUNTER;
    /// Counts the demos: bit 0 picks the demo and the mission played.
    pub const DEMO_COUNT: u32 = super::system::TITLE_FLAG_C;
    /// State of the mode table of each demo.
    pub const DEMO_STATES: [usize; 2] = [1, 4];
    pub const DEMO_MISSION: u32 = 0x10_6ED0;
    pub const DEMO_TITLE_TASK: u32 = 0x09_1630;
    pub const DEMO_TIMEOUT_TASK: u32 = 0x00_1C88;
    /// The demo ends by itself after these frames.
    pub const DEMO_TIMEOUT: u16 = 0x4B0;
    pub const DEMO_TIMEOUT_TIMER: u32 = 0x22;
    /// Mode table: (state published in `KEY_LATCH[0]`, routine for the mission
    /// task or none, create the rank task first?).
    pub const MODES: [(u8, Option<u32>, bool); 11] = [
        (0, Some(0x09_67FE), false),
        (1, Some(0x09_6840), false),
        (2, Some(0x09_6882), false),
        (3, Some(0x09_68C4), false),
        (4, Some(0x09_6906), false),
        (5, Some(0x09_6948), false),
        (6, Some(0x09_6840), true),
        (7, Some(0x09_698A), false),
        (8, Some(0x09_6906), false),
        (9, Some(0x09_6906), false),
        (10, None, false),
    ];
    /// Task where the mission's routine is installed.
    pub const MISSION_TASK: u32 = 0x10_0260;
    pub const RANK_TASK: u32 = 0x00_1B4C;
    pub const CREDITS_TASK: u32 = 0x00_1C44;
    /// Fixed tasks of the mission: (block, routine).
    pub const MISSION_SLOTS: [(u32, u32); 2] = [(0x10_08A0, 0x05_EA96), (0x10_0800, 0x04_42E6)];
    // --- game of the message mode
    pub const PLAY_TIMER: u8 = 2;
    /// Start state of each player (BIOS): 1 enters, 2 continues.
    pub const PLAY_START_KEYS: u32 = super::memcard::START_KEYS_SRC;
    pub const PLAY_ENTERING: u8 = 1;
    pub const PLAY_CONTINUING: u8 = 2;
    /// List to go back to if nobody plays.
    pub const PLAY_NOBODY: u32 = 0x00_0E42;
    /// 0xFF = the scene is held for one frame.
    pub const HOLD: u32 = 0x10_6ED6;
    pub const ENDING_TASK: u32 = 0x03_DBC8;
    /// Index of the selector and where it is stored in the card data.
    pub const SELECTION: u32 = super::memcard::MESSAGE_INDEX;
    pub const SAVE: u32 = super::memcard::SAVE;
    pub const SAVE_SELECTION: u32 = 0x15;
    pub const SAVE_START_KEYS: u32 = 0x16;
    /// With debug bit 0 this task is created as well.
    pub const MISSION_DEBUG_TASK: u32 = 0x05_EFCA;
    pub const DEBUG: u32 = 0x10_0001;
    /// Game tasks created at the start; the last one gets
    /// `+MISSION_HUD_FIELD = MISSION_HUD_MODE`.
    pub const MISSION_TASKS: [u32; 3] = [0x28_DB6A, 0x02_9588, 0x04_69E2];
    pub const MISSION_HUD_FIELD: u32 = 0x98;
    pub const MISSION_HUD_MODE: u8 = 0xD;
    pub const MISSION_TIMER: u32 = 0x44;
    pub const MISSION_TIMER_START: u8 = 0x3C;
    pub const MISSION_FLAG_B1: u32 = 0x10_81B1;
    /// HUD mode of the mission (copied by task `MISSION_TASKS[2]`).
    pub const MISSION_HUD: u32 = 0x10_81B0;
    /// Flags set (0xFF) or cleared (0) by single-frame tasks: (flag, routine
    /// that sets it, routine that clears it).
    pub const FLAG_TASKS: [(u32, u32, u32); 2] = [(0x10_81AE, 0x28_DB5A, 0x28_DB6A), (0x10_6F4A, 0x02_9588, 0x02_9598)];
    pub const SLUG_FRAME_FLAG: u32 = 0x10_6F4B;
    /// Delay before starting the credits in the mission.
    pub const CREDITS_DELAY: u16 = 0xF;
    pub const CREDITS_TIMER: u32 = 0x34;
    pub const CREDITS_NEXT: u32 = 0x07_A970;
    pub const CREDITS_MAX_MISSION: u8 = 6;
    /// Start routine of each player's control task.
    pub const PLAYER_START: [u32; 2] = [0x02_575C, 0x02_5766];
    pub const END: u32 = 0xFFFF_FFFF;
    /// Lists by start mode.
    pub const DEMO: u32 = 0x00_0B92;
    pub const HARD_START: u32 = 0x00_0BBA;
    pub const TITLE: u32 = 0x00_0BCE;
    pub const GAME_AES: u32 = 0x00_0BDA;
    pub const GAME_MVS: u32 = 0x00_0BE6;
    pub const START_PRESSED: u32 = 0x00_0E6E;
    /// Task that runs the script.
    pub const TASK: u32 = 0x10_01C0;
    /// Bytes of the task cleared when the script starts.
    pub const TASK_CLEAR: [u32; 4] = [0x12, 0x13, 0x5B, 0x5A];
    /// Credit keys: those set to 0 in the demo and those set to `0xFF` in all
    /// the scenes.
    pub const KEY_RESET: [u32; 2] = [0x10_6ECC, 0x10_6ECD];
    pub const KEY_LATCH: [u32; 2] = [0x10_6ECE, 0x10_6ECF];
    /// Turns the pause text on / off (scenes without pause).
    pub const PAUSE_ENABLED: u32 = super::pause::ENABLED;
    /// Tasks stopped between scenes (with their children); the last two only
    /// lose their children in the "keep" variant. 0xFF while the current scene
    /// has not finished drawing (the scene waits for its task to set it to 0).
    pub const SCENE_BUSY: u32 = 0x10_6ED2;
    /// Nonzero: the scene asks to go back to the title.
    pub const BACK_TO_TITLE: u32 = 0x10_6ED5;
    /// Tasks created by each scene (initial routine).
    pub const LOGO_TASK: u32 = 0x09_1330;
    /// Tasks of the scenes of the sound test, the cut fade and the options
    /// menu.
    pub const SOUND_TEST_TASK: u32 = 0x07_A456;
    pub const CUT_FADE_TASK: u32 = 0x08_C956;
    pub const OPTIONS_TASK: u32 = 0x09_9BA6;
    pub const CONTINUE_TASK: u32 = 0x09_13AC;
    pub const CONTINUE_OPTIONS_TASK: u32 = 0x09_9B06;
    pub const HISCORE_TASK: u32 = 0x09_77D6;
    pub const GAME_OVER_TASK: u32 = 0x08_F91A;
    pub const HISCORE_TABLE_TASK: u32 = 0x09_77EA;
    /// Buttons A-D in the just-pressed byte of a pad.
    pub const PAD_PRESSED: u32 = 3;
    pub const BUTTONS: u8 = 0xF0;
    /// Music of the continue screen.
    pub const CONTINUE_MUSIC: u16 = 0x10E0;
    /// Mission start: key 1 blocked with this value, BIOS setting that turns on
    /// the play manual (`PLAY MANUAL` of the soft DIPs), fixed task where the
    /// manual is created with its routine, and counter that goes with it.
    pub const MISSION_KEY_LATCH: u8 = 9;
    pub const PLAY_MANUAL: u32 = 0x10_FD8E;
    pub const MANUAL_TASK: u32 = 0x10_0300;
    pub const MANUAL_HANDLER: u32 = 0x08_C008;
    pub const RANK_TIMER: u32 = 0x10_6E92;
    pub const SCENE_TASKS: [u32; 8] =
        [0x10_0260, 0x10_0800, 0x10_08A0, 0x10_0440, 0x10_04E0, 0x10_0580, 0x10_0300, 0x10_03A0];
}

/// Mission task (`system::mission`).
pub mod mission {
    /// Current mission (scene) within the task.
    pub const INDEX: u32 = 0x21;
    /// Offset of the next spawn in its table.
    pub const CURSOR: u32 = 0x70;
    pub const SCRIPTED_PAD: u32 = 0x10_E39E;
    /// Mission 7 has no spawns (nor does it set the cursor to 0).
    pub const NO_SPAWNS: u8 = 7;
    /// Loop of each mission (by index; 6 does not exist).
    pub const RUN: [u32; 8] =
        [0x09_6820, 0x09_6862, 0x09_68A4, 0x09_68E6, 0x09_6928, 0x09_696A, 0, 0x09_69A6];
    pub const ENTRIES: [(u32, u8); 7] = [
        (0x09_67FE, 0), (0x09_6840, 1), (0x09_6882, 2), (0x09_68C4, 3), (0x09_6906, 4), (0x09_6948, 5), (0x09_698A, 7),
    ];
    pub const EDGE_ENABLE: u32 = super::scroll::EDGE_ENABLE;
    pub const CAMERA_X: u32 = 0x10_6F50;
    pub const CAMERA_B: u32 = 0x10_6F5C;
    pub const DEBUG: u32 = 0x10_0001;
    pub const DEBUG_HUD: u8 = 1 << 0;
    pub const DEBUG_PICK_A: u8 = 1 << 2;
    pub const DEBUG_PICK_B: u8 = 1 << 7;
    /// Debug HUD: (fix layer position, variable) in hexadecimal (the camera's,
    /// their high word; those of `DEBUG_HUD_DEC`, in decimal).
    pub const DEBUG_HUD_WORDS: [(u16, u32); 2] = [(0x7146, 0x10_6E88), (0x72E3, 0x10_6F5C)];
    pub const DEBUG_HUD_CAMERA: [(u16, u32); 2] = [(0x7383, 0x10_6F50), (0x7423, 0x10_6F54)];
    pub const DEBUG_HUD_DEC: [(u16, u32); 2] = [(0x7384, 0x10_6F50), (0x7424, 0x10_6F54)];
    pub const DEBUG_HUD_BYTE: (u16, u32) = (0x7385, 0x10_E39C);
    /// Debug shortcuts: with pad 2 (`DEBUG_PAD`) at down + A (bit 4 and
    /// direction nibble `DEBUG_PAD_DIR`), sweeps the screen.
    pub const DEBUG_PAD: u32 = 0x10_E208;
    pub const DEBUG_PAD_BUTTON: u8 = 0x10;
    pub const DEBUG_PAD_DIR: u8 = 0x8;
    pub const DEBUG_PICKS: [(u8, u32); 2] = [(1 << 2, 0x08_6586), (1 << 7, 0x08_6582)];
    /// Spawn tables by mission (pointers) and last valid one.
    pub const SPAWN_TABLES: u32 = 0x09_6B9C;
    pub const LAST_TABLE: u8 = 7;
    /// Entries of 20 bytes: type, X (+2), routine (+6); `END` = end.
    pub const ENTRY_LEN: u16 = 0x14;
    pub const ENTRY_X: u32 = 2;
    pub const ENTRY_ROUTINE: u32 = 6;
    pub const END: u16 = 0xFFFF;
    /// Created when within this distance of the left edge.
    pub const SPAWN_AHEAD: u16 = 0x140;
    pub const KIND_FIXED: u8 = 2;
    pub const SPAWN_PARENT: u32 = 0x10_08A0;
    pub const ENEMY_PARENT: u32 = 0x10_0800;
    pub const FIXED_FLAG: u8 = 1 << 1;
    /// The created task stores its entry here.
    pub const ENTRY_PTR: u32 = 0x3C;
}

/// Collision with the map (`system::collision`).
pub mod collision {
    /// Tile types: 64 records of 32 bytes {solid mask.l, slope.l, ..., flags
    /// (+$0C), next type (+$0D)} and the second mask at `+$10`. Type `$11` is
    /// that of the moving platforms.
    pub const TILE_TYPES: u32 = 0x27_8988;
    pub const TILE_TYPE_LEN: u32 = 0x20;
    pub const SECOND_MASK: u32 = 0x10;
    pub const T_FLAGS: u32 = 0x0C;
    pub const T_NEXT: u32 = 0x0D;
    pub const PLATFORM_TILE: u32 = 0x27_8BA8;
    pub const KIND_MASK: u8 = 0x3F;
    /// Below this Y the map is not looked at.
    pub const MAP_BOTTOM: i16 = 0x1FF;
    /// Entity: tile types it ignores (`+$6B`), `+$5B` bit 2 = passes through
    /// cells with both high bits, `+$5A` bit 6 = on ground.
    pub const IGNORE: u32 = 0x6B;
    pub const GROUND: u32 = 0x5B;
    pub const GROUND_PASS: u8 = 1 << 2;
    pub const PASS_BITS: u8 = 0xC0;
    pub const STATE: u32 = 0x5A;
    pub const ON_FLOOR: u8 = 1 << 6;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    /// Platform under the probed entity (`$F` = none).
    pub const PLATFORM_UNDER: u32 = 0x10_6F44;
    /// Fall: base of `a5`, working position (X/Y and fractions), entity fields
    /// and movement with collision.
    pub const SCRATCH_BASE: u32 = 0x10_8080;
    pub const WORK_POS: [u32; 2] = [0x10_6F38, 0x10_6F3A];
    pub const WORK_SUB: [u32; 2] = [0x10_6F3C, 0x10_6F3D];
    pub const SUB_X: u32 = 0x26;
    pub const SUB_Y: u32 = 0x27;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_Y: u32 = 0x2E;
    pub const GRAVITY: u32 = 0x34;
    pub const NO_GRAVITY: u16 = 0xFFFF;
    pub const MAX_FALL: u16 = 0x400;
    pub const FALL_ACC: u16 = 0xFFC0;
}

/// Movement with collision (`system::motion`).
pub mod motion {
    /// X speed and acceleration, speed limit, alternative gravity.
    pub const VEL_X: u32 = 0x28;
    pub const ACC_X: u32 = 0x2C;
    pub const MAX_SPEED: u16 = 0x800;
    pub const GRAVITY2: u32 = 0x64;
    /// `+$69`: walls (bit 0 = to the right, bit 1 = to the left).
    pub const WALLS: u32 = 0x69;
    pub const WALL_RIGHT: u8 = 1 << 0;
    pub const WALL_LEFT: u8 = 1 << 1;
    /// Work area: pixels moved this frame, new fractions and advance locks (one
    /// frame).
    pub const STEP: [u32; 2] = [0x10_6F2C, 0x10_6F2E];
    pub const NEW_SUB: [u32; 2] = [0x10_6F30, 0x10_6F31];
    pub const LATCH: [u32; 2] = [0x10_6F3E, 0x10_6F40];
    /// Base Y (`+$82`) the vehicles move with, and its mask.
    pub const BASE_Y: u32 = 0x82;
    pub const BASE_Y_MASK: u16 = 0x3FF;
    /// Scenes: without screen edges, and the one with the pit (players do not
    /// go below `PIT_Y`).
    pub const SCENE: u32 = 0x10_6ECE;
    pub const OPEN_SCENE: u8 = 9;
    /// Scene with a dead block at `$026836` (only the timing changes).
    pub const LOCKED_SCENE: u8 = 1;
    pub const PIT_SCENE: u8 = 3;
    pub const PIT_Y: i16 = 0x1F0;
    /// Screen edges for the players; `FLAGS2` bit 7 = inside.
    pub const LEFT_EDGE: i16 = 0x1E;
    pub const RIGHT_EDGE: i16 = 0x117;
    pub const INSIDE: u8 = 1 << 7;
    /// The Slug respects the edges except with bit 5 of `+$8D`.
    pub const SLUG: u32 = 0x10_0580;
    pub const SLUG_FLAGS: u32 = 0x8D;
    pub const SLUG_FREE: u8 = 1 << 5;
    /// Tile types that stop the X advance (they set bit 5 of `+$5A`), ceiling
    /// (cuts the rise) and type of the moving platforms.
    pub const WALL_KINDS: [u8; 8] = [0x01, 0x10, 0x26, 0x27, 0x0C, 0x0D, 0x0E, 0x0F];
    pub const HIT_WALL: u8 = 1 << 5;
    pub const CEILING_KIND: u8 = 0x28;
    pub const PLATFORM_KIND: u8 = 0x11;
    /// Tile type: slope table (`+4`) = {gravity.w, heights.w[8] (+2), Y
    /// fraction.b[8] (+$12), alternative gravity.w (+$1A)}.
    pub const T_SLOPE: u32 = 4;
    pub const T_SUB_Y: u32 = 0x12;
    pub const T_GRAVITY2: u32 = 0x1A;
    /// Tile type: `+9` ≠ 0 = cannot be stood on while rising (engine E).
    pub const T_NO_CLIMB: u32 = 9;
    /// 45° slopes with vertical speed ×4.
    pub const STEEP_UP: u16 = 0x1000;
    pub const STEEP_DOWN: u16 = 0xF000;
    pub const ID: u32 = 0x6C;
    /// Advance with slope (`Entity_MoveXY_Probe_026992`): current gravity
    /// (slope), scroll push in scene `PUSH_SCENE` and scaling of dy on gentle
    /// slopes (`$AA/256`).
    pub const GRAVITY: u32 = 0x34;
    pub const NO_SLOPE: u16 = 0xFFFF;
    pub const SLOPE_STEEP: u16 = 0x1000;
    pub const SLOPE_GENTLE: u16 = 0x400;
    pub const SLOPE_FLAT: u16 = 0x80;
    pub const GENTLE_UP: u16 = 0x400;
    pub const GENTLE_DOWN: u16 = 0xFC00;
    pub const GENTLE_SCALE: i32 = 0xAA;
    pub const PUSH_SCENE: u8 = 1;
    pub const PUSH_ACTIVE: u32 = 0x10_6F5E;
    /// `+$5B` bit 3: no vertical advance on flat ground.
    pub const FLAGS_5B: u32 = 0x5B;
    pub const NO_VERTICAL: u8 = 1 << 3;
    /// Players do not go below `PIT_Y` in the pit scene.
    pub const PIT_FLOOR: i16 = 0x1F0;
}

/// Collision engine on slopes (`system::slope`).
pub mod slope {
    /// Offsets of the ground probe point (6 pairs x, y) by where the entity is
    /// moving: right, left, still.
    pub const PROBE_RIGHT: u32 = 0x02_6DC2;
    pub const PROBE_LEFT: u32 = 0x02_6DDA;
    pub const PROBE_NONE: u32 = 0x02_6DF2;
    /// Tile types where the ground is 8 / 16 pixels lower, and ramps (also 8
    /// lower if the entity can climb them).
    pub const DEEP_KINDS: [u8; 9] = [0x0C, 0x0D, 0x0E, 0x0F, 0x1C, 0x1D, 0x1E, 0x1F, 0x34];
    pub const DEEPER_KINDS: [u8; 8] = [0x2C, 0x2D, 0x2E, 0x2F, 0x3C, 0x3D, 0x3E, 0x3F];
    pub const RAMP_KINDS: [u8; 4] = [0x20, 0x21, 0x30, 0x31];
    /// Ramps that go up to the right (A) and to the left (B).
    pub const RAMP_A: [u8; 2] = [0x20, 0x30];
    pub const RAMP_B: [u8; 2] = [0x21, 0x31];
    /// Steps climbed going right / left.
    pub const STEP_UP_RIGHT: [u8; 2] = [0x23, 0x33];
    pub const STEP_UP_LEFT: [u8; 2] = [0x22, 0x32];
    /// Walls that stop the vehicles.
    pub const WALL_KINDS: [u8; 2] = [0x10, 0x27];
    /// Slope table of flat ground (that of the ramps that are not climbed).
    pub const FLAT_SLOPE: u32 = 0x27_8704;
    /// Tile type: cell type (`+$0A`, 1 = with a second mask for flat ground),
    /// slope table (`+$04`), platform mask (`+8` within the mask), second mask
    /// (`+$10`).
    pub const T_KIND_FLAGS: u32 = 0x0A;
    pub const T_SLOPE: u32 = 4;
    pub const PLATFORM_MASK: u32 = 8;
    pub const SECOND_MASK: u32 = 0x10;
    /// Type of the moving platforms.
    pub const PLATFORM_TILE: u32 = 0x27_8BA8;
    pub const PLATFORM_KIND: u8 = 0x11;
    /// Slope table: gravity (`+0`), heights by column (`+2`), Y fraction by
    /// column (`+$12`), alternative gravity (`+$1A`).
    pub const S_HEIGHTS: u32 = 2;
    pub const S_SUB_Y: u32 = 0x12;
    pub const S_GRAVITY2: u32 = 0x1A;
    /// Entity.
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const SUB: u32 = 0x26;
    pub const VEL_X: u32 = 0x28;
    pub const GRAVITY: u32 = 0x34;
    pub const GRAVITY2: u32 = 0x64;
    pub const NO_SLOPE: u16 = 0xFFFF;
    pub const FACING: u32 = 0x6A;
    /// `+$13`: can climb ramps (bit 4) / steps (bit 5); `+$5B`: does so even
    /// when going backwards.
    pub const FLAGS_13: u32 = 0x13;
    pub const RAMP_OK: u8 = 1 << 4;
    pub const STEP_OK: u8 = 1 << 5;
    pub const FLAGS_5B: u32 = 0x5B;
    pub const RAMP_FORCE: u8 = 1 << 4;
    pub const STEP_FORCE: u8 = 1 << 5;
    /// `+$5A`: climbing a ramp (bit 3), against a wall (bit 5).
    pub const STATE: u32 = 0x5A;
    pub const ON_RAMP: u8 = 1 << 3;
    pub const HIT_WALL: u8 = 1 << 5;
    /// Work area of the collision.
    pub const WORK_POS: [u32; 2] = [0x10_6F38, 0x10_6F3A];
    pub const WORK_SUB: [u32; 2] = [0x10_6F3C, 0x10_6F3D];
    pub const STEP: [u32; 2] = [0x10_6F2C, 0x10_6F2E];
    pub const NEW_SUB: [u32; 2] = [0x10_6F30, 0x10_6F31];
}

/// Wheels of the Slug (`system::wheels`): links of the chassis chain.
pub mod wheels {
    /// Type (`+$98`; 0 = the wheel passes through cells with both high bits,
    /// `+$5B` bit 2), ignored tile types, task flags.
    pub const KIND: u32 = 0x98;
    pub const FLAGS_5B: u32 = 0x5B;
    pub const PASS_TOP: u8 = 1 << 2;
    pub const IGNORE: u32 = 0x6B;
    pub const IGNORE_INIT: u8 = 1 << 1;
    pub const FLAGS_INIT: u8 = 1 << 6;
    /// Sprite attributes: initial ones, bits kept, and layer.
    pub const ATTR: u32 = 0x38;
    pub const ATTR_INIT: u16 = 0xF000;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const ATTR_DEPTH: u16 = 0x10;
    /// With debug mode (`DEBUG` bit 4) the sprite is seen on top.
    pub const DEBUG: u32 = 0x10_0001;
    pub const DEBUG_WHEELS: u8 = 1 << 4;
    pub const DEBUG_ATTR: u16 = 0xF000;
    /// Where the pushes, X and Y are written on the fix layer (debug).
    pub const DEBUG_AT: [u16; 8] = [0x7412, 0x7413, 0x7415, 0x7416, 0x7417, 0x7419, 0x741A, 0x741B];
    /// Animation script and sprites.
    pub const SCRIPT: u32 = 0x29_DC90;
    pub const GFX: [u16; 4] = [7, 9, 8, 6];
    /// Table of each wheel (front, rear, middle): distance to the Slug's centre
    /// in `+2`.
    pub const TABLES: [u32; 3] = [0x27_9668, 0x27_966E, 0x27_9674];
    pub const TABLE_DX: u32 = 2;
    /// If 0, the vertical push only moves the ground's Y, not the wheel.
    pub const PUSH_GROUND_ONLY: u32 = 0x27_9666;
    /// Loop routines (front/rear and middle).
    pub const RUN: u32 = 0x03_01F6;
    pub const MIDDLE_RUN: u32 = 0x03_0156;
    /// Fields of the wheel.
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const FIELD_14: u32 = 0x14;
    pub const FIELD_16: u32 = 0x16;
    pub const FIELD_18: u32 = 0x18;
    pub const FIELD_1A: u32 = 0x1A;
    pub const FLAGS_13: u32 = 0x13;
    pub const STATE: u32 = 0x5A;
    pub const SURFACE_CHANGED: u8 = 1 << 4;
    pub const RISING: u32 = 0x5C;
    pub const RISING_ON: u8 = 0xFF;
    pub const FACING: u32 = 0x6A;
    pub const FACINGS: [u8; 2] = [0x7F, 0xFF];
    /// Distance to the Slug's centre and direction of travel with which it
    /// takes the Slug's climbing permissions (`ANY_SIDE` = never).
    pub const OFFSET: u32 = 0x7C;
    pub const CLIMB_SIDE: u32 = 0x7E;
    pub const CLIMB_SIDES: [u16; 2] = [0, 0x8000];
    pub const ANY_SIDE: u16 = 0xFFFF;
    /// `+$13`/`+$5B` bits 4–5: can climb ramps and steps.
    pub const CLIMB_BITS: u8 = 0x30;
    /// Position on the previous frame.
    pub const PREV_X: u32 = 0x80;
    pub const PREV_Y: u32 = 0x82;
    /// Whether on ground, Y of the ground, pending vertical push.
    pub const ON_GROUND: u32 = 0x84;
    pub const GROUND_Y: u32 = 0x9A;
    pub const PUSH: u32 = 0x8E;
    /// The middle one: Y of the front and rear ones.
    pub const FRONT_Y: u32 = 0x8A;
    pub const REAR_Y: u32 = 0x8C;
    /// Links of the chain (front, rear, middle).
    pub const LINKS: [u32; 3] = [0x70, 0x74, 0x78];
    /// The Slug's: slope (`NO_SLOPE` = in the air), base Y, stopped dead
    /// (`+$13` bit 3), resting on the wheels (`+$5B` bit 3).
    pub const GRAVITY: u32 = 0x34;
    pub const NO_SLOPE: u16 = 0xFFFF;
    pub const STEEP_UP: u16 = 0x1000;
    pub const STEEP_DOWN: u16 = 0xF000;
    pub const OWNER_BASE_Y: u32 = 0x82;
    pub const OWNER_FLAGS_13: u32 = 0x13;
    pub const OWNER_STOPPED: u8 = 1 << 3;
    pub const OWNER_ON_WHEELS: u8 = 1 << 3;
    /// Physics in the air: tile type, gap above the wheel, speed below which it
    /// checks whether already on ground, maximum separations from the base Y,
    /// gravity and height difference between wheels.
    pub const KIND_MASK: u8 = 0x3F;
    pub const HEAD_ROOM: u16 = 4;
    pub const SLOW_FALL: u16 = 8;
    pub const AIR_GAP: i16 = 0x18;
    pub const MAX_GAP: i16 = 0x12;
    pub const GRAVITY_STEP: u16 = 0xC0;
    pub const LEVEL_GAP: u16 = 0x1C;
}

/// Ground effect under the feet (`system::ground_fx`).
pub mod ground_fx {
    /// Scenes where it exists; in `ALT_GFX_SCENE` it uses other sprites.
    pub const SCENE: u32 = 0x10_6ECE;
    pub const SCENES: [u8; 2] = [0, 9];
    pub const GFX: u16 = 0x10;
    pub const ALT_GFX: u16 = 0x138;
    pub const ALT_GFX_SCENE: u8 = 5;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_INIT: u16 = 0xE000;
    /// Script tables of each variant (A…E): loose impact, of the loose copy, of
    /// landing and of walking (in the `TABLE_FIELDS` fields, in that order).
    pub const TABLE_FIELDS: [u32; 4] = [0x74, 0x78, 0x7C, 0x80];
    pub const VARIANTS: [[u32; 4]; 5] = [
        [0x2D_CB84, 0x2D_CA62, 0x2D_CA82, 0x2D_CA1A],
        [0x2D_CA8A, 0x2D_CA4A, 0x2D_CA6A, 0x2D_C98A],
        [0x2D_CABC, 0x2D_CA52, 0x2D_CA72, 0x2D_C9BA],
        [0x2D_CAEE, 0x2D_CA5A, 0x2D_CA7A, 0x2D_C9EA],
        [0x2D_CB84, 0x2D_CA62, 0x2D_CA82, 0x2D_CA1A],
    ];
    pub const DETACH_SCRIPTS: u32 = 0x78;
    pub const LAND_SCRIPTS: u32 = 0x7C;
    pub const WALK_SCRIPTS: u32 = 0x80;
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    /// Frame script of each walking animation (copied to `FRAMES`).
    pub const WALK_FRAMES: u32 = 0x2D_C946;
    pub const FRAMES: u32 = 0x5C;
    /// Routines of the task. Return address of the scene check in each setup.
    pub const START_RETURN: [u32; 5] = [0x07_768A, 0x07_76B8, 0x07_76E6, 0x07_7714, 0x07_7742];
    pub const TRACK: u32 = 0x07_78A2;
    pub const WAIT: u32 = 0x07_78FC;
    pub const LAND: u32 = 0x07_7912;
    pub const LAND_RUN: u32 = 0x07_7958;
    pub const WALK: u32 = 0x07_776C;
    pub const WALK_RUN: u32 = 0x07_7778;
    pub const DETACHED: u32 = 0x07_7A16;
    pub const DETACHED_RUN: u32 = 0x07_7A60;
    pub const FINISH: u32 = 0x07_7A8E;
    /// Shot impacts (A…D): their script table (in `DETACH_SCRIPTS`) and the
    /// task's routines. With `SHOT_SCRIPTS[0]` the impact is scattered at
    /// random in X (from `SHOT_JITTER_MIN` to +7).
    pub const SHOT_SCRIPTS: [u32; 4] = [0x2D_CA6A, 0x2D_CA72, 0x2D_CA7A, 0x2D_CA82];
    pub const SHOT_RUN: u32 = 0x07_7AD6;
    pub const SHOT_START_RETURN: [u32; 4] = [0x07_7A9A, 0x07_7AAA, 0x07_7ABA, 0x07_7ACA];
    pub const SHOT_FIRE: u32 = 0x07_7B68;
    pub const SHOT_JITTER_MIN: i16 = -8;
    pub const SHOT_JITTER_MASK: u16 = 0xF;
    /// Routine of the owner while being removed.
    pub const OWNER_FINISHING: u32 = 0x52A;
    /// Campos.
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const GRAVITY: u32 = 0x34;
    pub const WALK_IDX: u32 = 0x70;
    pub const NO_IDX: u16 = 0xFFFF;
    pub const MATERIAL: u32 = 0x72;
    pub const IN_AIR: u32 = 0x73;
    pub const PREV_X: u32 = 0x84;
    pub const PREV_Y: u32 = 0x86;
    pub const CELL: u32 = 0x88;
    pub const FLIP: u8 = 1 << 6;
    /// Material of the cell (high bits of the map): no effect (`PLAIN`,
    /// `PLAIN_C0`), water (`MATERIAL_40`) and `$80` with deep cells.
    pub const MATERIAL_BITS: u8 = 0xC0;
    pub const PLAIN: u8 = 0x00;
    pub const PLAIN_C0: u8 = 0xC0;
    pub const MATERIAL_40: u8 = 0x40;
    pub const MATERIAL_80: u8 = 0x80;
    pub const DEEP_A: u8 = 0x82;
    pub const DEEP_B: u8 = 0x8C;
    /// Indices of the walking animation: right, left, deep cell; +1 in the map
    /// stretch `SHALLOW_FROM..SHALLOW_TO`.
    pub const IDX_RIGHT: u16 = 4;
    pub const IDX_LEFT: u16 = 8;
    pub const IDX_DEEP: u16 = 2;
    pub const CAMERA_X: u32 = 0x10_6F50;
    pub const SHALLOW_FROM: u16 = 0xD20;
    pub const SHALLOW_TO: u16 = 0xE58;
    /// Water level (world Y), lower in `LOW_WATER_SCENES`.
    pub const WATER: u16 = 0x167;
    pub const LOW_WATER: u16 = 0x1EF;
    pub const LOW_WATER_SCENES: [u8; 2] = [6, 9];
    /// Tile type: `+9` ≠ 0 = cannot be stood on.
    pub const T_NO_STAND: u32 = 9;
}

/// Player character (`system::player`).
pub mod player {
    /// Setup at the start of the mission: position, sprites (body and two for
    /// accessories), entity type, the arm and the waiting state.
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const SPAWN_X: u16 = 0x60;
    pub const SPAWN_Y: u16 = 0x171;
    pub const SPAWN_GFX: [u16; 3] = [0x176, 0x190, 0x191];
    pub const KIND: u32 = 0x1C;
    pub const KIND_PLAYER: u16 = 0x1B;
    pub const ARM_TASK: u32 = 0x03_94A8;
    pub const IDLE: u32 = 0x03_6D64;
    /// Setup on reappearing in the mission (P1, P2): default position, sprites,
    /// type, paused?, attribute bits, arm and the routine that follows by the
    /// HUD's entry type (0, 1, 2).
    pub const RESPAWN_X: [u16; 2] = [0x78, 0x50];
    pub const RESPAWN_Y: [u16; 2] = [0x1D8, 0x1E0];
    pub const RESPAWN_GFX: [[u16; 3]; 2] = [[0x176, 0x190, 0x191], [0x177, 0x190, 0x192]];
    pub const RESPAWN_KIND: [u16; 2] = [0x1B, 0x1C];
    pub const RESPAWN_PAUSED: [bool; 2] = [false, true];
    pub const RESPAWN_ATTR: [u16; 2] = [0x2, 0x0];
    pub const RESPAWN_ARM: [u32; 2] = [0x03_94A8, 0x03_94E6];
    pub const RESPAWN_ATTR_KEEP: u16 = 0xFFE3;
    pub const RESPAWN_ATTR_SET: u16 = 0x9FF0;
    pub const RESPAWN_WAIT: [u32; 2] = [0x59, 0x45];
    pub const RESPAWN_WAIT_FRAMES: u8 = 0x7F;
    pub const RESPAWN_NEXT: [u32; 3] = [0x03_3956, 0x03_6C8C, 0x03_37A8];
    /// Entity of player 1 (the others are placed on the left).
    pub const P1_ENTITY: u32 = 0x10_0440;
    /// Ground effect under the feet (variant C).
    pub const GROUND_FX_TASK: u32 = 0x07_76E2;
    /// `+$12` bit 4: paused.
    pub const PAUSED: u8 = 1 << 4;
    /// Sprite attributes: initial ones, "appearing" and the priority cleared
    /// every frame.
    pub const ATTR: u32 = 0x38;
    pub const ATTR_INIT: u16 = 0x8010;
    pub const ATTR_SPAWNING: u16 = 0x2;
    pub const ATTR_CLEAR_PRIO: u16 = 0xFFFC;
    /// Speeds, accelerations and fractions.
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const SUB_X: u32 = 0x26;
    pub const SUB_Y: u32 = 0x27;
    /// Sprite attribute (this frame's and the usual one) and the table of
    /// fields it comes from while blinking.
    pub const SPRITE_ATTR: u32 = 0x14;
    pub const SPRITE_ATTR_BASE: u32 = 0x16;
    pub const BLINK_FIELDS: u32 = 0x03_29EE;
    pub const INVULN_TIMER: u32 = 0x87;
    /// Flags: passes through cells of the high bits (`+$5B` bit 2), probes
    /// normal ground (`+$6B` bit 6), stopped dead and up/down held (`+$13` bits
    /// 3, 4 and 5).
    pub const FLAGS_5B: u32 = 0x5B;
    pub const PASS_TOP: u8 = 1 << 2;
    pub const IGNORE: u32 = 0x6B;
    pub const PLAIN_FLOOR: u8 = 1 << 6;
    pub const FLAGS_13: u32 = 0x13;
    pub const STOPPED: u8 = 1 << 3;
    pub const UP_HELD: u8 = 1 << 4;
    pub const DOWN_HELD: u8 = 1 << 5;
    /// Routine that receives the hits.
    pub const HIT_HANDLER: u32 = 0x60;
    pub const HIT_ROUTINE: u32 = 0x03_2500;
    pub const LEVELS: [u32; 2] = [0x32, 0x33];
    /// Initial bombs and ammo, state.
    pub const BOMBS: u32 = 0x80;
    pub const START_BOMBS: u8 = 0x0A;
    pub const AMMO: u32 = 0x82;
    pub const BYTE_85: u32 = 0x85;
    pub const STATUS_FLAGS: u32 = 0x8C;
    pub const BYTE_21: u32 = 0x21;
    pub const CLEAR_WORDS: [u32; 2] = [0x72, 0x36];
    pub const CLEAR_BYTES: [u32; 4] = [0x91, 0x21, 0x71, 0x70];
    pub const FIELD_7C: u32 = 0x7C;
    pub const FIELD_7E: u32 = 0x7E;
    /// Direction (forward, up, down) and its history.
    pub const AIM_DIR: u32 = 0x78;
    pub const AIM_HISTORY: u32 = 0x79;
    pub const AIM_FORWARD: u8 = 1;
    pub const AIM_UP: u8 = 4;
    pub const AIM_DOWN: u8 = 8;
    pub const FACING_FLAGS: u32 = 0x3A;
    pub const FACING_LEFT: u8 = 1 << 0;
    /// Each player's control tasks, driver and pad (`NO_CONTROLLER` = none).
    pub const CONTROL_TASKS: [u32; 2] = [0x10_0300, 0x10_03A0];
    pub const PILOT: u32 = 0x68;
    pub const CONTROLLER: u32 = 0x6D;
    pub const NO_CONTROLLER: u8 = 0xFF;
}

/// Player on the ground (`system::player_ground`): landing, waiting with the
/// pistol and the common end that picks the next state.
pub mod player_ground {
    /// On landing after getting off the Slug: invulnerable for a few frames
    /// (when hit, only with the scene loaded).
    pub const LAND_INVULN_FRAMES: u8 = 0x1E;
    pub const LAND_SCENE_LOADED: u32 = 0x10_6ED3;
    pub const LAND_TIMER_45: u32 = 0x45;
    pub const LAND_TIMER_59: u32 = 0x59;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const SUB_X: u32 = 0x26;
    pub const BYTE_21: u32 = 0x21;
    pub const FACING: u32 = 0x3A;
    pub const FACING_LEFT: u8 = 1 << 0;
    pub const HITBOX_CB: u32 = 0x48;
    pub const HITBOX_STAND: u32 = 0x03_26E0;
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    pub const FLAGS_5B: u32 = 0x5B;
    pub const GROUNDED: u8 = 1 << 7;
    pub const HIT_HANDLER: u32 = 0x60;
    pub const HIT_ROUTINE: u32 = 0x03_2500;
    pub const STATE: u32 = 0x70;
    pub const STATE_LANDED: u8 = 1;
    pub const STATE_IDLE: u8 = 0x21;
    /// States of the body in which the wait keeps the animation.
    pub const KEEP_ANIM: core::ops::Range<u8> = 0x13..0x24;
    pub const WEAPON: u32 = 0x71;
    pub const WEAPON_PISTOL: u8 = 0;
    /// The shotgun: the only one reloaded after each shot (`RELOADED`).
    pub const WEAPON_SHOTGUN: u8 = 1;
    pub const MODE: u32 = 0x72;
    pub const MODE_FORWARD: u16 = 2;
    /// With this `MODE` the standing reload uses the other script and does not
    /// go to the wait without ammo.
    pub const MODE_RELOAD_ALT: u16 = 1;
    pub const POSE: u32 = 0x74;
    pub const OFFSET_X: u32 = 0x7C;
    pub const OFFSET_Y: u32 = 0x7E;
    pub const AIM: u32 = 0x78;
    pub const AIM_HISTORY: u32 = 0x79;
    pub const AIM_FORWARD: u8 = 1;
    pub const AMMO: u32 = 0x82;
    pub const PISTOL_AMMO: u16 = 0x0A;
    pub const CROUCH_AMMO: u16 = 4;
    pub const RELOADED: u32 = 0x85;
    pub const FLAGS_88: u32 = 0x88;
    pub const WANTS_CROUCH: u8 = 1 << 0;
    /// `+$8C`: mounted (0), arm firing (1), busy (2), bit 3 and new weapon (4,
    /// `entity::STATUS_WEAPON_CHANGED`).
    pub const STATUS: u32 = 0x8C;
    pub const RIDING: u8 = 1 << 0;
    pub const ARM_FIRING: u8 = 1 << 1;
    pub const ARM_BUSY: u8 = 1 << 2;
    pub const STATUS_BIT3: u8 = 1 << 3;
    pub const NEW_WEAPON: u8 = 1 << 4;
    /// Scripts: landing and waiting.
    pub const LAND_SCRIPT: u32 = 0x27_9A96;
    pub const IDLE_SCRIPT: u32 = 0x27_9828;
    /// Dropped weapon (child task).
    pub const DROPPED_WEAPON: u32 = 0x03_8BE4;
    /// Estados (rutinas).
    pub const LAND_LOOP: u32 = 0x03_3FAE;
    pub const IDLE: u32 = 0x03_3D64;
    pub const IDLE_LOOP: u32 = 0x03_3E2E;
    pub const IDLE_TAIL: u32 = 0x03_41A4;
    pub const STAND: u32 = 0x03_4704;
    pub const WALK_RIGHT: u32 = 0x03_4B38;
    pub const WALK_LEFT: u32 = 0x03_4D32;
    pub const TURN_TO_LEFT: u32 = 0x03_5BF8;
    pub const TURN_TO_RIGHT: u32 = 0x03_5ABA;
    pub const CROUCH_ENTER: u32 = 0x03_7C74;
    pub const CROUCH_IDLE: u32 = 0x03_827A;
    pub const CROUCH: u32 = 0x03_3A5E;
    pub const CROUCH_B: u32 = 0x03_3AFC;
    pub const RELOAD: u32 = 0x03_3B9A;
    pub const REENTER: u32 = 0x03_45B8;
    pub const MELEE: u32 = 0x03_5D34;
    pub const THROW: u32 = 0x03_60BC;
    pub const SHOOT_DOWN: u32 = 0x03_873C;
    pub const SHOOT_UP: u32 = 0x03_437E;
    pub const SHOOT: u32 = 0x03_42C4;
    pub const KNOCK_HOLD: u32 = 0x03_7018;
    pub const JUMP_START: u32 = 0x03_6914;
    /// Standing: loop, hit without ground and scripts (forward and aiming up;
    /// the original has two more for a branch never taken, `$02ABCC` always
    /// returns C = 0).
    pub const STAND_LOOP: u32 = 0x03_4806;
    /// Stopping after walking: loop and the pose with which it changes to
    /// standing.
    pub const STAND_FROM_WALK_LOOP: u32 = 0x03_463E;
    pub const STAND_FROM_WALK_POSE: u32 = 0x03_9E54;
    pub const KNOCKBACK: u32 = 0x03_6D64;
    pub const STAND_SCRIPT: u32 = 0x27_96A4;
    pub const STAND_UP_SCRIPT: u32 = 0x27_96C4;
    pub const STATE_STAND: u8 = 0x10;
    pub const MODE_UP: u16 = 1;
    pub const AIM_UP: u8 = 4;
    /// Aiming history with which the change of pose asks for a transition.
    pub const AIM_HISTORY_TO_UP: u8 = 0x14;
    pub const AIM_HISTORY_TO_FORWARD: u8 = 0x41;
    pub const FLAGS_69: u32 = 0x69;
    pub const WANTS_POSE: u8 = 1 << 5;
    /// Scripts of the standing shot: forward and up, normal and on changing
    /// mode.
    pub const SHOOT_SCRIPT: u32 = 0x27_96E4;
    pub const SHOOT_SCRIPT_FROM_UP: u32 = 0x27_9716;
    pub const SHOOT_UP_SCRIPT: u32 = 0x27_96EE;
    pub const SHOOT_UP_SCRIPT_FROM_FWD: u32 = 0x27_9720;
    /// Turning: state, scripts (normal and aiming up), speed to the side it
    /// turns to, loops and the walking end.
    pub const STATE_TURN: u8 = 0x31;
    pub const TURN_SCRIPT: u32 = 0x27_9A3C;
    pub const TURN_UP_SCRIPT: u32 = 0x27_9A5A;
    pub const TURN_SPEED: u16 = 0x300;
    pub const TURN_RIGHT_LOOP: u32 = 0x03_5B54;
    pub const TURN_LEFT_LOOP: u32 = 0x03_5C98;
    /// With the heavy machine gun the action does not wait for the arm to be
    /// free.
    pub const WEAPON_HEAVY_MG: u8 = 4;
    /// Crouching: state, scripts (crouching down and still), hit and hit box,
    /// loops and the states it goes to.
    pub const STATE_CROUCH: u8 = 0x30;
    pub const CROUCH_SCRIPT: u32 = 0x27_9864;
    pub const CROUCH_IDLE_SCRIPT: u32 = 0x27_983C;
    pub const CROUCH_HIT_ROUTINE: u32 = 0x03_2598;
    pub const HITBOX_CROUCH: u32 = 0x03_2734;
    pub const CROUCH_ENTER_LOOP: u32 = 0x03_7CD0;
    pub const CROUCH_IDLE_LOOP: u32 = 0x03_8306;
    pub const CROUCH_EXIT: u32 = 0x03_7EC2;
    pub const CROUCH_REENTER: u32 = 0x03_8044;
    pub const CRAWL_RIGHT: u32 = 0x03_842C;
    pub const CRAWL_LEFT: u32 = 0x03_855A;
    /// Crawling to the side opposite the facing.
    pub const CRAWL_RIGHT_BACK: u32 = 0x03_8688;
    pub const CRAWL_LEFT_BACK: u32 = 0x03_86E2;
    /// Crawling: scripts (forward and backwards), speed and loops.
    pub const CRAWL_SCRIPT: u32 = 0x27_9A82;
    pub const CRAWL_BACK_SCRIPT: u32 = 0x27_9A78;
    pub const CRAWL_MOVE_SPEED: u16 = 0x120;
    pub const CRAWL_RIGHT_LOOP: u32 = 0x03_84BA;
    pub const CRAWL_LEFT_LOOP: u32 = 0x03_85E8;
    /// Throwing while crouching: script, loop and still crouch C at the end.
    pub const CROUCH_THROW_SCRIPT: u32 = 0x27_9D1A;
    pub const CROUCH_THROW_LOOP: u32 = 0x03_8976;
    pub const CROUCH_IDLE_C: u32 = 0x03_820E;
    pub const CROUCH_MELEE: u32 = 0x03_8A28;
    pub const CROUCH_THROW: u32 = 0x03_88F0;
    pub const CROUCH_EMPTY: u32 = 0x03_8086;
    /// Crouching with an empty weapon: state, script, pistol ammo it leaves
    /// (10, not the normal one) and loop.
    pub const STATE_CROUCH_EMPTY: u8 = 0x20;
    pub const CROUCH_EMPTY_SCRIPT: u32 = 0x27_9832;
    pub const CROUCH_EMPTY_AMMO: u16 = 0x0A;
    pub const CROUCH_EMPTY_LOOP: u32 = 0x03_810C;
    pub const KNOCKBACK_DELAY: u32 = 0x03_6FC2;
    /// Speed on crouching with a side pressed.
    pub const CRAWL_SPEED: u16 = 0x300;
    /// `+$8D`, bit 6: crouching this frame.
    pub const FLAGS_8D: u32 = 0x8D;
    pub const CROUCHED: u8 = 1 << 6;
    /// Still crouch after firing (B) or throwing (C): other scripts.
    pub const CROUCH_IDLE_B: u32 = 0x03_81A2;
    pub const CROUCH_IDLE_B_SCRIPT: u32 = 0x27_9850;
    pub const CROUCH_IDLE_C_SCRIPT: u32 = 0x27_985A;
    /// Crouching shot: script, loop and the crouching reload.
    pub const CROUCH_SHOOT_SCRIPT: u32 = 0x27_9D06;
    pub const CROUCH_SHOOT_LOOP: u32 = 0x03_87C2;
    pub const CROUCH_RELOAD: u32 = 0x03_8AE6;
    /// Getting up: script and loop; at the end it can go on walking.
    pub const CROUCH_EXIT_SCRIPT: u32 = 0x27_986E;
    pub const CROUCH_EXIT_LOOP: u32 = 0x03_7F16;
    pub const WALK_LOOP_RIGHT: u32 = 0x03_51D8;
    pub const WALK_LOOP_LEFT: u32 = 0x03_54F2;
    /// Standing waiting poses (state 5): two scripts and their loops.
    pub const STATE_POSE: u8 = 5;
    pub const POSE_A_SCRIPT: u32 = 0x27_973E;
    pub const POSE_B_SCRIPT: u32 = 0x27_981E;
    pub const POSE_A_LOOP: u32 = 0x03_3AC0;
    pub const POSE_B_LOOP: u32 = 0x03_3B5E;
    /// Throwing a grenade standing: state, script, loop and `+$3B` (cleared).
    pub const STATE_THROW: u8 = 0x33;
    pub const THROW_SCRIPT: u32 = 0x27_9D2E;
    pub const THROW_LOOP: u32 = 0x03_6152;
    pub const BYTE_3B: u32 = 0x3B;
    /// Knife: state, attack list (`+$4C`), scripts (still, forward, backwards
    /// and the other knife's), hit box, speed and loops.
    pub const STATE_MELEE: u8 = 0x33;
    pub const ATTACKS: u32 = 0x4C;
    pub const MELEE_ATTACKS: u32 = 0x03_2638;
    pub const MELEE_SCRIPT: u32 = 0x27_9D56;
    pub const MELEE_FWD_SCRIPT: u32 = 0x27_9D76;
    pub const MELEE_BACK_SCRIPT: u32 = 0x27_9E30;
    pub const MELEE_ALT_SCRIPT: u32 = 0x27_9EFE;
    pub const HITBOX_MELEE: u32 = 0x03_2788;
    /// Crouching knife (state 0) and crouching reload (state `$33`).
    pub const CROUCH_MELEE_SCRIPT: u32 = 0x27_9EEA;
    pub const CROUCH_MELEE_LOOP: u32 = 0x03_8ABE;
    pub const HITBOX_CROUCH_MELEE: u32 = 0x03_27DC;
    pub const STATE_CROUCH_RELOAD: u8 = 0x33;
    pub const CROUCH_RELOAD_SCRIPT: u32 = 0x27_970C;
    /// Standing reload (same state as crouching): normal and alternative
    /// scripts (`MODE_RELOAD_ALT`) and their loops.
    pub const RELOAD_SCRIPT: u32 = 0x27_96F8;
    pub const RELOAD_ALT_SCRIPT: u32 = 0x27_9702;
    pub const RELOAD_LOOP: u32 = 0x03_3C0A;
    pub const RELOAD_ALT: u32 = 0x03_3C8E;
    pub const RELOAD_ALT_LOOP: u32 = 0x03_3CF0;
    pub const CROUCH_RELOAD_LOOP: u32 = 0x03_8B48;
    pub const MELEE_SPEED: u16 = 0x300;
    pub const MELEE_RUN: u32 = 0x03_5DE0;
    pub const MELEE_ALT_LOOP: u32 = 0x03_5F40;
    /// Walking: state, scripts (forward and aiming up), the pose that marks the
    /// change of aim, speed, loops and the states it goes to (stop, fire while
    /// walking). Walking and firing: states, scripts (same aim, transition and
    /// the alternative ones of the full walk) and arm offsets.
    pub const STATE_WALK_SHOOT: u8 = 0x22;
    pub const STATE_WALK_LONG_SHOOT: u8 = 0x23;
    pub const STATE_SHOOT_KEEP: u8 = 0x24;
    pub const WALK_SHOOT_SCRIPT: u32 = 0x27_98E0;
    pub const WALK_SHOOT_UP_SCRIPT: u32 = 0x27_98EA;
    pub const WALK_SHOOT_FROM_UP: u32 = 0x27_98F4;
    pub const WALK_SHOOT_UP_FROM_FWD: u32 = 0x27_98FE;
    pub const WALK_SHOOT_ALT_SCRIPT: u32 = 0x27_9908;
    pub const WALK_SHOOT_UP_ALT_SCRIPT: u32 = 0x27_9912;
    pub const WALK_SHOOT_OFFSET: (u16, u16) = (0, 0xFFFF);
    pub const WALK_LONG_SHOOT_OFFSET: (u16, u16) = (1, 3);
    pub const WALK_LONG_SHOOT_UP_OFFSET: (u16, u16) = (0, 4);
    pub const STATE_WALK: u8 = 0x11;
    pub const WALK_SCRIPT: u32 = 0x27_9882;
    pub const WALK_UP_SCRIPT: u32 = 0x27_9878;
    pub const WALK_AIM_POSE: u32 = 0x03_A058;
    pub const WALK_SPEED: u16 = 0x300;
    pub const WALK_RIGHT_LOOP: u32 = 0x03_4BCA;
    pub const WALK_LEFT_LOOP: u32 = 0x03_4DC4;
    pub const STAND_FROM_WALK: u32 = 0x03_45FA;
    pub const WALK_SHOOT: [u32; 2] = [0x03_4ECA, 0x03_51B0];
    pub const WALK_SHOOT_UP: [u32; 2] = [0x03_503E, 0x03_51C4];
    /// Full walk: state, scripts (forward and aiming up), loops, stopping from
    /// here and firing (forward and up) by side.
    pub const STATE_WALK_LONG: u8 = 0x12;
    pub const WALK_LONG_SCRIPT: u32 = 0x27_9926;
    pub const WALK_LONG_UP_SCRIPT: u32 = 0x27_991C;
    pub const WALK_LONG_RIGHT_RUN: u32 = 0x03_5276;
    pub const WALK_LONG_LEFT_RUN: u32 = 0x03_5590;
    pub const IDLE_STATE_CHECK: u32 = 0x03_4046;
    pub const WALK_LONG_SHOOT: [u32; 2] = [0x03_57AA, 0x03_57D2];
    pub const WALK_LONG_SHOOT_UP: [u32; 2] = [0x03_57BE, 0x03_57E6];
    /// Stopping: script and loop.
    pub const STOP_SCRIPT: u32 = 0x27_9A96;
    pub const STOP_LOOP: u32 = 0x03_411A;
}

/// Player in the air (`system::player_air`): hit taken, fall, choice of action
/// and animation in the air, common end and the publishing of the state (death,
/// fall into the void).
pub mod player_air {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    /// Gravity of the hit taken and speed limits.
    pub const KNOCK_GRAVITY: u16 = 0xFF80;
    pub const MAX_VEL_X: u16 = 0x300;
    pub const MAX_VEL_Y: u16 = 0x400;
    /// Braking when no direction is pressed and there is horizontal speed left.
    pub const BRAKE: u16 = 0x18;
    /// Acceleration by the held direction (0 none, 1 left, 2 right, 3 both).
    pub const VEL_TABLE: u32 = 0x03_24D0;
    pub const BYTE_21: u32 = 0x21;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_BIT0: u16 = 1 << 0;
    pub const FACING: u32 = 0x3A;
    pub const FACING_LEFT: u8 = 1 << 0;
    pub const DELAY: u32 = 0x46;
    pub const DELAY_FRAMES: u8 = 0x0C;
    /// Hit box callback and routine that receives the hits.
    pub const HITBOX_CB: u32 = 0x48;
    pub const HITBOX_AIR: u32 = 0x03_2830;
    pub const HIT_HANDLER: u32 = 0x60;
    pub const HIT_ROUTINE: u32 = 0x03_2500;
    pub const ATTACKS: u32 = 0x4C;
    pub const MELEE_ATTACKS: u32 = 0x03_25E4;
    pub const DEATH_KIND: u32 = 0x58;
    pub const DEATH_DROWN: u8 = 5;
    pub const FIELD_66: u32 = 0x66;
    pub const FLAGS_69: u32 = 0x69;
    pub const WALL_MASK: u8 = 0x03;
    pub const WALL_RIGHT: u8 = 1 << 1;
    pub const WALL_GRAB: u8 = 1 << 2;
    pub const WANTS_POSE: u8 = 1 << 5;
    /// Arm pose: state (`+$70`), weapon, mode, pointer to the pose and arm
    /// offset.
    pub const STATE: u32 = 0x70;
    pub const STATE_JUMP: u8 = 0x25;
    pub const STATE_FALL: u8 = 0x26;
    /// Jump: scripts (running, aiming down with and without a run; standing
    /// uses the hit's), speed, gravity and the counter that decides whether it
    /// is a long jump (B held on frame 4).
    pub const JUMP_RUN_SCRIPT: u32 = 0x27_9C78;
    pub const JUMP_DOWN_SCRIPT: u32 = 0x27_9B0E;
    pub const FALL_DOWN_SCRIPT: u32 = 0x27_9B04;
    pub const MODE_DOWN: u16 = 3;
    pub const JUMP_VEL: u16 = 0x9CD;
    pub const JUMP_GRAVITY: u16 = 0xFF3F;
    pub const JUMP_TIMER: u32 = 0x90;
    pub const JUMP_TIMER_FRAMES: u8 = 5;
    pub const JUMP_HOLD_FRAME: u8 = 4;
    pub const JUMP_WAIT: u32 = 0x03_6A36;
    pub const JUMP_AIR: u32 = 0x03_6A70;
    pub const MAX_JUMP_VEL_Y: u16 = 0x780;
    pub const WEAPON: u32 = 0x71;
    pub const MODE: u32 = 0x72;
    pub const POSE: u32 = 0x74;
    pub const OFFSET_X: u32 = 0x7C;
    pub const OFFSET_Y: u32 = 0x7E;
    pub const AIM: u32 = 0x78;
    pub const AIM_HISTORY: u32 = 0x79;
    pub const AIM_FORWARD: u8 = 1;
    pub const AIM_DOWN: u8 = 8;
    pub const AMMO: u32 = 0x82;
    pub const RING_ID: u32 = 0x86;
    /// `+$8C`: mounted (0), arm shooting (1), arm busy (2), bit 3.
    pub const STATUS: u32 = 0x8C;
    pub const RIDING: u8 = 1 << 0;
    pub const ARM_FIRING: u8 = 1 << 1;
    pub const ARM_BUSY: u8 = 1 << 2;
    pub const STATUS_BIT3: u8 = 1 << 3;
    /// `+$8D`: in the air (1) and going down (5).
    pub const AIR: u32 = 0x8D;
    pub const IN_AIR: u8 = 1 << 1;
    pub const DESCENDING: u8 = 1 << 5;
    pub const FLAGS_13: u32 = 0x13;
    pub const DEAD: u8 = 1 << 0;
    pub const MELEE_HIT: u8 = 1 << 1;
    pub const DROWNED: u8 = 1 << 3;
    /// Script of the hit taken.
    pub const KNOCK_SCRIPT: u32 = 0x27_9B2C;
    /// States (routines) it goes to.
    pub const KNOCK_AIR_CTRL: u32 = 0x03_6DCA;
    pub const KNOCK_DELAY_WAIT: u32 = 0x03_6FF6;
    pub const KNOCK_HOLD_WAIT: u32 = 0x03_7046;
    pub const LAND: u32 = 0x03_3EDE;
    pub const RIDE_SLUG: u32 = 0x03_64A2;
    pub const HANG_RING: u32 = 0x03_6638;
    /// Hanging from the ring: hit box, arm offset, state and script, the loop,
    /// the exit (jump or getting off the Slug), how far it drops on letting go
    /// and the invulnerability of `+$45`.
    pub const HANG_HITBOX: u32 = 0x03_292C;
    pub const HANG_OFFSET: (u16, u16) = (0, 0x10);
    pub const STATE_HANG: u8 = 3;
    pub const HANG_SCRIPT: u32 = 0x27_9F08;
    pub const HANG_LOOP: u32 = 0x03_669E;
    pub const HANG_JUMP: u32 = 0x03_6914;
    pub const HANG_JUMP_OFF: u32 = 0x03_6796;
    pub const HANG_DROP_DY: u16 = 0x20;
    pub const HANG_INVULN: u32 = 0x45;
    pub const HANG_INVULN_FRAMES: u8 = 0x14;
    pub const WALL_DROP: u32 = 0x03_68E0;
    /// Dropping the empty weapon on hitting the wall: task of the dropped
    /// weapon and pistol ammo. Original: `Player_JumpDropEmptyWeapon_0368e0`.
    pub const DROPPED_WEAPON: u32 = 0x03_8BE4;
    pub const PISTOL_AMMO: u16 = 0x0A;
    pub const WALL_DROP_VEL: u16 = 0x400;
    pub const DEATH_PIT: u32 = 0x03_7B8E;
    /// Jump on getting off the Slug: script, impulse, gravity, box, X speed and
    /// acceleration by held direction, X limit and routines.
    pub const JUMP_OFF_SCRIPT: u32 = 0x27_9690;
    pub const JUMP_OFF_VEL: u16 = 0x87F;
    pub const JUMP_OFF_GRAVITY: u16 = 0xFF6F;
    pub const HITBOX_KNOCK: u32 = 0x03_2884;
    pub const JUMP_OFF_VEL_X: u32 = 0x03_24E8;
    pub const JUMP_OFF_ACC_X: u32 = 0x03_24D8;
    pub const JUMP_OFF_MAX_VX: u16 = 0x200;
    pub const JUMP_OFF_AIR: u32 = 0x03_6814;
    pub const LAND_INVULN: u32 = 0x03_3EC2;
    /// Parachute descent: parachute task, state, animation, initial and maximum
    /// speed, height at which it is released and routines.
    pub const PARACHUTE_TASK: u32 = 0x03_8CF6;
    pub const STATE_PARACHUTE: u8 = 4;
    pub const PARACHUTE_SCRIPT: u32 = 0x27_9B2C;
    pub const PARACHUTE_VEL_Y: u16 = 0xFF00;
    pub const PARACHUTE_MAX_VEL: u16 = 0x400;
    pub const PARACHUTE_FLOOR_Y: i16 = 0x170;
    pub const PARACHUTE_RUN: u32 = 0x03_39AA;
    pub const PARACHUTE_LANDED: u32 = 0x03_3E8C;
    pub const PARACHUTE_DROP: u32 = 0x03_6C8C;
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    pub const FRESH: u8 = 1 << 6;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const ATTR_AIR: u16 = 0x9FF0;
    /// `STATUS` bit 4: has just touched ground (the weapon sounds).
    pub const LANDED: u8 = 1 << 4;
    pub const LANDING_SOUNDS: u32 = 0x03_2D28;
    pub const DEATH_GROUND: u32 = 0x03_3572;
    pub const DEATH_AIR: u32 = 0x03_3578;
    /// Margins of the fall into the void (scene `PIT_SCENE` uses others).
    pub const SCENE: u32 = 0x10_6ECE;
    pub const PIT_SCENE: u8 = 3;
    pub const PIT_MARGINS: [u32; 2] = [0x03_24C6, 0x03_24BC];
    /// Debug: immortal (bit 3 of the low byte).
    pub const DEBUG: u32 = 0x10_0001;
    /// Aiming in the air: the original checks it, but it changes nothing.
    pub const DEBUG_AIM: u8 = 1 << 2;
    pub const DEBUG_IMMORTAL: u8 = 1 << 3;
    /// Debug: the jump does not move the player (bit 5).
    pub const DEBUG_FREEZE: u8 = 1 << 5;
    /// With the timer at 0 the player dies; in scene `WATER_SCENE`, above
    /// `WATER_Y`, tile `WATER_TILE` drowns.
    pub const RANK_TIMER: u32 = 0x10_6E92;
    pub const WATER_SCENE: u8 = 1;
    pub const WATER_Y: i16 = 0x10C;
    pub const WATER_TILE: u8 = 0x40;
    /// Death sound: the first player's and the others'.
    pub const P1: u32 = 0x10_0440;
    pub const DEATH_SOUNDS: [u16; 2] = [0x1123, 0x1087];
    /// Scripts of the arm poses ([jumping, falling]).
    pub const POSE_DOWN: [u32; 2] = [0x27_9B0E, 0x27_9B04];
    pub const POSE_FORWARD: [u32; 2] = [0x27_9B22, 0x27_9B18];
    pub const POSE_MELEE: u32 = 0x27_9D56;
    pub const POSE_THROW_FWD: u32 = 0x27_9D4C;
    pub const POSE_THROW: u32 = 0x27_9D42;
    pub const POSE_SHOOT_DOWN: [u32; 2] = [0x27_9C6E, 0x27_9AFA];
    pub const POSE_SHOOT_UP: [u32; 2] = [0x27_9C3C, 0x27_9AD2];
    pub const POSE_SHOOT_FWD: [u32; 2] = [0x27_9C32, 0x27_9AC8];
    pub const POSE_SHOOT: [u32; 2] = [0x27_9C28, 0x27_9ABE];
    /// Rings to grab (circular list of 8 entries of 6 bytes: X, Y, id, owner).
    /// The offered ones go from `RING_HEAD` to `RING_SPLIT`, the taken ones
    /// from `RING_SPLIT` to `RING_TAIL`.
    pub const RINGS: u32 = 0x10_E362;
    pub const RING_HEAD: u32 = 0;
    pub const RING_TAIL: u32 = 2;
    pub const RING_SPLIT: u32 = 4;
    pub const RING_COUNT: u32 = 6;
    pub const RING_ENTRIES: u32 = 8;
    pub const RING_LEN: u16 = 6;
    pub const RING_SIZE: u16 = 0x30;
    pub const RING_FREE: u8 = 0xFE;
    pub const RING_TAKEN: u8 = 0xFF;
    pub const RING_MAX: u16 = 4;
    /// Counter of ring identifiers (`TargetRing_NewId_08f3a6`) and right edge
    /// from which they are not recorded (`X - $10 >= $130`).
    pub const RING_ID_COUNTER: u32 = 0x10_E2F0;
    pub const RING_VISIBLE_W: u16 = 0x130;
    pub const PLAYERS: [u32; 2] = [0x10_0440, 0x10_04E0];
    /// Grabbing window around the ring (half width/height).
    pub const RING_REACH: (u16, u16) = (0x18, 0x20);
    /// Free fall on appearing: player flag and invulnerability.
    pub const MARKER_TASKS: [u32; 2] = [0x03_2112, 0x03_2142];
    pub const FREE_FALL_RUN: u32 = 0x03_6D20;
    pub const P1_ENTITY: u32 = 0x10_0440;
    pub const FREE_FALL_SHIELD: [u32; 2] = [0x59, 0x45];
    pub const FREE_FALL_SHIELD_BITS: u8 = 0x3C;
    pub const FREE_FALL_LANDED: u8 = 0x50;
    /// Fall on entering the scene (`$0337A8`): goes down `SPAWN_DY` and falls
    /// fast (two steps per frame); on touching ground, `SPAWN_LAND` (standing)
    /// or, if it did not touch in either of the two steps, `SPAWN_LAND_B`.
    pub const SPAWN_DY: u16 = 3;
    pub const STATE_SPAWN: u8 = 4;
    pub const SPAWN_SCRIPT: u32 = 0x27_9F8A;
    pub const SPAWN_VEL_Y: u16 = 0xFC00;
    pub const SPAWN_RUN: u32 = 0x03_37EA;
    pub const SPAWN_LAND: u32 = 0x03_386E;
    pub const SPAWN_LAND_RUN: u32 = 0x03_3896;
    pub const SPAWN_LAND_B: u32 = 0x03_38FA;
    pub const SPAWN_LAND_B_RUN: u32 = 0x03_392A;
    pub const FLAGS_5B: u32 = 0x5B;
    pub const ACTIVE_5B: u8 = 1 << 7;
    pub const STAND: u32 = 0x03_4704;
    pub const FREE_FALL: u32 = 0x03_6C8C;
    /// On standing up, invulnerable for a while.
    pub const SPAWN_SHIELD: [u32; 2] = [0x45, 0x59];
    pub const SPAWN_SHIELD_TIME: u8 = 0x50;
}

/// Player's arm (`system::player_arm`): child task that draws the arm and the
/// weapon on top of the body and picks its animation by the state of the body.
pub mod player_arm {
    /// A pose: its routine and the script tables (one per weapon and player, 10
    /// pointers) it picks from.
    pub type Pose = (u32, &'static [u32]);
    /// Setup: sprites of each player (body of the arm and two for the weapon),
    /// entity type and initial script.
    pub const GFX: [[u16; 3]; 2] = [[0x176, 0x190, 0x191], [0x177, 0x190, 0x192]];
    pub const KIND: u32 = 0x1C;
    pub const KINDS: [u16; 2] = [0x1B, 0x1C];
    pub const START_SCRIPT: u32 = 0x27_AAEA;
    pub const RUN: u32 = 0x03_9532;
    /// Sprite attributes: the priority set on appearing (only P1) and the one
    /// cleared every frame.
    pub const ATTR: u32 = 0x38;
    pub const ATTR_PRIO: [u16; 2] = [0x2, 0x0];
    pub const ATTR_CLEAR_PRIO: u16 = 0xFFFC;
    /// `+$12` bit 4: second player.
    pub const FLAGS_12: u32 = 0x12;
    pub const SECOND: u8 = 1 << 4;
    /// `+$13` bit 0: dead (released by the body).
    pub const FLAGS_13: u32 = 0x13;
    pub const DEAD: u8 = 1 << 0;
    pub const SPRITE_ATTR: u32 = 0x14;
    pub const SPRITE_ATTR_BASE: u32 = 0x16;
    pub const IGNORE: u32 = 0x6B;
    pub const PLAIN_FLOOR: u8 = 1 << 6;
    pub const LEVELS: [u32; 2] = [0x32, 0x33];
    /// Byte the restart clears through an uninitialised register (which after
    /// reserving the sprites points at the sprite table).
    pub const STRAY: u32 = 0x87;
    pub const SPRITE_TABLE: u32 = 0x10_82C8;
    pub const RAM: core::ops::Range<u32> = 0x10_0000..0x11_0000;
    pub const STATUS: u32 = 0x8C;
    pub const STATUS_BIT2: u8 = 1 << 2;
    pub const MODE: u32 = 0x72;
    pub const BYTE_91: u32 = 0x91;
    pub const FIELD_36: u32 = 0x36;
    pub const ATTACK: u32 = 0x48;
    pub const NO_ATTACK: u32 = 0xFFFF_FFFF;
    /// Fields of the body that are checked: state, weapon, arm offset, facing,
    /// flags, the pose it asks for and its mode.
    pub const OWNER_STATE: u32 = 0x70;
    pub const OWNER_WEAPON: u32 = 0x71;
    pub const OWNER_FLAGS_69: u32 = 0x69;
    pub const OWNER_WANTS_POSE: u8 = 1 << 5;
    pub const OWNER_POSE: u32 = 0x74;
    pub const OWNER_BYTE_21: u32 = 0x21;
    pub const OWNER_AIM: u32 = 0x78;
    pub const OWNER_AIM_UP: u8 = 1 << 2;
    pub const OWNER_HISTORY: u32 = 0x79;
    pub const OWNER_BOMBS: u32 = 0x80;
    pub const OFFSET_X: u32 = 0x7C;
    pub const OFFSET_Y: u32 = 0x7E;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const FACING: u32 = 0x3A;
    pub const FACING_LEFT: u8 = 1 << 0;
    pub const FLAGS_5A: u32 = 0x5A;
    pub const FLAG_5A_7: u8 = 1 << 7;
    pub const BYTE_59: u32 = 0x59;
    /// Second player: their weapon uses the second half of each table.
    pub const SECOND_PLAYER: u32 = 0x10_04E0;
    pub const SECOND_WEAPON_BASE: u16 = 5;
    /// Sprite attribute by the low nibble of `+$87` (table of fields).
    pub const INVULN: u32 = 0x87;
    pub const ATTR_FIELDS: u32 = 0x03_29EE;
    /// Counter of the alternating poses and the attack table they set.
    pub const TOGGLE: u32 = 0x30;
    pub const HIT_LIST: u32 = 0x4C;
    pub const MELEE_HITS: u32 = 0x03_92A4;
    /// Script calls: random value in `+$47` and the melee hit sound (if `+$5A`
    /// bit 2).
    pub const RAND_47: u32 = 0x47;
    pub const RAND_47_MASK: u8 = 0x0A;
    pub const HIT_SOUND: u8 = 1 << 2;
    pub const MELEE_SOUND: u16 = 0x10FB;
    /// States of the body with special treatment: those that repeat the pose on
    /// changing mode (and the pair of poses that do so) and those in the air.
    pub const STATES_REPOSE: [(u8, [u32; 2]); 3] = [
        (0x10, [0x03_9E54, 0x03_9F56]),
        (0x11, [0x03_A058, 0x03_A108]),
        (0x12, [0x03_A1B8, 0x03_A268]),
    ];
    pub const STATES_KEEP: [u8; 3] = [0x21, 0x22, 0x23];
    pub const STATES_AIR: [(u8, u32); 4] = [(0x25, 0x03_A60A), (0x27, 0x03_A60A), (0x26, 0x03_A656), (0x28, 0x03_A656)];
    pub const POSE00: Pose = (0x03_9460, &[0x03_947C]);
    /// Riding the Slug (two poses) and the second fall.
    pub const SLUG_RIDE_A: Pose = (0x03_C632, &[0x03_C654]);
    pub const SLUG_RIDE_B: Pose = (0x03_C67E, &[0x03_C69A]);
    pub const FALL2: Pose = (0x03_C6C4, &[0x03_C6E6]);
    pub const CROUCH: Pose = (0x03_98A8, &[0x03_98CA]);
    pub const CROUCH_B: Pose = (0x03_98F4, &[0x03_9916]);
    pub const IDLE: Pose = (0x03_9940, &[0x03_9962]);
    pub const CROUCH_WEAPON_EMPTY: Pose = (0x03_998C, &[0x03_99AE]);
    pub const SPAWN_LAND: Pose = (0x03_99D8, &[0x03_99FA]);
    pub const SPAWN_LAND_B: Pose = (0x03_9A24, &[0x03_9A46]);
    pub const SHOOT_STAND_A: Pose = (0x03_9A70, &[0x03_9A8C]);
    pub const SHOOT_STAND_B: Pose = (0x03_9AB6, &[0x03_9AD8]);
    pub const SHOOT_STAND_C: Pose = (0x03_9B02, &[0x03_9B24]);
    pub const SHOOT_STAND_D: Pose = (0x03_9B4E, &[0x03_9B6A]);
    pub const SHOOT_STAND_UP_A: Pose = (0x03_9B94, &[0x03_9BBE, 0x03_9C1C]);
    pub const SHOOT_STAND_UP_B: Pose = (0x03_9C8E, &[0x03_9D10, 0x03_9CBE]);
    pub const MELEE_A: Pose = (0x03_9D82, &[0x03_9D9E]);
    pub const MELEE_B: Pose = (0x03_9DC8, &[0x03_9DE4]);
    pub const POSE: Pose = (0x03_9E0E, &[0x03_9E2A]);
    pub const STAND: Pose = (0x03_9E54, &[0x03_9E92, 0x03_9EE4, 0x03_9F2C]);
    pub const STAND_ALT: Pose = (0x03_9F56, &[0x03_9F94, 0x03_9FE6, 0x03_A02E]);
    pub const WALK: Pose = (0x03_A058, &[0x03_A096, 0x03_A0DE]);
    pub const WALK_ALT: Pose = (0x03_A108, &[0x03_A146, 0x03_A18E]);
    pub const WALK_LOOP: Pose = (0x03_A1B8, &[0x03_A1F6, 0x03_A23E]);
    pub const WALK_LOOP_ALT: Pose = (0x03_A268, &[0x03_A2A6, 0x03_A2EE]);
    pub const WALK_SHOOT_A: Pose = (0x03_A318, &[0x03_A334]);
    pub const WALK_SHOOT_B: Pose = (0x03_A35E, &[0x03_A37A]);
    pub const WALK_SHOOT_C: Pose = (0x03_A3A4, &[0x03_A3C6]);
    pub const WALK_SHOOT_D: Pose = (0x03_A3F0, &[0x03_A412]);
    pub const WALK_SHOOT_E: Pose = (0x03_A43C, &[0x03_A458]);
    pub const WALK_SHOOT_F: Pose = (0x03_A482, &[0x03_A49E]);
    pub const TURN_A: Pose = (0x03_A4C8, &[0x03_A4EA]);
    pub const TURN_B: Pose = (0x03_A514, &[0x03_A536]);
    pub const JUMP_MELEE: Pose = (0x03_A560, &[0x03_A58A, 0x03_A5D2]);
    pub const JUMP: Pose = (0x03_A60A, &[0x03_A62C]);
    pub const FALL: Pose = (0x03_A656, &[0x03_A678]);
    pub const AIR_UNREF: Pose = (0x03_A6A2, &[0x03_A6C4]);
    pub const AIR_B: Pose = (0x03_A6EE, &[0x03_A710]);
    pub const AIR_SHOOT_A: Pose = (0x03_A73A, &[0x03_A760, 0x03_A7B2, 0x03_A7FA]);
    /// Second entry of `AirShootA` (only reached through the animation table).
    pub const AIR_SHOOT_A2: Pose = (0x03_A824, &[0x03_A84A, 0x03_A89A, 0x03_A8E2]);
    pub const AIR_SHOOT_B: Pose = (0x03_A90C, &[0x03_A932, 0x03_A984, 0x03_A9CC]);
    pub const AIR_SHOOT_C: Pose = (0x03_A9F6, &[0x03_AA1C, 0x03_AA6E, 0x03_AAB6]);
    pub const JUMP_SHOOT_A: Pose = (0x03_AAE0, &[0x03_AB06, 0x03_AB58, 0x03_ABAA, 0x03_ABF2]);
    pub const FALL_SHOOT_A: Pose = (0x03_AC1C, &[0x03_AC42, 0x03_AC94, 0x03_ACE6, 0x03_AD2E]);
    pub const JUMP_SHOOT_B: Pose = (0x03_AD58, &[0x03_AD7E, 0x03_ADD0, 0x03_AE22, 0x03_AE6A]);
    pub const FALL_SHOOT_B: Pose = (0x03_AE94, &[0x03_AEBA, 0x03_AF0C, 0x03_AF5E, 0x03_AFA6]);
    pub const JUMP_SHOOT_C: Pose = (0x03_AFD0, &[0x03_AFF6, 0x03_B048, 0x03_B09A, 0x03_B0E2]);
    pub const FALL_SHOOT_C: Pose = (0x03_B10C, &[0x03_B132, 0x03_B184, 0x03_B1D6, 0x03_B21E]);
    pub const JUMP_SHOOT_D: Pose = (0x03_B248, &[0x03_B26E, 0x03_B2C0, 0x03_B312, 0x03_B35A]);
    pub const FALL_SHOOT_D: Pose = (0x03_B384, &[0x03_B3AA, 0x03_B3FC, 0x03_B44E, 0x03_B496]);
    pub const JUMP_SHOOT_DOWN_A: Pose = (0x03_B4C0, &[0x03_B4E6, 0x03_B538, 0x03_B580]);
    pub const FALL_SHOOT_DOWN_A: Pose = (0x03_B5AA, &[0x03_B5D0, 0x03_B622, 0x03_B66A]);
    pub const JUMP_SHOOT_DOWN_B: Pose = (0x03_B694, &[0x03_B6BA, 0x03_B70C, 0x03_B754]);
    pub const FALL_SHOOT_DOWN_B: Pose = (0x03_B77E, &[0x03_B7A4, 0x03_B7F6, 0x03_B83E]);
    pub const JUMP_SHOOT_DOWN_C: Pose = (0x03_B868, &[0x03_B88E, 0x03_B8E0, 0x03_B928]);
    pub const FALL_SHOOT_DOWN_C: Pose = (0x03_B952, &[0x03_B978, 0x03_B9CA, 0x03_BA12]);
    pub const SHOOT_DOWN_UNREF_A: Pose = (0x03_BA3C, &[0x03_BA62, 0x03_BAB4, 0x03_BAFC]);
    pub const SHOOT_DOWN_UNREF_B: Pose = (0x03_BB26, &[0x03_BB4C, 0x03_BB9E, 0x03_BBE6]);
    pub const DEATH_A: Pose = (0x03_BC10, &[0x03_BC38]);
    pub const DEATH_B: Pose = (0x03_BC62, &[0x03_BC8A]);
    pub const DEATH_C: Pose = (0x03_BCB4, &[0x03_BCDC]);
    pub const DEATH_D: Pose = (0x03_BD06, &[0x03_BD2E]);
    pub const DEATH_E: Pose = (0x03_BD58, &[0x03_BD80]);
    pub const DEATH_F: Pose = (0x03_BDAA, &[0x03_BDD2]);
    pub const DEATH_G: Pose = (0x03_BDFC, &[0x03_BE24]);
    pub const DEATH_H: Pose = (0x03_BE4E, &[0x03_BE76]);
    pub const SPAWN_FALL: Pose = (0x03_BEA0, &[0x03_BEC2]);
    pub const CROUCH_ENTER_A: Pose = (0x03_BEEC, &[0x03_BF0E]);
    pub const CROUCH_UNREF: Pose = (0x03_BF38, &[0x03_BF5A]);
    pub const CROUCH_ENTER_B: Pose = (0x03_BF84, &[0x03_BFA6]);
    pub const CROUCH_IDLE_A: Pose = (0x03_BFD0, &[0x03_BFFC]);
    pub const CROUCH_IDLE_B: Pose = (0x03_C06E, &[0x03_C09A]);
    pub const CROUCH_SHOOT: Pose = (0x03_C10C, &[0x03_C138]);
    pub const CRAWL_A: Pose = (0x03_C1AA, &[0x03_C1CC]);
    pub const CRAWL_UNREF: Pose = (0x03_C1F6, &[0x03_C218]);
    pub const CRAWL_B: Pose = (0x03_C242, &[0x03_C264]);
    pub const CROUCH_GRENADE: Pose = (0x03_C28E, &[0x03_C2AA]);
    pub const MELEE_C: Pose = (0x03_C2D4, &[0x03_C2FC, 0x03_C344]);
    pub const AIR_MELEE_A: Pose = (0x03_C36E, &[0x03_C394, 0x03_C3E6, 0x03_C42E]);
    pub const AIR_MELEE_B: Pose = (0x03_C458, &[0x03_C47E, 0x03_C4D0, 0x03_C518]);
    pub const CROUCH_MELEE: Pose = (0x03_C542, &[0x03_C55E]);
    pub const CROUCH_RELOAD: Pose = (0x03_C588, &[0x03_C5B2, 0x03_C5FA]);
}

/// Moving platforms (`system::platforms`).
pub mod platforms {
    /// Ring of 16 samples of 12 bytes: read tail, end of the valid samples,
    /// write head and last identifier given.
    pub const RING: u32 = 0x10_E3BE;
    pub const RING_LEN: u16 = 0xC0;
    pub const SAMPLE_LEN: u16 = 0x0C;
    pub const TAIL: u32 = 0x10_E47E;
    pub const WRAP: u32 = 0x10_E480;
    pub const HEAD: u32 = 0x10_E482;
    pub const NEXT_ID: u32 = 0x10_E484;
    pub const IDS: u8 = 0x0E;
    /// Fields of a sample (the identifier goes in byte 0).
    pub const S_X: u32 = 2;
    pub const S_Y: u32 = 4;
    pub const S_W: u32 = 6;
    pub const S_DX: u32 = 8;
    pub const S_DY: u32 = 0x0A;
    /// Thickness of a platform (an entity is on it up to this distance).
    pub const DEPTH: u16 = 0x14;
    /// Identifier byte of the entity (high: its own; low: that of the platform
    /// it is on) and special values of the nibble.
    pub const ID: u32 = 0x6C;
    pub const NONE: u8 = 0x0F;
    /// Fixed identifier of `Entity_TrailRecord_Alt_0997e2`.
    pub const ALT_ID: u8 = 0x0E;
    pub const LEAVING: u8 = 0x0E;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    /// `FLAGS2`: bit 6 = already moved this frame, bit 7 = the platform drags
    /// it even if it touches a wall.
    pub const MOVED: u8 = 1 << 6;
    pub const RIDE_ALWAYS: u8 = 1 << 7;
    /// `+$6B`: wall contact bits.
    pub const STATE: u32 = 0x6B;
    pub const WALL_BITS: u8 = (1 << 6) | (1 << 1) | (1 << 0);
    pub const EDGE: i16 = 0x1E;
    pub const LAYER_POS: [u32; 2] = [0x10_6F6C, 0x10_6F6E];
    /// In this scene, with the lock set, it does not move in X.
    pub const SCENE: u32 = 0x10_6ECE;
    pub const LOCKED_X_SCENE: u8 = 1;
    pub const LOCK_X: u32 = 0x10_6F5E;
    /// Objects: held (`+$9B`) and base of the collision's `a5`.
    pub const HELD: u32 = 0x9B;
    pub const SCRATCH_BASE: u32 = 0x10_8080;
    /// Working position of the collision (copy of the entity's X/Y).
    pub const WORK_POS: [u32; 2] = [0x10_6F38, 0x10_6F3A];
    /// Base Y (that of the wheels), which stays at 10 bits.
    pub const BASE_Y: u32 = 0x82;
    pub const BASE_Y_MASK: u16 = 0x3FF;
}

/// Food (`system::food`).
pub mod food {
    /// By variant: prize type (`+$9C`), animation script, graphic.
    pub const VARIANTS: [(u8, u32, u16); 20] = [
        (0, 0x2F_6B78, 0x1AC), (0, 0x2F_6B22, 0x1AC), (1, 0x2F_6AE0, 0x1AC), (0, 0x2F_68FC, 0x1AC),
        (0, 0x2F_6BCE, 0x1C6), (0, 0x2F_6CCA, 0x1C6), (0, 0x2F_6E4C, 0x1C6), (1, 0x2F_7002, 0x1AC),
        (0, 0x2F_706C, 0x1AC), (0, 0x2F_70B8, 0x1C6), (0, 0x2F_7186, 0x1AC), (0, 0x2F_7204, 0x1AC),
        (0, 0x2F_7290, 0x1C6), (0, 0x2F_73B8, 0x1C6), (0, 0x2F_745E, 0x1C6), (0, 0x2F_74A0, 0x1AC),
        (2, 0x2F_75F2, 0x1C6), (1, 0x2F_76E8, 0x1AC), (0, 0x2F_755A, 0x1AC), (0, 0x2F_75B0, 0x1C6),
    ];
    /// Entry of each variant in the ROM.
    pub const ENTRIES: [u32; 20] = [
        0x09_AEC4, 0x09_AED8, 0x09_AEEC, 0x09_AF02, 0x09_AF16, 0x09_AF2A, 0x09_AF3E, 0x09_AF52, 0x09_AF68, 0x09_AF7C,
        0x09_AF90, 0x09_AFA4, 0x09_AFB8, 0x09_AFCC, 0x09_AFE0, 0x09_AFF4, 0x09_B008, 0x09_B01E, 0x09_B034, 0x09_B048,
    ];
    pub const KIND: u32 = 0x9C;
    pub const NO_FLIP: u32 = 0x9A;
    pub const FLIP: u32 = 0x3A;
    pub const LIFE_PARAM: u32 = 0x99;
    pub const FOREVER: u16 = 0x7FFF;
    pub const TIMER: u32 = 0x70;
    pub const START_DELAY: u8 = 8;
    pub const BLINK_FRAMES: u8 = 0x1E;
    pub const ATTR: u16 = 0x8000;
    pub const ATTR_WORD: u32 = 0x38;
    pub const ATTR_MASK: u16 = 0xFFE3;
    /// Estados.
    pub const WAIT: u32 = 0x09_B0A8;
    pub const BLINK: u32 = 0x09_B0D8;
    pub const BLINK_RUN: u32 = 0x09_B0FA;
    pub const FREE: u32 = 0x09_B474;
    pub const BLINK_START: u32 = 0x09_B0DE;
    /// Ripening food: grows, stays in view for `BLINK_FRAMES_B` and blinks; if
    /// not picked up before that, it restarts at rest.
    pub const GROWING_GFX: u16 = 0x1AC;
    pub const S_GROWING: u32 = 0x2F_6A1A;
    pub const S_GROWN: u32 = 0x2F_6AA8;
    pub const S_GROWING_IDLE: u32 = 0x2F_6A5C;
    pub const GROWN_BLINK: u8 = 0x14;
    pub const GROWING_LOOP: u32 = 0x09_B180;
    /// Rotting food: lasts for its life minus `ROT_MARGIN` and goes bad.
    pub const ROTTING_GFX: u16 = 0x1C6;
    pub const ROT_MARGIN: u16 = 0x46;
    pub const S_ROTTING: u32 = 0x2F_6F06;
    pub const S_ROT: u32 = 0x2F_6F34;
    pub const ROTTING_LOOP: u32 = 0x09_B22C;
    pub const ROT: u32 = 0x09_B24E;
    pub const ROT_LOOP: u32 = 0x09_B276;
    /// Auxiliary counter both variants set to 0.
    pub const COUNTER: u32 = 0x72;
}

/// Fix layer animations (`system::hud::fix_anim_*`).
pub mod fix_anim {
    /// Task: fix layer cell, current picture and frames it has left.
    pub const CELL: u32 = 0x22;
    pub const CURSOR: u32 = 0x3C;
    pub const LEFT: u32 = 0x46;
    /// Pictures of 8 bytes {tile, columns, rows, frames}.
    pub const FRAME_LEN: u32 = 8;
    pub const FRAMES: u32 = 6;
    pub const END: u16 = 0xFFFF;
    pub const BLANK: u16 = 0xFF;
}

/// Hits between entities (`system::hits`).
pub mod hits {
    /// The entity's list of attack boxes: records of `ATTACK_LEN` bytes =
    /// {victim type, class (+1), damage.w (+2), power (+4), shape (+5: 0 point,
    /// 4 rectangle), always active (+6), …, box (+$0A)}; `END` = end.
    pub const ATTACKS: u32 = 0x4C;
    /// Sound of a hit that lands (`Attack_ApplyThenSound10FA_05e8da`).
    pub const HIT_SOUND: u16 = 0x10FA;
    pub const ATTACK_LEN: u32 = 0x50;
    pub const END: u8 = 0xFF;
    pub const NONE: u32 = 0xFFFF_FFFF;
    pub const CLASS: u32 = 1;
    pub const DAMAGE: u32 = 2;
    pub const POWER: u32 = 4;
    pub const SHAPE: u32 = 5;
    pub const ALWAYS: u32 = 6;
    pub const BOX_HEADER: u32 = 0x0A;
    /// Hit boxes of the victim: records of `BOX_LEN` bytes = {mark.l (`NONE` =
    /// end; byte +1 is the endurance), immunities.l (+2, `NONE` = the default
    /// ones), rectangle (+$0A)}.
    pub const HITBOX: u32 = 0x48;
    pub const BOX_LEN: u32 = 0x50;
    pub const IMMUNITY: u32 = 2;
    pub const TOUGHNESS: u32 = 1;
    pub const DEFAULT_IMMUNITY: u32 = 0x27_928C;
    /// Victims: Slug and roots of the enemy layers.
    pub const SLUG: u32 = 0x10_0580;
    pub const ENEMY_ROOTS: [u32; 2] = [0x10_0800, 0x10_08A0];
    /// Fields of the entities.
    pub const POS: [u32; 2] = [0x22, 0x24];
    pub const FLIP: u32 = 0x3A;
    pub const FLAGS2: u32 = 0x13;
    pub const FLAGS3: u32 = 0x5A;
    pub const DEAD: u8 = 1 << 0;
    pub const SPENT: u8 = 1 << 1;
    pub const BLOCKED: u8 = 1 << 2;
    pub const HIT: u8 = 1 << 3;
    pub const HIT_FLASH: u8 = 1 << 0;
    pub const INVULNERABLE: u32 = 0x45;
    pub const ATTACK_CLASS: u32 = 0x58;
    pub const ATTACKER: u32 = 0x50;
    pub const DODGE: u32 = 0x6B;
    pub const DODGED_CLASS: u8 = 0x0B;
    pub const IMPACT: [u32; 2] = [0x54, 0x56];
    pub const HP: u32 = 0x66;
    /// Points for damage: player who owns the attack, last player who hit it,
    /// "gives points" bit, scores (8 digits) and table of BCD points by attack
    /// class.
    pub const OWNER_PLAYER: u32 = 0x68;
    pub const LAST_PLAYER: u32 = 0x6E;
    pub const GIVES_POINTS: u8 = 1 << 1;
    pub const SCORES: [u32; 2] = [0x10_6E94, 0x10_6E9C];
    pub const DAMAGE_POINTS: u32 = 0x05_188C;
    pub const SCORE_SCRATCH: u32 = 0x10_81B6;
    /// `+$12` bit 1: gives no points for its own attack class (`$0519BE`).
    pub const NO_OWN_POINTS: u8 = 1 << 1;
    /// Screen {left, right, bottom, top} and default margins.
    pub const SCREEN: (u16, u16, u16, u16) = (0, 0x140, 0x100, 0x1F0);
    pub const DEFAULT_MARGINS: u32 = 0x02_8926;
}

/// Fort of scene 4 and common helpers of its pieces (`system::fort`).
pub mod fort {
    /// Spawn record (`+$3C` of the task): byte 0 nonzero = no graphics of its
    /// own; flags (+1), X (+2), Y (+4), margin (+$0A), attributes (+$0C),
    /// graphics (+$0E) and animation script (+$10).
    pub const REC_PTR: u32 = 0x3C;
    pub const REC_NO_GFX: u32 = 0;
    pub const REC_FLAGS: u32 = 1;
    pub const REC_X: u32 = 2;
    pub const REC_Y: u32 = 4;
    pub const REC_MARGIN: u32 = 0x0A;
    pub const REC_ATTR: u32 = 0x0C;
    pub const REC_GFX: u32 = 0x0E;
    pub const REC_ANIM: u32 = 0x10;
    pub const NO_GFX: u16 = 0xFFFF;
    pub const NO_ANIM: u32 = 0xFFFF_FFFF;
    /// In missions `$0B` and `$0C` the record's X is 12 bits.
    pub const MISSION: u32 = 0x10_6ECE;
    pub const WRAPPED_MISSIONS: [u8; 2] = [0x0B, 0x0C];
    pub const X_MASK: u16 = 0x0FFF;
    /// Fields of the task.
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const ATTR: u32 = 0x38;
    pub const FLAGS: u32 = 0x12;
    pub const FLAGS2: u32 = 0x13;
    pub const FLAGS3: u32 = 0x5A;
    /// `FLAGS2`: dead (bit 0) and hit this frame (bit 3).
    pub const DEAD: u8 = 1 << 0;
    pub const HIT: u8 = 1 << 3;
    /// `FLAGS3` bit 0: sounds when hit.
    pub const HIT_SOUND_ON: u8 = 1 << 0;
    pub const ATTACK_CLASS: u32 = 0x58;
    pub const HITBOX: u32 = 0x48;
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    /// Hit box: left and right edges (+$0A, +$0C), and X of the impact in the
    /// task (+$54).
    pub const HITBOX_LEFT: u32 = 0x0A;
    pub const HITBOX_RIGHT: u32 = 0x0C;
    pub const IMPACT_X: u32 = 0x54;
    pub const HP: u32 = 0x66;
    pub const MARGIN: u32 = 0x70;
    pub const INDEX: u32 = 0x72;
    pub const BLIT: u32 = 0x74;
    pub const WRECK: u32 = 0x78;
    pub const WATCH: u32 = 0x7C;
    pub const VARIANT: u32 = 0x20;
    pub const STATE: u32 = 0x21;
    pub const STATE_GONE: u8 = 0xFF;
    /// Hit sound by attack class (5 entries, `0xFFFF` = nothing).
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const HIT_CLASSES: u16 = 5;
    pub const NO_SOUND: u16 = 0xFFFF;
    /// The fort: margin, health, hit box and states.
    pub const FORT_MARGIN: u16 = 0xC0;
    pub const FORT_HP: u16 = 0x140;
    pub const FORT_HITBOX: u32 = 0x2E_C41E;
    /// Left of this X it can no longer be hit; right of `FULL_HP_X` it regains
    /// its health.
    pub const NO_HIT_X: i16 = -0x40;
    pub const FULL_HP_X: i16 = 0xC0;
    pub const RUN: u32 = 0x08_675A;
    pub const DESTROYED: u32 = 0x08_67D4;
    /// On falling: sound, debris, attacks of the explosion and the final state.
    pub const DESTROYED_SOUND: u16 = 0x1028;
    pub const DESTROYED_DEBRIS: [u32; 3] = [0x2E_CF68, 0x2E_CF7A, 0x2E_D04A];
    pub const ATTACKS: u32 = 0x4C;
    pub const DESTROYED_ATTACKS: u32 = 0x2E_CC88;
    /// `lea $FFFF.w,a0` extends the sign: attack list = `$FFFFFFFF`.
    pub const NO_ATTACKS: u32 = 0xFFFF_FFFF;
    pub const GONE: u32 = 0x08_6854;
    /// By variant: debris, list of the next wave, trapdoor and whether that
    /// goes 16 pixels lower.
    pub const WRECKS: [u32; 5] = [0x2E_DCB0, 0x2E_DCBA, 0x2E_DCFE, 0x2E_DD0C, 0x2E_DD20];
    pub const WATCHES: [u32; 5] = [0x0E_DC8C, 0x0E_DCD2, 0x0E_DD2A, 0x0E_DDA6, 0x0E_DE22];
    pub const HATCHES: [u32; 5] = [0x08_6E4A, 0x08_6E74, 0x08_6E9E, 0x08_6EC8, 0x08_6EF2];
    pub const HATCH_DX: u16 = 0x50;
    pub const HATCH_LOW: [bool; 5] = [true, false, true, false, true];
    pub const HATCH_DY: u16 = 0x10;
    /// Pieces: casemates (four orientations) and boxes (one per variant).
    pub const PILLBOX: u32 = 0x08_686A;
    pub const PILLBOX_LOWER: u32 = 0x08_6892;
    pub const PILLBOX_RIGHT: u32 = 0x08_68A6;
    pub const PILLBOX_RIGHT_UPPER: u32 = 0x08_68BA;
    pub const CRATE: [u32; 5] = [0x08_6CD0, 0x08_6CE4, 0x08_6CF8, 0x08_6D0C, 0x08_6D20];
    /// Piece: routine, X and Y offset from the fort, attributes, drawing table
    /// and list of the next wave.
    pub type Piece = (u32, u16, u16, Option<u16>, u32, Option<u32>);
    /// Trapdoor: margin by variant (5 and 6 place themselves from their
    /// record), lists of the waves, timer and waits, opening and closing
    /// animation tables (by variant, `NO_ANIM` = none) and states.
    pub const HATCH_MARGIN: [u16; 7] = [0x30, 0x30, 0x30, 0x20, 0x20, 0x30, 0x30];
    pub const HATCH_WATCHES: [u32; 7] = [0x0E_DE9E, 0x0E_DEDA, 0x0E_DEFA, 0x0E_DF1A, 0x0E_DF52, 0x0E_DF72, 0x0E_DFAA];
    pub const HATCH_FINAL_WATCHES: [u32; 5] = [0x0E_DCB2, 0x0E_DD0A, 0x0E_DD86, 0x0E_DE02, 0x0E_DE7E];
    pub const FINAL_WATCH: u32 = 0x8C;
    pub const TIMER: u32 = 0x72;
    pub const WATCH_FLAG: u16 = 0x82;
    pub const WATCH_FLAG_BYTE: u32 = 0x82;
    pub const CLOSED_FRAMES: u16 = 0x5A;
    pub const TROOPS_FRAMES: u16 = 0x28;
    pub const OPEN_FRAMES: u16 = 0x50;
    pub const OPEN_ANIMS: u32 = 0x2E_BFAE;
    pub const CLOSE_ANIMS: u32 = 0x2E_BFCA;
    /// `STATE` = 1: trapdoor of a fort (opens fully when that falls).
    pub const IN_FORT: u8 = 1;
    pub const WAIT_CLOSED: u32 = 0x08_6F64;
    pub const WAIT_CLOSED_RUN: u32 = 0x08_6F70;
    pub const OPENING: u32 = 0x08_6FB4;
    pub const OPENING_RUN: u32 = 0x08_6FDC;
    pub const SPAWN_TROOPS: u32 = 0x08_7004;
    pub const SPAWN_TROOPS_RUN: u32 = 0x08_7024;
    pub const WAIT_OPEN: u32 = 0x08_7068;
    pub const WAIT_OPEN_RUN: u32 = 0x08_7074;
    pub const CLOSING: u32 = 0x08_70B8;
    pub const CLOSING_RUN: u32 = 0x08_70E0;
    pub const FINAL_OPEN: u32 = 0x08_7108;
    pub const FINAL_SPAWN: u32 = 0x08_7130;
    /// Boxes: graphics by variant, health, full zoom, blinking hit box (active
    /// 1 out of every 4 frames; table by variant) and health on the previous
    /// frame (to pass the damage on to the fort).
    pub const CRATE_GFX: [u16; 5] = [0xE7, 0xE8, 0xE9, 0xEA, 0xEB];
    pub const CRATE_HP: u16 = 0x14;
    pub const SHRINK_Y: u32 = 0x32;
    pub const SHRINK_X: u32 = 0x33;
    pub const FLIP: u32 = 0x3A;
    pub const FULL_SIZE: u8 = 0xFF;
    pub const CRATE_RUN: u32 = 0x08_6D58;
    pub const CRATE_BURST: u32 = 0x08_6DB4;
    /// On bursting: points, sound, script by variant (`NO_ANIM` = none), loop
    /// and explosion left when the script ends.
    pub const CRATE_POINTS: u32 = 0x100;
    pub const CRATE_SND_BURST: u16 = 0x1039;
    pub const CRATE_BURST_SCRIPTS: u32 = 0x2E_B6BA;
    pub const CRATE_BURST_RUN: u32 = 0x08_6DF2;
    pub const CRATE_BOOM: u32 = 0x07_808A;
    // Breakable objects of the fort (A, B, C) and the sign. Original:
    // `Prop_Breakable_A_08716a` … `Prop_Signboard_0872fa`.
    pub const PROP_MARGIN: u16 = 0x20;
    pub const PROP_HITBOX: u32 = 0x2E_C726;
    pub const PROP_RUN: [u32; 3] = [0x08_718A, 0x08_721A, 0x08_72A0];
    /// Sound on breaking (only A).
    pub const PROP_SND_BREAK: u16 = 0x10A6;
    pub const PROP_SMOKE: u32 = 0x2E_D0AE;
    /// Drawing commands of each one's wreckage.
    pub const PROP_WRECK: [&[u32]; 3] = [&[0x2E_D878, 0x2E_D864], &[0x2E_D968, 0x2E_D97C], &[0x2E_DA6C]];
    pub const SIGN_SCRIPT: u32 = 0x2E_BFE6;
    pub const SIGN_HIT_SCRIPT: u32 = 0x2E_BFFC;
    pub const SIGN_SND_HIT: u16 = 0x10A9;
    pub const SIGN_HP: u16 = 0x7FFF;
    pub const SIGN_RUN: u32 = 0x08_731C;
    /// Wall of 13 boxes: routine of each piece and offset from the spawn point.
    pub const WALL_PIECES: [(u32, u16, u16); 13] = [
        (0x08_74BA, 0xFFF0, 0x40),
        (0x08_74EA, 0x10, 0xA0),
        (0x08_751C, 0x50, 0xA0),
        (0x08_754E, 0x80, 0xA0),
        (0x08_7580, 0x10, 0x80),
        (0x08_75B0, 0x60, 0x80),
        (0x08_75E0, 0x50, 0x50),
        (0x08_7610, 0, 0),
        (0x08_7640, 0x20, 0),
        (0x08_7670, 0x40, 0),
        (0x08_76A0, 0x60, 0),
        (0x08_76D0, 0x80, 0),
        (0x08_7700, 0xA0, 0),
    ];
    /// By piece: ruin it paints, list of the wave it releases (or none), hit
    /// box and smoke.
    pub const WALL_DATA: [(u32, u32, u32, u32); 13] = [
        (0x2E_D990, NO_LIST, 0x2E_C822, 0x2E_CFDE),
        (0x2E_D9A4, 0x0E_DFE2, 0x2E_C876, 0x2E_CFF0),
        (0x2E_D9B8, 0x0E_E002, 0x2E_C822, 0x2E_CFDE),
        (0x2E_D9CC, 0x0E_E022, 0x2E_C822, 0x2E_CFDE),
        (0x2E_DA80, NO_LIST, 0x2E_C8CA, 0x2E_D002),
        (0x2E_DA94, NO_LIST, 0x2E_C8CA, 0x2E_D002),
        (0x2E_D9E0, NO_LIST, 0x2E_C91E, 0x2E_D014),
        (0x2E_D9F4, NO_LIST, 0x2E_C972, 0x2E_D026),
        (0x2E_DA08, NO_LIST, 0x2E_C9C6, 0x2E_D038),
        (0x2E_DA1C, NO_LIST, 0x2E_C9C6, 0x2E_D038),
        (0x2E_DA30, NO_LIST, 0x2E_C9C6, 0x2E_D038),
        (0x2E_DA44, NO_LIST, 0x2E_C9C6, 0x2E_D038),
        (0x2E_DA58, NO_LIST, 0x2E_C9C6, 0x2E_D038),
    ];
    pub const NO_LIST: u32 = 0xFFFF_FFFF;
    pub const WALL_SMOKE: u32 = 0x88;
    pub const WALL_MARGIN: u16 = 0x30;
    pub const WALL_HP: u16 = 0x14;
    pub const WALL_RUN: u32 = 0x08_7748;
    pub const WALL_SND_BREAK: u16 = 0x1027;
    pub const PULSE_HITBOXES: u32 = 0x2E_C712;
    pub const PULSE_MASK: u16 = 3;
    pub const PULSE_HITBOX: u32 = 0x84;
    pub const LAST_HP: u32 = 0x80;
    pub const PIECES: [&[Piece]; 5] = [
        &[
            (PILLBOX_RIGHT, 0x28, 0x50, Some(0x60), 0x2E_D738, Some(0x0E_E066)),
            (PILLBOX, 0x68, 0x50, Some(0x60), 0x2E_D74C, Some(0x0E_E07C)),
            (PILLBOX_RIGHT, 0xA8, 0x50, Some(0x60), 0x2E_D760, Some(0x0E_E092)),
            (CRATE[0], 0x30, 0x08, None, 0x2E_D774, None),
            (CRATE[0], 0xA8, 0x08, None, 0x2E_D788, None),
        ],
        &[
            (PILLBOX_RIGHT, 0x28, 0x40, Some(0x70), 0x2E_D79C, Some(0x0E_E0A8)),
            (PILLBOX, 0x68, 0x40, Some(0x70), 0x2E_D7B0, Some(0x0E_E0BE)),
            (PILLBOX_RIGHT, 0xA8, 0x40, Some(0x70), 0x2E_D7C4, Some(0x0E_E0D4)),
            (CRATE[1], 0x28, 0x00, None, 0x2E_D7D8, None),
            (CRATE[1], 0xA0, 0x00, None, 0x2E_D7EC, None),
        ],
        &[
            (PILLBOX_RIGHT_UPPER, 0x28, 0x50, Some(0x60), 0x2E_D800, Some(0x0E_E0EA)),
            (PILLBOX_RIGHT_UPPER, 0x68, 0x50, Some(0x60), 0x2E_D814, Some(0x0E_E100)),
            (PILLBOX_RIGHT_UPPER, 0xA8, 0x50, Some(0x60), 0x2E_D828, Some(0x0E_E116)),
            (CRATE[2], 0x28, 0x08, None, 0x2E_D83C, None),
            (CRATE[2], 0xA0, 0x08, None, 0x2E_D850, None),
        ],
        &[
            (PILLBOX_LOWER, 0x18, 0x40, Some(0x70), 0x2E_D88C, Some(0x0E_E12C)),
            (PILLBOX_RIGHT, 0x48, 0x40, Some(0x70), 0x2E_D8A0, Some(0x0E_E130)),
            (PILLBOX_RIGHT, 0x78, 0x40, Some(0x70), 0x2E_D8B4, Some(0x0E_E146)),
            (PILLBOX_RIGHT, 0xA8, 0x40, Some(0x70), 0x2E_D8C8, Some(0x0E_E15C)),
            (CRATE[3], 0x28, 0x08, None, 0x2E_D8DC, None),
            (CRATE[3], 0xA0, 0x08, None, 0x2E_D8F0, None),
        ],
        &[
            (PILLBOX_RIGHT_UPPER, 0x28, 0x50, Some(0x60), 0x2E_D904, Some(0x0E_E172)),
            (PILLBOX_RIGHT_UPPER, 0x68, 0x50, Some(0x60), 0x2E_D918, Some(0x0E_E188)),
            (PILLBOX_RIGHT_UPPER, 0xA8, 0x50, Some(0x60), 0x2E_D92C, Some(0x0E_E19E)),
            (CRATE[4], 0x28, 0x00, None, 0x2E_D940, None),
            (CRATE[4], 0x98, 0x00, None, 0x2E_D954, None),
        ],
    ];
    /// Casemates: graphic and initial state by variant (`STATE`: script row in
    /// the high nibble, bit 0 = crumbles), health, attributes, script table (3
    /// per row), health thresholds of each state and the next one, sounds,
    /// points, cells it clears, explosion, smoke, the piece that falls and the
    /// mark that one sets at the end.
    pub const PILLBOX_INITS: [(u16, u8); 6] = [(0xE3, 0x00), (0xE4, 0x30), (0xE3, 0x60), (0xE3, 0x01), (0xE4, 0x31), (0xE3, 0x61)];
    pub const PILLBOX_ENTRIES: [u32; 6] = [0x08_686A, 0x08_687E, 0x08_6892, 0x08_68A6, 0x08_68BA, 0x08_68CE];
    pub const PILLBOX_HP: u16 = 0x28;
    pub const PILLBOX_ATTR: u16 = 0x8000;
    pub const SLOT: u32 = 0x44;
    pub const PILLBOX_SCRIPTS: u32 = 0x2E_B2C0;
    pub const PILLBOX_RUN: u32 = 0x08_6944;
    pub const PILLBOX_DAMAGED1: u32 = 0x08_69A4;
    pub const PILLBOX_DAMAGED1_RUN: u32 = 0x08_69D0;
    pub const PILLBOX_DAMAGED2: u32 = 0x08_6A30;
    pub const PILLBOX_DAMAGED2_RUN: u32 = 0x08_6A5C;
    pub const PILLBOX_CRITICAL: u32 = 0x08_6ABC;
    pub const PILLBOX_CRITICAL_RUN: u32 = 0x08_6AC2;
    pub const PILLBOX_COLLAPSE: u32 = 0x08_6BA4;
    pub const PILLBOX_COLLAPSE_RUN: u32 = 0x08_6BBA;
    pub const PILLBOX_FRAGMENT: u32 = 0x08_6C62;
    pub const PILLBOX_FRAGMENT_RUN: u32 = 0x08_6C9C;
    pub const PILLBOX_THRESHOLDS: [i16; 3] = [0x1E, 0x1A, 0x0D];
    pub const PILLBOX_NEXT: [u32; 3] = [PILLBOX_DAMAGED1, PILLBOX_DAMAGED2, PILLBOX_CRITICAL];
    pub const PILLBOX_SND_HIT: u16 = 0x108D;
    pub const PILLBOX_SND_DOWN: u16 = 0x102F;
    pub const PILLBOX_SND_COLLAPSE: u16 = 0x102C;
    pub const PILLBOX_POINTS: u32 = 0x100;
    pub const PILLBOX_CELLS: u32 = 0x2E_DD48;
    pub const PILLBOX_BOOM: u32 = 0x07_8066;
    pub const PILLBOX_BOOM_DY: u16 = 0x10;
    pub const PILLBOX_SMOKE: u32 = 0x2E_D05C;
    pub const PILLBOX_COLLAPSES: u8 = 1;
    pub const PILLBOX_FALLEN: u8 = 0x0F;
    pub const NO_WATCH: u32 = 0xFFFF_FFFF;
    pub const FRAGMENT_GFX: u16 = 0x6C;
    pub const FRAGMENT_DY: u16 = 8;
    pub const FRAGMENT_SCRIPT: u32 = 0x2E_B2E4;
    /// Ruin of the fort painted on the layer when it falls, by variant
    /// (`VARIANT`), and the loose pieces of ruin painted by other pieces (one
    /// per routine, from `$088B3E` onwards).
    pub const WRECK_BLITS: [&[u32]; 5] = [
        &[0x2E_DAA8, 0x2E_DABC, 0x2E_DAD0, 0x2E_DAE4],
        &[0x2E_DAF8, 0x2E_DB0C, 0x2E_DB20],
        &[0x2E_DB34, 0x2E_DB48, 0x2E_DB5C, 0x2E_DB70],
        &[0x2E_DB84, 0x2E_DB98, 0x2E_DBAC],
        &[0x2E_DBC0, 0x2E_DBD4, 0x2E_DBE8, 0x2E_DBFC],
    ];
    pub const PIECE_BLITS: [u32; 75] = [
        0x2E_D1FC, 0x2E_D210, 0x2E_D224, 0x2E_D238, 0x2E_D24C, 0x2E_D260,
        0x2E_D274, 0x2E_D288, 0x2E_D29C, 0x2E_D2B0, 0x2E_D2C4, 0x2E_D2D8,
        0x2E_D2EC, 0x2E_D300, 0x2E_D314, 0x2E_D328, 0x2E_D33C, 0x2E_D350,
        0x2E_D364, 0x2E_D378, 0x2E_D38C, 0x2E_D3A0, 0x2E_D3B4, 0x2E_D3C8,
        0x2E_D3DC, 0x2E_D3F0, 0x2E_D404, 0x2E_D418, 0x2E_D42C, 0x2E_D440,
        0x2E_D454, 0x2E_D468, 0x2E_D47C, 0x2E_D490, 0x2E_D4A4, 0x2E_D4B8,
        0x2E_D4CC, 0x2E_D4E0, 0x2E_D4F4, 0x2E_D508, 0x2E_D51C, 0x2E_D530,
        0x2E_D544, 0x2E_D558, 0x2E_D56C, 0x2E_D580, 0x2E_D594, 0x2E_D5A8,
        0x2E_D5BC, 0x2E_D5D0, 0x2E_D5E4, 0x2E_D5F8, 0x2E_D60C, 0x2E_D620,
        0x2E_D634, 0x2E_D648, 0x2E_D65C, 0x2E_D670, 0x2E_D684, 0x2E_D698,
        0x2E_D6AC, 0x2E_D6C0, 0x2E_D6D4, 0x2E_D6E8, 0x2E_D6FC, 0x2E_D710,
        0x2E_D724, 0x2E_DC9C, 0x2E_DC10, 0x2E_DC24, 0x2E_DC38, 0x2E_DC4C,
        0x2E_DC60, 0x2E_DC74, 0x2E_DC88,
    ];
}

/// "GO" indicator (`system::go_arrow`).
pub mod go_arrow {
    pub const CELL: u32 = 0x22;
    pub const ARROW_CELL: u16 = 0x7408;
    pub const LAST_PROGRESS: u32 = 0x70;
    pub const QUIET: u32 = 0x30;
    pub const QUIET_FRAMES: u16 = 0x78;
    pub const PROGRESS: u32 = 0x10_6F5C;
    pub const ENEMIES: [u32; 2] = [0x10_6E88, 0x10_6E8A];
    pub const SCENE_LOADED: u32 = 0x10_6ED3;
    /// Blinks left and how many are done.
    pub const BLINKS: u32 = 0x10_E2EF;
    pub const BLINK_COUNT: u8 = 2;
    pub const VARIANT: u32 = 0x10_E2EE;
    pub const ANIMS: [u32; 3] = [0x2F_3574, 0x2F_35FE, 0x2F_3688];
    pub const SOUND: u16 = 0x10D5;
    pub const RUN: u32 = 0x08_C880;
    pub const PLAY: u32 = 0x08_C8FA;
    pub const PLAY_RUN: u32 = 0x08_C90E;
}

/// Autopilot of the guided stretches (`system::autopilot`).
pub mod autopilot {
    /// Requested stretch (0 = none, 1–4) and script of each (−1 = none).
    pub const LEVEL: u32 = 0x10_E39C;
    pub const SCRIPTS: u32 = 0x2D_F442;
    /// Bytes of a synthetic pad: before, now, just pressed and another.
    pub const PAD_BEFORE: u32 = 1;
    pub const PAD_NOW: u32 = 2;
    pub const PAD_PRESSED: u32 = 3;
    pub const PAD_EXTRA: u32 = 4;
    /// On starting a stretch the real input is ignored for 2 frames.
    pub const HOLDOFF: u8 = 2;
    /// Players invulnerable during the stretch.
    pub const SHIELD: u32 = 0x45;
    pub const SHIELD_ON: u8 = 2;
    pub const RUN: u32 = 0x07_92F0;
    /// Scripts of each stretch: stopping and loops.
    pub const STOP: u32 = 0x07_9326;
    pub const LEVEL4_LOOP: u32 = 0x07_938C;
    pub const LEVEL3_LOOP: u32 = 0x07_9490;
    pub const LEVEL1_LOOP: u32 = 0x07_94B0;
    pub const LEVEL2_LOOP: u32 = 0x07_9594;
    /// Buttons of the synthetic pad.
    pub const RIGHT: u8 = 8;
    pub const LEFT: u8 = 4;
    pub const JUMP: u8 = 1;
    /// Position of the player.
    pub const POS: [u32; 2] = [0x22, 0x24];
    /// Stretch 4: frames of advance once the camera is fixed (`+$70`), and X
    /// walked to.
    pub const TIMER: u32 = 0x70;
    pub const LEVEL4_TIME: u16 = 0x14;
    pub const LEVEL4_X: i16 = 0xC0;
    pub const CAMERA_PUSH: u32 = 0x10_6F5E;
    /// Stretch 1: X band where each player stops.
    pub const LEVEL1_BAND: [(i16, i16); 2] = [(0x78, 0x88), (0x40, 0x50)];
    /// Stretch 2: frames backwards (`+$72`), unused value of `+$70`, jump
    /// already made by player (`+$80`, `+$81`), passing entity (`+$5C`) and
    /// point looked at ahead and the tile that leaves it free.
    pub const BACK_TIMER: u32 = 0x72;
    pub const LEVEL2_BACK: u16 = 0x14;
    pub const LEVEL2_UNUSED: u16 = 0x12C;
    pub const JUMPED: [u32; 2] = [0x80, 0x81];
    pub const PASS: u32 = 0x5C;
    pub const AHEAD: (u16, u16) = (0x18, 8);
    pub const CLEAR_TILE: u8 = 0x40;
}

/// Soldados rasos (`system::grunt`).
pub mod grunt {
    /// Position, fraction, speed and acceleration (X, Y).
    pub const POS: [u32; 2] = [0x22, 0x24];
    pub const SUB: [u32; 2] = [0x26, 0x27];
    pub const VEL: [u32; 2] = [0x28, 0x2A];
    pub const ACC: [u32; 2] = [0x2C, 0x2E];
    /// Spawn parameters (`+$98` facing, `+$99` speed or delay, `+$9A` type),
    /// drawing orientation and attributes.
    pub const PARAM_A: u32 = 0x98;
    pub const PARAM_B: u32 = 0x99;
    pub const KIND: u32 = 0x9A;
    pub const FACING: u32 = 0x3A;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_SOLDIER: u16 = 0x8018;
    pub const ATTR_HOPPER: u16 = 0xD000;
    /// Otherwise, `bclr`, `jsr $02ABCC` (which always says no) and `bcc`.
    pub const TIMER: u32 = 0x70;
    pub const TRIGGER: u32 = 0x72;
    pub const SCROLL: u32 = 0x10_6F50;
    /// Graphics by type.
    pub const KIND_GFX_BASE: u16 = 0xFA;
    pub const GFX_A: [u16; 3] = [0x14A, 0xF6, 0x13D];
    pub const GFX_B: [u16; 2] = [0x149, 0xF7];
    /// Template 162 (jumps up and down): graphic, animations, accelerations,
    /// duration (8 + 0..7 frames), limits and states.
    pub const HOPPER_GFX: u16 = 0xF8;
    /// Template 158: waits for the scroll and changes script. Sentry
    /// (`Sentry_*`): parameters, position, graphic, script, step and states.
    pub const SENTRY_PARAMS: (u8, u8, u8) = (1, 0x20, 0x14);
    pub const SENTRY_POS: (u16, u16) = (0x40, 0x180);
    pub const SENTRY_GFX: u16 = 0xFE;
    pub const SENTRY_ANIM: u32 = 0x2F_3E9E;
    pub const SENTRY_STEP: u16 = 0x48;
    pub const SENTRY_RUN: u32 = 0x08_E252;
    pub const SENTRY_WAIT: u32 = 0x08_E288;
    pub const FLAGS_12: u32 = 0x12;
    pub const T158_ANIMS: [u32; 2] = [0x2F_3AF0, 0x2F_3AFC];
    pub const T158_WAIT: u32 = 0x08_DA04;
    pub const T158_LOOP: u32 = 0x08_DA1E;
    /// Template 157: like 158 with other scripts.
    pub const T157_ANIMS: [u32; 2] = [0x2F_3AB4, 0x2F_3AC0];
    pub const T157_WAIT: u32 = 0x08_D9B6;
    pub const T157_LOOP: u32 = 0x08_D9D0;
    /// Carrier (`Grunt_Carrier_*`): scripts on waiting and on releasing,
    /// release signal (`+$5C`, set by another) and the released soldier:
    /// attributes, `+$99`, Y acceleration, Y offset and script.
    pub const CARRIER_ANIMS: [u32; 2] = [0x2F_3B2C, 0x2F_3B70];
    pub const CARRIER_DROP_FLAG: u32 = 0x5C;
    pub const CARRIER_WAIT: u32 = 0x08_DA72;
    pub const CARRIER_DROP: u32 = 0x08_DA9E;
    pub const CARRIER_LOOP: u32 = 0x08_DAD0;
    pub const DROPPED: u32 = 0x08_DAE2;
    pub const DROPPED_PARAM_B: u8 = 0x30;
    pub const DROPPED_ATTR: u16 = 0xC000;
    pub const DROPPED_ATTR_MASK: u16 = 0xFFE3;
    pub const DROPPED_ATTR_BITS: u16 = 0x1C;
    pub const DROPPED_ACC_Y: u16 = 0x10;
    pub const DROPPED_DY: u16 = 0x20;
    pub const DROPPED_ANIM: u32 = 0x2F_3C04;
    pub const DROPPED_LOOP: u32 = 0x08_DB22;
    /// Template 153: runs in a straight line; script by `+$99` bits 4–6
    /// (`$FFFFFFFF` = unchanged).
    pub const T153_RUN: u32 = 0x08_DF72;
    pub const DIR_ANIMS: u32 = 0x2F_3CDC;
    pub const NO_ANIM: u32 = 0xFFFF_FFFF;
    /// Splinters (`Shard_*`): scripts on leaving and on falling by variant,
    /// graphic, reference Y (`+$5C`) and states.
    pub const SHARD_ANIMS: [u32; 3] = [0x2F_40C6, 0x2F_40F2, 0x2F_411E];
    pub const SHARD_LAND_ANIMS: [u32; 3] = [0x2F_40D2, 0x2F_40FE, 0x2F_412A];
    pub const SHARD_KIND: u32 = 0x74;
    pub const SHARD_GFX: u16 = 0xAD;
    pub const SHARD_FLOOR: u32 = 0x5C;
    pub const SHARD_RAND: u16 = 0x1F;
    pub const SHARD_ACC_BASE: u16 = 0x30;
    pub const SHARD_FLY: u32 = 0x08_EF18;
    pub const SHARD_LAND: u32 = 0x08_EF40;
    pub const SHARD_LAND_LOOP: u32 = 0x08_EF94;
    pub const HOP_DOWN_ANIM: u32 = 0x2F_3C84;
    pub const HOP_UP_ANIM: u32 = 0x2F_3CB4;
    pub const HOP_DOWN_ACC: u16 = 0x0E;
    pub const HOP_UP_ACC: u16 = 0xFFF2;
    pub const HOP_FRAMES: u16 = 8;
    pub const HOP_RANDOM: u16 = 7;
    pub const HOP_BOTTOM: i16 = 0x1D0;
    pub const HOP_TOP: i16 = 0x160;
    pub const HOP_DOWN: u32 = 0x08_DB7A;
    pub const HOP_DOWN_RUN: u32 = 0x08_DBA6;
    pub const HOP_UP: u32 = 0x08_DBE2;
    pub const HOP_UP_RUN: u32 = 0x08_DC0E;
    /// Soldier that waits and picks at random (templates `Grunt_Rand_*` and
    /// that of the standing one): initial position, animations, distance to the
    /// player that makes him jump, table of random states and states.
    pub const RAND_START: (u16, u16) = (0x40, 0x150);
    pub const A_STAND: u32 = 0x2F_3C58;
    pub const A_STAND2: u32 = 0x2F_3C64;
    pub const A_WALK: u32 = 0x2F_3C10;
    pub const NEAR_X: u16 = 0x60;
    pub const RAND_STATES: u32 = 0x2F_3712;
    pub const WALK_VEL: u16 = 0x80;
    /// Second variant (entries 4–7 of `RAND_STATES`, template 155): position,
    /// parameters, scripts (still, looking, walking), speed on running off
    /// (`+$99` = $20 + 0..15) and states.
    pub const RAND2_STATES: u32 = 0x2F_3722;
    pub const RAND2_START: (u16, u16) = (0x80, 0x150);
    pub const RAND2_PARAMS: (u8, u8, u8) = (1, 8, 2);
    pub const A2_STAND: u32 = 0x2F_3E4A;
    pub const A2_STAND2: u32 = 0x2F_3E56;
    pub const A2_WALK: u32 = 0x2F_3E0C;
    pub const FLEE_SPEED: (u8, u16) = (0x20, 0xF);
    pub const RAND2_STAND: u32 = 0x08_DFB8;
    pub const RAND2_STAND_LOOP: u32 = 0x08_DFCA;
    pub const RAND2_STAND2_LOOP: u32 = 0x08_E03C;
    pub const RAND2_WALK_LOOP: u32 = 0x08_E072;
    pub const RAND2_RUN: u32 = 0x08_E10C;
    /// Runner (`Grunt_Runner_08dee0`, templates 165/166): position, parameters,
    /// graphic, script and loop.
    pub const RUNNER_START: (u16, u16) = (0x60, 0x150);
    pub const RUNNER_PARAMS: (u8, u8) = (1, 0x10);
    pub const RUNNER_GFX: u16 = 0xF9;
    pub const RUNNER_ANIM: u32 = 0x2F_3CC0;
    pub const RUNNER_LOOP: u32 = 0x08_DF34;
    /// Return of the loops' `jsr $08EFB0` (left on the stack on removal).
    pub const RUNNER_CULL_RET: u32 = 0x08_DF42;
    pub const T180_CULL_RET: u32 = 0x08_E2FA;
    /// Template 160: waits for the scroll and changes script.
    pub const T160_GFX: u16 = 0xFD;
    pub const T160_ANIMS: [u32; 2] = [0x2F_3E86, 0x2F_3E92];
    pub const T160_LOOP: u32 = 0x08_E1C4;
    pub const T160_RUN: u32 = 0x08_E1DE;
    /// Template 180: one script and is removed.
    pub const T180_GFX: u16 = 0x124;
    pub const T180_ANIM: u32 = 0x2F_3F4C;
    pub const T180_RUN: u32 = 0x08_E2F0;
    /// Swinger (`Swinger_*`, template 181): graphic, scripts (swing, way back,
    /// turn), acceleration, speed limit (`+$74`), pause and states.
    pub const SWING_GFX: u16 = 0x125;
    pub const SWING_ANIMS: [u32; 3] = [0x2F_3FC6, 0x2F_3FE2, 0x2F_3FEE];
    pub const SWING_ACC: u16 = 8;
    pub const SWING_TOP: u32 = 0x74;
    pub const SWING_PAUSE_RAND: u16 = 7;
    pub const SWING_BACK_FRAMES: u16 = 0xC;
    pub const SWING: u32 = 0x08_E334;
    pub const SWING_LOOP: u32 = 0x08_E368;
    pub const SWING_PAUSE: u32 = 0x08_E3C4;
    pub const SWING_PAUSE_LOOP: u32 = 0x08_E3D8;
    pub const SWING_BACK: u32 = 0x08_E40E;
    pub const SWING_BACK_LOOP: u32 = 0x08_E436;
    pub const SWING_TURN: u32 = 0x08_E4A2;
    pub const SWING_TURN_LOOP: u32 = 0x08_E4B4;
    /// "No palette of its own" attributes and bit of `+$12` of those that use
    /// them.
    pub const ATTR_NONE: u16 = 0xFFFF;
    pub const FLAGS_12_BIT: u8 = 1 << 6;
    /// `+$99`/`+$98` of the standing one.
    pub const STANDING_PARAMS: (u8, u8) = (8, 1);
    pub const RAND_STAND: u32 = 0x08_DC94;
    pub const RAND_STAND_LOOP: u32 = 0x08_DCA6;
    pub const RAND_STAND2_LOOP: u32 = 0x08_DD0C;
    pub const RAND_WALK_LOOP: u32 = 0x08_DD5E;
    pub const STANDING_WAIT: u32 = 0x08_DE8C;
    pub const STANDING_LOOP: u32 = 0x08_DE9E;
    /// Jump on being hit: goes down 4 pixels, flies for 30 + 0..15 frames at
    /// angle $10 + 0..31 and speed $200 + 0..255; then falls bouncing.
    pub const HIT_DROP: u16 = 4;
    pub const HIT_FRAMES: (u16, u16) = (0x1E, 0xF);
    pub const HIT_ANGLE: (u16, u16) = (0x10, 0x1F);
    pub const HIT_SPEED: (u16, u16) = (0x200, 0xFF);
    pub const ANGLE: u32 = 0x34;
    pub const SPEED: u32 = 0x36;
    pub const HIT: u32 = 0x08_DD7E;
    pub const HIT_ANGLE_STATE: u32 = 0x08_DDB0;
    pub const HIT_LAUNCH: u32 = 0x08_DDDA;
    pub const HIT_FLY: u32 = 0x08_DE2A;
}

/// Simple critters of the scenes (`system::critters`): the one that goes up and
/// down (template 182), the one that jumps (183) and the one that runs (184).
pub mod critters {
    pub const ATTR: u32 = 0x38;
    pub const ATTR_BOBBER: u16 = 0xC000;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_Y: u32 = 0x2E;
    pub const TIMER: u32 = 0x70;
    /// Goes up and down: graphic, animation, acceleration, duration (6 + 0..7),
    /// limits and states.
    pub const BOBBER_GFX: u16 = 0x12A;
    pub const BOBBER_ANIM: u32 = 0x2F_4036;
    pub const BOBBER_ACC: u16 = 4;
    pub const BOBBER_FRAMES: u16 = 6;
    pub const BOBBER_BOTTOM: i16 = 0x1D0;
    pub const BOBBER_TOP: i16 = 0x160;
    pub const BOBBER_DOWN: u32 = 0x08_E4FE;
    pub const BOBBER_DOWN_RUN: u32 = 0x08_E52A;
    pub const BOBBER_UP: u32 = 0x08_E566;
    pub const BOBBER_UP_RUN: u32 = 0x08_E592;
    /// Jumps: graphic, animations (wait, jump, fall), speed and acceleration of
    /// the wait, wait (12 + 0..15), jump (−$40 − 0..63, acceleration 4, 11
    /// frames) and states.
    pub const LEAPER_GFX: u16 = 0x124;
    pub const LEAPER_ANIM: [u32; 3] = [0x2F_4072, 0x2F_407E, 0x2F_408A];
    pub const LEAPER_WAIT_VEL: u16 = 0xFD00;
    pub const LEAPER_WAIT_ACC: u16 = 0x10;
    pub const LEAPER_WAIT: (u16, u16) = (0xC, 0xF);
    pub const LEAPER_RISE: u16 = 0x40;
    pub const LEAPER_JUMP: (u16, u16, u16) = (0x40, 0x3F, 4);
    pub const LEAPER_JUMP_FRAMES: u16 = 0xB;
    pub const LEAPER_WAIT_RUN: u32 = 0x08_E622;
    pub const LEAPER_HOP: u32 = 0x08_E65C;
    pub const LEAPER_HOP_RUN: u32 = 0x08_E68E;
    pub const LEAPER_FALL: u32 = 0x08_E6B8;
    pub const LEAPER_FALL_RUN: u32 = 0x08_E6CA;
    /// Runs: graphic, animation and state.
    pub const RUNNER_GFX: u16 = 0x128;
    pub const RUNNER_ANIM: u32 = 0x2F_4096;
    pub const RUNNER_RUN: u32 = 0x08_E716;
    /// X band of the screen where it stays alive (once seen).
    pub const SEEN: u8 = 1 << 7;
    pub const FLAGS2: u32 = 0x13;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VIEW_X: (i16, i16) = (0, 0x140);
    /// Left edge of the wide variant (`$08D1E8`).
    pub const VIEW_X_WIDE: i16 = -0x20;
    pub const VIEW_Y: (i16, i16) = (0x100, 0x1F0);
}

/// Ground objects and out-of-view test (`system::items`). Charging guard
/// soldier (Charger) and skirmisher
/// (`asm/enemies/soldiers/charger_states_04290c.s`).
pub mod charger {
    pub const X: u32 = 0x22;
    pub const VEL_X: u32 = 0x28;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const ON_HIT: u32 = 0x4C;
    pub const ANIM_SLOT: u32 = 0x5C;
    /// Home column and radius (in the world), attack timer, on ground mark,
    /// anger, deferred continuation and target.
    pub const HOME: u32 = 0x70;
    pub const RADIUS: u32 = 0x72;
    pub const TIMER: u32 = 0x74;
    pub const GROUNDED: u32 = 0x75;
    pub const ANGRY: u32 = 0x76;
    pub const RESUME: u32 = 0x78;
    pub const TARGET: u32 = 0x7C;
    /// Template parameters: radius (columns of 8), hits left, base of the
    /// timer, reload, type of hit and gait.
    pub const P_RADIUS: u32 = 0x98;
    pub const STRIKES: u32 = 0x99;
    pub const P_TIMER: u32 = 0x9A;
    pub const P_RELOAD: u32 = 0x9B;
    pub const STRIKE_KIND: u32 = 0x9C;
    pub const GAIT: u32 = 0x9D;
    /// The skirmisher stores the on ground mark here.
    pub const SK_GROUNDED: u32 = 0x70;
    pub const GFX: u16 = 0xE;
    pub const PRIORITY: u16 = 0x8000;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const ATTR_SET: u16 = 0x18;
    pub const SHADOW: u32 = 0x07_76E2;
    pub const TIMER_TABLE: u32 = 0x2B_74EC;
    pub const RELOAD_TABLE: u32 = 0x2B_746A;
    pub const SPEED_TABLE: u32 = 0x2B_75D0;
    pub const SK_SPEED_TABLE: u32 = 0x2B_76B4;
    pub const SCREEN_MID: i16 = 0xA0;
    pub const WALK_SPEED: u16 = 0x100;
    pub const WINDUP_KIND: u8 = 4;
    pub const HURT_HANDLER: u32 = 0x05_7494;
    pub const MARGINS: u32 = 0x28_838C;
    /// Sprite scripts.
    pub const S_WALK_A: u32 = 0x04_27FA;
    pub const S_WALK_B: u32 = 0x04_287E;
    pub const S_WALK_FAST: u32 = 0x29_B744;
    pub const S_IDLE: u32 = 0x29_B816;
    pub const S_IDLE_ANGRY: u32 = 0x2B_5C10;
    pub const S_HURT: u32 = 0x2B_70D2;
    pub const S_STRIKES: [u32; 5] = [0x29_BA70, 0x29_B9CE, 0x29_BBEC, 0x29_BC64, 0x29_BB4C];
    pub const STRIKE0_SLOT: u8 = 5;
    pub const S_WINDUP_A: u32 = 0x29_BD84;
    pub const S_WINDUP_B: u32 = 0x29_B956;
    /// Estados.
    pub const IDLE: u32 = 0x04_2ACC;
    pub const IDLE_LOOP: u32 = 0x04_2B00;
    pub const WALK_A: u32 = 0x04_2A44;
    pub const WALK_B: u32 = 0x04_2A56;
    pub const WALK_FAST: u32 = 0x04_2A6E;
    pub const WALK_LOOP: u32 = 0x04_2A9C;
    pub const HURT: u32 = 0x04_2B5C;
    pub const HURT_LOOP: u32 = 0x04_2B88;
    pub const ATTACK: u32 = 0x04_2BA6;
    pub const ATTACK_ANIM: u32 = 0x04_2BE6;
    pub const ATTACK_LOOP: u32 = 0x04_2C6C;
    pub const ATTACK_EXIT: u32 = 0x04_2CB0;
    pub const WINDUP_A: u32 = 0x04_2CCA;
    pub const WINDUP_A_LOOP: u32 = 0x04_2CE0;
    pub const WINDUP_B: u32 = 0x04_2D02;
    pub const WINDUP_B_LOOP: u32 = 0x04_2D18;
    /// Exit when the hits end (the normal soldier).
    pub const LEAVE: u32 = 0x05_9042;
    pub const SK_RUN: u32 = 0x04_2D5C;
    pub const SK_MAIN: u32 = 0x04_2D90;
    pub const SK_HURT: u32 = 0x04_2DFA;
    pub const SK_HURT_LOOP: u32 = 0x04_2E26;
}

/// Scenery of the fort scene (`asm/props/fortress_04e580.s`).
pub mod props {
    pub const ATTR: u32 = 0x38;
    /// Signs A and B: graphics, sprite script, collision cells they stamp and
    /// state of each frame.
    pub const SIGN_GFX: [u16; 2] = [0x186, 0x1B6];
    pub const S_SIGN: [u32; 2] = [0x29_49AE, 0x29_49BE];
    pub const SIGN_CELLS: [u32; 2] = [0x29_5F6E, 0x29_5F94];
    pub const SIGN_LOOP: [u32; 2] = [0x04_F742, 0x04_F7A0];
    /// View margins with which they are removed.
    pub const MARGINS: u32 = 0x29_625E;
    /// Fixed scenery: spawn record, default attributes, scale (`$FF` = no
    /// shrinking), flip and the state of each frame.
    pub const SPAWN_RECORD: u32 = 0x3C;
    pub const FIXED_ATTR: u16 = 0x8000;
    pub const SHRINK_Y: u32 = 0x32;
    pub const SHRINK_X: u32 = 0x33;
    pub const FLIP: u32 = 0x3A;
    pub const FIXED_LOOP: u32 = 0x04_D72E;
    /// Sensor: margin (`+$70`), watch box, bit 2 of the player's `+$8C` that
    /// triggers it, script when triggered and its states.
    pub const MARGIN: u32 = 0x70;
    pub const SENSOR_MARGIN: u16 = 0x90;
    pub const SENSOR_BOX: u32 = 0x29_5FB0;
    pub const PLAYER_STATUS: u32 = 0x8C;
    pub const SENSOR_TRIGGER: u8 = 1 << 2;
    pub const S_SENSOR_TRIP: u32 = 0x29_48A6;
    pub const SENSOR_WATCH: u32 = 0x04_F47A;
    pub const SENSOR_LOOP: u32 = 0x04_F480;
    pub const SENSOR_TRIP: u32 = 0x04_F4B6;
    pub const SENSOR_TRIP_LOOP: u32 = 0x04_F4C8;
    /// Fixed high entry changed by the scripts (`FixTile_*`): index, graphics
    /// ($C2 / $C1), duration (endless) and mode.
    pub const FIX_TILE_ENTRY: u16 = 0x11;
    pub const FIX_TILE_GFX: [u16; 2] = [0xC2, 0xC1];
    pub const FIX_TILE_LEN: u16 = 0xFFFF;
    pub const FIX_TILE_MODE: u8 = 1;
    /// Decorative objects (templates 114–118): stamped cells, graphic, fixed
    /// sprite by template, loop and margins for removal.
    pub const ITEM_PROP_CELLS: [u32; 5] = [0x2C_25FA, 0x2C_2606, 0x2C_2622, 0x2C_2614, 0x2C_2630];
    pub const ITEM_PROP_SPRITES: [u32; 5] = [0x25_07FA, 0x25_086E, 0x25_0838, 0x25_084A, 0x25_085C];
    pub const ITEM_PROP_GFX: u16 = 0xE;
    pub const SPRITE: u32 = 0x3C;
    pub const ITEM_PROP_LOOP: u32 = 0x06_06EE;
    pub const ITEM_PROP_MARGINS: u32 = 0x06_06FE;
    /// Obstacle of template 95 (two variants by `+$70`): graphic by parameter
    /// `+$98` (0..2), script, stamped cells (on appearing and on registering),
    /// health, attribute, scripts on being hit and on breaking (by the side of
    /// the impact), sound at the end and states.
    pub const OBST95_ALT: u32 = 0x70;
    pub const OBST95_PARAM: u32 = 0x98;
    pub const OBST95_GFX: [u16; 3] = [0x11, 0x130, 0x131];
    pub const OBST95_SCRIPT: u32 = 0x2C_29BC;
    pub const OBST95_CELLS: [u32; 2] = [0x2C_28BC, 0x2C_28FC];
    pub const OBST95_REG_CELLS: [u32; 2] = [0x2C_293C, 0x2C_297C];
    pub const OBST95_HP: u16 = 0x64;
    pub const OBST95_ATTR: u16 = 0x8000;
    pub const OBST95_PRIORITY: u16 = 0xC;
    pub const X: u32 = 0x22;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const HP: u32 = 0x66;
    pub const IMPACT_X: u32 = 0x54;
    pub const ATTACK_KIND: u32 = 0x58;
    /// An attack of this type breaks it at once.
    pub const OBST95_BREAKER: u8 = 4;
    pub const OBST95_S_HIT: u32 = 0x2C_29CE;
    pub const OBST95_S_WRECK: [u32; 2] = [0x2C_2A14, 0x2C_2ACA];
    pub const OBST95_SND_WRECK: u16 = 0x109F;
    pub const OBST95_IDLE: u32 = 0x06_0BF6;
    pub const OBST95_WRECK_LOOP: u32 = 0x06_0C40;
}

/// Contact between entity boxes (`$028998` / `$028A96` / `$028B14`).
pub mod contact {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    /// Bit 0 = flipped in X, bit 1 = flipped in Y.
    pub const FLAGS_3A: u32 = 0x3A;
    pub const MIRROR_X: u8 = 1 << 0;
    pub const MIRROR_Y: u8 = 1 << 1;
    /// Box descriptor: {active ($80).b, type.b, reference X.w, ...} and after
    /// the header {min. X, max. X, min. Y, max. Y}.
    pub const HITBOX: u32 = 0x60;
    pub const NIL: u32 = 0xFFFF_FFFF;
    pub const ACTIVE: u8 = 0x80;
    pub const KIND_STRONG: u8 = 2;
    pub const HEADER: u32 = 6;
    pub const HEADER_X: u32 = 2;
    pub const BOX_X: u32 = 0;
    pub const BOX_Y: u32 = 4;
    /// Contact flags: bits 0/1 = side, 2 = strong contact, 3 = immune.
    pub const CONTACT: u32 = 0x69;
    pub const STRONG: u8 = 1 << 2;
    pub const IMMUNE: u8 = 1 << 3;
    /// `+$6B` bit 6: the victim does not mark whoever touches it.
    pub const FLAGS_6B: u32 = 0x6B;
    pub const NO_MARK_ATTACKER: u8 = 1 << 6;
    /// Slots of players 1 and 2 and of the Slug.
    pub const SLOTS: [u32; 3] = [0x10_0440, 0x10_04E0, 0x10_0580];
}

pub mod items {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    /// `FLAGS2` bit 7: the entity has already been on screen.
    pub const SEEN: u8 = 1 << 7;
    /// Screen (without margins) and far area where it is taken as seen.
    pub const VIEW_X: (i16, i16) = (0, 0x140);
    pub const VIEW_Y: (i16, i16) = (0x100, 0x1F0);
    pub const FAR_X: (i16, i16) = (-0x80, 0x200);
    pub const FAR_Y: (i16, i16) = (0, 0x280);
    pub const DEFAULT_MARGINS: u32 = 0x05_DD4C;
    /// Margins of the ground objects, "on the ground" state (`+$90` = 1) and
    /// counter of those in it, and `+$9F` = remove it even if not seen.
    pub const MARGINS: u32 = 0x09_A5F4;
    pub const STATE: u32 = 0x90;
    pub const ON_GROUND: u8 = 1;
    pub const ON_GROUND_COUNT: u32 = 0x10_E48B;
    pub const ALWAYS_CULL: u32 = 0x9F;
    /// Box, attributes and "can be hit" flag of `FLAGS_13`.
    pub const HITBOX: u32 = 0x60;
    pub const ATTR: u32 = 0x38;
    pub const FLAGS_13: u32 = 0x13;
    pub const HITTABLE: u8 = 1 << 3;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    /// Tied prisoner (Pow, template 293): graphics, box, priority, sprite
    /// scripts, sound on getting loose and states.
    pub const POW_GFX: u16 = 0x1AB;
    pub const POW_HITBOX: u32 = 0x09_A672;
    pub const POW_ATTR: u16 = 0x8000;
    pub const S_POW: u32 = 0x2F_772A;
    pub const S_POW_FREED: u32 = 0x2F_773C;
    pub const SND_POW_FREED: u16 = 0x102E;
    pub const POW_LOOP: u32 = 0x09_B400;
    pub const POW_FREED: u32 = 0x09_B43E;
    pub const POW_FREED_LOOP: u32 = 0x09_B45A;
    pub const POW_GONE: u32 = 0x09_B474;
    /// Trail sample left by the object (a platform for the players): offset and
    /// width.
    pub const TRAIL_DX: u16 = 0x10;
    pub const TRAIL_DY: u16 = 0x10;
    pub const TRAIL_W: u16 = 0x20;
    /// Objects released by another entity: handler table by type, valid types
    /// (the rest give `SPAWN_DEFAULT`), parent task, forward offset and how far
    /// it drops on reappearing.
    pub const FACING: u32 = 0x3A;
    pub const SPAWN_HANDLERS: u32 = 0x09_A6DE;
    pub const SPAWN_MASK: u8 = 0x3F;
    pub const SPAWN_KINDS: u8 = 0x1E;
    pub const SPAWN_DEFAULT: u8 = 0xA;
    pub const SPAWN_PARENT: u32 = 0x10_0800;
    pub const SPAWN_DX: u16 = 0x10;
    pub const P_KIND: u32 = 0x98;
    pub const P_ARG: u32 = 0x99;
    pub const RESPAWN_DY: u16 = 4;
    /// Ammo boxes (templates 284–287): sprite, frames before they can be picked
    /// up, scripts, loops, the weapon each gives and the pickup box.
    pub const AMMO_GFX: u16 = 0x17D;
    /// `+$45`: frames left until it can be picked up.
    pub const NO_PICKUP: u32 = 0x45;
    pub const AMMO_NO_PICKUP: u8 = 8;
    pub const AMMO_SCRIPTS: [u32; 4] = [0x2F_67DC, 0x2F_67E8, 0x2F_67F4, 0x2F_6800];
    pub const AMMO_LOOPS: [u32; 4] = [0x09_A950, 0x09_A9AE, 0x09_AA0C, 0x09_AA6A];
    pub const AMMO_WEAPONS: [u8; 4] = [4, 3, 1, 2];
    pub const PICKBOX_A: u32 = 0x09_A6CE;
    /// Alternating ammo (template 288): sequences (`+$98`, up to 10) of weapons
    /// (0–3; $FF = starts again), sequence and index in the task, scripts,
    /// weapon and amount of each, scale (`+$32`) and its ramp on fading out,
    /// frames each weapon is shown and states.
    pub const SEQS: u32 = 0x2F_79CE;
    pub const SEQ_LAST: u8 = 10;
    pub const SEQ: u32 = 0x76;
    pub const SEQ_POS: u32 = 0x7A;
    pub const SEQ_END: u8 = 0xFF;
    pub const SEQ_SCRIPTS: u32 = 0x2F_7A28;
    pub const SEQ_WEAPONS: u32 = 0x2F_7A38;
    pub const SEQ_AMOUNTS: u32 = 0x2F_7A3C;
    pub const SEQ_SCALE: u32 = 0x32;
    pub const SEQ_FULL: u8 = 0xFF;
    pub const SEQ_RAMP: u32 = 0x09_AB54;
    pub const SEQ_RAMP_LEN: u16 = 7;
    pub const SEQ_TIMER: u32 = 0x70;
    pub const SEQ_SHOW_FRAMES: u16 = 0x50;
    pub const SEQ_SHOW: u32 = 0x09_AAE2;
    pub const SEQ_SHOW_LOOP: u32 = 0x09_AAF4;
    pub const SEQ_FADE_OUT: u32 = 0x09_AB5C;
    pub const SEQ_FADE_OUT_LOOP: u32 = 0x09_AB66;
    pub const SEQ_FADE_IN: u32 = 0x09_AB8E;
    pub const SEQ_FADE_IN_LOOP: u32 = 0x09_AB9C;
    /// Fixed object (template 317): scenery cells, graphic, script and loop.
    pub const STATIC_CELLS: u32 = 0x09_BB92;
    pub const STATIC_GFX: u16 = 0x1C6;
    pub const STATIC_ANIM: u32 = 0x2F_73B8;
    pub const STATIC_LOOP: u32 = 0x09_BB82;
    /// Player who picks up: entities, state (2 = with a signal on pickup),
    /// sound, blinking of the new weapon and `+$8C` bit 4 (new weapon).
    pub const PLAYERS: [u32; 2] = [0x10_0440, 0x10_04E0];
    pub const PLAYER_STATE: u32 = 0x70;
    pub const PLAYER_STATE_ALERT: u8 = 2;
    pub const SND_WEAPON: u16 = 0x10FD;
    pub const PLAYER_FLASH: u32 = 0x87;
    pub const WEAPON_FLASH: u8 = 5;
    pub const PLAYER_STATUS: u32 = 0x8C;
    pub const NEW_WEAPON: u8 = 1 << 4;
    /// Picked up: entry states (A–D), A's sprite (the others follow), frames
    /// and their counter, priority, loop and the rise (sprite, script and
    /// loop).
    pub const TAKEN: [u32; 4] = [0x09_AE26, 0x09_AE2E, 0x09_AE36, 0x09_AE3E];
    pub const TAKEN_GFX: u16 = 0x1A6;
    pub const TAKEN_TIMER: u32 = 0x70;
    pub const TAKEN_FRAMES: u16 = 2;
    pub const TAKEN_ATTR: u16 = 0xC000;
    pub const TAKEN_LOOP: u32 = 0x09_AE6A;
    pub const TAKEN_RISE: u32 = 0x09_AE8E;
    pub const RISE_GFX: u16 = 0x180;
    pub const S_RISE: u32 = 0x2F_674C;
    pub const RISE_LOOP: u32 = 0x09_AEAA;
    /// Object of the mission's debug marker (`$09B872`): appears at the
    /// marker's position (offset by `d3` according to `+$98`), and what it
    /// creates first goes through an appearance (`APPEAR`) that then goes on
    /// with its normal routine (stored in `+$5C`).
    pub const MARK_DY: u16 = 8;
    pub const MARK_FIELDS: [u32; 3] = [0x98, 0x99, 0x9A];
    pub const MARK_ARG_FIELD: u16 = 0x99;
    pub const NEXT_HANDLER: u32 = 0x5C;
    pub const APPEAR: u32 = 0x09_A8BE;
    pub const APPEAR_RUN: u32 = 0x09_A8FA;
    pub const APPEAR_GFX: u16 = 0x180;
    pub const APPEAR_SCRIPT: u32 = 0x2F_678A;
    /// If there were already two or more objects on the ground on the previous
    /// frame, it does not appear.
    pub const ON_GROUND_PREV: u32 = 0x10_E48A;
    pub const ON_GROUND_MAX: i8 = 2;

    // Weapon, weapon change and bombs (templates 289–291).
    pub const KIND_GFX: [(u16, u16); 3] = [(0x17F, 0x1A7), (0x17E, 0x1A8), (0x180, 0x1A9)];
    pub const KIND_SCRIPTS: [u32; 3] = [0x2F_680C, 0x2F_685C, 0x2F_68AC];
    pub const KIND_LOOPS: [u32; 3] = [0x09_AC20, 0x09_ACB0, 0x09_AD96];
    /// Default amounts of `+$98` / `+$99` (if they are 0).
    pub const KIND_DEFAULTS: [Option<(u8, u8)>; 3] = [Some((0x0A, 0x64)), Some((0x0A, 0x0A)), None];
    pub const SND_TAKEN: u16 = 0x1124;
    pub const ITEM_PLAYER: u32 = 0x68;
    /// State of the player (`+$70`) when in the Slug.
    pub const IN_SLUG: u8 = 2;
    pub const PLAYER_WEAPON: u32 = 0x71;
    pub const PLAYER_BOMBS: u32 = 0x80;
    pub const PLAYER_AMMO: u32 = 0x82;
    pub const WEAPON_PISTOL: u8 = 0;
    /// Weapon that takes the amount from `+$99` instead of `+$98` (the heavy
    /// machine gun).
    pub const WEAPON_USES_ARG: u8 = 4;
    pub const NO_AMOUNT: u8 = 0xFF;
    pub const MAX_AMMO: u16 = 999;
    pub const MAX_BOMBS: u16 = 99;
    pub const SLUG: u32 = 0x10_0580;
    pub const SLUG_SHELLS: u32 = 0x90;
    pub const SLUG_HP: u32 = 0x66;
    pub const SLUG_MAX_HP: i16 = 0x30;
    pub const SND_REPAIR: u16 = 0x1083;
    // Types of the table marker.
    pub const POPUP_BOMBS: u8 = 0;
    pub const POPUP_SHELLS: u8 = 1;
    pub const POPUP_AMMO: u8 = 2;
    pub const POPUP_REPAIR: u8 = 3;
}

/// Object pickup (`system::pickup`).
pub mod pickup {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    /// `FLAGS2` bits 0 and 3: the entity does not touch objects.
    pub const UNTOUCHABLE: u8 = (1 << 3) | (1 << 0);
    /// Flips of the entity (`+$3A`: bit 0 in X, bit 1 in Y).
    pub const FLIP: u32 = 0x3A;
    pub const FLIP_X: u8 = 1 << 0;
    pub const FLIP_Y: u8 = 1 << 1;
    /// Objects can be picked up (scene running).
    pub const ENABLED: u32 = 0x10_6ED2;
    pub const PLAYER_ONE: u32 = 0x10_0440;
    /// Object: cannot be picked up yet, player who takes it, prize type and
    /// value.
    pub const NO_PICKUP: u32 = 0x45;
    pub const PLAYER: u32 = 0x68;
    pub const KIND: u32 = 0x9C;
    pub const VALUE: u32 = 0x98;
    /// Contact boxes {dx, width, dy, height}: the general one and the food's.
    pub const ITEM_BOX: u32 = 0x09_A6CE;
    pub const FOOD_BOX: u32 = 0x09_A6D6;
    pub const FOOD_SOUND: u16 = 0x1121;
    /// Score marker that appears on pickup.
    pub const SCORE_POPUP: u32 = 0x09_B51E;
    /// Prizes: maximum value, that of the large type, streak and its duration.
    pub const MAX_VALUE: i8 = 0x0E;
    pub const KIND_BIG: u8 = 2;
    pub const BIG_VALUE: i8 = 0x0F;
    pub const STREAK: u32 = 0x10_E489;
    pub const STREAK_TIMER: u32 = 0x10_E488;
    pub const STREAK_FRAMES: u8 = 0x2D;
    pub const STREAK_RUN: u32 = 0x09_B83E;
}

/// Mission events (`system::events`).
pub mod events {
    pub const SCENE: u32 = 0x10_6ECE;
    /// Event list of each scene; that of the last arcade scene is replaced by
    /// another if there are several slots.
    pub const STREAMS: u32 = 0x04_4266;
    pub const ARCADE_STREAM: (u32, u32) = (0x0F_1CD4, 0x0F_260E);
    pub const BIOS_SLOTS: u32 = 0x10_FD83;
    /// Support tasks created at the start (under `HELPER_PARENT`) and the byte
    /// cleared before.
    pub const HELPERS: [u32; 2] = [0x08_C864, 0x07_9298];
    pub const HELPER_PARENT: u32 = 0x10_08A0;
    pub const HELPER_FLAG: u32 = 0x10_E2EE;
    pub const IDLE: u32 = 0x400;
    pub const RUN: u32 = 0x04_4368;
    pub const WATCH: u32 = 0x04_42C4;
    pub const PERIODIC: u32 = 0x04_482A;
    /// Fields of the task that runs a list.
    pub const CURSOR: u32 = 0x70;
    pub const PAUSED: u32 = 0x74;
    pub const WAIT: u32 = 0x76;
    pub const WATCH_FLAG: u32 = 0x78;
    pub const THRESHOLD: u32 = 0x7A;
    /// Fields of the task that repeats a command.
    pub const P_TIMES: u32 = 0x7C;
    pub const P_EVERY: u32 = 0x7E;
    pub const P_TIMER: u32 = 0x80;
    pub const P_UNTIL: u32 = 0x82;
    pub const P_MAX_ALIVE: u32 = 0x84;
    /// Commands: code in byte 0, parameter (threshold or wait) in `+2`.
    pub const OP_PARAM: u32 = 2;
    pub const NO_THRESHOLD: u16 = 0xFFFF;
    pub const OP_SPAWN: u8 = 0x00;
    pub const OP_PERIODIC: u8 = 0x01;
    pub const OP_BLOCK: u8 = 0x02;
    pub const OP_RANDOM: u8 = 0x03;
    pub const OP_PAST_Y: u8 = 0x04;
    pub const OP_PAUSE_FLAG: u8 = 0x05;
    pub const OP_PAUSE: u8 = 0x06;
    pub const OP_WAIT_ENEMIES: u8 = 0x07;
    pub const OP_RESUME_FLAG: u8 = 0x08;
    pub const OP_NOP: u8 = 0x09;
    pub const OP_PAST_X: u8 = 0x0A;
    pub const OP_BOTH_PAST_Y: u8 = 0x0B;
    pub const OP_END: u8 = 0x0C;
    pub const OP_BLOCK_END: u8 = 0x0D;
    pub const OP_RANDOM_END: u8 = 0x0E;
    pub const SPAWN_LEN: u32 = 0x12;
    pub const PERIODIC_LEN: u32 = 0x0A;
    /// Scroll covered, camera (X, Y) and position of the moving layer.
    pub const CAMERA_PROGRESS: u32 = 0x10_6F5C;
    pub const CAMERA_X: u32 = 0x10_6F50;
    pub const CAMERA_Y: u32 = 0x10_6F54;
    pub const LAYER_POS: [u32; 2] = [0x10_6F6C, 0x10_6F6E];
    pub const SCREEN_BOTTOM: u16 = 0x200;
    pub const PAUSE_FLAG: u32 = 0x10_8179;
    pub const ENEMY_COUNT: u32 = 0x10_6E88;
    pub const SPAWNED: u32 = 0x10_6E8A;
    pub const START_STATE: [u32; 2] = [0x10_FDB6, 0x10_FDB7];
    pub const PLAYERS: [u32; 2] = [0x10_0440, 0x10_04E0];
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    /// Spawns: table of initial routines, parent, flags of `+1`.
    pub const TEMPLATES: u32 = 0x0E_8000;
    pub const SPAWN_PARENT: u32 = 0x10_0800;
    pub const ONLY_MASK: u8 = 0x03;
    pub const ONLY_WITH_SLUG: u8 = 0x03;
    pub const SLUG_ACTIVE: u32 = 0x10_0609;
    pub const ACTIVE_PLAYERS: u32 = 0x10_6ED1;
    pub const LAYER_MASK: u8 = 0x0C;
    pub const KEEP_LOOSE: u8 = 1 << 4;
    pub const SCREEN_Y: u8 = 1 << 6;
    pub const SCREEN_X: u8 = 1 << 7;
    pub const COUNTED: u8 = 1 << 1;
    pub const ON_LAYER: u8 = 1 << 6;
    pub const LAYER: u32 = 0x11;
    pub const PARAMS: u32 = 0x98;
    pub const PARAMS_LEN: u32 = 8;
    pub const SCENE_LOADED: u32 = 0x10_6ED3;
}

/// Capturable gunners and soldier of the ring (`system::gunner`).
pub mod gunner {
    // Common fields of the entity.
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const SCALE: u32 = 0x32;
    pub const ATTR_FIELD: u32 = 0x38;
    pub const FLIP: u32 = 0x3A;
    pub const FRAMES: u32 = 0x3C;
    pub const HITBOX: u32 = 0x48;
    pub const ATTACKS: u32 = 0x4C;
    pub const STATE_6B: u32 = 0x6B;
    pub const SHOT_FLAG: u8 = 1 << 4;
    pub const FLAGS_13: u32 = 0x13;
    pub const HIT_DONE: u8 = 1 << 1;
    pub const ATTR: u16 = 0x8000;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    /// Does not offer the ring this far to the left.
    pub const MIN_X: i16 = 0x20;
    /// Figure of whoever captures it (1P, 2P, other), cannon and shell.
    pub const RIDER_GFX: [u16; 3] = [0x134, 0x152, 0x0E];
    pub const CHILD_GFX: u16 = 0x56;
    pub const SHELL_GFX: u16 = 0x57;
    pub const SHELL_ATTR: u16 = 0xD000;
    pub const SHOT_OWNER: u32 = 0x10_0800;
    /// View for the shells (x + 16 < $160; y - $F0 < $120).
    pub const EDGE_PAD: u16 = 0x10;
    pub const VIEW_W: u16 = 0x160;
    pub const VIEW_Y0: u16 = 0xF0;
    pub const VIEW_H: u16 = 0x120;
    pub const EXPLODE_SND: u16 = 0x1027;
    pub const EXPLODE: u32 = 0x07_7F6A;

    /// Gunner: priority, ring, counter, view box, scripts, burst, reload, shell
    /// and states.
    pub const G_PRIORITY: u16 = 0x04;
    pub const G_RING: u32 = 0x70;
    pub const G_COUNT: u32 = 0x76;
    pub const G_CHILD_FRAMES: u32 = 0x72;
    pub const G_BOX: u32 = 0x2B_73B4;
    pub const G_A_IDLE: u32 = 0x2B_732C;
    pub const G_A_FIRE: u32 = 0x2B_7340;
    pub const G_A_RELOAD: u32 = 0x2B_737C;
    pub const G_A_SHELL: u32 = 0x2B_7390;
    pub const G_BURST: u8 = 3;
    pub const G_RELOAD_FRAMES: u8 = 0x78;
    pub const G_SHELL_SND: u16 = 0x108C;
    pub const G_SHELL_DX: u16 = 0x20;
    pub const G_SHELL_DY: u16 = 0x14;
    pub const G_SHELL_VX: u16 = 0x400;
    pub const G_SHELL_ATTACKS: u32 = 0x2B_73BC;
    pub const G_CHILD: u32 = 0x05_9D50;
    pub const G_CHILD_SYNC: u32 = 0x05_9D62;
    pub const G_SEARCH: u32 = 0x05_9C42;
    pub const G_SEARCH_LOOP: u32 = 0x05_9C54;
    pub const G_FIRE: u32 = 0x05_9CA0;
    pub const G_FIRE_LOOP: u32 = 0x05_9CB8;
    pub const G_RELOAD: u32 = 0x05_9CEA;
    pub const G_RELOAD_LOOP: u32 = 0x05_9D02;
    pub const G_SHELL: u32 = 0x05_9DA6;
    pub const G_SHELL_LOOP: u32 = 0x05_9DFA;

    /// Gunner2: angle (`+$70`, word), ring, owner (2 = automatic), timer,
    /// points of the ring and of the muzzle, pose, tables of scripts by pose
    /// and of offsets, view box and states.
    pub const G2_ANGLE: u32 = 0x70;
    pub const G2_ANGLE0: u16 = 0x8000;
    pub const G2_RING: u32 = 0x72;
    pub const G2_OWNER: u32 = 0x73;
    pub const G2_AUTO: u8 = 2;
    pub const G2_TIMER: u32 = 0x74;
    pub const G2_AUTO_FRAMES: u16 = 0x78;
    pub const G2_RING_X: u32 = 0x76;
    pub const G2_MUZZLE_X: u32 = 0x78;
    pub const G2_MUZZLE_Y: u32 = 0x7A;
    pub const G2_POSE: u32 = 0x7C;
    pub const G2_CHILD_FRAMES: u32 = 0x5C;
    pub const G2_ATTR_FROM: u32 = 0x4000;
    pub const G2_RING_DX: u32 = 0x05_A18E;
    pub const G2_MUZZLE: u32 = 0x05_A1A2;
    pub const G2_A_IDLE: u32 = 0x05_A13E;
    pub const G2_A_AIM: u32 = 0x05_A152;
    pub const G2_A_FIRE: u32 = 0x05_A166;
    pub const G2_A_SHELL: u32 = 0x05_A17A;
    pub const G2_BOX: u32 = 0x05_A236;
    /// Pads of 1P and 2P: direction (bits 0–3) and pressed (bit 4 = A).
    pub const PADS: [u32; 2] = [0x10_E200, 0x10_E206];
    pub const PAD_DIR: u32 = 2;
    pub const PAD_PRESSED: u32 = 3;
    pub const PAD_FIRE: u8 = 1 << 4;
    pub const AIM_ANGLES: u32 = 0x05_D326;
    pub const NO_ANGLE: u16 = 0xFFFF;
    /// Shell: owner, pose and angle copied from the cannon, speed (auto /
    /// manual), boxes and attacks.
    pub const SHELL_OWNER: u32 = 0x98;
    pub const SHELL_POSE: u32 = 0x5C;
    pub const SHELL_ANGLE: u32 = 0x34;
    pub const SHELL_SPEED: u32 = 0x36;
    pub const G2_SHELL_SPEED: [u16; 2] = [0x200, 0x400];
    pub const G2_SHELL_HITBOX: [u32; 2] = [0x05_A506, 0xFFFF_FFFF];
    pub const G2_SHELL_ATTACKS: [u32; 2] = [0x05_A40E, 0x05_A462];
    pub const G2_SHELL_SND: u16 = 0x1064;
    pub const G2_CHILD: u32 = 0x05_A65C;
    pub const G2_CHILD_SYNC: u32 = 0x05_A66E;
    pub const G2_SEARCH: u32 = 0x05_A28A;
    pub const G2_ACQUIRE: u32 = 0x05_A2C6;
    pub const G2_TRACK: u32 = 0x05_A2DC;
    pub const G2_TRACK_LOOP: u32 = 0x05_A2E8;
    pub const G2_FIRE: u32 = 0x05_A388;
    pub const G2_FIRE_LOOP: u32 = 0x05_A396;
    pub const G2_SHELL: u32 = 0x05_A55A;
    pub const G2_SHELL_LOOP: u32 = 0x05_A5F4;

    /// Walker: sprite, priority, script, ring, collision (`+$5A` bit 5),
    /// hanging box and states.
    pub const W_GFX: u16 = 0x0E;
    pub const W_PRIORITY: u16 = 0x14;
    pub const W_ANIM: u32 = 0x05_A696;
    pub const W_RING: u32 = 0x72;
    pub const W_BUMP: u32 = 0x5A;
    pub const W_BUMPED: u8 = 1 << 5;
    pub const W_HANG_HITBOX: u32 = 0x29_B4A4;
    pub const W_PATROL: u32 = 0x05_A764;
    pub const W_CLAIMED: u32 = 0x05_A7CA;
    pub const W_CLAIMED_LOOP: u32 = 0x05_A7DA;
}

/// Figure that comes out of the Slug and guided marker (`system::slug_rider`,
/// templates 318 and 319).
pub mod slug_rider {
    /// Slug: entity, idle routine, `+$8C` bit 3 (carries the figure) and bit 4
    /// (has picked it up).
    pub const SLUG: u32 = 0x10_0580;
    pub const SLUG_INACTIVE: u32 = 0x02_AE3E;
    pub const SLUG_FLAGS: u32 = 0x8C;
    pub const SLUG_CARRIES: u8 = 1 << 3;
    pub const SLUG_BOARDED: u8 = 1 << 4;
    /// Contact boxes (point and box; the original does not use them, see
    /// `tail`).
    pub const BOXES: u32 = 0x04_5DD4;
    pub const GFX: u16 = 2;
    pub const FLAGS_5B: u32 = 0x5B;
    pub const FLAG_5B: u8 = 1 << 2;
    pub const ATTR: u16 = 0xC000;
    pub const ATTR_FIELD: u32 = 0x38;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const PRIORITY: u16 = 0x10;
    pub const A_FALL: u32 = 0x29_D090;
    pub const A_SINK: u32 = 0x29_D234;
    pub const A_HOP: u32 = 0x29_D178;
    /// Scene (in 0 it sinks in cells of class `$40`).
    pub const SCENE: u32 = 0x10_6ECE;
    pub const CELL_CLASS: u8 = 0xC0;
    pub const CELL_SINK: u8 = 0x40;
    /// Jump: speeds and acceleration.
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const HOP_VX: u16 = 0x10;
    pub const HOP_VY: u16 = 0x480;
    pub const HOP_AY: u16 = 0xFF70;
    /// Estados.
    pub const RIDE: u32 = 0x04_5E42;
    pub const SINK: u32 = 0x04_5E8E;
    pub const HOP: u32 = 0x04_5EA4;
    pub const HOP_LOOP: u32 = 0x04_5ED6;
    pub const IDLE: u32 = 0x04_5EEA;
    pub const BOARD: u32 = 0x04_5F2C;
    /// Marker: graphic, script (set directly in `+$3C`), player 1's stick (bits
    /// 0–3), target speed by direction, trail and loop.
    pub const MARKER_GFX: u16 = 0x0E;
    pub const MARKER_ANIM_PTR: u32 = 0x3C;
    pub const MARKER_ANIM: u32 = 0x25_07FA;
    pub const STICK: u32 = 0x10_E208;
    pub const MARKER_TARGETS: u32 = 0x06_0576;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const TRAIL_DX: u16 = 0xFFF0;
    pub const TRAIL_DY: u16 = 4;
    pub const TRAIL_W: u16 = 0x20;
    pub const MARKER_LOOP: u32 = 0x06_05CE;
}

/// Extras that fall when hit (`system::struck_figure`, templates 125 and 126;
/// the arrays go by variant).
pub mod struck_figure {
    pub const HP: u32 = 0x66;
    pub const ATTR_FIELD: u32 = 0x38;
    pub const FLAGS_12: u32 = 0x12;
    pub const SPAWNING: u8 = 1 << 1;
    /// Graphic, attribute (from behind, priority 3) and scripts.
    pub const GFX: u16 = 0x19;
    pub const ATTR: u16 = 0x8000;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const PRIORITY: u16 = 0x0C;
    pub const A_STAND: [u32; 2] = [0x29_C0AE, 0x29_C244];
    pub const A_FALL: [u32; 2] = [0x29_C1D4, 0x29_C28C];
    /// Blood (only 126, if the setting allows it).
    pub const BLOOD: u32 = 0x10_FD8F;
    pub const BLOOD_GFX: u16 = 0x1D5;
    /// Final blinking and view margins.
    pub const FADE_TIMER: u32 = 0x59;
    pub const FADE_FRAMES: u8 = 0x28;
    pub const MARGINS: [u32; 2] = [0x07_9B64, 0x2D_F4E2];
    /// Estados.
    pub const STAND: [u32; 2] = [0x07_9A8A, 0x07_9CAA];
    pub const STAND_LOOP: [u32; 2] = [0x07_9AB8, 0x07_9CD8];
    pub const FALL: [u32; 2] = [0x07_9AE4, 0x07_9D04];
    pub const FALL_LOOP: [u32; 2] = [0x07_9AFC, 0x07_9D30];
    pub const FADE: [u32; 2] = [0x07_9B22, 0x07_9D56];
    pub const FADE_LOOP: [u32; 2] = [0x07_9B2E, 0x07_9D62];
    pub const GONE: [u32; 2] = [0x07_9B42, 0x07_9D76];
}

/// Collapsing wreckage that releases a soldier (`system::wreck`, templates
/// 23–26).
pub mod wreck {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const ACC_Y: u32 = 0x2E;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const FLAGS_12: u32 = 0x12;
    pub const SPAWNING: u8 = 1 << 1;
    /// Record parameters (8 bytes; `+$98` = distance to the right edge in
    /// groups of 8 pixels) and the released soldier (1 = jumps).
    pub const PARAM_A: u32 = 0x98;
    pub const PARAMS_LEN: u32 = 8;
    pub const SOLDIER: u32 = 0x86;
    pub const RIGHT_EDGE: u16 = 0x140;
    /// Removed when X + $40 is negative.
    pub const OFF_LEFT: u16 = 0x40;
    /// Graphic and scripts (wait, breaking).
    pub const GFX: u16 = 0x1E;
    pub const A_WAIT: u32 = 0x07_8B90;
    pub const A_DESTROYED: u32 = 0x07_8A84;
    /// Final blinking (`+$59`, counted down by the scheduler).
    pub const FADE_TIMER: u32 = 0x59;
    pub const FADE_FRAMES: u8 = 0x1E;
    /// The piece: attributes, graphic, script and arc (X, Y pairs relative to
    /// the wreckage, `+$70` = next).
    pub const ATTR_PIECE: u16 = 0x8000;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const PRIORITY: u16 = 0x18;
    pub const PIECE_GFX: u16 = 0x0E;
    pub const A_PIECE: u32 = 0x07_8B9C;
    pub const PATH: u32 = 0x70;
    pub const PATH_START: u32 = 0x07_8BE0;
    pub const PATH_END: u32 = 0x07_8C64;
    pub const SOLDIER_LEAP: u32 = 0x05_7880;
    pub const SOLDIER_JUMP_IN: u32 = 0x05_783E;
    /// Splinters: relative position (set by the script), Y acceleration and
    /// script.
    pub const CHIP_DX: u32 = 0x74;
    pub const CHIP_DY: u32 = 0x78;
    pub const CHIP_ACC_Y: u16 = 0xFFFC;
    pub const A_CHIP: u32 = 0x07_8E4C;
    /// Estados.
    pub const WAIT_LOOP: u32 = 0x07_8CC8;
    pub const DESTROYED: u32 = 0x07_8CF4;
    pub const DESTROYED_LOOP: u32 = 0x07_8D14;
    pub const FADE_OUT: u32 = 0x07_8D2E;
    pub const FADE_OUT_LOOP: u32 = 0x07_8D3A;
    pub const PIECE: u32 = 0x07_8D58;
    pub const PIECE_LOOP: u32 = 0x07_8DB8;
    pub const CHIP: u32 = 0x07_8F2C;
    pub const CHIP_LOOP: u32 = 0x07_8F4C;
}

/// Objects that burst when hit (`system::burst_prop`, templates 168–170).
pub mod burst_prop {
    pub const VEL_X: u32 = 0x28;
    pub const FACING: u32 = 0x3A;
    pub const HITBOX: u32 = 0x48;
    /// Graphic, hit box and shadow.
    pub const GFX: u16 = 0x0E;
    pub const HITBOX_DATA: u32 = 0x08_B950;
    pub const SHADOW: u32 = 0x07_76E2;
    /// Scripts: double (169), still (168) and facing left (170).
    pub const A_BOUNCE: [u32; 2] = [0x29_B744, 0x29_CA20];
    pub const A_IDLE: u32 = 0x29_CA0A;
    pub const A_TURNED: u32 = 0x29_BFC4;
    /// State by the side of the hit (0 = none: `$FFFFFFFF`) and tables of the
    /// explosion (all their entries are `BURST`).
    pub const HIT_TABLE: u32 = 0x08_B944;
    pub const BURST_TABLES: [u32; 2] = [0x08_BA9E, 0x08_BAAE];
    /// Explosion: graphic and script.
    pub const BURST_GFX: u16 = 0x2F;
    pub const A_BURST: u32 = 0x04_B136;
    /// Estados.
    pub const BOUNCE: u32 = 0x08_B9BA;
    pub const BOUNCE_LOOP: u32 = 0x08_B9DE;
    pub const IDLE: u32 = 0x08_BA0C;
    pub const IDLE_LOOP: u32 = 0x08_BA24;
    pub const TURNED_LOOP: u32 = 0x08_BA70;
    pub const BURST_LOOP: u32 = 0x08_BB12;
    pub const GONE: u32 = 0x08_BB84;
}

/// HUD task of each player (`system::player_hud`).
pub mod player_hud {
    /// Large messages: letter bank, end of text, position and palette by
    /// player, and the area that is cleared.
    pub const BIG_FONT: u16 = 0x400;
    pub const BIG_TEXT_END: u8 = 0xFF;
    pub const MSG_POS: [u16; 2] = [0x7063, 0x7343];
    pub const MSG_PALETTE: u8 = 3;
    pub const TEXT_INSERT_COIN: u32 = 0x27_85C4;
    pub const TEXT_PUSH_START: u32 = 0x27_85D0;
    pub const TEXT_CONTINUE: u32 = 0x27_85DC;
    pub const TEXT_GAME_OVER: u32 = 0x27_85E8;
    pub const TEXT_PLEASE_WAIT: u32 = 0x27_85F4;
    pub const MSG_CLEAR_POS: [u16; 2] = [0x7043, 0x72C3];
    pub const MSG_BLANK: u16 = 0x300;
    pub const MSG_CLEAR_SIZE: (u16, u16) = (0x10, 3);
    /// Fixed labels (by player): name, life frame and blocks.
    pub const LABEL_POS: [u16; 2] = [0x7065, 0x73E5];
    pub const LABEL_TEXT: [u32; 2] = [0x27_85B8, 0x27_85BE];
    pub const LABEL_ATTR: u16 = 0x5300;
    /// Spare lives: position by player, attributes and characters.
    pub const LIVES_POS: [u16; 2] = [0x70E5, 0x7465];
    pub const LIVES_ATTR: u16 = 0x5300;
    pub const DIGIT_0: u16 = 0x30;
    pub const DIGIT_BLANK: u16 = 0x20;
    pub const LIFE_FRAME_POS: [u16; 2] = [0x7044, 0x73C4];
    pub const LIFE_FRAME_LEFT: u16 = 0x7AA5;
    pub const LIFE_FRAME_MID: u16 = 0x7AA6;
    pub const LIFE_FRAME_RIGHT: u16 = 0x7AAF;
    pub const LIFE_FRAME_LEN: u16 = 6;
    /// Slug's health bar: state in `BAR_STATE` (0 without a Slug, 1 filling up,
    /// 2 up to date), 16.16 position in `BAR`, speed of the spring in
    /// `BAR_VEL`; Slug's health and blinking threshold; normal and blinking
    /// attributes; pieces.
    pub const BAR_POS: u32 = BAR;
    pub const SLUG_HP: u32 = 0x10_05E6;
    pub const BAR_LOW: u16 = 0x11;
    pub const BAR_FILL_STEP: i16 = 2;
    pub const BAR_ATTR: u16 = 0x7A00;
    pub const BAR_ATTR_BLINK: u16 = 0xDA00;
    pub const BAR_PIECE: u16 = 8;
    pub const BAR_LEFT: u16 = 0xA5;
    pub const BAR_FULL: u16 = 0xAE;
    pub const BAR_EMPTY: u16 = 0xA6;
    pub const BAR_RIGHT: u16 = 0xAF;
    pub const LABEL_BLOCKS: [[(u16, u16, u16, u16); 2]; 2] =
        [[(0x7143, 0x7AB0, 8, 3), (0x71C3, 0x7AE4, 4, 1)], [(0x72C3, 0x7AB0, 8, 3), (0x7343, 0x7AE4, 4, 1)]];
    /// Score display: score (7 digits from byte 1), not drawn in modes
    /// `NO_SCORE_MODES` (from `script::KEY_LATCH[0]`).
    pub const SCORE_DIGITS: [u32; 2] = [0x10_6E95, 0x10_6E9D];
    pub const SCORE_POS: [u16; 2] = [0x7063, 0x73C3];
    pub const SCORE_ATTR: u16 = 0x2300;
    pub const SCORE_LEN: u32 = 7;
    pub const NO_SCORE_MODES: [u8; 3] = [0xB, 0xC, 0xD];
    /// Ammo and bombs: they blink for `COUNTER_BLINK` frames on changing.
    pub const COUNTER_BLINK: u8 = 4;
    pub const COUNTER_ATTR: [u16; 2] = [0xE300, 0xF300];
    pub const AMMO_POS: [u16; 2] = [0x71A4, 0x7324];
    /// Pistol: infinity symbol (three characters, right to left).
    pub const AMMO_INFINITE: u16 = 0xE3F2;
    pub const BOMBS_POS: [u16; 2] = [0x7204, 0x7384];
    /// Frame of bombs (soldier) or of shells (Slug).
    pub const BOMBS_FRAME_POS: [u16; 2] = [0x71C3, 0x7343];
    pub const BOMBS_FRAME: [u16; 2] = [0x7AE4, 0x7AE0];
    /// Fields of the soldier: ammo, weapon with ammo?, bombs.
    pub const SOLDIER_AMMO: u32 = 0x82;
    pub const SOLDIER_HAS_AMMO: u32 = 0x71;
    pub const SOLDIER_BOMBS: u32 = 0x80;
    /// The Slug's projectiles.
    pub const SLUG_SHELLS: u32 = 0x10_0580 + 0x90;
    /// Fields of the HUD task.
    pub const BUSY: u32 = 0x20;
    pub const WAITING: u32 = 0x21;
    pub const PLAYER: u32 = 0x70;
    pub const SLOT: u32 = 0x72;
    pub const GAUGE_CACHE: u32 = 0x76;
    pub const LIVES: u32 = 0x77;
    pub const ENTITY: u32 = 0x78;
    pub const RESUME: u32 = 0x7C;
    pub const SAVED_KEY: u32 = 0x82;
    pub const BLINK: [u32; 2] = [0x84, 0x85];
    pub const BAR: u32 = 0x86;
    pub const BAR_VEL: u32 = 0x8A;
    pub const AMMO: u32 = 0x8E;
    pub const BOMBS: u32 = 0x90;
    pub const BAR_STATE: u32 = 0x92;
    pub const IN_SLUG: u32 = 0x93;
    /// Soldier's task: active (`+$66`), flags of `+$13` (bit 0 = dead).
    pub const ENTITY_ACTIVE: u32 = 0x66;
    pub const DEAD: u8 = 1 << 0;
    pub const FLAG2_BIT3: u8 = 1 << 3;
    pub const FREEZE_TIMER: u8 = 0x3C;
    /// Script task (its `TIMER_B` nonzero = does not respond) and pause.
    pub const SCRIPT_TASK: u32 = 0x10_01C0;
    pub const SCRIPTED_PAUSE: u32 = 0x10_E39C;
    /// 0xFF = the scene must wait this frame.
    pub const HOLD_SCENE: u32 = 0x10_6ED6;
    /// Start state of each player (BIOS): 0 nothing, 1 playing/entering, 2
    /// continuing, 3 finished.
    pub const START_STATE: u32 = 0x10_FDB6;
    pub const KEYS: u32 = 0x10_6ECC;
    pub const SCENE: u32 = 0x10_6ECE;
    pub const MISSION: u32 = 0x10_6ED0;
    pub const LAST_MISSION: u8 = 6;
    pub const SCENE_BUSY: u32 = 0x10_6ED2;
    pub const SCENE_LOADED: u32 = 0x10_6ED3;
    pub const RANK_TIMER: u32 = 0x10_6E92;
    pub const CONTROL_LAYOUT: u32 = 0x10_6F2A;
    pub const TWO_PLAYER_LAYOUT: u8 = 2;
    pub const ONE_ALIVE_DELAY: u8 = 0x1E;
    pub const BIOS_SLOTS: u32 = 0x10_FD83;
    pub const BIOS_CONTINUE: u32 = 0x10_FD8A;
    pub const DEMO_SELECT: u32 = 0x10_007B;
    pub const FREE_HANDLER: u32 = 0x400;
    /// ROM tables: demo states, pointers to credits, soldier's tasks (task,
    /// routine), descriptor rows.
    pub const DEMO_STATES: u32 = 0x02_5770;
    pub const CREDITS: u32 = 0x02_674A;
    pub const SOLDIERS: u32 = 0x02_5AC8;
    pub const ROWS: [u32; 2] = [0x02_54A8, 0x02_5588];
    pub const IDLE_ROW: [u32; 2] = [0x02_5488, 0x02_5498];
    /// Pointer tables by player (P1, P2).
    pub const SCORES: u32 = 0x02_594A;
    pub const BOMB_GAUGES: u32 = 0x02_5942;
    pub const GAME_OVER_TEXT: u32 = 0x02_5922;
    pub const CONTINUE_TASKS: u32 = 0x02_5B2C;
    pub const WATCH_TASKS: u32 = 0x02_5CC6;
    pub const MSG_CLEAR: u32 = 0x02_5668;
    pub const MSG_INSERT_COIN: u32 = 0x02_5670;
    pub const MSG_PUSH_START: u32 = 0x02_5678;
    pub const MSG_PLEASE_WAIT: u32 = 0x02_5680;
    pub const MSG_GAME_OVER: u32 = 0x02_5690;
    pub const DRAW_LIFE: u32 = 0x02_5698;
    pub const DRAW_BOMBS: u32 = 0x02_56A0;
    pub const DRAW_SCORE: u32 = 0x02_56A8;
    /// Drawings of the setup (P1, P2).
    pub const DRAW_LABELS: [u32; 2] = [0x02_5F02, 0x02_5F4A];
    pub const DRAW_CONTINUES: [u32; 2] = [0x02_60E2, 0x02_60EA];
    pub const DRAW_LIFE_BAR: [u32; 2] = [0x02_614E, 0x02_6156];
    /// Continues: the player's counter (byte `+7` of their score, up to
    /// `MAX_CONTINUES`) and total of the saved game (saturated).
    pub const CONTINUES: u32 = 7;
    pub const MAX_CONTINUES: u8 = 9;
    pub const SAVED_CONTINUES: [u32; 2] = [0x10_E3A2 + 0x18, 0x10_E3A2 + 0x19];
    pub const SCORE_BLOCKS: [u32; 2] = [0x10_6E94, 0x10_6E9C];
    pub const CONTINUE_MARK: u32 = 0x09_B872;
    pub const MARK_PLAYER: u32 = 0x98;
    /// Bomb indicator.
    pub const BOMB_GAUGE: [u32; 2] = [0x10_6F4C, 0x10_6F4E];
    pub const GAUGE_AT: [u16; 2] = [0x707C, 0x72FC];
    pub const GAUGE_CELLS: u8 = 14;
    pub const GAUGE_FULL: u16 = 0x238A;
    pub const GAUGE_EMPTY: u16 = 0x2320;
    pub const COLUMN: u16 = 0x20;
    pub const BLINK_MASK: u8 = 0x1F;
    pub const BLINK_OFF: u8 = 0x18;
    pub const DONE_DELAY: u8 = 0x1E;
    /// States (routines of the task).
    pub const INSERT_COIN: u32 = 0x02_57EC;
    pub const INSERT_COIN_RUN: u32 = 0x02_57FA;
    pub const PUSH_START: u32 = 0x02_5882;
    pub const PUSH_START_RUN: u32 = 0x02_5890;
    pub const WAIT_SPAWN: u32 = 0x02_5952;
    pub const WAIT_SPAWN_RUN: u32 = 0x02_596A;
    pub const BIND: [u32; 3] = [0x02_59A0, 0x02_59AC, 0x02_59B8];
    pub const PLAYING: u32 = 0x02_59FC;
    pub const IN_PLAY: u32 = 0x02_5A0E;
    pub const RESPAWN: u32 = 0x02_5AD8;
    pub const GAME_OVER: u32 = 0x02_5B34;
    pub const GAME_OVER_WAIT: u32 = 0x02_5BCE;
    pub const COUNTDOWN: u32 = 0x02_5C44;
    pub const COUNTDOWN_RUN: u32 = 0x02_5C80;
    pub const WATCH: u32 = 0x02_5CCE;
    pub const WATCH_RUN: u32 = 0x02_5D0E;
    pub const WATCH_END: u32 = 0x02_5D5C;
    pub const FINAL: u32 = 0x02_5D64;
    pub const FINAL_RUN: u32 = 0x02_5D8A;
    pub const DONE: u32 = 0x02_5DD2;
    pub const DONE_RUN: u32 = 0x02_5E00;
    pub const PLEASE_WAIT: u32 = 0x02_5E48;
    pub const PLEASE_WAIT_RUN: u32 = 0x02_5E56;
}

/// Mission time (`system::rank`).
pub mod rank {
    /// Seconds left (more than `MAX` = no limit).
    pub const TIME: u32 = super::script::RANK_TIMER;
    pub const MAX: u16 = 99;
    /// BIOS setting that picks the initial time and time table.
    pub const BIOS_SETTING: u32 = 0x10_FD8C;
    pub const START_TIMES: u32 = 0x07_9968;
    /// Fix layer position of the tens and of the units.
    pub const AT: [u16; 2] = [0x7243, 0x7283];
    pub const COLUMN: u16 = 0x20;
    pub const ROW_STEP: u16 = 0x10;
    /// First character of each digit 0–9 and of "no limit" and blank.
    pub const DIGITS: u32 = 0x28_DECC;
    pub const INFINITE: (u16, u16) = (0x63B6, 0x63B8);
    pub const BLANK: u16 = 0x4B40;
    /// Players' tasks and bit 3 of `+$8D` (for the countdown).
    pub const PLAYER_TASKS: [u32; 2] = [0x10_0440, 0x10_04E0];
    pub const PLAYER_FLAGS: u32 = 0x8D;
    pub const PLAYER_FLAG3: u8 = 1 << 3;
    pub const SCENE_LOADED: u32 = super::scene::LOADED;
    pub const SCRIPTED_PAUSE: u32 = 0x10_E39C;
    pub const FRAME: u32 = super::system::FRAME_COUNTER;
    /// With this time or less it blinks and beeps every second.
    pub const HURRY: u16 = 10;
    pub const HURRY_MASK: u8 = 0x10;
    pub const SOUND_TICK: u16 = 0x10D7;
    /// Only counts below this value.
    pub const COUNTING_BELOW: u16 = 0x64;
    /// Fields of the task and its routines.
    pub const DELAY: u32 = 0x30;
    pub const START_DELAY: u16 = 0x5A;
    pub const WAITING: u32 = 0x21;
    pub const TASK: u32 = 0x00_1B4C;
    pub const DELAY_RUN: u32 = 0x00_1B70;
    pub const RUN: u32 = 0x00_1B80;
    pub const WAIT_RUN: u32 = 0x00_1C34;
    /// "TIME UP" notice: shows it for a while, clears it and releases the owner
    /// (`WAITING` to 0).
    pub const TIME_UP: u32 = 0x04_6A48;
    pub const TIME_UP_LOOP: u32 = 0x04_6A66;
    pub const TIME_UP_TIMER: u32 = 0x70;
    pub const TIME_UP_SHOW: u16 = 0x5A;
    pub const TIME_UP_AT: u16 = 0x71AF;
    pub const TIME_UP_PAL: u16 = 4;
    pub const TIME_UP_TEXT: u32 = 0x28_DEBC;
    pub const TIME_UP_CLEAR: u32 = 0x28_DEC4;
}

/// Fix layer texts the game keeps on top of everything: credits (arcade and
/// console) and difficulty level (arcade).
pub mod hud {
    /// Digits of the last number in hexadecimal and their characters.
    pub const HEX_DIGITS: u32 = 0x10_E21E;
    pub const HEX_CHARS: u32 = 0x05_D71C;
    /// 2 × 2 glyphs of the digits (`NUMBER_BLANK` = blank) and the step between
    /// glyphs of a list.
    pub const NUMBER_GLYPHS: u32 = 0x05_D864;
    pub const NUMBER_BLANK: u16 = 0x10;
    pub const GLYPH_STEP: u16 = 0x40;
    pub const GLYPH_END: u16 = 0xFFFF;
    /// What must be drawn: bit 0 = credits, bit 1 = clear credits, bit 2 =
    /// level, bit 3 = clear level.
    pub const FLAGS: u32 = 0x10_81BE;
    pub const DRAW_CREDITS: u8 = 1 << 0;
    pub const CLEAR_CREDITS: u8 = 1 << 1;
    pub const DRAW_LEVEL: u8 = 1 << 2;
    pub const CLEAR_LEVEL: u8 = 1 << 3;
    /// What the scenes request every frame (credits and level).
    pub const EVERY_FRAME: u8 = DRAW_CREDITS | DRAW_LEVEL;
    /// Bit 4: repeats the preparation of the attributes (changes nothing).
    pub const ATTR_AGAIN: u8 = 1 << 4;
    /// Arcade BIOS setting: bit 1 = do not show credits, bit 0 = do not show
    /// level.
    pub const BIOS_HIDE: u32 = 0x10_FD91;
    pub const HIDE_CREDITS: u8 = 1 << 1;
    pub const HIDE_LEVEL: u8 = 1 << 0;
    /// Number of arcade slots (1 = one counter per player).
    pub const BIOS_SLOTS: u32 = 0x10_FD83;
    /// Credits (BCD, one per player): on arcade the BIOS copy if valid,
    /// otherwise that of the backup RAM; on console the game's.
    pub const CREDITS_MVS: u32 = 0x10_FE00;
    pub const CREDITS_MVS_VALID: u32 = 0x10_FE80;
    pub const CREDITS_BACKUP: u32 = 0xD0_0034;
    pub const CREDITS_AES: u32 = 0x10_81BF;
    /// Character attributes (palette and bank) and blank character.
    pub const ATTR: u16 = 0x2300;
    pub const BLANK: u8 = b' ';
    /// "CREDITS " (the S is dropped with fewer than 2 credits).
    pub const CREDITS_TEXT: &[u8; 8] = b"CREDITS ";
    /// Fix layer positions (VRAM address; +0x20 = next column, +1 = next row).
    pub const CREDITS_P1: u16 = 0x707D;
    pub const CREDITS_P2: u16 = 0x737D;
    pub const COLUMN: u16 = 0x20;
    /// Stretches that are cleared: (start, characters).
    pub const CREDITS_CLEAR: [(u16, u16); 2] = [(0x701D, 16), (0x72FD, 17)];
    pub const CREDITS_AREA: [(u16, u16); 4] = [(0x701D, 3), (0x719D, 4), (0x72FD, 4), (0x749D, 4)];
    /// Level: "LEVEL-" in its own characters followed by the digit.
    pub const LEVEL_POS: u16 = 0x721D;
    pub const LEVEL_TILES: [u8; 6] = [0x20, 0x8B, 0x8C, 0x8D, 0x8E, 0x8F];
    pub const LEVEL_CLEAR: u16 = 8;
    /// Visible area of the fix layer: only written inside it.
    pub const FIX_FIRST: u16 = 0x7000;
    pub const FIX_LAST: u16 = 0x74FF;
    /// Frame cleared at the start of each scene: (start, columns, rows).
    pub const BORDER: [(u16, u16, u16); 4] = [(0x7000, 40, 2), (0x701E, 40, 2), (0x7000, 1, 32), (0x74E0, 1, 32)];
    /// Variant with a taller lower strip (6 rows from `$701A`).
    pub const BORDER_TALL: [(u16, u16, u16); 2] = [(0x7000, 40, 2), (0x701A, 40, 6)];
}

/// Sprite animation scripts: each task with a sprite has a cursor in a ROM
/// script (1-byte commands + arguments) that draws a frame, waits, jumps,
/// changes task fields...
pub mod anim {
    /// Fields of the task.
    pub const CURSOR: u32 = 0x3C;
    /// Last frame command (to repeat it).
    pub const LAST_SPRITE: u32 = 0x40;
    /// Frames since the script started (saturates at 0xFF).
    pub const STEPS: u32 = 0x3B;
    /// Frames left of the current wait.
    pub const WAIT: u32 = 0x46;
    /// Turns left of the current loop.
    pub const LOOP: u32 = 0x47;
    /// Fields of the task's sprite.
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const ATTR: u32 = 0x38;
    pub const FLIP: u32 = 0x3A;
    pub const SHRINK_X: u32 = 0x33;
    pub const SHRINK_Y: u32 = 0x32;
    pub const SPRITE_ENTRY: u32 = 0x14;
    pub const SPRITE_ENTRY_ALT: u32 = 0x1C;
    pub const HITBOX: u32 = 0x48;
    pub const FIELD_4C: u32 = 0x4C;
    pub const FIELD_60: u32 = 0x60;
    pub const STATE_6B: u32 = 0x6B;
    pub const STATE_8D: u32 = 0x8D;
    /// Flags of `FLAGS4`: the script is running.
    pub const FLAGS4_RUNNING: u8 = 1 << 5;
    /// Writes the high byte of the word `COOLDOWN`.
    pub const FLAGS_HIDDEN: u8 = 1 << 2;
    pub const FLAGS_SKIP_HIDDEN: u8 = 1 << 3;
    pub const FLAGS_PARITY: u8 = 1 << 4;
    pub const FLAGS_PARITY_CHECK: u8 = 1 << 5;
    pub const FLAGS_BACK_LAYER: u8 = 1 << 6;
    /// Routine table of the script commands. Original:
    /// `Script_OpcodeTable_028cf0`.
    pub const OP_ROUTINES: u32 = 0x02_8CF0;
    /// Commands.
    pub const OP_WAIT: u8 = 0x00;
    pub const OP_JUMP: u8 = 0x01;
    pub const OP_SPRITE: u8 = 0x02;
    pub const OP_LOOP: u8 = 0x03;
    pub const OP_SOUND: u8 = 0x04;
    pub const OP_SET_BYTE: u8 = 0x05;
    pub const OP_SET_WORD: u8 = 0x06;
    pub const OP_SET_LONG: u8 = 0x07;
    pub const OP_CALL: u8 = 0x08;
    pub const OP_SET_HITBOX: u8 = 0x09;
    pub const OP_SET_4C: u8 = 0x0A;
    pub const OP_SET_60: u8 = 0x0B;
    pub const OP_COPY_ENTRY: u8 = 0x0C;
    pub const OP_AND_BYTE: u8 = 0x0D;
    pub const OP_AND_WORD: u8 = 0x0E;
    pub const OP_AND_LONG: u8 = 0x0F;
    pub const OP_OR_BYTE: u8 = 0x10;
    pub const OP_OR_WORD: u8 = 0x11;
    pub const OP_OR_LONG: u8 = 0x12;
    pub const OP_EOR_BYTE: u8 = 0x13;
    pub const OP_EOR_WORD: u8 = 0x14;
    pub const OP_EOR_LONG: u8 = 0x15;
    pub const OP_REPEAT: u8 = 0x16;
    pub const OP_SPRITE_PARITY: u8 = 0x17;
    pub const OP_SPRITE_PARITY_CONT: u8 = 0x18;
    pub const OP_SET_70: u8 = 0x19;
    pub const OP_WAIT_TABLE: u8 = 0x1A;
    pub const OP_INDEX_18: u8 = 0x1B;
    pub const OP_INDEX_1C: u8 = 0x1C;
    pub const OP_BACK: u8 = 0x1D;
    /// Frame at the task's position, without offset or clipping.
    pub const OP_SPRITE_AT_TASK: u8 = 0x1E;
    pub const OP_SOUND_STOP: u8 = 0x1F;
    pub const OP_COUNT: u8 = 0x20;
    /// Fields of a frame command: flags, graphic, attributes and offset.
    pub const SPR_FLAGS: u32 = 1;
    pub const SPR_GFX: u32 = 2;
    pub const SPR_ATTR: u32 = 6;
    pub const SPR_DX: u32 = 8;
    pub const SPR_DY: u32 = 10;
    pub const SPR_LEN_ABS: u32 = 8;
    pub const SPR_LEN_REL: u32 = 12;
    /// Bits of `SPR_FLAGS`.
    pub const SPR_FLIP: u8 = 0x03;
    pub const SPR_SKIP_IF_HIDDEN: u8 = 1 << 2;
    pub const SPR_ABSOLUTE: u8 = 1 << 3;
    pub const SPR_PARITY: u8 = 1 << 4;
    /// "Unchanged" attributes.
    pub const KEEP: u16 = 0xFFFF;
    /// Outside this box (screen coordinates) nothing is drawn.
    pub const CLIP_X: (i16, i16) = (-0x100, 0x200);
    pub const CLIP_Y: (i16, i16) = (0, 0x300);
    /// ROM table with the step back of `OP_BACK` by argument.
    pub const BACK_TABLE: u32 = 0x02_93E4;
    /// Debug variable (like `input::INPUT_GATE`, the low byte).
    pub const DEBUG: u32 = 0x10_0001;
    /// Bit of the debug variable (`INPUT_GATE`) that draws everything.
    pub const DEBUG_DRAW_ALL: u8 = 1 << 1;
    pub const DEBUG_HITBOX: u8 = 1 << 4;
    /// With `DEBUG_HITBOX`, on the players: if `+$8D` has bit 2 the sprite
    /// entry is that of `+$1C` (`$02F84A`).
    pub const DEBUG_ENTRY_FLAGS: u32 = 0x8D;
    pub const DEBUG_ENTRY_BIT: u8 = 1 << 2;
    pub const DEBUG_ENTRY_ALT: u32 = 0x1C;
    /// Original routines used by the script.
    pub const WORLD_TO_SCREEN: u32 = 0x04_40D0;
    pub const ALLOC_SPRITE: u32 = 0x00_236E;
    /// Task fields the commands can change (`< TASK_FIELDS`).
    pub const TASK_FIELDS: u16 = 0xA0;
    /// Byte of `FLAGS2` that prevents using the alternative entry.
    pub const FLAGS2_NO_ALT: u8 = 1 << 0;
    /// Bits of `task::FLAGS3`: use the alternative entry.
    pub const FLAGS3_ALT: u8 = 1 << 7;
    pub const FLAGS3_ALT_REQUEST: u8 = 1 << 0;
    /// Bit of `task::TIMER_C` that limits when it is drawn.
    pub const TIMER_C_GATED: u8 = 1 << 0;
    pub const STATE_6B_DRAW: u8 = 1 << 6;
    pub const STATE_6B_PLAYER: u8 = 1 << 0;
    /// Depth: attributes in this range carry the depth computed from Y.
    pub const DEPTH_ATTR_FIRST: u16 = 0x4000;
    pub const DEPTH_ATTR_SPAN: u16 = 0x7FFF;
    pub const DEPTH_KEEP: u16 = 0xE01F;
    /// `$02813C` clears bits 2–4 of the attributes it receives.
    pub const ATTR_AT_MASK: u16 = 0xFFE3;
    /// Sprite slots per task, and entries of the game's area among which one
    /// that already has the same graphics is looked for.
    pub const MAX_ENTRIES: u16 = 3;
    pub const SHARED_SEARCH: u16 = 47;
    pub const ENTRY_IN_USE: u8 = 0x84;
    /// First byte of an entry taken exclusively (`$0029F2`).
    pub const ENTRY_OWNED: u8 = 5;
    /// Read position of the ring of free entries.
    pub const FREE_READ: u32 = 0x10_82C4;
    /// Camera: position (subtracted to convert to screen) and screen Y.
    pub const CAMERA_X: u32 = 0x10_6F50;
    pub const CAMERA_Y: u32 = 0x10_6F54;
    pub const SCREEN_Y_BASE: u16 = 0x200;
}

/// Title screen (the first scene: animated logos, copyright, countdown and
/// "PUSH START" / "INSERT COIN").
pub mod title {
    /// Routine of the scripted animation that runs on each sprite.
    pub const ANIM_RUN: u32 = 0x02_8D70;
    /// Routines of the scene's tasks.
    pub const START: u32 = 0x09_1338;
    pub const IDLE: u32 = 0x09_13AA;
    pub const COUNTDOWN: u32 = 0x09_1578;
    pub const COUNTDOWN_TICK: u32 = 0x09_1594;
    pub const TEXT: u32 = 0x09_1514;
    pub const TEXT_HIDDEN: u32 = 0x09_152C;
    pub const TEXT_SHOWN: u32 = 0x09_1558;
    pub const SPRITE_ANIM: u32 = 0x09_150C;
    /// The four sprites: (routine, graphics, x, y, attributes, script), in
    /// order of creation.
    pub const SPRITES: [(u32, u16, u16, u16, u16, u32); 4] = [
        (0x09_148C, 0xDA, 0x20, 0x138, 0xE000, 0x2F_504A),
        (0x09_144A, 0xD9, 0x130, 0x180, 0xD000, 0x2F_503E),
        (0x09_1408, 0xDE, 0xA0, 0x180, 0x2000, 0x2F_5056),
        (0x09_14CE, 0xDD, 0x90, 0x160, 0x0000, 0x2F_5062),
    ];
    /// Initial position of the scene and state (bytes `+$20`/`+$21`).
    pub const POS: (u16, u16) = (0x90, 0x1C0);
    pub const STATE: [u32; 2] = [0x20, 0x21];
    /// Fields of the text task: counter, value and blinking period.
    pub const BLINK_TIMER: u32 = 0x82;
    pub const BLINK_AUX: u32 = 0x84;
    pub const BLINK_PERIOD_FIELD: u32 = 0x86;
    pub const BLINK_PERIOD: u16 = 0x10;
    /// Copyright: position, text (ROM) and attributes.
    pub const COPYRIGHT_POS: u16 = 0x711B;
    pub const COPYRIGHT_TEXT: u32 = 0x2F_4C98;
    pub const COPYRIGHT_ATTR: u16 = 0x2300;
    /// Blinking message: area (2 rows), clearing attributes, and ROM table with
    /// one message per credit state (character lists ended by `0xFFFF`).
    pub const MESSAGE_POS: u16 = 0x7158;
    pub const MESSAGE_BLANK: u16 = 0x3480;
    pub const MESSAGE_COLS: u16 = 0x14;
    pub const MESSAGES: u32 = 0x2F_4CB8;
    /// Countdown: label (ROM), position, digits and attributes.
    pub const TIMER_LABEL: u32 = 0x2F_4CB2;
    pub const TIMER_LABEL_POS: u16 = 0x7236;
    pub const TIMER_DIGITS: [u16; 2] = [0x72B6, 0x72D6];
    pub const TIMER_ATTR: u16 = 0x5300;
    /// Large sign of the alternate mode: two blocks (position, first character)
    /// of columns × rows.
    pub const BANNER: [(u16, u16); 2] = [(0x71C3, 0xC8C0), (0x71C7, 0xC9C0)];
    pub const BANNER_SIZE: (u16, u16) = (0x0C, 4);
}

/// Fix layer: codes of the texts.
pub mod fix {
    pub const TEXT_END: u8 = 0xFE;
    pub const TEXT_NEWLINE: u8 = 0xFD;
    pub const LIST_END: u16 = 0xFFFF;
    /// Next row of characters within a block.
    pub const TILE_ROW_STEP: u16 = 0x10;
}

/// Credit state for the title messages (bits).
pub mod credits {
    pub const P1: u16 = 1 << 0;
    pub const P2: u16 = 1 << 1;
    pub const CONSOLE: u16 = 1 << 2;
}

/// Adding sprites to the draw list (`system::sprite`).
pub mod sprite_draw {
    /// End of the store of column records (in bytes from `sprites::RECORDS`)
    /// and its address.
    pub const RECORDS_BYTES: u16 = 0x11D0;
    /// Task fields read by the generic drawing of an entity
    /// (`Sprite_Dispatch_05CA2A` / `05CA60`): position (high X, low Y), key,
    /// palette, shrinks, flip and graphic.
    pub const ENT_POS: u32 = 0x22;
    pub const ENT_KEY: u32 = 0x38;
    pub const ENT_PALETTE: u32 = 0x14;
    pub const ENT_SHRINK_V: u32 = 0x33;
    pub const ENT_SHRINK_H: u32 = 0x32;
    pub const ENT_FLIP: u32 = 0x3A;
    pub const ENT_GFX: u32 = 0x3C;
    /// With this bit of `+$12` the position is projected towards the camera's
    /// centre (`camera::LIMIT_X/Y`) by the shrink.
    pub const ENT_FLAGS: u32 = 0x12;
    pub const ENT_PROJECTED: u8 = 0x04;
    pub const RECORDS_END: u32 = super::sprites::RECORDS + RECORDS_BYTES as u32;
    /// SCB4 (X << 7) between these values = invisible column (between the right
    /// edge and the wrap on the left).
    pub const OFFSCREEN_FIRST: u16 = 0xA000;
    pub const OFFSCREEN_END: u16 = 0xF800;
    /// Step in SCB4 of an unshrunk 16-pixel column.
    pub const COLUMN_STEP: u16 = 0x800;
    /// Temporaries of the horizontal shrink: fraction accumulator and step.
    pub const SHRINK_FRACTION: u32 = 0x10_E1ED;
    pub const SHRINK_STEP: u32 = 0x10_E1EE;
    /// Vertical shrink table of the pieces of up to 16 tiles (row = tiles − 1,
    /// column = low nibble of the shrink).
    pub const SHRINK_V_TABLE: u32 = 0x05_A8BA;
    /// Reflection in the water: off if this byte is not 0 (it is the same as
    /// `script::KEY_LATCH[0]`, at `0xFF` outside the game), only with the
    /// camera up to `WATER_CAMERA_MAX`; the collision map is looked at
    /// `WATER_PROBE_DY` below the task and the water is cell `WATER_CELL`. The
    /// water line is at world Y `WATER_LINE_Y` and the reflection is drawn with
    /// this vertical shrink.
    pub const WATER_OFF: u32 = 0x10_6ECE;
    pub const WATER_CAMERA_MAX: i16 = 0x780;
    pub const WATER_PROBE_DY: u16 = 8;
    pub const WATER_CELL: u8 = 0x3A;
    pub const WATER_LINE_Y: u16 = 0xE8;
    pub const REFLECTION_SHRINK_V: u8 = 0x7F;
    /// Screen height in the world → screen step.
    pub const SCREEN_HEIGHT: u16 = 0x180;
    /// Collision map: origin, first tile and cells (4 KB: blocks of 2 columns ×
    /// 64 rows of 8×8).
    pub const COLLMAP: u32 = 0x10_6F6C;
    pub const CM_ORIGIN_X: u32 = 0x04;
    pub const CM_ORIGIN_Y: u32 = 0x08;
    pub const CM_TILE_X: u32 = 0x22;
    pub const CM_TILE_Y: u32 = 0x24;
    pub const CM_CELLS: u32 = 0x7C;
}

/// Scene loader: cameras / scroll layers and level state.
pub mod scene {
    /// ROM table with a pair (scroll script, layers) per scene.
    pub const TABLE: u32 = 0x09_16C8;
    pub const TABLE_ENTRY: u32 = 8;
    /// Current scroll script (run by the scroll machine).
    pub const SCRIPT_PC: u32 = 0x10_815C;
    /// Layers of the scene: records of 14 bytes {type, -, camera.l, box[4
    /// words]} ended by one of type `LAYER_END`, whose byte 1 says how many
    /// hardware sprites are reserved at the end.
    pub const LAYER_SIZE: u32 = 14;
    pub const LAYER_TYPE: u32 = 0;
    pub const LAYER_END_RESERVE: u32 = 1;
    pub const LAYER_CAMERA: u32 = 2;
    pub const LAYER_BOX: u32 = 6;
    pub const LAYER_END: u8 = 2;
    /// Type 0: sprites of the high area (from the cut); other: of the low one.
    pub const LAYER_HIGH: u8 = 0;
    /// Each layer uses a window of 32 sprite columns.
    pub const LAYER_SPRITES: u16 = 0x20;
    pub const LAYER_ROWS: u32 = 0x400;
    /// The four cameras (layer context, `0x7C` bytes each).
    pub const CAMERAS: [u32; 4] = [0x10_6F6C, 0x10_7FE8, 0x10_8064, 0x10_80E0];
    /// Fields of a camera.
    pub const C_POS: [u32; 2] = [0x00, 0x02];
    pub const C_LONGS: [u32; 2] = [0x04, 0x08];
    pub const C_FLAGS: u32 = 0x0C;
    pub const C_LINK: u32 = 0x0E;
    pub const C_BOX: u32 = 0x16;
    pub const C_WORDS: [u32; 4] = [0x1E, 0x20, 0x22, 0x24];
    pub const C_SPRITE_BASE: u32 = 0x28;
    pub const C_ORIGIN: [u32; 2] = [0x2A, 0x2C];
    pub const C_ROWS: u32 = 0x32;
    pub const C_ROWS_LEN: u32 = 32;
    pub const C_SCALE: [u32; 2] = [0x74, 0x76];
    pub const C_SCALE_ONE: u16 = 0x100;
    pub const C_FLAG72: u32 = 0x72;
    pub const C_LONG78: u32 = 0x78;
    /// Collision map of the first camera (4 KB, see `sprite_draw`).
    pub const COLLMAP_CELLS: u32 = 0x10_6F6C + 0x7C;
    pub const COLLMAP_LEN: u32 = 0x1000;
    /// Main camera: X, Y, Z (16.16 longs), and other words.
    pub const CAMERA_X: u32 = 0x10_6F50;
    pub const CAMERA_Y: u32 = 0x10_6F54;
    pub const CAMERA_Z: u32 = 0x10_6F58;
    pub const CAMERA_W5C: u32 = 0x10_6F5C;
    pub const CAMERA_W5E: u32 = 0x10_6F5E;
    /// View limits: (variable, initial value).
    pub const VIEW_INIT: [(u32, u16); 9] = [
        (0x10_8160, 0),
        (0x10_8162, 0),
        (0x10_8164, 0xA0),
        (0x10_8166, 0x180),
        (0x10_8168, 0),
        (0x10_816A, 0),
        (0x10_816C, 0xFFFF),
        (0x10_816E, 0xFFFF),
        (0x10_8170, 0),
    ];
    /// Copies of the camera at the start (Z, high X, `W5C`).
    pub const START_W5C: u32 = 0x10_8172;
    pub const START_X: u32 = 0x10_8174;
    pub const START_Z: u32 = 0x10_8176;
    pub const FROZEN: u32 = 0x10_8179;
    /// Vertical smoothing of the camera (target and speed).
    pub const SMOOTH: [u32; 2] = [0x10_817A, 0x10_817E];
    /// Mission bytes and words set to 0 on loading.
    pub const CLEAR_BYTES: [u32; 2] = [0x10_E39C, 0x10_E39D];
    pub const CLEAR_WORDS: [u32; 19] = [
        0x10_6F42, 0x10_E27C + 0x30, 0x10_E2AE + 0x30,
        0x10_E2F2, 0x10_E2F4, 0x10_E2F6, 0x10_E2F8,
        0x10_E33A, 0x10_E33C, 0x10_E33E, 0x10_E340,
        0x10_E362, 0x10_E364, 0x10_E366, 0x10_E368,
        0x10_6F4C, 0x10_6F4E, 0x10_E47E, 0x10_E480,
    ];
    pub const CLEAR_WORD_LAST: u32 = 0x10_E482;
    /// The scene is loaded.
    pub const LOADED: u32 = 0x10_6ED3;
    /// Pointer by mission (`script::KEY_LATCH[0]` = mission, `MISSIONS` entries
    /// in table `MISSION_TABLE`; otherwise, `NIL`).
    pub const MISSION_PTR: u32 = 0x10_81B2;
    pub const MISSION_TABLE: u32 = 0x04_CB44;
    pub const MISSIONS: u8 = 6;
    pub const MISSION_KEY: u32 = 0x10_6ECE;
    pub const NIL: u32 = 0xFFFF_FFFF;
}

/// Scroll script machine (`scene::SCRIPT_PC`): position of the main camera,
/// limits, mission progress and vertical smoothing. Several addresses match
/// those of `scene` (which initialises them).
pub mod scroll {
    pub const PC: u32 = super::scene::SCRIPT_PC;
    /// Position X, smoothed Y and real Y (16.16 longs).
    pub const POS_X: u32 = 0x10_6F50;
    pub const POS_Y_SMOOTH: u32 = 0x10_6F54;
    pub const POS_Y: u32 = 0x10_6F58;
    /// Furthest advance reached in the scene.
    pub const PROGRESS: u32 = 0x10_6F5C;
    /// If not 0, these speeds (16.16) are used instead of the caller's.
    pub const SEED_LATCH: u32 = 0x10_6F5E;
    pub const SEED_VEL: [u32; 2] = [0x10_6F60, 0x10_6F64];
    /// Integer offset of the frame.
    pub const DELTA_X: u32 = 0x10_8160;
    pub const DELTA_Y: u32 = 0x10_8162;
    /// Pair of words set by op `$10`.
    pub const PAIR: [u32; 2] = [0x10_8164, 0x10_8166];
    /// Limits (integers) and slope (Y by X, in 1/256) of the stretch.
    pub const MIN_X: u32 = 0x10_8168;
    pub const MIN_Y: u32 = 0x10_816A;
    pub const MAX_X: u32 = 0x10_816C;
    pub const MAX_Y: u32 = 0x10_816E;
    pub const SLOPE: u32 = 0x10_8170;
    /// References to measure the advance: advance, X and Y at the start of the
    /// stretch.
    pub const BASE_PROGRESS: u32 = 0x10_8172;
    pub const BASE_X: u32 = 0x10_8174;
    pub const BASE_Y: u32 = 0x10_8176;
    /// Axis of the advance: 0 = X backwards, 2 = Y backwards, 3 = Y forwards,
    /// other = X forwards.
    pub const AXIS: u32 = 0x10_8178;
    pub const AXIS_X_BACK: u8 = 0;
    pub const AXIS_Y_BACK: u8 = 2;
    pub const AXIS_Y_FORWARD: u8 = 3;
    /// Waits nervously until the parent recoils.
    pub const AXIS_X_FORWARD: u8 = 1;
    /// If not 0, the edge-reached test always says yes.
    pub const EDGE_OFF: u32 = 0x10_8179;
    /// Mission flag that turns on the edge-reached test.
    pub const EDGE_ENABLE: u32 = 0x10_E39A;
    /// Vertical smoothing: accumulated value and speed (16.16) and integer
    /// step.
    pub const SMOOTH_ACC: u32 = 0x10_817A;
    pub const SMOOTH_VEL: u32 = 0x10_817E;
    pub const SMOOTH_DELTA: u32 = 0x10_8182;
    pub const SMOOTH_LIMIT: i32 = 0x8_0000;
    pub const SMOOTH_DAMP: i32 = 0x4000;

    /// Script commands (word) and their size in bytes.
    pub const OP_BIND_PATH: u16 = 0x00;
    pub const OP_SET_FIELDS: u16 = 0x01;
    pub const OP_END_FRAME: u16 = 0x02;
    pub const OP_WARP: u16 = 0x03;
    pub const OP_SET_TILE: u16 = 0x04;
    pub const OP_DETACH: u16 = 0x05;
    pub const OP_WAIT: u16 = 0x06;
    pub const OP_SHOW: u16 = 0x07;
    pub const OP_HIDE: u16 = 0x08;
    pub const OP_PROBE_SHOW: u16 = 0x09;
    pub const OP_SPRITE_LIST: u16 = 0x0A;
    pub const OP_CLEAR_TILES: u16 = 0x0B;
    pub const OP_LSPC_MODE: u16 = 0x0C;
    pub const OP_CALL_ARGS: u16 = 0x0D;
    pub const OP_SPAWN: u16 = 0x0E;
    pub const OP_LIMITS: u16 = 0x0F;
    pub const OP_PAIR: u16 = 0x10;
    pub const OP_TILE_TABLE: u16 = 0x11;
    pub const OP_AXIS: u16 = 0x12;
    pub const OP_SOUND: u16 = 0x13;
    pub const OP_CALL_JUMP: u16 = 0x14;
    pub const OP_SET_POS: u16 = 0x15;
    pub const OP_SET_PROGRESS: u16 = 0x16;

    /// 68000 codes of the routines embedded in the scene scripts.
    pub const EMB_CMPI_B: u16 = 0x0C39;
    pub const EMB_CMPI_W: u16 = 0x0C79;
    pub const EMB_MOVE_B: u16 = 0x13FC;
    pub const EMB_MOVE_L: u16 = 0x23FC;
    pub const EMB_SCS: u16 = 0x55C0;
    pub const EMB_SHI: u16 = 0x52C0;
    pub const EMB_SNE: u16 = 0x56C0;
    pub const EMB_SEQ: u16 = 0x57C0;
    pub const EMB_LEA_A0: u16 = 0x41FA;
    pub const EMB_LEA_A1: u16 = 0x43FA;
    pub const EMB_RTS: u16 = 0x4E75;

    /// Fields of a layer camera (`scene::CAMERAS`) used by the scroll.
    pub const C_DELTA: [u32; 2] = [0x00, 0x02];
    pub const C_POS: [u32; 2] = [0x04, 0x08];
    pub const C_FLAGS: u32 = 0x0C;
    pub const C_VISIBLE: u8 = 1 << 0;
    pub const C_PATH: u32 = 0x0E;
    pub const C_TILE_TABLE: u32 = 0x12;
    /// Visible window of the layer on the map: (x, y) in pixels and (width,
    /// height) in cells.
    pub const C_BOX: [u32; 4] = [0x16, 0x18, 0x1A, 0x1C];
    pub const C_ORIGIN_CELL: [u32; 2] = [0x1E, 0x20];
    pub const C_TILE_BASE: [u32; 2] = [0x22, 0x24];
    pub const C_TILE_ROW: u32 = 0x26;
    pub const C_TILE_ATTR: u32 = 0x27;
    pub const C_SPRITE_BASE: u32 = 0x28;
    /// Columns repainted by the vblank: first and last (excluded), and screen
    /// position (X, Y) already prepared for SCB4 / SCB3.
    pub const C_COL_FIRST: u32 = 0x2A;
    pub const C_COL_END: u32 = 0x2C;
    pub const C_SCREEN_X: u32 = 0x2E;
    pub const C_SCREEN_Y: u32 = 0x30;
    /// Attributes and tile row by column (32 bytes each).
    pub const C_COL_ATTR: u32 = 0x32;
    pub const C_COL_ROW: u32 = 0x52;
    pub const C_SCROLL_MODE: u32 = 0x72;
    pub const C_SCALE: [u32; 2] = [0x74, 0x76];
    pub const C_COLLMAP_SRC: u32 = 0x78;
    pub const C_COLLMAP: u32 = 0x7C;
    pub const COLUMNS: u16 = 32;
    pub const VISIBLE_COLUMNS: u16 = 0x16;
    /// Routine deferred to the vblank that repaints the columns of a layer.
    pub const COLUMN_WRITE: u32 = 0x05_1F94;

    /// Original routines the scroll still calls.
    pub const TICKS: [u32; 4] = [0x07_7092, 0x08_F172, 0x09_97CC, 0x08_F8E2];

    /// Debug marker of the mission: list of records of 16 bytes {.., rel_x.b,
    /// rel_y.b, x.w, y.w, ...} with the advance in `+$10` of the next one.
    pub const MARK_SIZE: u32 = 0x10;
    pub const MARK_PROGRESS: u32 = 0x10;
    pub const MARK_REL: [u32; 2] = [0x02, 0x03];
    pub const MARK_POS: [u32; 2] = [0x04, 0x06];
    pub const MARK_Y_BASE: u16 = 0x200;
    pub const MARK_GFX: u32 = 0x24_3608;
    pub const MARK_KEY: u16 = 0xFFFF;
    /// Bit of the debug variable that draws the marker.
    pub const DEBUG: u32 = 0x10_0001;
    pub const DEBUG_MARK: u8 = 1 << 0;

    /// Collision map of the first camera.
    pub const COLL_CAMERA: u32 = 0x10_6F6C;
    pub const COLL_ORIGIN: [u32; 2] = [0x04, 0x08];
    /// Position of the entity that stamps cells and X (signed) between which
    /// they are stamped.
    pub const ENTITY_POS: [u32; 2] = [0x22, 0x24];
    pub const CELL_CLIP: (i16, i16) = (-0x50, 0x188);
    /// X limit of the camera (set by a boss every frame) and the fixed task
    /// that clears it.
    pub const CAMERA_LOCK_X: u32 = 0x10_6F42;
    pub const LOCK_X_TASK: u32 = 0x10_08A0;
    pub const CLEAR_LOCK_X: u32 = 0x05_EA96;
    pub const CLEAR_LOCK_X_RUN: u32 = 0x05_EA9C;
}

/// Camera focus: the two players and the window the camera keeps them in.
/// Prisoner loose around the scenery (`system::pow`).
pub mod pow {
    /// Facing (bit 0 = left) and `+$9A` ≠ 0 = come out facing left.
    pub const FACING: u32 = 0x3A;
    pub const FACING_LEFT: u8 = 1 << 0;
    pub const SPAWN_LEFT: u32 = 0x9A;
    /// Object it releases (`+$9B`) and its parameters (`+$9C`).
    pub const ITEM: u32 = 0x9B;
    pub const ITEM_PARAMS: u16 = 0x9C;
    /// Graphics, priority, speeds and accelerations, and `+$70` on ground.
    pub const GFX: u16 = 0x182;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_BASE: u16 = 0x8000;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const PRIORITY: u16 = 0x18;
    pub const MOTION: [u32; 4] = [0x28, 0x2A, 0x2C, 0x2E];
    pub const GROUNDED: u32 = 0x70;
    /// Shadow (child task) and margins with which it goes out of view.
    pub const SHADOW: u32 = 0x07_76E2;
    pub const MARGINS: u32 = 0x03_EFE4;
    /// Sitting: script and loop.
    pub const S_SEATED: u32 = 0x03_F292;
    pub const SEATED_LOOP: u32 = 0x03_FC4C;
    /// Freed: state, script, loop, the state of walking away and the cheering
    /// (state, script and loop).
    pub const FREED: u32 = 0x03_FC6A;
    pub const S_FREED: u32 = 0x03_F39E;
    pub const FREED_LOOP: u32 = 0x03_FC7A;
    pub const WALK_OFF: u32 = 0x03_FF14;
    pub const CHEER: u32 = 0x03_FCA4;
    pub const S_CHEER: u32 = 0x03_F3C2;
    pub const CHEER_LOOP: u32 = 0x03_FCC0;
    /// Standing and waiting (`Pow_Idle_03fe66`) and the salute when hit.
    pub const IDLE: u32 = 0x03_FE66;
    pub const S_IDLE: u32 = 0x03_F070;
    pub const IDLE_LOOP: u32 = 0x03_FE7E;
    pub const IDLE_WAVE: u32 = 0x03_FE9C;
    pub const S_IDLE_WAVE: u32 = 0x03_F0CC;
    pub const IDLE_WAVE_LOOP: u32 = 0x03_FEAC;
    /// Walking: graphics, animation base (`+$48`), `+$13` bits 0 and 3 cleared,
    /// `+$98` where to (0 = as it faces), `+$5C` frames until it stops, speed,
    /// `+$5A` bit 5 = wall and `+$72` column of the edge crossed.
    pub const GFX_WALK: u16 = 0x181;
    pub const ANIM_BASE: u32 = 0x48;
    pub const ANIM_BASE_WALK: u32 = 0x03_F01C;
    pub const FLAGS_13: u32 = 0x13;
    pub const FLAGS_13_CLEAR: u8 = (1 << 3) | (1 << 0);
    pub const KIND: u32 = 0x98;
    pub const WALK_TIMER: u32 = 0x5C;
    pub const WALK_FRAMES: u16 = 0xF;
    pub const WALK_AGAIN_FRAMES: u16 = 0x1E;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const WALK_SPEED: u16 = 0x180;
    pub const STATE: u32 = 0x5A;
    pub const HIT_WALL: u8 = 1 << 5;
    pub const EDGE: u32 = 0x72;
    /// Walking states and their scripts.
    pub const PICK_WALK: u32 = 0x03_FF24;
    pub const WALK: u32 = 0x03_FF62;
    pub const WALK_LOOP: u32 = 0x03_FF86;
    pub const WALK_TURN: u32 = 0x04_0014;
    pub const WALK_TURN_LOOP: u32 = 0x04_0034;
    pub const WALK_STOP: u32 = 0x04_0054;
    pub const WALK_STOP_LOOP: u32 = 0x04_0068;
    pub const JUMP: u32 = 0x04_008C;
    pub const FALL: u32 = 0x04_01A8;
    pub const S_WALK: u32 = 0x03_F40A;
    pub const S_WALK_TURN: u32 = 0x03_F194;
    pub const S_WALK_STOP: u32 = 0x03_F488;
    /// Jump off an edge (`Pow_Jump_04008c` … `Pow_CrouchHop_04014a`) and fall
    /// (`Pow_Fall_0401a8` … `Pow_Land_040234`): states, loops, scripts and
    /// speeds. `ACC_Y` = `+$2E`, `ACC_X` = `+$2C`.
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const JUMP_LOOP: u32 = 0x04_009C;
    pub const S_JUMP: u32 = 0x03_F596;
    pub const JUMP_AIR: u32 = 0x04_00C2;
    pub const JUMP_AIR_LOOP: u32 = 0x04_00DC;
    pub const S_JUMP_AIR: u32 = 0x03_F5AC;
    pub const JUMP_AIR_VEL_Y: u16 = 0x154;
    /// Height (px) above the foot of the edge from which it crouches.
    pub const JUMP_CROUCH_DY: u16 = 0x24;
    pub const CROUCH: u32 = 0x04_0120;
    pub const CROUCH_LOOP: u32 = 0x04_0130;
    pub const S_CROUCH: u32 = 0x03_F636;
    pub const CROUCH_HOP: u32 = 0x04_014A;
    pub const CROUCH_HOP_LOOP: u32 = 0x04_017A;
    pub const S_CROUCH_HOP: u32 = 0x03_F71E;
    /// X speed (backwards from its facing), Y speed and Y acceleration of the
    /// hop.
    pub const HOP_VEL: (u16, u16, u16) = (0xFCCD, 0x4C9, 0xFF0B);
    pub const FALL_LOOP: u32 = 0x04_01C0;
    pub const S_FALL: u32 = 0x03_F72A;
    pub const FALL_AIR: u32 = 0x04_01DE;
    pub const FALL_AIR_LOOP: u32 = 0x04_01F8;
    pub const S_FALL_AIR: u32 = 0x03_F80E;
    pub const FALL_AIR_VEL_Y: u16 = 0xFEAC;
    pub const LAND: u32 = 0x04_0234;
    pub const LAND_LOOP: u32 = 0x04_0250;
    pub const S_LAND: u32 = 0x03_F888;
    /// How much the jump scripts raise and lower its Y (`$03F626`/`$03F62E`).
    pub const SCRIPT_DY: u16 = 0x24;
    /// Rescue: box the players touch (`$03EF9A`, data), player who rescues it
    /// (`+$71`), counters of rescued ones by player, voice, quick steps towards
    /// the centre (`+$30`), `+$9B` ≠ 0 = bows, final run and exit blinking
    /// (`+$78`).
    pub const RESCUE_BOX: u32 = 0x03_EF9A;
    pub const RESCUER: u32 = 0x71;
    pub const RESCUED_COUNT: [u32; 2] = [0x10_6F4C, 0x10_6F4E];
    pub const THANKS_SOUND: u16 = 0x113A;
    pub const SCREEN_MID: u16 = 0xC0;
    pub const RESCUED_SPEED: u16 = 0x700;
    pub const STEPS: u32 = 0x30;
    pub const RESCUED_STEPS: u16 = 4;
    pub const BOWS: u32 = 0x9B;
    pub const DASH_SPEED: u16 = 0xFC00;
    pub const EXIT_TIMER: u32 = 0x78;
    pub const EXIT_FRAMES: u8 = 0x1E;
    pub const RESCUED: u32 = 0x04_0268;
    pub const RESCUED_LOOP: u32 = 0x04_02C0;
    pub const RESCUED_BOW: u32 = 0x04_0304;
    pub const RESCUED_BOW_LOOP: u32 = 0x04_0318;
    pub const RESCUED_RUN: u32 = 0x04_032E;
    pub const RESCUED_RUN_LOOP: u32 = 0x04_0342;
    pub const RESCUED_DASH: u32 = 0x04_0358;
    pub const RESCUED_DASH_LOOP: u32 = 0x04_0374;
    pub const RESCUED_EXIT: u32 = 0x04_0392;
    pub const RESCUED_EXIT_LOOP: u32 = 0x04_039E;
    pub const S_BOW: u32 = 0x03_F49E;
    pub const S_RUN_START: u32 = 0x03_F8F4;
    pub const S_DASH: u32 = 0x03_F89E;
    /// Tied to the post: script, hit box by the length of the rope (`ROPE_LEN`,
    /// table of 4), struggling when hit and release.
    pub const S_TIED: u32 = 0x03_F0FA;
    pub const HITBOX: u32 = 0x48;
    pub const TIED_HITBOXES: u32 = 0x03_FC28;
    pub const ROPE_LEN: u32 = 0x99;
    pub const TIED_LOOP: u32 = 0x03_FD22;
    pub const STRUGGLE: u32 = 0x03_FD42;
    pub const S_STRUGGLE: u32 = 0x03_F190;
    pub const STRUGGLE_LOOP: u32 = 0x03_FD52;
    pub const BREAK: u32 = 0x03_FD6E;
    pub const S_BREAK: u32 = 0x03_F20A;
    pub const BREAK_LOOP: u32 = 0x03_FD7E;
    /// Pieces of rope (one per turn, stacked every `ROPE_STEP` pixels):
    /// graphics, piece number, sprite and size of the owner, and the scripts
    /// with which they fly off when the prisoner is hit (the top one and the
    /// others).
    pub const ROPE: u32 = 0x03_FD98;
    pub const ROPE_GFX: u16 = 0x182;
    pub const ROPE_INDEX: u32 = 0x5C;
    pub const ROPE_STEP: u16 = 0x30;
    pub const ROPE_SHRINK: u32 = 0x32;
    pub const ROPE_SPRITE: u32 = 0x3C;
    pub const OWNER_SPRITE: u32 = 0x5C;
    pub const OWNER_HIT: u8 = 1 << 3;
    pub const ROPE_LOOP: u32 = 0x03_FDD0;
    pub const ROPE_SNAP: u32 = 0x03_FE1A;
    pub const S_ROPE_SNAP: [u32; 2] = [0x03_F216, 0x03_F25E];
    pub const ROPE_SNAP_LOOP: u32 = 0x03_FE40;
    /// The piece is removed when `ROPE_LEFT` pixels left of the screen.
    pub const ROPE_LEFT: u16 = 0x10;
    pub const TASK_FINISHING: u32 = 0x00_052A;
}

/// Floating score marker and its digits (`system::score`).
pub mod score {
    /// Bit 1 of `+$12`: no points for hits.
    pub const FLAGS12: u32 = 0x12;
    pub const NO_POINTS: u8 = 1 << 1;
    /// Type of the last attack received and BCD points by type.
    pub const ATTACK_KIND: u32 = 0x58;
    pub const POINTS_BY_ATTACK: u32 = 0x05_188C;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const FACING: u32 = 0x3A;
    pub const ATTR: u32 = 0x38;
    pub const PARENT: u32 = 0x0C;
    /// Player who gets the points (`+$68`, copied to `+$6E`; negative = nobody)
    /// and the scores, with the area where the points are left.
    pub const PLAYER: u32 = 0x68;
    pub const LAST_PLAYER: u32 = 0x6E;
    pub const SCORES: [u32; 2] = [0x10_6E94, 0x10_6E9C];
    pub const SCORE_POINTS: u32 = 0x10_81BA;
    /// Last attack that hit it (`$FFFFFFFF` = none).
    pub const ATTACKER: u32 = 0x50;
    pub const NO_ATTACKER: u32 = 0xFFFF_FFFF;
    /// Type (`+$98`), alternative table (`+$9C`), BCD points and number of
    /// digits by type (normal and alternative).
    pub const KIND: u32 = 0x98;
    pub const ALT: u32 = 0x9C;
    pub const VALUES: [u32; 2] = [0x2F_792C, 0x2F_794C];
    pub const COUNTS: [u32; 2] = [0x2F_798C, 0x2F_7994];
    /// Digits left to create, digits still falling (`+$21`, $FF = blinking) and
    /// the points left to share out (one digit per nibble).
    pub const DIGITS_LEFT: u32 = 0x72;
    pub const FALLING: u32 = 0x21;
    pub const BLINKING: u8 = 0xFF;
    pub const PENDING: u32 = 0x80;
    /// Width of a digit and random vertical offset (mask + base).
    pub const DIGIT_STEP: u16 = 8;
    pub const Y_JITTER: u16 = 0xE;
    pub const Y_BASE: u16 = 9;
    /// Counters: wait and life (frames), blinking, loop, exit and view margins.
    pub const TIMER: u32 = 0x70;
    pub const LIFETIME: u32 = 0x84;
    pub const HOLD_FRAMES: u16 = 0x1E;
    pub const LIFE_FRAMES: u16 = 0x96;
    pub const BLINK_FRAMES: u16 = 0xA;
    pub const RUN_LOOP: u32 = 0x09_B5F6;
    pub const FREE: u32 = 0x09_B47C;
    pub const MARGINS: u32 = 0x09_A6C6;
    /// Digit: task, value (`+$74`), delay (`+$70`), graphics by player,
    /// priority, jump (speed and gravity) and scripts by value.
    pub const DIGIT: u32 = 0x09_B66A;
    pub const DIGIT_VALUE: u32 = 0x74;
    pub const DIGIT_DELAY: u32 = 0x70;
    pub const DIGIT_GFX: [(u16, u16); 2] = [(0x1B8, 0x1B9), (0x1CD, 0x1CE)];
    pub const DIGIT_ATTR: u16 = 0xC000;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const DIGIT_PRIORITY: u16 = 0x1C;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const DIGIT_VEL_Y: u16 = 0x886;
    pub const DIGIT_ACC_Y: u16 = 0xFEDD;
    pub const DIGIT_SCRIPTS: u32 = 0x2F_77A4;
    pub const DIGIT_LOOP: u32 = 0x09_B702;
    /// Above the marker: height, bounce and states.
    pub const LIFT_DY: u16 = 0x10;
    pub const LIFT_VEL: u16 = 0x400;
    pub const LIFT_FRAMES: u16 = 2;
    pub const LIFT: u32 = 0x09_B75A;
    pub const LIFT_LOOP: u32 = 0x09_B772;
    pub const HOLD: u32 = 0x09_B7BC;
    pub const HOLD_LOOP: u32 = 0x09_B7C2;
    pub const BLINK: u32 = 0x09_B7F8;
    pub const BLINK_LOOP: u32 = 0x09_B7FE;
    /// Sprite of the frame (even / odd) and frame counter.
    pub const SPRITE: u32 = 0x14;
    pub const SPRITE_EVEN: u32 = 0x16;
    pub const SPRITE_ODD: u32 = 0x18;
    pub const FRAME_COUNTER: u32 = 0x10_6F28;
    /// Routines of a task that is gone.
    pub const INACTIVE: [u32; 3] = [0xFFFF_FFFF, 0x00_052A, 0x00_0400];

    // Table marker (the digits already come in the table, without points).
    pub const TABLE_DIGITS: u32 = 0x2F_79A4;
    pub const TABLE_KIND_MASK: u8 = 3;
    pub const DIGIT_PTR: u32 = 0x5C;
    pub const TABLE_POPUP: u32 = 0x09_B48A;
    pub const VALUE_POPUP: u32 = 0x09_B51E;
    pub const KIND_POINTS: u8 = 3;
    /// Type of the bonus marker and byte of the player who receives it
    /// (`Score_Popup_Kind4_09ba56`).
    pub const KIND_BONUS: u8 = 4;
    pub const BONUS_PLAYER: u32 = 0x6E;
    pub const KIND_AMMO: u8 = 2;
    pub const PLAYERS: [u32; 2] = [0x10_0440, 0x10_04E0];
}

pub mod focus {
    pub const PLAYERS: [u32; 2] = [0x10_0440, 0x10_04E0];
    /// Routines of a player who is not playing.
    pub const INACTIVE: [u32; 3] = [0xFFFF_FFFF, 0x00_052A, 0x00_0400];
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    /// Bit 7: the player's Y counts.
    pub const FLAGS: u32 = 0x5B;
    pub const HAS_Y: u8 = 1 << 7;
    /// The two digits (BCD) of the BIOS timer.
    pub const SCREEN_H: u16 = 0x200;
    /// Horizontal and vertical window of the focus.
    pub const WINDOW_X: (u16, u16) = (0x1E, 0x117);
    pub const WINDOW_Y: (u16, u16) = (0, 0xD0);
    pub const SPEED_LIMIT: i32 = 0x8_0000;
}

/// Play manual ("how to play"): the task created by the mission start when the
/// BIOS has `script::PLAY_MANUAL` turned on.
pub mod manual {
    /// Routine of each phase (the task goes from one to another).
    pub const START: u32 = 0x08_C008;
    pub const FADE_IN: u32 = 0x08_C10A;
    pub const LIGHT_UP: u32 = 0x08_C15E;
    pub const STEPS: u32 = 0x08_C1AC;
    pub const DIM: u32 = 0x08_C1EA;
    pub const FADE_OUT: u32 = 0x08_C23A;
    pub const WAIT_END: u32 = 0x08_C296;
    /// Sound at the start, graphics and animation script of the manual.
    pub const SOUND: u16 = 0x2B;
    pub const GFX: u16 = 0x12E;
    pub const ANIM: u32 = 0x2F_2DBE;
    pub const POS: (u16, u16) = (0xA0, 0x1C3);
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const Z: u32 = 0x26;
    pub const FIELD_38: u32 = 0x38;
    pub const FIELD_38_INIT: u16 = 0x4000;
    pub const FLAGS_12: u32 = 0x12;
    pub const FLAGS_12_SET: u8 = 1 << 6;
    /// Background scene of the manual.
    pub const SCENE: u8 = 9;
    /// Step script: records of 8 bytes {frames.w, value.w, b4, b5, -} ended by
    /// frames = `STEP_END`.
    pub const STEP_TIMER: u32 = 0x70;
    pub const STEP_VALUE: u32 = 0x76;
    pub const STEP_OFFSET: u32 = 0x78;
    pub const STEP_SCRIPT: u32 = 0x7C;
    pub const STEP_BYTES: [u32; 2] = [0x92, 0x93];
    pub const STEP_SIZE: u32 = 8;
    pub const STEP_END: u16 = 0xFFFF;
    pub const STEPS_SCRIPT: u32 = 0x2E_F8AA;
    /// Pointer to a block of its own (`+$90`).
    pub const SELF_PTR: u32 = 0x72;
    pub const SELF_BLOCK: u32 = 0x90;
    /// Child task with position and a type byte.
    pub const CHILD: u32 = 0x02_AE50;
    pub const CHILD_POS: (u16, u16) = (0xA0, 0x1FF);
    pub const CHILD_KIND: u32 = 0x98;
    pub const CHILD_KIND_VALUE: u8 = 3;
    /// Routine set in player 1's task (restarted).
    pub const PLAYER_TASK: u32 = 0x10_0440;
    pub const PLAYER_HANDLER: u32 = 0x03_35A6;
    /// Icons and texts of the manual (child tasks).
    pub const ICONS: [u32; 6] = [0x08_C2B8, 0x08_C322, 0x08_C37E, 0x08_C3DA, 0x08_C436, 0x08_C5B2];
    /// Brightness of two channels (bytes) and phase.
    pub const LEVEL: [u32; 2] = [0x32, 0x33];
    pub const PHASE: u32 = 0x34;
    pub const PHASE_END: i16 = 0x3F;
    pub const LEVEL_MAX: u16 = 0xFF;
    /// Sine tables (words): rising and falling.
    pub const SINE_UP: u32 = 0x2C_072C;
    pub const SINE_DOWN: u32 = 0x2C_07AC;
    /// Fix layer rectangle cleared at the start of the steps (address,
    /// character, columns, rows).
    pub const CLEAR_RECT: (u16, u16, u16, u16) = (0x7084, 0x2320, 0x20, 0x19);
    /// At the end: sound setting, fade and wait.
    pub const END_SETTING: u8 = 0x80;
    pub const END_FADE: u16 = 2;
    pub const END_WAIT: u16 = 0x3C;
    pub const TIMER: u32 = 0x70;
}

/// Icons of the play manual (child tasks of `manual::START`): the base, four
/// slots that light up on pressing their button and the text anchor.
pub mod manual_icons {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const Z: u32 = 0x26;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_ICON: u16 = 0xE000;
    pub const ATTR_ANCHOR: u16 = 0x8000;
    pub const FLAGS_12: u32 = 0x12;
    pub const FLAGS_12_SET: u8 = 1 << 6;
    /// Row of all the icons.
    pub const ROW_Y: u16 = 0x12B;
    /// Base: graphics, initial script, X, loop routine and script table by the
    /// low nibble of the parent's byte `+$92` (-1 = none).
    pub const BASE_GFX: u16 = 0xB1;
    pub const BASE_ANIM: u32 = 0x2F_2E0A;
    pub const BASE_X: u16 = 0x40;
    pub const BASE_RUN: u32 = 0x08_C2F0;
    pub const BASE_TABLE: u32 = 0x2F_2DCA;
    pub const NO_ANIM: u32 = 0xFFFF_FFFF;
    /// Slots: (setup routine, graphics, X, lit routine, lit script, button
    /// bit).
    pub const SLOTS: [(u32, u16, u16, u32, u32, u8); 4] = [
        (0x08_C322, 0xAE, 0x70, 0x08_C4FA, 0x2F_2F22, 0x10),
        (0x08_C37E, 0xAF, 0xA0, 0x08_C526, 0x2F_2F2E, 0x20),
        (0x08_C3DA, 0xB0, 0xD0, 0x08_C552, 0x2F_2F3A, 0x40),
        (0x08_C436, 0xB2, 0x100, 0x08_C57E, 0x2F_2F46, 0x80),
    ];
    pub const SLOT_ANIM: u32 = 0x2F_2ED6;
    pub const SLOT_RUN: u32 = 0x08_C4A0;
    /// Scripts on pressing and on releasing.
    pub const SLOT_PRESSED: u32 = 0x2F_2EE2;
    pub const SLOT_RELEASED: u32 = 0x2F_2F02;
    /// Own bit and state (0 = released, 1 = pressed).
    pub const SLOT_BIT: u32 = 0x8A;
    pub const SLOT_DOWN: u32 = 0x76;
    /// The parent's bytes: new (`+$93`) and held (`+$92`) buttons.
    pub const MOTHER_NEW: u32 = 0x93;
    pub const MOTHER_HELD: u32 = 0x92;
    /// Routine of the lit versions (they only animate).
    pub const LIT_RUN: u32 = 0x08_C5AA;
    /// The fourth slot first clears a part of the fix layer (address,
    /// character, columns, rows).
    pub const SLOT4_TILES: (u16, u16, u16, u16) = (0x73D7, 0x2E80, 4, 4);
    /// Text anchor: graphics, script, position and loop routine.
    pub const ANCHOR_GFX: u16 = 0x97;
    pub const ANCHOR_ANIM: u32 = 0x2F_2F52;
    pub const ANCHOR_POS: (u16, u16) = (0xE0, 0x160);
    pub const ANCHOR_RUN: u32 = 0x08_C678;
    /// Released anchor: position, graphic, speed, script, attack boxes,
    /// collision bit (`+$13`), margins, the explosion and the loop.
    pub const DROP_POS: (u16, u16) = (0x140, 0x180);
    pub const DROP_GFX: u16 = 0x179;
    pub const VEL_X: u32 = 0x28;
    pub const DROP_VEL: u16 = 0xF800;
    pub const DROP_ANIM: u32 = 0x2E_F80E;
    pub const ATTACKS: u32 = 0x4C;
    pub const DROP_ATTACKS: u32 = 0x2E_F84C;
    pub const DROP_HIT: u8 = 1 << 1;
    pub const DROP_MARGINS: u32 = 0x2E_F8A0;
    pub const DROP_FX: u32 = 0x07_7F6A;
    pub const DROP_RUN: u32 = 0x08_C77A;
    /// Language of the text: 0 = Japanese, 1 = English, 2 = Portuguese, 3 =
    /// Spanish.
    pub const LANGUAGE: u32 = 0x8A;
    pub const LANG_JP: u8 = 0;
    pub const LANG_EN: u8 = 1;
    pub const LANG_PT: u8 = 2;
    pub const LANG_ES: u8 = 3;
    /// BIOS region and language (region: 0 = Japan, 2 = Europe).
    pub const BIOS_REGION: u32 = 0x10_FD83;
    pub const BIOS_LANGUAGE: u32 = 0x10_FD92;
    pub const REGION_JAPAN: u8 = 0;
    pub const REGION_EUROPE: u8 = 2;
    /// Text cursor of the anchor: script, fix layer position, timer, character
    /// and offset.
    pub const TEXT_SCRIPT: u32 = 0x7C;
    pub const TEXT_AT: u32 = 0x86;
    pub const TEXT_AT_INIT: u32 = 0x7084;
    pub const TEXT_TIMER: u32 = 0x70;
    pub const TEXT_CHAR: u32 = 0x80;
    pub const TEXT_OFFSET: u32 = 0x82;
    pub const TEXT_PAGE: u32 = 0x76;
    pub const TEXT_FIRST: u32 = 0x1F_0056 + 0x10_0000;
    /// Text pages of each language (by `LANGUAGE`): pairs {script, fix layer
    /// position}. The parent asks for the page in `TEXT_PAGE`.
    pub const TEXT_PAGES: [u32; 4] = [0x2E_FACC, 0x2E_FC2C, 0x2E_FD8C, 0x2E_FEEC];
    /// Entries of the text script (8 bytes): duration (`TEXT_END` = end), code
    /// and animation script of the anchor (0 = none).
    pub const TEXT_END: u16 = 0xFFFF;
    pub const ENTRY_SIZE: u32 = 8;
    pub const ENTRY_CODE: u32 = 2;
    pub const ENTRY_ANIM: u32 = 4;
    /// Codes: nothing, clear the box, release the anchor, release the Slug and
    /// new line; the rest are characters.
    pub const CODE_NONE: u16 = 0;
    pub const CODE_CLEAR: u16 = 1;
    pub const CODE_DROP: u16 = 2;
    pub const CODE_SLUG: u16 = 3;
    pub const CODE_NEWLINE: u16 = 0xD;
    /// Text box (address, character, columns, rows).
    pub const CLEAR_RECT: (u16, u16, u16, u16) = (0x7084, 0x2320, 0x20, 8);
    pub const DROP_TASK: u32 = 0x08_C730;
    /// The Slug released by the manual: position and fall variant.
    pub const SLUG_TASK: u32 = 0x02_AE50;
    pub const SLUG_POS: (u16, u16) = (0xA0, 0x1FF);
    pub const SLUG_KIND: u32 = 0x98;
    pub const SLUG_KIND_MANUAL: u8 = 3;
    /// Japanese: 2×2 characters that advance two columns; fixed new line;
    /// palette 4 (9 for blocks 5–7 and from D onwards).
    pub const JP_STEP: u32 = 0x40;
    pub const JP_NEWLINE: u32 = 0x70A9;
    pub const JP_PALETTE: u16 = 4;
    pub const JP_PALETTE_ALT: u16 = 9;
    pub const JP_ALT_BLOCKS: [u16; 3] = [0x500, 0x600, 0x700];
    pub const JP_ALT_FROM: u16 = 0xD00;
    pub const JP_BLOCK_MASK: u16 = 0xFF00;
    pub const PALETTE_SHIFT: u16 = 12;
    pub const GLYPH_SIZE: u16 = 2;
    /// Rest: one character per column with palette and bank `LATIN_ATTR`; the
    /// new line goes back to the first column and down two rows; accents are
    /// drawn above (`ACCENT_*`) or below (`ACCENTS_BELOW`).
    pub const LATIN_STEP: u32 = 0x20;
    pub const LATIN_ATTR: u16 = 0x2300;
    pub const LATIN_NEWLINE_MASK: u32 = 0xF00F;
    pub const LATIN_NEWLINE_ADD: u32 = 0xA2;
    pub const ACCENT_ABOVE: u16 = 0xE6;
    pub const ACCENTS_BELOW: core::ops::RangeInclusive<u16> = 0xE7..=0xEF;
    pub const ACCENT_TILE: u16 = 0x10;
    /// The anchor goes when past this X.
    pub const EXIT_X: u16 = 0x150;
    /// Movement field set to 0.
    pub const MOVE_FIELD: u32 = 0x2C;
    /// Movement words cleared by `$0267E2` and the long between them.
    pub const MOTION_WORDS: [u32; 3] = [0x2E, 0x2C, 0x26];
    pub const MOTION_LONG: u32 = 0x28;
}

/// Player's shot (`system::player_fire`).
pub mod player_fire {
    /// Players' tasks: if whoever fires is not one, the player is its parent
    /// (`+$0C`).
    pub const PLAYERS: [u32; 2] = [0x10_0440, 0x10_04E0];
    pub const PARENT: u32 = 0x0C;
    /// Of whoever fires: burst counter and facing.
    pub const BURST: u32 = 0x7A;
    pub const FACING: u32 = 0x3A;
    pub const FACING_LEFT: u8 = 1 << 0;
    /// The player's: ammo.
    pub const AMMO: u32 = 0x82;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const ATTR: u32 = 0x38;
    /// Pistol bullet: sound, template and height above the player.
    pub const PISTOL_SOUND: u16 = 0x10F7;
    pub const PISTOL_BULLET: u32 = 0x03_093A;
    pub const PISTOL_HEIGHT: u16 = 0x1C;
    /// How much lower the bullet is when firing crouched.
    pub const LOW_DROP: u16 = 0xC;
    /// The bullet's: angle (in 1/32 of a turn, × 8), burst and deviation.
    pub const ANGLE: u32 = 0x98;
    pub const BULLET_BURST: u32 = 0x9A;
    pub const SPREAD: u32 = 0x9B;
    /// Angles: forward, up, back and down.
    pub const ANGLE_RIGHT: u8 = 0;
    pub const ANGLE_UP: u8 = 8;
    pub const ANGLE_LEFT: u8 = 0x10;
    pub const ANGLE_DOWN: u8 = 0x18;
    /// Grenades: those left in the player's `+$80`; the task hangs from
    /// `GRENADE_PARENT`, and comes out `GRENADE_DX` in front (or behind).
    pub const BOMBS: u32 = 0x80;
    pub const GRENADE_PARENT: u32 = 0x10_08A0;
    pub const GRENADE: u32 = 0x03_3346;
    pub const GRENADE_DX: u16 = 0x10;
    /// Flame: sound, template, height above the player and how far forward it
    /// goes on the diagonals (backwards from the facing).
    pub const FLAME_SOUND: u16 = 0x10F4;
    pub const FLAME: u32 = 0x03_08C2;
    pub const FLAME_HEIGHT: u16 = 0x14;
    pub const FLAME_AHEAD: u16 = 0x10;
    pub const ANGLE_DIAGONAL: u8 = 0x17;
    pub const STATUS: u32 = 0x8C;
    pub const ARM_BUSY: u8 = 1 << 2;
    /// Heavy weapons (machine gun, shotgun, rocket launcher): sound and
    /// template of each; the shots hang from `HEAVY_PARENT`.
    pub const HEAVY_PARENT: u32 = 0x10_08A0;
    pub const HEAVY_SOUND: [u16; 3] = [0x10F6, 0x10F3, 0x10F5];
    pub const HEAVY_SHOT: [u32; 3] = [0x09_C4D4, 0x09_C25E, 0x09_BEC2];
    /// The player's: burst the machine gun has left.
    pub const HMG_BURST: u32 = 0x85;
    /// The shot's: direction (0 forward, 1 up, 2 down or back, 3 diagonal) and
    /// sense (`$FF` = to the left).
    pub const HEAVY_DIR: u32 = 0x98;
    pub const HEAVY_SIDE: u32 = 0x99;
    pub const SIDE_LEFT: u8 = 0xFF;
    /// The rocket comes out `ROCKET_DX` in front (or behind).
    pub const ROCKET_DX: u16 = 0x10;
    /// Casing of the rocket launcher: task (sideways or upwards), scripts,
    /// graphics, attributes and loop.
    pub const CASING: u32 = 0x03_D4EA;
    pub const CASING_UP: u32 = 0x03_D4F8;
    pub const CASING_SCRIPT: u32 = 0x03_D54A;
    pub const CASING_UP_SCRIPT: u32 = 0x03_D5B0;
    pub const CASING_GFX: u16 = 0x17C;
    pub const CASING_ATTR: u16 = 0xD000;
    pub const CASING_ATTR_MASK: u16 = 0xFFE3;
    pub const CASING_ATTR_BITS: u16 = 0x10;
    pub const CASING_DEPTH: u16 = 0x200;
    pub const CASING_RUN: u32 = 0x03_D532;
}

/// Sine and cosine (`system::trig`): word tables in 1/256, with the angle in
/// 1/256 of a turn.
pub mod trig {
    pub const COS: u32 = 0x2C_07AC;
    pub const SIN: u32 = 0x2C_072C;
}

/// Player's pistol bullet (`system::bullet`).
pub mod bullet {
    /// What whoever fires leaves: angle (× 8), burst and deviation; the bullet
    /// copies them to its angle and burst.
    pub const ANGLE_SRC: u32 = 0x98;
    pub const BURST_SRC: u32 = 0x9A;
    pub const SPREAD: u32 = 0x9B;
    pub const ANGLE: u32 = 0x70;
    pub const ANGLE_MASK: u16 = 0xF8;
    pub const BURST: u32 = 0x7A;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const BULLET_FLAG: u8 = 1 << 4;
    /// The grandparent's (the player's): `+$6B` bit 6 = the bullet turns with
    /// the arm.
    pub const FOLLOW_FACING: u8 = 1 << 6;
    pub const ATTACKS: u32 = 0x4C;
    pub const ATTACK_LIST: u32 = 0x03_0804;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_INIT: u16 = 0xD000;
    /// Flash (child task), sprite and script by angle (`NO_SCRIPT` = none).
    pub const FLASH: u32 = 0x07_7A96;
    pub const GFX_FIELD: u32 = 0x9E;
    pub const GFX: u16 = 2;
    pub const SCRIPTS: u32 = 0x29_D452;
    /// Variants `$0308B0` / `$0308C2`: their script table and the graphic of
    /// the vehicle's.
    pub const SCRIPTS_ALT: u32 = 0x29_D4D2;
    pub const GFX_VEHICLE: u16 = 0x1D6;
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    /// Deviation by the configuration (`CONTROL_LAYOUT`) or the test mode
    /// (`DEBUG` bit 1).
    pub const DEBUG: u32 = 0x10_0000;
    pub const DEBUG_SPREAD: u8 = 1 << 1;
    pub const CONTROL_LAYOUT: u32 = 0x10_6F2A;
    /// Speed and the step back of the odd bursts.
    pub const SPEED: i16 = 0x800;
    pub const NUDGE: i16 = -0x800;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const PARENT: u32 = 0x0C;
    pub const FACING: u32 = 0x3A;
    pub const FACING_LEFT: u8 = 1 << 0;
    /// `+$13`: bit 6 (set every frame) and bit 1 (has hit something).
    pub const FLAGS_13: u32 = 0x13;
    pub const FRESH: u8 = 1 << 6;
    pub const HIT: u8 = 1 << 1;
    /// Life in frames.
    pub const FUSE: u32 = 0x76;
    /// Routines: loop, explosion on the ground and in the air, removal.
    pub const RUN: u32 = 0x03_0B28;
    pub const EXPLODE_GROUND: u32 = 0x03_0BB6;
    pub const EXPLODE_AIR: u32 = 0x03_0BD6;
    pub const GONE: u32 = 0x03_0BF6;
    pub const GROUND_FX: u32 = 0x03_1C72;
    pub const AIR_FX: u32 = 0x03_1CCA;
    /// Surfaces where it is lost without exploding: type `VANISH_KIND` or a
    /// cell with only one of the high bits.
    pub const VANISH_KIND: u8 = 0x38;
    pub const CELL_HIGH: u8 = 0xC0;
    pub const MARGINS: u32 = 0x03_08A8;
}

/// Player's hand grenade (`system::grenade`).
pub mod grenade {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const FACING_LEFT: u8 = 1 << 0;
    pub const PARENT: u32 = 0x0C;
    pub const FLAGS_13: u32 = 0x13;
    pub const HIT: u8 = 1 << 1;
    pub const BURST: u8 = 1 << 3;
    pub const ARMED: u32 = 0x3B;
    pub const HITBOX_CB: u32 = 0x48;
    pub const ATTACKS: u32 = 0x4C;
    pub const BOUNCES: u32 = 0x5C;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const FLAGS_6B_BIT4: u8 = 1 << 4;
    pub const START_Y: u32 = 0x82;
    pub const NONE: u32 = 0xFFFF_FFFF;
    /// Throw: speeds, gravity, attributes, script, attacks and graphics; it
    /// comes out `RAISE` below the parent.
    pub const THROW_VEL: (u16, u16) = (0xFAE2, 0x0CCB);
    pub const THROW_GRAVITY: u16 = 0xFEFA;
    pub const ATTR_THROWN: u16 = 0xD000;
    pub const SCRIPT: u32 = 0x28_D3E2;
    pub const ATTACKS_FLY: u32 = 0x28_D152;
    pub const GFX: [u16; 3] = [0x14C, 1, 0x14C];
    pub const POOL: u32 = 0x10_08A0;
    pub const RAISE: u16 = 0x10;
    /// Bounce: speeds, gravity and how far it goes down.
    pub const BOUNCE_VEL: (u16, u16) = (0xFCE0, 0x03C0);
    pub const BOUNCE_GRAVITY: u16 = 0xFF88;
    pub const BOUNCE_DROP: u16 = 8;
    /// Below this vertical speed it slows down horizontally.
    pub const DRAG_BELOW: i16 = -0x100;
    /// With this flag the grenade stops on touching ground (another movement).
    pub const STOP_MODE: u32 = 0x10_81AE;
    /// Lost off the top or the right.
    pub const MIN_Y: i16 = 0x100;
    pub const MAX_X: u16 = 0x150;
    /// Explosion and burst: sound, graphics, scripts and attacks.
    pub const SOUND: u16 = 0x1027;
    pub const EXPLODE_GFX: u16 = 0x178;
    pub const EXPLODE_SCRIPT: u32 = 0x29_E76C;
    pub const EXPLODE_ATTACKS: u32 = 0x28_D29A;
    pub const BURST_GFX: u16 = 0xD;
    pub const BURST_SCRIPT: u32 = 0x28_D52E;
    pub const BURST_ATTACKS: u32 = 0x28_D1F6;
    /// Rutinas.
    pub const FLY: u32 = 0x28_D91E;
    pub const BLAST: u32 = 0x28_D74E;
    pub const FADE: u32 = 0x28_D76E;
}

/// Short-lived bursts and smoke (`system::burst`).
pub mod burst {
    /// Dust cloud (the walker's slabs dissolve into it).
    pub const DUST_GFX: u16 = 5;
    pub const DUST_SCRIPT: u32 = 0x29_E568;
    pub const DUST_RUN: u32 = 0x03_1C4C;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const PARENT: u32 = 0x0C;
    /// Graphics inherited from the shot (`GFX_SHARED` is kept; otherwise, each
    /// effect uses its own).
    pub const GFX_FIELD: u32 = 0x9E;
    pub const GFX_SHARED: u16 = 0x1D6;
    pub const GFX_GROUND: u16 = 4;
    pub const GFX_AIR: u16 = 2;
    pub const GFX_SMOKE: u16 = 8;
    /// Scripts: burst on the ground (two at random), in the air, the other
    /// burst on the ground, spark and smoke of the exhaust pipe.
    pub const GROUND_SCRIPTS: [u32; 2] = [0x29_DA80, 0x29_DB0E];
    pub const GROUND_B_SCRIPTS: [u32; 2] = [0x29_DB88, 0x29_DC16];
    pub const AIR_SCRIPT: u32 = 0x2D_D8B6;
    pub const SPARK_SCRIPT: u32 = 0x29_E46A;
    /// Spark asked for by the owner's script with bit 1 of `+$8C`. Its handler
    /// (`$031D6A`) is `jmp $518`: the task dies on the first frame.
    pub const SPARK_FLAGS: u32 = 0x8C;
    pub const SPARK_REQUEST: u8 = 1 << 1;
    pub const SPARK_TASK: u32 = 0x03_1D6A;
    /// Offset (x, y) of the left and right variants.
    pub const SPARK_LEFT: (u16, u16) = (0xFFFF, 0xFFFD);
    pub const SPARK_RIGHT: (u16, u16) = (1, 0xFFFD);
    pub const EXHAUST_SCRIPT: u32 = 0x29_E440;
    /// Smoke falling from the Slug: script by the owner's `+$94`.
    pub const DROP_SCRIPTS: u32 = 0x03_19DC;
    pub const OWNER_DROP: u32 = 0x94;
    pub const LAYER_A: u32 = 0x34;
    pub const LAYER_B: u32 = 0x64;
    /// Owner: bit 2 of `+$8D` (exhaust), pointer to the pose (`+$70`, with the
    /// pipe's offset at +8/+A) and the cannon's angle (`+$80`).
    pub const OWNER_FLAGS: u32 = 0x8D;
    pub const OWNER_EXHAUST: u8 = 1 << 2;
    pub const OWNER_POSE: u32 = 0x70;
    pub const OWNER_ANGLE: u32 = 0x80;
    pub const ANGLE_MAX: i16 = 0x20;
    pub const ANGLE_OVER: u16 = 0x40;
    pub const ANGLE_MIN: i16 = -0x20;
    pub const EXHAUST_RADIUS: i16 = 0x10;
    pub const SMOKE_SHIFT: u16 = 4;
    /// Common loop.
    pub const RUN: u32 = 0x03_1A9C;
}

/// Debris of scene 3 (`system::debris`).
pub mod debris {
    /// They only appear in this scene.
    pub const SCENE: u32 = 0x10_6ECE;
    pub const ONLY_SCENE: u8 = 3;
    /// Task: entry, loop, sprite and script.
    pub const TASK: u32 = 0x03_D76E;
    pub const RUN: u32 = 0x03_D788;
    pub const GFX: u16 = 0x1BD;
    pub const SCRIPT: u32 = 0x03_D7A0;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const FACING: u32 = 0x3A;
    pub const FACING_LEFT: u8 = 1 << 0;
    /// Attributes: the bits of `!ATTR_KEEP` are removed and the layer is set.
    pub const ATTR: u32 = 0x38;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const LAYER_FRONT: u16 = 0x10;
    pub const LAYER_BACK: u16 = 0x04;
    /// Dust when the Slug jumps: task, loop, sprite, attributes and script.
    pub const DUST_TASK: u32 = 0x03_D8FA;
    pub const DUST_RUN: u32 = 0x03_D92C;
    pub const DUST_GFX: u16 = 0x17C;
    pub const DUST_ATTR: u16 = 0x2000;
    pub const DUST_ATTR_KEEP: u16 = 0xFFE3;
    pub const DUST_ATTR_SET: u16 = 0x10;
    pub const DUST_SCRIPT: u32 = 0x2F_7D3A;
    /// Pair of dust clouds of the Slug: the task (which ends by itself), and X,
    /// Y offset and whether each of the 10 variants is flipped (`$031E5E` + the
    /// offset of `DUST_PAIR_ENTRIES`).
    pub const DUST_PAIR_TASK: u32 = 0x03_1E38;
    pub const DUST_PAIR: [(i16, i16, bool); 10] = [
        (-0x20, 0, false), (0x20, 0, true), (-0x20, -8, false), (0x20, -8, true), (-0x20, 8, false),
        (0x20, 8, true), (-0x13, -0xC, false), (0x13, -0xC, true), (-0x13, 0xC, false), (0x13, 0xC, true),
    ];
    pub const DUST_PAIR_ENTRIES: [u32; 10] =
        [0x03_1E5E, 0x03_1E76, 0x03_1E94, 0x03_1EB2, 0x03_1ED6, 0x03_1EF2, 0x03_1F16, 0x03_1F36, 0x03_1F5C, 0x03_1F7C];
    pub const FLIP: u32 = 0x3A;
}

/// Slug idle (`system::slug_idle`).
pub mod slug_idle {
    /// Scripts of the wait by slope index (0–4), sets A and B (`NO_SCRIPT` =
    /// none).
    pub const SCRIPTS_A: u32 = 0x27_9614;
    pub const SCRIPTS_B: u32 = 0x27_9628;
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    /// `+$20`: base and the slope index / 4.
    pub const BYTE_20: u32 = 0x20;
    pub const BYTE_20_BASE: u8 = 0x41;
    pub const ACC_X: u32 = 0x2C;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const HANDLER_60: u32 = 0x60;
    pub const NO_HANDLER: u32 = 0xFFFF_FFFF;
    pub const HITBOX_CB: u32 = 0x48;
    pub const IDLE_HITBOX: u32 = 0x02_999E;
    /// Routines: the idle loop and where it goes (tilted, jump, a player
    /// mounts, destroyed, off screen).
    pub const IDLE: u32 = 0x02_DE18;
    pub const ANGLED: u32 = 0x02_DEB4;
    pub const JUMP: u32 = 0x02_E092;
    pub const HUNKER: u32 = 0x02_E3B0;
    pub const DEATH_EXPLODE: u32 = 0x02_DA38;
    pub const DEATH_START: u32 = 0x02_DCC0;
    pub const DEATH_FINISH: u32 = 0x02_DCBC;
    /// `+$8C` bit 5 (cleared on entering) and `+$8D` bits 4 and 5 (set).
    pub const FLAGS_8C: u32 = 0x8C;
    pub const BIT_8C_5: u8 = 1 << 5;
    pub const FLAGS_8D: u32 = 0x8D;
    pub const BIT_8D_4: u8 = 1 << 4;
    /// `+$8D` bit 5: has a driver / not destroyed yet.
    pub const MANNED: u8 = 1 << 5;
    pub const FLAGS_13: u32 = 0x13;
    pub const DESTROYED: u8 = 1 << 0;
    /// `+$13` bits 4 and 5: the front and rear wheels are level.
    pub const LEVEL_BITS: u8 = (1 << 4) | (1 << 5);
    pub const RANK_TIMER: u32 = 0x10_6E92;
    /// "Off screen" margins by the flag of one frame.
    pub const VIEW_FLAG: u32 = 0x10_6F4A;
    pub const MARGINS_FLAGGED: u32 = 0x27_964E;
    pub const MARGINS: u32 = 0x27_965A;
    /// Wheels (front, rear): Y, state (bit 4 = soft ground) and counter `+$8E`.
    pub const WHEEL_FRONT: u32 = 0x74;
    pub const WHEEL_REAR: u32 = 0x78;
    pub const WHEEL_Y: u32 = 0x24;
    pub const WHEEL_STATE: u32 = 0x5A;
    pub const WHEEL_SOFT: u8 = 1 << 4;
    pub const WHEEL_PULSE: u32 = 0x8E;
    pub const WHEEL_GROUND: u32 = 0x9A;
    /// Height differences between wheels that count as "level".
    pub const LEVEL_DIFFS: [u16; 10] = [0, 1, 2, 8, 7, 9, 0x20, 0x1F, 0x21, 0x22];
    /// Position with the base Y and work area of the movement.
    pub const X: u32 = 0x22;
    pub const BASE_Y: u32 = 0x82;
    pub const BASE_Y_MASK: u16 = 0x3FF;
    pub const SUB: u32 = 0x26;
    pub const WORK_POS: [u32; 2] = [0x10_6F38, 0x10_6F3A];
    pub const WORK_SUB: [u32; 2] = [0x10_6F3C, 0x10_6F3D];
    /// Mounting: scene loaded, pickup active, contact box with each player and
    /// their tasks.
    pub const SCENE_LOADED: u32 = 0x10_6ED3;
    pub const ENABLED: u32 = 0x10_6ED2;
    pub const BOARD_BOX: u32 = 0x03_EF9A;
    pub const PLAYERS: [u32; 2] = [0x10_0440, 0x10_04E0];
    /// The player's: `+$8C` bit 0 (mounted), `+$8D` bits 1 (in the air) and 5
    /// (going down), vertical speed and their `+$68`.
    pub const P_STATUS: u32 = 0x8C;
    pub const P_RIDING: u8 = 1 << 0;
    pub const P_AIR: u32 = 0x8D;
    pub const P_IN_AIR: u8 = 1 << 1;
    pub const P_DESCENDING: u8 = 1 << 5;
    pub const P_VEL_Y: u32 = 0x2A;
    pub const PILOT: u32 = 0x68;
    /// The Slug's: who controls it and the mounted signal (`+$89` = `0xFF`).
    pub const CONTROLLER: u32 = 0x6D;
    pub const SLUG: u32 = 0x10_0580;
    pub const BOARDED: u32 = 0x89;
    pub const BOARDED_ON: u8 = 0xFF;
    /// Crouching on mounting (`Slug_Hunker_02e3b0`): scripts by slope index,
    /// attack pointers, base of `+$20`, the arm task of the mounted player, the
    /// hit box and its loop.
    pub const HUNKER_SCRIPTS: u32 = 0x27_9600;
    pub const HUNKER_ATTACKS: u32 = 0x02_A024;
    pub const HUNKER_BYTE_20: u8 = 0x28;
    pub const ARM_OVERLAY: u32 = 0x03_D944;
    pub const HUNKER_LOOP: u32 = 0x02_E42A;
    /// `+$6B` bit 0 (set on crouching) and `+$8C` bit 1 (cleared).
    pub const FLAGS_6B: u32 = 0x6B;
    pub const BIT_6B_0: u8 = 1 << 0;
    pub const BIT_8C_1: u8 = 1 << 1;
    /// At the end of the script: hit box, `+$60` and the driving.
    pub const DRIVE_HITBOX: u32 = 0x02_9A14;
    pub const DRIVE_HANDLER_60: u32 = 0x02_9600;
    pub const DRIVE: u32 = 0x02_E9C8;
    /// Without ground: fall; A+B: the player gets off.
    pub const FALL: u32 = 0x02_D02E;
    pub const EJECT: u32 = 0x02_BBF2;
    /// Routine by the side of the hit (0 = none).
    pub const HIT_HANDLERS: u32 = 0x02_A060;
    /// `+$13` bit 3: hit (also set when destroyed without a driver).
    pub const HIT: u8 = 1 << 3;
    /// Damage tick: invulnerable (`+$45`), debug (bit 3 = fixed health
    /// `HP_RESET`, bit 5 = `HP_DEBUG`), health and the hit sound.
    pub const INVULNERABLE: u32 = 0x45;
    pub const DEBUG: u32 = 0x10_0001;
    pub const DEBUG_HP_RESET: u8 = 1 << 3;
    pub const DEBUG_HP_BIG: u8 = 1 << 5;
    pub const HP: u32 = 0x66;
    pub const HP_RESET: u16 = 0x30;
    pub const HP_DEBUG: u16 = 0x300;
    pub const HIT_SOUND: u16 = 0x1089;
    /// Physics E: with bit 5 of `+$5A` the base Y drops by `BASE_Y_DROP`.
    pub const FLAGS_5A: u32 = 0x5A;
    pub const BIT_5A_5: u8 = 1 << 5;
    pub const BASE_Y_DROP: u16 = 0x10;
    /// Player mask: byte `+$96`/`+$97` by the parity of the frame.
    pub const PLAYER_MASK: u32 = 0x96;
    pub const MASK_BLOCKED: u8 = 0xF0;
    pub const FRAME_COUNTER: u32 = 0x10_6F28;
    /// Buttons that get the player off the Slug (A and B together).
    pub const EJECT_BUTTONS: u8 = 0x30;
    /// Tilted wait (`Slug_IdleAngled_02deb4`): stored slope, scripts by tilt,
    /// fixed `+$20`, bits of `+$8D`, pad configuration that pushes with the
    /// slope and its exits.
    pub const SLOPE: u32 = 0x80;
    pub const ANGLED_SCRIPTS: u32 = 0x2B_0DC8;
    pub const TILT_CENTER: u16 = 0x20;
    pub const TILT_MAX: u16 = 0x40;
    pub const BYTE_20_ANGLED: u8 = 0xC3;
    pub const BIT_8D_2: u8 = 1 << 2;
    pub const CONTROL_LAYOUT: u32 = 0x10_6F2A;
    pub const LAYOUT_BOOST: u8 = 3;
    pub const ANGLED_LOOP: u32 = 0x02_DF1E;
    pub const ENTER_C: u32 = 0x02_DDC8;
    pub const JUMP_B: u32 = 0x02_E04A;
    pub const JUMP_B_LOOP: u32 = 0x02_E088;
    pub const MOUNT: u32 = 0x02_E496;
    /// Mounting on a slope (`Slug_PlayerMount_02e496`): scripts by tilt, fixed
    /// `+$20` and `+$8B`, loop and exits (rising on a slope, fall, destroyed).
    pub const MOUNT_SCRIPTS: u32 = 0x2B_0D40;
    pub const MOUNT_BYTE_20: u8 = 0x82;
    pub const BYTE_8B: u32 = 0x8B;
    pub const MOUNT_BYTE_8B: u8 = 0xFF;
    pub const MOUNT_LOOP: u32 = 0x02_E52E;
    pub const MOUNT_DONE: u32 = 0x02_B7DA;
    pub const MOUNT_FALL: u32 = 0x02_CFFA;
    pub const MOUNT_EJECT: u32 = 0x02_FC70;
    /// Jump without a driver (`Slug_Jump_02e092`): gravity, how much the base Y
    /// rises, fall limit, bits of `+$8D` (in the air, going down) and loop.
    pub const ACC_Y: u32 = 0x2E;
    pub const JUMP_ACC_Y: u16 = 0xFFE0;
    pub const Y: u32 = 0x24;
    pub const JUMP_BASE_STEP: u16 = 4;
    pub const JUMP_MAX_VEL_Y: u16 = 0x400;
    pub const BIT_8D_1: u8 = 1 << 1;
    pub const BIT_8D_5: u8 = 1 << 5;
    pub const JUMP_LOOP: u32 = 0x02_E12C;
}

/// Slug (SV-001): the fixed task `task::SLUG` and whoever starts it.
pub mod slug {
    /// Routines with which the Slug does not count as alive (free, being
    /// removed, on hold, destroyed).
    pub const INACTIVE_HANDLERS: [u32; 4] = [0xFFFF_FFFF, 0x52A, 0x400, 0x2_AE3E];
    /// Byte of the releasing task with the variant (0–4; more stays at 4).
    pub const DROP_KIND: u32 = 0x98;
    pub const DROP_KIND_MAX: u8 = 4;
    /// Entry routine of each variant (`Slug_DropVariant0_02aef8`…).
    pub const DROP_VARIANTS: [u32; 5] = [0x02_AEF8, 0x02_AF1C, 0x02_AF40, 0x02_AF64, 0x02_AF88];
    /// Where the Slug stores the Y of whoever releases it.
    pub const DROP_Y: u32 = 0x82;
    pub const Y: u32 = 0x24;
    /// Graphics of the scene entry (the second set is always 1).
    pub const DROP_GFX: u16 = 3;
    pub const EXTRA_GFX: u16 = 1;
    /// Task that goes with each variant (`DROP_VARIANTS` in the same order).
    pub const DROP_COMPANIONS: [u32; 5] = [0x04_59A8, 0x04_59C0, 0x04_59D8, 0x04_59F0, 0x04_5ABE];
    /// Common tasks of the entry: (routine) × 2, script, hit boxes and loop of
    /// the fall.
    pub const DROP_TASKS: [u32; 2] = [0x03_1FCA, 0x02_FB9A];
    pub const DROP_ANIM: u32 = 0x27_92B0;
    pub const DROP_HITBOX: u32 = 0x02_9698;
    pub const DROP_FALL: u32 = 0x02_B004;
    /// Speeds (words) and bytes the entry sets to zero.
    pub const DROP_CLEAR_WORDS: [u32; 4] = [0x28, 0x2A, 0x2C, 0x2E];
    pub const DROP_CLEAR_BYTES: [u32; 3] = [0x26, 0x27, 0x8E];
    pub const HITBOX: u32 = 0x4C;
    /// Sprite attributes.
    pub const ATTR: u32 = 0x38;
    pub const ATTR_INIT: u16 = 0x8000 | 0xC;
    pub const ATTR_DROP: u16 = 0x2;
    /// Fields prepared by `Slug_Init_02a0f8`.
    pub const TIMER_1C: u32 = 0x1C;
    pub const TIMER_1C_INIT: u16 = 0x1E;
    pub const TIMER_1C_ADD: u16 = 0x74;
    pub const FIELD_16: u32 = 0x16;
    pub const FIELD_14: u32 = 0x14;
    pub const FLAGS_12: u32 = 0x12;
    pub const FLAGS_13: u32 = 0x13;
    pub const FLAGS_5B: u32 = 0x5B;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const LEVELS: [u32; 2] = [0x32, 0x33];
    pub const BYTE_3A: u32 = 0x3A;
    pub const TIMER_30: u32 = 0x30;
    pub const BYTE_8C: u32 = 0x8C;
    pub const HANDLER_60: u32 = 0x60;
    pub const HANDLER_60_INIT: u32 = 0x02_95B4;
    pub const PLAYER_MASK: u32 = 0x96;
    pub const PLAYER_MASK_INIT: u16 = 0xF0F0;
    pub const FIELD_66: u32 = 0x66;
    pub const FIELD_66_INIT: u16 = 0x30;
    pub const DAMAGE_IDX: u32 = 0x88;
    pub const DAMAGE: u32 = 0x86;
    pub const CLEAR_WORDS: [u32; 2] = [0x94, 0x36];
    pub const CLEAR_BYTES: [u32; 2] = [0x92, 0x8F];
    pub const BYTE_90: u32 = 0x90;
    pub const BYTE_90_INIT: u8 = 0xA;
    /// Task of the boxes and its chain of three (routines in setup order and
    /// the field where each is stored).
    pub const SHADOW_TASK: u32 = 0x07_773E;
    pub const CHAIN: [(u32, u32); 3] = [(0x03_010C, 0x7C), (0x03_0068, 0x74), (0x03_00BA, 0x78)];
    /// Links of the chain (each link points at all three).
    pub const CHAIN_LINKS: [u32; 3] = [0x70, 0x74, 0x78];
    pub const CHAIN_KIND: u32 = 0x98;
    pub const FIELD_98_LONG: u32 = 0x98;
    pub const FIELD_98_INIT: u32 = 0x1_0000;
    /// Fall of the scene entry: invulnerability (frames, `+$45`) while falling
    /// and while descending to the ground.
    pub const INVULNERABLE: u32 = 0x45;
    pub const DROP_INVULNERABLE: u8 = 0x5A;
    pub const DESCEND_INVULNERABLE: u8 = 0x46;
    /// Speeds and accelerations (words).
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    /// Fixed vertical speed while falling and limit on descending.
    pub const DROP_VEL_Y: u16 = 0xFC00;
    pub const MAX_FALL: u16 = 0x400;
    /// Sprite attributes in the air: the bits of `!AIR_ATTR_KEEP` are cleared
    /// and those of `AIR_ATTR` set.
    pub const AIR_ATTR_KEEP: u16 = 0xFFE3;
    pub const AIR_ATTR: u16 = 0x9FE0 | 0xC;
    /// Above this Y the fall becomes the descent.
    pub const DESCEND_Y: i16 = 0x180;
    /// Routines: descent (entry and loop) and the Slug's idle state.
    pub const DROP_DESCEND: u32 = 0x02_B05E;
    pub const DESCEND_RUN: u32 = 0x02_B09E;
    pub const IDLE_ENTER: u32 = 0x02_DD20;
    /// What the descent adds to the base Y each time it enters.
    pub const DESCEND_STEP: u16 = 8;
    /// The three wheels (links of the chain): front, rear and middle. Of each:
    /// Y of the ground under it, whether on ground, its X/Y and the wall bit.
    pub const WHEELS: [u32; 3] = [0x74, 0x78, 0x7C];
    pub const WHEEL_X: u32 = 0x22;
    pub const WHEEL_Y: u32 = 0x24;
    pub const WHEEL_GROUND: u32 = 0x9A;
    pub const WHEEL_ON_GROUND: u32 = 0x84;
    pub const WHEEL_STATE: u32 = 0x5A;
    pub const WHEEL_HIT_WALL: u8 = 1 << 5;
    pub const WHEEL_Y_MASK: u16 = 0x1FF;
    /// Wheels that must be on ground for it to count as resting.
    pub const WHEELS_TO_LAND: u8 = 2;
    /// Slope of the terrain (the last one applied to the sprite) and its limit.
    pub const ANGLE: u32 = 0x80;
    pub const MAX_SLOPE: i16 = 0x40;
    /// Animation index by slope and thresholds of the slope product (steep,
    /// gentle).
    pub const ANIM_IDX: u32 = 0x94;
    pub const STEEP_SLOPE: i16 = 0x384;
    pub const GENTLE_SLOPE: i16 = 0x5A;
    /// Driver (0 = nobody, 1/2 = player) and the last one who drove it.
    pub const PILOT: u32 = 0x68;
    pub const LAST_PILOT: u32 = 0x85;
    pub const TURN_TIMER: u32 = 0x84;
    /// Counter that goes down to 0 every frame.
    pub const PULSE: u32 = 0x8E;
    pub const X: u32 = 0x22;
    pub const FLAGS_8D: u32 = 0x8D;
    pub const AIRBORNE: u8 = 1 << 1;
    /// `+$12` bit 4: left or right is being pressed.
    pub const STEERING: u8 = 1 << 4;
    /// `+$12` bit 3: set by the damage script.
    pub const DAMAGE_BIT: u8 = 1 << 3;
    /// `+$13` bit 0: the damage sprite is not updated.
    pub const NO_DAMAGE_SPRITE: u8 = 1 << 0;
    /// `+$5B` bit 3: resting on the wheels.
    pub const ON_WHEELS: u8 = 1 << 3;
    /// `+$6B` bit 6: probes the ground like any entity.
    pub const PLAIN_FLOOR: u8 = 1 << 6;
    /// Script of the damage sprite (only with health at 1 or less).
    pub const DAMAGE_SCRIPT: u32 = 0x02_F886;
    pub const DAMAGE_HP: u16 = 1;
    pub const FIELD_14_SRC: u32 = 0x14;
    /// Table of tilt → sprite index and scripts of each sprite (`NO_SCRIPT` =
    /// none), and the index limit.
    pub const ANGLE_SPRITES: u32 = 0x2B_0BEE;
    pub const ANGLE_SCRIPTS: u32 = 0x2B_0C30;
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    pub const ANGLE_MAX: u16 = 0x40;
    pub const ANGLE_CENTER: i16 = 0x20;
    pub const BYTE_20: u32 = 0x20;
    pub const BYTE_20_TILT: u8 = 0x14;
    /// Tracks (child task): entry and loop (normal and with the Slug without a
    /// damage sprite), their four sprites, the frame (0, 2, 4, 6) and the task
    /// field each frame's sprite comes from.
    pub const TRACK_START: u32 = 0x02_FB9A;
    pub const TRACK_RUN: u32 = 0x02_FBCC;
    pub const TRACK_RUN_PLAIN: u32 = 0x02_FC6A;
    pub const TRACK_GFX: [u16; 4] = [0x196, 0x197, 0x198, 0x199];
    pub const TRACK_FRAME: u32 = 0x70;
    pub const TRACK_FRAME_MASK: u16 = 6;
    pub const TRACK_FIELDS: [u32; 4] = [0x16, 0x18, 0x1A, 0x1C];
    /// With more health than this the tracks do not move.
    pub const TRACK_MAX_HP: u16 = 0x10;
    /// Script cursor and last frame command (copied from the Slug; `NO_SPRITE`
    /// in the high word = no command).
    pub const SCRIPT_CURSOR: u32 = 0x3C;
    pub const LAST_SPRITE: u32 = 0x40;
    pub const NO_SPRITE: u16 = 0xFFFF;
    /// The tracks go one layer below the chassis.
    pub const TRACK_DEPTH: u16 = 2;
    /// Routine of the destroyed Slug: then the tracks are removed.
    pub const DESTROYED: u32 = 0x02_DC5C;
}

/// Icons that follow an entity (the "POW" over the Slug, the bubble).
pub mod icons {
    /// Sprite, script (the POW's changes in scene `POW_ALT_SCENE`) and height
    /// above the owner of each icon.
    pub const POW_GFX: u16 = 0x1AD;
    pub const POW_SCRIPT: u32 = 0x03_2292;
    pub const POW_ALT_SCRIPT: u32 = 0x03_2286;
    pub const POW_ALT_SCENE: u8 = 5;
    pub const POW_HEIGHT: u16 = 0x28;
    pub const POW_RUN: u32 = 0x03_2010;
    /// Margins with which the POW checks whether it is in view.
    pub const POW_MARGINS: u32 = 0x03_2070;
    pub const BUBBLE_GFX: u16 = 0x1B0;
    pub const BUBBLE_SCRIPT: u32 = 0x03_232A;
    pub const BUBBLE_HEIGHT: u16 = 0x38;
    pub const BUBBLE_RUN: u32 = 0x03_20AC;
    /// Routine that removes the icon.
    pub const GONE: u32 = 0x03_21BC;
    pub const SCENE: u32 = 0x10_6ECE;
    pub const SCENE_LOADED: u32 = 0x10_6ED3;
    /// Fields: height, attributes (`HIDDEN` until the first frame) and flags.
    pub const HEIGHT: u32 = 0x5C;
    pub const ATTR: u32 = 0x38;
    pub const HIDDEN: u16 = 0xFFFF;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const FLAGS_12: u32 = 0x12;
    pub const FLAGS_12_SET: u8 = 1 << 6;
    /// The owner's: `+$8D` bit 5 = the POW is shown; `+$13` bit 0 = it ends.
    pub const OWNER_FLAGS: u32 = 0x8D;
    pub const OWNER_SHOW: u8 = 1 << 5;
    pub const OWNER_FLAGS_13: u32 = 0x13;
    pub const OWNER_DONE: u8 = 1 << 0;
    /// "1UP"/"2UP" indicator: expected owner, (graphic, script, height).
    pub const PLAYER_OWNER: [u32; 2] = [0x10_0440, 0x10_04E0];
    pub const PLAYER: [(u16, u32, u16); 2] = [(0xA2, 0x03_21C2, 0x30), (0xA3, 0x03_2224, 0x38)];
    pub const PLAYER_RUN: u32 = 0x03_2180;
}

/// Turret of the Slug (and of other vehicles): follows the chassis, aims with
/// the driver's pad by one of the five direction tables and fires bursts.
pub mod turret {
    /// Angle table of each variant (16 entries of 4 bytes, one per pad
    /// direction; negative = none) and initial angle. The `SNAP` variant turns
    /// fast and remembers the last angle asked for.
    pub const TABLES: [u32; 5] = [0x28_9504, 0x28_9544, 0x28_9584, 0x28_95C4, 0x28_9604];
    pub const START_ANGLE: [u16; 5] = [0x4000, 0x8000, 0xC000, 0, 0];
    pub const SNAP: usize = 4;
    pub const TRACK: u32 = 0x04_5A38;
    pub const SNAP_TRACK: u32 = 0x04_5B02;
    /// Campos.
    pub const VARIANT: u32 = 0x70;
    pub const TABLE: u32 = 0x74;
    pub const ANGLE: u32 = 0x34;
    pub const TURN_SPEED: u32 = 0x78;
    pub const LAST_TARGET: u32 = 0x7E;
    pub const STICK: u32 = 0x71;
    pub const SHOTS: u32 = 0x7C;
    pub const SHOT_DELAY: u32 = 0x7D;
    pub const RECOIL: u32 = 0x3B;
    pub const RECOIL_FRAMES: u8 = 5;
    pub const SHOT_INDEX: u32 = 0x81;
    pub const SHOT_COUNT: u32 = 0x80;
    pub const PILOT: u32 = 0x68;
    pub const CONTROLLER: u32 = 0x6D;
    pub const NONE: u8 = 0xFF;
    pub const TIMER_59: u32 = 0x59;
    pub const ATTR: u32 = 0x38;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const FLIP: u32 = 0x3A;
    pub const PALETTE: u32 = 0x14;
    /// Vertical and horizontal shrink.
    pub const SHRINK: [u32; 2] = [0x33, 0x32];
    pub const GFX: u32 = 0x3C;
    pub const FLAGS_8C: u32 = 0x8C;
    pub const FLAGS_8C_FIRED: u8 = 1 << 2;
    pub const FLAGS_8C_HIT: u8 = 1 << 3;
    /// Sprite: the generic one and the players'.
    pub const GFX_DEFAULT: u16 = 2;
    pub const GFX_PLAYER: u16 = 0x1D6;
    /// The owner's: record of the mount (pointer to the base offset, and its
    /// own offset in `+4`).
    pub const OWNER_MOUNT: u32 = 0x70;
    /// Turning: acceleration per frame and, in the fast variant, the one used
    /// when far.
    pub const TURN_ACCEL: u16 = 0x100;
    pub const SNAP_ACCEL: u16 = 0x200;
    pub const SNAP_ACCEL_FAR: u16 = 0x800;
    pub const SNAP_FAR: u16 = 0x5000;
    /// Frames by angle sector (×3) and recoil (×4).
    pub const FRAMES: u32 = 0x28_9204;
    /// Pad.
    pub const FIRE: u8 = 0x10;
    pub const STICK_MASK: u8 = 0x0F;
    pub const BURST: u8 = 3;
    pub const FIRE_SOUND: u16 = 0x108C;
    pub const PLAYERS: [u32; 2] = [0x10_0440, 0x10_04E0];
    pub const PAD_PTR: u32 = 0x72;
    pub const PAD_HELD: u32 = 2;
    pub const PAD_PRESSED: u32 = 3;
    pub const SCRIPTED_INPUT_ACTIVE: u32 = 0x10_E39D;
    pub const PAD_LIVE_P1: u32 = 0x10_E200;
    pub const PAD_SCRIPTED: [u32; 2] = [0x10_E2E2, 0x10_E2E8];
    /// Shot: bullet, flash and cannon tip by sector (x, y).
    pub const SHOT: u32 = 0x04_5FDE;
    pub const FLASH: u32 = 0x03_0C14;
    pub const MUZZLE: u32 = 0x29_D752;
    pub const SHOT_ANGLE: u32 = 0x98;
    pub const SHOT_SLOT: [u32; 2] = [0x9A, 0x9B];
    /// Tile types where the cannon's tip still lets the flash out.
    pub const PASS_KINDS: [u8; 3] = [0x10, 0x20, 0x21];
    /// Bit of the owner's player mask by which the turret is lost.
    pub const LOST_BIT: u8 = 8;
    pub const PLAYER_MASK: u32 = 0x96;
    pub const FRAME_COUNTER: u32 = 0x10_6F28;
    pub const EXPLODE: u32 = 0x04_5C20;
    /// Explosion of the lost turret: loose bullet and explosion, falls until it
    /// has covered `FALL_DIST` (with the layer), tells the chassis (bits of
    /// `+$8C`) and, when that replies, breaks up in its death animation.
    pub const EXPLODE_SOUND: u16 = 0x106A;
    pub const EXPLOSION: u32 = 0x07_7F6A;
    pub const FALLEN: u32 = 0x7A;
    pub const FALL_SPEED: u32 = 0x10_6F6C;
    pub const FALL_DIST: i16 = 0x1E0;
    pub const FALL: u32 = 0x04_5C72;
    pub const SIGNAL: u32 = 0x04_5C98;
    pub const SIGNAL_SENT: u8 = 1 << 3;
    pub const SIGNAL_ACK: u8 = 1 << 4;
    pub const WAIT_ACK: u32 = 0x04_5CAE;
    pub const DEATH: u32 = 0x04_5CEA;
    pub const DEATH_LOOP: u32 = 0x04_5D10;
    pub const DEATH_ANIM: u32 = 0x29_D3A8;
    /// High nibble it sets in the owner's player mask.
    pub const LOST_MARK: u8 = 1;
    /// If the owner disappears or ends: loose bullet in the enemy pool.
    pub const ENEMY_ROOT: u32 = 0x10_0800;
    pub const LOOSE_SHOT: u32 = 0x04_5D3A;
    /// Loose bullet: attributes, impulse (X in its facing, Y), gravity, life,
    /// script, sound on running out and loop.
    pub const SHOT_ATTR: u16 = 0xD000;
    pub const SHOT_ATTR_KEEP: u16 = 0xFFE3;
    pub const SHOT_ATTR_SET: u16 = 0x10;
    pub const SHOT_VEL: (u16, u16) = (0x38, 0x384);
    pub const SHOT_GRAVITY: u16 = 0xFFEC;
    pub const SHOT_LIFE: u32 = 0x45;
    pub const SHOT_LIFE_FRAMES: u8 = 0x3C;
    pub const SHOT_SCRIPT: u32 = 0x29_D090;
    pub const SHOT_SOUND: u16 = 0x1022;
    pub const SHOT_FLY: u32 = 0x04_5D8C;
    pub const FACING_LEFT: u8 = 1 << 0;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const OWNER_FLAGS_13: u32 = 0x13;
    pub const OWNER_DONE: u8 = 1 << 0;
}

/// Game Over / Continue scene (that of the attract without credits and that of
/// the end of the game): the main task and those it creates.
pub mod game_over {
    /// Routine of each phase of the main task.
    pub const BOOT: u32 = 0x08_F91A;
    pub const SPAWN: u32 = 0x08_F96A;
    pub const FALL: u32 = 0x08_FBA2;
    pub const LANDED: u32 = 0x08_FCCA;
    pub const SETTLE: u32 = 0x08_FD2E;
    pub const FINAL: u32 = 0x08_FD68;
    pub const WAIT_CREDIT: u32 = 0x08_FDAA;
    pub const CONTINUE: u32 = 0x08_FDF8;
    pub const PATH: u32 = 0x08_FE32;
    pub const HOLD: u32 = 0x08_FE9C;
    pub const END: u32 = 0x08_FEB6;
    pub const IDLE: u32 = 0x08_FECA;
    /// Scene and list of sprite entries it loads.
    pub const SCENE: u8 = 10;
    pub const ENTRIES: u32 = 0x2F_4A32;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const Y_FRAC: u32 = 0x27;
    pub const VEL_Y: u32 = 0x2A;
    pub const START: (u16, u16, u16) = (0x90, 0x1C0, 0xFF00);
    /// State the children check (`+$20`, `+$21`).
    pub const STATE: [u32; 2] = [0x20, 0x21];
    pub const TIMER: u32 = 0x82;
    pub const FIELD_84: u32 = 0x84;
    pub const COUNT: u32 = 0x86;
    pub const ORIGIN: [u32; 2] = [0x88, 0x8A];
    pub const START_TIMER: u16 = 0xE;
    /// Fade at the start (type, parameter).
    pub const FADE: (usize, u16) = (1, 2);
    /// Below this Y it does not move; heights of the hits and of the ground.
    pub const MOVE_FLOOR: i16 = 0x140;
    pub const HIT_HIGH: u16 = 0x1A8;
    pub const HIT_LOW: u16 = 0x190;
    pub const GROUND: i16 = 0x178;
    /// Children of the scene: (routine, copies the position, parameter `+$80`).
    pub const CHILD_PARAM: u32 = 0x80;
    pub const CHILD_TIMER: u32 = 0x82;
    pub const CONTINUE_TEXT: u32 = 0x09_1514;
    pub const FIGURES: [(u32, Option<u16>); 29] = [
        (0x09_0DB0, None), (0x09_0DE2, None),
        (0x09_0F00, Some(0)), (0x09_0F68, Some(0)), (0x09_0F00, Some(1)),
        (0x09_0E86, Some(0)), (0x09_0E86, Some(1)), (0x09_0E86, Some(2)), (0x09_0E86, Some(3)),
        (0x09_0E86, Some(4)), (0x09_0E86, Some(5)), (0x09_0E86, Some(6)), (0x09_0E86, Some(7)),
        (0x09_0E86, Some(8)), (0x09_0E86, Some(9)),
        (0x09_076E, None), (0x09_0728, None), (0x09_07B4, None), (0x09_07FA, None),
        (0x09_0840, None), (0x09_088E, None), (0x09_08D4, None), (0x09_091A, None),
        (0x09_0968, None), (0x09_09AE, None), (0x09_09F4, None), (0x09_0A3A, None),
        (0x09_0A80, None), (0x09_0AC6, None),
    ];
    /// Sound of the hit and of the end.
    pub const SOUND_HIT: u16 = 0x10DF;
    pub const SOUND_END: u16 = 0x10DE;
    /// What appears on each hit (with its timer `+$82`).
    pub const HIT_HIGH_FX: ([u32; 3], u16) = ([0x09_05C2, 0x09_068C, 0x09_034E], 0x20);
    pub const HIT_LOW_FX: ([u32; 3], u16) = ([0x09_05C2, 0x09_06E8, 0x09_04E4], 0x1E);
    pub const LANDED_TIMER: u16 = 0x10;
    pub const LANDED_FX: [u32; 3] = [0x09_0630, 0x09_00E4, 0x09_016C];
    pub const SETTLE_TIMER: u16 = 0x18;
    /// Camera whose sprites are hidden on settling.
    pub const CAMERA: u32 = 0x10_6F6C;
    pub const FINAL_TIMER: u16 = 0x1B;
    pub const FINAL_MARK_AT: u16 = 3;
    pub const FINAL_MARK: u32 = 0x10_A2D1;
    pub const WAIT_TIMER: u16 = 0x10;
    /// Waits for this byte to be nonzero (credits to continue).
    pub const CREDIT_READY: u32 = 0x10_A2CF;
    pub const CONTINUE_FX: [u32; 2] = [0x09_004C, 0x09_0CBA];
    pub const CONTINUE_MID: u32 = 0x08_FFF6;
    pub const PATH_TIMER: u16 = 0x11;
    pub const PATH_TABLE: u32 = 0x2F_4BF8;
    pub const PATH_LEN: i16 = 0x14;
    pub const PATH_FX: [u32; 2] = [0x08_FECC, 0x08_FF2C];
    pub const HOLD_TIMER: u16 = 0x96;
    /// "CONTINUE?" title on the fix layer (address, text, attributes).
    pub const TITLE: (u16, u32, u16) = (0x711B, 0x2F_4C98, 0x2300);
    /// At the end, the scene stops waiting.
    pub const SCENE_WAIT: u32 = 0x10_6ED2;

    // --- letters of "GAME OVER" (14), common to `GO_Letter_V0_090728` …
    /// (routine, graphics, priority bits in `ATTR`, initial state `+$21`,
    /// index, palette entry on the hit, graphics on falling, wait, script).
    pub const LETTERS: [(u32, u16, u16, u8, u16, u16, u16, u16, u32); 14] = [
        (0x09_0728, 0xC5, 0x1C, 0, 0, 0xB7, 0xBF, 0, 0x2F_4D9E),
        (0x09_076E, 0xC7, 0x18, 0, 1, 0xB9, 0xC1, 0, 0x2F_4DAA),
        (0x09_07B4, 0xC5, 0x14, 0, 2, 0xB7, 0xBF, 0, 0x2F_4E08),
        (0x09_07FA, 0xC7, 0x10, 0, 3, 0xB9, 0xC1, 0, 0x2F_4E14),
        (0x09_0840, 0xC5, 0x1C, 0xFF, 4, 0xB7, 0xBF, 0x20, 0x2F_4E42),
        (0x09_088E, 0xC5, 0x18, 0, 5, 0xB7, 0xBF, 0, 0x2F_4E4E),
        (0x09_08D4, 0xC5, 0x14, 0, 6, 0xB7, 0xBF, 0, 0x2F_4E5A),
        (0x09_091A, 0xC6, 0x10, 0xFF, 7, 0xB8, 0xC0, 0x20, 0x2F_4E66),
        (0x09_0968, 0xC5, 0x10, 0, 8, 0xB7, 0xBF, 0, 0x2F_4E72),
        (0x09_09AE, 0xC9, 0x0C, 0, 9, 0xBB, 0xC3, 0, 0x2F_4E7E),
        (0x09_09F4, 0xC8, 0x10, 0, 0xA, 0xBA, 0xC2, 0, 0x2F_4E8A),
        (0x09_0A3A, 0xC6, 0x10, 0, 0xB, 0xB8, 0xC0, 0, 0x2F_4E96),
        (0x09_0A80, 0xC5, 0x08, 0, 0xC, 0xB7, 0xBF, 0, 0x2F_4EA2),
        (0x09_0AC6, 0xC5, 0x04, 0, 0xD, 0xB7, 0xBF, 0, 0x2F_4EAE),
    ];
    pub const LETTER_ATTR: u16 = 0x4000;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_PRIO_MASK: u16 = 0xFFE3;
    pub const LETTER_RUN: u32 = 0x09_0B18;
    pub const LETTER_INDEX: u32 = 0x80;
    pub const LETTER_HIT_GFX: u32 = 0x7C;
    pub const LETTER_FALL_GFX: u32 = 0x7E;
    pub const LETTER_WAIT: u32 = 0x86;
    pub const LETTER_TIMER: u32 = 0x82;
    /// Position of each letter: base + offset (by index and the parent's phase
    /// `+$84`) + the parent's position.
    pub const LETTER_BASE: u32 = 0x2F_4A46;
    pub const LETTER_OFFSETS: u32 = 0x2F_4A7C;
    pub const PHASE: u32 = 0x84;
    pub const SPRITE_ENTRY: u32 = 0x14;
    /// Palette animation on the hit (duration and mode).
    pub const LETTER_PAL_ANIM: (u16, u8) = (1, 2);
    pub const LEVELS: [u32; 2] = [0x32, 0x33];
    pub const LETTER_DIM: u8 = 0xFC;
    pub const LETTER_FADE_STEP: u8 = 0x12;
    pub const LETTER_FADE_END: u8 = 0x20;
    /// The letter of index `GLOW_LETTER` launches the glow.
    pub const GLOW_LETTER: u16 = 5;
    pub const GLOW: u32 = 0x09_0C30;
    pub const GLOW_RUN: u32 = 0x09_0C8E;
    pub const GLOW_GFX: u16 = 0xB6;
    pub const GLOW_OFFSET: (u16, u16) = (0x6A, 0x30);
    pub const GLOW_LEVEL: u8 = 0x15;
    pub const GLOW_FADE: (usize, u16) = (2, 2);
    pub const GLOW_ATTR: u16 = 0xE000;
    pub const GLOW_ANIM: u32 = 0x2F_5338;
    pub const GLOW_RATE: u32 = 0x82;
    pub const GLOW_WAIT: u32 = 0x86;
    pub const GLOW_DRIFT_RUN: u32 = 0x09_0D2E;
    /// Destination relative to the starting position and initial offset.
    pub const GLOW_DRIFT_TARGET: (u16, u16) = (0x10, 0x40);
    pub const GLOW_DRIFT_START: (u16, u16) = (8, 0x58);
    pub const GLOW_DRIFT_TARGET_POS: [u32; 2] = [0x8C, 0x8E];
    pub const GLOW_DRIFT_FADE: (usize, u16) = (3, 1);
    pub const GLOW_DRIFT_DIM: u8 = 0x10;
    /// When the level drops below this value it tells the parent and is
    /// removed.
    pub const GLOW_DRIFT_END: u8 = 0x1F;

    // --- moving figures, pieces and backgrounds
    /// Large figures: (graphics, attributes, priority, script).
    pub const FIGURE_A: (u16, u16, Option<u16>, u32) = (0xC4, 0x2000, None, 0x2F_4EBA);
    pub const FIGURE_B: (u16, u16, Option<u16>, u32) = (0xC4, 0x0000, Some(0), 0x2F_4EEC);
    pub const FIGURE_RUN: u32 = 0x09_0E22;
    pub const FIGURE_HIT_GFX: u16 = 0xB5;
    /// Removal routine (`$090E7E`) they go to at the end.
    pub const FINISH: u32 = 0x09_0E7E;
    /// Pieces: position = table by index `+$80` + parent.
    pub const PART: (u16, u16, u32) = (0xBC, 0xBC, 0x2F_4EF8);
    pub const PART_RUN: u32 = 0x09_0EC6;
    pub const PART_OFFSETS: u32 = 0x2F_4A4A;
    /// Moving backgrounds: (graphics, state `+$21`, priority, X speed, table of
    /// initial X, script).
    pub const SCROLLERS: [(u16, u8, u16, u16, u32, u32); 2] = [
        (0xC4, 0, 0x10, 0x200, 0x2F_4A72, 0x2F_4ED4),
        (0xC4, 1, 0x0C, 0x180, 0x2F_4A78, 0x2F_4EE0),
    ];
    pub const SCROLLER_RUN: u32 = 0x09_0FCE;
    pub const SCROLLER_WAIT: u16 = 0x10;
    pub const SCROLLER_Y_OFFSET: u16 = 0x10;
    pub const SCROLLER_DIM_FROM: i8 = -0x60;
    pub const SCROLLER_DIM_X: i16 = 0x20;
    pub const SCROLLER_WRAP: (i16, u16) = (0x110, 0x10);
    pub const VEL_X: u32 = 0x28;
    pub const X_FRAC: u32 = 0x26;
    pub const GRAVITY: u32 = 0x2E;
    // --- chispas
    pub const PARTICLE: u32 = 0x09_1130;
    pub const PARTICLE_RUN: u32 = 0x09_128A;
    pub const PARTICLE_GFX: u16 = 0xE0;
    pub const PARTICLE_POS: (u16, u16) = (0x20, 0x128);
    /// Two classes: (X speed, gravity, normal script); one in four uses
    /// `PARTICLE_RARE`.
    pub const PARTICLE_KINDS: [(u16, u16, u32); 2] = [(0x300, 0x90, 0x2F_51D0), (0x200, 0xA0, 0x2F_512A)];
    pub const PARTICLE_RARE: u32 = 0x2F_5276;
    pub const PARTICLE_VEL_Y: u16 = 0xC00;
    pub const PARTICLE_ATTR: u16 = 0x2000;
    pub const PARTICLE_FADE: u8 = 6;
    pub const PARTICLE_FLOOR: i16 = 0x120;

    // --- sprites that slide in / follow the parent, and pieces
    /// Sliders (right, left): (gfx, X, Y, offset +$8C, step +$28, table column
    /// +$80, attribute, script).
    pub const SLIDERS: [(u16, u16, u16, u16, u16, u16, u16, u32); 2] = [
        (0xD9, 0x130, 0x180, 0x00D8, 0xFFE8, 0, 0xD000, 0x2F_503E),
        (0xDA, 0x020, 0x138, 0xFF28, 0x0018, 2, 0xE000, 0x2F_504A),
    ];
    pub const SLIDE: u32 = 0x08_FF88;
    pub const SLIDE_OFFSET: u32 = 0x8C;
    pub const SLIDE_STEP: u32 = 0x28;
    pub const SLIDE_COLUMN: u32 = 0x80;
    /// Table of the bounce on arriving (4 bytes per step; column X in +$80).
    pub const SLIDE_TABLE: u32 = 0x2F_4C48;
    pub const SLIDE_STEPS: i16 = 0x14;
    pub const SLIDE_MARK: u8 = 6;
    pub const SOUND_SLIDE: u16 = 0x10E0;
    /// Followers of the parent: (gfx, dX, dY, without animating the palette,
    /// attribute, sound, script).
    pub const FOLLOWERS: [(u16, u16, u16, u16, u16, Option<u16>, u32); 2] = [
        (0xDB, 0x10, 0x40, 0, 0x2000, Some(0x10E1), 0x2F_5056),
        (0xDD, 0x00, 0x20, 1, 0x0000, None, 0x2F_5062),
    ];
    pub const FOLLOW: u32 = 0x09_0098;
    pub const FOLLOW_OFFSET: [u32; 2] = [0x8C, 0x8E];
    pub const FOLLOW_NO_PAL: u32 = 0x80;
    pub const FOLLOW_PAL_DONE: u32 = 0x84;
    /// Palette animation of the follower: (first step, frames, mode).
    pub const FOLLOW_PAL: (u16, u16, u8) = (0xDE, 2, 1);
    /// Pieces A and B: (gfx, X, Y, attribute, script, loop routine).
    pub const PROP_A: (u16, u16, u16, u16, u32, u32) = (0xBE, 0xAE, 0x148, 0x4000, 0x2F_5328, 0x09_0128);
    pub const PROP_B: (u16, u16, u16, u16, u32, u32) = (0xBD, 0xAC, 0x148, 0x8000, 0x2F_531C, 0x09_01B6);
    pub const PROP_C: (u16, u16, u16, u16, u32, u32) = (0xFF, 0x98, 0x198, 0xE000, 0x2F_5368, 0x09_033C);
    pub const PROP_C_TASK: u32 = 0x09_02FE;
    pub const PROP_STEPS: i16 = 0x10;
    pub const PROP_A_TABLE: u32 = 0x2F_4B68;
    pub const PROP_B_TABLE: u32 = 0x2F_4BA8;
    pub const PROP_B_TABLE2: u32 = 0x2F_4BE8;
    pub const PROP_B_STEPS2: i16 = 4;
    /// At this step of the first table the palette is animated.
    pub const PROP_B_FLASH_AT: i16 = 0xA;
    /// Palette of piece B: (first step of its own entry, high entries and their
    /// first step).
    pub const PROP_B_PAL: (u16, [(u16, u16); 3]) = (0x100, [(0x10, 0x19B), (0x11, 0x19C), (0x12, 0x19D)]);
    pub const PROP_B_PAL_MODES: [(u16, u8); 2] = [(2, 3), (1, 6)];
    pub const PROP_B_GFX2: u16 = 0x101;
    pub const PROP_B_ENTRIES: u32 = 0x2F_4A38;

    // --- effects of the hits: zoom, shake, flash, signs
    /// Effects sprite: (gfx, attribute, priority).
    pub const FX_SPRITE: (u16, u16, u16) = (0xDF, 0xC000, 0x1C);
    pub const ZOOM_RUN: u32 = 0x09_03A4;
    pub const ZOOM_PATH: u32 = 0x09_0452;
    pub const ZOOM_PATH_RUN: u32 = 0x09_0474;
    pub const ZOOM_WAIT: u32 = 0x09_04C6;
    /// Centre (X, Y) and initial half sizes (+$8C, +$8E).
    pub const ZOOM_CENTER: (u16, u16) = (0xEC, 0x14C);
    pub const ZOOM_SIZE: u32 = 0x8C;
    pub const ZOOM_SIZE_Y: u32 = 0x8E;
    pub const ZOOM_START_SIZE: u16 = 0xF0;
    pub const ZOOM_SCRIPT: u32 = 0x2F_50B4;
    /// From this timer value it starts to shrink.
    pub const ZOOM_SHRINK_AT: i16 = 0x20;
    /// Below this size it goes down (final Y, Y half size).
    pub const ZOOM_DROP: (i16, u16, u16) = (0x24, 0x158, 0xC);
    pub const ZOOM_REST: (u16, u16) = (0xEC, 0x158);
    pub const ZOOM_SETTLE_FRAMES: i16 = 5;
    pub const ZOOM_PATH_TABLE: u32 = 0x2F_4B24;
    pub const ZOOM_PATH_STEPS: i16 = 9;
    pub const ZOOM_PATH_END: i16 = 0xD;
    pub const SHAKE: u32 = 0x09_04E4;
    pub const SHAKE_RUN: u32 = 0x09_0544;
    pub const SHAKE_POS: (u16, u16) = (0xC8, 0x140);
    pub const SHAKE_SCRIPT: u32 = 0x2F_50C4;
    pub const SHAKE_TABLE: u32 = 0x2F_4B48;
    pub const FLASH: u32 = 0x09_0592;
    pub const FLASH_RUN: u32 = 0x09_05BA;
    /// Flash: (gfx, X, Y, script).
    pub const FLASH_SPRITE: (u16, u16, u16, u32) = (0xE0, 0xA8, 0x180, 0x2F_50FC);
    pub const BANNER_POS: (u16, u16) = (0xA0, 0x180);
    /// Signs A–D: (gfx, attribute, script, loop routine).
    pub const BANNERS: [(u16, u16, u32, u32); 4] = [
        (0xE2, 0xF000, 0x2F_506E, 0x09_0600),
        (0xE2, 0xF000, 0x2F_506E, 0x09_066E),
        (0xE1, 0x0000, 0x2F_507A, 0x09_06CA),
        (0xE2, 0x0000, 0x2F_5086, 0x09_06CA),
    ];
}

/// Palette fade tasks: each setup creates one with its routine and leaves `d0`
/// in its `PARAM`.
pub mod fade {
    /// (original entry, task routine).
    pub const SPAWNERS: [(u32, u32); 4] =
        [(0x05_239E, 0x05_23EE), (0x05_23B2, 0x05_24AA), (0x05_23C6, 0x05_23FA), (0x05_23DA, 0x05_24B6)];
    pub const PARAM: u32 = 0x70;
    /// Task routines: (entry, to white) in order — out of black, out of white,
    /// into black, into white — and their loops.
    pub const FROM_BLACK: u32 = 0x05_23EE;
    pub const FROM_WHITE: u32 = 0x05_23FA;
    pub const TO_BLACK: u32 = 0x05_24AA;
    pub const TO_WHITE: u32 = 0x05_24B6;
    pub const LOOP_OUT: u32 = 0x05_2454;
    pub const LOOP_IN: u32 = 0x05_2514;
    /// Table (step, frames per step) for parameters 0–3; with any other the
    /// step is 1 and the parameter is the frames.
    pub const SPEEDS: u32 = 0x05_2570;
    pub const SPEEDS_LAST: u16 = 3;
    /// Task fields: frames per step, count, accumulated level and step.
    pub const RATE: u32 = 0x70;
    pub const WAIT: u32 = 0x72;
    pub const DONE: u32 = 0x74;
    pub const STEP: u32 = 0x8C;
    pub const LEVEL_MAX: u16 = 0x1F;
    /// Fade mode set by each (to black = 1, to white = `$FF`).
    pub const MODE_BLACK: u8 = 1;
    pub const MODE_WHITE: u8 = 0xFF;
    /// `palette::FADE_READY`: `$FF` at the end; 0 while fading.
    pub const READY: u32 = 0x10_A2CF;
    /// Fade to a colour: task, loop and end; fields (destination colour, step,
    /// accumulated value and starting level by component; frames).
    pub const TO_COLOR_TASK: u32 = 0x05_25A4;
    pub const TO_COLOR_LOOP: u32 = 0x05_262C;
    pub const TO_COLOR_END: u32 = 0x05_26AA;
    pub const TC_TARGET: [u32; 3] = [0x7C, 0x7E, 0x80];
    pub const TC_STEP: [u32; 3] = [0x76, 0x78, 0x7A];
    pub const TC_ACC: [u32; 3] = [0x82, 0x84, 0x86];
    pub const TC_START: [u32; 3] = [0x88, 0x89, 0x8A];
    pub const TC_FRAMES: u32 = 0x70;
    pub const MODE_COLOR: u8 = 0x80;
}

/// Lists of the mission renewed every frame (some have two copies that
/// alternate by the parity of the frame).
pub mod lists {
    /// Frame counter (bit 0 = parity).
    pub const FRAME: u32 = super::system::FRAME_COUNTER;
    /// Two platform lists (even / odd frames); their count in `+$30`.
    pub const PLATFORMS: [u32; 2] = [0x10_E27C, 0x10_E2AE];
    pub const PLATFORM_COUNT: u32 = 0x30;
    /// Three rings of 4 words: {previous, new, current, extra}.
    pub const RINGS: [u32; 3] = [0x10_E2F2, 0x10_E33A, 0x10_E362];
    /// Trail: three words that shift by one position.
    pub const TRAIL: [u32; 3] = [0x10_E47E, 0x10_E480, 0x10_E482];
    /// Task with one byte per parity (`+$96` / `+$97`).
    pub const PARITY_TASK: u32 = 0x10_0580;
    pub const PARITY_BYTE: u32 = 0x96;
    /// Records of `LEDGE_LEN` bytes; `PLATFORM_CAP` bytes fit in each list.
    pub const LEDGE_LEN: u16 = 6;
    pub const PLATFORM_CAP: u16 = 0x30;
    /// Fixed ledge (`$077224`…`$0772A6`): its record in world coordinates (X,
    /// Y, width and number) in `+$70`…`+$75`, the width of `+$98`, the owner's
    /// byte that removes it (`+$99`, 0 = none) and the global ledge counter.
    pub const LEDGE: u32 = 0x70;
    pub const LEDGE_WIDTH: u32 = 0x98;
    pub const LEDGE_OWNER_FLAG: u32 = 0x99;
    pub const LEDGE_COUNTER: u32 = 0x10_E2E0;
    pub const LEDGE_RUN: u32 = 0x07_726A;
    pub const CAMERA: [u32; 2] = [0x10_6F50, 0x10_6F54];
    /// World Y grows upwards from `WORLD_Y0`.
    pub const WORLD_Y0: u16 = 0x200;
    /// Removed when outside [-`VIEW_LEFT`, `VIEW_SPAN` - `VIEW_LEFT`).
    pub const VIEW_LEFT: u16 = 0x40;
    pub const VIEW_SPAN: u16 = 0x380;
}

/// Arm of the player riding the Slug (`SlugCannon_ArmOverlay_03d944`).
pub mod slug_arm {
    /// Tasks of the players and the Slug's (with who controls it in `+$6D`);
    /// `RIDE_ENABLED` = it can be ridden.
    pub const PLAYERS: [u32; 2] = [0x10_0440, 0x10_04E0];
    pub const SLUG: u32 = 0x10_0580;
    pub const CONTROLLER: u32 = 0x6D;
    pub const RIDE_ENABLED: u32 = 0x10_0609;
    pub const PILOT: u32 = 0x68;
    /// Graphics of each player: their own and two common ones.
    pub const GFX: [[u16; 3]; 2] = [[0x176, 0x190, 0x191], [0x177, 0x190, 0x192]];
    /// `+$1C` by player; `+$12` bit 4 = is player 2.
    pub const TIMER_1C: u32 = 0x1C;
    pub const TIMER_1C_INIT: [u16; 2] = [0x1B, 0x1C];
    pub const FLAGS_12: u32 = 0x12;
    pub const PLAYER2: u8 = 1 << 4;
    /// Script by the player's character (`+$71`; 5 per player).
    pub const CHARACTER: u32 = 0x71;
    pub const SCRIPTS: u32 = 0x03_DA02;
    pub const SCRIPTS_PER_PLAYER: u32 = 5;
    /// Offset (x, y) on the Slug by its tilt (`+$80`).
    pub const OFFSETS: u32 = 0x03_DAA8;
    pub const SLOPE: u32 = 0x80;
    pub const OFFSET_X: u32 = 0x5C;
    pub const OFFSET_Y: u32 = 0x5E;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const ATTR_SET: u16 = 0x4;
    /// Loop, and sound at the end.
    pub const RUN: u32 = 0x03_DA4C;
    pub const DONE: u32 = 0x03_DAA0;
    pub const DONE_SOUND: u16 = 0x108B;
}

/// Player riding the Slug (`Player_RideSlug_0364a2`).
pub mod player_ride {
    /// `+$8C` bits cleared on mounting (arm, busy, 3) and bit 2 (busy: the Slug
    /// does not crouch); `+$3A` bit 0 (face left).
    pub const FLAGS_8C: u32 = 0x8C;
    pub const CLEAR_8C: u8 = (1 << 1) | (1 << 2) | (1 << 3);
    pub const BUSY: u8 = 1 << 2;
    pub const FACING: u32 = 0x3A;
    pub const FACING_LEFT: u8 = 1 << 0;
    pub const HITBOX_CB: u32 = 0x48;
    pub const HITBOX: u32 = 0x03_28D8;
    pub const OFFSET_X: u32 = 0x7C;
    pub const OFFSET_Y: u32 = 0x7E;
    pub const RIDE_OFFSET_Y: u16 = 0x10;
    pub const STATE: u32 = 0x70;
    pub const STATE_RIDE: u8 = 2;
    pub const POSE: u32 = 0x74;
    pub const BYTE_21: u32 = 0x21;
    pub const SCRIPT: u32 = 0x27_9F08;
    pub const SPEEDS: [u32; 4] = [0x28, 0x2C, 0x2A, 0x2E];
    pub const LOOP: u32 = 0x03_6508;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const PILOT: u32 = 0x68;
    /// Slug: its task, `+$8D` bits 1 (in the air) and 4, `+$13` bit 0.
    pub const SLUG: u32 = 0x10_0580;
    pub const SLUG_8D: u32 = 0x8D;
    pub const SLUG_IN_AIR: u8 = 1 << 1;
    pub const SLUG_READY: u8 = 1 << 4;
    pub const SLUG_13: u32 = 0x13;
    pub const SLUG_DESTROYED: u8 = 1 << 0;
    /// Getting off: routine, how far down, invulnerability on jumping with A+B.
    pub const POSE2: u32 = 0x03_66FE;
    pub const JUMP_OFF: u32 = 0x03_6796;
    pub const JUMP_OFF_DY: u16 = 0x20;
    pub const INVULN: u32 = 0x45;
    pub const BYTE_59: u32 = 0x59;
    pub const EJECT_INVULN: u8 = 0x3C;
    pub const SCENE_LOADED: u32 = 0x10_6ED3;
    /// Second pose (down + C): offsets, table of `+$2C` by direction, box, pose
    /// 2 with its script, `+$3B` and its loop. Original:
    /// `Player_RideSlug_Pose2_0366fe`.
    pub const POSE2_TABLE: u32 = 0x03_24D0;
    pub const POSE2_FIELD: u32 = 0x2C;
    pub const POSE2_HITBOX: u32 = 0x03_28D8;
    pub const POSE2_STATE: u8 = 2;
    pub const POSE2_SCRIPT: u32 = 0x27_9F1C;
    pub const BYTE_3B: u32 = 0x3B;
    pub const POSE2_LOOP: u32 = 0x03_6764;
    pub const ENTER: u32 = 0x03_64A2;
}

/// Slug conducido (`Slug_DriveAlt_02e9c8`).
pub mod slug_drive {
    /// Scripts by slope index and attack pointers (`+$48`).
    pub const SCRIPTS: u32 = 0x27_9344;
    pub const ATTACKS: u32 = 0x02_A024;
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    pub const BYTE_8B: u32 = 0x8B;
    pub const BYTE_8B_DRIVE: u8 = 9;
    pub const BYTE_20: u32 = 0x20;
    pub const BYTE_20_BASE: u8 = 0x28;
    pub const LOOP: u32 = 0x02_EA26;
    /// Speed on pushing right / left.
    pub const PUSH_RIGHT: u16 = 0x2A0;
    pub const PUSH_LEFT: u16 = 0xFD60;
    /// At the end of the script: hit box and `+$60`.
    pub const HITBOX_CB: u32 = 0x48;
    pub const DONE_HITBOX: u32 = 0x02_9A14;
    pub const HANDLER_60: u32 = 0x60;
    pub const DONE_HANDLER_60: u32 = 0x02_9600;
    /// Routines it goes to.
    pub const IDLE_SLOPE: u32 = 0x02_B4D2;
    pub const IDLE_FLAT: u32 = 0x02_B38C;
    pub const CRUISE_RIGHT: u32 = 0x02_BF64;
    pub const CRUISE_LEFT: u32 = 0x02_C07A;
    pub const TURN: u32 = 0x02_E924;
    pub const FALL: u32 = 0x02_D02E;
    pub const JUMP: u32 = 0x02_F614;
    pub const FIRE: u32 = 0x02_C24A;
    pub const IDLE_ENTER_B: u32 = 0x02_DD74;
    pub const EJECT: u32 = 0x02_BBF2;
    pub const HIT_HANDLERS: u32 = 0x02_A060;
    /// Cannon shot: ammo (`+$90`), shots in progress (`+$8F`, limit
    /// `MAX_SHOTS`) and wait (`+$8E`).
    pub const AMMO: u32 = 0x90;
    pub const SHOTS: u32 = 0x8F;
    pub const MAX_SHOTS: u8 = 2;
    pub const COOLDOWN: u32 = 0x8E;
    /// Control layout and the fire button it gives.
    pub const CONTROL_LAYOUT: u32 = 0x10_6F2A;
    /// Mounted signal (`+$89`) and who controls (`+$6D`).
    pub const BOARDED: u32 = 0x89;
    pub const CONTROLLER: u32 = 0x6D;
    pub const NO_CONTROLLER: u8 = 0xFF;
    /// Engine sounds requested once (while `+$8B` ≠ 0, which is then cleared).
    pub const ENGINE_SOUND_A: u16 = 0x108F;
    pub const ENGINE_SOUND_B: u16 = 0x1092;
    /// Sound on touching ground by terrain: the normal one and that of the
    /// types with bits `$40`/`$80` (A and B).
    pub const LAND_SOUND_A: [u16; 2] = [0x1090, 0x1052];
    pub const LAND_SOUND_B: [u16; 2] = [0x1091, 0x1051];
    /// Idle on flat ground (`Slug_IdleFlat_02b38c`): scripts and attacks by
    /// slope, base of `+$20`, `+$60`, the damage box (`+$4C`) and the loop.
    pub const FLAT_SCRIPTS: u32 = 0x27_92F4;
    pub const FLAT_ATTACKS: u32 = 0x02_9FFC;
    pub const FLAT_BYTE_20: u8 = 0x14;
    pub const FLAT_HANDLER_60: u32 = 0x02_95B4;
    pub const DAMAGE_BOX: u32 = 0x4C;
    pub const FLAT_DAMAGE_BOX: u32 = 0x02_9698;
    pub const FLAT_LOOP: u32 = 0x02_B3E0;
    /// From flat ground: accelerating right / left, routine on crouching by
    /// slope and on jumping by direction.
    pub const ACCEL_RIGHT: u32 = 0x02_B8DE;
    pub const ACCEL_LEFT: u32 = 0x02_BA44;
    pub const CROUCH_BY_SLOPE: u32 = 0x02_A078;
    pub const JUMP_BY_DIR: u32 = 0x02_C9B0;
    /// Off screen: margins and the removal.
    pub const MARGINS: u32 = 0x27_964E;
    pub const DEATH_FINISH: u32 = 0x02_DCBC;
    /// Stored slope (`+$80`) and the table that says whether it counts as flat
    /// (byte ≠ 0) or a slope (0), with a signed index.
    pub const SLOPE: u32 = 0x80;
    pub const FLAT_BY_SLOPE: u32 = 0x02_A558;
    /// Idle on a slope (`Slug_IdleSlope_02b4d2`): requested speed (`+$36`),
    /// acceleration (`+$2C`), bit 5 of `+$8C`, bit 2 of `+$8D`, the push lock
    /// (`+$92`), the attack brake (`+$3B`) and the tilt of the sprite (scripts
    /// by index, centre and limit).
    pub const SPEED: u32 = 0x36;
    pub const ACC_X: u32 = 0x2C;
    pub const FLAGS_8C: u32 = 0x8C;
    pub const BIT_8C_5: u8 = 1 << 5;
    pub const FLAGS_8D: u32 = 0x8D;
    pub const BIT_8D_2: u8 = 1 << 2;
    pub const PUSH_LOCK: u32 = 0x92;
    pub const NO_ATTACKS: u32 = 0x3B;
    pub const LAYOUT_BOOST: u8 = 3;
    pub const TILT_SCRIPTS: u32 = 0x2B_0C30;
    pub const TILT_CENTER: u16 = 0x20;
    pub const TILT_MAX: u16 = 0x40;
    pub const SLOPE_LOOP: u32 = 0x02_B544;
    pub const SLOPE_CROUCH: u32 = 0x02_B6F4;
    pub const FALL_START: u32 = 0x02_CFFA;
    pub const FIRE_SLOPE: u32 = 0x02_C71E;
    pub const DESTROYED: u32 = 0x02_FC70;
    /// Cruising right / left (`Slug_CruiseRightB_02bf64`,
    /// `Slug_CruiseLeftB_02c07a`): scripts by slope, base of `+$20`, loops,
    /// where it goes on a slope (the two entries of `Slug_IdleSlopeJmp_02b4ca`)
    /// and on release (braking).
    pub const CRUISE_RIGHT_SCRIPTS: u32 = 0x27_93D0;
    pub const CRUISE_LEFT_SCRIPTS: u32 = 0x27_9524;
    pub const CRUISE_RIGHT_BYTE_20: u8 = 0;
    pub const CRUISE_LEFT_BYTE_20: u8 = 5;
    pub const CRUISE_RIGHT_LOOP: u32 = 0x02_BFB0;
    pub const CRUISE_LEFT_LOOP: u32 = 0x02_C0C6;
    pub const SLOPE_FROM_RIGHT: u32 = 0x02_B4CA;
    pub const SLOPE_FROM_LEFT: u32 = 0x02_B4CE;
    pub const BRAKE_RIGHT: u32 = 0x02_BD00;
    pub const BRAKE_LEFT: u32 = 0x02_BE32;
    /// Acceleration (`Slug_AccelRightB_02b8d8`, `Slug_AccelLeftB_02ba3e`):
    /// frames it lasts (`+$91`), scripts and sounds by slope, base of `+$20`,
    /// loops (count and rest).
    pub const ACCEL_TIMER: u32 = 0x91;
    pub const ACCEL_FRAMES: u8 = 8;
    pub const NO_SOUND: u16 = 0xFFFF;
    pub const ACCEL_RIGHT_SCRIPTS: u32 = 0x27_945C;
    pub const ACCEL_LEFT_SCRIPTS: u32 = 0x27_9538;
    pub const ACCEL_RIGHT_SOUNDS: u32 = 0x02_B8CE;
    pub const ACCEL_LEFT_SOUNDS: u32 = 0x02_BA34;
    pub const ACCEL_RIGHT_BYTE_20: u8 = 0x19;
    pub const ACCEL_LEFT_BYTE_20: u8 = 0x1E;
    pub const ACCEL_RIGHT_LOOP: u32 = 0x02_B948;
    pub const ACCEL_LEFT_LOOP: u32 = 0x02_BAAE;
    pub const ACCEL_RIGHT_RUN: u32 = 0x02_B960;
    pub const ACCEL_LEFT_RUN: u32 = 0x02_BAC6;
    /// Braking (`Slug_BrakeRight_02bd00`, `Slug_BrakeLeft_02be32`): scripts by
    /// slope, base of `+$20` and loops (count and rest).
    pub const BRAKE_RIGHT_SCRIPTS: u32 = 0x27_9358;
    pub const BRAKE_LEFT_SCRIPTS: u32 = 0x27_94FC;
    pub const BRAKE_RIGHT_BYTE_20: u8 = 0x0A;
    pub const BRAKE_LEFT_BYTE_20: u8 = 0x0F;
    pub const BRAKE_RIGHT_LOOP: u32 = 0x02_BD48;
    pub const BRAKE_LEFT_LOOP: u32 = 0x02_BE7A;
    pub const BRAKE_RIGHT_RUN: u32 = 0x02_BD5E;
    pub const BRAKE_LEFT_RUN: u32 = 0x02_BE90;
}

/// Crouched Slug (down pressed): moving, turning, braking, on a slope,
/// accelerating, decelerating, cruising, the charge and the jump.
pub mod slug_crouch {
    pub const VEL_X: u32 = 0x28;
    pub const ACC_X: u32 = 0x2C;
    pub const BYTE_20: u32 = 0x20;
    pub const STEPS: u32 = 0x3B;
    pub const HITBOX_CB: u32 = 0x48;
    pub const FLAGS_5B: u32 = 0x5B;
    pub const BIT_5B_7: u8 = 1 << 7;
    pub const HANDLER_60: u32 = 0x60;
    pub const DRIVE_HANDLER_60: u32 = 0x02_9600;
    pub const SLOPE: u32 = 0x80;
    pub const BYTE_8B: u32 = 0x8B;
    pub const BYTE_8B_DRIVE: u8 = 3;
    pub const BYTE_8B_SLOPE: u8 = 0xFF;
    pub const FLAGS_8C: u32 = 0x8C;
    pub const BIT_8C_1: u8 = 1 << 1;
    pub const BIT_8C_5: u8 = 1 << 5;
    pub const FLAGS_8D: u32 = 0x8D;
    pub const BIT_8D_2: u8 = 1 << 2;
    pub const BIT_8D_4: u8 = 1 << 4;
    pub const TIMER: u32 = 0x91;
    pub const TIMER_FRAMES: u8 = 8;
    pub const FUSE: u32 = 0x92;
    pub const FUSE_FRAMES: u8 = 0x30;
    pub const FUSE_RESET: u8 = 0x29;
    /// Down button (the mask of `input::pressed`).
    pub const DOWN: u8 = 0x02;
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    pub const NO_SOUND: u16 = 0xFFFF;
    /// Scripts by slope (or tables by turning steps) and `+$20`.
    pub const DRIVE_SCRIPTS: u32 = 0x27_940C;
    pub const DRIVE_ATTACKS: u32 = 0x02_A024;
    pub const DRIVE_BYTE_20: u8 = 0x23;
    pub const DRIVE_B_SCRIPTS: u32 = 0x27_9420;
    pub const DRIVE_B_BYTE_20: u8 = 0x41;
    pub const TURN_ATTACK: u32 = 0x02_9A68;
    pub const TURN_SCRIPTS: u32 = 0x27_94D4;
    pub const TURN_BYTE_20: u8 = 0x46;
    pub const TURN_ALT_SCRIPTS: u32 = 0x27_94C0;
    pub const TURN_ALT_BYTE_20: u8 = 0x6E;
    pub const TURN_STEPS: u8 = 8;
    pub const MOVE_BYTE_20: u8 = 0x96;
    pub const BRAKE_SCRIPTS: u32 = 0x27_93E4;
    pub const ACCEL_SCRIPTS: [u32; 2] = [0x27_9470, 0x27_9484];
    pub const ACCEL_SOUNDS: [u32; 2] = [0x02_B8CE, 0x02_BA34];
    pub const DECEL_SCRIPTS: [u32; 2] = [0x27_93BC, 0x27_93F8];
    pub const CRUISE_SCRIPTS: [u32; 2] = [0x27_9434, 0x27_9448];
    pub const KNOCK_SCRIPTS: u32 = 0x27_9394;
    pub const KNOCK_SOUNDS: u32 = 0x02_BB9A;
    pub const KNOCK_MUSIC: u16 = 0x10E9;
    pub const KNOCK_VEL_X: u16 = 0x600;
    pub const JUMP_SCRIPTS: u32 = 0x27_9308;
    /// X speed of each jump entry (`$02F614 + 8·i`).
    pub const JUMP_VEL_X: [u16; 7] = [0, 0x2AA, 0xFD56, 0x155, 0xFEAB, 0xAA, 0xFF56];
    /// Tilt on a slope: script table and base of `+$20` (that of being stuck is
    /// fixed).
    pub const STALL_TILT: u32 = 0x2B_0C74;
    pub const STALL_BYTE_20: u8 = 0xC3;
    pub const STALL_SOUNDS: [u16; 2] = [0x10AF, 0x10B0];
    pub const SLOPE_IDLE_TILT: u32 = 0x2B_0CB8;
    pub const SLOPE_IDLE_BYTE_20: u8 = 0x41;
    pub const SLOPE_MOUNT_TILT: u32 = 0x2B_0CFC;
    pub const SLOPE_MOUNT_BYTE_20: u8 = 0x82;
    pub const TILT_CENTER: u16 = 0x20;
    pub const TILT_MAX: u16 = 0x40;
    /// Rutinas propias.
    pub const DRIVE: u32 = 0x02_E6C2;
    pub const DRIVE_LOOP: u32 = 0x02_E722;
    pub const DRIVE_B_LOOP: u32 = 0x02_E85C;
    pub const TURN_ALT: u32 = 0x02_EB14;
    pub const BRAKE: u32 = 0x02_EBB0;
    pub const BRAKE_LOOP: u32 = 0x02_EC00;
    pub const STALL: [u32; 2] = [0x02_ECA6, 0x02_ECB4];
    pub const STALL_ENTER: u32 = 0x02_ECC2;
    pub const STALL_LOOP: u32 = 0x02_ED1C;
    pub const ACCEL_ENTER: [u32; 2] = [0x02_EE7E, 0x02_EFB0];
    pub const ACCEL_COUNT: [u32; 2] = [0x02_EEE4, 0x02_F016];
    pub const ACCEL_RUN: [u32; 2] = [0x02_EEFC, 0x02_F02E];
    pub const KNOCK: u32 = 0x02_F0E6;
    pub const KNOCK_START: u32 = 0x02_F154;
    pub const KNOCK_LOOP: u32 = 0x02_F16E;
    pub const DECEL: [u32; 2] = [0x02_F202, 0x02_F312];
    pub const DECEL_COUNT: [u32; 2] = [0x02_F24E, 0x02_F35E];
    pub const DECEL_RUN: [u32; 2] = [0x02_F264, 0x02_F374];
    pub const CRUISE: [u32; 2] = [0x02_F422, 0x02_F4FC];
    pub const CRUISE_LOOP: [u32; 2] = [0x02_F466, 0x02_F540];
    pub const JUMP: u32 = 0x02_F614;
    pub const SLOPE_IDLE: u32 = 0x02_B6F4;
    pub const SLOPE_IDLE_LOOP: u32 = 0x02_B764;
    pub const SLOPE_MOUNT: u32 = 0x02_B7DA;
    pub const SLOPE_MOUNT_LOOP: u32 = 0x02_B84A;
    /// Take-off loop (`Slug_JumpCrouch_Loop_02c95c`).
    pub const JUMP_CROUCH_LOOP: u32 = 0x02_C95C;
    /// Routines of other states.
    pub const DRIVE_ALT: u32 = 0x02_E9C8;
    pub const IDLE_SLOPE: u32 = 0x02_B4D2;
    pub const FALL: u32 = 0x02_D02E;
    pub const FALL_START: u32 = 0x02_CFFA;
    pub const IDLE_ENTER_B: u32 = 0x02_DD74;
    pub const HIT_HANDLERS: u32 = 0x02_A060;
    pub const JUMP_BY_DIR: u32 = 0x02_C9B0;
    pub const FIRE_SLOPE: u32 = 0x02_C71E;
    pub const DESTROYED: u32 = 0x02_FC70;
}

/// Shot of the Slug's cannon (`Slug_FireIdle_02c190` …
/// `Slug_FireRecoil_02c432`).
pub mod slug_fire {
    /// Scripts by slope of the shot and of the recoil.
    pub const SCRIPTS: u32 = 0x27_9498;
    pub const RECOIL_SCRIPTS: u32 = 0x27_94E8;
    /// Base of `+$20` idle and on flat ground.
    pub const IDLE_BYTE_20: u8 = 0x14;
    pub const FLAT_BYTE_20: u8 = 0x3C;
    /// Bit of the player mask with which only falling smoke comes out.
    pub const MASK_BIT: u8 = 4;
    /// Side (`+$84`, `$FF` = left) and shells: to the right idle, on flat
    /// ground and to the left; muzzle smoke and falling smoke.
    pub const SIDE: u32 = 0x84;
    pub const SHELL_IDLE: u32 = 0x03_11C0;
    pub const SHELL_FLAT: u32 = 0x03_12B2;
    pub const SHELL_LEFT: u32 = 0x03_1240;
    pub const SMOKE: u32 = 0x03_19F0;
    pub const SMOKE_DROP: u32 = 0x03_1944;
    /// Wait after firing and below what value it lets it crouch/jump.
    pub const COOLDOWN: u8 = 0x1E;
    pub const COOLDOWN_FREE: u8 = 0x10;
    /// `+$8D` bit 0: ha disparado.
    pub const FLAGS_8D: u32 = 0x8D;
    pub const FIRED: u8 = 1 << 0;
    /// Direction buttons (left or right) that keep it moving.
    pub const MOVE_BUTTONS: u8 = 0x0C;
    /// X speed limit.
    pub const MAX_VEL: u16 = 0x540;
    /// Estados.
    pub const FIRE_FLAT: u32 = 0x02_C24A;
    pub const LOOP: u32 = 0x02_C33A;
    pub const RECOIL: u32 = 0x02_C432;
    pub const RECOIL_LOOP: u32 = 0x02_C46E;
    pub const MOVE_RIGHT: u32 = 0x02_C572;
    pub const MOVE_LEFT: u32 = 0x02_C648;
    pub const MOVE_RIGHT_LOOP: u32 = 0x02_C582;
    pub const MOVE_LEFT_LOOP: u32 = 0x02_C658;
    pub const RESUME: u32 = 0x02_C554;
    /// Shot on a slope: its own falling smoke, loop (one frame) and vertical
    /// speed limit.
    pub const SMOKE_DROP_SLOPE: u32 = 0x03_1922;
    pub const SLOPE_LOOP: u32 = 0x02_C81E;
    pub const MAX_VEL_Y: u16 = 0x400;
}

/// Shell of the Slug's cannon (`VehicleLaunch_*`), the smoke of its trail and
/// its explosion.
pub mod slug_shell {
    /// Fields: attack boxes, angle (1/256), picture, range, speed, distance
    /// covered, trail counter (`$FF` = no trail) and its routine.
    pub const ATTACKS: u32 = 0x4C;
    pub const ANGLE: u32 = 0x34;
    pub const FRAME: u32 = 0x30;
    pub const RANGE: u32 = 0x72;
    pub const SPEED: u32 = 0x36;
    pub const TRAVEL: u32 = 0x70;
    pub const TRAIL: u32 = 0x20;
    pub const NO_TRAIL: u8 = 0xFF;
    pub const TRAIL_FX: u32 = 0x74;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_FLY: u16 = 0xD000;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const ANIM_TIMER: u32 = 0x46;
    /// `+$13` bit 1: the box has hit something; `+$5A` bit 5: against the wall.
    pub const FLAGS_13: u32 = 0x13;
    pub const BLOCKED: u8 = 1 << 1;
    pub const WALL: u8 = 1 << 5;
    /// Hardness of the box hit with which it disappears without bursting.
    pub const ARMOURED: u8 = 6;
    /// The Slug's: slope index, cannon angle and pointer to the picture.
    pub const SLUG_SLOPE_IDX: u32 = 0x94;
    pub const SLUG_ANGLE: u32 = 0x80;
    pub const SLUG_POSE: u32 = 0x70;
    /// Cannon angle + 8 if positive, + $10 if not.
    pub const ANGLE_OFFSET: (u16, u16) = (8, 0x10);
    /// Table by slope {-, -, dx, dy, angle} of the idle shot.
    pub const OFFSETS: u32 = 0x03_115C;
    pub const OFFSET_LEN: u32 = 10;
    /// The same table for the point-blank shot on a slope and in the air.
    pub const OFFSETS_SLOPE: u32 = 0x03_118E;
    /// Script and loop of the point-blank flash.
    pub const POINT_BLANK_SCRIPT: u32 = 0x03_19D0;
    pub const POINT_BLANK_LOOP: u32 = 0x03_199C;
    /// Attack boxes, script and graphic.
    pub const SHELL_ATTACKS: u32 = 0x03_0E20;
    pub const SCRIPT: u32 = 0x29_FA8A;
    pub const GFX: u16 = 0x58;
    pub const SOUND: u16 = 0x1084;
    /// Muzzle flash.
    pub const FLASH: u32 = 0x07_7AB6;
    /// Speeds and ranges (idle, to the left, on flat ground, strong, on
    /// pushing) and exit speed.
    pub const SPEED_BASE: u16 = 0x600;
    pub const SPEED_FAST: u16 = 0xC00;
    pub const LAUNCH_SPEED: u16 = 0x700;
    pub const RANGE_IDLE: u16 = 0x4400;
    pub const RANGE_LEFT: u16 = 0x6000;
    pub const RANGE_FLAT: u16 = 0x1000;
    pub const RANGE_FAST: u16 = 0x7400;
    pub const RANGE_PUSH: u16 = 0x26AA;
    pub const MUZZLE_DY: u16 = 8;
    /// Control layouts with a strong shot (several buttons / pushing) and with
    /// a trail on every frame.
    pub const LAYOUT_MULTI: u8 = 5;
    pub const LAYOUT_PUSH: u8 = 3;
    pub const LAYOUT_EVERY_A: u8 = 3;
    pub const LAYOUT_EVERY_B: u8 = 2;
    pub const TRAIL_MASK: u8 = 0x0B;
    /// Glide: accelerations and fall limit.
    pub const GLIDE_ACC: (u16, u16) = (0xFFE0, 0xFEEA);
    pub const MAX_FALL: u16 = 0x700;
    /// Off screen margins.
    pub const MARGINS: u32 = 0x03_1154;
    /// Bursts: mark, sound, the three boxes of the wave and the explosion.
    pub const IMPACT_FLAG: u32 = 0x10_A2D1;
    pub const CRASH_SOUND: u16 = 0x10F2;
    pub const BLAST_ATTACKS: [u32; 3] = [0x03_0F68, 0x03_100C, 0x03_10B0];
    pub const EXPLOSION_GFX: u16 = 0x178;
    pub const EXPLOSION_SCRIPT: u32 = 0x29_E64A;
    pub const EXPLOSION_ATTR: u16 = 0x2000;
    /// Smoke of the trail.
    pub const SMOKE: u32 = 0x03_1B78;
    pub const SMOKE_GFX: u16 = 4;
    pub const SMOKE_SCRIPT: u32 = 0x03_23CC;
    pub const SMOKE_FRAMES: u16 = 2;
    /// Estados.
    pub const FLY: u32 = 0x03_1542;
    pub const CRUISE: u32 = 0x03_156C;
    pub const FALL: u32 = 0x03_1594;
    pub const GLIDE: u32 = 0x03_168A;
    pub const GLIDE_LOOP: u32 = 0x03_16BE;
    pub const CRASH: u32 = 0x03_17D2;
    pub const CRASH_JMP: u32 = 0x03_18B4;
    pub const DESPAWN: u32 = 0x03_18B8;
    pub const RELEASE: u32 = 0x03_18D4;
    pub const BLAST_A: u32 = 0x03_1826;
    pub const BLAST_B: u32 = 0x03_184E;
    pub const BLAST_C: u32 = 0x03_1876;
    pub const BLAST_END: u32 = 0x03_18AC;
    pub const EXPLOSION: u32 = 0x03_1BD0;
    pub const EXPLOSION_LOOP: u32 = 0x03_1C02;
    pub const SMOKE_LOOP: u32 = 0x03_1B98;
}

/// Single-animation explosions (`system::explosion`). Gun platform
/// (`asm/enemies/vehicles/gun_platform_04bb9a.s`): the pieces that fly off on
/// destroying it and the gunner it releases.
pub mod gun_platform {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    /// X speed the piece brings (if not positive, taken from the table by
    /// difficulty `FLY_SPEEDS`).
    pub const SPEED: u32 = 0x36;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const FACING_LEFT: u8 = 1 << 0;
    pub const ATTACKS: u32 = 0x48;
    pub const NO_ATTACKS: u32 = 0xFFFF_FFFF;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const FLAG_6B_BIT4: u8 = 1 << 4;
    pub const FLAGS_13: u32 = 0x13;
    pub const SPENT: u8 = 1 << 1;
    /// Layer bits of `ATTR` (those cleared by `& $FFE3`) and those of the
    /// flight and of the ground.
    pub const ATTR_LAYER_KEEP: u16 = 0xFFE3;
    pub const ATTR_LAYER_FLY: u16 = 0x14;
    pub const ATTR_LAYER_LAND: u16 = 0x0;
    /// Piece: script on leaving, flight script, speeds by difficulty, graphic,
    /// attributes in flight and on the ground and how far it rises on leaving.
    pub const PART_SCRIPT: u32 = 0x29_08C8;
    pub const FLY_SCRIPT: u32 = 0x29_088E;
    pub const FLY_SPEEDS: u32 = 0x2B_D1DE;
    pub const PART_GFX: u16 = 0x1CF;
    pub const FLY_ATTR: u16 = 0xD000;
    pub const LAND_ATTR: u16 = 0x4000;
    pub const PART_RISE: u16 = 8;
    /// Explosion variant on falling (`Explosion_Fire_077f6a`).
    pub const LAND_EXPLOSION: usize = 5;
    /// Routines of the piece: entry halfway through the routine (the one used
    /// by `GunPlatform_SpawnFlyingPart_04ca7c`), loop, fall and removal.
    pub const PART_FLY: u32 = 0x04_C86E;
    pub const PART_LOOP: u32 = 0x04_C8C2;
    pub const PART_LAND: u32 = 0x04_C910;
    pub const PART_GONE: u32 = 0x04_C934;
    /// On creating a piece: offset from the platform.
    pub const PART_SPAWN_DX: u16 = 0x20;
    pub const PART_SPAWN_DY: u16 = 4;
    /// Gunner who jumps on destroying it (`TurretCar_Gunner_0620da`), his sound
    /// and how much higher he appears.
    pub const GUNNER: u32 = 0x06_20DA;
    pub const GUNNER_SOUND: u16 = 0x1067;
    pub const GUNNER_DY: u16 = 0x20;

    // --- The platform and its crew ----------------------------------------
    /// State of the piece (checked by its children): waits, aims, fires (2 and
    /// 3 alternate), `$FF` destroyed.
    pub const STATE: u32 = 0x20;
    pub const ST_IDLE: u8 = 0;
    pub const ST_AIM: u8 = 1;
    pub const ST_FIRE_A: u8 = 2;
    pub const ST_FIRE_B: u8 = 3;
    pub const ST_DEAD: u8 = 0xFF;
    /// 1 = damaged (changes sprites).
    pub const DAMAGED: u32 = 0x21;
    pub const FLAGS_12: u32 = 0x12;
    pub const SOLID: u8 = 1 << 1;
    /// `FLAGS_13` bit 3: pending hit.
    pub const HIT: u8 = 1 << 3;
    pub const PRIO_TIMER: u32 = 0x1C;
    pub const PRIO_TIMER_INIT: u16 = 0x19;
    pub const ATTACK: u32 = 0x4C;
    pub const HIT_KIND: u32 = 0x58;
    pub const DRAW_FLAGS: u32 = 0x5A;
    /// Bit 7 of the parent: blinks (the child sets bit 0).
    pub const BLINK: u8 = 1 << 7;
    pub const BLINK_CHILD: u8 = 1 << 0;
    pub const HEALTH: u32 = 0x66;
    pub const VARIANT: u32 = 0x70;
    pub const HATCH_DY: u32 = 0x72;
    /// Offset of the cannon from the platform.
    pub const GUN_OFFSET: [u32; 2] = [0x74, 0x76];
    pub const JUST_HIT: u32 = 0x78;
    pub const IDLE_TIMER: u32 = 0x80;
    pub const SHOTS: u32 = 0x82;
    pub const FIRE_PERIOD: u32 = 0x84;
    pub const FIRE_COUNT: u32 = 0x86;
    pub const TIMER: u32 = 0x88;
    /// Shots made (bit 0 alternates A and B).
    pub const SHOT_PARITY: u32 = 0x8A;
    pub const DROP_KIND: u32 = 0x98;
    pub const DROP_FIELD: u16 = 0x99;

    pub const GFX: u16 = 0x84;
    pub const BASE_ATTR: u16 = 0x4000;
    pub const HATCH_ATTR: u16 = 0x8000;
    pub const SHIELD_ATTR: u16 = 0;
    pub const RIDER_ATTR: u16 = 0x2000;
    pub const LAYER_BASE: u16 = 8;
    /// Tables by difficulty: health of the base and of the shield, wait, shots
    /// per burst and frames between shots.
    pub const BASE_HEALTHS: u32 = 0x2B_D0DA;
    pub const SHIELD_HEALTHS: u32 = 0x2B_D15C;
    pub const IDLE_TIMES: u32 = 0x2B_D260;
    pub const FIRE_PERIODS: u32 = 0x2B_D2E2;
    pub const BURST_SHOTS: u32 = 0x2B_D364;
    /// Tables by variant: scenery cells, hatch?, shield?, crew member (1 = A, 2
    /// = B), DY of the hatch and position of the cannon.
    pub const CELLS: u32 = 0x29_02D8;
    pub const HAS_HATCH: u32 = 0x29_02E8;
    pub const HAS_SHIELD: u32 = 0x29_02EC;
    pub const RIDERS: u32 = 0x29_02F0;
    pub const HATCH_DYS: u32 = 0x29_02F4;
    pub const GUN_OFFSETS: u32 = 0x29_0EFE;
    /// Scripts by damage and variant (base and shield), and those of the hatch.
    pub const BASE_SCRIPTS: u32 = 0x29_0304;
    pub const SHIELD_SCRIPTS: u32 = 0x29_030C;
    pub const HATCH_HOLD_SCRIPTS: u32 = 0x29_0334;
    pub const HATCH_FIRE_SCRIPTS: u32 = 0x29_033C;
    pub const HATCH_OPEN_SCRIPTS: u32 = 0x29_0344;
    pub const HATCH_CLOSE_SCRIPTS: u32 = 0x29_034C;
    pub const FALL_SCRIPTS: u32 = 0x29_0374;
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    pub const WRECK_SCRIPT: u32 = 0x29_0864;
    pub const GUN_SCRIPT: u32 = 0x29_0876;
    pub const GUN_DAMAGED_SCRIPT: u32 = 0x29_0882;
    pub const GUN_ATTACK: u32 = 0x29_0D70;
    pub const MARGINS: u32 = 0x29_0912;
    pub const KILL_CELLS: u32 = 0x29_0E6C;
    /// Explosions (`spawner::install`): on dying and on becoming damaged (by
    /// the hit, plus the common one).
    pub const DEATH_FX: [u32; 2] = [0x29_0EA4, 0x29_0EB6];
    pub const DAMAGE_FX_KIND1: u32 = 0x29_0EC8;
    pub const DAMAGE_FX_OTHER: u32 = 0x29_0EEC;
    pub const DAMAGE_FX: u32 = 0x29_0EDA;
    pub const DEATH_SOUND: u16 = 0x1023;
    pub const DAMAGE_SOUND: u16 = 0x1027;
    /// With less health than this it becomes damaged.
    pub const DAMAGED_BELOW: i16 = 0x32;
    pub const FIRE_FRAMES: u16 = 0x1B;
    pub const ARM_FRAMES: u16 = 0x1E;
    pub const DEATH_FRAMES: u16 = 0xA;
    /// Global work byte it sets to 0 every frame.
    pub const GLOBAL_FLAG: u32 = 0x10_E39A;
    /// Crew: graphic, how much lower they appear and the adjustment of B.
    pub const RIDER_GFX: u16 = 0x38;
    pub const RIDER_DY: u16 = 0x18;
    pub const RIDER_B_SHIFT: (u16, u16) = (0xA, 0xB);
    pub const RIDER_A_HITBOX: u32 = 0x29_0C20;
    pub const RIDER_B_HITBOX: u32 = 0x29_0C74;
    /// Crew scripts: wait, alert, shot and (only B) return.
    pub const RIDER_A_SCRIPTS: [u32; 3] = [0x28_E6B0, 0x28_E6BC, 0x28_E6C8];
    pub const RIDER_B_SCRIPTS: [u32; 4] = [0x28_E312, 0x28_E8F4, 0x28_EC54, 0x28_E934];
    /// Deaths of the crew (`human_death::fall_slump` / `fall_land`).
    pub const RIDER_A_DEATH: u32 = 0x04_A154;
    pub const RIDER_B_DEATH: u32 = 0x04_A146;

    pub const CREW: u32 = 0x04_BC48;
    pub const IDLE: u32 = 0x04_BCF8;
    pub const IDLE_RUN: u32 = 0x04_BD0C;
    pub const REARM: u32 = 0x04_BD5E;
    pub const ARM: u32 = 0x04_BD6C;
    pub const ARM_RUN: u32 = 0x04_BD82;
    pub const AIM: u32 = 0x04_BD90;
    pub const FIRE_A: u32 = 0x04_BE04;
    pub const FIRE_A_RUN: u32 = 0x04_BE10;
    pub const FIRE_B: u32 = 0x04_BE72;
    pub const FIRE_B_RUN: u32 = 0x04_BE7E;
    pub const HATCH: u32 = 0x04_BEE0;
    pub const HATCH_WAIT: u32 = 0x04_BF1C;
    pub const HATCH_WAIT_RUN: u32 = 0x04_BF22;
    pub const HATCH_OPEN: u32 = 0x04_BF58;
    pub const HATCH_OPEN_RUN: u32 = 0x04_BF82;
    pub const HATCH_FIRE: u32 = 0x04_BFF0;
    pub const HATCH_FIRE_RUN: u32 = 0x04_C01A;
    pub const HATCH_HOLD: u32 = 0x04_C088;
    pub const HATCH_CLOSE: u32 = 0x04_C128;
    pub const HATCH_CLOSE_RUN: u32 = 0x04_C152;
    pub const SHIELD: u32 = 0x04_C1B0;
    pub const SHIELD_RUN: u32 = 0x04_C208;
    pub const SHIELD_FIRE: u32 = 0x04_C276;
    pub const RIDER_B: u32 = 0x04_C2E4;
    pub const RIDER_B_IDLE: u32 = 0x04_C334;
    pub const RIDER_B_IDLE_RUN: u32 = 0x04_C346;
    pub const RIDER_B_ALERT: u32 = 0x04_C368;
    pub const RIDER_B_ANIM: u32 = 0x04_C374;
    pub const RIDER_B_ANIM_RUN: u32 = 0x04_C37A;
    pub const RIDER_B_FIRE: u32 = 0x04_C3B4;
    pub const RIDER_B_FIRE_RUN: u32 = 0x04_C3C6;
    pub const RIDER_B_RETURN: u32 = 0x04_C3EA;
    pub const RIDER_B_RETURN_RUN: u32 = 0x04_C3FC;
    pub const RIDER_A: u32 = 0x04_C44A;
    pub const RIDER_A_IDLE: u32 = 0x04_C48E;
    pub const RIDER_A_IDLE_RUN: u32 = 0x04_C4A0;
    pub const RIDER_A_ALERT: u32 = 0x04_C4C2;
    pub const RIDER_A_ANIM: u32 = 0x04_C4CE;
    pub const RIDER_A_ANIM_RUN: u32 = 0x04_C4D4;
    pub const RIDER_A_FIRE: u32 = 0x04_C50E;
    pub const RIDER_A_FIRE_RUN: u32 = 0x04_C520;
    pub const MARK_DEAD: u32 = 0x04_C578;
    pub const FREE_CHILD: u32 = 0x04_C58C;
    pub const DESTROYED: u32 = 0x04_C5A4;
    pub const DESTROYED_RUN: u32 = 0x04_C5DA;
    pub const FALL_APART: u32 = 0x04_C606;
    pub const FALL_APART_RUN: u32 = 0x04_C656;
    pub const WRECK: u32 = 0x04_C68A;
    pub const WRECK_RUN: u32 = 0x04_C6AA;
    pub const GUN: u32 = 0x04_C776;
    pub const GUN_RUN: u32 = 0x04_C7C2;
    pub const GUN_DAMAGED: u32 = 0x04_C832;
    pub const GUN_DAMAGED_RUN: u32 = 0x04_C844;
}

/// Flying gunship and its gunner (`system::gunship`).
pub mod gunship {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const SUB_Y: u32 = 0x27;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const FLAGS_13: u32 = 0x13;
    pub const SPENT: u8 = 1 << 1;
    pub const HIT: u8 = 1 << 3;
    /// Bit 6 of `FLAGS_13`: moves without being dragged by the scene.
    pub const FREE_MOVE: u8 = 1 << 6;
    pub const PRIO_TIMER: u32 = 0x1C;
    /// State: 1 = finished (its children go).
    pub const STATE: u32 = 0x20;
    pub const ST_GONE: u8 = 1;
    /// Heading of the route (high byte).
    pub const ANGLE: u32 = 0x34;
    pub const SPEED: u32 = 0x36;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const FACING: u32 = 0x3A;
    pub const HITBOX: u32 = 0x48;
    pub const ATTACK: u32 = 0x4C;
    pub const CONTACT: u32 = 0x60;
    pub const HEALTH: u32 = 0x66;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const FLAG_6B_BIT4: u8 = 1 << 4;
    /// Base speed (by difficulty and parameter) of the ship.
    pub const BASE_SPEED: u32 = 0x72;
    /// Drawing state of the ship (picks the point the gunner hangs from) and
    /// mark that he cannot let go yet.
    pub const POSE: u32 = 0x7D;
    pub const HOLD_GUNNER: u32 = 0x7F;
    /// Height above the ground at which the gunner stops falling.
    pub const STOP_HEIGHT: u32 = 0x82;
    /// Copy of Y, its fraction and the Y speed before moving.
    pub const SAVED_Y: u32 = 0x86;
    pub const SAVED_SUB_Y: u32 = 0x89;
    pub const SAVED_VEL_Y: u32 = 0x8A;
    /// How far the box is raised from the drawing.
    pub const LIFT: u32 = 0x8C;
    /// Path (`system::path_script`).
    pub const PATH: u32 = 0x90;
    pub const PATH_DIST: u32 = 0x94;
    pub const PATH_FRAC: u32 = 0x96;
    /// Parameters: route, gunner class (2 = random), speed index, fixed height,
    /// whether it bursts without falling (2 = random), whether the scene does
    /// not drag it and whether the gunner falls with a bomb.
    pub const P_PATH: u32 = 0x98;
    pub const P_GUNNER: u32 = 0x99;
    pub const P_SPEED: u32 = 0x9A;
    pub const P_FIXED_Y: u32 = 0x9B;
    pub const P_EXPLODE: u32 = 0x9C;
    pub const P_FREE_MOVE: u32 = 0x9D;
    pub const P_BOMB: u32 = 0x9E;
    pub const RANDOM: u8 = 2;

    pub const GFX: u16 = 0x3B;
    pub const GUNNER_GFX: u16 = 0x3C;
    pub const SHELL_GFX: u16 = 4;
    pub const PRIO_SHIP: u16 = 9;
    pub const PRIO_GUNNER: u16 = 6;
    pub const SPEEDS: u32 = 0x2D_4A4E;
    pub const HEALTHS: u32 = 0x2B_91FE;
    pub const GUNNER_HEALTHS: u32 = 0x2B_9488;
    pub const GUNNER_SPEEDS: u32 = 0x2B_950A;
    pub const PATHS: u32 = 0x2D_4A2E;
    pub const ANGLE_SPEEDS: u32 = 0x2D_4AA6;
    pub const HEIGHT_SOUNDS: u32 = 0x2D_4A22;
    pub const SHAKE: u32 = 0x2D_4A9E;
    pub const GUNNER_OFFSETS: u32 = 0x2D_4A5E;
    pub const FRAME_COUNT: u32 = 0x10_6F28;
    pub const MARGINS: u32 = 0x2D_49B6;
    /// Attributes and layers: flying, falling, bursting and the pieces.
    pub const FLY_ATTR: (u16, u16) = (0xC000, 0x14);
    pub const FALL_ATTR: (u16, u16) = (0xC000, 0x1C);
    pub const DIE_ATTR: (u16, u16) = (0x4000, 0);
    pub const PIECE_ATTR: (u16, u16) = (0x8000, 0);
    pub const GUNNER_ATTR: (u16, u16) = (0xD000, 0x1C);
    pub const GUNNER_DIE_ATTR: (u16, u16) = (0x4000, 0x1C);
    /// Hit boxes (ship; gunner hanging, bomb and on the ground) and attack
    /// boxes (falling ship, bomb and on the ground).
    pub const HIT_SHIP: u32 = 0x2D_46C6;
    pub const HIT_GUNNER: u32 = 0x2D_471A;
    pub const HIT_BOMB: u32 = 0x2D_47C2;
    pub const HIT_ROLL: u32 = 0x2D_476E;
    pub const ATK_SHIP: u32 = 0x2D_4816;
    pub const ATK_BOMB: u32 = 0x2D_4962;
    pub const ATK_ROLL: u32 = 0x2D_490E;
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    /// Contact table of the gunner (`Gunship_Hitbox_06eb84`).
    pub const CONTACT_TABLE: u32 = 0x06_EB84;
    /// Scripts of the ship (A–F are asked for by the route).
    pub const S_SHIP: [u32; 6] = [0x2D_4C42, 0x2D_4C52, 0x2D_4C7E, 0x2D_4C9C, 0x2D_4CC8, 0x2D_4CE6];
    pub const S_SHIP_HIT: u32 = 0x2D_4D20;
    pub const S_SHIP_FALL: u32 = 0x2D_4C9C;
    pub const S_HANG: u32 = 0x2D_4E64;
    pub const S_RELEASE: u32 = 0x2D_4E70;
    pub const S_DROP: u32 = 0x2D_4E9A;
    pub const S_BOMB: u32 = 0x2D_4EA0;
    pub const S_RUN: u32 = 0x2D_4EE4;
    pub const S_PIECES: [u32; 3] = [0x2D_4FC4, 0x2D_501A, 0x2D_5070];
    pub const S_SHELL: u32 = 0x2D_D8B6;
    pub const DIE_FX: u32 = 0x2D_49D0;
    pub const FALL_SOUND: u16 = 0x10B8;
    pub const DIE_SOUND: u16 = 0x1023;
    pub const GUNNER_DIE_SOUND: u16 = 0x1022;
    /// Fall of the ship: speed limit and gravity; water at this height.
    pub const FALL_MAX_SPEED: i16 = 0x600;
    pub const FALL_GRAVITY: u16 = 0xFFE0;
    pub const WATER_Y: u16 = 0x120;
    pub const RING_ATTR: u16 = 0xFFFF;
    pub const GUNNER_GRAVITY: u16 = 0xFF80;
    pub const BOMB_LIFT: u16 = 0x28;
    pub const ROLL_LIFT: u16 = 8;
    pub const PART_DY: u16 = 0xFFE0;
    pub const PART_DY_FIELD: u32 = 0x98;
    /// Where it stops falling: height above the ground and the two fixed Y
    /// (`P_FIXED_Y` = 1 and other), by gunner class; at the first stop and at
    /// the second.
    pub const STOPS_A: [(u16, u16, u16); 2] = [(0x44, 0x190, 0x180), (0x28, 0x168, 0x158)];
    pub const STOPS_B: [(u16, u16, u16); 2] = [(0x2C, 0x178, 0x168), (0x10, 0x150, 0x140)];
    /// When looking at the ground: step, minimum Y and valid tile types.
    pub const SCAN_STEP: u16 = 8;
    pub const SCAN_MIN_Y: i16 = 0x100;
    pub const KIND_MASK: u8 = 0x30;
    pub const KIND_SOLID: u8 = 0x20;
    /// Heights that separate the three sound classes.
    pub const HIGH_Y: i16 = 0x1A0;
    pub const MID_Y: i16 = 0x160;
    pub const SHELL_DX: u16 = 0x10;

    pub const RUN: u32 = 0x06_E5EA;
    pub const ATTACK_INIT: u32 = 0x06_E66C;
    pub const FALL_RUN: u32 = 0x06_E6F6;
    pub const DIE_WATER: u32 = 0x06_E752;
    pub const DIE: u32 = 0x06_E770;
    pub const FREE: u32 = 0x06_E80A;
    pub const FINISH: u32 = 0x06_E818;
    pub const RIDER: u32 = 0x06_E966;
    pub const GUNNER: u32 = 0x06_E9C0;
    pub const GUNNER_RUN: u32 = 0x06_EA46;
    pub const RELEASE: u32 = 0x06_EA96;
    pub const RELEASE_RUN: u32 = 0x06_EAA8;
    pub const DROP: u32 = 0x06_EAD2;
    pub const DROP_RUN: u32 = 0x06_EB00;
    pub const BRAKE: u32 = 0x06_EBD0;
    pub const BRAKE_RUN: u32 = 0x06_EBF6;
    pub const CRUISE: u32 = 0x06_EC2C;
    pub const CRUISE_RUN: u32 = 0x06_EC3A;
    pub const BOMB: u32 = 0x06_EC54;
    pub const BOMB_RUN: u32 = 0x06_EC9E;
    pub const ROLL: u32 = 0x06_ED42;
    pub const ROLL_RUN: u32 = 0x06_ED80;
    pub const GROUND: u32 = 0x06_EDBC;
    pub const GROUND_RUN: u32 = 0x06_EDCA;
    pub const PIECES: [u32; 3] = [0x06_EDFC, 0x06_EE0C, 0x06_EE1C];
    pub const SHELL: u32 = 0x06_EE4E;
    pub const SHELL_RUN: u32 = 0x06_EE6A;
    pub const EXPLODE_LIFTED: u32 = 0x06_EE82;
    pub const EXPLODE: u32 = 0x06_EE8A;
    /// Routines of others it creates: the final boss piece, the explosion and
    /// the ripples in the water.
    pub const PART_B: u32 = 0x07_23DA;
    pub const EXPLOSION: u32 = 0x07_7FD6;
    pub const RING: u32 = 0x07_8890;
    pub const EXPLOSION_KIND: usize = 5;
}

/// Crab, its claws and its legs (`system::crab`).
pub mod crab {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const FLAGS_12: u32 = 0x12;
    pub const SOLID: u8 = 1 << 1;
    pub const FLAGS_13: u32 = 0x13;
    pub const SPENT: u8 = 1 << 1;
    pub const HIT: u8 = 1 << 3;
    pub const FREE_MOVE: u8 = 1 << 6;
    pub const PRIO_TIMER: u32 = 0x1C;
    pub const PRIO: u16 = 0xA;
    /// State (checked by claws and legs): 1 attacks, 2 and 4 still, 3 returns,
    /// `$FF` dead, `$80` falls into the water, `$40` out of view.
    pub const STATE: u32 = 0x20;
    pub const ST_ATTACK: u8 = 1;
    pub const ST_REACHED: u8 = 2;
    pub const ST_RETREAT: u8 = 3;
    pub const ST_HOME: u8 = 4;
    pub const ST_DEAD: u8 = 0xFF;
    pub const ST_FALLING: u8 = 0x80;
    pub const ST_OUT: u8 = 0x40;
    /// Mark: has already splashed (or, on patrol, has collided on the way
    /// back).
    pub const DONE: u32 = 0x21;
    /// Speed of the leg.
    pub const SPEED: u32 = 0x36;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const FACING: u32 = 0x3A;
    pub const ATTACK: u32 = 0x4C;
    /// Entity that hit it.
    pub const HITTER: u32 = 0x50;
    pub const HIT_KIND: u32 = 0x58;
    pub const DRAW_FLAGS: u32 = 0x5A;
    pub const BLINK: u8 = 1 << 7;
    pub const BLINK_CHILD: u8 = 1 << 0;
    pub const PALETTE: u32 = 0x5C;
    pub const HEALTH: u32 = 0x66;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const FLAG_6B_BIT4: u8 = 1 << 4;
    /// Body: 0 = also waits for the scroll; leg and piece: which one it is.
    pub const KIND: u32 = 0x70;
    /// Body: has collided (byte); claw: which one it is; leg: its DX.
    pub const SIDE: u32 = 0x72;
    /// Vertical sway of the body (changed by the script); leg: its DY.
    pub const SWAY: u32 = 0x74;
    /// Body: distance covered (or frames still); leg: starting X.
    pub const DIST: u32 = 0x76;
    /// Body: outward distance; piece: 0 = no longer causes damage.
    pub const RANGE: u32 = 0x78;
    /// Patrol: maximum speed to each side and distance at which it attacks.
    pub const MIN_SPEED: u32 = 0x7A;
    pub const MAX_SPEED: u32 = 0x7C;
    pub const SIGHT: u32 = 0x7E;
    pub const TIMER: u32 = 0x80;
    /// Claw: layer relative to the body (+1 in front, -1 behind).
    pub const LAYER: u32 = 0x82;
    /// 0 = splashes on reaching the water.
    pub const DRY: u32 = 0x84;
    pub const P_TRIGGER: u32 = 0x98;
    pub const P_PATROL_DRY: u32 = 0x99;
    pub const P_FACING: u32 = 0x9A;
    pub const P_RETURNS: u32 = 0x9B;
    pub const P_DRY: u32 = 0x9C;
    pub const SCROLL_X: u32 = 0x10_6F50;

    pub const GFX: u16 = 0x4B;
    pub const LEG_GFX: u16 = 0x4C;
    pub const HEALTHS: u32 = 0x2B_DA80;
    pub const SIGHTS: u32 = 0x2B_DB02;
    pub const BODY_ATTR: (u16, u16) = (0x4001, 0xC);
    pub const DIE_ATTR: (u16, u16) = (0xC000, 0x14);
    pub const FALL_ATTR: (u16, u16) = (0xC000, 0x1C);
    pub const SHARD_ATTR: (u16, u16) = (0xD000, 0x14);
    pub const LEG_LAYER: u16 = 8;
    pub const MARGINS: u32 = 0x2E_0B5C;
    pub const FALL_MARGINS: u32 = 0x2E_0340;
    pub const DIE_FX: u32 = 0x2E_0348;
    pub const S_STAND: u32 = 0x2E_04D6;
    pub const S_BACKWARD: u32 = 0x2E_050A;
    pub const S_FORWARD: u32 = 0x2E_057E;
    pub const S_DEATH: u32 = 0x2E_064A;
    pub const S_FALL: u32 = 0x2E_075A;
    pub const S_CLAW: [u32; 2] = [0x2E_0770, 0x2E_081E];
    pub const CLAW_CLOSE_SCRIPTS: u32 = 0x2E_044E;
    pub const CLAW_OPEN_SCRIPTS: u32 = 0x2E_0456;
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    pub const CLAW_LAYERS: [u16; 2] = [1, 0xFFFF];
    pub const S_LEG: u32 = 0x2E_08AC;
    pub const S_LEG_STEP: u32 = 0x2E_08CC;
    pub const S_SHARD: u32 = 0x2E_094A;
    pub const S_SHARD_SPENT: u32 = 0x2E_0AB0;
    /// DY of each leg.
    pub const LEG_DY: [u16; 3] = [0x26, 0x2F, 0x38];
    /// Step of the leg by state: angles, accelerations (by leg) and offsets (by
    /// leg, X and Y).
    pub const STEP_ANGLES: u32 = 0x2E_03E6;
    pub const STEP_ACCELS: u32 = 0x2E_03F8;
    pub const STEP_MOVES: u32 = 0x2E_045E;
    pub const STEP_MAX: i16 = 0x1C;
    /// Palettes of the pieces (the last 4 for the legs) and that of the piece
    /// when hit.
    pub const SHARD_PALETTES: u32 = 0x2E_035A;
    pub const SPENT_PALETTE: u32 = 0x2E_0376;
    /// Attack lists by piece class.
    pub const SHARD_ATTACKS: u32 = 0x2E_141A;
    pub const END: u32 = 0xFFFF_FFFF;
    pub const WALK_SOUND: u16 = 0x109E;
    pub const DIE_SOUND: u16 = 0x1033;
    pub const LEG_SOUND: u16 = 0x1061;
    pub const ACCEL: u16 = 0x20;
    pub const MAX_VEL: i16 = 0x400;
    pub const CHARGE_DIST: i16 = 0x6000;
    pub const REACHED_FRAMES: u16 = 0x28;
    pub const PATROL_FRAMES: i16 = 0x3C;
    pub const MIDDLE_X: i16 = 0xA0;
    pub const WATER_Y: i16 = 0x120;
    pub const RING_ATTR: u16 = 0xFFFF;
    pub const FALL_GRAVITY: u16 = 0xFFF0;
    pub const LEG_GRAVITY: u16 = 0xFFE0;
    /// Loose pieces (large, small): base Y speed, gravity and random mask of
    /// the Y speed.
    pub const SHARDS: [(u16, u16, u16); 2] = [(0x190, 0xFFF0, 0x3FF), (0x118, 0xFFF8, 0x1FF)];
    pub const SHARD_VEL_X_MASK: u16 = 0x3FF;

    pub const SPAWN_CLAWS: u32 = 0x07_CF5C;
    pub const IDLE_RUN: u32 = 0x07_CFB4;
    pub const CHARGE: u32 = 0x07_D056;
    pub const CHARGE_RUN: u32 = 0x07_D096;
    pub const PAUSE: u32 = 0x07_D178;
    pub const PAUSE_RUN: u32 = 0x07_D19E;
    pub const RETREAT: u32 = 0x07_D22E;
    pub const RETREAT_RUN: u32 = 0x07_D26A;
    pub const DEATH: u32 = 0x07_D332;
    pub const DEATH_RUN: u32 = 0x07_D36C;
    pub const EXPLODE: u32 = 0x07_D3B0;
    pub const KNOCK: u32 = 0x07_D3E2;
    pub const KNOCK_RUN: u32 = 0x07_D436;
    pub const CLAWS: [u32; 2] = [0x07_D4AA, 0x07_D520];
    pub const CLAW_FOLLOW: u32 = 0x07_D564;
    pub const CLAW_OPEN: u32 = 0x07_D5C0;
    pub const CLAW_OPEN_RUN: u32 = 0x07_D5E6;
    pub const CLAW_CLOSE: u32 = 0x07_D638;
    pub const CLAW_CLOSE_RUN: u32 = 0x07_D65E;
    pub const LEGS: [u32; 3] = [0x07_D6A6, 0x07_D6B6, 0x07_D6C6];
    pub const LEG_RUN: u32 = 0x07_D71A;
    pub const LEG_STEP: u32 = 0x07_D76E;
    pub const LEG_STEP_RUN: u32 = 0x07_D78A;
    pub const DETACH: u32 = 0x07_D898;
    pub const SHARD_RUN: u32 = 0x07_D928;
    pub const OUT: u32 = 0x07_DBA2;
    pub const FREE: u32 = 0x07_DBA8;
    pub const PATROL: u32 = 0x07_DCB6;
    pub const PATROL_RUN: u32 = 0x07_DD36;
    pub const PATROL_PAUSE: u32 = 0x07_DDE0;
    pub const PATROL_PAUSE_RUN: u32 = 0x07_DE06;
    pub const PATROL_BACK: u32 = 0x07_DE8E;
    pub const PATROL_BACK_RUN: u32 = 0x07_DECA;
    pub const EXPLOSION: u32 = 0x07_7FD6;
    pub const EXPLOSION_KIND: usize = 5;
    /// Ripples in the water: those of the body and of the legs.
    pub const RING_BODY: u32 = 0x07_8864;
    pub const RING_LEG: u32 = 0x07_8890;
}

pub mod explosion {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const ATTR: u32 = 0x38;
    pub const FLIP: u32 = 0x3A;
    pub const SCALE: [u32; 2] = [0x32, 0x33];
    pub const HITBOX: u32 = 0x48;
    pub const MARGINS: u32 = 0x70;
    pub const LAYER_POS: [u32; 2] = [0x10_6F6C, 0x10_6F6E];
    /// Variants: script, margins, graphic, random flip and whether it removes
    /// the hit box (those that do not use the loop of the large one).
    pub const KINDS: [(u32, u32, u16, bool, bool); 15] = [
        (0x2D_F066, 0x2D_F22E, 0xD, false, false), // Explosion_Big_077e74
        (0x2D_F180, 0x2D_F1FC, 0x16C, false, true), // Explosion_Water_077eda
        (0x2D_D4BA, 0x2D_F1FC, 0x4, true, true), // Explosion_Std_077efe
        (0x2D_D4BA, 0x2D_F1FC, 0x12D, true, true), // Explosion_StdSndB_077f22
        (0x2D_D4D6, 0x2D_F1FC, 0x145, true, true), // Explosion_StdB_077f46
        (0x2D_D594, 0x2D_F206, 0x4, true, true), // Explosion_Fire_077f6a
        (0x2D_D594, 0x2D_F206, 0x82, true, true), // Explosion_FireSndB_077f8e
        (0x2D_D37E, 0x2D_F210, 0x82, true, true), // Explosion_Flash_077fb2
        (0x2D_D37E, 0x2D_F210, 0x4, true, true), // Explosion_FlashSndB_077fd6
        (0x2D_D39A, 0x2D_F210, 0x4, true, true), // Explosion_FlashSndB_077fd6+$24
        (0x2D_D6A6, 0x2D_F210, 0x4, true, true), // Explosion_Spark_07801e
        (0x2D_D6D2, 0x2D_F1FC, 0x4, true, true), // Explosion_SmokePuff_078042
        (0x2D_D594, 0x2D_F206, 0x6C, true, true), // Explosion_FireLoud_078066
        (0x2D_D37E, 0x2D_F210, 0x6C, true, true), // Explosion_FlashLoud_07808a
        (0x2D_D594, 0x2D_F206, 0x4, true, true), // Explosion_FireFront_0780ae
    ];
    /// The front one: layer.
    pub const FRONT: usize = 14;
    pub const FRONT_KEEP: u16 = 0x0FFF;
    pub const FRONT_ATTR: u16 = 0xC000;
    pub const RUN: u32 = 0x07_810A;
    pub const RUN_BIG: u32 = 0x07_7EB4;
    /// Damaging explosions (`Explosion_StdAttack_078130`,
    /// `Explosion_FireAttack_07815a` and that of `$078184`): script, margins
    /// and attack list; common graphic and loop.
    pub const ATTACK_KINDS: [(u32, u32, u32); 3] = [
        (0x2D_D4BA, 0x2D_F1FC, 0x2D_F256),
        (0x2D_D594, 0x2D_F206, 0x2D_F2FA),
        (0x2D_D37E, 0x2D_F210, 0x2D_F39E),
    ];
    pub const ATTACKS: u32 = 0x4C;
    pub const ATTACK_GFX: u16 = 0x4;
    pub const ATTACK_RUN: u32 = 0x07_81E6;
    /// Small explosion (`Explosion_Small_077e10`): graphic, script, margins and
    /// loop.
    pub const SMALL: u32 = 0x07_7E10;
    pub const SMALL_GFX: u16 = 0x4;
    pub const SMALL_SCRIPT: u32 = 0x2D_D2D4;
    pub const SMALL_MARGINS: u32 = 0x2D_F1F2;
    pub const SMALL_RUN: u32 = 0x07_7E4C;
    /// Destination point of the launcher (`+$54`/`+$56`).
    pub const GOAL: [u32; 2] = [0x54, 0x56];
    /// Pieces in an arc (`Explosion_VarTbl_078218` … `Debris_ArcB_07875e`, one
    /// every `ARC_STRIDE` bytes): script, margins and graphic.
    pub const ARC_FIRST: u32 = 0x07_8218;
    pub const ARC_STRIDE: u32 = 0x1E;
    pub const ARCS: [(u32, u32, u16); 46] = [
        (0x2D_DAD0, 0x2D_F21A, 0xA), // $078218
        (0x2D_DB62, 0x2D_F21A, 0xA), // $078236
        (0x2D_DBF4, 0x2D_F21A, 0xA), // $078254
        (0x2D_DC86, 0x2D_F21A, 0xA), // $078272
        (0x2D_DD18, 0x2D_F224, 0xA), // $078290
        (0x2D_DDAA, 0x2D_F21A, 0xA), // $0782AE
        (0x2D_DE3C, 0x2D_F21A, 0xA), // $0782CC
        (0x2D_DEB2, 0x2D_F21A, 0xA), // $0782EA
        (0x2D_DF28, 0x2D_F224, 0xA), // $078308
        (0x2D_DF9E, 0x2D_F224, 0xA), // $078326
        (0x2D_E014, 0x2D_F21A, 0xA), // $078344
        (0x2D_E08A, 0x2D_F224, 0xA), // $078362
        (0x2D_E100, 0x2D_F224, 0xA), // $078380
        (0x2D_E176, 0x2D_F21A, 0xA), // $07839E
        (0x2D_E1EC, 0x2D_F21A, 0xA), // $0783BC
        (0x2D_DE3C, 0x2D_F21A, 0x9E), // $0783DA
        (0x2D_DEB2, 0x2D_F21A, 0x9E), // $0783F8
        (0x2D_DF28, 0x2D_F224, 0x9E), // $078416
        (0x2D_DF9E, 0x2D_F224, 0x9E), // $078434
        (0x2D_E014, 0x2D_F21A, 0x9E), // $078452
        (0x2D_E08A, 0x2D_F224, 0x9E), // $078470
        (0x2D_E100, 0x2D_F224, 0x9E), // $07848E
        (0x2D_E176, 0x2D_F21A, 0x9E), // $0784AC
        (0x2D_E1EC, 0x2D_F21A, 0x9E), // $0784CA
        (0x2D_E08A, 0x2D_F224, 0xAD), // $0784E8
        (0x2D_E100, 0x2D_F224, 0xAD), // $078506
        (0x2D_E176, 0x2D_F21A, 0xAD), // $078524
        (0x2D_E1EC, 0x2D_F21A, 0xAD), // $078542
        (0x2D_E262, 0x2D_F21A, 0xA), // $078560
        (0x2D_E262, 0x2D_F21A, 0x72), // $07857E
        (0x2D_E2D8, 0x2D_F21A, 0xA), // $07859C
        (0x2D_E2D8, 0x2D_F21A, 0x72), // $0785BA
        (0x2D_E2D8, 0x2D_F21A, 0x88), // $0785D8
        (0x2D_E34E, 0x2D_F224, 0xA), // $0785F6
        (0x2D_E34E, 0x2D_F224, 0x72), // $078614
        (0x2D_E34E, 0x2D_F224, 0x77), // $078632
        (0x2D_E3C4, 0x2D_F21A, 0xA), // $078650
        (0x2D_E3C4, 0x2D_F21A, 0x72), // $07866E
        (0x2D_E43A, 0x2D_F21A, 0xA), // $07868C
        (0x2D_E43A, 0x2D_F21A, 0x72), // $0786AA
        (0x2D_E43A, 0x2D_F21A, 0x77), // $0786C8
        (0x2D_E43A, 0x2D_F21A, 0x88), // $0786E6
        (0x2D_E43A, 0x2D_F21A, 0x28), // $078704
        (0x2D_E4B0, 0x2D_F21A, 0xB), // $078722
        (0x2D_E5F4, 0x2D_F21A, 0xB), // $078740
        (0x2D_E66A, 0x2D_F224, 0xB), // $07875E
    ];
    pub const ARC_RUN: u32 = 0x07_87F8;
    /// Impulse: initial Y, gravity, randomness of X (with random sign) and of
    /// Y, fall limit.
    pub const ARC_VEL_Y: u16 = 0x7F8;
    pub const ARC_GRAVITY: u16 = 0xFFBC;
    pub const ARC_RAND_X: u16 = 0x3FF;
    pub const ARC_RAND_Y: u16 = 0x7FF;
    pub const ARC_MIN_VEL_Y: i16 = -0x500;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    /// Index of `Explosion_Fire_077f6a` in `KINDS`.
    pub const FIRE: usize = 5;
    /// Flashes released by an object at a point relative to it (`+$70`/ `+$72`,
    /// with its flip): scripts (normal, fire, flash), graphic, attributes and
    /// loop. Original: `Chute_*` (`$09BDC6`…`$09BE9C`).
    pub const FLASH_OFFSET: [u32; 2] = [0x70, 0x72];
    pub const FLASH_SCRIPTS: [u32; 3] = [0x2D_D4BA, 0x2D_D594, 0x2D_D37E];
    pub const FLASH_ROUTINES: [u32; 3] = [0x09_BE1E, 0x09_BE2E, 0x09_BE3E];
    pub const FLASH_GFX: u16 = 0x163;
    pub const FLASH_ATTR: u16 = 0x2000;
    pub const FLASH_ATTR_MASK: u16 = 0xFFE3;
    pub const FLASH_ATTR_BITS: u16 = 0x10;
    pub const FLASH_LOOP: u32 = 0x09_BE70;
}

/// Slug hit (`Slug_HitReact_02d63e` … `Slug_HitLandB_02d980`).
pub mod slug_hit {
    /// Scripts by slope: shake (two variants), flight and landing.
    pub const REACT_SCRIPTS: [u32; 2] = [0x27_954C, 0x27_9560];
    pub const LAUNCH_SCRIPTS: [u32; 2] = [0x27_9574, 0x27_9588];
    pub const LAND_SCRIPTS: [u32; 2] = [0x27_959C, 0x27_95B0];
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    pub const BYTE_20: u32 = 0x20;
    pub const BYTE_20_HIT: u8 = 0x96;
    pub const FLAGS_8C: u32 = 0x8C;
    pub const BIT_8C_5: u8 = 1 << 5;
    pub const FLAGS_8D: u32 = 0x8D;
    pub const IN_AIR: u8 = 1 << 1;
    pub const FLAGS_13: u32 = 0x13;
    pub const BIT_13_3: u8 = 1 << 3;
    pub const TIMER_45: u32 = 0x45;
    pub const TIMER_59: u32 = 0x59;
    pub const TIMER_FRAMES: u8 = 0x28;
    pub const HANDLER_60: u32 = 0x60;
    pub const REACT_HANDLER_60: u32 = 0x02_95B4;
    pub const HITBOX_CB: u32 = 0x48;
    pub const DRIVE_HITBOX: u32 = 0x02_9A14;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    /// Impulse and gravity of the flight and vertical speed limit.
    pub const LAUNCH_VEL_Y: u16 = 0x3FC;
    pub const LAUNCH_GRAVITY: u16 = 0xFFAB;
    pub const MAX_VEL_Y: u16 = 0x400;
    pub const MARGINS: u32 = 0x27_964E;
    /// Rutinas.
    pub const REACT_LOOP: u32 = 0x02_D6CE;
    pub const LAUNCH_LOOP: [u32; 2] = [0x02_D78C, 0x02_D852];
    pub const LAND: [u32; 2] = [0x02_D8C8, 0x02_D980];
    pub const LAND_LOOP: [u32; 2] = [0x02_D908, 0x02_D9C0];
    pub const IDLE_FLAT: u32 = 0x02_B38C;
    pub const FALL: u32 = 0x02_D02E;
    pub const IDLE_ENTER_B: u32 = 0x02_DD74;
    pub const DEATH_EXPLODE: u32 = 0x02_DA38;
    pub const DEATH_LAUNCH: u32 = 0x02_DB52;
    pub const DEATH_FINISH: u32 = 0x02_DCBC;
}

/// Death of the humans (soldiers, POW…): `asm/pow/human_death_049ff2.s`.
pub mod human_death {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const TIMER: u32 = 0x30;
    pub const ZOOM: [u32; 2] = [0x32, 0x33];
    pub const FIELD_34: u32 = 0x34;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const FLAGS_12: u32 = 0x12;
    pub const BIT_12_1: u8 = 1 << 1;
    pub const BIT_12_6: u8 = 1 << 6;
    pub const FLAGS_13: u32 = 0x13;
    pub const BIT_13_3: u8 = 1 << 3;
    pub const DEAD: u32 = 0x21;
    pub const HITBOX: u32 = 0x48;
    pub const ATTACKER: u32 = 0x50;
    pub const HIT_X: u32 = 0x54;
    pub const HIT_KIND: u32 = 0x58;
    pub const FLAGS_5A: u32 = 0x5A;
    pub const BIT_5A_5: u8 = 1 << 5;
    pub const COUNT: u32 = 0x5C;
    pub const HANDLER_60: u32 = 0x60;
    pub const GROUNDED: u32 = 0x70;
    pub const BEHIND: u32 = 0x71;
    pub const FRAME: u32 = 0x72;
    pub const FRAME_LEFT: u32 = 0x73;
    /// Sound (scream) requested on dying.
    pub const CRY: u32 = 0x74;
    pub const GIB: u32 = 0x76;
    pub const NIL: u32 = 0xFFFF_FFFF;
    /// Blood soft DIP (0 = no blood).
    pub const BLOOD: u32 = 0x10_FD8F;
    /// State tables by type of human, indexed by the type of damage
    /// (`HIT_KINDS`; those out of range, `HIT_KIND_DEFAULT`).
    pub const STATE_TABLES: [u32; 4] = [0x04_9D8A, 0x04_9E12, 0x04_9E9A, 0x04_9F22];
    pub const HIT_KINDS: u8 = 0x22;
    pub const HIT_KIND_DEFAULT: u8 = 0xF;
    pub const BODY_ATTR: u16 = 0xC000;
    /// Graphics (with blood, without blood).
    pub const GFX_BODY: (u16, u16) = (0xE, 0x2F);
    pub const GFX_BLAST: (u16, u16) = (0x154, 0x155);
    pub const GFX_BLOOD: (u16, u16) = (0x17A, 0x1BA);
    pub const GFX_BURST: u16 = 0x19;
    pub const GFX_LAUNCH: u16 = 0x8A;
    pub const GFX_FLAME: u16 = 0x4;
    /// Sprite entry in use (`+$14`) and graphics base with which `$00236E`
    /// leaves `d4` (graphic · 64 + `GFX_BASE`).
    pub const ENTRY: u32 = 0x14;
    pub const GFX_BASE: u32 = 0x01_4E00;
    /// Read position of the ring of free entries.
    pub const FREE_READ: u32 = 0x10_82C4;
    /// Ring of positions of the fallen.
    pub const RING: u32 = 0x10_E33A;
    pub const RING_SIZE: u16 = 0x20;
    pub const RING_MAX: u16 = 4;
    /// Despawn: X + `CULL_X.0` ≥ `CULL_X.1` or Y < `CULL_Y`.
    pub const CULL_X: (u16, u16) = (0x20, 0x180);
    pub const CULL_Y: u16 = 0xE0;
    pub const FADE_FRAMES: u8 = 0xA;
    pub const FALL_ACC: u16 = 0xFF40;
    pub const TASK_FINISHING: u32 = 0x00_052A;
    /// Somersault backwards / forwards: sequences of 5 scripts.
    pub const TUMBLE_BACK: u32 = 0x04_A408;
    pub const TUMBLE_FWD: u32 = 0x04_A4B0;
    pub const TUMBLE_VEL: u16 = 0x80;
    /// Guiones.
    pub const S_TUMBLE_LAND: u32 = 0x04_B6B8;
    pub const S_COLLAPSE: [u32; 2] = [0x04_B57C, 0x04_B61A];
    pub const S_FALL_BACK: u32 = 0x04_B1F6;
    pub const S_FALL_FWD: u32 = 0x04_B28C;
    pub const S_SLUMP: u32 = 0x04_B34A;
    pub const S_CRUMPLE: [u32; 2] = [0x04_AD90, 0x04_AE22];
    pub const S_BLAST: u32 = 0x04_B13C;
    pub const S_SHOT: u32 = 0x04_B136;
    pub const S_FLIP_B: u32 = 0x04_B78C;
    pub const S_FLIP: u32 = 0x04_B74C;
    pub const S_KNOCKDOWN: u32 = 0x04_B7B8;
    pub const S_SIT: u32 = 0x04_ACFE;
    pub const S_BURST: u32 = 0x04_AF08;
    pub const S_BURST_HITBOX: u32 = 0x04_AEB4;
    pub const S_BURST_LAND: u32 = 0x04_AF9E;
    pub const S_BURST_GROUND: u32 = 0x04_B078;
    pub const S_LAUNCHED: u32 = 0x04_B0C6;
    pub const S_LAUNCH: u32 = 0x04_B7EC;
    pub const S_ON_FIRE: u32 = 0x04_B82A;
    pub const S_BURNING: u32 = 0x04_B898;
    pub const S_BURN_RUN: u32 = 0x2B_604A;
    pub const S_FLAME: u32 = 0x04_B926;
    pub const S_BLOOD: [u32; 2] = [0x04_BAD2, 0x04_B9F0];
    pub const GIBS: u32 = 0x04_AF5A;
    pub const FALL_VEL_X: u16 = 0x400;
    pub const FALL_VEL_Y: u16 = 0x100;
    pub const FLIP_VEL_X: u16 = 0xFF38;
    pub const BURST_VEL_Y: u16 = 0xCC6;
    pub const BURST_ACC_Y: u16 = 0xFF93;
    pub const BURST_RAND: u16 = 0x3FF;
    pub const LAUNCH_VEL: (u16, u16, u16) = (0xFFFC, 0x870, 0xFFB8);
    pub const LAUNCH_ZOOM: u16 = 0x2800;
    pub const BACK_VEL: (u16, u16) = (0xF800, 0x100);
    pub const UP_VEL_Y: u16 = 0x800;
    pub const FIRE_ATTR: u16 = 0x8000;
    pub const LAYER_KEEP: u16 = 0xFFE3;
    pub const BLOOD_LAYER: u16 = 0x10;
    pub const FIRE_FRAMES: u16 = 0x1E;
    pub const BURN_MUSIC: u16 = 0x1042;
    pub const BURN_VEL: u16 = 0x200;
    pub const BURN_FRAMES: u16 = 0x28;
    pub const BURN_TURNS: (u8, u8) = (0xA, 0xFF);
    pub const BURN_ACC_Y: u16 = 0xFFC0;
    pub const FLAME_DY: u16 = 0x1E;
    pub const BLOOD_DX: u16 = 8;
    /// Rutinas.
    pub const TUMBLE_BACK_STATE: u32 = 0x04_A438;
    pub const TUMBLE_BACK_LOOP: u32 = 0x04_A476;
    pub const TUMBLE_BACK_LAND: u32 = 0x04_A4A2;
    pub const TUMBLE_FWD_STATE: u32 = 0x04_A4E0;
    pub const TUMBLE_FWD_LOOP: u32 = 0x04_A51E;
    pub const COLLAPSE: u32 = 0x04_A54A;
    pub const ANIM_LOOP: u32 = 0x04_A388;
    pub const FADE: u32 = 0x04_A39E;
    pub const FADE_LOOP: u32 = 0x04_A3AA;
    pub const BLINK: u32 = 0x04_A3C4;
    pub const BLINK_LOOP: u32 = 0x04_A3D0;
    pub const FLIP_LOOP: u32 = 0x04_A652;
    pub const KNOCKDOWN: u32 = 0x04_A672;
    pub const SIT_LOOP: u32 = 0x04_A69C;
    pub const BURST_RISE: u32 = 0x04_A754;
    pub const BURST_FALL: u32 = 0x04_A76A;
    pub const BURST_LAND: u32 = 0x04_A798;
    pub const BURST_GROUND_LOOP: u32 = 0x04_A7D8;
    pub const LAUNCHED: u32 = 0x04_A7F4;
    /// Corpses launched by other tasks (`HumanDeath_SpawnCorpseA/B`) and field
    /// `+$54` where they (wrongly) leave their position.
    pub const CORPSE_A: u32 = 0x04_A18C;
    pub const CORPSE_B: u32 = 0x04_A1B2;
    pub const CORPSE_POS: u32 = 0x54;
    pub const LAUNCH_LOOP: u32 = 0x04_A85E;
    pub const BACK_LOOP: u32 = 0x04_A8DE;
    pub const UP_LOOP: u32 = 0x04_A920;
    pub const FIRE_LOOP: u32 = 0x04_A982;
    pub const BURNING: u32 = 0x04_A9B0;
    pub const BURN_LOOP: u32 = 0x04_AA1E;
    pub const BURNED_DOWN: u32 = 0x04_AA62;
    pub const FLAME: u32 = 0x04_AA76;
    pub const FLAME_LOOP: u32 = 0x04_AA90;
    pub const BLOOD_SPLASH: [u32; 2] = [0x04_AB10, 0x04_AB52];
    pub const BLOOD_LOOP: u32 = 0x04_AB90;
    /// Take-off called from a script (`$04B052`, code inside the sprite
    /// tables): goes down 2 pixels and leaves backwards and up.
    pub const HOP_DY: u16 = 2;
    pub const HOP_VX: u16 = 0xFFF8;
    pub const HOP_VY: u16 = 0x180;
    pub const HOP_AY: u16 = 0xFFE8;
}

/// Suicide attack of the Slug: launches itself forward and explodes
/// (`Slug_DestroyedSlideInit_02bbf2`, `Slug_Destroyed_02fc70`,
/// `Slug_SelfDestructAttack_02fe6a` …).
pub mod slug_attack {
    pub const START_MUSIC: u16 = 0x10E9;
    pub const SLIDE_SOUND: u16 = 0x10B2;
    pub const ROLL_SOUND: u16 = 0x10AF;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const SPEED: u32 = 0x36;
    pub const SLIDE_VEL_X: u16 = 0x600;
    /// Frames left before exploding; below `SLIDE_RESET` it goes back to the
    /// exit speed; near the edge it drops to `NEAR_EDGE`.
    pub const FUSE: u32 = 0x92;
    pub const FUSE_FRAMES: u8 = 0x30;
    pub const SLIDE_RESET: u8 = 0x29;
    pub const NEAR_EDGE: i8 = 0x0A;
    pub const NEAR_EDGE_X: i16 = 0xC0;
    pub const MAX_X: i16 = 0x117;
    /// Scripts by slope and `+$20` = `SLIDE_BYTE_20` + index.
    pub const SLIDE_SCRIPTS: u32 = 0x27_936C;
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    pub const BYTE_20: u32 = 0x20;
    pub const SLIDE_BYTE_20: u8 = 0x19;
    pub const HANDLER_60: u32 = 0x60;
    pub const SLIDE_HANDLER_60: u32 = 0x02_964C;
    pub const HITBOX_CB: u32 = 0x48;
    pub const ATTACKS: u32 = 0x4C;
    pub const ATTACKS_RAM: u32 = 0x02_9834;
    pub const ATTACKS_BOOM: u32 = 0x02_9790;
    pub const ATTACKS_BLAST: u32 = 0x02_98D8;
    pub const NIL: u32 = 0xFFFF_FFFF;
    pub const FRAME_COUNTER: u32 = 0x10_6F28;
    pub const CONTROL_LAYOUT: u32 = 0x10_6F2A;
    pub const LAYOUT_BOOST: u8 = 3;
    pub const DAMAGE_SCRIPT_C: u32 = 0x02_FA3C;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const BLAST_POS: (u16, u16) = (0xA0, 0x180);
    pub const SLOPE: u32 = 0x80;
    pub const ANGLE_CENTER: i16 = 0x20;
    pub const ANGLE_MAX: u16 = 0x40;
    pub const ANGLE_SCRIPTS: u32 = 0x2B_0C30;
    pub const FLAGS_8C: u32 = 0x8C;
    pub const BIT_8C_5: u8 = 1 << 5;
    pub const FLAGS_8D: u32 = 0x8D;
    pub const BIT_8D_2: u8 = 1 << 2;
    pub const BIT_8D_4: u8 = 1 << 4;
    pub const STEPS: u32 = 0x3B;
    pub const FLAGS_5A: u32 = 0x5A;
    pub const BIT_5A_5: u8 = 1 << 5;
    pub const BASE_Y: u32 = 0x82;
    pub const BASE_Y_DROP: u16 = 0x10;
    pub const EXPLODED: u32 = 0x10_A2D1;
    /// Rutinas.
    pub const SLIDE_START: u32 = 0x02_BC56;
    pub const SLIDE_LOOP: u32 = 0x02_BC78;
    pub const SLIDE: u32 = 0x02_BBA4;
    pub const ROLL: u32 = 0x02_FC8E;
    pub const ROLL_LOOP: u32 = 0x02_FD1A;
    pub const SELF_DESTRUCT: u32 = 0x02_FE6A;
    pub const SELF_DESTRUCT_LOOP: u32 = 0x02_FE76;
    pub const BLAST: u32 = 0x02_FF4A;
    pub const BLAST_END: u32 = 0x02_FF86;
    pub const DEATH_FADE: u32 = 0x02_DC5C;
}

/// Destruction of the Slug (`Slug_DeathExplode_02da38` …
/// `Slug_DeathStart_02dcc0`).
pub mod slug_death {
    pub const TIMER_59: u32 = 0x59;
    pub const TIMER_45: u32 = 0x45;
    pub const KILL_TIMER_45: u8 = 0xFE;
    pub const HP: u32 = 0x66;
    pub const FLAGS_13: u32 = 0x13;
    pub const DESTROYED: u8 = 1 << 0;
    pub const FLAGS_8C: u32 = 0x8C;
    pub const BIT_8C_5: u8 = 1 << 5;
    pub const FLAGS_8D: u32 = 0x8D;
    pub const BIT_8D_4: u8 = 1 << 4;
    pub const FLAGS_5B: u32 = 0x5B;
    pub const BIT_5B_7: u8 = 1 << 7;
    /// Sprites of the explosion.
    pub const KILL_GFX: [u16; 4] = [0x19C, 0x19D, 0x19E, 0x19A];
    pub const EXPLODE_SOUND: u16 = 0x1034;
    pub const SMOKE: u32 = 0x02_F672;
    /// Smokes (sprite, script, attributes) and their loop.
    pub const SMOKES: [(u16, u32, u16); 2] = [(0x4, 0x2D_D6A6, 0x2000), (0x163, 0x02_F6C0, 0xD000)];
    pub const SMOKE_RUN: u32 = 0x02_F692;
    pub const ATTR: u32 = 0x38;
    /// Attack boxes of the explosion.
    pub const ATTACKS: u32 = 0x4C;
    pub const BLAST_ATTACKS: u32 = 0x02_973C;
    pub const X: u32 = 0x22;
    pub const BASE_Y: u32 = 0x82;
    pub const BASE_Y_MASK: u16 = 0x3FF;
    pub const WORK_POS: [u32; 2] = [0x10_6F38, 0x10_6F3A];
    /// Hit box (its left/right in `+$0A`) and X of the impact.
    pub const HITBOX_CB: u32 = 0x48;
    pub const BOX_LEFT: u32 = 0x0A;
    pub const HIT_X: u32 = 0x54;
    pub const POSE_SCRIPTS: [u32; 2] = [0x27_954C, 0x27_9560];
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    pub const BYTE_20: u32 = 0x20;
    pub const BYTE_20_HIT: u8 = 0x96;
    pub const MARGINS: u32 = 0x27_964E;
    pub const DAMAGE_SCRIPT_B: u32 = 0x02_F8AE;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_Y: u32 = 0x2E;
    pub const LAUNCH_VEL_Y: u16 = 0x3FC;
    pub const LAUNCH_GRAVITY: u16 = 0xFFAB;
    pub const MAX_VEL_Y: u16 = 0x400;
    pub const FADE_TIMER: u32 = 0x91;
    pub const LAUNCH_FRAMES: u8 = 0x3C;
    pub const FADE_FRAMES: u8 = 0x28;
    pub const HANDLER_60: u32 = 0x60;
    /// Rutinas.
    pub const EXPLODE: u32 = 0x02_DA38;
    pub const EXPLODE_LOOP: u32 = 0x02_DAE4;
    pub const LAUNCH_LOOP: u32 = 0x02_DC0C;
    pub const FADE: u32 = 0x02_DC5C;
    pub const FADE_LOOP: u32 = 0x02_DC7E;
    pub const SET_IDLE: u32 = 0x02_DCAA;
    pub const IDLE: u32 = 0x00_0400;
    /// Music of the loss and the driver's bubble.
    pub const LOST_MUSIC: u16 = 0x10E9;
    pub const BUBBLE: u32 = 0x03_207C;
}

/// Piece launcher (`Spawner_Handler_077c98`) and splinters of the Slug's
/// explosion (`Template_08121C` …).
pub mod spawner {
    /// Generic child of `EntityGroup_SpawnLinkedFromTemplateList_065C94` and
    /// size of each row of its list (state, X, Y, orientation, attribute).
    pub const LINKED_CHILD: u32 = 0x06_4D8A;
    pub const LINKED_ROW: u32 = 0xC;
    pub const LIST_END: u32 = 0xFFFF_FFFF;
    pub const FACING: u32 = 0x3A;
    pub const ATTR: u32 = 0x38;
    pub const INIT: u32 = 0x07_7C98;
    pub const RUN: u32 = 0x07_7CAE;
    /// Fields: description, timer (`BURST` = all at once) and count.
    pub const DESC: u32 = 0x70;
    pub const TIMER: u32 = 0x74;
    pub const COUNT: u32 = 0x76;
    pub const BURST: u8 = 0xFF;
    /// Description: follow the owner, period, count, X offset, X randomness, Y
    /// offset, Y randomness, pick at random from a table of `TABLE_LEN` and
    /// routine (or table).
    pub const D_FOLLOW: u32 = 0;
    pub const D_PERIOD: u32 = 1;
    pub const D_COUNT: u32 = 2;
    pub const D_DX: u32 = 4;
    pub const D_RAND_X: u32 = 6;
    pub const D_DY: u32 = 8;
    pub const D_RAND_Y: u32 = 0xA;
    pub const D_RANDOM: u32 = 0xD;
    pub const D_HANDLER: u32 = 0xE;
    pub const TABLE_LEN: u16 = 0x10;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const SUB: [u32; 2] = [0x26, 0x27];
    pub const FLIP: u32 = 0x3A;
    pub const SCALE: [u32; 2] = [0x32, 0x33];
    pub const FLAGS_12: u32 = 0x12;
    pub const FLAGS_12_KEEP: u8 = 0x40;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    /// Pieces of the Slug.
    pub const SLUG_DEBRIS: u32 = 0x2E_3C54;
    /// Splinters: entries by quadrant, speed, frames between steps and
    /// explosions they leave.
    pub const SHARDS: [u32; 4] = [0x08_121C, 0x08_123C, 0x08_1260, 0x08_1284];
    pub const QUADRANT: u16 = 0x40;
    pub const QUADRANT_MASK: u16 = 0x3F;
    pub const SHARD_SPEED: i16 = 0x2000;
    pub const STEP_TIMER: u32 = 0x70;
    pub const STEP_PERIOD: u32 = 0x72;
    pub const BLASTS: u32 = 0x74;
    pub const SHARD_STEP: u16 = 3;
    pub const SHARD_BLASTS: u16 = 4;
    pub const SHARD_RUN: u32 = 0x08_12BE;
    pub const BLAST: u32 = 0x07_7EFE;
    /// Video queue: what was written out and its stretch.
    pub const QUEUE_USED: u32 = 0x10_E1E8;
    pub const QUEUE_SPAN: [u32; 2] = [0x10_E1FA, 0x10_E1F6];
}

/// Jump of the Slug (`Slug_JumpCrouch_02c908` … `Slug_JumpLand_02cc1a`).
pub mod slug_jump {
    /// Horizontal speed of the jump right / left; with `+$94` equal to
    /// `DIR_BLOCK_RIGHT` / `_LEFT` it jumps vertically.
    pub const DIR_MODE: u32 = 0x94;
    pub const DIR_BLOCK_RIGHT: u16 = 3;
    pub const DIR_BLOCK_LEFT: u16 = 4;
    pub const VEL_RIGHT: u16 = 0x2AA;
    pub const VEL_LEFT: u16 = 0xFD56;
    /// Crouching before the jump: scripts, attacks, base of `+$20`, `+$60`.
    pub const CROUCH_SCRIPTS: u32 = 0x27_9308;
    pub const CROUCH_ATTACKS: u32 = 0x02_A038;
    pub const CROUCH_BYTE_20: u8 = 0x2D;
    pub const HANDLER_60: u32 = 0x60;
    pub const CROUCH_HANDLER_60: u32 = 0x02_95B4;
    /// Take-off: speed and gravity, scripts, attacks, base of `+$20`.
    pub const LAUNCH_VEL_Y: u16 = 0x4A4;
    pub const LAUNCH_ACC_Y: u16 = 0xFF9D;
    pub const LAUNCH_SCRIPTS: u32 = 0x27_931C;
    pub const LAUNCH_ATTACKS: u32 = 0x02_A04C;
    pub const LAUNCH_BYTE_20: u8 = 0x32;
    /// Landing: duration (`+$91`), speed it has left, scripts and attacks, base
    /// of `+$20`.
    pub const LAND_TIMER: u32 = 0x91;
    pub const LAND_FRAMES: u8 = 0x11;
    pub const LAND_VEL_X: u16 = 0x80;
    pub const LAND_SCRIPTS: u32 = 0x27_9330;
    pub const LAND_ATTACKS: u32 = 0x02_9FFC;
    pub const LAND_BYTE_20: u8 = 0x37;
    /// In the air: acceleration by the pad's direction and limits.
    pub const STEER_ACC: u32 = 0x02_C900;
    pub const MAX_VEL_X: u16 = 0x2A0;
    pub const MAX_VEL_Y: u16 = 0x400;
    /// Tilt on touching a slope: scripts by tilt sprite.
    pub const TILT_SCRIPTS: u32 = 0x2B_0C30;
    /// Campos.
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const Y: u32 = 0x24;
    pub const BASE_Y: u32 = 0x82;
    pub const BYTE_20: u32 = 0x20;
    pub const HITBOX_CB: u32 = 0x48;
    pub const SLOPE: u32 = 0x80;
    pub const FLAGS_5B: u32 = 0x5B;
    pub const BIT_5B_3: u8 = 1 << 3;
    pub const LANDED: u8 = 1 << 7;
    pub const FLAGS_8C: u32 = 0x8C;
    pub const BIT_8C_5: u8 = 1 << 5;
    pub const FLAGS_8D: u32 = 0x8D;
    pub const IN_AIR: u8 = 1 << 1;
    pub const TILTED: u8 = 1 << 2;
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    pub const TILT_MAX: u16 = 0x40;
    /// Rutinas.
    pub const CROUCH_LOOP: u32 = 0x02_C95C;
    pub const LAUNCH: u32 = 0x02_CA0C;
    pub const AIR: u32 = 0x02_CA8A;
    pub const AIR_FIRE: u32 = 0x02_CC02;
    pub const LAND: u32 = 0x02_CC1A;
    pub const LAND_LOOP: u32 = 0x02_CCB0;
    pub const LAND_SLOPE: u32 = 0x02_CE1C;
    pub const LAND_SLOPE_LOOP: u32 = 0x02_CE7E;
    pub const SLOPE_IDLE: u32 = 0x02_B6F4;
    pub const DESTROYED: u32 = 0x02_FC70;
    /// Wheels on ground with which the tilted landing ends.
    pub const LAND_SLOPE_WHEELS: i8 = 3;
    pub const FIRE_CROUCH: u32 = 0x02_D286;
    pub const FIRE_CROUCH_AIR: u32 = 0x02_D298;
    pub const FIRE_AIR_B: u32 = 0x02_D380;
    pub const FIRE_FLAT: u32 = 0x02_C24A;
    pub const IDLE_ENTER_B: u32 = 0x02_DD74;
    pub const IDLE_SLOPE: u32 = 0x02_B4D2;
    pub const FALL: u32 = 0x02_D02E;
    pub const EJECT: u32 = 0x02_BBF2;
    /// Routine tables: hits (on the ground / in the air), crouching on landing
    /// by slope, jumping by direction.
    pub const HIT_HANDLERS: u32 = 0x02_A060;
    pub const HIT_HANDLERS_AIR: u32 = 0x02_A06C;
    pub const CROUCH_LAND: u32 = 0x02_A08C;
    pub const JUMP_BY_DIR: u32 = 0x02_C9B0;
    pub const MARGINS: u32 = 0x27_964E;
    pub const DEATH_FINISH: u32 = 0x02_DCBC;
    /// Fall (`Slug_FallStart_02cffa`, `Slug_Fall_02d02e`): gravity, how far the
    /// base Y drops, loops, the shot in the air and the control layouts with
    /// which it can jump again on landing.
    pub const FALL_ACC_Y: u16 = 0xFFE0;
    pub const FALL_BASE_STEP: u16 = 4;
    pub const FALL_START_LOOP: u32 = 0x02_D024;
    pub const FALL_LOOP: u32 = 0x02_D0C4;
    pub const FALL_FIRE: u32 = 0x02_D26E;
    pub const FIRE_AIR: u32 = 0x02_D394;
    pub const FIRE_AIR_RESUME: u32 = 0x02_D38A;
    pub const FIRE_AIR_LOOP: u32 = 0x02_D49E;
    /// Muzzle smoke of the shot in the air (on the ground it is
    /// `slug_fire::SMOKE`).
    pub const FIRE_AIR_SMOKE: u32 = 0x03_1AF6;
    pub const CONTROL_LAYOUT: u32 = 0x10_6F2A;
    pub const REJUMP_LAYOUTS: [u8; 2] = [3, 2];
}

/// Message scene and memory card dialogue (`BootScr_Message_Prepare_001416`,
/// `MemCard_LoadDialog_*`). Player's parachute (`system::parachute`).
pub mod parachute {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const LINK: u32 = 0x48;
    pub const NO_LINK: u32 = 0xFFFF_FFFF;
    pub const BLINK: u32 = 0x71;
    pub const GFX: u16 = 0x18D;
    /// The parachute is drawn behind the soldier.
    pub const DEPTH_BEHIND: u16 = 0x20;
    /// Horizontal speed of the soldier and its conversion to a frame.
    pub const VEL_X: u32 = 0x28;
    pub const SPEED_BIAS: u16 = 0x400;
    pub const FRAMES: u16 = 10;
    /// Animations by frame (open and swaying), folded and loose.
    pub const OPEN_FRAMES: u32 = 0x28_F8D4;
    pub const SWAY_FRAMES: u32 = 0x28_FDBC;
    pub const FOLD_SCRIPT: u32 = 0x28_FE2C;
    pub const RELEASE_SCRIPT: u32 = 0x03_8EC8;
    /// Soldier: flags (`+$8C` bit 2 = swinging), state, dead.
    pub const OWNER_FLAGS: u32 = 0x8C;
    pub const OWNER_SWAY: u8 = 1 << 2;
    pub const OWNER_STATE: u32 = 0x70;
    pub const STATE_PARACHUTE: u8 = 4;
    pub const STATE_GONE: u8 = 0x26;
    pub const OWNER_DEAD: u32 = 0x13;
    /// Rutinas.
    pub const OPEN: u32 = 0x03_8D08;
    pub const OPEN_RUN: u32 = 0x03_8D0E;
    pub const SWAY: u32 = 0x03_8D88;
    pub const SWAY_RUN: u32 = 0x03_8DB0;
    pub const FOLD: u32 = 0x03_8E10;
    pub const FOLD_RUN: u32 = 0x03_8E32;
    pub const RELEASE: u32 = 0x03_8E4A;
    pub const RELEASE_RUN: u32 = 0x03_8E6A;
}

/// Script selector of the test mode (`system::msg_select`).
pub mod msg_select {
    pub const SEED_COUNTER: u32 = super::rng::SEED_COUNTER;
    /// Jump of the Slug: crouches (with the horizontal speed that matches the
    /// direction), takes off, flies with some air control and lands (on the
    /// flat brakes for a while; on a slope goes to the tilted landing).
    ///
    /// Original: `Slug_JumpNeutral_02c9c4`, `Slug_JumpRight_02c9d4`,
    /// `Slug_JumpLeft_02c9f0`, `Slug_JumpCrouch_02c908` (and its loop
    /// `$02C95C`), `Slug_JumpLaunch_02ca0c`, `Slug_JumpAir_02ca8a` (and
    /// `$02CA98`), `Slug_JumpAirFire_02cc02`, `Slug_FireAir_02d394` (with its
    /// entries `$02D380`/`$02D38A` and the loop `$02D49E`),
    /// `Slug_JumpLand_02cc1a` (and its loop `$02CCB0`),
    /// `Slug_JumpLandSlope_02ce1c` (and `$02CE7E`)
    /// (`asm/slug/states_02ae3e.s`), `Slug_PhysicsG_02a85a`,
    /// `Slug_TerrainIsSlope_02a4ec`, `Slug_InputDirByLayoutB_02ab3c` and
    /// `$02A374` (`asm/slug/helpers_0295a6.s`).
    pub const INDEX: u32 = super::memcard::MESSAGE_INDEX;
    pub const SAVED_INDEX: u32 = 0x10_E3B7;
    /// On entering the index is limited to `FIRST_LIMIT - 1`; afterwards, to
    /// `COUNT`.
    pub const FIRST_LIMIT: u8 = 6;
    pub const COUNT: u8 = 16;
    /// Table of 16 entries: scene list and pointer to the row number of the
    /// label (negative = no label).
    pub const TABLE: u32 = 0x00_0C0A;
    pub const ENTRY_LEN: u32 = 8;
    pub const TEXT: u32 = 4;
    /// Label rows (pointers to glyph lists ended by `ROW_END`).
    pub const ROWS: u32 = 0x05_EB9E;
    pub const ROW_PALETTE: u32 = 0x05_EB98;
    pub const ROW_ORIGIN: u16 = 0x704D;
    pub const ROW_STEP: u16 = 0x40;
    pub const ROW_END: u16 = 0xFFFF;
    pub const TILE_BANK: u16 = 0x1000;
    pub const TILE_MASK: u16 = 0x1FFF;
    /// Palette animation: entry, first step, frames and mode.
    pub const ROW_PALETTE_ANIM: (u16, u16, u16, u8) = (1, 0x192, 1, 1);
}

pub mod memcard {
    /// Request to the BIOS: command, mode, option, buffer, size and result.
    pub const CARD_COMMAND: u32 = 0x10_FDC4;
    pub const CARD_READ: u8 = 2;
    pub const CARD_MODE: u32 = 0x10_FDCE;
    pub const CARD_MODE_GAME: u16 = 0x201;
    pub const CARD_OPTION: u32 = 0x10_FDD0;
    pub const CARD_BUFFER: u32 = 0x10_FDC8;
    pub const CARD_SIZE: u32 = 0x10_FDCC;
    pub const CARD_ERROR: u32 = 0x10_FDC6;
    /// Stack taken by the original before calling the BIOS: return of the
    /// reading and 15 saved registers (the return of the BIOS is pushed by the
    /// call itself).
    pub const CARD_FRAME: u32 = 4 + SAVED_REGS;
    pub const SAVED_REGS: u32 = 15 * 4;
    /// Returns of the error screen and of the writing.
    pub const AFTER_ERROR: u32 = 0x09_8646;
    pub const SAVED: u32 = 0x09_8544;
    /// Saved data (read buffer, `SAVE_LEN` bytes) and the 8 bytes of high
    /// scores cleared if not loaded.
    pub const SAVE: u32 = 0x10_E3A2;
    pub const SAVE_LEN: u16 = 0x1C;
    pub const SAVE_SCORES: core::ops::Range<u32> = 0x14..0x1C;
    /// Scene: message index, current message, the copy of the start keys and
    /// the dialogue (task and extra routine in `+$98`).
    pub const MESSAGE_INDEX: u32 = 0x10_6ED0;
    pub const BUSY: u32 = 0x10_6ED2;
    pub const START_KEYS_SRC: u32 = 0x10_FDB6;
    pub const START_KEYS: u32 = 0x10_E3A0;
    pub const DIALOG: u32 = 0x09_8288;
    pub const EXTRA: u32 = 0x98;
    pub const DIALOG_EXTRA: u32 = 0x05_164A;
    /// Background scene of the dialogue (descriptor) and its speeds.
    pub const BACKDROP: u32 = 0x29_70F8;
    pub const BACKDROP_IDLE: u32 = 0x04_422E;
    /// Dialogue: background (glyph `BLANK`, 0x26 × 0x1B from `FIX_ORIGIN`),
    /// texts, cursor, time, option and pressed keys.
    pub const FIX_ORIGIN: u16 = 0x7000;
    pub const BLANK: u16 = 0xFF;
    pub const BG_SIZE: (u16, u16) = (0x26, 0x1B);
    pub const TEXTS: [(u16, u32); 4] = [(0x7204, 0x09_8692), (0x724A, 0x09_869E), (0x724E, 0x09_86A6), (0x7116, 0x09_86AC)];
    pub const PROMPT: u16 = 0x7116;
    pub const PROMPT_SIZE: (u16, u16) = (0x1A, 2);
    pub const DONE_TEXT: (u16, u32) = (0x7152, 0x09_86C8);
    pub const CURSOR_GLYPHS: u32 = 0x09_8700;
    pub const CURSORS: [u16; 2] = [0x720A, 0x720E];
    pub const GLYPH_END: u16 = 0xFFFF;
    pub const GLYPH_STEP: u16 = 0x40;
    pub const TIMER: u32 = 0x70;
    pub const TIMEOUT: u16 = 0x12C;
    pub const DONE_DELAY: u16 = 0x1E;
    pub const CHOICE: u32 = 0x72;
    pub const KEYS: u32 = 0x74;
    /// Start keys of each player (and whether they are playing, 1 or 2).
    pub const PLAYER_KEYS: [u32; 2] = [0x10_FD96, 0x10_FD9C];
    pub const KEY_UP: u8 = 1 << 0;
    pub const KEY_DOWN: u8 = 1 << 1;
    pub const KEY_A: u8 = 1 << 4;
    pub const RUN: u32 = 0x09_8308;
    pub const EXIT_DELAY: u32 = 0x09_83F6;
    /// State of the slot (`REG_STATUS_B`): with any of these bits at 1 there is
    /// no card.
    pub const CARD_STATUS: u32 = 0x38_0000;
    pub const CARD_ABSENT: u8 = 0x30;
    /// Slot registers set to 0 before writing (lock, register select, normal
    /// mode and bank).
    pub const CARD_UNLOCK: [u32; 4] = [0x3A_0005, 0x3A_0017, 0x3A_0019, 0x38_0011];
    /// BIOS commands: create the file and write it.
    pub const CARD_WRITE: u8 = 3;
    pub const CARD_CREATE: u8 = 4;
    /// File name (20 bytes) at the start of the data.
    pub const FILE_NAME: u32 = 0x09_81E8;
    pub const FILE_NAME_LEN: u32 = 20;
    /// BIOS byte set to 0 while it shows the card error.
    pub const CARD_ERROR_MODE: u32 = 0x10_FDC2;
    /// Extra stack on calling the card error (the saved byte takes a word).
    pub const CARD_ERROR_FRAME: u32 = 2;
    /// There is card data pending (set to `$FF` on saving).
    pub const SAVE_PENDING: u32 = 0x10_E3B6;
    /// Save dialogue: task, loop, wait, texts and done notice.
    pub const SAVE_DIALOG: u32 = 0x09_840C;
    pub const SAVE_RUN: u32 = 0x09_8482;
    pub const SAVE_DELAY: u32 = 0x09_8562;
    pub const SAVE_TEXTS: [(u16, u32); 4] = [(0x7204, 0x09_86DE), (0x724A, 0x09_869E), (0x724E, 0x09_86A6), (0x7116, 0x09_86AC)];
    pub const SAVE_DONE_TEXT: (u16, u32) = (0x7152, 0x09_86EA);
    pub const SAVE_CHOICE: u16 = 1;
}

/// "MISSION START" / "MISSION COMPLETE" sign (`system::banner`).
pub mod banner {
    /// Letter: (glyph or `None` = mission number, row, falling turn,
    /// destination X and Y).
    pub type Letter = (Option<u8>, u8, u16, u16, u16);
    pub const SCENE: u32 = 0x10_6ECE;
    pub const STAGE: u32 = 0x10_6ECF;
    pub const FINAL_SCENE: u8 = 5;
    pub const SCENE_BUSY: u32 = 0x10_6ED2;
    /// Sounds by phase on opening and on completing "START".
    pub const START_SOUNDS: u32 = 0x28_DF00;
    pub const END_SOUNDS: u32 = 0x28_DF10;
    pub const COMPLETE_SOUND: u16 = 0x20;
    pub const COMPLETE_DONE_SOUND: u16 = 0x1137;
    /// Fields of the root task.
    pub const STATE: u32 = 0x20;
    pub const CLOSING: u8 = 0xFF;
    pub const LANDED: u32 = 0x21;
    pub const KIND: u32 = 0x7B;
    pub const DELAY: u32 = 0x74;
    pub const START_Y: u16 = 0x1FF;
    pub const HOLD_FRAMES: i16 = 0x26;
    pub const CLOSE_FRAMES: u16 = 0x28;
    /// Byte of the parent "START" sets to 0 at the end.
    pub const OWNER_BUSY: u32 = 0x21;
    pub const FADE_KIND: usize = 0;
    pub const FADE_PARAM: u16 = 2;
    /// Fields of each letter.
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const ATTR: u32 = 0x38;
    pub const FLIP: u32 = 0x3A;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const SHRINK_X: u32 = 0x33;
    pub const SHRINK_Y: u32 = 0x32;
    pub const SPEED: u32 = 0x36;
    pub const PALETTE: u32 = 0x14;
    pub const PALETTE_SRC: u32 = 0x18;
    pub const GLYPH: u32 = 0x20;
    pub const ROW: u32 = 0x21;
    pub const TARGET_X: u32 = 0x70;
    pub const TARGET_Y: u32 = 0x72;
    pub const START_DELAY: u32 = 0x76;
    pub const BLINK: u32 = 0x78;
    pub const BLINK_START: u16 = 0x1FF;
    pub const BLINK_STEP: u16 = 0x18;
    pub const BLINK_GROW: u16 = 0x100;
    pub const LANDED_SOUND: u32 = 0x7A;
    pub const NEAR: i16 = 0x30;
    /// The number's row blinks with bit 3 of the sign's counter.
    pub const ROW_BLINK: u16 = 1 << 3;
    pub const GFX: u16 = 0x1BE;
    pub const LANDED_GFX: u16 = 0x1AA;
    /// Scripts of the letters (0–13) and of the numbers (0–5).
    pub const LETTERS: u32 = 0x2D_F684;
    pub const LAST_LETTER: u8 = 13;
    pub const DIGITS: u32 = 0x2D_F71C;
    pub const LAST_DIGIT: u8 = 5;
    /// Exit: point they flee from, acceleration and view margins.
    pub const AWAY_FROM: (u16, u16) = (0xA0, 0x190);
    pub const SPEED_STEP: u16 = 0x1FF;
    pub const MARGINS: u32 = 0x2D_F734;
    /// `atan2` tables: logarithm and exponential.
    pub const LOG: u32 = 0x05_DE18;
    pub const EXP: u32 = 0x05_DF18;
    /// Rutinas.
    pub const START_WAIT: u32 = 0x07_A9C0;
    pub const COMPLETE_WAIT: u32 = 0x07_AA44;
    pub const WAIT: u32 = 0x07_AA78;
    pub const WAIT_RUN: u32 = 0x07_AA7E;
    pub const CLOSE: u32 = 0x07_AA94;
    pub const CLOSE_RUN: u32 = 0x07_AACA;
    pub const LETTER_DROP: u32 = 0x07_AAE0;
    pub const LETTER_DROP_RUN: u32 = 0x07_AAEC;
    pub const DIGIT_DROP: u32 = 0x07_AB5C;
    pub const DIGIT_DROP_RUN: u32 = 0x07_AB68;
    pub const LETTER_TICK: u32 = 0x07_ABD0;
    pub const ATTACH: u32 = 0x07_ABF4;
    pub const ATTACH_RUN: u32 = 0x07_AC14;
    pub const FLY_OFF: u32 = 0x07_AC4A;
    pub const FLY_OFF_RUN: u32 = 0x07_AC56;
    /// Letters of each sign, in order of creation.
    pub const START: [Letter; 14] = [
        (Some(12), 1, 0x18, 0xDA, 0x178),
        (Some(11), 1, 0x16, 0xC4, 0x178),
        (Some(6), 1, 0x14, 0xAD, 0x178),
        (Some(5), 1, 0x12, 0x94, 0x178),
        (Some(11), 1, 0x10, 0x7E, 0x178),
        (Some(2), 1, 0x0E, 0x64, 0x178),
        (None, 0, 0x0E, 0xF0, 0x1A8),
        (Some(4), 0, 0x0C, 0xD0, 0x1A8),
        (Some(3), 0, 0x0A, 0xB7, 0x1A8),
        (Some(1), 0, 0x08, 0xA4, 0x1A8),
        (Some(2), 0, 0x06, 0x90, 0x1A8),
        (Some(2), 0, 0x04, 0x77, 0x1A8),
        (Some(1), 0, 0x02, 0x64, 0x1A8),
        (Some(0), 0, 0x00, 0x50, 0x1A8),
    ];
    pub const START_FINAL: [Letter; 18] = [
        (Some(12), 1, 0x22, 0xDA, 0x168),
        (Some(11), 1, 0x20, 0xC6, 0x168),
        (Some(6), 1, 0x1E, 0xAF, 0x168),
        (Some(5), 1, 0x1C, 0x96, 0x168),
        (Some(11), 1, 0x1A, 0x80, 0x168),
        (Some(2), 1, 0x18, 0x66, 0x168),
        (Some(4), 0, 0x16, 0xE0, 0x198),
        (Some(3), 0, 0x14, 0xC7, 0x198),
        (Some(1), 0, 0x12, 0xB4, 0x198),
        (Some(2), 0, 0x10, 0xA0, 0x198),
        (Some(2), 0, 0x0E, 0x87, 0x198),
        (Some(1), 0, 0x0C, 0x74, 0x198),
        (Some(0), 0, 0x0A, 0x60, 0x198),
        (Some(9), 0, 0x08, 0xCD, 0x1B8),
        (Some(5), 0, 0x06, 0xB4, 0x1B8),
        (Some(4), 0, 0x04, 0x9C, 0x1B8),
        (Some(1), 0, 0x02, 0x89, 0x1B8),
        (Some(13), 0, 0x00, 0x76, 0x1B8),
    ];
    pub const COMPLETE: [Letter; 17] = [
        (Some(12), 1, 0x20, 0x102, 0x178),
        (Some(10), 1, 0x1E, 0xEC, 0x178),
        (Some(11), 1, 0x1C, 0xD4, 0x178),
        (Some(10), 1, 0x1A, 0xBC, 0x178),
        (Some(9), 1, 0x18, 0xA5, 0x178),
        (Some(8), 1, 0x16, 0x8D, 0x178),
        (Some(0), 1, 0x14, 0x74, 0x178),
        (Some(3), 1, 0x12, 0x5B, 0x178),
        (Some(7), 1, 0x10, 0x42, 0x178),
        (None, 0, 0x0E, 0xF0, 0x1A8),
        (Some(4), 0, 0x0C, 0xD0, 0x1A8),
        (Some(3), 0, 0x0A, 0xB7, 0x1A8),
        (Some(1), 0, 0x08, 0xA4, 0x1A8),
        (Some(2), 0, 0x06, 0x90, 0x1A8),
        (Some(2), 0, 0x04, 0x77, 0x1A8),
        (Some(1), 0, 0x02, 0x64, 0x1A8),
        (Some(0), 0, 0x00, 0x50, 0x1A8),
    ];
    pub const COMPLETE_FINAL: [Letter; 21] = [
        (Some(12), 1, 0x28, 0x104, 0x168),
        (Some(10), 1, 0x26, 0xEE, 0x168),
        (Some(11), 1, 0x24, 0xD6, 0x168),
        (Some(10), 1, 0x22, 0xBE, 0x168),
        (Some(9), 1, 0x20, 0xA7, 0x168),
        (Some(8), 1, 0x1E, 0x8F, 0x168),
        (Some(0), 1, 0x1C, 0x76, 0x168),
        (Some(3), 1, 0x1A, 0x5D, 0x168),
        (Some(7), 1, 0x18, 0x44, 0x168),
        (Some(4), 0, 0x16, 0xE0, 0x198),
        (Some(3), 0, 0x14, 0xC7, 0x198),
        (Some(1), 0, 0x12, 0xB4, 0x198),
        (Some(2), 0, 0x10, 0xA0, 0x198),
        (Some(2), 0, 0x0E, 0x87, 0x198),
        (Some(1), 0, 0x0C, 0x74, 0x198),
        (Some(0), 0, 0x0A, 0x60, 0x198),
        (Some(9), 0, 0x08, 0xCD, 0x1B8),
        (Some(5), 0, 0x06, 0xB4, 0x1B8),
        (Some(4), 0, 0x04, 0x9C, 0x1B8),
        (Some(1), 0, 0x02, 0x89, 0x1B8),
        (Some(13), 0, 0x00, 0x76, 0x1B8),
    ];
}

/// Rebel soldier (`system::soldier`).
pub mod soldier {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const ATTR_38: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const VARIANT_11: u32 = 0x11;
    pub const FLAGS2: u32 = 0x13;
    pub const FLAGS2_UP: u8 = 1 << 4;
    pub const FLAGS2_DOWN: u8 = 1 << 5;
    pub const FLAGS_5A: u32 = 0x5A;
    pub const PROBE_EDGE: u8 = 1 << 5;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const FLAGS_6B_SET: u8 = 1 << 3;
    /// `+$70` seed (its high byte decides variant 2), `+$90` radius.
    pub const SEED: u32 = 0x70;
    pub const RADIUS: u32 = 0x90;
    /// `+$72`: side, behind, active, solid edge / gap in front.
    pub const FLAGS_72: u32 = 0x72;
    pub const SIDE: u8 = 1 << 0;
    pub const BEHIND: u8 = 1 << 1;
    pub const ACTIVE: u8 = 1 << 4;
    pub const EDGE_SOLID: u8 = 1 << 5;
    pub const EDGE_GAP: u8 = 1 << 6;
    /// `+$73`: no target and preferences.
    pub const FLAGS_73: u32 = 0x73;
    pub const NO_TARGET: u8 = 1 << 0;
    pub const PREF_SET: u8 = 1 << 1;
    pub const PREF_FWD: u8 = 1 << 2;
    pub const PREF_BACK: u8 = 1 << 3;
    /// `+$74`: grab anchors (bits 0–2), can surrender, flees; `+$75` substate.
    pub const FLAGS_74: u32 = 0x74;
    pub const CAN_SURRENDER: u8 = 1 << 3;
    pub const FLEES: u8 = 1 << 4;
    pub const SUBSTATE: u32 = 0x75;
    pub const GROUNDED: u32 = 0x78;
    pub const TARGET: u32 = 0x7A;
    pub const DISTANCE: u32 = 0x7E;
    /// Thresholds and movement preferences.
    pub const NEAR: u32 = 0x80;
    pub const FAR: u32 = 0x82;
    pub const PREF_A: u32 = 0x84;
    pub const PREF_B: u32 = 0x86;
    pub const PREF_C: u32 = 0x88;
    pub const PREF_D: u32 = 0x8A;
    pub const PREF_FULL: u16 = 0x400;
    pub const PREF_HALF: u16 = 0x80;
    pub const NO_TARGET_PREF: u16 = 0x20;
    pub const TIMER_SURRENDER: u32 = 0x8C;
    pub const TIMER_LEAVE: u32 = 0x8E;
    /// Parameters of the variant.
    pub const P_KIND: u32 = 0x98;
    pub const P_SURRENDER: u32 = 0x99;
    pub const P_AGGRO: u32 = 0x9A;
    pub const P_LEAVE: u32 = 0x9B;
    pub const P_SHIFT: u32 = 0x9C;
    pub const DEFAULT_AGGRO: u8 = 0x1E;
    pub const DEFAULT_LEAVE: u16 = 0xA;
    pub const PRESET: [(u32, u8); 4] = [(0x98, 2), (0x99, 0xA), (0x9A, 0x1E), (0x9B, 0xA)];
    pub const FLAGS_PRESET: u8 = 1 << 1;
    /// Tables by difficulty (type 2 = 8 random values per row).
    pub const SURRENDER_TABLE: u32 = 0x2B_74EC;
    pub const AGGRO_TABLE: u32 = 0x2B_746A;
    pub const TABLE_RANDOM: u16 = 2;
    pub const RANDOM_ROWS: u32 = 0x40;
    pub const ACTIVE_PLAYERS: u32 = 0x10_6ED1;
    pub const PROBE_VEL_Y: u16 = 0xFF00;
    pub const GFX: u16 = 0xE;
    pub const ATTR: u16 = 0x8000;
    pub const LAYER_KEEP: u16 = 0xFFE3;
    pub const LAYER: u16 = 0x18;
    pub const CHILD: u32 = 0x07_76E2;
    /// Ring of recent positions (head, tail, entries of 4 B).
    pub const RING: u32 = 0x10_E33A;
    pub const RING_SIZE: u16 = 0x20;
    /// X area where the soldier comes near; centre of the screen.
    pub const ACTIVE_X: (u16, u16) = (0x30, 0x120);
    pub const CENTER_X: u16 = 0xA0;
    pub const WALK_START: u32 = 0x05_7558;
    pub const FALL_START: u32 = 0x05_8412;
    pub const FACE_FALL: u32 = 0x05_8E08;
    /// Walking: animation, speed table by difficulty and chosen speed.
    pub const WALK_ANIM: u32 = 0x29_B744;
    pub const WALK_SPEED_TABLE: u32 = 0x2B_756E;
    pub const SPEED: u32 = 0x36;
    /// States (handlers) of the soldier.
    pub const WALK_LOOP: u32 = 0x05_7582;
    pub const AIRBORNE: u32 = 0x05_7706;
    pub const APPROACH_SLUG: u32 = 0x05_7728;
    pub const APPROACH_PLAYER: u32 = 0x05_77BC;
    pub const LEAP_SLUG: u32 = 0x05_78DC;
    pub const LEAP_PLAYER: u32 = 0x05_799E;
    pub const RUN_TOWARD: u32 = 0x05_804C;
    pub const MELEE: u32 = 0x05_85AE;
    pub const BRAKE: u32 = 0x05_85F6;
    pub const FLEE: u32 = 0x05_8658;
    pub const JUMP: u32 = 0x05_88F6;
    pub const SURRENDER: u32 = 0x05_8968;
    pub const EDGE_FLEE: u32 = 0x05_8A50;
    pub const GRENADE_HIGH: u32 = 0x05_8B1E;
    pub const GRENADE_LOW: u32 = 0x05_8C8E;
    pub const LEAVE: u32 = 0x05_9062;
    /// In the air: one of four states at random.
    pub const AIRBORNE_NEXT: [u32; 4] = [0x05_8A50, 0x05_8658, 0x05_8412, 0x05_8A50];
    /// Death on the ground / in the air; with the byte at 0 it counts as a hit.
    pub const DEATH_GROUND: u32 = 0x04_A014;
    pub const DEATH_AIR: u32 = 0x04_A034;
    pub const HITS_LIVE: u32 = 0x10_6ED3;
    /// Screen margins for disappearing.
    pub const DESPAWN_MARGINS: u32 = 0x2B_71D4;
    /// Melee: list of attack boxes and X area where it is tried.
    pub const MELEE_ATTACKS: u32 = 0x05_7440;
    pub const ATTACKS: u32 = 0x4C;
    pub const MELEE_HIT: u8 = 1 << 1;
    pub const MELEE_X: (u16, u16) = (0x20, 0x300);
    /// Own gravity and the spare one swapped on moving (`+$60` long = not
    /// stored).
    pub const GRAVITY: u32 = 0x34;
    pub const GRAVITY_SAVE: u32 = 0x60;
    pub const GRAVITY_ALT: u32 = 0x62;
    /// Column of the platform edge in front of it.
    pub const EDGE_COL: u32 = 0x77;
    pub const SUB_X: u32 = 0x26;
    /// Camera (to convert to world coordinates, with Y upwards).
    pub const CAMERA_X: u32 = 0x10_6F50;
    pub const CAMERA_Y: u32 = 0x10_6F54;
    pub const WORLD_Y: u16 = 0x200;
    /// Edge lists of each frame parity (entries of 6 B: x, y, height.b,
    /// column.b; count in `+$30`).
    pub const FRAME: u32 = 0x10_6F28;
    pub const EDGES: [u32; 2] = [0x10_E2AE, 0x10_E27C];
    pub const EDGE_COUNT: u32 = 0x30;
    pub const EDGE_LEN: u16 = 6;
    /// Ring of areas where he does not surrender (head, tail; entries of 8 B:
    /// x0, y0, x1, y1).
    pub const ZONES: u32 = 0x10_E2F2;
    pub const ZONE_LEN: u16 = 8;
    pub const ZONES_SIZE: u16 = 0x40;
    /// The Slug: its grab anchors (`+$70` → table of 3 offsets) and the taken
    /// ones (`+$96` / `+$97`).
    pub const SLUG: u32 = 0x10_0580;
    pub const SLUG_ANCHORS: u32 = 0x70;
    pub const SLUG_TAKEN: [u32; 2] = [0x96, 0x97];
    pub const PLAYERS: [u32; 2] = [0x10_0440, 0x10_04E0];
    pub const ANCHOR_MASK: u8 = 7;
    /// More states.
    pub const RUN_LOOP: u32 = 0x05_809E;
    pub const IDLE: u32 = 0x05_8144;
    pub const IDLE_LOOP: u32 = 0x05_8196;
    pub const RUN_BY_TABLE: u32 = 0x05_8076;
    pub const STEP_LEFT: u32 = 0x05_8500;
    pub const STEP_RIGHT: u32 = 0x05_84C4;
    pub const STEP_LOOP: u32 = 0x05_8538;
    pub const FIDGET: u32 = 0x05_83CC;
    pub const FIDGET_LOOP: u32 = 0x05_83EC;
    pub const HURT_LOOP: u32 = 0x05_8424;
    pub const LAND: u32 = 0x05_8464;
    pub const LAND_LOOP: u32 = 0x05_8494;
    pub const MELEE_LOOP: u32 = 0x05_85D8;
    pub const BRAKE_LOOP: u32 = 0x05_8608;
    pub const FLEE_LOOP: u32 = 0x05_8682;
    pub const FLEE_STOP: u32 = 0x05_86B8;
    pub const FLEE_STOP_LOOP: u32 = 0x05_86CE;
    pub const RETREAT_TURN: u32 = 0x05_879E;
    pub const RETREAT: u32 = 0x05_87AC;
    pub const RETREAT_LOOP: u32 = 0x05_8800;
    /// Retreat: animation and speeds (forward, ×2 if not on the player's side;
    /// backing away).
    pub const ANIM_RETREAT: u32 = 0x2B_5BCC;
    pub const RETREAT_SPEED: u16 = 0x100;
    pub const RETREAT_BACK_SPEED: u16 = 0xFF00;
    pub const STAND: u32 = 0x05_88AE;
    pub const STAND_LOOP: u32 = 0x05_88C4;
    pub const SURRENDER_LOOP: u32 = 0x05_89C8;
    pub const SURRENDER_FLEE: u32 = 0x05_89F8;
    pub const SURRENDER_FLEE_LOOP: u32 = 0x05_8A20;
    pub const EDGE_FLEE_LOOP: u32 = 0x05_8A82;
    // Jumps onto the Slug or the player (`Soldier_Leap_057880`,
    // `Soldier_SpawnJumpIn_05783e`, `Soldier_LeapLand_057a9e`).
    pub const LEAP_LOOP: u32 = 0x05_7944;
    pub const LEAP_PLAYER_LOOP: u32 = 0x05_7A60;
    pub const LEAP_LAND: u32 = 0x05_7A9E;
    pub const LEAP_LAND_LOOP: u32 = 0x05_7AB6;
    pub const LEAP_GRAB: u32 = 0x05_7B06;
    pub const LEAP_LAND_HARD: u32 = 0x05_8454;
    pub const ANIM_HOP: u32 = 0x2B_69AA;
    pub const ANIM_HOP_ON_FOOT: u32 = 0x2B_6FEE;
    pub const ANIM_JUMP_IN: u32 = 0x2B_69D8;
    pub const ANIM_LEAP_SLUG: u32 = 0x2B_6922;
    pub const ANIM_LEAP_PLAYER: u32 = 0x2B_6F40;
    pub const ANIM_LEAP_LAND: u32 = 0x2B_6FBA;
    /// Attacks of the jump by target (player 1 or 2).
    pub const LEAP_ATTACKS: [u32; 2] = [0x2B_71DC, 0x2B_7230];
    /// X speed (in his facing), Y speed and Y acceleration of each jump.
    pub const HOP_VEL: (u16, u16, u16) = (0xFE67, 0x190, 0xFFD8);
    pub const LEAP_SLUG_VEL: (u16, u16, u16) = (0xFDDE, 0x663, 0xFF93);
    /// Jump at the player by `+$9D` ($FF, 1, 2 and the rest).
    pub const LEAP_KIND: u32 = 0x9D;
    pub const LEAP_PLAYER_VEL: [(u16, u16, u16); 4] =
        [(0xFDDE, 0x438, 0xFFB8), (0xFE67, 0x7F8, 0xFF9A), (0xFEDC, 0x7FC, 0xFFB7), (0xFD56, 0x7F8, 0xFF56)];
    /// `+$13` bit 1: the attack has hit.
    pub const ATTACK_HIT: u8 = 1 << 1;
    /// The grab requires being below the target's Y + 16.
    pub const GRAB_DY: u16 = 0x10;
    pub const HOP_FLEE: u32 = 0x05_8AA8;
    pub const HOP_FLEE_LOOP: u32 = 0x05_8AD2;
    pub const TAUNT: u32 = 0x05_8E08;
    /// Taunt: random scripts (4), the loop, the end, the "no target left" mark
    /// and the turns after being removed.
    pub const TAUNT_ANIMS: u32 = 0x05_8DF8;
    pub const TAUNT_ANIM_MASK: u16 = 0xC;
    pub const TAUNT_LOOP: u32 = 0x05_8E14;
    pub const TAUNT_LOOP_RUN: u32 = 0x05_8E32;
    pub const TAUNT_END: u32 = 0x05_8ED2;
    pub const TAUNT_END_LOOP: u32 = 0x05_8EE4;
    pub const ANIM_TAUNT_END: u32 = 0x29_BFC4;
    pub const TAUNT_LOST: u32 = 0x30;
    pub const AFTER_DESPAWN_TAUNT: u32 = 0x05_8ED0;
    pub const AFTER_DESPAWN_TAUNT_END: u32 = 0x05_8F1C;
    pub const SPAWN_STAND: u32 = 0x05_91C8;
    /// Death on the ground of the fleeing states (variant 1).
    pub const DEATH_GROUND_B: u32 = 0x04_A024;
    /// Animations of each state.
    pub const ANIM_RUN: u32 = 0x29_B7C8;
    pub const ANIM_RUN_TABLE: u32 = 0x2B_5D14;
    pub const ANIM_IDLE: u32 = 0x29_B816;
    pub const ANIM_IDLE_ALT: u32 = 0x2B_5F28;
    pub const ANIM_FIDGET: u32 = 0x29_BF34;
    pub const ANIM_HURT: u32 = 0x2B_5B92;
    pub const ANIM_LAND_HARD: u32 = 0x2B_7030;
    pub const ANIM_LAND: u32 = 0x2B_5C22;
    pub const ANIM_STEP_RIGHT: [u32; 2] = [0x2B_5C56, 0x2B_5F56];
    pub const ANIM_STEP_LEFT: [u32; 2] = [0x2B_5CA8, 0x2B_5FD0];
    pub const ANIM_MELEE: u32 = 0x2B_70D2;
    pub const MELEE_BOXES: u32 = 0x05_7494;
    pub const ANIM_BRAKE: u32 = 0x2B_5CFA;
    pub const ANIM_FLEE: u32 = 0x29_B956;
    pub const ANIM_FLEE_STOP: u32 = 0x2B_5C10;
    pub const ANIM_STAND: u32 = 0x29_BD84;
    pub const ANIM_JUMP_FWD: u32 = 0x2B_5D58;
    pub const ANIM_JUMP_BACK: u32 = 0x2B_5E68;
    pub const ANIM_SURRENDER: [u32; 3] = [0x29_BA70, 0x29_BBEC, 0x29_BC64];
    pub const ANIM_SURRENDER_FLEE: u32 = 0x29_BB4C;
    pub const ANIM_HOP_FLEE: u32 = 0x29_B9CE;
    /// Pose (`+$5C`) by its facing and the target's height.
    pub const POSE: u32 = 0x5C;
    pub const POSES: [[u8; 3]; 2] = [[0x04, 0x05, 0x10], [0x11, 0x12, 0x13]];
    pub const POSE_LOW_Y: u16 = 0x180;
    pub const POSE_ABOVE: i16 = 0x60;
    pub const POSE_BELOW: i16 = -0x40;
    pub const POSE_SURRENDER_FLEE: u8 = 6;
    /// Jump backwards on seeing a gap.
    pub const EDGE_JUMP: (u16, u16, u16) = (0xFE67, 0x65E, 0xFF5D);
    pub const RUN_SPEED: u16 = 0x100;
    pub const STEP_SPEED: u16 = 0x80;
    pub const HOP_SPEED: u16 = 0x190;
    pub const BACK_SPEED: u16 = 0xFF00;
    /// Removal of the task, and the return left on the stack by the states that
    /// call the removal with `bsr` (the task dies without popping it).
    pub const TASK_FINISH: u32 = 0x00_0518;
    pub const AFTER_DESPAWN_WALK: u32 = 0x05_7704;
    pub const AFTER_DESPAWN_APPROACH_SLUG: u32 = 0x05_77BA;
    pub const AFTER_DESPAWN_APPROACH_PLAYER: u32 = 0x05_783C;
    pub const AFTER_DESPAWN_IDLE: u32 = 0x05_83CA;
    pub const AFTER_DESPAWN_FIDGET: u32 = 0x05_8410;
    pub const AFTER_DESPAWN_HURT: u32 = 0x05_8452;
    pub const AFTER_DESPAWN_BRAKE: u32 = 0x05_8656;
    pub const AFTER_DESPAWN_FLEE: u32 = 0x05_86B6;
    pub const AFTER_DESPAWN_FLEE_STOP: u32 = 0x05_879C;
    pub const AFTER_DESPAWN_RETREAT: u32 = 0x05_88AC;
    pub const AFTER_DESPAWN_STAND: u32 = 0x05_88F4;
    pub const AFTER_DESPAWN_EDGE_FLEE: u32 = 0x05_8AA6;
    pub const AFTER_DESPAWN_HOP_FLEE: u32 = 0x05_8B1C;
    /// Spawns (`$058F1E`..`$059330`): mark of `+$12`, graphics, scripts, times
    /// and states.
    pub const FLAGS_12: u32 = 0x12;
    pub const SPAWNED: u8 = 1 << 1;
    pub const SPAWN_KIND: u8 = 1;
    pub const SPAWN_SOUND: u16 = 0xFFFF;
    pub const SPAWN_SPEED_TABLE: u32 = 0x2B_75D0;
    pub const ANIM_SPAWN_ENTER: [u32; 2] = [0x29_B744, 0x2B_604A];
    pub const ANIM_SPAWN_WAIT: u32 = 0x2B_6EF8;
    pub const ANIM_SPAWN_STAND: [u32; 2] = [0x29_BD84, 0x29_BD40];
    pub const ANIM_SPAWN_BRAKE: u32 = 0x2B_5CFA;
    pub const ANIM_SPAWN_LEAP: u32 = 0x2B_5D58;
    pub const ANIM_SPAWN_HURT: u32 = 0x2B_5B92;
    pub const ANIM_FALL_FAST_X: u32 = 0x29_B7C8;
    pub const ANIM_FALL_FAST_Y: u32 = 0x2B_5C22;
    pub const SPAWN_WAIT_FRAMES: u8 = 0xB4;
    pub const COUNTER: u32 = 0x5C;
    pub const LEAP_VEL: (u16, u16, u16) = (0xFE15, 0x7AA, 0xFF63);
    pub const SPAWN_ENTER: u32 = 0x05_9086;
    pub const SPAWN_ENTER_LOOP: u32 = 0x05_90CA;
    pub const SPAWN_WAIT: u32 = 0x05_9146;
    /// Grabbing the player (`Soldier_Grab*`): box `+$48`, offset from the
    /// target or the anchor (`+$88`/`+$8A`), chosen anchor, strength of the
    /// grab (`+$80`, the previous one in `+$82`), pulls, state it goes back to
    /// after being shaken off (`+$5C`), script of being shaken off (`+$92`) and
    /// type of the last hit received (`+$58`).
    pub const GRAB_BOX: u32 = 0x48;
    pub const GRAB_BOX_SCRIPT: u32 = 0x2B_67DE;
    pub const NO_ATTACKS: u32 = 0xFFFF_FFFF;
    pub const GRAB_OFS: [u32; 2] = [0x88, 0x8A];
    pub const GRAB_ANCHOR: u32 = 0x76;
    pub const GRIP: u32 = 0x80;
    pub const GRIP_PREV: u32 = 0x82;
    pub const GRIP_STEP: u16 = 0x100;
    pub const GRIP_ESCAPE: u16 = 0xB00;
    pub const GRIP_LOOSE: u16 = 0x300;
    pub const PULLS: u32 = 0x30;
    pub const PULLS_MAX: u8 = 3;
    pub const GRAB_MARK: u32 = 0x20;
    pub const BREAK_RESUME: u32 = 0x5C;
    pub const BREAK_SCRIPT: u32 = 0x92;
    pub const HIT_KIND: u32 = 0x58;
    pub const HIT_KIND_DEATH: u8 = 0x1C;
    pub const HIT_KIND_PULL: u8 = 2;
    /// `+$13`: bit 3 (released) and bit 0.
    pub const FLAGS2_FREE: u8 = 1 << 3;
    pub const FLAGS2_BIT0: u8 = 1 << 0;
    /// The target's pad: `+$0C` → `+$72` → byte 3 (presses).
    pub const TARGET_PAD: u32 = 0x0C;
    pub const PAD_STATE: u32 = 0x72;
    pub const PAD_PRESSED: u32 = 3;
    /// Default anchor 0: extra offset.
    pub const ANCHOR0_SHIFT: (u16, u16) = (0x10, 0xE);
    pub const ANCHOR_BIT_HELD: u8 = 3;
    pub const ANIM_LATCH: u32 = 0x2B_6A02;
    pub const ANIM_SLIDE: u32 = 0x2B_6A60;
    pub const ANIM_GRAB: [u32; 3] = [0x2B_6D64, 0x2B_6AA4, 0x2B_6832];
    pub const ANIM_PULL: u32 = 0x2B_6892;
    pub const GRAB1_BY_PLAYER: [(u16, u32); 2] = [(0x20, 0x2B_7284), (0x14B, 0x2B_72D8)];
    pub const ANIM_BREAK: [u32; 3] = [0x2B_6C32, 0x2B_6C32, 0x2B_6BC0];
    pub const ANIM_THROWN_A: u32 = 0x2B_6CA4;
    pub const ANIM_THROWN_B: u32 = 0x2B_6D00;
    pub const THROWN_A_VEL: (u16, u16, u16) = (0x333, 0x32A, 0xFFAF);
    pub const THROWN_B_VEL: (u16, u16, u16) = (0x266, 0x65E, 0xFF5D);
    pub const LATCH_LOOP: u32 = 0x05_7B66;
    pub const SLIDE: u32 = 0x05_7BB4;
    pub const SLIDE_LOOP: u32 = 0x05_7BFA;
    pub const GRAB: [u32; 3] = [0x05_7D04, 0x05_7D6E, 0x05_7E0A];
    pub const GRAB_HOLD: [u32; 3] = [0x05_7D1C, 0x05_7D86, 0x05_7E26];
    pub const GRAB_LOOP: [u32; 3] = [0x05_7D32, 0x05_7DE4, 0x05_7E44];
    pub const BREAK_RUN: u32 = 0x05_7F06;
    pub const BREAK_LOOP: u32 = 0x05_7F16;
    pub const BREAK: [u32; 3] = [0x05_7ECE, 0x05_7EE2, 0x05_7EF6];
    pub const PULL: u32 = 0x05_7E7A;
    pub const PULL_LOOP: u32 = 0x05_7EB6;
    pub const THROWN_A: u32 = 0x05_7F4E;
    pub const THROWN_A_LOOP: u32 = 0x05_7FA0;
    pub const THROWN_B: u32 = 0x05_7FC6;
    pub const THROWN_B_LOOP: u32 = 0x05_8026;
    pub const AFTER_DESPAWN_THROWN_A: u32 = 0x05_7FC4;
    pub const AFTER_DESPAWN_THROWN_B: u32 = 0x05_804A;
    pub const SPAWN_WAIT_LOOP: u32 = 0x05_9168;
    pub const SPAWN_STAND_LOOP: u32 = 0x05_91F4;
    pub const SPAWN_BRAKE: u32 = 0x05_9228;
    pub const SPAWN_BRAKE_LOOP: u32 = 0x05_923A;
    pub const SPAWN_LEAP: u32 = 0x05_925A;
    pub const SPAWN_LEAP_LOOP: u32 = 0x05_928C;
    pub const SPAWN_HURT: u32 = 0x05_92B2;
    pub const SPAWN_HURT_LOOP: u32 = 0x05_92C8;
    pub const SPAWN_RECOVER: u32 = 0x05_92F6;
    pub const SPAWN_RECOVER_LOOP: u32 = 0x05_9304;
    pub const AFTER_DESPAWN_SPAWN_ENTER: u32 = 0x05_9144;
    pub const AFTER_DESPAWN_SPAWN_WAIT: u32 = 0x05_91C6;
    pub const AFTER_DESPAWN_SPAWN_STAND: u32 = 0x05_9226;
    pub const AFTER_DESPAWN_SPAWN_BRAKE: u32 = 0x05_9258;
    pub const AFTER_DESPAWN_SPAWN_LEAP: u32 = 0x05_92B0;
    pub const AFTER_DESPAWN_SPAWN_HURT: u32 = 0x05_92F4;
    pub const AFTER_DESPAWN_SPAWN_RECOVER: u32 = 0x05_9330;
}

/// Aiming turret (template `$8E`): the body flies to its watching height above
/// the nearest player, its cannon (child task) and the shots with their casing.
pub mod aim_turret {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    /// Angle (1/256 of a turn) to the target / of the orbit.
    pub const ANGLE: u32 = 0x34;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_INIT: u16 = 0x8000;
    /// Flip (bit 0 = faces left).
    pub const FACING: u32 = 0x3A;
    pub const FACING_LEFT: u8 = 1 << 0;
    /// Cannon script: frame, table and wait.
    pub const FRAME: u32 = 0x3B;
    pub const SCRIPT: u32 = 0x3C;
    pub const WAIT: u32 = 0x46;
    pub const HITBOX: u32 = 0x48;
    pub const ATTACKS: u32 = 0x4C;
    /// Palette in use and the three it alternates (normal A/B and flash).
    pub const PAL: u32 = 0x14;
    pub const PAL_A: u32 = 0x16;
    pub const PAL_B: u32 = 0x18;
    pub const PAL_FLASH: u32 = 0x1A;
    /// Sprite shrink (for the drawing of the cannon).
    pub const SHRINK_H: u32 = 0x32;
    pub const SHRINK_V: u32 = 0x33;
    /// `+$13`: hit this frame (bit 3) and the attack list has hit (bit 1).
    pub const FLAGS2: u32 = 0x13;
    pub const HIT: u8 = 1 << 3;
    pub const ATTACK_HIT: u8 = 1 << 1;
    /// `+$20` = $FF: the body is gone (checked by its children).
    pub const GONE: u32 = 0x20;
    pub const TIMER: u32 = 0x66;
    pub const FLASH_TICK: u32 = 0x70;
    /// Pose (0–6) by horizontal speed.
    pub const AIM: u32 = 0x71;
    pub const TARGET_X: u32 = 0x72;
    pub const TARGET_Y: u32 = 0x74;
    /// Wait between bursts (word), between shots, and shots left.
    pub const BURST_WAIT: u32 = 0x78;
    pub const SHOT_WAIT: u32 = 0x7A;
    pub const SHOTS: u32 = 0x7B;
    pub const SHOTS_NEW: u8 = 0xFF;
    /// Hit history (bit 0 = this frame, bit 1 = the previous one).
    pub const HIT_HISTORY: u32 = 0x7C;
    /// Retreat gate: time, maximum scroll distance and initial camera.
    pub const GATE_TIMER: u32 = 0x80;
    pub const GATE_DIST: u32 = 0x82;
    pub const GATE_CAM: u32 = 0x84;
    pub const COUNT: u32 = 0x86;
    /// Spawn parameters.
    pub const PARAM_FACING: u32 = 0x98;
    pub const PARAM_HEIGHT: u32 = 0x99;
    /// Time of the gate; $FF = on dying it flies off (`DIE_B`).
    pub const PARAM_GATE: u32 = 0x9A;
    pub const PARAM_DIST: u32 = 0x9B;
    pub const SPREAD: u32 = 0x9C;
    pub const SPREAD_MASK: u16 = 0x1F;
    pub const ITEM: u32 = 0x9D;
    pub const ITEM_PARAMS: u16 = 0x9E;
    pub const ITEM_DX: u16 = 0x10;

    pub const GFX_BODY: [u16; 3] = [0x187, 0x188, 0x18A];
    pub const GFX_GUN: [u16; 2] = [0x189, 0x18B];
    pub const GFX_BARREL: u16 = 0x189;
    pub const GFX_SHELL: u16 = 0x187;
    pub const SND_LOOP: u16 = 0x10E8;
    pub const SND_HIT: u16 = 0x108D;
    pub const SND_CRASH: u16 = 0x102F;
    pub const SND_SHOT: u16 = 0x109B;
    pub const SND_BURST: u16 = 0x1022;

    /// Tables by difficulty (`$0799DE`).
    pub const T_TIMER: u32 = 0x2B_DD0A;
    pub const T_BURST_WAIT_START: u32 = 0x2B_DE0E;
    pub const T_SHOT_WAIT: u32 = 0x2B_DE90;
    pub const T_SHOTS: u32 = 0x2B_DF12;
    pub const T_BURST_WAIT: u32 = 0x2B_DD8C;
    pub const T_SHELL_SPEED: u32 = 0x2B_DF94;

    pub const HITBOX_BODY: u32 = 0x2C_32D6;
    pub const MARGINS: u32 = 0x2C_33A0;
    pub const MARGINS_SHELL: u32 = 0x2C_33AA;
    pub const S_DIE: u32 = 0x2C_2CD8;
    pub const S_BARREL: u32 = 0x2C_2D86;
    pub const S_SHELL: u32 = 0x2C_2DF8;
    /// Script of the body by pose (−1 = none) and of the cannon by pose.
    pub const POSE_SCRIPTS: u32 = 0x2C_2CBC;
    pub const GUN_SCRIPTS: u32 = 0x2C_3212;
    pub const LAST_POSE: u8 = 6;
    pub const FRAME_LEN: u32 = 8;
    pub const FRAME_WAIT: u32 = 4;
    pub const FRAME_END: u32 = 0xFFFF_FFFF;
    pub const ATTACKS_GUN: u32 = 0x2C_3282;
    pub const HITBOX_SHELL: u32 = 0x2C_334C;
    pub const ATTACKS_SHELL: u32 = 0x2C_322E;
    /// Launchers (`$077C7E`): smoke on falling and debris on crashing.
    pub const SMOKE: u32 = 0x2C_33B4;
    pub const DEBRIS: u32 = 0x2C_3406;
    pub const EXPLOSION: u32 = 0x07_7FD6;
    pub const FIRE: u32 = 0x07_7F6A;

    pub const ACTIVE: u32 = 0x06_0F04;
    pub const ACTIVE_LOOP: u32 = 0x06_0F0A;
    pub const ORBIT: u32 = 0x06_0F88;
    pub const ORBIT_LOOP: u32 = 0x06_0F8E;
    pub const DIE: u32 = 0x06_100C;
    pub const DIE_LOOP: u32 = 0x06_1024;
    pub const DIE_B: u32 = 0x06_10F4;
    pub const DIE_B_LOOP: u32 = 0x06_111C;
    pub const DORMANT: u32 = 0x06_1204;
    pub const DORMANT_LOOP: u32 = 0x06_1210;
    pub const GUN: u32 = 0x06_1254;
    pub const GUN_LOOP: u32 = 0x06_127A;
    pub const GUN_ATTACK: u32 = 0x06_12A8;
    pub const GUN_ATTACK_LOOP: u32 = 0x06_12B4;
    pub const BARREL: u32 = 0x06_12E6;
    pub const BARREL_LOOP: u32 = 0x06_1316;
    pub const SHELL: u32 = 0x06_1344;
    pub const SHELL_LOOP: u32 = 0x06_13C4;
    pub const SHELL_BURST: u32 = 0x06_1452;
    pub const SHELL_BURST_LOOP: u32 = 0x06_1474;

    pub const FRAME_COUNTER: u32 = 0x10_6F28;
    pub const CAMERA_X: u32 = 0x10_6F50;
    /// Screen origin in X (`$04400E`).
    pub const SCREEN_X: u32 = 0x10_6F70;

    pub const HEIGHT_BASE: u16 = 0x100;
    pub const HEIGHT_STEP: u16 = 0x10;
    pub const LOW_TARGET_Y: u16 = 0x1FF;
    pub const FLY_OFF_TARGET: (u16, u16) = (0x140, 0x160);
    pub const CRASH_Y: i16 = 0x1B0;
    pub const FLY_OFF_SCREEN_X: i16 = 0x3E0;
    pub const CLOSE: i16 = 8;
    pub const CLOSE_ORBIT: i16 = 0x10;
    pub const ORBIT_STEP: u16 = 4;
    pub const ORBIT_RADIUS: i16 = 0x40;
    pub const FALL_ACC_Y: u16 = 0x10;
    pub const SMOKE_DX: u16 = 0x28;
    pub const SMOKE_DY: u16 = 0x18;
    pub const EXPLOSION_DY: u16 = 0x10;
    pub const SHELL_DY: u16 = 0x10;
    pub const SHELL_TIMER: u16 = 0x3C;
    pub const GUN_ATTACK_FRAMES: u16 = 4;
    pub const GATE_STEP: u16 = 2;
    /// X speeds that separate the 7 poses.
    pub const POSE_THRESHOLDS: [i16; 6] = [-0xC0, -0x80, -0x40, 0x40, 0x80, 0xC0];
}

/// Slope class of the ground under the entity (`$028158`).
pub mod slope_class {
    pub const SLOPE: u32 = 0x34;
    /// Slope → class (1–4); other = 0.
    pub const CLASSES: [(u16, u16); 4] = [(0x400, 3), (0xFC00, 4), (0x1000, 1), (0xF000, 2)];
}

/// Position adjustments called by the sprite scripts (op 08).
pub mod anim_op08 {
    pub const Y: u32 = 0x24;
    pub const SHIFT_Y: u16 = 0x24;
}

/// Enemy grenade (`system::enemy_grenade`): the one thrown by the soldiers.
pub mod enemy_grenade {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    /// Angle (1/256 of a turn; with the turning script, frame 0–31).
    pub const ANGLE: u32 = 0x30;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_INIT: u16 = 0xD000;
    /// Priority bits of the attribute set by each ending.
    pub const ATTR_PRIO_KEEP: u16 = 0xFFE3;
    /// Flip (bit 0 = faces left).
    pub const FACING: u32 = 0x3A;
    pub const FACING_LEFT: u8 = 1 << 0;
    /// Path (index in `TRAJ`).
    pub const KIND: u32 = 0x5C;
    /// Movement: 0 / `MOVE_ROLL` = fall that stops, other = "E" rise.
    pub const MOVE: u32 = 0x70;
    pub const MOVE_ROLL: u16 = 0xFFFE;
    /// Starting Y (above it, it slows down).
    pub const START_Y: u32 = 0x72;
    pub const PAL: u32 = 0x14;
    pub const PAL_A: u32 = 0x16;
    pub const FLAGS_13: u32 = 0x13;
    pub const ATTACK_HIT: u8 = 1 << 1;
    pub const ROLLING: u8 = 1 << 6;
    /// Bits cleared on bursting (1, 3 and 0).
    pub const BLAST_CLEAR: u8 = 0b1011;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const FLAGS_6B_BIT4: u8 = 1 << 4;
    pub const HITBOX: u32 = 0x48;
    pub const NONE: u32 = 0xFFFF_FFFF;
    pub const ATTACKS: u32 = 0x4C;
    /// Scene mode (1 and 3: the sprite turns with the speed; 2: aims at the
    /// player and does not slow down) and frame counter.
    pub const MODE: u32 = super::system::FRAME_PARAM_B;
    pub const MODE_AIMED: u8 = 2;
    pub const MODE_SPIN: [u8; 2] = [1, 3];
    pub const FRAME: u32 = super::system::FRAME_COUNTER;
    /// With this byte nonzero they all burst without sound.
    pub const STOP_ALL: u32 = 0x10_E39E;
    /// Parent task and offset below the thrower.
    pub const PARENT: u32 = 0x10_0800;
    pub const THROW_DY: u16 = 0x20;
    /// Path table: 8 bytes (X speed, Y accel., Y speed, movement).
    pub const TRAJ: u32 = 0x05_5C08;
    pub const TRAJ_STRIDE: u32 = 8;
    /// Off screen margins.
    pub const PROBE_BOX: u32 = 0x05_5CC8;
    /// Palette fields it alternates by frame (4 words).
    pub const PAL_FIELDS: u32 = 0x05_5CD0;
    /// Box where it looks for the player (aiming mode) and height of their
    /// chest.
    pub const AIM_BOX: u32 = 0x05_E166;
    pub const AIM_DY: u16 = 0x1C;
    /// Tile type that makes it burst at once.
    pub const TILE_SOLID: u8 = 1;
    pub const GFX: [u16; 3] = [0x15D, 0x164, 0x165];
    pub const SCRIPT: u32 = 0x2C_72BA;
    pub const SCRIPT_SPIN: u32 = 0x2C_72C0;
    pub const ATTACKS_FLY: u32 = 0x29_CBFE;
    /// Endings: attribute, priority bits and sound.
    pub const ATTR_GROUND: u16 = 0x2000;
    pub const ATTR_AIR: u16 = 0x8000;
    pub const PRIO_BACK: u16 = 0x10;
    pub const PRIO_HIT: u16 = 0x4;
    pub const SOUND: u16 = 0x1027;
    pub const SOUND_NONE: u16 = 0xFFFF;
    /// Rutinas.
    pub const TASK: u32 = 0x05_5CD8;
    pub const FLY: u32 = 0x05_5E7A;
    pub const EXPLODE: u32 = 0x05_5FCA;
    pub const EXPLODE_HIT: u32 = 0x05_5FEE;
    pub const EXPLODE_QUIET: u32 = 0x05_6012;
    pub const GONE: u32 = 0x05_6058;
    /// Mortar shot (script call `$29CB32`): exit speeds and the X adjustment
    /// left by the quirk of the original.
    pub const MORTAR_VX: u16 = 0xFF00;
    pub const MORTAR_VY: u16 = 0x1FE;
    pub const MORTAR_AY: u16 = 0xFFDE;
    pub const MORTAR_DX: u16 = 0x7F - 0x3F;
    /// Task of the mortar shell (`Mortar_Shell_Task_05646c`).
    pub const MORTAR_TASK: u32 = 0x05_646C;
    /// The shell comes out `$14` below the mortar.
    pub const MORTAR_DY: u16 = 0x14;
    /// Variant of the task (inherited by the shell).
    pub const VARIANT: u32 = 0x11;
    /// Mortar shell (`Mortar_Shell_Task_05646c`).
    pub const MORTAR_GFX: u16 = 0xE;
    pub const HP: u32 = 0x66;
    pub const MORTAR_ATTACKS: u32 = 0x05_62CE;
    pub const MORTAR_HP: u32 = 0x2B_7632;
    pub const MORTAR_ATTR: u16 = 0xD000;
    pub const MORTAR_PRIO: u16 = 0x18;
    pub const MORTAR_SHELL_VX: u16 = 0xFE00;
    pub const MORTAR_SHELL_VY: u16 = 0x195;
    pub const MORTAR_SHELL_AY: u16 = 0xFFAF;
    pub const MORTAR_SCRIPT: u32 = 0x05_6378;
    pub const MORTAR_ROLL: u32 = 0x05_64E6;
    pub const MORTAR_BLAST: u32 = 0x05_659C;
    pub const MORTAR_GONE: u32 = 0x05_6596;
    pub const MORTAR_BOX: u32 = 0x05_5CC8;
    pub const MORTAR_BLAST_ATTR: u16 = 0x2000;
    pub const MORTAR_BLAST_PRIO: u16 = 0x10;
    pub const MORTAR_BLAST_SOUND: u16 = 0x1022;
    /// Bit 5: the scene makes it burst (`+$5A`).
    pub const FLAGS_5A: u32 = 0x5A;
    pub const VEL_X_FIELD: u32 = 0x28;
    /// Braking on slopes (`+$28` -= ±3 or ±11 by class).
    pub const SLOPE_PUSH: [u16; 2] = [3, 0xB];
}

/// Thrown object (`system::thrown`) and its shadow.
pub mod thrown {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_INIT: u16 = 0xD000;
    pub const ATTR_PRIO_KEEP: u16 = 0xFFE3;
    pub const ATTR_PRIO: u16 = 0x10;
    /// Mirror: bit 0 = horizontal, bit 1 = vertical.
    pub const FACING: u32 = 0x3A;
    pub const FLIP_X: u8 = 1 << 0;
    pub const FLIP_Y: u8 = 1 << 1;
    pub const ATTACKS: u32 = 0x4C;
    pub const FLAGS_13: u32 = 0x13;
    pub const ATTACK_HIT: u8 = 1 << 1;
    /// Variant (bit 0 = falls vertically; 3 = upside down) and side of the
    /// thrower.
    pub const KIND: u32 = 0x98;
    pub const SIDE: u32 = 0x99;
    pub const KIND_VERTICAL: u8 = 1 << 0;
    pub const KIND_UPSIDE: u8 = 3;
    pub const SIDE_MASK: u8 = 1 << 1;
    pub const GFX: u16 = 0x184;
    /// Flight and landing scripts (vertical / horizontal).
    pub const SCRIPT_V: u32 = 0x2F_83A4;
    pub const SCRIPT_H: u32 = 0x2F_84AE;
    pub const LANDED_V: u32 = 0x2F_8416;
    pub const LANDED_H: u32 = 0x2F_8520;
    pub const ATTACKS_FLY: u32 = 0x2F_85B8;
    /// Initial speeds and the vertical one it tends towards.
    pub const SPEED: u16 = 0x800;
    pub const VEL_Y_H: u16 = 0xFE00;
    pub const TERMINAL_Y: u16 = 0x200;
    /// Off screen margins.
    pub const MARGINS: u32 = 0x09_C234;
    /// Shadow: owner, sprite field in the owner and its own.
    pub const OWNER: u32 = 0x0C;
    pub const OWNER_SPRITE: u32 = 0x70;
    pub const SPRITE: u32 = 0x3C;
    /// Rutinas.
    pub const FLY: u32 = 0x09_C30A;
    pub const LANDED: u32 = 0x09_C39A;
    pub const LANDED_LOOP: u32 = 0x09_C3D0;
    pub const SHADOW: u32 = 0x09_C3F0;
    pub const SHADOW_LOOP: u32 = 0x09_C410;
    pub const SHADOW_B_LOOP: u32 = 0x09_C474;
}

/// Breakable scenery of mission 1 (`system::scenery`): lamp post, hut and its
/// roof.
pub mod scenery {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ATTACKS: u32 = 0x4C;
    pub const NO_ATTACKS: u32 = 0xFFFF_FFFF;
    pub const SPAWN_RECORD: u32 = 0x3C;
    pub const SHRINK_Y: u32 = 0x32;
    pub const SHRINK_X: u32 = 0x33;
    pub const FLIP: u32 = 0x3A;
    /// `+$12` bit 6: without a draw queue of its own (spark).
    pub const FLAGS_12: u32 = 0x12;
    pub const FLAGS_12_BIT6: u8 = 1 << 6;
    /// `+$13` bit 3: hit this frame.
    pub const FLAGS_13: u32 = 0x13;
    pub const HIT: u8 = 1 << 3;
    /// State checked by the children / the parent (`$FF` = destroyed).
    pub const STATE: u32 = 0x21;
    pub const STATE_WRECKED: u8 = 0xFF;
    pub const HP: u32 = 0x66;
    /// Wait of the script's frame (the spark uses it up by hand).
    pub const WAIT: u32 = 0x46;
    pub const LIFE: u32 = 0x72;
    /// Lamp post: graphics, scripts, hit sound, 1 in 4 hits releases a spark
    /// (`SPARK_DY` lower).
    pub const LAMP_GFX: u16 = 0x41;
    pub const S_LAMP: u32 = 0x29_4280;
    pub const S_LAMP_HIT: u32 = 0x29_4296;
    pub const S_SPARK: u32 = 0x29_4378;
    pub const LAMP_SOUND: u16 = 0x10A9;
    pub const SPARK_ODDS: u16 = 3;
    pub const SPARK_DY: u16 = 0x18;
    /// Spark: life (base + random), random speeds, when it starts blinking and
    /// view margins.
    pub const SPARK_LIFE: u16 = 0xF0;
    pub const SPARK_LIFE_RND: u16 = 0x1F;
    pub const SPARK_VX_RND: u16 = 0x1F;
    pub const SPARK_VY_RND: u16 = 0x3F;
    pub const SPARK_BLINK: i16 = 0x14;
    pub const SPARK_MARGINS: u32 = 0x29_6254;
    /// Hut: graphics, scripts, occupant and roof (`HUT_CHILD_D` from the hut),
    /// cells it stamps on breaking.
    pub const HUT_GFX: u16 = 0x3F;
    pub const S_HUT: u32 = 0x29_4234;
    pub const S_HUT_WRECK: u32 = 0x29_4244;
    pub const HUT_OCCUPANT: u32 = 0x05_FA00;
    pub const HUT_CHILD_D: (u16, u16) = (0x28, 1);
    pub const HUT_WRECK_CELLS: u32 = 0x29_5D38;
    /// Roof: graphics, health, scripts, hit sounds, points, attacks on falling,
    /// sound and debris on crashing.
    pub const ROOF_GFX: u16 = 0x3D;
    pub const ROOF_HP: u16 = 0x14;
    pub const S_ROOF: u32 = 0x29_4254;
    pub const S_ROOF_FALL: u32 = 0x29_426A;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const ROOF_POINTS: u32 = 0x1000;
    pub const ROOF_ATTACKS: u32 = 0x29_5FBA;
    pub const CRASH_SOUND: u16 = 0x1028;
    pub const ROOF_DEBRIS: u32 = 0x29_5BD8;
    /// Rutinas.
    pub const LAMP_IDLE: u32 = 0x04_D782;
    pub const LAMP_HIT: u32 = 0x04_D7DC;
    pub const LAMP_HIT_LOOP: u32 = 0x04_D7EE;
    pub const SPARK: u32 = 0x04_D81A;
    pub const SPARK_LOOP: u32 = 0x04_D898;
    pub const HUT_LOOP: u32 = 0x04_D96A;
    pub const HUT_WRECK: u32 = 0x04_D996;
    pub const HUT_WRECK_LOOP: u32 = 0x04_D9BA;
    pub const ROOF: u32 = 0x04_D9D6;
    pub const ROOF_LOOP: u32 = 0x04_DA0A;
    pub const ROOF_FALL: u32 = 0x04_DA52;
    pub const ROOF_FALL_LOOP: u32 = 0x04_DA8C;
    pub const WAIT_CHILDREN: u32 = 0x04_F2A4;
    /// Roof of the fort: margin for removal on the left and its states.
    pub const MARGIN: u32 = 0x70;
    pub const FORT_ROOF_MARGIN: u16 = 0x28;
    pub const FORT_ROOF_LOOP: u32 = 0x04_F2FC;
    pub const FORT_ROOF_FALL: u32 = 0x04_F344;
    pub const FORT_ROOF_FALL_LOOP: u32 = 0x04_F372;
}

/// Occupant of the hut and their door (`system::hut`). Destructible scenery and
/// its rubble (`system::destructible`). Screen sweep (`system::screen_nuke`).
pub mod screen_nuke {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const ATTACKS: u32 = 0x4C;
    pub const Y_ORIGIN: u16 = 0x100;
    pub const ATTACKS_WIDE: u32 = 0x2E_CEC4;
    pub const ATTACKS_FULL: u32 = 0x2E_CD80;
    /// `lea $FFFF.w` (sign-extended): no list.
    pub const NONE: u32 = 0xFFFF_FFFF;
    /// Global signal (enemy grenades burst while it is active).
    pub const NUKE_ACTIVE: u32 = 0x10_E39E;
    pub const RUN: u32 = 0x08_65BE;
}

/// Enemy boat (`system::boat`).
pub mod boat {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const GRAVITY: u32 = 0x2E;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const FLAGS2: u32 = 0x13;
    pub const HIT: u8 = 1 << 3;
    /// Palette in use and the entity's three (normal, blinking, hit).
    pub const PAL: u32 = 0x14;
    pub const PAL_NORMAL: u32 = 0x16;
    pub const PAL_BLINK: u32 = 0x18;
    pub const PAL_HIT: u32 = 0x1A;
    pub const FAR: u32 = 0x45;
    pub const FAR_MARK: u8 = 2;
    pub const FAR_X: u16 = 0x148;
    pub const SHAPE: u32 = 0x48;
    pub const ATTACKS: u32 = 0x4C;
    pub const HITBOX: u32 = 0x60;
    pub const HP: u32 = 0x66;
    pub const TIMER: u32 = 0x72;
    pub const VARIANT: u32 = 0x98;
    pub const FRAME_COUNTER: u32 = 0x10_6F28;
    pub const BLINK_BIT: u8 = 1 << 3;
    pub const GFX: [u16; 3] = [0x1CA, 0x1D8, 0x1CB];
    pub const HP_TABLE: u32 = 0x2C_0092;
    pub const SCRIPT: u32 = 0x29_49CE;
    pub const SHAPE_A: u32 = 0x29_5454;
    pub const SHAPE_B: u32 = 0x29_54A8;
    pub const ATTR_INIT: u16 = 0x2000;
    pub const HITBOX_BODY: u32 = 0x29_6356;
    pub const VIEW_BOX: u32 = 0x29_6268;
    /// Deck published as a platform (relative to the boat).
    pub const DECK_DX: u16 = 0x12;
    pub const DECK_DY: u16 = 0x24;
    pub const DECK_W: u16 = 0x24;
    pub const SND_HIT: u16 = 0x108D;
    pub const SND_BLOW: u16 = 0x1030;
    pub const DEBRIS: [u32; 3] = [0x29_5C7A, 0x29_5C8C, 0x29_5C9E];
    /// Debris thrown off if random `& WRECK_CHANCE` gives 0.
    pub const WRECK_CHANCE: u8 = 0x3F;
    pub const BLAST_FRAMES: u16 = 8;
    pub const BLAST_ATTACKS: u32 = 0x29_61A6;
    pub const WRECK_GFX: u16 = 0x1C6;
    pub const S_WRECK: u32 = 0x29_49DE;
    pub const WRECK_PLANE: u16 = 0x10;
    /// Normal explosion (`Explosion_Std_077efe`).
    pub const EXPLOSION: u32 = 0x07_7EFE;
    pub const RUN: u32 = 0x04_F84C;
    pub const BLAST: u32 = 0x04_F954;
    pub const BLAST_LOOP: u32 = 0x04_F960;
    pub const WRECK: u32 = 0x04_F992;
    pub const WRECK_LOOP: u32 = 0x04_F9F2;
}

/// Flash of turrets and bosses (`system::muzzle_flash`).
pub mod muzzle_flash {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const ATTR: u32 = 0x38;
    pub const PARAM: u32 = 0x98;
    pub const ANGLE: u32 = 0x70;
    pub const GFX: u16 = 0x1D6;
    pub const ATTR_INIT: u16 = 0xD080;
    pub const DISTANCE: i16 = 0x14;
    pub const SCRIPT: u32 = 0x29_D7D2;
    pub const RUN: u32 = 0x03_0C58;
}

/// View of the collision map in debug mode (`system::debug_coll`).
pub mod debug_coll {
    pub const START: u32 = 0x05_EFCA;
    pub const IDLE_START: u32 = 0x05_F00A;
    pub const IDLE: u32 = 0x05_F016;
    pub const LOW_START: u32 = 0x05_F046;
    pub const LOW: u32 = 0x05_F052;
    pub const HIGH_START: u32 = 0x05_F0B0;
    pub const HIGH: u32 = 0x05_F0BC;
    pub const CURSOR: u32 = 0x05_F212;
    pub const CURSOR_LOOP: u32 = 0x05_F256;
    pub const DEBUG: u32 = 0x10_0001;
    pub const DEBUG_CURSOR: u8 = 1 << 1;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const SHRINK: [u32; 2] = [0x32, 0x33];
    pub const ATTR: u32 = 0x38;
    pub const FLIP: u32 = 0x3A;
    /// Where it goes on the fix layer and with which camera X it was painted.
    pub const AT: u32 = 0x70;
    pub const DRAWN_X: u32 = 0x74;
    pub const NOT_DRAWN: u16 = 0xFFFF;
    /// Range: screen X and Y of the first and last cell.
    pub const FIRST_X: u16 = 0x10;
    pub const FIRST_Y: u16 = 0x1E8;
    pub const LAST_X: u16 = 0x128;
    pub const LAST_Y: u16 = 0x118;
    pub const FIRST_AT: u16 = 0x7043;
    pub const NEXT_COLUMN: u16 = 5;
    /// Characters of the hexadecimal digits.
    pub const DIGITS: u32 = 0x05_F30A;
    pub const HIGH_PALETTE: u16 = 0x5000;
    pub const CAMERA_X: u32 = 0x10_6F50;
    /// Pads: held and just-pressed buttons.
    pub const PADS: [u32; 2] = [0x10_E200, 0x10_E206];
    pub const PAD: u32 = PADS[0];
    pub const HELD: u32 = 2;
    pub const PRESSED: u32 = 3;
    pub const A: u8 = 0x10;
    pub const B: u8 = 0x20;
    pub const C: u8 = 0x40;
    pub const D: u8 = 0x80;
    /// Cursor: graphics, script, margins and where it writes.
    pub const CURSOR_GFX: u16 = 0xE;
    pub const S_CURSOR: u32 = 0x05_F352;
    pub const MARGINS: u32 = 0x05_F35E;
    pub const BACK_LAYER: u8 = 1 << 6;
    pub const SHOW_AT: u16 = 0x7425;
    /// Stick {bit, field, step}: up, down, right, left.
    pub const CURSOR_MOVES: [(u8, u32, u16); 4] = [(1, Y, 1), (2, Y, 0xFFFF), (8, X, 1), (4, X, 0xFFFF)];
}

/// Areas where the soldiers do not surrender (`system::zone`).
pub mod zone {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const X1: u32 = 0x70;
    pub const Y1: u32 = 0x72;
    /// Width and height in units of 16 px.
    pub const W: u32 = 0x98;
    pub const H: u32 = 0x99;
    pub const CAMERA_X: u32 = 0x10_6F50;
    pub const CAMERA_Y: u32 = 0x10_6F54;
    pub const WORLD_Y: u16 = 0x200;
    /// Ring: header {read, write, end, count} and entries of `ENTRY_LEN` bytes
    /// {x0, y0, x1, y1}; publishes up to `MAX` per frame.
    pub const RING: u32 = 0x10_E2F2;
    pub const WRITE: u32 = 2;
    pub const COUNT: u32 = 6;
    pub const ENTRIES: u32 = 8;
    pub const ENTRY_LEN: u16 = 8;
    pub const SIZE: u16 = 0x40;
    pub const MAX: u16 = 4;
    pub const RUN: u32 = 0x08_F1D0;
}

/// Paracaidistas (`system::paratrooper`).
pub mod paratrooper {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_MASK: u16 = 0xFFE3;
    pub const PLANE: u16 = 0x14;
    pub const FLAGS2: u32 = 0x13;
    pub const CONTACT: u8 = 1 << 1;
    pub const HITBOX: u32 = 0x48;
    /// Launcher: end signal (`+$20`) and soldiers alive this frame (`+$21`).
    pub const DONE: u32 = 0x20;
    pub const ALIVE: u32 = 0x21;
    pub const TIMER: u32 = 0x70;
    pub const WALK_LEN: u32 = 0x72;
    pub const WALKS: u32 = 0x74;
    pub const ANGLE: u32 = 0x76;
    pub const SCROLL_LIMIT: u32 = 0x7E;
    pub const CHASE: u32 = 0x80;
    /// Template parameters.
    pub const COUNT: u32 = 0x98;
    pub const SCROLL_PARAM: u32 = 0x99;
    pub const APPROACH: u32 = 0x9A;
    pub const PATIENCE: u32 = 0x9B;
    pub const DELAY: u32 = 0x9C;
    pub const UNLIMITED: u8 = 0xFF;
    pub const SCROLL: u32 = 0x10_6F50;
    pub const BLOOD: u32 = 0x10_FD8F;
    pub const LEFT_EDGE: i16 = 0x10;
    pub const MIN_X: i16 = 0x20;
    pub const MAX_X: i16 = 0x120;
    pub const CENTER_X: u16 = 0xA0;
    pub const NEAR: i16 = 0x20;
    pub const BACK_DX: u16 = 0x18;
    /// Tables by difficulty (`soldier::by_difficulty`).
    pub const CADENCE: u32 = 0x2B_889A;
    pub const IDLE_TIME: u32 = 0x2B_891C;
    pub const WALK_COUNT: u32 = 0x2B_8A60;
    pub const WALK_TIME: u32 = 0x2B_89DE;
    pub const FRAG_SPEED: u32 = 0x2B_8AE2;
    pub const GFX: u16 = 0x183;
    pub const GFX_NO_BLOOD: u16 = 0x1D7;
    pub const GFX_FRAG: u16 = 0x17B;
    pub const GFX_SMOKE: u16 = 4;
    pub const ATTR_BODY: u16 = 0x4000;
    pub const ATTR_FRAG: u16 = 0xD000;
    pub const ATTR_SMOKE: u16 = 0xC000;
    pub const SND_DIE: u16 = 0x1043;
    pub const HITBOX_BODY: u32 = 0x06_6D7C;
    pub const VIEW_BOX: u32 = 0x06_6DD0;
    pub const S_DESCEND: u32 = 0x06_6DD8;
    pub const S_STAND: u32 = 0x06_6E48;
    pub const S_WALK_A: u32 = 0x06_6E8A;
    pub const S_WALK_B: u32 = 0x06_6EC4;
    pub const S_LEAVE: u32 = 0x06_6EFE;
    pub const S_DIE: u32 = 0x06_6F6E;
    pub const S_FRAG: u32 = 0x06_6FEE;
    pub const S_SMOKE: u32 = 0x06_7014;
    pub const FRAG_FLOOR: i16 = 0x1C8;
    /// Explosion type of `system::explosion` (`Explosion_Fire_077f6a`).
    pub const FRAG_BLAST: usize = 5;
    pub const PAIR_A_AT: (u16, u16) = (0xFFF8, 0x20);
    pub const PAIR_A_ANGLE: u8 = 0x40;
    pub const PAIR_B_AT: (u16, u16) = (0xFFEC, 0x1C);
    pub const PAIR_B_ANGLE: u8 = 0x50;
    /// Loose parachute (`Smoke_StdB_0788e4`).
    pub const CHUTE: u32 = 0x07_88E4;
    /// Estados.
    pub const SPAWNER_LOOP: u32 = 0x06_66F4;
    pub const SPAWNER_DONE: u32 = 0x06_67A4;
    pub const SPAWNER_DONE_LOOP: u32 = 0x06_67B0;
    pub const INIT: u32 = 0x06_67C4;
    pub const DESCEND: u32 = 0x06_6846;
    pub const LAND: u32 = 0x06_6860;
    pub const LAND_LOOP: u32 = 0x06_6878;
    pub const PICK_WALK: u32 = 0x06_6896;
    pub const WALK_A: u32 = 0x06_68D4;
    pub const WALK_A_LOOP: u32 = 0x06_68EA;
    pub const WALK_B: u32 = 0x06_695A;
    pub const WALK_B_LOOP: u32 = 0x06_6970;
    pub const LEAVE: u32 = 0x06_69C0;
    pub const LEAVE_LOOP: u32 = 0x06_69D0;
    pub const DIE: u32 = 0x06_69EA;
    pub const DIE_LOOP: u32 = 0x06_6A22;
    pub const FINISH: u32 = 0x06_6A86;
    pub const FREE: u32 = 0x06_6A8E;
    pub const FRAG_EXPLODE: u32 = 0x06_6A9C;
    pub const FRAG: u32 = 0x06_6AB8;
    pub const FRAG_LOOP: u32 = 0x06_6B22;
    pub const SMOKE: u32 = 0x06_6B6C;
    pub const SMOKE_LOOP: u32 = 0x06_6B9C;
}

/// Crouching areas (`system::crouch_zone`).
pub mod crouch_zone {
    pub const Y: u32 = 0x24;
    pub const VEL_Y: u32 = 0x2A;
    pub const FLIP: u32 = 0x3A;
    pub const TEMPLATE: u32 = 0x48;
    pub const TARGET: u32 = 0x70;
    pub const BOX: u32 = 0x74;
    /// Template parameter: 1 = appears in the air and falls.
    pub const PARAM: u32 = 0x98;
    /// In the player: bit 0 = forced to crouch.
    pub const FORCE_CROUCH: u32 = 0x88;
    pub const PLAYERS: [u32; 2] = [0x10_0440, 0x10_04E0];
    pub const PAIR_RIGHT: [u32; 2] = [0x03_9010, 0x03_9050];
    pub const PAIR_LEFT: [u32; 2] = [0x03_9030, 0x03_9070];
    /// Task that creates the right-hand pair (after the initial
    /// `move.b d0,d3`).
    pub const PAIR_RIGHT_TASK: u32 = 0x03_8F14;
    pub const PAIR_LEFT_TASK: u32 = 0x03_8F48;
    pub const S_TEMPLATE: u32 = 0x03_8FBC;
    pub const OVERLAP_BOX: u32 = 0x03_8FB4;
    pub const VIEW_BOX: u32 = 0x03_8F9E;
    pub const S_SENSOR: u32 = 0x03_8FA8;
    pub const GFX_RIGHT: u16 = 2;
    pub const GFX_LEFT: u16 = 1;
    pub const FALL_DY: u16 = 3;
    pub const FALL_VY: u16 = 0xFC00;
    pub const FALL: u32 = 0x03_90E0;
    pub const GROUND: u32 = 0x03_90F0;
}

pub mod destructible {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const GRAVITY: u32 = 0x2E;
    pub const SHRINK_Y: u32 = 0x32;
    pub const SHRINK_X: u32 = 0x33;
    pub const FACING: u32 = 0x3A;
    pub const REC_PTR: u32 = 0x3C;
    /// Bit 0 = dead, bit 3 = hit this frame.
    pub const FLAGS2: u32 = 0x13;
    pub const DEAD: u8 = 1 << 0;
    pub const HIT: u8 = 1 << 3;
    pub const CHUNK_IDX: u32 = 0x47;
    pub const ATTACKER: u32 = 0x50;
    pub const IMPACT_X: u32 = 0x54;
    pub const IMPACT_Y: u32 = 0x56;
    pub const ATTACK_CLASS: u32 = 0x58;
    /// Attack class whose piece does not inherit the speed.
    pub const NO_INHERIT: u8 = 4;
    pub const FADE: u32 = 0x59;
    pub const HP: u32 = 0x66;
    pub const MARGIN: u32 = 0x70;
    pub const TIMER: u32 = 0x72;
    pub const FRAME_COUNTER: u32 = 0x10_6F28;
    /// Wall.
    pub const WALL_GFX: u16 = 0x32;
    pub const WALL_MARGIN: u16 = 0x20;
    pub const WALL_HP: u16 = 0x3C;
    pub const WALL_POINTS: u32 = 0x10;
    pub const SND_WALL_HIT: u16 = 0x10BB;
    pub const S_WALL: u32 = 0x29_73B6;
    pub const S_WALL_HIT: u32 = 0x29_73CC;
    pub const S_WALL2: u32 = 0x29_7458;
    pub const S_WALL2_HIT: u32 = 0x29_7474;
    /// Cascotes.
    pub const CHUNK_GFX: u16 = 0x29;
    pub const CHUNK_ALT_GFX: u16 = 0xB;
    pub const CHUNK_GRAVITY: u16 = 0xFFF0;
    pub const CHUNK_VX_MASK: u16 = 0xF;
    pub const CHUNK_UP_VY_MASK: u16 = 0x1FF;
    pub const CHUNK_UP_VX_MASK: u16 = 0xFF;
    pub const CHUNK_FRAMES: u16 = 0x28;
    pub const CHUNK_FADE_AT: u16 = 0xA;
    pub const CHUNK_FADE: u8 = 0x14;
    pub const CHUNK_MARGINS: u32 = 0x29_8736;
    pub const S_CHUNK: u32 = 0x2D_E4B0;
    /// Trozos lanzados.
    pub const FLYING_GFX: u16 = 0x9E;
    pub const FLYING_ALT_GFX: u16 = 0xAD;
    pub const FLYING_VY: u16 = 0xC00;
    pub const FLYING_VX: u16 = 0x100;
    pub const FLYING_G_MASK: u16 = 0x1FF;
    pub const FLYING_G_MIN: u16 = 0x100;
    pub const FLYING_MIN_BOUNCE: i16 = 0x100;
    /// Four possible scripts (`Prop_PickRandomItemPtr_053e9c`).
    pub const ITEM_SCRIPTS: u32 = 0x29_80FC;
    pub const PRIO: u32 = 0x38;
    pub const PHASE: u32 = 0x21;
    pub const BASE_VX: u32 = 0x36;
    /// Table of hit sounds (`fort::hit_sound`).
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    /// Breakable in two phases.
    pub const BREAKABLE_MARGIN: u16 = 0x40;
    pub const BREAKABLE_HP: u16 = 0xA;
    pub const BREAKABLE_HP2: u16 = 0x1E;
    /// Attack class that breaks it with one hit.
    pub const BREAK_CLASS: u8 = 2;
    pub const SND_BREAKABLE: u16 = 0x1027;
    pub const S_BREAKABLE: u32 = 0x29_7100;
    pub const S_BREAKABLE_B: u32 = 0x29_7116;
    /// Debris (`spawner::install`) by priority.
    pub const DEBRIS_A: u32 = 0x29_8074;
    pub const DEBRIS_B: u32 = 0x29_8062;
    /// Painting commands of the wreckage: `[prio][phase]` (16 bytes per prio).
    pub const PHASE_BLITS: u32 = 0x29_7F50;
    /// Dropped item.
    pub const ITEM_GFX: u16 = 0xA;
    pub const ITEM_VX_MASK: u16 = 0x3FF;
    pub const ITEM_RUN: u32 = 0x06_DCE0;
    /// Loose animation.
    pub const ONE_SHOT_GFX: u16 = 0x6D;
    pub const S_ONE_SHOT: u32 = 0x29_712C;
    pub const COLLISION: u32 = 0x48;
    pub const ATTACKS: u32 = 0x4C;
    pub const NONE: u32 = 0xFFFF_FFFF;
    /// Large, with its ledge (`lists::ledge_start`) on top.
    pub const LARGE_GFX: u16 = 0x31;
    pub const LARGE_MARGIN: u16 = 0x10;
    pub const LARGE_HP: u16 = 0x64;
    pub const LARGE_POINTS: u32 = 0x1000;
    pub const SND_LARGE: u16 = 0x1024;
    pub const LARGE_DEBRIS: u32 = 0x29_7FE4;
    pub const S_LARGE: u32 = 0x29_7500;
    pub const S_LARGE_WRECK: u32 = 0x29_7516;
    /// Tells the ledge that the scenery is gone.
    pub const LEDGE_GONE: u32 = 0x75;
    pub const LEDGE: u32 = 0x07_7228;
    pub const LEDGE_DX: u16 = 8;
    pub const LEDGE_P0: u32 = 0x98;
    pub const LEDGE_P1: u32 = 0x99;
    pub const LEDGE_PARAMS: (u8, u8) = (0x81, 0x75);
    /// Explosive.
    pub const EXPLOSIVE_GFX: u16 = 0x30;
    pub const EXPLOSIVE_MARGIN: u16 = 0x10;
    pub const EXPLOSIVE_HP: u16 = 0x14;
    pub const EXPLOSIVE_POINTS: u32 = 0x500;
    pub const SND_EXPLOSIVE: u16 = 0x1076;
    pub const BLAST_ATTACKS: u32 = 0x29_874A;
    pub const S_EXPLOSIVE: u32 = 0x29_7526;
    pub const S_EXPLOSIVE_WRECK: u32 = 0x29_753C;
    /// Bit 1 of `FLAGS2`: the attack list has hit.
    pub const CONTACT: u8 = 1 << 1;
    /// `+$20`: signal from the flame to its base.
    pub const SHARED: u32 = 0x20;
    pub const VICTIM_HP: u32 = 0x45;
    /// Fire trap. Indestructible: health restored every frame and its child,
    /// placed `INDESTRUCTIBLE_CHILD_DX` to the right.
    pub const INDESTRUCTIBLE_GFX: u16 = 0x1AE;
    pub const INDESTRUCTIBLE_HP: u16 = 0x7FFF;
    pub const S_INDESTRUCTIBLE: u32 = 0x29_7728;
    pub const INDESTRUCTIBLE_LOOP: u32 = 0x05_39B2;
    pub const INDESTRUCTIBLE_CHILD: u32 = 0x05_39F0;
    pub const INDESTRUCTIBLE_CHILD_DX: u16 = 0x60;
    pub const INDESTRUCTIBLE_CHILD_GFX: u16 = 0x1AF;
    pub const INDESTRUCTIBLE_CHILD_PRIO: u16 = 0xF000;
    pub const S_INDESTRUCTIBLE_CHILD: u32 = 0x29_77D0;
    pub const INDESTRUCTIBLE_CHILD_LOOP: u32 = 0x05_3A18;
    /// Scripts on being hit, by the attacker's direction.
    pub const S_HIT_FROM_RIGHT: u32 = 0x29_76D2;
    pub const S_HIT_FROM_LEFT: u32 = 0x29_7668;
    /// Scripts of the child when the parent's `SHARED` changes (0 / other).
    pub const S_CHILD_SYNC_0: u32 = 0x29_7798;
    pub const S_CHILD_SYNC_1: u32 = 0x29_7750;
    /// Offset of camera 1 on this frame (`layer::CAMERAS[1]`).
    pub const CAMERA1_DX: u32 = 0x10_7FE8;
    pub const CAMERA1_DY: u32 = 0x10_7FEA;
    /// Houses: painting command of the ruin (`+$80`) and script by variant; the
    /// `None` variants already start as ruins.
    pub const HOUSE_VARIANTS: [(u32, Option<u32>); 6] = [
        (0x29_83F0, Some(0x29_754C)), (0x29_8404, Some(0x29_754C)), (0x29_8418, Some(0x29_7562)),
        (0x29_842C, None), (0x29_8440, Some(0x29_7578)), (0x29_8454, None),
    ];
    pub const WRECK_BLIT: u32 = 0x80;
    /// Scripts of the unplaced entries (`+$E6` / `+$194`).
    pub const S_HOUSE_B: u32 = 0x29_7562;
    pub const S_HOUSE_C: u32 = 0x29_7578;
    pub const HOUSE_MARGIN: u16 = 0x40;
    pub const HOUSE_HP: u16 = 0x28;
    pub const HOUSE_POINTS: u32 = 0x300;
    pub const SND_HOUSE: u16 = 0x1035;
    pub const HOUSE_LOOP: u32 = 0x05_2FD8;
    /// Fixed wreckage painted on the background when it becomes a ruin.
    pub const HOUSE_RUBBLE_CELLS: u32 = 0x29_86FC;
    pub const HOUSE_DEBRIS: [u32; 3] = [0x29_7FC0, 0x29_7FD2, 0x29_8086];
    pub const HOUSE_DEBRIS_DY: u16 = 0x10;
    /// Crouching areas of the ruin (`system::crouch_zone`): task and offset of
    /// each; they appear in the air (`PARAM` = 1).
    pub const HOUSE_CROUCH_ZONES: [(u32, u16, u16); 2] = [(0x03_8F14, 7, 0x20), (0x03_8F48, 0x30, 0x20)];
    pub const CROUCH_ZONE_PARAM: u32 = 0x98;
    /// Huts: phase (`+$21`), painting command of the ruin and script by variant
    /// (entries every `$2A` bytes from `$0530CC`).
    pub const HUT_VARIANTS: [(u8, u32, u32); 10] = [
        (0, 0x29_8468, 0x29_758E), (0, 0x29_847C, 0x29_758E), (1, 0x29_8490, 0x29_75A4), (1, 0x29_84A4, 0x29_75A4),
        (2, 0x29_84B8, 0x29_75BA), (2, 0x29_84CC, 0x29_75BA), (3, 0x29_84E0, 0x29_75D0), (3, 0x29_84F4, 0x29_75D0),
        (4, 0x29_8508, 0x29_75E6), (4, 0x29_851C, 0x29_75E6),
    ];
    pub const HUT_POINTS: u32 = 0x500;
    pub const HUT_DEBRIS_DX: u16 = 0x10;
    pub const HUT_DEBRIS: [u32; 2] = [0x29_7FF6, 0x29_8008];
    pub const HUT_LOOP: u32 = 0x05_327E;
    /// Sound on breaking by phase (`Prop_PlayBreakMusicByPhase_053e0c`; higher
    /// phases use the last one).
    pub const BREAK_SOUNDS: [u16; 5] = [0x102C, 0x102C, 0x1023, 0x1035, 0x1023];
    pub const FLAME_GFX: u16 = 0x1E4;
    pub const FLAME_ATTR: u16 = 0x4000;
    pub const FLAME_BASE_ATTR: u16 = 0xF000;
    pub const FLAME_FX_ATTR: u16 = 0x8000;
    pub const SND_FLAME: u16 = 0x1098;
    pub const FLAME_COOLDOWN: u16 = 0xC;
    pub const FLAME_MARGINS: u32 = 0x29_8740;
    /// Attack lists and the victim left in `+$50` on hitting.
    pub const FLAME_ATTACKS: [(u32, u32); 3] =
        [(0x29_8896, 0xFFFF_FFFF), (0x29_87EE, 0x10_0440), (0x29_8842, 0x10_04E0)];
    pub const S_FLAME: u32 = 0x29_77E0;
    pub const S_FLAME_BASE: u32 = 0x29_7856;
    pub const S_FLAME_FX: u32 = 0x29_78CC;
    pub const BURN_VY: u16 = 0x1000;
    pub const BURN_FRAMES: u16 = 0x19;
    pub const BURN_SMOKE_GFX: u16 = 2;
    pub const BURN_SMOKE_DY: u16 = 0x10;
    pub const S_BURN_SMOKE: u32 = 0x29_7922;
    /// Cartel.
    pub const SIGN_GFX: u16 = 0x33;
    pub const SIGN_MARGIN: u16 = 0x20;
    pub const SIGN_POINTS: u32 = 0x500;
    pub const SND_SIGN: u16 = 0x1029;
    pub const S_SIGN: u32 = 0x29_7174;
    pub const S_SIGN_FALL: u32 = 0x29_718A;
    pub const S_SIGN_WRECK: u32 = 0x29_71EE;
    // Rutinas.
    pub const BREAKABLE_LOOP: u32 = 0x05_2808;
    pub const ONE_SHOT_LOOP: u32 = 0x05_28EA;
    pub const SIGN_LOOP: u32 = 0x05_2946;
    pub const SIGN_BROKEN: u32 = 0x05_2986;
    pub const SIGN_BROKEN_LOOP: u32 = 0x05_29A2;
    pub const SIGN_WRECK: u32 = 0x05_29CA;
    pub const SIGN_WRECK_LOOP: u32 = 0x05_29E2;
    pub const ITEM_DROP: u32 = 0x05_3768;
    pub const LARGE_LOOP: u32 = 0x05_2BF8;
    pub const LARGE_WRECK: u32 = 0x05_2CA0;
    pub const LARGE_WRECK_LOOP: u32 = 0x05_2CCC;
    pub const EXPLOSIVE_LOOP: u32 = 0x05_2D2E;
    pub const EXPLOSIVE_WRECK: u32 = 0x05_2DCE;
    pub const EXPLOSIVE_WRECK_LOOP: u32 = 0x05_2E02;
    pub const FLYING: u32 = 0x05_3894;
    pub const FLAME_LOOP: u32 = 0x05_3A86;
    pub const FLAME_BASE: u32 = 0x05_3B9E;
    pub const FLAME_BASE_LOOP: u32 = 0x05_3BD2;
    pub const FLAME_HIT_FX: u32 = 0x05_3BFE;
    pub const FLAME_FX_LOOP: u32 = 0x05_3C2C;
    pub const FLAME_HIT: u32 = 0x05_3C44;
    pub const FLAME_HIT_WAIT: u32 = 0x05_3C5C;
    pub const BURN: u32 = 0x05_3C64;
    pub const BURN_LOOP: u32 = 0x05_3CA4;
    pub const BURN_SMOKE: u32 = 0x05_3CF2;
    pub const BURN_SMOKE_LOOP: u32 = 0x05_3D14;
    pub const WALL_LOOP: u32 = 0x05_2A6A;
    pub const WALL_STAGE2: u32 = 0x05_2AF4;
    pub const WALL_STAGE2_LOOP: u32 = 0x05_2B0C;
    pub const CHUNK: u32 = 0x05_37EA;
    pub const CHUNK_LOOP: u32 = 0x05_3840;
    pub const FLYING_LOOP: u32 = 0x05_3914;
    pub const SMALL_EXPLOSION: u32 = 0x07_7E10;
    /// Two-phase tower of mission 4 (`Prop_Tower_053306`): graphic, margin,
    /// health of each phase, contact box, event list (with the byte that stops
    /// it) and, by phase, script, sound, debris and next routine.
    pub const TOWER_GFX: u16 = 0x36;
    pub const TOWER_MARGIN: u16 = 0x40;
    pub const TOWER_HP: u16 = 0x64;
    pub const TOWER_CONTACT: u32 = 0x29_88EA;
    pub const CONTACT_BOX: u32 = 0x60;
    pub const TOWER_EVENTS: u32 = 0x0E_A3FA;
    pub const TOWER_EVENTS_FLAG: u16 = 0x74;
    pub const TOWER_STOP: u32 = 0x74;
    pub const TOWER_SCRIPTS: [u32; 3] = [0x29_75FC, 0x29_7612, 0x29_7622];
    pub const TOWER_SOUNDS: [u16; 2] = [0x1023, 0x1030];
    pub const TOWER_DEBRIS: [&[u32]; 2] = [&[0x29_801A, 0x29_802C], &[0x29_801A, 0x29_802C, 0x29_80D8]];
    /// Paintings of phase 2 and of the ruin.
    pub const TOWER_BLITS: [u32; 2] = [0x29_8530, 0x29_8544];
    pub const TOWER_POINTS: u32 = 0x2000;
    pub const TOWER_LOOP: u32 = 0x05_335C;
    pub const TOWER_STAGE2: u32 = 0x05_33DA;
    pub const TOWER_STAGE2_LOOP: u32 = 0x05_33FE;
    pub const TOWER_WRECK: u32 = 0x05_3482;
    pub const TOWER_WRECK_LOOP: u32 = 0x05_34BA;
    /// Global mark the tower clears on each pass.
    pub const CHILD_FLAG: u32 = 0x10_E39A;
    /// Scenery that breaks at the first hit (`TaskHandler_083be2` /
    /// `TaskHandler_083c02`): graphics, attribute, margin, scripts (the second
    /// with odd `PHASE`), X from which it does not animate, sound, debris and
    /// loop.
    pub const ONE_HIT_GFX: [u16; 2] = [0x166, 0xAA];
    pub const ATTR: u32 = 0x38;
    pub const ONE_HIT_ATTR: u16 = 0xC000;
    pub const ONE_HIT_INIT: [u32; 2] = [0x98, 0x99];
    pub const ONE_HIT_MARGIN: u16 = 0x20;
    pub const ONE_HIT_SCRIPTS: [u32; 2] = [0x2E_6EFC, 0x2E_6F12];
    pub const ONE_HIT_MAX_X: i16 = 0x140;
    pub const ONE_HIT_SOUND: u16 = 0x10A6;
    pub const ONE_HIT_DEBRIS: u32 = 0x2E_9A0C;
    pub const ONE_HIT_LOOP: u32 = 0x08_3C46;
}

/// Vehicle crew (`system::crew`).
pub mod crew {
    pub const X: u32 = 0x22;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const FLAGS_12: u32 = 0x12;
    pub const BIT_12_1: u8 = 1 << 1;
    /// Bit 3 of `+$13`: dying (set by `soldier::check_death`).
    pub const FLAGS_13: u32 = 0x13;
    pub const DYING: u8 = 1 << 3;
    /// `+$20` = dead, `+$21` = surrendered / taunt signal (in the vehicle).
    pub const DEAD: u32 = 0x20;
    pub const GONE: u32 = 0x21;
    pub const TAUNTING: u8 = 1;
    pub const TAUNT_DONE: u8 = 2;
    pub const SHOWN: u32 = 0x44;
    pub const FADE: u32 = 0x59;
    pub const VISIBLE: u32 = 0x66;
    /// Word: nonzero in template 127 (attached to the vehicle).
    pub const LINKED: u32 = 0x70;
    /// Group command (1/2 = taunt, 2 = the driver turns round).
    pub const CMD: u32 = 0x72;
    pub const CMD_TURN: u16 = 2;
    pub const FADE_TIMER: u32 = 0x74;
    pub const FADE_FRAMES: u16 = 0x14;
    /// Tells the vehicle that the crew has fallen.
    pub const VEHICLE_ALERT: u32 = 0x80;
    pub const DRIVER_DX: u16 = 0x40;
    pub const CAPTOR_DX: u16 = 0x20;
    pub const GFX: u16 = 0xE;
    pub const CAPTOR_GFX: u16 = 0x2E;
    pub const HOSTAGE_GFX: u16 = 8;
    pub const ATTR_INIT: u16 = 0x8000;
    pub const ATTR_MASK: u16 = 0xFFE3;
    pub const ATTR_BITS: u16 = 0xC;
    pub const MARGINS: u32 = 0x2D_F594;
    pub const CAPTOR_MARGINS: u32 = 0x2D_F59C;
    /// Four possible commands (words).
    pub const COMMANDS: u32 = 0x2D_F4EA;
    pub const SND_DEATH: u16 = 0x109F;
    // Guiones.
    pub const S_GUNNER: u32 = 0x2D_F4F2;
    pub const S_DRIVER: u32 = 0x29_C36A;
    pub const S_DRIVER_TURN: u32 = 0x29_C39E;
    pub const S_HOSTAGE: u32 = 0x29_C4DA;
    pub const S_CAPTOR: u32 = 0x29_C3C4;
    pub const S_TAUNT_1: u32 = 0x29_C48C;
    pub const S_TAUNT_2: u32 = 0x29_C3F8;
    pub const S_TO_HUT: u32 = 0x29_BD40;
    // Rutinas.
    pub const GROUP_LOOP: u32 = 0x07_9F1A;
    pub const GUNNER: u32 = 0x07_9F48;
    pub const GUNNER_RUN: u32 = 0x07_9F6A;
    pub const GUNNER_LOOP: u32 = 0x07_9F98;
    pub const DRIVER: u32 = 0x07_9FE8;
    pub const DRIVER_RUN: u32 = 0x07_A00A;
    pub const DRIVER_IDLE: u32 = 0x07_A02A;
    pub const DRIVER_IDLE_LOOP: u32 = 0x07_A03C;
    pub const DRIVER_TURN: u32 = 0x07_A0B8;
    pub const DRIVER_TURN_LOOP: u32 = 0x07_A0CA;
    pub const HOSTAGE: u32 = 0x07_A132;
    pub const HOSTAGE_LOOP: u32 = 0x07_A14E;
    pub const CAPTOR: u32 = 0x07_A19E;
    pub const CAPTOR_RUN: u32 = 0x07_A1C0;
    pub const CAPTOR_IDLE: u32 = 0x07_A1F4;
    pub const CAPTOR_LOOP: u32 = 0x07_A220;
    pub const CAPTOR_TAUNT: u32 = 0x07_A27C;
    pub const CAPTOR_TAUNT_LOOP: u32 = 0x07_A2C2;
    pub const TO_HUT_LOOP: u32 = 0x07_A31E;
    pub const CAPTOR_DEATH: u32 = 0x07_A338;
    pub const FADE_OUT: u32 = 0x07_A36E;
    pub const FADE_LOOP: u32 = 0x07_A384;
    /// `JmpToScheduler_07a3e6` (`jmp $518`).
    pub const FREE: u32 = 0x07_A3E6;
    pub const CAPTOR_GONE: u32 = 0x07_A3EE;
    /// Flees as a soldier (`soldier::spawn_variant(4)`).
    pub const FLEE: u32 = 0x05_8FC2;
    pub const HUT_OCCUPANT: u32 = 0x05_FA00;
}

pub mod hut {
    pub const X: u32 = 0x22;
    pub const ATTR: u32 = 0x38;
    pub const SHRINK_Y: u32 = 0x32;
    pub const SHRINK_X: u32 = 0x33;
    pub const HP: u32 = 0x66;
    pub const HP_INIT: u16 = 0x10;
    /// State of the occupant checked by the door: `OUT` = has come out, `HIT` =
    /// has been hit.
    pub const STATE: u32 = 0x20;
    pub const STATE_OUT: u8 = 0x80;
    pub const STATE_HIT: u8 = 0xFF;
    /// `$FF` = the door has broken or disappeared (set by the door in the
    /// occupant).
    pub const DOOR_GONE: u32 = 0x21;
    pub const GONE: u8 = 0xFF;
    /// Door: script wait and another script byte set to 0.
    pub const WAIT: u32 = 0x46;
    pub const WAIT_OPEN: u8 = 2;
    pub const SCRIPT_FLAG: u32 = 0x44;
    /// The occupant comes out when a player is within this distance on their
    /// left.
    pub const NEAR_DX: i16 = 0xA0;
    pub const PLAYERS: [u32; 2] = super::PLAYER_ENTITY;
    /// Out of view margins.
    pub const MARGINS: u32 = 0x2C_168E;
    /// Graphics and scripts.
    pub const OCC_GFX: u16 = 0xE;
    pub const OCC_ATTR_UP: u16 = 2;
    pub const S_OCC_IDLE: u32 = 0x2C_0F20;
    pub const S_OCC_EMERGE: u32 = 0x2C_0F9C;
    pub const S_OCC_OUT: u32 = 0x2C_10D8;
    pub const DOOR_GFX: u16 = 0x19;
    pub const S_DOOR: u32 = 0x2C_14CC;
    pub const S_DOOR_OPEN: u32 = 0x2C_14E2;
    pub const S_DOOR_BREAK: u32 = 0x2C_1546;
    /// Sounds: the occupant's (it is cut) and the door's on breaking.
    pub const SND_LOOP: u16 = 0x10AE;
    pub const SND_BREAK: u16 = 0x108E;
    /// On coming out with the door broken it becomes a soldier and leaves a
    /// ground effect; the broken door leaves an explosion `BREAK_DX` to the
    /// left.
    pub const SOLDIER: u32 = 0x05_8F82;
    pub const GROUND_FX: u32 = 0x07_76E2;
    pub const EXPLOSION: u32 = 0x07_7EFE;
    pub const BREAK_DX: u16 = 0x10;
    /// Rutinas.
    pub const OCC_IDLE: u32 = 0x05_FA56;
    pub const OCC_EMERGE: u32 = 0x05_FAA6;
    pub const OCC_EMERGE_LOOP: u32 = 0x05_FABE;
    pub const OCC_OUT: u32 = 0x05_FB24;
    pub const OCC_OUT_LOOP: u32 = 0x05_FB3C;
    pub const OCC_WAIT: u32 = 0x05_FB88;
    pub const OCC_WAIT_LOOP: u32 = 0x05_FB8E;
    pub const DOOR: u32 = 0x05_FBA0;
    pub const DOOR_IDLE: u32 = 0x05_FBE6;
    pub const DOOR_OPEN: u32 = 0x05_FC26;
    pub const DOOR_OPEN_LOOP: u32 = 0x05_FC38;
    pub const DOOR_BREAK: u32 = 0x05_FC78;
    pub const DOOR_BREAK_LOOP: u32 = 0x05_FCA8;
    pub const DOOR_FREE: u32 = 0x05_FCE6;
    pub const DOOR_FREE_LOOP: u32 = 0x05_FD00;
}

/// Floating barrel and its water mine (`system::barrel`).
pub mod barrel {
    pub const OWNER: u32 = 0x0C;
    pub const FLAGS_12: u32 = 0x12;
    /// `+$12` bit 6: drawn behind (cleared on bursting).
    pub const BEHIND: u8 = 1 << 6;
    pub const FLAGS_13: u32 = 0x13;
    pub const HIT_FLASH: u8 = 1 << 3;
    pub const ATTACK_HIT: u8 = 1 << 1;
    /// Sprite words swapped on even frames.
    pub const SPRITE_A: u32 = 0x16;
    pub const SPRITE_B: u32 = 0x18;
    pub const SPRITE_C: u32 = 0x14;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_INIT: u16 = 0x8000;
    pub const FACING: u32 = 0x3A;
    pub const HITBOX: u32 = 0x48;
    pub const ATTACKS: u32 = 0x4C;
    /// Whoever hit it (the barrel's and the splinter's speed come from theirs).
    pub const ATTACKER: u32 = 0x50;
    pub const HP: u32 = 0x66;
    pub const TARGET: u32 = 0x70;
    pub const COUNT: u32 = 0x74;
    /// Mine: height of the wave from its rest position.
    pub const WAVE: u32 = 0x76;
    pub const WAVE_INIT: u16 = 0xF400;
    pub const WAVE_ARMED: i16 = 0x600;
    /// Script parameters: turns before sinking, gravity (`& 7`) and range in
    /// steps of 16 px.
    pub const TURNS: u32 = 0x98;
    pub const SINK: u32 = 0x99;
    pub const RANGE: u32 = 0x9B;
    pub const RANGE_STEP: u16 = 0x10;
    pub const GFX: u16 = 0x179;
    pub const MINE_GFX: u16 = 0x1DA;
    pub const FRAME_COUNTER: u32 = 0x10_6F28;
    /// Water cell (the one left by `d7` when on it).
    pub const WATER: u8 = 0x41;
    /// Off screen margins (barrel; mine and splinter).
    pub const MARGINS: u32 = 0x2C_7998;
    pub const MARGINS_SMALL: u32 = 0x2C_79A2;
    /// Player detection boxes (near / too near).
    pub const NEAR_BOX: u32 = 0x2C_79AC;
    pub const CLOSE_BOX: u32 = 0x2C_79B6;
    /// Guiones.
    pub const SCRIPT_WAIT: u32 = 0x2C_756C;
    pub const SCRIPT_IDLE: u32 = 0x2C_75E6;
    pub const SCRIPT_SUBMERGE: u32 = 0x2C_7626;
    pub const SCRIPT_SURFACE: u32 = 0x2C_765C;
    pub const SCRIPT_DRIFT: u32 = 0x2C_7688;
    pub const SCRIPT_POP: u32 = 0x2C_76E8;
    pub const SCRIPT_SETTLE: u32 = 0x2C_7744;
    pub const SCRIPT_MINE: u32 = 0x2C_7798;
    pub const SCRIPT_ARMED: u32 = 0x2C_77A8;
    pub const SCRIPT_SHARD: u32 = 0x2C_77E6;
    /// Mine: attacks, hit box, HP and speed by difficulty.
    pub const MINE_ATTACKS: u32 = 0x2C_784C;
    pub const MINE_HITBOX: u32 = 0x2C_7944;
    pub const MINE_HP: u16 = 0x64;
    pub const MINE_SPEED: u32 = 0x2B_DB84;
    pub const MINE_DX: u16 = 0x18;
    pub const MINE_DY: u16 = 0x24;
    /// Velocidades.
    pub const SUBMERGE_VEL_Y: u16 = 0x0A00;
    pub const SUBMERGE_ACC_Y: u16 = 0xFF80;
    pub const SINK_STEP: u16 = 8;
    pub const BOB_ACC_Y: u16 = 0xFFD0;
    pub const SHARD_VEL_Y: u16 = 0x0700;
    pub const SHARD_ACC_Y: u16 = 0xFF80;
    pub const SHARD_VEL_X: u16 = 0x0800;
    /// The smoke/splash it releases, slightly lower.
    pub const SMOKE: u32 = 0x07_88C0;
    pub const SMOKE_DY: u16 = 8;
    pub const EXPLOSION: u32 = 0x07_7F6A;
    /// Sonidos.
    pub const SND_SPLASH: u16 = 0x1052;
    pub const SND_POP: u16 = 0x103E;
    pub const SND_HIT: u16 = 0x108D;
    pub const SND_BLAST: u16 = 0x1022;
    /// Rutinas.
    pub const LOOP: u32 = 0x06_5F7A;
    pub const IDLE: u32 = 0x06_5FBA;
    pub const IDLE_LOOP: u32 = 0x06_5FD2;
    pub const SUBMERGE: u32 = 0x06_600E;
    pub const SUBMERGE_LOOP: u32 = 0x06_606E;
    pub const SURFACE: u32 = 0x06_60CC;
    pub const SURFACE_LOOP: u32 = 0x06_60EC;
    pub const DRIFT: u32 = 0x06_6174;
    pub const DRIFT_LOOP: u32 = 0x06_6186;
    pub const SPLASH: u32 = 0x06_61D8;
    pub const SPLASH_LOOP: u32 = 0x06_621A;
    pub const POP: u32 = 0x06_6228;
    pub const BOB_LOOP: u32 = 0x06_626A;
    pub const SETTLE: u32 = 0x06_62A4;
    pub const SETTLE_LOOP: u32 = 0x06_630C;
    pub const BOB: u32 = 0x06_6258;
    pub const MINE: u32 = 0x06_637A;
    pub const MINE_LOOP: u32 = 0x06_6400;
    pub const ARMED: u32 = 0x06_6490;
    pub const ARMED_LOOP: u32 = 0x06_64A2;
    pub const SHARD: u32 = 0x06_6528;
    pub const SHARD_LOOP: u32 = 0x06_6574;
}

/// Smokes and splashes (`system::smoke`).
pub mod smoke {
    pub const FLAGS_12: u32 = 0x12;
    pub const BEHIND: u8 = 1 << 6;
    pub const X: u32 = 0x22;
    pub const SCALE: [u32; 2] = [0x32, 0x33];
    pub const HITBOX: u32 = 0x48;
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    pub const MARGINS: u32 = 0x70;
    /// Variants: graphics, script, margins and whether it goes behind, at full
    /// scale and flipped at random.
    pub const KINDS: [(u16, u32, u32, bool); 7] = [
        (0x0C, 0x2D_ED26, 0x2D_F238, false),
        (0x0C, 0x2D_E7C2, 0x2D_F238, true),
        (0x0C, 0x2D_E7C2, 0x2D_F238, false),
        (0x139, 0x2D_E7C2, 0x2D_F238, true),
        (0x0C, 0x2D_E93E, 0x2D_F242, true),
        (0x0C, 0x2D_EABA, 0x2D_F238, true),
        (0x0C, 0x2D_EC0C, 0x2D_F242, true),
    ];
    pub const SMALL: usize = 0;
    pub const STD: usize = 1;
    pub const PLAIN: usize = 2;
    pub const BIG: usize = 3;
    /// Column: graphics, script and margins.
    pub const COLUMN: (u16, u32, u32) = (0x10, 0x2D_EEA2, 0x2D_F24C);
    /// Groups of large smoke: X offsets of the sisters.
    pub const RING_40: [u16; 4] = [0x20, 0xFFE0, 0x10, 0xFFF0];
    pub const RING_20: [u16; 2] = [0x10, 0xFFF0];
    /// Rutinas.
    pub const BIG_ENTRY: u32 = 0x07_8908;
    pub const LOOP: u32 = 0x07_89CA;
    pub const COLUMN_LOOP: u32 = 0x07_8A42;
}

/// Tower, bunker and bridge of mission 1 (`system::tower`).
pub mod tower {
    pub const OWNER: u32 = 0x0C;
    pub const FLAGS_13: u32 = 0x13;
    pub const HIT_FLASH: u8 = 1 << 3;
    /// `+$20` = state already painted; `+$21` = state (bits of the broken
    /// pieces; `$FF` = finished).
    pub const DRAWN: u32 = 0x20;
    pub const STATE: u32 = 0x21;
    pub const GONE: u8 = 0xFF;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const SCALE: [u32; 2] = [0x32, 0x33];
    pub const FACING: u32 = 0x3A;
    pub const RECORD: u32 = 0x3C;
    pub const HITBOX: u32 = 0x48;
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    pub const HP: u32 = 0x66;
    pub const HP_INIT: u16 = 0x3C;
    pub const HP_DAMAGED: i16 = 0x1E;
    pub const MARGIN: u32 = 0x70;
    /// State painted by the bunker (set by its occupant).
    pub const WANTED: u32 = 0x74;
    /// Flag of the event list (`$FF` = over).
    pub const WATCH_FLAG: u16 = 0x75;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const SND_BREAK: u16 = 0x1030;
    pub const SND_CRUMBLE: u16 = 0x1028;
    pub const SND_PILLAR: u16 = 0x102F;
    pub const POINTS: u32 = 0x1000;
    pub const BRIDGE_POINTS: u32 = 0x5000;
    /// Tower: finished state and paintings by state.
    pub const TOWER_DONE: u8 = 0x12;
    pub const TOWER_BLITS: [(u8, u32); 5] =
        [(0x10, 0x29_557E), (0x11, 0x29_5592), (0x12, 0x29_55A6), (0x01, 0x29_55BA), (0x02, 0x29_55CE)];
    pub const BUNKER_BLITS: [(u8, u32); 3] = [(0x10, 0x29_5646), (0x01, 0x29_565A), (0x11, 0x29_566E)];
    /// Tower: roof, upper part and base (with their offsets).
    pub const ROOF: (u32, u16, u16) = (0x04_F2C2, 0x5C, 0x22);
    pub const TOP: u32 = 0x04_DB72;
    pub const BASE: (u32, u16, u16) = (0x04_DCE6, 0x80, 0x30);
    /// Upper part.
    pub const TOP_WATCH: u32 = 0x0E_92B2;
    pub const TOP_MARGIN: u16 = 0x50;
    pub const TOP_SCRIPT: u32 = 0x29_4446;
    pub const TOP_DX: u16 = 0x10;
    pub const TOP_BIT: u8 = 0x10;
    pub const TOP_GONE: u8 = 0xF0;
    pub const TOP_WRECK_BLITS: [u32; 2] = [0x29_556A, 0x29_55E2];
    /// Pieces: debris launchers and the large explosion (with its offset).
    pub const DEBRIS_A: u32 = 0x29_5B5A;
    pub const DEBRIS_B: u32 = 0x29_5B6C;
    pub const BLAST: u32 = 0x29_5CB0;
    pub const TOP_BLAST: (u16, u16) = (0x20, 0x30);
    /// Flag of the tower.
    pub const FLAG_GFX: u16 = 0x40;
    pub const FLAG_SCRIPT: u32 = 0x29_440A;
    /// Base: its soldier, script, the crack at half health and the ruin.
    pub const BASE_SOLDIER: (u32, u16, u16) = (0x05_F384, 0x29, 0x09);
    pub const BASE_SCRIPT: u32 = 0x29_445C;
    pub const BASE_DEBRIS: u32 = 0x29_5BA2;
    pub const BASE_DEBRIS_B: u32 = 0x29_5BB4;
    pub const BASE_CRACK_BLIT: u32 = 0x29_55F6;
    pub const BASE_WRECK_BLIT: u32 = 0x29_560A;
    pub const BASE_BLAST: (u16, u16) = (0xFFE0, 0x30);
    pub const BASE_GONE: u8 = 0x0F;
    /// Bunker.
    pub const BUNKER_WATCH: u32 = 0x0E_92EA;
    pub const BUNKER_MARGIN: u16 = 0x70;
    pub const BUNKER_SCRIPT: u32 = 0x29_4472;
    pub const BUNKER_BLAST: (u16, u16) = (0x20, 0x20);
    pub const BUNKER_WRECK_BLITS: (u32, u32) = (0x29_561E, 0x29_5632);
    /// Bridge and its pillars.
    pub const PILLAR: u32 = 0x04_E12C;
    pub const PILLAR_DX: u16 = 0xD0;
    pub const BRIDGE_MARGIN: u16 = 0x60;
    pub const BRIDGE_WATCH: u32 = 0x0E_9310;
    pub const BRIDGE_FALL: u8 = 0x11;
    pub const BRIDGE_DEBRIS: [u32; 3] = [0x29_5BEA, 0x29_5BFC, 0x29_5CC2];
    pub const BRIDGE_FALL_BLITS: [u32; 2] = [0x29_56AA, 0x29_56E6];
    pub const COLLAPSE_SCRIPT: u32 = 0x29_4488;
    pub const COLLAPSE_DEBRIS: [u32; 3] = [0x29_5C0E, 0x29_5C20, 0x29_5CC2];
    pub const COLLAPSE_BLITS: [u32; 4] = [0x29_56BE, 0x29_56FA, 0x29_5722, 0x29_574A];
    pub const PILLAR_SOLDIER: u32 = 0x05_F38A;
    pub const PILLAR_SOLDIER_AT: [(u16, u16); 2] = [(0x2B, 0xFFE9), (0xFFEC, 0xFFE9)];
    pub const PILLAR_MARGIN: u16 = 0x70;
    pub const PILLAR_SCRIPT: u32 = 0x29_449E;
    pub const PILLAR_DEBRIS: [u32; 2] = [0x29_5B7E, 0x29_5B90];
    pub const PILLAR_DEBRIS_DY: u16 = 0xFFE0;
    pub const PILLAR_BLAST_DX: u16 = 0x20;
    pub const PILLAR_BITS: [u8; 2] = [0x10, 0x01];
    /// Paintings of the nest by side, and the fixed pair.
    pub const NEST_BLITS: [[u32; 2]; 2] = [[0x29_5696, 0x29_570E], [0x29_56D2, 0x29_5736]];
    pub const NEST_PAIR: [u32; 2] = [0x29_575E, 0x29_5772];
    /// Rutinas.
    pub const WAIT_CHILDREN: u32 = 0x04_F2A4;
    pub const TOWER_LOOP: u32 = 0x04_DB36;
    pub const TOP_LOOP: u32 = 0x04_DBAC;
    pub const TOP_WRECK: u32 = 0x04_DC4A;
    pub const TOP_WRECK_LOOP: u32 = 0x04_DC88;
    pub const FLAG_LOOP: u32 = 0x04_DCC4;
    pub const BASE_LOOP: u32 = 0x04_DD2E;
    pub const BASE_WRECK: u32 = 0x04_DDEC;
    pub const BASE_WRECK_LOOP: u32 = 0x04_DE32;
    pub const BUNKER_LOOP: u32 = 0x04_DE8A;
    pub const BUNKER_WRECK: u32 = 0x04_DF30;
    pub const BUNKER_WRECK_LOOP: u32 = 0x04_DF72;
    pub const BRIDGE_LOOP: u32 = 0x04_DFF6;
    pub const COLLAPSE: u32 = 0x04_E05E;
    pub const COLLAPSE_LOOP: u32 = 0x04_E076;
    pub const PILLAR_LOOP: u32 = 0x04_E188;
    /// Nest (the one that releases the swarm): graphic, margin, health, script,
    /// its critter generator (and where it goes), how far it waits still, the
    /// launchers on breaking, the points, the ruin part and its script.
    pub const NEST_GFX: u16 = 0x40;
    pub const NEST_MARGIN: u16 = 0x70;
    pub const NEST_HP: u16 = 0x12C;
    pub const NEST_SCRIPT: u32 = 0x29_441A;
    pub const NEST_SWARM: (u32, u16, u16) = (0x08_E738, 0x98, 0x38);
    pub const NEST_WAKE_X: i16 = 0x110;
    pub const NEST_DEBRIS: [u32; 3] = [0x29_5C56, 0x29_5C68, 0x29_5CE6];
    pub const NEST_POINTS: u32 = 0x3000;
    pub const NEST_WRECK_CELLS: u32 = 0x29_5D78;
    pub const NEST_WRECK_SCRIPT: u32 = 0x29_4430;
    /// Shed: roof, margin, health (half the normal), script, launchers on
    /// breaking (with their offset) and its paintings.
    pub const SHED_ROOF: (u32, u16, u16) = (0x04_F2C2, 0x40, 0x49);
    pub const SHED_MARGIN: u16 = 0x70;
    pub const SHED_HP: u16 = HP_INIT >> 1;
    pub const SHED_SCRIPT: u32 = 0x29_44B4;
    pub const SHED_DEBRIS: [u32; 2] = [0x29_5BA2, 0x29_5CB0];
    pub const SHED_DEBRIS_AT: (u16, u16) = (0x20, 0x30);
    pub const SHED_DAMAGED_BLIT: u32 = 0x29_5786;
    pub const SHED_WRECK_BLIT: u32 = 0x29_579A;
    /// `FLAGS_13` bit 0: dead (cleared so that the shed stands a second round
    /// of hits).
    pub const DEAD: u8 = 1 << 0;
    pub const NEST_WAIT: u32 = 0x04_E298;
    pub const NEST_LOOP: u32 = 0x04_E2B6;
    pub const NEST_WRECK: u32 = 0x04_E32C;
    pub const NEST_WRECK_LOOP: u32 = 0x04_E36E;
    pub const SHED_LOOP: u32 = 0x04_E3D2;
    pub const SHED_DAMAGED: u32 = 0x04_E450;
    pub const SHED_DAMAGED_LOOP: u32 = 0x04_E474;
    /// `jmp $518` (removal) called by the ruin of the shed, and where it would
    /// go on if it returned.
    pub const FREE_OR_RTS: u32 = 0x04_E50A;
    pub const SHED_DAMAGED_AFTER_FREE: u32 = 0x04_E502;
}

/// Soldier of the tower and of the bridge pillars (`system::tower_soldier`).
pub mod tower_soldier {
    pub const OWNER: u32 = 0x0C;
    pub const FLAGS_13: u32 = 0x13;
    pub const HIT_FLASH: u8 = 1 << 3;
    pub const ATTACK_HIT: u8 = 1 << 1;
    /// `+$20` = `ARMED` if he fires grenades from the start.
    pub const MODE: u32 = 0x20;
    pub const ARMED: u8 = 0x88;
    /// `+$21`: signal from the grenade (`RELOAD`) or from the broken piece
    /// (`GONE`).
    pub const STATE: u32 = 0x21;
    pub const GONE: u8 = 0xFF;
    pub const RELOAD: u8 = 0xEE;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const SCALE: [u32; 2] = [0x32, 0x33];
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const ATTACKS: u32 = 0x4C;
    pub const NO_ATTACKS: u32 = 0xFFFF_FFFF;
    /// `+$70` = `GONE` once he has fallen; `+$71` = wait between grenades.
    pub const DOWN: u32 = 0x70;
    pub const COOLDOWN: u32 = 0x71;
    pub const COOLDOWN_INIT: u8 = 0x1E;
    pub const GFX: u16 = 0x27;
    pub const GRENADE_GFX: u16 = 0x1D;
    pub const ATTR_INIT: u16 = 0x4001;
    pub const ATTR_FALL: u16 = 0xD000;
    pub const ATTR_FLEE: u16 = 0x8000;
    /// Starts watching on coming on screen.
    pub const WAKE_X: i16 = 0x160;
    pub const SCRIPT_IDLE: u32 = 0x2C_0BE2;
    pub const SCRIPT_DIE: u32 = 0x2C_0C5E;
    pub const SCRIPT_FALL: u32 = 0x2C_0CC4;
    pub const SCRIPT_FLEE: u32 = 0x2C_0C98;
    pub const SCRIPT_B: u32 = 0x2C_0DAA;
    pub const SCRIPT_GRENADE: u32 = 0x2C_09AC;
    pub const SCRIPT_BURST: u32 = 0x29_B744;
    pub const SCRIPT_MUZZLE: u32 = 0x2C_0A3A;
    pub const SCRIPT_SHELL: u32 = 0x2C_0BB6;
    pub const DIE_ATTACKS: u32 = 0x2C_0DBA;
    pub const DIE_ACC_Y: u16 = 0xFF40;
    /// Player detection boxes (facing right / left).
    pub const SIGHT: [u32; 2] = [0x2C_0EF2, 0x2C_0EFC];
    /// Off screen margins: soldier, grenade and partner.
    pub const MARGINS: u32 = 0x2C_0EDE;
    pub const MARGINS_SHOT: u32 = 0x2C_0ED4;
    pub const MARGINS_B: u32 = 0x2C_0EE8;
    /// Flight: sound, cells painted and the column of smoke.
    pub const SND_FLEE: u16 = 0x1053;
    pub const FLEE_CELLS: u32 = 0x2C_0F06;
    pub const SMOKE_COLUMN: u32 = 0x07_89F0;
    /// Platform trail while falling.
    pub const TRAIL: (u16, u16, u16) = (0xFFE0, 0x10, 0x40);
    /// Grenade: where it appears, its speed and that of the burst.
    pub const GRENADE_DX: [u16; 2] = [0x4A, 0xFFC4];
    pub const GRENADE_DY: u16 = 0x30;
    pub const GRENADE_VEL_Y: u16 = 0xFF80;
    pub const BURST_VEL_X: u16 = 0xFE00;
    pub const MUZZLE_DX: u16 = 0x18;
    pub const MUZZLE_DY: u16 = 0x10;
    pub const NEAR: (i16, i16) = (0x0A, 0x30);
    /// When the soldier falls, the grenade becomes a normal soldier with a
    /// flash.
    pub const TO_SOLDIER: u32 = 0x05_8F82;
    pub const FLASH: u32 = 0x07_76E2;
    /// Rutinas.
    pub const LOOP: u32 = 0x05_F3CA;
    pub const WATCH: u32 = 0x05_F3F2;
    pub const WATCH_LOOP: u32 = 0x05_F3FE;
    pub const FIRE: u32 = 0x05_F482;
    pub const FIRE_LOOP: u32 = 0x05_F48E;
    pub const DIE: u32 = 0x05_F508;
    pub const DIE_LOOP: u32 = 0x05_F55E;
    pub const FALL: u32 = 0x05_F5AA;
    pub const FALL_LOOP: u32 = 0x05_F5DA;
    pub const FLEE: u32 = 0x05_F5FA;
    pub const FLEE_LOOP: u32 = 0x05_F64C;
    pub const INIT_B: u32 = 0x05_F668;
    pub const INIT_B_LOOP: u32 = 0x05_F696;
    pub const GRENADE: u32 = 0x05_F6C4;
    pub const GRENADE_LOOP: u32 = 0x05_F722;
    pub const BURST: u32 = 0x05_F752;
    pub const BURST_LOOP: u32 = 0x05_F77E;
    pub const MUZZLE: u32 = 0x05_F7F4;
    pub const MUZZLE_LOOP: u32 = 0x05_F82C;
    pub const SHELL: u32 = 0x05_F8A8;
    pub const SHELL_LOOP: u32 = 0x05_F8C0;
}

/// Player's death: the death states (by how they died, `+$58`), the fall into
/// the void, the disappearance and the effects (splash, wave, smoke, blood).
pub mod player_death {
    /// Tables of death states (on the ground / in the air), 34 entries.
    pub const TABLES: [u32; 2] = [0x03_338A, 0x03_3412];
    pub const KIND: u32 = 0x58;
    pub const KIND_LIMIT: u8 = 0x22;
    pub const KIND_CLAMP: u8 = 0x0F;
    pub const FLAGS_13: u32 = 0x13;
    pub const DYING: u8 = 1 << 0;
    pub const BYTE_21: u32 = 0x21;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const HITBOX: u32 = 0x48;
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    pub const FLAGS_5B: u32 = 0x5B;
    pub const ACTIVE_5B: u8 = 1 << 7;
    pub const TINT: u32 = 0x5C;
    pub const BYTE_6C: u32 = 0x6C;
    pub const BYTE_70: u32 = 0x70;
    pub const SCRIPT_HEAD: u32 = 0x74;
    pub const FIELD_7C: u32 = 0x7C;
    pub const FIELD_7E: u32 = 0x7E;
    /// `+$8C`: bits 1–3 are cleared on dying.
    pub const STATUS: u32 = 0x8C;
    pub const STATUS_CLEAR: u8 = 0b1110;
    /// `+$8D` bit 1: cayendo.
    pub const AIR: u32 = 0x8D;
    pub const FALLING: u8 = 1 << 1;
    pub const TIMER: u32 = 0x90;
    pub const TIMER_INIT: u8 = 0x28;
    pub const PIT_TIMER: u8 = 6;
    /// Jump backwards on dying.
    pub const FALL_VEL_X: u16 = 0xFEE9;
    pub const FALL_VEL_Y: u16 = 0x0457;
    pub const FALL_ACC_Y: u16 = 0xFF9B;
    pub const ATTR_FRONT: u16 = 0xE000;
    pub const SCRIPT_SMOKE: u32 = 0x27_9F76;
    pub const SCRIPT_ALT: u32 = 0x27_9F80;
    pub const SCRIPT_FALL: u32 = 0x27_9F44;
    pub const SCRIPT_FALL_LANDED: u32 = 0x27_9F4E;
    pub const SCRIPT_SPLASH: u32 = 0x27_9F58;
    pub const SCRIPT_SPLASH_LANDED: u32 = 0x27_9F62;
    pub const SCRIPT_GENERIC: u32 = 0x27_9F30;
    pub const SCRIPT_TIMED: u32 = 0x27_9F6C;
    /// Routines of the table.
    pub const GENERIC: u32 = 0x03_7A3E;
    pub const FRONT: u32 = 0x03_7A34;
    pub const ALT: u32 = 0x03_7684;
    pub const FALL: u32 = 0x03_7778;
    pub const SPLASH: u32 = 0x03_78C6;
    pub const TIMED: u32 = 0x03_7B00;
    pub const BLOOD: u32 = 0x03_7AF2;
    pub const SCREAM_NEXT: u32 = 0x03_765A;
    pub const ALT_LOOP: u32 = 0x03_7724;
    pub const FALL_LOOP: u32 = 0x03_77EC;
    pub const FALL_LANDED: u32 = 0x03_7874;
    pub const FALL_LANDED_LOOP: u32 = 0x03_78AC;
    pub const SPLASH_LOOP: u32 = 0x03_795A;
    pub const SPLASH_LANDED: u32 = 0x03_79E2;
    pub const SPLASH_LANDED_LOOP: u32 = 0x03_7A1A;
    pub const GENERIC_LOOP: u32 = 0x03_7AB8;
    pub const TIMED_LOOP: u32 = 0x03_7B5A;
    pub const PIT: u32 = 0x03_7B8E;
    pub const PIT_LOOP: u32 = 0x03_7BE0;
    pub const DESPAWN: u32 = 0x03_7C1A;
    pub const DESPAWN_LOOP: u32 = 0x03_7C40;
    pub const FREE: u32 = 0x400;
    /// Fall into the void: margins (scene `PIT_SCENE` uses the second ones).
    pub const SCENE: u32 = 0x10_6ECE;
    pub const PIT_SCENE: u8 = 3;
    pub const PIT_MARGINS: [u32; 2] = [0x03_24C6, 0x03_24BC];
    /// In the water scene, above `WATER_Y`, tile `WATER_TILE`.
    pub const WATER_SCENE: u8 = 1;
    pub const WATER_Y: i16 = 0x10C;
    pub const WATER_TILE: u8 = 0x40;
    pub const P1: u32 = 0x10_0440;
    pub const SCREAM: [u16; 2] = [0x1123, 0x1087];
    pub const SMOKE_SOUND: u16 = 0x1053;
    pub const BLOOD_SOUND: u16 = 0x10FB;
    pub const ALT_ODDS: u8 = 0x0B;
    pub const SMOKE_TASK: u32 = 0x07_8840;
    pub const SMOKE_ATTR: u16 = 0xD000;
    pub const SMOKE_DY: u16 = 0x10;
    /// Effects: splash, wave and the other one.
    pub const FX_SPLASH: u32 = 0x03_9148;
    pub const FX_SPLASH_LOOP: u32 = 0x03_916A;
    pub const FX_FADE: u32 = 0x03_91AA;
    pub const FX_FOLLOW: u32 = 0x03_91C2;
    pub const FX_RIPPLE: u32 = 0x03_91EE;
    pub const FX_RIPPLE_LOOP: u32 = 0x03_9210;
    pub const FX_ALT: u32 = 0x03_9214;
    pub const FX_ALT_LOOP: u32 = 0x03_9230;
    pub const FX_GFX: u16 = 0x185;
    pub const FX_ALT_GFX: u16 = 0x1DF;
    pub const FX_SCRIPT_SPLASH: u32 = 0x27_A182;
    pub const FX_SCRIPT_FADE: u32 = 0x27_A228;
    pub const FX_SCRIPT_RIPPLE: u32 = 0x27_A0FE;
    pub const FX_SCRIPT_ALT: u32 = 0x27_9F9A;
    pub const FX_RIPPLE_TINT: u16 = 0x1C;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    /// Blood (if the `BLOOD` setting is on).
    pub const BLOOD_DIP: u32 = 0x10_FD8F;
    pub const BLOOD_TASK: u32 = 0x03_D842;
    pub const BLOOD_LOOP: u32 = 0x03_D87C;
    pub const BLOOD_SCRIPT: u32 = 0x03_D894;
    pub const BLOOD_GFX: u16 = 0x17A;
    pub const BLOOD_ATTR: u16 = 0xD000;
    pub const BLOOD_ATTR_SET: u16 = 0x10;
    pub const BLOOD_ATTR_ADD: u16 = 0x200;
}

/// Fragments of the explosions: each launches an animated child that follows it
/// (with the sprite due in the cycle of three).
pub mod frag {
    pub const CHILD_RUN: u32 = 0x07_6F42;
    pub const CHILD_LOOP: u32 = 0x07_6F56;
    pub const CHILD_SCRIPT: u32 = 0x07_6D96;
    pub const CHILD_GFX: [u16; 3] = [0x1E1, 0x1E2, 0x1E3];
    pub const ATTR: u32 = 0x38;
    /// `+$5C`: position in the cycle; `+$14` the sprite in use and `+$16` the
    /// three of the cycle.
    pub const CYCLE: u32 = 0x5C;
    pub const CYCLE_LEN: u8 = 3;
    pub const SPRITE: u32 = 0x14;
    pub const SPRITES: u32 = 0x16;
    /// Launched fragment (grenade of the scripted scenery).
    pub const LAUNCH: u32 = 0x07_6E10;
    pub const LAUNCH_LOOP: u32 = 0x07_6EFA;
    pub const LAUNCH_SCRIPT: u32 = 0x07_6D6A;
    pub const LAUNCH_SOUND: u16 = 0x10EA;
    pub const LAUNCH_ATTR: u16 = 0xD000;
    /// `ATTR` after the launch: `(ATTR & KEEP) | SET`.
    pub const LAUNCH_ATTR_KEEP: u16 = 0xFFE3;
    pub const LAUNCH_ATTR_SET: u16 = 0x14;
    /// `+$6B` bit 4: set on launching.
    pub const FLAGS_6B: u32 = 0x6B;
    pub const FLAGS_6B_LAUNCHED: u8 = 0x10;
    /// `+$7C`: box where it looks for a player to aim at.
    pub const TARGET_BOX: u32 = 0x7C;
    /// Aiming height above the player's feet.
    pub const AIM_DY: u16 = 0x10;
    /// Without a player: `dx = rng(RANDOM_DX)`,
    /// `dy = rng(RANDOM_DY) + RANDOM_DY`.
    pub const RANDOM_DX: u16 = 0x100;
    pub const RANDOM_DY: u16 = 0x10;
    /// Scatter with a player (1 in 4 shots is accurate):
    /// `dx += (r & $7F) - $3F`, `dy += r & $F`.
    pub const SPREAD_X_MASK: u16 = 0x7F;
    pub const SPREAD_X_BIAS: u16 = 0x3F;
    pub const SPREAD_Y_MASK: u16 = 0xF;
    /// Flight time by difficulty (`soldier::by_difficulty`).
    pub const FLIGHT_TIME: u32 = 0x2B_F310;
    pub const MIN_FLIGHT_TIME: u16 = 2;
    pub const GRAVITY_BASE: u16 = 0x200;
    pub const VEL_Y_BIAS: u16 = 0x100;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_Y: u32 = 0x2E;
    /// Removed if `X >= VIEW` or `Y - VIEW_Y0 >= VIEW` (unsigned).
    pub const VIEW: u16 = 0x140;
    pub const VIEW_Y0: u16 = 0x100;
}

/// Scripted scenery (window soldier who throws grenades).
pub mod scripted_prop {
    /// The grenade hangs from the mission task.
    pub const MISSION_TASK: u32 = 0x10_0800;
    /// Fields of the mission task's owner that pick the box.
    pub const CMP_A: u32 = 0x7E;
    pub const CMP_B: u32 = 0x66;
    /// Aiming boxes: `CMP_A < CMP_B` → `BOX_LT`, otherwise `BOX_GE`.
    pub const BOX_LT: u32 = 0x07_5F34;
    pub const BOX_GE: u32 = 0x07_5F3C;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    /// `+$78`: height of the hand relative to `Y`.
    pub const HAND_DY: u32 = 0x78;
    pub const HAND_DX: u16 = 8;

    // --- the prop (template 151)
    /// Health by difficulty (`soldier::by_difficulty`).
    pub const HP_TABLE: u32 = 0x2B_F004;
    pub const HP: u32 = 0x66;
    pub const HP_MAX: u32 = 0x72;
    /// Damage phase: `HP·256/HP_MAX`.
    pub const DAMAGE: u32 = 0x74;
    /// A quarter of the initial health (read by the children).
    pub const HP_QUARTER: u32 = 0x7E;
    /// Signals for the children: set to 0 on appearing, and the script turns
    /// them on (`st`) or off.
    pub const SIGNALS: [u32; 8] = [0x70, 0x76, 0x78, 0x77, 0x79, 0x7A, 0x71, 0x7C];
    /// `$FF` if hit this frame.
    pub const HIT_NOW: u32 = 0x7B;
    /// Hits it stands before the camera reaches `SCROLL_START`.
    pub const HITS: u32 = 0x7D;
    pub const HITS_START: u8 = 150;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_INIT: u16 = 0xC000;
    pub const HITBOX: u32 = 0x48;
    pub const CONTACT_BOX: u32 = 0x60;
    pub const FLAGS_13: u32 = 0x13;
    pub const HIT_FLASH: u8 = 1 << 3;
    /// `+$45` = 2 when right of `RIGHT_X` on screen.
    pub const FAR: u32 = 0x45;
    pub const FAR_ON: u8 = 2;
    pub const RIGHT_X: u16 = 0x12C;
    /// Script cursor (`+$80`, with its counter in `+$84`).
    pub const CURSOR: u32 = 0x80;
    pub const CURSOR_TIMER: u32 = 4;
    /// Children it creates on appearing (window, wall with a flag, roofs and
    /// base).
    pub const CHILDREN: [u32; 5] = [0x07_690A, 0x07_6012, 0x07_6ADE, 0x07_6A2A, 0x07_6BE8];
    pub const SPRITE_SCRIPT: u32 = 0x07_5270;
    pub const CONTACT_INIT: u32 = 0x07_4712;
    pub const HITBOX_INIT: u32 = 0x07_46BE;
    pub const HITBOX_SCRIPT: u32 = 0x07_466E;
    /// Empty script (only the end) and destruction script.
    pub const IDLE_SCRIPT: u32 = 0x07_4F58;
    pub const SCRIPT: u32 = 0x07_49E8;
    pub const SCRIPT_SOUND: u16 = 0x28;
    /// The camera (`CAMERA_X`) must have got here for the hits to count.
    pub const CAMERA_X: u32 = 0x10_6F50;
    pub const SCROLL_START: u16 = 0xEA8;
    pub const SCENE_LOADED: u32 = 0x10_6ED3;
    pub const SCENE_BUSY: u32 = 0x10_6ED2;
    /// Anchor in the world and limit of the screen X.
    pub const ANCHOR: (u16, u16) = (0xFC0, 0xE0);
    pub const MAX_SCREEN_X: u16 = 0x180;
    /// Collision block stamped on sinking (all at 0).
    pub const COLLISION_CLEAR: u32 = 0x07_4F5A;
    pub const RUN: u32 = 0x07_51A6;
    pub const RUN_SCRIPT: u32 = 0x07_51EC;
    pub const DEAD: u32 = 0x07_525C;
    pub const DEAD_LOOP: u32 = 0x07_5262;

    /// Code of each step of the destruction script: the interpreter calls it
    /// (`jsr (a1)`) and the step itself moves the cursor to `next`.
    #[derive(Clone, Copy, Debug)]
    pub enum Step {
        /// `MissionWatch_Spawn` with list `record` and mark `code`.
        Watch { code: u16, record: u32, next: u32 },
        /// Only advances if field `field` (unsigned) is `<= max` (op3:
        /// otherwise, looks again on the next frame).
        Gate { field: u32, max: u16, next: u32 },
        /// `Sprite_InvokeBlit8Params` with command `cmd`.
        Blit { cmd: u32, next: u32 },
        Sound { code: u16, next: u32 },
        /// Child task with that handler.
        Spawn { handler: u32, next: u32 },
        /// Generator (`$077C7E`) with description `data`.
        Spawner { data: u32, next: u32 },
        /// Calls `$0434CE`, which is only `rts`.
        Nop { next: u32 },
        /// Clears tiles of the layer (`ScriptedProp_BlitParams_0750d4`).
        Clear { cmd: u32, next: u32 },
        /// `ScriptedProp_WarpOriginAndRunScript_0750a4`.
        Warp { next: u32 },
        /// Releases the scene (`ClrRamWord_0750e2`).
        Release { next: u32 },
    }

    /// Steps of the destruction script (`$0749E8`…`$074F58`), by the address of
    /// their code.
    // --- pieces of the building (children)
    pub const P_SIGNAL_WINDOW: u32 = 0x70;
    pub const P_SIGNAL_ROOF_A: u32 = 0x76;
    pub const P_SIGNAL_ROOF_A_GONE: u32 = 0x78;
    pub const P_SIGNAL_ROOF_B: u32 = 0x77;
    pub const P_SIGNAL_ROOF_B_GONE: u32 = 0x79;
    pub const P_SIGNAL_BASE_GONE: u32 = 0x7A;
    pub const SPRITE: u32 = 0x14;
    pub const SPRITE_IDLE: u32 = 0x16;
    pub const SPRITE_HIT: u32 = 0x18;
    pub const POSE: u32 = 0x3C;
    pub const PRIO_5C: u32 = 0x5C;
    pub const BYTE_20: u32 = 0x20;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    /// Window: falls when the signal is turned on and leaves by the right.
    pub const WINDOW_ATTR: u16 = 0xD000;
    pub const WINDOW_GFX: u16 = 0x51;
    pub const WINDOW_SCRIPT: u32 = 0x07_6862;
    pub const WINDOW_FALL_SCRIPT: u32 = 0x07_686E;
    pub const WINDOW_ANCHOR: (u16, u16) = (0xFE0, 0xA0);
    pub const WINDOW_PUSH: u16 = 0x10;
    pub const WINDOW_OFF_X: u16 = 0x180;
    pub const WINDOW_IDLE: u32 = 0x07_692C;
    pub const WINDOW_FALL: u32 = 0x07_695A;
    pub const WINDOW_FALL_LOOP: u32 = 0x07_6976;
    /// Roofs: common graphic, script and health.
    pub const ROOF_GFX: u16 = 0x50;
    pub const ROOF_SCRIPT: u32 = 0x07_69A2;
    pub const ROOF_WRECK_SCRIPT: u32 = 0x07_69AE;
    pub const ROOF_HP: u16 = 0xA0;
    pub const ROOF_A_ANCHOR: (u16, u16) = (0xF20, 0x30);
    pub const ROOF_B_ANCHOR: (u16, u16) = (0xFC8, 0x30);
    pub const ROOF_HIT_SOUNDS: u32 = 0x05_E766;
    pub const ROOF_A_DEBRIS: u32 = 0x07_49B2;
    pub const ROOF_B_DEBRIS: u32 = 0x07_49C4;
    pub const ROOF_A_WRECK_BLITS: [u32; 1] = [0x07_47B2];
    pub const ROOF_B_WRECK_BLITS: [u32; 4] = [0x07_47C6, 0x07_47DA, 0x07_47EE, 0x07_48B6];
    pub const ROOF_A_LOOP: u32 = 0x07_6A32;
    pub const ROOF_A_WRECK: u32 = 0x07_6A90;
    pub const ROOF_A_WRECK_LOOP: u32 = 0x07_6AAA;
    pub const ROOF_B_LOOP: u32 = 0x07_6AE8;
    pub const ROOF_B_WRECK: u32 = 0x07_6B3A;
    pub const ROOF_B_WRECK_LOOP: u32 = 0x07_6B72;
    pub const ROOF_B_WRECK_IDLE: u32 = 0x07_6B8A;
    /// Door (created by the soldier with the building as parent).
    pub const GATE_GFX: [u16; 2] = [0x52, 0x167];
    pub const GATE_POSE: u32 = 0x24_35E6;
    pub const GATE_IDLE: u32 = 0x07_6BD0;
    /// Base: its light and, when its signal is turned on, the explosion.
    pub const BASE_GFX: [u16; 2] = [0xA0, 0x168];
    pub const BASE_POSE: u32 = 0x24_369E;
    pub const BASE_ATTR: u16 = 0x2000;
    pub const BASE_ANCHOR: (u16, u16) = (0x1028, 0xA0);
    pub const BASE_LIGHT: u32 = 0x07_6CD4;
    pub const BASE_LOOP: u32 = 0x07_6C1A;
    pub const BASE_EXPLODE: u32 = 0x07_7FD6;
    pub const LIGHT_GFX: u16 = 0x0E;
    pub const LIGHT_PRIO: u8 = 4;
    pub const LIGHT_SCRIPT: u32 = 0x07_6C74;
    pub const LIGHT_LOOP: u32 = 0x07_6CFA;

    pub const SCRIPT_STEPS: [(u32, Step); 41] = [
        (0x07_49F2, Step::Watch { code: 0x71, record: 0x0E_9638, next: 0x07_4A16 }),
        (0x07_4A18, Step::Gate { field: 0x74, max: 0x80, next: 0x07_4A2A }),
        (0x07_4A30, Step::Blit { cmd: 0x07_4852, next: 0x07_4A50 }),
        (0x07_4A52, Step::Gate { field: 0x74, max: 0x66, next: 0x07_4A64 }),
        (0x07_4A6A, Step::Blit { cmd: 0x07_487A, next: 0x07_4A8A }),
        (0x07_4A8C, Step::Gate { field: 0x74, max: 0x4C, next: 0x07_4A9E }),
        (0x07_4AA8, Step::Blit { cmd: 0x07_4866, next: 0x07_4AC8 }),
        (0x07_4ACA, Step::Blit { cmd: 0x07_483E, next: 0x07_4AEA }),
        (0x07_4AEC, Step::Blit { cmd: 0x07_482A, next: 0x07_4B0C }),
        (0x07_4B0E, Step::Gate { field: 0x74, max: 0x33, next: 0x07_4B20 }),
        (0x07_4B26, Step::Sound { code: 0x1076, next: 0x07_4B46 }),
        (0x07_4B48, Step::Blit { cmd: 0x07_4816, next: 0x07_4B68 }),
        (0x07_4B6A, Step::Gate { field: 0x74, max: 0x19, next: 0x07_4B7C }),
        (0x07_4B82, Step::Blit { cmd: 0x07_4802, next: 0x07_4BA2 }),
        (0x07_4BA4, Step::Gate { field: 0x66, max: 0x0, next: 0x07_4BB6 }),
        (0x07_4BC0, Step::Spawn { handler: 0x08_656E, next: 0x07_4BE0 }),
        (0x07_4BE2, Step::Spawner { data: 0x07_49A0, next: 0x07_4C02 }),
        (0x07_4C08, Step::Nop { next: 0x07_4C1E }),
        (0x07_4C26, Step::Spawn { handler: 0x08_656E, next: 0x07_4C46 }),
        (0x07_4C48, Step::Spawner { data: 0x07_4922, next: 0x07_4C68 }),
        (0x07_4C6A, Step::Spawner { data: 0x07_4934, next: 0x07_4C8A }),
        (0x07_4C8C, Step::Spawner { data: 0x07_4946, next: 0x07_4CAC }),
        (0x07_4CAE, Step::Spawner { data: 0x07_4958, next: 0x07_4CCE }),
        (0x07_4CD0, Step::Spawner { data: 0x07_496A, next: 0x07_4CF0 }),
        (0x07_4CF2, Step::Spawner { data: 0x07_497C, next: 0x07_4D12 }),
        (0x07_4D14, Step::Spawner { data: 0x07_498E, next: 0x07_4D34 }),
        (0x07_4D3A, Step::Nop { next: 0x07_4D50 }),
        (0x07_4D58, Step::Spawn { handler: 0x08_656E, next: 0x07_4D78 }),
        (0x07_4D92, Step::Spawner { data: 0x07_49B2, next: 0x07_4DB2 }),
        (0x07_4DB8, Step::Nop { next: 0x07_4DCE }),
        (0x07_4DD6, Step::Spawn { handler: 0x08_656E, next: 0x07_4DF6 }),
        (0x07_4DFC, Step::Clear { cmd: 0x07_48CA, next: 0x07_4E1A }),
        (0x07_4E1C, Step::Blit { cmd: 0x07_488E, next: 0x07_4E3C }),
        (0x07_4E44, Step::Spawner { data: 0x07_49C4, next: 0x07_4E64 }),
        (0x07_4E74, Step::Warp { next: 0x07_4E88 }),
        (0x07_4E8A, Step::Clear { cmd: 0x07_48D6, next: 0x07_4EA8 }),
        (0x07_4EAA, Step::Blit { cmd: 0x07_48A2, next: 0x07_4ECA }),
        (0x07_4ED4, Step::Watch { code: 0x71, record: 0x0E_9686, next: 0x07_4EF8 }),
        (0x07_4EFA, Step::Nop { next: 0x07_4F10 }),
        (0x07_4F18, Step::Spawn { handler: 0x08_656E, next: 0x07_4F38 }),
        (0x07_4F44, Step::Release { next: 0x07_4F58 }),
    ];
}

/// Soldier of the scripted building's window (`system::window_soldier`) and his
/// upper part, flames and smoke.
pub mod window_soldier {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_INIT: u16 = 0x2000;
    /// Drawing picture, the normal one and the hit one.
    pub const SPRITE: u32 = 0x14;
    pub const SPRITE_IDLE: u32 = 0x16;
    pub const SPRITE_HIT: u32 = 0x18;
    pub const TIMER_FIELD: u32 = 0x1C;
    pub const TIMER_INIT: u16 = 0x12;
    /// Byte it copies from its parent (the building).
    pub const LINK_11: u32 = 0x11;
    pub const FLAGS_12: u32 = 0x12;
    pub const FLAGS_12_SMOKE: u8 = 1 << 6;
    pub const FLAGS_13: u32 = 0x13;
    pub const DEAD: u8 = 1 << 0;
    pub const FLASHING: u8 = 1 << 3;
    /// Drawing flags: with the building hit bits 0 and 7 are set; bit 6 of
    /// `+$5B` is inherited.
    pub const DRAW_5A: u32 = 0x5A;
    pub const DRAW_5A_HIT: u8 = 0x81;
    pub const DRAW_5B: u32 = 0x5B;
    pub const DRAW_5B_BIT6: u8 = 1 << 6;
    pub const BYTE_20: u32 = 0x20;
    pub const ATTACKS: u32 = 0x4C;
    pub const NO_ATTACKS: u32 = 0xFFFF_FFFF;
    pub const PRIO_5C: u32 = 0x5C;
    /// Counter of frames (goes down by itself every frame) and of shots/turns.
    pub const TIMER: u32 = 0x70;
    pub const COUNT: u32 = 0x72;
    /// State it goes back to after the random wait and whether it has already
    /// waited.
    pub const RESUME: u32 = 0x80;
    pub const WAITED: u32 = 0x84;
    /// Graphic of the upper part (copied by `overlay`).
    pub const GFX_ID: u32 = 0x7A;
    pub const POSE: u32 = 0x74;
    pub const OVERLAY_POSE: u32 = 0x3C;
    pub const HAND_DY: u32 = 0x78;
    /// Fields of the building (parent).
    pub const P_SIGNAL_GATE: u32 = 0x70;
    pub const P_HP: u32 = 0x66;
    pub const P_HP_QUARTER: u32 = 0x7E;
    pub const P_HIT_NOW: u32 = 0x7B;

    pub const GFX: [u16; 2] = [0x54, 0x1D4];
    pub const ANCHOR: (u16, u16) = (0xFE0, 0xA0);
    /// Normal and flash palettes.
    pub const PAL_NORMAL: u32 = 0x07_475E;
    pub const PAL_FLASH: u32 = 0x07_4784;
    pub const OPEN_TIME: u16 = 0x3C;
    pub const HIDE_LOOPS: u16 = 3;
    /// Aiming boxes: with the building intact / already damaged.
    pub const AIM_BOX_HEALTHY: u32 = 0x07_5F3C;
    pub const AIM_BOX_HURT: u32 = 0x07_5F34;
    /// Tables by difficulty.
    pub const DELAY_TABLE: u32 = 0x2B_F392;
    pub const SHOTS_A: u32 = 0x2B_F20C;
    pub const SHOTS_B: u32 = 0x2B_F18A;
    pub const RELOAD_SHOT: u32 = 0x2B_F108;
    pub const RELOAD_LAST: u32 = 0x2B_F086;
    pub const SMOKE_SPEED: u32 = 0x2B_F28E;
    pub const COLLAPSE_DEBRIS: u32 = 0x07_49D6;

    // Sprite scripts.
    pub const S_IDLE: u32 = 0x07_527C;
    pub const S_APPEAR: u32 = 0x07_5300;
    pub const S_PEEK_A: [u32; 2] = [0x07_53A2, 0x07_5466];
    pub const S_PEEK_B: [u32; 2] = [0x07_5288, 0x07_534C];
    pub const S_THROW_A: u32 = 0x07_5A82;
    pub const S_THROW_B: u32 = 0x07_54B2;
    pub const S_RETREAT_B: u32 = 0x07_5BD8;
    pub const S_HIDDEN_B: u32 = 0x07_5C34;
    pub const S_RETURN_B: u32 = 0x07_5CD0;
    pub const S_RETREAT_A: u32 = 0x07_5D2C;
    pub const S_HIDDEN_A: u32 = 0x07_5DAC;
    pub const S_RETURN_A: u32 = 0x07_5E76;
    pub const S_COLLAPSE: u32 = 0x07_5BCC;

    // Estados (manejadores).
    pub const OVERLAY: u32 = 0x07_64B0;
    pub const GATE: u32 = 0x07_6BA6;
    pub const IDLE: u32 = 0x07_6056;
    pub const IDLE_LOOP: u32 = 0x07_606C;
    pub const WAIT_OPEN: u32 = 0x07_60A8;
    pub const APPEAR: u32 = 0x07_60C8;
    pub const APPEAR_LOOP: u32 = 0x07_60DE;
    pub const DELAY_LOOP: u32 = 0x07_6110;
    pub const PEEK_A: u32 = 0x07_6138;
    pub const PEEK_A_LOOP: u32 = 0x07_617A;
    pub const AIM_A: u32 = 0x07_619A;
    pub const THROW_A: u32 = 0x07_61E6;
    pub const THROW_A_LOOP: u32 = 0x07_61FA;
    pub const PEEK_B: u32 = 0x07_622C;
    pub const PEEK_B_LOOP: u32 = 0x07_6270;
    pub const AIM_B: u32 = 0x07_6290;
    pub const THROW_B: u32 = 0x07_62DC;
    pub const THROW_B_LOOP: u32 = 0x07_62F0;
    pub const RETREAT_B_LOOP: u32 = 0x07_6338;
    pub const HIDDEN_B: u32 = 0x07_6350;
    pub const HIDDEN_B_LOOP: u32 = 0x07_636C;
    pub const RETURN_B: u32 = 0x07_639A;
    pub const RETURN_B_LOOP: u32 = 0x07_63B0;
    pub const RETREAT_A_LOOP: u32 = 0x07_63DE;
    pub const HIDDEN_A: u32 = 0x07_63F6;
    pub const HIDDEN_A_LOOP: u32 = 0x07_6412;
    pub const RETURN_A: u32 = 0x07_6440;
    pub const RETURN_A_LOOP: u32 = 0x07_6456;
    pub const COLLAPSE: u32 = 0x07_646E;
    pub const COLLAPSE_LOOP: u32 = 0x07_648A;

    // Flames and smoke (calls of the sprite script).
    pub const FLAME: u32 = 0x07_6766;
    pub const FLAME_LOOP: u32 = 0x07_6798;
    pub const FLAME_ATTACKS: u32 = 0x07_6576;
    pub const FLAME_GFX: u16 = 0x156;
    pub const FLAME_SCRIPT: u32 = 0x07_5704;
    pub const FLAME_HIT_ATTACKS: u32 = 0x07_66C2;
    pub const FLAME_DX: u16 = 0x20;
    pub const FLAME_DY: u16 = 0x18;
    /// Script set in the soldier when the flame asks for it (`+$20`).
    pub const FLAME_OWNER_SCRIPT: u32 = 0x07_5688;
    pub const SMOKE: u32 = 0x07_67F4;
    pub const SMOKE_LOOP: u32 = 0x07_6838;
    pub const SMOKE_ATTACKS: u32 = 0x07_65CA;
    pub const SMOKE_DY: u16 = 0x40;
    pub const SMOKE_SCRIPT: u32 = 0x07_5B98;
    pub const SMOKE_GFX: u16 = 0x55;
    pub const SMOKE_HIT_ATTACKS: u32 = 0x07_661E;
    pub const SMOKE_CULL_DX: u16 = 0x30;
    pub const SMOKE_CULL_X: u16 = 0x1A0;
}

/// Rocket vehicle (`system::rocket_vehicle`, template 89) and its driver.
pub mod rocket_vehicle {
    pub const DEBRIS_A: u32 = 0x2C_CF4A;
    pub const DEBRIS_B: u32 = 0x2C_CF5C;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const ACC_Y: u32 = 0x2E;
    /// Angle of the driver (0…15; 8 = horizontal) and its copy.
    pub const AIM: u32 = 0x34;
    pub const AIM_SAVE: u32 = 0x5C;
    pub const SPEED: u32 = 0x36;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const HITBOX: u32 = 0x48;
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    pub const ATTACKS: u32 = 0x4C;
    pub const FLAGS_5A: u32 = 0x5A;
    pub const CONTACT_BOX: u32 = 0x60;
    pub const HP: u32 = 0x66;
    pub const FLAGS_12: u32 = 0x12;
    pub const BIT_12_1: u8 = 1 << 1;
    pub const FLAGS2: u32 = 0x13;
    pub const HIT: u8 = 1 << 3;
    pub const FLAGS2_45: u8 = 0x30;
    pub const FROZEN: u8 = 1 << 6;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const HAS_RIDER: u8 = 1 << 2;
    /// Timer, state (copied by the driver: 0 moving, 1 slope, 2 alert, 3
    /// aiming, 4 reloading, 5 after the shot, 6 hit, 7 destroyed), signal from
    /// the driver, wheel links, base Y, counter, slope, wheel speed, where it
    /// wants to go, offset of the flash, target, hit on this frame, graphics
    /// variant, wheel phase and mission parameters.
    pub const TIMER: u32 = 0x70;
    pub const STATE: u32 = 0x72;
    pub const SIGNAL: u32 = 0x73;
    pub const LINKS: [u32; 3] = [0x74, 0x78, 0x7C];
    pub const NO_LINK: u32 = 0xFFFF_FFFF;
    pub const BASE_Y: u32 = 0x82;
    pub const COUNT: u32 = 0x88;
    pub const SLOPE: u32 = 0x89;
    pub const WHEEL: u32 = 0x8A;
    pub const WANT_FACING: u32 = 0x8D;
    pub const OFFSET: [u32; 2] = [0x8E, 0x8F];
    pub const TARGET: u32 = 0x90;
    pub const HURT: u32 = 0x94;
    pub const GFX_VARIANT: u32 = 0x96;
    pub const PHASE: u32 = 0x97;
    pub const PARAM_RANGE: u32 = 0x98;
    pub const PARAM_SIDE: u32 = 0x99;
    pub const PARAM_GFX: u32 = 0x9A;
    pub const ALT: u32 = 0x9E;
    pub const MEASURE: u32 = 0x9F;
    /// Link whose bit 5 of `+$5A` blocks it.
    pub const LINK_FLAGS: u32 = 0x5A;
    pub const LINK_BLOCKED: u8 = 1 << 5;
    pub const ST_DRIVE: u8 = 0;
    pub const ST_SLOPE: u8 = 1;
    pub const ST_ALERT: u8 = 2;
    pub const ST_AIM: u8 = 3;
    pub const ST_RELOAD: u8 = 4;
    pub const ST_FIRED: u8 = 5;
    pub const ST_HURT: u8 = 6;
    pub const ST_DEAD: u8 = 7;
    pub const ST_COUNT: u8 = 9;
    /// Tables by difficulty (the bazooka's).
    pub const T_SPEED: u32 = 0x2B_D468;
    pub const T_TIMER: u32 = 0x2B_D4EA;
    pub const T_HP: u32 = 0x2B_D3E6;
    pub const T_IDLE: u32 = 0x2B_D670;
    pub const T_AIM: u32 = 0x2B_D56C;
    pub const T_BURST: u32 = 0x2B_D5EE;
    pub const RELOAD_EXTRA: u16 = 0x1E;
    /// Alta.
    pub const ATTR_INIT: u16 = 0x8000;
    pub const ATTR_MASK: u16 = 0xFFE3;
    pub const ATTR_BITS: u16 = 0x14;
    pub const CONTACT_INIT: u32 = 0x2C_C7A6;
    pub const HITBOX_INIT: u32 = 0x2C_C8D6;
    pub const WHEEL_INIT: u16 = 8;
    pub const NO_PHASE: u8 = 0xFF;
    pub const GFX_TABLE: u32 = 0x2C_CF6E;
    /// Range by height difference (`bazooka::attack_timer_in_range_with`).
    pub const RANGE_TABLES: u32 = 0x2C_CFC6;
    /// View margins and minimum X.
    pub const MARGINS: u32 = 0x2C_CF3A;
    pub const LEFT_LIMIT: i16 = -0x24;
    /// Screen edges where it turns round (moving and on a slope).
    pub const EDGES: (i16, i16) = (0x30, 0x110);
    pub const SLOPE_EDGES: (i16, i16) = (0x10, 0x130);
    /// In the air.
    pub const AIR_ACC_Y: u16 = 0xFFC0;
    /// Slope → wheel speed.
    pub const SLOPE_BIAS: u8 = 0x20;
    pub const SLOPE_MAX: u16 = 0x40;
    /// Boxes by wheel phase (hit, contact, normal/alternative attack).
    pub const PHASE_HITBOX: u32 = 0x2C_CFEA;
    pub const PHASE_CONTACT: u32 = 0x2C_CFFA;
    pub const PHASE_ATTACKS: [u32; 2] = [0x2C_D00A, 0x2C_D01A];
    /// Smokes (sprite, script, attributes) and their loop.
    pub const SLOPE_HITBOX: u32 = 0x2C_C9D2;
    pub const SLOPE_CONTACT: u32 = 0x2C_C88A;
    pub const SLOPE_ATTACKS: [u32; 2] = [0x2C_CDA2, 0x2C_CE42];
    pub const S_SLOPE: u32 = 0x2C_D636;
    /// Scripts by wheel phase (tables of 4 in the code): moving (without and
    /// with a pending turn), stopping, turning, waiting, alert, aiming,
    /// reloading, hit and destroyed.
    pub const S_DRIVE: [u32; 2] = [0x06_BB58, 0x06_BBA0];
    pub const S_DRIVE_LOOP: [u32; 2] = [0x06_BC1C, 0x06_BC64];
    pub const S_STOP: [u32; 2] = [0x06_BD8E, 0x06_BD46];
    pub const S_TURN: [u32; 2] = [0x06_BE32, 0x06_BE7A];
    pub const S_IDLE: u32 = 0x06_BF36;
    pub const S_IDLE_LOOP: u32 = 0x06_BF9A;
    pub const S_ALERT: u32 = 0x06_C02A;
    pub const S_AIM: u32 = 0x06_C0D2;
    pub const S_RELOAD: u32 = 0x06_C182;
    pub const S_HURT: u32 = 0x06_C206;
    pub const S_DEAD: u32 = 0x2C_CFB6;
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    /// Routines of the vehicle.
    pub const DRIVE: u32 = 0x06_BB02;
    pub const DRIVE_LOOP: u32 = 0x06_BBB6;
    pub const STOP: u32 = 0x06_BCFC;
    pub const STOP_LOOP: u32 = 0x06_BDA8;
    pub const TURN: u32 = 0x06_BDE8;
    pub const TURN_LOOP: u32 = 0x06_BE90;
    pub const IDLE: u32 = 0x06_BEE0;
    pub const IDLE_LOOP: u32 = 0x06_BF4C;
    pub const ALERT: u32 = 0x06_BFD0;
    pub const ALERT_LOOP: u32 = 0x06_C040;
    pub const BURST: u32 = 0x06_C062;
    pub const ATTACK: u32 = 0x06_C076;
    pub const ATTACK_LOOP: u32 = 0x06_C0E8;
    pub const RELOAD_LOOP: u32 = 0x06_C198;
    pub const HURT_LOOP: u32 = 0x06_C21C;
    pub const SLOPE_DRIVE: u32 = 0x06_C272;
    pub const SLOPE_DRIVE_LOOP: u32 = 0x06_C2C6;
    pub const SLOPE_WAIT: u32 = 0x06_C37C;
    pub const SLOPE_WAIT_LOOP: u32 = 0x06_C3D4;
    pub const CORPSE: u32 = 0x06_C468;
    pub const CORPSE_LOOP: u32 = 0x06_C4A2;
    pub const DETACH: u32 = 0x06_C4C6;
    pub const DETACH_LOOP: u32 = 0x06_C528;
    pub const DETACH_TIME: u16 = 0x3C;
    pub const VANISH: u32 = 0x06_C53E;
    pub const FINISH: u32 = 0x06_C54C;
    pub const FREE: u32 = 0x06_C554;
    /// Driver: setup, substate by the vehicle's state, scripts.
    pub const RIDER: u32 = 0x06_C562;
    pub const RIDER_JUMP: u32 = 0x2C_D606;
    pub const RIDER_WAIT_LOOP: u32 = 0x06_C5C8;
    pub const RIDER_TILT: u32 = 0x06_C6CA;
    pub const RIDER_TILT_LOOP: u32 = 0x06_C6E2;
    pub const RIDER_AIM_LOOP: u32 = 0x06_C79C;
    pub const RIDER_FIRE_LOOP: u32 = 0x06_C918;
    pub const RIDER_RELOAD_LOOP: u32 = 0x06_C9CE;
    pub const RIDER_RECOIL_LOOP: u32 = 0x06_CB5A;
    pub const RIDER_HURT_LOOP: u32 = 0x06_CCAC;
    pub const RS_WAIT: [u32; 3] = [0x06_C5B2, 0x06_C662, 0x06_C6B6];
    pub const RS_TILT: u32 = 0x2C_F614;
    pub const RS_AIM: [u32; 3] = [0x06_C786, 0x06_C862, 0x06_C8B6];
    /// Shot: table by phase of tables by angle.
    pub const RS_FIRE: u32 = 0x2C_D02A;
    pub const RS_RELOAD: [u32; 3] = [0x06_C9B8, 0x06_CA9E, 0x06_CAF2];
    pub const RS_RECOIL: [u32; 3] = [0x06_CB44, 0x06_CBF4, 0x06_CC48];
    pub const RS_HURT: [u32; 2] = [0x06_CC96, 0x06_CD46];
    pub const RS_SHAKEN: u32 = 0x06_CDA8;
    pub const AIM_LEVEL: u16 = 8;
    /// Aiming: tables (by phase and by whether the target is below) of angles
    /// by `dx`, mirrored, and angle mirror.
    pub const AIM_TABLES: [u32; 2] = [0x2C_D4EA, 0x2C_D50A];
    pub const AIM_MIRROR: u32 = 0x2C_D5F6;
    pub const AIM_DX_MAX: i16 = 0x100;
    /// Only with this phase is the angle flattened when very close in height.
    pub const CLAMP_PHASE: u8 = 1;
    /// Shot: sound, exit by phase and angle, flash and rocket with speeds by
    /// phase (normal/mirrored).
    pub const SND_FIRE: u16 = 0x1064;
    pub const MUZZLE: u32 = 0x2C_D03A;
    pub const FLASH: u32 = 0x06_CE8A;
    pub const ROCKET: u32 = 0x06_CF06;
    pub const ROCKET_VEL: [u32; 2] = [0x2C_D10A, 0x2C_D11A];
    /// The driver's weapon on dying, flash and rocket
    /// ([`super::bazooka_weapon::Kit`]).
    pub const FLY_LOOP: u32 = 0x06_CDF6;
    pub const FALL_LOOP: u32 = 0x06_CE4E;
    pub const EXPLODE: u32 = 0x06_CE66;
    pub const ROCKET_SCRIPT: u32 = 0x2D_3A8E;
    pub const STEEP: u32 = 0x95;
    pub const ROCKET_LOOP: u32 = 0x06_CFEC;
    pub const ROCKET_STEEP_LOOP: u32 = 0x06_CFD2;
    pub const ROCKET_HIT: u32 = 0x06_D04E;
    pub const ROCKET_MARGINS: u32 = 0x2C_CF42;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
}

/// Utilities shared by many enemies and objects.
pub mod shared {
    /// Mission task, parent of those created "pending".
    pub const MISSION_TASK: u32 = 0x10_0800;
    /// Entities of the players.
    pub const PLAYERS: [u32; 2] = [0x10_0440, 0x10_04E0];
    /// Settling on the ground: Y is clipped to 10 bits; without ground, to the
    /// default position.
    pub const Y: u32 = 0x24;
    pub const X: u32 = 0x22;
    pub const Y_MASK: u16 = 0x3FF;
    pub const DEFAULT_POS: (u16, u16) = (0xA0, 0x180);
    /// Best mark of the demo: `+$98` clamped to `BEST_MAX`, in `BEST`.
    pub const SCORE: u32 = 0x98;
    pub const BEST_MAX: u16 = 0x63;
    pub const BEST: u32 = 0x10_6E92;
}

/// CONTINUE screen: the large countdown in the centre (with the sign) and each
/// player's small digits next to their "CONTINUE".
pub mod continue_count {
    /// `+$74`: player (0 = 1P, 1 = 2P).
    pub const PLAYER: u32 = 0x74;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const SUB: u32 = 0x26;
    pub const SPRITE: u32 = 0x14;
    pub const SCALE: u32 = 0x32;
    pub const ATTR: u32 = 0x38;
    pub const FLAGS: u32 = 0x12;
    pub const FIXED_POS: u8 = 1 << 6;
    /// `+$5C`: digit on screen (9 → 0); `+$70`: frames it has left.
    pub const DIGIT: u32 = 0x5C;
    pub const TIMER: u32 = 0x70;
    pub const START_DIGIT: u16 = 9;
    pub const DIGIT_FRAMES: u16 = 0x3B;
    /// `+$72`: START has just been pressed (the digit does not shrink).
    pub const PRESSED: u32 = 0x72;
    /// The parent task: `+$20` = 0 if no longer needed and `+$21` = 0 when the
    /// count runs out.
    pub const OWNER_ACTIVE: u32 = 0x20;
    pub const OWNER_EXPIRED: u32 = 0x21;
    /// Large count.
    pub const BIG_GFX: u16 = 0x5F;
    pub const BIG_SCRIPT: u32 = 0x28_DE2A;
    pub const BIG_POS: (u16, u16) = (0xA0, 0x178);
    pub const BIG_ATTR: u16 = 0xFFFF;
    pub const BIG_DIGITS: u32 = 0x28_DD96;
    /// Scale of the digit on each frame (it shrinks at the start).
    pub const BIG_SCALE: u32 = 0x28_DE54;
    pub const BIG_SHRINK_FROM: i16 = 0x37;
    pub const BIG_RUN: u32 = 0x04_6878;
    pub const TICK_SOUND: u16 = 0x10D4;
    /// "CONTINUE" sign (and the one that clears it) on the fix layer.
    pub const SIGN_AT: u16 = 0x716A;
    pub const SIGN_TEXT: u32 = 0x28_DE36;
    pub const SIGN_CLEAR: u32 = 0x28_DE40;
    pub const SIGN_PALETTE: u16 = 4;
    /// Small digits: position, first character and next row.
    pub const SMALL_AT: [u16; 2] = [0x7183, 0x7463];
    pub const SMALL_CHAR: u16 = 0x3460;
    pub const SMALL_ROW: u16 = 0x10;
    pub const SMALL_RUN: u32 = 0x04_676E;
    /// START: the player is waiting (`WAITING`) and presses.
    pub const BIOS_STATE: [u32; 2] = [0x10_FDB6, 0x10_FDB7];
    pub const WAITING: u8 = 2;
    pub const PAD_EDGE: [u32; 2] = [0x10_E203, 0x10_E209];
    pub const START_KEYS: u8 = 0xF0;
    /// With the count already below this it is not possible to continue.
    pub const LAST_DIGIT: u16 = 8;
    /// Large 2×2 characters from a byte: base and bit of the second half of the
    /// character set.
    pub const GLYPH_BASE: u16 = 0xB00;
    pub const GLYPH_HIGH: u16 = 0x08;
    pub const GLYPH_LOW: u16 = 0x77;
    pub const GLYPH_STEP: u16 = 0x40;
    pub const END: u8 = 0xFF;
    /// Entry of the sprite table that is not repositioned.
    pub const SPRITE_TABLE: u32 = 0x10_82C8;
    pub const SPRITE_SIZE: u16 = 32;
    pub const SPRITE_FIXED: u8 = 1 << 3;
}

/// Final phases of the miniboss (`TaskHandler_083be2` … `$0846E0`) and their
/// setups (`Boss_*`, `$0860E4`–`$086538`).
pub mod miniboss_stage {
    //! Pieces of the miniboss's scenery (`$083262`–`$083BE2`).
    /// Blit commands of the `SDS_*` (`$0863D6`–`$0864A8`, one every 14 bytes).
    pub const SDS_BLITS: [u32; 16] = [
        0x2E_9C8C, 0x2E_9C50, 0x2E_9C64, 0x2E_9C78, 0x2E_9CA0, 0x2E_9CB4, 0x2E_9F20, 0x2E_A7A4,
        0x2E_A7B8, 0x2E_A7CC, 0x2E_A7E0, 0x2E_A7F4, 0x2E_A808, 0x2E_A81C, 0x2E_A830, 0x2E_A844,
    ];
    pub const PARENT: u32 = 0x0C;
    pub const STATE: u32 = 0x20;
    pub const INDEX: u32 = 0x21;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACCEL_Y: u32 = 0x2E;
    pub const SHRINK_H: u32 = 0x32;
    pub const SHRINK_V: u32 = 0x33;
    pub const ANGLE: u32 = 0x34;
    pub const ATTR: u32 = 0x38;
    pub const FLIP: u32 = 0x3A;
    pub const BLINK: u32 = 0x44;
    pub const HITBOX: u32 = 0x48;
    pub const ATTACKS: u32 = 0x4C;
    pub const STUN: u32 = 0x59;
    pub const ATTACK_INDEX: u32 = 0x5C;
    pub const HP: u32 = 0x66;
    pub const MARGIN: u32 = 0x70;
    pub const TIMER: u32 = 0x72;
    pub const FLAGS_13: u32 = 0x13;
    pub const FULL: u8 = 0xFF;
    pub const NONE: u32 = 0xFFFF_FFFF;
    pub const PHASE: u32 = 0x10_E39A;
    pub const MISSION: u32 = 0x10_6ECE;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    /// Debris that floats in (`$0832EC`, `$08336C`, `$083426`).
    pub const DRIFT_GFX: u16 = 0xA4;
    pub const DRIFT_SPEED: u16 = 0x80;
    pub const DRIFT_MID_X: i16 = 0xA0;
    pub const DRIFT_SCRIPT: u32 = 0x2E_6CDC;
    pub const DRIFT_RUN: u32 = 0x08_3348;
    pub const JITTER_RUN: u32 = 0x08_33C4;
    pub const JITTER_RANGE: u16 = 0x50;
    pub const BOB_RUN: u32 = 0x08_3482;
    pub const BOB_STEP: u16 = 8;
    pub const BOB_RADIUS: i16 = 0x80;
    /// Target that breaks a row of the scenery.
    pub const TARGET_GFX: u16 = 0xA7;
    pub const TARGET_MARGIN: u16 = 0x30;
    pub const TARGET_HP: u16 = 0x1E;
    pub const TARGET_SCRIPT: u32 = 0x2E_6C00;
    pub const TARGET_RUN: u32 = 0x08_34E8;
    pub const TARGET_CELLS: u32 = 0x2E_AC8C;
    pub const SND_TARGET: u16 = 0x1037;
    pub const TARGET_DEAD: u32 = 0x08_354E;
    pub const TARGET_POINTS: u32 = 0x100;
    pub const TARGET_DEAD_SCRIPT: u32 = 0x2E_6C16;
    pub const TARGET_DEAD_RUN: u32 = 0x08_3574;
    /// Static ornament.
    pub const PROP_GFX: u16 = 0xAB;
    pub const PROP_SCRIPT: u32 = 0x2E_6D28;
    pub const PROP_RUN: u32 = 0x08_35D4;
    /// Fleeing soldier: three variants and three damage phases.
    pub const RUNNER_SCRIPTS: [u32; 3] = [0x2E_6D38, 0x2E_6DA4, 0x2E_6DA4];
    pub const RUNNER_GFX: u16 = 0xAA;
    pub const RUNNER_HP: u16 = 0x3C;
    pub const RUNNER_ATTR: u16 = 0x8000;
    pub const RUNNER_FLIP_DX: u16 = 0x20;
    pub const RUNNER_ATTACKS: u32 = 0x2E_9698;
    pub const RUNNER_RUN: u32 = 0x08_36C6;
    pub const RUNNER_HURT_HP: i16 = 0x28;
    pub const RUNNER_HURT: u32 = 0x08_3714;
    pub const RUNNER_HURT_SCRIPTS: (u32, u32) = (0x2E_6D4E, 0x2E_6DBA);
    pub const RUNNER_HURT_RUN: u32 = 0x08_373C;
    pub const RUNNER_WOUNDED_HP: i16 = 0x14;
    pub const RUNNER_WOUNDED: u32 = 0x08_378A;
    pub const RUNNER_WOUNDED_SCRIPTS: (u32, u32) = (0x2E_6D6A, 0x2E_6DD6);
    pub const RUNNER_WOUNDED_RUN: u32 = 0x08_37B2;
    pub const RUNNER_DEAD: u32 = 0x08_3800;
    pub const RUNNER_POINTS: u32 = 0x2000;
    pub const RUNNER_LOW_Y: i16 = 0x170;
    pub const RUNNER_SPLASH: (u32, u32) = (0x2E_9A1E, 0x2E_9A30);
    pub const RUNNER_DEAD_SCRIPTS: (u32, u32) = (0x2E_6D86, 0x2E_6DF2);
    pub const RUNNER_DEAD_CELLS: (u32, u32) = (0x2E_ACA0, 0x2E_ACAC);
    pub const RUNNER_CELLS_DX: u16 = 0x18;
    pub const RUNNER_NO_CELLS: u8 = 1;
    pub const RUNNER_FALL_ACCEL: u16 = 0xFFFD;
    pub const RUNNER_FALL_VX: u16 = 0x40;
    pub const RUNNER_FALL_TIME: u16 = 0x5A;
    pub const RUNNER_STUN: u8 = 0xF0;
    pub const RUNNER_FALL_RUN: u32 = 0x08_38E6;
    pub const RUNNER_SOUND_AT: u16 = 0x50;
    pub const SND_RUNNER_FALL: u16 = 0x1054;
    pub const RUNNER_GONE: u32 = 0x08_3926;
    pub const RUNNER_GONE_LIST: u32 = 0x2E_987E;
    pub const RUNNER_GONE_TIME: u16 = 0x1E;
    pub const RUNNER_GONE_RUN: u32 = 0x08_3944;
    /// Sentry that crouches when hit.
    pub const SENTRY_GFX: u16 = 0xA5;
    pub const SENTRY_MARGIN: u16 = 0x10;
    pub const SENTRY_SCRIPT: u32 = 0x2E_6E10;
    pub const SENTRY: u32 = 0x08_39A2;
    pub const SENTRY_RUN: u32 = 0x08_39AE;
    pub const SENTRY_DUCK: u32 = 0x08_39E2;
    pub const SND_SENTRY: u16 = 0x10A9;
    pub const SENTRY_DUCK_TIME: (u16, u16) = (0x0A, 0x23);
    pub const SENTRY_DUCK_RUN: u32 = 0x08_3A0A;
    /// Adornos acorazados.
    pub const PLATE_GFX: [u16; 2] = [0xA5, 0xA7];
    pub const PLATE_SCRIPTS: [u32; 2] = [0x2E_6EBC, 0x2E_6ECC];
    pub const PLATE_RUN: [u32; 2] = [0x08_3A86, 0x08_3AF4];
    /// Tower that releases pieces and its flag.
    pub const TOWER_GFX: u16 = 0xA7;
    pub const TOWER_MARGIN: u16 = 0x100;
    pub const TOWER_SCRIPT: u32 = 0x2E_6EDC;
    pub const TOWER_FLAG: u32 = 0x08_3B92;
    pub const TOWER_RUN: u32 = 0x08_3B64;
    pub const TOWER_EDGE_X: i16 = 0x120;
    pub const FLAG_SCRIPT: u32 = 0x2E_6EEC;
    pub const FLAG_RUN: u32 = 0x08_3BC0;
    pub const FLAG_MIN_X: i16 = -0x80;
    /// Pieces of the tower (`$083C02`), list by mission.
    pub const PIECE: u32 = 0x08_3C02;
    pub const PIECE_LISTS: (u32, u32) = (0x2E_AF1C, 0x2E_AF7E);
    pub const PIECE_LIST_MISSION: u8 = 0x0B;
    pub const LIST_END: u16 = 0xFFFF;
    /// Random loot: falling POW.
    pub const DROP: u32 = 0x03_FEC6;
    pub const DROP_Y: u16 = 0x200;
    pub const DROP_SPREAD: u16 = 0x30;
    /// Calls from scripts.
    pub const SCRIPT_LIST: u32 = 0x2E_5ACA;
    pub const SCRIPT_LISTS: (u32, u32) = (0x2E_5ADC, 0x2E_5A10);
    pub const SND_SCRIPT: u16 = 0x102F;
    pub const PALETTE_STATE: u32 = 0x10_A2D0;
    pub const BLINK_FLAG: u32 = 0x10_A2D1;
    pub const PALETTE_VALUE: u8 = 4;
    pub const PARENT_STATE: u8 = 0x77;
    pub const ATTACK_TABLE: u32 = 0x2E_545E;
}

pub mod miniboss_finale {
    pub const PARENT: u32 = 0x0C;
    pub const PRIORITY: u32 = 0x10;
    pub const LAYER: u32 = 0x11;
    pub const FLAGS_13: u32 = 0x13;
    pub const STATE: u32 = 0x20;
    pub const INDEX: u32 = 0x21;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACCEL_Y: u32 = 0x2E;
    pub const SHRINK_H: u32 = 0x32;
    pub const SHRINK_V: u32 = 0x33;
    pub const ATTR: u32 = 0x38;
    pub const FLIP: u32 = 0x3A;
    pub const SCRIPT: u32 = 0x3C;
    pub const ATTACKS: u32 = 0x48;
    pub const HIT_CLASS: u32 = 0x58;
    pub const HP: u32 = 0x66;
    pub const TIMER: u32 = 0x70;
    pub const COUNT: u32 = 0x72;
    pub const DONE_74: u32 = 0x74;
    pub const ARG_98: u32 = 0x98;
    pub const ARG_99: u32 = 0x99;
    pub const NONE: u32 = 0xFFFF_FFFF;
    pub const FULL: u8 = 0xFF;
    /// Global frame counter and phase bytes.
    pub const FRAME: u32 = 0x10_6F28;
    pub const PHASE: u32 = 0x10_E39A;
    pub const PHASE_B: u32 = 0x10_E39C;
    pub const BLINK: u32 = 0x10_A2D1;
    /// Bit 6 of `+$13`: has already moved with the camera this frame.
    pub const MOVED: u8 = 1 << 6;
    pub const EDGE_X: i16 = 0x140;
    pub const FINAL_EDGE_X: i16 = 0x150;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const HP_MAX: u16 = 0x7FFF;
    // Armoured part (`$083C92`).
    pub const ARMOR_ENTRY: u16 = 0xA6;
    pub const ARMOR_TIME: u16 = 0x30;
    pub const ARMOR_HP: u16 = 0x14;
    pub const ARMOR_SCRIPT: u32 = 0x2E_6F28;
    pub const ARMOR_SOUND: u16 = 0x102E;
    pub const ARMOR_LIST: u32 = 0x2E_9A94;
    pub const ARMOR_DEAD_SCRIPT: u32 = 0x2E_6F3E;
    // Piece with a blit (`$083D6E`/`$083D8E`).
    pub const PANEL_SCRIPTS: [u32; 2] = [0x2E_6F54, 0x2E_6F6A];
    pub const PANEL_SOUND: u16 = 0x1027;
    pub const PANEL_BLITS: [u32; 2] = [0x2E_9C50, 0x2E_9C64];
    pub const PANEL_DY: u16 = 0x10;
    pub const PANEL_LIST: u32 = 0x2E_9AA6;
    // Shooter (`$083E48`).
    pub const GUNNER_ENTRY: u16 = 0x89;
    pub const GUNNER_SCRIPT: u32 = 0x2E_6F80;
    pub const GUNNER_TIME: u16 = 0x50;
    pub const GUNNER_HP: u16 = 0x64;
    pub const GUNNER_ATTR: u16 = 0x8000;
    pub const GUNNER_HIT_SCRIPT: u32 = 0x2E_6F96;
    pub const GUNNER_SOUND: u16 = 0x1023;
    pub const GUNNER_POINTS: u32 = 0x2000;
    pub const GUNNER_LISTS: [u32; 2] = [0x2E_9890, 0x2E_9A82];
    pub const GUNNER_DEAD_SCRIPT: u32 = 0x2E_6FBA;
    pub const GUNNER_JUMP: (u16, u16) = (0x280, 0xFFC0);
    // Row of windows (`$083FA8`, `$083FD0`/`$083FE2`, `$084060`).
    pub const ROW_TIME: u16 = 0xF0;
    pub const ROW: (u8, u16) = (8, 0x20);
    pub const WINDOW_TIME: u16 = 0x20;
    pub const WINDOW_HP: u16 = 0xA;
    pub const WINDOW_SCRIPT: u32 = 0x2E_6FCA;
    pub const WINDOW_CELLS: u32 = 0x2E_ACB8;
    pub const WINDOW_SOUND: u16 = 0x1030;
    pub const WINDOW_POINTS: u32 = 0x500;
    pub const WINDOW_LIST: u32 = 0x2E_9ACA;
    /// By window, 4 blit commands: broken, broken with the left one, broken
    /// with the right one (+0/+8 on breaking, +4/+$C when the next one breaks).
    pub const WINDOW_BLITS: u32 = 0x2E_AA60;
    pub const WINDOW_LEFT_DONE: u8 = 1 << 4;
    pub const WINDOW_RIGHT_DONE: u8 = 1 << 0;
    pub const WINDOW_LAST: i8 = 7;
    pub const WINDOW_END: u8 = 0x11;
    // Falling sign (`$08414C`/`$0841BE`).
    pub const SIGN_ENTRY: u16 = 0xA4;
    pub const SIGN_TIME: u16 = 0x60;
    pub const SIGN_SCRIPT: u32 = 0x2E_6FE0;
    pub const SIGN_DEAD_SCRIPT: u32 = 0x2E_6FF6;
    // Piezas sueltas (`$0841F6`, `$084266`/`$084282`, `$0842D0`).
    pub const LOOSE_TIME: u16 = 0x40;
    pub const LOOSE_SCRIPT: u32 = 0x2E_7006;
    pub const LOOSE_BLIT: u32 = 0x2E_9C78;
    pub const ROW9: (u8, u16) = (9, 0x10);
    pub const TILE_SCRIPT: u32 = 0x2E_701C;
    pub const TILE_BLITS: u32 = 0x2E_AAE0;
    pub const CORE_TIME: u16 = 0x30;
    pub const CORE_SCRIPT: u32 = 0x2E_7032;
    pub const CORE_POINTS: u32 = 0x1000;
    pub const CORE_BLITS: [u32; 2] = [0x2E_9CA0, 0x2E_9CB4];
    pub const CORE_LISTS: [u32; 2] = [0x2E_9B00, 0x2E_9ACA];
    pub const CORE_CELLS: [u32; 2] = [0x2E_ACB8, 0x2E_AE76];
    // Boss (`$084396`, `$084410`, `$0844C0`, `$08450C`).
    pub const BOSS_ENTRY: u16 = 0xA9;
    pub const BOSS_ATTR: u16 = 1;
    pub const BOSS_SCRIPT: u32 = 0x2E_7048;
    pub const BOSS_PHASE_B: u8 = 3;
    pub const BLINK_COUNT: u16 = 0xA;
    pub const BOSS_SOUND: u16 = 0x1033;
    /// `$002C26` with d1–d4: entry, first graphic, length, mode.
    pub const BOSS_ENTRY_ANIM: (u16, u16, u16, u8) = (0x27, 0x129, 2, 1);
    pub const BOSS_BLIT: u32 = 0x2E_A790;
    pub const BOSS_LISTS: [u32; 2] = [0x2E_98D8, 0x2E_98EA];
    pub const BOSS_LIST_ATTR: u16 = 0xC000;
    pub const BOSS_STEPS_DONE: i8 = 9;
    pub const BOSS_PHASE_END: u8 = 2;
    pub const BOSS_END_CELLS: u32 = 0x2E_ACD4;
    pub const BOSS_END_SCRIPT: u32 = 0x2E_7486;
    // Guardian (`$084520`).
    pub const GUARD_TIME: u16 = 0x100;
    pub const GUARD_ATTACKS: u32 = 0x2E_9256;
    // Blinking parts (`$0845EC`…).
    pub const PART_SOUND: u16 = 0x108D;
    pub const PART_POINTS: u32 = 0x1000;
    pub const PART_BLITS: u32 = 0x2E_AB24;
    pub const PARTS: u8 = 45;
    // Remates (`$0846E0`).
    pub const FINALE_COUNT: u8 = 4;
    pub const FINALE_DXY: (u16, u16) = (0x29, 0x80);
    pub const FINALE_STEP_X: u16 = 0x40;
    pub const FINALE_HP: u16 = 0x14;
    pub const FINALE_ANIMS: u32 = 0x2E_7556;
    pub const FINALE_SPAWNS: u32 = 0x2E_B02C;
    pub const FINALE_CHILD_DXY: (u16, u16) = (4, 1);
    pub const FINALE_ATTR: u16 = 0x8000;
    pub const FINALE_LIST: u32 = 0x2E_9ADC;
    // Escorts and step list.
    pub const ESCORTS: [(u16, u16); 10] = [(0x30, 0x20), (0x20, 0x50), (0x40, 0x70), (0x60, 0x10), (0x80, 0x40),
        (0x90, 0x70), (0xB0, 0x20), (0xD0, 0x60), (0xE0, 0x20), (0xF0, 0x70)];
    pub const ESCORT_ATTR: u16 = 0xC000;
    pub const STEP_LIST: u32 = 0x2E_AFE2;
    pub const STEP_LIST_LAST: u32 = 0x38;
    pub const STEP_LIST_END: u16 = 0xFFFF;
    // Tasks of other modules.
    pub const FLASH_BLAST: u32 = 0x07_7FD6;
    pub const NUKE: u32 = 0x08_6586;
    pub const DEBRIS: u32 = 0x05_3886;
    pub const RESCUE: u32 = 0x08_4836;
    pub const RESCUE_LEAD: u32 = 0x08_495E;
    /// Indicadores 1UP/2UP (`$032112`/`$032142`).
    pub const PLAYER_ICONS: [u32; 2] = [0x03_2112, 0x03_2142];
    // Manejadores.
    pub const ARMOR_RUN: u32 = 0x08_3CD6;
    pub const ARMOR_DEAD: u32 = 0x08_3D2A;
    pub const ARMOR_DEAD_RUN: u32 = 0x08_3D50;
    pub const PANEL_RUN: u32 = 0x08_3DC2;
    pub const GUNNER_LOOP: u32 = 0x08_3E8C;
    pub const GUNNER_RUN: u32 = 0x08_3E92;
    pub const GUNNER_HIT: u32 = 0x08_3EEC;
    pub const GUNNER_HIT_RUN: u32 = 0x08_3EFE;
    pub const GUNNER_DEAD: u32 = 0x08_3F26;
    pub const GUNNER_DEAD_RUN: u32 = 0x08_3F76;
    pub const ROW_END: u32 = 0x08_3FC8;
    pub const WINDOW: u32 = 0x08_3FD0;
    pub const WINDOW_RUN: u32 = 0x08_4000;
    pub const WINDOW_BROKEN: u32 = 0x08_4060;
    pub const WINDOW_BROKEN_RUN: u32 = 0x08_40CA;
    pub const SIGN_RUN: u32 = 0x08_4190;
    pub const SIGN_DEAD: u32 = 0x08_41BE;
    pub const SIGN_DEAD_RUN: u32 = 0x08_41D8;
    pub const LOOSE_RUN: u32 = 0x08_421E;
    pub const LOOSE_DEAD: u32 = 0x08_424C;
    pub const LOOSE_END: u32 = 0x08_425E;
    pub const ROW9_END: u32 = 0x08_427A;
    pub const TILE: u32 = 0x08_4282;
    pub const TILE_RUN: u32 = 0x08_42A0;
    pub const CORE_RUN: u32 = 0x08_42F8;
    pub const BOSS_RUN: u32 = 0x08_43E0;
    pub const BOSS_DOWN: u32 = 0x08_4410;
    pub const BOSS_DOWN_RUN: u32 = 0x08_449A;
    pub const BOSS_END: u32 = 0x08_44C0;
    pub const BOSS_END_RUN: u32 = 0x08_44E4;
    pub const BOSS_CLOSE: u32 = 0x08_450C;
    pub const GUARD_RUN: u32 = 0x08_4536;
    pub const BLINKER: u32 = 0x08_45B8;
    pub const BLINKER_RUN: u32 = 0x08_45C6;
    pub const PART: u32 = 0x08_45EC;
    pub const PART_RUN: u32 = 0x08_45F2;
    pub const PART_HIT: u32 = 0x08_4638;
    pub const PART_HIT_RUN: u32 = 0x08_4654;
    pub const PART_HIT2: u32 = 0x08_469A;
    pub const PART_HIT2_RUN: u32 = 0x08_46AA;
    pub const FINALE: u32 = 0x08_46E0;
    pub const FINALE_RUN: u32 = 0x08_47A4;
}

/// Piece that bounces and bursts (`Bounce_*`, `$056066`–`$05626C`).
pub mod bounce {
    /// Task that acts as parent when it is created from another entity.
    pub const SPAWN_PARENT: u32 = 0x10_0800;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const FLIP: u32 = 0x3A;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACCEL_X: u32 = 0x2C;
    pub const ACCEL_Y: u32 = 0x2E;
    pub const FLAGS_5B: u32 = 0x5B;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const ATTR: u32 = 0x38;
    pub const BLINK: u32 = 0x5C;
    /// Palettes alternated every 4 frames (`+$14` = the current one).
    pub const PALETTE: u32 = 0x14;
    pub const PALETTE_A: u32 = 0x16;
    pub const PALETTE_B: u32 = 0x18;
    pub const ATTACKS: u32 = 0x4C;
    pub const ATTR_FLY: u16 = 0xD000;
    pub const ATTR_BLAST: u16 = 0xC000;
    pub const ATTR_MASK: u16 = 0xFFE3;
    pub const ATTR_SET: u16 = 0x0010;
    /// Start: X offset and speed (in its facing), descent.
    pub const START_DX: u16 = 0x18;
    pub const START_VX: u16 = 0x180;
    pub const START_DY: u16 = 0x18;
    pub const ENTRIES: [u16; 2] = [0x12, 0x13];
    pub const BLAST_ENTRY: u16 = 0x16B;
    pub const BLAST_SOUND: u16 = 0x1022;
    pub const BLAST_ATTACKS: u32 = 0x29_CCA6;
    pub const SCRIPT_FLY: u32 = 0x29_CDA4;
    pub const SCRIPT_REST: u32 = 0x29_CDB6;
    pub const SCRIPT_REST2: u32 = 0x29_CFA8;
    pub const SCRIPT_FIZZLE: u32 = 0x29_CFD2;
    pub const SCRIPT_BLAST: u32 = 0x29_D01A;
    pub const VIEW: u32 = 0x05_5CC8;
    pub const TASK: u32 = 0x05_608E;
    pub const FLY: u32 = 0x05_610C;
    pub const REST: u32 = 0x05_617A;
    pub const REST_RUN: u32 = 0x05_6194;
    pub const REST2: u32 = 0x05_61AE;
    pub const REST2_RUN: u32 = 0x05_61C0;
    pub const FIZZLE: u32 = 0x05_61DA;
    pub const FIZZLE_RUN: u32 = 0x05_61EC;
    pub const BLAST: u32 = 0x05_6204;
    pub const BLAST_RUN: u32 = 0x05_625C;
}

/// Transport with a squad (`TaskHandler_081908` … `$083254`): the vehicle
/// (leader), its 6 pieces, the smoking piece that releases troops, the two side
/// pieces that fire, the troops, the escort and the debris. Original:
/// `asm/enemies/squad/para_squad_module_081816.s`.
pub mod squad_carrier {
    pub const PARENT: u32 = 0x0C;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACCEL_X: u32 = 0x2C;
    pub const ACCEL_Y: u32 = 0x2E;
    pub const ANGLE: u32 = 0x34;
    pub const SPEED: u32 = 0x36;
    pub const ATTR: u32 = 0x38;
    pub const FLIP: u32 = 0x3A;
    pub const STATE: u32 = 0x20;
    pub const DONE: u32 = 0x21;
    pub const TIMER_1C: u32 = 0x1C;
    pub const ESCORT_FLAG: u32 = 0x45;
    pub const ATTACKS: u32 = 0x48;
    pub const ATTACKER: u32 = 0x50;
    pub const HIT_CLASS: u32 = 0x58;
    pub const FLAGS_13: u32 = 0x13;
    pub const LINK_5A: u32 = 0x5A;
    pub const STEP: u32 = 0x5C;
    pub const SUB: u32 = 0x5E;
    pub const HP: u32 = 0x66;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const TIMER: u32 = 0x70;
    /// Commands to the pieces (bits 0–7) and hardness.
    pub const ORDERS: u32 = 0x72;
    pub const HARD: u32 = 0x73;
    pub const TURN: u32 = 0x74;
    pub const COUNT: u32 = 0x7A;
    pub const HOLD: u32 = 0x7B;
    pub const SLOT: u32 = 0x7C;
    pub const SIDES: u32 = 0x7D;
    pub const BOB: u32 = 0x7E;
    pub const BURSTS: u32 = 0x7F;
    pub const ANCHOR_X: u32 = 0x80;
    pub const ANCHOR_Y: u32 = 0x82;
    pub const TARGET: u32 = 0x94;
    /// Global frame counter and game state bytes.
    pub const FRAME: u32 = 0x10_6F28;
    pub const INPUT_LOCK: u32 = 0x10_6ED3;
    pub const SCENE_LOCK: u32 = 0x10_6ED2;
    pub const BOSS_DOWN: u32 = 0x10_A2D1;
    pub const ESCORT_FLAG_G: u32 = 0x10_E39A;
    /// Edges of the X range and turning margin.
    pub const EDGE_LEFT: i16 = 0x20;
    pub const EDGE_RIGHT: i16 = 0x120;
    pub const TURN_LEFT: i16 = 0x30;
    pub const AIM_DY: u16 = 0x38;
    pub const AIM_BASE: u16 = 0x24;
    pub const AIM_MAX: i16 = 6;
    pub const ESCORT_X: i16 = 0x120;
    pub const STATE_DOWN: u8 = 0x77;
    pub const ATTR_MASK: u16 = 0xFFE3;
    pub const NONE: u32 = 0xFFFF_FFFF;
    // Leader.
    pub const SND_START: u16 = 0x28;
    pub const CHILDREN: u8 = 6;
    pub const LEADER_SIDES: u8 = 3;
    pub const LEADER_ATTACKS: u32 = 0x2E_3F76;
    pub const LEADER_ENTRY: u16 = 0x72;
    pub const LEADER_TIMER: u16 = 0xF;
    pub const LEADER_HP: u32 = 0x2B_E016;
    pub const LEADER_ANIMS: u32 = 0x2E_541E;
    pub const BOB_A: u32 = 0x2E_590A;
    pub const BOB_B: u32 = 0x2E_58EA;
    pub const BOB_C: u32 = 0x2E_592A;
    pub const SPEED_TABLE: [u32; 2] = [0x2B_E732, 0x2B_E7B4];
    pub const TURN_ACCEL: u16 = 0x20;
    pub const BRAKE_ACCEL: u16 = 0x60;
    pub const SCRIPT_TURN_LEFT: u32 = 0x2E_5B30;
    pub const SCRIPT_TURN_RIGHT: u32 = 0x2E_5B7A;
    pub const HARD_TABLES: [u32; 2] = [0x2B_E098, 0x2B_E11A];
    pub const SND_DEATH_STOP: u16 = 0x1071;
    pub const DEATH_TIME: u16 = 0xB4;
    pub const DEATH_WRECK_AT: u16 = 0x3C;
    pub const DEATH_SOUND_AT: u16 = 0x6E;
    pub const SND_DEATH: u16 = 0x1033;
    pub const SND_DEATH_B: u16 = 0x1032;
    pub const DEATH_WRECK: u32 = 0x2E_5AEE;
    // Piezas.
    pub const PIECE_ENTRY: u16 = 0x71;
    pub const PIECE_TIMER: u16 = 0xD;
    pub const PIECE_HP: u32 = 0x2B_E21E;
    pub const PIECE_ANIMS: u32 = 0x2E_542E;
    pub const PIECE_DEAD_ANIMS: u32 = 0x2E_5446;
    pub const PAIR_A: u32 = 0x2E_5A22;
    pub const PAIR_B: u32 = 0x2E_597A;
    pub const PAIR_ATTR: u16 = 0xC000;
    // Smoking piece.
    pub const SMOKE_ANCHOR_Y: u16 = 0x38;
    pub const SMOKE_STEP: u16 = 3;
    pub const SMOKE_TIME: [u32; 2] = [0x2B_E322, 0x2B_E3A4];
    pub const SMOKE_DROP_TIME: [u32; 2] = [0x2B_E62E, 0x2B_E6B0];
    pub const SMOKE_SCRIPT: u32 = 0x2E_5C98;
    pub const SND_DROP: u16 = 0x1099;
    pub const SMOKE_NOTIFY_AT: i16 = 0xF;
    pub const SMOKE_LIST_A: u32 = 0x2E_5AA6;
    pub const SMOKE_LIST_B: u32 = 0x2E_59FE;
    pub const SMOKE_DOWN_SCRIPT: u32 = 0x2E_5D20;
    pub const TROOPS: u8 = 10;
    // Piezas laterales.
    pub const SIDE_ANCHOR: [(u16, u16); 2] = [(0x4D, 0x2E), (0xFFC0, 0x2A)];
    pub const SIDE_TIMER: u16 = 0xE;
    pub const SIDE_HP: u32 = 0x2B_E19C;
    pub const SIDE_ATTACKS: u32 = 0x2E_3FCA;
    pub const SIDE_TIME: [u32; 2] = [0x2B_E426, 0x2B_E4A8];
    pub const SIDE_SCRIPT: u32 = 0x2E_5D2C;
    pub const SIDE_MODES: u32 = 0x2E_5846;
    pub const SIDE_WALK_TIME: u16 = 0x1E;
    pub const SIDE_ANIMS: u32 = 0x2E_5832;
    pub const SIDE_LAST_STEP: i16 = 4;
    pub const SIDE_PAUSE_SCRIPT: u32 = 0x2E_5E94;
    pub const SIDE_BURSTS: [u32; 2] = [0x2B_E836, 0x2B_E8B8];
    pub const SIDE_RATE: [u32; 2] = [0x2B_E93A, 0x2B_E9BC];
    pub const SIDE_FIRE_SCRIPT: u32 = 0x2E_5F4A;
    pub const SIDE_ROUNDS: u16 = 5;
    pub const SIDE_END_SCRIPT: u32 = 0x2E_60A0;
    pub const SIDE_WRECK_SCRIPT: u32 = 0x2E_6142;
    pub const SIDE_WRECK_DY: u16 = 8;
    pub const SIDE_HIT_SOUNDS: u32 = 0x05_E766;
    // Troops and shots.
    pub const TROOP_ENTRY: u16 = 0x74;
    pub const TROOP_PATHS: u32 = 0x2E_54A2;
    pub const TROOP_ANIMS: u32 = 0x2E_547A;
    pub const DROPPER_SCRIPT: u32 = 0x2E_62FC;
    pub const DROPPER_DY: u16 = 0x38;
    pub const SCATTER_DX: u32 = 0x2E_55D6;
    pub const SCATTER_DY: u16 = 0x18;
    pub const SCATTER_VEL: u32 = 0x2E_560E;
    pub const SCATTER_ENTRY: u16 = 0x76;
    pub const SCATTER_SCRIPT: u32 = 0x2E_69E4;
    pub const SCATTER_VIEW: u32 = 0x2E_5416;
    pub const BOUNCER_ENTRY: u16 = 0x75;
    pub const BOUNCER_SCRIPT: u32 = 0x2E_6152;
    pub const ESCAPE_PATHS: u32 = 0x2E_571A;
    pub const ESCAPE_JUMPS: u8 = 6;
    pub const ESCAPE_ATTR: u16 = 0x4000;
    pub const RUNNER_ENTRY: u16 = 0x73;
    pub const RUNNER_ATTR: u16 = 0xD000;
    pub const RUNNER_HP: u32 = 0x2B_E2A0;
    pub const RUNNER_SCRIPT: u32 = 0x2E_6908;
    pub const RUNNER_KNOCK_DY: u16 = 0xF800;
    pub const RUNNER_FLY_SCRIPT: u32 = 0x2E_6940;
    pub const RUNNER_FLY_VY: u16 = 0xFFC0;
    pub const RUNNER_BURN_SCRIPT: u32 = 0x2E_6956;
    pub const SND_RUNNER_DEATH: u16 = 0x109F;
    pub const MUZZLE_ENTRY: u16 = 0x193;
    pub const MUZZLE_SCRIPT: u32 = 0x2E_6728;
    pub const SHELL_ENTRY: u16 = 0xD2;
    pub const SHELL_ATTR: u16 = 0xC000;
    pub const SHELL_SCRIPT: u32 = 0x2E_E4E8;
    pub const IMPACT_ENTRY: u16 = 0x1B4;
    pub const IMPACT_DX: u32 = 0x2E_588E;
    pub const IMPACT_GROUND: (u16, u16) = (0xE4C, 0x68);
    pub const IMPACT_ATTR: u16 = 0x8000;
    pub const IMPACT_SCRIPT: u32 = 0x2E_687E;
    pub const BOMB_COS: u32 = 0x2C_07AC;
    pub const BOMB_SIN: u32 = 0x2C_072C;
    pub const BOMB_SPEED: i32 = 0x2000;
    pub const BOMB_ENTRY: u16 = 2;
    pub const BOMB_ATTR: u16 = 0xD000;
    pub const BOMB_SCRIPT: u32 = 0x2E_68F0;
    pub const BOMB_BURST: u32 = 0x03_1D26;
    pub const CASING_ENTRY: u16 = 0x76;
    pub const CASING_VEL: (u16, u16) = (0x10, 0xC0);
    pub const CASING_SCRIPT: u32 = 0x2E_6AEA;
    pub const SMOKE_ATTR: u16 = 0xC000;
    pub const SMOKE_PUFF_SCRIPT: u32 = 0x2E_6992;
    pub const SHARD_ENTRIES: u32 = 0x2E_596A;
    pub const SHARD_ANIMS: u32 = 0x2E_594A;
    pub const SHARD_SPEED: u16 = 0x800;
    pub const SOLDIER_DXY: u32 = 0x2E_5852;
    pub const SOLDIER_VEL: u32 = 0x2E_586A;
    pub const FIRE_DXY: u32 = 0x2E_58AE;
    pub const FIRE_VEL: u32 = 0x2E_58C6;
    pub const SND_FIRE: u16 = 0x10FF;
    pub const BOMB_DXY: u32 = 0x2E_589A;
    pub const BOMB_ANGLE_MAX: u16 = 0x80;
    pub const SCRAP_LIST: u32 = 0x2E_5AB8;
    // Handlers (start and loops).
    pub const LEADER_A: u32 = 0x08_19E0;
    pub const LEADER_A_RUN: u32 = 0x08_1A0A;
    pub const LEADER_B: u32 = 0x08_1A30;
    pub const LEADER_B_RUN: u32 = 0x08_1A5A;
    pub const LEADER_C: u32 = 0x08_1A82;
    pub const LEADER_ACCEL_L: u32 = 0x08_1ACE;
    pub const LEADER_ACCEL_R: u32 = 0x08_1AFC;
    pub const LEADER_CRUISE: u32 = 0x08_1B12;
    pub const LEADER_DRIVE: u32 = 0x08_1B22;
    pub const LEADER_BRAKE: u32 = 0x08_1B4E;
    pub const LEADER_BRAKE_L: u32 = 0x08_1B64;
    pub const LEADER_BRAKE_R: u32 = 0x08_1B82;
    pub const LEADER_STOP: u32 = 0x08_1B94;
    pub const LEADER_STOP_RUN: u32 = 0x08_1BC6;
    pub const LEADER_DEATH: u32 = 0x08_1BEE;
    pub const LEADER_DEATH_RUN: u32 = 0x08_1C5E;
    pub const PIECE: u32 = 0x08_1CD6;
    pub const PIECE_RUN: u32 = 0x08_1D26;
    pub const PIECE_DEAD: u32 = 0x08_1D64;
    pub const PIECE_DEAD_RUN: u32 = 0x08_1DA0;
    pub const SMOKE: u32 = 0x08_1DB0;
    pub const SMOKE_RUN: u32 = 0x08_1E0E;
    pub const SMOKE_DROP: u32 = 0x08_1E4E;
    pub const SMOKE_DROP_RUN: u32 = 0x08_1E90;
    pub const SMOKE_DROP_AIM: u32 = 0x08_1EC6;
    pub const SMOKE_EMPTY: u32 = 0x08_1F0A;
    pub const SMOKE_WAIT: u32 = 0x08_1F42;
    pub const SMOKE_RESET: u32 = 0x08_1F68;
    pub const SMOKE_DOWN: u32 = 0x08_1FAC;
    pub const SMOKE_DOWN_RUN: u32 = 0x08_1FCC;
    pub const SMOKE_DEAD: u32 = 0x08_1FF0;
    pub const SMOKE_DEAD_RUN: u32 = 0x08_201A;
    pub const SIDE_R: u32 = 0x08_2052;
    pub const SIDE_L: u32 = 0x08_2062;
    pub const SIDE_RUN: u32 = 0x08_20DA;
    pub const SIDE_WALK: u32 = 0x08_20FE;
    pub const SIDE_WALK_ANIM: u32 = 0x08_210C;
    pub const SIDE_WALK_RUN: u32 = 0x08_211E;
    pub const SIDE_DROP: u32 = 0x08_2160;
    pub const SIDE_DROP_RUN: u32 = 0x08_218A;
    pub const SIDE_BACK: u32 = 0x08_21BC;
    pub const SIDE_BACK_RUN: u32 = 0x08_21CE;
    pub const SIDE_PAUSE: u32 = 0x08_21FC;
    pub const SIDE_PAUSE_RUN: u32 = 0x08_220E;
    pub const SIDE_FIRE: u32 = 0x08_2226;
    pub const SIDE_FIRE_RUN: u32 = 0x08_228C;
    pub const SIDE_END: u32 = 0x08_2314;
    pub const SIDE_END_RUN: u32 = 0x08_232C;
    pub const SIDE_RESET: u32 = 0x08_2344;
    pub const SIDE_DEATH: u32 = 0x08_2388;
    pub const SIDE_DEATH_RUN: u32 = 0x08_23F6;
    pub const KILL: u32 = 0x08_2456;
    pub const FINISH: u32 = 0x08_2464;
    pub const BURN: u32 = 0x08_246C;
    pub const TROOP: u32 = 0x08_2480;
    pub const TROOP_RUN: u32 = 0x08_24D6;
    pub const DROPPER: u32 = 0x08_2514;
    pub const DROPPER_RUN: u32 = 0x08_253A;
    pub const SCATTER: u32 = 0x08_2562;
    pub const SCATTER_RUN: u32 = 0x08_25F2;
    pub const BOUNCER: u32 = 0x08_2626;
    pub const BOUNCER_RUN: u32 = 0x08_2642;
    pub const ESCAPE: u32 = 0x08_267C;
    pub const ESCAPE_RUN: u32 = 0x08_269E;
    pub const RUNNER: u32 = 0x08_2720;
    pub const RUNNER_RUN: u32 = 0x08_2762;
    pub const RUNNER_TAIL: u32 = 0x08_27FE;
    pub const RUNNER_FLY: u32 = 0x08_283C;
    pub const RUNNER_FLY_RUN: u32 = 0x08_285A;
    pub const RUNNER_BURN: u32 = 0x08_2884;
    pub const RUNNER_BURN_RUN: u32 = 0x08_28A8;
    pub const RUNNER_BLAST: u32 = 0x08_28D2;
    pub const RUNNER_DEATH: u32 = 0x08_28E0;
    pub const MUZZLE: u32 = 0x08_28EE;
    pub const MUZZLE_RUN: u32 = 0x08_290A;
    pub const SHELL: u32 = 0x08_292C;
    pub const SHELL_RUN: u32 = 0x08_297E;
    pub const IMPACT: u32 = 0x08_29AC;
    pub const IMPACT_RUN: u32 = 0x08_2A32;
    pub const BOMB: u32 = 0x08_2A66;
    pub const BOMB_RUN: u32 = 0x08_2AE2;
    pub const CASING: u32 = 0x08_2B46;
    pub const CASING_RUN: u32 = 0x08_2B84;
    pub const PUFF: u32 = 0x08_2BB8;
    pub const PUFF_RUN: u32 = 0x08_2BE0;
    pub const SHARD: u32 = 0x08_2C08;
    pub const ESCORT: u32 = 0x08_2C54;
    /// Tasks of other modules created here.
    pub const SMALL_BLAST: u32 = 0x07_7E10;
    pub const FLASH_BLAST: u32 = 0x07_7FD6;
    pub const STD_BLAST: u32 = 0x07_7F22;
}

/// Loose animated objects by template (`Drop_*`, `$046322`–`$0465DE`).
pub mod drops {
    /// Variant 1..16 (0 = random), direction, type (row of the tables), shrink
    /// (0 = real size) and whether it carries a final boss piece.
    pub const VARIANT: u32 = 0x98;
    pub const DIR: u32 = 0x99;
    pub const KIND: u32 = 0x9A;
    pub const SHRINK: u32 = 0x9B;
    pub const WITH_PART: u32 = 0x9C;
    /// Drawing fields: flip, graphic, shrinks, X speed and key.
    pub const FLIP: u32 = 0x3A;
    pub const GFX: u32 = 0x3C;
    pub const SHRINK_H: u32 = 0x32;
    pub const SHRINK_V: u32 = 0x33;
    pub const VEL_X: u32 = 0x28;
    pub const ATTR: u32 = 0x38;
    /// Tables: 4 pointers (by type) to 16 templates, 16 graphics, 4×4 matrix of
    /// templates (variant × type), view margins and script of the thrown one.
    pub const TEMPLATE_ROWS: u32 = 0x28_DBC6;
    pub const GFX_TABLE: u32 = 0x28_DB86;
    pub const TEMPLATE_MATRIX: u32 = 0x28_DC4E;
    pub const VIEW: u32 = 0x28_DB7E;
    pub const THROWN_SCRIPT: u32 = 0x28_DC6E;
    pub const THROWN_VIEW: u32 = 0x28_DC46;
    /// Thrown one: initial attribute and bits of `+$38` (2–4 are cleared, 4 is
    /// set).
    pub const THROWN_ATTR: u16 = 0x8000;
    pub const THROWN_ATTR_MASK: u16 = 0xFFE3;
    pub const THROWN_ATTR_SET: u16 = 0x0010;
    /// Graphics and templates of the fixed entries.
    pub const GFX_4F: u32 = 0x23_3C16;
    pub const GFX_F2: u32 = 0x24_D800;
    pub const GFX_1B: u32 = 0x23_603A;
    pub const GFX_6D: u32 = 0x23_AC84;
    pub const GFX_2C: u32 = 0x23_C778;
    pub const GFX_2B: [u32; 3] = [0x23_9A4E, 0x23_D4A0, 0x24_C3E2];
    pub const GFX_3A: u32 = 0x23_A068;
    pub const GFX_TABLE_A: u32 = 0x24_9BD4;
    pub const GFX_TABLE_B: u32 = 0x24_9C0C;
    pub const TMPL_4F: u16 = 0x4F;
    pub const TMPL_F2: u16 = 0xF2;
    pub const TMPL_1B: u16 = 0x1B;
    pub const TMPL_6D: u16 = 0x6D;
    pub const TMPL_2C: u16 = 0x2C;
    pub const TMPL_2B: u16 = 0x2B;
    pub const TMPL_3A: u16 = 0x3A;
    pub const TMPL_12F: u16 = 0x12F;
    /// Manejadores.
    pub const RUN: u32 = 0x04_6390;
    pub const FINISH: u32 = 0x04_63BA;
    pub const THROWN_RUN: u32 = 0x04_65B4;
    pub const THROWN_FINISH: u32 = 0x04_65DE;
    /// Final boss piece hung from the variant with a table.
    pub const PART: u32 = 0x07_23D2;
    pub const PART_CLEAR: u32 = 0x98;
}

/// Weapon dropped by the player (`DroppedWeapon_*`).
pub mod dropped_weapon {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const ATTR_SET: u16 = 0x18;
    /// Weapon of the owner (`+$6D`): with 2 it uses the first graphic.
    pub const OWNER_WEAPON: u32 = 0x6D;
    pub const WEAPON_ALT: u8 = 2;
    pub const GFX: (u16, u16) = (0x176, 0x177);
    pub const SCRIPT: u32 = 0x27_A28E;
    /// Throw: X speed (forward), Y speed and gravity.
    pub const SPAWN_VEL: (u16, u16) = (0xFEF0, 0x050C);
    pub const SPAWN_ACC_Y: u16 = 0xFFC9;
    pub const BOUNCE_VEL: (u16, u16) = (0xFF67, 0x03FC);
    pub const BOUNCE_ACC_Y: u16 = 0xFFBC;
    /// Counters loaded on bouncing.
    pub const BOUNCE_TIMERS: [u32; 2] = [0x45, 0x44];
    pub const BOUNCE_TIME: u8 = 0x28;
    /// Blinking: bit that alternates on each frame of the bounce.
    pub const BLINK: u32 = 0x12;
    pub const BLINK_BIT: u8 = 0x08;
    pub const FLAGS_46: u32 = 0x46;
    pub const FLAG_46_CLEAR: u8 = 0x01;
    pub const FLY: u32 = 0x03_8C42;
    pub const BOUNCE: u32 = 0x03_8C70;
    pub const BOUNCE_RUN: u32 = 0x03_8CB4;
    pub const FREE: u32 = 0x03_8CEE;
}

/// Sign of the scene (`Sign_Tmpl28_060420`).
pub mod sign {
    pub const ATTR: u32 = 0x38;
    pub const ATTR_INIT: u16 = 0x8000;
    pub const FACING: u32 = 0x3A;
    pub const SCALE: [u32; 2] = [0x32, 0x33];
    pub const GFX: u16 = 0xE;
    /// Routine of the child task it leaves at the end.
    pub const CHILD: u32 = 0x70;
    /// Placement data inherited by the child.
    pub const PLACEMENT: [u32; 2] = [0x98, 0x9C];
    /// Out of view margins.
    pub const MARGINS: u32 = 0x2C_2314;
    /// Variants (every `$20` bytes from `FIRST`): script and child.
    pub const FIRST: u32 = 0x06_0420;
    pub const STRIDE: u32 = 0x20;
    pub const KINDS: [(u32, u32); 5] = [
        (0x2C_21DC, 0x05_73A2),
        (0x2C_21DC, 0x05_72BE),
        (0x2C_09AC, 0x05_73A2),
        (0x2C_09AC, 0x05_72BE),
        (0x2C_226A, 0x05_8F58),
    ];
    pub const RUN: u32 = 0x06_04E4;
    pub const IDLE: u32 = 0x06_052A;
}

/// Enemy of type `$46` (`Enemy46_*`).
pub mod enemy46 {
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_INIT: u16 = 0x8000;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const ATTR_SET: u16 = 0x18;
    pub const FACING: u32 = 0x3A;
    /// `+$5A` bit 5: has reached an edge.
    pub const FLAGS_5A: u32 = 0x5A;
    pub const AT_EDGE: u8 = 1 << 5;
    pub const TIMER: u32 = 0x70;
    pub const TURNS: u32 = 0x80;
    /// Placement parameters: initial turn, variant (object and death) and
    /// whether it makes the entrance.
    pub const P_FACING: u32 = 0x99;
    pub const ALT: u32 = 0x9A;
    pub const P_INTRO: u32 = 0x9D;
    pub const GFX: (u16, u16) = (0x1A, 0x19F);
    pub const SPEED_TABLE: u32 = 0x2B_7716;
    pub const S_INTRO: u32 = 0x2E_2286;
    pub const S_WALK: u32 = 0x29_B744;
    pub const S_STOP: u32 = 0x29_B7C8;
    pub const S_TURN: u32 = 0x29_BFB8;
    /// Waiting poses (4 pointers; `$FFFFFFFF` = keep the current one).
    pub const WAIT_SCRIPTS: u32 = 0x28_DC36;
    pub const WAIT_RAND: u16 = 0x1F;
    pub const WAIT_MIN: u16 = 0x14;
    /// Dropped object: field of the task with its data and downward push.
    pub const DROP_FIELD: u16 = 0x9B;
    pub const DROP_DY: u16 = 4;
    pub const INTRO: u32 = 0x04_6192;
    pub const WALK: u32 = 0x04_61BC;
    pub const WALK_RUN: u32 = 0x04_61EA;
    pub const STOP: u32 = 0x04_6260;
    pub const STOP_RUN: u32 = 0x04_6272;
    pub const TURN: u32 = 0x04_628A;
    pub const TURN_RUN: u32 = 0x04_62A0;
    pub const WAIT: u32 = 0x04_62C0;
    pub const WAIT_RUN: u32 = 0x04_62FE;
    pub const FREE: u32 = 0x04_63BA;
    pub const SMOKE_DEATH: u32 = 0x04_ABC0;
}

/// Death between two smokes (`HumanDeath_SpawnSmokePair_04abc0`).
pub mod human_smoke {
    pub const Y: u32 = 0x24;
    pub const CHILD: u32 = 0x04_AC3A;
    pub const CHILD_DY: u16 = 0x18;
    /// Graphic of the cloud (with blood, without blood).
    pub const GFX: (u16, u16) = (0x19F, 0x1A3);
    pub const SCRIPT: u32 = 0x04_BB44;
    pub const CHILD_GFX: u16 = 0xD;
    pub const CHILD_SCRIPT: u32 = 0x04_BB4A;
    pub const RUN: u32 = 0x04_AC04;
    pub const FREE: u32 = 0x04_AC32;
}

/// Melee guard (`MeleeGuard_*`).
pub mod melee_guard {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_INIT: u16 = 0x8000;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const ATTR_SET: u16 = 0x18;
    pub const FACING: u32 = 0x3A;
    pub const ANIM_SLOT: u32 = 0x5C;
    /// Base and alternate (attack) script, on ground mark, tracking active,
    /// awake, cooldown (word; its low byte is also the attack timer), health,
    /// exit routine, chosen attack, variant and target.
    pub const BASE_SCRIPT: u32 = 0x70;
    pub const ALT_SCRIPT: u32 = 0x74;
    pub const GROUNDED: u32 = 0x78;
    pub const TRACKING: u32 = 0x79;
    pub const AWAKE: u32 = 0x7A;
    pub const COOLDOWN: u32 = 0x7C;
    pub const ATTACK_TIMER: u32 = 0x7D;
    pub const LIFE: u32 = 0x7E;
    pub const EXIT: u32 = 0x80;
    pub const ATTACK: u32 = 0x84;
    pub const VARIANT: u32 = 0x85;
    pub const TARGET: u32 = 0x86;
    /// Placement parameters: area, cooldown, attack and health.
    pub const P_ZONE: u32 = 0x98;
    pub const P_COOLDOWN: u32 = 0x99;
    pub const P_ATTACK: u32 = 0x9A;
    pub const P_LIFE: u32 = 0x9B;
    pub const GFX: u16 = 0xE;
    pub const SHADOW: u32 = 0x07_76E2;
    /// Variants: base script, alternate script, tracking and exit.
    pub const VARIANTS: [(u32, u32, u8, u32); 2] = [
        (0x29_B8EE, 0x29_BB4C, 1, 0x05_8FC2),
        (0x28_8394, 0x2B_6596, 0, 0x05_8F82),
    ];
    /// Variant B: script and attack (facing / with its back to the player).
    pub const FACE_ATTACK: [(u32, u8); 2] = [(0x2B_6596, 7), (0x2B_6644, 8)];
    pub const COOLDOWN_TABLE: u32 = 0x2B_74EC;
    pub const ATTACK_TABLE: u32 = 0x2B_746A;
    /// Edge of the area: `ZONE_EDGE` − area · 8.
    pub const ZONE_EDGE: u16 = 0x140;
    /// On screen: `x − VIEW_X.0 < VIEW_X.1`.
    pub const VIEW_X: (u16, u16) = (0x30, 0xF0);
    /// Melee box: half width in X and height in Y.
    pub const MELEE_BOX: (u16, u16) = (0x20, 0x40);
    pub const NEAR_DY: i16 = 0x40;
    pub const ATTACK_NEAR: u8 = 6;
    pub const ATTACK_FAR: u8 = 0x10;
    pub const FRAME: u32 = 0x10_6F28;
    pub const THINK_MASK: u8 = 0x1F;
    pub const S_IDLE: u32 = 0x29_B956;
    pub const S_RECOVER: u32 = 0x28_8414;
    pub const S_RETREAT: u32 = 0x28_83F4;
    pub const REAPPLY: u32 = 0x04_2682;
    pub const RUN: u32 = 0x04_2692;
    pub const IDLE: u32 = 0x04_26D8;
    pub const IDLE_RUN: u32 = 0x04_26EA;
    pub const RECOVER: u32 = 0x04_2710;
    pub const RECOVER_RUN: u32 = 0x04_2722;
    pub const APPROACH: u32 = 0x04_2740;
    pub const APPROACH_RUN: u32 = 0x04_2756;
    pub const RETREAT: u32 = 0x04_2794;
    pub const RETREAT_RUN: u32 = 0x04_27A6;
    pub const EXIT_A: u32 = 0x05_8FC2;
    pub const SOLDIER: u32 = 0x05_8F1E;
}

/// Critter nest and its swarm (`Nest_*`, `Swarmer_*`).
pub mod nest {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_Y: u32 = 0x2E;
    pub const ANGLE: u32 = 0x34;
    pub const FACING: u32 = 0x3A;
    pub const HITBOX: u32 = 0x48;
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    pub const HITBOX_BOX: u32 = 0x2F_414A;
    /// The nest's `+$20` nonzero: the swarm flees.
    pub const ALARM: u32 = 0x20;
    /// `FLAGS2` bit 3: does not take hits.
    pub const NO_HIT: u8 = 1 << 3;
    pub const HEALTH: u32 = 0x66;
    pub const HEALTH_INIT: u16 = 0x64;
    /// `+$5C` = 0: watches its owner's hit box.
    pub const FREE_STANDING: u32 = 0x5C;
    pub const TIMER: u32 = 0x70;
    /// Critters left to release (parameter).
    pub const SWARM: u32 = 0x9A;
    pub const SWARM_DEFAULT: u8 = 3;
    pub const GFX: u16 = 0x125;
    pub const S_IDLE: u32 = 0x2F_41F2;
    pub const S_HIT: [u32; 3] = [0x2F_4202, 0x2F_4284, 0x2F_4306];
    pub const S_DESTROYED: u32 = 0x2F_4388;
    pub const S_SWARMER: u32 = 0x2F_440A;
    pub const FALL_VEL_Y: u16 = 0xFF80;
    pub const FALL_ACC_Y: u16 = 0xFFC0;
    /// Centre of the nest relative to its position (subtracts X, subtracts Y).
    pub const NEST_CENTER: (u16, u16) = (0xC, 0x18);
    /// Base flight speed (plus 0..255) and that of the escape.
    pub const SWARM_SPEED: u16 = 0x180;
    pub const FLEE_SPEED: u16 = 0x300;
    pub const FLEE_FRAMES: u16 = 4;
    /// Waiting loops (intact and after each hit) and their hits.
    pub const STAGE: [u32; 4] = [0x08_E7A6, 0x08_E822, 0x08_E8B0, 0x08_E93E];
    pub const STAGE_RUN: [u32; 4] = [0x08_E7A6, 0x08_E834, 0x08_E8C2, 0x08_E950];
    pub const HIT: [u32; 4] = [0x08_E7DE, 0x08_E86C, 0x08_E8FA, 0x08_E988];
    pub const HIT_RUN: [u32; 3] = [0x08_E7F0, 0x08_E87E, 0x08_E90C];
    pub const AFTER_HIT: [u32; 3] = [0x08_E822, 0x08_E8B0, 0x08_E93E];
    pub const DESTROYED_RUN: u32 = 0x08_E9A2;
    pub const DESTROYED_WAIT: u32 = 0x08_E9D4;
    pub const FALL_RUN: u32 = 0x08_EA16;
    pub const SWARMER: u32 = 0x08_EB56;
    pub const SWARMER_AIM_PARENT: u32 = 0x08_EB6C;
    pub const SWARMER_AIM_RANDOM: u32 = 0x08_EB96;
    pub const SWARMER_RUN: u32 = 0x08_EBF6;
    pub const SWARMER_FLEE: u32 = 0x08_EC50;
    pub const SWARMER_FLEE_RUN: u32 = 0x08_ECB0;
    /// Invisible nest (template 187): critters to release, hit box and frames
    /// of alarm after a hit.
    pub const HIDDEN_SWARM: u32 = 0x98;
    pub const HIDDEN_BOX: u32 = 0x2F_419E;
    pub const ALARM_FRAMES: u16 = 0x14;
    pub const HIDDEN_RUN: u32 = 0x08_EAB8;
    pub const HIDDEN_HIT: u32 = 0x08_EAEE;
    pub const HIDDEN_WAIT: u32 = 0x08_EB02;
    pub const HIDDEN_WAIT_RUN: u32 = 0x08_EB0C;
    /// Loose critter: base speed (plus 0..255) and its routines.
    pub const WANDER_SPEED: u16 = 0x100;
    pub const WANDER: u32 = 0x08_ECF8;
    pub const WANDER_RUN: u32 = 0x08_ED58;
}

/// Barrier of mission 1 and its pieces (`system::fortress`). Entities of
/// mission 4 (`system::m4_carrier`).
pub mod m4_carrier {
    /// Fields of the task.
    pub const PARENT: u32 = 0x0C;
    pub const FLAGS_11: u32 = 0x11;
    pub const FLAGS_12: u32 = 0x12;
    pub const FLAGS_13: u32 = 0x13;
    pub const SPRITE_14: u32 = 0x14;
    pub const SPRITE_16: u32 = 0x16;
    pub const SPRITE_18: u32 = 0x18;
    pub const STATE_20: u32 = 0x20;
    pub const STATE_21: u32 = 0x21;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_Y: u32 = 0x2E;
    pub const ATTR: u32 = 0x38;
    pub const FLIP: u32 = 0x3A;
    pub const BOX: u32 = 0x48;
    pub const ATTACK: u32 = 0x4C;
    pub const SOLID: u32 = 0x60;
    pub const HP: u32 = 0x66;
    pub const TIMER: u32 = 0x72;
    pub const FLAG_74: u32 = 0x74;
    pub const SHAKE: u32 = 0x75;
    pub const DIR_BITS: u32 = 0x78;
    pub const FRAME: u32 = 0x88;
    pub const HIT_FLAG: u32 = 0x89;
    pub const PARAMS: u32 = 0x98;
    pub const PARAMS_B: u32 = 0x9C;
    pub const DONE: u8 = 0xFF;
    pub const NIL: u32 = 0xFFFF_FFFF;

    /// Vertical scroll (high word of `$106F5C`) and height at which the fight
    /// starts; `$10E39A` is cleared every frame.
    pub const SCROLL_Y: u32 = 0x10_6F5C;
    pub const FIGHT_SCROLL: i16 = 0x1F0;
    pub const CLEAR_10E39A: u32 = 0x10_E39A;
    /// Table of hit sounds by attack class.
    pub const HIT_SOUNDS: u32 = 0x05_E766;

    /// Platform: task, screen position and parameters.
    pub const PLATFORM: u32 = 0x06_76BA;
    pub const PLATFORM_X: u16 = 0x160;
    pub const PLATFORM_SCREEN: (u16, u16) = (0, 0x320);
    pub const PLATFORM_99: u8 = 0x10;

    /// Carrier.
    pub const CARRIER_GFX: u16 = 0x1C5;
    pub const CARRIER_HP: u32 = 0x2C_029A;
    pub const CARRIER_WAIT: u32 = 0x08_51D2;
    pub const APPROACH_LOOP: u32 = 0x08_5216;
    pub const FIGHT: u32 = 0x08_5270;
    pub const FIGHT_LOOP: u32 = 0x08_528C;
    pub const WRECK: u32 = 0x08_5338;
    pub const WRECK_LOOP: u32 = 0x08_537C;
    pub const APPROACH_BOX: u32 = 0x2E_93FA;
    pub const S_APPROACH: u32 = 0x2E_78CE;
    pub const S_APPROACH_HIT: u32 = 0x2E_78B4;
    pub const APPROACH_FX: u32 = 0x2E_994E;
    pub const FIGHT_SOUND: u16 = 0x102D;
    pub const FIGHT_BLIT: u32 = 0x2E_A858;
    pub const S_FIGHT_HIT: u32 = 0x2E_78DE;
    pub const WRECK_CELLS: u32 = 0x2E_AF02;
    pub const WRECK_FX: [u32; 2] = [0x2E_9960, 0x2E_9972];
    pub const WRECK_ATTACK: u32 = 0x2E_9790;
    pub const WRECK_SOUND: u16 = 0x1028;
    pub const WRECK_WATCH: u32 = 0x0E_C6C8;
    pub const WRECK_WATCH_FLAG: u16 = 0x74;
    pub const WRECK_BLIT: u32 = 0x2E_A86C;

    /// Torreta.
    pub const TURRET: u32 = 0x08_5394;
    pub const TURRET_SCREEN: (u16, u16) = (0x100, 0x2F6);
    pub const TURRET_GFX: u16 = 0x1C8;
    pub const S_TURRET: u32 = 0x2E_7908;
    pub const TURRET_ATTR: u16 = 0x100;
    pub const TURRET_SOLID: u32 = 0x2E_B0B8;
    pub const TURRET_WAIT: u32 = 0x08_53EE;
    pub const ACTIVE_LOOP: u32 = 0x08_543C;
    pub const TURRET_DEATH: u32 = 0x08_5484;
    pub const DEATH_LOOP: u32 = 0x08_54C0;
    pub const DEATH_FX: u32 = 0x2E_9984;
    pub const DEATH_SOUND: u16 = 0x1033;
    pub const DEATH_FX_B: u32 = 0x2E_9996;
    pub const DEATH_ACC: u16 = 0xFFE0;
    pub const S_DEATH: u32 = 0x2E_7940;
    pub const DEATH_FLOOR: i16 = 0x20;
    /// Screen edges (Y) between which it moves, effects of the hit against the
    /// edge, recoil and hit sound.
    pub const EDGE_LOW: i16 = 0x2D0;
    pub const EDGE_HIGH: i16 = 0x310;
    pub const EDGE_FX: [u32; 2] = [0x2E_99A8, 0x2E_99BA];
    pub const EDGE_SHAKE: u8 = 0xA;
    pub const KNOCK_BOX: u32 = 0x2E_94A2;
    pub const KNOCK_HP: u16 = 0x7FFF;
    pub const KNOCK_SPEED: u32 = 0x2C_031C;
    pub const RECOIL_SPEED: u32 = 0x2C_039E;
    pub const S_KNOCK: u32 = 0x2E_791E;
    pub const KNOCK_SOUND: u16 = 0x108D;
    /// Mount of the turret, smoke and soldiers.
    pub const MOUNT: u32 = 0x08_5526;
    pub const S_MOUNT: u32 = 0x2E_7A10;
    pub const MOUNT_LOOP: u32 = 0x08_5538;
    pub const SMOKE: u32 = 0x08_54E8;
    pub const SMOKE_LOOP: u32 = 0x08_54F4;
    pub const SMOKE_TIME: u16 = 2;
    pub const SMOKE_ATTACK: u32 = 0x2E_96EC;
    pub const DROPPER_B: u32 = 0x08_5608;
    pub const DROPPER_SCREEN: [(u16, u16); 2] = [(0x180, 0x258), (0x180, 0x2FF)];
    pub const DROPPER_LOOP: [u32; 2] = [0x08_55A6, 0x08_562A];
    pub const SOLDIER: u32 = 0x04_83E2;
    pub const SOLDIER_RATE: u32 = 0x2C_0420;
    pub const SOLDIER_B_PARAMS: [u8; 5] = [0xF, 0, 0, 1, 0x1E];
    /// Wheel.
    pub const WHEEL: u32 = 0x08_56AA;
    pub const WHEEL_GFX: [u16; 2] = [0x1D0, 0x1D1];
    pub const WHEEL_OFFSET: (u16, u16) = (0x30, 0x61);
    pub const WHEEL_FWD: u32 = 0x2E_7BDE;
    pub const WHEEL_BACK: u32 = 0x2E_7BEE;
    pub const WHEEL_LOOP: u32 = 0x08_56F8;
    /// Splash, track and water.
    pub const SPLASH: u32 = 0x08_573A;
    pub const SPLASH_GFX: u16 = 0x1B3;
    pub const S_SPLASH: u32 = 0x2E_7950;
    pub const SPLASH_LOOP: u32 = 0x08_5762;
    pub const SPLASH_DY: u16 = 8;
    pub const RAIL: u32 = 0x08_57B4;
    pub const RAIL_COUNT: u8 = 0x14;
    pub const RAIL_STEP: u16 = 0x10;
    pub const RAIL_DONE: u32 = 0x08_57AC;
    pub const RAIL_LOOP: u32 = 0x08_57BA;
    pub const RAIL_VIEW: u32 = 0x2E_986A;
    pub const RAIL_TOUCH: u32 = 0x2E_B104;
    pub const RAIL_BLITS: u32 = 0x2E_AA10;
    pub const WATER: [u32; 2] = [0x08_5820, 0x08_582A];
    pub const WATER_DONE: u32 = 0x08_5818;
    pub const S_WATER: u32 = 0x2E_79FA;
    pub const WATER_LOOP: u32 = 0x08_5842;
    pub const WATER_TOUCH: u32 = 0x2E_B10E;
    /// Debris.
    pub const DEBRIS_GFX: u16 = 0x1C9;
    pub const S_DEBRIS_IDLE: u32 = 0x2E_7B2E;
    pub const S_DEBRIS_HIT: u32 = 0x2E_7B3E;
    pub const DEBRIS_IDLE: u32 = 0x08_58F2;
    pub const DEBRIS_IDLE_LOOP: u32 = 0x08_591E;
    pub const DEBRIS_HIT: u32 = 0x08_595E;
    pub const DEBRIS_HIT_LOOP: u32 = 0x08_598A;
    pub const DEBRIS_TOUCH: u32 = 0x2E_B118;
    pub const DEBRIS_VIEW: u32 = 0x2E_9874;
    /// Camera floor: scroll limits, heights, box and script.
    pub const FLOOR_LIMITS: [u32; 2] = [0x10_816A, 0x10_816E];
    pub const FLOOR_START: u16 = 0x430;
    pub const FLOOR_X: u16 = 0xA0;
    pub const DEBUG_DIP: u32 = 0x10_0001;
    pub const S_FLOOR: u32 = 0x2E_7BFE;
    pub const FLOOR_HEIGHTS: u32 = 0x0E_C882;
    pub const FLOOR_END: u16 = 0xFFFF;
    pub const FLOOR_STEP: u32 = 0x08_5A08;
    pub const FLOOR_LOOP: u32 = 0x08_5A3A;
    pub const FLOOR_BOX_POS: (u16, u16) = (0, 0xFC);
    pub const FLOOR_ATTACK: u32 = 0x2E_97E4;
    pub const FLOOR_MARGIN: u16 = 0x100;
    /// Players: entities, "out of play" bit (`+$8D` bit 1) and "on ground" bit
    /// (`+$5B` bit 7).
    pub const PLAYERS: [u32; 2] = [0x10_0440, 0x10_04E0];
    pub const PLAYER_8D: u32 = 0x8D;
    pub const PLAYER_5B: u32 = 0x5B;
    /// High sprites of the shipwreck: indices and palettes (A and B).
    pub const WRECK_SPRITES: u16 = 0x4E;
    pub const WRECK_PALETTES: [[u16; 4]; 2] = [[0x1F8, 0x1F9, 0x1FA, 0x1FB], [0x1F7, 0x1FC, 0x1FD, 0x1FE]];
}

pub mod fortress {
    /// Collision row marked by `Blit_Loop48Iters`: from screen (0, $F0), 48
    /// cells of 8 px with value 1.
    pub const FLOOR_ROW_AT: (u16, u16) = (0, 0xF0);
    pub const FLOOR_ROW_CELLS: u16 = 0x30;
    pub const FLOOR_ROW_STEP: u16 = 8;
    pub const FLOOR_ROW_VALUE: u8 = 1;
    /// Piece that breaks in rounds: bit with which it tells its parent, ruin
    /// parts it paints (one per round), offset and script.
    pub struct Piece {
        pub bit: u8,
        pub blits: &'static [u32],
        pub at: (u16, u16),
        pub script: u32,
        /// Cycles of the routine that creates it: 36 more per part and 40 more
        /// in those that also save `a0` on the stack.
        pub cycles: u32,
    }

    pub const OWNER: u32 = 0x0C;
    pub const FLAGS: u32 = 0x12;
    /// `FLAGS` bit 6: the players collide with it.
    pub const FLAGS_SOLID: u8 = 1 << 6;
    pub const FLAGS_13: u32 = 0x13;
    pub const DEAD: u8 = 1 << 0;
    pub const HIT_FLASH: u8 = 1 << 3;
    /// `+$20`: signal from the barrier to its children (and, in the pieces, the
    /// part they have reached); `+$21`: bits of the broken pieces (in the
    /// pieces, its bit).
    pub const SIGNAL: u32 = 0x20;
    pub const STATE: u32 = 0x21;
    pub const SIGNAL_BROKEN: u8 = 0xFF;
    pub const SIGNAL_WRECKED: u8 = 0x88;
    pub const ALL_PIECES: u8 = 0x0F;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const FIELD_38: u32 = 0x38;
    pub const RECORD: u32 = 0x3C;
    pub const HITBOX: u32 = 0x48;
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    pub const ATTACKS: u32 = 0x4C;
    /// Type of the last attack that hit it.
    pub const HIT_KIND: u32 = 0x58;
    pub const HIT_KIND_SMASH: u8 = 5;
    /// Box the players collide with.
    pub const CONTACT_BOX: u32 = 0x60;
    pub const HP: u32 = 0x66;
    pub const MARGIN: u32 = 0x70;
    /// Pieces: list of ruin parts (longs from `+$70`).
    pub const BLITS: u32 = 0x70;
    pub const NO_BLIT: u32 = 0xFFFF_FFFF;
    /// Flag of the event list (`$FF` = over).
    pub const WATCH_FLAG: u16 = 0x75;
    pub const WATCH_DONE: u8 = 0xFF;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const SND_PILLAR: u16 = 0x102F;
    pub const SND_BREAK: u16 = 0x1030;
    pub const POINTS: u32 = 0x1000;
    pub const EDGE_ENABLE: u32 = super::scroll::EDGE_ENABLE;
    pub const SCRIPTED_PAD: u32 = super::mission::SCRIPTED_PAD;
    pub const CAMERA_X: u32 = 0x10_6F50;
    /// Barrera.
    pub const BARRIER_GFX: u16 = 0x40;
    pub const BARRIER_SCRIPT: u32 = 0x29_44CA;
    pub const BARRIER_BOX: u32 = 0x29_6272;
    pub const BARRIER_WAKE_X: i16 = 0xA10;
    pub const BARRIER_HITBOX: u32 = 0x29_4E7C;
    pub const BARRIER_MARGIN: u16 = 0x80;
    pub const BARRIER_HP: u16 = 0x64;
    pub const BARRIER_WATCH: u32 = 0x0E_9348;
    pub const BARRIER_DEBRIS: [u32; 3] = [0x29_5C32, 0x29_5C44, 0x29_5CD4];
    pub const BARRIER_DAMAGED_BLITS: [u32; 2] = [0x29_57C2, 0x29_57EA];
    pub const BARRIER_FALL_CELLS: u32 = 0x29_5E4E;
    pub const BARRIER_WRECK_ATTACKS: u32 = 0x29_6102;
    pub const BARRIER_WRECK_CELLS: u32 = 0x29_5DEE;
    pub const BARRIER_WRECK_BLITS: [u32; 2] = [0x29_57D6, 0x29_57FE];
    pub const BARRIER_WRECK_SCRIPT: u32 = 0x29_44DA;
    /// Children: post, light and the booth that appears behind the ruin
    /// (routine and offset).
    pub const POST: (u32, u16, u16) = (0x04_ED90, 0, 0x10);
    pub const LIGHT: (u32, u16, u16) = (0x04_EE0A, 0x20, 0x20);
    pub const GATEHOUSE: (u32, u16, u16) = (0x04_E7FE, 0x40, 0);
    pub const POST_GFX: u16 = 0x3F;
    pub const POST_SCRIPT: u32 = 0x29_44EA;
    pub const LIGHT_MARGIN: u16 = 0x80;
    pub const LIGHT_HP: u16 = 0x3C;
    pub const LIGHT_SCRIPT: u32 = 0x29_4620;
    pub const LIGHT_GONE_BLIT: u32 = 0x29_5B46;
    pub const LIGHT_WRECK_BLITS: [u32; 4] = [0x29_5AE2, 0x29_5B0A, 0x29_584E, 0x29_58C6];
    /// Pieces of the barrier (in order of creation).
    pub const PIECE_HP: u16 = 0x1E;
    pub const PIECE_SCRIPT: u32 = 0x29_46A2;
    pub const SIDE_SCRIPT: u32 = 0x29_46CE;
    pub const BARRIER_PIECES: [Piece; 6] = [
        Piece { bit: 0x01, blits: &[0x29_5826, 0x29_583A], at: (0x40, 0x70), script: PIECE_SCRIPT, cycles: 276 },
        Piece { bit: 0x02, blits: &[0x29_5862, 0x29_5876], at: (0x20, 0x50), script: PIECE_SCRIPT, cycles: 276 },
        Piece { bit: 0x04, blits: &[0x29_588A, 0x29_589E], at: (0x40, 0x50), script: PIECE_SCRIPT, cycles: 276 },
        Piece { bit: 0x08, blits: &[0x29_58B2], at: (0x60, 0x50), script: PIECE_SCRIPT, cycles: 240 },
        Piece { bit: 0x00, blits: &[0x29_5AF6], at: (0x20, 0x50), script: SIDE_SCRIPT, cycles: 280 },
        Piece { bit: 0x00, blits: &[0x29_5B1E, 0x29_5B32], at: (0x40, 0x30), script: SIDE_SCRIPT, cycles: 316 },
    ];
    /// Blocker: collision box, its loop and the parent's signal with which it
    /// goes.
    pub struct Blocker {
        pub contact_box: u32,
        pub run: u32,
        pub until: u8,
    }
    pub const GATEHOUSE_BLOCK: Blocker = Blocker { contact_box: 0x29_62BE, run: 0x04_EAF6, until: SIGNAL_WRECKED };
    pub const FORTRESS_BLOCK: Blocker = Blocker { contact_box: 0x29_630A, run: 0x04_EDE8, until: SIGNAL_BROKEN };
    /// Origin of the screen in the world (X, Y) and height subtracted.
    pub const SCREEN_ORIGIN: (u32, u32) = (0x10_6F70, 0x10_6F74);
    pub const SCREEN_HEIGHT: u16 = 0x200;
    pub const SCRATCH_BASE: u32 = super::collision::SCRATCH_BASE;
    /// Booth: its blocker, when it wakes and where it is placed (on screen),
    /// rubble, margin, health, pieces, roof and door, script, event list,
    /// painted parts, points and the fortress it leaves behind.
    pub const GATEHOUSE_BLOCKER: (u32, u16, u16) = (0x04_EAE8, 0x34, 0);
    pub const GATEHOUSE_WAKE_X: i16 = 0xA20;
    pub const GATEHOUSE_AT: (u16, u16) = (0x3A0, 0xE0);
    pub const BOUNCER: (u32, u16, u16) = (0x04_F5BE, 0x58, 0x15);
    pub const GATEHOUSE_MARGIN: u16 = 0x70;
    pub const GATEHOUSE_HP: u16 = 0xB4;
    pub const GATEHOUSE_FIELD_38: u16 = 0xF000;
    pub const GATEHOUSE_ALL: u8 = 0xFF;
    pub const GATEHOUSE_PIECES: [Piece; 8] = [
        Piece { bit: 0x01, blits: &[0x29_58EE], at: (0x10, 0x90), script: PIECE_SCRIPT, cycles: 280 },
        Piece { bit: 0x02, blits: &[0x29_5916], at: (0x30, 0x90), script: PIECE_SCRIPT, cycles: 280 },
        Piece { bit: 0x04, blits: &[0x29_593E], at: (0x50, 0x90), script: PIECE_SCRIPT, cycles: 280 },
        Piece { bit: 0x08, blits: &[0x29_5966], at: (0x70, 0x90), script: PIECE_SCRIPT, cycles: 280 },
        Piece { bit: 0x10, blits: &[0x29_598E], at: (0x10, 0x70), script: PIECE_SCRIPT, cycles: 280 },
        Piece { bit: 0x20, blits: &[0x29_59B6], at: (0x30, 0x70), script: PIECE_SCRIPT, cycles: 280 },
        Piece { bit: 0x40, blits: &[0x29_59DE], at: (0x50, 0x70), script: PIECE_SCRIPT, cycles: 280 },
        Piece { bit: 0x80, blits: &[0x29_5A06], at: (0x70, 0x70), script: PIECE_SCRIPT, cycles: 280 },
    ];
    pub const GATEHOUSE_ROOF: u32 = 0x04_EF0A;
    pub const GATEHOUSE_DOOR: u32 = 0x04_EFE6;
    pub const GATEHOUSE_SCRIPT: u32 = 0x29_44FA;
    pub const GATEHOUSE_WATCH: u32 = 0x0E_93B0;
    pub const GATEHOUSE_CELLS: u32 = 0x29_5F12;
    pub const GATEHOUSE_DAMAGED_BLITS: [u32; 8] =
        [0x29_5902, 0x29_592A, 0x29_5952, 0x29_597A, 0x29_59A2, 0x29_59CA, 0x29_59F2, 0x29_5A1A];
    pub const GATEHOUSE_DAMAGED_SCRIPT: u32 = 0x29_451C;
    pub const GATEHOUSE_POINTS: u32 = 0x2000;
    /// After the booth, the edge-reached test comes back with this value.
    pub const EDGE_AFTER_GATEHOUSE: u8 = 2;
    pub const GATEHOUSE_WRECK_CELLS: [u32; 2] = [0x29_5E04, 0x29_5F24];
    pub const GATEHOUSE_WRECK_BLITS: [u32; 2] = [0x29_5812, 0x29_58DA];
    pub const GATEHOUSE_WRECK_SCRIPT: u32 = 0x29_453E;
    pub const FORTRESS: (u32, u16, u16) = (0x04_EB18, 0xA0, 0);
    /// Roof and door of the booth.
    pub const ROOF_MARGIN: u16 = 0x40;
    pub const ROOF_HP: u16 = 0x78;
    pub const ROOF_SCRIPT: u32 = 0x29_4636;
    pub const ROOF_FIELD_38: u16 = 0xBFFF;
    pub const ROOF_WRECK_BLIT: u32 = 0x29_5A2E;
    pub const ROOF_WRECK_SCRIPT: u32 = 0x29_464C;
    pub const DOOR_SCRIPT: u32 = 0x29_465C;
    /// Bouncing rubble: graphic, scale, view margins, scripts, speeds and
    /// probability (random mask) of changing.
    pub const SCALE: (u32, u32) = (0x32, 0x33);
    pub const FULL_SCALE: u8 = 0xFF;
    pub const FACING: u32 = 0x3A;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const BOUNCER_GFX: u16 = 0x126;
    pub const BOUNCER_MARGINS: u32 = 0x29_624A;
    pub const BOUNCER_SCRIPT: u32 = 0x29_48F8;
    pub const BOUNCER_TWITCH_SCRIPT: u32 = 0x29_4936;
    pub const BOUNCER_HOP_SCRIPT: u32 = 0x29_494E;
    pub const BOUNCER_HOP_VY: u16 = 0x400;
    pub const BOUNCER_ROLL_VX: u16 = 0x80;
    pub const BOUNCER_IDLE_CHANCE: u16 = 0x7;
    pub const BOUNCER_ROLL_CHANCE: u16 = 0xF;
    // Fortress (behind the booth).
    pub const FORTRESS_AT: (u16, u16) = (0x440, 0xE0);
    pub const FORTRESS_GFX: u16 = 0x40;
    /// Phase (hits taken until the script changes) and its scripts.
    pub const PHASE: u32 = 0x72;
    pub const PHASE_MASK: u16 = 3;
    pub const FORTRESS_PHASES: u8 = 3;
    pub const FORTRESS_PHASE_SCRIPTS: u32 = 0x29_45C4;
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    pub const FORTRESS_TURRET: (u32, u16, u16) = (0x04_F030, 0xFFF0, 0x51);
    pub const FORTRESS_WAKE_X: i16 = 0x130;
    pub const FORTRESS_STEP_X: i16 = 0xD0;
    pub const FORTRESS_MARGIN: u16 = 0x120;
    pub const FORTRESS_HP: u32 = 0x2C_0010;
    pub const FORTRESS_FIELD_38: u16 = 0xF000;
    pub const FORTRESS_ALL: u8 = 0x1F;
    pub const FORTRESS_WATCH: u32 = 0x0E_9442;
    pub const FORTRESS_BLOCKER: (u32, u16, u16) = (0x04_EDDA, 0x78, 0);
    pub const FORTRESS_PIECES: [Piece; 5] = [
        Piece { bit: 0x01, blits: &[0x29_5A6A], at: (0, 0x90), script: 0x29_46FA, cycles: 280 },
        Piece { bit: 0x02, blits: &[0x29_5A7E], at: (0x20, 0x90), script: 0x29_4710, cycles: 280 },
        Piece { bit: 0x04, blits: &[0x29_5A92], at: (0x20, 0x70), script: 0x29_4726, cycles: 280 },
        Piece { bit: 0x08, blits: &[0x29_5AA6], at: (0x40, 0x70), script: 0x29_473C, cycles: 280 },
        Piece { bit: 0x10, blits: &[0x29_5ABA, 0x29_5ACE], at: (0x60, 0x10), script: 0x29_46B8, cycles: 316 },
    ];
    pub const FORTRESS_POINTS: u32 = 0x5000;
    /// What is left after the fortress (next stretch of the mission).
    pub const FORTRESS_NEXT: u32 = 0x08_6586;
    pub const FORTRESS_WRECK_CELLS: [u32; 2] = [0x29_5E14, 0x29_5E38];
    pub const SND_FORTRESS: u16 = 0x1023;
    pub const FORTRESS_WRECK_BLITS: [u32; 2] = [0x29_5A42, 0x29_5A56];
    pub const FORTRESS_WRECK_SCRIPT: u32 = 0x29_45B4;
    // Mount of the fortress's turret.
    pub const MOUNT_GFX: u16 = 0x40;
    pub const MOUNT_MARGIN: u16 = 0x60;
    pub const MOUNT_SCRIPT: u32 = 0x29_466C;
    pub const MOUNT_FIELD_38: u16 = 0xBFFF;
    pub const MOUNT_STEP_CAMERA: i16 = 0xA70;
    pub const MOUNT_DEBRIS: [u32; 2] = [0x29_5C32, 0x29_5CD4];
    pub const MOUNT_FALL_SCRIPT: u32 = 0x29_467C;
    pub const VEL_Y_2E: u32 = 0x2E;
    pub const MOUNT_FALL_VY: u16 = 0xFFF0;
    pub const MOUNT_FLOOR_Y: i16 = 0x160;
    pub const MOUNT_BLAST_DY: u16 = 0x20;
    // Fortress side.
    pub const SIDE_GFX: u16 = 0x24;
    pub const SIDE_MARGIN: u16 = 0x60;
    pub const SIDE_DX: u16 = 0xA8;
    pub const SIDE_PHASE_SCRIPTS: u32 = 0x29_4610;
    pub const SIDE_STEP_X: i16 = 0x190;
    pub const SIDE_WRECK_CELLS: u32 = 0x29_5F4A;
    pub const SIDE_WRECK_DX: u16 = 0x50;
    pub const SIDE_DEBRIS: [u32; 3] = [0x29_5B5A, 0x29_5B6C, 0x29_5CB0];
    /// Rutinas.
    pub const BLIT_SEQUENCE: u32 = 0x04_F1F4;
    pub const FORTRESS_WAIT: u32 = 0x04_EB94;
    pub const FORTRESS_LOOP: u32 = 0x04_EC24;
    pub const FORTRESS_WRECK: u32 = 0x04_ED00;
    pub const FORTRESS_WRECK_LOOP: u32 = 0x04_ED74;
    pub const MOUNT_LOOP: u32 = 0x04_F058;
    pub const MOUNT_FALL: u32 = 0x04_F0B0;
    pub const MOUNT_FALL_LOOP: u32 = 0x04_F0CE;
    pub const SIDE_LOOP: u32 = 0x04_F160;
    pub const GATEHOUSE_WAIT: u32 = 0x04_E820;
    pub const GATEHOUSE_LOOP: u32 = 0x04_E912;
    pub const GATEHOUSE_DAMAGED: u32 = 0x04_E998;
    pub const GATEHOUSE_DAMAGED_LOOP: u32 = 0x04_E9C4;
    pub const GATEHOUSE_WRECK: u32 = 0x04_EA3E;
    pub const GATEHOUSE_WRECK_LOOP: u32 = 0x04_EACC;
    pub const ROOF_LOOP: u32 = 0x04_EF38;
    pub const ROOF_WRECK: u32 = 0x04_EFA2;
    pub const ROOF_WRECK_LOOP: u32 = 0x04_EFBC;
    pub const DOOR_LOOP: u32 = 0x04_F00E;
    pub const BOUNCER_LOOP: u32 = 0x04_F5FE;
    pub const BOUNCER_HOP: u32 = 0x04_F64C;
    pub const BOUNCER_HOP_LOOP: u32 = 0x04_F664;
    pub const BOUNCER_ROLL: u32 = 0x04_F692;
    pub const BOUNCER_ROLL_LOOP: u32 = 0x04_F6C6;
    pub const SEQUENCE_LOOP: u32 = 0x04_F206;
    pub const BARRIER_WAIT: u32 = 0x04_E55C;
    pub const BARRIER_LOOP: u32 = 0x04_E5F2;
    pub const BARRIER_DAMAGED: u32 = 0x04_E68A;
    pub const BARRIER_DAMAGED_LOOP: u32 = 0x04_E6BA;
    pub const BARRIER_WRECK: u32 = 0x04_E74C;
    pub const BARRIER_WRECK_LOOP: u32 = 0x04_E7E2;
    pub const POST_LOOP: u32 = 0x04_EDB8;
    pub const LIGHT_LOOP: u32 = 0x04_EE2E;
    pub const LIGHT_WRECK: u32 = 0x04_EECA;
    pub const LIGHT_WRECK_LOOP: u32 = 0x04_EED8;
}

/// Rescuable prisoner (POW): wanders, is rescued (salutes and gives an object),
/// already-free and tied-to-a-post (with a rope) variants. Original:
/// `asm/pow/prisoner_0478fc.s` y `asm/pow/helpers_048a44.s`.
pub mod prisoner {
    /// Hanging prisoner: the two effect/object tasks created on each side (dx
    /// by facing, dy). Original: `PowHang_SpawnFxAndItem*`.
    pub const HANG_FX: u32 = 0x04_8B56;
    pub const HANG_ITEM: u32 = 0x04_8BA0;
    pub const HANG_A: (u16, u16) = (0x20, 0x0E);
    pub const HANG_B: (u16, u16) = (0x1E, 0x22);
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const SPRITE_Z: [u32; 2] = [0x26, 0x27];
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const SPEED: u32 = 0x36;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const HITBOX: u32 = 0x48;
    pub const ATTACKER: u32 = 0x50;
    pub const IMPACT: u32 = 0x54;
    pub const ATTACK_KIND: u32 = 0x58;
    pub const FLAGS2: u32 = 0x13;
    pub const HIT: u8 = 1 << 3;
    pub const SPENT: u8 = 1 << 1;
    pub const FLAGS3: u32 = 0x5A;
    pub const BLOCKED_BIT: u8 = 1 << 5;
    /// Pointer to sprite data / offset of the effect.
    pub const SPRITE_DATA: u32 = 0x5C;
    pub const HP: u32 = 0x66;
    pub const FLAGS6B: u32 = 0x6B;
    pub const TOSS_FLAG: u8 = 1 << 4;
    pub const TOSS_TIMER: u32 = 0x70;
    pub const TIMER: u32 = 0x72;
    pub const BLOCKED: u32 = 0x74;
    pub const AIR: u32 = 0x75;
    pub const TURN_WAIT: u32 = 0x76;
    pub const TURNS: u32 = 0x77;
    pub const STEPS: u32 = 0x78;
    pub const ITEM: u32 = 0x7A;
    pub const ITEM_DIR: u32 = 0x7B;
    pub const LOOK: u32 = 0x7C;
    pub const ITEM_MASK: u32 = 0x7D;
    pub const ITEM_STEP: u32 = 0x7E;
    pub const SWING: u32 = 0x7F;
    pub const ON_POLE: u32 = 0x80;
    pub const SPRITE_SET: u32 = 0x81;
    pub const REPEATS: u32 = 0x82;
    pub const TIED_PHASE: u32 = 0x83;
    pub const FREED: u32 = 0x85;
    pub const HURTABLE: u32 = 0x86;
    pub const SWING_X: u32 = 0x8C;
    pub const SWING_Y: u32 = 0x8E;
    pub const TARGET: u32 = 0x94;
    pub const WALKS: u32 = 0x98;
    pub const BOX: u32 = 0x99;
    pub const RANGE_SET: u32 = 0x9A;
    pub const GRATEFUL: u32 = 0x9B;
    pub const DELAY: u32 = 0x9C;
    pub const SIDE: u32 = 0x9E;
    /// Field `+$8D` of the player and its "mounted / ready" bit.
    pub const PLAYER_FLAGS: u32 = 0x8D;
    pub const PLAYER_READY: u8 = 1 << 6;
    pub const FRAME_COUNTER: u32 = 0x10_6F28;

    /// (mask, step) of the object for each spawn entry.
    pub const ITEM_SETS: [(u8, u8); 8] =
        [(0xC0, 0x20), (0xE0, 0x10), (0xF0, 8), (0xC0, 0x20), (0xE0, 0x10), (0xF0, 8), (0xF0, 8), (0xF0, 8)];
    pub const DEFAULT_ITEM: (u8, u8) = (0xF0, 8);
    pub const ROUND_MASK: u8 = 0xC0;
    pub const NEAR_Y_MASK: u8 = 0x80;
    pub const GFX: u16 = 0x38;
    pub const ROPE_GFX: u16 = 0x18D;
    pub const DIR_FX_GFX: u16 = 4;
    pub const TOSS_GFX: u16 = 0x17B;
    pub const ATTR_BASE: u16 = 0x8000;
    pub const ATTR_ITEM: u16 = 0xD000;
    pub const ATTR_SETTLED: u16 = 0x2000;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const PRIORITY: u16 = 0x18;
    pub const PRIORITY_ITEM: u16 = 0x14;
    pub const LEFT_HALF: i16 = 0xA0;
    pub const RESCUE_X: (i16, i16) = (0x18, 0x128);
    pub const EDGE_X: (i16, i16) = (0x20, 0x120);
    pub const FAR_X: i16 = 0xC0;
    pub const NEAR_Y: (i16, i16) = (-0x10, 0x18);
    pub const CLOSE: [i16; 2] = [0x30, 0x60];
    pub const MAX_TURNS: i8 = 5;
    pub const TURN_DELAY: i8 = 0x1E;
    pub const BLOCK_DELAY: i8 = 0x1E;
    pub const SWING_RADIUS: i16 = 0xB0;
    pub const SWING_STEP: u8 = 2;
    pub const SWING_LIFT: u16 = 0x20;
    pub const TIED_EDGE: (i16, i16) = (-0x20, 0x160);
    pub const TURN_FULL: u16 = 0x10;
    pub const BURST_DY: u16 = 0x18;
    pub const BURST_DY_FREE: u16 = 0x10;
    pub const BURST_VX: u16 = 0xFFBC;
    pub const BURST_VY: u16 = 0x32A;
    pub const BURST_G: u16 = 0xFFCA;
    pub const JUMP_VX: u16 = 0xFCCD;
    pub const JUMP_VY: u16 = 0xCCB;
    pub const JUMP_G: u16 = 0xFAE2;
    pub const TOSS_TIME: u16 = 0x96;
    pub const TOSS_SOUND: u16 = 0x1064;
    pub const SOLDIER_VARIANT: usize = 5;
    pub const EXPLOSION: usize = 5;
    /// Soldier variant called by the fake prisoner (`$058FE2`).
    pub const NIL: u32 = 0xFFFF_FFFF;
    /// Routines that take the task as dead (`$05E45A`).
    pub const DEAD_HANDLERS: [u32; 3] = [0xFFFF_FFFF, 0x0000_052A, 0x0000_0400];
    pub const PLAYER_ENTITIES: [u32; 2] = [0x10_0440, 0x10_04E0];
    /// Table of exponents of the arctangent (left in `a0` after use).
    pub const ATAN_EXP: u32 = 0x05_DF18;

    // Difficulty tables.
    pub const WALK_SPEED: u32 = 0x2B_FB2E;
    pub const RUN_SPEED: u32 = 0x2B_FBB0;
    pub const WAIT_TIME: u32 = 0x2B_FC32;
    pub const PAUSE_TIME: u32 = 0x2B_FCB4;
    pub const REPEAT_COUNT: u32 = 0x2B_FD36;
    pub const TOSS_SPEED: u32 = 0x2B_FDB8;
    pub const BOXES: u32 = 0x2B_FE3A;
    pub const RANGES: u32 = 0x2B_FE6A;
    pub const ROPE_HP: u32 = 0x2B_FE8A;
    pub const TIED_WAIT: u32 = 0x2B_FF0C;
    pub const TIED_LIFT: u32 = 0x2B_FF8E;
    pub const COS_TABLE: u32 = 0x2C_07AC;
    pub const SIN_TABLE: u32 = 0x2C_072C;

    // Boxes and tables of the ROM.
    pub const MARGINS: u32 = 0x28_E196;
    pub const TIED_MARGINS: u32 = 0x28_E19E;
    pub const BOX_TURN_A: u32 = 0x28_E1A6;
    pub const BOX_TURN_B: u32 = 0x28_E1AE;
    pub const BOX_NEAR: u32 = 0x28_E1B6;
    pub const IDLE_CHOICES: u32 = 0x28_E1BE;
    pub const SALUTE_LEFT: u32 = 0x28_E1CA;
    pub const SALUTE_RIGHT: u32 = 0x28_E20A;
    pub const STRUGGLE: u32 = 0x28_E24A;
    pub const ROPE_STRUGGLE: u32 = 0x28_E26E;
    pub const FX_OFFSETS: u32 = 0x28_E292;
    pub const FX_TURN_OFFSETS: u32 = 0x28_E2D2;
    pub const RUN_SPRITES: u32 = 0x28_E354;
    pub const STILL_SPRITE: u32 = 0x28_E364;
    pub const BODY: u32 = 0x28_DF42;
    pub const TIED_BOX: u32 = 0x28_DF96;
    pub const STAND_BOX: u32 = 0x28_DFEA;
    pub const TOUCH_BOX: u32 = 0x28_E03E;
    pub const THANKS_BOX: u32 = 0x28_E092;
    pub const ROPE_BOX: u32 = 0x28_E0E6;

    // Animation scripts.
    pub const S_IDLE: u32 = 0x28_E312;
    pub const S_WALK: u32 = 0x28_E394;
    pub const S_STOP: u32 = 0x28_E416;
    pub const S_RUN_RIGHT: u32 = 0x28_E44E;
    pub const S_RUN_LEFT: u32 = 0x28_E49E;
    pub const S_STEP_BACK: u32 = 0x28_E4EE;
    pub const S_STAND: u32 = 0x28_E536;
    pub const S_EXIT: u32 = 0x28_E578;
    pub const S_SALUTE_FIRST: u32 = 0x28_E5B6;
    pub const S_SALUTE_AGAIN: u32 = 0x28_E610;
    pub const S_FREE_IDLE: u32 = 0x28_E632;
    pub const S_HAND_OVER: u32 = 0x28_E656;
    pub const S_FREE_WAIT: u32 = 0x28_E6B0;
    pub const S_THANKS: u32 = 0x28_E6C8;
    pub const S_LEAVE: u32 = 0x28_E6EE;
    pub const S_HURT: u32 = 0x28_E75E;
    pub const S_GET_UP: u32 = 0x28_E79C;
    pub const S_WAIT: u32 = 0x28_E7BC;
    pub const S_TURN: u32 = 0x28_E858;
    pub const S_RESCUE: [u32; 2] = [0x28_E8F4, 0x28_E914];
    pub const S_GIVE: [u32; 2] = [0x28_E934, 0x28_E954];
    pub const S_FACE: [u32; 2] = [0x28_E974, 0x28_EAB0];
    pub const S_TIED: u32 = 0x28_ED0A;
    pub const S_FREED: u32 = 0x28_EF0C;
    pub const S_ROPE: u32 = 0x28_EF54;
    pub const S_ROPE_BROKEN: [u32; 2] = [0x28_F3CC, 0x28_F478];
    pub const S_SPAWN: u32 = 0x28_F4C0;
    pub const S_TOSS: u32 = 0x28_F51C;
    pub const S_DIR_FX: u32 = 0x28_F556;
    pub const S_BURST: u32 = 0x29_CA36;

    // Routines (states and their loops).
    pub const SPAWN_INIT: u32 = 0x04_797C;
    pub const SPAWN_LOOP: u32 = 0x04_7A1C;
    pub const RETARGET: u32 = 0x04_7A42;
    pub const IDLE: u32 = 0x04_7A4C;
    pub const IDLE_LOOP: u32 = 0x04_7A6E;
    pub const WALK: u32 = 0x04_7B1E;
    pub const WALK_LOOP: u32 = 0x04_7B4A;
    pub const RUN_RIGHT: u32 = 0x04_7BAC;
    pub const RUN_RIGHT_LOOP: u32 = 0x04_7BE0;
    pub const RUN_LEFT: u32 = 0x04_7C50;
    pub const RUN_LEFT_LOOP: u32 = 0x04_7C8E;
    pub const RUN_AWAY: u32 = 0x04_7CFE;
    pub const RUN_AWAY_LOOP: u32 = 0x04_7D4C;
    pub const WAIT: u32 = 0x04_7DBC;
    pub const WAIT_LOOP: u32 = 0x04_7DFE;
    pub const WALK_FREE: u32 = 0x04_7E24;
    pub const WALK_FREE_LOOP: u32 = 0x04_7E50;
    pub const STOP: u32 = 0x04_7E88;
    pub const STOP_LOOP: u32 = 0x04_7EAC;
    pub const TURN: u32 = 0x04_7ED2;
    pub const TURN_LOOP: u32 = 0x04_7EEC;
    pub const HURT: u32 = 0x04_7F12;
    pub const HURT_LOOP: u32 = 0x04_7F2E;
    pub const GET_UP: u32 = 0x04_7F48;
    pub const GET_UP_LOOP: u32 = 0x04_7F5E;
    pub const RESCUE: u32 = 0x04_7F84;
    pub const RESCUE_LOOP: u32 = 0x04_801E;
    pub const FACE: u32 = 0x04_8044;
    pub const FACE_LOOP: u32 = 0x04_80BA;
    pub const SALUTE_START: u32 = 0x04_80F0;
    pub const SALUTE: u32 = 0x04_8108;
    pub const SALUTE_LOOP: u32 = 0x04_8170;
    pub const TURN_BACK: u32 = 0x04_81BE;
    pub const TURN_BACK_LOOP: u32 = 0x04_8224;
    pub const GIVE: u32 = 0x04_8260;
    pub const GIVE_LOOP: u32 = 0x04_829A;
    pub const HAND_OVER: u32 = 0x04_82C0;
    pub const HAND_OVER_LOOP: u32 = 0x04_82DA;
    pub const THANKS_START: u32 = 0x04_8300;
    pub const THANKS: u32 = 0x04_8314;
    pub const THANKS_LOOP: u32 = 0x04_833E;
    pub const LEAVE: u32 = 0x04_8392;
    pub const LEAVE_LOOP: u32 = 0x04_83A4;
    pub const FREE_A: u32 = 0x04_83D2;
    pub const FREE_B: u32 = 0x04_83E2;
    pub const FREE_HURT: u32 = 0x04_8420;
    pub const FREE_HURT_LOOP: u32 = 0x04_843C;
    pub const FREE_GET_UP: u32 = 0x04_8456;
    pub const FREE_GET_UP_LOOP: u32 = 0x04_846C;
    pub const FREE_WALK_OUT: u32 = 0x04_8492;
    pub const FREE_WALK_OUT_LOOP: u32 = 0x04_84B8;
    pub const FREE_JUMP: u32 = 0x04_8502;
    pub const FREE_JUMP_LOOP: u32 = 0x04_853C;
    pub const FREE_WAIT: u32 = 0x04_857C;
    pub const FREE_WAIT_LOOP: u32 = 0x04_859A;
    pub const FREE_THANKS_START: u32 = 0x04_85E8;
    pub const FREE_THANKS: u32 = 0x04_85FC;
    pub const FREE_THANKS_LOOP: u32 = 0x04_8626;
    pub const FREE_LEAVE: u32 = 0x04_867A;
    pub const FREE_LEAVE_LOOP: u32 = 0x04_8698;
    pub const FREE_STEP_BACK: u32 = 0x04_86D4;
    pub const FREE_STEP_BACK_LOOP: u32 = 0x04_86EA;
    pub const FREE_STAND: u32 = 0x04_8710;
    pub const FREE_STAND_LOOP: u32 = 0x04_872E;
    pub const FREE_SALUTE_START: u32 = 0x04_8768;
    pub const FREE_SALUTE: u32 = 0x04_8794;
    pub const FREE_SALUTE_LOOP: u32 = 0x04_87A6;
    pub const FREE_IDLE: u32 = 0x04_87FA;
    pub const FREE_IDLE_LOOP: u32 = 0x04_8818;
    pub const FREE_EXIT: u32 = 0x04_883E;
    pub const FREE_EXIT_LOOP: u32 = 0x04_885C;
    pub const TIED: u32 = 0x04_8898;
    pub const TIED_POLE: u32 = 0x04_88A0;
    pub const TIED_IDLE: u32 = 0x04_891A;
    pub const TIED_IDLE_LOOP: u32 = 0x04_8942;
    pub const TIED_STRUGGLE: u32 = 0x04_896E;
    pub const TIED_STRUGGLE_LOOP: u32 = 0x04_89A4;
    pub const TIED_FREED: u32 = 0x04_89C6;
    pub const TIED_FREED_LOOP: u32 = 0x04_89DE;
    pub const GONE: u32 = 0x04_8B1E;
    pub const GONE_ALL: u32 = 0x04_8B26;
    pub const SETTLE: u32 = 0x04_8B34;
    pub const DIR_FX: u32 = 0x04_8B56;
    pub const DIR_FX_LOOP: u32 = 0x04_8B72;
    pub const TOSS: u32 = 0x04_8BA0;
    pub const TOSS_FROM_WALKS: u32 = 0x04_8BC4;
    pub const TOSS_DIR: u32 = 0x04_8BCA;
    pub const TOSS_LOOP: u32 = 0x04_8C4C;
    pub const BURST: u32 = 0x04_8CA4;
    pub const BURST_LOOP: u32 = 0x04_8CE0;
    pub const ROPE: u32 = 0x04_8D0E;
    pub const ROPE_IDLE: u32 = 0x04_8D30;
    pub const ROPE_IDLE_LOOP: u32 = 0x04_8D42;
    pub const ROPE_STRUGGLE_START: u32 = 0x04_8D7A;
    pub const ROPE_STRUGGLE_LOOP: u32 = 0x04_8DAA;
    pub const ROPE_BROKEN_A: u32 = 0x04_8DDC;
    pub const ROPE_BROKEN_B: u32 = 0x04_8DEC;
    pub const ROPE_BROKEN_LOOP: u32 = 0x04_8E06;
}

/// Extras of the scenes (templates 195–222): people who stand, sit, or run to
/// the left and stop; they only animate, follow the scene or walk on the ground
/// and disappear on leaving the screen. Original:
/// `asm/frontend/hiscore_memcard_options_09773c.s` ($098F40–$09979A).
pub mod mob {
    pub const X: u32 = 0x22;
    pub const VEL_Y: u32 = 0x2A;
    pub const ATTR: u32 = 0x38;
    /// Fields of the mission task's owner that pick the box.
    pub const ATTR_BACK: u16 = 0x8000;
    pub const ATTR_FRONT: u16 = 0x0000;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const PRIORITY: u16 = 0x4;
    /// `+$12` bit 1: cleared at the end of the setup.
    pub const FLAGS_12: u32 = 0x12;
    pub const SPAWNING: u8 = 1 << 1;
    /// `+$13` bit 3: hit taken (the sitting one discards it every frame).
    pub const FLAGS_13: u32 = 0x13;
    pub const HIT: u8 = 1 << 3;
    pub const HP: u32 = 0x66;
    /// `+$21`: the running one has already stopped once.
    pub const STOPPED: u32 = 0x21;
    /// `+$70`: variant (index in the animation tables).
    pub const VARIANT: u32 = 0x70;
    pub const TIMER: u32 = 0x74;
    /// Vertical speed on starting to fall.
    pub const FALL_VEL: u16 = 0xFFE0;
    /// Graphics of the three (or five) variants of each template.
    pub const GFX: [u16; 3] = [0x126, 0x127, 0x128];
    pub const GFX_ONE: u16 = 0x125;
    pub const GFX_RUNNER2: u16 = 0x127;
    pub const GFX_LOOP: [u16; 5] = [0x126, 0x127, 0x128, 0x129, 0x129];
    /// Animations by variant (`$FFFFFFFF` = unchanged) of the standing one and
    /// of the one that appears.
    pub const STAND_ANIMS: u32 = 0x2F_55AE;
    pub const APPEAR_ANIMS: u32 = 0x2F_55B6;
    pub const NO_ANIM: u32 = 0xFFFF_FFFF;
    /// Screen margins for removal.
    pub const MARGINS: u32 = 0x2F_61AC;
    /// Animaciones fijas.
    pub const A_SIT: u32 = 0x2F_5ED8;
    pub const A_SIT_HOP: u32 = 0x2F_5EF8;
    pub const A_LOOP208: u32 = 0x2F_5F18;
    pub const A_WALKER: u32 = 0x2F_5F38;
    pub const A_WALKER210: u32 = 0x2F_5F80;
    pub const A_WALKER211: u32 = 0x2F_5FC8;
    pub const A_RUN: u32 = 0x2F_6010;
    pub const A_RUN_STOP: u32 = 0x2F_6022;
    pub const A_RUN2: u32 = 0x2F_6048;
    pub const A_RUN2_WAIT: u32 = 0x2F_6068;
    pub const A_LOOP222: [u32; 5] = [0x2F_607A, 0x2F_607A, 0x2F_607A, 0x2F_608C, 0x2F_609E];
    /// The sitting one waits 60 frames before checking whether it is touched
    /// and jumps 40.
    pub const SIT_WAIT: u16 = 0x3C;
    pub const HOP_FRAMES: u16 = 0x28;
    /// X at which the running one stops.
    pub const RUN_STOP_X: i16 = 0xB0;
    /// Estados.
    pub const STAND: u32 = 0x09_9004;
    pub const STAND_LOOP: u32 = 0x09_9036;
    pub const FALL: u32 = 0x09_9070;
    pub const FALL_LOOP: u32 = 0x09_9082;
    pub const APPEAR: u32 = 0x09_9180;
    pub const APPEAR_LOOP: u32 = 0x09_91A6;
    pub const SIT: u32 = 0x09_921A;
    pub const SIT_LOOP: u32 = 0x09_9238;
    pub const SIT_HOP: u32 = 0x09_9288;
    pub const SIT_HOP_LOOP: u32 = 0x09_92A0;
    pub const WALKER_RESET: u32 = 0x09_936C;
    pub const WALKER: u32 = 0x09_93A2;
    pub const WALKER_LOOP: u32 = 0x09_93C0;
    pub const WALKER_FALL: u32 = 0x09_93FA;
    pub const WALKER_FALL_LOOP: u32 = 0x09_940C;
    pub const RUN: u32 = 0x09_953E;
    pub const RUN_LOOP: u32 = 0x09_9556;
    pub const RUN_STOP: u32 = 0x09_9590;
    pub const RUN_STOP_LOOP: u32 = 0x09_95A2;
    pub const RUN2: u32 = 0x09_9610;
    pub const RUN2_LOOP: u32 = 0x09_9628;
    pub const RUN2_WAIT: u32 = 0x09_9670;
    pub const RUN2_WAIT_LOOP: u32 = 0x09_9682;
    /// Extras that walk and react (templates 174–179, `Mob_Tmpl174_Init_0989bc`
    /// … `Mob_Drop_098e9a`): graphics, `+$80` (turning table when on ground),
    /// `+$76` (already hit: discards hits), `+$72` (hits from behind it
    /// stands), `+$5A` bit 5 (hit signal), X speed, facing and step on turning
    /// round.
    pub const WALK_GFX: u16 = 0x125;
    pub const BODY_GFX: u16 = 0x124;
    pub const LAND_KIND: u32 = 0x80;
    pub const LAND_TABLE: u32 = 0x2F_55A6;
    pub const STRUCK: u32 = 0x76;
    pub const HITS_LEFT: u32 = 0x72;
    pub const HITS_176: u16 = 0x10;
    pub const HITS_178: u16 = 3;
    pub const FLAGS_5A: u32 = 0x5A;
    pub const KNOCK: u8 = 1 << 5;
    pub const VEL_X: u32 = 0x28;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const FACING: u32 = 0x3A;
    pub const TURN_STEP: u16 = 8;
    /// Animations: walking, hit, still (175), hit and pause (176), and tables
    /// by variant of the body (176) and of the setup (178).
    pub const A_WALK: u32 = 0x2F_55BE;
    pub const A_HIT: u32 = 0x2F_5642;
    pub const A_IDLE175: u32 = 0x2F_5780;
    pub const A_HIT2: u32 = 0x2F_5B50;
    pub const A_PAUSE: u32 = 0x2F_5C80;
    pub const BODY_ANIMS: u32 = 0x2F_558E;
    pub const BODY178_ANIMS: u32 = 0x2F_5596;
    /// What it drops on the first hit (`Mob_Drop_098e9a`): X speed (plus $40:
    /// the original asks for a random number and overwrites it), Y speed, Y
    /// acceleration and animation.
    pub const DROP_VX: u16 = 0x355;
    pub const DROP_VX_ADD: u16 = 0x7F - 0x3F;
    pub const DROP_VY: u16 = 0x690;
    pub const DROP_ACC_Y: u16 = 0xFFC8;
    pub const A_DROP: u32 = 0x2F_5C9C;
    /// Estados.
    pub const WALK: u32 = 0x09_89E0;
    pub const WALK_GO: u32 = 0x09_8A08;
    pub const WALK_LOOP: u32 = 0x09_8A2C;
    pub const HIT_STATE: u32 = 0x09_8A88;
    pub const HIT_LOOP: u32 = 0x09_8AA0;
    pub const IDLE175: u32 = 0x09_8AFE;
    pub const IDLE175_LOOP: u32 = 0x09_8B32;
    pub const FLEE: u32 = 0x09_8B66;
    pub const FLEE_LOOP: u32 = 0x09_8B78;
    pub const LAND: u32 = 0x09_8BB2;
    pub const BODY: u32 = 0x09_8C00;
    pub const BODY_TURN: u32 = 0x09_8C3C;
    pub const BODY_GO: u32 = 0x09_8C5A;
    pub const BODY_LOOP: u32 = 0x09_8C8C;
    pub const HIT2: u32 = 0x09_8D22;
    pub const HIT2_LOOP: u32 = 0x09_8D58;
    pub const BODY178: u32 = 0x09_8DC6;
    pub const BODY178_LOOP: u32 = 0x09_8E1A;
    pub const PAUSE: u32 = 0x09_8E4E;
    pub const PAUSE_LOOP: u32 = 0x09_8E60;
    pub const DROP: u32 = 0x09_8E9A;
    pub const DROP_LOOP: u32 = 0x09_8F16;
    pub const LOOP: u32 = 0x09_976A;
    pub const GONE: u32 = 0x09_9794;
}

/// Shield soldier (templates $6C and $6D) and his shield. Original:
/// `ShieldSoldier_*`, `ShieldSoldierB_*`, `Shield_*` ($0670D2–$068248).
pub mod shield {
    pub const ALIVE: u32 = 0x20;
    pub const FLAGS_13: u32 = 0x13;
    /// `+$13` bit 3: hit taken; bit 1: the piece has already hit.
    pub const HIT: u8 = 1 << 3;
    pub const SPENT: u8 = 1 << 1;
    pub const TIMER_1C: u32 = 0x1C;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const POS_BYTES: [u32; 2] = [0x26, 0x27];
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const HITBOX: u32 = 0x48;
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    pub const ATTACK_CLASS: u32 = 0x58;
    pub const HIT_FLAGS: u32 = 0x5A;
    pub const HITBOX2: u32 = 0x60;
    pub const HP: u32 = 0x66;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const FLAGS_6B_DEBRIS: u8 = 1 << 4;
    pub const BLINK: u32 = 0x70;
    pub const TIMER: u32 = 0x72;
    pub const RANGE: u32 = 0x74;
    pub const GUARD: u32 = 0x76;
    /// `+$80`: posture left by the soldier's scripts (copied by the shield).
    pub const POSE: u32 = 0x80;
    /// `+$81` ≠ 0: hits on the shield do not reach the soldier.
    pub const SHIELD_IMMUNE: u32 = 0x81;
    pub const COUNT: u32 = 0x82;
    pub const AIR: u32 = 0x83;
    pub const DROPPED: u32 = 0x84;
    pub const SHIELD: u32 = 0x90;
    pub const ATTACKS: u32 = 0x94;
    pub const MODE: u32 = 0x98;
    pub const RUN: u32 = 0x99;
    pub const KIND: u32 = 0x9A;

    pub const INACTIVE: [u32; 3] = [0xFFFF_FFFF, 0x00_052A, 0x00_0400];
    pub const FRAME_COUNTER: u32 = 0x10_6F28;

    // States of the soldier: [template $6C, template $6D].
    pub const MAIN: [u32; 2] = [0x06_70FE, 0x06_76C6];
    pub const MAIN_LOOP: [u32; 2] = [0x06_7110, 0x06_76D8];
    pub const GUARD_ST: [u32; 2] = [0x06_71DC, 0x06_7780];
    pub const GUARD_LOOP: [u32; 2] = [0x06_71F2, 0x06_7796];
    pub const FALL: [u32; 2] = [0x06_7220, 0x06_7AAE];
    pub const FALL_LOOP: [u32; 2] = [0x06_7232, 0x06_7AC0];
    pub const RUN_ST: [u32; 2] = [0x06_7254, 0x06_77C4];
    pub const RUN_LOOP: [u32; 2] = [0x06_7272, 0x06_77E2];
    pub const LAND: [u32; 2] = [0x06_72E0, 0x06_7846];
    pub const LAND_LOOP: [u32; 2] = [0x06_72F8, 0x06_785E];
    pub const CROUCH: [u32; 2] = [0x06_7394, 0x06_7886];
    pub const CROUCH_LOOP: [u32; 2] = [0x06_73B6, 0x06_78A8];
    pub const HOLD: [u32; 2] = [0x06_73E4, 0x06_78D6];
    pub const HOLD_LOOP: [u32; 2] = [0x06_7406, 0x06_78F8];
    pub const RISE: [u32; 2] = [0x06_7452, 0x06_7944];
    pub const RISE_LOOP: [u32; 2] = [0x06_7474, 0x06_7966];
    pub const AIM: [u32; 2] = [0x06_74A2, 0x06_7994];
    pub const AIM_LOOP: [u32; 2] = [0x06_74C4, 0x06_79B6];
    pub const ATTACK: [u32; 2] = [0x06_74F2, 0x06_79E4];
    pub const ATTACK_LOOP: [u32; 2] = [0x06_7514, 0x06_7A06];
    pub const RECOVER: [u32; 2] = [0x06_756C, 0x06_7A5E];
    pub const RECOVER_LOOP: [u32; 2] = [0x06_758E, 0x06_7A80];
    pub const HURT_A: [u32; 2] = [0x06_75BC, 0x06_7AE2];
    pub const HURT_B: [u32; 2] = [0x06_75D2, 0x06_7AF8];
    pub const TAIL: [u32; 2] = [0x06_75E4, 0x06_7B0A];
    pub const BACK: u32 = 0x06_731E;
    pub const BACK_LOOP: u32 = 0x06_7338;
    pub const LOST: u32 = 0x06_7656;
    pub const LOST_LOOP: u32 = 0x06_766C;
    pub const FLEE: u32 = 0x06_768C;
    pub const GONE: u32 = 0x06_7B7C;
    /// Death of type ≠ 0.
    pub const DEAD_HANDLER: u32 = 0x04_ABC0;

    // States of the shield and its pieces.
    pub const FREE: u32 = 0x06_7B84;
    pub const SHIELD_INIT: u32 = 0x06_7B92;
    pub const SHIELD_LOOP: u32 = 0x06_7BEC;
    pub const FLY: u32 = 0x06_7C7C;
    pub const FLY_LOOP: u32 = 0x06_7CBA;
    pub const BOUNCE: u32 = 0x06_7CE8;
    pub const BOUNCE_LOOP: u32 = 0x06_7D1A;
    pub const BLINK_ST: u32 = 0x06_7D32;
    pub const BLINK_LOOP: u32 = 0x06_7D3E;
    pub const DEBRIS: u32 = 0x06_7D6E;
    pub const DEBRIS_LOOP: u32 = 0x06_7DD6;
    pub const SMOKE: u32 = 0x06_7E1A;
    pub const SMOKE_LOOP: u32 = 0x06_7E4C;
    pub const FREE2: u32 = 0x06_7E7A;

    // Guiones.
    pub const S_MAIN: u32 = 0x2C_7D1E;
    pub const S_GUARD: u32 = 0x2C_7EE6;
    pub const S_FALL: u32 = 0x2C_7F54;
    pub const S_RUN: u32 = 0x2C_7DA4;
    pub const S_LAND: u32 = 0x2C_7E2A;
    pub const S_BACK: u32 = 0x2C_7E92;
    pub const S_CROUCH: u32 = 0x2C_7FB0;
    pub const S_HOLD: u32 = 0x2C_802A;
    pub const S_RISE: u32 = 0x2C_806E;
    pub const S_AIM: u32 = 0x2C_80E4;
    pub const S_ATTACK: u32 = 0x2C_8146;
    pub const S_RECOVER: u32 = 0x2C_82A0;
    pub const S_HURT_A: u32 = 0x2C_834C;
    pub const S_HURT_B: u32 = 0x2C_82EC;
    pub const S_LOST: u32 = 0x29_BFC4;
    pub const S_FLY: u32 = 0x2C_836C;
    pub const S_DEBRIS: u32 = 0x2C_83F2;
    pub const S_SMOKE: u32 = 0x2C_8428;
    /// Shield scripts by the soldier's posture (`$FFFFFFFF` = the same).
    pub const SHIELD_POSES: u32 = 0x2C_7CFE;
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;

    // Tables by difficulty.
    pub const D_RANGE: u32 = 0x2B_F6DE;
    pub const D_CROUCH: u32 = 0x2B_F822;
    pub const D_HOLD: u32 = 0x2B_F926;
    pub const D_RISE: u32 = 0x2B_F8A4;
    pub const D_AIM: u32 = 0x2B_F9A8;
    pub const D_ATTACK: u32 = 0x2B_FAAC;
    pub const D_RECOVER: u32 = 0x2B_FA2A;
    pub const D_RUN: u32 = 0x2B_F61C;
    pub const D_SHIELD_HP: u32 = 0x2B_F59A;
    pub const D_DEBRIS_VX: u32 = 0x2B_F7A0;

    // Detection boxes and margins.
    pub const BOX_LOW: u32 = 0x2C_7CCE;
    pub const BOX_HIGH: u32 = 0x2C_7CD6;
    pub const BOX_FAR: u32 = 0x2C_7CEE;
    pub const BOX_NEAR: u32 = 0x2C_7CF6;
    pub const MARGINS: u32 = 0x2C_7CE6;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const HITBOX_STAND: u32 = 0x2C_79E2;
    pub const HITBOX_RUN: u32 = 0x2C_7A8A;
    pub const HITBOX2_INIT: u32 = 0x2C_7C82;
    pub const ATTACKS_INIT: u32 = 0x2C_7D74;
    pub const RUN_ATTACKS: u32 = 0x2C_7D64;
    pub const SHIELD_HITBOX: u32 = 0x2C_7A36;

    // Valores.
    pub const RANGE_HIGH: u16 = 0x36;
    pub const TURN_X: i16 = 0x100;
    pub const ZONE: (i16, i16) = (0x18, 0x128);
    pub const EDGE: (i16, i16) = (0x20, 0x120);
    pub const GUARD_MAX: i16 = 0xF;
    pub const AIR_FRAMES: i8 = 3;
    pub const FAR_SLACK: u16 = 0x10;
    pub const EDGE_SLACK: u16 = 8;
    pub const GFX: [u16; 2] = [0x38, 0x1C7];
    pub const TIMER_1C_INIT: [u16; 2] = [0x1A, 0x1F];
    pub const ATTR_SOLDIER: u16 = 0x8000;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const PRIO_SOLDIER: u16 = 0x18;
    pub const PRIO_PIECE: u16 = 0x14;
    pub const ITEM_FIELD: u16 = 0x9B;
    pub const DROP_DY: u16 = 4;
    pub const DROP_B_DY: u16 = 0x10;
    pub const DROP_B_VY: u16 = 0x800;
    pub const FLY_DX: u16 = 0xFFF8;
    pub const FLY_DY: u16 = 0x12;
    pub const SHIELD_VX: u16 = 0xCC;
    pub const FLY_VY: u16 = 0x438;
    pub const FLY_AY: u16 = 0xFFDC;
    pub const BOUNCE_VY: u16 = 0x65E;
    pub const BOUNCE_AY: u16 = 0xFF5D;
    pub const BLINK_FRAMES: u16 = 0x1E;
    pub const ATTR_DEBRIS: u16 = 0xD000;
    pub const ATTR_SMOKE: u16 = 0x2000;
    pub const GFX_DEBRIS: [u16; 3] = [0x157, 0x158, 0x159];
    pub const GFX_SMOKE: u16 = 0x17A;
    pub const SND_BREAK: u16 = 0x10FF;
    pub const BREAK_DY: u16 = 0x1C;
    pub const BREAK_DX: u16 = 0xFFE2;
}

/// Breakable objects (templates $1F, $22, $23 and $24): they look at the
/// player, react if approached and, on being hit, give points and fall to
/// pieces. Original: `Breakable_*` ($05FD78–$060398).
pub mod breakable {
    pub const SHRINK: [u32; 2] = [0x32, 0x33];
    pub const FULL: u8 = 0xFF;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const ANGLE: u32 = 0x30;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const ATTACKS: u32 = 0x4C;
    pub const HP: u32 = 0x66;
    /// `+$70`: countdown of the looking one (or colour phase of the pieces).
    pub const TIMER: u32 = 0x70;
    pub const NO_TIMER: u16 = 0xFF;
    pub const PARAM: u32 = 0x98;
    /// `+$99`: pieces left to release.
    pub const PIECES: u32 = 0x99;
    pub const FLAGS_13: u32 = 0x13;
    pub const SPENT: u8 = 1 << 1;
    /// Colour of the pieces (`+$14`), which rotates among `+$16`, `+$18`,
    /// `+$1A`.
    pub const COLOR: u32 = 0x14;
    pub const COLORS: u32 = 0x16;
    pub const COLOR_COUNT: u16 = 3;

    pub const GFX: u16 = 0xE;
    pub const ATTR_INIT: u16 = 0x8000;
    /// Does not start until its X drops below this one.
    pub const START_X: i16 = 0x140;
    pub const NEAR: i16 = 0x20;

    pub const S_1F: [u32; 3] = [0x2C_175E, 0x2C_17AC, 0x2C_1886];
    pub const S_24: [u32; 4] = [0x2C_1D98, 0x2C_1DF8, 0x2C_1E58, 0x2C_1F28];
    pub const S_IDLE: u32 = 0x2C_196E;
    pub const S_TURN: u32 = 0x2C_19CE;
    /// Scripts of the reactions (templates $1F, $22, $23).
    pub const S_REACT: [u32; 3] = [0x2C_1B86, 0x2C_1B2A, 0x2C_1D88];
    /// Setup scripts of templates $22 and $23 ($24 does not change).
    pub const S_NEAR: [Option<u32>; 3] = [Some(0x2C_1B02), Some(0x2C_1D44), None];
    pub const S_SHARD: u32 = 0x2C_72C0;
    pub const BREAK_SCRIPTS: u32 = 0x2C_20B8;
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    pub const PIECE_HANDLERS: u32 = 0x2C_21D0;
    pub const D_IDLE: u32 = 0x2B_79A0;
    pub const MARGINS: u32 = 0x2C_21BC;
    pub const SHARD_MARGINS: u32 = 0x2C_21C6;
    pub const SHARD_ATTACKS: u32 = 0x2C_2168;

    pub const SHARD_GFX: [u16; 3] = [0x15D, 0x164, 0x165];
    pub const ATTR_SHARD: u16 = 0xD000;
    pub const SHARD_DY: u16 = 0x18;
    pub const SHARD_VY: u16 = 0x400;
    pub const SHARD_AY: u16 = 0xFFE0;
    pub const ATTR_BOOM: u16 = 0x4000;

    // Estados.
    pub const INIT_LOOP: u32 = 0x05_FDF0;
    pub const IDLE: u32 = 0x05_FE26;
    pub const IDLE_LOOP: u32 = 0x05_FE48;
    pub const TURN: u32 = 0x05_FEC0;
    pub const TURN_LOOP: u32 = 0x05_FEE6;
    pub const REACT: [u32; 3] = [0x05_FF1C, 0x06_0008, 0x06_00F4];
    pub const REACT_LOOP: [u32; 3] = [0x05_FF2E, 0x06_001A, 0x06_0106];
    pub const NEAR_LOOP: [u32; 3] = [0x05_FFBC, 0x06_00A8, 0x06_01C4];
    /// Where each template goes when the player comes near.
    pub const NEAR_NEXT: [u32; 3] = [0x06_0008, 0x06_00F4, 0x05_FE26];
    pub const BREAK: u32 = 0x06_0210;
    pub const BREAK_LOOP: u32 = 0x06_0242;
    pub const SHARD: u32 = 0x06_025E;
    pub const SHARD_LOOP: u32 = 0x06_02BE;
    pub const BOOM: u32 = 0x07_7EDA;
}

pub mod armored_car {
    /// Armoured vehicle of scene 4: graphics, margin, script and turret.
    pub const GFX: u16 = 0xE5;
    pub const MARGIN: u16 = 0xF0;
    pub const SCRIPT: u32 = 0x2E_C180;
    pub const TURRET: u32 = 0x08_7AA0;
    pub const WAIT: u32 = 0x08_7828;
    /// Enters combat when left of this X.
    pub const ENGAGE_X: i16 = 0x100;
    /// Mission flag that turns on the edge-reached test (off while the armoured
    /// vehicle is on scene).
    pub const EDGE_ENABLE: u32 = 0x10_E39A;
    /// Health: table by difficulty plus a base.
    pub const HP_TABLE: u32 = 0x2C_0628;
    pub const HP_BASE: u16 = 0x2E4;
    /// Box the players collide with.
    pub const CONTACT_BOX: u32 = 0x60;
    pub const CONTACT: u32 = 0x2E_DE46;
    pub const RUN: u32 = 0x08_7876;
    /// Damage states: health at which it goes to them, smoke, script and loop.
    pub const DAMAGED1_HP: i16 = 0x29A;
    pub const DAMAGED1_SMOKE: u32 = 0x2E_D0C0;
    pub const DAMAGED1: u32 = 0x08_78D8;
    pub const DAMAGED1_SCRIPT: u32 = 0x2E_C19A;
    pub const DAMAGED1_RUN: u32 = 0x08_78F4;
    pub const DAMAGED2_HP: i16 = 0xF6;
    pub const DAMAGED2_SMOKE: u32 = 0x2E_D0D2;
    pub const DAMAGED2: u32 = 0x08_7956;
    pub const DAMAGED2_SCRIPT: u32 = 0x2E_C1AE;
    pub const DAMAGED2_RUN: u32 = 0x08_7972;
    pub const SND_DAMAGED: u16 = 0x102B;
    /// On bursting: sound, smokes, the ruin painted on the layer (two rows),
    /// the explosion box and the debris.
    pub const SND_BLAST: u16 = 0x1038;
    pub const BLAST_SMOKE: [u32; 2] = [0x2E_D0E4, 0x2E_CFCC];
    pub const WRECK_CELLS: [u32; 2] = [0x2E_DD56, 0x2E_DD68];
    pub const BLAST_BOX: u32 = 0x08_7A62;
    pub const WRECK: u32 = 0x08_7A18;
    pub const WRECK_POINTS: u32 = 0x5000;
    pub const WRECK_SCRIPT: u32 = 0x2E_C1C2;
    pub const WRECK_RUN: u32 = 0x08_7A3E;
    /// Explosion box: lasts 17 frames with its attack list.
    pub const TIMER: u32 = 0x72;
    pub const BLAST_FRAMES: u16 = 0x10;
    pub const BLAST_RUN: u32 = 0x08_7A6E;
    pub const ATTACKS: u32 = 0x4C;
    pub const BLAST_ATTACKS: u32 = 0x2E_CC34;
    /// Turret: attributes and fixed depth, script by the vehicle's state (the
    /// parent's `VARIANT`; 3 = goes).
    pub const TURRET_ATTR: u16 = 0x8000;
    pub const TURRET_Y: u16 = 0x80;
    pub const TURRET_RUN: u32 = 0x08_7AD0;
    pub const TURRET_SCRIPTS: u32 = 0x2E_C21A;
    pub const TURRET_GONE: u8 = 3;
}

pub mod rescue_squad {
    /// Breakable target: type (+$98), times it smokes (+$99) and health (+$9A);
    /// it stores its smoke in +$70 and its view margins in +$74.
    pub const KIND: u32 = 0x98;
    pub const COUNT: u32 = 0x99;
    pub const HP_BYTE: u32 = 0x9A;
    pub const SMOKE: u32 = 0x70;
    pub const MARGINS: u32 = 0x74;
    /// By type: hit box, smoke and margins.
    pub const TARGETS: [(u32, u32, u32); 3] = [
        (0x2E_92AA, 0x2E_9C12, 0x2E_9838),
        (0x2E_92FE, 0x2E_9C24, 0x2E_9842),
        (0x2E_9352, 0x2E_9C36, 0x2E_984C),
    ];
    pub const TARGET_SCRIPT: u32 = 0x2E_6BF0;
    pub const TARGET_RUN: u32 = 0x08_4E5A;
    /// Decoy: script, infinite health and margins.
    pub const DECOY_SCRIPT: u32 = 0x2E_7812;
    pub const DECOY_HP: u16 = 0x7FFF;
    pub const DECOY_MARGINS: u32 = 0x2E_9856;
    pub const DECOY_RUN: u32 = 0x08_4EF0;
    /// Flying transport: graphics, attributes and flight states.
    pub const FLYER_GFX: u16 = 0x1B1;
    pub const FLYER_ATTR: u16 = 0x2000;
    pub const TIMER: u32 = 0x72;
    pub const ATTR: u32 = 0x38;
    pub const VEL_Y: u32 = 0x2A;
    /// Heights (in units of 16) at which it turns round: `+$98` if rising
    /// (positive speed) and `+$99` if going down; the speed comes from `+$9A`.
    pub const TURN_UP: u32 = 0x98;
    pub const TURN_DOWN: u32 = 0x99;
    pub const SPEED: u32 = 0x9A;
    pub const CLIMB: u32 = 0x08_4F5E;
    pub const CLIMB_RUN: u32 = 0x08_4F86;
    pub const CLIMB_SCRIPT: u32 = 0x2E_7828;
    pub const DESCEND: u32 = 0x08_4FCA;
    pub const DESCEND_RUN: u32 = 0x08_501E;
    pub const DESCEND_SCRIPT: u32 = 0x2E_7866;
    pub const SND_FLAP: u16 = 0x1074;
    pub const GLIDE: u32 = 0x08_5062;
    pub const GLIDE_RUN: u32 = 0x08_5084;
    pub const GLIDE_SCRIPT: u32 = 0x2E_78A4;
    pub const SND_GLIDE: u16 = 0x1075;
    pub const GLIDE_FRAMES: u16 = 0x0A;
    pub const HOVER: u32 = 0x08_50C6;
    pub const HOVER_RUN: u32 = 0x08_50DE;
    pub const HOVER_FRAMES: u16 = 0x14;
    pub const FLYER_MARGINS: u32 = 0x2E_9860;
    /// Wobble: 1 out of every 32 frames, two steps of ±1 pixel.
    pub const WOBBLE_MASK: u16 = 0x1F;
    pub const WOBBLE_STEPS: u16 = 2;
    pub const WOBBLE_VEL: u16 = 0x100;
    /// Platform that can be stood on: from X−$60, $C0 wide.
    pub const DECK_DX: u16 = 0x60;
    pub const DECK_W: u16 = 0xC0;
    /// On going down with the camera before `DROP_PROGRESS` it drops the load.
    pub const PROGRESS: u32 = 0x10_6F5C;
    pub const DROP_PROGRESS: i16 = 0x108;
    pub const CARGO: u32 = 0x08_512C;
    pub const CARGO_RUN: u32 = 0x08_5134;
    // Rescued prisoners of the miniboss (`$084836`–`$084DB0`).
    pub const PARENT: u32 = 0x0C;
    /// Turn of the rescued one (and turn counter in the parent).
    pub const STEP: u32 = 0x21;
    pub const BOB: u32 = 0x72;
    pub const VEL_X: u32 = 0x28;
    pub const ACCEL_Y: u32 = 0x2E;
    pub const CONTACT: u32 = 0x60;
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    /// Two scripts per rescued one (waiting, freed).
    pub const STEP_SCRIPTS: u32 = 0x2E_77CA;
    pub const HOSTAGE_GFX: u16 = 0xA9;
    pub const HOSTAGE_WAIT: u32 = 0x08_4876;
    pub const HOSTAGE_FREED: u32 = 0x08_489A;
    pub const HOSTAGE_FREED_RUN: u32 = 0x08_48C6;
    pub const HOSTAGE_RISE: u32 = 0x08_48DE;
    pub const HOSTAGE_RISE_RUN: u32 = 0x08_48F8;
    pub const HOSTAGE_AWAY: u32 = 0x08_4932;
    pub const HOSTAGE_AWAY_RUN: u32 = 0x08_493C;
    pub const RISE_ACCEL: u16 = 0xFFF0;
    pub const BALLOON: u32 = 0x2E_993C;
    pub const BALLOON_FLAG: u8 = 1 << 6;
    pub const BALLOON_DY: u16 = 0x40;
    pub const AWAY_Y: i16 = 0x40;
    pub const SND_JINGLE: u16 = 0x1026;
    pub const SND_JINGLE_LAST: u16 = 0x1032;
    /// Leader of the rescued ones.
    pub const LEAD_GFX: u16 = 0x85;
    pub const LEAD_HP: u32 = 0x2C_0218;
    pub const LEAD_DXY: (u16, u16) = (0x98, 8);
    pub const LEAD_WAIT: u32 = 0x08_49A8;
    pub const LEAD_EDGE_X: i16 = 0x150;
    pub const LEAD_SCRIPT: u32 = 0x2E_7566;
    pub const PARTNER: u32 = 0x08_4AAA;
    pub const BAZOOKA: u32 = 0x06_AA14;
    pub const BAZOOKA_DX: u16 = 0x65;
    pub const BAZOOKA_ARG: u32 = 0x98;
    pub const BAZOOKA_KIND: u8 = 0x12;
    pub const LEAD_CONTACT: u32 = 0x2E_B06C;
    pub const LEAD_RUN: u32 = 0x08_4A10;
    pub const SCROLL: u32 = 0x10_6F50;
    pub const ARMOR_SCROLL: i16 = 0x4F0;
    pub const LEAD_ARMOR: u32 = 0x2E_915A;
    pub const SND_LEAD_DEAD: u16 = 0x1028;
    pub const LEAD_LISTS: [u32; 3] = [0x2E_98A2, 0x2E_98B4, 0x2E_9AEE];
    pub const LEAD_CELLS: u32 = 0x2E_ACC4;
    /// Pair and their parachute jump.
    pub const PARTNER_GFX: u16 = 0x0E;
    pub const PARTNER_DXY: (u16, u16) = (0x17, 0x28);
    pub const PARTNER_SCRIPT: u32 = 0x2C_10D8;
    pub const PARTNER_RUN: u32 = 0x08_4AF2;
    pub const CHUTE: u32 = 0x08_4C5E;
    pub const JUMP: u32 = 0x08_4B24;
    pub const JUMP_RUN: u32 = 0x08_4B4A;
    pub const JUMP_ACCEL: u16 = 0xFFE0;
    pub const JUMP_SCRIPTS: [u32; 4] = [0x2B_5B92, 0x2B_5C22, 0x2B_5CFA, 0x2B_604A];
    pub const OPEN: u32 = 0x08_4B62;
    pub const OPEN_RUN: u32 = 0x08_4B82;
    pub const DRIFT: u32 = 0x08_4B9A;
    pub const DRIFT_RUN: u32 = 0x08_4BBA;
    pub const GLIDE_AWAY: u32 = 0x08_4BD2;
    pub const GLIDE_AWAY_RUN: u32 = 0x08_4BFE;
    pub const GLIDE_VEL: (u16, u16) = (0xFE80, 0x27);
    pub const GLIDE_SOUND_X: i16 = 0x84;
    pub const SND_GLIDE_AWAY: u16 = 0x1040;
    pub const GONE: u32 = 0x08_4C26;
    pub const GONE_RUN: u32 = 0x08_4C2C;
    pub const GONE_X: i16 = 0x64;
    pub const CHUTE_GFX: u16 = 4;
    pub const CHUTE_SCRIPT: u32 = 0x2E_75C0;
    pub const CHUTE_RUN: u32 = 0x08_4C86;
    pub const CHUTE_DY: u16 = 0x1E;
    /// Cage with a prize.
    pub const CAGE_MARGIN: u16 = 0x20;
    pub const CAGE_HP: u16 = 0x0A;
    pub const CAGE_HITBOX: u32 = 0x2E_9202;
    pub const CAGE_RUN: u32 = 0x08_4CD2;
    pub const CAGE_POINTS: u32 = 0x2000;
    pub const SND_CAGE: u16 = 0x1027;
    pub const CAGE_BLITS: u32 = 0x2E_AB04;
    pub const CAGE_LIST: u32 = 0x2E_9AB8;
    /// Prisoner.
    pub const PRISONER_GFX: u16 = 0xA8;
    pub const PRISONER_MARGIN: u16 = 0x40;
    pub const PRISONER_SCRIPT: u32 = 0x2E_77BA;
    pub const PRISONER_ATTR: u16 = 0x8000;
    pub const PRISONER_RUN: u32 = 0x08_4D92;
}


/// Shots of the heavy weapons (`system::heavy_shot`): the machine gun's bullet
/// and the rocket launcher's rocket, with its seekers and trail. The shotgun is
/// `thrown`.
pub mod heavy_shot {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    /// Subpixels of the position (`+$26`/`+$27`) and fractional part of the
    /// speed (`+$29`/`+$2B`), for the fine advance of the trail.
    pub const SUB_X: u32 = 0x26;
    pub const SUB_Y: u32 = 0x27;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_MASK: u16 = 0xFFE3;
    pub const ATTR_BITS: u16 = 0x10;
    /// Mirror: bit 0 = horizontal, bit 1 = vertical.
    pub const FACING: u32 = 0x3A;
    pub const FLIP_X: u8 = 1 << 0;
    pub const FLIP_Y: u8 = 1 << 1;
    pub const ATTACKS: u32 = 0x4C;
    /// Direction of the shot (that of `player_fire::HEAVY_DIR`: 0 forward, 1
    /// up, 2 down or back, 3 diagonal; bit 0 = comes out vertically) and sense
    /// of the player.
    pub const DIR: u32 = 0x98;
    pub const SIDE: u32 = 0x99;
    pub const DIR_VERTICAL: u8 = 1 << 0;
    pub const DIR_UP: u8 = 1;
    pub const DIR_DIAGONAL: u8 = 3;
    pub const SIDE_MASK: u8 = 1 << 1;
    /// The owner's (for the trail and the seekers).
    pub const OWNER: u32 = 0x0C;
    pub const ANGLE: u32 = 0x74;

    /// Machine gun bullet: global signal, attributes, graphics, scripts
    /// (vertical / horizontal), sense on each axis (`-1`, `0`, `1`), exit point
    /// from the player and impact sound.
    pub const HMG_FIRED: u32 = 0x10_A2D1;
    pub const HMG_ATTR: u16 = 0xD000;
    pub const HMG_GFX: u16 = 0x19B;
    pub const HMG_SCRIPT_V: u32 = 0x2F_86EC;
    pub const HMG_SCRIPT_H: u32 = 0x2F_865C;
    pub const HMG_AIM_X: u32 = 0x5C;
    pub const HMG_AIM_Y: u32 = 0x5E;
    pub const HMG_UP_DX: u16 = 2;
    pub const HMG_UP_DY: u16 = 0x3E;
    pub const HMG_SPEED: u16 = 0x19;
    pub const HMG_DY: u16 = 0x14;
    pub const HMG_SND_HIT: u16 = 0x1086;
    pub const HMG_FLY: u32 = 0x09_C5D0;

    /// Rocket: attributes, graphics, scripts (upwards; sideways by variant
    /// `ROCKET_VARIANT`), acceleration, attacks, seekers, off screen margins
    /// and states.
    pub const ROCKET_ATTR: u16 = 0xD000;
    pub const ROCKET_GFX: u16 = 0x17C;
    pub const ROCKET_SCRIPT_UP: u32 = 0x2F_7A70;
    pub const ROCKET_SCRIPT_SIDE: [u32; 2] = [0x2F_7AC6, 0x2F_7AAC];
    pub const ROCKET_VARIANT: u32 = 0x9A;
    pub const ROCKET_ACCEL: u16 = 0x20;
    pub const ROCKET_ATTACKS_UP: u32 = 0x2F_7ED4;
    pub const ROCKET_ATTACKS_SIDE: u32 = 0x2F_7DDC;
    pub const ROCKET_MARGINS: u32 = 0x09_BE9E;
    /// Every `TRAIL_EVERY + 1` frames it releases a puff of trail.
    pub const TRAIL_TIMER: u32 = 0x76;
    pub const TRAIL_EVERY: u16 = 2;
    pub const ROCKET_FLY: u32 = 0x09_BFA6;
    pub const ROCKET_DESTROYED: u32 = 0x09_BFFE;
    pub const ROCKET_BURST: u32 = 0x09_C00A;
    pub const ROCKET_BURST_LOOP: u32 = 0x09_C052;
    /// Burst: sound, graphics and scripts (vertical / horizontal).
    pub const BURST_SND: u16 = 0x1025;
    pub const BURST_GFX: u16 = 0x4;
    pub const BURST_SCRIPT_V: u32 = 0x2F_7CC0;
    pub const BURST_SCRIPT_H: u32 = 0x2F_7C46;

    /// Trail: graphics, attributes, script, backward impulse and loop.
    pub const TRAIL: u32 = 0x09_C0A4;
    pub const TRAIL_GFX: u16 = 0x17C;
    pub const TRAIL_ATTR: u16 = 0x2000;
    pub const TRAIL_SCRIPT: u32 = 0x2F_7D3A;
    pub const TRAIL_PUSH: i16 = 0x400;
    pub const TRAIL_LOOP: u32 = 0x09_C10C;

    /// Seekers: child task that follows the rocket with a harmless box against
    /// the enemies and, on touching one, steers it that way (the sideways one
    /// corrects Y, the upward one X). Routines, attacks and loops.
    pub const SEEKER_SIDE: u32 = 0x09_C13C;
    pub const SEEKER_UP: u32 = 0x09_C1AC;
    pub const SEEKER_ATTACKS_SIDE: u32 = 0x2F_7E80;
    pub const SEEKER_ATTACKS_UP: u32 = 0x2F_7F78;
    pub const SEEKER_SIDE_LOOP: u32 = 0x09_C152;
    pub const SEEKER_UP_LOOP: u32 = 0x09_C1C2;
    /// The sideways one aims `SEEK_DY` below the enemy's Y.
    pub const SEEK_DY: u16 = 0x1E;
    /// Routine of a task being removed.
    pub const TASK_FINISHING: u32 = 0x00_052A;
}

/// Helicopter of scene 4 (`system::heli`): enters from the right, releases a
/// ledge with its soldier and, as its health drops, goes through two damage
/// states until it crashes.
pub mod heli {
    pub const X: u32 = 0x22;
    pub const SHRINK: [u32; 2] = [0x32, 0x33];
    pub const FLIP: u32 = 0x3A;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_INIT: u16 = 0x2000;
    pub const DROPPER_ATTR: u16 = 0;
    /// State read by the children (`$FF` = dead).
    pub const STATE: u32 = 0x20;
    pub const DEAD: u8 = 0xFF;
    pub const HP: u32 = 0x66;
    pub const MARGIN: u32 = 0x70;
    pub const MARGIN_INIT: u16 = 0x50;
    /// Frames of fast blinking of the rotor on being hit.
    pub const BLINK: u32 = 0x72;
    pub const BLINK_FRAMES: u16 = 0xF;
    /// Rotor tiles: current one and the pair that alternates.
    pub const ROTOR: [u32; 3] = [0x14, 0x16, 0x18];
    pub const FRAME: u32 = 0x10_6F28;
    /// Graphics (two entries), health (table by difficulty and base) and the
    /// health it is kept at while entering.
    pub const GFX: [u16; 2] = [0x86, 0x87];
    pub const HP_TABLE: u32 = 0x2C_05A6;
    pub const HP_BASE: u16 = 0x17C;
    pub const SCRIPT: u32 = 0x2E_C226;
    pub const DROPPER: u32 = 0x08_7EAE;
    pub const CELLS: u32 = 0x2E_DD7E;
    pub const CONTACT_BOX: u32 = 0x60;
    pub const CONTACT: u32 = 0x2E_DDFA;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    /// Bits of `FLAGS2` (`+$13`) cleared every frame.
    pub const FLAGS2: u32 = 0x13;
    pub const HIT: u8 = 1 << 3;
    pub const DEAD_BIT: u8 = 1 << 0;
    /// Comes near when left of `APPROACH_X`.
    pub const APPROACH_X: i16 = 0x100;
    pub const RUN: u32 = 0x08_7BB6;
    pub const APPROACH: u32 = 0x08_7C22;
    pub const APPROACH_SCRIPT: u32 = 0x2E_C23C;
    pub const APPROACH_RUN: u32 = 0x08_7C34;
    /// In flight: watches event list `WATCH_LIST` with byte `WATCH_FLAG` (which
    /// it sets to `$FF` on leaving or dying).
    pub const HOVER: u32 = 0x08_7C9A;
    pub const HOVER_RUN: u32 = 0x08_7CB6;
    pub const WATCH_LIST: u32 = 0x0E_E042;
    pub const WATCH_FLAG: u16 = 0x82;
    pub const DAMAGED1_HP: i16 = 0xFC;
    pub const DAMAGED1: u32 = 0x08_7D1C;
    pub const DAMAGED1_SCRIPT: u32 = 0x2E_C2CE;
    pub const DAMAGED1_RUN: u32 = 0x08_7D38;
    pub const DAMAGED2_HP: i16 = 0x7E;
    pub const DAMAGED2: u32 = 0x08_7D9E;
    pub const DAMAGED2_SCRIPT: u32 = 0x2E_C2DE;
    pub const DAMAGED2_RUN: u32 = 0x08_7DBA;
    pub const SND_DAMAGED: u16 = 0x1027;
    /// Crashes: points, sound, explosion, ruin on the layer, smokes and falling
    /// script.
    pub const CRASH: u32 = 0x08_7E20;
    pub const CRASH_POINTS: u32 = 0x5000;
    pub const SND_CRASH: u16 = 0x1023;
    pub const CRASH_BLAST: u32 = 0x07_7FD6;
    pub const CRASH_CELLS: u32 = 0x2E_DD92;
    pub const CRASH_SMOKE: [u32; 2] = [0x2E_D176, 0x2E_D188];
    pub const CRASH_SCRIPT: u32 = 0x2E_C2EE;
    pub const CRASH_RUN: u32 = 0x08_7E90;
    /// Dropper: graphics, script, the ledge it releases (width and the
    /// dropper's byte that removes it), its X and the final explosion.
    pub const DROPPER_GFX: u16 = 0x88;
    pub const DROPPER_SCRIPT: u32 = 0x2E_C2FE;
    pub const DROPPED: u32 = 0x83;
    pub const LEDGE: u32 = 0x07_7228;
    pub const LEDGE_DX: u16 = 0x58;
    pub const LEDGE_WIDTH: u8 = 0x30;
    pub const LEDGE_FLAG: u8 = 0x83;
    pub const DROPPER_RUN: u32 = 0x08_7F0C;
    pub const DROPPER_BLAST: u32 = 0x07_7F6A;
    /// Fields of the created ledge.
    pub const C_WIDTH: u32 = 0x98;
    pub const C_FLAG: u32 = 0x99;
}

/// Rolling bomb (`system::roller`): rolls in its facing, accelerating, goes up
/// and down the slopes and bursts on colliding, on hitting or on dying.
pub mod roller {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_Y: u32 = 0x2E;
    /// Target vertical speed (follows the slope).
    pub const TARGET_VY: u32 = 0x36;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const FACING_RIGHT: u8 = 1 << 0;
    pub const HITBOX: u32 = 0x48;
    pub const ATTACKS: u32 = 0x4C;
    pub const HP: u32 = 0x66;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const FLAG_6B_4: u8 = 1 << 4;
    /// Pose by vertical speed (0 = flat, 1 = going up, 2 = going down); in the
    /// parent, cleared on releasing it.
    pub const POSE: u32 = 0x70;
    pub const FLAGS2: u32 = 0x13;
    pub const FLAGS3: u32 = 0x5A;
    pub const SPENT: u8 = 1 << 1;
    pub const HIT: u8 = 1 << 3;
    pub const BLOWN: u8 = 1 << 5;
    /// Enemy layer it hangs from.
    pub const PARENT: u32 = 0x10_0800;
    pub const TASK: u32 = 0x05_6870;
    pub const ATTR_INIT: u16 = 0xD000;
    pub const ATTR_MASK: u16 = 0xFFE3;
    pub const ATTR_BITS: u16 = 0x10;
    pub const GFX: u16 = 0xE;
    pub const SCRIPT: u32 = 0x05_6670;
    pub const VEL_Y_INIT: u16 = 0x80;
    pub const ACC_Y_INIT: u16 = 0xFFFC;
    pub const DY: u16 = 0x28;
    pub const HP_INIT: u16 = 0x64;
    pub const HITBOXES: u32 = 0x05_661C;
    pub const ATTACK_LIST: u32 = 0x05_65C8;
    pub const RUN: u32 = 0x05_68E2;
    /// Horizontal acceleration per frame and on touching the ground.
    pub const ACCEL: u16 = 0x10;
    pub const LAND_ACC_Y: u16 = 0x10;
    /// Slope probes: `PROBE_DX` ahead, `PROBE_DY` above.
    pub const PROBE_DX: u16 = 7;
    pub const PROBE_DY: u16 = 8;
    pub const MARGINS: u32 = 0x05_5CC8;
    pub const SND_HIT: u16 = 0x108D;
    pub const HIT_PUSH: u16 = 0x300;
    pub const SND_BLAST: u16 = 0x1022;
    pub const BLAST_ATTR: u16 = 0x2000;
}

/// Jumping debris and four-piece prop of scene 4 (`system::quad_prop`).
pub mod quad_prop {
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const SHRINK: [u32; 2] = [0x32, 0x33];
    pub const ATTR: u32 = 0x38;
    pub const HITBOX: u32 = 0x48;
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    pub const HP: u32 = 0x66;
    pub const MARGIN: u32 = 0x70;
    /// Smoke released on breaking (launcher description).
    pub const SMOKE: u32 = 0x88;
    /// Debris: graphics, random X speed (`0..=SCATTER_MASK`, with the sign of
    /// bit 0), script, margins and loop.
    pub const SCATTER_GFX: u16 = 0xF3;
    pub const SCATTER_MASK: u16 = 0x7F;
    pub const SCATTER_SCRIPT: u32 = 0x2D_E4B0;
    pub const SCATTER_MARGINS: u32 = 0x29_8736;
    pub const SCATTER_LOOP: u32 = 0x08_7F8E;
    /// The four pieces: routine, script and smoke of each.
    pub const PIECES: [u32; 4] = [0x08_800E, 0x08_8028, 0x08_8042, 0x08_805C];
    pub const PIECE_SCRIPTS: [u32; 4] = [0x2E_C30E, 0x2E_C324, 0x2E_C33A, 0x2E_C350];
    pub const PIECE_SMOKE: [u32; 4] = [0x2E_D19A, 0x2E_D1AC, 0x2E_D1BE, 0x2E_D1D0];
    pub const PIECE_GFX: u16 = 0xE4;
    pub const PIECE_MARGIN: u16 = 0x40;
    pub const PIECE_HP: u16 = 0xA;
    pub const PIECE_ATTR: u16 = 0x8000;
    pub const PIECE_LOOP: u32 = 0x08_80B0;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const SND_BREAK: u16 = 0x102E;
}

/// Bazooka soldier (`system::bazooka`, templates 87/88).
pub mod bazooka {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_Y: u32 = 0x2E;
    pub const SPEED: u32 = 0x36;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const HITBOX: u32 = 0x48;
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    pub const ATTACKS: u32 = 0x4C;
    pub const CONTACT_BOX: u32 = 0x60;
    pub const HP: u32 = 0x66;
    pub const FLAGS_12: u32 = 0x12;
    pub const BIT_12_1: u8 = 1 << 1;
    pub const FLAGS2: u32 = 0x13;
    pub const HIT: u8 = 1 << 3;
    pub const FROZEN: u8 = 1 << 6;
    pub const WALLS: u32 = 0x69;
    pub const WALL_RIGHT: u8 = 1 << 0;
    pub const WALL_LEFT: u8 = 1 << 1;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const HAS_WEAPON: u8 = 1 << 2;
    /// Attack timer, state read by the weapon (0 waiting, 1 alert, 2 aiming, 3
    /// reloading, 4 firing, 6 dying), signal from the weapon to the soldier,
    /// wait counter, where he wants to face, hit on this frame, graphics
    /// variant and target.
    pub const TIMER: u32 = 0x70;
    pub const STATE: u32 = 0x72;
    pub const SIGNAL: u32 = 0x73;
    pub const COUNT: u32 = 0x74;
    pub const WANT_FACING: u32 = 0x75;
    pub const HURT: u32 = 0x78;
    pub const GFX_VARIANT: u32 = 0x7A;
    pub const TARGET: u32 = 0x90;
    pub const NO_TARGET: u32 = 0xFFFF_FFFF;
    /// Mission parameters (`+$98`…`+$9F`).
    pub const PARAM_RANGE: u32 = 0x98;
    pub const PARAM_SIDE: u32 = 0x99;
    pub const PARAM_GFX: u32 = 0x9A;
    pub const PARAM_9C: u32 = 0x9C;
    pub const PARAM_9D: u32 = 0x9D;
    pub const TRACK_TARGET: u32 = 0x9E;
    pub const PARAM_9F: u32 = 0x9F;
    pub const ST_IDLE: u8 = 0;
    pub const ST_ALERT: u8 = 1;
    pub const ST_AIM: u8 = 2;
    pub const ST_RELOAD: u8 = 3;
    pub const ST_FIRE: u8 = 4;
    pub const ST_DEAD: u8 = 6;
    /// Attacks of both templates.
    pub const ATTACK_LISTS: [u32; 2] = [0x2C_A238, 0x2C_A2D8];
    /// Tables by difficulty: speed, timer, health, wait, aiming and burst.
    pub const T_SPEED: u32 = 0x2B_D468;
    pub const T_TIMER: u32 = 0x2B_D4EA;
    pub const T_HP: u32 = 0x2B_D3E6;
    pub const T_IDLE: u32 = 0x2B_D670;
    pub const T_AIM: u32 = 0x2B_D56C;
    pub const T_BURST: u32 = 0x2B_D5EE;
    pub const RELOAD_EXTRA: u16 = 0x1E;
    /// Scripts (standing; walking, stopping and turning by whether or not he
    /// faces where he wants; aiming; dying).
    pub const S_STAND: u32 = 0x2C_A84A;
    pub const S_WALK: [u32; 2] = [0x2C_A690, 0x2C_A74A];
    pub const S_STOP: [u32; 2] = [0x2C_A996, 0x2C_A898];
    pub const S_TURN: [u32; 2] = [0x2C_AA94, 0x2C_ABAA];
    pub const S_AIM: u32 = 0x2C_ACC0;
    pub const S_DIE: u32 = 0x2C_AF58;
    pub const CORPSE_FRAMES: u16 = 0x3C;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    /// Out of view (margins) or left of `LEFT_LIMIT`.
    pub const MARGINS: u32 = 0x2C_A3D0;
    pub const LEFT_LIMIT: i16 = -0x80;
    /// Turns round on reaching the screen edges.
    pub const EDGE_LEFT: i16 = 0x30;
    pub const EDGE_RIGHT: i16 = 0x110;
    pub const BEHIND_DX: u16 = 8;
    /// Horizontal range by height difference (`>> 5`, up to `$80`).
    pub const RANGE_TABLES: u32 = 0x2C_A44C;
    pub const RANGE_DY_MAX: i16 = 0x80;
    /// Graphics by variant, attributes, contact and hit box, the child weapon
    /// and the timer of `+$1C`.
    pub const GFX_TABLE: u32 = 0x2C_A404;
    pub const TIMER_1C: u32 = 0x1C;
    pub const TIMER_1C_INIT: u16 = 7;
    pub const ATTR_INIT: u16 = 0x8000;
    pub const ATTR_MASK: u16 = 0xFFE3;
    pub const ATTR_BITS: u16 = 0x14;
    pub const CONTACT: u32 = 0x2C_A198;
    pub const HITBOXES: u32 = 0x2C_A1E4;
    pub const WEAPON: u32 = 0x06_ACB2;
    /// Rutinas.
    pub const IDLE: u32 = 0x06_A0D4;
    pub const IDLE_LOOP: u32 = 0x06_A100;
    pub const WALK: u32 = 0x06_A12A;
    pub const WALK_LOOP: u32 = 0x06_A16E;
    pub const STOP: u32 = 0x06_A1B4;
    pub const STOP_LOOP: u32 = 0x06_A1E8;
    pub const TURN: u32 = 0x06_A20C;
    pub const TURN_LOOP: u32 = 0x06_A23C;
    pub const ALERT: u32 = 0x06_A270;
    pub const ALERT_LOOP: u32 = 0x06_A2A0;
    pub const BURST: u32 = 0x06_A2BC;
    pub const ATTACK: u32 = 0x06_A2D0;
    pub const AIM_LOOP: u32 = 0x06_A30A;
    pub const RELOAD_LOOP: u32 = 0x06_A374;
    pub const DIE: u32 = 0x06_A3D6;
    pub const DIE_LOOP: u32 = 0x06_A3F8;
    pub const CORPSE: u32 = 0x06_A41C;
    pub const CORPSE_LOOP: u32 = 0x06_A43C;
    pub const VANISH: u32 = 0x06_A452;
    /// Death by explosion (called from the animation scripts).
    pub const SND_DEBRIS: u16 = 0x1033;
    pub const SND_EXPLODE: u16 = 0x1021;
    /// Descriptions of the piece launcher (`layout::spawner`).
    pub const DEBRIS_A: u32 = 0x2C_A3E0;
    pub const DEBRIS_B: u32 = 0x2C_A3F2;
    /// `Explosion_FlashSndB_077fd6`.
    pub const EXPLOSION: u32 = 0x07_7FD6;
    /// Sprite attribute of the pieces and the explosion.
    pub const FX_ATTR: u16 = 0x4000;
}

/// Weapon of the bazooka soldier (child task), its flash and its rocket.
pub mod bazooka_weapon {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    /// Aiming angle (0…15; 8 = horizontal) and its copy of `+$5C`.
    pub const AIM: u32 = 0x34;
    pub const AIM_SAVE: u32 = 0x5C;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const HITBOX: u32 = 0x48;
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    pub const FLAGS_5A: u32 = 0x5A;
    pub const FLAGS2: u32 = 0x13;
    pub const SPENT: u8 = 1 << 1;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const FLAG_6B_4: u8 = 1 << 4;
    /// State copied from the soldier (`layout::bazooka::STATE`), counter,
    /// offset of the flash, the soldier's hit, range and target.
    pub const STATE: u32 = 0x72;
    pub const SIGNAL: u32 = 0x73;
    pub const COUNT: u32 = 0x74;
    pub const OFFSET: [u32; 2] = [0x76, 0x77];
    pub const HURT: u32 = 0x78;
    pub const STEEP: u32 = 0x79;
    pub const TARGET: u32 = 0x90;
    pub const RANGE: u32 = 0x98;
    pub const TALL: u32 = 0x9C;
    pub const VARIANT: u32 = 0x9D;
    pub const TRACK_TARGET: u32 = 0x9E;
    pub const MEASURE: u32 = 0x9F;
    pub const ST_DEAD: u8 = 6;
    pub const AIM_LEVEL: u16 = 8;
    pub const AIM_TALL: u16 = 4;
    pub const AIM_SHORT: u16 = 0xC;
    pub const AIM_LIMIT: u16 = 0xD;
    /// Substate by the soldier's state (normal and variant).
    pub const STATE_TABLES: [u32; 2] = [0x2C_A644, 0x2C_A664];
    pub const NO_STATE: u32 = 0xFFFF_FFFF;
    /// Range by distance to the target.
    pub const RANGE_NEAR: i16 = 0x70;
    pub const RANGE_MID: i16 = 0xB0;
    /// Angle by `dx` (target above / below) and its mirror.
    pub const AIM_UP: u32 = 0x2C_A5F0;
    pub const AIM_DOWN: u32 = 0x2C_A612;
    pub const AIM_MIRROR: u32 = 0x2C_A634;
    pub const AIM_DX_MAX: i16 = 0x100;
    /// Very close in height (`-8`…`$28`): horizontal (0) or backwards (8).
    pub const NEAR_DY: (i16, i16) = (-8, 0x28);
    pub const AIM_BEHIND: u8 = 8;
    /// Scripts: still, shot by angle, hit of the soldier, state 5.
    pub const S_IDLE: u32 = 0x2C_B082;
    pub const S_FIRE: u32 = 0x2C_B1AC;
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    pub const S_HURT: u32 = 0x2C_B8CE;
    pub const S_STATE5: u32 = 0x2C_C1F0;
    /// Shot: sound, exit of the rocket by angle.
    pub const SND_FIRE: u16 = 0x1064;
    pub const MUZZLE: u32 = 0x2C_A470;
    /// Flies off when the soldier dies.
    pub const FLY_VX: u16 = 0xFFDE;
    pub const FLY_VY: u16 = 0x0663;
    pub const FLY_ACC_Y: u16 = 0xFF93;
    pub const FLY_TOP: i16 = 0xC0;
    pub const ATTR_FLY: u16 = 0x4000;
    pub const ATTR_MASK: u16 = 0xFFE3;
    /// Flash: graphics, script and height.
    pub const FLASH_GFX: u16 = 8;
    pub const FLASH_BITS: u16 = 0x1C;
    pub const FLASH_SCRIPT: u32 = 0x2D_D6D2;
    pub const FLASH_DY: u16 = 8;
    /// Rocket: speeds by range and angle (6 bytes), graphics, script,
    /// attributes (with a slope, `ATTR_STEEP`), margins and sound on colliding.
    pub const ROCKET_VEL: u32 = 0x2C_A4B0;
    pub const ROCKET_GFX: u16 = 0x173;
    pub const ROCKET_SCRIPT: u32 = 0x2C_C686;
    pub const ATTR_ROCKET: u16 = 0xD000;
    pub const ROCKET_BITS: u16 = 0x1C;
    pub const STEEP_BITS: u16 = 8;
    pub const ROCKET_MARGINS: u32 = 0x2C_A3D8;
    pub const SND_HIT: u16 = 0x1025;
    /// Rutinas.
    pub const START_IDLE: u32 = 0x06_ACCA;
    pub const IDLE_LOOP: u32 = 0x06_ACE2;
    pub const ALERT_LOOP: u32 = 0x06_AD34;
    pub const FIRE_LOOP: u32 = 0x06_ADC8;
    pub const RELOAD_LOOP: u32 = 0x06_AE0C;
    pub const WAIT_LOOP: u32 = 0x06_AE8A;
    pub const VARIANT_LOOP: u32 = 0x06_AEE6;
    pub const STATE5_LOOP: u32 = 0x06_AF2A;
    pub const FLY_LOOP: u32 = 0x06_AFA4;
    pub const FALL_LOOP: u32 = 0x06_AFFC;
    pub const EXPLODE: u32 = 0x06_B014;
    pub const FLASH: u32 = 0x06_B038;
    pub const ROCKET: u32 = 0x06_B0AA;
    pub const ROCKET_STEEP_LOOP: u32 = 0x06_B158;
    pub const ROCKET_LOOP: u32 = 0x06_B172;
    pub const ROCKET_HIT: u32 = 0x06_B1D4;
    /// `jmp $518` and `jsr $5B6` + `jmp $518` (`$06A460` / `$06A468`).
    pub const FINISH: u32 = 0x06_A460;
    pub const FREE: u32 = 0x06_A468;
}

/// Setup helpers of the squad and its pairs/trios (called by the sprite
/// scripts). Original: `asm/enemies/squad/spawn_states_041fb4.s`.
pub mod squad {
    /// `+$0C`: shared state block of the squad; `+$80`: new state; `+$81`: the
    /// last one published; `+$85`: index of the member.
    pub const SHARED: u32 = 0x0C;
    pub const STATE: u32 = 0x80;
    pub const PUBLISHED: u32 = 0x81;
    pub const MEMBER: u32 = 0x85;
    /// The member's slots in the shared block start at `+$80`.
    pub const SHARED_SLOTS: u16 = 0x80;
    pub const DISTANCE: u32 = 0x76;
    pub const FLAG_7F: u32 = 0x7F;
    pub const FLAG_88: u32 = 0x88;
    pub const PATTERN: u32 = 0x9A;
    pub const ANGLE: u32 = 0x34;
    pub const VEL_X: u32 = 0x28;
    pub const ACC_Y: u32 = 0x2E;
    pub const ATTR: u32 = 0x38;

    /// Escorted pair: sound, offsets (6 × (x, y) by distance) and both tasks;
    /// state published by the core.
    pub const PAIR_SOUND: u16 = 0x1064;
    pub const PAIR_OFFSETS: u32 = 0x28_61D4;
    pub const PAIR_DISTANCE_MAX: u16 = 5;
    pub const PAIR_A: u32 = 0x04_15C6;
    pub const PAIR_B: u32 = 0x04_1626;
    pub const PAIR_STATE: u8 = 0x87;
    /// Trio with a pattern: sound, cyclic pattern (16 B) and 4 offsets.
    pub const TRIO_SOUND: u16 = 0x10A3;
    pub const TRIO_PATTERN: u32 = 0x28_631C;
    pub const TRIO_OFFSETS: u32 = 0x28_6310;
    pub const TRIO_A: u32 = 0x04_19CC;
    pub const TRIO_B: u32 = 0x04_19FC;
    /// Falling pair: separation by distance and both tasks.
    pub const DROP_A: u32 = 0x04_17AC;
    pub const DROP_B: u32 = 0x04_1850;
    pub const DROP_STEP_SHIFT: u32 = 5;
    pub const DROP_BIAS: u16 = 0x40;
    pub const DROP_B_DX: u16 = 8;
    /// Smoke (explosion) with a fixed attribute.
    pub const FX: u32 = 0x07_8042;

    /// Children of the squad (`children_handlers_041408.s`): loops, common end
    /// (kills the children and ends) and their attributes and scripts.
    pub const PAIR_A_LOOP: u32 = 0x04_15F8;
    pub const PAIR_B_LOOP: u32 = 0x04_16DE;
    pub const DEATH_CRY: u32 = 0x04_1762;
    pub const DEATH_PLAIN: u32 = 0x04_1788;
    pub const DESPAWN: u32 = 0x04_15A2;
    pub const FINAL_LOOP: u32 = 0x04_1BE2;
    pub const KILL_AND_FINISH: u32 = 0x04_0EF2;
    pub const CHILD_ATTR: u16 = 0xD000;
    pub const CHILD_LAYER: u16 = 0x14;
    pub const GONE_ATTR: u16 = 0x4000;
    pub const LAYER_KEEP: u16 = 0xFFE3;
    pub const PAIR_A_GFX: u16 = 0xB3;
    pub const PAIR_A_SCRIPT: u32 = 0x28_8200;
    /// Pair B: speed by difficulty (without `+$88`: two tables by the parent's
    /// `+$7C`), angle and script by distance, hitbox, attack box and health.
    pub const PAIR_B_SPEED: [u32; 2] = [0x2B_BBC6, 0x2B_BC48];
    pub const PAIR_B_SPEED_88: u32 = 0x2B_A052;
    pub const PARENT_7C: u32 = 0x7C;
    pub const PAIR_B_ANGLES: u32 = 0x28_61EC;
    pub const PAIR_B_SCRIPTS: u32 = 0x28_61BC;
    pub const PAIR_B_ATTACK: u32 = 0x28_5FB6;
    pub const PAIR_B_BOX: u32 = 0x28_5E12;
    pub const PAIR_B_HP: u16 = 0x32;
    pub const PAIR_B_GFX: u16 = 0xB4;
    pub const DEATH_SOUND: u16 = 0x1022;
    pub const DEATH_ATTACK: u32 = 0x28_605E;
    pub const FINAL_GFX: u16 = 0x98;
    pub const FINAL_SCRIPT: u32 = 0x28_8320;
    /// Fields: speed (`+$36`), attack box (`+$4C`), box (`+$48`), health
    /// (`+$66`), flags `+$13` and `+$6B`.
    pub const SPEED: u32 = 0x36;
    pub const ATTACK: u32 = 0x4C;
    pub const BOX: u32 = 0x48;
    pub const HP: u32 = 0x66;
    pub const FLAGS_13: u32 = 0x13;
    pub const FLAGS_6B: u32 = 0x6B;
    /// `Squad_SinCosVelocity_0420A4`: sine and cosine tables and minimum speed
    /// ($100 = 1.0).
    pub const SIN: u32 = 0x2C_072C;
    pub const COS: u32 = 0x2C_07AC;
    pub const MIN_SPEED: u16 = 0x100;
    pub const FX_ATTR: u16 = 0xE000;
    /// Gliding attacker.
    pub const GLIDE_SOUND: u16 = 0x109B;
    pub const GLIDE: u32 = 0x04_191A;
    pub const GLIDE_DX: u16 = 0x000A;
    pub const GLIDE_DY: u16 = 0xFFD8;
    /// Child of the final pose.
    pub const FINAL: u32 = 0x04_1BC6;
    pub const FINAL_DX: u16 = 0xFFC8;
    pub const FINAL_DY: u16 = 0x0014;
}

/// Allen O'Neil (boss; does not appear in mission 1): setups of shots and
/// flashes. Original: `asm/enemies/bosses/allen_oneil_04fa58.s`.
pub mod allen {
    /// The bullets and grenades hang from the mission task.
    pub const MISSION_TASK: u32 = 0x10_0800;
    pub const TARGET: u32 = 0x72;
    pub const FACING: u32 = 0x3A;
    pub const ANGLE: u32 = 0x34;
    pub const MUZZLE_A: u32 = 0x05_100E;
    pub const MUZZLE_B: u32 = 0x05_101E;
    pub const BULLET: u32 = 0x05_1530;
    pub const BULLET_SOUND: u16 = 0x10F4;
    /// Straight and diagonal bullet: (dx facing right, right angle, left angle,
    /// dy).
    pub const LEVEL: (u16, u16, u16, u16) = (0x38, 0x00, 0x80, 0x18);
    pub const DIAG: (u16, u16, u16, u16) = (0x28, 0x20, 0x60, 0x40);
    pub const GRENADE: u32 = 0x05_12B4;
    pub const GRENADE_DY: u16 = 0x10;
    /// Scatter of the grenade's aim: `(rng & $1F) - $10`.
    pub const GRENADE_SPREAD: u16 = 0x1F;
    pub const GRENADE_SPREAD_BIAS: u16 = 0x10;

    // --- fields of Allen's entity
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const TIMER: u32 = 0x30;
    pub const ATTR: u32 = 0x38;
    pub const SPRITE_ENTRY: u32 = 0x14;
    pub const FLAGS13: u32 = 0x13;
    pub const HITBOX: u32 = 0x48;
    pub const ATTACKS: u32 = 0x4C;
    /// Invulnerability / blink (frames).
    pub const GUARD: u32 = 0x45;
    pub const BLINK: u32 = 0x59;
    pub const HP: u32 = 0x66;
    pub const STATE_6B: u32 = 0x6B;
    /// In the air (`$FF`) / falling off screen without looking at the map.
    pub const AIRBORNE: u32 = 0x70;
    pub const FREE_FALL: u32 = 0x71;
    /// Section of the health bar (0..4).
    pub const BAR_STEP: u32 = 0x76;
    /// `$FF` if the target is behind (or there is none).
    pub const BEHIND: u32 = 0x77;
    /// Direction of travel (`$FF` = moves back).
    pub const RETREAT: u32 = 0x78;
    /// `$FF` if the target is in the sight box.
    pub const SEES: u32 = 0x79;
    pub const RETREATS: u32 = 0x7A;
    pub const FIRE_COOLDOWN: u32 = 0x7B;
    /// Touch sensors (written by the sensor tasks).
    pub const TOUCH: [u32; 4] = [0x7C, 0x7D, 0x7E, 0x7F];
    pub const BAR_NEXT: u32 = 0x80;
    pub const BAR_STEP_HP: u32 = 0x82;
    pub const HP_PREV: u32 = 0x84;
    pub const TAUNT_WAIT: u32 = 0x86;
    pub const BLOOD_WAIT: u32 = 0x87;
    pub const PARENT: u32 = 0x0C;
    pub const SENSOR_FIELD: u32 = 0x5C;

    // --- datos
    pub const VISION_BOX: u32 = 0x05_03EA;
    pub const MARGINS: u32 = 0x05_0726;
    pub const HP_TABLE: u32 = 0x29_6E7A;
    pub const BAR_FIX: u32 = 0x29_6E72;
    pub const BAR_GFX: u16 = 0x18E;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const COOLDOWN_TABLE: u32 = 0x29_6EFC;
    pub const TAUNT_VOICES: u32 = 0x05_09D6;
    pub const DEATH_SOUND: u16 = 0x1140;
    pub const KNIFE_ATTACKS: u32 = 0x29_6DCA;
    pub const IDLE_HITBOX: u32 = 0x29_63C4;
    /// Sprite scripts.
    pub const S_WALK: u32 = 0x29_6894;
    pub const S_WALK_BACK: u32 = 0x29_6908;
    pub const S_TURN: u32 = 0x29_6954;
    pub const S_JUMP: u32 = 0x29_69BC;
    pub const S_LAND: u32 = 0x29_6A04;
    pub const S_DEATH: u32 = 0x29_6A4C;
    pub const S_DEATH_AIR: u32 = 0x29_6ABC;
    pub const S_DEATH_LAND: u32 = 0x29_6ADC;
    pub const S_STAGGER: u32 = 0x29_6B24;
    pub const S_TAUNT: u32 = 0x29_6B76;
    pub const S_IDLE: u32 = 0x29_6BD8;
    pub const S_KNIFE: u32 = 0x29_6C82;
    pub const S_MG_HIGH: u32 = 0x29_658A;
    pub const S_MG_LEVEL: u32 = 0x29_668C;
    pub const S_MUZZLE: [u32; 2] = [0x29_663A, 0x29_6784];
    pub const MUZZLE_GFX: u16 = 0x18F;
    /// Sensors: (box, Allen's field they write).
    pub const SENSORS: [(u32, u16); 4] = [
        (0x29_643A, 0x7E), (0x29_648E, 0x7F), (0x29_64E2, 0x7C), (0x29_6536, 0x7D),
    ];
    /// Order in which `Allen_Init` creates the sensors.
    pub const SENSOR_SPAWN: [u32; 4] = [0x05_0FA6, 0x05_0FBA, 0x05_0F7E, 0x05_0F92];

    // --- manejadores
    pub const H_SPAWN: u32 = 0x05_0976;
    pub const H_SPAWN_RUN: u32 = 0x05_09A8;
    pub const H_INTRO: u32 = 0x05_09DE;
    pub const H_INTRO_RUN: u32 = 0x05_09FA;
    pub const H_MAIN: u32 = 0x05_0A2A;
    pub const H_MAIN_RUN: u32 = 0x05_0A76;
    pub const H_TURN: u32 = 0x05_0B22;
    pub const H_TURN_RUN: u32 = 0x05_0B3C;
    pub const H_RETREAT: u32 = 0x05_0B5E;
    pub const H_TAUNT: u32 = 0x05_0B6A;
    pub const H_TAUNT_RUN: u32 = 0x05_0BA6;
    pub const H_MG_HIGH: u32 = 0x05_0BC2;
    pub const H_MG_LEVEL: u32 = 0x05_0BD2;
    pub const H_MG_RUN: u32 = 0x05_0BEC;
    pub const H_IDLE: u32 = 0x05_0C18;
    pub const H_IDLE_RUN: u32 = 0x05_0C2E;
    pub const H_LAND: u32 = 0x05_0C4E;
    pub const H_LAND_RUN: u32 = 0x05_0C6C;
    pub const H_JUMP_DECIDE: u32 = 0x05_0C88;
    pub const H_JUMP_TOWARD: u32 = 0x05_0D1A;
    pub const H_AIRBORNE: u32 = 0x05_0D90;
    pub const H_JUMP_HIGH: u32 = 0x05_0DBE;
    pub const H_KNIFE: u32 = 0x05_0DFC;
    pub const H_KNIFE_RUN: u32 = 0x05_0E18;
    pub const H_DEATH: u32 = 0x05_0E40;
    pub const H_DEATH_FALL: u32 = 0x05_0E84;
    pub const H_DEATH_AIR: u32 = 0x05_0ED4;
    pub const H_DEATH_LAND: u32 = 0x05_0EF6;
    pub const H_STAGGER_RUN: u32 = 0x05_0F26;
    pub const H_FADE: u32 = 0x05_0F56;
    pub const H_FADE_RUN: u32 = 0x05_0F62;
    pub const H_SENSOR_RUN: u32 = 0x05_0FD0;
    pub const H_MUZZLE_RUN: u32 = 0x05_103A;

    // --- saltos: velocidades
    /// Jump on the spot (without a visible target): (vy, ay, vx).
    pub const HOP: (u16, u16, u16) = (0x886, 0xFEDD, 0x444);
    pub const FALL_ACC: u16 = 0xFFC0;
    pub const HIGH_JUMP: (u16, u16) = (0x922, 0xFD64);
    pub const DEATH_JUMP: (u16, u16) = (0x400, 0xFF00);
    /// Screen height thresholds.
    pub const LOW_SCREEN_Y: i16 = 0x8F;
    pub const FLOOR_SCREEN_Y: i16 = 0xEF;
    pub const MID_SCREEN_Y: i16 = 0xBF;

    // --- grenade (a task of its own)
    pub const G_SPEED: u32 = 0x29_6F7E;
    pub const G_ATTR: u16 = 0xD000;
    pub const G_GFX: [u16; 3] = [0x15D, 0x164, 0x165];
    pub const G_SCRIPT: u32 = 0x05_1208;
    pub const G_ATTACKS: u32 = 0x05_1070;
    pub const G_FRAME_OFFSETS: u32 = 0x05_1068;
    pub const FRAME_COUNTER: u32 = 0x10_6F28;
    pub const G_MARGINS: u32 = 0x05_5CC8;
    pub const H_G_RUN: u32 = 0x05_1324;
    pub const H_G_EXPLODE: u32 = 0x05_1392;
    pub const H_G_HIT: u32 = 0x05_13B6;
    pub const H_G_SPENT: u32 = 0x05_13DA;
    pub const H_G_TICK: u32 = 0x05_1452;
    pub const H_G_GONE: u32 = 0x05_147E;
    /// Explosions: (attribute, bits of `ATTR`, sound).
    pub const G_BLASTS: [(u16, u16, u16); 3] = [
        (0x2000, 0x10, 0x1027), (0x8000, 0x04, 0x1027), (0x8000, 0x10, 0xFFFF),
    ];
    pub const G_ATTR_MASK: u16 = 0xFFE3;
    pub const G_BLAST_GFX: u16 = 0x1E0;
    pub const G_BLAST_SCRIPT: u32 = 0x29_E76C;
    pub const G_BLAST_ATTACKS: u32 = 0x05_1114;

    // --- bullet (a task of its own)
    pub const B_SCRIPT: u32 = 0x29_67D6;
    pub const B_SPEED: u32 = 0x29_7000;
    pub const B_ATTACKS: u32 = 0x05_148C;
    pub const H_B_RUN: u32 = 0x05_157A;
}

/// Results screen of the mission (rescued prisoners): one column per player
/// that counts the rescued ones, the list of names, the prize that falls for
/// each, the bonus and the final sign. Original:
/// `asm/pow/results_squadleader_03daa8.s`.
pub mod results {
    /// Players in the game (1 = playing) and rescued ones of each.
    pub const PLAYER_ON: [u32; 2] = [0x10_FDB6, 0x10_FDB7];
    pub const RESCUED: [u32; 2] = [0x10_6F4C, 0x10_6F4E];
    pub const STAGE: u32 = 0x10_6ECF;
    pub const STAGE_MASK: u8 = 7;
    /// Alternative mode of the BIOS (different list and signs).
    pub const ALT_MODE: u32 = 0x10_FD83;
    pub const SCENE_BUSY: u32 = 0x10_6ED2;
    /// Waits before starting and before the sign, by mission.
    pub const START_DELAYS: u32 = 0x28_293A;
    pub const END_DELAYS: u32 = 0x28_294A;
    /// Held buttons of each player (`PAD_INGAME` + 2); bit `SKIP_BIT` (button
    /// B) speeds up the screen.
    pub const PADS: [u32; 2] = [0x10_E214, 0x10_E21A];
    pub const SKIP_BIT: u8 = 1 << 5;
    /// Totals of rescued ones of the whole game (byte, saturates).
    pub const TOTALS: [u32; 2] = [0x10_E3BC, 0x10_E3BD];

    // Main task.
    pub const TIMER: u32 = 0x70;
    pub const COLUMNS: [u32; 2] = [0x80, 0x84];
    pub const COUNTING: u32 = 0x88;
    pub const ACTIVE: u32 = 0x89;
    pub const SKIP: u32 = 0x8A;
    /// Who rescued more (word): 0 = P1, 1 = P2, 2 = tie.
    pub const WINNER: u32 = 0x8C;
    pub const TIE: u16 = 2;
    pub const BONUS_LEFT: u32 = 0x8E;
    pub const DONE: u32 = 0x90;
    /// Initial fade (colour, frames) and wait; final fade.
    pub const FADE_IN: (u16, u16, u16) = (0x18, 0x18, 0x18);
    pub const FADE_IN_FRAMES: u16 = 5;
    pub const FADE_IN_WAIT: u16 = 0xF;
    pub const FADE_OUT_FRAMES: u16 = 3;
    pub const FADE_OUT_WAIT: u16 = 0xA;
    pub const MUSIC: u8 = 0x60;
    /// Title: five 2×2 blocks (position, character) with palette `TITLE_PAL`,
    /// or the large text of the alternative mode.
    pub const TITLE: [(u16, u16); 5] = [(0x71E6, 0xD22), (0x7226, 0xD24), (0x7266, 0xDE6), (0x72A6, 0xDE8), (0x72E6, 0xDEA)];
    pub const TITLE_PAL: u16 = 0x9000;
    pub const TITLE_ALT_AT: u16 = 0x7146;
    pub const TITLE_ALT: u32 = 0x28_2A68;
    pub const TITLE_ALT_PAL: u8 = 3;
    /// Final clearing of the fix layer.
    pub const CLEAR_AT: u16 = 0x7046;
    pub const CLEAR_CH: u16 = 0x2320;
    pub const CLEAR_COLS: u16 = 0x24;
    pub const CLEAR_ROWS: u16 = 0x16;
    pub const BANNER: u32 = 0x07_A9F0;

    // Column of a player (`OFFSET` = offset on the fix layer).
    pub const REFRESH: u32 = 0x20;
    pub const COUNT: u32 = 0x5C;
    pub const PLAYER_68: u32 = 0x68;
    pub const PLAYER: u32 = 0x6E;
    pub const OFFSET: u32 = 0x72;
    pub const TOTAL: u32 = 0x74;
    pub const SIDE: u32 = 0x76;
    pub const COLUMN_GFX: u16 = 0x182;
    pub const COLUMN_X: [u16; 2] = [0x30, 0xB8];
    pub const COLUMN_Y: u16 = 0x190;
    pub const Z: u32 = 0x26;
    pub const COLUMN_OFFSET: [u16; 2] = [0, 0x220];
    pub const LABEL_AT: [u16; 2] = [0x7149, 0x7369];
    pub const LABEL: [u32; 2] = [0x28_2A3E, 0x28_2A42];
    pub const COLUMN_ATTR: u16 = 0xE000;
    pub const COLUMN_SCRIPT: u32 = 0x28_2966;
    pub const BIG_PAL: u16 = 4;
    /// Positions (+ `OFFSET`) of the digits and texts of the column.
    pub const COUNT_AT: u16 = 0x714C;
    pub const BONUS_TEXT_AT: u16 = 0x71CD;
    pub const BONUS_TEXT: u32 = 0x28_2A96;
    pub const BONUS_TEXT_ATTR: u16 = 0x2300;
    pub const BONUS_AT: u16 = 0x71CF;
    pub const LEFT_AT: u16 = 0x714F;
    pub const BONUS_COUNT_AT: u16 = 0x710F;
    pub const MEDAL_AT: [u16; 2] = [0x718F, 0x71CF];
    pub const MEDAL: u16 = 0x4B60;
    pub const TICK: u16 = 0x10D8;
    pub const BONUS_POINTS: u32 = 0x1000;
    pub const SLUG_POINTS: u32 = 0x1_0000;
    /// With at least `MANY` rescued sign A appears.
    pub const MANY: u16 = 0xA;
    pub const BANNER_A: u32 = 0x03_EA2E;
    pub const BANNER_B: u32 = 0x03_EB84;
    pub const BANNER_C: u32 = 0x03_EC18;

    // List of names (child of the column).
    pub const ROSTER: u32 = 0x03_E514;
    pub const ROSTER_ENTRIES: u32 = 0x70;
    pub const ROSTER_LENS: u32 = 0x90;
    pub const ROSTER_STYLES: u32 = 0x98;
    pub const ROSTER_ROWS: u16 = 7;
    pub const ROSTER_LAST: u16 = 6;
    pub const ROSTER_FULL: u32 = 0x5E;
    pub const ROSTER_AT: [u16; 2] = [0x7094, 0x72B4];
    pub const ROSTER_COLS: u16 = 0xF;
    pub const ROSTER_FIRST_ROW: u16 = 0x7094;
    pub const STYLE_COUNT: u16 = 0x40;
    /// Normal mode: random indices, lengths and names by length (pointer, how
    /// many); alternative mode, the same with other tables.
    pub const NAMES: (u16, u32, u32, u16) = (0x3B2, 0x28_2DE0, 0x28_31B2, 1);
    pub const NAMES_ALT: (u16, u32, u32, u16) = (0x14C, 0x28_2C3C, 0x28_2D88, 2);
    pub const NAME_INDENT: u32 = 0x28_2A9C;
    pub const NAME_CH: u16 = 0x2300;
    pub const NAME_CH_HIGH: u16 = 0x2A00;
    pub const NAME_HIGH: u8 = 0x80;
    pub const RANK_TILES: u32 = 0x28_2BBC;
    pub const RANK_COLS: u16 = 4;
    pub const RANK_ALT: u32 = 0x28_2ABC;
    pub const RANK_ALT_LEN: u32 = 4;

    // Prize that falls for each rescued one.
    pub const PRIZE: u32 = 0x03_E91C;
    pub const PRIZE_GFX: u16 = 0xA2;
    pub const PRIZE_ATTR: u16 = 0xFFFF;
    pub const PRIZE_FLAG: u8 = 1 << 6;
    pub const PRIZE_SCRIPT: u32 = 0x28_295A;
    pub const PRIZE_Y: u16 = 0x11C;
    pub const PRIZE_X: [u32; 2] = [0x28_29FE, 0x28_2A1E];
    pub const PRIZE_TARGET_X: [u16; 2] = [0x60, 0xE8];
    pub const PRIZE_SLOTS: u16 = 0xE;
    pub const PRIZE_DY: u16 = 0x7D;
    pub const PRIZE_SPEED: i16 = 0x1000;
    pub const ANGLE: u32 = 0x34;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const PRIZE_FLOOR: i16 = 0x198;
    pub const PRIZE_SOUND: u16 = 0x10D6;

    // Final signs: blink `BLINKS` times every `BLINK_FRAMES`.
    pub const BLINKS: u32 = 0x30;
    pub const BLINK_COUNT: u16 = 6;
    pub const BLINK_FRAMES: u16 = 8;
    pub const PHASE: u32 = 0x5C;
    pub const BANNER_AT: u16 = 0x70D1;
    pub const BANNER_C_AT: u16 = 0x70F1;
    pub const BANNER_A_TEXT: [u32; 2] = [0x28_2A4C, 0x28_2A54];
    pub const BANNER_B_TEXT: [u32; 2] = [0x28_2A7C, 0x28_2A88];
    pub const BANNER_C_TEXT: [u32; 2] = [0x28_2A5C, 0x28_2A62];
    pub const BANNER_A_SOUND: u16 = 0x1083;
    pub const BANNER_A_POINTS: u32 = 0x10_0000;
    pub const BANNER_A_MEDAL_AT: u16 = 0x70CF;
    pub const BANNER_A_MEDAL2_AT: u16 = 0x710F;

    /// Frame of the column: (position + `OFFSET`, character, columns, rows).
    pub const FRAME: [(u16, u16, u16, u16); 11] = [
        (0x7068, 0x23BA, 1, 1), (0x7088, 0x23BF, 0xF, 1), (0x7268, 0x23BB, 1, 1),
        (0x7093, 0x23CC, 1, 1), (0x70B3, 0x23CD, 0xD, 1), (0x7253, 0x23CE, 1, 1),
        (0x707B, 0x23BC, 1, 1), (0x709B, 0x23CB, 0xF, 1), (0x727B, 0x23BD, 1, 1),
        (0x7069, 0x23BE, 1, 0x12), (0x7269, 0x23CA, 1, 0x12),
    ];

    // Manejadores.
    pub const ENTRY_WAIT: u32 = 0x03_DC16;
    pub const FADE_IN_TASK: u32 = 0x03_DC2C;
    pub const FADE_IN_LOOP: u32 = 0x03_DC5E;
    pub const SETUP: u32 = 0x03_DC74;
    pub const WAIT_DONE: u32 = 0x03_DEA8;
    pub const FADE_OUT: u32 = 0x03_DEBE;
    pub const TEARDOWN: u32 = 0x03_DEE2;
    pub const TO_BANNER: u32 = 0x03_DF32;
    pub const IDLE: u32 = 0x03_DF54;
    pub const COLUMN: [u32; 2] = [0x03_DF56, 0x03_DFDC];
    pub const COL_SCORE: u32 = 0x03_E084;
    pub const COL_COUNT: u32 = 0x03_E0D0;
    pub const COL_WAIT_OTHER: u32 = 0x03_E17E;
    pub const COL_BONUS: u32 = 0x03_E1A0;
    pub const COL_TOTAL: u32 = 0x03_E208;
    pub const COL_PAUSE: u32 = 0x03_E2B4;
    pub const COL_PAUSE_LOOP: u32 = 0x03_E2C0;
    pub const COL_WAIT_ALL: u32 = 0x03_E2DC;
    pub const COL_WINNER: u32 = 0x03_E2FE;
    pub const COL_WINNER_LOOP: u32 = 0x03_E3E2;
    pub const COL_BANNER: u32 = 0x03_E40A;
    pub const COL_FINISH: u32 = 0x03_E4E6;
    pub const COL_IDLE: u32 = 0x03_E50C;
    pub const FRAME_TASK: u32 = 0x03_ECAC;
    pub const ROSTER_LOOP: u32 = 0x03_E552;
    pub const PRIZE_LOOP: u32 = 0x03_E9BC;
    pub const PRIZE_LAND: u32 = 0x03_E9FA;
    pub const BANNER_A_LOOP: u32 = 0x03_EA46;
    pub const BANNER_A_FINAL: u32 = 0x03_EAA2;
    pub const BANNER_A_IDLE: u32 = 0x03_EB82;
    pub const BANNER_B_LOOP: u32 = 0x03_EB9C;
    pub const BANNER_B_FINAL: u32 = 0x03_EBF8;
    pub const BANNER_B_IDLE: u32 = 0x03_EC16;
    pub const BANNER_C_LOOP: u32 = 0x03_EC30;
    pub const BANNER_C_FINAL: u32 = 0x03_EC8C;
    pub const BANNER_C_IDLE: u32 = 0x03_ECAA;

    /// Large 2×2 digits: character of each digit (word table).
    pub const DIGITS: u32 = 0x28_DEE0;
    pub const DIGIT_STEP: u16 = 0x40;
    pub const MAX_NUMBER: u16 = 99;

    /// Slug mark over the column of whoever keeps it.
    pub const SLUG_RIDER: u32 = 0x85;
    pub const SLUG_HEALTH: u32 = 0x98;
    pub const SLUG_HEALTH_NONE: u32 = 0xFFFF_FFFF;
    pub const SLUG_HEALTH_FULL: u32 = 0x1_0000;
    pub const MARKER: u32 = 0x28_DD3C;
    pub const MARKER_LOOP: u32 = 0x28_DD7E;
    pub const MARKER_X: [u16; 2] = [0x30, 0xB8];
    pub const MARKER_Y: u16 = 0x174;
    pub const MARKER_GFX: u16 = 3;
    pub const MARKER_SHRINK: [u32; 2] = [0x32, 0x33];
    pub const MARKER_SHRINK_V: u8 = 0x7F;
    pub const MARKER_ATTR: u16 = 0xE000;
    pub const MARKER_ATTR_MASK: u16 = 0xFFE3;
    pub const MARKER_ATTR_BITS: u16 = 0x10;
    pub const MARKER_SCRIPT: u32 = 0x28_DC6E;
    pub const MARKER_FRAME: u32 = 0x3B;
    pub const MARKER_LAST: u8 = 0x3C;
}

/// Troop transport of mission 4 (templates 129–131): hull with three pieces
/// that break by levels, hatch, cabin that is thrown off, cannons, soldiers who
/// come out of the hatch, riders and the cabin gunner. See `system::carrier`.
pub mod carrier {
    // --- Fields common to the tasks ---
    pub const FLAGS: u32 = 0x12;
    pub const FLAGS_SOLID: u8 = 1 << 1;
    pub const FLAGS2: u32 = 0x13;
    pub const HIT: u8 = 1 << 3;
    pub const INVULNERABLE: u8 = 1 << 0;
    pub const STATE: u32 = 0x20;
    pub const PHASE: u32 = 0x21;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const HITBOX: u32 = 0x48;
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    pub const SPR_X: u32 = 0x54;
    pub const SPR_Y: u32 = 0x56;
    pub const TIMER_C: u32 = 0x59;
    pub const SCRIPT_VAR: u32 = 0x5C;
    pub const CONTACT_BOX: u32 = 0x60;
    pub const HP: u32 = 0x66;
    /// Values of `STATE`/`PHASE` checked by the children.
    pub const DEAD: u8 = 0xFF;
    pub const STATE_WRECKED: u8 = 3;
    pub const STATE_EJECTED: u8 = 4;
    pub const STATE_GONE: u8 = 5;

    // --- Transport (the main task) ---
    pub const VARIANT: u32 = 0x82;
    /// Period and counter of the cannons (the AI changes the period).
    pub const PERIOD: u32 = 0x70;
    pub const CANNON_TIMER: u32 = 0x72;
    /// Phase and offset of the vertical wobble.
    pub const BOB_PHASE: u32 = 0x74;
    pub const BOB_OFFSET: u32 = 0x76;
    /// Hits it stands once wrecked; then, position of the cabin (written by the
    /// cabin).
    pub const HITS_LEFT: u32 = 0x7A;
    pub const COCKPIT_X: u32 = 0x78;
    pub const COCKPIT_Y: u32 = 0x7A;
    /// Where it is moving (0 still, 1 left, 2 right): the picture of the hatch.
    pub const DRIFT: u32 = 0x7C;
    pub const ZERO_LONG: u32 = 0x7E;
    pub const HP_SAVE: u32 = 0x80;
    pub const NO_HP_SAVE: u16 = 0xFFFF;
    pub const EDGE_RIGHT: u32 = 0x98;
    pub const EDGE_LEFT: u32 = 0x99;
    pub const DROP_KIND: u32 = 0x9A;
    pub const DROP_FIELD: u16 = 0x9B;
    pub const FROM_LEFT: u32 = 0x9D;
    pub const ATTR_INIT: u16 = 0x5000;
    pub const HP_TABLE: u32 = 0x2B_CB42;
    pub const HP_TABLE_B: u32 = 0x2B_CC46;
    pub const PERIOD_INIT: u16 = 0x24;
    pub const HITS_INIT: u16 = 0x3C;
    pub const HITBOX_INIT: u32 = 0x2E_26B0;
    pub const HITBOX_ARRIVED: u32 = 0x2E_251C;
    /// Platforms of the hull: (dx, dy, width).
    pub const PLATFORMS: [(u16, u16, u16); 3] = [(0xFFA8, 0x20, 0x30), (0x38, 0x20, 0x30), (0xFFD0, 8, 0x70)];
    pub const CANNON_PERIODS: u32 = 0x2E_1D4A;
    pub const CANNON_DX: u16 = 0x38;
    pub const CANNON_DY: u16 = 0x48;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const BOB_TABLE: u32 = 0x2C_072C;
    pub const BOB_MASK: u16 = 0x7F;
    /// Limits of the AI (in pixels and speeds).
    pub const ARRIVE_LEFT: i16 = 0x50;
    pub const ARRIVE_RIGHT: i16 = 0xF0;
    pub const NEAR: i16 = 0x60;
    pub const FAR: i16 = 0x90;
    pub const ACCEL: u16 = 2;
    pub const MAX_LEFT: i16 = -0x120;
    pub const MAX_RIGHT: i16 = 0x120;
    pub const BRAKE: u16 = 6;
    pub const PERIOD_LEFT: u16 = 0x18;
    pub const PERIOD_RIGHT: u16 = 0x30;
    pub const PERIOD_IDLE: u16 = 0x24;
    pub const VIEW_MARGINS: u32 = 0x2E_2AD8;

    // --- Pieces of the hull ---
    pub const HULL_GFX: u16 = 0x24;
    pub const HULL_LEVEL: u32 = 0x70;
    pub const HULL_MAX: u32 = 0x72;
    pub const NO_LEVEL: u16 = 0xFFFF;
    pub const HULL_SMOKE: u32 = 0x2E_2B0C;
    pub const HULL_SMOKE_ATTR: u16 = 0x28;
    /// Debris of the hull: offset of its explosion and of its fall.
    pub const WRECK_DX: u32 = 0x70;
    pub const WRECK_SMOKE: [u32; 2] = [0x2E_2AE8, 0x2E_2AFA];
    pub const RIDER_ATTR: u16 = 0xC000;

    // --- Cabina ---
    pub const COCKPIT_HP: [u32; 2] = [0x2B_CBC4, 0x2B_CCC8];
    pub const COCKPIT_SCRIPT: u32 = 0x2E_1F08;
    pub const COCKPIT_EJECT_SCRIPT: u32 = 0x2E_1F1E;
    pub const COCKPIT_PLATFORMS: [(u16, u16, u16); 3] = [(0xFFD8, 0x30, 0x28), (0xFFC8, 0, 0x58), (0x10, 0x10, 0x20)];
    pub const COCKPIT_EJECT_VY: u16 = 0xFF40;
    pub const COCKPIT_GONE_VY: u16 = 0xFBC0;
    pub const COCKPIT_GONE_Y: i16 = 0xD0;
    pub const COCKPIT_BOXES: [u32; 3] = [0x2E_23CA, 0x2E_2416, 0x2E_2462];
    pub const COCKPIT_DY: u16 = 4;

    // --- Contact marks ---
    pub const MARK_DX: u32 = 0x70;
    pub const MARK_LEFT: (u32, u16) = (0x2E_2332, 0xFFC8);
    pub const MARK_RIGHT: (u32, u16) = (0x2E_237E, 0x48);
    pub const MARK_COCKPIT_BOX: u32 = 0x2E_24AE;
    pub const MARK_COCKPIT_DX: u16 = 0x20;

    // --- Hatch ---
    pub const HATCH_GFX: u16 = 0x25;
    pub const HATCH_FALL_GFX: u16 = 0xC;
    pub const HATCH_ATTR: u16 = 0x18;
    pub const HATCH_FRAME: u32 = 0x7C;
    pub const HATCH_DROP_DX: u32 = 0x78;
    pub const HATCH_FRAMES: u32 = 0x2E_1F7A;
    pub const HATCH_SCRIPTS: [u32; 4] = [0x2E_1F42, 0x2E_1F9C, 0x2E_1FF8, 0x2E_202C];
    pub const FALL_SCRIPT: u32 = 0x2D_E6E0;

    // --- Cannon ---
    pub const CANNON_GFX: u16 = 4;
    pub const CANNON_ATTR: u16 = 0x30;
    pub const CANNON_SCRIPT: u32 = 0x2E_20AA;
    pub const CANNON_FALL_SCRIPT: u32 = 0x2E_20E4;
    pub const CANNON_FALL_VY: u16 = 0x100;

    // --- Soldier generator ---
    pub const SLOTS: u32 = 0x70;
    pub const SLOT_TIMERS: [u32; 3] = [0x72, 0x73, 0x74];
    pub const SLOT_DX: [u16; 3] = [0xFFB8, 0x28, 0x48];
    pub const KILLS: u32 = 0x76;
    pub const RATE: u32 = 0x92;
    pub const RATE_TABLES: [u32; 2] = [0x2B_CD4A, 0x2B_CDCC];
    pub const RATE_SCALE: u32 = 0x1E;
    pub const KILLS_HARD: i16 = 0xF;
    pub const CREW_ARC: [(u16, u16); 2] = [(0xB800, 0), (0x4800, 2)];

    // --- Soldier who comes out of the hatch ---
    pub const TARGET_DX: u32 = 0x70;
    pub const SLOT: u32 = 0x72;
    pub const ARC: u32 = 0x74;
    pub const WALK_LIMIT: u32 = 0x76;
    pub const WAIT: u32 = 0x90;
    pub const WAIT_TABLES: [u32; 2] = [0x2B_CE4E, 0x2B_CED0];
    pub const TROOPER_GFX: u16 = 0x1D;
    pub const RUN_GFX: u16 = 0xE;
    pub const WALK_VX: u16 = 0xFE00;
    pub const ARC_TABLE: u32 = 0x2E_22FA;
    pub const ARC_RESET: (u16, u16) = (0xB800, 0x4800);
    pub const ARC_SPAN: i16 = 0x90;
    pub const ARC_BIAS: u16 = 0x50;
    pub const NEAR_PLAYER: i16 = 0x30;
    pub const BOSS_LOW_HP: i16 = 0x1F4;
    pub const DEATH_ATTR: u16 = 0xC000;
    pub const DEATH_ATTR_MASK: u16 = 0xFFE3;
    pub const DEATH_ATTR_BITS: u16 = 0x10;
    pub const TROOPER_SCRIPTS: TrooperScripts = TrooperScripts {
        out: 0x2E_2286, jump: 0x2E_22E8, land: 0x29_BFB8, run: 0x29_B744,
        stand: 0x29_B7C8, idle: 0x29_B816, aim: 0x29_BF34, fire: 0x29_BA70,
    };
    pub struct TrooperScripts {
        pub out: u32, pub jump: u32, pub land: u32, pub run: u32,
        pub stand: u32, pub idle: u32, pub aim: u32, pub fire: u32,
    }

    // --- Riders (soldiers on the wreckage) ---
    pub const RIDER_BASE_Y: u32 = 0x70;
    pub const RIDER_KIND: u32 = 0x72;
    pub const RIDER_GFX: u16 = 0x28;
    pub const RIDER_DY: u16 = 0xC;
    pub const RIDER_LAND_DY: u16 = 0x10;
    pub const RIDER_RIDE_SCRIPT: u32 = 0x29_C77C;
    pub const RIDER_JUMP_SCRIPTS: [u32; 2] = [0x29_C7C0, 0x29_C858];
    pub const RIDER_LAND_SCRIPT: u32 = 0x2D_E7C2;
    pub const RIDER_FLEE_VX: u16 = 0xFFA0;
    pub const RIDER_DIVE_DY: u16 = 0x18;
    pub const RIDER_DIVE_ATTR: (u16, u16) = (0x8000, 0xC);
    pub const RIDER_DIVE_SCRIPTS: [u32; 3] = [0x29_C962, 0x29_C9C2, 0x29_C992];
    pub const RIDER_DIVE_MARGINS: u32 = 0x2E_2AE0;
    pub const RIDER_SWING: u32 = 0x70;
    pub const RIDER_SWING_MAX: i16 = 0x4000;
    pub const RIDER_SWING_VY: u16 = 0xFFA0;

    // --- Cabin gunner ---
    pub const GUNNER_BUSY: u32 = 0x21;
    pub const GUNNER_POSE: u32 = 0x70;
    pub const GUNNER_RELOAD_TIMER: u32 = 0x72;
    pub const GUNNER_JUMP_TIMER: u32 = 0x74;
    pub const GUNNER_FIRE_TIMER: u32 = 0x76;
    pub const GUNNER_HOLD: u32 = 0x78;
    pub const GUNNER_PERIODS: (u16, u16, u16) = (0x28, 0xF0, 0x3C);
    pub const GUNNER_JUMP_BASE: u16 = 0x258;
    pub const GUNNER_JUMP_SPREAD: (u16, u16) = (0x7F, 0x3F);
    pub const GUNNER_GFX: u16 = 0xE;
    pub const GUNNER_POSE_GFX: u16 = 0x26;
    pub const GUNNER_ATTRS: (u16, u16, u16, u16) = (0x18, 0x10, 0x1C, 0x20);
    pub const GUNNER_DX: u16 = 9;
    pub const GUNNER_TRACK_DX: u16 = 8;
    pub const GUNNER_KIND: u32 = 0x78;
    pub const GUNNER_STEP: u32 = 0x76;
    pub const GUNNER_HOP_TABLE: u32 = 0x2E_2320;
    pub const GUNNER_WALK_MAX: i16 = 0x2000;
    pub const GUNNER_HOLD_SCRIPT: u32 = 0x2E_2128;
    pub const GUNNER_POSE_SCRIPT: u32 = 0x2E_21AC;
    pub const GUNNER_POSES: u32 = 0x2E_2194;

    // --- Soldier leaning out of the hatch ---
    pub const CREW_GFX: u16 = 0x19;
    pub const CREW_DEATH_GFX: u16 = 0x1D5;
    pub const CREW_SCRIPTS: [(u32, u32); 2] = [(0x29_C0AE, 0x29_C1D4), (0x29_C244, 0x29_C28C)];
    pub const CREW_FADE: u8 = 0x28;
    pub const BLOOD: u32 = 0x10_FD8F;

    pub const CHILD_FLAG: u32 = 0x10_E39A;

    /// Routines (states) of each task.
    pub mod h {
        pub const MAIN_B: u32 = 0x07_E078;
        pub const MAIN: u32 = 0x07_E08C;
        pub const MAIN_LOOP: u32 = 0x07_E138;
        pub const EJECTED: u32 = 0x07_E264;
        pub const GONE: u32 = 0x07_E29A;
        pub const WAIT_CHILDREN: u32 = 0x07_E2D2;
        pub const WATCHER: u32 = 0x07_E2F2;
        pub const HULL: [u32; 3] = [0x07_E30E, 0x07_E40C, 0x07_E504];
        pub const HULL_RANK: [u32; 3] = [0x07_E33A, 0x07_E438, 0x07_E530];
        pub const HULL_LOOP: [u32; 3] = [0x07_E3B2, 0x07_E4AA, 0x07_E5A8];
        pub const HULL_SCRIPTS: [u32; 3] = [0x2E_1D52, 0x2E_1DE4, 0x2E_1E76];
        pub const HULL_BROKEN: [u32; 3] = [0x07_FC1A, 0x07_FC54, 0x07_FC88];
        pub const HULL_WRECKED: [u32; 3] = [0x07_FC38, 0x07_FC6C, 0x07_FCA6];
        pub const WRECK_SCRIPTS: [u32; 3] = [0x2E_1DCA, 0x2E_1E5C, 0x2E_1EEE];
        pub const WRECK_DX: [u16; 3] = [0xFFB8, 0, 0x40];
        pub const WRECK_LOOP: u32 = 0x07_FCBE;
        pub const WRECK_DOWN: u32 = 0x07_FD48;
        pub const COCKPIT: u32 = 0x07_E602;
        pub const COCKPIT_LOOP: u32 = 0x07_E674;
        pub const COCKPIT_EJECT: u32 = 0x07_E72E;
        pub const COCKPIT_EJECT_LOOP: u32 = 0x07_E796;
        pub const MARK_LEFT: u32 = 0x07_E854;
        pub const MARK_RIGHT: u32 = 0x07_E86A;
        pub const MARK_LOOP: u32 = 0x07_E880;
        pub const MARK_COCKPIT: u32 = 0x07_E8B4;
        pub const MARK_COCKPIT_LOOP: u32 = 0x07_E8C2;
        pub const HATCH: u32 = 0x07_E8F2;
        pub const HATCH_LOOP: u32 = 0x07_E92A;
        pub const HATCH_OPEN: u32 = 0x07_E986;
        pub const HATCH_OPEN_LOOP: u32 = 0x07_E998;
        pub const HATCH_OPEN2: u32 = 0x07_E9DA;
        pub const HATCH_OPEN2_LOOP: u32 = 0x07_E9EC;
        pub const HATCH_DROP: u32 = 0x07_EA2E;
        pub const HATCH_DROP_LOOP: u32 = 0x07_EA40;
        pub const HATCH_FALL: u32 = 0x07_EA80;
        pub const HATCH_FALL_LOOP: u32 = 0x07_EAAA;
        pub const CANNON: u32 = 0x07_EAC2;
        pub const CANNON_LOOP: u32 = 0x07_EAFC;
        pub const CANNON_FALL: u32 = 0x07_EB2A;
        pub const CANNON_FALL_LOOP: u32 = 0x07_EB48;
        pub const SPAWNER: u32 = 0x07_EB76;
        pub const SPAWNER_PAIR: u32 = 0x07_EB7E;
        pub const SPAWNER_LOOP: u32 = 0x07_EBE6;
        pub const SPAWNER_WAIT: u32 = 0x07_ECD0;
        pub const TROOPER: u32 = 0x07_ED7C;
        pub const TROOPER_LOOP: u32 = 0x07_EDC8;
        pub const TROOPER_JUMP: u32 = 0x07_EDF4;
        pub const TROOPER_JUMP_LOOP: u32 = 0x07_EE10;
        pub const TROOPER_LAND: u32 = 0x07_EE3C;
        pub const TROOPER_LAND_LOOP: u32 = 0x07_EE4E;
        pub const TROOPER_RUN: u32 = 0x07_EE7A;
        pub const TROOPER_JUMPED: u32 = 0x07_EE84;
        pub const TROOPER_RUN_LOOP: u32 = 0x07_EEC6;
        pub const TROOPER_STAND: u32 = 0x07_EF4A;
        pub const TROOPER_STAND_LOOP: u32 = 0x07_EF5C;
        pub const TROOPER_IDLE: u32 = 0x07_EF88;
        pub const TROOPER_IDLE_LOOP: u32 = 0x07_EF9A;
        pub const TROOPER_AIM: u32 = 0x07_F022;
        pub const TROOPER_AIM_LOOP: u32 = 0x07_F034;
        pub const TROOPER_TURN_WALK: u32 = 0x07_F060;
        pub const TROOPER_WALK: u32 = 0x07_F066;
        pub const TROOPER_WALK_LOOP: u32 = 0x07_F098;
        pub const TROOPER_STOP: u32 = 0x07_F0FC;
        pub const TROOPER_STOP_LOOP: u32 = 0x07_F10E;
        pub const TROOPER_TURN: u32 = 0x07_F148;
        pub const TROOPER_TURN_LOOP: u32 = 0x07_F15A;
        pub const TROOPER_FIRE: u32 = 0x07_F186;
        pub const TROOPER_FIRE_LOOP: u32 = 0x07_F1A6;
        pub const RIDER: u32 = 0x07_F22A;
        pub const RIDER_RIDE: u32 = 0x07_F282;
        pub const RIDER_RIDE_LOOP: u32 = 0x07_F29E;
        pub const RIDER_JUMP: u32 = 0x07_F2CA;
        pub const RIDER_JUMP_LOOP: u32 = 0x07_F324;
        pub const RIDER_JUMP_B: u32 = 0x07_F33E;
        pub const RIDER_JUMP_B_LOOP: u32 = 0x07_F392;
        pub const RIDER_FALL: u32 = 0x07_F3A8;
        pub const RIDER_LAND: u32 = 0x07_F3E8;
        pub const RIDER_LAND_LOOP: u32 = 0x07_F436;
        pub const RIDER_FLEE: u32 = 0x07_F464;
        pub const RIDER_FLEE_LOOP: u32 = 0x07_F498;
        pub const RIDER_DIVE: u32 = 0x07_F4C6;
        pub const RIDER_DIVE_LOOP: u32 = 0x07_F4FE;
        pub const RIDER_SWING: u32 = 0x07_F532;
        pub const RIDER_SWING_LOOP: u32 = 0x07_F54A;
        pub const RIDER_DIVE_LAND: u32 = 0x07_F5A4;
        pub const RIDER_DIVE_LAND_LOOP: u32 = 0x07_F5B6;
        pub const RIDER_FLEE_B: u32 = 0x07_F5EA;
        pub const RIDER_FLEE_B_LOOP: u32 = 0x07_F608;
        pub const GUNNER_MGR: u32 = 0x07_F674;
        pub const GUNNER_MGR_LOOP: u32 = 0x07_F6C0;
        pub const GUNNER_RELOAD: u32 = 0x07_F768;
        pub const GUNNER_RELOAD_LOOP: u32 = 0x07_F7B2;
        pub const GUNNER_HOLD: u32 = 0x07_F7F0;
        pub const GUNNER_HOLD_LOOP: u32 = 0x07_F80C;
        pub const GUNNER_POSE: u32 = 0x07_F84A;
        pub const GUNNER_POSE_LOOP: u32 = 0x07_F87C;
        pub const GUNNER_FIRE: u32 = 0x07_F8DC;
        pub const GUNNER_JUMP: u32 = 0x07_F902;
        pub const GUNNER_OUT_LOOP: u32 = 0x07_F93A;
        pub const GUNNER_LAND: u32 = 0x07_F988;
        pub const GUNNER_LAND_LOOP: u32 = 0x07_F9A8;
        pub const GUNNER_STAND: u32 = 0x07_F9D0;
        pub const GUNNER_STAND_LOOP: u32 = 0x07_F9F8;
        pub const GUNNER_WALK: u32 = 0x07_FA20;
        pub const GUNNER_WALK_LOOP: u32 = 0x07_FA56;
        pub const GUNNER_STOP: u32 = 0x07_FA92;
        pub const GUNNER_STOP_LOOP: u32 = 0x07_FAA4;
        pub const GUNNER_RIDE: u32 = 0x07_FACC;
        pub const GUNNER_RIDE_LOOP: u32 = 0x07_FAF0;
        pub const GUNNER_IDLE: u32 = 0x07_FB28;
        pub const GUNNER_IDLE_LOOP: u32 = 0x07_FB3E;
        pub const GUNNER_DECIDE: u32 = 0x07_FB6E;
        pub const GUNNER_AIM_LOOP: u32 = 0x07_FBAA;
        pub const GUNNER_SHOOT: u32 = 0x07_FBD2;
        pub const GUNNER_SHOOT_LOOP: u32 = 0x07_FBF2;
        pub const NOTIFY_GONE: u32 = 0x07_FDA8;
        pub const MARK_DEAD: u32 = 0x07_FDB6;
        pub const KILL: u32 = 0x07_FDBC;
        pub const CREW: u32 = 0x07_9B6E;
        pub const CREW_LOOP: [u32; 2] = [0x07_9BC4, 0x07_9DDC];
        pub const CREW_HIT: [u32; 2] = [0x07_9C12, 0x07_9E2A];
        pub const CREW_HIT_LOOP: [u32; 2] = [0x07_9C24, 0x07_9E50];
        pub const CREW_FADE: [u32; 2] = [0x07_9C3C, 0x07_9E68];
        pub const CREW_FADE_LOOP: [u32; 2] = [0x07_9C48, 0x07_9E74];
        pub const CREW_B: u32 = 0x07_9D9A;
        pub const CREW_GONE: [u32; 2] = [0x07_9C68, 0x07_9E94];
        /// Routines of others that are created or set.
        pub const EXPLOSION_FIRE: u32 = 0x07_7F6A;
        pub const EXPLOSION_FLASH: u32 = 0x07_7FD6;
        pub const EXPLOSION_STD: u32 = 0x07_7EFE;
        pub const CORPSE: u32 = 0x04_A18C;
    }
}

pub mod boss_part {
    pub const FLAGS: u32 = 0x12;
    pub const FLAGS2: u32 = 0x13;
    /// Bit 0 of `FLAGS2`: dead.
    pub const DEAD: u8 = 1 << 0;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const GRAVITY: u32 = 0x2E;
    pub const SCALE: [u32; 2] = [0x32, 0x33];
    pub const NO_SCALE: u8 = 0xFF;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const HP: u32 = 0x66;
    /// Frame counter (byte) / life of the smoke (word).
    pub const TICKS: u32 = 0x70;
    pub const WOBBLE: u32 = 0x8C;
    /// Vertical offset from the parent.
    pub const DY: u32 = 0x98;
    /// With 1, the piece dies when the parent is ending.
    pub const FOLLOW_FINISH: u32 = 0x9A;
    pub const SCRIPT: u32 = 0x2D_A750;
    pub const LOOP: u32 = 0x07_2406;
    pub const DAMAGED: u32 = 0x07_2436;
    pub const DAMAGED_LOOP: u32 = 0x07_2446;
    pub const CRITICAL: u32 = 0x07_248A;
    pub const GONE: u32 = 0x07_24D4;
    /// Smokes: routines, scripts, graphic, initial and minimum life, sine
    /// table, loop and removal.
    pub const SMOKE_A: u32 = 0x07_2606;
    pub const SMOKE_B: u32 = 0x07_25F6;
    pub const SMOKE_SCRIPTS: [u32; 2] = [0x2D_A680, 0x2D_A5C4];
    pub const SMOKE_GFX: u16 = 0xD;
    pub const SMOKE_LIFE: u16 = 0x1E;
    pub const SMOKE_MIN_LIFE: i16 = 0xA;
    pub const SINES: u32 = 0x2C_072C;
    pub const SMOKE_LOOP: u32 = 0x07_2664;
    pub const SMOKE_GONE: u32 = 0x07_16F2;
    /// Zeroing of the final boss's pieces (`FinalBoss_ResetParts`).
    pub const PART_STATES: [u32; 5] = [0x84, 0x85, 0x86, 0x87, 0x83];
    pub const PART_RESET: u8 = 5;
    pub const SOLID: u8 = 1 << 1;
    pub const RESET_GONE: u32 = 0x07_16E2;
    /// Routines of the parent that count as "gone": free, ending (`$00052A`)
    /// and on hold (`$000400`).
    pub const PARENT_FINISHING: u32 = 0x00_052A;
    pub const PARENT_GONE: [u32; 3] = [0xFFFF_FFFF, 0x00_052A, 0x00_0400];
}

pub mod shrapnel {
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const GRAVITY: u32 = 0x2E;
    pub const SPEED: u32 = 0x36;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const BLINK: u32 = 0x72;
    /// Bounces it has left and those it had on leaving.
    pub const BOUNCES: u32 = 0x80;
    pub const BOUNCES_INIT: u32 = 0x82;
    pub const BOUNCE_VY: u32 = 0x84;
    pub const KIND: u32 = 0x9B;
    pub const GRAVITY_INIT: u16 = 0xFFD0;
    pub const DEFAULT_SPEED: u16 = 0x200;
    /// Slow (smoke): attributes and bounces.
    pub const SLOW_ATTR: u16 = 0x8000;
    pub const SLOW_LAYER: u16 = 0x14;
    /// Normal: attributes, bounces and random scripts (`$FFFFFFFF` = no
    /// script).
    pub const FAST_ATTR: u16 = 0x4000;
    pub const FAST_BOUNCES: u16 = 3;
    pub const SCRIPT_TABLES: [u32; 2] = [0x2D_4106, 0x2D_4146];
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    /// Graphics by type (`$9B & 3`) and the second, common one.
    pub const GFX_BY_KIND: u32 = 0x2D_4284;
    pub const GFX_COMMON: u16 = 1;
    pub const SPRITE_ENTRY: u32 = 0x14;
    pub const FIRST_ENTRY: u32 = 0x16;
    /// Sine and cosine tables.
    pub const SINES: u32 = 0x2C_072C;
    pub const COSINES: u32 = 0x2C_07AC;
    pub const MARGINS: u32 = 0x2D_403E;
    pub const LOOP: u32 = 0x06_DE7A;
    pub const GONE: u32 = 0x06_DA90;
    /// Camera position for `Scroll_IsPastQuarter_05e804`.
    pub const SCROLL_POS: u32 = 0x10_E1E8;
    pub const SCROLL_END: u32 = 0x10_E1FA;
    pub const SCROLL_START: u32 = 0x10_E1F6;
    /// Smokes of the tank (`Sniper_SmokeA_062536` / `B`): attribute, scripts
    /// and graphics by bit 0 of the random number, and base speed of each.
    pub const SMOKE_ATTR: u16 = 0xD000;
    pub const SMOKE_SCRIPTS: [(u32, u16); 2] = [(0x2D_E5F4, 0x78), (0x2D_E43A, 0x77)];
    pub const SMOKE_SPEED: [u16; 2] = [0x200, 0x100];
}

pub mod tank {
    pub const FLAGS: u32 = 0x12;
    pub const FLAGS2: u32 = 0x13;
    /// Bit 3 of `FLAGS2`: hit this frame; bit 1 of `FLAGS`: solid.
    pub const HIT: u8 = 1 << 3;
    pub const SOLID: u8 = 1 << 1;
    pub const SPRITE_W: u32 = 0x1C;
    /// Byte the shot script sets to 0 at the end.
    pub const SHOT_BUSY: u32 = 0x20;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const ACC_X: u32 = 0x2C;
    pub const SPEED: u32 = 0x36;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const FACING: u32 = 0x3A;
    pub const HITBOX: u32 = 0x48;
    pub const ATTACKS: u32 = 0x4C;
    /// Attribute of the hit boxes of the tracks (`+$5C`).
    pub const TRACKS: u32 = 0x5C;
    pub const CONTACT: u32 = 0x60;
    pub const HP: u32 = 0x66;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const FLAG_6B_BIT2: u8 = 1 << 2;
    /// Distance covered to each side of the centre.
    pub const RANGE: u32 = 0x72;
    /// Frames until the next pause.
    pub const TIMER: u32 = 0x74;
    /// Bursts of debris left.
    pub const VOLLEYS: u32 = 0x76;
    /// Direction of travel (bit 0 = left).
    pub const DIR: u32 = 0x77;
    pub const TRACK_TICKS: u32 = 0x78;
    pub const TRACK_TABLE: u32 = 0x7C;
    pub const WAIT: u32 = 0x80;
    /// Variant (of the entry) and its second list of cells.
    pub const NO_CELLS: u32 = 0x83;
    pub const ALT_CELLS: u32 = 0x84;
    /// With 1, it goes on as a moving piece (does not start again).
    pub const PIECE: u32 = 0x98;
    pub const GUNNER_KIND: u32 = 0x99;
    pub const SNIPER_KIND: u32 = 0x9A;
    pub const DROP_KIND: u32 = 0x9B;
    pub const BIG_GFX: u32 = 0x9E;
    pub const GFX: [u16; 2] = [0xF2, 0x1CC];
    pub const SPRITE_W_INIT: u16 = 2;
    pub const INIT_ATTR: u16 = 0x8000;
    pub const INIT_LAYER: u16 = 0x8;
    pub const HP_BY_DIFF: u32 = 0x2B_7A22;
    pub const TIMER_BY_DIFF: u32 = 0x2B_7B26;
    pub const HITBOX_INIT: u32 = 0x2C_3458;
    pub const CONTACT_INIT: u32 = 0x2C_3704;
    pub const RANGE_INIT: u16 = 0xA0;
    pub const ATTACKS_INIT: u32 = 0x2C_3554;
    /// Children of the setup: the piece that follows the parent and the dust.
    pub const PART: u32 = 0x07_23D2;
    pub const PART_DY: u32 = 0x98;
    pub const DUST: u32 = 0x07_773E;
    /// Engine sound.
    pub const SND_ENGINE: u16 = 0x109D;
    /// Advance (backwards and forwards): script, speed and track table.
    pub const DRIVE_FWD: (u32, u16, u32) = (0x2C_3812, 0xFF00, 0x2C_37EA);
    pub const DRIVE_BACK: (u32, u16, u32) = (0x2C_3880, 0x100, 0x2C_3858);
    pub const TRACKS_FWD: u32 = 0x2C_37EA;
    pub const TRACKS_BACK: u32 = 0x2C_3858;
    pub const TURN_MARGIN: u16 = 0x88;
    pub const STOP_X: i16 = 0x120;
    /// Pause: wait by difficulty, random tracks and script.
    pub const WAIT_BY_DIFF: u32 = 0x2B_7CAC;
    pub const TRACKS_BY_DIFF: u32 = 0x2B_7D2E;
    pub const IDLE_TRACKS: u32 = 0x2C_38C6;
    pub const IDLE_SCRIPT: u32 = 0x2C_390A;
    pub const HIT_SCRIPT: u32 = 0x2C_399C;
    pub const BRAKE_SCRIPTS: [u32; 2] = [0x2C_39DA, 0x2C_3A22];
    pub const PIECE_SCRIPTS: [u32; 2] = [0x2C_3A6A, 0x2C_3AEC];
    pub const PIECE_IDLE_SCRIPT: u32 = 0x2C_3B6E;
    pub const VOLLEYS_BY_DIFF: u32 = 0x2B_7BA8;
    pub const VOLLEY_TIMER_BY_DIFF: u32 = 0x2B_7C2A;
    pub const VOLLEY_SCRIPTS: [u32; 2] = [0x2C_3BE0, 0x2C_3C74];
    pub const VOLLEY_SHORT: i16 = 0x3C;
    pub const SPARK_SCRIPT: u32 = 0x2C_3D7A;
    pub const SPARK_HEAVY_SCRIPT: u32 = 0x2C_3CEC;
    pub const SHOT_SCRIPT: u32 = 0x2C_3DA4;
    pub const SHOT_FLASH: u32 = 0x07_7FD6;
    pub const SHOT_DX: u16 = 0x18;
    pub const WRECK_SCRIPTS: [u32; 2] = [0x2C_3E48, 0x2C_3E9C];
    pub const VIEW_MARGINS: u32 = 0x2C_36F4;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    /// Heavy attack classes (`Attack_IsHeavyType_05e844`).
    pub const ATTACK_CLASS: u32 = 0x58;
    pub const HEAVY: [u8; 7] = [2, 3, 0x15, 0x16, 0x17, 0x18, 0x1E];
    /// Rutinas.
    pub const DRIVE: u32 = 0x06_1AA2;
    pub const DRIVE_LOOP: u32 = 0x06_1B14;
    pub const IDLE: u32 = 0x06_1B6A;
    pub const IDLE_LOOP: u32 = 0x06_1BB4;
    pub const HIT_R: u32 = 0x06_1BF2;
    pub const HIT_LOOP: u32 = 0x06_1C04;
    pub const TURN: u32 = 0x06_1C4E;
    pub const BRAKE: u32 = 0x06_1C54;
    pub const BRAKE_LOOP: u32 = 0x06_1CB8;
    pub const PIECE_R: u32 = 0x06_1D04;
    pub const PIECE_LOOP: u32 = 0x06_1D58;
    pub const PIECE_IDLE: u32 = 0x06_1D84;
    pub const PIECE_IDLE_LOOP: u32 = 0x06_1D96;
    pub const VOLLEY_START: u32 = 0x06_1DB6;
    pub const VOLLEY: u32 = 0x06_1DC6;
    pub const VOLLEY_LOOP: u32 = 0x06_1E0C;
    pub const SPARK: u32 = 0x06_1E72;
    pub const SPARK_LOOP: u32 = 0x06_1E9A;
    pub const SPARK_HEAVY: u32 = 0x06_1EBE;
    pub const SPARK_HEAVY_LOOP: u32 = 0x06_1EE6;
    pub const SHOT: u32 = 0x06_1F26;
    pub const SHOT_LOOP: u32 = 0x06_1F62;
    pub const WRECK: u32 = 0x06_1F9E;
    pub const WRECK_HEAVY: u32 = 0x06_1FAE;
    pub const WRECK_LOOP: u32 = 0x06_1FCC;
    pub const BLOW_UP: u32 = 0x06_2008;
    pub const GONE: u32 = 0x06_20A0;
    pub const GONE_KILL: u32 = 0x06_20A8;
    /// Piece with a gunner that is thrown off (`TurretCar_SetHP_0620b6`).
    pub const PART_SPEED_BY_DIFF: u32 = 0x2B_7AA4;
    /// Falling gunner (`TurretCar_Gunner_0620da`).
    pub const GUNNER_GFX: u16 = 0x8;
    pub const GUNNER_ATTR: u16 = 0x4000;
    pub const GUNNER_LAYER: u16 = 0x1C;
    pub const GUNNER_SCRIPT: u32 = 0x2C_4022;
    pub const GUNNER_LOOP: u32 = 0x06_2112;
    /// Flash and spark.
    pub const FLASH_ATTR: u16 = 0xD000;
    pub const FLASH_LAYER: u16 = 0x14;
    pub const FLASH_GFX: u16 = 0x148;
    pub const FLASH_SCRIPT: u32 = 0x2C_3F0A;
    pub const FLASH_LOOP: u32 = 0x06_260C;
    pub const SPARK_FX_GFX: u16 = 0x4;
    pub const SPARK_FX_SCRIPT: u32 = 0x2D_D9EE;
    pub const SPARK_FX_LOOP: u32 = 0x06_2656;
    /// Script calls.
    pub const CELLS_ATTR: u16 = 0x4000;
    pub const CELLS_LAYER: u16 = 0x14;
    pub const CELLS: [u32; 2] = [0x2C_379A, 0x2C_37C2];
    pub const CELLS_ATTACKS: u32 = 0x2C_3650;
    pub const NO_ATTACKS: u32 = 0xFFFF_FFFF;
    pub const SND_BREAK: u16 = 0x1067;
    pub const SND_BLAST: u16 = 0x1033;
    pub const SND_SNIPER: u16 = 0x10AA;
    pub const TURRET_PART: u32 = 0x06_20B6;
    pub const TURRET_PART_DY: u16 = 0x2C;
    pub const TURRET_PART_DX: u16 = 0xFFE2;
    pub const GUNNER: u32 = 0x06_20DA;
    pub const GUNNER_DY: u16 = 0xA;
    pub const BLAST_DEBRIS: u32 = 0x2C_3788;
    pub const SMOKE_A: u32 = 0x06_2536;
    pub const SMOKE_B: u32 = 0x06_2588;
    pub const SMOKE_DY: u16 = 0x18;
    pub const SNIPER: u32 = 0x06_212A;
    pub const FLASH: u32 = 0x06_25DA;
    pub const SPARK_FX: u32 = 0x06_263A;
    pub const DROP_FIELD: u16 = 0x9C;
    pub const SNIPER_MUZZLE: u32 = 0x06_24D6;
    pub const SNIPER_GRENADE: u32 = 0x06_235A;
    pub const SNIPER_GRENADE_D: u16 = 0x10;
}

/// Sniper of the tank and his casings, grenade and flash (`system::sniper`).
pub mod sniper {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const ATTR_SPRITE: u16 = 0x8000;
    pub const ATTR_FX: u16 = 0x4000;
    pub const FACING: u32 = 0x3A;
    pub const FLAGS_13: u32 = 0x13;
    pub const FLAGS_13_BURST: u8 = 1 << 1;
    pub const SPIN: u32 = 0x14;
    pub const BYTE_44: u32 = 0x44;
    pub const ANIM_BASE: u32 = 0x48;
    pub const BYTE_66: u32 = 0x66;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const FLAGS_6B_GRENADE: u8 = 1 << 4;
    /// `+$82`: 0 = not firing, 1 = leaning out, 2 = aiming (which casing he
    /// drops on dying); `+$9A`: 0 = does not lean out, 1 = leans out, 2 =
    /// random (then 1 = stayed inside).
    pub const STAGE: u32 = 0x82;
    pub const KIND: u32 = 0x9A;
    /// Byte of the parent that says it carries a sniper.
    pub const PARENT_RIDER: u32 = 0x20;
    pub const FRAME: u32 = 0x10_6F28;
    pub const GFX: u16 = 0x1A;
    /// Position relative to the parent.
    pub const CHILD_DX: u16 = 0xFFFC;
    pub const CHILD_DY: u16 = 0x28;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    /// States and scripts.
    pub const RISE_LOOP: u32 = 0x06_2190;
    pub const S_RISE: u32 = 0x2C_413A;
    pub const AIM: u32 = 0x06_21A8;
    pub const AIM_LOOP: u32 = 0x06_21C0;
    pub const S_AIM: u32 = 0x2C_4188;
    pub const FIRE: u32 = 0x06_21D8;
    pub const FIRE_LOOP: u32 = 0x06_221C;
    pub const S_FIRE: u32 = 0x2C_4106;
    pub const S_STAY: u32 = 0x2C_40C4;
    pub const FLEE: u32 = 0x06_2234;
    /// X speed (in his facing), Y speed and Y acceleration of the jump.
    pub const FLEE_VEL: (u16, u16, u16) = (0xFF78, 0x43F, 0xFF6F);
    pub const FLEE_LAYER: u16 = 0x18;
    pub const DIE: u32 = 0x06_228E;
    pub const DIE_LOOP: u32 = 0x06_22F4;
    pub const S_DIE_R: u32 = 0x2C_41EA;
    pub const S_DIE_L: u32 = 0x2C_4274;
    pub const GONE: u32 = 0x06_20A0;
    pub const GONE_KILL: u32 = 0x06_20A8;
    /// Granada.
    pub const GRENADE_ATTR: u16 = 0xD000;
    pub const GRENADE_GFX: [u16; 3] = [0x16, 0x1D2, 0x167];
    pub const GRENADE_VX: u16 = 0x200;
    pub const S_GRENADE: u32 = 0x2C_4504;
    pub const GRENADE_LOOP: u32 = 0x06_23B6;
    /// Offsets (within the task itself) of the word that goes to `+$14`.
    pub const GRENADE_SPIN: u32 = 0x2C_3750;
    pub const GRENADE_BURST: u32 = 0x06_241C;
    /// Casquillos.
    pub const SHELL: u32 = 0x06_2446;
    pub const SHELL_B: u32 = 0x06_2456;
    pub const S_SHELL: u32 = 0x2C_4398;
    pub const S_SHELL_B: u32 = 0x2C_444E;
    pub const SHELL_VEL: (u16, u16, u16) = (0x2D, 0xB56, 0xFF7F);
    pub const SHELL_LOOP: u32 = 0x06_24A8;
    /// Cannon flash.
    pub const MUZZLE_LAYER: u16 = 0x1C;
    pub const MUZZLE_GFX: u16 = 0x18;
    pub const S_MUZZLE: u32 = 0x2C_4306;
    pub const MUZZLE_LOOP: u32 = 0x06_2508;
}

/// Boss of mission 2 (`system::m2_boss`).
pub mod m2_boss {
    /// Eight map parts (8 parameters of `layer::blit`, `$14` bytes each)
    /// painted by the boss's script.
    pub const WALL_BLITS: u32 = 0x29_856C;
    pub const WALL_BLIT_SIZE: u32 = 0x14;
    pub const FLAGS: u32 = 0x12;
    pub const FLAGS_SOLID: u8 = 1 << 1;
    pub const FLAGS_13: u32 = 0x13;
    pub const FLAGS_13_BURST: u8 = 1 << 1;
    pub const FLAGS_13_IDLE: u8 = 1 << 3;
    pub const TIMER_1C: u32 = 0x1C;
    pub const PHASE: u32 = 0x20;
    pub const DONE: u32 = 0x21;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const ANIM_BASE: u32 = 0x48;
    pub const HITBOX: u32 = 0x4C;
    pub const FLAGS_5A: u32 = 0x5A;
    pub const HP: u32 = 0x66;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const FLAGS_6B_SHOT: u8 = 1 << 4;
    /// Work fields `+$70`…`+$88` (their use depends on the piece).
    pub const W70: u32 = 0x70;
    pub const W72: u32 = 0x72;
    pub const W74: u32 = 0x74;
    pub const W76: u32 = 0x76;
    pub const W78: u32 = 0x78;
    pub const W7A: u32 = 0x7A;
    pub const W7C: u32 = 0x7C;
    pub const W7E: u32 = 0x7E;
    pub const W80: u32 = 0x80;
    pub const W82: u32 = 0x82;
    pub const DELAY: u32 = 0x88;
    /// RAM global.
    pub const CAMERA_X: u32 = 0x10_6F50;
    pub const CAMERA_Y: u32 = 0x10_6F54;
    pub const SCROLL_STOP: u32 = 0x2B_CF52;
    pub const BOSS_BUSY: u32 = 0x10_E39A;
    pub const BOSS_DOWN: u32 = 0x10_A2D1;
    /// Root: world position and tables.
    pub const ROOT_GFX: u16 = 0x34;
    pub const ROOT_POS: (u16, u16) = (0xA90, 0x100);
    pub const PART_GFX: u16 = 0x2A;
    pub const SHOT_GFX: u16 = 0x122;
    pub const SPARK_GFX: u16 = 0x08;
    pub const DEBRIS_GFX: u16 = 0x0A;
    pub const PUFF_GFX: u16 = 0x0D;
    pub const S_WAIT: u32 = 0x2E_0148;
    pub const S_INTRO: u32 = 0x2E_015A;
    pub const SND_INTRO: u16 = 0x28;
    /// Body scripts by the state of the arm (`$FFFFFFFF` = none).
    pub const BODY_SCRIPTS: u32 = 0x2D_F7D6;
    pub const BODY_WRECK: u32 = 0x2D_F7BC;
    pub const BODY_WRECK_X: u16 = 0x140;
    /// Arm: (dx, dy) in bytes by high angle, base offset.
    pub const ARM_TABLE: u32 = 0x2D_F8A4;
    pub const ARM_DX: u16 = 0x60;
    pub const ARM_ACCEL: u16 = 0x40;
    pub const ARM_BRAKE: u16 = 0xA0;
    pub const ARM_TOP_SPEED: u16 = 0x180;
    pub const ARM_FAR_SPEED: u16 = 0x140;
    pub const ARM_MAX: u16 = 0x7E00;
    pub const ARM_HOLD: u16 = 0x14;
    pub const ARM_DEATH_MAX: u16 = 0xAF00;
    pub const SND_ARM_BREAK: u16 = 0x102D;
    pub const SND_ARM_CREAK: u16 = 0x1032;
    pub const ARM_CREAK_AT: [u16; 2] = [0x19, 0x5A];
    pub const ARM_FALL_VEL: (u16, u16, u16) = (0x266, 0xFA, 0xFFE7);
    pub const SND_ARM_FALL: [u16; 2] = [0x23, 0x1033];
    pub const ARM_OFF_BOX: u32 = 0x2E_011A;
    pub const ARM_CORPSE_D: [(u16, u16); 2] = [(0xFFF0, 0x10), (0x10, 0x10)];
    /// Torreta.
    pub const TURRET_HP: u32 = 0x2B_CF54;
    pub const TURRET_RELOAD: u32 = 0x2B_CFD6;
    pub const TURRET_SCRIPTS: u32 = 0x2D_F850;
    pub const RECOIL_SCRIPTS: u32 = 0x2D_F86C;
    pub const TURRET_START_FRAME: u16 = 3;
    pub const TURRET_LAST_FRAME: u16 = 6;
    pub const TURRET_FRAME_RATE: u16 = 5;
    pub const SND_TURRET_SWEEP: u16 = 0x1074;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const TURRET_WRECK: [u32; 2] = [0x2E_0124, 0x2E_0136];
    pub const WRECK_ATTR: u16 = 0xD000;
    /// Alternate targets without clear players and table of sectors (min, max,
    /// angle, frame) × 7.
    pub const TARGETS: u32 = 0x2D_F7CE;
    pub const TARGET_SWAP: u16 = 0xC8;
    pub const SECTORS: u32 = 0x2D_F818;
    pub const SECTOR_COUNT: u32 = 7;
    pub const AIM_SLACK: u16 = 3;
    pub const P1: u32 = 0x10_0440;
    pub const P2: u32 = 0x10_04E0;
    /// Smoke of the turret by the health it has left.
    pub const SMOKE_RATES: u32 = 0x2D_F802;
    pub const SMOKE_LAYER: u16 = 0x0C;
    pub const PUFF_VEL: (u16, u16, u16) = (0x3FC, 0xFF34, 0);
    pub const PUFF_VX: [u16; 2] = [0xFD9A, 0x333];
    pub const S_PUFF: u32 = 0x2D_FE06;
    /// Projectile.
    pub const SHOT_SPEED: u32 = 0x2B_D058;
    pub const S_SHOT: u32 = 0x2D_FCF0;
    pub const SHOT_TRAIL_EVERY: u16 = 0x0F;
    pub const SND_SHOT: u16 = 0x1065;
    pub const MUZZLE_OFFSETS: u32 = 0x2D_F888;
    pub const SND_IMPACT: u16 = 0x1021;
    pub const IMPACT_FX: u32 = 0x2D_F7AA;
    pub const IMPACT_ATTR: u16 = 0x2000;
    /// Column of flashes: (dy, delay).
    pub const IMPACT_COLUMN: [(u16, u16); 4] = [(0x20, 4), (0x30, 8), (0x40, 0xC), (0x50, 0x10)];
    pub const S_TRAIL: u32 = 0x2D_FED6;
    pub const S_FLASH: u32 = 0x2D_FD44;
    pub const S_SPARK: u32 = 0x29_E440;
    /// Restos.
    pub const DEBRIS_SCRIPTS: u32 = 0x2D_F7E2;
    pub const DEBRIS_COS: u32 = 0x2C_072C;
    pub const DEBRIS_SIN: u32 = 0x2C_07AC;
    /// Wreckage: `Spawner` descriptors (or 0 = explosion `$077FD6`) and offset
    /// of each.
    pub const WRECKS: [([u32; 3], (u16, u16)); 9] = [
        ([0, 0x2D_F73E, 0x2D_F762], (0xFFA0, 0xFFF8)),
        ([0x2D_F786, 0x2D_F73E, 0x2D_F762], (0xFFC0, 0xFFF4)),
        ([0x2D_F786, 0x2D_F750, 0x2D_F774], (0xFFD8, 0xFFF0)),
        ([0x2D_F786, 0x2D_F750, 0x2D_F774], (0xFFE8, 0xFFF0)),
        ([0x2D_F786, 0x2D_F750, 0x2D_F774], (0xFFF8, 0xFFE8)),
        ([0x2D_F786, 0x2D_F750, 0x2D_F774], (0x10, 0xFFE4)),
        ([0x2D_F786, 0x2D_F750, 0x2D_F774], (0x20, 0xFFE0)),
        ([0x2D_F786, 0x2D_F750, 0x2D_F774], (0x30, 0xFFE0)),
        ([0, 0x2D_F762, 0x2D_F798], (0x48, 0xFFE0)),
    ];
    /// Hits of the final explosion: (box type, dx, dy).
    pub const BURSTS: [(usize, u16, u16); 9] = [
        (0, 0xFF80, 0xFFE0),
        (1, 0xFFA8, 0xFFD8),
        (1, 0xFFB8, 0xFFC8),
        (1, 0xFFC8, 0xFFC8),
        (1, 0xFFD8, 0xFFC8),
        (1, 0xFFF8, 0xFFC8),
        (1, 0x08, 0xFFC8),
        (1, 0x08, 0xFFC8),
        (2, 0x20, 0xFFC8),
    ];
    pub const BURST_BOXES: [u32; 3] = [0x2E_001E, 0x2E_0072, 0x2E_00C6];
    pub const BURST_ATTR: u16 = 0xF000;
    pub const S_BURST: u32 = 0x2D_FEF4;

    /// States (addresses of the routines).
    pub mod h {
        pub const WAIT_SCROLL: u32 = 0x07_BACE;
        pub const WAIT_SCROLL_LOOP: u32 = 0x07_BAF0;
        pub const INTRO: u32 = 0x07_BB1A;
        pub const INTRO_LOOP: u32 = 0x07_BB36;
        pub const WAIT_DEATH: u32 = 0x07_BB54;
        pub const BODY: u32 = 0x07_BB78;
        pub const BODY_LOOP: u32 = 0x07_BBC0;
        pub const ARM: u32 = 0x07_BC8E;
        pub const ARM_IDLE: u32 = 0x07_BCD0;
        pub const ARM_IDLE_LOOP: u32 = 0x07_BCDC;
        pub const ARM_LEFT: u32 = 0x07_BD22;
        pub const ARM_LEFT_LOOP: u32 = 0x07_BD2E;
        pub const ARM_RIGHT: u32 = 0x07_BDCC;
        pub const ARM_RIGHT_LOOP: u32 = 0x07_BDD8;
        pub const ARM_FAR: u32 = 0x07_BE7C;
        pub const ARM_FAR_LOOP: u32 = 0x07_BE88;
        pub const TURRET: u32 = 0x07_BF36;
        pub const TURRET_LOOP: u32 = 0x07_BFCE;
        pub const RECOIL: u32 = 0x07_C106;
        pub const RECOIL_LOOP: u32 = 0x07_C13A;
        pub const SMOKE: u32 = 0x07_C1B6;
        pub const SMOKE_LOOP: u32 = 0x07_C1CC;
        pub const PUFF_LEFT: u32 = 0x07_C284;
        pub const PUFF_RIGHT: u32 = 0x07_C2EA;
        pub const PUFF_LOOP: u32 = 0x07_C346;
        pub const ARM_BREAK: u32 = 0x07_C374;
        pub const ARM_BREAK_LOOP: u32 = 0x07_C3B4;
        pub const ARM_FALL: u32 = 0x07_C424;
        pub const ARM_FALL_LOOP: u32 = 0x07_C464;
        pub const TURRET_WRECK: u32 = 0x07_C47A;
        pub const TURRET_WRECK_LOOP: u32 = 0x07_C4B6;
        pub const ARM_GONE: u32 = 0x07_C644;
        pub const FINISH: u32 = 0x07_C65C;
        pub const SHOT: u32 = 0x07_C664;
        pub const SHOT_LOOP: u32 = 0x07_C6CC;
        pub const IMPACT: u32 = 0x07_C754;
        pub const SHOT_BURST: u32 = 0x07_C808;
        pub const FLASH_DELAY: u32 = 0x07_C814;
        pub const TRAIL: u32 = 0x07_C838;
        pub const TRAIL_LOOP: u32 = 0x07_C84A;
        pub const FLASH: u32 = 0x07_C868;
        pub const FLASH_LOOP: u32 = 0x07_C89A;
        pub const SPARK: u32 = 0x07_C8B2;
        pub const SPARK_LOOP: u32 = 0x07_C8EA;
        pub const DEBRIS_LOOP: u32 = 0x07_CA3C;
        pub const BURST: [u32; 3] = [0x07_CE14, 0x07_CE28, 0x07_CE3C];
        pub const EXPLOSION: u32 = 0x07_7F6A;
        pub const EXPLOSION_B: u32 = 0x07_7FD6;
    }
}

/// Soldiers who climb up or down the corner of an edge
/// (`system::soldier_climb`).
pub mod soldier_climb {
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const SHOT_KIND: u32 = 0x5C;
    pub const FLAGS_72: u32 = 0x72;
    /// Column of the edge he climbs.
    pub const EDGE: u32 = 0x77;
    /// $FF if he has gone down to the ground (then jumps to still, not to
    /// wounded).
    pub const LANDED: u32 = 0x78;
    pub const FRAME: u32 = 0x10_6F28;
    pub const CAMERA_X: u32 = 0x10_6F50;
    pub const CAMERA_Y: u32 = 0x10_6F54;
    /// Edge lists by bit 0 of the frame (0, 1).
    pub const EDGES: [u32; 2] = [0x10_E2AE, 0x10_E27C];
    pub const SCREEN_H: u16 = 0x200;
    /// Speeds of climbing up and down; margin of the head on reaching the top.
    pub const CLIMB_UP: u16 = 0x154;
    pub const CLIMB_DOWN: u16 = 0xFEAC;
    pub const TOP_DY: u16 = 0x24;
    pub const HOP_VEL: (u16, u16, u16) = (0xFE67, 0x32A, 0xFFAF);
    pub const SHOT_KINDS: [u8; 2] = [8, 7];
    /// Guiones.
    pub const S_UP_GRAB: u32 = 0x2B_60CE;
    pub const S_UP: u32 = 0x2B_63F6;
    pub const S_TOP: u32 = 0x2B_6124;
    pub const S_HOP: u32 = 0x2B_6204;
    pub const S_DOWN_GRAB: u32 = 0x2B_6284;
    pub const S_DOWN: u32 = 0x2B_648A;
    pub const S_BOTTOM: u32 = 0x2B_63B4;
    pub const S_HANDS_UP: [u32; 2] = [0x2B_6644, 0x2B_6596];
    /// Estados.
    pub const UP_GRAB: u32 = 0x05_8B1E;
    pub const UP_GRAB_LOOP: u32 = 0x05_8B30;
    pub const UP: u32 = 0x05_8B5E;
    pub const UP_LOOP: u32 = 0x05_8B7A;
    pub const TOP: u32 = 0x05_8BD6;
    pub const TOP_LOOP: u32 = 0x05_8BE8;
    pub const HOP: u32 = 0x05_8C0E;
    pub const HOP_LOOP: u32 = 0x05_8C44;
    pub const DOWN_GRAB: u32 = 0x05_8C8E;
    pub const DOWN_GRAB_LOOP: u32 = 0x05_8CA8;
    pub const DOWN: u32 = 0x05_8CCE;
    pub const DOWN_LOOP: u32 = 0x05_8CEA;
    pub const BOTTOM: u32 = 0x05_8D44;
    pub const BOTTOM_LOOP: u32 = 0x05_8D56;
    pub const HANDS_UP: u32 = 0x05_8D78;
    pub const HANDS_UP_LOOP: u32 = 0x05_8DB0;
    pub const HURT: u32 = 0x05_8412;
    pub const IDLE: u32 = 0x05_8144;
    /// Returns (`rts` after `bsr Soldier_DespawnIfOffscreen`) of each state.
    pub const RET_UP_GRAB: u32 = 0x05_8B5C;
    pub const RET_UP: u32 = 0x05_8BD4;
    pub const RET_TOP: u32 = 0x05_8C0C;
    pub const RET_HOP: u32 = 0x05_8C8C;
    pub const RET_DOWN_GRAB: u32 = 0x05_8CCC;
    pub const RET_DOWN: u32 = 0x05_8D42;
    pub const RET_BOTTOM: u32 = 0x05_8D76;
    pub const RET_HANDS_UP: u32 = 0x05_8DF6;
}

/// Planks of the bridge: platforms that go with the scene
/// (`system::bridge_plank`).
pub mod bridge_plank {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const ANIM_BASE: u32 = 0x48;
    pub const HP: u32 = 0x66;
    /// Platform record (`+$70`) and its position in cells of 16 px.
    pub const RECORD: u32 = 0x70;
    pub const RECORD_X: u32 = 0x08;
    pub const RECORD_Y: u32 = 0x0A;
    pub const PLANK_HP: u16 = 0x3C;
    /// (record, how far down) of each plank.
    pub const PLANKS: [(u32, u16); 7] = [
        (0x07_730A, 0x10),
        (0x07_7332, 0x20),
        (0x07_735A, 0x20),
        (0x07_7382, 0x20),
        (0x07_73AA, 0x10),
        (0x07_73D2, 0x20),
        (0x07_73FA, 0x20),
    ];
    pub const LOOP: u32 = 0x07_7590;
}

/// Boss of mission 5 (`system::m5_boss`).
pub mod m5_boss {
    pub const FLAGS_12: u32 = 0x12;
    pub const FLAGS_13: u32 = 0x13;
    pub const ANIM_FRAME: u32 = 0x14;
    pub const ANIM_FRAMES: [u32; 2] = [0x16, 0x18];
    pub const TIMER_KIND: u32 = 0x1C;
    pub const FLAG_20: u32 = 0x20;
    pub const FLAG_21: u32 = 0x21;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const SUB: [u32; 2] = [0x26, 0x27];
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const ANGLE: u32 = 0x34;
    pub const SPEED: u32 = 0x36;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const FACING: u32 = 0x3A;
    pub const HITBOX: u32 = 0x48;
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    pub const FLAGS_5A: u32 = 0x5A;
    pub const SAVE: u32 = 0x5C;
    pub const HP: u32 = 0x66;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const TIMER: u32 = 0x70;
    pub const COUNT: u32 = 0x72;
    /// Damage phase (0, 1, 2 = damaged, 3 = shot down).
    pub const PHASE: u32 = 0x73;
    pub const WAVE: u32 = 0x74;
    pub const DIR: u32 = 0x76;
    pub const DIR_WANT: u32 = 0x78;
    /// Health at which it changes phase and how much it drops each time.
    pub const HP_NEXT: u32 = 0x7A;
    pub const HP_STEP: u32 = 0x7C;
    pub const TARGET: [u32; 2] = [0x80, 0x82];
    pub const OFFSET: [u32; 3] = [0x84, 0x85, 0x86];
    pub const SIDE: u32 = 0x87;
    pub const ATTACK: u32 = 0x88;
    pub const FX_BITS: u32 = 0x89;
    /// State of the boss's troops (0 loose, 1 hit, 2 retreating).
    pub const CREW: u32 = 0x8A;
    pub const ROTOR: u32 = 0x8B;
    pub const MOVE: u32 = 0x8C;
    pub const LAST_PHASE: u32 = 0x8E;
    pub const SCRIPT: u32 = 0x90;
    pub const MOVE_TIME: u32 = 0x94;
    pub const DIST_FRAC: u32 = 0x96;
    pub const PART: u32 = 0x98;
    pub const SPARK: u32 = 0x99;
    pub const HOLD: u32 = 0x9A;
    pub const LOW: u32 = 0x9B;
    pub const VICTIM: u32 = 0x9C;
    /// The player's/mount's: task of the previous link and priority.
    pub const PREV: u32 = 0x08;
    pub const PRIO: u32 = 0x10;

    pub const FRAME_COUNTER: u32 = 0x10_6F28;
    pub const SCENE_BUSY: u32 = 0x10_6ED2;
    pub const SCENE_LOADED: u32 = 0x10_6ED3;
    pub const STAGE_END: u32 = 0x10_A2D0;
    pub const BOSS_DOWN: u32 = 0x10_A2D1;
    pub const PLAYERS: [u32; 2] = [0x10_0440, 0x10_04E0];
    pub const SIN: u32 = super::trig::SIN;
    pub const COS: u32 = super::trig::COS;

    pub const SND_INTRO: [u16; 2] = [0x10B5, 0x10C3];
    pub const INTRO_VX: u16 = 0xFC00;
    /// The original reads the word at address `$400` (it meant `#$400`).
    pub const INTRO_VX_BUG: u32 = 0x00_0400;
    pub const INTRO_GFX: u16 = 0x12B;
    pub const S_INTRO: u32 = 0x2D_889E;
    pub const INTRO_BOX: u32 = 0x2D_531E;

    // Boss.
    pub const GFX: u16 = 0x59;
    pub const TIMER_KIND_BOSS: u16 = 0xB;
    pub const BOSS_HITBOX: u32 = 0x2D_50C6;
    pub const T_LEVEL: u32 = 0x2B_9B22;
    pub const T_HP: u32 = 0x2B_9BA4;
    pub const ENTER_SPEED: u16 = 0x200;
    pub const ENTER_Y: u16 = 0x160;
    pub const ENTER_VX: u16 = 0x600;
    pub const SND_ENTER: u16 = 0x10B9;
    pub const S_ENTER: u32 = 0x2D_5E02;
    pub const PARK: (u16, u16) = (0x198, 0x140);
    pub const PARK_TIME: u16 = 0x78;
    pub const SND_MUSIC: u16 = 0x10BA;
    pub const HOME: (u16, u16) = (0xA0, 0x190);
    pub const T_IDLE_TIME: u32 = 0x2D_53F2;
    pub const MOVE_LIMIT: u16 = 0x258;
    pub const S_IDLE: u32 = 0x2D_55CE;
    pub const ATTACKS: u32 = 0x2D_53D2;
    pub const T_NEXT: [u32; 2] = [0x2B_A0E4, 0x2B_A166];
    pub const TARGETS: [u32; 2] = [0x2D_547E, 0x2D_549E];
    pub const LOW_PLAYER_Y: i16 = 0x164;
    pub const RAISE: u16 = 0x28;
    pub const SND_SWOOP: u16 = 0x1074;
    pub const S_SWOOP: [u32; 2] = [0x2D_55DA, 0x2D_5666];
    pub const S_HOVER: u32 = 0x2D_53B2;
    pub const SND_HATCH: u16 = 0x1075;
    pub const S_ATTACK_A: [u32; 2] = [0x2D_5E7A, 0x2D_6002];
    pub const HOLD_A: u16 = 0xB4;
    pub const CHARGE_TIME: u16 = 0x12C;
    pub const T_BARRAGE: [(u32, u32); 2] = [(0x2B_A37E, 0x2B_A410), (0x2B_A492, 0x2B_A514)];
    pub const BARRAGE_END: u16 = 0x1E;
    pub const S_ATTACK_B: [u32; 2] = [0x2D_5A78, 0x2D_5C00];
    pub const T_TROOPS: u32 = 0x2B_9D28;
    pub const TROOP_WAIT: u16 = 0x2D;
    pub const S_ATTACK_C: u32 = 0x2D_5CF2;
    pub const DIE_VEL: (u16, u16) = (0x200, 0xFF80);
    pub const T_DEBRIS: u32 = 0x2D_544C;
    pub const DEBRIS_ATTR: u16 = 0xC000;
    pub const S_DIE: u32 = 0x2D_60F6;
    pub const DIE_X: i16 = 0x160;
    pub const DIE_Y: (i16, i16) = (0x140, 0x170);
    pub const DIE_VY: (u16, u16) = (0x40, 0xFFC0);
    pub const EXPLODE_X: u16 = 0x120;
    pub const SND_EXPLODE: u16 = 0x1033;
    pub const T_SPRITE_ROWS: (u32, u32, u32) = (0x2D_54BE, 0x2D_551E, 0x2D_54FE);
    pub const MOVES: u32 = 0x2D_541A;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const SND_PHASE: u16 = 0x1023;
    pub const T_PHASE_FX: u32 = 0x2D_543A;
    pub const ANIM_DY: u16 = 0x2C;
    pub const ARRIVE: [u16; 3] = [0x10, 8, 1];

    // Pieces and rotor.
    pub const PARTS: u32 = 0x2D_5372;
    pub const S_ROTOR: [u32; 2] = [0x2D_61A8, 0x2D_638A];
    pub const ROTOR_TIME: u16 = 0x3C;
    pub const ROTOR_DRAIN: [u16; 2] = [3, 7];

    // Bombs, missiles and shells.
    pub const SND_BOMB: u16 = 0x10A3;
    pub const T_BOMB_HP: u32 = 0x2B_9C24;
    pub const BOMB_GFX: u16 = 0x5A;
    pub const S_BOMB: u32 = 0x2D_53C2;
    pub const T_BOMB_SPEED: u32 = 0x2B_9CA6;
    pub const BOMB_PATHS: [u32; 2] = [0x2D_545E, 0x2D_546E];
    pub const S_SHELL: u32 = 0x2D_6D70;
    pub const BOMB_GFX_BY_PHASE: u32 = 0x2D_552E;
    pub const BOMB_BOX: u32 = 0x2D_5316;
    pub const PROJ_FLOOR_Y: i16 = 0x150;
    pub const BOUNCE_AY: u16 = 0xFFA0;
    pub const HOME_AY: u16 = 0xFF80;
    pub const HOME_RANGE: i16 = 0x40;
    pub const SHELL_VX: u16 = 0x80;
    pub const SHELL_VY: u16 = 0xFA00;
    pub const SND_PROJ_EXPLODE: u16 = 0x1021;

    // Efectos.
    pub const FX_GFX: u16 = 4;
    pub const S_FX_BASE: u32 = 0x2D_81F8;
    pub const S_FX_BITS: [u32; 2] = [0x2D_78E8, 0x2D_6FCC];
    pub const SPARK_OFFSETS: u32 = 0x2D_554E;
    pub const SPARK_GFX: u32 = 0x2D_553E;
    pub const SPARK_TIME: u16 = 8;
    pub const S_SPARK: u32 = 0x2D_8204;
    pub const SND_FLASH: u16 = 0x10A4;
    pub const S_FLASH: [u32; 2] = [0x2D_82BA, 0x2D_8320];
    pub const S_FX: [u32; 3] = [0x2D_8770, 0x2D_87AE, 0x2D_87D8];
    pub const S_FX_FREE: [u32; 2] = [0x2D_D8B6, 0x2D_D944];
    pub const FX_SMALL_GFX: u16 = 2;

    // Troops: soldier and grenadier.
    pub const T_WALK: u32 = 0x2B_9DFA;
    pub const S_SOLDIER: [u32; 5] = [0x29_B816, 0x29_BFB8, 0x29_BA70, 0x2E_2286, 0x29_BD40];
    pub const AIM_RANGES: [i16; 3] = [0x20, 0x50, 0x80];
    pub const AIM_BASE: u8 = 0xC;
    pub const SOLDIER_GFX: u16 = 0x15C;
    pub const GREN_GFX: u16 = 0x98;
    pub const T_GREN_WAIT: u32 = 0x2B_9ECC;
    pub const T_GREN_COUNT: u32 = 0x2B_9F4E;
    pub const T_GREN_THROW: u32 = 0x2B_9FD0;
    pub const S_GREN: u32 = 0x2D_83AE;
    pub const S_GREN_THROW: u32 = 0x2D_5402;
    pub const S_GREN_HURT: u32 = 0x2D_8714;
    pub const GREN_HURT_TIME: u16 = 0x1E;
    pub const S_GREN_FALL: [u32; 3] = [0x2D_875C, 0x28_732C, 0x28_735E];
    pub const SND_GREN_EXPLODE: u16 = 0x1022;

    // Rocket.
    pub const ROCKET_HP: u16 = 0x1E;
    pub const ROCKET_GFX: [u16; 2] = [0x1DE, 0x173];
    pub const S_ROCKET: u32 = 0x2D_883C;

    // Light plane that picks up the grenadier.
    pub const CARRIER_GFX: u16 = 0x3B;
    pub const SND_CARRIER: u16 = 0x10B8;
    pub const CARRIER_ANGLE: u16 = 0xD000;
    pub const S_CARRIER: u32 = 0x2D_4C42;
    pub const S_CARRIER_RIDER: u32 = 0x2D_4D6E;
    pub const CARRIER_WAIT: u16 = 5;
    pub const CARRIER_TIMER_KIND: u16 = 9;
    pub const FLAG_7E: u32 = 0x7E;

    pub mod h {
        pub const INTRO_LOOP: u32 = 0x06_F1CC;
        pub const GONE: u32 = 0x06_FB02;
        pub const ENTER_LOOP: u32 = 0x06_F31E;
        pub const PARK: u32 = 0x06_F340;
        pub const PARK_LOOP: u32 = 0x06_F36E;
        pub const MUSIC: u32 = 0x06_F38C;
        pub const IDLE: u32 = 0x06_F396;
        pub const IDLE_LOOP: u32 = 0x06_F3E4;
        pub const SWOOP_LOOP: u32 = 0x06_F4F8;
        pub const HOVER: u32 = 0x06_F51E;
        pub const HOVER_LOOP: u32 = 0x06_F564;
        pub const ATTACK_A_LOOP: u32 = 0x06_F5CC;
        pub const ATTACK_A_HOLD: u32 = 0x06_F5F2;
        pub const ATTACK_A_HOLD_LOOP: u32 = 0x06_F5FE;
        pub const ATTACK_A_END: u32 = 0x06_F63C;
        pub const ATTACK_A_END_LOOP: u32 = 0x06_F658;
        pub const CHARGE_LOOP: u32 = 0x06_F6AC;
        pub const BARRAGE: u32 = 0x06_F6DC;
        pub const BARRAGE_LOOP: u32 = 0x06_F746;
        pub const BARRAGE_END: u32 = 0x06_F7B8;
        pub const BARRAGE_END_LOOP: u32 = 0x06_F7CA;
        pub const ATTACK_B_LOOP: u32 = 0x06_F81C;
        pub const TROOPS: u32 = 0x06_F842;
        pub const TROOPS_LOOP: u32 = 0x06_F85E;
        pub const ATTACK_B_END: u32 = 0x06_F8C0;
        pub const ATTACK_B_END_LOOP: u32 = 0x06_F8DC;
        pub const ATTACK_C_LOOP: u32 = 0x06_F92E;
        pub const ATTACK_C_HOLD: u32 = 0x06_F954;
        pub const ATTACK_C_HOLD_LOOP: u32 = 0x06_F972;
        pub const DIE: u32 = 0x06_F9CA;
        pub const DIE_LOOP: u32 = 0x06_FA06;
        pub const EXPLODE: u32 = 0x06_FA60;
        pub const FINISH: u32 = 0x06_FABA;
        pub const PART: u32 = 0x06_FB10;
        pub const PART_FOLLOW: u32 = 0x06_FB2E;
        pub const PART_LOOP: u32 = 0x06_FB64;
        pub const ROTOR: u32 = 0x06_FBA0;
        pub const ROTOR_SPIN: u32 = 0x06_FBB6;
        pub const ROTOR_LOOP: u32 = 0x06_FBCE;
        pub const ROTOR_A: u32 = 0x06_FC50;
        pub const ROTOR_A_LOOP: u32 = 0x06_FC62;
        pub const ROTOR_B: u32 = 0x06_FCA2;
        pub const ROTOR_B_LOOP: u32 = 0x06_FCB4;
        pub const BOMB: u32 = 0x06_FCFA;
        pub const BOMB_LOOP: u32 = 0x06_FD7E;
        pub const BOMB_FALL: u32 = 0x06_FDE8;
        pub const BOMB_FALL_LOOP: u32 = 0x06_FE4A;
        pub const BOMB_BOUNCE: u32 = 0x06_FEF0;
        pub const BOMB_BOUNCE_LOOP: u32 = 0x06_FF02;
        pub const MISSILE: u32 = 0x06_FF32;
        pub const MISSILE_LOOP: u32 = 0x06_FF38;
        pub const MISSILE_HOME: u32 = 0x06_FF72;
        pub const MISSILE_HOME_LOOP: u32 = 0x06_FF7E;
        pub const SHELL: u32 = 0x06_FFCA;
        pub const SHELL_LOOP: u32 = 0x07_0016;
        pub const SHELL_FALL: u32 = 0x07_0046;
        pub const SHELL_FALL_LOOP: u32 = 0x07_005E;
        pub const PROJ_EXPLODE: u32 = 0x07_0074;
        pub const FREE: u32 = 0x07_00A6;
        pub const FX_BIT_LOOP: [u32; 2] = [0x07_00CA, 0x07_012A];
        pub const SPARK_BURST: u32 = 0x07_016E;
        pub const SPARK_BURST_LOOP: u32 = 0x07_0186;
        pub const SPARK: u32 = 0x07_020E;
        pub const SPARK_LOOP: u32 = 0x07_026E;
        pub const SPARK_END: u32 = 0x07_0290;
        pub const SPARK_END_LOOP: u32 = 0x07_0296;
        pub const FX_BITS: [u32; 2] = [0x07_00AE, 0x07_010E];
        pub const FLASH: [u32; 2] = [0x07_02A8, 0x07_02E4];
        pub const FLASH_LOOP: u32 = 0x07_02CE;
        pub const SOLDIER: u32 = 0x07_02FC;
        pub const SOLDIER_WALK: u32 = 0x07_030C;
        pub const SOLDIER_WALK_LOOP: u32 = 0x07_032E;
        pub const SOLDIER_TURN_LOOP: u32 = 0x07_0368;
        pub const SOLDIER_ACQUIRE: u32 = 0x07_0380;
        pub const SOLDIER_AIM: u32 = 0x07_0392;
        pub const SOLDIER_AIM_LOOP: u32 = 0x07_03E8;
        pub const SOLDIER_FIRE: u32 = 0x07_0418;
        pub const SOLDIER_FIRE_LOOP: u32 = 0x07_042A;
        pub const SOLDIER_JUMP: u32 = 0x07_0438;
        pub const SOLDIER_JUMP_LOOP: u32 = 0x07_0450;
        pub const SOLDIER_LAND: u32 = 0x07_0468;
        pub const SOLDIER_LAND_LOOP: u32 = 0x07_047A;
        pub const DISMISSED: u32 = 0x07_04F2;
        pub const GRENADIER: u32 = 0x07_04FA;
        pub const GREN_ACQUIRE: u32 = 0x07_050A;
        pub const GREN_IDLE: u32 = 0x07_0524;
        pub const GREN_IDLE_LOOP: u32 = 0x07_0536;
        pub const GREN_COUNT: u32 = 0x07_05B2;
        pub const GREN_THROW: u32 = 0x07_05C2;
        pub const GREN_THROW_LOOP: u32 = 0x07_0604;
        pub const GREN_HURT: u32 = 0x07_0638;
        pub const GREN_HURT_LOOP: u32 = 0x07_0650;
        pub const GREN_FALL: u32 = 0x07_0694;
        pub const GREN_FALL_LOOP: u32 = 0x07_0702;
        pub const GREN_BOUNCE: u32 = 0x07_073C;
        pub const GREN_BOUNCE_LOOP: u32 = 0x07_0760;
        pub const GREN_LANDED_LOOP: u32 = 0x07_0782;
        pub const GREN_REST: u32 = 0x07_079E;
        pub const GREN_REST_LOOP: u32 = 0x07_07B0;
        pub const GREN_GONE: u32 = 0x07_07C8;
        pub const ROCKET_EXPLODE: u32 = 0x07_085C;
        pub const FX: [u32; 3] = [0x07_0878, 0x07_08B2, 0x07_08C0];
        pub const FX_LOOP: [u32; 2] = [0x07_0894, 0x07_08DC];
        pub const FX_FREE: [u32; 2] = [0x07_08F4, 0x07_0922];
        pub const FX_FREE_LOOP: [u32; 2] = [0x07_0910, 0x07_093E];
        pub const ROCKET: u32 = 0x07_0956;
        pub const ROCKET_LOOP: u32 = 0x07_09B0;
        pub const ROCKET_GROUND_LOOP: u32 = 0x07_0A40;
        pub const ROCKET_JITTER: u32 = 0x07_0A64;
        pub const ROCKET_JITTER_LOOP: u32 = 0x07_0A96;
        pub const EXPLOSION_FLASH: u32 = 0x07_7FD6;
        pub const EXPLOSION_STD: u32 = 0x07_7EFE;
        pub const GATE: u32 = 0x06_82D0;
        pub const AIRSHIP: u32 = 0x06_83F0;
        pub const TURRET_CAR: u32 = 0x04_CBD4;
        pub const CARRIER: u32 = 0x06_E820;
        pub const CARRIER_LOOP: u32 = 0x06_E876;
        pub const CARRIER_ARC: u32 = 0x06_E88C;
        pub const CARRIER_ARC_LOOP: u32 = 0x06_E8A8;
        pub const CARRIER_LEAVE: u32 = 0x06_E932;
        pub const CARRIER_LEAVE_LOOP: u32 = 0x06_E948;
        pub const CARRIER_RIDER: u32 = 0x06_E966;
        pub const CARRIER_RIDER_LOOP: u32 = 0x06_E98E;
        pub const CARRIER_GONE: u32 = 0x06_E818;
    }
}

/// Route interpreter (`system::path_script`).
pub mod path_script {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const SUB_X: u32 = 0x26;
    pub const SUB_Y: u32 = 0x27;
    /// Heading (high byte of the word) and speed in pixels per frame.
    pub const ANGLE: u32 = 0x34;
    pub const SPEED: u32 = 0x36;
    pub const SCRIPT: u32 = 0x90;
    /// Distance covered in the stretch (long; the high word counts the waits)
    /// and its fraction byte.
    pub const DIST: u32 = 0x94;
    pub const DIST_FRAC: u32 = 0x96;
    /// Valid commands and fields they can write.
    pub const OPS: u8 = 11;
    pub const FIELDS: u16 = 0xA0;
}

/// Formation of flyers with route and pilot (`system::formation`).
pub mod formation {
    pub const FLAGS_12: u32 = 0x12;
    pub const FLAGS_12_ACTIVE: u8 = 1 << 1;
    pub const FLAGS_13: u32 = 0x13;
    pub const FLAGS_13_IDLE: u8 = 1 << 3;
    pub const FLAGS_13_CRUSHED: u8 = 1 << 1;
    pub const SPIN: u32 = 0x14;
    pub const TIMER_KIND: u32 = 0x1C;
    /// State: finished children (manager), "ready" (slot) or $FF = dead.
    pub const STATE: u32 = 0x20;
    pub const STATE_21: u32 = 0x21;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const SUB_X: u32 = 0x26;
    pub const SUB_Y: u32 = 0x27;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const GRAVITY: u32 = 0x2E;
    /// Palette brightness (two bytes that go together).
    pub const SHADE: [u32; 2] = [0x32, 0x33];
    pub const ANGLE: u32 = 0x34;
    pub const SPEED: u32 = 0x36;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const FACING: u32 = 0x3A;
    pub const HITBOX: u32 = 0x48;
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    pub const FLAGS_5A: u32 = 0x5A;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const DEPTH: u32 = 0x66;
    pub const TIMER: u32 = 0x70;
    pub const W72: u32 = 0x72;
    pub const W74: u32 = 0x74;
    pub const W76: u32 = 0x76;
    pub const KIND: u32 = 0x78;
    pub const TARGET: u32 = 0x7A;
    pub const POSE: u32 = 0x7E;
    pub const RIDER: u32 = 0x7F;
    pub const INDEX: u32 = 0x84;
    pub const CMDR_FACING: u32 = 0x86;
    /// Turn command left by the route (1 or 2).
    pub const TURN: u32 = 0x82;
    pub const SCRIPT: u32 = 0x90;
    pub const DIST: u32 = 0x94;
    pub const DIST_FRAC: u32 = 0x96;
    /// Manager: children left to create, in play and maximum, and the masks of
    /// used / occupied slots; depth by slot.
    pub const COUNT: u32 = 0x98;
    pub const LEFT: u32 = 0x99;
    pub const MAX_ACTIVE: u32 = 0x9A;
    pub const LEVEL: u32 = 0x9B;
    pub const Y_TABLE: u32 = 0x9C;
    pub const FLAGS_9F: u32 = 0x9F;
    pub const ACTIVE_N: u32 = 0x76;
    pub const USED: u32 = 0x77;
    pub const BUSY: u32 = 0x78;
    pub const SLOTS: u32 = 0x80;
    pub const SLOT_COUNT: u16 = 8;
    pub const FREE_SLOT: u16 = 0xFFFF;
    pub const PERIOD_IDLE: u32 = 0x72;
    pub const PERIOD_SPAWN: u32 = 0x74;
    /// Field `+$98` of the accompanying boss piece (Y offset).
    pub const PART_DY: u32 = 0x98;
    pub const DEAD: u8 = 0xFF;
    pub const FRAME_COUNTER: u32 = 0x10_6F28;

    // Saltadores iniciales.
    pub const JUMPER_GFX: u16 = 0x132;
    pub const JUMPER_TABLE: u32 = 0x2E_3EBC;
    pub const JUMPER_VX: u16 = 0xFD00;
    pub const JUMPER_SOUND: u16 = 0x10BA;
    pub const JUMPER_LEAP_SOUND: u16 = 0x10B9;
    pub const JUMPER_LEAP: (u16, i16) = (0x88, 0x400);
    pub const JUMPER_LEAP_AX: u16 = 0xFFE0;
    pub const JUMPER_TURN_X: i16 = 0xE0;
    pub const S_JUMPER: u32 = 0x2E_2FCA;
    pub const S_JUMPER_TURN: u32 = 0x2E_2FD6;
    // Flyer with a fixed route.
    pub const RUNNER_GFX: u16 = 0x133;
    pub const RUNNER_POS: u32 = 0x2B_EED0;
    pub const RUNNER_SCRIPTS: u32 = 0x2E_3D68;
    pub const RUNNER_PART_DY: u16 = 0xFFF0;
    // Slot manager.
    pub const T_PERIOD_IDLE: u32 = 0x2B_EA3E;
    pub const T_PERIOD_SPAWN: u32 = 0x2B_EAC0;
    pub const T_DEPTH: u32 = 0x2B_EB42;
    // Slot flyer.
    pub const FLYER_GFX: u16 = 0x48;
    pub const FLYER_TIMER: u16 = 9;
    pub const FLYER_HITBOX: u32 = 0x2E_3AA4;
    pub const FLYER_PART_DY: u16 = 0xFFE0;
    pub const FLYER_BOX: u32 = 0x2E_3C44;
    pub const S_FLYER_HIT: u32 = 0x2E_3566;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const PLACES_RIGHT: u32 = 0x2E_3D18;
    pub const PLACES_LEFT: u32 = 0x2E_3CF8;
    pub const PLACE_RIGHT_X: i16 = 0xD0;
    pub const PLACE_LEFT_X: i16 = 0x70;
    pub const SCRIPTS: u32 = 0x2E_3D38;
    pub const SPEEDS: u32 = 0x2E_3D50;
    pub const DEATHS: u32 = 0x2E_3DC0;
    /// Speed curve by heading (32 words).
    pub const BELL: u32 = 0x08_175E;
    // Shadow and lights.
    pub const S_SHADOW: u32 = 0x2E_35B8;
    pub const S_SHADOW_B: u32 = 0x2E_36B4;
    // Pilot.
    pub const CMDR_GFX: [u16; 3] = [0x49, 0x170, 0x171];
    pub const CMDR_TIMER: u16 = 6;
    pub const T_CMDR_SPEED: u32 = 0x2B_EF82;
    pub const S_CMDR: u32 = 0x2E_3916;
    pub const S_CMDR_JUMP: u32 = 0x2E_3922;
    pub const S_CMDR_FALL: u32 = 0x2E_394C;
    pub const CMDR_POSES: u32 = 0x2E_3D80;
    pub const CMDR_NEAR: i16 = 0x60;
    pub const CMDR_FAR_KIND: i16 = 3;
    pub const CMDR_FALL_ATTR: u16 = 0xD000;
    pub const CMDR_FALL_G: u16 = 0xFFB0;
    pub const CMDR_HITBOX: u32 = 0x2E_3AF8;
    pub const CMDR_ESCAPE_SOUND: u16 = 0x1022;
    pub const SPIN_FIELDS: u32 = 0x05_E81E;
    // Muertes.
    pub const FALL_VY: u16 = 0xFE00;
    pub const FALL_G: u16 = 0xFFB0;
    pub const S_FALL: u32 = 0x2E_305C;
    pub const S_ARC: [u32; 2] = [0x2E_30AE, 0x2E_330A];
    pub const TUMBLE: [u32; 2] = [0x2E_2D42, 0x2E_2D78];
    pub const TUMBLE_LOW: [u32; 2] = [0x2E_2E02, 0x2E_2E74];
    pub const TUMBLE_MID: [u32; 2] = [0x2E_2E3E, 0x2E_2EB0];
    pub const SKID: [u32; 2] = [0x2E_2DAE, 0x2E_2DD8];
    pub const SKID_G: u16 = 0xFFE0;
    pub const BOUNDS_X: (i16, i16) = (0x20, 0x120);
    pub const BOUNDS_Y: i16 = 0x200;
    pub const LOW_Y: i16 = 0x110;
    pub const SMOKE_ATTR: u16 = 0xFFFF;
    pub const SMOKE_Y: u16 = 0x120;
    pub const BIG_SMOKE_LEVEL: i8 = 2;
    pub const FLASH: u32 = 0x07_7FD6;
    pub const DEBRIS_A: u32 = 0x2E_3C54;
    pub const DEBRIS_B: u32 = 0x2E_3C66;
    pub const ENGINE_SOUND: u16 = 0x10BA;
    pub const CRASH_SOUND: u16 = 0x1023;
    // Trozos.
    pub const S_SHARD: [u32; 3] = [0x2E_3990, 0x2E_39EC, 0x2E_3A48];
    pub const SHARD_ATTR: u16 = 0xC000;
    pub const SHARD_GFX: u16 = 0x48;
    /// Pieces of the vehicle (`$08140C`…`$081454`): script and graphics.
    pub const PIECE_SCRIPTS: [u32; 5] = [0x2D_E3C4, 0x2D_E34E, 0x2D_E43A, 0x2D_E5F4, 0x2D_E66A];
    pub const PIECE_GFX: [u16; 5] = [0xA, 0xA, 0xA, 0xB, 0xB];
    pub const SHARD_SPEED: u16 = 0x400;
    pub const SHARD_MAX_VY: i16 = 0xC00;
    pub const SHARD_G: u16 = 0xFFE0;
    pub const SHARD_BOX: u32 = 0x2E_3C4C;
    /// Scripts picked by the calls of the route.
    pub const S_CALL: [u32; 5] = [0x2E_2FF6, 0x2E_300A, 0x2E_303A, 0x2E_305C, 0x2E_308C];
    pub const S_CALL_RIDER: [[u32; 2]; 2] = [[0x2E_30AE, 0x2E_31DC], [0x2E_330A, 0x2E_3438]];
    pub const CALL_G: u16 = 0x40;

    /// Routines (tasks and loops) of the original.
    pub mod h {
        pub const MGR_WAIT: u32 = 0x08_00FC;
        pub const JUMPER: u32 = 0x08_0110;
        pub const JUMPER_LOOP: u32 = 0x08_01BA;
        pub const JUMPER_TURN: u32 = 0x08_01EE;
        pub const JUMPER_TURN_LOOP: u32 = 0x08_0200;
        pub const JUMPER_LEAP: u32 = 0x08_022E;
        pub const JUMPER_LEAP_LOOP: u32 = 0x08_0266;
        pub const RUNNER: u32 = 0x08_02E0;
        pub const RUNNER_RUN: u32 = 0x08_0382;
        pub const RUNNER_LOOP: u32 = 0x08_03A0;
        pub const NOTIFY: u32 = 0x08_03D2;
        pub const SLOTS: u32 = 0x08_03E8;
        pub const SLOTS_LOOP: u32 = 0x08_0454;
        pub const SLOTS_IDLE: u32 = 0x08_0508;
        pub const FLYER: u32 = 0x08_0540;
        pub const FLYER_WAIT: u32 = 0x08_05A4;
        pub const FLYER_RUN: u32 = 0x08_05EE;
        pub const FLYER_LOOP: u32 = 0x08_0608;
        pub const CMDR: u32 = 0x08_067E;
        pub const CMDR_LOOP: u32 = 0x08_06CA;
        pub const CMDR_JUMP: u32 = 0x08_0736;
        pub const CMDR_JUMP_LOOP: u32 = 0x08_0784;
        pub const CMDR_FALL: u32 = 0x08_07AC;
        pub const CMDR_FALL_LOOP: u32 = 0x08_07FA;
        pub const SHADOW: u32 = 0x08_0996;
        pub const SHADOW_LOOP: u32 = 0x08_09B2;
        pub const LIGHT: u32 = 0x08_09CC;
        pub const LIGHT_LOOP: u32 = 0x08_09F4;
        pub const LIGHT_B: u32 = 0x08_0A40;
        pub const LIGHT_B_LOOP: u32 = 0x08_0A5C;
        pub const FALL_LOOP: u32 = 0x08_0B60;
        pub const FALL_MOVE: u32 = 0x08_0B86;
        pub const TUMBLE_LOOP: u32 = 0x08_0C68;
        pub const SKID_LOOP: u32 = 0x08_0D0E;
        pub const SKID_BRAKE: u32 = 0x08_0D92;
        pub const ARC_LOOP: u32 = 0x08_0EAA;
        pub const WRECK: u32 = 0x08_0F32;
        pub const WRECK_LOW: u32 = 0x08_0F3C;
        pub const GIBS: u32 = 0x08_1018;
        pub const PATH_DONE: u32 = 0x08_1196;
        pub const CRASH: u32 = 0x08_11CC;
        pub const LEFT_VIEW: u32 = 0x08_11E4;
        pub const FINISH: u32 = 0x08_1214;
        /// Trozos (`spawner::shard`).
        pub const GIB: [u32; 4] = [0x08_121C, 0x08_123C, 0x08_1260, 0x08_1284];
        pub const SHARD: [u32; 3] = [0x08_134C, 0x08_135C, 0x08_136C];
        pub const SHARD_AIMED: [u32; 3] = [0x08_139C, 0x08_13AC, 0x08_13DC];
        pub const SHARD_LOOP: u32 = 0x08_15E8;
        pub const CMDR_ESCAPE: u32 = 0x08_166E;
        pub const CMDR_CRUSHED: u32 = 0x08_1678;
        pub const BOSS_PART: u32 = 0x07_23DA;
        pub const BIG_SMOKE: u32 = 0x07_8908;
        pub const SMOKE_RING: u32 = 0x07_8890;
    }
}

/// Gate and airship of mission 5 (`system::airship`).
pub mod airship {
    pub const FLAGS_12: u32 = 0x12;
    pub const FLAGS_13: u32 = 0x13;
    pub const STATE: u32 = 0x20;
    pub const OPENED: u32 = 0x21;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const SPIN: u32 = 0x3B;
    pub const HITBOX: u32 = 0x48;
    pub const DEPTH: u32 = 0x66;
    pub const TIMER: u32 = 0x70;
    /// Gate: camera X at which it acts and POWs left.
    pub const TRIGGER_X: u32 = 0x72;
    pub const POWS: u32 = 0x76;
    /// Offset from the parent (x, y, attributes) and frame.
    pub const OFFSET: [u32; 3] = [0x80, 0x82, 0x84];
    pub const FRAME_K: u32 = 0x86;

    pub const CAMERA_X: u32 = 0x10_6F50;
    pub const CAMERA_Y: u32 = 0x10_6F54;
    /// Push of the camera: active and offset (16.16) and its pair.
    pub const PUSH: u32 = 0x10_6F5E;
    pub const PUSH_OFFSET: u32 = 0x10_6F60;
    pub const PUSH_OFFSET_B: u32 = 0x10_6F64;
    pub const SCENE_LOADED: u32 = 0x10_6ED3;
    pub const LEVEL: u32 = 0x10_E39C;
    pub const FRAME_COUNTER: u32 = 0x10_6F28;

    pub const T_POWS: u32 = 0x2B_A596;
    pub const GATE_X: [u16; 2] = [0xEC0, 0x1000];
    pub const GATE_LEVEL_X: i16 = 0xE20;
    pub const GATE_LEVEL: u8 = 4;
    pub const GATE_SOUND: u16 = 0x1032;
    pub const PUSH_STEP: u32 = 0x8000;
    pub const PUSH_MAX: u32 = 0x6_0000;
    pub const PUSH_BACK: u32 = 0x2000;
    /// Layer tied again when the camera arrives.
    pub const LAYER_CAM: u32 = 0x10_6F6C;
    pub const LAYER_PATH: u32 = 0x2C_84BA;
    pub const LAYER_LONG78: u32 = 0x78;
    pub const LAYER_SRC: u32 = 0x20_A000;
    pub const LAYER_DX: u16 = 0xFEC0;
    pub const LAYER_DY: u16 = 0x30u16.wrapping_add(0xFFC0);
    pub const LAYER_TILE: u8 = 0xF;
    pub const WRAP: u16 = 0x140;

    pub const SHIP_POS: (u16, u16) = (0xF00, 0xF8);
    pub const SHIP_DX: u16 = 0x130;
    pub const SHIP_MIN_X: i16 = 0x30;
    pub const PART_X: [u16; 3] = [0, 0x70, 0xE0];
    pub const GFX: u16 = 0x1B7;
    pub const PART_DEPTH: u16 = 0x7FFF;
    pub const PART_HITBOX: u32 = 0x2C_8466;
    pub const S_PART: u32 = 0x2C_8536;
    pub const S_PART_HOLD: u32 = 0x2C_8542;
    pub const S_PART_SWAY: u32 = 0x2C_85A2;
    pub const HOLD_TIME: u16 = 0x96;
    pub const S_LIGHT: [u32; 2] = [0x2C_8506, 0x2C_8512];
    pub const S_HULL: u32 = 0x2C_84FA;
    pub const S_NOSE: u32 = 0x2C_84EE;
    pub const NOSE_X: i16 = 0x180;
    pub const NOSE_CELLS: u32 = 0x2C_84C2;
    pub const S_HATCH: u32 = 0x2C_85E0;
    pub const HATCH_OPEN: u32 = 0x2C_8626;
    pub const HATCH_CLOSE: u32 = 0x2C_8686;
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    pub const HATCH_SOUND: u16 = 0x10A8;
    pub const HATCH_DY: [u16; 2] = [8, 0x28];
    pub const HATCH_GONE: i16 = -8;
    pub const EDGE_X: i16 = 0x1A0;
    /// Platforms: (dx, dy, width).
    pub const DECK_A: (u16, u16, u16) = (0x20, 0x1F, 0x40);
    pub const DECK_B: (u16, u16, u16) = (0x38, 0x1F, 0x70);
    pub const DECK_C: (u16, u16, u16) = (0x38, 0x1E, 0x140);
    pub const DECK_A_ATTR: u16 = 0x4000;

    pub mod h {
        pub const GATE_LOOP: u32 = 0x06_82EC;
        pub const GATE_WAIT: u32 = 0x06_8310;
        pub const GATE_WAIT_LOOP: u32 = 0x06_8324;
        pub const GATE_BEGIN: u32 = 0x06_8346;
        pub const GATE_PUSH: u32 = 0x06_837A;
        pub const GATE_HOLD: u32 = 0x06_839E;
        pub const GATE_HOLD_LOOP: u32 = 0x06_83AE;
        pub const GATE_RELEASE_LOOP: u32 = 0x06_83BA;
        pub const SHIP_LOOP: u32 = 0x06_8482;
        pub const NOSE: u32 = 0x06_875E;
        pub const PART: u32 = 0x06_84B4;
        pub const PART_IDLE: u32 = 0x06_850E;
        pub const PART_IDLE_LOOP: u32 = 0x06_8524;
        pub const PART_HOLD: u32 = 0x06_857E;
        pub const PART_HOLD_LOOP: u32 = 0x06_8596;
        pub const PART_OPEN: u32 = 0x06_85D8;
        pub const PART_OPEN_LOOP: u32 = 0x06_85E4;
        pub const PART_SWAY: u32 = 0x06_8622;
        pub const PART_SWAY_LOOP: u32 = 0x06_8634;
        pub const PART_CLOSE: u32 = 0x06_8684;
        pub const PART_CLOSE_LOOP: u32 = 0x06_8690;
        pub const LIGHT: u32 = 0x06_86CE;
        pub const LIGHT_BLINK: u32 = 0x06_86E6;
        pub const LIGHT_LOOP: u32 = 0x06_86F8;
        pub const LIGHT_ON_LOOP: u32 = 0x06_8712;
        pub const HULL: u32 = 0x06_872A;
        pub const HULL_LOOP: u32 = 0x06_8754;
        pub const NOSE_LOOP: u32 = 0x06_8788;
        pub const NOSE_FOLLOW: u32 = 0x06_87AA;
        pub const HATCH: u32 = 0x06_87B4;
        pub const HATCH_CLOSED: u32 = 0x06_87C8;
        pub const HATCH_CLOSED_LOOP: u32 = 0x06_87E0;
        pub const HATCH_OPEN: u32 = 0x06_8804;
        pub const HATCH_OPEN_LOOP: u32 = 0x06_8820;
        pub const HATCH_ANIM: u32 = 0x06_8844;
        pub const HATCH_ANIM_LOOP: u32 = 0x06_8880;
        pub const HATCH_CLOSE: u32 = 0x06_88A4;
        pub const HATCH_CLOSE_LOOP: u32 = 0x06_88CA;
        pub const HATCH_FINAL: u32 = 0x06_88F8;
        pub const HATCH_FINAL_LOOP: u32 = 0x06_891E;
        pub const GONE: u32 = 0x06_895C;
    }
}

/// Flying squad (`asm/pow/results_squadleader_03daa8.s`, from
/// `SquadLeader_Spawn_0403e4`, and `asm/enemies/squad/member_states_040f00.s`,
/// `children_handlers_041408.s`, `wave_motion_041c1a.s`): the leader, its eight
/// members and the movement they share.
pub mod flying_squad {
    // --- Fields of the leader ---------------------------------------------
    /// Type of the timer (`+$1C`, `slug::add_timer`).
    pub const TIMER_KIND: u32 = 0x1C;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const DRAG: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const SHADE: [u32; 2] = [0x32, 0x33];
    pub const ANGLE: u32 = 0x34;
    /// Speed (`Squad_SinCosVelocity`) or turning step.
    pub const SPEED: u32 = 0x36;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const INVULNERABLE: u32 = 0x45;
    pub const BOX: u32 = 0x48;
    pub const FLAGS_12: u32 = 0x12;
    pub const FLAGS_13: u32 = 0x13;
    /// Bit 7: the leader is in a special phase (the members copy it to their
    /// bit 0).
    pub const FLAGS_5A: u32 = 0x5A;
    pub const SAVED_X: u32 = 0x5C;
    pub const HP: u32 = 0x66;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const TIMER: u32 = 0x70;
    pub const PERIOD: u32 = 0x72;
    pub const SWOOP_RATE: u32 = 0x74;
    /// Task fields: frames per step, count, accumulated level and step.
    pub const HEADING: u32 = 0x76;
    pub const HEADING_TARGET: u32 = 0x78;
    pub const BOB_PHASE: u32 = 0x7A;
    pub const COUNT: u32 = 0x7B;
    /// `$FF`: already damaged (uses the tables of the second column).
    pub const MIRROR: u32 = 0x7C;
    pub const AIMED: u32 = 0x7D;
    pub const CYCLE: u32 = 0x7E;
    /// Command slots of the eight members (`+$80`…`+$87`).
    pub const SLOTS: u32 = 0x80;
    pub const SLOT_COUNT: u32 = 8;
    /// Formation slot (`+$89`, index of `FORMATION`).
    pub const FORMATION_SLOT: u32 = 0x89;
    pub const TARGET_X: u32 = 0x8A;
    pub const TARGET_Y: u32 = 0x8C;
    /// Offset of the sway on this frame (added by the members).
    pub const BOB: u32 = 0x8E;
    pub const REGROUP_TIME: u32 = 0x90;
    pub const PATH: u32 = 0x90;
    pub const PATH_PHASE: u32 = 0x94;
    pub const PATH_STEP: u32 = 0x96;
    pub const HEARTBEAT: u32 = 0x92;
    pub const ORBIT_SELECT: u32 = 0x9A;
    pub const TARGET: u32 = 0x9C;
    /// Arrival bits of the members (`+$21`).
    pub const ARRIVED: u32 = 0x21;
    pub const OWNER: u32 = 0x0C;
    pub const CHILD_98: u32 = 0x98;

    // --- Fields of the member ---------------------------------------------
    /// Current command and the last one seen (`+$80`, `+$81`).
    pub const ORDER: u32 = 0x80;
    pub const ORDER_SEEN: u32 = 0x81;
    /// Offsets from the leader (x, y, attribute) and index.
    pub const OFFSET_X: u32 = 0x82;
    pub const OFFSET_Y: u32 = 0x83;
    pub const OFFSET_ATTR: u32 = 0x84;
    pub const MEMBER: u32 = 0x85;
    /// "Arrival already published" mark (0 / `$FF`).
    pub const LATCH: u32 = 0x86;
    pub const HITS: u32 = 0x87;
    pub const ORBIT_TIMEOUT: u32 = 0x88;

    // --- Valores ---------------------------------------------------------
    pub const NIL: u32 = 0xFFFF_FFFF;
    pub const ORDER_IDLE: u8 = 0x80;
    pub const ORDER_HOLD: u8 = 0x83;
    pub const ORDER_DIE: u8 = 0x8A;
    pub const MIRRORED: u8 = 0xFF;
    pub const LAYER_KEEP: u16 = 0xFFE3;
    pub const GONE_ATTR: u16 = 0x4000;
    pub const CHILD_ATTR: u16 = 0xD000;
    pub const SHARD_ATTR: u16 = 0xC000;

    // --- Leader: setup, entrance and exit ----------------------------------
    pub const GFX: u16 = 0x9A;
    pub const KIND: u16 = 0x13;
    pub const LAYER: u16 = 0x14;
    pub const HP_TABLE: u32 = 0x2B_B7B6;
    /// The piece hanging from it (`FinalBoss_LimbPart_Init_0723d2`).
    pub const PART: u32 = 0x07_23D2;
    pub const SCRIPT: u32 = 0x28_63E8;
    pub const SPAWN_WAIT: u16 = 0x3C;
    pub const ENTER_SOUND: u16 = 0x10A2;
    pub const ENTER_ANGLE: u16 = 0xC000;
    pub const ENTER_SPEED: u16 = 0x200;
    pub const ENTER_POS: (u16, u16) = (0x160, 0x160);
    pub const ENTER_TARGET: (u16, u16) = (0xF0, 0x180);
    pub const ENTER_NEAR: u16 = 0x14;
    pub const TURN_SPEED: u16 = 0x200;
    pub const TURN_STEP: u16 = 0xFFE0;
    pub const HOVER_SPEED: u16 = 0x100;
    pub const HOVER_TIME: u16 = 0x2D;
    pub const HOVER_X: u16 = 0x110;
    pub const HOVER_FLIP: u16 = 0x10;
    pub const HOVER_BOX: u32 = 0x28_5D16;

    // --- Leader: tables by difficulty (normal, damaged) --------------------
    pub const FORMATION_TIME: [u32; 2] = [0x2B_B8BA, 0x2B_B93C];
    /// Health below which it is marked as damaged.
    pub const HURT_HP: u32 = 0x2B_B838;
    pub const SWOOP_TABLE: [u32; 2] = [0x2B_B9BE, 0x2B_BA40];
    pub const ATTACK_TIME: [u32; 2] = [0x2B_BAC2, 0x2B_BB44];
    pub const ATTACK_PERIOD: [u32; 2] = [0x2B_BDCE, 0x2B_BE50];
    pub const ATTACK_COUNT: [u32; 2] = [0x2B_BCCA, 0x2B_BD4C];
    pub const REGROUP_TABLE: [u32; 2] = [0x2B_BED2, 0x2B_BF54];
    /// Pairs (time, speed) of the regrouping.
    pub const REGROUP_PAIRS: u32 = 0x2B_BFD6;
    pub const REFORM_STATE: [u32; 2] = [0x2B_CA3E, 0x2B_CAC0];
    pub const CIRCLE_COUNT: [u32; 2] = [0x2B_C0FA, 0x2B_C17C];
    pub const CIRCLE_PERIOD: [u32; 2] = [0x2B_C322, 0x2B_C3A4];
    /// Attack state by where the target is (above, further above, far in X,
    /// overhead).
    pub const STATE_HIGH: [u32; 2] = [0x2B_C62E, 0x2B_C6B0];
    pub const STATE_HIGHER: [u32; 2] = [0x2B_C732, 0x2B_C7B4];
    pub const STATE_APPROACH: [u32; 2] = [0x2B_C836, 0x2B_C8B8];
    pub const STATE_ARRIVE: [u32; 2] = [0x2B_C93A, 0x2B_C9BC];

    // --- Leader: movement ----------------------------------------------------
    /// Six attack states (`Squad_StateDispatch_041E4E`).
    pub const STATES: u32 = 0x28_633C;
    pub const STATE_COUNT: u16 = 6;
    /// Formation points (world x, y) by slot.
    pub const FORMATION: u32 = 0x28_6124;
    pub const FORMATION_Y_BIAS: u16 = 0x280;
    pub const FORMATION_X_MAX: u16 = 0x110;
    pub const TURN_RATES: u32 = 0x28_6154;
    pub const STEER_NEAR_DY: u16 = 0x20;
    pub const SIN: u32 = 0x2C_072C;
    pub const SWOOP_ANGLE: u16 = 0xC000;
    pub const SWOOP_NEAR: u16 = 0x20;
    pub const SWOOP_BACK_NEAR: u16 = 4;
    pub const DIVE_TARGET: (u16, u16) = (0x100, 0x190);
    pub const DIVE_TURN_TARGET: (u16, u16) = (0x120, 0x200);
    pub const DIVE_LIMIT: u16 = 0x200;
    pub const DIVE_STEP: u16 = 0x20;
    pub const REGROUP_SPLIT: u16 = 0x12;
    pub const REGROUP_LEFT: u16 = 0xFFE2;
    pub const REFORM_X: u16 = 0x160;
    pub const REFORM_TIME: u16 = 0x3C;
    pub const REFORM_SETTLE: u16 = 0x1E;
    pub const CHASE_GAP: u16 = 0x20;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    /// It can only fall between these screen X.
    pub const DIE_X: (u16, u16) = (0x90, 0x120);

    // --- Leader: death and return -------------------------------------------
    pub const BOSS_FLAG: u32 = 0x10_6ED3;
    pub const BOSS_FLAG_2: u32 = 0x10_6ED2;
    pub const MUSIC: [u32; 2] = [0x10_A2D0, 0x10_A2D1];
    pub const MUSIC_AFTER: u8 = 4;
    pub const SWOOP_CHILD: u32 = 0x04_1408;
    pub const DIE_CHILD: u32 = 0x04_1586;
    pub const SHARDS: [u32; 4] = [0x08_121C, 0x08_123C, 0x08_1260, 0x08_1284];
    pub const DEATH_TIME: u16 = 0x1E;
    pub const DEATH_MARGINS: u32 = 0x28_6102;
    pub const DEATH_VEL: (u16, u16) = (0xC0, 0xFFC0);
    pub const DEATH_SOUND: u16 = 0x1032;
    pub const DEATH_SMOKE: u32 = 0x28_6112;
    pub const DEATH_X: u16 = 0x120;
    pub const BOOM_SOUND: u16 = 0x1033;
    pub const BOOM: u32 = 0x07_7FD6;
    pub const RESPAWN_SPEED: u16 = 0x400;
    pub const RESPAWN_POS: (u16, u16) = (0x180, 0x1E0);
    pub const RESPAWN_PATH: u32 = 0x28_8382;
    pub const ORDER88_TIME: u16 = 0xF;

    // --- Commands published by the leader ------------------------------------
    pub const SLOT_ENTER: (u32, u8) = (0x81, 2);
    pub const SLOT_ENTER_B: (u32, u8) = (0x84, 8);

    // --- Miembros --------------------------------------------------------
    pub const MEMBER_HANDLER: u32 = 0x04_0F00;
    /// Offsets and attribute of each member (4 bytes per member).
    pub const MEMBER_SETUP: u32 = 0x28_615C;
    pub const MEMBER_GFX: u32 = 0x28_617C;
    pub const MEMBER_KIND: u16 = 0x13;
    pub const MEMBER_SCRIPTS: u32 = 0x28_635C;
    /// Script by command (`+$80` & 15) and routine by command (bit 7).
    pub const ORDER_SCRIPTS: u32 = 0x28_637C;
    pub const ORDER_HANDLERS: u32 = 0x28_63BC;
    pub const ON_STATE: u32 = 0x04_0F82;
    pub const STATE_B: u32 = 0x04_0FB0;
    pub const HOLD: u32 = 0x04_10C4;
    pub const RECOIL: u32 = 0x04_12BC;
    pub const ALIGN_B_KEEP: u32 = 0x04_132E;
    pub const KILL_AND_FINISH: u32 = 0x04_0EF2;
    pub const IDLE_COUNT: [u32; 2] = [0x2B_C426, 0x2B_C4A8];
    pub const IDLE_PERIOD: [u32; 2] = [0x2B_C52A, 0x2B_C5AC];
    pub const IDLE_SCRIPT: u32 = 0x28_6738;
    pub const TIRED_SCRIPT: u32 = 0x28_6E24;
    pub const TIRED_CYCLES: u16 = 0xA;
    pub const WAIT_SCRIPT: u32 = 0x28_6F74;
    pub const WAIT_SCRIPT_B: u32 = 0x28_6F7A;
    pub const RECOIL_SCRIPT: u32 = 0x28_72A2;
    pub const POSE_SCRIPTS: u32 = 0x28_618C;
    pub const POSE_SCRIPTS_B: u32 = 0x28_61A4;
    pub const POSE_MAX: u16 = 5;
    pub const AIM_BIAS: u16 = 0x20;
    pub const AIM_POSE: u16 = 0xA;
    pub const ALIGN_POSE: u16 = 2;
    pub const ALIGN_POSE_B: u16 = 8;
    pub const HIT_INVULNERABLE: u8 = 0x1E;
    pub const POSE_INVULNERABLE: u8 = 2;

    // --- Children of the squad
    // ------------------------------------------------
    pub const SWOOP_LAYER: u16 = 0x18;
    pub const SWOOP_VEL: (u16, u16) = (0xFC00, 0x100);
    pub const SWOOP_DRAG: u16 = 0x20;
    pub const SWOOP_GRAVITY: u16 = 0xFFD8;
    pub const SWOOP_GFX: u16 = 0x98;
    pub const SWOOP_SCRIPT: u32 = 0x28_72E4;
    pub const SWOOP_DRAG_END: u16 = 0xFF80;
    pub const FLIP: u32 = 0x04_148A;
    pub const FLIP_GROUND: u32 = 0x04_1508;
    pub const FLIP_OFFSET: (u16, u16) = (0xFFE0, 0xFFF8);
    pub const FLIP_VEL_Y: u16 = 0x21C;
    pub const FLIP_GRAVITY: u16 = 0xFFDC;
    pub const FLIP_SCRIPT: u32 = 0x28_732C;
    pub const FLIP_BOX: u32 = 0x28_5DBE;
    pub const GROUND_SCRIPT: u32 = 0x28_735E;
    pub const FLIP_HIT_SOUND: u16 = 0x103F;
    pub const FLIP_HIT_SCRIPT: u32 = 0x28_7372;
    pub const TOUCHDOWN: u32 = 0x04_155A;
    pub const TOUCHDOWN_LOOP: u32 = 0x04_1566;
    pub const TOUCHDOWN_END: u32 = 0x04_157E;
    pub const DIE_LAYER: u16 = 0x1C;
    pub const DROP_SCRIPT: u32 = 0x28_760C;
    pub const DROP_ORIGIN: (u16, u16) = (0xF80, 0x560 - 0x280);
    pub const DROP_GFX: u16 = 0x193;
    pub const DROP_LOOP: u32 = 0x04_181C;
    pub const ZIGZAG_PATTERNS: u32 = 0x28_61F8;
    pub const ZIGZAG_GFX: u16 = 0x9B;
    pub const ZIGZAG_SCRIPT: u32 = 0x28_7684;
    pub const ZIGZAG_LOOP: u32 = 0x04_18C2;
    pub const ZIGZAG_ALWAYS: u16 = 8;
    pub const ZIGZAG_END: u16 = 0xF;
    pub const GLIDE_GFX: u16 = 0x99;
    pub const GLIDE_KIND: u16 = 0x15;
    pub const GLIDE_VEL_Y: u16 = 0xFE00;
    pub const GLIDE_GRAVITY: u16 = 0xFFC0;
    pub const GLIDE_HP: u32 = 0x2B_BFF6;
    pub const GLIDE_SCRIPT: u32 = 0x28_76AE;
    pub const GLIDE_LOOP: u32 = 0x04_1964;
    pub const GLIDE_DEATH: u32 = 0x04_19BE;
    pub const CRY: u16 = 0x1022;
    pub const TRIO_A_GFX: u16 = 0xB3;
    pub const TRIO_A_SCRIPT: u32 = 0x28_7708;
    pub const TRIO_B_SPEED: u16 = 0x200;
    pub const TRIO_B_GFX: u16 = 0x9C;
    pub const TRIO_B_SCRIPT: u32 = 0x28_77AA;
    pub const TRIO_B_PATHS: u32 = 0x28_632C;
    pub const TRIO_B_LOOP: u32 = 0x04_1A5C;
    pub const TRIO_MARGINS: u32 = 0x28_610A;
    pub const ORBIT: u32 = 0x04_1AB4;
    pub const ORBIT_LOOP: u32 = 0x04_1B30;
    pub const ORBIT_DEATH: u32 = 0x04_1BB8;
    pub const ORBIT_PHASE: u16 = 0x80;
    pub const ORBIT_HP: u32 = 0x2B_C078;
    pub const ORBIT_INDEX: [u32; 2] = [0x2B_C1FE, 0x2B_C280];
    /// Pairs (amplitude, period) of the orbit.
    pub const ORBIT_TABLE: u32 = 0x2B_C302;
    pub const ORBIT_TIMEOUT_MAX: u16 = 0xB4;
    pub const ORBIT_SCRIPT: u32 = 0x28_7B1C;
    pub const DESPAWN: u32 = 0x04_15A2;
    pub const PAIR_A_INSTALL: u32 = 0x04_15F2;
    // --- Handlers of the squad (entry points)
    // ----------------------------------
    pub const SPAWN_WAIT_LOOP: u32 = 0x04_0486;
    pub const ENTER: u32 = 0x04_049C;
    pub const ENTER_LOOP: u32 = 0x04_04D0;
    pub const TURN: u32 = 0x04_04EE;
    pub const TURN_LOOP: u32 = 0x04_04FA;
    pub const HOVER: u32 = 0x04_052C;
    pub const HOVER_LOOP: u32 = 0x04_0546;
    pub const FORMATION_STATE: u32 = 0x04_05B2;
    pub const FORMATION_LOOP: u32 = 0x04_05E0;
    pub const SWOOP_IN_LOOP: u32 = 0x04_067E;
    pub const SWOOP: u32 = 0x04_06B4;
    pub const SWOOP_LOOP: u32 = 0x04_06BA;
    pub const PICK_ATTACK: u32 = 0x04_06FE;
    pub const ATTACK_LOOP: u32 = 0x04_0782;
    pub const DIVE: u32 = 0x04_07B6;
    pub const DIVE_LOOP: u32 = 0x04_07D4;
    pub const DROP_LOOP_LEADER: u32 = 0x04_0820;
    pub const DIVE_TURN: u32 = 0x04_083E;
    pub const DIVE_TURN_LOOP: u32 = 0x04_0856;
    pub const REGROUP: u32 = 0x04_0886;
    pub const REGROUP_LOOP: u32 = 0x04_08D0;
    pub const REFORM: u32 = 0x04_0926;
    pub const REFORM_WAIT: u32 = 0x04_094A;
    pub const REFORM_LOOP: u32 = 0x04_095E;
    pub const CHASE_LOOP: u32 = 0x04_09BE;
    pub const ORDER86: u32 = 0x04_09FC;
    pub const ORDER86_LOOP: u32 = 0x04_0A0C;
    pub const ORDER84: u32 = 0x04_0A2A;
    pub const CIRCLE_WAIT_LOOP: u32 = 0x04_0A48;
    pub const PICK_ORDER: u32 = 0x04_0A66;
    pub const CIRCLE: u32 = 0x04_0AA6;
    pub const CIRCLE_LOOP: u32 = 0x04_0AC6;
    pub const CIRCLE_END_LOOP: u32 = 0x04_0AF4;
    pub const GUARD_LOOP: u32 = 0x04_0B22;
    pub const GUARD_END: u32 = 0x04_0B40;
    pub const GUARD_END_LOOP: u32 = 0x04_0B50;
    pub const DEATH: u32 = 0x04_0BE6;
    pub const DEATH_LOOP: u32 = 0x04_0C9C;
    pub const DEATH_FALL: u32 = 0x04_0CC2;
    pub const DEATH_DONE: u32 = 0x04_0D18;
    pub const RESPAWN_LOOP: u32 = 0x04_0DF8;
    pub const RESPAWN_WAIT: u32 = 0x04_0E0E;
    pub const RESPAWN_WAIT_LOOP: u32 = 0x04_0E2A;
    pub const ORDER88: u32 = 0x04_0E54;
    pub const ORDER88_LOOP: u32 = 0x04_0E6A;
    pub const ORDER88_TAIL: u32 = 0x04_0E92;
    pub const MEMBER_LOOP: u32 = 0x04_0F5C;
    pub const IDLE_LOOP: u32 = 0x04_1054;
    pub const HOLD_LOOP: u32 = 0x04_10DC;
    pub const AIM_LOOP: u32 = 0x04_111E;
    pub const ALIGN_LOOP: u32 = 0x04_11BC;
    pub const POSE_LOOP: u32 = 0x04_123E;
    pub const ACK_LOOP: u32 = 0x04_1296;
    pub const RECOIL_LOOP: u32 = 0x04_12D4;
    pub const ALIGN_B_LOOP: u32 = 0x04_1356;
    pub const POSE_B_LOOP: u32 = 0x04_13D0;
    pub const SWOOP_CHILD_LOOP: u32 = 0x04_1456;
    pub const FLIP_LOOP: u32 = 0x04_14DE;
}

/// Turret vehicle (`system::turret_car`).
pub mod turret_car {
    // --- Fields shared with the children -----------------------------------
    /// `$44` = live base (follows its parent), `$88` = "boss" variant.
    pub const KIND: u32 = 0x20;
    pub const KIND_BASE: u8 = 0x44;
    pub const KIND_BOSS: u8 = 0x88;
    /// `$FF` = destroyed (set by the body); in the "boss" parent, a count.
    pub const WRECKED: u32 = 0x21;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_Y: u32 = 0x2E;
    pub const SHADE: [u32; 2] = [0x32, 0x33];
    /// Attribute of the hit boxes of the tracks (`+$5C`).
    pub const ANGLE: u32 = 0x34;
    pub const SPEED: u32 = 0x36;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const ATTACKS: u32 = 0x4C;
    pub const HP: u32 = 0x66;
    pub const FLAGS_13: u32 = 0x13;
    pub const TIMER: u32 = 0x70;
    /// The shell stores its view box here (long).
    pub const SHELL_BOX: u32 = 0x70;
    pub const FIRE_TIMER: u32 = 0x72;
    /// Driver: `$80` = running, `$FF` = has fled.
    pub const DRIVER: u32 = 0x75;
    pub const TURN: u32 = 0x76;
    pub const TARGET_ANGLE: u32 = 0x78;
    pub const LOW: u32 = 0x7A;
    pub const RECOIL: u32 = 0x7B;
    pub const BODY_DEAD: u32 = 0x7C;
    pub const CANNON: u32 = 0x7D;
    pub const RECOIL_TIME: u32 = 0x7E;
    pub const IDLE_DONE: u32 = 0x80;
    /// Angle history of the cannon (`+$88` the latest, `+$97` the oldest).
    pub const HISTORY: u32 = 0x88;
    pub const HISTORY_LAST: u32 = 0x97;
    pub const FAST: u32 = 0x98;
    pub const OWNER: u32 = 0x0C;

    // --- Valores ---------------------------------------------------------
    pub const GFX: u16 = 0xE;
    pub const ATTR_INIT: u16 = 0x8000;
    pub const SPAWN_X: u16 = 0x140;
    pub const IDLE_ANGLES: (u16, u16) = (0x1F, 0x11);
    pub const IDLE_SCRIPT: u32 = 0x29_0F6E;
    pub const DRIVE_SCRIPT: u32 = 0x29_0F0E;
    pub const STEP_MASK: (u16, u16) = (7, 1);
    pub const BASE_OFFSET: (u16, u16) = (0x23, 0x2D);
    pub const FIRE_TABLE: u32 = 0x2B_791E;
    pub const SPRITE_BY_ANGLE: u32 = 0x29_41C4;
    pub const RECOIL_FRAMES: u16 = 0x32;
    pub const RECOIL_SCRIPT: u32 = 0x29_BFC4;
    pub const OFFSET_A: u32 = 0x29_40C4;
    pub const OFFSET_B: u32 = 0x29_4144;
    pub const MUZZLE: u32 = 0x29_4044;
    pub const OFFWORLD_A: u32 = 0x29_3FD4;
    pub const OFFWORLD_B: u32 = 0x29_3FDE;
    pub const HIT_SOUNDS: u32 = 0x05_E766;

    pub const BODY_GFX: u16 = 0x22;
    pub const BODY_HP: u16 = 0xC;
    pub const BODY_HP_TABLE: u32 = 0x2B_7798;
    pub const BODY_SCRIPT: u32 = 0x29_12D6;
    pub const BODY_RECOIL_SCRIPT: u32 = 0x29_1526;
    pub const BODY_DEATH_SOUND: u16 = 0x1023;
    pub const BODY_DEBRIS: [u32; 2] = [0x29_3EB4, 0x29_3EC6];
    pub const BOSS_BLIT: u32 = 0x29_5682;

    pub const DRIVER_GFX: u16 = 0x23;
    pub const DRIVER_HP: u32 = 0x2B_789C;
    pub const DRIVER_ATTACKS: u32 = 0x29_3ED8;
    pub const DRIVER_SCRIPT: u32 = 0x29_276A;
    pub const PANIC_TIME: u16 = 0x12C;
    pub const PANIC_SCRIPT: u32 = 0x29_2A48;
    pub const FLEE_SOUND: u16 = 0x10A3;
    pub const FLEE_SCRIPT: u32 = 0x29_2C92;

    pub const CANNON_SPEED: u32 = 0x2B_781A;
    pub const CANNON_SCRIPT: u32 = 0x29_27F8;
    pub const CANNON_LIFE: u16 = 0x258;
    pub const CANNON_LOW_Y: u16 = 0x1C0;
    pub const CANNON_UP_ANGLE: u16 = 8;
    pub const CANNON_GRAVITY: u16 = 0xFFA0;
    pub const BLAST_ATTR: u16 = 0x4000;
    pub const BLAST_DEBRIS: u32 = 0x29_3FF2;
    pub const BLAST_SOUND: u16 = 0x1022;
    pub const PROBE_STEP: u16 = 8;
    pub const PROBE_STEPS: u16 = 6;
    pub const TILE_FLOOR: u8 = 1;

    pub const SHELL_SCRIPT: u32 = 0x29_11BC;
    pub const SHELL_VIEW: u32 = 0x29_3FE8;
    pub const SHELL_GFX: u16 = 0xD;
    pub const SHELL_SPEED: u16 = 0x80;

    // --- Manejadores ----------------------------------------------------
    pub const IDLE: u32 = 0x04_CC46;
    pub const IDLE_LOOP: u32 = 0x04_CC82;
    pub const TRACK: u32 = 0x04_CD80;
    pub const TRACK_LOOP: u32 = 0x04_CD96;
    pub const RECOIL_STATE: u32 = 0x04_CE62;
    pub const RECOIL_LOOP: u32 = 0x04_CE8E;
    pub const BODY: u32 = 0x04_CF2E;
    pub const BODY_LOOP: u32 = 0x04_CF76;
    pub const DRIVER_TASK: u32 = 0x04_D048;
    pub const DRIVER_LOOP: u32 = 0x04_D0A8;
    pub const PANIC: u32 = 0x04_D0E2;
    pub const PANIC_LOOP: u32 = 0x04_D100;
    pub const FLEE: u32 = 0x04_D13A;
    pub const FLEE_LOOP: u32 = 0x04_D156;
    pub const CANNON_TASK: u32 = 0x04_D186;
    pub const CANNON_LOOP: u32 = 0x04_D1D8;
    pub const SHELL: u32 = 0x04_D340;
    pub const SHELL_LOOP: u32 = 0x04_D3A8;
    /// The broken base goes on as a leaving soldier (`$058F82`) and leaves a
    /// shadow.
    pub const WRECK_HANDLER: u32 = 0x05_8F82;
    pub const WRECK_SHADOW: u32 = 0x07_76E2;
    pub const BLAST: u32 = 0x07_7F6A;
}

/// Tile stamps of the scenery (`$055258`–`$055B88`): 169 routines of 14 bytes
/// that only do `layer::blit` with a fixed command.
pub mod stage_blits {
    /// First routine and distance between them.
    pub const FIRST: u32 = 0x05_5258;
    pub const STRIDE: u32 = 14;
    /// [`crate::system::layer::blit`] command of each one.
    pub const COMMANDS: [u32; 169] = [
        0x29_A552, 0x29_A566, 0x29_A57A, 0x29_A58E, 0x29_A5A2, 0x29_A5B6, 0x29_A5CA, 0x29_A5DE,
        0x29_A5F2, 0x29_A61A, 0x29_A62E, 0x29_A642, 0x29_A656, 0x29_A66A, 0x29_A67E, 0x29_A692,
        0x29_A6A6, 0x29_A6BA, 0x29_A6CE, 0x29_A6E2, 0x29_A6F6, 0x29_A70A, 0x29_A71E, 0x29_A732,
        0x29_A746, 0x29_A75A, 0x29_A76E, 0x29_A782, 0x29_A796, 0x29_A7AA, 0x29_A7BE, 0x29_A7D2,
        0x29_A7E6, 0x29_A7FA, 0x29_A80E, 0x29_A822, 0x29_A836, 0x29_A84A, 0x29_A85E, 0x29_A872,
        0x29_A886, 0x29_A89A, 0x29_A8AE, 0x29_A8C2, 0x29_A8D6, 0x29_A8EA, 0x29_A8FE, 0x29_A912,
        0x29_A926, 0x29_A93A, 0x29_A94E, 0x29_A962, 0x29_A976, 0x29_A98A, 0x29_A99E, 0x29_A9B2,
        0x29_A9C6, 0x29_A9DA, 0x29_A9EE, 0x29_AA02, 0x29_AA16, 0x29_AA2A, 0x29_AA3E, 0x29_AA52,
        0x29_AA66, 0x29_AA7A, 0x29_AA8E, 0x29_AAA2, 0x29_AAB6, 0x29_AACA, 0x29_AADE, 0x29_AAF2,
        0x29_AB06, 0x29_AB1A, 0x29_AB2E, 0x29_AB42, 0x29_AB56, 0x29_AB6A, 0x29_AB7E, 0x29_AB92,
        0x29_ABA6, 0x29_ABBA, 0x29_ABCE, 0x29_ABE2, 0x29_ABF6, 0x29_AC0A, 0x29_AC1E, 0x29_AC32,
        0x29_AC46, 0x29_AC5A, 0x29_AC6E, 0x29_AC82, 0x29_AC96, 0x29_ACAA, 0x29_ACBE, 0x29_ACD2,
        0x29_ACE6, 0x29_ACFA, 0x29_AD0E, 0x29_AD22, 0x29_AD36, 0x29_AD4A, 0x29_AD5E, 0x29_AD72,
        0x29_AD86, 0x29_AD9A, 0x29_ADAE, 0x29_ADC2, 0x29_ADD6, 0x29_ADEA, 0x29_ADFE, 0x29_AE12,
        0x29_AE26, 0x29_AE3A, 0x29_AE4E, 0x29_AE62, 0x29_AE76, 0x29_AE8A, 0x29_AE9E, 0x29_AEB2,
        0x29_AEC6, 0x29_AEDA, 0x29_AEEE, 0x29_AF02, 0x29_AF16, 0x29_AF2A, 0x29_AF3E, 0x29_AF52,
        0x29_AF66, 0x29_AF7A, 0x29_AF8E, 0x29_AFA2, 0x29_AFB6, 0x29_AFCA, 0x29_AFDE, 0x29_AFF2,
        0x29_B006, 0x29_B01A, 0x29_B02E, 0x29_B042, 0x29_B056, 0x29_B06A, 0x29_B07E, 0x29_B092,
        0x29_B0A6, 0x29_B0BA, 0x29_B0CE, 0x29_B0E2, 0x29_B0F6, 0x29_B10A, 0x29_B11E, 0x29_B132,
        0x29_B146, 0x29_B15A, 0x29_B16E, 0x29_B182, 0x29_B196, 0x29_B1AA, 0x29_B1BE, 0x29_B1D2,
        0x29_B1E6, 0x29_B1FA, 0x29_B20E, 0x29_B222, 0x29_B236, 0x29_B24A, 0x29_B25E, 0x29_B272,
        0x29_B286,
    ];
}

/// Palettes of the neon sign (`NeonSign_Tiles*`, `$055148`–`$055214`).
pub mod neon_tiles {
    /// Sprite entry of the task (the third one animated).
    pub const ENTRY: u32 = 0x14;
    /// The two fixed high entries.
    pub const HIGH_ENTRIES: [u16; 2] = [0x1A, 0x1D];
    /// By variant (off A, on A, dark, on B): first step of each entry (the high
    /// ones and the task's), length and mode.
    pub const STEPS: [([u16; 3], u16, u8); 4] = [
        ([0x4B, 0x4E, 0x8E], 0xFFFF, 1),
        ([0x4A, 0x4D, 0x8D], 0xFFFF, 1),
        ([0xBD, 0xBE, 0x123], 1, 2),
        ([0x4C, 0x4F, 0x8F], 1, 1),
    ];
}

/// Soldier who falls from above (`system::falling_soldier`).
pub mod falling_soldier {
    pub const STATE: u32 = 0x20;
    pub const X: u32 = 0x22;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_Y: u32 = 0x2E;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const HITBOX: u32 = 0x48;
    pub const ATTACKS: u32 = 0x4C;
    pub const HP: u32 = 0x66;
    pub const FLAGS_13: u32 = 0x13;
    /// Facing on appearing (bit 0 = left).
    pub const SPAWN_FACING: u32 = 0x98;
    pub const GFX: u16 = 0xE;
    pub const ATTR_INIT: u16 = 0x8000;
    pub const SCRIPT: u32 = 0x28_FFDC;
    pub const SPEED: u32 = 0x2B_DC88;
    pub const GRAVITY: u16 = 0xFFA0;
    /// With the camera from this Y on, 1 in 8 goes 75% faster.
    pub const CAMERA_Y: u32 = 0x10_6F54;
    pub const FAST_FROM_Y: i16 = 0xD0;
    pub const LOOP: u32 = 0x04_9C5E;
    pub const MARGINS: u32 = 0x29_02C4;
    /// Hit box that goes with it.
    pub const BOX: u32 = 0x04_9CA4;
    pub const BOX_LOOP: u32 = 0x04_9CE4;
    pub const BOX_GFX: u16 = 0x144;
    pub const BOX_SCRIPT: u32 = 0x29_0090;
    pub const BOX_ATTACKS: u32 = 0x29_0106;
    pub const BOX_HITBOX: u32 = 0x29_024E;
    pub const BOX_DX: u16 = 0x20;
    pub const BOX_HP: u16 = 0x7FFF;
    pub const BOX_MARGINS: u32 = 0x29_02CE;
}

/// Walker (walking robot, template 42) and its shrapnel (`system::walker`).
pub mod walker {
    // Fields of the entity.
    pub const FLAGS: u32 = 0x12;
    pub const FLAGS2: u32 = 0x13;
    /// Bit 1 of `FLAGS`: solid; bit 3 of `FLAGS2`: hit; bit 1 of `FLAGS2`: an
    /// attack has hit it (shrapnel).
    pub const SOLID: u8 = 1 << 1;
    pub const HIT: u8 = 1 << 3;
    pub const STRUCK: u8 = 1 << 1;
    pub const SPRITE_ENTRY: u32 = 0x14;
    pub const FIRST_ENTRY: u32 = 0x16;
    pub const SPRITE_W: u32 = 0x1C;
    pub const BUSY: u32 = 0x20;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_Y: u32 = 0x2E;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const FACING: u32 = 0x3A;
    pub const LINK_COPY_B: u32 = 0x3B;
    pub const LINK_COPY_46: u32 = 0x46;
    pub const LINK_COPY_47: u32 = 0x47;
    pub const LINK_COPY_3C: u32 = 0x3C;
    pub const LINK_COPY_40: u32 = 0x40;
    pub const LINK_COPY_30: u32 = 0x30;
    pub const HITBOX: u32 = 0x48;
    pub const ATTACKS: u32 = 0x4C;
    /// Entity whose position and look the pieces copy.
    pub const LINK: u32 = 0x50;
    /// Speed table of the shrapnel (`$2D4186`, by level).
    pub const VEL_TABLE: u32 = 0x5C;
    pub const CONTACT_BOX: u32 = 0x60;
    pub const HP: u32 = 0x66;
    pub const STATE_6B: u32 = 0x6B;
    pub const STATE_6B_BIT: u8 = 1 << 4;
    pub const MODE: u32 = 0x70;
    pub const TIMER: u32 = 0x72;
    pub const WAKE: u32 = 0x76;
    pub const SHOTS: u32 = 0x78;
    pub const HP_INIT: u32 = 0x7A;
    pub const VARIANT_A: u32 = 0x7E;
    pub const VARIANT_B: u32 = 0x7F;
    pub const RANGE: u32 = 0x86;
    pub const SMOKE_PHASE: u32 = 0x88;
    pub const SHELL: u32 = 0x89;
    pub const CHILD_98: u32 = 0x98;
    pub const FLOOR_CHECK: u32 = 0x99;
    pub const RANGE_PARAM: u32 = 0x9A;
    pub const KIND: u32 = 0x9B;
    pub const ALARM: u32 = 0x9C;
    pub const ALT_LAYER: u32 = 0x9D;
    pub const SMOKE: u32 = 0x9E;
    pub const SHELL_PARAM: u32 = 0x9F;
    /// Global byte cleared by the walker with `ALARM`.
    pub const ALARM_FLAG: u32 = 0x10_E39A;

    // Alta.
    pub const HP_TABLE: u32 = 0x2B_8D6C;
    pub const HITBOX_INIT: u32 = 0x2D_3BAE;
    pub const CONTACT_INIT: u32 = 0x2D_4056;
    pub const RANGE_DEFAULT: u8 = 0x15;
    pub const ATTR_A: u16 = 0x4000;
    pub const ATTR_B: u16 = 0x8000;
    pub const LAYER: u16 = 0x14;
    pub const VARIANT_CELLS: [u32; 2] = [0x2D_422A, 0x2D_424A];
    pub const SHADOW: u32 = 0x07_23D2;

    // Guiones.
    pub const S_WAIT: u32 = 0x2D_428C;
    pub const S_APPROACH: u32 = 0x2D_42B0;
    pub const S_ADVANCE: u32 = 0x2D_4298;
    pub const S_PAUSE: u32 = 0x2D_42A4;
    pub const S_ONCE: u32 = 0x2D_42E8;
    pub const S_ATTACK: u32 = 0x2D_431E;
    pub const S_DIE: u32 = 0x2D_4394;
    pub const PAUSE_TABLE: u32 = 0x2B_8DEE;
    pub const SHOTS_TABLE: u32 = 0x2B_8EF2;
    pub const SHOT_GAP_TABLE: u32 = 0x2B_8E70;
    pub const SIGHT_BOX: u32 = 0x2D_4036;
    pub const SIGHT_DX: i16 = 0x60;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const MARGINS: u32 = 0x2D_402E;
    pub const EXPLODE_SOUND: u16 = 0x1033;
    pub const BLAST: u32 = 0x07_7FD6;
    pub const BLAST_ATTR: u16 = 0x8000;
    pub const SHRAPNEL: u32 = 0x06_DD5C;
    pub const SHRAPNEL_B: u32 = 0x06_DD86;
    pub const SHRAPNEL_COUNT: u16 = 16;
    pub const SHRAPNEL_B_COUNT: u16 = 12;

    // Routines (for `HANDLER`).
    pub const H_WAIT: u32 = 0x06_D7B8;
    pub const H_APPROACH: u32 = 0x06_D808;
    pub const H_APPROACH_RUN: u32 = 0x06_D81A;
    pub const H_ADVANCE_RUN: u32 = 0x06_D84C;
    pub const H_PAUSE_RUN: u32 = 0x06_D8A6;
    pub const H_PAUSE: u32 = 0x06_D884;
    pub const H_ONCE: u32 = 0x06_D900;
    pub const H_BURST: u32 = 0x06_D916;
    pub const H_ATTACK: u32 = 0x06_D926;
    pub const H_ATTACK_RUN: u32 = 0x06_D948;
    pub const H_DIE: u32 = 0x06_D9EC;
    pub const H_DIE_RUN: u32 = 0x06_DA0A;
    pub const H_EXPLODE: u32 = 0x06_DA4C;
    pub const H_GONE: u32 = 0x06_DA7A;
    pub const H_FRAG_GONE: u32 = 0x06_DA90;
    pub const H_EXPLODE_B: u32 = 0x06_DA9E;
    pub const H_EXPLODE_C: u32 = 0x06_DAC2;
    pub const H_LANDED: u32 = 0x06_DB16;
    pub const H_LANDED_RUN: u32 = 0x06_DB84;
    pub const H_DEBRIS_RUN: u32 = 0x06_DC14;
    pub const H_DEBRIS_B: u32 = 0x06_DBDE;
    pub const H_SMOKE: u32 = 0x06_DC5E;
    pub const H_SMOKE_RUN: u32 = 0x06_DC74;
    pub const H_SPARK: u32 = 0x06_DC90;
    pub const H_SPARK_RUN: u32 = 0x06_DCC8;
    pub const H_PIECE_A: u32 = 0x06_DF06;
    pub const H_PIECE_B: u32 = 0x06_DF32;
    pub const H_PIECE_RUN: u32 = 0x06_DFB6;
    pub const H_SLAB: u32 = 0x06_DFE8;
    pub const H_SLAB_RUN: u32 = 0x06_E062;
    pub const H_PLATE: u32 = 0x06_E09A;
    pub const H_PLATE_RUN: u32 = 0x06_E114;
    /// Routines of other systems the pieces go to.
    pub const H_GROUND_BURST: u32 = 0x03_1D26;
    pub const H_SETTLE: u32 = 0x03_1C20;

    // Shrapnel.
    pub const BURST_TABLE: u32 = 0x2B_8F74;
    pub const BURST_VELS: u32 = 0x2D_4186;
    pub const BURST_ALT: u16 = 4;
    pub const DEBRIS_SCRIPT: u32 = 0x2D_45FC;
    pub const DEBRIS_ATTR: u16 = 0xD000;
    pub const DEBRIS_MARGINS: u32 = 0x2D_404E;
    pub const DEBRIS_GFX: [u16; 3] = [0x157, 0x158, 0x159];
    pub const LANDED_SOUND: u16 = 0x1021;
    pub const LANDED_SPAWNER: u32 = 0x2D_40B4;
    pub const LANDED_SPAWNER_ATTR: u16 = 0xC000;
    pub const LANDED_GFX: u16 = 4;
    pub const LANDED_ATTACKS: u32 = 0x2D_3F8A;
    pub const LANDED_SCRIPT: u32 = 0x2D_D37E;
    pub const FX_LAYER: u16 = 0x1C;
    pub const NO_BOX: u32 = 0xFFFF_FFFF;
    pub const SMOKE_SCRIPT: u32 = 0x2D_4628;
    pub const SPARK_GFX: u16 = 8;
    pub const SPARK_SCRIPT: u32 = 0x2D_455A;
    pub const PIECE_SOUND: u16 = 0x108E;
    pub const PIECE_SCRIPT: u32 = 0x2D_4666;
    pub const PIECE_ATTACKS: u32 = 0x2D_3E42;
    pub const PIECE_GFX: u16 = 2;
    pub const SLAB_SOUND: u16 = 0x1086;
    pub const SLAB_ATTACKS: u32 = 0x2D_3D9E;
    pub const SLAB_GFX: u16 = 3;
    pub const SLAB_VEL_Y: u16 = 0xFF00;
    pub const SLAB_VEL_X: u16 = 0x180;
    pub const SLAB_SETTLE: i16 = 0x32;
    pub const PLATE_ATTACKS: u32 = 0x2D_3CFA;
    pub const PLATE_GFX: u16 = 0x58;
    pub const PLATE_VELS: u32 = 0x2D_4212;
    pub const PLATE_MARGINS: u32 = 0x2D_4046;
    pub const HITS_FREE: i16 = 4;
    pub const SPARK_SOUND: u16 = 0x1065;
    pub const SPARK_DX: u16 = 0xFFEC;
    pub const SPARK_DY: u16 = 0x0C;
    pub const DEBRIS_DX: u16 = 0xFFD0;
    pub const DEBRIS_DY: u16 = 0x2C;
    pub const FX_7801E: u32 = 0x07_801E;
    pub const FX_7801E_ATTR: u16 = 0x2000;
    pub const BLAST_ABOVE_DY: u16 = 0x10;
    pub const SPAWNER_470: u32 = 0x2D_40A2;
    pub const CRY_GFX: [u16; 2] = [0x47, 0x144];
}

/// Breakable obstacles (templates 110, 094, 111) and the box (template 07C) of
/// `asm/props/late_props_turrets_05e000.s`.
pub mod obstacle {
    /// Fields: attributes, flags (`+$13`: bit 0 alive, bit 3 hit), `+$12` bit
    /// 1, hit box, health, state (`+$70`), variant of the box (`+$80`) and the
    /// sprite bytes.
    pub const BYTE_20: u32 = 0x20;
    pub const BYTE_21: u32 = 0x21;
    pub const ATTR: u32 = 0x38;
    pub const ATTR_KEEP: u16 = 0xFFE3;
    pub const PRIORITY: u16 = 0xC;
    pub const FLAGS12: u32 = 0x12;
    pub const FLAGS12_BIT1: u8 = 1 << 1;
    pub const FLAGS13: u32 = 0x13;
    pub const ALIVE: u8 = 1 << 0;
    pub const STRUCK: u8 = 1 << 3;
    pub const HITBOX: u32 = 0x48;
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    pub const HP: u32 = 0x66;
    pub const STATE: u32 = 0x70;
    pub const CRATE_VARIANT: u32 = 0x80;

    /// Template 110: graphic, attribute, box, health and common cells.
    pub const GFX_110: u16 = 0x6C;
    pub const ATTR_110: u16 = 0x8000;
    pub const HITBOX_110: u32 = 0x2C_231E;
    pub const HP_110: u32 = 0x2B_F414;
    pub const HP_110_REARM: u32 = 0x2B_F496;
    pub const CELLS_110: u32 = 0x2C_252E;
    pub const S_IDLE: u32 = 0x2C_2416;
    pub const S_DAMAGED: u32 = 0x2C_2422;
    pub const S_DESTROYED: u32 = 0x2C_244E;
    pub const S_DAMAGED_B: u32 = 0x2C_2438;
    pub const S_DESTROYED_B: u32 = 0x2C_2504;
    /// Cells on breaking by state (0, 1, 2).
    pub const CELLS_DESTROYED: [u32; 3] = [0x2C_2572, 0x2C_2550, 0x2C_2550];
    pub const CELLS_DESTROYED_B: [u32; 3] = [0x2C_2594, 0x2C_25B6, 0x2C_25D8];
    /// Routines of template 110.
    pub const IDLE: u32 = 0x06_078C;
    pub const IDLE_LOOP: u32 = 0x06_0798;
    pub const DAMAGED: u32 = 0x06_07D0;
    pub const DAMAGED_LOOP: u32 = 0x06_07E2;
    pub const DESTROYED: u32 = 0x06_0814;
    pub const DESTROYED_LOOP: u32 = 0x06_086A;
    pub const REARM: u32 = 0x06_0886;
    pub const IDLE_B: u32 = 0x06_08A2;
    pub const IDLE_B_LOOP: u32 = 0x06_08A8;
    pub const DAMAGED_B: u32 = 0x06_08E0;
    pub const DAMAGED_B_LOOP: u32 = 0x06_08F2;
    pub const DESTROYED_B: u32 = 0x06_0924;
    pub const DESTROYED_B_LOOP: u32 = 0x06_0980;
    pub const WRECK: u32 = 0x06_099C;
    pub const WRECK_LOOP: u32 = 0x06_09B0;

    /// Child smoke.
    pub const SMOKE: u32 = 0x06_09D4;
    pub const SMOKE_GFX: u16 = 0x6C;
    pub const SMOKE_SCRIPT: u32 = 0x2D_D37E;
    pub const SMOKE_ATTR: u16 = 0x2000;
    pub const SMOKE_LOOP: u32 = 0x06_09F6;

    /// Template 111 (fixed scenery) and 094.
    pub const GFX_111: u16 = 0x82;
    pub const ATTR_111: u16 = 0xF000;
    pub const S_111: u32 = 0x2C_26B4;
    pub const LOOP_111: u32 = 0x06_0A30;
    /// Cells of 094 by state (0, 1, 2), on registering, and health.
    pub const CELLS_094: [u32; 3] = [0x2C_27A6, 0x2C_2796, 0x2C_27B6];
    pub const REG_CELLS_094: [u32; 3] = [0x2C_27C6, 0x2C_27D6, 0x2C_27E6];
    pub const HP_094: u32 = 0x2B_F518;
    pub const S_094_HIT: u32 = 0x2C_26C6;
    pub const LOOP_094: u32 = 0x06_0AD6;
    pub const FLAMES: u32 = 0x06_0B40;
    pub const S_FLAMES: u32 = 0x2C_26EA;
    pub const FLAMES_LOOP: u32 = 0x06_0B52;

    /// Box: graphic, cell routines on appearing and on breaking by variant,
    /// health, scripts, hit sound, view margin and states.
    pub const CRATE_GFX: u16 = 0x4F;
    pub const CRATE_CELLS: [u32; 4] = [0x2C_2B98, 0x2C_2BC4, 0x2C_2BF0, 0x2C_2C28];
    pub const CRATE_ON_SPAWN: [Option<usize>; 3] = [Some(0), Some(1), None];
    pub const CRATE_ON_BREAK: [Option<usize>; 3] = [Some(2), Some(3), None];
    pub const CRATE_HP: u32 = 0x2B_DC06;
    pub const S_CRATE: u32 = 0x29_C536;
    pub const S_CRATE_BROKEN: u32 = 0x29_C54C;
    pub const CRATE_HIT_SOUNDS: u32 = 0x05_E766;
    pub const CRATE_MARGINS: u32 = 0x2C_2C60;
    pub const CRATE_IDLE: u32 = 0x06_0D3A;
    pub const CRATE_IDLE_LOOP: u32 = 0x06_0D58;
    pub const CRATE_BROKEN: u32 = 0x06_0DA0;
    pub const CRATE_BROKEN_LOOP: u32 = 0x06_0DCC;
    pub const CRATE_GONE: u32 = 0x06_0DE8;

    /// Margins of `$06037C` (already seen) and `$060398`.
    pub const OFFWORLD_SEEN: u32 = 0x2C_21BC;
    pub const OFFWORLD: u32 = 0x2C_21C6;
}

/// Bazooka squad (templates 5A–5D), its crew of two and the allied soldier
/// (templates 40/41) of
/// `asm/enemies/soldiers/bazooka_rocketvehicle_walker_06a000.s`. The fields are
/// those of [`bazooka`].
pub mod bazooka_squad {
    pub use super::bazooka::{
        ACC_Y, ATTACKS, ATTR, COUNT, FACING, FLAGS2, HIT, HITBOX, HP, HURT, NO_HITBOX, NO_TARGET, PARAM_9C,
        PARAM_9D, PARAM_9F, PARAM_GFX, PARAM_RANGE, SIGNAL, SPEED, STATE, TARGET, TIMER, TRACK_TARGET,
        VEL_X, WANT_FACING, X, Y, GFX_VARIANT,
    };
    pub const BYTE_20: u32 = 0x20;
    pub const PARENT: u32 = 0x0C;
    pub const ALIVE: u8 = 1 << 0;
    pub const ATTACK_KIND: u32 = 0x58;
    pub const KNOCKDOWN: [u8; 2] = [2, 3];
    pub const PICK_TICK: u32 = 0x7B;
    pub const OFFSET_X: u32 = 0x9A;
    pub const OFFSET_Y: u32 = 0x9B;
    pub const OFFSET_ATTR: u32 = 0x9C;
    /// X limit of the ally and the crew (`+$98`, word).
    pub const LIMIT_X: u32 = 0x98;
    pub const ALLY_LIMIT_X: u16 = 0x110;
    pub const CHILD: u32 = 0x5C;
    pub const PARENT_DEAD: u8 = 0xFF;
    pub const NEAR_DX: i16 = 0x20;
    pub const OVERHEAD_DX: u16 = 8;

    /// Tables by difficulty.
    pub const T_SPEED: u32 = 0x2B_D774;
    pub const T_WALK_TIME: u32 = 0x2B_D7F6;
    pub const T_HP: u32 = 0x2B_D6F2;
    pub const T_STAND: u32 = 0x2B_D9FE;
    pub const T_ALERT: u32 = 0x2B_D8FA;
    pub const T_BURSTS: u32 = 0x2B_D97C;
    pub const T_AIM: u32 = 0x2B_D878;
    pub const T_CREW_WAIT: u32 = 0x2B_D4EA;
    pub const T_CREW_BURSTS: u32 = 0x2B_D5EE;
    pub const T_CREW_AIM: u32 = 0x2B_D56C;
    pub const T_CREW_HP: u32 = 0x2B_D3E6;
    pub const ATTACK_LIST: u32 = 0x2C_A2D8;
    pub const CREW_ATTR_BITS: u16 = 8;
    pub const CREW_HITBOXES: u32 = 0x2C_A1E4;
    pub const HIT_SOUNDS: u32 = 0x05_E766;

    /// Guiones.
    pub const S_WALK: [u32; 2] = [0x2C_A690, 0x2C_A74A];
    pub const S_STAND: u32 = 0x2C_A84A;
    pub const S_FIRE_WALK: u32 = 0x2C_AD10;
    pub const S_AIM: u32 = 0x2C_ACC0;
    pub const S_CREW_IDLE: u32 = 0x2C_A804;
    pub const S_ALLY_IDLE: u32 = 0x2C_A832;
    pub const S_HURT: u32 = 0x2C_AE00;
    pub const S_DIE: u32 = 0x2C_AF58;

    /// States (`+$72`) and routines.
    pub const ST_IDLE: u8 = 0;
    pub const ST_ALERT: u8 = 1;
    pub const ST_AIM: u8 = 2;
    pub const ST_WAIT: u8 = 4;
    pub const ST_HURT: u8 = 5;
    pub const ST_DEAD: u8 = 6;
    pub const ST_RIDE: u8 = 7;
    pub const WALK: u32 = 0x06_A4D6;
    pub const WALK_LOOP: u32 = 0x06_A51E;
    pub const STAND: u32 = 0x06_A568;
    pub const STAND_LOOP: u32 = 0x06_A598;
    pub const ALERT: u32 = 0x06_A5CC;
    pub const ALERT_LOOP: u32 = 0x06_A5FC;
    pub const FIRE_WALK_NEXT: u32 = 0x06_A636;
    pub const FIRE_WALK_LOOP: u32 = 0x06_A670;
    pub const ATTACK: u32 = 0x06_A6C2;
    pub const AIM_NEXT: u32 = 0x06_A6E0;
    pub const AIM_LOOP: u32 = 0x06_A71A;
    pub const CREW_IDLE: u32 = 0x06_A7FC;
    pub const CREW_IDLE_LOOP: u32 = 0x06_A822;
    pub const CREW_BURSTS: u32 = 0x06_A868;
    pub const CREW_AIM: u32 = 0x06_A878;
    pub const CREW_AIM_LOOP: u32 = 0x06_A8A4;
    pub const CREW_HURT: u32 = 0x06_A908;
    pub const CREW_HURT_LOOP: u32 = 0x06_A920;
    pub const CREW_DIE: u32 = 0x06_A93E;
    pub const CREW_DIE_LOOP: u32 = 0x06_A956;
    pub const ALLY_IDLE: u32 = 0x06_AA5C;
    pub const ALLY_IDLE_LOOP: u32 = 0x06_AA82;
    pub const ALLY_BURSTS: u32 = 0x06_AACA;
    pub const ALLY_AIM: u32 = 0x06_AADA;
    pub const ALLY_AIM_LOOP: u32 = 0x06_AB06;
    pub const ALLY_HURT: u32 = 0x06_AB6C;
    pub const ALLY_HURT_LOOP: u32 = 0x06_AB84;
    pub const ALLY_DIE: u32 = 0x06_ABA4;
    pub const ALLY_DIE_LOOP: u32 = 0x06_ABBC;
    pub const ALLY: u32 = 0x06_AA04;
    pub const ALLY_SPAWNER_LOOP: u32 = 0x06_AC80;
    pub const ALLY_SPAWNER_DONE: u32 = 0x06_ACAA;
    pub const ALLY_SPAWN_PARAM: u8 = 0x12;
    pub const DIE: u32 = 0x06_A3D6;
    pub const CORPSE: u32 = 0x06_A41C;
    /// If the parent vehicle bursts, the crew jumps to it as the rocket vehicle
    /// does (`RocketVehicle_Tmpl59_06ba2c+$08`).
    pub const RIDE: u32 = 0x06_BA34;
    pub const RIDE_DY: u16 = 0x20;
}

/// Buildings, signs and breakable props of the missions (2nd batch), the door,
/// the box of the fortress and the painting states of the tower.
/// `asm/props/mission_053f96.s`, `destructible_0527ba.s`, `helpers_0539f0.s`
/// and `fortress_04e580.s`.
pub mod mission_props {
    // Campos.
    pub const SPRITE_ENTRY: u32 = 0x14;
    pub const SPRITE_A: u32 = 0x16;
    pub const SPRITE_B: u32 = 0x18;
    pub const PARENT: u32 = 0x0C;
    pub const FLAGS12: u32 = 0x12;
    pub const BLOCKS: u8 = 1 << 6;
    pub const FLAGS13: u32 = 0x13;
    pub const ALIVE: u8 = 1 << 0;
    pub const HIT: u8 = 1 << 3;
    pub const VARIANT: u32 = 0x20;
    pub const PHASE: u32 = 0x21;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const SHRINK_Y: u32 = 0x32;
    pub const SHRINK_X: u32 = 0x33;
    pub const PRIO: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const REC_PTR: u32 = 0x3C;
    pub const BYTE_44: u32 = 0x44;
    pub const HITBOX: u32 = 0x48;
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    pub const ATTACKS: u32 = 0x4C;
    pub const ATTACK_KIND: u32 = 0x58;
    pub const CONTACT_BOX: u32 = 0x60;
    pub const CHILD_VARIANT: u32 = 0x62;
    pub const HP: u32 = 0x66;
    pub const MARGIN: u32 = 0x70;
    pub const COUNT: u32 = 0x72;
    pub const FIX_DONE: u32 = 0x74;
    pub const SHARED: u32 = 0x80;
    /// Global byte the props of this batch clear every frame (the same as
    /// `layout::scenery::EDGE_ENABLE`).
    pub const FRAME_FLAG: u32 = 0x10_E39A;
    /// Mission flag that turns off the neon sign.
    pub const NEON_DARK_FLAG: u32 = 0x10_81B1;
    pub const CAMERA_X: u32 = 0x10_6F50;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const SHARED_DEAD: u8 = 0xFF;
    pub const SHARED_DARK: u8 = 0x7F;
    pub const DEPTH_ATTR: u16 = 0x8000;

    // Building.
    pub const BUILDING_GFX: u16 = 0x8B;
    pub const BUILDING_MARGIN: u16 = 0x90;
    pub const BUILDING_HP: u16 = 0x78;
    pub const BUILDING_DAMAGE_HP: i16 = 0x3C;
    pub const BUILDING_KIND: u8 = 5;
    pub const S_BUILDING: [u32; 3] = [0x29_8936, 0x29_8958, 0x29_897A];
    pub const BUILDING_DEBRIS: [u32; 3] = [0x29_A278, 0x29_A28A, 0x29_A3CE];
    pub const BUILDING_CELLS: [u32; 2] = [0x29_B29A, 0x29_B2B2];
    pub const BUILDING_SND: [u16; 2] = [0x1023, 0x1030];
    pub const BUILDING_POINTS: u32 = 0x2000;
    pub const WRECK_PRIO: u16 = 0xF000;
    pub const BUILDING_LOOP: u32 = 0x05_3FDA;
    pub const BUILDING_DAMAGED: u32 = 0x05_405C;
    pub const BUILDING_DAMAGED_LOOP: u32 = 0x05_4080;
    pub const BUILDING_WRECK: u32 = 0x05_410A;
    pub const BUILDING_WRECK_LOOP: u32 = 0x05_4142;

    // Column.
    pub const COLUMN_GFX: u16 = 0x8C;
    pub const COLUMN_MARGIN: u16 = 0x40;
    pub const COLUMN_HP: u16 = 0x3C;
    pub const COLUMN_PRIO: u16 = 0x8000;
    pub const S_COLUMN: u32 = 0x29_899E;
    pub const COLUMN_POINTS: u32 = 0x3000;
    pub const COLUMN_SND: u16 = 0x1023;
    pub const COLUMN_CELLS: u32 = 0x29_B368;
    pub const COLUMN_DEBRIS: [u32; 3] = [0x29_A29C, 0x29_A2AE, 0x29_A3E0];
    pub const COLUMN_STAGE_BLIT: usize = 1;
    pub const COLUMN_LOOP: u32 = 0x05_41B6;

    // Wall of the compound (variants 0 and 1).
    pub const WALL_HP: [u16; 2] = [0x118, 0x280];
    pub const S_WALL: [u32; 2] = [0x29_89B4, 0x29_8A10];
    pub const WALL_CELLS: [u32; 2] = [0x29_B2CA, 0x29_B2F2];
    pub const WALL_MARGIN: u16 = 0x60;
    pub const WALL_DAMAGE_HP: i16 = 0xA0;
    pub const WALL_SND: [u16; 2] = [0x102A, 0x102B];
    pub const WALL_DEBRIS: u32 = 0x29_A2D2;
    pub const WALL_SHIFT: u16 = 0x30;
    pub const S_WALL_DAMAGED: [u32; 2] = [0x29_89CA, 0x29_8A26];
    pub const WALL_WRECK_DEBRIS: [u32; 2] = [0x29_A2C0, 0x29_A3F2];
    pub const WALL_WRECK_PRIO: u16 = 0xC000;
    pub const WALL_POINTS: [u32; 2] = [0x3000, 0x1000];
    pub const S_WALL_WRECK: [u32; 2] = [0x29_89F4, 0x29_8A3C];
    pub const WALL_WRECK_CELLS: [u32; 2] = [0x29_B2DE, 0x29_B306];
    pub const WALL: u32 = 0x05_4254;
    pub const WALL_LOOP: u32 = 0x05_42C2;
    pub const WALL_DAMAGED: u32 = 0x05_4338;
    pub const WALL_DAMAGED_LOOP: u32 = 0x05_4364;
    pub const WALL_WRECK: u32 = 0x05_43F8;
    pub const WALL_WRECK_LOOP: u32 = 0x05_446A;

    // Compound (parent of the wall, the sign and the trigger).
    pub const COMPOUND_MARGIN: u16 = 0x60;
    pub const COMPOUND_A_LOOP: u32 = 0x05_44D6;
    pub const COMPOUND_B: u32 = 0x05_4518;
    pub const COMPOUND_B_LOOP: u32 = 0x05_4524;
    pub const COMPOUND_A: u32 = 0x05_44CA;
    pub const COMPOUND_DONE: u32 = 0x05_4566;
    pub const COMPOUND_DONE_LOOP: u32 = 0x05_4572;
    pub const PHASE_A: u8 = 0;
    pub const PHASE_IDLE: u8 = 0xFF;
    pub const TRIGGER: u32 = 0x05_4584;
    pub const TRIGGER_LOOP: u32 = 0x05_458A;
    pub const TRIGGER_X: i16 = 0xE0;
    pub const TRIGGER_SPAWN: u32 = 0x07_9EB8;
    pub const TRIGGER_OFFSET: (u16, u16) = (0xB0, 0x40);

    // Neon sign.
    pub const NEON: u32 = 0x05_45C0;
    pub const NEON_X: i16 = 0x120;
    pub const NEON_GFX: u16 = 0x8D;
    pub const NEON_MARGIN: u16 = 0x40;
    pub const NEON_OFFSET: (u16, u16) = (0xA0, 0x60);
    pub const NEON_DEPTH_Y: u16 = 0xB0;
    pub const NEON_HP: u16 = 0x3C;
    pub const S_NEON: [u32; 2] = [0x29_908C, 0x29_90A2];
    pub const NEON_SND: u16 = 0x102A;
    pub const NEON_DEBRIS: [u32; 3] = [0x29_A2E4, 0x29_A2F6, 0x29_A404];
    pub const NEON_LOOP: u32 = 0x05_4632;
    pub const NEON_WRECK: u32 = 0x05_46BA;
    pub const NEON_WRECK_LOOP: u32 = 0x05_46CC;
    /// Variants of `props::neon_tiles`.
    pub const NEON_OFF: usize = 0;
    pub const NEON_ON: usize = 1;
    pub const NEON_DARKEN: usize = 2;
    pub const NEON_LIT: usize = 3;

    // Stand.
    pub const STALL_GFX: u16 = 0x91;
    pub const STALL_MARGIN: u16 = 0xA0;
    pub const STALL_HP: u16 = 0x3C;
    pub const STALL_DEPTH_Y: u16 = 0xA0;
    pub const S_STALL: [u32; 2] = [0x29_8AA8, 0x29_8B24];
    pub const STALL_SND: u16 = 0x102C;
    pub const STALL_DEBRIS: [u32; 3] = [0x29_A32C, 0x29_A33E, 0x29_A428];
    pub const STALL_CAMERA_X: i16 = 0x390;
    pub const STALL_STAGE_BLIT: usize = 8;
    pub const STALL_CELLS: u32 = 0x29_B3B2;
    pub const STALL_LOOP: u32 = 0x05_4746;
    pub const STALL_WRECK: u32 = 0x05_47CA;
    pub const STALL_WRECK_LOOP: u32 = 0x05_4802;

    // Fragile.
    pub const FRAGILE_GFX: u16 = 0x92;
    pub const FRAGILE_MARGIN: u16 = 0x80;
    pub const S_FRAGILE: [u32; 3] = [0x29_8B34, 0x29_8B4A, 0x29_8B78];
    pub const FRAGILE_DEBRIS: [u32; 2] = [0x29_A350, 0x29_A43A];
    pub const FRAGILE_SND: u16 = 0x1054;
    pub const FRAGILE_POINTS: u32 = 0x1000;
    pub const FRAGILE_CELLS: u32 = 0x29_B380;
    pub const FRAGILE_LOOP: u32 = 0x05_4860;
    pub const FRAGILE_BREAKING: u32 = 0x05_48C8;
    pub const FRAGILE_BREAKING_LOOP: u32 = 0x05_48E4;
    pub const FRAGILE_WRECK: u32 = 0x05_490C;
    pub const FRAGILE_WRECK_LOOP: u32 = 0x05_493C;

    // Breakable with one hit.
    pub const BREAKABLE_GFX: u16 = 0x93;
    pub const BREAKABLE_MARGIN: u16 = 0x50;
    pub const S_BREAKABLE: u32 = 0x29_8B88;
    pub const BREAKABLE_SND: u16 = 0x102E;
    pub const BREAKABLE_CELLS: u32 = 0x29_B358;
    pub const BREAKABLE_DEBRIS: [u32; 3] = [0x29_A362, 0x29_A374, 0x29_A44C];
    pub const BREAKABLE_LOOP: u32 = 0x05_499E;

    // By hits (changes its drawing with each impact).
    pub const STAGES_GFX: u16 = 0x7A;
    pub const STAGES_MARGIN: u16 = 0x40;
    pub const STAGES_HP: u16 = 0x46;
    pub const STAGES_44: u8 = 6;
    pub const S_STAGES: u32 = 0x29_8B9E;
    pub const STAGES_SCRIPTS: u32 = 0x29_8C46;
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    pub const STAGES_POINTS: u32 = 0x300;
    pub const STAGES_SND: u16 = 0x1023;
    pub const STAGES_DEBRIS: [u32; 3] = [0x29_A386, 0x29_A398, 0x29_A45E];
    pub const STAGES_LOOP: u32 = 0x05_4A64;

    // Small.
    pub const SMALL_GFX: u16 = 0x94;
    pub const SMALL_MARGIN: u16 = 0x50;
    pub const SMALL_HP: u16 = 0x28;
    pub const S_SMALL: [u32; 2] = [0x29_9050, 0x29_9066];
    pub const SMALL_SND: u16 = 0x102E;
    pub const SMALL_DEBRIS: [u32; 3] = [0x29_A3AA, 0x29_A3BC, 0x29_A470];
    pub const SMALL_LOOP: u32 = 0x05_4B60;
    pub const SMALL_WRECK: u32 = 0x05_4BDE;
    pub const SMALL_WRECK_LOOP: u32 = 0x05_4BF0;

    // Health by difficulty.
    pub const SCALED_CELLS: [u32; 2] = [0x29_B31A, 0x29_B32E];
    pub const SCALED_MARGIN: u16 = 0x60;
    pub const SCALED_HP: u32 = 0x2C_0196;
    pub const S_SCALED: u32 = 0x29_8A52;
    pub const SCALED_POINTS: u32 = 0x1000;
    pub const SCALED_SND: u16 = 0x102B;
    pub const SCALED_BLIT: u32 = 0x29_A606;
    pub const SCALED_DEBRIS: [u32; 3] = [0x29_A308, 0x29_A308, 0x29_A416];
    pub const SCALED_LOOP: u32 = 0x05_4C52;

    // By phases (5 variants; 4 does not collide or create the tent).
    pub const MULTI_PLAIN: u16 = 4;
    pub const S_MULTI: [u32; 2] = [0x29_90B8, 0x29_9D6E];
    pub const MULTI_GFX: u16 = 0x95;
    pub const MULTI_CHILD: u32 = 0x06_293E;
    pub const MULTI_CHILD_DX: u16 = 0x40;
    pub const MULTI_MARGIN: u16 = 0x80;
    pub const MULTI_HP: u32 = 0x2C_0114;
    pub const MULTI_HP_EXTRA: u16 = 0x140;
    pub const MULTI_DAMAGE_HP: [i16; 2] = [0xD4, 0x6A];
    pub const MULTI_SND: [u16; 2] = [0x1027, 0x1035];
    pub const MULTI_SCRIPTS: [u32; 3] = [0x29_90CE, 0x29_90DE, 0x29_90EE];
    pub const MULTI_POINTS: u32 = 0x4000;
    pub const MULTI_LOOP: u32 = 0x05_4E12;
    pub const MULTI_DAMAGED: u32 = 0x05_4E70;
    pub const MULTI_DAMAGED_LOOP: u32 = 0x05_4E96;
    pub const MULTI_CRITICAL: u32 = 0x05_4EEA;
    pub const MULTI_CRITICAL_LOOP: u32 = 0x05_4F10;
    pub const MULTI_WRECK: u32 = 0x05_4F6A;
    pub const MULTI_WRECK_LOOP: u32 = 0x05_4F9C;

    // Blocker.
    pub const BLOCKER_GFX: u16 = 0x0E;
    pub const BLOCKER_PRIO: u16 = 0xF000;
    pub const BLOCKER_MARGIN: u16 = 0x60;
    pub const BLOCKER_BOX: u32 = 0x29_B3C0;
    pub const BLOCKER_LOOP: u32 = 0x05_507E;

    // Door.
    pub const GATE_GFX: u16 = 0x36;
    pub const GATE_MARGIN: u16 = 0xC0;
    pub const GATE_HP: u16 = 0x28;
    pub const S_GATE: [u32; 3] = [0x29_7632, 0x29_7648, 0x29_7658];
    pub const GATE_X_MAX: i16 = 0x90;
    pub const GATE_X_MIN: i16 = -0x20;
    pub const GATE_SND: [u16; 2] = [0x1023, 0x1030];
    pub const GATE_DEBRIS: [u32; 3] = [0x29_803E, 0x29_8050, 0x29_80EA];
    pub const GATE_POINTS: u32 = 0x2000;
    /// Painted rubble: A/B (priority 0) and C/D, three commands each.
    pub const GATE_BLITS: [[u32; 3]; 4] = [
        [0x29_860C, 0x29_8620, 0x29_8634],
        [0x29_8648, 0x29_865C, 0x29_8670],
        [0x29_8684, 0x29_8698, 0x29_86AC],
        [0x29_86C0, 0x29_86D4, 0x29_86E8],
    ];
    pub const GATE_LOOP: u32 = 0x05_350A;
    pub const GATE_STAGE2: u32 = 0x05_359E;
    pub const GATE_STAGE2_LOOP: u32 = 0x05_35CC;
    pub const GATE_WRECK: u32 = 0x05_3652;
    pub const GATE_WRECK_LOOP: u32 = 0x05_368E;

    // One-time bonus.
    pub const BONUS_DONE: u8 = 0xFF;
    pub const BONUS_OFFSET: (u16, u16) = (0x18, 0x30);

    // Box of the fortress.
    pub const CRATE_MARGIN: u16 = 0x20;
    pub const CRATE_HP: u16 = 0x14;
    pub const CRATE_HITBOX: u32 = 0x29_5160;
    pub const CRATE_EXPLOSION: u32 = 0x07_8066;
    pub const CRATE_EXPLOSION_DX: u16 = 0x28;
    pub const CRATE_BLIT: u32 = 0x29_57AE;
    pub const CRATE_CELLS: u32 = 0x29_5F5E;
    pub const CRATE_ATTACKS: u32 = 0x29_605E;
    pub const CRATE_LOOP: u32 = 0x04_F526;
    pub const CRATE_DONE: u32 = 0x04_F5B6;
}

/// Camp: the tent that keeps releasing campers, the campers (they come out,
/// look, turn, fire, drop down, throw grenades) and the effects of the tent on
/// bursting. `asm/enemies/soldiers/sniper_camper_mortar_062008.s`.
pub mod camper {
    // Campos.
    pub const PARENT: u32 = 0x0C;
    pub const FLAGS12: u32 = 0x12;
    pub const BIT12_1: u8 = 1 << 1;
    pub const FLAGS13: u32 = 0x13;
    pub const HIT: u8 = 1 << 3;
    pub const BIT13_1: u8 = 1 << 1;
    pub const TIMER_1C: u32 = 0x1C;
    pub const TIMER_1C_INIT: u16 = 5;
    pub const STATE: u32 = 0x20;
    pub const GATE: u32 = 0x21;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_Y: u32 = 0x2E;
    pub const POSE: u32 = 0x34;
    pub const SPEED: u32 = 0x36;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const BYTE_44: u32 = 0x44;
    pub const HITBOX: u32 = 0x48;
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    pub const ATTACKS: u32 = 0x4C;
    pub const NO_ATTACKS: u32 = 0xFFFF_FFFF;
    pub const THROW_TABLE: u32 = 0x5C;
    pub const HP: u32 = 0x66;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const BIT6B_4: u8 = 1 << 4;
    pub const TIMER: u32 = 0x70;
    pub const WAIT: u32 = 0x72;
    pub const SHOTS: u32 = 0x74;
    pub const SHAKE: u32 = 0x76;
    pub const SHAKE_STEP: u32 = 0x77;
    pub const TURNS: u32 = 0x78;
    pub const DIR: u32 = 0x7C;
    pub const TURN_STEP: u32 = 0x80;
    pub const SPARKS: u32 = 0x82;
    pub const IN_TENT: u32 = 0x83;
    pub const LEFT: u32 = 0x86;
    pub const RANGE: u32 = 0x98;
    pub const DEAD: u8 = 0xFF;
    pub const FRAME_COUNTER: u32 = 0x10_6F28;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const MARGINS: u32 = 0x2C_49C4;
    pub const GRENADE_MARGINS: u32 = 0x2C_49CC;

    // Tienda.
    pub const TENT_COUNT_TABLES: u32 = 0x2C_4A34;
    pub const TENT_PERIOD: u16 = 0x2D;
    pub const TENT_LOOP: u32 = 0x06_2984;

    // Camper: wait and exit.
    pub const WAITING: u32 = 0x06_2A10;
    pub const WAITING_LOOP: u32 = 0x06_2A1C;
    pub const WAIT_X_GONE: i16 = 0x20;
    pub const WAIT_X_START: i16 = 0x110;
    pub const GFX: u16 = 0x6D;
    pub const T_HP: u32 = 0x2B_80FC;
    pub const T_WAIT: u32 = 0x2B_8200;
    pub const WAIT_RNG: u16 = 0x1F;
    pub const SPARKS_BASE: u8 = 2;
    pub const PRIO: u16 = 0x100;
    pub const DIR_INIT: u16 = 2;
    /// Normal exit and with the tent burst: speed, rise and frames.
    pub const EMERGE: [(u16, u16, u16); 2] = [(0x18, 0x120, 0x58), (0x38, 0x180, 0x30)];
    pub const S_EMERGE: u32 = 0x2C_4A74;
    pub const EMERGE_LOOP: u32 = 0x06_2B00;
    pub const EMERGE_LOOP_B: u32 = 0x06_2B1A;
    pub const EMERGE_SND_AT: u16 = 0x30;
    pub const SND_EMERGE: u16 = 0x1071;
    pub const SPARK_DY: u16 = 0x18;

    // Camper: standing, looking, turning and firing.
    pub const STAND: u32 = 0x06_2B84;
    pub const STAND_HITBOX: u32 = 0x2C_459C;
    pub const S_STAND: u32 = 0x2C_4AA2;
    pub const STAND_LOOP: u32 = 0x06_2BAE;
    pub const WATCH: u32 = 0x06_2BC8;
    pub const S_WATCH: u32 = 0x2C_4B38;
    pub const WATCH_LOOP: u32 = 0x06_2BE0;
    pub const TURN: u32 = 0x06_2C36;
    pub const S_TURN: u32 = 0x2C_4BD6;
    pub const TURN_LOOP: u32 = 0x06_2C60;
    pub const TURN_TIMES: u8 = 3;
    pub const T_TURN: u32 = 0x2B_8386;
    pub const FIRE: u32 = 0x06_2CB4;
    pub const FIRE_AGAIN: u32 = 0x06_2CC4;
    pub const FIRE_LOOP: u32 = 0x06_2D22;
    pub const T_SHOTS: u32 = 0x2B_817E;
    pub const T_AIM: u32 = 0x2B_8282;
    pub const FIRE_SCRIPTS: [u32; 2] = [0x2C_49EC, 0x2C_49FC];
    pub const FIRE_QUICK: i16 = 0x2D;
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;
    pub const SIDE_DX: i16 = 0x60;
    pub const SCREEN_X: (i16, i16) = (0x10, 0x110);

    // Camper: burst tent, thrown, lands, dies.
    pub const COLLAPSE: u32 = 0x06_2D72;
    pub const SND_COLLAPSE: u16 = 0x1020;
    pub const S_COLLAPSE: u32 = 0x2C_50F0;
    pub const COLLAPSE_LOOP: u32 = 0x06_2D94;
    pub const THROWN: u32 = 0x06_2DCC;
    pub const THROWN_PRIO: u16 = 0x8000;
    pub const THROWN_DY: u16 = 0x20;
    pub const S_THROWN: u32 = 0x2C_5162;
    pub const THROWN_LOOP: u32 = 0x06_2DF0;
    pub const LAND: u32 = 0x06_2E44;
    pub const S_LAND: u32 = 0x2C_51CA;
    pub const LAND_LOOP: u32 = 0x06_2E56;
    pub const DIE: u32 = 0x06_2E8A;
    pub const S_DIE: u32 = 0x2C_5236;
    pub const DIE_LOOP: u32 = 0x06_2EA8;
    pub const SHAKE_FRAMES: u8 = 0x0A;
    pub const SHAKE_DY: u32 = 0x2C_49D4;
    pub const GONE: u32 = 0x06_2F8C;
    pub const FX_GONE: u32 = 0x06_2F9A;

    // Grenade and effects.
    pub const EXPLODE: u32 = 0x06_2FA8;
    pub const FX_ATTR: u16 = 0x4000;
    pub const ATTR_MASK: u16 = 0xFFE3;
    pub const EXPLODE_BITS: u16 = 0x1C;
    pub const EXPLOSION: u32 = 0x07_7F6A;
    pub const GRENADE_GFX: u16 = 0x58;
    pub const GRENADE_PRIO: u16 = 0xD000;
    pub const S_GRENADE: u32 = 0x2C_5248;
    pub const GRENADE_LOOP: u32 = 0x06_2FF8;
    pub const GRENADE_LAND: u32 = 0x06_3048;
    pub const SND_GRENADE: u16 = 0x1022;
    pub const T_THROW: u32 = 0x2B_8304;
    pub const THROW_TABLES: u32 = 0x2C_4A0C;
    pub const BURST_GFX: u16 = 8;
    pub const S_BURST: u32 = 0x2C_9C60;
    pub const BURST_LOOP: u32 = 0x06_308E;
    pub const SPARK_GFX: u16 = 0x1D;
    pub const S_SPARK: u32 = 0x2E_2286;
    pub const SPARK_LOOP: u32 = 0x06_30D8;
    pub const DROP_ITEM: u32 = 0x06_3106;
    pub const DROP_HANDLERS: u32 = 0x2C_4A44;
    pub const SOLDIER_RANDOM: u32 = 0x05_7226;
    pub const SOLDIER: u32 = 0x05_724E;
    pub const SOLDIER_FLEE: u32 = 0x05_8FC2;
    pub const FIRE2_ATTR: u16 = 0x8000;
    pub const S_FIRE2: u32 = 0x2D_D37E;
    pub const FIRE2_GFX: u16 = 0x6C;
    pub const FIRE2_LOOP: u32 = 0x06_31A2;

    // Wreckage of the tent.
    pub const DEBRIS_PRIO: u16 = 0x2000;
    pub const S_DEBRIS: u32 = 0x2C_52BA;
    pub const DEBRIS_LOOP: u32 = 0x06_31F8;
    pub const SMOKE_A_GFX: u16 = 0x6E;
    pub const S_SMOKE_A: [u32; 2] = [0x2D_E014, 0x2D_DF9E];
    pub const SMOKE_SPEED: u16 = 0x200;
    pub const SMOKE_B: [(u32, u16); 2] = [(0x2D_E5F4, 0x78), (0x2D_E43A, 0x77)];
    pub const SCATTER: u32 = 0x06_DCE0;
    pub const TENT_SPARK_GFX: u16 = 4;
    pub const S_TENT_SPARK: u32 = 0x2D_D72A;
    pub const TENT_SPARK_LOOP: u32 = 0x06_32EC;
    pub const S_TENT_SPARK_B: u32 = 0x2D_D80C;
    pub const TENT_SPARK_B: u32 = 0x06_331A;
    pub const SMOKE_REPOSITION: u32 = 0x07_25CA;

    // Groups created by the scripts.
    pub const TENT_SPARK: u32 = 0x06_32D0;
    pub const PAIR_DX: [u16; 2] = [0xFFD8, 0x24];
    pub const PAIR_DY: u16 = 3;
    pub const SND_THROW: u16 = 0x1067;
    pub const THROW_OFFSETS: u32 = 0x2C_49DC;
    pub const BURST: u32 = 0x06_3056;
    pub const GRENADE: u32 = 0x06_2FCC;
    pub const DEBRIS: u32 = 0x06_31D0;
    pub const DEBRIS_DX: [u16; 2] = [0x18, 0xFFF0];
    pub const FIRE2: u32 = 0x06_315A;
    pub const SMOKE_A: u32 = 0x06_3226;
    pub const SMOKE_B_TASK: u32 = 0x06_327C;
    pub const SMOKE_COUNT: u16 = 0x11;
    pub const SMOKE_DY: u16 = 0x18;
    pub const SND_BLAST: u16 = 0x1021;
    pub const BLAST: u32 = 0x07_7FD6;
    pub const SPARK: u32 = 0x06_30BC;
    pub const SPARK_DX: u16 = 0x1F;
    pub const ATTACK_LIST: u32 = 0x2C_4920;
    pub const ATTACK_CELLS: u32 = 0x2C_4A54;
}

/// Ending of the game: typewriter signs, sweep of the signs, results panel of
/// each player and the ring of lights. Original:
/// `asm/mission/result_ending_gunner_walker_05934e.s` and `BigText_Typewriter`
/// in `asm/enemies/enemy46_drops_banners_046260.s`.
pub mod ending {
    // Typewriter task (`$04737E`).
    pub const TYPEWRITER: u32 = 0x04_737E;
    pub const TYPEWRITER_LOOP: u32 = 0x04_738A;
    pub const TW_DELAY: u32 = 0x30;
    pub const TW_RELOAD: u32 = 0x5C;
    pub const TW_TEXT: u32 = 0x3C;
    pub const TW_AT: u32 = 0x22;
    pub const TW_PALETTE: u32 = 0x16;
    pub const TW_END: u8 = 0xFF;
    /// Fix layer area where it writes (outside it, it ends).
    pub const TW_AREA: (u16, u16) = (0x7000, 0x74FF);
    pub const TW_STEP: u16 = 0x40;
    pub const TW_PALETTE_INIT: u8 = 4;

    /// Signs: position, text, waiting loop and next state ("MISSION", "ALL",
    /// "OVER", "PEACE FOREVER").
    pub const LINES: [(u16, u32, u32, u32); 4] = [
        (0x708F, 0x05_936A, 0x05_9428, 0x05_943A),
        (0x726F, 0x05_9362, 0x05_9468, 0x05_947A),
        (0x734F, 0x05_937A, 0x05_94A8, 0x05_94BA),
        (0x711A, 0x05_9B5A, 0x05_9BB4, 0x05_9BC6),
    ];

    // Sweep of the signs to the left.
    pub const WIPE_LOOP: u32 = 0x05_94D2;
    pub const WIPE_COLUMN: u32 = 0x30;
    pub const WIPE_FROM: u16 = 0xF;
    pub const WIPE_UNTIL: u16 = 5;
    pub const WIPE_BASE: u16 = 0x7000;
    pub const WIPE_PALETTE: u16 = 4;
    /// Rows (in units of `$20`) and texts: first they are cleared, then redrawn
    /// one column further left.
    pub const WIPE_ROWS: [u16; 3] = [4, 0x13, 0x1A];
    pub const WIPE_BLANKS: [u32; 3] = [0x05_9372, 0x05_9366, 0x05_9380];
    pub const WIPE_TEXTS: [u32; 3] = [0x05_936A, 0x05_9362, 0x05_937A];

    // Cifras.
    pub const DIGIT_BASE: u16 = 0x3460;
    pub const DIGIT_LOW: u16 = 0x10;
    pub const DIGIT_BLANK: u16 = 0x0B40;
    pub const DIGIT_STEP: u16 = 0x20;
    pub const TICK_SOUND: u16 = 0x10D8;
    pub const TICK_MASK: u8 = 3;

    // Results panel of a player.
    pub const PLAYER: u32 = 0x98;
    pub const COUNTER: u32 = 0x30;
    pub const BASE: u32 = 0x70;
    pub const SCORE: u32 = 0x72;
    pub const PRISONERS: u32 = 0x76;
    pub const CONTINUES: u32 = 0x77;
    pub const PENDING: u32 = 0x21;
    pub const PLAYING: [u32; 2] = [0x10_E3B8, 0x10_E3B9];
    pub const BASES: [u16; 2] = [0x7040, 0x72A0];
    pub const SCORES: [u32; 2] = [0x10_6E94, 0x10_6E9C];
    pub const CONTINUES_SRC: [u32; 2] = [0x10_E3BA, 0x10_E3BB];
    pub const PRISONERS_SRC: [u32; 2] = [0x10_E3BC, 0x10_E3BD];
    pub const NAMES: [u32; 2] = [0x05_9386, 0x05_9393];
    pub const NAME_AT: u16 = 0xA;
    pub const CONTINUE_LABEL: u32 = 0x05_93A6;
    pub const CONTINUE_AT: u16 = 0xD;
    pub const CONTINUE_NUM_AT: u16 = 0x1AD;
    pub const PRISONER_AT: u16 = 0x10;
    pub const PRISONER_NUM_AT: u16 = 0x1B0;
    pub const BIOS_REGION: u32 = 0x10_FD83;
    pub const PRISONER_ICONS: u32 = 0x05_93CC;
    pub const PRISONER_ICONS_PALETTE: u16 = 9;
    pub const PRISONER_TEXT: u32 = 0x05_93B5;
    pub const PRISONER_TEXT_ATTR: u16 = 0x2300;
    pub const SCORE_LABEL: u32 = 0x05_93A0;
    pub const SCORE_AT: u16 = 0x14;
    pub const SCORE_NUM_AT: u16 = 0x114;
    pub const SCORE_DIGITS: u32 = 8;
    pub const ENTRY_AT: u32 = 0x78;
    pub const TEXT_PALETTE: u8 = 3;
    pub const ROLL_FRAMES: u8 = 0x1E;
    pub const ICON_END: u16 = 0xFF;
    pub const ICON_STEP: u16 = 0x40;

    pub const PANEL_WAIT1: u32 = 0x05_9712;
    pub const CONTINUE_LABEL_STATE: u32 = 0x05_9722;
    pub const PANEL_WAIT2: u32 = 0x05_9746;
    pub const ROLL_CONTINUES: u32 = 0x05_9756;
    pub const ROLL_CONTINUES_LOOP: u32 = 0x05_9762;
    pub const PANEL_WAIT3: u32 = 0x05_9794;
    pub const PANEL_WAIT3_LOOP: u32 = 0x05_97A0;
    pub const PRISONER_LABEL_STATE: u32 = 0x05_97B0;
    pub const PANEL_WAIT4: u32 = 0x05_97FA;
    pub const ROLL_PRISONERS: u32 = 0x05_980A;
    pub const ROLL_PRISONERS_LOOP: u32 = 0x05_9816;
    pub const PANEL_WAIT5: u32 = 0x05_9848;
    pub const PANEL_WAIT5_LOOP: u32 = 0x05_9854;
    pub const SCORE_STATE: u32 = 0x05_9864;
    pub const PANEL_WAIT6: u32 = 0x05_989E;
    pub const HISCORE_STATE: u32 = 0x05_98AE;
    pub const HISCORE_LOOP: u32 = 0x05_98E6;

    // Ending sequence.
    pub const ORBIT_PARENT: u32 = 0x05_9A86;
    pub const ORBIT_OWNER: u32 = 0x10_0800;
    pub const ORBIT_PALETTES: u32 = 0x05_93D8;
    pub const ORBIT_FADE_PARAM: u16 = 1;
    pub const ORBIT_SOUND: u16 = 0x2B;
    pub const SHOW_MISSION: u32 = 0x05_93FA;
    pub const WIPE: u32 = 0x05_94C6;
    pub const PANEL: u32 = 0x05_9666;
    pub const SEQ_WAIT1: u32 = 0x05_993A;
    pub const SEQ_SHOW: u32 = 0x05_994A;
    pub const SEQ_SHOW_LOOP: u32 = 0x05_995A;
    pub const SEQ_WAIT2: u32 = 0x05_996C;
    pub const SEQ_WAIT2_LOOP: u32 = 0x05_9978;
    pub const SEQ_WIPE: u32 = 0x05_9988;
    pub const SEQ_WIPE_LOOP: u32 = 0x05_9998;
    pub const SEQ_WAIT3: u32 = 0x05_99AA;
    pub const SEQ_WAIT3_LOOP: u32 = 0x05_99B6;
    pub const SEQ_PANEL1: u32 = 0x05_99C6;
    pub const SEQ_PANEL1_LOOP: u32 = 0x05_99E2;
    pub const SEQ_PANEL2: u32 = 0x05_99F2;
    pub const SEQ_PANEL2_LOOP: u32 = 0x05_9A08;
    pub const SEQ_FADE_A: u32 = 0x05_9A1A;
    pub const SEQ_FADE_A_LOOP: u32 = 0x05_9A30;
    pub const SEQ_FADE_B: u32 = 0x05_9A40;
    pub const SEQ_FADE_B_LOOP: u32 = 0x05_9A60;
    pub const SEQ_DONE: u32 = 0x05_9A70;
    pub const SEQ_FADE_A_FRAMES: u16 = 0xC8;
    pub const SEQ_FADE_B_FRAMES: u16 = 0x3C;
    pub const SEQ_FADE_B_SETTING: u8 = 0x40;
    pub const SEQ_FADE_PARAM: u16 = 1;
    pub const SEQ_DONE_FLAG: u32 = 0x20;

    // "PEACE FOREVER".
    pub const PEACE_WAIT_LOOP: u32 = 0x05_9B76;
    pub const PEACE_SHOW: u32 = 0x05_9B86;
    pub const PEACE_FRAMES: u16 = 0x2D;

    // Ring of lights: four children spread around the angle.
    pub const ORBIT_CHILD: u32 = 0x05_9B06;
    pub const ORBIT_CHILD_LOOP: u32 = 0x05_9B1C;
    pub const ORBIT_LOOP: u32 = 0x05_9AFE;
    pub const ORBIT_ANGLE: u32 = 0x34;
    pub const ORBIT_SCRIPT: u32 = 0x3C;
    pub const ORBIT_FLIP: u32 = 0x3A;
    /// (script, angle, flip) of each child.
    pub const ORBIT_CHILDREN: [(u32, u16, bool); 4] = [
        (0x24_E208, 0x0000, false),
        (0x24_E030, 0x4000, true),
        (0x24_E208, 0x8000, true),
        (0x24_E030, 0xC000, false),
    ];
    pub const ORBIT_START: u16 = 0x4000;
    pub const ORBIT_SPEED: u16 = 0x100;
    pub const ORBIT_GFX: u16 = 0x15F;
    pub const ORBIT_ZOOM: u32 = 0x24;
    pub const ORBIT_ZOOM_INIT: u16 = 0x180;
    pub const ORBIT_DEPTH: u32 = 0x32;
    pub const ORBIT_X: u32 = 0x22;
    pub const ORBIT_DEPTH_R: i16 = 0xFF;
    pub const ORBIT_X_R: i16 = 0x88;
    pub const ORBIT_X_CENTER: u16 = 0xA0;
}

/// Scene between missions "B" (the descending capsule, the prisoner dropper and
/// the exit with forced scroll) and the camera props. Original: `SceneB_*`,
/// `Cut_Dropper_*` (`asm/mission/cutscene_anim_08ba0c.s`), `Capsule_*`,
/// `MissionEnd_*` (`asm/mission/grunts_capsule_08d184.s`) y `Static_Tmpl188` /
/// `CamProp_Tmpl189/190` / `Lob_Tmpl191`
/// (`asm/mission/critters_rings_08e4e6.s`).
pub mod cutscene {
    /// Cut fade: large sign for `FADE_TIME` frames and then the one that clears
    /// it (`Cut_Fade_08c956`).
    pub const FADE_TIME: u16 = 0x78;
    pub const FADE_TIMER: u32 = 0x70;
    pub const FADE_AT: u16 = 0x70AE;
    pub const FADE_TEXTS: [u32; 2] = [0x2F_4A12, 0x2F_4A22];
    pub const FADE_PAL: u16 = 4;
    pub const FADE_LOOP: u32 = 0x08_C976;
    pub const FADE_SCENE_BUSY: u32 = 0x10_6ED2;
    // Campos comunes.
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const SUB: u32 = 0x26;
    pub const VX: u32 = 0x28;
    pub const VY: u32 = 0x2A;
    pub const SCALE: [u32; 2] = [0x32, 0x33];
    pub const ATTR: u32 = 0x38;
    pub const FLIP: u32 = 0x3A;
    pub const TIMER: u32 = 0x70;
    pub const PARAM_A: u32 = 0x98;
    pub const PARAM_B: u32 = 0x99;
    pub const DONE: u32 = 0x20;
    pub const KEY: u32 = 0x10_6ECE;
    pub const SCENE_BUSY: u32 = 0x10_6ED2;
    pub const CAMERA_B: u32 = 0x10_6F5C;
    pub const IS_PAL: u32 = 0x10_6EAE;
    /// Camera of the props' layer (they move with it).
    pub const PROP_CAMERA: u32 = 0x10_8064;

    // Scene B.
    pub const B_SOUND: u16 = 0x29;
    pub const B_MISSION: u8 = 6;
    pub const B_SCENE: u8 = 0xE;
    pub const SEED_ON: u16 = 0xFFFF;
    /// Scroll speed at the start: (normal, `IS_PAL`).
    pub const B_START_VEL: (u32, u32) = (0x1_8000, 0x1_C000);
    pub const CAPSULE: u32 = 0x08_D3B4;
    /// Stretches: (loop, camera X to go on, normal speed, with `IS_PAL`, next
    /// stretch).
    pub const B_STAGES: [(u32, u16, u32, u32, u32); 6] = [
        (0x08_CED8, 0x0100, 0x1_6000, 0x1_A000, 0x08_CF22),
        (0x08_CF22, 0x1000, 0x1_2000, 0x1_6000, 0x08_CF6C),
        (0x08_CF6C, 0x2B94, 0x1_2000, 0x1_6000, 0x08_CFB6),
        (0x08_CFB6, 0x2D00, 0x1_0000, 0x1_4000, 0x08_D000),
        (0x08_D000, 0x3000, 0x2_0000, 0x2_6000, 0x08_D04A),
        (0x08_D04A, 0x4000, 0x2_0000, 0x2_6000, 0x08_D094),
    ];

    // Scene C (ending with two players): `C_INIT.0` the Japanese version (with
    // banner and text), `C_INIT.1` that of the rest.
    pub const C_SOUND: u16 = 0x2A;
    pub const C_MISSION: u8 = 7;
    pub const C_SCENE: u8 = 0xF;
    pub const C_LOOP: u32 = 0x08_D16E;
    pub const C_BANNER: u32 = 0x08_CC66;
    pub const C_TEXT: u32 = 0x08_CBC6;

    // Banner of scene C.
    pub const BANNER_TIME: u16 = 0xF0;
    pub const BANNER_LOOP: u32 = 0x08_CCA4;
    pub const BANNER_ANIM: u32 = 0x2F_373E;
    pub const BANNER_POS: (u16, u16) = (0xA0, 0xF1);
    /// Graphic common to the banner and the panel; bit of `T::FLAGS` they set.
    pub const PANEL_GFX: u16 = 0x15E;
    pub const PANEL_FLAG: u8 = 1 << 6;
    pub const NO_ATTR: u16 = 0xFFFF;

    // Text panel of scene C: script of rows of fix layer characters (`0` end of
    // row, `$FFFF` end, `$FFFE` changes column, `$FFFD` clears).
    pub const TEXT_LOOP: u32 = 0x08_CC10;
    pub const TEXT_SCRIPT: u32 = 0x2F_4712;
    pub const TEXT_ANIM: u32 = 0x2F_3732;
    pub const TEXT_POS: (u16, u16) = (0xA0, 0x121);
    /// Current row, next character and its address on the fix layer.
    pub const TEXT_ROW: u32 = 0x80;
    pub const TEXT_NEXT: u32 = 0x84;
    pub const TEXT_VRAM: u32 = 0x90;
    pub const TEXT_VRAM_START: u16 = 0x709A;
    pub const TEXT_VRAM_ALT: u16 = 0x709C;
    pub const TEXT_STEP: u16 = 0x40;
    pub const TEXT_END_ROW: u16 = 0;
    pub const TEXT_END: u16 = 0xFFFF;
    pub const TEXT_ALT: u16 = 0xFFFE;
    pub const TEXT_CLEAR: u16 = 0xFFFD;
    /// Character palette: that of those already written, that of those written
    /// one by one and that of groups `$Bxx`/`$Cxx`.
    pub const TEXT_PAL: u16 = 0x9000;
    pub const TEXT_PAL_TYPED: u16 = 0xB000;
    pub const TEXT_PAL_ALT: u16 = 0x4000;
    pub const TEXT_PAL_ALT_GROUPS: [u16; 2] = [0xB00, 0xC00];
    /// Box it clears: (address, character, columns, rows on redrawing, rows on
    /// clearing).
    pub const TEXT_BOX: (u16, u16, u16, u16, u16) = (0x701A, 0x20, 0x28, 4, 2);
    /// The sound driver's reply sets how many characters it writes.
    pub const SOUND_REPLY: u32 = 0x10_6F29;
    pub const TEXT_MAX_TYPED: u8 = 0x20;

    // Prisoner dropper.
    pub const DROPPER: u32 = 0x08_CCEA;
    pub const DROPPER_ATTR: u16 = 0xFFFE;
    pub const DROPPER_FLAG: u8 = 1 << 6;
    pub const DROPPER_GFX: u16 = 0x136;
    pub const DROPPER_SCRIPTS: u32 = 0x2F_455C;
    pub const DROPPER_LAST: u8 = 10;
    pub const DROPPER_LOOP: u32 = 0x08_CD40;
    pub const DROPPER_WAIT: u32 = 0x08_CDA0;
    /// End of mission marker (`MissionEnd_Marker*`, template 156): position,
    /// graphic, scripts, camera advances that change it, frames and speed of
    /// the scroll on rising, camera Y at which it stops, wait and dropper of
    /// the ending (script, speed, position) and states.
    pub const END_MARKER_POS: (u16, u16) = (0xF0, 0x1A0);
    pub const END_MARKER_GFX: u16 = 0x98;
    pub const END_MARKER_ANIMS: [u32; 3] = [0x2F_3960, 0x2F_39DC, 0x2F_39E8];
    pub const END_MARKER_PROGRESS: u32 = 0x10_6F5C;
    pub const END_MARKER_AT: [u16; 2] = [0x4300, 0x433F];
    pub const END_MARKER_UP_FRAMES: u16 = 0x3C;
    pub const END_MARKER_UP_VEL: u32 = 0xFFFF_8000;
    pub const END_MARKER_CAMERA_Y: u32 = 0x10_6F54;
    pub const END_MARKER_STOP_Y: u16 = 0xD8;
    pub const END_MARKER_WAIT: u16 = 0xB4;
    pub const END_MARKER_DROPPER: (u8, u8) = (0x0A, 8);
    pub const END_MARKER_DROPPER_POS: (u16, u16) = (0xA0, 0x100);
    pub const END_MARKER_LOOP: u32 = 0x08_D86E;
    pub const END_MARKER_2: u32 = 0x08_D89A;
    pub const END_MARKER_3: u32 = 0x08_D8C6;
    pub const END_MARKER_UP: u32 = 0x08_D8F4;
    pub const END_MARKER_WAIT_STATE: u32 = 0x08_D938;
    pub const END_MARKER_IDLE: u32 = 0x08_D986;
    /// Object of the cut scene (`Cut_Item_08ce1e`, template 245): attributes,
    /// graphic, script, life (`+$99` frames), loop and return of the
    /// `jsr $08EFB0` left on the stack on removal.
    pub const CUT_ITEM_ATTR: u16 = 0xFFFF;
    pub const CUT_ITEM_FLAG: u8 = 1 << 6;
    pub const CUT_ITEM_GFX: u16 = 0x5F;
    pub const CUT_ITEM_ANIM: u32 = 0x2F_3B2C;
    pub const CUT_ITEM_LOOP: u32 = 0x08_CE46;
    pub const CUT_ITEM_CULL_RET: u32 = 0x08_CE5C;
    pub const DROPPER_FINISH: u32 = 0x08_CDBA;
    pub const DROPPER_EXIT: u32 = 0x08_CDFC;
    pub const DROPPER_FLOOR: i16 = 0x170;
    pub const DROPPER_FINAL: u8 = 0xA;
    pub const DROPPER_SCROLL_END: u16 = 0x1000;
    pub const DROPPER_FINISH_FRAMES: u16 = 0x78;
    pub const DROPPER_EXIT_FRAMES: u16 = 0xA0;
    pub const DROPPER_SETTING: u8 = 0x60;
    pub const DROPPER_FADE: u16 = 4;
    pub const KEY_B: u8 = 0xB;
    pub const KEY_C: u8 = 0xC;
    /// Area where it counts as seen (and on leaving it, it is removed).
    pub const SEEN_BIT: u8 = 1 << 7;
    pub const FLAGS2: u32 = 0x13;
    pub const VIEW_X: (i16, i16) = (0, 0x140);
    pub const VIEW_Y: (i16, i16) = (0x100, 0x1FF);

    // Capsule.
    pub const CAPSULE_ATTR: u16 = 0x8000;
    pub const CAPSULE_GFX: u16 = 0xE;
    pub const CAPSULE_ANIM_FLY: u32 = 0x2F_460C;
    pub const CAPSULE_ANIM_DESCEND: u32 = 0x2F_4628;
    pub const CAPSULE_ANIM_GROUND: u32 = 0x2F_46CA;
    pub const CAPSULE_START: (u16, u16) = (0x120, 0x190);
    pub const CAPSULE_STOP_X: i16 = 0x100;
    pub const CAPSULE_FLY_LOOP: u32 = 0x08_D3F2;
    pub const CAPSULE_DESCEND: u32 = 0x08_D41C;
    pub const CAPSULE_WAIT_GROUND: u32 = 0x08_D450;
    pub const CAPSULE_IDLE: u32 = 0x08_D472;
    pub const CAPSULE_OPEN: u32 = 0x08_D474;
    // Light of the open capsule.
    pub const OPEN_ATTR: u16 = 0xF000;
    pub const OPEN_GFX: u16 = 0xF5;
    pub const OPEN_ANIM: u32 = 0x2F_3904;
    pub const OPEN_OFS: (u16, u16) = (4, 0x20);
    pub const OPEN_VX: u16 = 0x200;
    pub const OPEN_FRAMES: u16 = 4;
    pub const OPEN_FLASH: u32 = 0x08_D4C6;
    pub const FLASH_SCALE: u8 = 0x38;
    pub const FLASH_ANIM: u32 = 0x2F_38F8;
    pub const FADE_IN: u32 = 0x08_D4FE;
    pub const SCALE_STEP: u8 = 2;
    pub const SCALE_FULL: u8 = 0x7F;
    pub const SCALE_MAX: u8 = 0xD0;
    pub const FADE_IN_STOP_X: i16 = 0xA0;
    pub const GLOW_UP: u32 = 0x08_D5A8;
    pub const GLOW: u32 = 0x08_D538;
    pub const GLOW_ANIM: u32 = 0x2F_377E;
    pub const GLOW_LOOP: u32 = 0x08_D54A;
    pub const GLOW_DOWN: u32 = 0x08_D55C;
    pub const GLOW2: u32 = 0x08_D580;
    pub const GLOW2_ANIM: u32 = 0x2F_37DA;
    pub const GLOW2_LOOP: u32 = 0x08_D592;
    /// End of the scene by key: (key, camera X, routine).
    pub const GLOW_EXITS: [(u8, u16, u32); 2] = [(0xB, 0x42C0, 0x08_D670), (0xC, 0x4280, 0x08_D774)];
    // Exit of key 0xC: turns off, falls to the ground and disappears.
    pub const DIM: u32 = 0x08_D774;
    pub const DIM_STEP: u8 = 2;
    pub const DIM_FLOOR: u8 = 0x34;
    pub const DIM_UNTIL_X: u16 = 0x433F;
    pub const DROP_VX: u16 = 0;
    pub const DROP_VY: u16 = 0xFF80;
    pub const DROP_AY: u16 = 0xFFC0;
    pub const ACC_Y: u32 = 0x2E;
    pub const DROP: u32 = 0x08_D7BE;
    pub const VANISH: u32 = 0x08_D7E2;
    pub const VANISH_TIME: u16 = 0x75;

    // Exit of the mission.
    pub const OUT_VEL: [u32; 2] = [0x80, 0x88];
    pub const OUT_ACC: [u32; 2] = [0x84, 0x8C];
    pub const OUT_VEL_INIT: [u32; 2] = [0x2_0000, 0xFFFF_0000];
    pub const OUT_SCALE_STEP: u32 = 0x5C;
    pub const OUT_ANIM: u32 = 0x2F_3910;
    pub const OUT_LOOP: u32 = 0x08_D6A8;
    pub const OUT_MIN_SCALE: u8 = 2;
    pub const END_FLASH: u32 = 0x08_D6EC;
    pub const END_FLASH_GFX: u16 = 0xF4;
    pub const END_FLASH_ANIM: u32 = 0x2F_44F6;
    pub const END_FLASH_FRAMES: u16 = 0x14;
    pub const END_FLASH_LOOP: u32 = 0x08_D70E;
    pub const END_SPAWN: u32 = 0x08_D72A;
    pub const CAM_PROP_189: u32 = 0x08_EDC6;
    pub const END_DROPPER_PARAMS: (u8, u8) = (0xA, 8);
    pub const END_DROPPER_POS: (u16, u16) = (0xA0, 0x100);

    // Props.
    pub const PROP_GFX: u16 = 0xF4;
    pub const CAM_PROP_ANIMS: [u32; 2] = [0x2F_4442, 0x2F_44AE];
    pub const CAM_PROP_LOOP: u32 = 0x08_EDF8;
    pub const STATIC_GFX: u16 = 0x12A;
    pub const STATIC_ANIM: u32 = 0x2F_4426;
    pub const STATIC_LOOP: u32 = 0x08_EDA8;
    pub const LOB_ANIM: u32 = 0x2F_44CA;
    pub const LOB_LAND_ANIM: u32 = 0x2F_44D6;
    pub const LOB_LOOP: u32 = 0x08_EE4E;
    pub const LOB_LANDED: u32 = 0x08_EE7A;
    pub const LOB_FLOOR: i16 = 0x190;
}

/// Cannon (template `$3E`), its flash and its shells.
pub mod cannon {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_Y: u32 = 0x2E;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const FLAGS2: u32 = 0x13;
    pub const FREE: u8 = 1 << 3;
    pub const EXPLODE_BIT: u8 = 1 << 1;
    pub const TIMER_1C: u32 = 0x1C;
    pub const TIMER_1C_INIT: u16 = 0x19;
    /// Hit box (`+$48`), attack list (`+$4C`) and bits `+$6B`.
    pub const HITBOX: u32 = 0x48;
    pub const HITBOXES: [u32; 2] = [0x2C_5958, 0x2C_59AC];
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    pub const ATTACKS: u32 = 0x4C;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const SHELL_FLAG_6B: u8 = 1 << 4;
    /// Health (`+$66`) and the half at which it breaks (`+$80`); `+$82` bit 0 =
    /// broken; `+$83` bit 0 = alternates the side of the shot; `+$84` copy of
    /// the facing; `+$86` X it goes to; `+$72` wait between bursts; `+$74`
    /// shots left; `+$76` shots made.
    pub const LIFE: u32 = 0x66;
    pub const HALF_LIFE: u32 = 0x80;
    pub const BROKEN: u32 = 0x82;
    pub const SIDE: u32 = 0x83;
    pub const FACING_SAVE: u32 = 0x84;
    pub const STOP_X: u32 = 0x86;
    pub const WAIT: u32 = 0x72;
    pub const SHOTS_LEFT: u32 = 0x74;
    pub const SHOTS: u32 = 0x76;
    pub const PARAM: u32 = 0x98;
    pub const PARAM_MASK: u8 = 0x1F;
    /// Tables by difficulty: wait, health, burst and wait within the burst.
    pub const WAIT_TABLE: u32 = 0x2B_8C68;
    pub const LIFE_TABLE: u32 = 0x2B_8B64;
    pub const BURST_TABLE: u32 = 0x2B_8BE6;
    pub const BURST_WAIT_TABLE: u32 = 0x2B_8CEA;
    pub const GFX: u16 = 0x83;
    pub const ATTR_BASE: u16 = 0x100;
    pub const ATTR_FX: u16 = 0xD000;
    pub const ATTR_WRECK: u16 = 0x4000;
    pub const LAYER_KEEP: u16 = 0xFFE3;
    pub const LAYER: u16 = 0x14;
    pub const PART: u32 = 0x07_23D2;
    pub const PART_PARAM: u32 = 0x98;
    /// X margin of the shot and sounds.
    pub const FIRE_X: (i16, i16) = (0x20, 0x120);
    pub const SND_BREAK: u16 = 0x1027;
    pub const SND_FIRE: u16 = 0x1066;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const BREAK_SPAWNS: [u32; 2] = [0x2C_5A76, 0x2C_5A88];
    pub const REGISTER_SPAWN: u32 = 0x2C_5A64;
    pub const MARGINS: u32 = 0x2C_5A54;
    pub const SHELL_MARGINS: u32 = 0x2C_5A5C;
    /// Scripts: entrance, idle, aiming (`[side][broken]`), firing, burst and
    /// wrecked.
    pub const ANIM_ENTER: u32 = 0x2C_5AB2;
    pub const ANIM_IDLE: u32 = 0x2C_5AC6;
    pub const ANIM_AIM: [[u32; 2]; 2] = [[0x2C_5B90, 0x2C_5BB8], [0x2C_5B7C, 0x2C_5BA4]];
    pub const ANIM_FIRE: [[u32; 2]; 2] = [[0x2C_5BCC, 0x2C_5C84], [0x2C_5C28, 0x2C_5CE0]];
    pub const ANIM_BURST: [[u32; 2]; 2] = [[0x2C_5D8C, 0x2C_5E2C], [0x2C_5D3C, 0x2C_5DDC]];
    pub const ANIM_WRECK: u32 = 0x2C_5E7C;
    pub const ANIM_FLASH: u32 = 0x2C_605E;
    pub const ANIM_SHELL: u32 = 0x2C_5E92;
    /// Shell: table (VX, Y acceleration, VY) by shot, attacks, graphics, offset
    /// on leaving and angle → pose (`+$34`).
    pub const SHELL_TABLE: u32 = 0x2C_5A9A;
    pub const SHELL_ATTACKS: u32 = 0x2C_5A00;
    pub const SHELL_GFX: [u16; 2] = [0x167, 0x1D2];
    pub const SHELL_DY: u16 = 0x3C;
    pub const SHELL_DX: [u16; 2] = [0x10, 0xFFF0];
    pub const SHELL_POSE: u32 = 0x34;
    pub const SHELL_ANGLE: (u16, u16) = (0x60, 0xC0);
    pub const SPRITE_A: u32 = 0x16;
    pub const SPRITE_B: u32 = 0x18;
    pub const SPRITE: u32 = 0x14;
    pub const FRAME: u32 = 0x10_6F28;
    /// Estados.
    pub const ENTER_LOOP: u32 = 0x06_3F7C;
    pub const IDLE: u32 = 0x06_3F9E;
    pub const IDLE_LOOP: u32 = 0x06_3FB6;
    pub const AIM: u32 = 0x06_3FD0;
    pub const AIM_LOOP: u32 = 0x06_402C;
    pub const FIRE: u32 = 0x06_406C;
    pub const FIRE_LOOP: u32 = 0x06_40D6;
    pub const BURST_START: u32 = 0x06_40F0;
    pub const BURST: u32 = 0x06_4104;
    pub const BURST_LOOP: u32 = 0x06_4170;
    pub const WRECK: u32 = 0x06_41B2;
    pub const FINISH: u32 = 0x06_4222;
    pub const KILL: u32 = 0x06_422A;
    pub const EXPLODE: u32 = 0x06_4238;
    pub const SHELL: u32 = 0x06_425C;
    pub const SHELL_LOOP: u32 = 0x06_42DA;
    pub const FLASH: u32 = 0x06_437A;
    pub const FLASH_LOOP: u32 = 0x06_43AC;
}


/// Rebel tank (template `$35`): patrols, fires bursts, carries a driver and a
/// turret, and on breaking releases smoke, missiles and debris.
/// `asm/enemies/soldiers/barrel_paratrooper_shield_tank_066000.s`.
pub mod rebel_tank {
    // Campos.
    pub const PARENT: u32 = 0x0C;
    pub const FLAGS12: u32 = 0x12;
    pub const BIT12_1: u8 = 1 << 1;
    pub const FLAGS13: u32 = 0x13;
    pub const HIT: u8 = 1 << 3;
    pub const BIT13_0: u8 = 1 << 0;
    pub const BIT13_1: u8 = 1 << 1;
    pub const TIMER_1C: u32 = 0x1C;
    pub const STATE: u32 = 0x20;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const SPEED: u32 = 0x36;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const FRAME: u32 = 0x44;
    pub const HITBOX: u32 = 0x48;
    pub const NONE: u32 = 0xFFFF_FFFF;
    pub const ATTACKS: u32 = 0x4C;
    pub const SPRITE: u32 = 0x5C;
    pub const FIELD_60: u32 = 0x60;
    pub const HP: u32 = 0x66;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const BIT6B_4: u8 = 1 << 4;
    pub const DIR: u32 = 0x70;
    pub const RANGE: u32 = 0x72;
    pub const TIMER: u32 = 0x74;
    pub const COOLDOWN: u32 = 0x76;
    pub const SHOT_TIMER: u32 = 0x78;
    pub const SHOTS: u32 = 0x7A;
    pub const AIMED: u32 = 0x7B;
    pub const BLAST_ON_WRECK: u32 = 0x7D;
    pub const CELLS_B: u32 = 0x7E;
    pub const TURN_RATE: u32 = 0x7F;
    pub const ANGLE: u32 = 0x82;
    pub const TARGET: u32 = 0x84;
    pub const DRIVER: u32 = 0x88;
    pub const TURRET: u32 = 0x8C;
    pub const TREADS: u32 = 0x90;
    pub const RECOIL: u32 = 0x94;
    pub const TREAD_STEP: u32 = 0x96;
    pub const KIND: u32 = 0x98;
    pub const NO_TURRET: u32 = 0x99;
    pub const START_IDLE: u32 = 0x9A;
    pub const GFX_B: u32 = 0x9B;
    pub const ITEM_FLAG: u32 = 0x9C;
    pub const ITEM_KIND: u32 = 0x9D;
    pub const ITEM_FIELD: u16 = 0x9E;
    pub const ITEM_GATE: u32 = 0x10_E39A;
    pub const PRIO_DEAD: u8 = 0x33;
    pub const PRIO_FREE: u8 = 0x77;

    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const MARGINS: u32 = 0x2C_8B6C;
    pub const MISSILE_MARGINS: u32 = 0x2C_8B7C;
    pub const SND_ENGINE: u16 = 0x109E;
    pub const SND_TURRET_DEAD: u16 = 0x102D;
    pub const SND_DEATH: u16 = 0x1033;
    pub const SND_SMOKE: u16 = 0x1064;

    // Alta.
    pub const GFX: [u16; 2] = [0x1B, 0x1C];
    pub const TIMER_1C_INIT: u16 = 3;
    pub const T_COOLDOWN: u32 = 0x2B_7F76;
    pub const T_SHOT_TIMER: u32 = 0x2B_7FF8;
    pub const T_SHOTS: u32 = 0x2B_807A;
    pub const ATTR_INIT: u16 = 0x8000;
    pub const ATTR_MASK: u16 = 0xFFE3;
    pub const LAYER_14: u16 = 0x14;
    pub const HP_INIT: u16 = 100;
    pub const HITBOX_INIT: u32 = 0x2C_86E0;
    pub const FIELD_60_INIT: u32 = 0x2C_8B18;
    pub const ATTACKS_INIT: u32 = 0x2C_89CC;
    pub const SIDE_X: i16 = 0x100;
    /// Facing and range by the side it enters from.
    pub const SIDES: [(u8, u16); 2] = [(0, 0xE0), (1, 0x60)];
    pub const PIECE: u32 = 0x07_23D2;
    pub const DUST: u32 = 0x07_773E;

    // Poses of the driver and the turret (indices in their script tables).
    pub const TURRET_POSES: u32 = 0x2C_8BC2;
    pub const DRIVER_POSES: u32 = 0x2C_8B96;

    // Estados.
    pub const FALL: u32 = 0x06_8D4C;
    pub const FALL_LOOP: u32 = 0x06_8DBC;
    pub const S_STILL: u32 = 0x2C_8CCE;
    pub const DRIVE: u32 = 0x06_8DDC;
    pub const DRIVE_LOOP: u32 = 0x06_8EF2;
    pub const DRIVE_SPEED: u16 = 0x300;
    pub const S_DRIVE: [u32; 2] = [0x2C_8D6A, 0x2C_8EBA];
    pub const TREAD_TABLES: [u32; 2] = [0x2C_8E8A, 0x2C_8F80];
    pub const IDLE: u32 = 0x06_8F3A;
    pub const IDLE_LOOP: u32 = 0x06_8FAA;
    pub const IDLE_FRAMES: u16 = 0xF;
    pub const TURN: u32 = 0x06_8FE4;
    pub const BRAKE: u32 = 0x06_900A;
    pub const BRAKE_LOOP: u32 = 0x06_9046;
    pub const S_BRAKE: u32 = 0x2C_8FB0;
    pub const RESUME: u32 = 0x06_90EA;
    pub const RESUME_LOOP: u32 = 0x06_9164;
    pub const S_RESUME: u32 = 0x2C_90F4;
    pub const AIM: u32 = 0x06_9190;
    pub const AIM_LOOP: u32 = 0x06_92AC;
    pub const S_AIM: [u32; 2] = [0x2C_92D8, 0x2C_922A];
    pub const AIM_FRAMES: u16 = 0x32;
    pub const RELOAD: u32 = 0x06_92D6;
    pub const FIRE: u32 = 0x06_92E6;
    pub const FIRE_LOOP: u32 = 0x06_93D2;
    pub const S_FIRE: [u32; 2] = [0x2C_94A8, 0x2C_961E];
    pub const FIRE_DONE: u32 = 0x06_942E;
    pub const FIRE_DONE_LOOP: u32 = 0x06_94BC;
    pub const S_LOWER: u32 = 0x2C_93FA;
    pub const DIE: u32 = 0x06_94DC;
    pub const DIE_FLASH: u32 = 0x07_7FD6;
    pub const DIE_FLASH_DX: u16 = 0x20;
    pub const S_HIT_HEAVY: u32 = 0x2C_97CA;
    pub const HIT_STATE: u32 = 0x06_9562;
    pub const S_HIT: u32 = 0x2C_9710;
    pub const HIT_HEAVY: u32 = 0x06_95CA;
    pub const HIT_LOOP: u32 = 0x06_9644;
    pub const WRECK: u32 = 0x06_9698;
    pub const S_WRECK: u32 = 0x2C_9938;
    pub const WRECK_HEAVY: u32 = 0x06_970C;
    pub const S_WRECK_HEAVY: u32 = 0x2C_99DE;
    pub const WRECK_LOOP: u32 = 0x06_978E;
    pub const WRECK_BLAST: u32 = 0x06_97CE;
    pub const FINISH: u32 = 0x06_986A;
    pub const GONE: u32 = 0x06_9872;
    pub const SCREEN_X: i16 = 0x120;

    // Conductor.
    pub const DRIVER_TASK: u32 = 0x06_9880;
    pub const DRIVER_GFX: u16 = 0x1D;
    pub const DRIVER_LOOP: u32 = 0x06_9890;
    pub const BAIL: u32 = 0x06_98AA;
    pub const S_BAIL: [u32; 2] = [0x2C_9B2C, 0x2C_9B88];
    pub const BAIL_LOOP: u32 = 0x06_98EE;
    pub const DRIVER_HIT: u32 = 0x06_9924;
    pub const S_DRIVER_HIT: u32 = 0x2C_997C;
    pub const DRIVER_HIT_LOOP: u32 = 0x06_993C;
    pub const DRIVER_DIE: u32 = 0x06_9966;
    pub const S_DRIVER_DIE: u32 = 0x04_ACFE;
    pub const DRIVER_DIE_LOOP: u32 = 0x06_9984;
    pub const TO_SOLDIER: u32 = 0x06_99B2;
    pub const LAYER_18: u16 = 0x18;
    pub const JUMP: (u16, u16, u16) = (0xFF78, 0x21C, 0xFFB8);
    pub const SOLDIER_FLEE: u32 = 0x05_8F82;
    pub const SOLDIER: u32 = 0x05_724E;
    pub const DRIVER_WRECK: u32 = 0x06_9A18;
    pub const CORPSE: u32 = 0x04_A18C;
    pub const DRIVER_DY: u16 = 0x18;
    pub const DRIVER_DX: u16 = 0xFFF0;

    // Torreta.
    pub const TURRET_TASK: u32 = 0x06_9A32;
    pub const T_TURRET_HP: u32 = 0x2B_7DF0;
    pub const TURRET_LOOP: u32 = 0x06_9A58;
    pub const TURRET_FREE: u32 = 0x06_9AE8;

    // Debris, smoke and missile.
    pub const DEBRIS_TABLES: [u32; 2] = [0x2C_8BFE, 0x2C_8C16];
    pub const T_DEBRIS: u32 = 0x2B_7E72;
    pub const FRAG_DEBRIS: u32 = 0x06_DBD4;
    pub const DEBRIS: u32 = 0x06_9AF8;
    pub const SMOKE: u32 = 0x06_9B40;
    pub const SMOKE_B: u32 = 0x06_9B5A;
    pub const SMOKE_GFX: u16 = 8;
    pub const S_SMOKE: [u32; 2] = [0x2C_9BBE, 0x2C_9C60];
    pub const FX_ATTR: u16 = 0x4000;
    pub const LAYER_1C: u16 = 0x1C;
    pub const SMOKE_LOOP: u32 = 0x06_9B92;
    pub const EXPLOSION_STD: u32 = 0x07_7EFE;
    pub const EXPLOSION_FIRE: u32 = 0x07_7F6A;
    pub const MISSILE: u32 = 0x06_9BCE;
    pub const MISSILE_GFX: u16 = 0x23;
    pub const MISSILE_ANGLE: u16 = 0xC;
    pub const MISSILE_HP: u16 = 5;
    pub const MISSILE_ATTR: u16 = 0xD000;
    pub const T_MISSILE_SPEED: u32 = 0x2B_7EF4;
    pub const TURN_RATES: u32 = 0x2C_8C2E;
    pub const HOME_DELAYS: u32 = 0x2C_8C3E;
    pub const MISSILE_LIFE: u16 = 0x5A;
    pub const S_MISSILE: u32 = 0x2C_9CF8;
    pub const MISSILE_LOOP: u32 = 0x06_9C48;
    pub const MISSILE_FLY: u32 = 0x06_9C5C;
    pub const HOME: u32 = 0x06_9CD0;
    pub const HOME_LOOP: u32 = 0x06_9CE6;
    pub const HOME_RESET: u16 = 0x258;
    pub const MISSILE_EXPLODE: u32 = 0x06_9D34;
    pub const COS: u32 = 0x2C_07AC;
    pub const SIN: u32 = 0x2C_072C;

    // Script calls.
    pub const BLAST_ATTR: u16 = 0x4000;
    pub const SMOKE_COLUMN: u32 = 0x06_2536;
    pub const SMOKE_COLUMN_N: u16 = 0x11;
    pub const SMOKE_COLUMN_DY: u16 = 0x18;
    pub const MISSILE_SMOKE_DY: u16 = 0x30;
    pub const MISSILE_DY: u16 = 0x3E;
    pub const MISSILE_DX: u16 = 0x28;
    pub const DEBRIS_DY: u16 = 0x28;
    pub const DEBRIS_DX: u16 = 0x20;
    pub const ATTACKS_FIRE: u32 = 0x2C_8A74;
    pub const CELLS: [u32; 2] = [0x2C_8C7E, 0x2C_8CA6];
    pub const GFX_E: u16 = 0xE;
    pub const GFX_1A: u16 = 0x1A;
}

/// Scenery of mission 5 (`asm/enemies/bosses/scene5_airship_088a64.s`).
pub mod m5_scenery {
    // Campos.
    pub const SPRITE_ENTRY: u32 = 0x14;
    pub const SPRITE_ON: u32 = 0x16;
    pub const SPRITE_OFF: u32 = 0x18;
    pub const FLAGS12: u32 = 0x12;
    pub const FLAG12_6: u8 = 1 << 6;
    pub const FLAGS13: u32 = 0x13;
    pub const DEAD: u8 = 1 << 0;
    pub const HIT: u8 = 1 << 3;
    pub const BROKEN: u32 = 0x20;
    pub const VARIANT: u32 = 0x21;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_Y: u32 = 0x2A;
    pub const SHRINK_Y: u32 = 0x32;
    pub const SHRINK_X: u32 = 0x33;
    pub const PRIO: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const REC_PTR: u32 = 0x3C;
    pub const HITBOX: u32 = 0x48;
    pub const NO_HITBOX: u32 = 0xFFFF_FFFF;
    pub const ATTACKS: u32 = 0x4C;
    pub const HIT_X: u32 = 0x54;
    pub const HIT_Y: u32 = 0x56;
    pub const ATTACK_KIND: u32 = 0x58;
    pub const HP: u32 = 0x66;
    pub const MARGIN: u32 = 0x70;
    /// In the falling shots, the margins of `items::out_of_view`.
    pub const VIEW_BOX: u32 = 0x70;
    pub const TIMER: u32 = 0x72;
    /// In the children of the tower: two lists of cells.
    pub const CHILD_CELLS: [u32; 2] = [0x70, 0x74];
    pub const WATCH_BYTE: u32 = 0x82;
    pub const WATCH_FLAG: u16 = 0x82;
    pub const TOWER_86: u32 = 0x86;
    pub const TOWER_87: u32 = 0x87;
    pub const PARAM: u32 = 0x98;
    pub const LEDGE_PARAMS: [u32; 2] = [0x98, 0x99];
    pub const P_SHRINK: u32 = 0x9A;
    pub const P_ARMED: u32 = 0x9B;
    pub const P_KIND: u32 = 0x9C;
    pub const P_ANIM: u32 = 0x9D;
    pub const NO_SCRIPT: u32 = 0xFFFF_FFFF;

    // Globales.
    pub const FRAME_FLAG: u32 = 0x10_E39A;
    pub const SCENE: u32 = 0x10_6ECE;
    /// Scene in which the tower collapses at the first hit.
    pub const QUICK_SCENE: u8 = 0x0C;
    pub const CAMERA_X: u32 = 0x10_6F50;
    pub const CAMERA_Y: u32 = 0x10_6F54;
    pub const FRAME_COUNTER: u32 = 0x10_6F28;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const HIT_ANIM: u32 = 0x2E_DEC2;

    // Rutinas creadas.
    pub const EXPLOSION: u32 = 0x07_808A;
    pub const CAMPER_DEBRIS: u32 = 0x06_31D0;
    pub const LEDGE: u32 = 0x07_7228;
    pub const TOWER_PORT: u32 = 0x08_AE56;
    pub const TOWER_WRECK_A: u32 = 0x08_AE0C;
    pub const TOWER_WRECK_B: u32 = 0x08_B07C;
    pub const WALKER_PIECE: u32 = 0x06_DF32;

    // Props fijos A/B (`$088F74`/`$088F8E`).
    pub const STATIC_SCRIPTS: [u32; 2] = [0x2E_DE92, 0x2E_DEA2];
    pub const STATIC_GFX: u16 = 0xCA;
    pub const STATIC_MARGIN: u16 = 0x70;
    pub const STATIC_PRIO: u16 = 0xC000;
    pub const STATIC_LOOP: u32 = 0x08_8FD6;

    // Bunker.
    pub const BUNKER_GFX: u16 = 0xCD;
    pub const BUNKER_MARGIN: u16 = 0x40;
    pub const BUNKER_HP: u16 = 0x28;
    pub const BUNKER_SCRIPT: u32 = 0x2E_DEB2;
    pub const BUNKER_HITBOX: u32 = 0x2E_E7B4;
    pub const BUNKER_SND: u16 = 0x1023;
    pub const BUNKER_DEBRIS: [u32; 2] = [0x2E_F1AC, 0x2E_F298];
    pub const BUNKER_BLITS: u32 = 0x2E_F39C;
    pub const BUNKER_CELLS: u32 = 0x2E_F626;
    pub const BUNKER_LOOP: u32 = 0x08_9046;

    // Camp: tank and three tents.
    pub const DEPOT: u32 = 0x08_9290;
    pub const TENT: u32 = 0x08_9160;
    pub const DEPOT_OFFSET: (u16, u16) = (0x60, 0x24);
    /// `(variant, dx)` of each tent; all go down `TENT_DY`.
    pub const TENTS: [(u8, u16); 3] = [(0, 0), (1, 0x38), (2, 0x80)];
    pub const TENT_DY: u16 = 0x20;
    pub const CAMP_DONE: u32 = 0x08_9158;

    pub const TENT_GFX: u16 = 0xCC;
    pub const TENT_MARGIN: u16 = 0x40;
    pub const TENT_HP: u16 = 0x14;
    /// Two scripts per variant: intact and ruined.
    pub const TENT_SCRIPTS: u32 = 0x2E_DF76;
    pub const TENT_SND: u16 = 0x1030;
    pub const TENT_DEBRIS: u32 = 0x2E_F1D0;
    pub const TENT_CELLS: u32 = 0x2E_F61A;
    pub const TENT_POINTS: u32 = 0x500;
    pub const TENT_LOOP: u32 = 0x08_91B8;
    pub const TENT_RUIN: u32 = 0x08_923A;
    pub const TENT_RUIN_LOOP: u32 = 0x08_9272;

    pub const DEPOT_GFX: u16 = 0xCB;
    pub const DEPOT_MARGIN: u16 = 0x30;
    pub const DEPOT_HP: u16 = 0x64;
    pub const DEPOT_SCRIPT: u32 = 0x2E_E2C6;
    pub const DEPOT_POINTS: u32 = 0x500;
    pub const DEPOT_SND: u16 = 0x1035;
    pub const DEPOT_DEBRIS: u32 = 0x2E_F2EA;
    pub const DEPOT_PRIO: u16 = 0xC000;
    pub const DEPOT_WATCH: u32 = 0x0F_0742;
    pub const DEPOT_ATTACKS: u32 = 0x2E_F00C;
    pub const DEPOT_LOOP: u32 = 0x08_92D0;
    pub const DEPOT_WRECK: u32 = 0x08_9374;
    pub const DEPOT_IDLE: u32 = 0x08_9398;

    // Crates (five variants).
    pub const CRATE_GFX: u16 = 0xD6;
    pub const CRATE_MARGIN: u16 = 0x40;
    pub const CRATE_HP: u16 = 0x14;
    pub const CRATE_PRIO: u16 = 0x8000;
    pub const CRATE_SCRIPTS: u32 = 0x2E_E13C;
    pub const CRATE_WRECK_SCRIPTS: u32 = 0x2E_E150;
    pub const CRATE_SND: u16 = 0x102E;
    pub const CRATE_DEBRIS: u32 = 0x2E_F1D0;
    pub const CRATE_DEBRIS_PRIO: u16 = 0xF000;
    pub const CRATE_POINTS: u32 = 0x500;
    pub const CRATE_LOOP: u32 = 0x08_9CCE;
    pub const CRATE_WRECK: u32 = 0x08_9D34;
    pub const CRATE_WRECK_LOOP: u32 = 0x08_9D70;

    // Indestructible props (`$089D8E`/`$089DA8`) and fixed C (`$089E2C`).
    pub const SOLID_SCRIPTS: [u32; 2] = [0x2E_E164, 0x2E_E176];
    pub const SOLID_GFX: u16 = 0xD7;
    pub const SOLID_MARGIN: u16 = 0x50;
    pub const SOLID_PRIO: u16 = 0x8000;
    pub const SOLID_HP: u16 = 0x7FFF;
    pub const SOLID_LOOP: u32 = 0x08_9DFC;
    pub const STATIC_C_SCRIPT: u32 = 0x2E_E188;
    pub const STATIC_C_GFX: u16 = 0xD7;
    pub const STATIC_C_MARGIN: u16 = 0x90;
    pub const STATIC_C_LOOP: u32 = 0x08_9E70;

    // Row of barrels.
    pub const BARREL: u32 = 0x08_9F46;
    pub const BARRELS: [(u16, u16); 5] = [(0x40, 0x80), (0x90, 0x80), (0x20, 0), (0x80, 0), (0xE0, 0)];
    pub const ROW_BLOWN: u8 = 0xFF;
    pub const ROW_SND: u16 = 0x1028;
    pub const ROW_LOOP: u32 = 0x08_9F1E;
    pub const BARREL_WAKE_X: i16 = 0x140;
    pub const BARREL_GFX: u16 = 0xCD;
    pub const BARREL_MARGIN: u16 = 0x20;
    pub const BARREL_HP: u16 = 1;
    pub const BARREL_HITBOX: u32 = 0x2E_E808;
    pub const BARREL_DEBRIS: [u32; 2] = [0x2E_F1BE, 0x2E_F1E2];
    pub const BARREL_LOOP: u32 = 0x08_9F96;

    // Rain of rocks.
    pub const RAIN_START_Y: i16 = 0x40;
    pub const RAIN_END_Y: i16 = 0x180;
    pub const RAIN_PERIOD: u16 = 0x0F;
    pub const ROCK: u32 = 0x08_A05E;
    pub const RAIN_WAIT: u32 = 0x08_A016;
    pub const RAIN_LOOP: u32 = 0x08_A030;
    pub const ROCK_GFX: u16 = 0xCE;
    pub const ROCK_PRIO: [u16; 2] = [0xC000, 0xF000];
    pub const ROCK_START: (u16, u16) = (0, 0xA0);
    pub const ROCK_SPEED: u16 = 0x10;
    pub const ROCK_SCRIPTS: u32 = 0x2E_E1C4;
    pub const ROCK_END_Y: i16 = 0x200;
    pub const ROCK_LOOP: u32 = 0x08_A0EC;

    // Towers A and B (index 0 and 1).
    pub const TOWER_GFX: [u16; 2] = [0x1DC, 0xD3];
    pub const TOWER_HP: u16 = 0x7FFF;
    pub const TOWER_PRIO: u16 = 0xC000;
    pub const TOWER_WATCH: [u32; 2] = [0x0F_0612, 0x0F_0638];
    pub const PORTS_A: [(u8, u16, u32, u32); 3] = [
        (0, 0x20, 0x2E_F3AC, 0xFFFF_FFFF),
        (0, 0x60, 0x2E_F3C0, 0xFFFF_FFFF),
        (0, 0xA0, 0x2E_F3D4, 0xFFFF_FFFF),
    ];
    pub const PORTS_B: [(u8, u16, u32, u32); 4] = [
        (0, 0xFFE0, 0x2E_F5C8, 0x2E_F5DC),
        (0, 0x20, 0x2E_F49C, 0x2E_F4B0),
        (0, 0x60, 0x2E_F4C4, 0x2E_F4D8),
        (1, 0xA0, 0x2E_F4EC, 0x2E_F500),
    ];
    /// `(dx, dy upwards, parameters)` of the ledge.
    pub const TOWER_LEDGE: [(u16, u16, [u8; 2]); 2] = [(0xEC, 0x80, [0x80, 0x86]), (0x110, 0x48, [0x49, 0x86])];
    pub const TOWER_SCRIPT: [u32; 2] = [0x2E_E1E8, 0x2E_E23C];
    /// Hit box of phase 1 and from phase 2 on.
    pub const TOWER_HITBOX: [u32; 2] = [0x2E_EB50, 0x2E_EBA4];
    pub const TOWER_NEAR_X: i16 = 0xB0;
    /// Hit script of each phase (1 to 4).
    pub const TOWER_HIT_SCRIPTS: [[u32; 4]; 2] = [
        [0x2E_E1D4, 0x2E_E1D4, 0x2E_E1D4, 0x2E_E1FE],
        [0x2E_E228, 0x2E_E228, 0x2E_E252, 0x2E_E27C],
    ];
    pub const TOWER_QUICK_CELLS: [u32; 3] = [0x2E_F6A4, 0x2E_F6C4, 0x2E_F6E4];
    /// Paintings of phases 2, 3, 4 (two commands each).
    pub const TOWER_STAGE_BLITS: [[[u32; 2]; 3]; 2] = [
        [[0x2E_F3E8, 0x2E_F44C], [0x2E_F3FC, 0x2E_F460], [0x2E_F410, 0x2E_F474]],
        [[0x2E_F514, 0x2E_F578], [0x2E_F528, 0x2E_F58C], [0x2E_F53C, 0x2E_F5A0]],
    ];
    /// Script of phases 3 and 4 (`None` = unchanged).
    pub const TOWER_STAGE_SCRIPTS: [[Option<u32>; 2]; 2] = [[None, Some(0x2E_E212)], [Some(0x2E_E266), Some(0x2E_E290)]];
    pub const TOWER_DEBRIS: u32 = 0x2E_F286;
    pub const TOWER_SND_STAGE: u16 = 0x1035;
    pub const TOWER_SND_DOWN: u16 = 0x102F;
    pub const TOWER_BLAST: (u16, u16) = (0xC0, 0x80);
    /// Camera position from which phase 2 starts.
    pub const TOWER_WAKE_CAMERA: [i16; 2] = [0x7D0, 0x950];
    pub const TOWER_LIFE: u32 = 0x2C_06AA;
    pub const TOWER_STAGE_HP: [i16; 2] = [0x29A, 0x14D];
    pub const TOWER_POINTS: u32 = 0x5000;
    pub const TOWER_BLASTS: [(u16, u16); 6] = [(0xC0, 0x80), (0x30, 0x30), (0x70, 0x10), (0x90, 0x40), (0xC0, 0x30), (0x100, 0x40)];
    pub const TOWER_DOWN_BLITS: [[u32; 3]; 2] = [[0x2E_F438, 0x2E_F424, 0x2E_F488], [0x2E_F564, 0x2E_F550, 0x2E_F5B4]];
    pub const TOWER_DOWN_CELLS_A: [u32; 5] = [0x2E_F63E, 0x2E_F66C, 0x2E_F688, 0x2E_F696, 0x2E_F704];
    pub const TOWER_DOWN_CELLS_B: [u32; 4] = [0x2E_F740, 0x2E_F77A, 0x2E_F79A, 0x2E_F704];
    pub const TOWER_WRECK_A_DX: u16 = 0x20;
    pub const TOWER_WRECK_B_OFFSET: (u16, u16) = (0x90, 0x10);
    pub const TOWER_LOOP: [u32; 2] = [0x08_A246, 0x08_A8C4];
    pub const TOWER_STAGE2: [u32; 2] = [0x08_A31C, 0x08_A9B0];
    pub const TOWER_WAIT: [u32; 2] = [0x08_A368, 0x08_AA02];
    pub const TOWER_RUN2: [u32; 2] = [0x08_A3C4, 0x08_AA5E];
    pub const TOWER_STAGE3: [u32; 2] = [0x08_A44C, 0x08_AAF2];
    pub const TOWER_RUN3: [u32; 2] = [0x08_A48E, 0x08_AB40];
    pub const TOWER_STAGE4: [u32; 2] = [0x08_A516, 0x08_ABD4];
    pub const TOWER_RUN4: [u32; 2] = [0x08_A564, 0x08_AC22];
    pub const TOWER_DOWN: [u32; 2] = [0x08_A5C8, 0x08_AC92];

    /// Lights of the tower: `(entry, first step)` of each.
    pub const LAMPS2_ON: [(u16, u16); 2] = [(0x11, 0x1AC), (0x12, 0x1AD)];
    pub const LAMPS2_OFF: [(u16, u16); 2] = [(0x11, 0x81), (0x12, 0x82)];
    pub const LAMPS3_ON: [(u16, u16); 3] = [(0x10, 0x1AB), (0x11, 0x1AC), (0x12, 0x1AD)];
    pub const LAMPS3_OFF: [(u16, u16); 3] = [(0x10, 0x80), (0x11, 0x81), (0x12, 0x82)];
    pub const LAMP_LEN: u16 = 0xFFFF;
    pub const LAMP_MODE: u8 = 1;

    // Thrown projectile.
    pub const THROWN_GFX: [u16; 2] = [0x162, 0xD8];
    pub const THROWN_PRIO: [u16; 2] = [0x8000, 0xFFFF];
    pub const THROWN_SCRIPTS: u32 = 0x2E_E7A8;
    pub const THROWN_VIEW: u32 = 0x2E_F7BC;
    pub const THROWN_LOOP: u32 = 0x08_B2E0;
    pub const THROWN_HEAL_KIND: u8 = 1;
    pub const THROWN_HEAL: u16 = 10;

    // Falling shot (four variants).
    pub const DROP_SCRIPTS: [u32; 4] = [0x2E_E194, 0x2E_E1A0, 0x2E_E1AC, 0x2E_E1B8];
    pub const DROP_VIEWS: [u32; 4] = [0x2E_F7C6, 0x2E_F7D0, 0x2E_F7DA, 0x2E_F7E4];
    pub const DROP_FAR_CAMERA: i16 = 0x670;
    /// `[unarmed, armed]` × `[camera far, near]`.
    pub const DROP_GFX: [[u16; 2]; 2] = [[0x16D, 0x16F], [0xCE, 0x16E]];
    pub const DROP_PRIO: [u16; 2] = [0, 0x1FFF];
    pub const DROP_LOOP: u32 = 0x08_B43A;
}

pub mod final_boss {
    pub const FLAGS: u32 = 0x12;
    /// Bit 1 of `FLAGS`: active body (cleared on dying).
    pub const ACTIVE: u8 = 1 << 1;
    pub const FLAGS2: u32 = 0x13;
    /// Bits of `FLAGS2`: dead, bursts, received.
    pub const DEAD: u8 = 1 << 0;
    pub const EXPLODE: u8 = 1 << 1;
    pub const HIT: u8 = 1 << 3;
    pub const TIMER_1C: u32 = 0x1C;
    pub const TIMER_1C_INIT: u16 = 0xC;
    /// State shared by the halves with the root and their pieces (byte).
    pub const STATE: u32 = 0x20;
    /// Counter of live halves raised every frame (byte).
    pub const ALIVE: u32 = 0x21;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const POSE: u32 = 0x34;
    pub const ATTR: u32 = 0x38;
    pub const LAYER_KEEP: u16 = 0xFFE3;
    pub const FACING: u32 = 0x3A;
    pub const ATTACKS: u32 = 0x48;
    pub const ATTACKS_B: u32 = 0x4C;
    pub const NO_ATTACKS: u32 = 0xFFFF_FFFF;
    pub const FLAGS3: u32 = 0x5A;
    pub const HITBOX: u32 = 0x60;
    pub const HP: u32 = 0x66;
    pub const EDGES: u32 = 0x69;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const FLAG_6B: u8 = 1 << 4;
    pub const TIMER: u32 = 0x70;
    /// Waits of the cannons and of the beam (words).
    pub const CANNON_WAIT: u32 = 0x72;
    pub const BEAM_WAIT: u32 = 0x74;
    /// Frames of the root (byte): how many times the halves have passed.
    pub const TICKS: u32 = 0x76;
    /// Bit 0: the half counts for the root / the piece belongs to the good
    /// half.
    pub const LINKED: u32 = 0x77;
    /// Half: 0 left, 1 right (byte). Piece: its offset table.
    pub const SIDE: u32 = 0x80;
    pub const LIMB_TABLE: u32 = 0x80;
    /// Pose index of the half (byte, +1).
    pub const LIMB_POSE: u32 = 0x82;
    /// Commands of the half to its pieces (bytes): head and four pieces.
    pub const ORDERS: [u32; 5] = [0x84, 0x85, 0x86, 0x87, 0x83];
    pub const ORDER_HEAD: u32 = 0x83;
    /// Piece: priority addition (word) and its order in the half (word).
    pub const PRIO_ADD: u32 = 0x84;
    pub const ORDER_FIELD: u32 = 0x86;
    /// Half: phase of the cannons (byte) and bursts left (byte).
    pub const CANNON_PHASE: u32 = 0x88;
    pub const CANNON_LEFT: u32 = 0x89;
    /// Piece: index (word).
    pub const PART_INDEX: u32 = 0x88;
    /// Half: phase of the beam (byte) and bursts left (byte). Head: its state
    /// (byte).
    pub const BEAM_PHASE: u32 = 0x8A;
    pub const BEAM_LEFT: u32 = 0x8B;
    pub const HEAD_STATE: u32 = 0x8A;
    /// Field of the player (sub-entity) where the height of the hit is left.
    pub const PLAYER_DEPTH: u32 = 0x8E;
    pub const OFFSET: [u32; 2] = [0x90, 0x92];
    pub const BOX: u32 = 0x94;
    pub const SHOT: u32 = 0x98;
    pub const PART_DY: u32 = 0x98;
    pub const DELTA: [u32; 2] = [0x9A, 0x9C];
    /// The half has the attribute of the good side (byte).
    pub const MAIN: u32 = 0x9F;
    /// Sub-entities of the player checked by the body (by side).
    pub const PLAYER_BOXES: [u32; 2] = [0x74, 0x78];
    pub const SCRATCH_FLAG: u32 = 0x10_6ED3;
    pub const BOSS_FLAG: u32 = 0x10_6ED2;
    pub const FRAME: u32 = 0x10_6F28;

    // Root (template 114).
    pub const SND_START: u16 = 0x28;
    pub const SND_LOOP: u16 = 0x1071;
    pub const SND_DIE: u16 = 0x1033;
    pub const SND_EXPLODE: u16 = 0x102F;
    pub const HALF_POS: [(u16, u16); 2] = [(0xFFC0, 0x140), (0x180, 0x1B0)];
    pub const END_WAIT: u16 = 0x1E;

    // Mitades.
    pub const HALF_GFX: [u16; 2] = [0x5B, 0x5C];
    pub const HALF_GFX_ALT: u16 = 0x1E5;
    pub const HALF_WORLD: [(u16, u16); 2] = [(0xEAC, 0xEA), (0xEAC, 0x97)];
    pub const HALF_HP: [u32; 2] = [0x2B_A79E, 0x2B_A820];
    pub const HALF_ATTR: u16 = 0x4001;
    pub const HALF_ATTR_MAIN: u16 = 0x8001;
    pub const HALF_LAYER: u16 = 0x14;
    pub const HALF_HITBOX: u32 = 0x2D_90E4;
    pub const HALF_BOX: u32 = 0x2D_9130;
    pub const HALF_ATTACKS: u32 = 0x2D_898C;
    pub const HALF_ATTACKS_B: u32 = 0x2D_9068;
    pub const HALF_SPEED: u16 = 0xFF40;
    pub const HALF_MARGINS: u32 = 0x2D_90BC;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const ANIM_IDLE: [u32; 2] = [0x2D_9332, 0x2D_9362];
    pub const ANIM_WALK: u32 = 0x2D_9392;
    pub const ANIM_WALK_B: u32 = 0x2D_93CC;
    pub const ANIM_WALK_C: u32 = 0x2D_93EE;
    pub const ANIM_STAND: [u32; 2] = [0x2D_9428, 0x2D_9462];
    pub const ANIM_DIE: u32 = 0x2D_94F0;
    pub const WALK_TIME: u16 = 0x3C;
    pub const SCREEN_X: (i16, i16) = (0x50, 0xF0);
    pub const EXPLOSION_DX: [u16; 3] = [0xFFC8, 0, 0x38];
    pub const ORDER_DEAD: u8 = 5;

    // Attack patterns.
    pub const CANNON_BURSTS: u32 = 0x2B_A9A6;
    pub const CANNON_DELAY: u32 = 0x2B_A924;
    pub const CANNON_REST: u32 = 0x2B_A8A2;
    pub const BEAM_BURSTS: u32 = 0x2B_AC30;
    pub const BEAM_DELAY: u32 = 0x2B_ABAE;
    pub const BEAM_REST: u32 = 0x2B_AB2C;

    // Piezas.
    pub const PART_ANIMS: [u32; 5] = [0x2D_92A6, 0x2D_92BA, 0x2D_92CE, 0x2D_92E2, 0x2D_92F6];
    pub const PART_JUMPS: u32 = 0x2D_9272;
    pub const NO_ANIM: u32 = 0xFFFF_FFFF;
    /// Pieces: (priority addition, order, table, index, script).
    pub const LIMBS: [(u16, u16, u32, u16, u32); 5] = [
        (0, 0x84, 0x2D_9138, 0, 0x2D_9508),
        (0xFFFF, 0x85, 0x2D_9138, 1, 0x2D_961C),
        (0xFFFF, 0x86, 0x2D_9168, 2, 0x2D_9714),
        (0xFFFF, 0x87, 0x2D_9198, 3, 0x2D_9828),
        (0xFFFF, 0x87, 0x2D_9198, 4, 0x2D_990A),
    ];
    pub const HEAD_PART: (u16, u16, u32, u16) = (0, 0x83, 0x2D_91C8, 5);
    pub const HEAD_GFX: u16 = 0x38;
    pub const HEAD_JUMPS: u32 = 0x2D_928E;
    pub const HEAD_BOX: u32 = 0x2D_90CC;
    pub const ANIM_HEAD_IDLE: u32 = 0x2D_A2D0;
    /// Damaged head: state and script of each variant.
    pub const HEAD_HURT: [(u8, u32); 3] = [(2, 0x2D_A2E2), (3, 0x2D_A380), (4, 0x2D_A41E)];
    pub const HEAD_SPARK_STATE: u8 = 4;
    pub const HEAD_DEAD: u8 = 5;
    pub const SND_HEAD_DIE: u16 = 0x1041;
    pub const ANIM_HEAD_DIE: u32 = 0x2C_41EA;
    pub const HEAD_FLASH: u8 = 0x3C;
    pub const HEAD_RESPAWN: u32 = 0x2B_ADB6;
    pub const HEAD_CORPSE_ATTR: u16 = 0xD000;
    pub const HEAD_CORPSE_LAYER: u16 = 0x14;

    // Cannon, shell and effects.
    pub const CANNON_GFX: [u16; 2] = [0x1E6, 0x5D];
    pub const ANIM_CANNON: [u32; 2] = [0x2D_9CBE, 0x2D_9D66];
    pub const ANIM_CANNON_B: u32 = 0x2D_9BB8;
    pub const CANNON_MARGINS: u32 = 0x2D_90C4;
    pub const SHELL_TABLES: [u32; 2] = [0x2B_AE38, 0x2B_AE98];
    pub const SHELL_HP: u16 = 0x32;
    pub const SHELL_ATTACKS: u32 = 0x2D_8A84;
    pub const ANIM_SHELL: u32 = 0x2D_9E36;
    pub const SHELL_FALL_ATTR: u16 = 0xD000;
    pub const SND_CANNON_HIT: u16 = 0x1022;
    pub const CASING_GFX: u16 = 8;
    pub const ANIM_CASING: u32 = 0x2C_4022;
    pub const CASING_ATTR: u16 = 0x4000;
    pub const FX_LAYER: u16 = 0x1C;
    pub const FLAME_GFX: u16 = 0x5E;
    pub const ANIM_FLAME: u32 = 0x2D_997A;
    pub const FLAME_DELTA: (u16, u16) = (0xFFEA, 0x28);
    pub const BEAM_GFX: u16 = 0x1CF;
    pub const ANIM_BEAM: u32 = 0x2D_9A1C;
    pub const BEAM_DELTA: (u16, u16) = (0xFFB0, 0x38);
    pub const DEBRIS_SPEED: u32 = 0x2B_AA28;
    pub const DEBRIS_ATTR: u16 = 0xD000;
    pub const ANIM_DEBRIS: u32 = 0x2D_9A9C;
    pub const ANIM_WRECK_A: u32 = 0x2D_9AEA;
    pub const WRECK_A_DELTA: (u16, u16) = (0xFFC4, 0x28);
    pub const WRECK_A_SPEED: u32 = 0x2B_AAAA;
    pub const ANIM_WRECK_A_FALL: u32 = 0x2D_9B6A;
    pub const WRECK_B_GFX: u16 = 0x39;
    pub const ANIM_WRECK_B: u32 = 0x2D_A526;
    pub const WRECK_B_SPEED: [u32; 2] = [0x2B_ACB2, 0x2B_AD34];
    pub const ANIM_WRECK_B_FALL: u32 = 0x2D_A58A;
    /// Spark: (X speed, Y speed, Y acceleration) of both variants.
    pub const SPARKS: [(u16, u16, u16); 2] = [(0xFFBC, 0x32A, 0xFFCA), (0x111, 0x87F, 0xFF6F)];
    pub const SPARK_GFX: u16 = 0x38;
    pub const ANIM_SPARK: u32 = 0x2_9CA36;
    pub const RAND_JUMPS: u32 = 0x2D_9322;
    pub const SHIFT_X: [u16; 2] = [0xFFD8, 0xFFD0];
    pub const EXPLODE_ATTR: u16 = 0x4000;
    pub const PUFF_ATTR: u16 = 0xC000;
    pub const PUFF_GFX: u16 = 0x148;
    pub const ANIM_PUFF: u32 = 0x2C_3F0A;

    // Script calls.
    pub const SND_BEAM: u16 = 0x1064;
    pub const BEAM_SPAWN: [(u16, u16); 2] = [(0xFFD6, 0x40), (0xFFF0, 0x16)];
    pub const SND_WRECK: u16 = 0x1066;
    pub const DEBRIS_SPAWN: u32 = 0x2D_91F8;
    pub const SHRAPNEL: u32 = 0x06_DD5C;
    pub const SHRAPNEL_COUNT: u16 = 16;
    pub const SMOKE_COLUMN: u16 = 0x10;
    pub const SMOKE_COLUMN_DY: u16 = 0x18;
    pub const ATTACK_LIST: u32 = 0x2D_8F1C;
    pub const ATTACK_CELLS: u32 = 0x2D_920A;
    pub const SND_CANNON: u16 = 0x10C6;
    pub const SND_WRECK_B: u16 = 0x10A4;
    pub const PUFFS: [(u16, u16); 3] = [(0xFFF0, 0xE), (0xFFF4, 0xFFFE), (4, 0xFFFE)];

    // Rutinas.
    pub const LEFT: u32 = 0x07_1160;
    pub const RIGHT: u32 = 0x07_122E;
    pub const WAIT_LOOP: u32 = 0x07_10F2;
    pub const WAIT: u32 = 0x07_10DC;
    pub const END: u32 = 0x07_111C;
    pub const END_LOOP: u32 = 0x07_1132;
    pub const INTRO_LOOP: u32 = 0x07_1388;
    pub const SNAP_IDLE: u32 = 0x07_13A2;
    pub const IDLE: u32 = 0x07_13AC;
    pub const IDLE_LOOP: u32 = 0x07_13F0;
    pub const WALK: u32 = 0x07_1448;
    pub const WALK_LOOP: u32 = 0x07_146E;
    pub const WALK_B: u32 = 0x07_14A4;
    pub const WALK_B_LOOP: u32 = 0x07_14B6;
    pub const WALK_C: u32 = 0x07_14E4;
    pub const WALK_C_LOOP: u32 = 0x07_14F6;
    pub const STAND_LOOP: u32 = 0x07_155E;
    pub const DIE: u32 = 0x07_1582;
    pub const DIE_LOOP: u32 = 0x07_15C2;
    pub const EXPLODE_STATE: u32 = 0x07_15FA;
    pub const RESET_PARTS: u32 = 0x07_16B6;
    pub const FINISH: u32 = 0x07_16EA;
    pub const GONE: u32 = 0x07_16F2;
    pub const PART_LOOP: u32 = 0x07_1748;
    pub const HEAD: u32 = 0x07_1940;
    pub const LIMB: [u32; 5] = [0x07_186E, 0x07_1898, 0x07_18C2, 0x07_18EC, 0x07_1916];
    pub const PART: u32 = 0x07_23D2;
    pub const HEAD_IDLE: u32 = 0x07_1976;
    pub const HEAD_IDLE_LOOP: u32 = 0x07_19A6;
    pub const HEAD_HIT_LOOP: u32 = 0x07_1A00;
    pub const HEAD_SPRITE_C: u32 = 0x07_1A7A;
    pub const HEAD_DIE: u32 = 0x07_1A90;
    pub const HEAD_DIE_LOOP: u32 = 0x07_1ACC;
    pub const HEAD_FLASH_STATE: u32 = 0x07_1B04;
    pub const HEAD_FLASH_LOOP: u32 = 0x07_1B10;
    pub const HEAD_RESPAWN_STATE: u32 = 0x07_1B56;
    pub const HEAD_RESPAWN_LOOP: u32 = 0x07_1B6C;
    pub const HEAD_DIE_B: u32 = 0x07_1B9A;
    pub const CANNON: u32 = 0x07_1BE6;
    pub const CANNON_ALT: u32 = 0x07_1BF6;
    pub const CANNON_LOOP: u32 = 0x07_1C32;
    pub const CANNON_SHELL: u32 = 0x07_1C84;
    pub const SHELL_LOOP: u32 = 0x07_1CF6;
    pub const SHELL_FALL_LOOP: u32 = 0x07_1D0C;
    pub const CANNON_HIT: u32 = 0x07_1DBA;
    pub const CANNON_B: u32 = 0x07_1DC8;
    pub const CANNON_B_LOOP: u32 = 0x07_1DFE;
    pub const CASING: u32 = 0x07_1E50;
    pub const CASING_LOOP: u32 = 0x07_1E88;
    pub const FLAME: u32 = 0x07_1EB6;
    pub const BEAM: u32 = 0x07_1EE6;
    pub const BEAM_LOOP: u32 = 0x07_1F08;
    pub const DEBRIS: u32 = 0x07_1F72;
    pub const DEBRIS_LOOP: u32 = 0x07_1FC0;
    pub const WRECK_A: u32 = 0x07_201A;
    pub const WRECK_A_LOOP: u32 = 0x07_203C;
    pub const WRECK_A_FALL: u32 = 0x07_20A6;
    pub const WRECK_A_FALL_LOOP: u32 = 0x07_20EA;
    pub const WRECK_B: u32 = 0x07_2144;
    pub const WRECK_B_LOOP: u32 = 0x07_2176;
    pub const WRECK_B_FALL: u32 = 0x07_21EA;
    pub const WRECK_B_FALL_LOOP: u32 = 0x07_2224;
    pub const SPARK: u32 = 0x07_229C;
    pub const SPARK_LOOP: u32 = 0x07_22D8;
    pub const SHIFT_EXPLODE: [u32; 2] = [0x07_231E, 0x07_2326];
    pub const FLUSH_EXPLODE: u32 = 0x07_233A;
    pub const EXPLODE_C: u32 = 0x07_2364;
    pub const PUFF: u32 = 0x07_2388;
    pub const PUFF_LOOP: u32 = 0x07_23BA;
    pub const CORPSE: u32 = 0x04_A18C;
    pub const EXPLOSION: u32 = 0x07_7FD6;
    pub const SMOKE: u32 = 0x06_2536;
    pub const PARA_SMOKE: u32 = 0x06_6B6C;
}

pub mod m5_tank {
    pub const FLAGS2: u32 = 0x13;
    pub const DEAD: u8 = 1 << 0;
    pub const BLAST: u8 = 1 << 1;
    pub const HIT: u8 = 1 << 3;
    pub const TIMER_1C: u32 = 0x1C;
    /// Signal of the cannon (byte): 0 aims, 1 fires. `+$21`: the burst is over.
    pub const SIGNAL: u32 = 0x20;
    pub const SIGNAL_DONE: u32 = 0x21;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_Y: u32 = 0x2E;
    pub const ANGLE: u32 = 0x34;
    pub const SPEED: u32 = 0x36;
    pub const ATTR: u32 = 0x38;
    pub const LAYER_KEEP: u16 = 0xFFE3;
    pub const ANIM_RATE: u32 = 0x44;
    pub const ANIM_RATE_2: u32 = 0x45;
    pub const ATTACKS: u32 = 0x48;
    pub const ATTACKS_B: u32 = 0x4C;
    pub const NONE: u32 = 0xFFFF_FFFF;
    pub const FLAGS3: u32 = 0x5A;
    pub const GOAL_X: u32 = 0x5C;
    pub const HITBOX: u32 = 0x60;
    pub const HP: u32 = 0x66;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const TIMER: u32 = 0x70;
    pub const COUNT: u32 = 0x72;
    /// Direction (bit 0) and script variant of the tank (bytes).
    pub const DIR: u32 = 0x73;
    pub const VARIANT: u32 = 0x74;
    /// Phase of the tank (byte): 0 advances, 1 moves back, 2 stops, 5 without a
    /// turret, 6 sinking.
    pub const PHASE: u32 = 0x75;
    /// Pose index copied by the pieces (byte).
    pub const POSE: u32 = 0x76;
    /// Sprite offset (signed bytes).
    pub const SHAKE: [u32; 2] = [0x77, 0x78];
    pub const SHOT_ID: u32 = 0x79;
    pub const GUN_Y: [u32; 2] = [0x7A, 0x7B];
    pub const PRIO_ADD: u32 = 0x7C;
    pub const DIRECTION: u32 = 0x7E;
    pub const TURN: u32 = 0x80;
    pub const HP_RETREAT: u32 = 0x82;
    pub const CREW: u32 = 0x88;
    pub const POSE_SCRIPTS: u32 = 0x8C;
    pub const WATCH_TIMER: u32 = 0x90;
    pub const PATH: u32 = 0x90;
    pub const WATCH: u32 = 0x92;
    pub const RELOAD: u32 = 0x93;
    pub const ROCKET_KIND: u32 = 0x94;
    pub const PATH_POS: u32 = 0x94;
    pub const PATH_STEP: u32 = 0x96;
    pub const AMMO: u32 = 0x98;
    pub const SCRATCH_FLAG: u32 = 0x10_6ED3;
    pub const BOSS_FLAG: u32 = 0x10_6ED2;

    // Tank.
    pub const SND_START: u16 = 0x28;
    pub const SND_ENGINE: u16 = 0x1073;
    pub const GFX: u16 = 0xEC;
    pub const GFX_B: u16 = 0xED;
    pub const ATTACKS_IDLE: u32 = 0x2D_AB18;
    pub const ATTACKS_DRIVE: u32 = 0x2D_AA24;
    pub const TANK_ATTACKS: u32 = 0x2D_A784;
    pub const TANK_HITBOX: u32 = 0x2D_B018;
    pub const TANK_HP: u32 = 0x2B_AEF8;
    pub const TANK_HP_RETREAT: u32 = 0x2B_AF7A;
    pub const START_SPEED: u16 = 0x140;
    pub const DRIVE_ANIMS: u32 = 0x2D_B11C;
    pub const TURN_ANIMS: u32 = 0x2D_B0FC;
    pub const RETREAT_ANIMS: u32 = 0x2D_B13C;
    pub const GOAL_WORLD: (u16, u16) = (0x1050, 0xCF);
    pub const EDGE_X: (i16, i16) = (0xA0, 0x118);
    pub const NEAR_X: i16 = 0x98;
    pub const SND_PHASE2: u16 = 0x10A7;
    pub const ANIM_PHASE2: u32 = 0x2D_B5A4;
    pub const WATCH_TIME: u32 = 0x2B_B07E;
    pub const WATCH_LIST: u32 = 0x0E_E1B4;
    pub const TURRET_WATCH_LIST: u32 = 0x0E_E1DA;
    pub const WATCH_FLAG: u16 = 0x92;
    pub const RETREAT_SPAWN: u32 = 0x2D_B268;
    pub const SND_RETREAT: u16 = 0x1032;
    pub const SND_DIE: u16 = 0x1033;
    pub const ANIM_DIE: u32 = 0x2D_B6CE;
    pub const ANIM_SINK: u32 = 0x2D_B6DE;
    pub const SND_EXPLODE: u16 = 0x102F;
    pub const EXPLOSION_DX: [u16; 3] = [0xFFC8, 0, 0x38];
    pub const REVIVE_HP: u16 = 0x14;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const CELLS_TURRET: u32 = 0x2D_B2DE;
    pub const CELLS_DIE: u32 = 0x2D_B364;

    // Piezas.
    pub const HULL_SCRIPTS: u32 = 0x2D_B15C;
    pub const HULL_ATTACKS: u32 = 0x2D_ADB4;
    pub const HULL_HP: u16 = 0x64;
    pub const ANIM_HULL: u32 = 0x2D_B6EE;
    pub const CABIN_SCRIPTS: u32 = 0x2D_B178;
    pub const ANIM_CABIN: u32 = 0x2D_B732;
    pub const LAUNCHER_SCRIPTS: u32 = 0x2D_B194;
    pub const LAUNCHER_GFX: u16 = 0xEE;
    pub const ANIM_LAUNCHER: u32 = 0x2D_B8D6;
    pub const SALVO: u32 = 0x2B_B286;
    pub const SALVO_WAIT: u32 = 0x2B_B308;
    pub const ROCKET_WAIT: u32 = 0x2B_B38A;
    pub const TURRET_HP: u32 = 0x2B_AFFC;
    pub const TURRET_HITBOX: u32 = 0x2D_B0B0;
    pub const TANK_HITBOX_B: u32 = 0x2D_B064;
    pub const ANIM_TURRET: u32 = 0x2D_BA40;
    pub const AIM_TIME: u32 = 0x2B_B182;
    pub const ANIM_AIM: u32 = 0x2D_BA5A;
    pub const RECOIL_TIME: u32 = 0x2B_B204;
    pub const ANIM_RECOIL: u32 = 0x2D_BA66;
    pub const SND_TURRET_DIE: u16 = 0x102C;
    pub const ANIM_TURRET_WRECK: u32 = 0x2D_BA94;
    pub const GUN_WAIT: u32 = 0x2B_B40C;
    pub const GUN_BURSTS: u32 = 0x2B_B592;
    pub const GUN_AMMO: u32 = 0x2B_B614;
    pub const GUN_SCRIPTS: u32 = 0x2D_B1B0;
    pub const ANIM_GUN: u32 = 0x2D_BABC;
    pub const GUN_FIRE_WAIT: [u32; 2] = [0x2B_B510, 0x2B_B48E];
    pub const GUN_FIRE_ANIMS: u32 = 0x2D_B1CC;
    pub const ANIM_CASING: u32 = 0x2D_BD1C;
    pub const CASING_ATTR: u16 = 0x8000;
    pub const ANIM_CASING_GROUND: u32 = 0x2D_BDDC;
    pub const ROCKET_GFX: u16 = 0x23;
    pub const ANIM_ROCKET: u32 = 0x2D_BDEE;
    pub const SND_ROCKET: u16 = 0x10A4;
    pub const ROCKET_MARGINS: u32 = 0x2D_B010;
    pub const ROCKET_SPEED: u16 = 0x400;
    pub const ROCKET_PATHS: [u32; 2] = [0x2D_B228, 0x2D_B248];
    pub const PATHS: u32 = 0x2D_B1E8;
    pub const ANIM_ROCKET_FLY: u32 = 0x2D_BE40;
    pub const SND_ROCKET_HIT: u16 = 0x1022;
    pub const MUZZLE_GFX: u16 = 0xEF;
    pub const MUZZLE_ATTACKS: [u32; 2] = [0x2D_AF54, 0x2D_AEB0];
    pub const ANIM_MUZZLE: [u32; 5] = [0x2D_C374, 0x2D_C406, 0x2D_C4BC, 0x2D_C50C, 0x2D_C5AE];
    pub const SND_MUZZLE: u16 = 0x10C6;
    pub const MUZZLE_BURSTS: u32 = 0x2B_B100;
    pub const FRAG_TABLES: [u32; 2] = [0x2B_B696, 0x2B_B6A6];
    pub const SMOKE_GFX: u16 = 0x193;
    pub const ANIM_SMOKE: u32 = 0x2D_C616;
    pub const EXPLOSION_SPAWN: u32 = 0x2D_B28C;
    pub const DEBRIS_SPAWN: u32 = 0x2D_B27A;
    pub const SND_EXPLOSION_B: u16 = 0x1021;
    pub const SND_FRAG: u16 = 0x10EA;
    /// Scrap: (`+$9B`, `+$9C`, `+$9D`, dx, `+$44`) of each piece.
    pub const SCRAP: [(u8, u8, u8, u16, Option<u8>); 3] =
        [(1, 0xC8, 0, 0xFFD8, None), (0xA, 0, 0x28, 0xFFF8, Some(4)), (6, 0xA, 0, 0x18, Some(8))];

    // Rutinas.
    pub const DRIVE: u32 = 0x07_30BC;
    pub const DRIVE_LOOP: u32 = 0x07_311A;
    pub const TURN_STATE: u32 = 0x07_3148;
    pub const TURN_LOOP: u32 = 0x07_318A;
    pub const RETREAT: u32 = 0x07_31B4;
    pub const RETREAT_LOOP: u32 = 0x07_3226;
    pub const PAUSE: u32 = 0x07_325E;
    pub const PAUSE_LOOP: u32 = 0x07_3278;
    pub const PHASE2: u32 = 0x07_3290;
    pub const PHASE2_LOOP: u32 = 0x07_32AC;
    pub const PHASE3: u32 = 0x07_32E8;
    pub const PHASE3_LOOP: u32 = 0x07_3312;
    pub const DIE: u32 = 0x07_340A;
    pub const DIE_LOOP: u32 = 0x07_3436;
    pub const SINK: u32 = 0x07_3454;
    pub const SINK_LOOP: u32 = 0x07_3466;
    pub const EXPLODE: u32 = 0x07_3484;
    pub const FINISH: u32 = 0x07_34F4;
    pub const GONE: u32 = 0x07_34FC;
    pub const PART: u32 = 0x07_23D2;
    pub const HULL: u32 = 0x07_350A;
    pub const HULL_LOOP: u32 = 0x07_3548;
    pub const PART_EXPLODE: u32 = 0x07_35A6;
    pub const CABIN: u32 = 0x07_35B8;
    pub const CABIN_LOOP: u32 = 0x07_3624;
    pub const CABIN_LOOP_B: u32 = 0x07_363E;
    pub const CREW_TASK: u32 = 0x06_A7DE;
    pub const LAUNCHER: u32 = 0x07_3688;
    pub const LAUNCHER_LOOP: u32 = 0x07_36DC;
    pub const TURRET: u32 = 0x07_375C;
    pub const TURRET_LOOP: u32 = 0x07_37A0;
    pub const TURRET_FIRE: u32 = 0x07_3804;
    pub const AIM: u32 = 0x07_3814;
    pub const AIM_LOOP: u32 = 0x07_383C;
    pub const RECOIL: u32 = 0x07_3866;
    pub const RECOIL_LOOP: u32 = 0x07_3880;
    pub const RECOIL_LOOP_B: u32 = 0x07_38A8;
    pub const TURRET_DIE: u32 = 0x07_38D6;
    pub const TURRET_WRECK: u32 = 0x07_38DA;
    pub const TURRET_WATCH: u32 = 0x07_391A;
    pub const TURRET_WRECK_LOOP: u32 = 0x07_3934;
    pub const GUN: u32 = 0x07_3952;
    pub const GUN_ARM: u32 = 0x07_39A4;
    pub const GUN_LOOP: u32 = 0x07_39AA;
    pub const GUN_FIRE: u32 = 0x07_3A32;
    pub const GUN_FIRE_LOOP: u32 = 0x07_3A92;
    pub const CASING: u32 = 0x07_3AEE;
    pub const CASING_LOOP: u32 = 0x07_3B2C;
    pub const CASING_GROUND: u32 = 0x07_3B62;
    pub const CASING_GROUND_LOOP: u32 = 0x07_3B74;
    pub const CASING_EXPLODE: u32 = 0x07_3B92;
    pub const ROCKET: u32 = 0x07_3BAC;
    pub const ROCKET_LOOP: u32 = 0x07_3BD8;
    pub const ROCKET_FLY: u32 = 0x07_3C28;
    pub const ROCKET_FLY_LOOP: u32 = 0x07_3CBA;
    pub const ROCKET_EXPLODE: u32 = 0x07_3D76;
    pub const MUZZLE: u32 = 0x07_3E5C;
    pub const MUZZLE_A: u32 = 0x07_3E66;
    pub const MUZZLE_LOOPS: [u32; 5] = [0x07_3E80, 0x07_3EE2, 0x07_3F2C, 0x07_3F82, 0x07_3FB4];
    pub const MUZZLE_STATES: [u32; 5] = [0x07_3E66, 0x07_3ED0, 0x07_3EF8, 0x07_3F5E, 0x07_3F9A];
    pub const MISSILE_LOOP: u32 = 0x07_400E;
    pub const MISSILE_FALL: u32 = 0x07_4026;
    pub const FRAG: u32 = 0x07_405C;
    pub const SMOKE: u32 = 0x07_40C4;
    pub const SMOKE_LOOP: u32 = 0x07_40E0;
    pub const SCRAP_TASK: u32 = 0x03_FE5A;
    pub const EXPLOSION_A: u32 = 0x07_7F6A;
    pub const EXPLOSION_B: u32 = 0x07_7FD6;
}

pub mod mortar {
    pub const FLAGS_12: u32 = 0x12;
    pub const FLAGS_13: u32 = 0x13;
    pub const TIMER_1C: u32 = 0x1C;
    /// Signal to the crew (byte): `$FF` = the tank has died.
    pub const SIGNAL: u32 = 0x20;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const POSE: u32 = 0x3B;
    pub const ATTACKS: u32 = 0x48;
    pub const ATTACKS_B: u32 = 0x4C;
    pub const NONE: u32 = 0xFFFF_FFFF;
    pub const HIT_KIND: u32 = 0x58;
    pub const FLAGS3: u32 = 0x5A;
    pub const SAVED: u32 = 0x5C;
    pub const HITBOX: u32 = 0x60;
    pub const HP: u32 = 0x66;
    pub const TIMER: u32 = 0x70;
    /// Direction of travel (byte) and stopping X (`+$74`).
    pub const DIR: u32 = 0x72;
    pub const GOAL_X: u32 = 0x74;
    pub const BIG: u32 = 0x78;
    pub const DAMAGED: u32 = 0x79;
    pub const HALF_HP: u32 = 0x7A;
    pub const DAMAGED_ANIM: u32 = 0x7C;
    pub const DX: u32 = 0x80;
    pub const DY: u32 = 0x82;
    pub const INDEX: u32 = 0x86;
    pub const SAVED_FACING: u32 = 0x87;
    pub const PRIO_ADD: u32 = 0x88;
    pub const KILLS: u32 = 0x90;
    pub const FLASH: u32 = 0x91;
    pub const PARAMS: u32 = 0x98;
    pub const STOPPED: u32 = 0x9B;

    pub const GFX: u16 = 0x2C;
    pub const HP_TABLE: u32 = 0x2B_8610;
    pub const LAYER: u16 = 0x8;
    pub const CREWS: u32 = 0x2C_56A8;
    pub const ATTACK_LIST: u32 = 0x2C_5356;
    pub const HITBOX_CART: u32 = 0x2C_55EE;
    pub const SND_ENGINE: u16 = 0x10A5;
    pub const ATTACKS_MOVE: u32 = 0x2C_544E;
    pub const SPEED: [u16; 2] = [0xFF40, 0x180];
    pub const ANIM_MOVE: [u32; 2] = [0x2C_5828, 0x2C_5856];
    pub const ANIM_STOP: [u32; 2] = [0x2C_58E0, 0x2C_58FE];
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const HIT_GRENADE: u8 = 4;
    pub const LEFT_EDGE: i16 = -0x80;
    pub const MARGINS: u32 = 0x2C_55E6;
    pub const ANIM_DIE: u32 = 0x2C_5918;
    pub const SND_WRECK: u16 = 0x102F;
    pub const SMOKE_COUNT: u16 = 0xC;
    pub const SMOKE_DY: u16 = 0x18;
    pub const SHRAPNEL: u32 = 0x06_DD5C;
    pub const SHRAPNEL_COUNT: u16 = 16;
    pub const CREW_GFX: u16 = 0xE;
    pub const SHELL_ANIMS: u32 = 0x2C_5698;
    pub const ANIM_TURN: u32 = 0x29_BF34;
    pub const FIRE_WAIT: u32 = 0x2B_8818;
    pub const ANIM_FIRE: u32 = 0x29_BA70;
    pub const ANIM_CREW_DIE: u32 = 0x04_B136;
    pub const FLING: u32 = 0x2C_5718;
    pub const CREW_HITBOX: u32 = 0x2C_563A;
    pub const POSE_DY: u32 = 0x2C_5820;
    pub const SND_DEBRIS: u16 = 0x1033;
    pub const SND_DEBRIS_B: u16 = 0x1023;
    pub const DEBRIS_SPAWN: u32 = 0x2C_5686;
    pub const REGISTER_ATTACKS: u32 = 0x2C_5542;
    /// Footprints: [small, large] × [right, left].
    pub const CELLS: [[u32; 2]; 2] = [[0x2C_5730, 0x2C_576C], [0x2C_57A8, 0x2C_57E4]];

    pub const PART: u32 = 0x07_23D2;
    pub const CHILD: u32 = 0x06_3BC2;
    pub const ACTIVE: u32 = 0x06_3726;
    pub const ACTIVE_LOOP: u32 = 0x06_3754;
    pub const MOVE: u32 = 0x06_376E;
    pub const MOVE_LOOP: u32 = 0x06_37B4;
    pub const DIE: u32 = 0x06_388A;
    pub const DIE_LOOP: u32 = 0x06_38B8;
    pub const WRECK: u32 = 0x06_3904;
    pub const FINISH: u32 = 0x06_3942;
    pub const GONE: u32 = 0x06_3952;
    pub const SHELL: u32 = 0x06_39D2;
    pub const SHELL_LOOP: u32 = 0x06_39FC;
    pub const TURN: u32 = 0x06_3A1C;
    pub const TURN_LOOP: u32 = 0x06_3A2E;
    pub const AIM: u32 = 0x06_3A4A;
    pub const AIM_LOOP: u32 = 0x06_3AA6;
    pub const CREW_DIE: u32 = 0x06_3AC2;
    pub const CREW_DIE_LOOP: u32 = 0x06_3AE0;
    pub const CREW_FLUNG: u32 = 0x06_3BB6;
    pub const CHILD_LOOP: u32 = 0x06_3BD0;
    pub const EXPLOSION_B: u32 = 0x07_7FD6;
    pub const SMOKE: u32 = 0x06_2536;
}

pub mod convoy {
    pub const FLAGS_12: u32 = 0x12;
    pub const FLAGS_13: u32 = 0x13;
    pub const BLAST: u8 = 1 << 1;
    pub const HIT: u8 = 1 << 3;
    /// Command to the gunner (byte, `$F` = none; 8 reloads, 9 dies) and state
    /// the gunner sends back (`+$21`).
    pub const ORDER: u32 = 0x20;
    pub const STATE: u32 = 0x21;
    pub const NO_ORDER: u8 = 0xF;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const ATTACKS: u32 = 0x48;
    pub const ATTACKS_B: u32 = 0x4C;
    pub const NONE: u32 = 0xFFFF_FFFF;
    pub const HP: u32 = 0x66;
    pub const TIMER: u32 = 0x70;
    pub const WAIT: u32 = 0x72;
    pub const SHOTS: u32 = 0x74;
    pub const KIND: u32 = 0x78;
    pub const GUNNER: u32 = 0x79;
    pub const GOAL_X: u32 = 0x80;
    pub const BOUNCES: u32 = 0x80;
    pub const MAX_VX: u32 = 0x82;
    pub const TRAVEL: u32 = 0x84;
    pub const FIRED: u32 = 0x84;
    pub const AIM: u32 = 0x88;
    pub const MOVING: u32 = 0x8E;
    pub const EXHAUST_DX: u32 = 0x90;
    pub const PARAMS: u32 = 0x98;
    /// Vehicle counts (current and new) of both classes, and retreat signals.
    pub const COUNT: [(u32, u32); 2] = [(0x10_E276, 0x10_E277), (0x10_E278, 0x10_E279)];
    pub const RETREAT: [(u32, u8); 2] = [(0x10_E27A, 0x34), (0x10_E27B, 0x35)];

    pub const GFX: [u16; 2] = [0x44, 0x146];
    pub const HP_TABLE: [u32; 2] = [0x2B_958C, 0x2B_999C];
    pub const ATTR_KIND: [u16; 2] = [0x4000, 0x8000];
    pub const SND_ARRIVE: u16 = 0x105D;
    pub const ATTACK_LISTS: [u32; 2] = [0x2C_60C4, 0x2C_6118];
    pub const SPEED: u32 = 0x2B_960E;
    pub const ANIM_DRIVE: [u32; 2] = [0x2C_661C, 0x2C_679A];
    pub const SND_BRAKE: u16 = 0x1060;
    pub const ANIM_BRAKE: [u32; 2] = [0x2C_6714, 0x2C_6860];
    pub const DUST_DX: u16 = 0x18;
    pub const ANIM_STOP: u32 = 0x2C_674C;
    pub const STOP_WAIT: u32 = 0x2B_9AA0;
    pub const ANIM_STOP_B: u32 = 0x2C_68E8;
    pub const SND_GO: u16 = 0x105E;
    pub const ANIM_GO: [u32; 2] = [0x2C_675C, 0x2C_6906];
    pub const LEAVE_SPEED: u32 = 0x2B_9A1E;
    pub const LEAVE_ATTACKS: u32 = 0x2C_6310;
    pub const ANIM_LEAVE: [u32; 2] = [0x2C_664E, 0x2C_67CC];
    pub const SND_DIE: u16 = 0x1021;
    pub const ANIM_DIE: u32 = 0x2C_66E2;
    pub const MARGINS: u32 = 0x2C_63B8;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const ANIM_RUN: u32 = 0x2C_6962;
    pub const FALL_ATTACKS: u32 = 0x2C_6364;
    pub const ANIM_FALL: u32 = 0x2C_6990;
    pub const SND_THROWN: u16 = 0x105C;
    pub const ANIM_THROWN: u32 = 0x2C_69EE;
    pub const GROUND_Y: u16 = 0x120;
    pub const SND_WRECK: u16 = 0x1023;
    pub const ANIM_WRECK: u32 = 0x2C_66FE;

    pub const GUNNER_GFX: u16 = 0x45;
    pub const SHOTS_TABLE: u32 = 0x2B_9816;
    pub const ORDER_ANIMS: u32 = 0x2C_6510;
    pub const WAIT_RELOAD: u32 = 0x2B_9898;
    pub const WAIT_FIRE: u32 = 0x2B_991A;
    pub const ANIM_FIRE: u32 = 0x2C_6C58;
    pub const ANIM_RELOAD: u32 = 0x2C_6C88;
    pub const WAIT_AIM_RESET: u32 = 0x2B_9712;
    pub const SHOTS_AIM: u32 = 0x2B_9690;
    pub const WAIT_AIM: u32 = 0x2B_9794;
    pub const ANIM_AIM: u32 = 0x2C_6C9E;
    pub const AIM_POSE: u32 = 0x2C_65AC;
    pub const AIM_ANIMS: u32 = 0x2C_6550;
    pub const AIM_TABLES: [u32; 2] = [0x2C_6560, 0x2C_6582];
    pub const WRECK_GFX: u16 = 0x10;
    pub const ANIM_SEAT: u32 = 0x2C_7514;
    pub const ANIM_SEAT_WRECK: u32 = 0x2C_7542;
    pub const SND_BOOM: u16 = 0x1022;
    pub const ANIM_FLASH: u32 = 0x04_ACFE;
    pub const DEBRIS_FLING: u32 = 0x2C_65C4;
    pub const ANIM_DEBRIS: u32 = 0x2C_6DD0;
    pub const ANIM_DEBRIS_BOUNCE: u32 = 0x2C_6DEA;
    pub const PIECE_ANIMS: [u32; 4] = [0x2C_7366, 0x2C_73B8, 0x2C_740A, 0x2C_745C];
    pub const LINKED: [u32; 5] = [0x2C_6500, 0x2C_6460, 0x2C_6488, 0x2C_64B0, 0x2C_64D8];
    pub const DUST_GFX: u16 = 4;
    pub const ANIM_DUST: u32 = 0x2D_D80C;
    pub const FLEE_GFX: u16 = 0xE;

    pub const RESET_LOOP: u32 = 0x06_4568;
    pub const WAIT_LOOP: u32 = 0x06_46AA;
    pub const DRIVE: u32 = 0x06_4700;
    pub const DRIVE_LOOP: u32 = 0x06_4784;
    pub const BRAKE: u32 = 0x06_47C0;
    pub const BRAKE_LOOP: u32 = 0x06_4814;
    pub const STOP: u32 = 0x06_487A;
    pub const STOP_LOOP: u32 = 0x06_48A8;
    pub const STOP_LOOP_B: u32 = 0x06_48C2;
    pub const STOP_LOOP_C: u32 = 0x06_4914;
    pub const GO: u32 = 0x06_4938;
    pub const GO_LOOP: u32 = 0x06_4974;
    pub const LEAVE: u32 = 0x06_498E;
    pub const LEAVE_LOOP: u32 = 0x06_49EA;
    pub const DIE: u32 = 0x06_4A24;
    pub const DIE_LOOP: u32 = 0x06_4A4C;
    pub const COUNTER_LOOP: u32 = 0x06_4ADE;
    pub const RUN: u32 = 0x06_4B18;
    pub const RUN_LOOP: u32 = 0x06_4B64;
    pub const FALL: u32 = 0x06_4BC6;
    pub const FALL_LOOP: u32 = 0x06_4BE0;
    pub const THROWN: u32 = 0x06_4BFC;
    pub const THROWN_LOOP: u32 = 0x06_4C6C;
    pub const CRASH: u32 = 0x06_4CEE;
    pub const DIE_BOOM: u32 = 0x06_4D10;
    pub const WRECK: u32 = 0x06_4D1E;
    pub const WRECK_LOOP: u32 = 0x06_4D46;
    pub const FREE: u32 = 0x06_4D7A;
    pub const GONE: u32 = 0x06_4D8A;
    pub const GUNNER_TASK: u32 = 0x06_4D98;
    pub const IDLE: u32 = 0x06_4DBE;
    pub const IDLE_LOOP: u32 = 0x06_4DEE;
    pub const FIRE: u32 = 0x06_4E1A;
    pub const FIRE_LOOP: u32 = 0x06_4E6E;
    pub const RELOAD_LOOP: u32 = 0x06_4EAC;
    pub const REARM: u32 = 0x06_4ECC;
    pub const AIM_STATE: u32 = 0x06_4EFE;
    pub const AIM_LOOP: u32 = 0x06_4F36;
    pub const TURN: u32 = 0x06_4F8E;
    pub const TURN_LOOP: u32 = 0x06_4FD8;
    pub const SEAT: u32 = 0x06_504E;
    pub const SEAT_LOOP: u32 = 0x06_506A;
    pub const SEAT_WRECK: u32 = 0x06_50B8;
    pub const SEAT_WRECK_LOOP: u32 = 0x06_50CA;
    pub const EXHAUST: u32 = 0x06_50FE;
    pub const EXHAUST_LOOP: u32 = 0x06_5118;
    pub const EXHAUST_END: u32 = 0x06_515E;
    pub const BOOM: u32 = 0x06_5166;
    pub const BOOM_B: u32 = 0x06_5174;
    pub const BOOM_C: u32 = 0x06_517E;
    pub const BOOM_D: u32 = 0x06_5194;
    pub const FLEE: u32 = 0x06_51BE;
    pub const FLEE_SOLDIER: u32 = 0x05_8FE2;
    pub const FLASH: u32 = 0x06_5414;
    pub const FLASH_LOOP: u32 = 0x06_543C;
    pub const DEBRIS: u32 = 0x06_546A;
    pub const DEBRIS_FALL: u32 = 0x06_54EC;
    pub const DEBRIS_FALL_LOOP: u32 = 0x06_550A;
    pub const DEBRIS_BOUNCE: u32 = 0x06_5522;
    pub const DEBRIS_BOUNCE_LOOP: u32 = 0x06_553C;
    pub const DEBRIS_ROLL_LOOP: u32 = 0x06_559E;
    pub const DEBRIS_HOP: u32 = 0x06_55F4;
    pub const PIECE_LOOP: u32 = 0x06_5650;
    pub const DUST: u32 = 0x06_5AA4;
    pub const DUST_LOOP: u32 = 0x06_5AC6;
    pub const EXPLOSION_B: u32 = 0x07_7FD6;
    pub const EXPLOSION_4: u32 = 0x07_7F46;
    pub const BURST: u32 = 0x04_A7A6;
}

pub mod homing_rocket {
    pub const FLAGS_6B: u32 = 0x6B;
    pub const FLAGS_13: u32 = 0x13;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const ACC_X: u32 = 0x2C;
    pub const ACC_Y: u32 = 0x2E;
    pub const ANGLE: u32 = 0x34;
    pub const SPEED: u32 = 0x36;
    pub const FACING: u32 = 0x3A;
    pub const PALETTE: u32 = 0x14;
    pub const PALETTES: u32 = 0x16;
    pub const HP: u32 = 0x66;
    pub const TIMER: u32 = 0x70;
    pub const FLICKER: u32 = 0x7A;
    pub const GOAL: (u32, u32) = (0x80, 0x82);
    pub const TURN: u32 = 0x84;
    pub const LEG: u32 = 0x86;
    pub const DIRECTION: u32 = 0x88;
    pub const FUEL: u32 = 0x8A;
    pub const STOPPED: u32 = 0x9B;

    pub const GFX: u16 = 0x46;
    pub const ANIM: u32 = 0x2C_6E14;
    pub const SND: u16 = 0x10A4;
    pub const GOALS: u32 = 0x2C_65DC;
    pub const TURNS: u32 = 0x2C_65A4;
    pub const SIN: u32 = 0x2C_072C;
    pub const COS: u32 = 0x2C_07AC;
    pub const SPARK_GFX: u16 = 4;
    pub const ANIM_SPARK: u32 = 0x2C_74AE;
    pub const BOMB_GFX: [u16; 3] = [0x15D, 0x164, 0x165];
    pub const BOMB_LOW_Y: i16 = 0x178;
    /// (vx, vy, ay) of the shell by height: [high, low].
    pub const BOMB_VEL: [(u16, u16, u16); 2] = [(0x5B, 0x5A0, 0xFFE0), (0x111, 0x21C, 0xFFDC)];
    pub const ANIM_BOMB: u32 = 0x2C_72B4;
    pub const FLICKER_TABLE: u32 = 0x2C_65BC;
    /// Initial headings (`d0`, `d1`) of the four entries of `Sound`.
    pub const HEADINGS: [(u16, u16); 4] = [(0x12, 0x1E), (0x15, 0x1B), (0x1B, 0x15), (0x1E, 0x12)];

    pub const START: u32 = 0x06_5676;
    pub const LOOP: u32 = 0x06_56D6;
    pub const BOMB_LOOP: u32 = 0x06_5A08;
    /// Spark of the launch (`Scene3Prop_Spark_065934`).
    pub const SPARK: u32 = 0x06_5934;
}

pub mod barricade {
    pub const FLAGS_13: u32 = 0x13;
    pub const RECORD: u32 = 0x3C;
    pub const X: u32 = 0x22;
    pub const ATTR: u32 = 0x38;
    pub const HP: u32 = 0x66;
    pub const TIMER: u32 = 0x70;
    pub const WATCH: u32 = 0x82;
    pub const GFX: u16 = 0xE6;
    pub const FULL_HP: u16 = 0x32;
    pub const ARM_X: i16 = 0x50;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const ANIM_ARM: u32 = 0x2E_C366;
    pub const WATCH_LIST: u32 = 0x0E_E062;
    pub const WATCH_FLAG: u16 = 0x82;
    /// Script and health at which it goes to the next stage (2..5).
    pub const STAGES: [(u32, i16); 4] =
        [(0x2E_C3DE, 0x1E), (0x2E_C3EE, 0x14), (0x2E_C3FE, 0xA), (0x2E_C40E, 0)];
    pub const STAGE1_HP: i16 = 0x28;
    pub const BREAK_SPAWN: u32 = 0x2E_D1E2;

    pub const LOOP: u32 = 0x08_8158;
    pub const ARM: u32 = 0x08_81A8;
    pub const ARM_LOOP: u32 = 0x08_81BA;
    pub const STAGE1: u32 = 0x08_820A;
    pub const STAGE1_LOOP: u32 = 0x08_8226;
    pub const STAGE: [u32; 4] = [0x08_8270, 0x08_82CC, 0x08_8328, 0x08_8390];
    pub const STAGE_LOOP: [u32; 4] = [0x08_8282, 0x08_82DE, 0x08_833A, 0x08_83A2];
    pub const OFF_LEFT_CHECK: u32 = 0x08_837E;
}

/// Airship that descends, lands for the players to board, flies over and leaves
/// (`Airship_*` of `$0893AC` and `$08B6A8`).
pub mod blimp {
    pub const STATE: u32 = 0x20;
    pub const SIDE: u32 = 0x21;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const FLAGS_12: u32 = 0x12;
    pub const FLAGS_13: u32 = 0x13;
    pub const SHRINK: [u32; 2] = [0x32, 0x33];
    /// Angle of the sway and radius (or speed of the spiral on leaving).
    pub const ANGLE: u32 = 0x34;
    pub const RADIUS: u32 = 0x36;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const RECORD: u32 = 0x3C;
    pub const ATTACKS_B: u32 = 0x4C;
    pub const TIMER: u32 = 0x70;
    /// Player followed by each landing watcher (entity).
    pub const PLAYER: u32 = 0x70;
    pub const SCROLL_AT_START: u32 = 0x7C;
    pub const GOAL: (u32, u32) = (0x7E, 0x80);
    /// Type of ground under the belly and frames of shake.
    pub const PROBE: u32 = 0x83;
    pub const RECOIL: u32 = 0x84;
    pub const PARAM: u32 = 0x98;
    pub const SCENE: u32 = 0x10_6ECE;
    /// In this scene it starts already landed and does not tie the camera.
    pub const SCENE_LANDED: u8 = 0xC;
    pub const CAMERA_X: u32 = 0x10_6F50;
    pub const CAMERA_Y: u32 = 0x10_6F54;
    pub const LOCK_X: u32 = 0x10_6F42;
    pub const LOCK_DX: u16 = 0x70;
    pub const LAND_FLAG: u32 = 0x10_E39A;
    pub const LEVEL_FLAG: u32 = 0x10_E39C;
    pub const PUSH: u32 = 0x10_6F5E;
    pub const PUSH_SPEED: u32 = 0x10_6F60;
    pub const PUSH_POS: u32 = 0x10_6F64;
    pub const START_POS: [(u16, u16); 2] = [(0x68, 0xB8), (0x38, 0x110)];
    pub const ARRIVE_CAMERA_Y: i16 = 0x280;
    pub const GFX: u16 = 0xCF;
    pub const GFX_GROUND: u16 = 0xD0;
    pub const ANIM: u32 = 0x2E_DF8E;
    pub const ANIM_ATTACH: u32 = 0x2E_DF9E;
    pub const ANIM_GROUND: u32 = 0x2E_DFAE;
    pub const ANIM_GROUND_B: u32 = 0x2E_DFEC;
    pub const START_TIMER: u16 = 0xA0;
    pub const START_VY: u16 = 0xA0;
    pub const SND_ARRIVE: [u16; 2] = [0x1080, 0x107F];
    pub const GUN_AT: (u16, u16) = (0, 0x40);
    pub const LAND_Y: i16 = 0x118;
    pub const ZONE_AT: (u16, u16) = (0x9E, 0x40);
    pub const PUSH_SPEED_V: u32 = 0x8000;
    pub const LANDED_SWAY: (u16, u16) = (0x40, 0x3E);
    pub const LANDED_GOAL: (u16, u16) = (0x68, 0x118);
    pub const LANDED_ATTACKS: u32 = 0x2E_EE24;
    pub const HOVER_CAMERA_X: i16 = 0x680;
    pub const HOVER_Y: u16 = 0x100;
    pub const SND_DEPART: u16 = 0x1026;
    pub const DEPART_RADIUS: u16 = 0x160;
    pub const SND_FALL: u16 = 0x23;
    pub const SND_TRACKER: u16 = 0x1053;
    pub const TRACKER_CAMERA_X: i16 = 0x678;
    pub const TRACKER_MAX_Y: i16 = 0x120;
    pub const TRACKER_SMOKE_DX: u16 = 0x18;
    pub const SND_LAND: u16 = 0x1081;
    pub const DROP_CAMERA_X: i16 = 0x9A0;
    pub const DROP_AT: (u16, u16) = (0xB8, 0x50);
    /// Platform of the deck: X − `.0`, Y + `.1`, width `.2`.
    pub const DECK: (u16, u16, u16) = (0xA0, 0x2E, 0x140);
    pub const SWAY_RADIUS: i16 = 0x3E;
    pub const STEER_STEP: (u16, u16) = (0x12, 4);
    pub const SPIRAL_ANGLE: u16 = 0x1F;
    pub const PROBE_AT: (u16, u16) = (0xA8, 0x10);
    pub const KIND_LAND: u8 = 0x25;
    pub const KIND_DEPART: u8 = 0x1E;
    pub const RECOIL_VY: u16 = 0x200;
    pub const RECOIL_FRAMES: u16 = 0xA;
    pub const GROUND_Y: u16 = 0x120;
    pub const GROUND_DX: u16 = 0xA;
    pub const WAIT_LOOP: u32 = 0x08_93E4;
    pub const DESCEND: u32 = 0x08_94D2;
    pub const LANDED: u32 = 0x08_9504;
    pub const LANDED_LOOP: u32 = 0x08_9590;
    pub const HOVER: u32 = 0x08_95CC;
    pub const HOVER_LOOP: u32 = 0x08_95D8;
    pub const DEPART: u32 = 0x08_95FE;
    pub const DEPART_LOOP: u32 = 0x08_9634;
    pub const ATTACH: u32 = 0x08_9688;
    pub const ATTACH_LOOP: u32 = 0x08_96B6;
    pub const TRACKER: u32 = 0x08_96DE;
    pub const TRACKER_LOOP: u32 = 0x08_971C;
    pub const GROUND: u32 = 0x08_97D2;
    pub const GROUND_LOOP: u32 = 0x08_981C;
    pub const GROUND_B: u32 = 0x08_983A;
    pub const GROUND_B_LOOP: u32 = 0x08_9874;
    pub const GUN: u32 = 0x09_A300;
    pub const SPARK: u32 = 0x08_B1F2;
    pub const SMOKE: u32 = 0x07_8908;
    pub const CROUCH_ZONE: u32 = 0x03_8F14;
    pub const DEBRIS: u32 = 0x06_31D0;
}

/// Tower in phases, scripted pad flag, column of smoke and sparks
/// (`TowerPort_*` and `Wreck_*`, `$08AE0C`–`$08B256`).
pub mod tower_port {
    pub const PARENT_STATE: u32 = 0x20;
    pub const PARENT_FLAG: u32 = 0x87;
    pub const GONE: u8 = 0xFF;
    pub const SIDE: u32 = 0x21;
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const ACC_Y: u32 = 0x2E;
    pub const PALETTE: u32 = 0x14;
    pub const PALETTES: (u32, u32) = (0x16, 0x18);
    pub const FLAGS_13: u32 = 0x13;
    pub const HIT: u8 = 1 << 3;
    pub const SHRINK: [u32; 2] = [0x32, 0x33];
    pub const FACING: u32 = 0x3A;
    pub const ATTR: u32 = 0x38;
    pub const ATTACKS: u32 = 0x48;
    pub const ATTACKS_B: u32 = 0x4C;
    pub const ARMOR: u32 = 0x66;
    pub const ARMOR_V: u16 = 0x14;
    /// Drawing commands of the broken tower in each phase.
    pub const BLIT: [u32; 2] = [0x70, 0x74];
    pub const DELAY: u32 = 0x72;
    pub const NONE: u32 = 0xFFFF_FFFF;
    pub const ACTIVE_X: i16 = 0x140;
    pub const ATTACK_LIST: u32 = 0x2E_EBF8;
    pub const ANIM_ACTIVE: u32 = 0x2E_E5BE;
    pub const GFX_SIDE: [u16; 2] = [0x1DD, 0xD4];
    pub const ANIM_SIDE: u32 = 0x2E_E58E;
    pub const ANIM_STAGE2: u32 = 0x2E_E59E;
    pub const ANIM_IDLE: u32 = 0x2E_E5AE;
    pub const ATTR_SIDE: u16 = 0x8000;
    pub const HIT_SOUNDS: u32 = 0x05_E766;
    pub const SND_BREAK: u16 = 0x1027;
    pub const BREAK_DESC: u32 = 0x2E_F274;
    pub const POINTS: u32 = 0x1000;
    pub const FLAG_ATTACKS: u32 = 0x2E_EEC8;
    pub const SCRIPTED_PAD: u32 = 0x10_E39E;
    pub const SMOKE_GFX: u16 = 0xD5;
    pub const SMOKE_ANIMS: u32 = 0x2E_E2BE;
    pub const SMOKE_ACC_Y: u16 = 0xFFFA;
    pub const SND_SMOKE: u16 = 0x1026;
    pub const SMOKE_TOP_Y: i16 = 0x170;
    pub const SND_SPARKS: u16 = 0x1051;
    /// Sparks of the burst: X offset and delay.
    pub const SPARKS: [(u16, u16); 5] = [(0x70, 0), (0x40, 6), (0x10, 0xC), (0xFFE0, 0x12), (0xFFB0, 0x18)];
    pub const SPARK_Y: u16 = 0x125;
    pub const BURST_END_Y: i16 = 0x80;
    pub const SPARK_GFX: u16 = 0x139;
    pub const ANIM_SPARK: u32 = 0x2D_ED26;
    pub const SPARK_MARGINS: u32 = 0x2E_F7A8;
    pub const FLAG_CLEAR: u32 = 0x08_AE38;
    pub const ACTIVE: u32 = 0x08_AE68;
    pub const ACTIVE_LOOP: u32 = 0x08_AEC6;
    pub const STAGE2: u32 = 0x08_AF68;
    pub const STAGE2_LOOP: u32 = 0x08_AF8A;
    pub const IDLE: u32 = 0x08_B03C;
    pub const IDLE_LOOP: u32 = 0x08_B042;
    pub const SMOKE_LOOP: u32 = 0x08_B0DC;
    pub const BURST: u32 = 0x08_B10A;
    pub const BURST_LOOP: u32 = 0x08_B1C4;
    pub const SPARK: u32 = 0x08_B1F2;
    pub const SPARK_LOOP: u32 = 0x08_B230;
}

/// Mountable cannon of the airship (`Gun_*`, `$09A0D8`–`$09A5D6`).
pub mod mounted_gun {
    pub const X: u32 = 0x22;
    pub const Y: u32 = 0x24;
    pub const VEL_X: u32 = 0x28;
    pub const VEL_Y: u32 = 0x2A;
    pub const FLAGS_13: u32 = 0x13;
    pub const FLAGS_6B: u32 = 0x6B;
    pub const TIMER_1C: u32 = 0x1C;
    pub const SHRINK_H: u32 = 0x32;
    pub const ATTR: u32 = 0x38;
    pub const FACING: u32 = 0x3A;
    pub const RECOIL: u32 = 0x3B;
    pub const GFX: u32 = 0x3C;
    pub const ATTACKS: u32 = 0x48;
    pub const ATTACKS_B: u32 = 0x4C;
    pub const ARMOR: u32 = 0x66;
    /// Angle (8.8), ring identifier and who mounts it (0/1 player, 2 automatic,
    /// negative nobody).
    pub const ANGLE: u32 = 0x70;
    pub const RING_ID: u32 = 0x72;
    pub const RIDER: u32 = 0x73;
    pub const FRAMES: u32 = 0x74;
    pub const COOLDOWN: u32 = 0x78;
    pub const BURST: u32 = 0x7A;
    pub const ATTACHED: u32 = 0x7B;
    pub const OFFSET: (u32, u32) = (0x7C, 0x7E);
    pub const TURN: u32 = 0x80;
    pub const POSE: u32 = 0x82;
    pub const SHOT_POSE: u32 = 0x98;
    pub const HITBOX: u32 = 0x09_A0D8;
    pub const GFX_ID: u16 = 0xD1;
    pub const ATTR_V: u16 = 0x8000;
    pub const ARMOR_V: u16 = 0x64;
    pub const POSES: u32 = 0x2F_6540;
    pub const RING_DX: u32 = 0x2F_6588;
    pub const MUZZLE: u32 = 0x2F_65AA;
    pub const CHILD_GFX: u32 = 0x2F_65EE;
    pub const AIM_WAIT: u32 = 0x2F_6648;
    pub const PADS: [u32; 2] = [0x10_E200, 0x10_E206];
    pub const SND_FIRE: u16 = 0x10F4;
    /// The shots hang from this task, not from the cannon.
    pub const SHOT_OWNER: u32 = 0x10_0800;
    pub const RECOIL_FRAMES: u8 = 5;
    pub const BULLET: u32 = 0x03_093A;
    pub const SHELL: u32 = 0x09_A520;
    pub const SHELL_ATTACKS: u32 = 0x2F_65F4;
    pub const SHELL_SPEED: u32 = 0x2F_66CA;
    pub const SHELL_ANIMS: u32 = 0x29_D452;
    pub const CHILD: u32 = 0x09_A280;
    pub const CHILD_SYNC: u32 = 0x09_A2B8;
    pub const IDLE: u32 = 0x09_A374;
    pub const IDLE_LOOP: u32 = 0x09_A390;
    pub const AIM: u32 = 0x09_A3B0;
    pub const AIM_LOOP: u32 = 0x09_A3B6;
    pub const SHELL_LOOP: u32 = 0x09_A598;
}

pub mod sound_test {
    //! Internal sound test and its sprite with 16 headings.
    /// Fixed texts: "1P JOYSTICK…", the legend and the title "SOUND TEST".
    pub const TEXTS: [(u16, u32); 2] = [(0x7072, 0x07_A7FA), (0x72D2, 0x07_A88E)];
    pub const TITLE: (u16, u32) = (0x71E8, 0x07_A7E8);
    pub const ATTR: u16 = 0x2300;
    /// Code of each channel (word) and its bank (0..2, word); chosen channel.
    pub const CODES: u32 = 0x70;
    pub const BANKS: u32 = 0x78;
    pub const CHANNEL: u32 = 0x80;
    pub const CHANNELS: u16 = 4;
    pub const BANK_COUNT: u16 = 3;
    pub const CODE_MIN: i16 = 0x20;
    pub const CODE_MAX: i16 = 0xFF;
    /// What each bank adds to the code (`SoundTest_Strings_07a7e8+$C`).
    pub const BANK_OFFSETS: u32 = 0x07_A7F4;
    /// Where each channel's code is written (hex) and the channel's name.
    pub const CODE_AT: u16 = 0x724A;
    pub const CHANNEL_NAME_AT: u16 = 0x720A;
    pub const CHANNEL_NAMES: u32 = 0x07_A914;
    /// System commands sent by C and D of pad 1.
    pub const CMD_C: u8 = 5;
    pub const CMD_D: u8 = 6;
    /// Just-pressed buttons of each pad and the repeated one of pad 2.
    pub const P1_PRESSED: u32 = 0x10_E203;
    pub const P2_PRESSED: u32 = 0x10_E209;
    pub const P2_REPEAT: u32 = 0x10_E20A;
    pub const B_UP: u8 = 0;
    pub const B_DOWN: u8 = 1;
    pub const B_LEFT: u8 = 2;
    pub const B_RIGHT: u8 = 3;
    pub const B_A: u8 = 4;
    pub const B_B: u8 = 5;
    pub const B_C: u8 = 6;
    pub const B_D: u8 = 7;
    pub const RUN: u32 = 0x07_A4F6;
    /// The two sprites: (X, Y, `+$98` = face the other side).
    pub const MARKER: u32 = 0x04_33BE;
    pub const MARKERS: [(u16, u16, u8); 2] = [(0xF0, 0x180, 0xFF), (0x50, 0x180, 0)];

    // Sprite with 16 headings (`Heading16Sprite_Handler_0433BE`).
    pub const M_FLIP: u32 = 0x98;
    pub const M_ATTR: u16 = 0x8000;
    pub const M_PRIO_MASK: u16 = 0xFFE3;
    pub const M_PRIO: u16 = 0x18;
    pub const M_GFX: u16 = 0xE;
    pub const M_IDLE: u32 = 0x04_3354;
    /// Script by heading (`Heading16AnimSet_042E8A+$4F4`, 16 longs).
    pub const M_HEADINGS: u32 = 0x04_337E;
    pub const M_LOOP: u32 = 0x04_33FC;
    /// Byte that moves it (negative: still; 0: turns round) and the one that
    /// picks the heading (low nibble).
    pub const M_CMD: u32 = 0x10_6F29;
    pub const M_HEADING: u32 = 0x10_6F28;
    /// Removed when `X + M_CULL_PAD` leaves `0..M_CULL_W`.
    pub const M_CULL_PAD: u16 = 0x30;
    pub const M_CULL_W: u16 = 0x1A0;
}

pub mod options_menu {
    //! Options menu (difficulty, lives and, in Europe, language).
    /// Task it creates at the start (the orbit of the ending).
    pub const ORBIT_TASK: u32 = 0x05_9A86;
    pub const REGION: u32 = 0x10_FD83;
    pub const EUROPE: u8 = 2;
    /// Fix layer position of each row (the last one, "EXIT").
    pub const ROWS: u32 = 0x2F_6236;
    pub const ROWS_EUROPE: u32 = 0x2F_623C;
    pub const LAST_ROW: u16 = 2;
    pub const LAST_ROW_EUROPE: u16 = 3;
    /// Fixed texts (large letters, palette 4); Europe's is drawn with the other
    /// letter drawer.
    pub const PAL: u16 = 4;
    pub const TEXTS: [(u16, u32); 3] = [(0x71C7, 0x2F_61C2), (0x716B, 0x2F_61D8), (0x716F, 0x2F_61DE)];
    pub const TEXT_EUROPE: (u16, u32) = (0x7173, 0x2F_6210);
    pub const TEXT_EXIT: (u16, u32) = (0x7177, 0x2F_61EA);
    /// BIOS settings and the level that corresponds to each (and the other way
    /// round).
    pub const DIFFICULTY: u32 = 0x10_FD8B;
    pub const DIFFICULTY_MASK: u8 = 7;
    pub const DIP_TO_LEVEL: u32 = 0x2F_6244;
    pub const LEVEL_TO_DIP: u32 = 0x2F_624C;
    pub const LEVEL_MASK: u8 = 3;
    pub const LIVES: u32 = 0x10_FD88;
    pub const CREDITS: u32 = 0x10_E486;
    pub const LANGUAGE: u32 = 0x10_FD92;
    pub const MIN: u8 = 1;
    pub const MAX: u8 = 5;
    /// Fields of the task: row, last row, level, lives, credits, language, row
    /// table.
    pub const ROW: u32 = 0x78;
    pub const LAST: u32 = 0x7A;
    pub const LEVEL: u32 = 0x72;
    pub const N_LIVES: u32 = 0x73;
    pub const N_CREDITS: u32 = 0x74;
    pub const LANG: u32 = 0x76;
    pub const ROW_TABLE: u32 = 0x80;
    /// Just-pressed buttons (pad 1, otherwise 2).
    pub const PRESSED: [u32; 2] = [0x10_E215, 0x10_E21B];
    pub const B_UP: u8 = 1 << 0;
    pub const B_DOWN: u8 = 1 << 1;
    pub const B_LEFT: u8 = 1 << 2;
    pub const B_RIGHT: u8 = 1 << 3;
    pub const B_A: u8 = 1 << 4;
    /// Level: 8-byte text per level.
    pub const LEVEL_AT: u16 = 0x72EB;
    pub const LEVEL_TEXTS: u32 = 0x2F_61F0;
    pub const LEVEL_TEXT_LEN: u32 = 8;
    /// Large digits (2×2) of lives and credits.
    pub const LIVES_AT: u16 = 0x72EF;
    pub const CREDITS_AT: u16 = 0x72F3;
    pub const DIGIT_BASE: u16 = 0x4B60;
    /// Language (Europe): text by value.
    pub const LANG_AT: u16 = 0x72F3;
    pub const LANG_TEXTS: [u32; 2] = [0x2F_621A, 0x2F_6226];
    /// Cursor (2×2): drawn and cleared.
    pub const CURSOR: u16 = 0x4B22;
    pub const CURSOR_ERASE: u16 = 0x4B40;
    pub const LOOP: u32 = 0x09_9CEE;

    // Two-row choice of the continue screen (AES): row 1 asks to go back to the
    // title (which goes through this menu).
    pub const CHOICE_TEXTS: [(u16, u32); 2] = [(0x7258, 0x2F_61B4), (0x725A, 0x2F_61BA)];
    pub const CHOICE_ATTR: u16 = 0x2300;
    pub const CHOICE_ROWS: u32 = 0x2F_6232;
    pub const CHOICE_CURSOR: [u16; 2] = [0x237B, 0x237C];
    pub const CHOICE_BLANK: u16 = 0x2320;
    pub const CHOICE_LOOP: u32 = 0x09_9B3C;
    pub const BACK_TO_TITLE: u32 = 0x10_6ED5;
}


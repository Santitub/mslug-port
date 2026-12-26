//! Boot: what the BIOS asks of the game, and full initialisation.
//!
//! The BIOS calls the header's `USER` entry with the request type in
//! `USER_REQUEST`: 0 = initialise (the game sets itself up and returns), 1 =
//! test mode, 2 = demo and 3 = title (in the last two the game starts its
//! scheduler and never returns).
//! Original: `$0007CC` (`USER`), `$00080C`, `$000832`, `$000836`,
//! `$00085E`/`$000868`, `$00097A`, `Init_MasterSubsystems_0020E2`,
//! `TitleModeInit_024E38`, `HiScore_LoadDefaults_09773c`,
//! `AttractInit_Single_099AE2`, `Global_Clear10E486_099AFC`,
//! `Global_SetDualFlagFrom10FD82_000FFE`, `Pause_Clear_013d12`,
//! `Input_RisingEdgeSnapshot_05CC0E`, `PlayerCtx_ResetAndSetRepeat1002_024fb8`,
//! `PlayerCtx_ResetTwoBlocks_024FEC`, `PLAYER_START` (`$000128` →
//! `Player_Start_Inner_024E76`, `Start_Decoder_024F86`), `DEMO_END`
//! (`$00012E`).

use super::{copy, fill, sound, tasks, video};
use crate::cycles::{branch, dbra, taken, BSR, JMP_ABS, JSR, RTS};
use crate::layout::{bios, bios_ram, hw, pads, pause, routine, system as S};
use crate::mem::{Flow, Machine, Memory};

/// BIOS `USER` request. Original: `$0007CC`.
pub fn user_request(m: &mut impl Machine) -> Flow {
    m.spend(16 + 20 + 20);
    m.write_u32(S::TIMER_IRQ_HOOK, routine::NOP);
    let mode = m.read_u8(bios_ram::SYSTEM_MODE);
    m.write_u8(bios_ram::SYSTEM_MODE, mode & !bios_ram::SYSTEM_MODE_GAME);
    m.write_u16(hw::IRQ_ACK, hw::IRQ_ACK_ALL);
    m.spend(90);
    m.set_interrupt_mask(0);
    let req = u32::from(m.read_u8(bios_ram::USER_REQUEST));
    let target = m.read_u32(routine::USER_REQUEST_TABLE + req * 4);
    let mut r = m.regs();
    r.d[0] = req * 4;
    r.a[0] = target;
    m.set_regs(r);
    Flow::Goto(target)
}

/// Request 0 (initialise): prepares the title and returns to the BIOS.
/// Original: `$00080C`.
pub fn user_init(m: &mut impl Machine) -> Flow {
    title_mode_init(m);
    // The original tells cold boots apart, but stores the same value in both
    // cases (only the time changes).
    let warm = m.read_u32(bios_ram::WARM_BOOT) != 0;
    m.spend(36);
    let time = if branch(m, warm) { 16 } else { 26 };
    m.spend(time + 8);
    m.write_u16(S::RAM_FIRST_WORD, 0);
    return_to_bios(m)
}

/// Request 1 (test mode): the game has none; returns to the BIOS. Original:
/// `$000832`.
pub fn user_test(m: &mut impl Machine) -> Flow {
    m.spend(8);
    return_to_bios(m)
}

/// Requests 2 and 3 (demo and title): initialises everything and starts the
/// scheduler; never returns. Original: `$000836` / `$000840`.
pub fn user_start_game(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    init_subsystems(m);
    m.spend(JMP_ABS);
    tasks::run(m)
}

/// Shuts the game down and returns control to the BIOS. Original: `$00085E`.
pub fn return_to_bios(m: &mut impl Memory) -> Flow {
    m.spend(BSR);
    shutdown(m);
    m.spend(JMP_ABS);
    Flow::Goto(bios::SYSTEM_RETURN)
}

/// BIOS `DEMO_END` (the demo ends to move on to another game of the machine):
/// shuts the game down. Original: `$00012E` → `$000852`.
pub fn demo_end(m: &mut impl Memory) {
    m.spend(50);
    shutdown(m);
    m.spend(RTS);
}

/// Takes the vblank from the game, blanks the screen and clears the game's RAM.
/// Original: `$000868`.
fn shutdown(m: &mut impl Memory) {
    m.spend(20);
    let mode = m.read_u8(bios_ram::SYSTEM_MODE);
    m.write_u8(bios_ram::SYSTEM_MODE, mode & !bios_ram::SYSTEM_MODE_GAME);
    for bank in [hw::PAL_BANK0, hw::PAL_BANK1] {
        m.write_u8(bank, 0);
        m.spend(16);
        m.write_u16(hw::BACKDROP_COLOR, 0);
        m.spend(16);
    }
    m.spend(38 + S::GAME_RAM_LEN * 8 + dbra(S::GAME_RAM_LEN + 1) + RTS);
    fill(m, S::GAME_RAM, S::GAME_RAM_LEN, 0);
}

/// Original: `$00097A`.
pub fn init_subsystems(m: &mut impl Machine) {
    m.spend(JSR);
    init_master(m);
    m.spend(JSR + 52);
    m.write_u32(S::TIMER_IRQ_HOOK, routine::NOP);
    m.spend(JSR);
    m.call(bios::FIX_CLEAR);
    m.spend(JSR);
    sound::init_queue(m);
    m.write_u16(S::LSPC_MODE_SHADOW, 0);
    m.spend(16 + 16);
    let mvs = m.read_u8(bios_ram::MVS_FLAG) != 0;
    if taken(m, mvs, 16 + 32) {
        m.write_u8(S::ATTRACT_FLAG, 0);
    }
    m.spend(RTS);
}

/// Palette, pause, VRAM, tasks and pads, feeding the watchdog between steps.
/// Original: `Init_MasterSubsystems_0020E2`.
pub fn init_master(m: &mut impl Machine) {
    m.write_u8(hw::WATCHDOG, 0);
    m.spend(16 + JSR);
    video::clear_palettes(m);
    m.write_u8(hw::WATCHDOG, 0);
    m.spend(16 + JSR);
    clear_pause(m);
    m.write_u8(hw::WATCHDOG, 0);
    m.spend(16 + JSR);
    video::clear_vram(m);
    m.write_u8(hw::WATCHDOG, 0);
    m.spend(16 + JSR);
    tasks::init(m);
    m.write_u8(hw::WATCHDOG, 0);
    m.spend(16 + JSR);
    reset_pads(m);
    m.spend(JSR);
    set_dual_flag(m);
    m.spend(RTS);
}

/// Original: `Pause_Clear_013d12`.
pub fn clear_pause(m: &mut impl Memory) {
    m.spend(48);
    m.write_u8(pause::ACTIVE, 0);
    m.write_u8(pause::ENABLED, 0);
}

/// Pads to zero, no demo, default repeat. Original:
/// `Input_RisingEdgeSnapshot_05CC0E` → `PlayerCtx_ResetAndSetRepeat1002_024fb8`
/// → `PlayerCtx_ResetTwoBlocks_024FEC`.
pub fn reset_pads(m: &mut impl Memory) {
    m.spend(24 + 54 + 88 + 8 + 32);
    m.write_u16(pads::SNAPSHOT_FLAGS, 0);
    for p in pads::WORK {
        fill(m, p, 6, 0);
    }
    m.write_u8(pads::DEMO_MODE, 0);
    m.write_u16(pads::REPEAT, pads::REPEAT_DEFAULT);
}

/// Original: `Global_SetDualFlagFrom10FD82_000FFE`.
pub fn set_dual_flag(m: &mut impl Memory) {
    m.spend(16 + 48);
    let mvs = m.read_u8(bios_ram::MVS_FLAG) != 0;
    let v = if branch(m, mvs) {
        m.spend(4);
        0
    } else {
        m.spend(14);
        4
    };
    for a in S::DUAL_FLAG {
        m.write_u8(a, v);
    }
}

/// Prepares the title: default high scores and, on a console, default settings.
/// Original: `TitleModeInit_024E38`.
pub fn title_mode_init(m: &mut impl Memory) {
    m.spend(96);
    sound::cancel_coin_sound(m);
    m.write_u8(S::TITLE_FLAG_A, 1);
    m.write_u8(S::TITLE_FLAG_B, 1);
    m.write_u8(S::TITLE_FLAG_C, 0);
    load_default_hiscores(m);
    let mvs = m.read_u8(bios_ram::MVS_FLAG) != 0;
    m.spend(if mvs { 16 + 32 } else { 26 + 64 } + 16);
    if !branch(m, mvs) {
        m.write_u8(bios_ram::SOFT_DIP_LIVES, 3);
        m.write_u8(bios_ram::SOFT_DIP_DIFFICULTY, 2);
    }
    m.write_u8(S::ATTRACT_FLAG, 0);
}

/// BIOS `PLAYER_START`: some player pressed start with credits. Accepts those
/// not already playing (or locked out by the title); on a console, only if they
/// have credits left, using one up. Leaves the accepted ones in
/// `BIOS_START_FLAG` and, if any, starts the game. Original: `$000128` →
/// `Player_Start_Inner_024E76`.
pub fn player_start(m: &mut impl Memory) {
    let mut pressed = usize::from(m.read_u8(pads::BIOS_START_FLAG) & 3);
    // "Play as player 2" cheat: each player's start counts as the other's (the
    // arcade BIOS does not let player 2 start from the title, so the swap
    // happens here); the permissions checked are those of whoever pressed.
    let swap = crate::tweaks::get().swap_players;
    if swap {
        pressed = ((pressed & 1) << 1) | (pressed >> 1);
    }
    m.spend(122);
    let row = pads::START_TABLE[pressed];
    let flag = m.read_u8(pads::BIOS_START_FLAG) & !3;
    m.write_u8(pads::BIOS_START_FLAG, flag);
    let mvs = m.read_u8(bios_ram::MVS_FLAG) != 0;
    for p in 0..2 {
        let state = m.read_u8(pads::BIOS_PLAYER_STATE[p]);
        if p == 1 {
            m.spend(16);
        }
        if branch(m, state == pads::BIOS_PLAYER_PLAYING) {
            continue;
        }
        m.spend([12, 16][p]);
        if branch(m, state == pads::BIOS_PLAYER_GAME_OVER) {
            continue;
        }
        let src = if swap { 1 - p } else { p };
        let locked = m.read_u8([S::TITLE_FLAG_A, S::TITLE_FLAG_B][src]) != 0;
        m.spend(16);
        if branch(m, locked) {
            continue;
        }
        m.spend(16);
        if !branch(m, mvs) {
            let broke = m.read_u8(S::DUAL_FLAG[src]) == 0;
            m.spend(16);
            if branch(m, broke) {
                continue;
            }
        }
        let new = row[2 + p];
        m.spend(18);
        if branch(m, new == 0) {
            continue;
        }
        m.spend([18, 22][p] + 8 + 36);
        m.write_u8(pads::BIOS_PLAYER_STATE[p], new);
        let f = m.read_u8(pads::BIOS_START_FLAG);
        m.write_u8(pads::BIOS_START_FLAG, f | (1 << p));
        if !branch(m, mvs) {
            m.spend(74);
            let c = m.read_u8(S::DUAL_FLAG[src]);
            m.spend(38 + 32);
            taken(m, c & 0x0F == 0, 12);
            m.write_u8(S::DUAL_FLAG[src], bcd_decrement(c));
        }
    }
    m.spend(24 + 16);
    let any = m.read_u8(pads::BIOS_START_FLAG) & 3 != 0;
    if taken(m, any, 26) {
        m.write_u8(bios_ram::USER_MODE, row[0]);
    }
}

/// Subtracts 1 from a two-digit BCD number (00 → 99 cannot happen: only called
/// with credits). Original: `Start_Decoder_024F86`.
pub fn bcd_decrement(v: u8) -> u8 {
    let (lo, hi) = (v & 0x0F, v & 0xF0);
    match lo.wrapping_sub(1) {
        l if l & 0x80 == 0 => hi | l,
        _ => hi.wrapping_sub(0x10) | 9,
    }
}

/// Original: `HiScore_LoadDefaults_09773c`.
pub fn load_default_hiscores(m: &mut impl Memory) {
    m.spend(856);
    copy(m, S::DEFAULT_HISCORES, S::HISCORES, S::HISCORES_LEN);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::{TestMachine, TestRam};

    #[test]
    fn user_request_jumps_by_table() {
        let mut m = TestMachine::default();
        m.write_u32(routine::USER_REQUEST_TABLE + 12, 0x840);
        m.write_u8(bios_ram::USER_REQUEST, 3);
        m.write_u8(bios_ram::SYSTEM_MODE, 0x80);
        assert_eq!(user_request(&mut m), Flow::Goto(0x840));
        assert_eq!(m.read_u8(bios_ram::SYSTEM_MODE), 0);
        assert_eq!(m.irq_mask, 0);
    }

    #[test]
    fn bcd_decrement_borrows() {
        assert_eq!(bcd_decrement(0x10), 0x09);
        assert_eq!(bcd_decrement(0x25), 0x24);
    }

    #[test]
    fn console_start_spends_credit() {
        let mut m = TestRam::default();
        m.write_u8(pads::BIOS_START_FLAG, 1);
        m.write_u8(S::DUAL_FLAG[0], 0x10);
        player_start(&mut m);
        assert_eq!(m.read_u8(pads::BIOS_PLAYER_STATE[0]), 1);
        assert_eq!(m.read_u8(S::DUAL_FLAG[0]), 0x09);
        assert_eq!(m.read_u8(pads::BIOS_START_FLAG), 1);
        assert_eq!(m.read_u8(bios_ram::USER_MODE), bios_ram::USER_MODE_GAME);
    }
}

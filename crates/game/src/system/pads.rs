//! Pads of the frame and pause.
//!
//! Every frame the pads read by the BIOS are copied to the working pads,
//! working out the buttons just pressed and the auto-repeat (for the menus).
//! With a demo running the buttons come from the demo (or are recorded into
//! it).
//!
//! The demo is a list of bytes: each one is a run (frames without changes); the
//! byte of a change has in its 4 high bits the button that changes (0–7 pad 1,
//! 8–15 pad 2) and in the low ones its run (up to 15).
//! Original: `Input_ReadFrame_05CC1A`, `Input_Poll_LiveMode_025066`,
//! `Input_ReplayFlag_025118` (`$02511A`), `InputRec_*` (`$025282`…`$025432`),
//! `Pause_Poll_013c3c`, `Pause_Active_013cae`.

use crate::cycles::{branch, BRA, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BSR, RTS};
use crate::layout::{bios_ram, pads as P, pause as Z};
use crate::mem::{Machine, Memory};

/// Updates a working pad with the buttons held this frame.
fn update_pad(m: &mut impl Memory, pad: u32, held: u8) {
    let prev = m.read_u8(pad + P::PAD_HELD);
    m.write_u8(pad + P::PAD_PREV, prev);
    m.write_u8(pad + P::PAD_HELD, held);
    let pressed = (held ^ prev) & held;
    m.write_u8(pad + P::PAD_PRESSED, pressed);
    if !branch(m, pressed == 0) {
        m.spend(46);
        // New press: counts as a repeat and starts the delay.
        m.write_u8(pad + P::PAD_REPEAT, pressed);
        let first = m.read_u8(P::REPEAT_FIRST);
        m.write_u8(pad + P::PAD_REPEAT_TIMER, first);
        return;
    }
    let t = m.read_u8(pad + P::PAD_REPEAT_TIMER).wrapping_sub(1);
    m.write_u8(pad + P::PAD_REPEAT_TIMER, t);
    m.spend(12);
    if !branch(m, t != 0) {
        m.spend(46);
        // Held: repeats all the held buttons.
        m.write_u8(pad + P::PAD_REPEAT, held);
        let next = m.read_u8(P::REPEAT_NEXT);
        m.write_u8(pad + P::PAD_REPEAT_TIMER, next);
    } else {
        m.spend(12);
        m.write_u8(pad + P::PAD_REPEAT, 0);
    }
}

/// Reads the frame's pads (without a demo). Original:
/// `Input_Poll_LiveMode_025066`.
pub fn read_live(m: &mut impl Memory) {
    // Checking for a demo goes here too.
    m.spend(20 + BN + 2 * 96 + RTS);
    let p1 = m.read_u8(P::BIOS_P1);
    update_pad(m, P::WORK[0], p1);
    let p2 = m.read_u8(P::BIOS_P2);
    update_pad(m, P::WORK[1], p2);
}

/// Pads of the frame with a demo: records or plays one frame and updates the
/// working pads with its buttons; once the demo has ended, zero. Original:
/// `$02511A`.
pub fn read_demo(m: &mut impl Memory) {
    let mut held = [0u8; 2];
    let playing = m.read_u8(P::DEMO_MODE) == P::DEMO_PLAYING;
    m.spend(20);
    if !branch(m, !playing) {
        let record = m.read_u8(P::DEMO_CLEAR_FLAG) != 0;
        m.spend(16);
        if !branch(m, !record) {
            m.spend(BSR + BRA);
            record_frame(m);
        } else {
            m.spend(BSR);
            playback_frame(m);
        }
        for k in 0..2 {
            held[k] = m.read_u8(P::DEMO_HELD[k]);
        }
        m.spend(2 * 96 + BRA + RTS);
    } else {
        m.spend(2 * 84 + RTS);
    }
    for k in 0..2 {
        update_pad(m, P::WORK[k], held[k]);
    }
}

/// Closes the current run in buffer `buf`. Original:
/// `InputRec_FlushRun_025366`.
pub fn flush_run(m: &mut impl Memory, buf: u32) {
    let pos = m.read_u16(P::DEMO_POS);
    m.spend(24 + RTS);
    if branch(m, u32::from(pos) >= P::DEMO_BUFFER_LEN) {
        return;
    }
    m.spend(66);
    let run = m.read_u8(P::DEMO_RUN);
    m.write_u8(buf + u32::from(pos), run);
    m.write_u8(P::DEMO_RUN, 0);
    m.write_u16(P::DEMO_POS, pos + 1);
}

/// Records that button `bit` (0–15) has changed: closes the run and stores the
/// button in the 4 high bits of the last change's byte. Original:
/// `InputRec_StoreBitToggle_025390`.
pub fn store_toggle(m: &mut impl Memory, buf: u32, bit: u8) {
    m.spend(40 + RTS);
    flush_run(m, buf);
    let at = m.read_u16(P::DEMO_TOGGLE_POS);
    if branch(m, u32::from(at) >= P::DEMO_BUFFER_LEN) {
        return;
    }
    m.spend(82);
    let a = buf + u32::from(at);
    let v = (bit << 4) | (m.read_u8(a) & 0x0F);
    m.write_u8(a, v);
    let pos = m.read_u16(P::DEMO_POS);
    m.write_u16(P::DEMO_TOGGLE_POS, pos);
}

/// Records one frame: the button changes from the previous one. Original:
/// `InputRec_RecordFrame_025282`.
pub fn record_frame(m: &mut impl Memory) {
    let buf = m.read_u32(P::DEMO_PTR);
    let shared = m.read_u16(P::DEMO_TOGGLE_POS) == m.read_u16(P::DEMO_POS);
    m.spend(56);
    let limit = if branch(m, shared) {
        P::DEMO_RUN_SHARED
    } else {
        m.spend(4);
        P::DEMO_RUN_FULL
    };
    let wait = limit > m.read_u8(P::DEMO_RUN);
    m.spend(16);
    if !branch(m, wait) {
        m.spend(16);
        flush_run(m, buf);
    }
    let mut changed = 0u16;
    for (k, bios) in [P::BIOS_P1, P::BIOS_P2].into_iter().enumerate() {
        let now = m.read_u8(bios);
        let before = m.read_u8(P::DEMO_HELD[k]);
        m.write_u8(P::DEMO_HELD[k], now);
        changed |= u16::from(now ^ before) << (8 * k);
    }
    m.spend(142 + 16 * (22 + 12) + crate::cycles::dbra(16));
    for bit in (0..16u8).rev() {
        if !branch(m, changed & (1 << bit) == 0) {
            m.spend(46);
            store_toggle(m, buf, bit);
        }
    }
    let run = m.read_u8(P::DEMO_RUN).wrapping_add(1);
    m.write_u8(P::DEMO_RUN, run);
    let room = u32::from(m.read_u16(P::DEMO_POS)) < P::DEMO_BUFFER_LEN;
    m.spend(36 + RTS);
    if !branch(m, room) {
        m.spend(36);
        for a in P::DEMO_HELD {
            m.write_u8(a, 0);
        }
        m.write_u8(P::DEMO_MODE, P::DEMO_DONE);
    }
}

/// Next button change of the demo if due this frame (the stored run matches the
/// frames counted). Past the buffer, the demo ends. Original:
/// `InputRec_ReadNextRun_0253be` (C = there is a change, in `d0`).
pub fn read_next_run(m: &mut impl Memory, buf: u32) -> Option<u8> {
    let mut pos = m.read_u16(P::DEMO_POS);
    m.spend(24);
    if branch(m, u32::from(pos) >= P::DEMO_BUFFER_LEN) {
        m.spend(52);
        m.write_u8(P::DEMO_MODE, P::DEMO_DONE);
        return None;
    }
    let mut run = m.read_u8(buf + u32::from(pos));
    let mut full = P::DEMO_RUN_FULL;
    let apart = pos != m.read_u16(P::DEMO_TOGGLE_POS);
    m.spend(34);
    if !branch(m, apart) {
        m.spend(8);
        full = P::DEMO_RUN_SHARED;
        run &= full;
    }
    let wait = run != m.read_u8(P::DEMO_RUN);
    m.spend(16);
    if branch(m, wait) {
        m.spend(52);
        m.write_u16(P::DEMO_POS, pos);
        return None;
    }
    m.write_u8(P::DEMO_RUN, 0);
    pos += 1;
    m.spend(24);
    if !branch(m, run != full) {
        // Full run: another follows unless a 0 comes.
        let more = m.read_u8(buf + u32::from(pos)) != 0;
        m.spend(14);
        if branch(m, more) {
            m.spend(52);
            m.write_u16(P::DEMO_POS, pos);
            return None;
        }
        m.spend(4);
        pos += 1;
    }
    m.spend(112);
    m.write_u16(P::DEMO_POS, pos);
    let at = m.read_u16(P::DEMO_TOGGLE_POS);
    m.write_u16(P::DEMO_TOGGLE_POS, pos);
    Some(m.read_u8(buf + u32::from(at)) >> 4)
}

/// Plays one frame: applies all the changes due and counts the frame. Original:
/// `InputRec_PlaybackFrame_02531e`.
pub fn playback_frame(m: &mut impl Memory) {
    loop {
        let buf = m.read_u32(P::DEMO_PTR);
        m.spend(36);
        let change = read_next_run(m, buf);
        if branch(m, change.is_none()) {
            break;
        }
        let b = change.unwrap_or(0);
        let b = b & 0x0F;
        let k = usize::from(b & P::DEMO_P2_BIT != 0);
        m.spend(20 + if k == 0 { BN + 50 } else { BT + 58 });
        let v = m.read_u8(P::DEMO_HELD[k]) ^ (1 << (b & 7));
        m.write_u8(P::DEMO_HELD[k], v);
    }
    m.spend(32);
    let run = m.read_u8(P::DEMO_RUN).wrapping_add(1);
    m.write_u8(P::DEMO_RUN, run);
}

/// Pads of the frame: reading, copy to each player's pads, start buttons and
/// "in game" pads. Original: `$05CC1A`.
pub fn read_frame(m: &mut impl Machine) {
    m.spend(276);
    if m.read_u8(P::DEMO_MODE) == 0 {
        read_live(m);
    } else {
        // `$025066` checks the demo and jumps to `$02511A`.
        m.spend(20 + BT);
        read_demo(m);
    }
    for (work, live) in P::WORK.into_iter().zip(crate::layout::input::PAD_LIVE) {
        super::copy(m, work, live, 6);
    }
    let prev = m.read_u8(P::START_HELD);
    let now = m.read_u8(P::BIOS_START);
    m.write_u8(P::START_HELD, now);
    m.write_u8(P::START_PRESSED, (now ^ prev) & now);
    for k in 0..2 {
        if k == 1 {
            m.spend(36);
        }
        let state = m.read_u8(P::BIOS_PLAYER_STATE[k]);
        let look = if k == 0 { 12 } else { 16 };
        m.spend(match state {
            P::BIOS_PLAYER_OFF => BT,
            P::BIOS_PLAYER_GAME_OVER => BN + look + BT + 40,
            _ => BN + look + BN + 82,
        });
        match state {
            P::BIOS_PLAYER_OFF => {}
            P::BIOS_PLAYER_GAME_OVER => super::fill(m, P::PAD_INGAME[k], 6, 0),
            _ => super::copy(m, crate::layout::input::PAD_LIVE[k], P::PAD_INGAME[k], 6),
        }
    }
    m.spend(RTS);
    // The original leaves a0 pointing at the BIOS player state.
    let mut r = m.regs();
    r.a[0] = P::BIOS_PLAYER_STATE[0];
    m.set_regs(r);
}


/// Clears the working pads and, if `demo` is 0 or 1, starts playing (or
/// recording) that demo. Original: `PlayerCtx_ResetTwoBlocks_024FEC`.
pub fn start_demo(m: &mut impl Memory, demo: u16) {
    for p in P::WORK {
        super::fill(m, p, 6, 0);
    }
    m.spend(88);
    if !branch(m, demo < P::DEMO_COUNT) {
        m.spend(16 + RTS);
        m.write_u8(P::DEMO_MODE, 0);
        return;
    }
    m.spend(162);
    m.write_u8(P::DEMO_MODE, 1);
    let ptr = m.read_u32(P::DEMO_TABLE + u32::from(demo) * 4);
    m.write_u32(P::DEMO_PTR, ptr);
    for a in P::DEMO_WORDS {
        m.write_u16(a, 0);
    }
    m.write_u8(P::DEMO_BYTE, 0);
    let keep = m.read_u8(P::DEMO_CLEAR_FLAG) == 0;
    if !branch(m, keep) {
        m.spend(28 + 8 * P::DEMO_BUFFER_LEN + crate::cycles::dbra(P::DEMO_BUFFER_LEN));
        super::fill(m, ptr, P::DEMO_BUFFER_LEN, 0xFF);
    }
    m.spend(RTS);
}

/// Allows or forbids pausing in the current scene. Original:
/// `SetRamByteFF_013d20` / `$013D2A`.
pub fn set_pause_enabled(m: &mut impl Memory, on: bool) {
    m.spend(32);
    m.write_u8(Z::ENABLED, if on { 0xFF } else { 0 });
}

/// Pause with the start button of an active player (console only). Returns
/// `true` while the game is paused. Original: `Pause_Poll_013c3c` /
/// `Pause_Active_013cae`.
pub fn poll_pause(m: &mut impl Machine) -> bool {
    // Both endings set or clear the carry.
    const END: u32 = 20 + RTS;
    let arcade = m.read_u8(bios_ram::MVS_FLAG) != 0;
    m.spend(16);
    if !branch(m, !arcade) {
        m.spend(BRA + END);
        return false;
    }
    let off = m.read_u8(Z::ENABLED) == 0;
    m.spend(16);
    if branch(m, off) {
        m.spend(END);
        return false;
    }
    let mut buttons = 0u8;
    for k in 0..2 {
        if m.read_u8(P::BIOS_PLAYER_STATE[k]) == P::BIOS_PLAYER_PLAYING {
            buttons |= Z::START_BIT[k];
        }
    }
    let pressed = m.read_u8(P::START_PRESSED) & buttons != 0;
    let paused = m.read_u8(Z::ACTIVE) != 0;
    m.spend(92);
    let paused = branch(m, paused);
    m.spend(20);
    let idle = branch(m, !pressed);
    if !paused {
        if idle {
            m.spend(BRA + END);
            return false;
        }
        m.spend(88);
        m.write_u8(Z::ACTIVE, 0xFF);
        m.write_u8(Z::BLINK, 0);
        super::sound::play(m, Z::SOUND_PAUSE);
        return true;
    }
    if !idle {
        m.spend(84 + END);
        m.write_u8(Z::ACTIVE, 0);
        pause_text(m, false);
        super::sound::stop(m, Z::SOUND_PAUSE);
        super::sound::play(m, Z::SOUND_UNPAUSE);
        return false;
    }
    let t = m.read_u8(Z::BLINK);
    m.write_u8(Z::BLINK, t.wrapping_add(1));
    m.spend(44);
    match t & Z::BLINK_PERIOD_MASK {
        0 => {
            m.spend(BN + BSR + BRA);
            pause_text(m, true);
        }
        Z::BLINK_HIDE_AT => {
            m.spend(BT + 8 + BN + BSR);
            pause_text(m, false);
        }
        _ => m.spend(BT + 8 + BT),
    }
    m.spend(END);
    true
}

/// Writes "PAUSE" on the fix layer or erases it. Original: `$013D46` /
/// `$013D3E`.
pub fn pause_text(m: &mut impl Memory, show: bool) {
    let mut p = if show { Z::TEXT_SHOW } else { Z::TEXT_HIDE };
    m.spend(if show { 28 } else { 16 + BRA + 12 });
    let mut at = Z::TEXT_AT;
    loop {
        let c = m.read_u8(p);
        m.spend(8);
        if branch(m, c == 0) {
            m.spend(RTS);
            return;
        }
        super::hud::put_then(m, at, Z::TEXT_ATTR | u16::from(c), 8 + crate::cycles::BRA);
        at = at.wrapping_add(Z::TEXT_COLUMN);
        p += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestMachine;

    #[test]
    fn pressed_and_autorepeat() {
        let mut m = TestMachine::default();
        m.write_u8(P::REPEAT_FIRST, 2);
        m.write_u8(P::REPEAT_NEXT, 1);
        m.write_u8(P::BIOS_P1, 0x10);
        read_live(&mut m);
        let pad = P::WORK[0];
        assert_eq!(m.read_u8(pad + P::PAD_PRESSED), 0x10);
        assert_eq!(m.read_u8(pad + P::PAD_REPEAT), 0x10);
        read_live(&mut m);
        assert_eq!(m.read_u8(pad + P::PAD_PRESSED), 0);
        assert_eq!(m.read_u8(pad + P::PAD_REPEAT), 0);
        read_live(&mut m);
        assert_eq!(m.read_u8(pad + P::PAD_REPEAT), 0x10);
    }

    #[test]
    fn no_pause_on_arcade() {
        let mut m = TestMachine::default();
        m.write_u8(bios_ram::MVS_FLAG, 1);
        m.write_u8(Z::ENABLED, 0xFF);
        m.write_u8(P::START_PRESSED, 0xFF);
        assert!(!poll_pause(&mut m));
    }
}

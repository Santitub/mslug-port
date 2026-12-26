//! Command queue to the sound driver (Z80).
//!
//! The game does not talk to the Z80 directly: it queues commands and one is
//! sent on each vblank. Original: `InputQueue_InitAndPushOp4_00212E` (it is
//! actually the sound queue), `Sound_PumpQueue_00226a`,
//! `Sound_PollReply_002242`.

use crate::cycles::{branch, BRA, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BSR, JSR, RTS};
use crate::layout::{bios_ram, hw, sound as L};
use crate::mem::Memory;

/// Empties the queue and queues the start command. Original:
/// `InputQueue_InitAndPushOp4_00212E`.
pub fn init_queue(m: &mut impl Memory) {
    m.spend(88);
    m.write_u32(L::QUEUE_READ, 0); // read and write indices
    m.write_u8(L::REPLY, 0);
    m.write_u8(L::REPLY_SEEN, 0);
    m.write_u8(L::REPLY_AUX, 0);
    m.write_u8(L::LAST_SYSTEM_CMD, 0xFF);
    push(m, L::CMD_INIT);
}

/// Queues a command. System ones (`< FIRST_SOUND_CODE`) are not repeated in a
/// row. If the queue is full, the command is lost. Original: `$002152` (end of
/// `InputQueue_InitAndPushOp4`).
pub fn push(m: &mut impl Memory, cmd: u8) {
    m.spend(8);
    if cmd < L::FIRST_SOUND_CODE {
        if cmd == m.read_u8(L::LAST_SYSTEM_CMD) {
            m.spend(BN + 16 + BT + RTS);
            return;
        }
        m.spend(BN + 16 + BN + 16);
        m.write_u8(L::LAST_SYSTEM_CMD, cmd);
    } else {
        m.spend(BT);
    }
    m.spend(20 + 16 + 14 + 4 + 8 + 16);
    let w = m.read_u16(L::QUEUE_WRITE);
    m.write_u8(L::QUEUE + u32::from(w), cmd);
    let next = (w + 1) % L::QUEUE_LEN;
    if next == m.read_u16(L::QUEUE_READ) {
        // Full: the last system command is forgotten too.
        m.spend(BT + 16 + RTS);
        m.write_u8(L::LAST_SYSTEM_CMD, 0xFF);
    } else {
        m.spend(BN + 16 + RTS);
        m.write_u16(L::QUEUE_WRITE, next);
    }
}

/// Cancels the pending coin sound. Original: `$002126`.
pub fn cancel_coin_sound(m: &mut impl Memory) {
    m.spend(32);
    m.write_u8(L::COIN_SOUND_REQUEST, 0);
}

/// The BIOS requests the coin sound (vector `COIN_SOUND` of the header); it is
/// sent on the next vblank. Original: `$0022BE`.
pub fn request_coin_sound(m: &mut impl Memory) {
    m.spend(32);
    m.write_u8(L::COIN_SOUND_REQUEST, 1);
}

/// Vblank: sends the coin sound if requested or, otherwise, the next command in
/// the queue, and collects the Z80's reply. Original: `Sound_PumpQueue_00226a`.
pub fn pump(m: &mut impl Memory) {
    if m.read_u8(L::COIN_SOUND_REQUEST) != 0 {
        m.spend(16 + BN + 16);
        m.write_u8(L::COIN_SOUND_REQUEST, 0);
        m.write_u8(hw::SOUND, hw::SOUND_CMD_COIN);
        m.spend(16);
        m.spend(BRA + RTS);
        return;
    }
    m.spend(16 + BT);
    let reply = m.read_u8(hw::SOUND);
    m.write_u8(L::REPLY, reply);
    m.spend(16 + 16 + 16 + 16);
    let r = m.read_u16(L::QUEUE_READ);
    if r != m.read_u16(L::QUEUE_WRITE) {
        m.spend(BN + 20);
        let cmd = m.read_u8(L::QUEUE + u32::from(r));
        m.write_u8(hw::SOUND, cmd);
        m.spend(26);
        m.spend(4 + 8 + 16 + RTS);
        m.write_u16(L::QUEUE_READ, (r + 1) % L::QUEUE_LEN);
    } else {
        m.spend(BT + RTS);
    }
}

/// New reply from the driver (`0xFF` = none). Valid replies have bit 7, and the
/// value is in bits 1..6. Original: `Sound_PollReply_002242`.
pub fn poll_reply(m: &mut impl Memory) -> u8 {
    m.spend(32);
    let r = m.read_u8(L::REPLY);
    let same = r == m.read_u8(L::REPLY_SEEN);
    if branch(m, same) {
        m.spend(20);
        return 0xFF;
    }
    m.write_u8(L::REPLY_SEEN, r);
    m.spend(16);
    if branch(m, r & 0x80 == 0) {
        m.spend(20);
        return 0xFF;
    }
    m.spend(32);
    (r - 0x80) >> 1
}

/// Requests sound `code` (high byte = channel / type, low = sound): both bytes
/// are queued. In the arcade demo, only if setting `DEMO SOUND` is on.
/// Original: `$002352` (→ `$00219C`).
pub fn play(m: &mut impl Memory, code: u16) {
    let in_demo = m.read_u8(bios_ram::USER_MODE) == bios_ram::USER_MODE_ATTRACT;
    if in_demo && m.read_u8(L::DEMO_SOUND) == 0 {
        m.spend(20 + BN + 16 + BT + RTS);
        return;
    }
    m.spend(20 + if in_demo { BN + 16 + BN } else { BT } + JSR + RTS);
    play_always(m, code);
}

/// Extra life sound of the player who owns task `t` (1's if its owner is player
/// 1's entity; otherwise, 2's). Returns the code. Original:
/// `Player_PlayLifeMusic_032ed0` (`asm/player/core_032aa8.s`).
pub fn play_extra_life(m: &mut impl Memory, t: u32) -> u16 {
    let p1 = m.read_u32(t + L::EXTRA_LIFE_OWNER) == crate::layout::PLAYER_ENTITY[0];
    let code = L::EXTRA_LIFE[usize::from(!p1)];
    m.spend(42);
    let cost = if branch(m, !p1) { 20 } else { 30 };
    m.spend(cost + 36);
    play(m, code);
    code
}

/// Like [`play`] without checking the demo. Original: `$00219C`.
pub fn play_always(m: &mut impl Memory, code: u16) {
    if code >= L::CODE_LIMIT {
        m.spend(8 + BN + RTS);
        return;
    }
    if (code as u8) < L::FIRST_SOUND_CODE {
        m.spend(8 + BT + 8 + BN + RTS);
        return;
    }
    m.spend(8 + BT + 8 + BT + 4 + 4);
    let hi = code & 0xFF00;
    for skip in [0x100, 0x300, 0x200] {
        m.spend(8);
        if branch(m, hi == skip) {
            m.spend(RTS);
            return;
        }
    }
    // $0021CC–$0021DA: channel without the demo test?
    let music = hi >= L::MUSIC_FIRST;
    m.spend(8 + if music { BT } else if hi == 0 { BN + 4 + BT } else { BN + 4 + BN + BRA });
    if hi == 0 || music {
        m.spend(16);
        let c = m.read_u8(bios_ram::MVS_FLAG) == 0;
        if !branch(m, c) {
            m.spend(16);
            let c = m.read_u8(L::MVS_DEMO_SOUND) == 0;
            if !branch(m, c) {
                m.spend(20);
                let c = m.read_u8(bios_ram::USER_MODE) != bios_ram::USER_MODE_ATTRACT;
                if !branch(m, c) {
                    m.spend(RTS);
                    return;
                }
            }
        }
    }
    m.spend(16);
    let c = m.read_u8(L::SOUND_LOCK) == 0;
    if !branch(m, c) {
        m.spend(8);
        if !branch(m, code < L::MUSIC_FIRST) {
            m.spend(RTS);
            return;
        }
    }
    m.spend(10 + 22 + BSR + 8 + BRA);
    push(m, (code >> 8) as u8);
    push(m, code as u8);
}

/// Stops sound `code`. Original: `$002222`.
pub fn stop(m: &mut impl Memory, code: u16) {
    m.spend(10 + 4 + BSR + 8 + BRA);
    push(m, L::CMD_STOP);
    play_always(m, code);
}

/// Blocks / unblocks music and voices. Original: `$002230` / `$00223A`.
pub fn lock(m: &mut impl Memory, on: bool) {
    m.spend(32);
    m.write_u8(L::SOUND_LOCK, if on { 0xFF } else { 0 });
}

/// Restarts the driver / silences everything. Original: `$0022C8` / `$0022CE`.
pub fn reset(m: &mut impl Memory) {
    m.spend(14);
    push(m, L::CMD_RESET);
}
pub fn silence(m: &mut impl Memory) {
    m.spend(14);
    push(m, L::CMD_SILENCE);
}

/// Effects (`$002308`) or music (`$002312`) setting: the command and the value
/// (encoded as a sound: `v + 0x20`, with `0xFF` if out of range).
pub fn setting(m: &mut impl Memory, music: bool, v: u8) {
    m.spend(if music { 14 } else { 24 } + 52);
    push(m, if music { L::CMD_MUSIC_SETTING } else { L::CMD_EFFECT_SETTING });
    let (x, carry) = v.overflowing_add(L::FIRST_SOUND_CODE);
    push(m, if carry { 0xFF } else { x });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestMachine;

    #[test]
    fn queue_dedupes_system_cmds_and_drops_when_full() {
        let mut m = TestMachine::default();
        init_queue(&mut m);
        assert_eq!(m.read_u16(L::QUEUE_WRITE), 1);
        push(&mut m, L::CMD_INIT); // repeated system command: not queued
        assert_eq!(m.read_u16(L::QUEUE_WRITE), 1);
        for _ in 0..40 {
            push(&mut m, 0x40);
        }
        assert_eq!(m.read_u16(L::QUEUE_WRITE), 31);
        pump(&mut m);
        assert_eq!(m.read_u16(L::QUEUE_READ), 1);
        assert_eq!(m.read_u8(hw::SOUND), L::CMD_INIT);
    }

    #[test]
    fn reply_is_reported_once() {
        let mut m = TestMachine::default();
        m.write_u8(L::REPLY, 0x86);
        assert_eq!(poll_reply(&mut m), 3);
        assert_eq!(poll_reply(&mut m), 0xFF);
    }
}

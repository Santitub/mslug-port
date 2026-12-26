//! NEO GEO boot animation: the logo stretches and lights up and "MAX 330 MEGA
//! PRO-GEAR SPEC" appears letter by letter, with its tune.
//!
//! One frame per vblank: each one queues the message that copies the sprite
//! tables from RAM to VRAM (run by `SYSTEM_INT1`), sets the pending colours and
//! calls the routine of the current step.
//!
//! Original: `$C169B0`-`$C16ECE` of the `asia-s3` BIOS, not decompiled.

use super::bios_boot::{call, movem_zero, sprites_clear};
use super::bios_main::{fix_blank, queue_message, quit};
use crate::cycles::{branch, dbra, dbra_step, BRA, JSR, RTS};
use crate::layout::{bios_boot as K, bios_code as B, bios_eyecatcher as E, bios_main as L, bios_ram as R, hw};
use crate::mem::{Flow, Machine, Memory};

fn add16(m: &mut impl Memory, a: u32, by: u16) -> u16 {
    let v = m.read_u16(a).wrapping_add(by);
    m.write_u16(a, v);
    v
}

/// Original: `$C169B0`.
pub fn start(m: &mut impl Machine) -> Flow {
    m.write_u8(B::SOUND, L::SOUND_RESET);
    m.spend(16 + 20 + 4 + 12 + 12);
    m.write_u16(E::STEP, 0);
    m.write_u16(E::COLORS_PENDING, 0);
    m.write_u8(hw::NO_SHADOW, 0);
    m.spend(16 + 20 + JSR);
    m.set_interrupt_mask(0);
    let mut r = m.regs();
    r.a[5] = B::RAM;
    r.d[0] = 0;
    m.set_regs(r);
    call(L::WAIT_VBLANK, E::FRAME)
}

/// Queues the copy of the tables and waits for the vblank. Original: `$C169D6`.
pub fn frame(m: &mut impl Machine) -> Flow {
    m.spend(84);
    m.write_u8(B::MESS_BUSY, 1);
    queue_message(m, E::MSG_TABLES);
    m.write_u8(B::MESS_BUSY, 0);
    call(L::WAIT_VBLANK, E::FRAME_VBLANK)
}

/// End of the current step. Original: `$C16A50`.
pub fn frame_again(m: &mut impl Machine) -> Flow {
    m.spend(BRA);
    frame(m)
}

/// Checks whether to stop (coins on arcade machines, any button on a console),
/// sets the colours and goes to the current step. Original: `$C169F0`.
pub fn frame_vblank(m: &mut impl Machine) -> Flow {
    m.spend(32);
    let console = m.read_u8(R::MVS_FLAG) == 0;
    if branch(m, console) {
        m.spend(20);
        let buttons = m.read_u8(B::PAD_COPY[0] + 3) & 0xF0;
        if branch(m, buttons != 0) {
            return quit(m);
        }
        m.spend(16);
        let start = m.read_u8(B::STATUS_PRESSED) & 1;
        if branch(m, start != 0) {
            return quit(m);
        }
    } else {
        m.spend(16);
        let credits = m.read_u16(B::CREDITS);
        if !branch(m, credits == 0) {
            m.spend(BRA);
            return leave(m);
        }
    }
    m.spend(12);
    let pending = m.read_u16(E::COLORS_PENDING) != 0;
    if !branch(m, !pending) {
        m.spend(16 + 20 + 4);
        let from = m.read_u32(E::COLORS);
        for k in 0..5 {
            let c = m.read_u16(from + k * 2);
            m.write_u16(E::LOGO_COLORS + k * 2, c);
            m.spend(12 + dbra_step(k, 5));
        }
        let back = m.read_u16(from + 10);
        m.write_u16(hw::BACKDROP_COLOR, back);
        m.spend(20 + 16);
        m.write_u16(E::COLORS_PENDING, 0);
    }
    m.spend(56);
    let step = u32::from(m.read_u16(E::STEP));
    let to = m.read_u32(E::STEP_TABLE + step * 4);
    call(to, E::FRAME_AGAIN)
}

/// Sets up the colours of group `n`. Original: `$C16EB8`.
fn set_colors(m: &mut impl Memory, n: u8) {
    m.spend(126);
    m.write_u32(E::COLORS, E::COLOR_SETS + u32::from(n) * 12);
    m.write_u16(E::COLORS_PENDING, 1);
}

/// Next colours in the list. Original: `$C16E62`.
fn next_colors(m: &mut impl Memory) {
    m.spend(94);
    let i = u32::from(m.read_u16(E::INDEX));
    let n = m.read_u8(E::LOGO_IN_COLORS + i);
    set_colors(m, n);
    add16(m, E::INDEX, 1);
}

/// Counts a frame and tells whether to skip it (`mask`).
fn off_beat(m: &mut impl Memory, mask: u16) -> bool {
    m.spend(32);
    let n = add16(m, L::COUNTER, 1);
    let skip = branch(m, n & mask != 0);
    if skip {
        m.spend(RTS);
    }
    skip
}

fn go(m: &mut impl Memory, step: u16, counter: u16) {
    m.write_u16(E::STEP, step);
    m.write_u16(L::COUNTER, counter);
}

// --- Step 0: sets up the sprites.

/// Original: `$C16A98`.
pub fn setup(m: &mut impl Machine) -> Flow {
    m.spend(16);
    m.write_u8(hw::PAL_BANK1, 0);
    m.spend(16 + 4 + 20);
    clear_from_top(m);
    Flow::Goto(E::CLEAR_PALETTE1)
}

fn clear_from_top(m: &mut impl Machine) {
    let mut r = m.regs();
    r.d[..4].fill(0);
    r.a[0] = K::PALETTE_END;
    r.d[7] = 0x7F;
    m.set_regs(r);
}

/// One iteration of clearing a palette bank.
fn clear_palette(m: &mut impl Machine) -> bool {
    let mut r = m.regs();
    for _ in 0..4 {
        r.a[0] = movem_zero(m, r.a[0], 4);
    }
    let again = r.d[7] != 0;
    r.d[7] = if again { r.d[7] - 1 } else { 0xFFFF };
    m.spend(if again { BRA } else { 14 });
    m.set_regs(r);
    again
}

/// Original: `$C16AB0`.
pub fn clear_palette1(m: &mut impl Machine) -> Flow {
    if clear_palette(m) {
        return Flow::Wait;
    }
    m.write_u8(hw::PAL_BANK0, 0);
    m.spend(40);
    clear_from_top(m);
    Flow::Goto(E::CLEAR_PALETTE0)
}

/// Original: `$C16AD4`.
pub fn clear_palette0(m: &mut impl Machine) -> Flow {
    if clear_palette(m) {
        return Flow::Wait;
    }
    m.spend(28);
    let busy = m.read_u8(B::MESS_BUSY).wrapping_add(1);
    m.write_u8(B::MESS_BUSY, busy);
    call(B::FIX_CLEAR, E::SETUP_SPRITES)
}

/// Builds the two sprite sets of the logo. Original: `$C16AF0`.
pub fn setup_sprites(m: &mut impl Machine) {
    m.spend(JSR);
    sprites_clear(m);
    m.write_u32(L::TEXT_COLOR, 0x0DDD_0000);
    m.spend(20 + 20 + 4 + 12 + 22 + 4 + JSR);
    let high = u16::from(m.read_u8(E::CART_LOGO_BANK)) << 8;
    let high = logo_tiles(m, E::LOGO_TILES[0], 0x40, high, 0xF01);
    m.spend(44);
    let high = logo_tiles(m, E::LOGO_TILES[1], 0x4C0, high, 0xF00);
    m.write_u16(hw::VRAM_ADDR, 0);
    m.spend(12);
    m.write_u16(hw::VRAM_MOD, 2);
    m.spend(12 + 4);
    for i in 0..0x20 {
        m.write_u16(hw::VRAM_RW, high);
        m.spend(8 + dbra_step(i, 0x20));
    }
    m.spend(76 + 35 * 8 + dbra(35));
    queue_message(m, E::MSG_SPRITES);
    // Positions: the first one free and the rest chained to it.
    m.write_u16(E::LEFT_X, 0xE404);
    for k in 1..36 {
        m.write_u16(E::LEFT_X + k * 2, K::CHAINED);
    }
    m.spend(48 + 18 * 8 + dbra(18) + 8 + 18 * 8 + dbra(18));
    m.write_u16(E::RIGHT_X, 0);
    m.write_u16(E::LEFT_Y, 0x4B80);
    for k in 0..18 {
        m.write_u16(E::SHRINK + k * 2, 0x00FF);
        m.write_u16(E::SHRINK + (18 + k) * 2, 0x0FFF);
    }
    m.spend(74);
    set_colors(m, 0);
    go(m, 1, 0);
    let busy = m.read_u8(B::MESS_BUSY).wrapping_sub(1);
    m.write_u8(B::MESS_BUSY, busy);
}

/// Writes 18 sprites of 4 tiles and 28 empty ones. Returns the resulting `d2`.
/// Original: `$C16E7C`.
fn logo_tiles(m: &mut impl Memory, mut from: u32, mut at: u16, mut tile: u16, attr: u16) -> u16 {
    m.spend(20);
    m.write_u16(hw::VRAM_MOD, 1);
    m.spend(12 + 4);
    for i in 0..18 {
        m.write_u16(hw::VRAM_ADDR, at);
        m.spend(12 + 4);
        for k in 0..4 {
            tile = (tile & 0xFF00) | u16::from(m.read_u8(from));
            from += 1;
            m.spend(8);
            m.write_u16(hw::VRAM_RW, tile);
            m.spend(12);
            m.write_u16(hw::VRAM_RW, attr);
            m.spend(8 + dbra_step(k, 4));
        }
        tile |= 0xFF;
        m.spend(4 + 4);
        for k in 0..28 {
            m.write_u16(hw::VRAM_RW, tile);
            m.spend(12);
            m.write_u16(hw::VRAM_RW, 0);
            m.spend(8 + dbra_step(k, 28));
        }
        m.spend(8 + dbra_step(i, 18));
        at = at.wrapping_add(0x40);
    }
    m.spend(RTS);
    tile
}

// --- Pasos 1 a 9.

/// Step 1: the logo grows. After five frames, the tune (unless the arcade
/// machine has it disabled). Original: `$C16B9C`.
pub fn grow(m: &mut impl Machine) -> Flow {
    m.spend(32);
    let n = add16(m, L::COUNTER, 1);
    if !branch(m, n != 5) {
        m.spend(12);
        let console = m.read_u8(R::MVS_FLAG) == 0;
        let play = branch(m, console) || {
            m.spend(16);
            let off = m.read_u8(L::DEMO_SOUND_OFF) != 0;
            !branch(m, off)
        };
        if play {
            let mut r = m.regs();
            r.d[0] = (r.d[0] & 0xFFFF_0000) | u32::from(n);
            m.set_regs(r);
            return Flow::Goto(E::JINGLE);
        }
    }
    grow_sprites(m);
    Flow::Return
}

/// Original: `$C16BB8`.
pub fn jingle(m: &mut impl Machine) {
    m.write_u8(B::SOUND, E::SOUND_JINGLE);
    m.spend(16);
    grow_sprites(m);
}

/// Original: `$C16BC0`.
fn grow_sprites(m: &mut impl Memory) {
    m.spend(8);
    let odd = m.read_u16(L::COUNTER) & 1 != 0;
    if !branch(m, odd) {
        m.spend(68 + 18 * 8 + dbra(18) + 8);
        add16(m, E::LEFT_Y, 0x480u16.wrapping_neg());
        let size = m.read_u16(E::SHRINK).wrapping_add(0x100);
        for k in 0..18 {
            m.write_u16(E::SHRINK + k * 2, size);
        }
        if !branch(m, size != 0xFFF) {
            m.spend(36);
            m.write_u16(E::INDEX, 0);
            go(m, 2, 10);
        }
    }
    m.spend(RTS);
}

/// Step 2: ten frames still. Original: `$C16BFE`.
pub fn hold(m: &mut impl Machine) {
    m.spend(12);
    let left = add16(m, L::COUNTER, 0xFFFF);
    if !branch(m, left != 0) {
        m.spend(12);
        m.write_u16(E::STEP, 3);
    }
    m.spend(RTS);
}

/// Step 3: narrows to the left. Original: `$C16C0C`.
pub fn narrow(m: &mut impl Machine) {
    if off_beat(m, 1) {
        return;
    }
    m.spend(48);
    next_colors(m);
    add16(m, E::LEFT_X, 0x100u16.wrapping_neg());
    let size = m.read_u8(E::SHRINK + 1);
    m.write_u8(E::SHRINK + 1, size.wrapping_sub(0x10));
    if !branch(m, size >= 0x10) {
        m.spend(120);
        m.write_u16(E::SHRINK_RIGHT, 0x0F00);
        let x = m.read_u16(E::LEFT_X);
        m.write_u16(E::RIGHT_X, x);
        m.write_u16(E::LEFT_X, 0x6404);
        m.write_u16(E::RIGHT_Y, 0x0800);
        go(m, 4, 0);
        m.write_u16(E::LETTER, 0);
        m.write_u16(E::LETTER_AT, 0x71B0);
        m.write_u32(E::LETTER_FROM, E::LETTERS);
    }
    m.spend(RTS);
}

/// Step 4: the other face opens. Original: `$C16C66`.
pub fn widen(m: &mut impl Machine) {
    if off_beat(m, 1) {
        return;
    }
    m.spend(44);
    next_colors(m);
    add16(m, E::RIGHT_X, 0x100);
    let mut size = m.read_u8(E::SHRINK_RIGHT + 1);
    if !branch(m, size != 0) {
        m.spend(4);
        size = 0xFF;
    }
    m.spend(28);
    size = size.wrapping_add(0x10);
    m.write_u8(E::SHRINK_RIGHT + 1, size);
    if !branch(m, size != 0xFF) {
        m.spend(24);
        go(m, 5, 0);
    }
    m.spend(RTS);
}

/// Step 5: one letter every four frames. Original: `$C16CA4`.
pub fn letters(m: &mut impl Machine) {
    if off_beat(m, 3) {
        return;
    }
    m.spend(216);
    let at = m.read_u32(B::MESS_END);
    let (to, from) = (m.read_u16(E::LETTER_AT), m.read_u32(E::LETTER_FROM));
    m.write_u32(at, 0);
    m.write_u32(at + 4, 0x0301_0002);
    m.write_u16(at + 8, 0x0102);
    m.write_u16(at + 10, 3);
    m.write_u16(at + 12, to);
    m.write_u16(at + 14, 4);
    m.write_u32(at + 16, from);
    m.write_u16(at + 20, 0);
    m.write_u32(B::MESS_END, at + 22);
    m.write_u32(E::LETTER_FROM, from.wrapping_add(4));
    m.write_u16(E::LETTER_AT, to.wrapping_add(0x20));
    let n = add16(m, E::LETTER, 1);
    if !branch(m, n != 0xF) {
        m.spend(12);
        m.write_u16(E::LETTER_AT, 0x7192);
    }
    m.spend(20);
    if !branch(m, n != 0x20) {
        m.spend(24);
        go(m, 6, 20);
    }
    m.spend(RTS);
}

/// Step 6: twenty frames still. Original: `$C16D1E`.
pub fn pause(m: &mut impl Machine) {
    m.spend(12);
    let left = add16(m, L::COUNTER, 0xFFFF);
    if !branch(m, left != 0) {
        m.spend(36);
        go(m, 7, 0);
        m.write_u16(E::INDEX, 0);
    }
    m.spend(RTS);
}

/// Step 7: the logo's flash. Original: `$C16D38`.
pub fn flash(m: &mut impl Machine) {
    m.spend(36);
    let n = add16(m, L::COUNTER, 1);
    if !branch(m, n & 1 != 0) {
        m.spend(100);
        let i = u32::from(m.read_u16(E::INDEX));
        let set = m.read_u8(E::FLASH_COLORS + i);
        set_colors(m, set);
        let i = add16(m, E::INDEX, 1);
        if !branch(m, i != 0x10) {
            m.spend(24);
            go(m, 8, 180);
        }
    }
    m.spend(RTS);
}

/// Step 8: three seconds and the end, or the region notice. Original:
/// `$C16D7A`.
pub fn wait_end(m: &mut impl Machine) -> Flow {
    m.spend(12);
    let left = add16(m, L::COUNTER, 0xFFFF);
    if branch(m, left != 0) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(12);
    let console = m.read_u8(R::MVS_FLAG) == 0;
    let region = m.read_u8(R::MVS_FLAG + 1);
    if !branch(m, console) {
        m.spend(16);
        if branch(m, region == 1) {
            m.spend(JSR);
            return call(L::SOUND_SYNC, E::NOTICE_SYNC);
        }
    }
    m.spend(12);
    if !branch(m, region == 0) {
        return quit(m);
    }
    m.spend(20 + JSR);
    m.write_u32(L::TEXT_COLOR, L::COLOR_WHITE);
    fix_blank(m);
    m.spend(50);
    show_notice(m, E::MSG_JAPAN);
    Flow::Return
}

/// Original: `$C16DE4`.
fn show_notice(m: &mut impl Memory, msg: u32) {
    m.spend(68);
    queue_message(m, msg);
    go(m, 9, 300);
}

/// US arcade machine: the notice uses the BIOS graphics. Original: `$C16DA2`.
pub fn notice_sync(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(L::WAIT_VBLANK, E::NOTICE_USA)
}

/// Original: `$C16DA6`.
pub fn notice_usa(m: &mut impl Machine) {
    m.write_u8(B::SOUND_OFF, 0xFF);
    m.spend(12);
    m.write_u8(K::VECTOR_BIOS, 0);
    m.spend(16);
    m.write_u8(K::FIX_BIOS, 0);
    m.spend(16);
    m.write_u32(L::TEXT_COLOR, 0);
    m.spend(20 + 20 + 20 + 4);
    for k in 0..8 {
        let v = m.read_u32(E::NOTICE_COLORS + k * 4);
        m.write_u32(E::NOTICE_PALETTE + k * 4, v);
        m.spend(20 + dbra_step(k, 8));
    }
    m.spend(JSR);
    fix_blank(m);
    m.spend(40);
    show_notice(m, E::MSG_USA);
}

/// Step 9: five seconds of notice. Original: `$C16E18`.
pub fn notice(m: &mut impl Machine) -> Flow {
    m.spend(12);
    let left = add16(m, L::COUNTER, 0xFFFF);
    if branch(m, left == 0) {
        return leave(m);
    }
    m.spend(RTS);
    Flow::Return
}

/// Ends the animation; if the notice was up, gives the graphics back to the
/// cartridge. Original: `$C16E20`.
fn leave(m: &mut impl Machine) -> Flow {
    m.spend(16);
    let step = m.read_u16(E::STEP);
    if branch(m, step != 9) {
        return quit(m);
    }
    m.spend(12);
    let japan = m.read_u8(R::MVS_FLAG + 1) == 0;
    if branch(m, japan) {
        return quit(m);
    }
    m.spend(20 + JSR);
    m.write_u32(L::TEXT_COLOR, 0);
    fix_blank(m);
    m.spend(JSR);
    call(L::SOUND_SYNC, E::LEAVE_SYNC)
}

/// Original: `$C16E40`.
pub fn leave_sync(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    call(L::WAIT_VBLANK, E::LEAVE_END)
}

/// Original: `$C16E44`.
pub fn leave_end(m: &mut impl Machine) -> Flow {
    m.write_u8(B::SOUND, L::SOUND_RESET);
    m.spend(16);
    m.write_u8(L::FIX_CART, 0);
    m.spend(16);
    m.write_u8(L::VECTOR_CART, 0);
    m.spend(16);
    m.write_u8(B::SOUND_OFF, 0);
    m.spend(12);
    quit(m)
}

//! Loading a scene: its scroll layers (each with its camera and a window of 32
//! columns of hardware sprites), the main camera, the view limits and the
//! mission state.
//!
//! Original: `SceneLoader_Main_043568` (and the entry `$043562`, with its own
//! descriptor), `$043D6C`, `Entity_AllocAndInit_051ABE`,
//! `CellMap_ClearSprites32_051ed6`, `CellMap_ClearVramBlock_051f02`,
//! `Spawn_TypeA_013982`, `Spawn_TypeB_013952`, `$0139BE`, `$043EDA`,
//! `Camera_ResetSmoothing_0434EA`, `$07707C`, `$08F158`, `$03EE3A`, `$0997B8`,
//! `$04CB5C`.

use super::video;
use crate::cycles::{dbra_step, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, BSR, JSR, RTS};
use crate::layout::{hw, scene as L, sprites as S, system as Y};
use crate::mem::Memory;

/// Loads scene `n` of the table. Original: `SceneLoader_Main_043568`.
pub fn load(m: &mut impl Memory, n: u8) {
    // $043568–$04356E: index × 8 and table.
    m.spend(8 + 12 + 20);
    load_descriptor(m, L::TABLE + u32::from(n) * L::TABLE_ENTRY);
}

/// Loads the scene described in `entry` (scroll script and layers). Original:
/// `$043562` (with the descriptor in a0).
pub fn load_descriptor(m: &mut impl Memory, entry: u32) {
    let script = m.read_u32(entry);
    m.write_u32(L::SCRIPT_PC, script);
    let layers = m.read_u32(entry + 4);
    for c in L::CAMERAS {
        m.write_u32(c + L::C_LINK, 0);
    }
    // $043574–$04358A, with `$043D6C` (the four links).
    m.spend(34 + 18 + 14 + BSR + (4 * 20 + RTS) + 12 + 4 + 4);

    // Sharing out the hardware sprites: each layer needs a window.
    let (mut high, mut low) = (0u16, 0u16);
    let mut p = layers;
    while m.read_u8(p + L::LAYER_TYPE) != L::LAYER_END {
        if m.read_u8(p + L::LAYER_TYPE) == L::LAYER_HIGH {
            high += L::LAYER_SPRITES;
            m.spend(12 + BN + 8 + 8 + BN + 8 + BRA + 8 + BRA);
        } else {
            low += L::LAYER_SPRITES;
            m.spend(12 + BN + 8 + 8 + BT + 8 + 8 + BRA);
        }
        p += L::LAYER_SIZE;
    }
    m.spend(12 + BT);
    let reserve = u16::from(m.read_u8(p + L::LAYER_END_RESERVE));
    m.spend(4 + 4 + 12 + JSR);
    video::split_sprites(m, low, reserve, high);
    // $0435B0–$0435BE.
    m.spend(12);

    let mut p = layers;
    while m.read_u8(p + L::LAYER_TYPE) != L::LAYER_END {
        let high = m.read_u8(p + L::LAYER_TYPE) == L::LAYER_HIGH;
        // $0435C0–$04360E.
        m.spend(12 + BN + 14 + 4 + 12 + if high { BN } else { BT } + JSR);
        let first = take_sprites(m, high, L::LAYER_SPRITES);
        m.spend(if high { BRA } else { 0 } + 12 + 16 + 16 + JSR);
        let cam = m.read_u32(p + L::LAYER_CAMERA);
        init_layer(m, cam, p + L::LAYER_BOX, first);
        m.spend(12 + 12 + 12 + 16 + 12 + 8 + BRA);
        m.write_u16(cam + L::C_SCALE[0], L::C_SCALE_ONE);
        m.write_u16(cam + L::C_SCALE[1], L::C_SCALE_ONE);
        m.write_u8(cam + L::C_FLAG72, 0);
        m.write_u32(cam + L::C_LONG78, 0);
        p += L::LAYER_SIZE;
    }
    // $0435C0 (end), $043610–$0436DC: camera, `$043EDA` (collision map, 0x400
    // longs), `$0434EA`, and `$07707C`, `$08F158` (three times `$08F138`),
    // `$03EE3A`, `$0997B8` and `$04CB5C`.
    let collmap = 16 + 4 + 0x400 * 12 + 0x3FF * BT + 14 + RTS;
    let tail = JSR + (20 + 12 + 20 + 12 + RTS)
        + JSR + (3 * (20 + 18 + (8 + 3 * 12 + RTS)) + RTS)
        + JSR + (16 + 16 + RTS)
        + JSR + (3 * 16 + RTS)
        + JSR + (20 + 4 + 16 + 8 + if m.read_u8(L::MISSION_KEY) < L::MISSIONS { BN + 16 + 4 + 4 + 34 } else { BT } + RTS);
    m.spend(12 + BT + 356 + BSR + collmap + BSR + (20 + 20 + RTS) + 4 * 16 + tail + RTS);

    reset_camera(m);
    for a in L::CLEAR_BYTES {
        m.write_u8(a, 0);
    }
    for a in L::CLEAR_WORDS {
        m.write_u16(a, 0);
    }
    m.write_u16(L::CLEAR_WORD_LAST, 0);
    m.write_u8(L::LOADED, 1);
    let mission = m.read_u8(L::MISSION_KEY);
    let ptr = if mission < L::MISSIONS { m.read_u32(L::MISSION_TABLE + u32::from(mission) * 4) } else { L::NIL };
    m.write_u32(L::MISSION_PTR, ptr);
}

/// Cycles of [`init_layer`] up to the first of the two routines it calls.
const INIT_LAYER: u32 = 240;

/// Main camera, view and smoothing to zero; empty collision map.
fn reset_camera(m: &mut impl Memory) {
    m.write_u16(L::CAMERA_W5E, 0);
    for a in [L::CAMERA_X, L::CAMERA_Y, L::CAMERA_Z] {
        m.write_u32(a, 0);
    }
    for (a, v) in L::VIEW_INIT {
        m.write_u16(a, v);
    }
    m.write_u16(L::CAMERA_W5C, 0);
    m.write_u8(L::FROZEN, 0);
    let w5c = m.read_u16(L::CAMERA_W5C);
    m.write_u16(L::START_W5C, w5c);
    let x = m.read_u16(L::CAMERA_X);
    m.write_u16(L::START_X, x);
    let z = m.read_u16(L::CAMERA_Z);
    m.write_u16(L::START_Z, z);
    for i in 0..L::COLLMAP_LEN / 4 {
        m.write_u32(L::COLLMAP_CELLS + 4 * i, 0);
    }
    for a in L::SMOOTH {
        m.write_u32(a, 0);
    }
}

/// Allocates `n` hardware sprites from the high (`high`) or low area and leaves
/// them chained in a column at full size. Returns the first one. Original:
/// `Spawn_TypeA_013982` / `Spawn_TypeB_013952`.
pub fn take_sprites(m: &mut impl Memory, high: bool, n: u16) -> u16 {
    m.spend(if high { 32 + BN + 30 } else { 40 + BN + 20 } + 44);
    let (cursor, limit) = if high {
        (S::BAND_SPLIT[1], S::BAND_TOTAL)
    } else {
        (S::BAND_CLEAR[1], m.read_u16(S::BAND_FIRST))
    };
    let first = m.read_u16(cursor);
    let end = first.wrapping_add(n);
    debug_assert!(end <= limit, "no hardware sprites");
    m.write_u16(cursor, end);
    chain_sprites(m, first, end.wrapping_sub(1));
    m.spend(20 + RTS);
    first
}

/// Sprites `first..=last`: the first starts a column and the others are chained
/// (SCB3), all without shrinking (SCB2). Original: `$0139BE`.
fn chain_sprites(m: &mut impl Memory, first: u16, last: u16) {
    m.spend(44);
    let mut n = first;
    loop {
        let scb3 = if n == first { 0 } else { hw::SCB3_STICKY };
        vram(m, S::SCB3_FIRST.wrapping_add(n), scb3);
        m.spend(20 + 4);
        vram(m, S::SCB2.wrapping_add(1).wrapping_add(n), hw::SCB2_FULL_SIZE);
        m.spend(20 + 4);
        // The `cmp` after each pair; after the first there is no `bra`.
        m.spend(if n == first { 4 } else { BRA + 4 });
        if n >= last {
            m.spend(BT + RTS);
            return;
        }
        m.spend(BN);
        n += 1;
    }
}

fn vram(m: &mut impl Memory, addr: u16, data: u16) {
    m.write_u32(hw::VRAM_ADDR, (u32::from(addr) << 16) | u32::from(data));
}

/// Prepares a layer's camera: box (4 words in `bx`), sprite window from
/// `first`, everything else to 0; hides its sprites and clears its tiles.
/// Original: `Entity_AllocAndInit_051ABE`.
pub fn init_layer(m: &mut impl Memory, cam: u32, bx: u32, first: u16) {
    m.spend(INIT_LAYER);
    m.write_u16(cam + L::C_SPRITE_BASE, first);
    m.write_u32(cam + L::C_LINK, 0);
    for i in 0..4 {
        let v = m.read_u16(bx + 2 * i);
        m.write_u16(cam + L::C_BOX + 2 * i, v);
    }
    for a in L::C_ORIGIN {
        m.write_u16(cam + a, 0);
    }
    for a in [L::C_WORDS[2], L::C_WORDS[3], L::C_FLAGS] {
        m.write_u16(cam + a, 0);
    }
    for a in L::C_LONGS {
        m.write_u32(cam + a, 0);
    }
    for a in L::C_POS.into_iter().chain([L::C_WORDS[0], L::C_WORDS[1]]) {
        m.write_u16(cam + a, 0);
    }
    m.spend(BSR);
    hide_layer_sprites(m, cam);
    m.spend(BSR);
    clear_layer_tiles(m, cam);
    m.spend(16 + 4 + 32 * 8 + 31 * BT + 14 + RTS);
    for i in 0..L::C_ROWS_LEN {
        m.write_u8(cam + L::C_ROWS + i, 0);
    }
}

/// Hides the layer's 32 columns (SCB3 = 0) and records the VRAM address to
/// restore. Original: `CellMap_ClearSprites32_051ed6`.
pub fn hide_layer_sprites(m: &mut impl Memory, cam: u32) {
    m.spend(16 + 4 + 12 + 8);
    let f = m.read_u8(cam + L::C_FLAGS);
    m.write_u8(cam + L::C_FLAGS, f & !1);
    let base = m.read_u16(cam + L::C_SPRITE_BASE).wrapping_add(S::SCB3_FIRST);
    for i in 0..L::LAYER_SPRITES {
        let a = base.wrapping_add(i);
        m.write_u16(Y::VRAM_ADDR_SHADOW, a);
        m.spend(16);
        m.write_u16(hw::VRAM_ADDR, a);
        m.spend(16);
        m.write_u16(hw::VRAM_RW, 0);
        m.spend(16 + 4 + dbra_step(u32::from(i), u32::from(L::LAYER_SPRITES)));
    }
    m.spend(RTS);
}

/// Tiles (SCB1) of the layer's 32 columns to 0. Original:
/// `CellMap_ClearVramBlock_051f02`.
pub fn clear_layer_tiles(m: &mut impl Memory, cam: u32) {
    m.spend(4 + 12 + 18 + 8 + 4 + 4 + 4 + 4);
    let start = (m.read_u16(cam + L::C_SPRITE_BASE) << 6).wrapping_add(S::SCB1_WORDS);
    for i in 0..L::LAYER_ROWS * 2 {
        vram(m, start.wrapping_add(i as u16), 0);
        m.spend(20 + 4);
        // `dbra` every two words.
        if i % 2 == 1 {
            m.spend(dbra_step(i / 2, L::LAYER_ROWS));
        }
    }
    m.spend(RTS);
}

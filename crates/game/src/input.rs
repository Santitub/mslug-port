//! Controller input.
//!
//! Based on `asm/input/` in the decompilation (`InputEvtThunk_*`,
//! `InputMask_CheckChannelAvail`, `InputMask_ReadCtxSwitchPlayer`,
//! `InputMask_TestChannelBit`, `InputCtx_DemoOverride`,
//! `InputLayout_ReadField2`).
//!
//! Each controllable entity says which pad drives it (`CONTROLLER`). The state
//! of each pad is a 6-byte copy per frame, with the buttons **held** and **just
//! pressed**. While the autopilot of a mission section drives the players, its
//! synthetic pads are read instead of the real ones.

use crate::cycles::{branch, BRA, JSR, RTS};
use crate::entity::{Entity, PlayerId};
use crate::layout::input as L;
use crate::mem::Memory;

/// Buttons (bits of the pad state byte).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buttons(pub u8);

impl Buttons {
    pub const UP: Buttons = Buttons(0x01);
    pub const DOWN: Buttons = Buttons(0x02);
    pub const LEFT: Buttons = Buttons(0x04);
    pub const RIGHT: Buttons = Buttons(0x08);
    pub const A: Buttons = Buttons(0x10);
    pub const B: Buttons = Buttons(0x20);
    pub const C: Buttons = Buttons(0x40);
    pub const D: Buttons = Buttons(0x80);
    pub const LEFT_OR_RIGHT: Buttons = Buttons(0x0C);

    pub const fn or(self, o: Buttons) -> Buttons {
        Buttons(self.0 | o.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// Held this frame.
    Held,
    /// Pressed this frame, not in the previous one.
    Pressed,
}

impl Edge {
    fn offset(self) -> u32 {
        match self {
            Edge::Held => L::PAD_HELD,
            Edge::Pressed => L::PAD_PRESSED,
        }
    }
}

/// Input is ignored for a while when a scene starts (unless the current mode
/// asks to always read it).
pub fn input_suspended(m: &mut impl Memory) -> bool {
    let always = m.read_u8(L::INPUT_GATE) & L::INPUT_GATE_ALWAYS != 0;
    m.spend(20);
    if branch(m, always) {
        return false;
    }
    let running = m.read_u8(L::INPUT_HOLDOFF_TIMER) != 0;
    m.spend(20 + 12);
    !branch(m, !running)
}

/// Pad (state block) read by entity `e`, or `None` if no player controls it
/// (same as a pad with nothing pressed).
fn pad_of(m: &mut impl Memory, e: Entity) -> Option<u32> {
    let pad = controlled_pad(m, e);
    scripted_pad(m, pad)
}

/// The entity's real pad, from its control byte.
fn controlled_pad(m: &mut impl Memory, e: Entity) -> Option<u32> {
    let mut pad = None;
    let c = e.controller(m);
    m.spend(16);
    for k in 0..2 {
        m.spend(16);
        if !branch(m, c != k as u8 + 1) {
            pad = Some(m.read_u32(L::PLAYER_TASK[k] + L::PAD_PTR) & 0xFF_FFFF);
            m.spend(20 + 16);
        }
    }
    pad
}

/// The autopilot replaces the pad: P1's if the entity read P1's, P2's in any
/// other case. Original: `$05D674`.
fn scripted_pad(m: &mut impl Memory, pad: Option<u32>) -> Option<u32> {
    let on = m.read_u8(L::SCRIPTED_INPUT_ACTIVE) != 0;
    m.spend(JSR + 20 + 16);
    let pad = if branch(m, !on) {
        pad
    } else {
        m.spend(4 + 20 + 8);
        if branch(m, pad == Some(L::PAD_LIVE[0])) {
            Some(L::PAD_SCRIPTED[0])
        } else {
            m.spend(20);
            Some(L::PAD_SCRIPTED[1])
        }
    };
    m.spend(20 + RTS);
    pad
}

/// Setup for each query: the buttons and the state to look at.
fn thunk(b: Buttons, edge: Edge) -> u32 {
    // Held direction pairs take one more `ori` (button pairs do not).
    4 + 4 + BRA + if edge == Edge::Held && (b.0 & 0x0F).count_ones() > 1 { 8 } else { 0 }
}

fn pad_byte(m: &mut impl Memory, pad: Option<u32>, edge: Edge) -> u8 {
    match pad {
        // (uninitialised, the pointer is 0 and the ROM is read, as in the
        // original)
        Some(p) => m.read_u8(p + edge.offset()),
        // No pad: the original points at a table of zeros in ROM.
        _ => 0,
    }
}

/// Is any of `b` held/pressed on the pad that controls `e`? Original:
/// `InputEvtThunk_*` with no fixed pad + `InputMask_CheckChannelAvail`.
pub fn pressed(m: &mut impl Memory, e: Entity, b: Buttons, edge: Edge) -> bool {
    m.spend(thunk(b, edge));
    pressed_bits(m, e, b, edge).is_some()
}

/// Bits of `b` held/pressed on the pad that controls `e` (`None` if none).
/// Original: `$05CFA8` (C = any; the byte stays in `d0`).
pub fn pressed_bits(m: &mut impl Memory, e: Entity, b: Buttons, edge: Edge) -> Option<u8> {
    if input_suspended(m) {
        m.spend(20 + RTS);
        return None;
    }
    let pad = pad_of(m, e);
    let v = pad_byte(m, pad, edge) & b.0;
    m.spend(14 + 4);
    let any = branch(m, v != 0);
    m.spend(20 + RTS);
    any.then_some(v)
}

/// Are all of `b` held/pressed on the pad that controls `e`? Original:
/// `$05D00E` (and its siblings `$05D01A`, `$05D026`).
pub fn all_pressed(m: &mut impl Memory, e: Entity, b: Buttons, edge: Edge) -> bool {
    m.spend(4 + 4 + BRA);
    if input_suspended(m) {
        m.spend(20 + RTS);
        return false;
    }
    let pad = pad_of(m, e);
    let all = pad_byte(m, pad, edge) & b.0 == b.0;
    m.spend(14 + 4 + 4);
    branch(m, all);
    m.spend(20 + RTS);
    all
}

/// Like [`pressed`], but on the real pad of a given player (no boot pause, no
/// autopilot). Original: `InputEvtThunk_*` with a fixed pad +
/// `InputMask_TestChannelBit`.
pub fn player_pad_pressed(m: &mut impl Memory, p: PlayerId, b: Buttons, edge: Edge) -> bool {
    m.spend(4 + 4 + 20 + BRA);
    test_bits(m, p, b, edge)
}

fn test_bits(m: &mut impl Memory, p: PlayerId, b: Buttons, edge: Edge) -> bool {
    let on = m.read_u8(L::PAD_LIVE[p.index()] + edge.offset()) & b.0 != 0;
    m.spend(14 + 4);
    branch(m, on);
    m.spend(20 + RTS);
    on
}

/// Debug cheat: up held and D just pressed on player 1's real pad. Original:
/// `InputEvt_ToggleChain_05d288`.
pub fn debug_skip(m: &mut impl Memory) -> bool {
    m.spend(4 + 4 + 20 + JSR);
    let up = test_bits(m, PlayerId::P1, Buttons::UP, Edge::Held);
    if !branch(m, up) {
        m.spend(BRA + 4 + 8 + RTS);
        return false;
    }
    m.spend(4 + 4 + 20 + BRA);
    test_bits(m, PlayerId::P1, Buttons::D, Edge::Pressed)
}

/// Horizontal direction held on `e`'s pad: 0 none, 1 left, 2 right, 3 both.
/// Original: `InputLayout_ReadField2`.
pub fn horizontal_held(m: &mut impl Memory, e: Entity) -> u8 {
    m.spend(4);
    let pad = controlled_pad(m, e);
    m.spend(4);
    if input_suspended(m) {
        m.spend(4 + RTS);
        return 0;
    }
    let pad = scripted_pad(m, pad);
    m.spend(14 + 8 + 10 + RTS);
    (pad_byte(m, pad, Edge::Held) & Buttons::LEFT_OR_RIGHT.0) >> 2
}

/// Control setting: `true` if B jumps (otherwise, up).
pub fn jump_on_button_b(m: &mut impl Memory) -> bool {
    matches!(m.read_u8(L::CONTROL_LAYOUT), 0 | 4)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestRam;

    #[test]
    fn controller_and_script_override() {
        let mut m = TestRam::default();
        let e = Entity::player(PlayerId::P1);
        e.set_controller(&mut m, 1);
        m.write_u32(L::PLAYER_TASK[0] + L::PAD_PTR, L::PAD_LIVE[0]);
        m.write_u8(L::INPUT_GATE, L::INPUT_GATE_ALWAYS);
        m.write_u8(L::PAD_LIVE[0] + L::PAD_HELD, Buttons::RIGHT.0);
        assert!(pressed(&mut m, e, Buttons::RIGHT, Edge::Held));
        assert!(!pressed(&mut m, e, Buttons::RIGHT, Edge::Pressed));
        assert_eq!(horizontal_held(&mut m, e), 2);
        m.write_u8(L::SCRIPTED_INPUT_ACTIVE, 1);
        assert!(!pressed(&mut m, e, Buttons::RIGHT, Edge::Held));
        m.write_u8(L::PAD_SCRIPTED[0] + L::PAD_HELD, Buttons::LEFT.0);
        assert_eq!(horizontal_held(&mut m, e), 1);
    }
}

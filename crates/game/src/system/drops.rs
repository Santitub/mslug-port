//! Loose animated objects created by template: picks graphic and template
//! (random, fixed or from a variant × type matrix); they move with the scenery,
//! are drawn (projected towards the camera centre if the task asks) and are
//! removed out of view. The "thrown" variant also moves with speed and
//! collision and follows a script. Original:
//! `asm/enemies/vehicles/enemy46_drops_banners_046260.s`
//! (`Drop_SpawnRandom_046322` … `Drop_SpawnThrown_046534`).

use super::{anim, items, motion, platforms, rng, sprite, tasks};
use super::tasks::when;
use crate::cycles::taken;
use crate::layout::{drops as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

/// Shrink from `+$9B` (0 = full size) on both axes.
fn set_shrink(m: &mut impl Memory, t: u32) {
    let s = match m.read_u8(t + L::SHRINK) {
        0 => 0xFF,
        s => s,
    };
    let full = m.read_u8(t + L::SHRINK) == 0;
    taken(m, full, 4);
    m.write_u8(t + L::SHRINK_H, s);
    m.write_u8(t + L::SHRINK_V, s);
}

/// Template from the 4×4 matrix (variant × type).
fn matrix_template(m: &mut impl Memory, t: u32) -> u16 {
    let v = u32::from(m.read_u8(t + L::VARIANT) & 3);
    let k = u32::from(m.read_u8(t + L::KIND) & 3);
    m.read_u16(L::TEMPLATE_MATRIX + (v * 4 + k) * 2)
}

/// Random variant (or that of `+$98`), with its graphic and template for the
/// type. Original: `Drop_SpawnRandom_046322`.
pub fn spawn_random(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 188);
    let mut v = m.read_u8(t + L::VARIANT);
    if taken(m, v == 0, 64) {
        let (r, _) = rng::next(m);
        m.write_u8(t + L::DIR, r as u8 & 1);
        let (r, _) = rng::next(m);
        v = (r as u8 & 7) + 1;
    }
    let idx = u32::from(v.wrapping_sub(1) & 0xF);
    m.write_u8(t + L::VARIANT, idx as u8);
    let k = u32::from(m.read_u8(t + L::KIND) & 3);
    let row = m.read_u32(L::TEMPLATE_ROWS + k * 4);
    let tmpl = m.read_u16(row + idx * 2);
    let gfx = m.read_u32(L::GFX_TABLE + idx * 4);
    m.write_u32(t + L::GFX, gfx);
    anim::alloc_entry(m, t, tmpl);
    install(m)
}

/// Fixed template and graphic.
fn spawn_fixed(m: &mut impl Machine, tmpl: u16, gfx: u32) -> Flow {
    let t = m.task_register();
    m.spend(46);
    anim::alloc_entry(m, t, tmpl);
    m.write_u32(t + L::GFX, gfx);
    install(m)
}

/// Original: `Drop_Spawn_Tmpl4F_0463da`.
pub fn spawn_4f(m: &mut impl Machine) -> Flow {
    spawn_fixed(m, L::TMPL_4F, L::GFX_4F)
}

/// Original: `Drop_Spawn_TmplF2_0463ee`.
pub fn spawn_f2(m: &mut impl Machine) -> Flow {
    spawn_fixed(m, L::TMPL_F2, L::GFX_F2)
}

/// Original: `Drop_Spawn_Tmpl1B_046404` / `Drop_Spawn_Tmpl1B_B_04641a`.
pub fn spawn_1b(m: &mut impl Machine) -> Flow {
    spawn_fixed(m, L::TMPL_1B, L::GFX_1B)
}

/// Original: `Drop_Spawn_Tmpl6D_046430`.
pub fn spawn_6d(m: &mut impl Machine) -> Flow {
    spawn_fixed(m, L::TMPL_6D, L::GFX_6D)
}

/// Original: `Drop_Spawn_Tmpl2C_046446`.
pub fn spawn_2c(m: &mut impl Machine) -> Flow {
    spawn_fixed(m, L::TMPL_2C, L::GFX_2C)
}

/// Template `$2B` with one of its three graphics (here the graphic is set
/// before allocating the template). Original: `Drop_Spawn_Tmpl2B_04645c` (and
/// its entries `+$18` / `+$20`).
pub fn spawn_2b(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(46 + if k == 0 { 4 } else { 14 });
    m.write_u32(t + L::GFX, L::GFX_2B[k]);
    anim::alloc_entry(m, t, L::TMPL_2B);
    install(m)
}

/// Template `$3A` (variant 0) or `$12F`. Original:
/// `Drop_Spawn_Tmpl3A_12F_046484`.
pub fn spawn_3a(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let tmpl = if m.read_u8(t + L::VARIANT) == 0 { L::TMPL_3A } else { L::TMPL_12F };
    taken(m, tmpl == L::TMPL_12F, 4);
    spawn_fixed(m, tmpl, L::GFX_3A)
}

/// Graphic A/B and template from the matrix; with `+$9C` attaches a final boss
/// part in its place. Original: `Drop_SpawnFromTable_0464a6` (and `+$0C`).
pub fn spawn_from_table(m: &mut impl Machine, b: bool) -> Flow {
    let t = m.task_register();
    m.spend((if b { 16 } else { 26 }) + 12 + 16 + 146);
    m.write_u32(t + L::GFX, if b { L::GFX_TABLE_B } else { L::GFX_TABLE_A });
    let go = m.read_u8(t + L::WITH_PART) != 0;
    if taken(m, go, 64) {
        let c = tasks::spawn(m, L::PART, t);
        anim::copy_sprite_pos(m, t, c);
        m.write_u16(c + L::PART_CLEAR, 0);
    }
    set_shrink(m, t);
    let tmpl = matrix_template(m, t);
    anim::alloc_entry(m, t, tmpl);
    install(m)
}

/// Copies the direction to the mirroring and installs the loop (in the same
/// frame). Original: `Drop_SpawnRandom_046322__L04637e`.
fn install(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(60);
    let dir = m.read_u8(t + L::DIR) & 1;
    m.write_u8(t + L::FLIP, dir);
    set_handler(m, t, L::RUN);
    run(m)
}

/// Moves with the scenery, draws itself and, out of view, ends on the next
/// frame. Original: `Drop_SpawnRandom_046322+$6E`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    platforms::move_with_scene(m, t);
    sprite::draw_entity_projected(m, t, false);
    let go = items::out_of_view(m, t, Some(L::VIEW));
    when(m, t, go, L::FINISH);
    m.spend(16);
    Flow::Return
}

/// Original: `JmpToScheduler_0463ba`.
pub fn finish(m: &mut impl Machine) -> Flow {
    m.spend(8);
    tasks::finish(m)
}

/// Thrown: X speed = direction × 16 (bit 7 = mirrored), template from the
/// matrix, its own script. Original: `Drop_SpawnThrown_046534`.
pub fn spawn_thrown(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(58 + 128 + 140);
    let dir = m.read_u8(t + L::DIR);
    m.write_u16(t + L::VEL_X, (i16::from(dir as i8) << 4) as u16);
    if taken(m, dir & 0x80 != 0, 12) {
        m.write_u8(t + L::FLIP, 1);
    }
    let tmpl = matrix_template(m, t);
    anim::alloc_entry(m, t, tmpl);
    set_shrink(m, t);
    anim::set_attr(m, t, L::THROWN_ATTR);
    let a = (m.read_u16(t + L::ATTR) & L::THROWN_ATTR_MASK) | L::THROWN_ATTR_SET;
    m.write_u16(t + L::ATTR, a);
    anim::start(m, t, L::THROWN_SCRIPT);
    set_handler(m, t, L::THROWN_RUN);
    thrown_run(m)
}

/// Moves with collision (ignoring the result), animates and, out of view, ends
/// on the next frame with its children. Original:
/// `Drop_SpawnThrown_046534+$80`.
pub fn thrown_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(72);
    let r = m.regs();
    let at = (r.d[3] as u16, r.d[4] as u16);
    motion::on_entity_pos(m, t, |m| motion::move_e_probe(m, t, at));
    anim::step(m, t);
    let go = items::out_of_view(m, t, Some(L::THROWN_VIEW));
    when(m, t, go, L::THROWN_FINISH);
    m.spend(16);
    Flow::Return
}

/// Original: `Jsr5B6ThenJmpScheduler_0465de`.
pub fn thrown_finish(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

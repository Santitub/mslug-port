//! Shrapnel and smoke thrown off: random direction and speed (sine and cosine
//! tables), bounce a few times losing speed and go when the bounces end or out
//! of view. With more than one bounce, only animated every other frame, and
//! never with the camera past the first quarter of the route.
//!
//! Original: `Frag_ScatterSlow_06dce0`, `Frag_Scatter_06dd5c` (with its entries
//! `$06DD16` / `$06DD86`), `Walker_PlayCry_06e31e`, `$06DA90` and
//! `Walker_Nop_06da78`
//! (`asm/enemies/soldiers/bazooka_rocketvehicle_walker_06a000.s`),
//! `Scroll_IsPastQuarter_05e804` and the smokes `Sniper_SmokeA_062536` /
//! `Sniper_SmokeB_062588`
//! (`asm/enemies/soldiers/sniper_camper_mortar_062008.s`).

use super::{anim, items, motion, rng, tasks};
use crate::cycles::branch;
use crate::layout::{shrapnel as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn set_handler(m: &mut impl Memory, t: u32, h: u32) {
    m.write_u32(t + T::HANDLER, h);
}

fn random(m: &mut impl Machine) -> u16 {
    rng::next_regs(m)
}

fn layer(m: &mut impl Memory, t: u32, attr: u16, bits: u16) {
    anim::set_attr(m, t, attr);
    let a = m.read_u16(t + L::ATTR);
    m.write_u16(t + L::ATTR, (a & L::ATTR_KEEP) | bits);
}

/// Has the camera passed the first quarter of its route? (C of `cmp`: position
/// < quarter.) Original: `Scroll_IsPastQuarter_05e804`.
pub fn before_quarter(m: &mut impl Memory) -> bool {
    m.spend(82);
    let pos = m.read_u16(L::SCROLL_POS);
    let span = m.read_u16(L::SCROLL_END).wrapping_sub(m.read_u16(L::SCROLL_START));
    pos < span >> 2
}

/// Graphics by type and the common one. Original: `Walker_PlayCry_06e31e`.
pub fn alloc_gfx(m: &mut impl Memory, t: u32) {
    m.spend(130);
    let k = u32::from(m.read_u8(t + L::KIND) & 3) * 2;
    let g = m.read_u16(L::GFX_BY_KIND + k);
    anim::alloc_entry(m, t, g);
    anim::alloc_entry(m, t, L::GFX_COMMON);
    let e = m.read_u16(t + L::FIRST_ENTRY);
    m.write_u16(t + L::SPRITE_ENTRY, e);
}

fn slow_init(m: &mut impl Memory, t: u32, attr_first: bool) {
    let v = m.read_u16(t + L::SPEED) as i16;
    m.spend(16 + if attr_first { 122 } else { 86 + 36 });
    if !branch(m, v > 0) {
        m.spend(12);
        m.write_u16(t + L::SPEED, L::DEFAULT_SPEED);
    }
    if attr_first {
        layer(m, t, L::SLOW_ATTR, L::SLOW_LAYER);
    }
    m.write_u16(t + L::BOUNCES, 1);
    m.write_u16(t + L::BOUNCES_INIT, 1);
    if !attr_first {
        layer(m, t, L::SLOW_ATTR, L::SLOW_LAYER);
    }
}

/// Slow (smoke), upwards in a wide arc, one bounce. Original:
/// `Frag_ScatterSlow_06dce0`.
pub fn slow(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    slow_init(m, t, false);
    let r = random(m);
    launch(m, t, (r & 0x3E).wrapping_add(0x20), r)
}

/// Slow, flatter. Original: `Frag_ScatterSlow_06dce0+$36`.
pub fn slow_b(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    slow_init(m, t, true);
    let r = random(m);
    launch(m, t, (r & 0x3E).wrapping_add(0x50), r)
}

/// Shrapnel with a random script from table `k`, random speed and three
/// bounces. Original: `Frag_Scatter_06dd5c` / `$06DD86`.
pub fn scatter(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(62 + 136 + 36 + if k == 0 { 10 } else { 0 });
    let i = u32::from(random(m) & 0xF) * 4;
    let s = m.read_u32(L::SCRIPT_TABLES[k] + i);
    if !branch(m, s == L::NO_SCRIPT) {
        m.spend(16);
        anim::start(m, t, s);
    }
    layer(m, t, L::FAST_ATTR, 0);
    let v = (random(m) & 0x700).wrapping_add(0x200);
    m.write_u16(t + L::SPEED, v);
    m.write_u16(t + L::BOUNCES, L::FAST_BOUNCES);
    m.write_u16(t + L::BOUNCES_INIT, L::FAST_BOUNCES);
    alloc_gfx(m, t);
    let r = random(m);
    launch(m, t, (r & 0x3E).wrapping_add(0x20), r)
}

/// `muls.w` of two words.
fn muls(a: u16, b: u16) -> i32 {
    i32::from(a as i16) * i32::from(b as i16)
}

/// Speeds from angle `angle` (index into the tables) and random value `r` (bits
/// 0-2: vertical reach); sometimes, at random, between 1 and 2.5 times faster.
/// Original: `Frag_Scatter_06dd5c+$98`.
fn launch(m: &mut impl Machine, t: u32, angle: u16, r: u16) -> Flow {
    m.spend(408 + 64);
    let k = u32::from(angle) * 2;
    let sin = m.read_u16(L::SINES + k);
    let cos = m.read_u16(L::COSINES + k);
    let d3 = (r & 7) + 1;
    let up = ((muls(sin, d3) as u16 as i16) >> 2) as u16;
    let speed = m.read_u16(t + L::SPEED);
    m.write_u16(t + L::VEL_Y, (muls(up, speed) >> 8) as u16);
    m.write_u16(t + L::VEL_X, (muls(cos, speed) >> 8) as u16);
    let r = random(m) as i8;
    if !branch(m, r > 0) {
        m.spend(260);
        for f in [L::VEL_X, L::VEL_Y] {
            let n = (random(m) & 3) + 2;
            let v = m.read_u16(t + f);
            m.write_u16(t + f, ((muls(n, v) as u16 as i16) >> 1) as u16);
        }
    }
    let vy = m.read_u16(t + L::VEL_Y);
    m.write_u16(t + L::BOUNCE_VY, vy);
    m.write_u16(t + L::GRAVITY, L::GRAVITY_INIT);
    set_handler(m, t, L::LOOP);
    // On falling into the loop, `d3` is the computed reach.
    let mut regs = m.regs();
    regs.d[3] = (regs.d[3] & 0xFFFF_0000) | u32::from(d3);
    m.set_regs(regs);
    run(m)
}

/// Flies; on touching the ground bounces (X to a quarter, the rise to half) and
/// uses up a bounce; animates on alternate frames if it had more than one.
/// Original: `Frag_Scatter_06dd5c+$11E`.
pub fn run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(16 + 24 + 40);
    let regs = m.regs();
    let at = (regs.d[3] as u16, regs.d[4] as u16);
    let hit = motion::on_entity_pos(m, t, |m| motion::move_e(m, t, at));
    if !branch(m, !hit) {
        m.spend(118);
        m.write_u16(t + L::GRAVITY, L::GRAVITY_INIT);
        let vx = m.read_u16(t + L::VEL_X) as i16 >> 2;
        m.write_u16(t + L::VEL_X, vx as u16);
        let vy = (m.read_u16(t + L::BOUNCE_VY) as i16 >> 1) as u16;
        m.write_u16(t + L::VEL_Y, vy);
        m.write_u16(t + L::BOUNCE_VY, vy);
        let n = m.read_u16(t + L::BOUNCES).wrapping_sub(1);
        m.write_u16(t + L::BOUNCES, n);
        if !branch(m, n as i16 > 0) {
            m.spend(28);
            set_handler(m, t, L::GONE);
        }
    }
    let fresh = m.read_u16(t + L::BOUNCES_INIT) == m.read_u16(t + L::BOUNCES);
    let animate = if branch(m, fresh) {
        true
    } else {
        let b = m.read_u8(t + L::BLINK).wrapping_add(1);
        m.write_u8(t + L::BLINK, b);
        m.spend(28);
        !branch(m, b & 1 == 0)
    };
    if animate {
        m.spend(16);
        let early = before_quarter(m);
        if branch(m, !early) {
            m.spend(16);
            anim::step(m, t);
        } else {
            m.spend(30);
        }
    }
    m.spend(16);
    let out = items::out_of_view_seen(m, t, Some(L::MARGINS));
    if !branch(m, !out) {
        m.spend(28);
        set_handler(m, t, L::GONE);
    }
    Flow::Return
}

/// Kills its children and is removed. Original: `$06DA90`.
pub fn gone(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(24);
    tasks::kill_children(m, t);
    tasks::finish(m)
}

/// Empty routine. Original: `Walker_Nop_06da78`.
pub fn idle(m: &mut impl Machine) -> Flow {
    m.spend(16);
    Flow::Return
}

/// Tank smoke (`k` = 0 high, 1 flat): random speed, script and graphic, and
/// leaves as slow shrapnel. Original: `Sniper_SmokeA_062536` /
/// `Sniper_SmokeB_062588`.
pub fn smoke(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    m.spend(68 + 24);
    m.write_u16(t + L::ATTR, L::SMOKE_ATTR);
    let r = random(m);
    m.write_u16(t + L::SPEED, (r & 0x700).wrapping_add(L::SMOKE_SPEED[k]));
    let (s, g) = L::SMOKE_SCRIPTS[usize::from(r & 1 != 0)];
    branch(m, r & 1 == 0);
    m.spend(if r & 1 != 0 { 50 } else { 40 });
    anim::start(m, t, s);
    anim::alloc_entry(m, t, g);
    if k == 0 { slow(m) } else { slow_b(m) }
}

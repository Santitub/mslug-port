//! Probe: sprites of Marco and Tarma at rest (tile numbers, position and
//! palette), for `mslug_core::skins`.
use mslug_core::*;
use std::path::Path;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (from, to): (u32, u32) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    let mut s = Session::with_bios(Path::new("internal/mslug.zip"), Some(Path::new("internal/bios.zip")), false).unwrap();
    s.set_cpu_speed(2);
    let mut last = [String::new(), String::new()];
    for f in 0..=to {
        let p = netplay::auto_start(f);
        let mut p = [p, p];
        if (800..1100).contains(&f) && f % 40 < 4 { p[0] |= Pad::START | Pad::A; p[1] |= Pad::START | Pad::A; }
        if (1160..1200).contains(&f) { p[1] |= Pad::RIGHT; }
        s.step(FrameInputs { pads: [Pad(p[0]), Pad(p[1])] });
        if f == to {
            std::fs::write(&a[3], neogeo_hw::video::frame_to_png(&s.frame_rgba(), SCREEN_W, SCREEN_H)).unwrap();
        }
        if f < from { continue; }
        for pl in 0..2 {
            let e = (mslug_game::layout::PLAYER_ENTITY[pl] - 0x100000) as usize;
            let w = |o: usize| i32::from(i16::from_be_bytes([s.sys.bus.work_ram[e + o], s.sys.bus.work_ram[e + o + 1]]));
            if f == from { println!("P{pl} {:02X?}", &s.sys.bus.work_ram[e..e + 0x60]); }
            let (px, py) = (w(0x22), w(0x24));
            let v = &s.sys.bus.lspc.vram;
            let (mut x, mut y, mut rows) = (0i32, 0i32, 0i32);
            let mut out = String::new();
            for n in 0..381usize {
                let yc = v[0x8200 | n];
                if yc & 0x40 != 0 { x += 16; } else { y = 496 - i32::from(yc >> 7); x = i32::from(v[0x8400 | n] >> 7); rows = i32::from(yc & 0x3F); }
                if rows == 0 || rows > 6 { continue; }
                for r in 0..rows {
                    let (t, at) = (v[n * 64 + r as usize * 2], v[n * 64 + r as usize * 2 + 1]);
                    let code = u32::from(t) | (u32::from(at) << 12 & 0xF0000);
                    if f == from && pl == 0 { println!("spr {n} x{x} y{} code {code:05X} attr {at:04X} zoom {:04X}", (y + r * 16) & 511, v[0x8000 | n]); }
                    out += &format!("({code:#x},{:#x},{x},{}) ", at, (y + r * 16) & 511);
                }
            }
            let _ = (px, py);
            let mine: Vec<String> = {
                let want = if pl == 0 { 0xAA } else { 0xAD };
                out.split(") ").filter(|t| t.contains(&format!(",0x{want:x}"))).map(str::to_string).collect()
            };
            let out = mine.join(" ");
            if out != last[pl] { println!("F{f} P{pl} {out}"); last[pl] = out; }
        }
    }
    for pal in [0xAAusize, 0xAD] { let t = 0x82C8 + pal * 32; println!("table {pal:02X}: {:02X?}", &s.sys.bus.work_ram[t..t + 16]); }
    for pal in [0xAAusize, 0xAD] { println!("{pal:02X}: {:02X?}", &s.sys.bus.palette_ram[pal * 32..pal * 32 + 32]);
        let b = &s.sys.bus.palette_ram[pal * 32..pal * 32 + 32];
        if b.iter().all(|&x| x == 0) { continue; }
        let at: Vec<String> = s.sys.bus.p_rom.windows(28).enumerate().filter(|(_, w)| *w == &b[2..30]).map(|(i, _)| format!("{:06X}", i - 2)).take(3).collect();
        println!("pal {pal:02X} rom {at:?}");
    }
}

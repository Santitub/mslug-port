//! Which instructions of the BIOS sound program can be reached.
//!
//! `cargo run --release -p mslug-sound --example bios_coverage -- internal/mslug.zip out.txt [sec]`
//!
//! Runs the ROM with the emulated Z80: each command on its own (`sec` seconds)
//! and random mixes. Writes the addresses run and from which command.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use neogeo_hw::audio::audio_bus::{AudioBus, AudioBusRef};
use neogeo_hw::cpu::z80::Cpu;
use neogeo_hw::RomSet;

const MS: u64 = 4_000;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let rom = Path::new(&args[1]);
    let seconds: u64 = args.get(3).map_or(60, |s| s.parse().unwrap());
    let (mut cart, mut bios) = (RomSet::default(), RomSet::default());
    cart.load_cart_any(rom).expect("ROM");
    bios.load_parent_bios_zip(&rom.with_file_name("bios.zip")).expect("BIOS");

    let mut jobs: Vec<(String, Vec<(u8, u64)>)> = Vec::new();
    for c in 0..=255u8 {
        let known = matches!(c, 1..=0x10 | 0x5C..=0x5F | 0x7F);
        jobs.push((format!("{c:02X}"), vec![(c, if known { seconds * 1000 } else { 300 } * MS)]));
    }
    let useful = [2u8, 4, 5, 6, 7, 8, 9, 0x10, 0x5C, 0x5D, 0x5E, 0x5F, 0x7F, 0x20];
    for k in 0..200u64 {
        let mut x = (k + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut random = move |n: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 11) % n
        };
        let limit = [2, 30, 400, 3000][k as usize % 4];
        let list = (0..80).map(|_| (useful[random(14) as usize], random(limit * MS) + 300)).collect();
        jobs.push((format!("mix {k}"), list));
    }
    let seen: Mutex<Vec<Option<String>>> = Mutex::new(vec![None; 0x10000]);
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..20 {
            scope.spawn(|| while let Some((name, list)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                let mut bus = AudioBus::new();
                bus.install_m1(cart.cart.m_rom.clone());
                bus.ym.install_v_roms(&cart.cart.v_roms);
                bus.sm1_rom = bios.sm1.clone();
                bus.use_cart_audio = false;
                let mut cpu = Cpu::new();
                cpu.reset();
                let mut here = vec![false; 0x10000];
                let mut sample = 0;
                let mut run = |bus: &mut AudioBus, cycles: u64| {
                    let mut left = cycles as i64;
                    while left > 0 {
                        if bus.soundlatch_pending && bus.nmi_enable && !bus.nmi_asserted {
                            cpu.request_nmi();
                            bus.nmi_asserted = true;
                        }
                        here[cpu.regs.pc as usize] = true;
                        let used = cpu.step(&mut AudioBusRef { bus });
                        bus.ym.elapse_z80_cycles(used);
                        left -= used as i64;
                        sample += used;
                        while sample >= 72 {
                            sample -= 72;
                            bus.ym.step_one_sample();
                            if bus.ym.irq_out {
                                bus.ym.irq_out = false;
                                cpu.request_irq(0xFF);
                            }
                        }
                    }
                };
                run(&mut bus, 100 * MS);
                for &(v, wait) in list {
                    bus.soundlatch = v;
                    bus.soundlatch_pending = true;
                    run(&mut bus, wait);
                }
                let mut seen = seen.lock().unwrap();
                for (slot, _) in seen.iter_mut().zip(&here).filter(|(s, h)| **h && s.is_none()) {
                    *slot = Some(name.clone());
                }
            });
        }
    });
    let seen = seen.into_inner().unwrap();
    let text: String =
        seen.iter().enumerate().filter_map(|(a, n)| n.as_ref().map(|n| format!("{a:04x} {n}\n"))).collect();
    std::fs::write(&args[2], text).unwrap();
}

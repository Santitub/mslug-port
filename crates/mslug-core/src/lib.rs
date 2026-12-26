//! Metal Slug game without an interface, for any frontend (Android, a network
//! server, tests): loads the ROM, runs frames with each player's inputs and
//! delivers picture and sound.
//!
//! - [`Session`]: the machine with the port (routines ported to Rust and, for
//!   whatever is missing, the original ROM: the `--keep-going` mode of
//!   `mslug-sdl`), so that the cheats work and the whole game can be played.
//! - [`Pad`] / [`FrameInputs`]: logical pads of the two players, translated to
//!   the active-low registers of the Neo Geo.
//! - [`netplay`]: base of the multiplayer. The game is deterministic given the
//!   same inputs (the recordings prove it), so it is enough to exchange each
//!   frame's inputs (lockstep) and compare a digest of the RAM
//!   ([`Session::state_hash`]) to detect mismatches.

pub mod bezel;
pub mod debug;
pub mod lan;
pub mod lang;
pub mod netplay;
pub mod post;
pub mod preview;
pub mod scores;
pub mod skins;
pub mod takes;

use anyhow::{Context, Result};
use mslug_code::Program;
pub use neogeo_hw::replay::Inputs;
use neogeo_hw::{RomSet, System, SystemConfig};
use std::path::{Path, PathBuf};

pub use mslug_game::tweaks::{self, Tweaks};
pub use neogeo_hw::video::{SCREEN_H, SCREEN_W};

/// Sound sampling rate (stereo, interleaved i16).
pub const SAMPLE_RATE: u32 = 55_555;
/// Frames per second of the Neo Geo (MVS).
pub const FPS: f64 = 59.185_606;
/// Columns not visible on a real screen (8 on each side).
pub const CROP_X: usize = 8;

/// Logical buttons of a player (pressed = bit at 1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Pad(pub u16);

impl Pad {
    pub const UP: u16 = 1 << 0;
    pub const DOWN: u16 = 1 << 1;
    pub const LEFT: u16 = 1 << 2;
    pub const RIGHT: u16 = 1 << 3;
    /// A fire, B jump, C grenade, D (unused in Metal Slug).
    pub const A: u16 = 1 << 4;
    pub const B: u16 = 1 << 5;
    pub const C: u16 = 1 << 6;
    pub const D: u16 = 1 << 7;
    pub const START: u16 = 1 << 8;
    pub const SELECT: u16 = 1 << 9;
    pub const COIN: u16 = 1 << 10;
    /// Valid bits.
    pub const ALL: u16 = (1 << 11) - 1;

    pub fn has(self, b: u16) -> bool {
        self.0 & b != 0
    }
}

/// Inputs of both players for a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FrameInputs {
    pub pads: [Pad; 2],
}

impl FrameInputs {
    /// Neo Geo registers (active-low). With `swap` ("play as player 2" cheat)
    /// the stick and the buttons go to the other one's port; START, SELECT and
    /// coins do not (the game itself changes who starts). Both players' coins
    /// go in through slot 1 (the BIOS configuration does not accept slot 2).
    pub fn to_inputs(self, swap: bool) -> Inputs {
        let low = |p: Pad| !(p.0 as u8);
        let [a, b] = self.pads;
        let (j1, j2) = if swap { (b, a) } else { (a, b) };
        let mut ss = 0x0F;
        for (p, shift) in [(a, 0), (b, 2)] {
            if p.has(Pad::START) {
                ss &= !(1 << shift);
            }
            if p.has(Pad::SELECT) {
                ss &= !(2 << shift);
            }
        }
        let mut coin = 0x07;
        if a.has(Pad::COIN) || b.has(Pad::COIN) {
            coin &= !1;
        }
        Inputs { p1: low(j1), p2: low(j2), start_select: ss, coin }
    }
}

impl Pad {
    /// Player 1's pad read from the Neo Geo registers (what the frontend's
    /// controls have written): online, everyone plays with their own player 1
    /// controls.
    pub fn from_p1(i: Inputs) -> Pad {
        let mut p = u16::from(!i.p1);
        if i.start_select & 1 == 0 {
            p |= Pad::START;
        }
        if i.start_select & 2 == 0 {
            p |= Pad::SELECT;
        }
        if i.coin & 1 == 0 {
            p |= Pad::COIN;
        }
        Pad(p & Pad::ALL)
    }
}

/// 64-bit FNV-1a over `bytes`, starting from `h`.
fn fnv(h: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(h, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3))
}
const FNV0: u64 = 0xCBF2_9CE4_8422_2325;

/// Digest of the work RAM (see [`Session::state_hash`]).
pub fn state_hash(sys: &System) -> u64 {
    fnv(FNV0, &sys.bus.work_ram[..])
}

/// Digest of whatever is loaded that decides the game: the whole BIOS (program,
/// that of the Z80, the LO table and the fix layer) and the game (program,
/// sound and fix layer). Online, both must have the same one: two BIOSes with
/// the same program but another Z80 ROM do not play the same. Graphics and
/// sound samples do not count (they do not change the game).
pub fn rom_fingerprint(sys: &System) -> u64 {
    let parts: [&[u8]; 7] = [
        &sys.bus.system_rom,
        &sys.bus.p_rom,
        &sys.audio.sm1_rom,
        &sys.audio.m1_rom,
        &sys.lo_rom,
        &sys.bios_sfix,
        &sys.s_rom,
    ];
    parts.iter().fold(FNV0, |h, p| fnv(fnv(h, &(p.len() as u64).to_le_bytes()), p))
}

/// Goes up when the cycle something falls on changes without the ported
/// routines changing: online, both sides must have the same timing.
const TIMING_VERSION: u32 = 3;

/// Digest of the port's code (the routines replaced with Rust and whether
/// vblank comes in halfway through them): two different versions do not play
/// the same.
pub fn code_fingerprint() -> u64 {
    let mut a: Vec<u32> = Vec::new();
    mslug_bridge::install_all(|addr, _| a.push(addr));
    a.sort_unstable();
    a.push(u32::from(Program::live_by_default()));
    a.push(TIMING_VERSION);
    let bytes: Vec<u8> = a.iter().flat_map(|x| x.to_le_bytes()).collect();
    fnv(fnv(FNV0, env!("CARGO_PKG_VERSION").as_bytes()), &bytes)
}

/// The port's program that the sessions (and any frontend's online games) play
/// with: the routines ported to Rust and, for whatever is missing, the
/// original ROM (`--keep-going`). Sets the bridge's global modes.
pub fn port_program() -> Program {
    mslug_bridge::system::set_mode(true, true);
    mslug_bridge::system::set_keep_going(true);
    let mut prog = Program::keep_going();
    mslug_bridge::install_all(|a, f| prog.set_override(a, f));
    prog
}

/// A running game.
pub struct Session {
    pub sys: System,
    prog: Program,
    frame: u32,
    audio: bool,
    /// Zip with the Neo Geo BIOSes, if they are not inside the ROM.
    bios: Option<PathBuf>,
    /// Country chosen for the BIOS (`None` = its own).
    region: Option<u8>,
    /// Recording in progress.
    take: Option<takes::Take>,
}

fn new_system(rom: &Path, bios: Option<&Path>, audio: bool) -> Result<System> {
    let mut sys = System::new(SystemConfig {
        hardware: neogeo_hw::Hardware::Mvs,
        trace_cpu: false,
        trace_audio_io: false,
        audio_sample_rate: audio.then_some(SAMPLE_RATE),
    });
    let mut rs = RomSet::default();
    // The separate BIOS is loaded first, so it takes precedence over those of
    // the romset.
    if let Some(b) = bios {
        rs.load_parent_bios_zip(b).with_context(|| format!("loading the BIOS {}", b.display()))?;
        anyhow::ensure!(!rs.bios.is_empty(), "{} contains no Neo Geo BIOS", b.display());
    }
    rs.load_cart_any(rom).with_context(|| format!("loading {}", rom.display()))?;
    sys.load(rs)?;
    sys.sound = mslug_sound::program(&sys.audio.m1_rom);
    sys.painter = mslug_video::painter();
    sys.reset();
    Ok(sys)
}

impl Session {
    /// Loads the ROM (`mslug.zip` with the BIOS inside or next to it) and
    /// prepares the port. `audio` = generate sound.
    pub fn new(rom: &Path, audio: bool) -> Result<Self> {
        Self::with_bios(rom, None, audio)
    }

    /// Like [`Session::new`], with the BIOSes in a separate zip (`neogeo.zip`).
    pub fn with_bios(rom: &Path, bios: Option<&Path>, audio: bool) -> Result<Self> {
        let sys = new_system(rom, bios, audio)?;
        let prog = port_program();
        Ok(Session { sys, prog, frame: 0, audio, bios: bios.map(Path::to_path_buf), region: None, take: None })
    }

    /// Starts again from the BIOS (like turning it off and on). If it was
    /// recording, the recording ends here.
    pub fn reset(&mut self, rom: &Path) -> Result<()> {
        self.stop_recording();
        self.sys = new_system(rom, self.bios.as_deref(), self.audio)?;
        if let Some(r) = self.region {
            self.sys.bus.set_bios_region(r);
        }
        self.frame = 0;
        Ok(())
    }

    /// BIOS country (0 Japan, 1 USA, 2 Europe), also after a restart. Only
    /// before the first frame: the BIOS reads it at boot. Online, the room's
    /// applies ([`Session::start_net`]).
    pub fn set_region(&mut self, region: u8) {
        self.region = Some(region);
        self.sys.bus.set_bios_region(region);
    }

    /// Records the clip for the filter preview from power-on (the session must
    /// be freshly created and without sound).
    pub fn record_preview(&mut self) -> preview::Clip {
        let prog = &mut self.prog;
        preview::Clip::record(&mut self.sys, |s| prog.run_frame(s))
    }

    /// CPU speed: 1 = the arcade's (accurate), 2 = double (smooth, almost
    /// without slowdowns).
    pub fn set_cpu_speed(&mut self, n: u32) {
        self.prog.set_cpu_speed(n);
    }

    /// Whether vblank comes in on time, even halfway through a routine (the
    /// default), or as in old recordings ([`neogeo_hw::replay::Replay::live`]).
    /// Before the first frame.
    pub fn set_live(&mut self, on: bool) {
        self.prog.set_live(on);
    }

    /// Frames ejecutados.
    pub fn frame(&self) -> u32 {
        self.frame
    }

    /// Records the game in `path` ([`takes::next_file`]). Only before the first
    /// frame and with nothing saved (high scores, card): otherwise it would not
    /// repeat exactly.
    pub fn record(&mut self, path: PathBuf) {
        debug_assert_eq!(self.frame, 0);
        self.take = Some(takes::Take::new(path));
    }

    /// What is being recorded.
    pub fn recording(&self) -> Option<&Path> {
        self.take.as_ref().map(takes::Take::path)
    }

    /// Stops recording ([`takes::Take::finish`]); the game may go on.
    pub fn stop_recording(&mut self) -> Option<Result<(PathBuf, u32), String>> {
        self.take.take()?.finish()
    }

    /// Forces something in the game ([`mslug_bridge::force`]), noting it if
    /// recording.
    pub fn force(&mut self, f: mslug_bridge::force::Force) {
        mslug_bridge::force::request(f);
        if let Some(t) = &mut self.take {
            t.force(self.frame, &f.to_line());
        }
    }

    /// Data of the debug panel that come from the machine; the frontend adds
    /// the rest.
    pub fn stats(&self) -> debug::Stats<'_> {
        debug::Stats {
            frame: self.frame,
            fps: 0.0,
            speed: (1, 1),
            paused: false,
            emu_ms: 0.0,
            cpu_debt: self.prog.cpu_debt(),
            pc: self.sys.m68k.pc,
            native: self.prog.native,
            unported: self.prog.unported.hits(),
            halted: self.prog.halted_at,
            take: None,
            forced: None,
        }
    }

    /// Runs a frame with these inputs.
    pub fn step(&mut self, inputs: FrameInputs) {
        inputs.to_inputs(tweaks::get().swap_players).write(&mut self.sys);
        if let Some(t) = &mut self.take {
            t.frame(self.frame, &self.sys, &self.prog, self.region);
        }
        self.prog.run_frame(&mut self.sys);
        self.frame += 1;
    }

    /// Runs a frame with the input registers as they are (the tools that replay
    /// recordings write them themselves).
    pub fn step_raw(&mut self) {
        self.prog.run_frame(&mut self.sys);
        self.frame += 1;
    }

    /// Full picture (320×224, `0xRRGGBBAA`).
    pub fn frame_rgba(&self) -> Vec<u32> {
        self.sys.render_frame_pixels()
    }

    /// Visible picture (304×224) in `0xAARRGGBB` (the format of Android's
    /// `Bitmap.Config.ARGB_8888` / `int[]`), in `out`.
    pub fn frame_argb(&self, out: &mut [i32]) {
        let fr = self.sys.render_frame_pixels();
        let w = SCREEN_W - 2 * CROP_X;
        for y in 0..SCREEN_H {
            for x in 0..w {
                let px = fr[y * SCREEN_W + x + CROP_X];
                if let Some(o) = out.get_mut(y * w + x) {
                    *o = (px >> 8 | 0xFF00_0000) as i32;
                }
            }
        }
    }

    /// Takes out the generated sound (interleaved stereo).
    pub fn take_audio(&mut self, out: &mut Vec<i16>) {
        out.extend(self.sys.audio_buffer.drain(..));
    }

    /// Digest of the work RAM (64-bit FNV-1a): two machines with the same
    /// inputs give the same one; used to detect mismatches online.
    pub fn state_hash(&self) -> u64 {
        state_hash(&self.sys)
    }

    /// Digest of the loaded BIOS and game ([`rom_fingerprint`]).
    pub fn rom_fingerprint(&self) -> u64 {
        rom_fingerprint(&self.sys)
    }

    /// Prepares an online game: the room's settings (cheats and speed) and the
    /// machine just turned on (both start on frame 0).
    pub fn start_net(&mut self, rom: &Path, settings: &netplay::RoomSettings) -> Result<()> {
        tweaks::set(settings.tweaks);
        self.set_cpu_speed(settings.cpu_speed());
        self.set_live(true);
        self.region = settings.region;
        self.reset(rom)
    }

    /// Address where the port stopped (only if something serious fails).
    pub fn halted_at(&self) -> Option<u32> {
        self.prog.halted_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inputs_active_low() {
        let f = FrameInputs { pads: [Pad(Pad::UP | Pad::A | Pad::START), Pad(Pad::COIN | Pad::RIGHT)] };
        let i = f.to_inputs(false);
        assert_eq!(i.p1, 0xFF & !0x01 & !0x10);
        assert_eq!(i.p2, 0xFF & !0x08);
        assert_eq!(i.start_select, 0x0E);
        assert_eq!(i.coin, 0x06);
        let s = f.to_inputs(true);
        assert_eq!((s.p1, s.p2), (i.p2, i.p1));
        assert_eq!(s.start_select, 0x0E);
        assert_eq!(FrameInputs::default().to_inputs(false), Inputs { p1: 0xFF, p2: 0xFF, start_select: 0x0F, coin: 0x07 });
        // Round trip of player 1.
        let p = Pad(Pad::UP | Pad::A | Pad::START | Pad::COIN);
        assert_eq!(Pad::from_p1(FrameInputs { pads: [p, Pad(Pad::B)] }.to_inputs(false)), p);
    }

    /// Two sessions with the same inputs end in the same state (the basis of
    /// online multiplayer). Needs the ROM:
    /// `cargo test --release -p mslug-core -- --ignored`.
    #[test]
    #[ignore]
    fn deterministic() {
        let rom = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../internal/mslug.zip"));
        let script = |f: u64| {
            let mut p = Pad(0);
            if (600..620).contains(&f) || (650..670).contains(&f) { p.0 |= Pad::COIN; }
            if (700..710).contains(&f) { p.0 |= Pad::START; }
            if f > 1500 { p.0 |= Pad::RIGHT | if f % 8 < 4 { Pad::A } else { 0 }; }
            FrameInputs { pads: [p, Pad(0)] }
        };
        let run = || {
            let mut s = Session::new(rom, false).unwrap();
            for f in 0..2400 { s.step(script(f)); }
            s.state_hash()
        };
        assert_eq!(run(), run());
    }

    /// Real online game (TCP through this machine) with two sessions: both end
    /// the same. `cargo test --release -p mslug-core -- --ignored net_match`.
    #[test]
    #[ignore]
    fn net_match() {
        // The automatic start must end with both players in the mission in any
        // region and at both speeds.
        for region in netplay::REGIONS {
            for fluid in [false, true] {
                net_match_with(region, fluid, false);
            }
        }
        // Both with the same soldier (other palettes, noted in the recording).
        net_match_with(None, true, true);
    }

    /// Replays a recording as `mslug-sdl` does and checks how it ends.
    fn replay_ends_in(rom: &Path, path: &Path, hash: u64) {
        let mut r = neogeo_hw::replay::Replay::load(path).unwrap();
        let (boot, t) = takes::start_of(&r).unwrap();
        mslug_game::boot::set(boot);
        tweaks::set(t);
        let mut s = Session::new(rom, true).unwrap();
        s.set_cpu_speed(r.cpu);
        s.set_live(r.live);
        for f in 0..r.frames {
            assert!(r.apply(&mut s.sys, f));
            s.step_raw();
        }
        assert_eq!(s.state_hash(), hash, "the recording does not repeat the same");
    }

    fn net_match_with(region: Option<u8>, fluid: bool, same: bool) {
        use netplay::Transport;
        let rom = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../internal/mslug.zip"));
        let mut sa = Session::new(rom, false).unwrap();
        let mut sb = Session::new(rom, false).unwrap();
        let (fa, code) = (sa.rom_fingerprint(), code_fingerprint());
        let settings = netplay::RoomSettings { tweaks: Tweaks { lives: Some(5), ..Tweaks::default() }, fluid, delay: 3, same_chars: same, region };
        let mut host = lan::Host::open("test", settings, fa, code).unwrap();
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], lan::GAME_PORT));
        let mut j = Some(lan::Joining::start(addr, sb.rom_fingerprint(), code).unwrap());
        let (mut a, mut b) = (None, None);
        while a.is_none() || b.is_none() {
            if a.is_none() {
                a = host.poll();
            }
            if let Some(jj) = j.take() {
                match jj.poll() {
                    (n, lan::JoinState::Waiting) => j = n,
                    (_, lan::JoinState::Joined(x)) => b = Some(x),
                    _ => panic!("cannot join"),
                }
            }
        }
        let (mut a, mut b) = (a.unwrap(), b.unwrap());
        sa.start_net(rom, &a.settings).unwrap();
        sb.start_net(rom, &b.settings).unwrap();
        // Both record: the result must be the same and repeat exactly.
        let dir = std::env::temp_dir().join(format!("mslug-net-{}-{region:?}-{fluid}", std::process::id()));
        sa.record(takes::next_file(&dir, "red").unwrap());
        sb.record(takes::next_file(&dir, "red").unwrap());
        let script = |f: u32, who: u8| {
            let mut p = 0;
            if (600..620).contains(&f) { p |= Pad::COIN; }
            if (700..710).contains(&f) { p |= Pad::START; }
            if f > 1500 { p |= if who == 0 { Pad::RIGHT } else { Pad::LEFT } | if f % 8 < 4 { Pad::A } else { 0 }; }
            Pad(p)
        };
        if same {
            a.peer.choose(1);
            b.peer.choose(1);
        }
        a.peer.set_ready(true);
        b.peer.set_ready(true);
        while !(a.peer.started() && b.peer.started()) {
            assert!(!a.peer.tick_pick(Pad(0)) && !b.peer.tick_pick(Pad(0)));
        }
        assert!(a.peer.boot(|| true, |i| { sa.step(i); sa.state_hash() }));
        assert!(b.peer.boot(|| true, |i| { sb.step(i); sb.state_hash() }));
        while sa.frame() < 2400 || sb.frame() < 2400 {
            let (fa, fb) = (sa.frame(), sb.frame());
            if fa < 2400 {
                a.peer.tick(script(fa + 3, 0), |i| {
                    sa.step(i);
                    sa.state_hash()
                });
            }
            if fb < 2400 {
                b.peer.tick(script(fb + 3, 1), |i| {
                    sb.step(i);
                    sb.state_hash()
                });
            }
            assert!(!a.peer.net.closed());
        }
        assert_eq!(a.peer.lock.desync, None);
        assert_eq!(b.peer.lock.desync, None);
        assert_eq!(sa.frame(), sb.frame());
        assert_eq!(sa.state_hash(), sb.state_hash());
        let files = [&mut sa, &mut sb].map(|s| s.stop_recording().unwrap().unwrap());
        assert_eq!(files[0].1, sa.frame());
        assert_eq!(std::fs::read(&files[0].0).unwrap(), std::fs::read(&files[1].0).unwrap());
        replay_ends_in(rom, &files[0].0, sa.state_hash());
        std::fs::remove_dir_all(dir).unwrap();
        if let Some(r) = region {
            assert_eq!(sa.sys.bus.bios_region(), r);
        }
        let playing = [0xFDB6, 0xFDB7].map(|p| sa.sys.bus.work_ram[p]);
        if let Some(dir) = std::env::var_os("MSLUG_NET_SHOTS") {
            let (w, h) = (SCREEN_W - 2 * CROP_X, SCREEN_H);
            let mut px = vec![0; w * h];
            sa.frame_argb(&mut px);
            let mut out = format!("P6 {w} {h} 255\n").into_bytes();
            out.extend(px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            std::fs::write(Path::new(&dir).join(format!("red_{region:?}_{fluid}.ppm")), out).unwrap();
        }
        assert_eq!(playing, [1, 1], "region {region:?}: they are not both playing");
    }
}



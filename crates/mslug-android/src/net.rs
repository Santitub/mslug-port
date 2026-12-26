//! Online multiplayer (beta) for the app: rooms, search and game.
//!
//! Each object is an opaque pointer (`long`) that the app frees with its
//! `*Free`. A room's settings go as `int[]`:
//! `{lives, difficulty, flags, weapon, smooth, delay, region}` (the same codes
//! as `setTweaks`, plus bit 4 of `flags` = both may choose the same character;
//! `smooth` 0/1; `region` 0 = that of the BIOS, 1 Japan, 2 USA, 3 Europe).

use crate::{game, opt_string, set_error, tweaks_from};
use jni::objects::{JClass, JIntArray, JString};
use jni::sys::{jboolean, jint, jintArray, jlong, jstring};
use jni::JNIEnv;
use mslug_core::lan::{self, Browser, Host, JoinState, Joined, Joining};
use mslug_core::lang::tr;
use mslug_core::netplay::{Reject, RoomSettings, Transport, AUTO_END};
use mslug_core::{code_fingerprint, trf, Pad, Session};
use std::net::{SocketAddr, ToSocketAddrs};
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn obj<'a, T>(h: jlong) -> Option<&'a mut T> {
    // SAFETY: `h` comes from `Box::into_raw` of a `T` and the app does not
    // use it after freeing it.
    unsafe { (h as *mut T).as_mut() }
}

fn free<T>(h: jlong) {
    if h != 0 {
        // SAFETY: see `obj`.
        drop(unsafe { Box::from_raw(h as *mut T) });
    }
}

fn boxed<T>(v: T) -> jlong {
    Box::into_raw(Box::new(v)) as jlong
}

fn settings_from(v: &[i32]) -> RoomSettings {
    let g = |i: usize| v.get(i).copied().unwrap_or(0);
    let mut t = tweaks_from(g(0), g(1), g(2) & 0xF, g(3));
    t.swap_players = false;
    let delay = g(5).clamp(1, 30) as u8;
    let region = (1..=3).contains(&g(6)).then(|| g(6) as u8 - 1);
    RoomSettings { tweaks: t, fluid: g(4) != 0, delay, same_chars: g(2) & 1 << 4 != 0, region }
}

fn settings_to(s: &RoomSettings) -> [i32; 7] {
    let t = &s.tweaks;
    let flags = t.infinite_lives as i32
        | (t.infinite_bombs as i32) << 1
        | (t.infinite_ammo as i32) << 2
        | (t.invincible as i32) << 3
        | (s.same_chars as i32) << 4;
    [
        t.lives.map_or(0, i32::from),
        t.difficulty.map_or(0, |d| i32::from(d) + 1),
        flags,
        t.weapon.map_or(0, i32::from),
        s.fluid as i32,
        i32::from(s.delay),
        s.region.map_or(0, |r| i32::from(r) + 1),
    ]
}

fn int_array(env: &mut JNIEnv, v: &[i32]) -> jintArray {
    let Ok(arr) = env.new_int_array(v.len() as i32) else { return std::ptr::null_mut() };
    if env.set_int_array_region(&arr, 0, v).is_err() {
        return std::ptr::null_mut();
    }
    arr.into_raw()
}

fn string(env: &mut JNIEnv, s: &str) -> jstring {
    env.new_string(s).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

/// Digest of the BIOS and the ROM (what must match the other one); 0 if they
/// cannot be loaded. Slow: call from another thread.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_romFingerprint(mut env: JNIEnv, _: JClass, rom: JString, bios: JString) -> jlong {
    let Some(rom) = opt_string(&mut env, &rom) else { return 0 };
    let bios = opt_string(&mut env, &bios).map(PathBuf::from);
    match Session::with_bios(rom.as_ref(), bios.as_deref(), false) {
        Ok(s) => s.rom_fingerprint() as jlong,
        Err(e) => {
            set_error(e);
            0
        }
    }
}

/// Text of a rejection (code of `Reject`).
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_rejectText(mut env: JNIEnv, _: JClass, code: jint) -> jstring {
    let r = match code {
        1 => Reject::Protocol,
        2 => Reject::Rom,
        3 => Reject::Code,
        4 => Reject::Full,
        _ => Reject::Other,
    };
    string(&mut env, r.text())
}

/// Settings as "label\tvalue" text per line (to show them).
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_describeSettings(mut env: JNIEnv, _: JClass, s: JIntArray) -> jstring {
    let mut v = [0i32; 7];
    let _ = env.get_int_array_region(&s, 0, &mut v);
    let text: Vec<String> = settings_from(&v).describe().into_iter().map(|(k, v)| format!("{k}\t{v}")).collect();
    string(&mut env, &text.join("\n"))
}

/// Address of this device on the local network ("" if unknown).
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_localIp(mut env: JNIEnv, _: JClass) -> jstring {
    let ip = lan::local_ip().map(|i| i.to_string()).unwrap_or_default();
    string(&mut env, &ip)
}

// --- Search ---

#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_browseOpen(_: JNIEnv, _: JClass) -> jlong {
    match Browser::new() {
        Ok(b) => boxed(b),
        Err(e) => {
            set_error(e);
            0
        }
    }
}

/// Rooms found: one per line, fields separated by tabs:
/// `name, ip:port, problem (0 = none, otherwise a Reject code), lives, difficulty, flags, weapon, smooth, delay, region`.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_browsePoll(mut env: JNIEnv, _: JClass, h: jlong, rom: jlong) -> jstring {
    let Some(b) = obj::<Browser>(h) else { return std::ptr::null_mut() };
    b.poll();
    let code = code_fingerprint();
    let lines: Vec<String> = b
        .rooms()
        .iter()
        .map(|f| {
            let p = f.info.problem(rom as u64, code).map_or(0, |r| r as i32);
            let s = settings_to(&f.info.settings).map(|v| v.to_string()).join("\t");
            format!("{}\t{}\t{p}\t{s}", f.info.name.replace(['\t', '\n'], " "), f.addr)
        })
        .collect();
    string(&mut env, &lines.join("\n"))
}

#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_browseFree(_: JNIEnv, _: JClass, h: jlong) {
    free::<Browser>(h);
}

// --- Own room ---

/// Opens a room; 0 if it cannot (see `lastError`).
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_hostOpen(mut env: JNIEnv, _: JClass, name: JString, s: JIntArray, rom: jlong) -> jlong {
    let name = opt_string(&mut env, &name).unwrap_or_else(|| tr("Sala", "Room").into());
    let mut v = [0i32; 7];
    let _ = env.get_int_array_region(&s, 0, &mut v);
    match Host::open(&name, settings_from(&v), rom as u64, code_fingerprint()) {
        Ok(h) => boxed(h),
        Err(e) => {
            set_error(trf!("No se puede abrir la sala (puerto {}): {e}", "Cannot open the room (port {}): {e}", lan::GAME_PORT));
            0
        }
    }
}

/// Serves the room: the game (for `netStart`) when someone joins, or 0.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_hostPoll(_: JNIEnv, _: JClass, h: jlong) -> jlong {
    obj::<Host>(h).and_then(|h| h.poll()).map_or(0, |j| boxed(Match::new(j)))
}

/// Last rejection of the room (to report it), "" if none.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_hostLastReject(mut env: JNIEnv, _: JClass, h: jlong) -> jstring {
    let s = obj::<Host>(h).and_then(|h| h.last_reject).map_or(String::new(), |(r, a)| match a {
        Some(a) => trf!("{} intentó entrar: {}", "{} tried to join: {}", a.ip(), r.text()),
        None => r.text().to_string(),
    });
    string(&mut env, &s)
}

#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_hostFree(_: JNIEnv, _: JClass, h: jlong) {
    free::<Host>(h);
}

// --- Joining a room ---

/// Join in progress (or finished, with its result).
pub struct Join {
    joining: Option<Joining>,
    joined: Option<Joined>,
    error: Option<String>,
}

/// Starts joining `addr` ("ip" or "ip:port"). Connects (up to 3 s): call from
/// another thread. 0 on failure.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_joinStart(mut env: JNIEnv, _: JClass, addr: JString, rom: jlong) -> jlong {
    let Some(a) = opt_string(&mut env, &addr) else { return 0 };
    let a = if a.contains(':') { a } else { format!("{a}:{}", lan::GAME_PORT) };
    let Some(sa): Option<SocketAddr> = a.to_socket_addrs().ok().and_then(|mut i| i.next()) else {
        set_error(trf!("Dirección no válida: {a}", "Invalid address: {a}"));
        return 0;
    };
    match Joining::start(sa, rom as u64, code_fingerprint()) {
        Ok(j) => boxed(Join { joining: Some(j), joined: None, error: None }),
        Err(e) => {
            set_error(trf!("No se puede conectar con {sa}: {e}", "Cannot connect to {sa}: {e}"));
            0
        }
    }
}

/// 0 = waiting, 1 = in (`joinTake`), -1 = no (`joinError`).
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_joinPoll(_: JNIEnv, _: JClass, h: jlong) -> jint {
    let Some(j) = obj::<Join>(h) else { return -1 };
    if let Some(jj) = j.joining.take() {
        let (next, st) = jj.poll();
        j.joining = next;
        match st {
            JoinState::Waiting => {}
            JoinState::Joined(x) => j.joined = Some(x),
            JoinState::Rejected(r) => j.error = Some(r.text().to_string()),
            JoinState::Failed(e) => j.error = Some(e),
        }
    }
    if j.joined.is_some() {
        1
    } else if j.error.is_some() || j.joining.is_none() {
        -1
    } else {
        0
    }
}

/// The game of a successful join (for `netStart`), or 0.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_joinTake(_: JNIEnv, _: JClass, h: jlong) -> jlong {
    obj::<Join>(h).and_then(|j| j.joined.take()).map_or(0, |j| boxed(Match::new(j)))
}

#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_joinError(mut env: JNIEnv, _: JClass, h: jlong) -> jstring {
    let s = obj::<Join>(h).and_then(|j| j.error.clone()).unwrap_or_else(|| tr("No se ha podido entrar.", "Could not join.").into());
    string(&mut env, &s)
}

#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_joinFree(_: JNIEnv, _: JClass, h: jlong) {
    free::<Join>(h);
}

// --- Game ---

/// What point the game is at (the same ones as on PC).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Choosing a soldier, with the machine stopped.
    Pick = 0,
    /// The machine boots fast and without sound until the mission starts.
    Boot = 1,
    Play = 2,
}

/// Minimum duration of "MISSION START!", so that the assignment can be seen.
const MIN_BOOT: Duration = Duration::from_millis(1600);

/// Online game with its phase.
struct Match {
    j: Joined,
    phase: Phase,
    since: Instant,
}

impl Match {
    fn new(j: Joined) -> Match {
        Match { j, phase: Phase::Pick, since: Instant::now() }
    }

    fn set_phase(&mut self, p: Phase) {
        self.phase = p;
        self.since = Instant::now();
    }
}

/// Settings of the game and who this device is:
/// `{lives, difficulty, flags, weapon, smooth, delay, region, player (0/1)}`.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_netInfo(mut env: JNIEnv, _: JClass, net: jlong) -> jintArray {
    let Some(n) = obj::<Match>(net) else { return std::ptr::null_mut() };
    let n = &n.j;
    let mut v = settings_to(&n.settings).to_vec();
    v.push(i32::from(n.player));
    int_array(&mut env, &v)
}

/// Address of the other one ("" if unknown).
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_netOther(mut env: JNIEnv, _: JClass, net: jlong) -> jstring {
    let s = obj::<Match>(net).and_then(|n| n.j.other).map_or(String::new(), |a| a.ip().to_string());
    string(&mut env, &s)
}

/// Prepares the game of `game` to play online: the room's settings (cheats and
/// speed) and the machine just turned on, which does not move until both have
/// chosen a soldier.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_netStart(_: JNIEnv, _: JClass, h: jlong, net: jlong) -> jint {
    let (Some(g), Some(n)) = (game(h), obj::<Match>(net)) else { return 0 };
    g.audio.clear();
    // The scores of online games are not saved.
    g.scores = None;
    match g.session.start_net(&g.rom.clone(), &n.j.settings) {
        Ok(()) => 1,
        Err(e) => {
            set_error(e);
            0
        }
    }
}

/// An online refresh, by phase: the soldier selection, the automatic start (as
/// many frames as fit) or the game (sends the local pad and runs the frames
/// that already have both inputs). Returns the frames run in the game (bits
/// 0-7), bit 8 = over (the other one left or the connection dropped), bit 9 =
/// desynchronised, bit 10 = the other one left on purpose, and the phase in
/// bits 12-13.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_netStep(_: JNIEnv, _: JClass, h: jlong, net: jlong, pad: jint) -> jint {
    let (Some(g), Some(n)) = (game(h), obj::<Match>(net)) else { return 1 << 8 };
    let pad = Pad(pad as u16 & Pad::ALL);
    let s = &mut g.session;
    let peer = &mut n.j.peer;
    let mut stepped = 0;
    let ended;
    match n.phase {
        Phase::Pick => {
            ended = peer.tick_pick(pad);
            if peer.started() {
                n.set_phase(Phase::Boot);
            }
        }
        Phase::Boot => {
            let until = Instant::now() + Duration::from_millis(12);
            let done = peer.boot(
                || Instant::now() < until,
                |i| {
                    s.step(i);
                    s.state_hash()
                },
            );
            // The start is silent.
            s.take_audio(&mut g.audio);
            g.audio.clear();
            ended = peer.left || peer.net.closed();
            if done && n.since.elapsed() >= MIN_BOOT {
                n.set_phase(Phase::Play);
            }
        }
        Phase::Play => {
            let t = peer.tick(pad, |i| {
                s.step(i);
                s.state_hash()
            });
            stepped = t.stepped as jint;
            ended = t.ended;
        }
    }
    let peer = &n.j.peer;
    stepped | (ended as jint) << 8 | (peer.lock.desync.is_some() as jint) << 9 | (peer.left as jint) << 10 | (n.phase as jint) << 12
}

/// Soldier selection:
/// `{phase, player of this device (0/1), chosen by P1, by P2, P1 ready, P2 ready, who P1 plays as, P2, start (0 to 100)}`
/// (soldiers: 0 Marco, 1 Tarma).
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_netPick(mut env: JNIEnv, _: JClass, net: jlong) -> jintArray {
    let Some(n) = obj::<Match>(net) else { return std::ptr::null_mut() };
    let (s, lock) = (n.j.peer.selection(), &n.j.peer.lock);
    let cast = s.cast_now();
    let boot = 100 - lock.boot_left() * 100 / AUTO_END;
    let v = [
        n.phase as i32,
        i32::from(lock.player),
        i32::from(s.choice[0]),
        i32::from(s.choice[1]),
        s.ready[0] as i32,
        s.ready[1] as i32,
        i32::from(cast[0]),
        i32::from(cast[1]),
        boot as i32,
    ];
    int_array(&mut env, &v)
}

/// Picks a soldier (0 Marco, 1 Tarma; -1 = the current one) and confirms
/// (`ready`) or goes back to choosing.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_netChoose(_: JNIEnv, _: JClass, net: jlong, c: jint, ready: jboolean) {
    if let Some(n) = obj::<Match>(net) {
        let p = &mut n.j.peer;
        if ready == 0 {
            p.set_ready(false);
        }
        if c >= 0 {
            p.choose(c.min(1) as u8);
        }
        if ready != 0 {
            p.set_ready(true);
        }
    }
}

/// Leaves the game (tells the other one) and frees it.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_netLeave(_: JNIEnv, _: JClass, net: jlong) {
    if let Some(n) = obj::<Match>(net) {
        n.j.peer.leave();
    }
    free::<Match>(net);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_codes_round_trip() {
        let v = [5, 8, 0b11011, 3, 1, 4, 3];
        assert_eq!(settings_to(&settings_from(&v)), v);
        assert_eq!(settings_to(&settings_from(&[0, 0, 0, 0, 0, 2, 0])), [0, 0, 0, 0, 0, 2, 0]);
    }
}

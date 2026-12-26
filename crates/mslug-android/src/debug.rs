//! Recording games and, in the debug app, choosing the boot mode, forcing
//! things and the data panel (the same as the `DEBUG` tab on PC).

use crate::{game, opt_string, set_error};
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jdouble, jint, jlong, jstring};
use jni::JNIEnv;
use mslug_bridge::force::{self, list};
use mslug_core::lang::tr;
use mslug_core::{debug, takes};
use mslug_game::boot::{self, Boot};
use std::path::Path;

fn boot_at(i: jint) -> Boot {
    Boot::ALL.get(i.max(0) as usize).copied().unwrap_or_default()
}

fn string(env: &JNIEnv, s: &str) -> jstring {
    env.new_string(s).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

/// Chooses the mode in which the next machine boots (index of `Boot::ALL`) and
/// forgets whatever was left to force. Call before each power-on.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_setBoot(_: JNIEnv, _: JClass, i: jint) {
    boot::set(boot_at(i));
    force::clear();
}

/// Are high scores, settings and card saved with that boot mode?
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_bootKeeps(_: JNIEnv, _: JClass, i: jint) -> jboolean {
    u8::from(debug::keeps(boot_at(i)))
}

/// Names for the menus, one per line: 0 boot modes, 1 things to force, 2 places
/// where they appear, 3 speeds (`frames refreshes name`).
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_debugNames(env: JNIEnv, _: JClass, kind: jint) -> jstring {
    let v: Vec<String> = match kind {
        0 => Boot::ALL.into_iter().map(|b| debug::boot_label(b).to_string()).collect(),
        1 => list::FORCED.iter().map(|&(es, en, _)| tr(es, en).to_string()).collect(),
        2 => list::PLACES.iter().map(|&(es, en, ..)| tr(es, en).to_string()).collect(),
        _ => debug::SPEEDS.into_iter().map(|(n, d)| format!("{n} {d} {}", debug::speed_label((n, d)))).collect(),
    };
    string(&env, &v.join("\n"))
}

/// Does the forced thing appear somewhere (so that a place must be chosen)?
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_forcePlaced(_: JNIEnv, _: JClass, what: jint) -> jboolean {
    u8::from(list::placed((what.max(0) as usize).min(list::FORCED_LEN - 1)))
}

/// Forces something in the game before the next frame.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_force(_: JNIEnv, _: JClass, h: jlong, what: jint, place: jint) {
    if let Some(g) = game(h) {
        let (w, p) = (what.max(0) as usize, place.max(0) as usize);
        g.session.force(list::pick(w.min(list::FORCED_LEN - 1), p.min(list::PLACES_LEN - 1)));
    }
}

/// Has something forced been discarded because there was no game?
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_forceRefused(_: JNIEnv, _: JClass) -> jboolean {
    u8::from(force::refused())
}

/// Data panel: one line per row, `tone\ttext` (tone 0 normal, 1 title, 2 good,
/// 3 dim).
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_debugPanel(mut env: JNIEnv, _: JClass, h: jlong, fps: jdouble, emu_ms: jdouble, speed: jint, paused: jboolean, forced: JString) -> jstring {
    let Some(g) = game(h) else { return std::ptr::null_mut() };
    let forced = opt_string(&mut env, &forced);
    let speed = debug::SPEEDS.get(speed.max(0) as usize).copied().unwrap_or((1, 1));
    let take = g.session.recording().map(|p| mslug_core::trf!("GRABANDO {}   {}", "RECORDING {}   {}", takes::name(p), takes::clock(g.session.frame())));
    let lines = debug::panel(&debug::Stats { fps, emu_ms, speed, paused: paused != 0, take, forced, ..g.session.stats() });
    let text: Vec<String> = lines.into_iter().map(|(l, t)| format!("{}\t{l}", t as u8)).collect();
    string(&env, &text.join("\n"))
}

/// Records the game (just turned on) in a new file of `dir`, which starts with
/// `base`.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_recordStart(mut env: JNIEnv, _: JClass, h: jlong, dir: JString, base: JString) -> jboolean {
    let (Some(g), Some(dir), Some(base)) = (game(h), opt_string(&mut env, &dir), opt_string(&mut env, &base)) else { return 0 };
    match takes::next_file(Path::new(&dir), &base) {
        Ok(p) => {
            g.session.record(p);
            1
        }
        Err(e) => {
            set_error(format!("{e:#}"));
            0
        }
    }
}

/// Ends the recording: 1 = saved, 0 = there was none, -1 = failed
/// (`lastError`).
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_recordStop(_: JNIEnv, _: JClass, h: jlong) -> jint {
    match game(h).and_then(|g| g.session.stop_recording()) {
        Some(Ok(_)) => 1,
        Some(Err(e)) => {
            set_error(e);
            -1
        }
        None => 0,
    }
}

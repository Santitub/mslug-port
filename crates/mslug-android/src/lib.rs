//! Native library of the Android app (`android/`): the Java class
//! `es.mslug.port.Native` calls these JNI functions. Each game is an opaque
//! pointer (`long`) to a [`Game`]; all the calls of a game are made from the
//! same thread (the game's).

use jni::objects::{JClass, JIntArray, JShortArray, JString};
use jni::sys::{jboolean, jfloatArray, jint, jintArray, jlong, jstring, JNI_TRUE};
use jni::JNIEnv;
use mslug_core::post::{Post, Preset, Quality};
use mslug_core::bezel::{self, Area, Bezel};
use mslug_core::scores::{self, Keeper, Score};
use mslug_core::{lang, preview, skins};
use mslug_core::{FrameInputs, Pad, Session, Tweaks, SCREEN_H, SCREEN_W, CROP_X};
use std::path::PathBuf;
use std::sync::Mutex;

mod debug;
mod net;

/// Game and transfer buffers.
pub struct Game {
    session: Session,
    rom: PathBuf,
    pixels: Vec<i32>,
    audio: Vec<i16>,
    /// Post-processing filter (`None` = picture as is, 304×224).
    post: Option<Post>,
    filtered: Vec<u32>,
    /// File of the scores (not online).
    scores: Option<Keeper>,
}

static LAST_ERROR: Mutex<String> = Mutex::new(String::new());

pub(crate) fn set_error(e: impl std::fmt::Display) {
    if let Ok(mut s) = LAST_ERROR.lock() {
        *s = format!("{e:#}");
    }
}

/// Visible width (without the 8 columns on each side).
pub const WIDTH: usize = SCREEN_W - 2 * CROP_X;
pub const HEIGHT: usize = SCREEN_H;

pub(crate) fn game<'a>(h: jlong) -> Option<&'a mut Game> {
    // SAFETY: `h` comes from `Box::into_raw` in `create` and the app does not use it
    // after `destroy`; all calls come from the same thread.
    unsafe { (h as *mut Game).as_mut() }
}

/// Cheats from the app: `lives` 0 = the BIOS ones; `difficulty` 0 = the BIOS
/// one (otherwise 1..8); `flags`: bit 0 infinite lives, 1 infinite bombs, 2
/// infinite ammo, 3 invincible, 4 play as player 2; `weapon` 0 = pistol (1 S, 2
/// F, 3 R, 4 H).
pub fn tweaks_from(lives: i32, difficulty: i32, flags: i32, weapon: i32) -> Tweaks {
    let f = |b: i32| flags & (1 << b) != 0;
    Tweaks {
        lives: (1..=99).contains(&lives).then_some(lives as u8),
        difficulty: (1..=8).contains(&difficulty).then(|| difficulty as u8 - 1),
        infinite_lives: f(0),
        infinite_bombs: f(1),
        infinite_ammo: f(2),
        invincible: f(3),
        swap_players: f(4),
        weapon: (1..=4).contains(&weapon).then_some(weapon as u8),
        look: None,
    }
}

#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_create(mut env: JNIEnv, _: JClass, rom: JString, bios: JString, audio: jboolean) -> jlong {
    let rom: String = match env.get_string(&rom) {
        Ok(s) => s.into(),
        Err(e) => {
            set_error(e);
            return 0;
        }
    };
    let rom = PathBuf::from(rom);
    // `bios` null or empty = the BIOSes are inside the ROM.
    let bios: Option<PathBuf> = if bios.is_null() {
        None
    } else {
        env.get_string(&bios).ok().map(String::from).filter(|s| !s.is_empty()).map(PathBuf::from)
    };
    match Session::with_bios(&rom, bios.as_deref(), audio == JNI_TRUE) {
        Ok(session) => {
            let g = Game { session, rom, pixels: vec![0; WIDTH * HEIGHT], audio: Vec::with_capacity(8192), post: None, filtered: Vec::new(), scores: None };
            Box::into_raw(Box::new(g)) as jlong
        }
        Err(e) => {
            set_error(e);
            0
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_lastError(env: JNIEnv, _: JClass) -> jstring {
    let s = LAST_ERROR.lock().map(|s| s.clone()).unwrap_or_default();
    env.new_string(s).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_destroy(_: JNIEnv, _: JClass, h: jlong) {
    if h != 0 {
        // SAFETY: see `game`.
        drop(unsafe { Box::from_raw(h as *mut Game) });
    }
}

#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_width(_: JNIEnv, _: JClass) -> jint {
    WIDTH as jint
}

#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_height(_: JNIEnv, _: JClass) -> jint {
    HEIGHT as jint
}

#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_sampleRate(_: JNIEnv, _: JClass) -> jint {
    mslug_core::SAMPLE_RATE as jint
}

#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_setTweaks(_: JNIEnv, _: JClass, lives: jint, difficulty: jint, flags: jint, weapon: jint) {
    mslug_core::tweaks::set(tweaks_from(lives, difficulty, flags, weapon));
}

/// Runs a frame with both players' pads (bits of [`Pad`]). Returns the address
/// where the port stopped, or -1.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_step(_: JNIEnv, _: JClass, h: jlong, pad1: jint, pad2: jint) -> jint {
    let Some(g) = game(h) else { return -1 };
    let m = |p: jint| Pad(p as u16 & Pad::ALL);
    g.session.step(FrameInputs { pads: [m(pad1), m(pad2)] });
    g.session.halted_at().map_or(-1, |a| a as jint)
}

/// Chooses the filter (`preset`: index of `mslug_core::post::Preset::ALL`;
/// `quality`: of `Quality::ALL`, only for the tube with a frame) and the size
/// of its output. Returns whether it filters: then `frame` gives `w`×`h`
/// pixels; otherwise, `width()`×`height()`.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_setPost(_: JNIEnv, _: JClass, h: jlong, preset: jint, quality: jint, w: jint, ht: jint) -> jboolean {
    let Some(g) = game(h) else { return 0 };
    g.post = Post::with_quality(Preset::from_index(preset), Quality::from_index(quality), WIDTH, HEIGHT, w.max(0) as usize, ht.max(0) as usize);
    u8::from(g.post.is_some())
}

/// Preset parameters for the GPU shader (`null` if it does not filter); see
/// `Preset::gpu_params`.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_postParams(env: JNIEnv, _: JClass, preset: jint) -> jfloatArray {
    let Some(p) = Preset::from_index(preset).gpu_params() else { return std::ptr::null_mut() };
    let Ok(arr) = env.new_float_array(p.len() as i32) else { return std::ptr::null_mut() };
    if env.set_float_array_region(&arr, 0, &p).is_err() {
        return std::ptr::null_mut();
    }
    arr.into_raw()
}

/// Frame parameters for the GPU shader; see `Preset::gpu_cabinet`.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_postCabinet(env: JNIEnv, _: JClass, preset: jint, quality: jint) -> jfloatArray {
    let p = Preset::from_index(preset).gpu_cabinet(Quality::from_index(quality));
    let Ok(arr) = env.new_float_array(p.len() as i32) else { return std::ptr::null_mut() };
    if env.set_float_array_region(&arr, 0, &p).is_err() {
        return std::ptr::null_mut();
    }
    arr.into_raw()
}

/// Brightness map of the tube with a frame (see `post::glow_argb`) of picture
/// `src` (ARGB, `w`×`ht`) in `out`. Returns `width << 16 | height`, or 0 if it
/// fails or `out` has no room.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_glowMap(env: JNIEnv, _: JClass, src: JIntArray, w: jint, ht: jint, out: JIntArray) -> jint {
    thread_local! {
        static BUF: std::cell::RefCell<(Vec<i32>, Vec<u32>)> = const { std::cell::RefCell::new((Vec::new(), Vec::new())) };
    }
    let (w, ht) = (w.max(0) as usize, ht.max(0) as usize);
    BUF.with_borrow_mut(|(input, map)| {
        input.resize(w * ht, 0);
        if w == 0 || ht == 0 || env.get_int_array_region(&src, 0, input).is_err() {
            return 0;
        }
        // SAFETY: u32 and i32 have the same size and alignment.
        let argb = unsafe { std::slice::from_raw_parts(input.as_ptr().cast::<u32>(), input.len()) };
        let (gw, gh) = mslug_core::post::glow_argb(argb, w, ht, map);
        if env.get_array_length(&out).map_or(true, |n| (n as usize) < map.len()) {
            return 0;
        }
        // SAFETY: as above.
        let as_i32 = unsafe { std::slice::from_raw_parts(map.as_ptr().cast::<i32>(), map.len()) };
        if env.set_int_array_region(&out, 0, as_i32).is_err() {
            return 0;
        }
        (gw << 16 | gh) as jint
    })
}

/// Copies the picture (ARGB) to `out`: the visible one (`width()`×`height()`)
/// or the filtered one (see `setPost`).
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_frame(env: JNIEnv, _: JClass, h: jlong, out: JIntArray) {
    let Some(g) = game(h) else { return };
    let r = if let Some(post) = g.post.as_mut() {
        let (w, ht) = post.out_size();
        g.filtered.resize(w * ht, 0);
        post.apply(&g.session.frame_rgba(), SCREEN_W, CROP_X, &mut g.filtered);
        // SAFETY: u32 and i32 have the same size and alignment.
        let as_i32 = unsafe { std::slice::from_raw_parts(g.filtered.as_ptr().cast::<i32>(), g.filtered.len()) };
        env.set_int_array_region(&out, 0, as_i32)
    } else {
        g.session.frame_argb(&mut g.pixels);
        env.set_int_array_region(&out, 0, &g.pixels)
    };
    if let Err(e) = r {
        set_error(e);
    }
}

/// Copies up to `out.length` sound samples (interleaved stereo) and returns how
/// many; what does not fit is left for the next call.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_audio(env: JNIEnv, _: JClass, h: jlong, out: JShortArray) -> jint {
    let Some(g) = game(h) else { return 0 };
    g.session.take_audio(&mut g.audio);
    let cap = env.get_array_length(&out).unwrap_or(0).max(0) as usize;
    let n = g.audio.len().min(cap) & !1;
    if n > 0 && env.set_short_array_region(&out, 0, &g.audio[..n]).is_err() {
        return 0;
    }
    g.audio.drain(..n);
    // If too much accumulates (app in the background), the old part is
    // discarded.
    if g.audio.len() > 1 << 15 {
        g.audio.clear();
    }
    n as jint
}

#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_reset(_: JNIEnv, _: JClass, h: jlong) -> jboolean {
    let Some(g) = game(h) else { return 0 };
    g.audio.clear();
    if let Some(k) = g.scores.as_mut() {
        k.save(&g.session.sys);
    }
    match g.session.reset(&g.rom.clone()) {
        Ok(()) => {
            if let Some(k) = g.scores.as_mut() {
                k.restore(&mut g.session.sys);
            }
            1
        }
        Err(e) => {
            set_error(e);
            0
        }
    }
}

/// BIOS country: 0 Japan, 1 USA, 2 Europe (before the first frame).
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_setRegion(_: JNIEnv, _: JClass, h: jlong, region: jint) {
    if let Some(g) = game(h) {
        g.session.set_region(region.clamp(0, 2) as u8);
    }
}

/// CPU speed: 1 = accurate (the arcade's), 2 = smooth.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_setCpuSpeed(_: JNIEnv, _: JClass, h: jlong, n: jint) {
    if let Some(g) = game(h) {
        g.session.set_cpu_speed(n.max(1) as u32);
    }
}

#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_frameCount(_: JNIEnv, _: JClass, h: jlong) -> jint {
    game(h).map_or(0, |g| g.session.frame() as jint)
}

/// Digest of the state (to compare online).
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_stateHash(_: JNIEnv, _: JClass, h: jlong) -> jlong {
    game(h).map_or(0, |g| g.session.state_hash() as jlong)
}

/// Java text (`None` if null, empty or unreadable).
pub(crate) fn opt_string(env: &mut JNIEnv, s: &JString) -> Option<String> {
    if s.is_null() {
        return None;
    }
    env.get_string(s).ok().map(String::from).filter(|s| !s.is_empty())
}

// --- Preview of the filters (menu) ---

/// Records the clip for the filter preview (the demo's tutorial) in `out` with
/// fingerprint `key`. Slow: called from another thread.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_previewRecord(mut env: JNIEnv, _: JClass, rom: JString, bios: JString, out: JString, key: JString) -> jboolean {
    let (Some(rom), Some(out), Some(key)) = (opt_string(&mut env, &rom), opt_string(&mut env, &out), opt_string(&mut env, &key)) else {
        return 0;
    };
    let bios = opt_string(&mut env, &bios).map(PathBuf::from);
    let r = Session::with_bios(rom.as_ref(), bios.as_deref(), false).and_then(|mut s| s.record_preview().save(out.as_ref(), &key));
    match r {
        Ok(()) => 1,
        Err(e) => {
            set_error(e);
            0
        }
    }
}

/// Clip player and its filter.
pub struct PreviewPlayer {
    player: preview::Player,
    post: Option<Post>,
    out: Vec<u32>,
}

/// Opens the clip at `path` if it is that of the files with fingerprint `key`;
/// 0 otherwise.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_previewOpen(mut env: JNIEnv, _: JClass, path: JString, key: JString) -> jlong {
    let (Some(path), Some(key)) = (opt_string(&mut env, &path), opt_string(&mut env, &key)) else { return 0 };
    match preview::Clip::load(path.as_ref(), &key) {
        Ok(c) => Box::into_raw(Box::new(PreviewPlayer { player: preview::Player::new(c), post: None, out: Vec::new() })) as jlong,
        Err(e) => {
            set_error(e);
            0
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_previewFree(_: JNIEnv, _: JClass, h: jlong) {
    if h != 0 {
        // SAFETY: `h` comes from `previewOpen` and is not used again.
        drop(unsafe { Box::from_raw(h as *mut PreviewPlayer) });
    }
}

#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_previewWidth(_: JNIEnv, _: JClass) -> jint {
    preview::W as jint
}

#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_previewHeight(_: JNIEnv, _: JClass) -> jint {
    preview::H as jint
}

/// Current picture of the clip (ARGB) with filter `preset`: if it filters,
/// `w`×`ht` pixels and returns 1; otherwise, `previewWidth()`×`previewHeight()`
/// and returns 0. -1 on failure.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_previewFrame(env: JNIEnv, _: JClass, h: jlong, preset: jint, quality: jint, w: jint, ht: jint, out: JIntArray) -> jint {
    // SAFETY: `h` comes from `previewOpen`; only the interface thread uses it.
    let Some(p) = (unsafe { (h as *mut PreviewPlayer).as_mut() }) else { return -1 };
    let (preset, quality) = (Preset::from_index(preset), Quality::from_index(quality));
    let (ow, oh) = (w.max(0) as usize, ht.max(0) as usize);
    let fits = p.post.as_ref().is_some_and(|q| q.preset() == preset && q.quality() == quality && q.out_size() == (ow, oh));
    if !fits {
        p.post = Post::with_quality(preset, quality, preview::W, preview::H, ow, oh);
    }
    let frame = p.player.frame();
    let filtered = match &mut p.post {
        Some(q) => {
            p.out.resize(ow * oh, 0);
            q.apply(frame, preview::W, 0, &mut p.out);
            1
        }
        None => {
            p.out.clear();
            p.out.extend(frame.iter().map(|&px| px >> 8 | 0xFF00_0000));
            0
        }
    };
    // SAFETY: u32 and i32 have the same size and alignment.
    let as_i32 = unsafe { std::slice::from_raw_parts(p.out.as_ptr().cast::<i32>(), p.out.len()) };
    if env.set_int_array_region(&out, 0, as_i32).is_err() {
        return -1;
    }
    filtered
}

/// Language of the library's texts.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_setLang(_: JNIEnv, _: JClass, english: jboolean) {
    lang::set(if english == JNI_TRUE { lang::Lang::En } else { lang::Lang::Es });
}

// --- Puntuaciones ---

/// The game's scores are saved in `path`: loads those in it (call before the
/// first frame).
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_scoresOpen(mut env: JNIEnv, _: JClass, h: jlong, path: JString) {
    let (Some(g), Some(path)) = (game(h), opt_string(&mut env, &path)) else { return };
    let mut k = Keeper::new(PathBuf::from(path));
    k.restore(&mut g.session.sys);
    g.scores = Some(k);
}

/// Stops saving the game's scores (saves the current ones first).
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_scoresClose(_: JNIEnv, _: JClass, h: jlong) {
    if let Some(g) = game(h) {
        if let Some(mut k) = g.scores.take() {
            k.save(&g.session.sys);
        }
    }
}

/// Saves the scores if they have changed.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_scoresSave(_: JNIEnv, _: JClass, h: jlong) {
    if let Some(g) = game(h) {
        if let Some(k) = g.scores.as_mut() {
            k.save(&g.session.sys);
        }
    }
}

/// One line per rank: `rank\tpoints\tname`.
fn score_lines(t: &[Score]) -> String {
    t.iter().map(|s| format!("{}\t{}\t{}", s.rank, s.points, s.name)).collect::<Vec<_>>().join("\n")
}

/// High score table: the one saved in `path` or, if there is none, the default
/// one (read from the ROM: slow, call from another thread).
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_scoresTable(mut env: JNIEnv, _: JClass, path: JString, rom: JString, bios: JString) -> jstring {
    let path = opt_string(&mut env, &path).unwrap_or_default();
    let table = std::fs::read(path).ok().and_then(|b| scores::saved(&b)).or_else(|| {
        let rom = opt_string(&mut env, &rom)?;
        let bios = opt_string(&mut env, &bios).map(PathBuf::from);
        let s = Session::with_bios(rom.as_ref(), bios.as_deref(), false).map_err(set_error).ok()?;
        scores::factory(&s.sys)
    });
    let text = score_lines(&table.unwrap_or_default());
    env.new_string(text).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

// --- Graphics of the ROM for the interface ---

/// RGBA pixels as an ARGB `int[]` (`null` on failure).
fn argb_array(env: &mut JNIEnv, rgba: &[u8]) -> jintArray {
    let px: Vec<i32> = rgba.chunks_exact(4).map(|c| i32::from_be_bytes([c[3], c[0], c[1], c[2]])).collect();
    let Ok(arr) = env.new_int_array(px.len() as i32) else { return std::ptr::null_mut() };
    if env.set_int_array_region(&arr, 0, &px).is_err() {
        return std::ptr::null_mut();
    }
    arr.into_raw()
}

/// Soldier `who` (0 Marco, 1 Tarma) in pose `pose` (0-3), `skinWidth()` pixels
/// wide, with look `style` (index of `skins::Style::ALL`); null if the ROM does
/// not have those graphics.
#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_skin(mut env: JNIEnv, _: JClass, h: jlong, who: jint, pose: jint, style: jint) -> jintArray {
    let img = game(h).and_then(|g| skins::render_style(&g.session.sys, who.clamp(0, 1) as u8, pose.max(0) as usize, skins::Style::from_index(style)));
    img.map_or(std::ptr::null_mut(), |i| argb_array(&mut env, &i))
}

#[no_mangle]
pub extern "system" fn Java_es_mslug_port_Native_skinWidth(_: JNIEnv, _: JClass) -> jint {
    skins::W as jint
}

/// Frame `style` (index of `Bezel::ALL`) for a `w`×`ht` screen with the game at
/// (`x`, `y`, `gw`, `gh`); null if there are no bars or it is not due.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_es_mslug_port_Native_bezel(mut env: JNIEnv, _: JClass, h: jlong, style: jint, skin: jint, w: jint, ht: jint, x: jint, y: jint, gw: jint, gh: jint) -> jintArray {
    let Some(g) = game(h) else { return std::ptr::null_mut() };
    let u = |v: jint| v.max(0) as usize;
    let area = Area { x: u(x), y: u(y), w: u(gw), h: u(gh) };
    let img = bezel::render(Bezel::from_index(style), skins::Style::from_index(skin), Some(&g.session.sys), u(w), u(ht), area);
    img.map_or(std::ptr::null_mut(), |i| argb_array(&mut env, &i))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tweaks_flags() {
        let t = tweaks_from(0, 0, 0b10101, 4);
        assert_eq!(t.lives, None);
        assert_eq!(t.difficulty, None);
        assert!(t.infinite_lives && !t.infinite_bombs && t.infinite_ammo && !t.invincible && t.swap_players);
        assert_eq!(t.weapon, Some(4));
        assert_eq!(tweaks_from(5, 8, 0, 0).difficulty, Some(7));
    }

    #[test]
    fn score_text() {
        let t = [Score { rank: 1, points: 107_400, name: "APE".into() }, Score { rank: 2, points: 900, name: String::new() }];
        assert_eq!(score_lines(&t), "1\t107400\tAPE\n2\t900\t");
    }
}

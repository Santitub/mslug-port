//! Boot script: the task that goes from scene to scene (logo, demo, title,
//! game).
//!
//! A list of ROM routines (`layout::script`) is picked by what the BIOS asks
//! for. The script task calls the routine of the current entry every frame;
//! when the scene ends, the routine jumps to [`next`], which advances to the
//! next entry and starts it on the same frame.
//! Original: `SchedulerBootstrap_Boot_000E8E`,
//! `SchedulerDispatch_LoopB_000FE0`, `SchedTail_JsrCD4_001020`,
//! `SchedTail_JsrD3C_001026`, `TaskList_ChangeAndRunEight_001CD4`,
//! `Task_ResetAllSlots_001d3c`.

use super::{hud, inc_u16, palette, pads, rng, scroll, sound, tasks, video};
use crate::cycles::{branch, taken, BRA, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BSR, JMP_ABS, JSR, RTS};
use crate::layout::{bios, bios_ram, camera, pads as P, routine, script as S, task as T};
use crate::mem::{Flow, Machine, Memory};

/// Default camera limits. Original: `Camera_ResetCenter_05CACE`.
pub fn reset_camera(m: &mut impl Memory) {
    m.spend(48);
    m.write_u16(camera::LIMIT_X, camera::DEFAULT_LIMITS.0);
    m.write_u16(camera::LIMIT_Y, camera::DEFAULT_LIMITS.1);
}

/// Initial routine of the script task: picks the list by the BIOS mode and
/// starts. Original: `SchedulerBootstrap_Boot_000E8E`.
pub fn boot(m: &mut impl Machine) -> Flow {
    m.spend(140);
    reset_camera(m);
    m.write_u16(camera::LIMIT_X, camera::BOOT_LIMITS.0);
    m.write_u16(camera::LIMIT_Y, camera::BOOT_LIMITS.1);
    rng::seed(m, 0);
    let t = m.task_register();
    for off in S::TASK_CLEAR {
        m.write_u8(t + off, 0);
    }
    let game = m.read_u8(bios_ram::USER_MODE) == bios_ram::USER_MODE_GAME;
    if branch(m, game) {
        return start_game(m);
    }
    for p in crate::layout::pads::BIOS_PLAYER_STATE_ALL {
        m.write_u8(p, 0);
    }
    for a in S::KEY_RESET {
        m.write_u8(a, 0);
    }
    m.spend(76);
    let title = m.read_u8(bios_ram::USER_REQUEST) == bios_ram::USER_REQUEST_TITLE;
    if branch(m, title) {
        m.spend(90);
        m.write_u8(bios_ram::HARD_START, 1);
        start_list(m, S::HARD_START)
    } else {
        m.spend(10 + 74);
        start_list(m, S::DEMO)
    }
}

/// The BIOS already has a game: no demo, and the console or arcade list.
/// Original: `TaskHandler_000ef0`.
pub fn start_game(m: &mut impl Machine) -> Flow {
    m.spend(78);
    pads::start_demo(m, crate::layout::pads::NO_DEMO);
    let home = m.read_u8(bios_ram::MVS_FLAG) == 0;
    let list = if branch(m, home) { S::GAME_AES } else { S::GAME_MVS };
    begin(m, list)
}

/// Back to the title. Original: `TaskHandler_000f1a`.
pub fn start_title(m: &mut impl Machine) -> Flow {
    m.spend(74);
    start_list(m, S::TITLE)
}

/// Start was pressed during the demo: stops the scenes and goes to the game
/// list. Original: `PcThunkTarget_000F76`.
pub fn start_pressed(m: &mut impl Machine) -> Flow {
    m.spend(90);
    latch_keys(m);
    let t = m.task_register();
    m.write_u32(t + T::SCRIPT_CURSOR, S::START_PRESSED);
    stop_scene(m);
    enter(m)
}

fn latch_keys(m: &mut impl Memory) {
    for a in S::KEY_LATCH {
        m.write_u8(a, 0xFF);
    }
}

fn start_list(m: &mut impl Machine, list: u32) -> Flow {
    latch_keys(m);
    // Start in the sound test or the scene selector (not in the original; see
    // [`crate::boot`]). With `MSLUG_BOOT` it serves to replay the selector's
    // recordings in `mslug` (and in the battery).
    let list = if crate::boot::to_sound_test() { S::START_PRESSED } else { list };
    begin(m, list)
}

fn begin(m: &mut impl Machine, list: u32) -> Flow {
    let t = m.task_register();
    m.write_u32(t + T::SCRIPT_CURSOR, list);
    enter(m)
}

/// Prepares a new scene (random seed, sprites, fixed palettes, fix layer) and
/// leaves the dispatcher as the task's routine. Original: `$000F98`.
fn enter(m: &mut impl Machine) -> Flow {
    m.spend(16 + 4 + 16 + JSR);
    inc_u16(m, rng_counter());
    let seed = m.read_u16(rng_counter());
    rng::seed(m, seed);
    m.spend(JSR);
    video::reset_sprites(m);
    m.spend(JSR);
    video::clear_palette_state(m);
    m.spend(BSR);
    video::load_fixed_entries(m);
    m.spend(JSR);
    m.call(bios::FIX_CLEAR);
    m.spend(16 + 12);
    let t = m.task_register();
    m.write_u32(t + T::HANDLER, routine::SCRIPT_DISPATCH);
    let mut r = m.regs();
    r.a[1] = routine::SCRIPT_DISPATCH;
    m.set_regs(r);
    dispatch(m)
}

fn rng_counter() -> u32 {
    crate::layout::rng::SEED_COUNTER
}

/// Entry at the cursor; `END` jumps to another list.
fn resolve(m: &mut impl Memory, at: u32) -> u32 {
    if m.read_u32(at) == S::END {
        m.read_u32(at + 4)
    } else {
        at
    }
}

/// Runs the current scene (the task's routine every frame). Original:
/// `$000FC6`.
pub fn dispatch(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let at = m.read_u32(t + T::SCRIPT_CURSOR);
    let at2 = resolve(m, at);
    if at2 != at {
        m.write_u32(t + T::SCRIPT_CURSOR, at2);
    }
    m.spend(32 + if at2 != at { BN + 32 } else { BT } + 20);
    let handler = m.read_u32(at2);
    let mut r = m.regs();
    r.a[0] = handler;
    m.set_regs(r);
    Flow::Goto(handler)
}

/// The current scene has ended: goes to the next one. Original:
/// `SchedulerDispatch_LoopB_000FE0`.
pub fn next(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let from = m.read_u32(t + T::SCRIPT_CURSOR) + 4;
    let at = resolve(m, from);
    m.spend(40 + if at != from { BN + 16 } else { BT } + 16 + BRA);
    m.write_u32(t + T::SCRIPT_CURSOR, at);
    dispatch(m)
}

/// Stops all the scene's tasks (and the children of the script one). Original:
/// `TaskList_ChangeAndRunEight_001CD4`.
pub fn stop_scene(m: &mut impl Machine) {
    m.spend(320);
    for t in S::SCENE_TASKS {
        tasks::stop(m, t);
    }
    let me = m.task_register();
    tasks::kill_children(m, me);
}

/// Like [`stop_scene`], but the last two tasks only lose their children.
/// Original: `Task_ResetAllSlots_001d3c`.
pub fn stop_scene_keep(m: &mut impl Machine) {
    m.spend(320);
    let (stop, keep) = S::SCENE_TASKS.split_at(6);
    for &t in stop {
        tasks::stop(m, t);
    }
    for &t in keep {
        tasks::kill_children_of(m, t);
    }
    let me = m.task_register();
    tasks::kill_children(m, me);
}

/// One-line script entries: stop the scene and go on. Original:
/// `SchedTail_JsrCD4_001020` / `SchedTail_JsrD3C_001026`.
pub fn step_stop_scene(m: &mut impl Machine) -> Flow {
    m.spend(28);
    stop_scene(m);
    next(m)
}
pub fn step_stop_scene_keep(m: &mut impl Machine) -> Flow {
    m.spend(28);
    stop_scene_keep(m);
    next(m)
}

/// Without pause / with pause in this scene. Original:
/// `BootScr_Clr13d2a_001354` / `BootScr_SetFF13d20_00135e`.
pub fn step_disable_pause(m: &mut impl Machine) -> Flow {
    m.spend(26);
    pads::set_pause_enabled(m, false);
    next(m)
}
pub fn step_enable_pause(m: &mut impl Machine) -> Flow {
    m.spend(26);
    pads::set_pause_enabled(m, true);
    next(m)
}

/// End of the demo script: back to the BIOS in title mode. Original:
/// `Attract_SoftReset_10FDAF_001838`.
pub fn step_back_to_bios(m: &mut impl Machine) -> Flow {
    m.spend(24);
    m.write_u8(bios_ram::USER_MODE, bios_ram::USER_MODE_ATTRACT);
    Flow::Goto(routine::RETURN_TO_BIOS)
}

/// Starts the control task of each inactive player and goes on with the script.
/// Original: `Attract_DoubleCheck_400_Publish_001846`.
pub fn step_start_players(m: &mut impl Machine) -> Flow {
    for (t, start) in crate::layout::input::PLAYER_TASK.into_iter().zip(S::PLAYER_START) {
        m.spend(24);
        let idle = m.read_u32(t + T::HANDLER) == routine::IDLE;
        if taken(m, idle, 48) {
            m.write_u32(t + T::HANDLER, start);
            tasks::reset_in_place(m, t);
        }
    }
    m.spend(10);
    next(m)
}

// --- Demo jugable --------------------------------------------------------

/// Playable demo: alternates between two demos (and missions), creates the demo
/// title and the timer that ends it, and starts the mission on the same frame.
/// Original: `Init_ModeToggle_001260`.
pub fn scene_demo(m: &mut impl Machine) -> Flow {
    m.spend(16 + 4 + JSR);
    m.write_u8(S::DEMO_FRAME, 0);
    rng::seed(m, 0);
    m.spend(JSR);
    m.call(bios::FIX_CLEAR);
    m.spend(JSR);
    hud::clear_border(m);
    m.spend(20 + JSR);
    spawn_scene_task(m, S::DEMO_TITLE_TASK);
    m.spend(16 + JSR);
    spawn_scene_task(m, S::DEMO_TIMEOUT_TASK);
    let n = m.read_u8(S::DEMO_COUNT).wrapping_add(1);
    m.write_u8(S::DEMO_COUNT, n);
    m.spend(16 + 4 + 16 + 8 + 8);
    let k = usize::from(n & 1);
    if branch(m, k != 0) {
        m.spend(8 + BN);
    }
    m.spend(4 + JSR);
    pads::start_demo(m, k as u16);
    m.spend(JMP_ABS);
    mode(m, S::DEMO_STATES[k])
}

/// Demo wait: until it ends (or a game starts). Original: `$0012CA` (inside
/// `Init_ModeToggle_001260`).
pub fn scene_demo_wait(m: &mut impl Machine) -> Flow {
    m.spend(BSR);
    hud::draw(m);
    let busy = scene_running(m);
    m.spend(16);
    if !branch(m, !busy) {
        m.spend(BRA + JSR);
        check_game_started(m);
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(4 + JSR);
    pads::start_demo(m, P::NO_DEMO);
    m.spend(JSR);
    stop_scene(m);
    m.spend(BRA);
    next(m)
}

/// State `k` of the mode table: publishes it, installs the mission's routine
/// and starts the mission. Original: `Dispatcher_ModeTable_001922`.
pub fn mode(m: &mut impl Machine, k: usize) -> Flow {
    let (state, routine, rank) = S::MODES[k];
    m.spend(16);
    m.write_u8(S::KEY_LATCH[0], state);
    if rank {
        m.spend(16 + JSR);
        spawn_scene_task(m, S::RANK_TASK);
    }
    if let Some(r) = routine {
        m.spend(20 + 12 + JSR);
        start_fixed(m, S::MISSION_TASK, r);
    }
    m.spend(BRA);
    start_mission(m)
}

/// Gives routine `routine` to fixed task `t` and restarts it.
fn start_fixed(m: &mut impl Memory, t: u32, routine: u32) {
    m.write_u32(t + T::HANDLER, routine);
    tasks::reset_in_place(m, t);
}

/// Common start of a mission. Original: `Attract_WaitStateBackbone_00188A` +
/// `Init_EntitySpawn_0018DA`.
fn start_mission(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    sound::init_queue(m);
    let mission = m.read_u8(S::DEMO_MISSION);
    m.write_u8(S::KEY_LATCH[1], mission);
    m.spend(28 + JSR);
    video::clear_palette_state(m);
    let me = m.task_register();
    m.spend(4 + JSR);
    palette::spawn_fade(m, 1, me, 1);
    m.spend(16 + JSR);
    spawn_scene_task(m, S::RANK_TASK);
    m.spend(JSR);
    install_mission_slots(m);
    m.write_u8(S::SCENE_BUSY, 0xFF);
    m.write_u8(crate::layout::scene::LOADED, 0xFF);
    m.spend(16 + 16 + 16 + JSR);
    spawn_scene_task(m, S::CREDITS_TASK);
    m.spend(JSR);
    m.call(bios::FIX_CLEAR);
    m.spend(JSR);
    hud::clear_border(m);
    m.spend(BSR);
    hud::draw(m);
    m.spend(12);
    m.write_u8(me + S::MISSION_TIMER, S::MISSION_TIMER_START);
    let mut last = 0;
    for r in S::MISSION_TASKS {
        m.spend(20 + JSR);
        last = tasks::spawn(m, r, me);
    }
    m.write_u8(last + S::MISSION_HUD_FIELD, S::MISSION_HUD_MODE);
    m.write_u8(S::MISSION_FLAG_B1, 0);
    m.spend(12 + 16 + JSR + 32);
    m.write_u8(S::SLUG_FRAME_FLAG, 0);
    m.spend(BRA);
    next(m)
}

/// Copies the HUD mode left by its creator (`0xFF` = 0) and is removed.
/// Original: `Continue_StoreCount_Exit_0469e2`.
pub fn store_hud_mode(m: &mut impl Machine) -> Flow {
    m.spend(20);
    let t = m.task_register();
    let v = m.read_u8(t + S::MISSION_HUD_FIELD);
    taken(m, v == 0xFF, 4);
    m.spend(24);
    m.write_u8(S::MISSION_HUD, if v == 0xFF { 0 } else { v });
    tasks::finish(m)
}

/// One-frame task: sets (`on`) or clears flag `k` of `FLAG_TASKS` and is
/// removed. Original: `$28DB5A`, `$28DB6A`, `$029588`, `$029598`.
pub fn set_flag_task(m: &mut impl Machine, k: usize, on: bool) -> Flow {
    m.spend(24);
    m.write_u8(S::FLAG_TASKS[k].0, if on { 0xFF } else { 0 });
    tasks::finish(m)
}

/// Fixed tasks of the mission. Original: `Task_InstallMissionSlots_001dcc`.
pub fn install_mission_slots(m: &mut impl Machine) {
    m.spend(116);
    for (t, r) in S::MISSION_SLOTS {
        start_fixed(m, t, r);
    }
    m.spend(16);
    let debug = m.read_u8(S::DEBUG) & 1 != 0;
    if taken(m, debug, 36) {
        let me = m.task_register();
        tasks::spawn(m, S::MISSION_DEBUG_TASK, me);
    }
}

/// Demo timer: at the end marks the scene as finished. Original:
/// `Hud_Delay1200_ClearDirty_001c88`.
pub fn demo_timeout(m: &mut impl Machine) -> Flow {
    m.spend(40);
    let t = m.task_register();
    m.write_u16(t + S::DEMO_TIMEOUT_TIMER, S::DEMO_TIMEOUT);
    m.write_u32(t + T::HANDLER, routine::DEMO_TIMEOUT_RUN);
    demo_timeout_run(m)
}

/// Original: `$001C94`.
pub fn demo_timeout_run(m: &mut impl Machine) -> Flow {
    m.spend(16);
    let t = m.task_register();
    let n = m.read_u16(t + S::DEMO_TIMEOUT_TIMER).wrapping_sub(1);
    m.write_u16(t + S::DEMO_TIMEOUT_TIMER, n);
    if branch(m, n != 0) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(24);
    m.write_u8(S::SCENE_BUSY, 0);
    tasks::finish(m)
}

/// Mission credits: only during a game and in the normal missions; after a
/// delay goes to the credits routine. Original: `Banner_DelayThenStart_001c44`.
pub fn mission_credits(m: &mut impl Machine) -> Flow {
    m.spend(20);
    let game = m.read_u8(bios_ram::USER_MODE) == bios_ram::USER_MODE_GAME;
    let normal = branch(m, game) && {
        m.spend(20);
        let normal = m.read_u8(S::DEMO_MISSION) < S::CREDITS_MAX_MISSION;
        branch(m, normal)
    };
    if !normal {
        m.spend(8);
        return tasks::finish(m);
    }
    m.spend(40);
    let t = m.task_register();
    m.write_u16(t + S::CREDITS_TIMER, S::CREDITS_DELAY);
    m.write_u32(t + T::HANDLER, routine::CREDITS_WAIT);
    mission_credits_wait(m)
}

/// Original: `$001C74`.
pub fn mission_credits_wait(m: &mut impl Machine) -> Flow {
    m.spend(16);
    let t = m.task_register();
    let n = m.read_u16(t + S::CREDITS_TIMER).wrapping_sub(1);
    m.write_u16(t + S::CREDITS_TIMER, n);
    if taken(m, n == 0, 32) {
        m.write_u32(t + T::HANDLER, S::CREDITS_NEXT);
    }
    m.spend(16);
    Flow::Return
}

/// If the BIOS is already in game (someone inserted credit and pressed start),
/// stops the scene and goes to the game list on the next frame. Original:
/// `Attract_StartIfP2Flag_001af8`.
pub fn check_game_started(m: &mut impl Machine) {
    let idle = m.read_u8(bios_ram::USER_MODE) != bios_ram::USER_MODE_GAME;
    m.spend(24);
    if branch(m, idle) {
        m.spend(RTS);
        return;
    }
    m.spend(BSR);
    stop_scene(m);
    m.spend(4 + JSR);
    pads::start_demo(m, crate::layout::pads::NO_DEMO);
    let t = m.task_register();
    m.write_u32(t + T::HANDLER, routine::SCRIPT_GAME);
    m.spend(16 + 12 + RTS);
}

// --- Scenes -------------------------------------------------------------
//
// Each scene has a preparation step (clears the fix layer, creates the scene's
// task) that goes on with the next entry on the same frame, and a waiting step
// repeated every frame (`Flow::Return`) until the scene's task ends
// (`SCENE_BUSY` at 0).

/// Creates the scene's task (child of the script one).
fn spawn_scene_task(m: &mut impl Machine, handler: u32) {
    let me = m.task_register();
    tasks::spawn(m, handler, me);
}

/// Requests a tune or effect.
fn play(m: &mut impl Machine, code: u16) {
    sound::play(m, code);
}

/// Clean fix layer and palette state for a new scene.
fn clear_screen(m: &mut impl Machine) {
    m.spend(JSR);
    m.call(bios::FIX_CLEAR);
    m.spend(JSR);
    video::clear_palette_state(m);
}

/// Common end of the preparation: buttons, (has the game started?), frame and
/// scene in progress; goes on with the next entry.
fn scene_started(m: &mut impl Machine, check_start: bool) -> Flow {
    latch_keys(m);
    m.spend(16 + 16);
    if check_start {
        m.spend(JSR);
        check_game_started(m);
    }
    m.spend(JSR);
    hud::clear_border(m);
    m.write_u8(S::SCENE_BUSY, 0xFF);
    m.spend(16 + BRA);
    next(m)
}

/// The scene has ended: removes its tasks and goes to the next one.
fn scene_done(m: &mut impl Machine) -> Flow {
    let me = m.task_register();
    tasks::kill_children(m, me);
    next(m)
}

fn scene_running(m: &mut impl Machine) -> bool {
    m.read_u8(S::SCENE_BUSY) != 0
}

/// Warm boot logo. Original: `AttractHandler_00109C`.
pub fn scene_logo(m: &mut impl Machine) -> Flow {
    m.spend(4 + JSR);
    pads::start_demo(m, crate::layout::pads::NO_DEMO);
    m.spend(JSR);
    sound::init_queue(m);
    clear_screen(m);
    m.spend(20 + JSR);
    spawn_scene_task(m, S::LOGO_TASK);
    scene_started(m, true)
}

/// Logo wait: only ends when the game starts. Original:
/// `SchedTail_JsrDB8_0010E8`.
pub fn scene_logo_wait(m: &mut impl Machine) -> Flow {
    m.spend(BSR);
    hud::draw(m);
    m.spend(JSR);
    check_game_started(m);
    m.spend(RTS);
    Flow::Return
}

/// Continue screen. Original: `AttractHandler_2Task_0010F2`.
pub fn scene_continue(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    sound::init_queue(m);
    clear_screen(m);
    m.spend(20 + JSR);
    spawn_scene_task(m, S::CONTINUE_TASK);
    m.spend(20 + JSR);
    spawn_scene_task(m, S::CONTINUE_OPTIONS_TASK);
    m.spend(4 + JSR);
    play(m, S::CONTINUE_MUSIC);
    scene_started(m, false)
}

/// Continue wait; at the end it may ask to go back to the title. Original:
/// `AttractPhase2_Gate106ED5_001148`.
pub fn scene_continue_wait(m: &mut impl Machine) -> Flow {
    m.spend(BSR);
    hud::draw(m);
    m.spend(16);
    let busy = scene_running(m);
    if branch(m, busy) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(32);
    let me = m.task_register();
    tasks::kill_children(m, me);
    let back = m.read_u8(S::BACK_TO_TITLE) != 0;
    if branch(m, back) {
        m.spend(28 + 16);
        m.write_u32(me + T::HANDLER, routine::SCRIPT_TITLE);
        return Flow::Return;
    }
    m.spend(10);
    next(m)
}

/// High scores (with a new random seed). Original:
/// `AttractHandler_Frame_001172`.
pub fn scene_hiscores(m: &mut impl Machine) -> Flow {
    m.spend(16 + 4 + 16 + JSR);
    inc_u16(m, rng_counter());
    let seed = m.read_u16(rng_counter());
    rng::seed(m, seed);
    m.spend(JSR);
    m.call(bios::FIX_CLEAR);
    m.spend(JSR);
    hud::clear_border(m);
    m.spend(JSR);
    video::clear_palette_state(m);
    m.spend(20 + JSR);
    spawn_scene_task(m, S::HISCORE_TASK);
    scene_started(m, true)
}

/// Common wait of the demo scenes (a game can be started). Original:
/// `AttractPhase2_Multiway_0011CA`, `BootScr_WaitHudThenLoop_001332`.
pub fn scene_wait(m: &mut impl Machine) -> Flow {
    wait_scene(m, BRA + JSR, RTS)
}

/// The same wait on the high score table, which jumps to [`check_game_started`]
/// instead of calling it. Original: `AttractPhase2_Multiway_0011CA`.
pub fn scene_hiscore_wait(m: &mut impl Machine) -> Flow {
    wait_scene(m, 2 * BRA, 0)
}

/// `go` and `after` are the cycles of going to [`check_game_started`] and
/// coming back.
fn wait_scene(m: &mut impl Machine, go: u32, after: u32) -> Flow {
    m.spend(BSR);
    hud::draw(m);
    let busy = scene_running(m);
    m.spend(16);
    if branch(m, !busy) {
        m.spend(JSR + BRA);
        return scene_done(m);
    }
    m.spend(go);
    check_game_started(m);
    m.spend(after);
    Flow::Return
}

/// High score table with its sprite entries. Original:
/// `AttractHandler_Loader_0011EA`.
pub fn scene_hiscore_table(m: &mut impl Machine) -> Flow {
    clear_screen(m);
    m.spend(16 + JSR);
    video::load_high_entries(m, crate::layout::sprites::HIGH_LIST);
    m.spend(20 + JSR);
    spawn_scene_task(m, S::HISCORE_TABLE_TASK);
    scene_started(m, false)
}

/// Player `player` has just pressed A, B, C or D. Original: `Sub_0005D09A` /
/// `Sub_0005D0AC`.
pub fn button_pressed(m: &mut impl Memory, player: usize) -> bool {
    let pressed = m.read_u8(crate::layout::input::PAD_LIVE[player] + S::PAD_PRESSED) & S::BUTTONS != 0;
    m.spend(38 + 18);
    branch(m, pressed);
    m.spend(20 + RTS);
    pressed
}

/// High score table wait: ends on its own or with a button. Original:
/// `AttractPhase2_Probes5D0_00122E`.
pub fn scene_hiscore_table_wait(m: &mut impl Machine) -> Flow {
    m.spend(BSR);
    hud::draw(m);
    m.spend(16);
    let over = !scene_running(m);
    let over = branch(m, over)
        || (0..2).any(|p| {
            Memory::spend(m, 16);
            let pressed = button_pressed(m, p);
            branch(m, pressed)
        });
    if over {
        m.spend(26);
        return scene_done(m);
    }
    m.spend(10 + 16);
    Flow::Return
}

/// Game over. Original: `BootScr_GameOver_0012f4`.
pub fn scene_game_over(m: &mut impl Machine) -> Flow {
    clear_screen(m);
    m.spend(20 + JSR);
    spawn_scene_task(m, S::GAME_OVER_TASK);
    scene_started(m, true)
}

/// Start of the game: clears the screen and, if setting `PLAY MANUAL` is on,
/// creates the how-to-play task (the scene waits for it to end). Original:
/// `BootScr_Mission_Start_001368`.
pub fn scene_mission_start(m: &mut impl Machine) -> Flow {
    clear_screen(m);
    m.spend(JSR);
    sound::init_queue(m);
    m.write_u8(S::KEY_LATCH[0], S::MISSION_KEY_LATCH);
    m.write_u8(S::KEY_LATCH[1], 0xFF);
    m.write_u8(S::SCENE_BUSY, 0);
    m.spend(3 * 16 + 20 + 12 + 4);
    let manual = m.read_u8(S::PLAY_MANUAL) != 0;
    if taken(m, manual, 80) {
        let t = S::MANUAL_TASK;
        m.write_u32(t + T::HANDLER, S::MANUAL_HANDLER);
        tasks::reset_in_place(m, t);
        m.write_u16(S::RANK_TIMER, 1);
        m.write_u8(S::SCENE_BUSY, 0xFF);
    }
    m.spend(10);
    next(m)
}

/// How-to-play wait: goes on when it ends, or when a player already playing
/// presses a button (with the palette ready). Original:
/// `BootScr_Mission_WaitStart_0013c6`.
pub fn scene_mission_wait(m: &mut impl Machine) -> Flow {
    m.spend(BSR);
    hud::draw(m);
    let busy = scene_running(m);
    m.spend(16);
    if !branch(m, !busy) {
        m.spend(JSR);
        let ready = palette::bank_clear_done(m);
        let mut skip = false;
        if !branch(m, !ready) {
            for p in 0..2 {
                let out = m.read_u8(P::BIOS_PLAYER_STATE[p]) != P::BIOS_PLAYER_PLAYING;
                m.spend(20);
                if !branch(m, out) {
                    m.spend(JSR);
                    let pressed = button_pressed(m, p);
                    skip = branch(m, pressed);
                    if skip {
                        break;
                    }
                }
            }
        }
        if !skip {
            m.spend(RTS);
            return Flow::Return;
        }
    }
    m.spend(BSR + BRA);
    stop_scene(m);
    next(m)
}

// --- Game scene of the message mode --------------------------------------

/// Game of the message mode: waits with the HUD for the BIOS to say who plays.
/// Original: branch `$001A64` of `Dispatcher_ModeTable_001922`.
pub fn scene_play(m: &mut impl Machine) -> Flow {
    let me = m.task_register();
    m.write_u8(me + T::TIMER_B, S::PLAY_TIMER);
    m.write_u8(me + T::TIMER_A, S::PLAY_TIMER);
    m.spend(12 + 12);
    scene_play_wait(m)
}

/// Every frame: if someone continues, copies the buttons; if someone joins,
/// goes on in [`scene_play_started`]; if nobody plays, back to the title list.
/// Original: `$001A70`.
pub fn scene_play_wait(m: &mut impl Machine) -> Flow {
    m.spend(BSR);
    hud::draw(m);
    let keys = [m.read_u8(S::PLAY_START_KEYS), m.read_u8(S::PLAY_START_KEYS + 1)];
    m.spend(20 + 8 + 8);
    let any = |m: &mut _, v: u8| {
        keys.iter().any(|&k| {
            Memory::spend(m, 8);
            branch(m, k == v)
        })
    };
    if any(m, S::PLAY_CONTINUING) {
        m.spend(JSR);
        super::memcard::copy_start_keys(m);
        m.spend(RTS);
        return Flow::Return;
    }
    if any(m, S::PLAY_ENTERING) {
        m.spend(JSR);
        super::memcard::copy_start_keys(m);
        return scene_play_started(m);
    }
    m.spend(BSR);
    reset_title_keys(m);
    let me = m.task_register();
    m.write_u32(me + T::SCRIPT_CURSOR, S::PLAY_NOBODY);
    m.spend(16 + BRA);
    dispatch(m)
}

/// Sets the title's credit buttons. Original: `Set106ECC_CD_001e0a`.
pub fn reset_title_keys(m: &mut impl Memory) {
    for a in S::KEY_RESET {
        m.write_u8(a, 1);
    }
    m.spend(16 + 16 + RTS);
}

/// The attack by its type. Original: `Attract_PostStart_Cleanup_001AB6` from
/// `$001ABC`.
pub fn scene_play_started(m: &mut impl Machine) -> Flow {
    let debug = m.read_u8(S::DEBUG) & 1 != 0;
    m.spend(20);
    if !branch(m, !debug) {
        m.spend(JSR);
        let skip = crate::input::debug_skip(m);
        if !branch(m, !skip) {
            let me = m.task_register();
            m.write_u32(me + T::HANDLER, routine::SCRIPT_START_PRESSED);
            m.spend(16 + 12);
        }
        m.spend(BRA);
    }
    let hold = m.read_u8(S::HOLD) != 0;
    m.spend(16);
    if !branch(m, hold) {
        let running = scene_running(m);
        m.spend(16);
        if branch(m, !running) {
            return next(m);
        }
    }
    m.write_u8(S::HOLD, 0);
    m.spend(16 + RTS);
    Flow::Return
}

/// Starts the end-of-game scene. Original: `Attract_InitTaskAdd_3DBC8_0017C8`.
pub fn scene_ending(m: &mut impl Machine) -> Flow {
    m.spend(16);
    m.write_u8(S::SCENE_BUSY, 0xFF);
    m.spend(20 + JSR);
    spawn_scene_task(m, S::ENDING_TASK);
    m.spend(JSR);
    hud::clear_border(m);
    m.spend(BRA);
    next(m)
}

/// White flash after the game: requests its sound, launches the flash and marks
/// `+$21` until it ends. Original: `Attract_InitShow27_TaskAdd_0017E6`.
pub fn scene_flash(m: &mut impl Machine) -> Flow {
    m.spend(112);
    use crate::layout::attract as A;
    reset_title_keys(m);
    m.write_u8(S::SCENE_BUSY, 0xFF);
    play(m, A::FLASH_SOUND);
    let me = m.task_register();
    tasks::spawn(m, A::WHITE_FLASH_TASK, me);
    m.write_u8(me + A::FLASH_PENDING, 0xFF);
    next(m)
}

/// Flash wait: HUD and timers; when it ends goes on with [`scene_flash_done`].
/// Original: `Attract_SetTimers2_And_Gate21_001812`.
pub fn scene_flash_wait(m: &mut impl Machine) -> Flow {
    m.spend(BSR);
    use crate::layout::attract as A;
    hud::draw(m);
    m.spend(12 + 12 + 12);
    let me = m.task_register();
    m.write_u8(me + A::TIMER_B, A::TIMERS_START);
    m.write_u8(me + A::TIMER_A, A::TIMERS_START);
    let over = m.read_u8(me + A::FLASH_PENDING) == 0;
    if !branch(m, over) {
        m.spend(16);
        return Flow::Return;
    }
    scene_flash_done(m)
}

/// Stops the scene, reloads the fixed entries and goes on. Original:
/// `Attract_TailChain_1CD4_1DA4_00182C`.
pub fn scene_flash_done(m: &mut impl Machine) -> Flow {
    m.spend(46);
    stop_scene(m);
    video::load_fixed_entries(m);
    next(m)
}

/// Sound test: clean collision camera, sprites, palettes and fix layer, and
/// creates the test's task. Original: `BootScr_SoundTest_001566`.
pub fn scene_sound_test(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    scroll::reset_coll_camera(m);
    m.spend(JSR);
    video::reset_sprites(m);
    m.spend(JSR);
    video::clear_palette_state(m);
    m.spend(BSR);
    video::load_fixed_entries(m);
    m.spend(JSR);
    m.call(bios::FIX_CLEAR);
    m.spend(JSR);
    hud::clear_border(m);
    m.spend(20 + JSR);
    spawn_scene_task(m, S::SOUND_TEST_TASK);
    m.write_u8(S::SCENE_BUSY, 0xFF);
    m.spend(16 + BRA);
    next(m)
}

/// Sound test wait: only exits with the debug trick (up + D on pad 1).
/// Original: `BootScr_SoundTest_Wait_00159e`.
pub fn scene_sound_test_wait(m: &mut impl Machine) -> Flow {
    m.spend(BSR);
    hud::draw(m);
    m.spend(JSR);
    let skip = crate::input::debug_skip(m) || crate::boot::get() == crate::boot::Boot::Scenes;
    if !branch(m, skip) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(BSR);
    stop_scene(m);
    m.spend(BRA);
    next(m)
}

/// Cut fade. Original: `BootScr_CutFade_0016d2`.
pub fn scene_cut_fade(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    m.call(bios::FIX_CLEAR);
    m.spend(BSR);
    video::reset_sprites(m);
    m.spend(BSR);
    video::load_fixed_entries(m);
    m.write_u8(S::SCENE_BUSY, 0xFF);
    m.write_u8(S::KEY_LATCH[0], 0xFF);
    m.spend(16 + 16 + 20 + JSR);
    spawn_scene_task(m, S::CUT_FADE_TASK);
    m.spend(BRA);
    next(m)
}

/// Options menu. Original: `BootScr_OptionsMenu_001700`.
pub fn scene_options(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    m.call(bios::FIX_CLEAR);
    m.spend(BSR);
    hud::draw(m);
    m.spend(JSR);
    video::clear_palette_state(m);
    m.spend(20 + JSR);
    spawn_scene_task(m, S::OPTIONS_TASK);
    m.write_u8(S::SCENE_BUSY, 0xFF);
    m.spend(16 + JSR);
    hud::clear_border(m);
    m.spend(BRA);
    next(m)
}

/// Waits for the scene to end (without drawing the HUD) and removes its tasks.
/// Original: `BootScr_WaitHudThenWalk_00172e`.
pub fn scene_wait_quiet(m: &mut impl Machine) -> Flow {
    m.spend(16);
    let busy = scene_running(m);
    if branch(m, busy) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(26);
    scene_done(m)
}

/// Scene C of the attract mode (from the demo's mission 6, also the ending
/// wait). Original: `Attract_InitBIOS_001744`.
pub fn scene_reload(m: &mut impl Machine) -> Flow {
    use crate::layout::attract as A;
    clear_screen(m);
    m.spend(20 + JSR);
    spawn_scene_task(m, A::SCENE_C_TASK);
    m.spend(20);
    let peace = m.read_u8(S::DEMO_MISSION) >= A::PEACE_MIN_MISSION;
    if taken(m, peace, 36) {
        spawn_scene_task(m, A::PEACE_TASK);
    }
    m.spend(JSR);
    hud::clear_border(m);
    for k in S::KEY_LATCH {
        m.write_u8(k, 0xFF);
    }
    m.write_u8(S::SCENE_BUSY, 0xFF);
    m.spend(3 * 16 + BSR);
    reset_title_keys(m);
    m.spend(BRA);
    next(m)
}

/// Scene C wait; at the end removes its tasks and reloads the high entries and
/// the sound queue. Original: `Attract_InitBIOS_001744+$56`.
pub fn scene_reload_wait(m: &mut impl Machine) -> Flow {
    m.spend(BSR);
    hud::draw(m);
    m.spend(16);
    let over = !scene_running(m);
    if !branch(m, over) {
        m.spend(10 + 16);
        return Flow::Return;
    }
    m.spend(JSR);
    let me = m.task_register();
    tasks::kill_children(m, me);
    m.spend(16 + JSR);
    video::load_high_entries(m, crate::layout::sprites::HIGH_LIST);
    m.spend(JSR);
    sound::init_queue(m);
    m.spend(BRA);
    next(m)
}

/// Next index of the selector, and stores it. Original: `$001554`.
pub fn step_next_selection(m: &mut impl Machine) -> Flow {
    m.spend(44);
    let i = m.read_u8(S::SELECTION).wrapping_add(1);
    m.write_u8(S::SELECTION, i);
    save_selection(m);
    next(m)
}

/// Copies the selector's index and the start buttons to the card data.
/// Original: `$0516BA`.
pub fn save_selection(m: &mut impl Memory) {
    m.spend(108);
    let i = m.read_u8(S::SELECTION);
    m.write_u8(S::SAVE + S::SAVE_SELECTION, i);
    for k in 0..2 {
        let v = m.read_u8(S::PLAY_START_KEYS + k);
        m.write_u8(S::SAVE + S::SAVE_START_KEYS + k, v);
    }
}

/// Ending scene: clean screen, fixed entries and the ending sequence as a
/// child. Original: `BootScr_Ending_0015b6`.
pub fn scene_final(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    m.call(bios::FIX_CLEAR);
    m.spend(JSR);
    hud::clear_border(m);
    m.spend(BSR);
    video::reset_sprites(m);
    m.spend(JSR);
    video::clear_palette_state(m);
    m.spend(BSR);
    video::load_fixed_entries(m);
    let me = m.task_register();
    m.write_u8(me + S::ENDING_DONE, 0);
    m.write_u8(S::SCENE_BUSY, 0xFF);
    m.write_u8(S::KEY_LATCH[0], S::ENDING_KEY_LATCH);
    m.spend(12 + 16 + 16 + 20 + JSR);
    tasks::spawn(m, S::ENDING_SEQ_TASK, me);
    m.spend(BRA);
    next(m)
}

/// Waits for the ending sequence to finish. Original:
/// `BootScr_Ending_WaitFlag20_0015f4`.
pub fn scene_final_wait(m: &mut impl Machine) -> Flow {
    m.spend(24);
    let me = m.task_register();
    m.write_u8(me + T::TIMER_B, S::SCENE_TIMERS);
    let over = m.read_u8(me + S::ENDING_DONE) != 0;
    if branch(m, over) {
        return next(m);
    }
    m.spend(16);
    Flow::Return
}

/// Both players are still in game; also returns the sum of their continues
/// (only those playing). Original: `$05174C`.
pub fn both_playing(m: &mut impl Memory) -> (bool, u8, u8, u8) {
    m.spend(48);
    let r = S::GAME_RECORD;
    let (mut d0, mut d1, mut d2) = (0u8, 0u8, 0u8);
    let on = m.read_u8(r + S::RECORD_PLAYING[0]) == 1;
    if taken(m, on, 16) {
        d0 = 0xFF;
        d2 = m.read_u8(r + S::RECORD_CONTINUES[0]);
    }
    m.spend(16);
    let on = m.read_u8(r + S::RECORD_PLAYING[1]) == 1;
    if taken(m, on, 16) {
        d1 = 0xFF;
        d2 = d2.wrapping_add(m.read_u8(r + S::RECORD_CONTINUES[1]));
    }
    m.spend(4 + 36);
    branch(m, d0 & d1 != 0);
    (d0 & d1 != 0, d0, d0 & d1, d2)
}

/// Picks the list that follows the ending (one player, or with two by region)
/// and runs it. Original: `BootScr_Ending_SelectBranch_001604`.
pub fn scene_final_branch(m: &mut impl Machine) -> Flow {
    m.spend(28);
    let me = m.task_register();
    m.write_u8(me + T::TIMER_B, S::SCENE_TIMERS);
    let both = both_playing(m).0;
    let list = if !branch(m, both) {
        m.spend(26);
        S::ENDING_LIST_ONE
    } else {
        m.spend(36);
        let other = m.read_u8(S::BIOS_REGION) != 0;
        if branch(m, other) {
            S::ENDING_LIST_OTHER
        } else {
            m.spend(16);
            S::ENDING_LIST_REGION0
        }
    };
    m.spend(44);
    m.write_u32(me + T::SCRIPT_CURSOR, list);
    video::load_fixed_entries(m);
    dispatch(m)
}

/// Between-missions scene `k`: starts it in its fixed task and prepares the
/// screen. Original: `BootScr_SceneBCD_Init_00163c` (and its entries `+$1E` and
/// `+$3C`).
pub fn scene_cutscene(m: &mut impl Machine, k: usize) -> Flow {
    m.spend([74, 74, 64][k]);
    let (routine, key) = S::CUTSCENES[k];
    m.write_u8(S::KEY_LATCH[0], key);
    m.write_u32(S::CUTSCENE_TASK + T::HANDLER, routine);
    tasks::reset_in_place(m, S::CUTSCENE_TASK);
    m.spend(JSR);
    m.call(bios::FIX_CLEAR);
    m.spend(JSR);
    hud::clear_border(m);
    m.spend(JSR);
    video::clear_palette_state(m);
    m.write_u8(S::KEY_LATCH[1], 0xFF);
    m.write_u8(S::SCENE_BUSY, 0xFF);
    m.spend(16 + 16 + BSR);
    install_mission_slots(m);
    m.spend(JSR);
    hud::clear_border(m);
    m.spend(BRA);
    next(m)
}

/// Scene wait: timers and, when it ends (or a skip is requested), the next
/// entry. Original: `BootScr_SetFlags44_45_0016c2` y `$001ADC`.
pub fn scene_cutscene_wait(m: &mut impl Machine) -> Flow {
    m.spend(34);
    let me = m.task_register();
    m.write_u8(me + T::TIMER_B, S::SCENE_TIMERS);
    m.write_u8(me + T::TIMER_A, S::SCENE_TIMERS);
    hold_or_next(m)
}

/// Original: `$001ADC`.
pub fn hold_or_next(m: &mut impl Machine) -> Flow {
    let hold = m.read_u8(S::HOLD) != 0;
    m.spend(16);
    if !branch(m, hold) {
        let done = m.read_u8(S::SCENE_BUSY) == 0;
        m.spend(16);
        if branch(m, done) {
            return next(m);
        }
    }
    m.write_u8(S::HOLD, 0);
    m.spend(16 + RTS);
    Flow::Return
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestMachine;

    #[test]
    fn next_follows_end_marker() {
        let mut m = TestMachine::default();
        m.set_task_register(0x10_01C0);
        // List: [h1, END, list2], list2: [h2].
        m.write_u32(0x2000, 0x1111);
        m.write_u32(0x2004, S::END);
        m.write_u32(0x2008, 0x3000);
        m.write_u32(0x3000, 0x2222);
        m.write_u32(0x10_01C0 + T::SCRIPT_CURSOR, 0x2000);
        assert_eq!(dispatch(&mut m), Flow::Goto(0x1111));
        assert_eq!(next(&mut m), Flow::Goto(0x2222));
        assert_eq!(m.read_u32(0x10_01C0 + T::SCRIPT_CURSOR), 0x3000);
    }
}

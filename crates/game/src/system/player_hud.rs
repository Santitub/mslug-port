//! HUD task of each player (one per player; `PLAYER` = 0 or 1): the messages
//! INSERT COIN / PUSH START / PLEASE WAIT / GAME OVER, the link with the
//! soldier's task on joining, the health, bombs and score while playing, and
//! the CONTINUE with its countdown.
//!
//! Original: `HUD_Task_StartP1_02575c` … `HUD_LoadPerPlayerPtr_025eac`,
//! `HUD_ResetFields_025ed6`, `HUD_DrawBombGauge_P1/P2`, `$026752` and the
//! helpers `$001E28`, `$001E4C`, `$001E56`; the labels, the Slug's health bar,
//! the score and the large messages (`$025F02`…`$0266CC`, `$0477D4`, `$0477FC`,
//! `$047656`, `$032FBA`, `$032FCE`, `$02A2AC`).

use super::{rank, tasks};
use crate::cycles::{branch, BRA, BSR, JMP_ABS, JSR, RTS};
use crate::layout::{bios, bios_ram, player_hud as L, task as T};
use crate::mem::{Flow, Machine, Memory};

fn player(m: &mut impl Machine) -> u32 {
    let t = m.task_register();
    u32::from(m.read_u16(t + L::PLAYER))
}

/// `lea` + `move.l a1,(a6)`.
fn set_handler(m: &mut impl Machine, h: u32) {
    m.spend(16 + 12);
    let t = m.task_register();
    m.write_u32(t + T::HANDLER, h);
}

/// The player can be attended: the script task is not waiting and there is no
/// script pause. Original: `$001E28` (C = yes).
pub fn input_free(m: &mut impl Memory) -> bool {
    m.spend(20 + 12);
    let waiting = m.read_u8(L::SCRIPT_TASK + T::TIMER_B) != 0;
    let mut busy = branch(m, waiting);
    if !busy {
        m.spend(16);
        let paused = m.read_u8(L::SCRIPTED_PAUSE) != 0;
        busy = branch(m, paused);
    }
    m.spend(20 + RTS);
    !busy
}

/// Asks for the scene not to advance this frame. Original: `$001E4C`.
pub fn hold_scene(m: &mut impl Memory) {
    m.spend(16 + RTS);
    m.write_u8(L::HOLD_SCENE, 0xFF);
}

/// Delay (in vblanks) before the next frame. Original: `$001E56`.
pub fn set_vblank_delay(m: &mut impl Memory, n: u8) {
    m.spend(16 + RTS);
    m.write_u8(crate::layout::system::VBLANK_DELAY, n);
}

/// The player's start state from the BIOS (`BIOS_PLAYER_STATE`). Original:
/// `HUD_SetStartMask_025e74` (+$10 lee).
fn start_state(m: &mut impl Machine) -> u8 {
    m.spend(BSR + 20 + 16 + 8 + RTS);
    let p = player(m);
    m.read_u8(L::START_STATE + p)
}

fn set_start_state(m: &mut impl Machine, v: u8) {
    m.spend(4 + JSR + 20 + 12 + 14 + RTS);
    let p = player(m);
    m.write_u8(L::START_STATE + p, v);
}

/// Calls the player's routine in `table` (one per player). Original:
/// `HUD_CallPerPlayer_IfMode2_025e92+$0C`.
fn call_for_player(m: &mut impl Machine, table: u32) {
    m.spend(12 + 10 + 18 + JMP_ABS);
    let p = player(m);
    let f = m.read_u32(table + p * 4);
    m.call(f);
}

/// Like [`call_for_player`], only during the game. Original:
/// `HUD_CallPerPlayer_IfMode2_025e92`.
fn draw(m: &mut impl Machine, table: u32) {
    m.spend(16 + BSR + 20);
    let idle = m.read_u8(bios_ram::USER_MODE) != bios_ram::USER_MODE_GAME;
    if branch(m, idle) {
        m.spend(RTS);
        return;
    }
    call_for_player(m, table);
}

/// The player's pointer in a pointer table. Original:
/// `HUD_LoadPerPlayerPtr_025eac`.
fn player_ptr(m: &mut impl Machine, table: u32) -> u32 {
    m.spend(16 + BSR + 12 + 4 + 4 + 18 + RTS);
    let p = player(m);
    m.read_u32(table + p * 4)
}

/// Has player `p` got credit? On console looks at their counter; on arcade asks
/// the BIOS (requesting `want` credits for the first two players). Original:
/// `$026752` (C = yes). Also returns the byte that decides.
pub fn has_credit(m: &mut impl Machine, p: u32, want: u8) -> (bool, u8) {
    m.spend(16);
    let arcade = m.read_u8(bios_ram::MVS_FLAG) != 0;
    let d = if !branch(m, arcade) {
        m.spend(16 + 10 + 18 + 8 + BRA);
        let a = m.read_u32(L::CREDITS + p * 4);
        m.read_u8(a)
    } else {
        m.spend(20 + 8 + 12 + 12 + 12 + 10);
        for (a, v) in bios_ram::CREDIT_REQUEST.into_iter().zip([want, want, 0, 0]) {
            m.write_u8(a, v);
        }
        m.spend(JSR);
        m.call(bios::CREDIT_CHECK);
        m.spend(8 + 20);
        let several = m.read_u8(L::BIOS_SLOTS) != 1;
        let k = if !branch(m, several) {
            m.spend(14 + BRA);
            p
        } else {
            m.spend(20);
            let idle = m.read_u8(bios_ram::USER_MODE) != bios_ram::USER_MODE_GAME;
            if branch(m, idle) {
                m.spend(14);
                p
            } else {
                m.spend(8 + BRA);
                0
            }
        };
        m.read_u8(bios_ram::CREDIT_REQUEST[0] + k)
    };
    m.spend(4);
    branch(m, d == 0);
    m.spend(20 + RTS);
    (d != 0, d)
}

fn credit(m: &mut impl Machine) -> bool {
    m.spend(4 + 12 + JSR);
    let p = player(m);
    has_credit(m, p, 1).0
}

/// Clears the HUD fields (bar, ammo, blinking). Original:
/// `HUD_ResetFields_025ed6`.
pub fn reset_fields(m: &mut impl Memory, t: u32) {
    m.spend(7 * 12 + 2 * 16 + RTS);
    m.write_u8(t + L::GAUGE_CACHE, 0);
    m.write_u8(t + L::BLINK[0], 1);
    m.write_u8(t + L::BLINK[1], 1);
    m.write_u8(t + L::IN_SLUG, 0);
    m.write_u16(t + L::AMMO, 0);
    m.write_u16(t + L::BOMBS, 0);
    m.write_u32(t + L::BAR, 0);
    m.write_u32(t + L::BAR_VEL, 0);
    m.write_u8(t + L::BAR_STATE, 0);
}

/// Prepares player `p`'s HUD (initial lives if `lives`), draws it during the
/// game and returns the row of descriptors of their soldier for the current
/// scene: (table, offset). Original: `$0256B0` / `$025706` (and `+$0E` without
/// lives).
pub fn init(m: &mut impl Machine, p: usize, lives: bool) -> (u32, u16) {
    let t = m.task_register();
    if lives {
        m.spend(20 + 12 + 12);
        let n = crate::tweaks::starting_lives(m);
        m.write_u8(t + L::LIVES, n);
    }
    m.spend(JSR);
    reset_fields(m, t);
    m.spend(20);
    let idle = m.read_u8(bios_ram::USER_MODE) != bios_ram::USER_MODE_GAME;
    if !branch(m, idle) {
        m.spend(3 * JSR);
        m.call(L::DRAW_LABELS[p]);
        m.call(L::DRAW_CONTINUES[p]);
        m.call(L::DRAW_LIFE_BAR[p]);
    }
    m.spend(JSR);
    draw_bomb_gauge(m, p);
    m.spend(16 + 4 + 16 + 8);
    let scene = m.read_u8(L::SCENE);
    let idle = !branch(m, scene != 0xFF);
    m.spend(14 + RTS);
    if idle {
        m.spend(16 + 4);
        (L::IDLE_ROW[p], 0)
    } else {
        (L::ROWS[p], u16::from(scene) << 4)
    }
}

/// Bomb gauge (14 cells, filled on the left for player 1 and on the right for
/// 2); only redrawn when it changes. Original: `HUD_DrawBombGauge_P1_02630e` /
/// `_P2_026372`.
pub fn draw_bomb_gauge(m: &mut impl Machine, p: usize) {
    let t = m.task_register();
    m.spend(16 + 12);
    let n = m.read_u16(L::BOMB_GAUGE[p]) as u8;
    let changed = n != m.read_u8(t + L::GAUGE_CACHE);
    if !branch(m, changed) {
        m.spend(RTS);
        return;
    }
    m.spend(12 + 4 + 4 + 8);
    m.write_u8(t + L::GAUGE_CACHE, n);
    if !branch(m, n <= L::GAUGE_CELLS) {
        m.spend(4);
    }
    m.spend(4 + 4);
    let full = n.min(L::GAUGE_CELLS);
    let empty = L::GAUGE_CELLS - full;
    let runs = if p == 0 { [(full, L::GAUGE_FULL), (empty, L::GAUGE_EMPTY)] } else { [(empty, L::GAUGE_EMPTY), (full, L::GAUGE_FULL)] };
    let mut at = L::GAUGE_AT[p];
    for (r, (k, ch)) in runs.into_iter().enumerate() {
        for _ in 0..k {
            m.spend(8);
            branch(m, false);
            super::hud::put_then(m, at, ch, 8 + 4 + BRA);
            at = at.wrapping_add(L::COLUMN);
        }
        m.spend(8);
        branch(m, true);
        if r == 0 {
            m.spend(4);
        }
    }
    m.spend(RTS);
}

/// Setup of player `p`'s HUD: INSERT COIN, or straight to linking with the
/// soldier if already playing (or in the demo, with the state from the demo
/// table). Clears their score. Original: `HUD_Task_StartP1_02575c` /
/// `HUD_Task_StartP2_025766`.
pub fn start(m: &mut impl Machine, p: u16) -> Flow {
    let t = m.task_register();
    m.spend(12 + JMP_ABS);
    m.write_u16(t + L::PLAYER, p);
    set_handler(m, L::INSERT_COIN);
    let s = start_state(m);
    m.spend(8);
    if !branch(m, s != 1) {
        set_handler(m, L::BIND[2]);
    }
    m.spend(20);
    let playing = m.read_u8(bios_ram::USER_MODE) != bios_ram::USER_MODE_ATTRACT;
    let skip = branch(m, playing) || {
        m.spend(8);
        branch(m, s != 0)
    };
    if !skip {
        set_handler(m, L::BIND[2]);
        m.spend(16 + 16 + 8 + 12 + 12 + 10 + 4 + 18 + 6);
        let k = u32::from(m.read_u8(L::DEMO_SELECT) & 1) * 8 + u32::from(p) * 4;
        let h = m.read_u32(L::DEMO_STATES + k);
        if !branch(m, h == T::NIL) {
            m.spend(12);
            m.write_u32(t + T::HANDLER, h);
        }
    }
    clear_score(m);
    m.spend(RTS);
    Flow::Return
}

/// Clears the player's score. Original: `$05180C`.
fn clear_score(m: &mut impl Machine) {
    let score = player_ptr(m, L::SCORES);
    m.spend(JSR + 12 + 16 + RTS);
    m.write_u32(score, 0);
    m.write_u32(score + 4, 0);
}

/// While the script does not attend: goes to PLEASE WAIT (and back to `resume`)
/// with the player's credit button blocked. Then blinks message `msg`.
/// Original: the common stretch of `$0257FA` / `$025890`.
fn wait_and_blink(m: &mut impl Machine, resume: u32, msg: u32) {
    m.spend(JSR);
    let free = input_free(m);
    if !branch(m, free) {
        let t = m.task_register();
        set_handler(m, L::PLEASE_WAIT);
        m.spend(16 + 20 + 16 + 16 + 8);
        m.write_u32(t + L::RESUME, resume);
        let key = L::KEYS + player(m);
        let k = m.read_u8(key);
        m.write_u8(t + L::SAVED_KEY, k);
        m.write_u8(key, 1);
    }
    m.spend(16 + 8);
    let f = m.read_u8(crate::layout::system::FRAME_COUNTER) & L::BLINK_MASK;
    if !branch(m, f != 0) {
        draw(m, msg);
        m.spend(BRA);
        return;
    }
    m.spend(8);
    if !branch(m, f != L::BLINK_OFF) {
        draw(m, L::MSG_CLEAR);
    }
}

/// Has the player pressed START (`cmpi.b #1` + `bne` after reading their
/// state)?
fn started(m: &mut impl Machine) -> bool {
    let s = start_state(m);
    m.spend(8);
    !branch(m, s != 1)
}

/// INSERT COIN. Original: `HUD_State_InsertCoin_0257ec`.
pub fn insert_coin(m: &mut impl Machine) -> Flow {
    draw(m, L::MSG_INSERT_COIN);
    set_handler(m, L::INSERT_COIN_RUN);
    insert_coin_run(m)
}

/// INSERT COIN loop: START plays; with credit, to PUSH START. Original:
/// `$0257FA`.
pub fn insert_coin_run(m: &mut impl Machine) -> Flow {
    wait_and_blink(m, L::INSERT_COIN, L::MSG_INSERT_COIN);
    if started(m) {
        set_handler(m, L::BIND[2]);
        let t = m.task_register();
        m.spend(12 + RTS);
        m.write_u8(t + L::BUSY, 0);
        return Flow::Return;
    }
    let c = credit(m);
    if !branch(m, !c) {
        set_handler(m, L::PUSH_START);
    }
    m.spend(RTS);
    Flow::Return
}

/// PUSH START. Original: `HUD_State_Continue_025882`.
pub fn push_start(m: &mut impl Machine) -> Flow {
    draw(m, L::MSG_PUSH_START);
    set_handler(m, L::PUSH_START_RUN);
    push_start_run(m)
}

/// PUSH START loop: START clears the score and joins; without credit back to
/// INSERT COIN. Original: `$025890`.
pub fn push_start_run(m: &mut impl Machine) -> Flow {
    wait_and_blink(m, L::PUSH_START, L::MSG_PUSH_START);
    if started(m) {
        clear_score(m);
        set_handler(m, L::BIND[2]);
        m.spend(BRA + RTS);
        return Flow::Return;
    }
    let c = credit(m);
    if !branch(m, c) {
        set_handler(m, L::INSERT_COIN);
    }
    m.spend(RTS);
    Flow::Return
}

/// Waits for mission time to be available. Original:
/// `HUD_State_WaitPlayerSpawn_025952`.
pub fn wait_spawn(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    hold_scene(m);
    m.spend(16);
    let running = m.read_u16(L::RANK_TIMER) != 0;
    if !branch(m, running) {
        m.spend(RTS);
        return Flow::Return;
    }
    set_handler(m, L::WAIT_SPAWN_RUN);
    wait_spawn_run(m)
}

/// Waits for the soldier to be free; then joins again (loses a life during the
/// game) or, without lives, GAME OVER. Original: `$02596A`.
pub fn wait_spawn_run(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    hold_scene(m);
    let t = m.task_register();
    m.spend(16 + 16);
    let e = m.read_u32(t + L::ENTITY);
    let busy = m.read_u32(e) != L::FREE_HANDLER;
    if branch(m, busy) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(20);
    let demo = m.read_u8(bios_ram::USER_MODE) == bios_ram::USER_MODE_ATTRACT;
    if branch(m, demo) {
        return bind(m, 0);
    }
    m.spend(16 + 12);
    let mut lives = m.read_u8(t + L::LIVES);
    if !crate::tweaks::get().infinite_lives {
        lives = lives.wrapping_sub(1);
    }
    m.write_u8(t + L::LIVES, lives);
    if branch(m, lives != 0) {
        return bind(m, 0);
    }
    set_handler(m, L::GAME_OVER);
    m.spend(RTS);
    Flow::Return
}

/// Links the HUD with the player's soldier: starts its task with the scene's
/// routine and sets the mission time if greater than the current one. `k`: 0
/// and 1 without loading lives, 2 loading them. Original:
/// `HUD_State_BindPlayer_0259a0` (+$0C, +$18).
pub fn bind(m: &mut impl Machine, k: usize) -> Flow {
    let t = m.task_register();
    let p = player(m) as usize;
    m.spend(if k == 2 { 16 + JSR } else { 16 + BSR + BRA } + 12 + 10 + 18 + JMP_ABS);
    let (table, off) = init(m, p, k == 2);
    m.spend(18 + 16 + 18 + 18 + 16 + 16 + 12 + 12 + JSR);
    let row = table + u32::from(off);
    let slot = m.read_u32(row + 8);
    m.write_u32(t + L::SLOT, slot);
    let routine = m.read_u32(row);
    let e = m.read_u32(row + 4);
    m.write_u32(e + T::OWNER, t);
    m.write_u32(t + L::ENTITY, e);
    m.write_u32(e + T::HANDLER, routine);
    m.write_u16(e + L::ENTITY_ACTIVE, 1);
    let time = rank::start_time(m);
    m.spend(16);
    let less = time < m.read_u16(L::RANK_TIMER);
    if !branch(m, less) {
        m.spend(16);
        m.write_u16(L::RANK_TIMER, time);
    }
    set_handler(m, L::PLAYING);
    playing(m)
}

/// In game while the scene is active; otherwise, on to respawning. Original:
/// `$0259FC`.
pub fn playing(m: &mut impl Machine) -> Flow {
    m.spend(16);
    let busy = m.read_u8(L::SCENE_BUSY) != 0;
    if branch(m, busy) {
        return in_play(m);
    }
    set_handler(m, L::RESPAWN);
    m.spend(RTS);
    Flow::Return
}

/// One frame in game: if the soldier has died, empties their bombs, adjusts the
/// vblank delay (two-player game) and waits for them to respawn; draws health,
/// bombs and score. Original: `HUD_State_PlayerDeath_025a0e`.
pub fn in_play(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let e = m.read_u32(t + L::ENTITY);
    m.spend(16);
    let loaded = m.read_u8(L::SCENE_LOADED) != 0;
    if !branch(m, loaded) {
        m.spend(4 * 16);
        let v = m.read_u8(e + T::TIMER_B);
        m.write_u8(e + T::TIMER_B, v | L::FREEZE_TIMER);
        let f = m.read_u8(e + T::FLAGS2);
        m.write_u8(e + T::FLAGS2, f & !(L::DEAD | L::FLAG2_BIT3));
    }
    m.spend(16 + 16);
    let alive = m.read_u8(e + T::FLAGS2) & L::DEAD == 0;
    if !branch(m, alive) {
        let gauge = player_ptr(m, L::BOMB_GAUGES);
        m.spend(8 + 20);
        m.write_u16(gauge, 0);
        let single = m.read_u8(L::CONTROL_LAYOUT) != L::TWO_PLAYER_LAYOUT;
        if !branch(m, single) {
            m.spend(4 + JSR);
            let first = tasks::player_task_if_alive(m, 0).is_some();
            branch(m, !first);
            m.spend(4 + JSR);
            let second = tasks::player_task_if_alive(m, 1).is_some();
            // The original asks "not?" about the second player if the first is
            // there, and "yes?" if not.
            let one = branch(m, first != second);
            if first && one {
                m.spend(BRA);
            }
            m.spend(4 + JSR + if one { 0 } else { BRA });
            set_vblank_delay(m, if one { L::ONE_ALIVE_DELAY } else { 0 });
        }
        m.spend(JSR);
        hold_scene(m);
        set_handler(m, L::WAIT_SPAWN);
    }
    draw(m, L::DRAW_LIFE);
    draw(m, L::DRAW_BOMBS);
    draw(m, L::DRAW_SCORE);
    m.spend(RTS);
    Flow::Return
}

/// Respawn after a scene: when the soldier is free, the scene active and the
/// script attends, resets its task and links again. Original:
/// `HUD_State_Respawn_025ad8`.
pub fn respawn(m: &mut impl Machine) -> Flow {
    draw(m, L::DRAW_BOMBS);
    draw(m, L::DRAW_SCORE);
    let t = m.task_register();
    m.spend(16 + 16);
    let e = m.read_u32(t + L::ENTITY);
    let busy = m.read_u32(e) != L::FREE_HANDLER;
    if branch(m, busy) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(16);
    let active = m.read_u8(L::SCENE_BUSY) != 0;
    if !branch(m, active) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(JSR);
    let free = input_free(m);
    if !branch(m, free) {
        m.spend(RTS);
        return Flow::Return;
    }
    m.spend(16 + 12 + 12 + 18 + 18 + 12 + JSR + JMP_ABS);
    let p = player(m);
    let task = m.read_u32(L::SOLDIERS + p * 8);
    let routine = m.read_u32(L::SOLDIERS + p * 8 + 4);
    m.write_u32(task, routine);
    tasks::reset_in_place(m, task);
    bind(m, 1)
}

/// Creates the CONTINUE tasks: the player's and the one that watches the other.
fn spawn_continue(m: &mut impl Machine) {
    let t = m.task_register();
    let p = player(m);
    m.spend(16 + 12 + 10 + 18 + JSR);
    let h = m.read_u32(L::CONTINUE_TASKS + p * 4);
    tasks::spawn(m, h, t);
    m.spend(12 + 12 + 16 + JSR);
    m.write_u8(t + L::WAITING, 0xFF);
    m.write_u8(t + L::BUSY, 0xFF);
    let c = tasks::spawn(m, L::WATCH, t);
    m.spend(20 + 20);
    let w = m.read_u8(t + L::WAITING);
    m.write_u8(c + L::WAITING, w);
    let b = m.read_u8(t + L::BUSY);
    m.write_u8(c + L::BUSY, b);
}

/// Out of lives: clears the message and, if there is credit left (or on arcade
/// with continues), launches the CONTINUE; otherwise, final GAME OVER.
/// Original: `HUD_State_GameOverEntry_025b34`.
pub fn game_over(m: &mut impl Machine) -> Flow {
    draw(m, L::MSG_CLEAR);
    m.spend(16);
    let console = m.read_u8(bios_ram::MVS_FLAG) == 0;
    let can_continue = if !branch(m, console) {
        m.spend(16);
        let none = m.read_u8(L::BIOS_CONTINUE) == 0;
        let ok = !branch(m, none);
        if ok {
            m.spend(BRA);
        }
        ok
    } else {
        let c = credit(m);
        !branch(m, !c)
    };
    if !can_continue {
        return final_game_over(m);
    }
    let t = m.task_register();
    m.spend(20 + JSR);
    let c = tasks::spawn_marked(m, L::CONTINUE_MARK);
    m.spend(20);
    let p = m.read_u16(t + L::PLAYER);
    m.write_u16(c + L::MARK_PLAYER, p);
    set_start_state(m, 2);
    let c = credit(m);
    if branch(m, c) {
        return countdown(m);
    }
    spawn_continue(m);
    set_handler(m, L::GAME_OVER_WAIT);
    game_over_wait(m)
}

/// START plays again (counting the continue); with credit, counts down; with
/// nothing and the wait over, GAME OVER. Original: `$025BCE`.
pub fn game_over_wait(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    hold_scene(m);
    let t = m.task_register();
    if started(m) {
        set_handler(m, L::BIND[2]);
        m.spend(12);
        m.write_u8(t + L::BUSY, 0);
        count_continue(m);
        m.spend(BRA + RTS);
        return Flow::Return;
    }
    let c = credit(m);
    if !branch(m, !c) {
        set_handler(m, L::COUNTDOWN);
        m.spend(12 + BRA + RTS);
        m.write_u8(t + L::BUSY, 0);
        return Flow::Return;
    }
    let s = start_state(m);
    m.spend(8);
    let wait = branch(m, s == 1) || {
        m.spend(12);
        let waiting = m.read_u8(t + L::WAITING) != 0;
        branch(m, waiting)
    };
    if wait {
        m.spend(RTS);
        return Flow::Return;
    }
    set_handler(m, L::FINAL);
    set_start_state(m, 1);
    m.spend(BRA + RTS);
    Flow::Return
}

/// Adds a continue to the player of score `score` (up to `MAX_CONTINUES`) and
/// to the stored total. Original: `Player_IncCounterAt7_051A86`.
pub fn add_continue(m: &mut impl Memory, score: u32) {
    m.spend(12 + 4 + 8);
    let n = m.read_u8(score + L::CONTINUES).wrapping_add(1);
    if !branch(m, n < 10) {
        m.spend(4);
    }
    m.spend(12 + JSR + RTS);
    m.write_u8(score + L::CONTINUES, if n < 10 { n } else { L::MAX_CONTINUES });
    count_saved_continue(m, score);
}

/// Stored total of continues of `score`'s player (if it is one of the two
/// scores), capped at `$FF`. Original: `Player_CounterSaturateByte_05170C`.
pub fn count_saved_continue(m: &mut impl Memory, score: u32) {
    m.spend(20);
    let mut found = None;
    for (p, &s) in L::SCORE_BLOCKS.iter().enumerate() {
        m.spend(6);
        if !branch(m, score != s) {
            m.spend(8 + BRA);
            found = Some(p);
            break;
        }
    }
    let Some(p) = found else {
        m.spend(RTS);
        return;
    };
    let a = L::SAVED_CONTINUES[p];
    m.spend(8 + 4);
    let n = m.read_u8(a);
    if !branch(m, n != 0xFF) {
        m.spend(4);
    }
    m.spend(8 + RTS);
    m.write_u8(a, n.saturating_add(1));
}

fn count_continue(m: &mut impl Machine) {
    let score = player_ptr(m, L::SCORES);
    m.spend(JSR);
    add_continue(m, score);
}

/// CONTINUE countdown. Original: `HUD_State_ContinueCountdown_025c44`.
pub fn countdown(m: &mut impl Machine) -> Flow {
    spawn_continue(m);
    set_handler(m, L::COUNTDOWN_RUN);
    countdown_run(m)
}

/// START plays again; when the count ends, GAME OVER. Original: `$025C80`.
pub fn countdown_run(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    hold_scene(m);
    let t = m.task_register();
    if started(m) {
        m.spend(12);
        m.write_u8(t + L::BUSY, 0);
        count_continue(m);
        set_handler(m, L::BIND[2]);
        m.spend(BRA + RTS);
        return Flow::Return;
    }
    m.spend(12);
    let waiting = m.read_u8(t + L::WAITING) != 0;
    if branch(m, waiting) {
        m.spend(RTS);
        return Flow::Return;
    }
    // Here it calls it with `bsr`.
    m.spend(BSR - JSR);
    set_start_state(m, 1);
    set_handler(m, L::FINAL);
    m.spend(RTS);
    Flow::Return
}

/// Start state of the other player (the one who is not `t`'s parent).
fn other_state(m: &mut impl Memory, owner: u32) -> u8 {
    m.spend(20 + 12 + 8 + 14);
    let q = u32::from(m.read_u16(owner + L::PLAYER) ^ 1);
    m.read_u8(L::START_STATE + q)
}

/// Child of the CONTINUE that watches the other player: if they are playing or
/// joining, it is removed; otherwise, creates its message. Original: `$025CCE`.
pub fn watch(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let owner = m.read_u32(t + T::OWNER);
    m.spend(16);
    let s = other_state(m, owner);
    m.spend(8);
    let busy = branch(m, s == 1) || {
        m.spend(8);
        branch(m, s == 2)
    };
    if busy {
        m.spend(JMP_ABS);
        return tasks::finish(m);
    }
    m.spend(12 + 16 + 10 + 18 + JSR);
    let p = u32::from(m.read_u16(owner + L::PLAYER));
    let h = m.read_u32(L::WATCH_TASKS + p * 4);
    tasks::spawn_last(m, h, t);
    set_handler(m, L::WATCH_RUN);
    watch_run(m)
}

/// Follows the parent; removed when that ends or if the other player joins.
/// Original: `$025D0E`.
pub fn watch_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    let owner = m.read_u32(t + T::OWNER);
    m.spend(16 + 20);
    let b = m.read_u8(owner + L::BUSY);
    m.write_u8(t + L::BUSY, b);
    let s = other_state(m, owner);
    m.spend(8);
    let alone = branch(m, s == 0) || {
        m.spend(8);
        branch(m, s == 3)
    };
    if !alone {
        m.spend(12);
        m.write_u8(t + L::BUSY, 0);
    }
    for field in [L::BUSY, L::WAITING] {
        m.spend(12);
        let on = m.read_u8(t + field) != 0;
        if !branch(m, on) {
            set_handler(m, L::WATCH_END);
        }
    }
    m.spend(RTS);
    Flow::Return
}

/// Final GAME OVER. Original: `HUD_State_GameOverFinal_025d64`.
pub fn final_game_over(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    set_start_state(m, 1);
    m.spend(12 + 12 + 12 + 16 + BSR);
    m.write_u8(t + L::WAITING, 0xFF);
    m.write_u8(t + L::BUSY, 0xFF);
    call_for_player(m, L::GAME_OVER_TEXT);
    set_handler(m, L::FINAL_RUN);
    final_run(m)
}

/// When the text ends: GAME OVER for the player or, after the last mission, end
/// of the task. Original: `$025D8A`.
pub fn final_run(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    hold_scene(m);
    let t = m.task_register();
    m.spend(12);
    let waiting = m.read_u8(t + L::WAITING) != 0;
    if branch(m, waiting) {
        m.spend(RTS);
        return Flow::Return;
    }
    draw(m, L::MSG_CLEAR);
    m.spend(20);
    let last = m.read_u8(L::MISSION) >= L::LAST_MISSION;
    if !branch(m, last) {
        set_handler(m, L::DONE);
        m.spend(BRA);
    } else {
        m.spend(JSR);
        tasks::kill_children(m, t);
        // `lea` with a long absolute address (20 instead of 16).
        m.spend(4);
        set_handler(m, L::FREE_HANDLER);
    }
    m.spend(12);
    m.write_u8(t + L::BUSY, 0);
    set_start_state(m, 3);
    m.spend(RTS);
    Flow::Return
}

/// GAME OVER on the HUD; after a wait, if the script attends, goes back to PUSH
/// START (with credit) or to INSERT COIN (arcade). Original:
/// `HUD_State_GameOverDone_025dd2`.
pub fn done(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    // With `lea` to `a4` and `jsr (a0)` instead of the common routine.
    m.spend(16 + JSR - JMP_ABS);
    call_for_player(m, L::MSG_GAME_OVER);
    let gauge = player_ptr(m, L::BOMB_GAUGES);
    m.spend(8 + 12);
    m.write_u16(gauge, 0);
    draw(m, L::DRAW_BOMBS);
    m.write_u8(t + T::TIMER_A, L::DONE_DELAY);
    set_handler(m, L::DONE_RUN);
    done_run(m)
}

/// Original: `$025E00`.
pub fn done_run(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(12);
    let waiting = m.read_u8(t + T::TIMER_A) != 0;
    let wait = branch(m, waiting) || {
        m.spend(JSR);
        let free = input_free(m);
        branch(m, !free)
    };
    if wait {
        m.spend(RTS);
        return Flow::Return;
    }
    set_start_state(m, 0);
    let c = credit(m);
    if !branch(m, !c) {
        set_handler(m, L::PUSH_START);
        m.spend(BRA + RTS);
        return Flow::Return;
    }
    m.spend(16);
    let console = m.read_u8(bios_ram::MVS_FLAG) == 0;
    if !branch(m, console) {
        set_handler(m, L::INSERT_COIN);
    }
    m.spend(RTS);
    Flow::Return
}

/// PLEASE WAIT while the script does not attend; then goes back to the stored
/// state and unblocks the button. Original: `HUD_State_PushStartBlink_025e48`.
pub fn please_wait(m: &mut impl Machine) -> Flow {
    draw(m, L::MSG_PLEASE_WAIT);
    set_handler(m, L::PLEASE_WAIT_RUN);
    please_wait_run(m)
}

/// Original: `$025E56`.
pub fn please_wait_run(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    let free = input_free(m);
    if branch(m, !free) {
        m.spend(RTS);
        return Flow::Return;
    }
    let t = m.task_register();
    m.spend(24 + 20 + 16 + 16 + RTS);
    let h = m.read_u32(t + L::RESUME);
    m.write_u32(t + T::HANDLER, h);
    let k = m.read_u8(t + L::SAVED_KEY);
    let key = L::KEYS + player(m);
    m.write_u8(key, k);
    Flow::Return
}

// --- Labels, lives and health bar ----------------------------------------

/// Fixed labels of player `p`: name, frame of the health bar and the frames for
/// bombs and ammo. Original: `HUD_DrawPlayerLabels_025f02`.
pub fn draw_labels(m: &mut impl Memory, p: usize) {
    m.spend(4 + 4 + 20 + JSR);
    super::hud::draw_text(m, L::LABEL_POS[p], L::LABEL_TEXT[p], L::LABEL_ATTR);
    m.spend(4 + BSR);
    draw_life_frame(m, L::LIFE_FRAME_POS[p]);
    // `jsr` for the first and `jmp` for the second.
    for ((at, ch, cols, rows), call) in L::LABEL_BLOCKS[p].into_iter().zip([JSR, JMP_ABS]) {
        m.spend(16 + call);
        super::hud::fill_tiles(m, at, ch, cols, rows);
    }
}

/// Frame of the health bar (ends and `LIFE_FRAME_LEN` pieces). Original:
/// `HUD_DrawLifeBarFrame_025f92`.
pub fn draw_life_frame(m: &mut impl Memory, at: u16) {
    let col = crate::layout::hud::COLUMN;
    m.spend(4);
    super::hud::put_then(m, at, L::LIFE_FRAME_LEFT, 8 + 4);
    for k in 1..=L::LIFE_FRAME_LEN {
        super::hud::put_then(m, at.wrapping_add(k * col), L::LIFE_FRAME_MID, 8);
    }
    m.spend(4);
    super::hud::put_then(m, at.wrapping_add((L::LIFE_FRAME_LEN + 1) * col), L::LIFE_FRAME_RIGHT, RTS);
}

/// Tens and units of `n` (at most 99). Original: `$047656`.
pub fn tens_units(m: &mut impl Memory, n: u16) -> (u16, u16) {
    m.spend(8);
    if !branch(m, n <= 99) {
        m.spend(4);
    }
    let n = n.min(99);
    // Subtraction in steps of 10.
    m.spend(4 + 4);
    for k in 0..=n / 10 {
        m.spend(4);
        if !branch(m, k == n / 10) {
            m.spend(4 + BRA);
        }
    }
    m.spend(4 + RTS);
    (n / 10, n % 10)
}

/// Lives player `p` has left (in reserve, without the current one) in two
/// digits; with a single digit, the second cell is blank. Original:
/// `HUD_DrawContinueDigits_0260e2`.
pub fn draw_lives(m: &mut impl Machine, p: usize) {
    let t = m.task_register();
    m.spend(if p == 0 { 4 + BRA } else { 4 } + 12 + 8);
    let lives = u16::from(m.read_u8(t + L::LIVES));
    if !branch(m, lives == 0) {
        m.spend(4);
    }
    m.spend(10 + JSR);
    let (tens, units) = tens_units(m, lives.saturating_sub(1));
    m.spend(8 + 4);
    let at = L::LIVES_POS[p];
    let col = crate::layout::hud::COLUMN;
    let single = branch(m, tens == 0);
    m.spend(4 + 4);
    if !single {
        super::hud::put_then(m, at, L::LIVES_ATTR | (L::DIGIT_0 + tens), 8 + 4 + 4);
        super::hud::put_then(m, at.wrapping_add(col), L::LIVES_ATTR | (L::DIGIT_0 + units), RTS);
    } else {
        super::hud::put_then(m, at, L::LIVES_ATTR | (L::DIGIT_0 + units), 8 + 4);
        super::hud::put_then(m, at.wrapping_add(col), L::LIVES_ATTR | L::DIGIT_BLANK, RTS);
    }
}

/// Is this HUD's soldier in the Slug?
fn riding_slug(m: &mut impl Machine, t: u32) -> bool {
    let soldier = m.read_u32(t + L::ENTITY);
    super::slug_arm::ridden_by_soldier(m, t, soldier)
}

/// The Slug's health bar in player `p`'s area: appears filling 2 at a time on
/// getting in, then follows the health with a spring and blinks when low.
/// Original: `HUD_DrawLifeBar_02614e`.
pub fn draw_life_bar(m: &mut impl Machine, p: usize) {
    let t = m.task_register();
    m.spend(if p == 0 { 4 + BRA } else { 4 } + 10 + 16 + JSR);
    let riding = riding_slug(m, t);
    m.spend(4 + 12 + 8);
    let state = m.read_u8(t + L::BAR_STATE);
    // The original's common "empty bar" ending (`$026190`).
    const EMPTY: u32 = 4 + 16 + 4 + BRA;
    // (value to draw, changed?, blinking?)
    let (value, changed, low): (i16, bool, bool) = if branch(m, state == 0) {
        m.spend(4);
        if !branch(m, !riding) {
            m.spend(12);
            m.write_u8(t + L::BAR_STATE, 1);
        }
        m.spend(12 + EMPTY);
        let old = m.read_u16(t + L::BAR_POS);
        m.write_u32(t + L::BAR_POS, 0);
        (0, old != 0, false)
    } else {
        m.spend(8);
        if branch(m, state == 1) {
            m.spend(4);
            if !branch(m, riding) {
                m.spend(4 + 12 + BRA + EMPTY);
                m.write_u8(t + L::BAR_STATE, 0);
                m.write_u32(t + L::BAR_POS, 0);
                (0, true, false)
            } else {
                m.spend(16 + 12 + 5 * 4 + 8);
                let hp = m.read_u16(L::SLUG_HP) as i16;
                let pos = m.read_u16(t + L::BAR_POS) as i16;
                let gap = hp.wrapping_sub(pos);
                if !branch(m, gap.unsigned_abs() < L::BAR_FILL_STEP as u16) {
                    m.spend(4);
                }
                m.spend(3 * 4 + 12 + 12 + 4);
                let step = gap.clamp(-L::BAR_FILL_STEP, L::BAR_FILL_STEP);
                let pos = pos.wrapping_add(step);
                m.write_u16(t + L::BAR_POS, pos as u16);
                if !branch(m, step != 0) {
                    m.spend(12 + 16);
                    m.write_u8(t + L::BAR_STATE, 2);
                    m.write_u32(t + L::BAR_VEL, 0);
                }
                m.spend(4 + BRA);
                (pos, step != 0, false)
            }
        } else {
            m.spend(BRA + 4);
            if branch(m, !riding) {
                m.spend(12 + 16 + 4 + BRA + EMPTY);
                m.write_u8(t + L::BAR_STATE, 0);
                m.write_u32(t + L::BAR_VEL, 0);
                m.write_u32(t + L::BAR_POS, 0);
                (0, true, false)
            } else {
                m.spend(16 + 8 + 4 + BRA);
                let hp = m.read_u16(L::SLUG_HP);
                let (v, changed) = bar_spring(m, t, hp);
                (v, changed, hp < L::BAR_LOW)
            }
        }
    };
    m.spend(8 + 4);
    let mut attr = L::BAR_ATTR;
    let mut draw = false;
    if !branch(m, !low) {
        m.spend(16 + 4 + 8);
        let f = m.read_u8(crate::layout::system::FRAME_COUNTER) & 7;
        if branch(m, f == 0) {
            attr = L::BAR_ATTR_BLINK;
            draw = true;
        } else {
            m.spend(4 + 8);
            draw = branch(m, f == 2);
            if !draw {
                m.spend(BRA);
            }
        }
    } else {
        m.spend(4);
    }
    if !draw {
        m.spend(4);
        draw = branch(m, changed);
    }
    if draw {
        draw_bar(m, L::LIFE_FRAME_POS[p], value, attr);
    } else {
        m.spend(RTS);
    }
}

/// One step of the spring that moves the bar to `target`. Returns the integer
/// part of the position (not negative) and whether to redraw.
fn bar_spring(m: &mut impl Memory, t: u32, target: u16) -> (i16, bool) {
    m.spend(150);
    let pos = m.read_u32(t + L::BAR_POS) as i32;
    let vel = m.read_u32(t + L::BAR_VEL) as i32;
    let pull = pos.wrapping_sub(i32::from(target) << 16).wrapping_shl(1);
    let vel = vel.wrapping_sub((vel >> 2).wrapping_add(pull));
    m.write_u32(t + L::BAR_VEL, vel as u32);
    let pos = vel.wrapping_add(pos);
    m.write_u32(t + L::BAR_POS, pos as u32);
    let mut whole = (pos >> 16) as i16;
    let mut changed = (vel >> 16) as i16 != 0;
    if !branch(m, (pull >> 16) as i16 != 0 || changed) {
        m.spend(4 + 4 + 16);
        let rest = (u32::from(target) << 16) as i32;
        if !branch(m, pos == rest) {
            m.spend(4);
            changed = true;
        }
        m.spend(16 + 16);
        m.write_u32(t + L::BAR_POS, rest as u32);
        m.write_u32(t + L::BAR_VEL, 0);
    }
    m.spend(4);
    if !branch(m, whole >= 0) {
        m.spend(4);
        whole = 0;
    }
    (whole, changed)
}

/// Draws the bar: end, 6 pieces of 8 units (the cut one, partial) and end.
fn draw_bar(m: &mut impl Memory, at: u16, value: i16, attr: u16) {
    let col = crate::layout::hud::COLUMN;
    let mut at = at;
    m.spend(4);
    super::hud::put_then(m, at, attr | L::BAR_LEFT, 8 + 4 + 4);
    let mut left = value;
    let mut full = true;
    for k in 0..L::LIFE_FRAME_LEN {
        let last = k == L::LIFE_FRAME_LEN - 1;
        at = at.wrapping_add(col);
        if !full {
            super::hud::put_then(m, at, attr | L::BAR_EMPTY, 8 + 4);
            branch(m, !last);
        } else {
            left = left.wrapping_sub(L::BAR_PIECE as i16);
            m.spend(4);
            if branch(m, left < 0) {
                full = false;
                m.spend(4);
                super::hud::put_then(m, at, attr | (L::BAR_FULL as i16 + left) as u16, 8 + 4);
                if !branch(m, last) {
                    m.spend(4);
                }
            } else {
                super::hud::put_then(m, at, attr | L::BAR_FULL, 8 + 4);
                if !branch(m, last) {
                    m.spend(BRA);
                }
            }
        }
    }
    m.spend(4);
    super::hud::put_then(m, at.wrapping_add(col), attr | L::BAR_RIGHT, RTS);
}

// --- Score -------------------------------------------------------------

/// In these modes the score is not drawn. Original: `$0266CC` (C = no).
pub fn score_hidden(m: &mut impl Memory) -> bool {
    m.spend(16);
    let mode = m.read_u8(crate::layout::script::KEY_LATCH[0]);
    let hidden = L::NO_SCORE_MODES.iter().any(|&k| {
        m.spend(8);
        branch(m, mode == k)
    });
    m.spend(20 + RTS);
    hidden
}

/// Ammo of the soldier's weapon (`None` = infinite). Original: `$032FBA` (−1 =
/// infinita).
pub fn soldier_ammo(m: &mut impl Memory, soldier: u32) -> Option<u16> {
    m.spend(12 + 16 + RTS);
    let finite = m.read_u8(soldier + L::SOLDIER_HAS_AMMO) != 0;
    if !branch(m, finite) {
        m.spend(4);
        return None;
    }
    Some(m.read_u16(soldier + L::SOLDIER_AMMO))
}

/// The soldier's bombs. Original: `$032FCE`.
pub fn soldier_bombs(m: &mut impl Memory, soldier: u32) -> u8 {
    m.spend(12 + RTS);
    m.read_u8(soldier + L::SOLDIER_BOMBS)
}

/// The Slug's projectiles. Original: `$02A2AC`.
pub fn slug_shells(m: &mut impl Memory) -> u8 {
    m.spend(20 + 4 + 12 + RTS);
    m.read_u8(L::SLUG_SHELLS)
}

/// Score area of player `p`: ammo, bombs and score (with leading zeros blank).
/// Original: `HUD_DrawScore_0263d6` (P2) y `$0263F2` (P1).
pub fn draw_score(m: &mut impl Machine, p: usize) {
    m.spend(JSR);
    let hidden = score_hidden(m);
    if !branch(m, !hidden) {
        m.spend(RTS);
        return;
    }
    m.spend(JSR);
    draw_counters(m);
    m.spend(4 + 20 + if p == 0 { 0 } else { BRA } + 8 + 4 + 4);
    let col = crate::layout::hud::COLUMN;
    let mut at = L::SCORE_POS[p];
    let mut seen = false;
    for k in 0..L::SCORE_LEN {
        let d = m.read_u8(L::SCORE_DIGITS[p] + k);
        seen |= d != 0;
        let last = k == L::SCORE_LEN - 1;
        if last {
            m.spend(8 + 8);
        } else {
            m.spend(8 + 4);
            let c = if branch(m, seen) { 8 } else { 4 + BRA };
            m.spend(c);
        }
        let ch = if seen || last { u16::from(d) + L::DIGIT_0 } else { L::DIGIT_BLANK };
        super::hud::put_then(m, at, L::SCORE_ATTR | ch, if last { RTS } else { 8 });
        at = at.wrapping_add(col);
    }
}

/// One of two constants: `bne` to the second, or the first and `bra`.
fn two_ways(m: &mut impl Memory, second: bool) {
    let c = if branch(m, second) { 4 } else { 4 + BRA };
    m.spend(c);
}

/// Attribute of the blinking counter: lowers the count and alternates. With it
/// the original also picks player `p`'s position.
fn blink_attr(m: &mut impl Memory, field: u32, p: usize) -> Option<u16> {
    m.spend(12);
    let n = m.read_u8(field);
    if branch(m, n == 0) {
        return None;
    }
    let n = n - 1;
    m.spend(4 + 12 + 8);
    two_ways(m, n & 1 != 0);
    m.spend(12);
    two_ways(m, p != 0);
    m.write_u8(field, n);
    Some(L::COUNTER_ATTR[usize::from(n & 1)])
}

/// `n` digits of `v`, from the units leftwards.
fn put_digits(m: &mut impl Memory, mut at: u16, mut v: u16, n: u32, attr: u16) {
    for k in 0..n {
        // `divu`, `swap`, `addi`, `move`; between digits, `subi`, `clr`, `swap`.
        m.spend(140 + 4 + 8 + 4);
        super::hud::put_then(m, at, attr | (L::DIGIT_0 + v % 10), if k + 1 < n { 8 + 4 + 4 } else { 0 });
        v /= 10;
        at = at.wrapping_sub(crate::layout::hud::COLUMN);
    }
}

/// Ammo and bombs (or projectiles when in the Slug); only redrawn for a few
/// frames, blinking, when they change. Original: `$0264E4`.
pub fn draw_counters(m: &mut impl Machine) {
    let t = m.task_register();
    let p = player(m) as usize;
    m.spend(16 + JSR);
    let soldier = m.read_u32(t + L::ENTITY);
    // Infinite (or negative) counts as 0.
    let ammo = soldier_ammo(m, soldier).filter(|&a| (a as i16) >= 0);
    m.spend(4);
    if !branch(m, ammo.is_some()) {
        m.spend(4);
    }
    let ammo = ammo.unwrap_or(0);
    m.spend(12);
    let same = ammo == m.read_u16(t + L::AMMO);
    if !branch(m, same) {
        m.spend(12 + 12);
        m.write_u16(t + L::AMMO, ammo);
        m.write_u8(t + L::BLINK[0], L::COUNTER_BLINK);
    }
    if let Some(attr) = blink_attr(m, t + L::BLINK[0], p) {
        let at = L::AMMO_POS[p];
        m.spend(4);
        if !branch(m, ammo != 0) {
            m.spend(4);
            // The infinity symbol: three characters from right to left.
            for k in 0..3u16 {
                super::hud::put_then(m, at.wrapping_sub(k * crate::layout::hud::COLUMN), L::AMMO_INFINITE - k, if k < 2 { 8 + 4 } else { 0 });
            }
            m.spend(BRA);
        } else {
            m.spend(8);
            put_digits(m, at, ammo, 3, attr);
        }
    }
    m.spend(16 + JSR);
    let riding = riding_slug(m, t);
    let in_slug = if branch(m, !riding) {
        m.spend(4);
        false
    } else {
        m.spend(JSR + 4 + BRA);
        !super::player_ride::slug_ready(m)
    };
    let flag = if in_slug { 0xFF } else { 0 };
    m.spend(12);
    let same = flag == m.read_u8(t + L::IN_SLUG);
    if !branch(m, same) {
        m.spend(12 + 12);
        two_ways(m, p != 0);
        m.spend(4 + 12);
        if !branch(m, in_slug) {
            m.spend(4);
        }
        m.spend(4 + 4 + JSR);
        m.write_u8(t + L::IN_SLUG, flag);
        super::hud::fill_tiles(m, L::BOMBS_FRAME_POS[p], L::BOMBS_FRAME[usize::from(in_slug)], 4, 1);
        m.write_u8(t + L::BLINK[1], L::COUNTER_BLINK);
        m.spend(12 + BRA);
    } else {
        m.spend(12);
        let n = if branch(m, in_slug) {
            m.spend(JSR);
            slug_shells(m)
        } else {
            m.spend(16 + JSR + BRA);
            soldier_bombs(m, soldier)
        };
        m.spend(4);
        let n = if branch(m, n & 0x80 == 0) {
            u16::from(n)
        } else {
            m.spend(4);
            0
        };
        m.spend(8 + 12);
        let same = n == m.read_u16(t + L::BOMBS);
        if !branch(m, same) {
            m.spend(12 + 12);
            m.write_u16(t + L::BOMBS, n);
            m.write_u8(t + L::BLINK[1], L::COUNTER_BLINK);
        }
    }
    if let Some(attr) = blink_attr(m, t + L::BLINK[1], p) {
        let n = m.read_u16(t + L::BOMBS);
        m.spend(4 + 12);
        put_digits(m, L::BOMBS_POS[p], n, 2, attr);
    }
    m.spend(RTS);
}

// --- Large HUD messages ---------------------------------------------------

/// Large letter (1 × 2 characters) with palette `palette`: the text byte gives
/// the column (low nibble) and the double row (high nibble) within the letter
/// bank. Original: `$0477D4`.
pub fn draw_big_char(m: &mut impl Memory, at: u16, c: u8, palette: u8) {
    m.spend(104);
    let c = u16::from(c);
    let ch = L::BIG_FONT + (c & 0xF) + ((c & 0xF0) << 1);
    let ch = ch | (u16::from(palette) << 12);
    super::hud::fill_tiles(m, at, ch, 1, 2);
    m.spend(RTS);
}

/// Text in large letters (ended by `BIG_TEXT_END`) from `at`. Original:
/// `List_ApplyWithSentinelFF_0477FC` (misnamed).
pub fn draw_big_text(m: &mut impl Memory, mut at: u16, text: u32, palette: u8) {
    let mut p = text;
    m.spend(4 + 4 + 4);
    loop {
        m.spend(8 + 8);
        let c = m.read_u8(p);
        if branch(m, c == L::BIG_TEXT_END) {
            m.spend(RTS);
            return;
        }
        m.spend(4 + 4 + JSR);
        draw_big_char(m, at, c, palette);
        m.spend(4 + 8 + 4 + BRA);
        at = at.wrapping_add(crate::layout::hud::COLUMN);
        p += 1;
    }
}

/// Message `text` in player `p`'s area. Original:
/// `HUD_Msg_InsertCoin_P1_025ffc` … `HUD_Msg_PleaseWait_P2_0260b0`.
pub fn draw_message(m: &mut impl Memory, p: usize, text: u32) {
    m.spend(4 + 4 + 20 + JMP_ABS);
    draw_big_text(m, L::MSG_POS[p], text, L::MSG_PALETTE);
}

/// Erases player `p`'s message area. Original: `HUD_ClearMsgRow_0260c4`.
pub fn clear_message(m: &mut impl Memory, p: usize) {
    m.spend(if p == 0 { 4 + BRA } else { 4 } + 4 + 4 + 4 + JMP_ABS);
    super::hud::fill_rect(m, L::MSG_CLEAR_POS[p], L::MSG_BLANK, L::MSG_CLEAR_SIZE.0, L::MSG_CLEAR_SIZE.1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestMachine;

    #[test]
    fn bomb_gauge_p1_fills_left() {
        let mut m = TestMachine::default();
        m.regs.a[6] = 0x10_0300;
        m.write_u16(L::BOMB_GAUGE[0], 3);
        draw_bomb_gauge(&mut m, 0);
        assert_eq!(m.read_u8(0x10_0300 + L::GAUGE_CACHE), 3);
    }
}

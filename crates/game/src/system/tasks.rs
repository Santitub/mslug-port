//! Tasks and scheduler.
//!
//! The game is a circular list of tasks (blocks of `task::SIZE` bytes). Every
//! frame, the scheduler goes through the list and calls each task's routine
//! with the task in `a6`. There are some fixed tasks (created at boot from a
//! ROM table) and a pool of free blocks for those created during the game.
//! Original: `Task_FreeListInit_000410`, `Entity_ClearPtrSlots_05DC1C`,
//! `Entity_InitFields_05DC34`, `Scheduler_MainLoop_000656`,
//! `Player_GetEntity_05e3a2`, `Players_CountActive_001b1c`,
//! `Players_StoreActiveCount_001b40`.

use super::{dec_to_zero, inc_u16};
use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BSR, JSR, RTS};
use crate::layout::{pads, routine, task as T};
use crate::mem::{Flow, Machine, Memory};

/// Conditional change of routine with its cycles: the branch that skips it and,
/// if `go`, `lea` + `move.l a1,(a6)`.
pub fn when(m: &mut impl Memory, t: u32, go: bool, h: u32) {
    if crate::cycles::taken(m, go, 28) {
        m.write_u32(t + T::HANDLER, h);
    }
}

/// Leaves a task block as new: all the pointers to "none" and the fields at
/// their initial value. Original: `Entity_ClearPtrSlots_05DC1C` followed by
/// `Entity_InitFields_05DC34`.
pub fn reset_block(m: &mut impl Memory, t: u32) {
    clear_ptr_slots(m, t);
    init_fields(m, t);
}

/// Original: `Entity_ClearPtrSlots_05DC1C`.
pub fn clear_ptr_slots(m: &mut impl Memory, t: u32) {
    const N: u32 = (T::PTR_SLOTS_LAST - T::PTR_SLOTS_FIRST) / 4 + 1;
    m.spend(4 + N * (18 + 8 + 8) + (N - 1) * BT + BN + RTS);
    for off in (T::PTR_SLOTS_FIRST..=T::PTR_SLOTS_LAST).step_by(4) {
        m.write_u32(t + off, T::NIL);
    }
}

/// Original: `Entity_InitFields_05DC34`.
pub fn init_fields(m: &mut impl Memory, t: u32) {
    m.spend(21 * 12 + 2 * 16 + 16 + RTS);
    for (off, v) in T::RESET_WORDS {
        m.write_u16(t + off, v);
    }
    for (off, v) in T::RESET_BYTES {
        m.write_u8(t + off, v);
    }
    for off in T::RESET_LONGS {
        m.write_u32(t + off, 0);
    }
    let f = m.read_u8(t + T::FLAGS2);
    m.write_u8(t + T::FLAGS2, f | T::FLAGS2_FRESH);
}

/// Prepares the pool of free blocks and the list of fixed tasks. Original:
/// `Task_FreeListInit_000410`.
pub fn init(m: &mut impl Memory) {
    // $000410–$000420, each free block, and $000444–$000452.
    m.spend(20 + 20 + 4 + T::POOL_COUNT * 4);
    m.spend(T::POOL_COUNT * (20 + JSR + JSR + 20 + 8 + 16 + 4) + (T::POOL_COUNT - 1) * BT + BN + 16 + 20 + 20);
    // Pool: all the blocks linked, the last one without a next.
    m.write_u32(T::FREE_LIST, T::POOL);
    for i in 0..T::POOL_COUNT {
        let b = T::POOL + i * T::SIZE;
        reset_block(m, b);
        let next = if i + 1 == T::POOL_COUNT { T::NIL } else { b + T::SIZE };
        m.write_u32(b + T::NEXT, next);
    }
    // Fixed tasks: (block, routine) from the ROM table, in a circular list that
    // ends at `LAST_FIXED` and goes back to the first.
    let mut prev = T::LAST_FIXED;
    let mut entry = T::FIXED_TABLE;
    loop {
        let t = m.read_u32(entry);
        m.spend(12 + 4 + 20 + JSR + JSR + 20 + 12 + 12 + 16 + 16 + 16 + 12 + 16 + 16 + 4 + 8 + 6);
        m.spend(if t == T::LAST_FIXED { BN + 16 + RTS } else { BT });
        reset_block(m, t);
        m.write_u8(t + T::PRIORITY, 0);
        m.write_u8(t + T::FLAGS, T::FLAGS_FIXED);
        m.write_u32(t + T::OWNER, t);
        let handler = m.read_u32(entry + 4);
        m.write_u32(t + T::HANDLER, handler);
        m.write_u32(t + T::PREV, prev);
        m.write_u32(prev + T::NEXT, t);
        prev = t;
        entry += 8;
        if t == T::LAST_FIXED {
            m.write_u32(t + T::NEXT, T::ARENA);
            break;
        }
    }
}

/// Sets up in block `t` a task with routine `handler`, child of task `parent`:
/// it goes right behind it in the list, with one more priority. Original:
/// `Task_AllocAndMarkBusy_00050e` (the part shared with `Task_Alloc_0004AE`
/// starts at `$0004C6`).
pub fn spawn_at(m: &mut impl Memory, t: u32, handler: u32, parent: u32) {
    m.spend(20 + JSR + JSR + 20 + 12 + 16 + 12 + 4 + 12 + 5 * 16 + JSR + RTS);
    reset_block(m, t);
    m.write_u32(t + T::HANDLER, handler);
    m.write_u32(t + T::OWNER, parent);
    let prio = m.read_u8(parent + T::PRIORITY).wrapping_add(1);
    m.write_u8(t + T::PRIORITY, prio);
    let next = m.read_u32(parent + T::NEXT);
    m.write_u32(parent + T::NEXT, t);
    m.write_u32(t + T::PREV, parent);
    m.write_u32(t + T::NEXT, next);
    m.write_u32(next + T::PREV, t);
    init_fields(m, t);
}

/// Like [`spawn_at`], marking the task as fixed. Original:
/// `Task_AllocAndMarkBusy_00050e`.
pub fn spawn_fixed_at(m: &mut impl Memory, t: u32, handler: u32, parent: u32) {
    m.spend(BSR + 16 + RTS);
    spawn_at(m, t, handler, parent);
    let f = m.read_u8(t + T::FLAGS);
    m.write_u8(t + T::FLAGS, f | T::FLAGS_FIXED);
}

/// Creates a task in a free block. Returns the block, or the overflow block if
/// there are none left (and then nothing is created). Original:
/// `Task_Alloc_0004AE`.
pub fn spawn(m: &mut impl Memory, handler: u32, parent: u32) -> u32 {
    let t = m.read_u32(T::FREE_LIST);
    if t == T::NIL {
        m.spend(20 + 6 + BT + 20 + RTS);
        return T::OVERFLOW_BLOCK;
    }
    m.spend(20 + 6 + BN + 32);
    let next = m.read_u32(t + T::NEXT);
    m.write_u32(T::FREE_LIST, next);
    spawn_at(m, t, handler, parent);
    t
}

/// Like [`spawn`], but the child goes behind all the tasks after `parent` with
/// a priority equal to or greater than its own (at the end of its siblings).
/// Returns the block and the task left behind it. Original:
/// `Task_AllocLast_0006FE`.
pub fn spawn_last(m: &mut impl Memory, handler: u32, parent: u32) -> (u32, u32) {
    let t = m.read_u32(T::FREE_LIST);
    if t == T::NIL {
        m.spend(20 + 6 + BT + 20 + RTS);
        return (T::OVERFLOW_BLOCK, handler);
    }
    m.spend(20 + 6 + BN + 32 + 20 + JSR + JSR + 20 + 12 + 16 + 12 + 4 + 12 + 4);
    let next = m.read_u32(t + T::NEXT);
    m.write_u32(T::FREE_LIST, next);
    reset_block(m, t);
    m.write_u32(t + T::HANDLER, handler);
    m.write_u32(t + T::OWNER, parent);
    let prio = m.read_u8(parent + T::PRIORITY).wrapping_add(1);
    m.write_u8(t + T::PRIORITY, prio);
    let mut after = parent;
    loop {
        after = m.read_u32(after + T::NEXT);
        let last = prio > m.read_u8(after + T::PRIORITY);
        m.spend(16 + 12 + if last { BN } else { BT });
        if last {
            break;
        }
    }
    m.spend(20 + 5 * 16 + 20 + JSR + RTS);
    let before = m.read_u32(after + T::PREV);
    m.write_u32(before + T::NEXT, t);
    m.write_u32(t + T::PREV, before);
    m.write_u32(t + T::NEXT, after);
    m.write_u32(after + T::PREV, t);
    init_fields(m, t);
    (t, after)
}

/// Restarts a task in place (keeping priority and links) and marks it as fixed.
/// Original: `$0005FE`.
pub fn reset_in_place(m: &mut impl Memory, t: u32) {
    let prio = m.read_u16(t + T::PRIORITY);
    m.spend(12 + 20 + JSR + JSR + 20 + 12 + 12 + 16 + RTS);
    reset_block(m, t);
    m.write_u16(t + T::PRIORITY, prio);
    m.write_u16(t + T::FLAGS, u16::from(T::FLAGS_FIXED) << 8);
}

/// Removes task `t`: returns its sprite slots, takes it off the list and, if
/// not fixed, returns the block to the pool (a fixed one is left with the empty
/// routine). Returns the previous task, from which whoever is walking the list
/// goes on. Original: `Task_UnlinkAlive_0546`.
pub fn unlink(m: &mut impl Memory, t: u32) -> u32 {
    let fixed = m.read_u8(t + T::FLAGS) & T::FLAGS_FIXED != 0;
    m.spend(12 + 8 + if fixed { BT } else { BN } + JSR);
    super::video::release_task_entries(m, t);
    // Links and `rts`; the free task also goes to the free list.
    m.spend(if fixed { 4 * 16 + 12 + 16 + 16 + 4 + 16 } else { 4 * 16 + 12 + 16 + 32 + 20 + 4 + 16 });
    let prev = m.read_u32(t + T::PREV);
    let next = m.read_u32(t + T::NEXT);
    m.write_u32(prev + T::NEXT, next);
    m.write_u32(next + T::PREV, prev);
    m.write_u32(t + T::LINK, T::NIL);
    if fixed {
        m.write_u32(t + T::HANDLER, routine::IDLE);
        let f = m.read_u8(t + T::FLAGS);
        m.write_u8(t + T::FLAGS, f | T::FLAGS_FIXED);
    } else {
        m.write_u32(t + T::HANDLER, T::NIL);
        let head = m.read_u32(T::FREE_LIST);
        m.write_u32(t + T::NEXT, head);
        m.write_u32(T::FREE_LIST, t);
    }
    prev
}

/// Removes all the tasks hanging from `t` (those after it in the list with more
/// priority). Original: `$0005B6`.
pub fn kill_children(m: &mut impl Memory, t: u32) {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, BRA, BSR, RTS};
    m.spend(20 + 12);
    let prio = m.read_u8(t + T::PRIORITY);
    let mut cur = m.read_u32(t + T::NEXT);
    loop {
        m.spend(16 + 12);
        if prio >= m.read_u8(cur + T::PRIORITY) {
            m.spend(BT);
            break;
        }
        m.spend(BN + 10 + BSR);
        let prev = unlink(m, cur);
        m.spend(8 + BRA);
        cur = m.read_u32(prev + T::NEXT);
    }
    m.spend(20 + RTS);
}

/// Is `t` a task (neither an empty pointer nor an empty task)? Counts both
/// comparisons.
fn is_task(m: &mut impl Memory, t: u32) -> bool {
    for none in [T::NIL, routine::IDLE] {
        m.spend(6);
        if crate::cycles::branch(m, t == none) {
            return false;
        }
    }
    true
}

/// Removes `t`'s children (if it is a task). Original:
/// `Task_ChangeHandler_05DA`.
pub fn kill_children_of(m: &mut impl Memory, t: u32) {
    if is_task(m, t) {
        m.spend(60);
        kill_children(m, t);
    }
    m.spend(16);
}

/// Stops task `t`: removes its children and leaves it empty and as new.
/// Original: `Task_ChangeAndRun_0626`.
pub fn stop(m: &mut impl Memory, t: u32) {
    if !is_task(m, t) {
        m.spend(16);
        return;
    }
    m.spend(108 + 16);
    kill_children(m, t);
    m.write_u32(t + T::HANDLER, routine::IDLE);
    reset_in_place(m, t);
}

/// Boot task: gives a routine to the fixed tasks, restarts the players', links
/// each player with their control task and is left with nothing to do.
/// Original: `TaskSlots_BootInstall_000A7C`.
pub fn boot_install(m: &mut impl Machine) {
    m.spend(844 + 16);
    let me = m.task_register();
    for (t, handler) in T::BOOT_INSTALL {
        spawn_fixed_at(m, t, handler, me);
    }
    for t in T::BOOT_RESET {
        reset_in_place(m, t);
    }
    for k in 0..2 {
        let e = crate::layout::PLAYER_ENTITY[k];
        m.write_u32(e + T::OWNER, crate::layout::input::PLAYER_TASK[k]);
    }
    m.write_u32(me + T::HANDLER, routine::BOOT_DONE);
}

/// Starts the scheduler at the first task. Does not return: execution goes to
/// the task's routine and, when that returns, goes on in [`after_task`].
/// Original: `Scheduler_MainLoop_000656`.
pub fn run(m: &mut impl Machine) -> Flow {
    m.spend(20); // lea
    m.set_task_register(T::ARENA);
    enter_task(m)
}

/// Prepares the task in `a6` (timers, flags) and calls it.
fn enter_task(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    m.spend(20 + 16 + 16);
    m.write_u32(T::CURRENT, t);
    let f3 = m.read_u8(t + T::FLAGS3);
    m.write_u8(t + T::FLAGS3, f3 & T::FLAGS3_KEEP_BEFORE);
    let f4 = m.read_u8(t + T::FLAGS4);
    m.write_u8(t + T::FLAGS4, f4 & T::FLAGS4_KEEP_BEFORE);
    // `tst.b` + `beq`; if not zero, `subq`/`addx` (36 cycles).
    let timer = |m: &mut _, at: u32| {
        let zero = Memory::read_u8(m, at) == 0;
        Memory::spend(m, 12 + if zero { BT } else { BN + 36 });
        dec_to_zero(m, at);
    };
    // The counters leave `d1` at zero (`TIMER_C`'s, only the low byte).
    let clears_d1 = m.read_u8(t + T::TIMER_A) != 0 || m.read_u8(t + T::TIMER_B) != 0;
    timer(m, t + T::TIMER_A);
    if m.read_u8(t + T::FLAGS) & T::FLAGS_MARKED != 0 {
        m.spend(16 + BN + 16);
        inc_u16(m, T::MARKED);
    } else {
        m.spend(16 + BT);
    }
    timer(m, t + T::TIMER_C);
    timer(m, t + T::TIMER_B);
    if clears_d1 {
        m.note_d0_d1(None, Some((0, 0xFFFF)));
    }
    m.spend(12 + 20 + JSR);
    let handler = m.read_u32(t + T::HANDLER);
    let sp = m.stack_pointer();
    m.write_u32(T::SAVED_SP, sp);
    let mut r = m.regs();
    r.a[0] = handler;
    m.set_regs(r);
    Flow::Call { routine: handler, then: routine::SCHEDULER_AFTER_TASK }
}

/// Return from a task: clears its frame flags and goes to the next one.
/// Original: `Scheduler_MainLoop_000656` + `$74` (`$0006CA`).
pub fn after_task(m: &mut impl Machine) -> Flow {
    let t = m.task_register();
    // Four clears (16 each) and the `next_task` part (46).
    m.spend(4 * 16 + 20 + 16 + crate::cycles::BRA);
    let f2 = m.read_u8(t + T::FLAGS2);
    m.write_u8(t + T::FLAGS2, f2 & !T::FLAGS2_FRESH);
    let f3 = m.read_u8(t + T::FLAGS3);
    m.write_u8(t + T::FLAGS3, f3 & T::FLAGS3_KEEP_AFTER);
    let f4 = m.read_u8(t + T::FLAGS4);
    m.write_u8(t + T::FLAGS4, f4 & T::FLAGS4_KEEP_AFTER);
    inc_u16(m, T::RUN_COUNT);
    // The task may have left the stack in any state.
    let sp = m.read_u32(T::SAVED_SP);
    m.set_stack_pointer(sp);
    let next = m.read_u32(t + T::NEXT);
    m.set_task_register(next);
    enter_task(m)
}

/// Routine of a task that does nothing. Original: `Task_IdleRts_000400` (and
/// `$000B90`, the one the boot task leaves).
pub fn idle(m: &mut impl Machine) -> Flow {
    m.spend(RTS);
    Flow::Return
}

/// Fixed task: every frame clears the Slug's byte `FRAME_FLAG_8D`. Original:
/// `JsrPcThunk_029582` → `$02A46C`.
pub fn clear_slug_frame_flag(m: &mut impl Machine) -> Flow {
    m.write_u8(T::SLUG + T::FRAME_FLAG_8D, 0);
    m.spend(JSR + 20 + 12 + RTS + RTS);
    Flow::Return
}

/// Fixed tasks: every frame clear byte `field` of both players' entities.
/// Original: `$032406` → `Player_ClearBoth8D_032ea4` y `$03240C` →
/// `Player_ClearBoth88_032eba`.
pub fn clear_players_frame_flag(m: &mut impl Machine, field: u32) -> Flow {
    for e in crate::layout::PLAYER_ENTITY {
        m.write_u8(e + field, 0);
    }
    m.spend(JSR + 2 * (20 + 12) + RTS + RTS);
    Flow::Return
}

/// The current task (`a6`) removes itself: releases its sprite entries, no
/// longer counts as marked and goes to [`finishing`]. Original: `$000518`.
pub fn finish(m: &mut impl Machine) -> Flow {
    // `jsr Entity_FlushSlotHistory`, `bclr`, `lea`, `move.l a1,(a6)`.
    m.spend(crate::cycles::JSR + 16 + 16 + 12);
    let t = m.task_register();
    super::video::release_task_entries(m, t);
    let f = m.read_u8(t + T::FLAGS);
    m.write_u8(t + T::FLAGS, f & !T::FLAGS_MARKED);
    m.write_u32(t + T::HANDLER, routine::TASK_FINISHING);
    // Goes on in `finishing` (the routine just set).
    Flow::Goto(routine::TASK_FINISHING)
}

/// Routine of a task being removed: while it has children left (the next one in
/// the list has more priority), waits for the next pass; otherwise, it is taken
/// off the list and the scheduler goes on with the next one. Original:
/// `$00052A`.
pub fn finishing(m: &mut impl Machine) -> Flow {
    use crate::cycles::{BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JMP_ABS, JSR};
    let t = m.task_register();
    m.spend(16 + 12 + 12);
    let next = m.read_u32(t + T::NEXT);
    if m.read_u8(t + T::PRIORITY) < m.read_u8(next + T::PRIORITY) {
        m.spend(BT + JMP_ABS);
        return after_task(m);
    }
    m.spend(BN + JSR);
    let prev = unlink(m, t);
    m.spend(JMP_ABS);
    m.set_task_register(prev);
    next_task(m)
}

/// The scheduler goes on with the task behind `a6` (without the clears of
/// [`after_task`]). Original: `$0006E2`.
pub fn next_task(m: &mut impl Machine) -> Flow {
    m.spend(20 + 16 + crate::cycles::BRA);
    let sp = m.read_u32(T::SAVED_SP);
    m.set_stack_pointer(sp);
    let t = m.task_register();
    let next = m.read_u32(t + T::NEXT);
    m.set_task_register(next);
    enter_task(m)
}

/// Task `t` goes to routine `idx` of table `table` (if the entry is not `NIL`).
/// With `limit` (end address of the table) the original adds the offset twice
/// and, if out of range, stops in `trap #15` (here it does nothing). Original:
/// `$000772`.
pub fn goto_by_table(m: &mut impl Memory, t: u32, table: u32, idx: u16, limit: Option<u32>) {
    use crate::cycles::{branch, RTS};
    let off = u32::from(idx.wrapping_mul(4));
    m.spend(16);
    branch(m, limit.is_none());
    let at = match limit {
        None => table.wrapping_add(off as i16 as u32),
        Some(end) => {
            let base = table.wrapping_add(off);
            m.spend(22);
            if !branch(m, (end as i32) > (base as i32)) {
                m.spend(52);
                return;
            }
            base.wrapping_add(off as i16 as u32)
        }
    };
    let h = m.read_u32(at);
    m.spend(24);
    if !branch(m, h == T::NIL) {
        m.spend(6);
        branch(m, false);
        m.spend(12);
        m.write_u32(t + T::HANDLER, h);
    }
    m.spend(RTS);
}

/// Control task of player `p` (0 or 1) if playing. Original:
/// `Player_GetEntity_05e3a2` (C = yes, task in `a0`).
pub fn player_task_if_alive(m: &mut impl Memory, p: u32) -> Option<u32> {
    use crate::cycles::{branch, RTS};
    m.spend(8 + 16 + 10 + 18 + 16);
    let t = m.read_u32(routine::PLAYER_TASKS + (p & 1) * 4);
    let idle = m.read_u8(t + pads::PLAYER_TASK_ALIVE) & 0x80 == 0;
    let mut out = branch(m, idle);
    for inactive in pads::INACTIVE_HANDLERS {
        if out {
            break;
        }
        m.spend(16);
        let handler = m.read_u32(t + T::HANDLER);
        out = branch(m, handler == inactive);
    }
    if out {
        m.spend(4 + 20 + RTS);
        return None;
    }
    m.spend(20 + RTS);
    Some(t)
}

/// If player `p` is playing, the byte the original leaves in `d0`: 0 if `t`
/// (the calling task, not the player!) has bit 0 of `+$6B`, `$FF` if not.
/// Original: `Player_ProbeFlag6B_05e42a` (C = playing).
pub fn player_probe_6b(m: &mut impl Memory, t: u32, p: u32) -> Option<u8> {
    m.spend(JSR);
    if player_task_if_alive(m, p).is_none() {
        m.spend(BT + 20 + RTS);
        return None;
    }
    let set = m.read_u8(t + PROBE_FLAGS) & 1 != 0;
    m.spend(BN + 16 + if set { BN + 14 } else { BT + 4 } + 20 + RTS);
    Some(if set { 0 } else { 0xFF })
}

const PROBE_FLAGS: u32 = 0x6B;

/// Any active player with bit 0 of `t`'s `+$6B`? Original: `$05E3FC` (C).
pub fn any_player_probe_6b(m: &mut impl Memory, t: u32) -> bool {
    use crate::cycles::branch;
    let found = (0..2).any(|p| {
        m.spend(20);
        let r = player_probe_6b(m, t, p);
        if branch(m, r.is_none()) {
            return false;
        }
        m.spend(4);
        branch(m, r == Some(0))
    });
    m.spend(36);
    found
}

/// Is `e` no longer valid as a target (not a player's entity, or that player is
/// not playing)? Original: `Player_IndexFromPtr_05e338` (C).
pub fn player_target_lost(m: &mut impl Memory, t: u32, e: u32) -> bool {
    use crate::cycles::branch;
    let p = crate::layout::PLAYER_ENTITY.iter().position(|&a| a == e);
    m.spend(16);
    if !branch(m, p == Some(0)) {
        m.spend(12);
        if branch(m, p.is_none()) {
            m.spend(36);
            return true;
        }
    }
    m.spend(16);
    let out = player_probe_6b(m, t, p.unwrap_or(1) as u32).is_none();
    branch(m, out);
    m.spend(36);
    out
}

/// Active players (0, 1 or 2). Original: `Players_CountActive_001b1c`.
pub fn count_active_players(m: &mut impl Memory) -> u16 {
    let mut n = 0;
    for (p, cost) in [(0, 30), (1, 20)] {
        m.spend(cost);
        if player_task_if_alive(m, p).is_some() {
            m.spend(BN + 8);
            n += 1;
        } else {
            m.spend(BT);
        }
    }
    m.spend(8 + RTS);
    n
}

/// Original: `Players_StoreActiveCount_001b40`.
pub fn store_active_players(m: &mut impl Memory) -> u16 {
    m.spend(JSR + 16 + RTS);
    let n = count_active_players(m);
    m.write_u8(pads::ACTIVE_PLAYERS, n as u8);
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::TestMachine;

    #[test]
    fn has_children_compares_next_priority() {
        let mut m = TestMachine::default();
        let [t, n] = [0x10_1000, 0x10_1100];
        m.write_u32(t + T::NEXT, n);
        m.write_u8(t + T::PRIORITY, 3);
        m.write_u8(n + T::PRIORITY, 4);
        assert!(has_children(&mut m, t));
        m.write_u8(n + T::PRIORITY, 3);
        assert!(!has_children(&mut m, t));
        m.write_u8(n + T::PRIORITY, 0);
        assert!(!has_children(&mut m, t));
    }

    #[test]
    fn kill_children_frees_descendants_only() {
        let mut m = TestMachine::default();
        m.write_u32(T::FREE_LIST, T::NIL);
        // Circular list: parent(0) -> child(1) -> grandchild(2) -> other(0).
        let [p, c, g, o] = [0x10_1000, 0x10_1100, 0x10_1200, 0x10_1300];
        for (t, prio, next, prev) in [(p, 0, c, o), (c, 1, g, p), (g, 2, o, c), (o, 0, p, g)] {
            m.write_u8(t + T::PRIORITY, prio);
            m.write_u32(t + T::NEXT, next);
            m.write_u32(t + T::PREV, prev);
            m.write_u32(t + T::HANDLER, 0x1234);
        }
        kill_children(&mut m, p);
        assert_eq!(m.read_u32(p + T::NEXT), o);
        assert_eq!(m.read_u32(o + T::PREV), p);
        assert_eq!(m.read_u32(T::FREE_LIST), g);
        assert_eq!(m.read_u32(g + T::NEXT), c);
        assert_eq!(m.read_u32(c + T::HANDLER), T::NIL);
    }

    #[test]
    fn pool_is_linked_and_scheduler_calls_first_task() {
        let mut m = TestMachine::default();
        // Table of fixed tasks: only the last one.
        m.write_u32(T::FIXED_TABLE, T::LAST_FIXED);
        m.write_u32(T::FIXED_TABLE + 4, 0x1234);
        init(&mut m);
        assert_eq!(m.read_u32(T::POOL + T::NEXT), T::POOL + T::SIZE);
        assert_eq!(m.read_u32(T::POOL + (T::POOL_COUNT - 1) * T::SIZE + T::NEXT), T::NIL);
        assert_eq!(m.read_u32(T::LAST_FIXED + T::NEXT), T::ARENA);
        m.write_u32(T::ARENA + T::HANDLER, 0x5678);
        let f = run(&mut m);
        assert_eq!(f, Flow::Call { routine: 0x5678, then: routine::SCHEDULER_AFTER_TASK });
    }
}

/// Does `t` still have children? (the next task has more priority). It is the
/// check repeated by dozens of enemies and objects before being removed.
/// Originals: `ChildRank_CmpByte10_*`, `Entity_CmpDepthToParent_*`,
/// `*_RetGate*`, `*_CmpSlotWithParent_*`… (C = yes).
pub fn has_children(m: &mut impl Memory, t: u32) -> bool {
    let next = m.read_u32(t + T::NEXT);
    m.read_u8(t + T::PRIORITY) < m.read_u8(next + T::PRIORITY)
}

/// Creates a task `handler`, child of the mission's, and marks it. Original:
/// `Spawn_MarkPending_04498E`.
pub fn spawn_marked(m: &mut impl Memory, handler: u32) -> u32 {
    m.spend(14 + 20 + JSR + 16 + 12 + RTS);
    let c = spawn(m, handler, crate::layout::shared::MISSION_TASK);
    let f = m.read_u8(c + T::FLAGS);
    m.write_u8(c + T::FLAGS, f | T::FLAGS_MARKED);
    c
}

/// A random active player (either of them if both are playing). Returns the
/// choice (0 = none, 1 = 1P, 2 = 2P) and their entity. Original:
/// `Players_PickRandomAlive_05e1ea` (C = none).
pub fn pick_random_alive(m: &mut impl Memory) -> (u16, u32) {
    use crate::layout::shared as S;
    m.spend(24);
    let mut k = super::go_arrow::players_mask(m);
    if !crate::cycles::branch(m, k < 3) {
        m.spend(28);
        k = (super::rng::next(m).0 & 1) + 1;
    }
    m.spend(28 + if k == 2 { BN + 20 } else { BT } + 8 + if k == 0 { BT } else { BN } + 20 + RTS);
    (k, S::PLAYERS[usize::from(k == 2)])
}

/// Clears the children of the two fixed tasks in `ARENAS`. Original:
/// `Task_WalkTwoArenas_05DD2A`.
pub fn kill_arena_children(m: &mut impl Memory) {
    m.spend(128);
    for a in T::ARENAS {
        kill_children(m, a);
    }
}

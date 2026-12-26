//! Mission time: the two-digit counter on the fix layer, its countdown (one
//! second every 128 frames, with beeps at the end) and the "TIME UP" notice.
//!
//! Original: `Rank_DelayStart_001b4c` and following, `$047482`, `$047656`,
//! `$079970`, `$02F85A`.

use super::{continue_count, sound, tasks};
use crate::cycles::{taken, branch, BRANCH_NOT_TAKEN as BN, BRANCH_TAKEN as BT, JSR, RTS};
use crate::layout::{bios_ram, pads as P, rank as R, task as T};
use crate::mem::{Flow, Machine, Memory};

/// Initial time by the BIOS difficulty setting. Original: `$079970`.
pub fn start_time(m: &mut impl Memory) -> u16 {
    m.spend(20 + 4 + 12 + 16 + 8 + 14 + 16);
    let k = u32::from(m.read_u8(R::BIOS_SETTING));
    m.read_u16(R::START_TIMES + k * 2)
}

/// Tens and units of `n` (99 at most). Original: `$047656`.
pub fn digits(m: &mut impl Memory, n: u16) -> (u16, u16) {
    let (over, n) = (n > R::MAX, n.min(R::MAX));
    let tens = n / 10;
    m.spend(8 + if over { BN + 4 } else { BT } + 8 + u32::from(tens) * (4 + BN + 14) + 4 + BT + 4 + RTS);
    (tens, n % 10)
}

/// Writes on the fix layer both digits (four characters each: two columns by
/// two rows) with first characters `tens`, `units`.
fn draw_digits(m: &mut impl Memory, tens: u16, units: u16) {
    for (at, ch) in [(R::AT[0], tens), (R::AT[1], units)] {
        let mut a = at;
        let mut c = ch;
        m.spend(4 + 4);
        for k in 0..4 {
            super::hud::put_then(m, a, c, 0);
            // Original order: (0,0) (1,0) (0,1) (1,1).
            if k % 2 == 0 {
                a = a.wrapping_add(R::COLUMN);
                c = c.wrapping_add(1);
                m.spend(8 + 4);
            } else {
                a = a.wrapping_sub(R::COLUMN - 1);
                c = c.wrapping_add(R::ROW_STEP - 1);
                m.spend(if k == 1 { 8 + 8 } else { 8 });
            }
        }
    }
    m.spend(RTS);
}

/// Draws the time; without `show` (`d1` = 0 in the original) draws blanks
/// (final blinking); above 99 draws "∞". In title mode draws nothing. Original:
/// `$047482`.
pub fn draw(m: &mut impl Memory, show: bool) {
    let attract = m.read_u8(bios_ram::USER_MODE) == bios_ram::USER_MODE_ATTRACT;
    m.spend(20);
    if !branch(m, !attract) {
        m.spend(RTS);
        return;
    }
    let time = m.read_u16(R::TIME);
    m.spend(20);
    if !branch(m, time <= R::MAX) {
        draw_digits(m, R::INFINITE.0, R::INFINITE.1);
        return;
    }
    m.spend(8);
    if !branch(m, show) {
        draw_digits(m, R::BLANK, R::BLANK);
        return;
    }
    m.spend(16 + 8 + BT + JSR);
    let (t, u) = digits(m, time);
    let tens = m.read_u16(R::DIGITS + u32::from(t) * 2);
    let units = m.read_u16(R::DIGITS + u32::from(u) * 2);
    m.spend(20 + 8 + 14 + 8 + 14);
    draw_digits(m, tens, units);
}

/// Some player is playing. Original: `$001CAC` (with C at 0).
fn player_starting(m: &mut impl Memory) -> bool {
    m.spend(20 + 8 + 12);
    let any = P::BIOS_PLAYER_STATE.iter().any(|&a| {
        let playing = m.read_u8(a) == P::BIOS_PLAYER_PLAYING;
        m.spend(8);
        branch(m, playing)
    });
    m.spend(20 + RTS);
    any
}

/// Either player has bit 3 of `+$8D`. Original: `$02F85A`.
pub fn player_flag3(m: &mut impl Memory) -> bool {
    let any = R::PLAYER_TASKS.iter().any(|&t| {
        let on = m.read_u8(t + R::PLAYER_FLAGS) & R::PLAYER_FLAG3 != 0;
        m.spend(20 + 16);
        branch(m, on)
    });
    m.spend(20 + RTS);
    any
}

/// Sets the initial time and draws it; waits `START_DELAY` frames. Original:
/// `Rank_DelayStart_001b4c`.
pub fn task(m: &mut impl Machine) -> Flow {
    m.spend(JSR);
    let time = start_time(m);
    m.write_u16(R::TIME, time);
    m.spend(16 + 4 + JSR);
    draw(m, true);
    let t = m.task_register();
    m.write_u16(t + R::DELAY, R::START_DELAY);
    m.write_u32(t + T::HANDLER, R::DELAY_RUN);
    m.spend(12 + 16 + 12 + RTS);
    Flow::Return
}

/// Original: `Rank_DelayTick_001b70`.
pub fn delay(m: &mut impl Machine) -> Flow {
    m.spend(12);
    let t = m.task_register();
    let n = m.read_u16(t + R::DELAY).wrapping_sub(1);
    m.write_u16(t + R::DELAY, n);
    if taken(m, n == 0, 28) {
        m.write_u32(t + T::HANDLER, R::RUN);
    }
    m.spend(16);
    Flow::Return
}

/// Countdown: one second every 128 frames (every 16 at 10 or less, with one
/// beep per second); on reaching 0 creates the "TIME UP" notice and waits for
/// it to end. Original: `Rank_DelayGate_001b80`.
pub fn run(m: &mut impl Machine) -> Flow {
    let done = |m: &mut _| {
        Memory::spend(m, RTS);
        Flow::Return
    };
    m.spend(JSR);
    let starting = player_starting(m);
    if branch(m, !starting) {
        return done(m);
    }
    let loaded = m.read_u8(R::SCENE_LOADED) != 0;
    m.spend(16);
    if branch(m, !loaded) {
        return done(m);
    }
    m.spend(JSR);
    let flag = player_flag3(m);
    if branch(m, flag) {
        return done(m);
    }
    let paused = m.read_u8(R::SCRIPTED_PAUSE) != 0;
    m.spend(16);
    if branch(m, paused) {
        return done(m);
    }
    let mut show = true;
    let frame = m.read_u8(R::FRAME);
    let time = m.read_u16(R::TIME);
    m.spend(4 + 16 + 20);
    if !branch(m, time as i16 > R::HURRY as i16) {
        m.spend(4 + 8 + 8);
        if !branch(m, frame & R::HURRY_MASK != R::HURRY_MASK) {
            m.spend(20 + 4 + JSR);
            sound::play(m, R::SOUND_TICK);
            m.spend(20 + 4);
            show = false;
        }
    }
    let time = m.read_u16(R::TIME);
    m.spend(20);
    if !branch(m, time >= R::COUNTING_BELOW) {
        m.spend(4 + 8);
        if branch(m, frame & 0xF != 0) {
            return done(m);
        }
        m.spend(8);
        if !branch(m, frame & 0x7F != 0) {
            m.write_u16(R::TIME, time.wrapping_sub(1));
            m.spend(16);
        }
    }
    let left = m.read_u16(R::TIME) as i16;
    m.spend(16);
    if !branch(m, left > 0) {
        let t = m.task_register();
        m.write_u8(t + R::WAITING, 0xFF);
        m.spend(12 + 20 + JSR);
        tasks::spawn(m, R::TIME_UP, t);
        m.write_u16(R::TIME, 0);
        show = false;
        m.write_u32(t + T::HANDLER, R::WAIT_RUN);
        m.spend(16 + 4 + 16 + 12);
    }
    m.spend(JSR);
    draw(m, show);
    done(m)
}

/// Waits for the notice to end and starts over. Original:
/// `Timer_WaitFlag21_001c34`.
pub fn wait(m: &mut impl Machine) -> Flow {
    m.spend(12);
    let t = m.task_register();
    let over = m.read_u8(t + R::WAITING) == 0;
    if taken(m, over, 28) {
        m.write_u32(t + T::HANDLER, R::TASK);
    }
    m.spend(16);
    Flow::Return
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_cap_at_99() {
        let m = &mut crate::mem::TestRam::default();
        assert_eq!(digits(m, 57), (5, 7));
        assert_eq!(digits(m, 200), (9, 9));
        assert_eq!(digits(m, 0), (0, 0));
    }
}

/// End of the automatic demo: stores its mark (`+$98`, at most `BEST_MAX`) if
/// it beats the best one, and ends. Original: `AutoDemo_RecordBest_07926c`.
pub fn record_best(m: &mut impl Machine) -> Flow {
    m.spend(28);
    use crate::layout::shared as S;
    let t = m.task_register();
    let v = u16::from(m.read_u8(t + S::SCORE));
    taken(m, v > S::BEST_MAX, 4);
    let v = v.min(S::BEST_MAX);
    m.spend(16 + 8);
    let best = (v as i16) > (m.read_u16(S::BEST) as i16);
    if taken(m, best, 16) {
        m.write_u16(S::BEST, v);
    }
    let mut r = m.regs();
    r.d[0] = (r.d[0] & 0xFFFF_0000) | u32::from(v);
    m.set_regs(r);
    tasks::finish(m)
}

/// "TIME UP" notice. Original: `TimeUp_Banner_Task_046a48`.
pub fn time_up(m: &mut impl Machine) -> Flow {
    m.spend(56);
    let t = m.task_register();
    m.write_u16(t + R::TIME_UP_TIMER, R::TIME_UP_SHOW);
    continue_count::big_text(m, R::TIME_UP_AT, R::TIME_UP_TEXT, R::TIME_UP_PAL);
    m.spend(28);
    m.write_u32(t + T::HANDLER, R::TIME_UP_LOOP);
    time_up_loop(m)
}

/// Original: `TimeUp_Banner_Task_046a48+$1E`.
pub fn time_up_loop(m: &mut impl Machine) -> Flow {
    m.spend(28);
    let t = m.task_register();
    let n = m.read_u16(t + R::TIME_UP_TIMER).wrapping_sub(1);
    m.write_u16(t + R::TIME_UP_TIMER, n);
    if branch(m, n as i16 > 0) {
        m.spend(16);
        return Flow::Return;
    }
    m.spend(44);
    continue_count::big_text(m, R::TIME_UP_AT, R::TIME_UP_CLEAR, R::TIME_UP_PAL);
    m.spend(36);
    let owner = m.read_u32(t + T::OWNER);
    m.write_u8(owner + R::WAITING, 0);
    tasks::finish(m)
}

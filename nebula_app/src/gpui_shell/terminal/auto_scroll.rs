//! 本地中键自动滚动的纯模型；手势归属、帧调度和滚动边界由 UI 管理。

use std::time::{Duration, Instant};

const DEADZONE: f64 = 12.0;
const MAX_TICK: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    Pressed,
    Held,
    Latched,
}

/// 只输出与 Scroll::Delta 同向的整数行，不生成任何 PTY 输入。
#[derive(Debug, Default)]
pub(crate) struct AutoScrollState {
    phase: Phase,
    origin: (f32, f32),
    pointer: (f32, f32),
    rows_per_second: f64,
    remainder: f64,
    last_tick: Option<Instant>,
    edge_paused: bool,
}

impl AutoScrollState {
    /// 已激活时再次按下表示退出，而不是把原点悄悄搬到新位置。
    /// 非有限坐标会取消当前状态并返回 false。
    pub(crate) fn press(&mut self, x: f32, y: f32, now: Instant) -> bool {
        if !x.is_finite() || !y.is_finite() {
            self.cancel();
            return false;
        }
        if self.cancel() {
            return true;
        }
        self.phase = Phase::Pressed;
        self.origin = (x, y);
        self.pointer = (x, y);
        self.last_tick = Some(now);
        true
    }

    pub(crate) fn move_pointer(&mut self, x: f32, y: f32) {
        if !x.is_finite() || !y.is_finite() {
            self.cancel();
            return;
        }
        if !self.active() || self.pointer == (x, y) {
            return;
        }
        let was_ticking = self.needs_tick();
        self.pointer = (x, y);
        // 先扩到 f64 再相减，避免两个有限 f32 极值相减溢出。
        let dx = f64::from(x) - f64::from(self.origin.0);
        let dy = f64::from(y) - f64::from(self.origin.1);
        if self.phase == Phase::Pressed && dx.hypot(dy) > DEADZONE {
            self.phase = Phase::Held;
        }
        let speed = if dy.abs() <= DEADZONE {
            0.0
        } else {
            -dy.signum() * (8.0 * ((dy.abs() - DEADZONE) / 16.0).powf(1.5)).min(1200.0)
        };
        // 换向或回到死区时不让旧方向的小数余量抵消下一次滚动。
        if speed.signum() != self.rows_per_second.signum() || speed == 0.0 {
            self.remainder = 0.0;
        }
        self.rows_per_second = speed;
        self.edge_paused = false;
        if !was_ticking || !self.needs_tick() {
            // 无事件时间戳可用：唤醒后的首帧只建立基准，不补算休眠时间。
            self.last_tick = None;
        }
    }

    /// 返回本次释放是否属于本模型的按下；锁定后重复释放不会退出。
    pub(crate) fn release(&mut self) -> bool {
        match self.phase {
            Phase::Pressed => {
                self.phase = Phase::Latched;
                true
            },
            Phase::Held => self.cancel(),
            Phase::Idle | Phase::Latched => false,
        }
    }

    pub(crate) fn cancel(&mut self) -> bool {
        let was_active = self.active();
        *self = Self::default();
        was_active
    }

    /// 正值向上，负值向下；卡顿最多补算 50ms，余下时间直接丢弃。
    pub(crate) fn tick(&mut self, now: Instant) -> i32 {
        if !self.needs_tick() {
            self.last_tick = None;
            return 0;
        }
        let Some(previous) = self.last_tick else {
            self.last_tick = Some(now);
            return 0;
        };
        // 忽略乱序时钟，不倒退基准，以免后续再次积分同一时间段。
        let Some(elapsed) = now.checked_duration_since(previous) else {
            return 0;
        };
        self.last_tick = Some(now);
        self.remainder += self.rows_per_second * elapsed.min(MAX_TICK).as_secs_f64();
        let rows = self.remainder.trunc() as i32;
        self.remainder -= f64::from(rows);
        rows
    }

    pub(crate) fn active(&self) -> bool {
        self.phase != Phase::Idle
    }

    /// UI 仅在 true 时安排下一帧，死区和边界不需要常驻定时器。
    pub(crate) fn needs_tick(&self) -> bool {
        self.active() && !self.edge_paused && self.rows_per_second != 0.0
    }

    pub(crate) fn origin(&self) -> Option<(f32, f32)> {
        self.active().then_some(self.origin)
    }

    /// UI 确认到达滚动边界后调用；丢弃未实际滚出的余量。
    pub(crate) fn pause_at_edge(&mut self) {
        if self.active() {
            self.edge_paused = true;
            self.remainder = 0.0;
            self.last_tick = None;
        }
    }

    /// 内容变化可能使边界可滚动时调用；不要每帧无条件调用。
    pub(crate) fn resume(&mut self, now: Instant) {
        if self.active() && self.edge_paused {
            self.edge_paused = false;
            self.last_tick = Some(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moving(y: f32, now: Instant) -> AutoScrollState {
        let mut state = AutoScrollState::default();
        assert!(state.press(0.0, 0.0, now));
        // 锁定后移动才能在松开按钮后继续滚动。
        assert!(state.release());
        state.move_pointer(0.0, y);
        assert_eq!(state.tick(now), 0);
        state
    }

    #[test]
    fn upwards_is_positive_and_downwards_is_negative() {
        let now = Instant::now();
        for (y, expected) in [(-76.0, 3), (76.0, -3)] {
            let mut state = moving(y, now);
            assert_eq!(state.tick(now + Duration::from_millis(50)), expected);
        }
    }

    #[test]
    fn deadzone_includes_boundary_and_needs_no_ticks() {
        let now = Instant::now();
        for y in [-12.0, -1.0, 0.0, 1.0, 12.0] {
            let mut state = moving(y, now);
            assert!(state.active());
            assert!(!state.needs_tick());
            assert_eq!(state.tick(now + Duration::from_secs(5)), 0);
        }
        let mut state = moving(12.001, now);
        assert!(state.needs_tick());
        state.move_pointer(0.0, 12.0);
        assert!(!state.needs_tick());
    }

    #[test]
    fn short_press_latches_but_crossing_threshold_exits_on_release() {
        let now = Instant::now();
        let mut state = AutoScrollState::default();
        state.press(10.0, 20.0, now);
        state.move_pointer(22.0, 20.0);
        assert!(state.release());
        assert_eq!(state.phase, Phase::Latched);
        assert_eq!(state.origin(), Some((10.0, 20.0)));
        assert!(!state.release());
        state.cancel();
        state.press(10.0, 20.0, now);
        state.move_pointer(23.0, 20.0);
        state.move_pointer(10.0, 20.0);
        assert_eq!(state.phase, Phase::Held);
        assert!(state.release());
        assert!(!state.active());
        assert_eq!(state.origin(), None);
    }

    #[test]
    fn equal_elapsed_time_at_60_and_120_hz_has_equal_distance() {
        let now = Instant::now();
        let distance = |hz: u64, y| {
            let mut state = moving(y, now);
            (1..=hz * 3)
                .map(|frame| {
                    // 从共同原点计算帧时间，避免整纳秒截断累计出不同总时长。
                    state.tick(now + Duration::from_secs_f64(frame as f64 / hz as f64))
                })
                .sum::<i32>()
        };
        for y in [-120.0, -28.0, 28.0, 120.0] {
            assert!((distance(60, y) - distance(120, y)).abs() <= 1);
        }
    }

    #[test]
    fn redundant_pointer_events_do_not_accelerate() {
        let now = Instant::now();
        let mut quiet = moving(-76.0, now);
        let mut noisy = moving(-76.0, now);
        for frame in 1..=60 {
            for _ in 0..100 {
                noisy.move_pointer(0.0, -76.0);
            }
            let time = now + Duration::from_millis(frame * 16);
            assert_eq!(quiet.tick(time), noisy.tick(time));
        }
    }

    #[test]
    fn stalls_are_clamped_and_duplicate_or_older_ticks_add_nothing() {
        let now = Instant::now();
        let mut state = moving(-100_000.0, now);
        let later = now + Duration::from_secs(30);
        assert_eq!(state.tick(later), 60);
        assert_eq!(state.tick(later), 0);
        assert_eq!(state.tick(now), 0);
        assert_eq!(state.tick(later + Duration::from_millis(10)), 12);
    }

    #[test]
    fn fractional_rows_accumulate_and_cancel_clears_them() {
        let now = Instant::now();
        let mut state = moving(-28.0, now);
        assert_eq!(state.tick(now + Duration::from_millis(50)), 0);
        assert_eq!(state.tick(now + Duration::from_millis(100)), 0);
        assert_eq!(state.tick(now + Duration::from_millis(150)), 1);
        assert!(state.remainder > 0.0);
        assert!(state.cancel());
        assert_eq!(state.remainder, 0.0);
        assert!(!state.cancel());
        state.press(0.0, 0.0, now);
        state.move_pointer(0.0, -28.0);
        state.tick(now);
        assert_eq!(state.tick(now + Duration::from_millis(100)), 0);
    }

    #[test]
    fn edge_pauses_until_pointer_changes_or_content_resumes() {
        let now = Instant::now();
        let mut state = moving(-100_000.0, now);
        state.pause_at_edge();
        assert!(state.active());
        assert!(!state.needs_tick());
        state.move_pointer(0.0, -100_000.0);
        assert!(!state.needs_tick());
        let later = now + Duration::from_secs(100);
        assert_eq!(state.tick(later), 0);
        state.move_pointer(1.0, -100_000.0);
        assert!(state.needs_tick());
        assert_eq!(state.tick(later), 0);
        assert_eq!(state.tick(later + Duration::from_millis(10)), 12);
        state.pause_at_edge();
        state.resume(later + Duration::from_secs(100));
        assert!(state.needs_tick());
        assert_eq!(state.tick(later + Duration::from_secs(100)), 0);
        assert_eq!(state.tick(later + Duration::from_millis(100_010)), 12);
    }

    #[test]
    fn deadzone_wakeup_does_not_integrate_sleep_time() {
        let now = Instant::now();
        let mut state = moving(-100_000.0, now);
        state.move_pointer(0.0, 0.0);
        assert!(!state.needs_tick());
        state.move_pointer(0.0, -100_000.0);
        let later = now + Duration::from_secs(500);
        assert_eq!(state.tick(later), 0);
        assert_eq!(state.tick(later + Duration::from_millis(10)), 12);
    }

    #[test]
    fn reversing_direction_discards_old_fractional_rows() {
        let now = Instant::now();
        let mut state = moving(-28.0, now);
        state.tick(now + Duration::from_millis(50));
        assert!(state.remainder > 0.0);
        state.move_pointer(0.0, 28.0);
        assert_eq!(state.remainder, 0.0);
        assert_eq!(state.tick(now + Duration::from_millis(100)), 0);
        assert!(state.remainder < 0.0);
    }

    #[test]
    fn nonfinite_coordinates_cancel_without_poisoning_next_gesture() {
        let now = Instant::now();
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for (x, y) in [(bad, 0.0), (0.0, bad)] {
                let mut state = moving(-28.0, now);
                state.move_pointer(x, y);
                assert!(!state.active());
                assert!(!state.needs_tick());
                assert_eq!(state.tick(now), 0);
                assert!(!state.press(x, y, now));
                assert!(state.press(0.0, 0.0, now));
                assert_eq!(state.origin(), Some((0.0, 0.0)));
            }
        }
    }

    #[test]
    fn finite_extremes_still_produce_bounded_velocity() {
        let now = Instant::now();
        let mut state = AutoScrollState::default();
        state.press(f32::MAX, f32::MAX, now);
        state.move_pointer(-f32::MAX, -f32::MAX);
        assert!(state.needs_tick());
        state.tick(now);
        assert_eq!(state.tick(now + Duration::from_millis(50)), 60);
    }

    #[test]
    fn repeated_press_cancel_and_inactive_resume_leave_no_state() {
        let now = Instant::now();
        let mut state = AutoScrollState::default();
        for _ in 0..100 {
            assert!(state.press(1.0, 2.0, now));
            assert!(state.press(3.0, 4.0, now));
            assert!(!state.active());
            assert!(!state.cancel());
            state.pause_at_edge();
            state.resume(now);
            assert!(!state.needs_tick());
            assert!(!state.release());
            assert_eq!(state.tick(now), 0);
            assert_eq!(state.origin(), None);
        }
    }
}

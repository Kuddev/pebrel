//! Deadline for the window's shared, visible activity badges. Independent of
//! terminal output, input, cursor, and user-requested animation frames.
use std::time::{Duration, Instant};

pub(super) const FRAME_INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 60);
// Software compositors must rasterize and present the window on the CPU even
// for a tiny running badge. Keep the same one-second rotation at fewer samples.
const SOFTWARE_FRAME_INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 12);
// Request vsync before the deadline: waiting a full interval after presentation
// can miss the next 60 Hz refresh and accidentally produce a 30 Hz animation.
const FRAME_LEAD: Duration = Duration::from_millis(2);

pub(super) struct FrameCadence {
    interval: Duration,
    deadline: Option<Instant>,
}

impl Default for FrameCadence {
    fn default() -> Self {
        Self::for_renderer(false)
    }
}

impl FrameCadence {
    pub(super) fn for_renderer(software: bool) -> Self {
        let interval = if software { SOFTWARE_FRAME_INTERVAL } else { FRAME_INTERVAL };
        Self { interval, deadline: None }
    }

    pub(super) fn reset(&mut self) {
        self.deadline = None;
    }

    pub(super) fn delay(&mut self, now: Instant) -> Duration {
        let deadline = *self.deadline.get_or_insert(now + self.interval);
        deadline.saturating_duration_since(now + FRAME_LEAD)
    }

    pub(super) fn presented(&mut self, now: Instant) {
        // Keep the original cadence through late frames without replaying
        // missed deadlines or resetting the schedule from every repaint.
        let deadline = self.deadline.unwrap_or(now);
        let elapsed = (now + FRAME_LEAD).saturating_duration_since(deadline);
        let remainder =
            Duration::from_nanos((elapsed.as_nanos() % self.interval.as_nanos()) as u64);
        self.deadline = Some(now + FRAME_LEAD + self.interval - remainder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sixty_hz_refresh_is_requested_before_each_vsync() {
        let start = Instant::now();
        let mut cadence = FrameCadence::default();
        for frame in 0..600 {
            let now = start + FRAME_INTERVAL * frame;
            assert_eq!(cadence.delay(now), FRAME_INTERVAL - FRAME_LEAD);
            cadence.presented(now + FRAME_INTERVAL);
        }
    }

    #[test]
    fn paint_time_and_timer_jitter_do_not_shift_the_deadline() {
        let start = Instant::now();
        let mut cadence = FrameCadence::default();
        cadence.delay(start);
        cadence.presented(start + FRAME_INTERVAL + Duration::from_millis(1));
        let after_paint = start + FRAME_INTERVAL + Duration::from_millis(4);
        assert_eq!(cadence.delay(after_paint), FRAME_INTERVAL - Duration::from_millis(6));
    }

    #[test]
    fn slow_frame_skips_missed_deadlines() {
        let start = Instant::now();
        let mut cadence = FrameCadence::default();
        cadence.delay(start);
        let late = start + FRAME_INTERVAL * 30;
        cadence.presented(late);
        assert_eq!(cadence.delay(late), FRAME_INTERVAL - FRAME_LEAD);
    }

    #[test]
    fn unrelated_paints_share_the_original_deadline() {
        let start = Instant::now();
        let mut cadence = FrameCadence::default();
        let first = cadence.delay(start);
        assert_eq!(
            cadence.delay(start + Duration::from_millis(5)),
            first - Duration::from_millis(5)
        );
    }

    #[test]
    fn software_rendering_preserves_its_budget_across_hidden_and_late_frames() {
        let start = Instant::now();
        let mut clock = FrameCadence::for_renderer(true);
        let interval = SOFTWARE_FRAME_INTERVAL;
        assert_eq!(clock.delay(start), interval - FRAME_LEAD);
        clock.presented(start + interval * 20);
        assert_eq!(clock.delay(start + interval * 20), interval - FRAME_LEAD);
        clock.reset();
        assert_eq!(clock.delay(start + Duration::from_secs(30)), interval - FRAME_LEAD);
    }

    #[test]
    fn software_spinner_wakes_at_twelve_hz_independent_of_refresh_rate() {
        let start = Instant::now();
        for hz in [60_u64, 90, 120, 144, 165, 240] {
            let mut clock = FrameCadence::for_renderer(true);
            let mut frames = 0;
            for tick in 1..=hz * 10 {
                let before = start + Duration::from_nanos((tick - 1) * 1_000_000_000 / hz);
                let now = start + Duration::from_nanos(tick * 1_000_000_000 / hz);
                // Even an unrelated paint on every display tick cannot pull a deadline forward.
                if before + clock.delay(before) <= now {
                    frames += 1;
                    clock.presented(now);
                }
            }
            assert_eq!(frames, 120, "{hz} Hz display");
        }
    }

    #[test]
    fn high_refresh_displays_keep_sixty_updates_per_second() {
        let start = Instant::now();
        for hz in [90_u64, 120, 144, 165, 240] {
            let refresh = Duration::from_nanos(1_000_000_000 / hz);
            let mut cadence = FrameCadence::default();
            let mut requested_at = start + cadence.delay(start);
            let mut frames = 0;
            for tick in 1..=hz * 10 {
                let now = start + refresh * tick as u32;
                if now >= requested_at {
                    frames += 1;
                    cadence.presented(now);
                    requested_at = now + cadence.delay(now);
                }
            }
            assert!((599..=601).contains(&frames), "{hz} Hz display rendered {frames} updates");
        }
    }
}

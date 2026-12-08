//! Font zoom owns a scroll gesture only when Ctrl was held at its start.

use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct WheelZoom {
    last_event: Option<Instant>,
    owns_gesture: bool,
    remainder: f32,
}

impl WheelZoom {
    // Windows wheel messages have no start/end markers. An idle interval
    // separates gestures; an uninterrupted tail keeps its original owner.
    const IDLE: Duration = Duration::from_millis(250);

    pub(super) fn observe(
        &mut self,
        delta: f32,
        control: bool,
        started: bool,
        cancelled: bool,
        now: Instant,
    ) -> f32 {
        if cancelled || !delta.is_finite() {
            *self = Self::default();
            return 0.0;
        }
        if started || self.last_event.is_none_or(|last| now.duration_since(last) >= Self::IDLE) {
            self.owns_gesture = control;
            self.remainder = 0.0;
        }
        self.last_event = Some(now);
        if !control {
            self.owns_gesture = false;
            self.remainder = 0.0;
        }
        if !self.owns_gesture {
            return 0.0;
        }
        self.remainder += delta;
        let whole = self.remainder.trunc();
        self.remainder -= whole;
        // Preserve one step for a conventional wheel event reporting several
        // lines. Tiny events contribute only their actual fractional distance.
        whole.clamp(-1.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiny_scroll_events_do_not_become_whole_font_steps() {
        let mut zoom = WheelZoom::default();
        let now = Instant::now();
        let mut size = 15.0;
        for index in 0..11 {
            size += zoom.observe(-0.01, true, false, false, now + Duration::from_millis(index));
        }
        assert_eq!(size, 15.0);
        assert_eq!(zoom.observe(-1.0, true, true, false, now), -1.0);
        assert_eq!(zoom.observe(3.0, true, true, false, now), 1.0);
    }

    #[test]
    fn ordinary_scroll_tail_cannot_become_zoom_when_control_is_pressed() {
        let mut zoom = WheelZoom::default();
        let now = Instant::now();
        assert_eq!(zoom.observe(-3.0, false, false, false, now), 0.0);
        for index in 1..40 {
            assert_eq!(
                zoom.observe(-3.0, true, false, false, now + Duration::from_millis(index * 10)),
                0.0
            );
        }
        assert_eq!(zoom.observe(-3.0, true, false, false, now + Duration::from_secs(1)), -1.0);
    }

    #[test]
    fn explicit_start_and_control_release_reset_fractional_zoom() {
        let mut zoom = WheelZoom::default();
        let now = Instant::now();
        assert_eq!(zoom.observe(-0.75, true, true, false, now), 0.0);
        assert_eq!(zoom.observe(0.0, false, false, false, now), 0.0);
        assert_eq!(zoom.observe(-3.0, true, false, false, now), 0.0);
        assert_eq!(zoom.observe(-0.5, true, true, false, now), 0.0);
        assert_eq!(zoom.observe(-0.5, true, false, false, now), -1.0);
        assert_eq!(zoom.observe(-3.0, true, false, true, now), 0.0);
        assert_eq!(zoom.observe(f32::NAN, true, true, false, now), 0.0);
    }
}

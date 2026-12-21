//! Keep control pressed during an existing scroll from turning its tail into zoom.
use gpui::TouchPhase;
use std::time::{Duration, Instant};

/// Wheels on Windows/X11/Wayland can report only `Moved`. Count a quiet gap,
/// not a fixed timeout from the first event: momentum can last several seconds.
const WHEEL_GAP: Duration = Duration::from_millis(180);

#[derive(Default)]
pub(super) struct WheelZoom {
    last_scroll: Option<Instant>,
}

impl WheelZoom {
    /// A new explicit gesture wins immediately, even within the quiet gap.
    /// Some trackpads send Ended (zero delta), then momentum as more Moved events.
    pub(super) fn suppress_tail(&mut self, phase: TouchPhase, ctrl: bool, now: Instant) -> bool {
        match phase {
            TouchPhase::Started => {
                self.last_scroll = (!ctrl).then_some(now);
                false
            },
            TouchPhase::Ended | TouchPhase::Cancelled => {
                self.last_scroll = Some(now);
                ctrl || phase == TouchPhase::Cancelled
            },
            TouchPhase::Moved => {
                let continuing = self
                    .last_scroll
                    .is_some_and(|last| now.saturating_duration_since(last) < WHEEL_GAP);
                self.last_scroll = (!ctrl || continuing).then_some(now);
                ctrl && continuing
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TouchPhase::*;

    #[test]
    fn moved_only_scroll_never_turns_into_zoom_mid_burst() {
        let mut gate = WheelZoom::default();
        let mut now = Instant::now();
        assert!(!gate.suppress_tail(Moved, false, now));
        for _ in 0..120 {
            now += Duration::from_millis(16);
            assert!(gate.suppress_tail(Moved, true, now));
        }
        now += WHEEL_GAP;
        assert!(!gate.suppress_tail(Moved, true, now));
        assert!(!gate.suppress_tail(Moved, true, now + Duration::from_millis(10)));
    }

    #[test]
    fn explicit_start_overrides_a_scroll_tail_but_termination_cannot_zoom() {
        let mut gate = WheelZoom::default();
        let now = Instant::now();
        assert!(!gate.suppress_tail(Started, false, now));
        assert!(gate.suppress_tail(Moved, true, now));
        assert!(gate.suppress_tail(Ended, true, now));
        assert!(gate.suppress_tail(Moved, true, now));
        assert!(!gate.suppress_tail(Started, true, now));
        assert!(!gate.suppress_tail(Moved, true, now));
        assert!(gate.suppress_tail(Cancelled, true, now));
        assert!(!gate.suppress_tail(Moved, false, now));
    }
}

//! Observe the origin of a physical gesture without becoming another scroll
//! consumer. The tab list alone decides whether to take a step in bubble phase.
use gpui::{
    Bounds, DispatchPhase, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    ScrollDelta, ScrollWheelEvent, TouchPhase, Window,
};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

// Some backends only emit Moved; macOS can send it again for inertia after Ended.
const QUIET: Duration = Duration::from_millis(180);
const SPEED: f32 = 0.8;

#[derive(Default)]
pub(in crate::gpui_shell::workspace) struct TabWheel {
    held_outside: Cell<Option<MouseButton>>,
    last: Cell<Option<Instant>>,
    outside: Cell<bool>,
    direction: Cell<i32>,
    remainder: Cell<f32>,
}

impl TabWheel {
    pub(in crate::gpui_shell::workspace) fn reset(&self) {
        self.held_outside.set(None);
        self.last.set(None);
        self.outside.set(false);
        self.reset_steps();
    }

    pub(super) fn reset_steps(&self) {
        self.direction.set(0);
        self.remainder.set(0.0);
    }

    pub(super) fn listen(self: &Rc<Self>, bounds: Bounds<Pixels>, window: &mut Window) {
        let wheel = self.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, _, _| {
            if phase == DispatchPhase::Capture {
                wheel.reset();
                if !bounds.contains(&event.position) {
                    wheel.held_outside.set(Some(event.button));
                }
            }
        });
        let wheel = self.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, _| {
            if phase == DispatchPhase::Capture && wheel.held_outside.get() == Some(event.button) {
                wheel.reset();
            }
        });
        let wheel = self.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, _| {
            if phase == DispatchPhase::Capture
                && event.pressed_button.is_none()
                && wheel.held_outside.get().is_some()
            {
                wheel.reset(); // release outside the window
            }
        });
        let wheel = self.clone();
        window.on_mouse_event(move |event: &ScrollWheelEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture {
                wheel.observe(
                    event.touch_phase,
                    bounds.contains(&event.position),
                    cx.background_executor().now(),
                );
            }
        });
    }

    fn observe(&self, phase: TouchPhase, inside: bool, now: Instant) {
        if phase == TouchPhase::Cancelled {
            self.reset();
            return;
        }
        let fresh = phase == TouchPhase::Started
            || self.last.get().is_none_or(|last| now.saturating_duration_since(last) >= QUIET);
        if fresh {
            self.outside.set(!inside || self.held_outside.get().is_some());
            self.reset_steps();
        }
        self.last.set(Some(now));
    }

    pub(super) fn step(&self, event: &ScrollWheelEvent, pitch: f32) -> i32 {
        if self.outside.get()
            || self.held_outside.get().is_some()
            || event.touch_phase == TouchPhase::Cancelled
        {
            return 0;
        }
        let (delta, discrete) = match event.delta {
            ScrollDelta::Pixels(p) => (f32::from(p.y) / pitch, false),
            ScrollDelta::Lines(p) => (p.y, true),
        };
        if !delta.is_finite() || delta == 0.0 {
            return 0;
        }
        let direction = super::wheel_rows(delta);
        if self.direction.replace(direction) != direction {
            // Respond to an isolated wheel notch immediately. Continuous input
            // advances four rows per five notches, independent of OS line count.
            self.remainder.set(if discrete && delta.abs() >= 1.0 { 0.5 } else { 0.0 });
        }
        let distance = if discrete { delta.abs().min(1.0) } else { delta.abs() };
        let amount = self.remainder.get() + distance * SPEED;
        self.remainder.set(amount.fract());
        // Keep the existing one-row cap even for accelerated wheel reports.
        direction * i32::from(amount >= 1.0)
    }
}

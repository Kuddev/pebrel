//! Windows promotes the primary finger to a left mouse stream. Only the
//! synchronous down callback can reliably query the source of that stream.
mod gesture;

use super::*;
use gesture::Gesture;
use std::time::Duration;

pub(super) const HOLD: Duration = Duration::from_millis(500);

#[cfg(all(test, feature = "gpui-test-support"))]
pub(super) struct TestTouch;

#[cfg(all(test, feature = "gpui-test-support"))]
impl gpui::Global for TestTouch {}

pub(super) struct Contact {
    down: MouseDownEvent,
    gesture: Gesture,
    remainder: f32,
    hold: Option<gpui::Task<()>>,
}

impl TerminalView {
    pub(in crate::gpui_shell) fn drag_to_scroll(&self) -> bool {
        self.drag_to_scroll
    }

    pub(in crate::gpui_shell) fn set_drag_to_scroll(&mut self, enabled: bool) {
        if self.drag_to_scroll != enabled {
            self.cancel_pointer_gesture();
            self.drag_to_scroll = enabled;
        }
    }

    pub(super) fn touch_press(&self, event: &MouseDownEvent, _cx: &App) -> bool {
        // Only an explicit opt-in changes unmarked left drags. Modified clicks
        // retain link and selection behaviour even in a remote session.
        if self.drag_to_scroll && event.modifiers == gpui::Modifiers::default() {
            return true;
        }
        #[cfg(all(test, feature = "gpui-test-support"))]
        if _cx.try_global::<TestTouch>().is_some() {
            return true;
        }
        crate::platform::pointer::promoted_touch()
    }

    pub(super) fn defer_touch(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Suppress track_focus and any parent pane's mouse-down action.
        window.prevent_default();
        cx.stop_propagation();
        // The first press outside the completion list only dismisses it.
        if suggest::popup_dismiss(&mut self.suggest) {
            self.completion_viewport.clear();
            cx.notify();
            return;
        }
        let timer = cx.background_executor().timer(HOLD);
        let hold = cx.spawn_in(window, async move |this, cx| {
            timer.await;
            let _ = this.update_in(cx, |view, window, cx| {
                let Some(contact) = view.touch.as_mut() else { return };
                if !window.is_window_active()
                    || suggest::popup_active(&view.suggest)
                    || !contact.gesture.hold()
                {
                    return;
                }
                // A hold selects text locally, even over a mouse-reporting TUI.
                let down = MouseDownEvent {
                    click_count: 2,
                    modifiers: Default::default(),
                    ..contact.down.clone()
                };
                window.focus(&view.focus_handle, cx);
                cx.emit(TerminalViewEvent::FocusRequested);
                view.begin_selection(&down, window, cx);
            });
        });
        self.touch = Some(Contact {
            down: event.clone(),
            gesture: Gesture::default(),
            remainder: 0.0,
            hold: Some(hold),
        });
    }

    pub(super) fn cancel_touch(&mut self) -> bool {
        if self.touch.is_none() {
            return false;
        }
        self.cancel_pointer_gesture();
        true
    }

    pub(in crate::gpui_shell::terminal) fn move_touch(
        &mut self,
        event: &MouseMoveEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(contact) = &self.touch else { return false };
        if event.pressed_button != Some(MouseButton::Left) {
            return self.cancel_touch();
        }
        if contact.gesture == Gesture::Selecting {
            // Hand the drag to the ordinary selection and auto-scroll handlers.
            return false;
        }
        self.advance_touch(event.position, cx);
        true
    }

    fn advance_touch(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(contact) = self.touch.as_mut() else { return };
        let offset = position - contact.down.position;
        let dy = contact.gesture.advance(offset.x.as_f32(), offset.y.as_f32());
        if contact.gesture != Gesture::Pending {
            contact.hold = None;
        }
        if dy == 0.0 {
            return;
        }
        // Pin wheel reports to the region where the finger landed. Keep
        // fractional movement independent of the physical wheel/trackpad.
        let event = ScrollWheelEvent {
            position: contact.down.position,
            delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(dy))),
            touch_phase: gpui::TouchPhase::Moved,
            ..Default::default()
        };
        let lines =
            pointer::wheel_scroll_lines(&mut contact.remainder, event.delta, self.line_height, 1.0);
        if let Some(session) = &self.session {
            session.term.lock().cancel_redraw_anchor();
        }
        self.scroll_terminal(&event, lines, false, cx);
    }

    pub(super) fn finish_touch(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        self.advance_touch(event.position, cx);
        let Some(contact) = self.touch.take() else { return };
        match contact.gesture {
            Gesture::Pending => {
                // A completion result may have appeared under the finger.
                if suggest::popup_active(&self.suggest) {
                    return;
                }
                self.commit_left_down(&contact.down, window, cx);
                let up = MouseUpEvent { position: contact.down.position, ..event.clone() };
                self.finish_left_up(&up, window, cx);
            },
            Gesture::Selecting => self.finish_left_up(event, window, cx),
            Gesture::Ignored | Gesture::Panning { .. } => {},
        }
    }
}

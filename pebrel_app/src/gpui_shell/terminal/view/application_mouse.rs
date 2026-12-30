//! An application button press owns its motion/release outside the pane's hitbox.
//! Text ranges and edits remain owned by the application reading the PTY.
use super::*;
use pebrel_terminal::Term;
use pebrel_terminal::sync::FairMutex;
use std::sync::Weak;

#[cfg(all(test, feature = "gpui-test-support"))]
mod native_tests;

pub(super) struct Gesture {
    terminal: Weak<FairMutex<Term<session::EventProxy>>>,
    generation: u64,
    button: MouseButton,
    point: TermPoint,
    modifiers: gpui::Modifiers,
}

impl TerminalView {
    pub(super) fn begin_application_mouse(
        &mut self,
        event: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        let button = match event.button {
            MouseButton::Left => mouse_protocol::BUTTON_LEFT,
            MouseButton::Middle => mouse_protocol::BUTTON_MIDDLE,
            MouseButton::Right => mouse_protocol::BUTTON_RIGHT,
            _ => return,
        };
        self.finish_application_mouse(None);
        let Some(session) = self.session.as_ref() else { return };
        let (point, _) = self.grid_point(event.position);
        let mut term = session.term.lock();
        if !term.mode().intersects(TermMode::MOUSE_MODE) || self.exited.is_some() {
            return;
        }
        let Some(bytes) =
            mouse_protocol::report(term.mode(), point, button, true, report_mods(event.modifiers))
        else {
            return;
        };
        self.application_mouse = Some(Gesture {
            terminal: Arc::downgrade(&session.term),
            generation: term.mouse_input_generation(),
            button: event.button,
            point,
            modifiers: event.modifiers,
        });
        if event.button == MouseButton::Left {
            term.selection = None;
        }
        // As with wheel reports, keep PTY mode changes ordered after enqueue.
        if !self.ssh_failed() {
            session.notifier.notify_mouse_report(bytes, term.mouse_input_generation(), 1);
        }
        drop(term);
        self.selecting = false;
        self.stop_selection_scroll();
        self.last_report_point = Some(point);
        cx.notify();
    }

    /// Capture listeners call this for every pane. Only the press owner consumes it.
    pub(in crate::gpui_shell::terminal) fn move_application_mouse(
        &mut self,
        event: &MouseMoveEvent,
    ) -> bool {
        let Some(gesture) = self.application_mouse.as_ref() else { return false };
        if event.pressed_button != Some(gesture.button) {
            // Recover from a missed OS release without moving the selection to a
            // new hover position. Never synthesize a new press on re-entry.
            self.finish_application_mouse(None);
            return false;
        }
        let (point, _) = self.grid_point(event.position);
        if point != gesture.point || event.modifiers != gesture.modifiers {
            self.report_application_mouse(point, event.modifiers, true);
        }
        true
    }

    pub(in crate::gpui_shell::terminal) fn finish_application_mouse(
        &mut self,
        event: Option<&MouseUpEvent>,
    ) -> bool {
        let Some(gesture) = self.application_mouse.as_ref() else { return false };
        if event.is_some_and(|event| event.button != gesture.button) {
            return false;
        }
        let (point, modifiers) = match event {
            Some(event) => (self.grid_point(event.position).0, event.modifiers),
            None => (gesture.point, gesture.modifiers),
        };
        self.report_application_mouse(point, modifiers, false);
        self.application_mouse = None;
        self.last_report_point = None;
        true
    }

    fn report_application_mouse(
        &mut self,
        point: TermPoint,
        modifiers: gpui::Modifiers,
        drag: bool,
    ) {
        let Some(gesture) = self.application_mouse.as_ref() else { return };
        let Some(session) = self.session.as_ref() else {
            self.application_mouse = None;
            return;
        };
        let term = session.term.lock();
        if !std::ptr::eq(gesture.terminal.as_ptr(), Arc::as_ptr(&session.term))
            || gesture.generation != term.mouse_input_generation()
            || !term.mode().intersects(TermMode::MOUSE_MODE)
            || self.exited.is_some()
        {
            self.application_mouse = None;
            return;
        }
        if drag && !term.mode().intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION) {
            return;
        }
        let button = match gesture.button {
            MouseButton::Left => mouse_protocol::BUTTON_LEFT,
            MouseButton::Middle => mouse_protocol::BUTTON_MIDDLE,
            MouseButton::Right => mouse_protocol::BUTTON_RIGHT,
            _ => unreachable!("only application buttons own gestures"),
        };
        let encode = |point| {
            mouse_protocol::report(
                term.mode(),
                point,
                button + if drag { mouse_protocol::DRAG_OFFSET } else { 0 },
                drag,
                report_mods(modifiers),
            )
        };
        let (point, bytes) = match encode(point) {
            Some(bytes) => (point, bytes),
            None if !drag => {
                // Scrollback and legacy coordinate limits cannot encode this
                // position. The app still needs a release for its valid press.
                let Some(bytes) = encode(gesture.point) else { return };
                (gesture.point, bytes)
            },
            None => return,
        };
        if !self.ssh_failed() {
            if drag {
                session.notifier.notify_mouse_motion(bytes, gesture.generation, true);
            } else {
                session.notifier.notify_mouse_report(bytes, gesture.generation, 1);
            }
        }
        drop(term);
        if let Some(gesture) = self.application_mouse.as_mut() {
            gesture.point = point;
            gesture.modifiers = modifiers;
        }
        self.last_report_point = Some(point);
    }

    pub(super) fn cancel_pointer_gesture(&mut self) {
        self.touch = None;
        self.finish_application_mouse(None);
        self.selecting = false;
        self.stop_selection_scroll();
        self.scrollbar_drag = None;
        self.completion_viewport.scrollbar_grab = None;
        self.pending_link_open = false;
    }
}

fn report_mods(modifiers: gpui::Modifiers) -> mouse_protocol::ReportMods {
    mouse_protocol::ReportMods {
        shift: modifiers.shift,
        alt: modifiers.alt,
        control: modifiers.control,
    }
}

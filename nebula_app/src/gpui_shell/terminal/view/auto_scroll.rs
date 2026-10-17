//! 中键手势归属及按需帧驱动；本地滚动不生成 PTY 滚轮或方向键。
use super::super::reading::MiddleOwner;
use super::*;

impl TerminalView {
    pub(in crate::gpui_shell::terminal) fn middle_capture_active(&self) -> bool {
        self.reading.auto_scroll.active()
            || !matches!(self.reading.middle_owner, MiddleOwner::None)
            || self.reading.suppressed_button.is_some()
    }
    pub(in crate::gpui_shell::terminal) fn stop_auto_scroll(&mut self, cx: &mut Context<Self>) {
        let changed = self.reading.auto_scroll.cancel();
        self.reading.auto_epoch = self.reading.auto_epoch.wrapping_add(1);
        self.reading.auto_scheduled = false;
        if matches!(self.reading.middle_owner, MiddleOwner::Local) {
            self.reading.middle_owner = MiddleOwner::None;
        }
        if changed {
            cx.notify();
        }
    }
    /// 生命周期退出才收尾应用手势；普通本地滚动取消不改变 TUI 多按钮序列。
    pub(super) fn cancel_middle_gesture(&mut self, cx: &mut Context<Self>) {
        self.stop_auto_scroll(cx);
        let owner = std::mem::take(&mut self.reading.middle_owner);
        self.release_application_middle(owner, None);
    }
    fn release_application_middle(&self, owner: MiddleOwner, position: Option<Point<Pixels>>) {
        let MiddleOwner::Application { mode, epoch, point, modifiers } = owner else {
            return;
        };
        let Some(session) = &self.session else {
            return;
        };
        let point = position.map_or(point, |position| self.grid_point(position).0);
        let term = session.term.lock();
        let protocol = TermMode::MOUSE_MODE
            | TermMode::SGR_MOUSE
            | TermMode::UTF8_MOUSE
            | TermMode::ALT_SCREEN;
        // 关闭协议、切屏或结构变化后，不给新的应用状态补发旧手势字节。
        if term.reading_epoch() != epoch || (*term.mode() & protocol) != (mode & protocol) {
            return;
        }
        if let Some(bytes) =
            mouse_protocol::report(&mode, point, mouse_protocol::BUTTON_MIDDLE, false, modifiers)
        {
            self.write_bytes(bytes);
        }
    }
    pub(super) fn reconcile_auto_scroll(&mut self, cx: &mut Context<Self>) {
        if !self.reading.auto_scroll.active() {
            return;
        }
        let mode = self.term_mode();
        if !self.output_visible
            || !self.cursor_window_active
            || !self.cursor_pane_focused
            || self.exited.is_some()
            || mode.contains(TermMode::ALT_SCREEN)
            || (mode & TermMode::MOUSE_MODE) != self.reading.auto_mode
            || (mode.intersects(TermMode::MOUSE_MODE) && !self.reading.auto_bypass)
        {
            // 不取消一个仍在工作的应用鼠标手势；只撤销本地滚动。
            if self.reading.auto_scroll.active() {
                self.stop_auto_scroll(cx);
            }
        }
    }
    pub(super) fn on_middle_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        cx.emit(TerminalViewEvent::FocusRequested);
        if self.session.is_none() || self.exited.is_some() {
            return;
        }
        if self.reading.auto_scroll.active() {
            self.stop_auto_scroll(cx);
            self.reading.middle_owner = MiddleOwner::Local;
            cx.stop_propagation();
            return;
        }
        let mode = self.term_mode();
        let bypass = event.modifiers.shift && !mode.contains(TermMode::ALT_SCREEN);
        if mode.intersects(TermMode::MOUSE_MODE) && !bypass {
            let (point, _) = self.grid_point(event.position);
            let modifiers = mouse_protocol::ReportMods {
                shift: event.modifiers.shift,
                control: event.modifiers.control,
                alt: event.modifiers.alt,
            };
            if let Some(bytes) =
                mouse_protocol::report(&mode, point, mouse_protocol::BUTTON_MIDDLE, true, modifiers)
            {
                self.write_bytes(bytes);
                let epoch = self.session.as_ref().expect("session").term.lock().reading_epoch();
                self.reading.middle_owner =
                    MiddleOwner::Application { mode, epoch, point, modifiers };
            }
        } else if !mode.contains(TermMode::ALT_SCREEN) {
            suggest::popup_dismiss(&mut self.suggest);
            self.selecting = false;
            self.stop_selection_scroll();
            self.reading.auto_bypass = bypass && mode.intersects(TermMode::MOUSE_MODE);
            self.reading.auto_mode = mode & TermMode::MOUSE_MODE;
            self.reading.middle_owner = MiddleOwner::Local;
            self.reading.auto_scroll.press(
                event.position.x.as_f32(),
                event.position.y.as_f32(),
                std::time::Instant::now(),
            );
        }
        cx.notify();
        cx.stop_propagation();
    }
    pub(super) fn on_middle_up(
        &mut self,
        event: &MouseUpEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match std::mem::take(&mut self.reading.middle_owner) {
            MiddleOwner::None => return,
            MiddleOwner::Local => {
                self.reading.auto_scroll.release();
            },
            owner @ MiddleOwner::Application { .. } => {
                self.release_application_middle(owner, Some(event.position));
            },
        }
        cx.notify();
        cx.stop_propagation();
    }
    pub(in crate::gpui_shell::terminal) fn move_auto_scroll(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if event.pressed_button.is_some() && event.pressed_button == self.reading.suppressed_button
        {
            return true;
        }
        if !self.reading.auto_scroll.active() {
            return false;
        }
        self.reconcile_auto_scroll(cx);
        if !self.reading.auto_scroll.active() {
            return true;
        }
        self.reading.auto_scroll.move_pointer(event.position.x.as_f32(), event.position.y.as_f32());
        self.schedule_auto_scroll(window, cx);
        true
    }
    pub(in crate::gpui_shell::terminal) fn finish_middle_capture(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.reading.suppressed_button == Some(event.button) {
            self.reading.suppressed_button = None;
            cx.notify();
            return true;
        }
        if event.button != MouseButton::Middle
            || matches!(self.reading.middle_owner, MiddleOwner::None)
        {
            return false;
        }
        self.on_middle_up(event, window, cx);
        true
    }
    pub(super) fn schedule_auto_scroll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.reading.auto_scheduled || !self.reading.auto_scroll.needs_tick() {
            return;
        }
        self.reading.auto_scheduled = true;
        let epoch = self.reading.auto_epoch;
        cx.on_next_frame(window, move |view, window, cx| {
            if view.reading.auto_epoch != epoch {
                return;
            }
            view.reading.auto_scheduled = false;
            view.reconcile_auto_scroll(cx);
            let rows = view.reading.auto_scroll.tick(std::time::Instant::now());
            if rows != 0 {
                if let Some(session) = &view.session {
                    let mut term = session.term.lock();
                    let before = term.grid().display_offset();
                    term.scroll_display(Scroll::Delta(rows));
                    if term.grid().display_offset() == before {
                        view.reading.auto_scroll.pause_at_edge();
                    } else {
                        cx.notify();
                    }
                }
            }
            view.schedule_auto_scroll(window, cx);
        });
    }
}

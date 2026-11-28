//! Shell-owned editing: verified requests at release, no text copy on mousemove.

use gpui::{Context, Keystroke, Modifiers};
use nebula_terminal::shell_input::{self, EDIT_VAR};

use super::{Side, TermMode, TermPoint, TerminalView, keymap};

#[derive(Clone, Copy)]
struct Gesture {
    anchor: (TermPoint, Side),
    active: (TermPoint, Side),
    input_epoch: u64,
    resize_epoch: u64,
    start: TermPoint,
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use nebula_terminal::event_loop::Msg;
    use nebula_terminal::index::{Column, Line};

    #[gpui::test]
    fn timeout_waits_for_the_editor_fence_and_preserves_queued_input(cx: &mut TestAppContext) {
        let (view, window, receiver) = super::super::startup_tests::open(cx);
        let point = TermPoint::new(Line(0), Column(2));
        view.update(window, |view, cx| {
            super::super::startup_tests::feed(view, b"\x1b[?9001h");
            let gesture = Gesture {
                anchor: (point, Side::Left),
                active: (point, Side::Right),
                input_epoch: 0,
                resize_epoch: 0,
                start: point,
            };
            view.input_edit.pending = Some(Pending {
                gesture,
                id: 1,
                applying: true,
                cancelling: false,
                queued: vec![b"preserved input".to_vec()],
            });
            receiver.try_iter().for_each(drop);
            view.cancel_pending_input_edit(cx);
            assert!(view.input_edit_pending());
            assert!(view.input_edit_waiting());
            assert!(!receiver.try_iter().any(
                |msg| matches!(msg, Msg::Input(bytes) if bytes.as_ref() == b"preserved input")
            ));
            view.input_edit_reply(EDIT_VAR, "applied;1", cx);
            assert!(!view.input_edit_pending());
            assert!(receiver.try_iter().any(
                |msg| matches!(msg, Msg::Input(bytes) if bytes.as_ref() == b"preserved input")
            ));
            view.input_edit_reply(EDIT_VAR, "reject;1", cx);
            assert!(!view.input_edit.retry, "a late fence cannot overwrite the completed result");
            crate::gpui_shell::try_write_stderr(format_args!(
                "idle input edit state: {} bytes (excluding optional queued input)\n",
                std::mem::size_of::<InputEdit>()
            ));
        });
    }
}

struct Pending {
    gesture: Gesture,
    id: u32,
    applying: bool,
    cancelling: bool,
    queued: Vec<Vec<u8>>,
}

#[derive(Default)]
pub(super) struct InputEdit {
    enabled: bool,
    gesture: Option<Gesture>,
    pending: Option<Pending>,
    timeout: Option<gpui::Task<()>>,
    serial: u32,
    pub(super) retry: bool,
}

impl TerminalView {
    fn can_edit_input(&self) -> bool {
        cfg!(windows)
            && self.input_edit.enabled
            && self.session.as_ref().is_some_and(|session| session.native_edit_supported)
            && self.ssh_destination.is_none()
            && self.suggest.suggest_env.is_this_machine()
            && self.marked_text.is_none()
            && self.reading.panel.is_none()
            && self.answer_reader.is_none()
            && self.pending_runtime_submit.is_none()
            && self.pending_resize.is_none()
            && self.term_mode().contains(TermMode::WIN32_INPUT_MODE)
            && !self
                .term_mode()
                .intersects(TermMode::ALT_SCREEN | TermMode::VI | TermMode::MOUSE_MODE)
    }

    pub(super) fn begin_input_edit(
        &mut self,
        anchor: (TermPoint, Side),
        modifiers: Modifiers,
        clicks: usize,
    ) {
        self.input_edit.gesture = None;
        self.input_edit.retry = false;
        if modifiers != Modifiers::default()
            || clicks != 1
            || !self.can_edit_input()
            || self.input_edit.pending.is_some()
        {
            return;
        }
        let Some(session) = &self.session else { return };
        let term = session.term.lock();
        let Some(start) = term.nebula_prompt_input_point() else { return };
        if anchor.0 < start || term.grid().display_offset() != 0 {
            return;
        }
        self.input_edit.gesture = Some(Gesture {
            anchor,
            active: anchor,
            input_epoch: self.prompt_input_epoch,
            resize_epoch: self.resize_epoch,
            start,
        });
    }

    pub(super) fn release_input_edit(
        &mut self,
        active: (TermPoint, Side),
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(mut gesture) = self.input_edit.gesture.take() else { return false };
        gesture.active = active;
        if !self.valid_input_gesture(gesture) || self.input_edit.pending.is_some() {
            return false;
        }
        self.input_edit.serial = self.input_edit.serial % 999_998 + 1;
        let id = self.input_edit.serial;
        let Some(bytes) = self.input_edit_command(id, 1) else { return false };
        self.input_edit.pending =
            Some(Pending { gesture, id, applying: false, cancelling: false, queued: Vec::new() });
        self.write_bytes(bytes);
        self.input_edit.timeout = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(1500)).await;
            let _ = this.update(cx, |view, cx| {
                if view.input_edit.pending.as_ref().is_some_and(|pending| pending.id == id) {
                    view.cancel_pending_input_edit(cx);
                }
            });
        }));
        true
    }

    fn valid_input_gesture(&self, gesture: Gesture) -> bool {
        self.can_edit_input()
            && gesture.input_epoch == self.prompt_input_epoch
            && gesture.resize_epoch == self.resize_epoch
            && self.session.as_ref().is_some_and(|session| {
                session.term.lock().nebula_prompt_input_point() == Some(gesture.start)
            })
    }

    fn input_edit_command(&self, value: u32, operation: u32) -> Option<Vec<u8>> {
        let mode = self.term_mode();
        if !mode.contains(TermMode::WIN32_INPUT_MODE) {
            return None;
        }
        let mut bytes = Vec::with_capacity(384);
        for function in shell_input::command_keys(value, operation)? {
            let key = Keystroke {
                modifiers: Modifiers { control: true, shift: true, ..Default::default() },
                key: format!("f{function}"),
                key_char: None,
            };
            bytes.extend(keymap::encode(&key, &mode)?);
        }
        Some(bytes)
    }

    /// 暂存时返回 None；收到编辑器回执后，原输入缓冲按原序放行。
    pub(super) fn queue_input_edit(&mut self, bytes: Vec<u8>) -> Option<Vec<u8>> {
        self.input_edit.gesture = None;
        self.input_edit.retry = false;
        let Some(pending) = &mut self.input_edit.pending else { return Some(bytes) };
        // 转移原输入缓冲的所有权；大粘贴不再复制，也不因任意字节阈值丢失。
        pending.queued.push(bytes);
        None
    }

    pub(super) fn input_edit_pending(&self) -> bool {
        self.input_edit.pending.is_some()
    }

    pub(super) fn input_edit_waiting(&self) -> bool {
        self.input_edit.pending.as_ref().is_some_and(|pending| pending.cancelling)
    }

    pub(super) fn abort_input_edit(&mut self) {
        // Ctrl+C 是用户显式取消整条输入；此时排队输入随原生命令一起放弃。
        self.input_edit.pending = None;
        self.input_edit.timeout = None;
        self.input_edit.gesture = None;
        self.input_edit.retry = false;
    }

    pub(super) fn input_edit_reply(
        &mut self,
        name: &str,
        value: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        if name != EDIT_VAR {
            return false;
        }
        if value.starts_with("ready;") {
            self.finish_input_edit(false, cx);
            self.input_edit.enabled = value == "ready;1";
            return true;
        }
        let (header, text) = value.split_once('\n').unwrap_or((value, ""));
        let mut fields = header.splitn(4, ';');
        let kind = fields.next().unwrap_or_default();
        let id = fields.next().and_then(|value| value.parse::<u32>().ok());
        let Some(pending) = &self.input_edit.pending else { return true };
        if id != Some(pending.id) {
            return true;
        }
        match kind {
            "snapshot" if !pending.applying && !pending.cancelling => {
                if !self.valid_input_gesture(pending.gesture) {
                    self.cancel_pending_input_edit(cx);
                    return true;
                }
                let cursor = fields.next().and_then(|value| value.parse().ok());
                let continuation = fields.next().unwrap_or_default();
                let range = cursor.and_then(|cursor| {
                    let term = self.session.as_ref()?.term.lock();
                    shell_input::hit_test(
                        &term,
                        text,
                        cursor,
                        continuation,
                        pending.gesture.anchor,
                        pending.gesture.active,
                    )
                });
                let bytes = range.and_then(|range| {
                    let mut bytes = self.input_edit_command(range.anchor as u32, 2)?;
                    bytes.extend(self.input_edit_command(range.active as u32, 3)?);
                    Some(bytes)
                });
                if let Some(bytes) = bytes {
                    self.input_edit.pending.as_mut().unwrap().applying = true;
                    self.write_bytes(bytes);
                } else {
                    self.cancel_pending_input_edit(cx);
                }
            },
            "applied" if pending.applying || pending.cancelling => self.finish_input_edit(true, cx),
            "reject" => self.finish_input_edit(false, cx),
            _ => {},
        }
        true
    }

    pub(super) fn cancel_input_edit(&mut self, cx: &mut Context<Self>) {
        self.input_edit.enabled = false;
        self.input_edit.gesture = None;
        self.finish_input_edit(false, cx);
    }

    pub(super) fn abandon_input_gesture(&mut self) {
        self.input_edit.gesture = None;
    }

    fn cancel_pending_input_edit(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.input_edit.pending.as_mut() else { return };
        pending.cancelling = true;
        let id = pending.id;
        // 取消也经过同一 FIFO 并等待回执：已发出的 apply 不能被本地超时撤销。
        if let Some(bytes) = self.input_edit_command(id, 4) {
            self.write_bytes(bytes);
        }
        cx.notify();
    }

    fn finish_input_edit(&mut self, applied: bool, cx: &mut Context<Self>) {
        let Some(pending) = self.input_edit.pending.take() else { return };
        // 完成即取消定时器，连续点击不留下等待 1.5 秒才回收的一串任务。
        self.input_edit.timeout = None;
        if applied {
            if let Some(session) = &self.session {
                session.term.lock().selection = None;
            }
            crate::display::nebula_clear_line(&mut self.suggest);
            self.restart_cursor_blink(cx);
        } else {
            self.input_edit.retry = true;
        }
        for bytes in pending.queued {
            self.write_input(bytes, cx);
        }
        self.input_edit.retry = !applied;
        cx.notify();
    }
}

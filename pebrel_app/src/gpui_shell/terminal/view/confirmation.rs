use gpui::{Context, EventEmitter as _};

use super::{TerminalView, TerminalViewEvent};

impl TerminalView {
    pub(crate) fn capture_confirmation(
        &mut self,
    ) -> Option<super::super::confirmation::Confirmation> {
        let (screen, mode) = self.runtime_screen_state()?;
        let program = self.running_program.as_deref().unwrap_or_default();
        let waiting = self.confirmation_waiting();
        self.confirmation.capture(
            &screen,
            program,
            self.ai_session.as_ref().map(|identity| identity.session_id.as_str()),
            mode,
            waiting,
        )
    }

    pub(crate) fn confirmation_waiting(&self) -> bool {
        self.marked_text.is_none()
            && self
                .running_program
                .as_deref()
                .and_then(crate::ai_agents::AgentKind::parse)
                .is_some()
            && matches!(
                self.runtime_task_state(),
                crate::runtime_api::RuntimeTaskState::Attention
                    | crate::runtime_api::RuntimeTaskState::WaitingInput
            )
    }

    pub(crate) fn answer_confirmation(
        &mut self,
        request_id: u64,
        allow: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        self.answer_choice(request_id, usize::from(!allow), cx)
    }

    pub(crate) fn confirmation_generation(&self) -> u64 {
        self.confirmation.generation()
    }

    pub(crate) fn answer_choice(
        &mut self,
        request_id: u64,
        choice: usize,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.session.is_none() || self.pending_runtime_submit.is_some() {
            return false;
        }
        let Some((screen, mode)) = self.runtime_screen_state() else { return false };
        let waiting = self.confirmation_waiting();
        let reply = self.confirmation.answer_choice(
            request_id,
            choice,
            &screen,
            self.running_program.as_deref().unwrap_or_default(),
            self.ai_session.as_ref().map(|identity| identity.session_id.as_str()),
            mode,
            waiting,
        );
        let Some(reply) = reply else { return false };
        let submit = reply.last() == Some(&b'\r');
        let text =
            std::str::from_utf8(if submit { &reply[..reply.len() - 1] } else { &reply }).unwrap();
        let bytes = super::super::keymap::encode_choice_text(text, &mode);
        self.write_input(bytes, cx);
        self.after_confirmation_reply(submit, cx);
        true
    }

    pub(crate) fn can_answer_confirmation_text(&self, request_id: u64) -> bool {
        self.confirmation.can_answer_text(request_id)
    }

    pub(crate) fn confirmation_text_delivery(
        &self,
    ) -> Option<(u64, super::super::confirmation::ConfirmationDelivery)> {
        self.confirmation.text_delivery()
    }

    pub(crate) fn answer_confirmation_text(
        &mut self,
        request_id: u64,
        text: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.session.is_none()
            || self.pending_runtime_submit.is_some()
            || crate::runtime_api::validate_paste_text(text).is_err()
        {
            return false;
        }
        let Some((screen, mode)) = self.runtime_screen_state() else { return false };
        let waiting = self.confirmation_waiting();
        let Some((reply, question)) = self.confirmation.answer_text(
            request_id,
            &screen,
            self.running_program.as_deref().unwrap_or_default(),
            self.ai_session.as_ref().map(|identity| identity.session_id.as_str()),
            mode,
            waiting,
        ) else {
            return false;
        };
        match reply {
            super::super::confirmation::TextReply::Codex(steps) => {
                let mut bytes = crate::input::terminal_input::build_runtime_sequence(
                    crate::runtime_api::RuntimeKey::Down,
                    Default::default(),
                    steps,
                    mode,
                );
                bytes.extend(crate::input::terminal_input::build_runtime_codex_submission(
                    text, mode,
                ));
                self.write_input(bytes, cx);
                self.confirmation.finish_text(request_id, true);
                self.after_confirmation_reply(false, cx);
            },
            super::super::confirmation::TextReply::Claude(other) => {
                self.write_input(
                    super::super::keymap::encode_choice_text(&other.to_string(), &mode),
                    cx,
                );
                self.send_claude_answer(request_id, other, question, text.to_owned(), cx);
            },
        }
        true
    }

    fn send_claude_answer(
        &mut self,
        request_id: u64,
        other: u8,
        question: String,
        text: String,
        cx: &mut Context<Self>,
    ) {
        let mut epoch = self.prompt_input_epoch;
        let mut generation = self.confirmation_generation();
        let expected_mode = self.term_mode();
        let session = self.ai_session.as_ref().map(|identity| identity.session_id.clone());
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let mut pasted = false;
            // React 先切换 Other 焦点再接收文字；每一步以当前屏幕回显为准，固定等待不是成功依据。
            for _ in 0..30 {
                executor.timer(std::time::Duration::from_millis(40)).await;
                let progress = this
                    .update(cx, |view, cx| {
                        if view.prompt_input_epoch != epoch
                            || view.confirmation_generation() != generation
                            || !view.confirmation_waiting()
                            || view
                                .running_program
                                .as_deref()
                                .and_then(crate::ai_agents::AgentKind::parse)
                                != Some(crate::ai_agents::AgentKind::Claude)
                            || view.term_mode() != expected_mode
                            || view.ai_session.as_ref().map(|identity| identity.session_id.as_str())
                                != session.as_deref()
                        {
                            view.confirmation.finish_text(request_id, false);
                            cx.emit(TerminalViewEvent::TitleChanged);
                            return None;
                        }
                        let Some((screen, mode)) = view.runtime_screen_state() else {
                            view.confirmation.finish_text(request_id, false);
                            cx.emit(TerminalViewEvent::TitleChanged);
                            return None;
                        };
                        if !super::super::confirmation::claude::text_entry(
                            &screen,
                            &question,
                            other,
                            pasted.then_some(text.as_str()),
                        ) {
                            return Some((epoch, generation, pasted));
                        }
                        if pasted {
                            let bytes =
                                crate::input::terminal_input::build_runtime_deferred_submission(
                                    Some("claude"),
                                    mode,
                                );
                            view.write_input(bytes, cx);
                            view.confirmation.finish_text(request_id, true);
                            view.after_confirmation_reply(false, cx);
                            return None;
                        }
                        view.paste_now_impl(&text, false, cx);
                        Some((view.prompt_input_epoch, view.confirmation_generation(), true))
                    })
                    .ok()
                    .flatten();
                let Some((next_epoch, next_generation, next_pasted)) = progress else { return };
                epoch = next_epoch;
                generation = next_generation;
                pasted = next_pasted;
            }
            let _ = this.update(cx, |view, cx| {
                view.confirmation.finish_text(request_id, false);
                cx.emit(TerminalViewEvent::TitleChanged);
            });
        })
        .detach();
        cx.emit(TerminalViewEvent::TitleChanged);
    }

    fn after_confirmation_reply(&mut self, submit: bool, cx: &mut Context<Self>) {
        let epoch = self.prompt_input_epoch;
        let generation = self.confirmation_generation();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            // Separate line submission from text so TUIs cannot treat the pair
            // as one pasted chunk. Manual input or a new lifecycle cancels it.
            executor.timer(std::time::Duration::from_millis(75)).await;
            if submit {
                let _ = this.update(cx, |view, cx| {
                    if view.prompt_input_epoch != epoch
                        || view.confirmation_generation() != generation
                        || !view.confirmation_waiting()
                    {
                        return;
                    }
                    let bytes = crate::input::terminal_input::build_runtime_sequence_for_program(
                        crate::runtime_api::RuntimeKey::Enter,
                        Default::default(),
                        1,
                        view.term_mode(),
                        view.running_program.as_deref(),
                    );
                    view.write_input(bytes, cx);
                });
                return;
            }
            // A numbered answer may advance a multi-question form without a
            // new hook. Advertise the next live question once its frame arrives.
            for _ in 0..8 {
                let keep_waiting = this
                    .update(cx, |view, cx| {
                        if view.prompt_input_epoch != epoch || !view.confirmation_waiting() {
                            return false;
                        }
                        if let Some(next) = view.capture_confirmation() {
                            cx.emit(TerminalViewEvent::Notification(
                                crate::notify::Notification::AiTurn {
                                    program: view.running_program.clone().unwrap_or_default(),
                                    message: Some(next.question),
                                    attention: true,
                                },
                            ));
                            false
                        } else {
                            true
                        }
                    })
                    .unwrap_or(false);
                if !keep_waiting {
                    return;
                }
                executor.timer(std::time::Duration::from_millis(75)).await;
            }
        })
        .detach();
        cx.emit(TerminalViewEvent::TitleChanged);
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests {
    use super::*;
    use crate::gpui_shell::terminal::view::startup_tests::{feed, open};
    use gpui::TestAppContext;
    use pebrel_terminal::event_loop::Msg;
    use std::time::Duration;

    fn waiting(
        view: &mut TerminalView,
        program: &str,
        prompt: &str,
        session: &str,
        cx: &mut Context<TerminalView>,
    ) {
        view.session.as_ref().unwrap().term.lock().set_options(pebrel_terminal::term::Config {
            kitty_keyboard: true,
            ..Default::default()
        });
        let header = if program == "codex" {
            "nebula-hook/1 source=codex codex_hooks=full"
        } else {
            "nebula-hook/1 source=claude"
        };
        let wire = format!(
            "{header}\n{}",
            serde_json::json!({"hook_event_name":"PermissionRequest", "session_id":session})
        );
        let event = crate::ai_hook::parse_remote_envelope(wire.as_bytes(), Some(42)).unwrap();
        view.handle_ai_hook(&event, cx);
        feed(view, prompt.replace('\n', "\r\n").as_bytes());
    }

    fn input(receiver: &std::sync::mpsc::Receiver<Msg>) -> Vec<Vec<u8>> {
        receiver
            .try_iter()
            .filter_map(|msg| match msg {
                Msg::Input(bytes) => Some(bytes.to_vec()),
                _ => None,
            })
            .collect()
    }

    #[gpui::test]
    fn binary_answers_separate_legacy_enter_and_cancel_after_manual_input(cx: &mut TestAppContext) {
        let (view, window, receiver) = open(cx);
        view.update(window, |view, cx| {
            waiting(view, "claude", "Allow operation? [Y/n]", "confirmation-test-legacy", cx);
            let request = view.capture_confirmation().unwrap();
            assert!(view.answer_choice(request.id, 0, cx));
        });
        assert_eq!(input(&receiver), [b"Y".to_vec()]);
        window.run_until_parked();
        window.background_executor.advance_clock(Duration::from_millis(80));
        window.run_until_parked();
        assert_eq!(input(&receiver), [b"\r".to_vec()]);
        view.update(window, |view, cx| {
            view.confirmation.observe_waiting(false);
            view.confirmation.observe_waiting(true);
            let request = view.capture_confirmation().unwrap();
            assert!(view.answer_choice(request.id, 1, cx));
            view.write_input(b"x".to_vec(), cx);
        });
        assert_eq!(input(&receiver), [b"n".to_vec(), b"x".to_vec()]);
        window.run_until_parked();
        window.background_executor.advance_clock(Duration::from_millis(80));
        window.run_until_parked();
        assert!(
            input(&receiver).is_empty(),
            "a delayed Enter cannot follow intervening keyboard input"
        );
    }

    #[gpui::test]
    fn binary_confirmation_releases_text_and_enter_when_key_events_are_requested(
        cx: &mut TestAppContext,
    ) {
        let (view, window, receiver) = open(cx);
        view.update(window, |view, cx| {
            waiting(view, "claude", "Allow operation? [Y/n]", "confirmation-test-key-events", cx);
            feed(view, b"\x1b[>10u");
            let request = view.capture_confirmation().unwrap();
            assert!(view.answer_choice(request.id, 0, cx));
        });
        assert_eq!(input(&receiver), [b"\x1b[89u\x1b[89;1:3u".to_vec()]);
        window.run_until_parked();
        window.background_executor.advance_clock(Duration::from_millis(80));
        window.run_until_parked();
        assert_eq!(input(&receiver), [b"\x1b[13u\x1b[13;1:3u".to_vec()]);
    }

    #[gpui::test]
    fn numbered_codex_answers_send_one_key_without_enter(cx: &mut TestAppContext) {
        let (view, window, receiver) = open(cx);
        view.update(window, |view, cx| {
            waiting(view, "codex", "Question 1/1 (1 unanswered)\nChoose a scope.\n› 1. Current\n  2. All\ntab to add notes | enter to submit answer | esc to interrupt", "confirmation-test-numbered", cx);
            feed(view, b"\x1b[>10u");
            assert!(view.term_mode().contains(pebrel_terminal::term::TermMode::REPORT_ALL_KEYS_AS_ESC));
            let request = view.capture_confirmation().unwrap();
            assert_eq!(request.choices, ["Current", "All"]);
            assert!(view.answer_choice(request.id, 1, cx));
            assert!(!view.answer_choice(request.id, 0, cx));
        });
        assert_eq!(input(&receiver), [b"\x1b[50u\x1b[50;1:3u".to_vec()]);
        window.run_until_parked();
        window.background_executor.advance_clock(Duration::from_millis(800));
        window.run_until_parked();
        assert!(input(&receiver).is_empty());
    }

    #[gpui::test]
    fn codex_other_answer_selects_other_then_submits_one_bracketed_paste(cx: &mut TestAppContext) {
        let (view, window, receiver) = open(cx);
        view.update(window, |view, cx| {
            waiting(view, "codex", "Question 1/1 (1 unanswered)\nChoose a scope.\n› 1. Current\n  2. All\n  3. None of the above  Add details in notes\ntab to add notes | enter to submit answer | esc to interrupt", "confirmation-test-other", cx);
            feed(view, b"\x1b[?2004h");
            let request = view.capture_confirmation().unwrap();
            assert!(view.can_answer_confirmation_text(request.id));
            assert!(!view.answer_confirmation_text(request.id, "unsafe\x1btext", cx));
            assert!(view.answer_confirmation_text(request.id, "自定义范围", cx));
            assert!(!view.answer_confirmation_text(request.id, "第二次", cx));
        });
        assert_eq!(
            input(&receiver),
            ["\x1b[B\x1b[B\x1b[200~自定义范围\x1b[201~\x1b[C\r".as_bytes().to_vec()]
        );
        window.run_until_parked();
        window.background_executor.advance_clock(Duration::from_millis(800));
        window.run_until_parked();
        assert!(input(&receiver).is_empty());
    }

    const CLAUDE_QUESTION: &str = "────────\n← [ ] Theme [ ] Scope √ Submit →\n选择预览主题。\n> 1. Light\n  2. Dark\n  3. Type something.\n────────\n  4. Chat about this\nEnter to select · Tab/Arrow keys to navigate · Esc to cancel";

    fn claude_editor(text: &str) -> String {
        CLAUDE_QUESTION
            .replace("> 1.", "  1.")
            .replace("  3. Type something.", &format!("> 3. {text}"))
            .replace(" · Esc", " · ctrl+g to edit in Notepad · Esc")
    }

    fn redraw(view: &mut TerminalView, screen: &str) {
        feed(view, b"\x1b[2J\x1b[H");
        feed(view, screen.replace('\n', "\r\n").as_bytes());
    }

    #[gpui::test]
    fn claude_other_answer_waits_for_editor_and_text_echo(cx: &mut TestAppContext) {
        use super::super::super::confirmation::ConfirmationDelivery;
        let (view, window, receiver) = open(cx);
        let request_id = view.update(window, |view, cx| {
            waiting(view, "claude", CLAUDE_QUESTION, "confirmation-claude-other", cx);
            feed(view, b"\x1b[?2004h");
            let request = view.capture_confirmation().unwrap();
            assert!(view.answer_confirmation_text(request.id, "自定义主题", cx));
            assert!(!view.answer_confirmation_text(request.id, "重复", cx));
            request.id
        });
        assert_eq!(input(&receiver), [b"3".to_vec()]);
        window.run_until_parked();
        window.background_executor.advance_clock(Duration::from_millis(40));
        window.run_until_parked();
        assert!(input(&receiver).is_empty(), "focus must be visible before pasting");
        view.update(window, |view, _| redraw(view, &claude_editor("Type something.")));
        window.background_executor.advance_clock(Duration::from_millis(40));
        window.run_until_parked();
        assert_eq!(input(&receiver), ["\x1b[200~自定义主题\x1b[201~".as_bytes().to_vec()]);
        window.background_executor.advance_clock(Duration::from_millis(40));
        window.run_until_parked();
        assert!(input(&receiver).is_empty(), "submission must wait for the pasted text echo");
        view.update(window, |view, _| redraw(view, &claude_editor("自定义主题")));
        window.background_executor.advance_clock(Duration::from_millis(40));
        window.run_until_parked();
        assert_eq!(input(&receiver), [b"\x1b[C\r".to_vec()]);
        view.update(window, |view, _| {
            assert_eq!(
                view.confirmation_text_delivery(),
                Some((request_id, ConfirmationDelivery::Sent))
            );
        });
    }

    #[gpui::test]
    fn claude_manual_input_cancels_pending_text_submission(cx: &mut TestAppContext) {
        use super::super::super::confirmation::ConfirmationDelivery;
        let (view, window, receiver) = open(cx);
        let request_id = view.update(window, |view, cx| {
            waiting(view, "claude", CLAUDE_QUESTION, "confirmation-claude-cancel", cx);
            feed(view, b"\x1b[?2004h");
            let request = view.capture_confirmation().unwrap();
            assert!(view.answer_confirmation_text(request.id, "自定义主题", cx));
            redraw(view, &claude_editor("Type something."));
            request.id
        });
        assert_eq!(input(&receiver), [b"3".to_vec()]);
        window.run_until_parked();
        window.background_executor.advance_clock(Duration::from_millis(40));
        window.run_until_parked();
        assert_eq!(input(&receiver), ["\x1b[200~自定义主题\x1b[201~".as_bytes().to_vec()]);
        view.update(window, |view, cx| {
            view.write_input(b"x".to_vec(), cx);
            redraw(view, &claude_editor("自定义主题"));
        });
        assert_eq!(input(&receiver), [b"x".to_vec()]);
        window.background_executor.advance_clock(Duration::from_millis(80));
        window.run_until_parked();
        assert!(input(&receiver).is_empty(), "manual input must cancel the deferred Enter");
        view.update(window, |view, _| {
            assert_eq!(
                view.confirmation_text_delivery(),
                Some((request_id, ConfirmationDelivery::Expired))
            );
        });
    }
}

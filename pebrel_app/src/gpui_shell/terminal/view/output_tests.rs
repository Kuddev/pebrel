use super::startup_tests::{feed, open};
use super::*;
use gpui::TestAppContext;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[gpui::test]
fn runtime_submission_reencodes_enter_after_keyboard_mode_changes(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    view.update(window, |view, cx| {
        view.session.as_ref().unwrap().term.lock().set_options(pebrel_terminal::term::Config {
            kitty_keyboard: true,
            ..Default::default()
        });
        view.running_program = Some("claude".into());
        view.runtime_prompt("cold start".into(), true, cx).unwrap();
        assert!(matches!(receiver.try_recv().unwrap(), Msg::Input(bytes)
            if bytes.as_ref() == b"cold start"));
        // A cold CLI can negotiate the CSI u protocol after accepting its initial text.
        feed(view, b"\x1b[>1u\r\n> cold start");
        assert!(view.term_mode().contains(TermMode::DISAMBIGUATE_ESC_CODES));
        view.flush_pending_runtime_submit(cx);
        assert!(matches!(receiver.try_recv().unwrap(), Msg::Input(bytes)
            if bytes.as_ref() == b"\x1b[C\x1b[13u"));
        view.process_event(TermEvent::Wakeup, cx);
        assert!(receiver.try_recv().is_err(), "submit Enter exactly once");
    });
}

#[gpui::test]
fn runtime_submission_reencodes_enter_when_keyboard_mode_returns_to_legacy(
    cx: &mut TestAppContext,
) {
    let (view, window, receiver) = open(cx);
    view.update(window, |view, cx| {
        view.session.as_ref().unwrap().term.lock().set_options(pebrel_terminal::term::Config {
            kitty_keyboard: true,
            ..Default::default()
        });
        view.running_program = Some("claude".into());
        feed(view, b"\x1b[>1u");
        assert!(view.term_mode().contains(TermMode::DISAMBIGUATE_ESC_CODES));
        view.runtime_prompt("legacy echo".into(), true, cx).unwrap();
        assert!(matches!(receiver.try_recv().unwrap(), Msg::Input(bytes)
            if bytes.as_ref() == b"legacy echo"));
        feed(view, b"\x1b[<u\r\n> legacy echo");
        view.flush_pending_runtime_submit(cx);
        assert!(matches!(receiver.try_recv().unwrap(), Msg::Input(bytes)
            if bytes.as_ref() == b"\x1b[C\r"));
        assert!(view.pending_runtime_submit.is_none());
    });
}

#[gpui::test]
fn runtime_submission_codex_prompt_does_not_depend_on_a_repaint(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    view.update(window, |view, cx| {
        view.running_program = Some("codex".into());
        view.runtime_prompt("继续".into(), true, cx).unwrap();
        assert!(matches!(receiver.try_recv().unwrap(), Msg::Input(bytes)
            if bytes.as_ref() == "继续\x1b[C\r".as_bytes()));
        assert!(view.pending_runtime_submit.is_none());
        assert_eq!(view.runtime_task_state(), crate::runtime_api::RuntimeTaskState::Running);
        view.process_event(TermEvent::Wakeup, cx);
        assert!(receiver.try_recv().is_err(), "a later repaint must not send Enter twice");
    });
}

#[gpui::test]
fn runtime_submission_codex_paste_and_no_submit_preserve_their_contracts(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    view.update(window, |view, cx| {
        view.running_program = Some("codex".into());
        view.runtime_prompt("draft".into(), false, cx).unwrap();
        assert!(
            matches!(receiver.try_recv().unwrap(), Msg::Input(bytes) if bytes.as_ref() == b"draft")
        );
        feed(view, b"\x1b[?2004h");
        view.runtime_paste("first\nsecond".into(), true, InputOrigin::Program, cx).unwrap();
        assert!(matches!(receiver.try_recv().unwrap(), Msg::Input(bytes)
            if bytes.as_ref() == b"\x1b[200~first\rsecond\x1b[201~\x1b[C\r"));
        assert!(view.pending_runtime_submit.is_none());
    });
}

#[gpui::test]
fn runtime_submission_pi_prompt_uses_bracketed_paste_when_negotiated(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    view.update(window, |view, cx| {
        view.running_program = Some("pi".into());
        feed(view, b"\x1b[?2004h");
        assert!(view.term_mode().contains(TermMode::BRACKETED_PASTE));

        let prompt = "测试：PR #96 然后只回复OK。";
        view.runtime_prompt(prompt.into(), true, cx).unwrap();
        let expected_paste = format!("\x1b[200~{prompt}\x1b[201~");
        assert!(matches!(receiver.try_recv().unwrap(), Msg::Input(bytes)
            if bytes.as_ref() == expected_paste.as_bytes()));
        assert!(view.pending_runtime_submit.is_some());

        feed(view, format!("\r\n{prompt}").as_bytes());
        view.flush_pending_runtime_submit(cx);
        assert!(matches!(receiver.try_recv().unwrap(), Msg::Input(bytes)
            if bytes.as_ref() == b"\r"));
        assert!(view.pending_runtime_submit.is_none());
        view.process_event(TermEvent::Wakeup, cx);
        assert!(receiver.try_recv().is_err(), "submit Enter exactly once");

        // `--no-submit` keeps the bracketed paste envelope so drafts do not open autocomplete.
        view.runtime_prompt("PR #96。".into(), false, cx).unwrap();
        assert!(matches!(receiver.try_recv().unwrap(), Msg::Input(bytes)
            if bytes.as_ref() == "\x1b[200~PR #96。\x1b[201~".as_bytes()));
        assert!(view.pending_runtime_submit.is_none());

        // Without negotiated bracketed paste, fall back to plain native text.
        feed(view, b"\x1b[?2004l");
        assert!(!view.term_mode().contains(TermMode::BRACKETED_PASTE));
        view.runtime_prompt("plain fallback".into(), true, cx).unwrap();
        assert!(matches!(receiver.try_recv().unwrap(), Msg::Input(bytes)
            if bytes.as_ref() == b"plain fallback"));
        assert!(view.pending_runtime_submit.is_some());
    });
}

#[gpui::test]
fn runtime_submission_pi_prompt_ignores_stale_session_and_retained_results(
    cx: &mut TestAppContext,
) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        let (session, receiver, mut events, proxy) =
            crate::gpui_shell::terminal::session::test_session_with_events();
        view.session = Some(session);
        let mut stream = pebrel_terminal::event_loop::StreamProcessor::default();
        let mut feed_wire =
            |view: &mut TerminalView, cx: &mut Context<TerminalView>, bytes: &[u8]| {
                {
                    let mut term = view.session.as_ref().unwrap().term.lock();
                    stream.feed(&mut term, &proxy, bytes);
                }
                while let Ok(event) = events.try_recv() {
                    view.process_event(event, cx);
                }
            };

        feed_wire(view, cx, b"\x1b[?2004h");
        assert!(view.term_mode().contains(TermMode::BRACKETED_PASTE));

        // Saved Pi session after returning to a shell must not trigger Pi paste framing.
        view.ai_session = Some(crate::display::state::AiSessionIdentity {
            source: "pi".into(),
            session_id: "saved-session".into(),
        });
        view.running_program = None;
        view.runtime_prompt("echo #96".into(), false, cx).unwrap();
        assert!(matches!(receiver.try_recv().unwrap(), Msg::Input(bytes)
            if bytes.as_ref() == b"echo #96"));

        // A retained OSC 7501 done result at the shell prompt must not trigger Pi framing alone.
        feed_wire(view, cx, b"\x1b]7501;state=done:app=pi\x07\x1b]133;A\x07");
        assert!(view.effective_program_status().is_some());
        view.runtime_prompt("ls #96".into(), false, cx).unwrap();
        assert!(matches!(receiver.try_recv().unwrap(), Msg::Input(bytes)
            if bytes.as_ref() == b"ls #96"));

        // While Pi still owns the foreground with a done status, bracketed paste stays active.
        view.running_program = Some("pi".into());
        feed_wire(view, cx, b"\x1b]7501;state=done:app=pi\x07");
        view.runtime_prompt("PR #96。".into(), false, cx).unwrap();
        assert!(matches!(receiver.try_recv().unwrap(), Msg::Input(bytes)
            if bytes.as_ref() == "\x1b[200~PR #96。\x1b[201~".as_bytes()));

        // Process-tree disproof excludes a stale running_program.
        view.command_running_disproved = true;
        view.runtime_prompt("after exit".into(), false, cx).unwrap();
        assert!(matches!(receiver.try_recv().unwrap(), Msg::Input(bytes)
            if bytes.as_ref() == b"after exit"));
        view.command_running_disproved = false;

        // An explicit live non-Agent OSC 7501 app overrides running_program.
        feed_wire(view, cx, b"\x1b]7501;state=working:app=cargo\x07");
        view.runtime_prompt("cargo #96".into(), false, cx).unwrap();
        assert!(matches!(receiver.try_recv().unwrap(), Msg::Input(bytes)
            if bytes.as_ref() == b"cargo #96"));
    });
}

#[gpui::test]
fn working_directory_copy_preserves_prompt_selection_and_utf8(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    let prompt = "    ~    15:30:27  ";
    view.update(window, |view, cx| {
        view.process_event(TermEvent::CwdReport("/home/用户/目录 with spaces".into()), cx);
        feed(view, prompt.as_bytes());
        let mut term = view.session.as_ref().unwrap().term.lock();
        term.selection = Some(Selection::new(
            SelectionType::Lines,
            TermPoint::new(Line(0), Column(0)),
            Side::Left,
        ));
    });
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            let selected = view.session.as_ref().unwrap().term.lock().selection_to_string();
            assert!(selected.as_deref().unwrap().contains(prompt));
            assert!(view.copy_working_directory(window, cx));
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some("/home/用户/目录 with spaces".into())
            );
            assert_eq!(view.session.as_ref().unwrap().term.lock().selection_to_string(), selected);
            assert!(view.copy_selection(false, window, cx));
            assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()), selected);
            for unavailable in ["", "~", "relative/path", "/bad\npath"] {
                view.cwd = unavailable.into();
                assert!(!view.copy_working_directory(window, cx));
                assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()), selected);
            }
        });
    });
}

#[gpui::test]
fn hidden_history_compaction_is_opt_in_cancelable_and_keeps_the_session(cx: &mut TestAppContext) {
    use std::time::Duration;
    let (view, window, receiver) = open(cx);
    let original = view.update(window, |view, cx| {
        cx.global_mut::<Settings>().tab_sleep = pebrel_settings::TabSleep::Off;
        view.set_output_visible(false, cx);
        assert!(view.history_compaction.is_none());
        view.set_output_visible(true, cx);
        cx.global_mut::<Settings>().tab_sleep = pebrel_settings::TabSleep::FiveMinutes;
        feed(view, &b"scrollback\r\n".repeat(40));
        feed(view, b"\x1b[?2004h");
        view.set_output_visible(false, cx);
        assert!(view.history_compaction.is_some());
        Arc::downgrade(&view.session.as_ref().unwrap().term)
    });
    window.run_until_parked();
    window.executor().advance_clock(Duration::from_secs(299));
    window.run_until_parked();
    view.update(window, |view, cx| {
        assert!(view.history_compaction.is_some());
        view.set_output_visible(true, cx);
        assert!(view.history_compaction.is_none());
        view.set_output_visible(false, cx);
    });
    window.run_until_parked();
    window.executor().advance_clock(Duration::from_secs(300));
    window.run_until_parked();
    window.executor().advance_clock(Duration::from_secs(1));
    window.run_until_parked();
    view.update(window, |view, cx| {
        assert!(view.history_compaction.is_none());
        feed(view, b"background");
        view.process_event(TermEvent::Wakeup, cx);
        assert!(view.history_compaction.is_some());
        view.set_output_visible(true, cx);
        assert!(Arc::ptr_eq(&original.upgrade().unwrap(), &view.session.as_ref().unwrap().term));
        view.runtime_paste("resume".into(), false, InputOrigin::Program, cx).unwrap();
        assert!(matches!(receiver.try_recv().unwrap(), Msg::Input(bytes)
                if bytes.as_ref() == b"\x1b[200~resume\x1b[201~"));
    });
}

#[gpui::test]
fn hidden_compaction_retries_a_busy_terminal_without_polling_indefinitely(cx: &mut TestAppContext) {
    use std::time::Duration;
    let (view, window, _receiver) = open(cx);
    let terminal = view.update(window, |view, cx| {
        cx.global_mut::<Settings>().tab_sleep = pebrel_settings::TabSleep::FiveMinutes;
        // Two batches at 80 columns, with no more output to reschedule a missed pass.
        feed(view, &b"scrollback\r\n".repeat(80));
        view.session.as_ref().unwrap().term.clone()
    });
    let pending =
        |view: &mut TerminalView, _: &mut Context<TerminalView>| view.history_compaction.is_some();
    for hold_lock in [false, true] {
        view.update(window, |view, cx| view.set_output_visible(false, cx));
        window.run_until_parked();
        window.executor().advance_clock(Duration::from_secs(299));
        window.run_until_parked();
        let mut guard = Some(terminal.lock());
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();
        assert!(view.update(window, pending), "one missed lock must not abandon the pass");
        if !hold_lock {
            drop(guard.take());
        }
        for retry in 1..=3 {
            window.executor().advance_clock(Duration::from_millis(2));
            window.run_until_parked();
            let finished_at = if hold_lock { 3 } else { 2 };
            assert_eq!(view.update(window, pending), retry < finished_at);
        }
        drop(guard);
        view.update(window, |view, cx| view.set_output_visible(true, cx));
    }
}

#[gpui::test]
fn hidden_output_keeps_the_latest_grid_without_notifying_observers(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    window.run_until_parked();
    let notifications = Rc::new(Cell::new(0));
    let _subscription = window.update(|_, cx| {
        let notifications = notifications.clone();
        cx.observe(&view, move |_, _| notifications.set(notifications.get() + 1))
    });
    view.update(window, |view, cx| {
        // A visible but unfocused pane must still show output.
        view.cursor_window_active = false;
        view.cursor_pane_focused = false;
        view.process_event(TermEvent::Wakeup, cx);
    });
    assert_eq!(notifications.get(), 1);
    view.update(window, |view, cx| view.set_output_visible(false, cx));
    notifications.set(0);
    for index in 0..256 {
        view.update(window, |view, cx| {
            feed(view, format!("\r\x1b[2Kbackground-output-{index}").as_bytes());
            view.process_event(TermEvent::Wakeup, cx);
        });
    }
    assert_eq!(notifications.get(), 0, "hidden output must not invalidate chrome readers");
    view.update(window, |view, cx| {
        let snapshot = pebrel_terminal::render::RenderSnapshot::capture(
            &view.session.as_ref().unwrap().term.lock(),
            &pebrel_terminal::render::SnapshotConfig { rows: 24, cols: 80 },
        );
        let text: String = snapshot
            .segments
            .iter()
            .flat_map(|segment| &segment.cells)
            .map(|cell| cell.text.as_str())
            .collect();
        assert!(text.contains("background-output-255"));
        view.set_output_visible(true, cx);
    });
    assert_eq!(notifications.get(), 1, "reveal invalidates even after output has stopped");
    view.update(window, |view, cx| view.process_event(TermEvent::Wakeup, cx));
    assert_eq!(notifications.get(), 2, "visible output resumes invalidation");
}

#[gpui::test]
fn hidden_cursor_updates_do_not_schedule_ticks_or_redraws(cx: &mut TestAppContext) {
    let (view, window, _receiver) = open(cx);
    window.run_until_parked();
    view.update(window, |view, cx| {
        view.cursor_window_active = true;
        view.cursor_pane_focused = true;
        feed(view, b"\x1b[1 q");
        view.process_event(TermEvent::CursorBlinkingChange, cx);
        assert!(view.cursor_blink_tick.is_some());
        view.set_output_visible(false, cx);
        assert!(view.cursor_blink_tick.is_none());
        view.cursor_blink_paused = true;
    });
    let notifications = Rc::new(Cell::new(0));
    let _subscription = window.update(|_, cx| {
        let notifications = notifications.clone();
        cx.observe(&view, move |_, _| notifications.set(notifications.get() + 1))
    });
    for _ in 0..32 {
        view.update(window, |view, cx| {
            view.process_event(TermEvent::Wakeup, cx);
            view.process_event(TermEvent::CursorBlinkingChange, cx);
            view.process_event(TermEvent::MouseCursorDirty, cx);
            assert!(view.cursor_blink_tick.is_none());
        });
    }
    window.executor().advance_clock(TerminalView::CURSOR_BLINK_INTERVAL);
    window.run_until_parked();
    assert_eq!(notifications.get(), 0);
    view.update(window, |view, cx| view.set_output_visible(true, cx));
    window.run_until_parked();
    assert_eq!(notifications.get(), 1);
    view.update(window, |view, _| {
        assert!(view.cursor_visible);
        assert!(view.cursor_blink_tick.is_some());
        assert!(!view.cursor_blink_paused);
    });
    window.executor().advance_clock(TerminalView::CURSOR_BLINK_INTERVAL);
    window.run_until_parked();
    assert!(!view.update(window, |view, _| view.cursor_visible));
}

#[gpui::test]
fn declaring_the_same_output_visibility_does_not_start_a_redraw_loop(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    window.run_until_parked();
    let notifications = Rc::new(Cell::new(0));
    let _subscription = window.update(|_, cx| {
        let notifications = notifications.clone();
        cx.observe(&view, move |_, _| notifications.set(notifications.get() + 1))
    });
    for visible in [true, true, false, false, true, true] {
        view.update(window, |view, cx| view.set_output_visible(visible, cx));
    }
    assert_eq!(notifications.get(), 1, "only hidden-to-visible needs invalidation");
}

#[gpui::test]
fn hidden_terminals_keep_title_progress_bell_and_exit_events(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    let received = Rc::new(RefCell::new(Vec::new()));
    let _subscription = window.update(|_, cx| {
        let received = received.clone();
        cx.subscribe(&view, move |_, event, _| {
            let label = match event {
                TerminalViewEvent::TitleChanged => "title",
                TerminalViewEvent::ProgressChanged(_) => "progress",
                TerminalViewEvent::Bell => "bell",
                TerminalViewEvent::Exited => "exit",
                _ => return,
            };
            received.borrow_mut().push(label);
        })
    });
    view.update(window, |view, cx| {
        view.set_output_visible(false, cx);
        view.process_event(TermEvent::Title("background task".into()), cx);
        view.process_event(TermEvent::Progress { state: 1, value: Some(25) }, cx);
        view.process_event(TermEvent::Bell, cx);
        view.process_event(TermEvent::Exit, cx);
    });
    assert_eq!(*received.borrow(), ["title", "progress", "bell", "exit"]);
}

#[gpui::test]
fn hidden_wakeup_still_flushes_shell_commands_and_pending_enter(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    view.update(window, |view, cx| {
        view.set_output_visible(false, cx);
        view.run_command("echo background-check".into(), cx);
        assert!(receiver.try_recv().is_err(), "wait for the real prompt");
        feed(view, b"\x1b]133;A\x07user@host:/tmp$ ");
        view.process_event(TermEvent::Wakeup, cx);
        assert!(view.pending_shell_command.is_none());
        assert!(matches!(receiver.try_recv().unwrap(), Msg::Input(bytes)
            if bytes.as_ref() == b"echo background-check"));
        assert!(receiver.try_recv().is_err(), "Enter waits for echo");
        feed(view, b"echo background-check");
        view.process_event(TermEvent::Wakeup, cx);
        assert!(matches!(receiver.try_recv().unwrap(), Msg::Input(bytes)
            if bytes.as_ref() == b"\r"));
        assert!(view.pending_runtime_submit.is_none());
    });
}

#[gpui::test]
fn ssh_exit_and_failure_cancel_pending_forward_and_hide_remote_actions(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    for failed in [false, true] {
        view.update(window, |view, cx| {
            view.exited = None;
            view.ssh_destination = Some("fixture@localhost".into());
            view.apply_ssh_stage(crate::ssh_session::SshStage::Ready, cx);
            assert_eq!(view.ready_ssh_destination(), Some("fixture@localhost"));
            view.port_forward_task =
                Some(cx.spawn(async |_, _| std::future::pending::<()>().await));
            if failed {
                view.apply_ssh_stage(
                    crate::ssh_session::SshStage::Failed("disconnected".into()),
                    cx,
                );
            } else {
                view.process_event(TermEvent::Exit, cx);
            }
            assert!(view.port_forward_task.is_none());
            assert!(view.ready_ssh_destination().is_none());
        });
    }
}

/// Issue #806: a remote `rz` left the pane in ZMODEM raw mode with no way out.
#[gpui::test]
fn remote_zmodem_offer_is_cancelled_on_the_pty_and_reported_once(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    let reported = Rc::new(Cell::new(0));
    let _subscription = window.update(|_, cx| {
        let reported = reported.clone();
        cx.subscribe(&view, move |_, event, _| {
            if matches!(event, TerminalViewEvent::ZmodemCancelled) {
                reported.set(reported.get() + 1);
            }
        })
    });
    view.update(window, |view, cx| {
        let (session, writes, mut events, proxy) =
            crate::gpui_shell::terminal::session::test_session_with_events();
        view.session = Some(session);
        let mut stream = pebrel_terminal::event_loop::StreamProcessor::default();
        let wire = b"rz waiting to receive.**\x18B0100000023be50\r\x8a\x11";
        for chunk in wire.chunks(7) {
            stream.feed(&mut view.session.as_ref().unwrap().term.lock(), &proxy, chunk);
        }
        while let Ok(event) = events.try_recv() {
            view.process_event(event, cx);
        }
        let written: Vec<u8> = writes
            .try_iter()
            .flat_map(|msg| match msg {
                Msg::Input(bytes) => bytes.into_owned(),
                _ => Vec::new(),
            })
            .collect();
        assert_eq!(written, pebrel_terminal::zmodem::ABORT_SEQUENCE.as_bytes());
    });
    assert_eq!(reported.get(), 1);
}

#[gpui::test]
fn automatic_sleep_only_counts_uninterrupted_hidden_idle_time(cx: &mut TestAppContext) {
    use std::time::Duration;
    let (view, window, receiver) = open(cx);
    let timeout = Duration::from_secs(300);
    view.update(window, |view, cx| {
        view.sleep_idle_since = std::time::Instant::now() - timeout;
        assert!(!view.has_been_idle_for(timeout));
        view.set_output_visible(false, cx);
        assert!(!view.has_been_idle_for(timeout));
        view.sleep_idle_since = std::time::Instant::now() - timeout;
        assert!(view.has_been_idle_for(timeout));
        view.process_event(TermEvent::Wakeup, cx);
        assert!(!view.has_been_idle_for(timeout));
        view.sleep_idle_since = std::time::Instant::now() - timeout;
        feed(view, b"\x1b[?2004h");
        view.runtime_paste("draft".into(), false, InputOrigin::Program, cx).unwrap();
        assert!(matches!(receiver.try_recv().unwrap(), Msg::Input(bytes)
            if bytes.as_ref() == b"\x1b[200~draft\x1b[201~"));
        assert!(!view.has_been_idle_for(timeout));
        assert!(view.sleep_candidate().is_none());
    });
}

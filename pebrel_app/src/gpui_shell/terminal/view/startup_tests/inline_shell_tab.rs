use super::*;
use crate::display::CompletionStyle;

fn input(receiver: &Receiver<Msg>) -> Vec<u8> {
    receiver
        .try_iter()
        .filter_map(|message| match message {
            Msg::Input(bytes) => Some(bytes.into_owned()),
            _ => None,
        })
        .flatten()
        .collect()
}

#[gpui::test]
fn inline_history_keeps_right_acceptance_but_yields_both_tabs(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    let (session, receiver, _events, proxy) = session::test_session_with_events();
    view.update(window, |view, cx| {
        view.session = Some(session);
        let settings = cx.global_mut::<Settings>();
        settings.ghost = true;
        settings.completion_style = CompletionStyle::Inline;
        settings.inline_shell_tab = true;
        view.apply_settings(cx);
        let scope = crate::nebula_history::HistoryScope::Wsl("issue1300-inline".into());
        view.suggest.suggest_env = crate::display::SuggestEnv::Shell { scope };
        // A plain prompt requires OSC 133;B once shell completion clears the key mirror.
        let mut stream = pebrel_terminal::event_loop::StreamProcessor::default();
        stream.feed(
            &mut view.session.as_ref().unwrap().term.lock(),
            &proxy,
            b"\x1b]133;A\x07$ \x1b]133;B\x07tool.exe --option value",
        );
        view.commit_line(cx);
        stream.feed(
            &mut view.session.as_ref().unwrap().term.lock(),
            &proxy,
            b"\r\n\x1b]133;A\x07$ \x1b]133;B\x07tool",
        );
        refresh_completion_from_grid(view, cx);
    });
    window.run_until_parked();
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            assert_eq!(view.suggest.suggestion, ".exe --option value");
            assert!(view.suggest.completion_items.is_empty());
            view.marked_text = Some("输入法".into());
            view.on_terminal_tab(&TerminalTab, window, cx);
            view.on_terminal_back_tab(&TerminalBackTab, window, cx);
            assert!(input(&receiver).is_empty());
            assert_eq!(view.suggest.suggestion, ".exe --option value");
            view.marked_text = None;
            view.on_terminal_tab(&TerminalTab, window, cx);
            assert_eq!(input(&receiver), b"\t");
            assert!(view.suggest.suggestion.is_empty());
            assert!(!view.suggest.completion_popup_requested);
            refresh_completion_from_grid(view, cx);
        });
    });
    window.run_until_parked();
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            assert_eq!(view.suggest.suggestion, ".exe --option value");
            let term = view.session.as_ref().unwrap().term.clone();
            let start = term.lock().nebula_prompt_input_point().expect("Tab lost input boundary");
            view.on_terminal_back_tab(&TerminalBackTab, window, cx);
            assert_eq!(input(&receiver), b"\x1b[Z");
            assert_eq!(term.lock().nebula_prompt_input_point(), Some(start));
            assert!(view.suggest.completion_items.is_empty());
            refresh_completion_from_grid(view, cx);
        });
    });
    window.run_until_parked();
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            assert_eq!(view.suggest.suggestion, ".exe --option value");
            view.on_key_down(
                &KeyDownEvent {
                    keystroke: gpui::Keystroke::parse("right").unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                },
                window,
                cx,
            );
            assert_eq!(input(&receiver), b".exe --option value");
            assert!(!view.suggest.completion_popup_requested);
        });
    });
}

#[gpui::test]
fn shell_tab_uses_negotiated_encoding_without_querying_a_ready_editor(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.ghost_enabled = true;
            view.completion_style = CompletionStyle::Inline;
            view.inline_shell_tab = true;
            view.completion_editor.advertise("pwsh:fixture");
            feed(view, b"\x1b[?9001hPS> ");
            for name in ["tab", "tab", "shift-tab"] {
                view.session.as_ref().unwrap().term.lock().nebula_add_prompt_mark();
                let key = gpui::Keystroke::parse(name).unwrap();
                let expected = keymap::encode(&key, &view.term_mode()).unwrap();
                if crate::platform::Platform::current() == crate::platform::Platform::Windows {
                    assert!(expected.starts_with(b"\x1b[9;"));
                }
                if key.modifiers.shift {
                    view.on_terminal_back_tab(&TerminalBackTab, window, cx);
                } else {
                    view.on_terminal_tab(&TerminalTab, window, cx);
                }
                assert_eq!(input(&receiver), expected);
                assert!(!view.completion_editor.is_querying());
                assert!(view.editor_query_task.is_none());
                assert!(!view.suggest.completion_popup_requested);
            }
            cx.global_mut::<Settings>().inline_shell_tab = false;
            cx.global_mut::<Settings>().completion_style = CompletionStyle::Inline;
            cx.global_mut::<Settings>().ghost = true;
            view.apply_settings(cx);
            view.suggest.suggestion = " original".into();
            view.on_terminal_tab(&TerminalTab, window, cx);
            assert_eq!(input(&receiver), b" original");
        });
    });
}

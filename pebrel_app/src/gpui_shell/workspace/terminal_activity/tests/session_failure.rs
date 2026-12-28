//! Exercise exit routing, retained diagnostics and recovery through the real workspace.

use super::*;

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    super::draw(cx);
}

fn draw_controls(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| {
        // GPUI replays cached paint/listeners, but not debug selector bounds.
        // Refresh only for control geometry; output assertions use normal draws.
        window.refresh();
        window.draw(cx).clear(cx);
    });
}

fn exit(view: &Entity<TerminalView>, code: u32, cx: &mut VisualTestContext) {
    view.update(cx, |view, cx| {
        let status = crate::platform::process::test_exit_status(code);
        view.remote_files_test_event(Event::ChildExit(status), cx);
        view.remote_files_test_event(Event::Exit, cx);
    });
    draw(cx);
}

#[gpui::test]
fn failed_startup_keeps_last_tab_diagnostics_and_shell_choice(cx: &mut TestAppContext) {
    let (workspace, terminals, _, mut window) = open_painted_workspace(&[1], cx);
    let terminal = &terminals[0];
    terminal.update(&mut window, |view, _| {
        feed(view, b"\r\nfixture launcher: distribution does not exist\r\n");
    });
    let launch = terminal.read_with(&window, |view, _| view.session_launch.clone());
    exit(terminal, 1, &mut window);
    assert!(terminal.read_with(&window, |view, _| view.local_session_failed()));
    let output = painted(terminal, &mut window);
    // PaintedSnapshot concatenates painted cells, excluding blank cells.
    assert!(output.text.contains("distributiondoesnotexist"), "painted: {:?}", output.text);
    workspace.update(&mut window, |workspace, cx| {
        assert_eq!(workspace.tabs.len(), 1);
        assert!(workspace.locate_pane(terminal.entity_id()).is_some());
        assert_eq!(terminal.read(cx).session_launch, launch);
        // Retaining a view must still terminate runtime waiters for this process.
        let snapshot =
            workspace.runtime_hub.publish(crate::runtime_api::RuntimeSnapshot::new(0, Vec::new()));
        assert_eq!(snapshot.pane_lifecycles.len(), 1);
        assert_eq!(snapshot.pane_lifecycles[0].pane_id, terminal.read(cx).pane_id);
        assert_eq!(
            snapshot.pane_lifecycles[0].event,
            crate::runtime_api::RuntimePaneLifecycleKind::Exited,
        );
    });

    for width in [420.0, 1000.0] {
        window.simulate_resize(size(px(width), px(700.0)));
        draw_controls(&mut window);
        let banner = window.debug_bounds("failed-session").unwrap();
        for selector in ["failed-session-choose-shell", "failed-session-close"] {
            let bounds = window.debug_bounds(selector).unwrap();
            assert!(bounds.size.height >= px(32.0));
            assert!(banner.contains(&bounds.origin) && banner.contains(&bounds.bottom_right()));
        }
    }
    let choose = window.debug_bounds("failed-session-choose-shell").unwrap().center();
    window.simulate_mouse_move(choose, None, Modifiers::default());
    draw(&mut window);
    window.simulate_click(choose, Modifiers::default());
    draw(&mut window);
    workspace.read_with(&window, |workspace, _| {
        assert!(workspace.shell_picker_open && workspace.command_palette_open);
        assert_eq!(workspace.tabs.len(), 1, "choosing a shell is explicit, not an automatic retry");
    });
    window.simulate_keystrokes("escape");
    workspace.read_with(&window, |workspace, _| assert!(!workspace.command_palette_open));
    // macOS keeps Ctrl+K for the terminal; its application shortcut is Cmd+K.
    let shortcut = if crate::platform::Platform::current() == crate::platform::Platform::MacOS {
        "cmd-k"
    } else {
        "ctrl-k"
    };
    window.simulate_keystrokes(shortcut);
    workspace.read_with(&window, |workspace, _| {
        assert!(workspace.shell_picker_open && workspace.command_palette_open);
    });
}

#[gpui::test]
fn successful_exit_still_closes_the_tab(cx: &mut TestAppContext) {
    let (workspace, terminals, _, mut window) = open_painted_workspace(&[1, 1], cx);
    exit(&terminals[0], 0, &mut window);
    workspace.read_with(&window, |workspace, _| {
        assert_eq!(workspace.tabs.len(), 1);
        assert!(workspace.locate_pane(terminals[0].entity_id()).is_none());
        assert!(workspace.locate_pane(terminals[1].entity_id()).is_some());
    });
}

fn close_from_open_tab_menu_after_exit(exited: usize, cx: &mut TestAppContext) {
    let (workspace, terminals, receivers, mut window) = open_painted_workspace(&[1, 1, 2], cx);
    for terminal in &terminals {
        terminal.update(&mut window, |view, _| view.running_program = None);
    }
    draw_controls(&mut window);
    let row = window.debug_bounds("sidebar-tab-1").unwrap().center();
    window.simulate_mouse_down(row, MouseButton::Right, Modifiers::default());
    window.simulate_mouse_up(row, MouseButton::Right, Modifiers::default());
    draw_controls(&mut window);
    assert!(window.debug_bounds("tab-menu-panel").is_some());

    // A successful child exit refocuses the terminal, but the menu is still clickable.
    exit(&terminals[exited], 0, &mut window);
    workspace.read_with(&window, |workspace, _| {
        assert_eq!(workspace.tabs.len(), 2);
        assert_eq!(workspace.locate_pane(terminals[2].entity_id()).unwrap().0, 1);
    });
    draw_controls(&mut window);
    // Close follows Rename on a plain terminal without sleep or AI actions.
    let close = window.debug_bounds("tab-menu-row-10").expect("visible Close row");
    window.simulate_click(close.center(), Modifiers::default());
    window.run_until_parked();
    if exited == 0 {
        assert!(receivers[1].try_iter().any(|message| matches!(message, Msg::Shutdown)));
    }
    workspace.read_with(&window, |workspace, _| {
        assert!(workspace.tab_menu.is_none());
        assert!(workspace.locate_pane(terminals[1].entity_id()).is_none());
        for (terminal, receiver) in terminals.iter().zip(&receivers).skip(2) {
            assert!(workspace.locate_pane(terminal.entity_id()).is_some());
            assert!(!receiver.try_iter().any(|message| matches!(message, Msg::Shutdown)));
        }
        assert_eq!(workspace.locate_pane(terminals[0].entity_id()).is_none(), exited == 0);
    });
}

#[gpui::test]
fn tab_menu_close_follows_the_target_when_an_earlier_tab_exits(cx: &mut TestAppContext) {
    close_from_open_tab_menu_after_exit(0, cx);
}

#[gpui::test]
fn tab_menu_close_ignores_the_replacement_when_its_target_exits(cx: &mut TestAppContext) {
    close_from_open_tab_menu_after_exit(1, cx);
}

fn release_close_over_replacement(top: bool, remove: bool, cx: &mut TestAppContext) {
    let (workspace, terminals, receivers, mut window) = open_painted_workspace(&[1, 2, 1], cx);
    for terminal in &terminals {
        terminal.update(&mut window, |view, _| view.running_program = None);
    }
    let (row_selector, button) = if top {
        workspace.update(&mut window, |workspace, cx| {
            workspace.tabs_position = pebrel_settings::TabsPositionName::Top;
            cx.notify();
        });
        ("top-tab-0", "top-close-tab-0")
    } else {
        ("sidebar-tab-0", "sidebar-close-tab-0")
    };
    draw_controls(&mut window);
    let row = window.debug_bounds(row_selector).unwrap().center();
    window.simulate_mouse_move(row, None, Modifiers::default());
    draw_controls(&mut window);
    let position = window.debug_bounds(button).unwrap().center();
    window.simulate_mouse_move(position, None, Modifiers::default());
    window.simulate_mouse_down(position, MouseButton::Left, Modifiers::default());
    if remove {
        exit(&terminals[0], 0, &mut window);
    } else {
        window.update(|window, cx| {
            workspace.update(cx, |w, cx| w.move_tab(0, 1, window, cx));
        });
    }
    draw_controls(&mut window);
    assert!(window.debug_bounds(button).unwrap().contains(&position));
    window.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
    draw_controls(&mut window);
    workspace.read_with(&window, |workspace, _| {
        assert_eq!(workspace.tabs.len(), if remove { 2 } else { 3 });
        for index in [1, 2] {
            assert_eq!(workspace.locate_pane(terminals[index].entity_id()).unwrap().0, 0);
            assert!(!receivers[index].try_iter().any(|msg| matches!(msg, Msg::Shutdown)));
        }
    });
    // A new deliberate press still owns the replacement's close control.
    window.simulate_click(position, Modifiers::default());
    draw(&mut window);
    for index in [1, 2] {
        assert!(receivers[index].try_iter().any(|msg| matches!(msg, Msg::Shutdown)));
    }
}

#[gpui::test]
fn sidebar_press_cannot_close_a_replacement_after_exit_or_move(cx: &mut TestAppContext) {
    for remove in [true, false] {
        release_close_over_replacement(false, remove, cx);
    }
}

#[gpui::test]
fn top_press_cannot_close_a_replacement_after_exit_or_move(cx: &mut TestAppContext) {
    for remove in [true, false] {
        release_close_over_replacement(true, remove, cx);
    }
}

#[gpui::test]
fn a_retired_listener_cannot_close_the_tab_now_at_its_index(cx: &mut TestAppContext) {
    let (workspace, terminals, receivers, mut window) = open_painted_workspace(&[1, 2], cx);
    for terminal in &terminals {
        terminal.update(&mut window, |view, _| view.running_program = None);
    }
    window.update(|window, cx| {
        workspace.update(cx, |workspace, cx| {
            let owner = workspace.tab_control_id(0).unwrap().to_owned();
            workspace.move_tab(0, 1, window, cx);
            workspace.close_presented_tab(0, &owner, window, cx);
            assert_eq!(workspace.tabs.len(), 2);
            assert_eq!(workspace.tab_control_id(1), Some(owner.as_str()));
        });
    });
    for receiver in receivers {
        assert!(!receiver.try_iter().any(|msg| matches!(msg, Msg::Shutdown)));
    }
}

fn add_fixture_split(
    workspace: &Entity<NebulaWorkspace>,
    window: &mut VisualTestContext,
) -> (Entity<TerminalView>, Receiver<Msg>) {
    window.update(|window, cx| {
        workspace.update(cx, |workspace, cx| {
            let pane = workspace.new_pane(
                (40, 24),
                TerminalLaunch::Local {
                    cwd: None,
                    shell: Some(pebrel_terminal::tty::Shell::new(
                        "pebrel-test-missing-shell-executable".into(),
                        Vec::new(),
                    )),
                    shell_name: None,
                },
                None,
                window,
                cx,
            );
            let view = pane.view.clone();
            let receiver = view.update(cx, |view, _| {
                let receiver = view.install_completion_test_session();
                view.running_program = Some("pi".into());
                receiver
            });
            let WorkspaceTab::Terminal { panes, tree, focused, .. } = &mut workspace.tabs[0] else {
                panic!("expected terminal tab")
            };
            assert!(tree.split_leaf(*focused, pane.id, SplitDirection::LeftRight, 0.5));
            panes.push(pane);
            cx.notify();
            (view, receiver)
        })
    })
}

#[gpui::test]
fn busy_tab_confirmation_cannot_include_a_later_split(cx: &mut TestAppContext) {
    let (workspace, terminals, receivers, mut window) = open_painted_workspace(&[1, 1], cx);
    let ask = |window: &mut VisualTestContext| {
        window.update(|window, cx| {
            workspace.update(cx, |workspace, cx| workspace.request_close_tab(0, window, cx));
        });
        draw_controls(window);
    };
    let confirm = |window: &mut VisualTestContext| {
        draw_controls(window);
        let button = window.debug_bounds("confirm-dialog-ok").expect("busy tab");
        window.simulate_click(button.center(), Modifiers::default());
        window.run_until_parked();
    };
    ask(&mut window);
    let (split, receiver) = add_fixture_split(&workspace, &mut window);
    confirm(&mut window);
    workspace.read_with(&window, |workspace, _| {
        assert_eq!(workspace.tabs.len(), 2);
        for view in [&terminals[0], &split] {
            assert_eq!(workspace.locate_pane(view.entity_id()).unwrap().0, 0);
        }
    });
    for channel in [&receivers[0], &receiver] {
        assert!(!channel.try_iter().any(|msg| matches!(msg, Msg::Shutdown)));
    }
    // A fresh confirmation covers both, but never the unrelated tab.
    ask(&mut window);
    confirm(&mut window);
    for channel in [&receivers[0], &receiver] {
        assert!(channel.try_iter().any(|msg| matches!(msg, Msg::Shutdown)));
    }
    assert!(!receivers[1].try_iter().any(|msg| matches!(msg, Msg::Shutdown)));
    assert_eq!(workspace.read_with(&window, |workspace, _| workspace.tabs.len()), 1);
}

#[gpui::test]
fn busy_window_confirmation_rejects_same_count_replacement_before_session_save(
    cx: &mut TestAppContext,
) {
    let (workspace, terminals, receivers, mut window) = open_painted_workspace(&[2, 1], cx);
    let handle = window.update(|window, cx| {
        workspace.update(cx, |workspace, cx| {
            assert!(!workspace.close_window_after_documents(window, cx));
        });
        window.window_handle()
    });
    draw_controls(&mut window);
    exit(&terminals[1], 0, &mut window);
    let (split, receiver) = add_fixture_split(&workspace, &mut window);
    draw_controls(&mut window);
    let button = window.debug_bounds("busy-window-force").expect("busy window");
    window.simulate_click(button.center(), Modifiers::default());
    window.run_until_parked();
    assert!(cx.windows().contains(&handle));
    workspace.read_with(&window, |workspace, _| {
        assert!(!workspace.window_close_confirm_open && !workspace.window_close_pending);
        assert_eq!(workspace.tabs.len(), 2);
        assert!(workspace.locate_pane(split.entity_id()).is_some());
    });
    for channel in [&receivers[0], &receiver, &receivers[2]] {
        assert!(!channel.try_iter().any(|msg| matches!(msg, Msg::Shutdown)));
    }
}

fn confirm_close_waiting_for_identity(
    workspace: &Entity<NebulaWorkspace>,
    terminal: &Entity<TerminalView>,
    window: &mut VisualTestContext,
) -> gpui::AnyWindowHandle {
    terminal.update(window, |view, _| view.running_program = Some("pi".into()));
    let handle = window.update(|window, cx| {
        workspace.update(cx, |workspace, cx| {
            assert!(!workspace.close_window_after_documents(window, cx));
        });
        window.window_handle()
    });
    draw_controls(window);
    let force = window.debug_bounds("busy-window-force").expect("busy window confirmation");
    window.simulate_click(force.center(), Modifiers::default());
    window.run_until_parked();
    assert!(workspace.read_with(window, |workspace, _| workspace.window_close_pending));
    assert!(terminal.read_with(window, |view, _| view.ai_session_save_pending()));
    handle
}

fn finish_identity_wait(terminal: &Entity<TerminalView>, window: &mut VisualTestContext) {
    terminal.update(window, |view, cx| {
        view.seed_ai_session("pi".into(), "test-session".into(), cx);
        assert!(!view.ai_session_save_pending());
    });
    // Advance the session-ID poll, not the three-second fallback prompt.
    window.executor().advance_clock(Duration::from_millis(25));
}

#[gpui::test]
fn pending_window_close_rejects_a_replacement_even_at_the_same_count(cx: &mut TestAppContext) {
    let (workspace, terminals, _receivers, mut window) = open_painted_workspace(&[1, 1], cx);
    let handle = confirm_close_waiting_for_identity(&workspace, &terminals[0], &mut window);
    exit(&terminals[1], 0, &mut window);
    let directory = tempfile::tempdir().unwrap();
    let (replacement, receiver) = window.update(|window, cx| {
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.window_close_pending);
            workspace.add_terminal_with(
                crate::session::LaunchSession::Shell {
                    name: "fixture".into(),
                    program: directory.path().join("missing-shell").to_string_lossy().into_owned(),
                    args: Vec::new(),
                },
                Some(directory.path().to_owned()),
                None,
                window,
                cx,
            );
            let view = workspace.tabs[workspace.active].focused_view().unwrap().clone();
            let receiver = view.update(cx, |view, _| {
                let receiver = view.install_completion_test_session();
                view.running_program = Some("build".into());
                receiver
            });
            (view, receiver)
        })
    });
    finish_identity_wait(&terminals[0], &mut window);
    cx.run_until_parked();
    assert!(cx.windows().contains(&handle));
    workspace.read_with(&window, |workspace, _| {
        assert!(!workspace.window_close_pending);
        assert_eq!(workspace.tabs.len(), 2);
        assert!(workspace.locate_pane(replacement.entity_id()).is_some());
    });
    assert!(!receiver.try_iter().any(|message| matches!(message, Msg::Shutdown)));
}

#[gpui::test]
fn pending_window_close_allows_exit_and_reordering_of_approved_views(cx: &mut TestAppContext) {
    let (workspace, terminals, _receivers, mut window) = open_painted_workspace(&[1, 1, 1], cx);
    let handle = confirm_close_waiting_for_identity(&workspace, &terminals[0], &mut window);
    exit(&terminals[1], 0, &mut window);
    window.update(|window, cx| {
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.window_close_pending);
            assert_eq!(workspace.tabs.len(), 2);
            workspace.move_tab(0, 1, window, cx);
            assert_eq!(workspace.tabs[1].focused_view(), Some(&terminals[0]));
        });
    });
    finish_identity_wait(&terminals[0], &mut window);
    cx.run_until_parked();
    assert!(!cx.windows().contains(&handle));
}

#[gpui::test]
fn held_exit_keeps_output_and_records_exit_until_explicitly_closed(cx: &mut TestAppContext) {
    let (workspace, terminals, _, mut window) = open_painted_workspace(&[1, 1], cx);
    let terminal = &terminals[0];
    terminal.update(&mut window, |view, _| view.hold_on_exit());
    exit(terminal, 0, &mut window);
    assert!(!terminal.read_with(&window, |view, _| view.local_session_failed()));
    assert!(painted(terminal, &mut window).text.contains("cache-output"));
    workspace.update(&mut window, |workspace, cx| {
        assert_eq!(workspace.tabs.len(), 2);
        let snapshot =
            workspace.runtime_hub.publish(crate::runtime_api::RuntimeSnapshot::new(0, Vec::new()));
        assert_eq!(snapshot.pane_lifecycles.len(), 1);
        assert_eq!(snapshot.pane_lifecycles[0].pane_id, terminal.read(cx).pane_id);
        assert_eq!(
            snapshot.pane_lifecycles[0].event,
            crate::runtime_api::RuntimePaneLifecycleKind::Exited,
        );
    });
    // Holding one launch must not change the ordinary pane's exit behavior.
    exit(&terminals[1], 0, &mut window);
    workspace.read_with(&window, |workspace, _| {
        assert_eq!(workspace.tabs.len(), 1);
        assert!(workspace.locate_pane(terminal.entity_id()).is_some());
    });
    terminal.update(&mut window, |_, cx| cx.emit(TerminalViewEvent::RequestClose));
    cx.run_until_parked();
    cx.update(|cx| assert!(workspace.read(cx).tabs.is_empty()));
}

#[gpui::test]
fn held_nonzero_exit_after_input_keeps_the_pane(cx: &mut TestAppContext) {
    let (workspace, terminals, _, mut window) = open_painted_workspace(&[1], cx);
    terminals[0].update(&mut window, |view, _| view.hold_on_exit());
    window.simulate_keystrokes("x");
    exit(&terminals[0], 1, &mut window);
    assert!(!terminals[0].read_with(&window, |view, _| view.local_session_failed()));
    workspace.read_with(&window, |workspace, _| assert_eq!(workspace.tabs.len(), 1));
}

#[gpui::test]
fn nonzero_exit_after_user_input_still_closes_the_tab(cx: &mut TestAppContext) {
    let (workspace, terminals, _, mut window) = open_painted_workspace(&[1, 1], cx);
    window.simulate_keystrokes("x");
    exit(&terminals[0], 1, &mut window);
    workspace.read_with(&window, |workspace, _| {
        assert_eq!(workspace.tabs.len(), 1);
        assert!(workspace.locate_pane(terminals[0].entity_id()).is_none());
    });
}

#[gpui::test]
fn nonzero_exit_at_a_reported_prompt_is_not_a_startup_failure(cx: &mut TestAppContext) {
    let (workspace, terminals, _, mut window) = open_painted_workspace(&[1, 1], cx);
    terminals[0].update(&mut window, |view, _| {
        // The stream processor applies OSC 133;A through this core boundary;
        // the bare VT parser used by the painting fixture does not process OSC 133.
        view.session.as_ref().unwrap().term.lock().nebula_add_prompt_mark();
        feed(view, b"$ ");
    });
    exit(&terminals[0], 1, &mut window);
    workspace.read_with(&window, |workspace, _| {
        assert_eq!(workspace.tabs.len(), 1);
        assert!(workspace.locate_pane(terminals[0].entity_id()).is_none());
    });
}

#[gpui::test]
fn pty_failure_keeps_output_even_after_input_and_can_be_closed(cx: &mut TestAppContext) {
    let (workspace, terminals, _, mut window) = open_painted_workspace(&[1, 1], cx);
    window.simulate_keystrokes("x");
    terminals[0].update(&mut window, |view, cx| {
        view.remote_files_test_event(Event::PtyFailure("fixture read failure".into()), cx);
        view.remote_files_test_event(Event::Exit, cx);
    });
    draw(&mut window);
    assert!(terminals[0].read_with(&window, |view, _| view.local_session_failed()));
    assert!(painted(&terminals[0], &mut window).text.contains("cache-output"));
    workspace.read_with(&window, |workspace, _| assert_eq!(workspace.tabs.len(), 2));
    draw_controls(&mut window);
    let close = window.debug_bounds("failed-session-close").unwrap().center();
    window.simulate_click(close, Modifiers::default());
    draw(&mut window);
    workspace.read_with(&window, |workspace, _| {
        assert_eq!(workspace.tabs.len(), 1);
        assert!(workspace.locate_pane(terminals[0].entity_id()).is_none());
    });
}

#[gpui::test]
fn missing_restored_executable_keeps_its_identity_and_recovery_controls(cx: &mut TestAppContext) {
    let (workspace, _, _, mut window) = open_painted_workspace(&[1], cx);
    let saved: crate::session::TabSession = serde_json::from_value(serde_json::json!({
        "cwd": "",
        "launch": {
            "kind": "shell",
            "name": "Removed shell",
            "program": "pebrel-test-missing-shell-executable",
            "args": []
        }
    }))
    .unwrap();
    window.update(|window, cx| {
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.restore_tab(&saved, false, window, cx));
            workspace.activate_tab(1, window, cx);
        });
    });
    draw(&mut window);
    workspace.read_with(&window, |workspace, cx| {
        assert_eq!(workspace.tabs.len(), 2);
        let terminal = workspace.tabs[1].focused_view().unwrap().read(cx);
        assert!(terminal.local_session_failed());
        assert_eq!(Some(&terminal.session_launch), saved.launch.as_ref());
    });
    draw_controls(&mut window);
    assert!(window.debug_bounds("failed-session-choose-shell").is_some());
}

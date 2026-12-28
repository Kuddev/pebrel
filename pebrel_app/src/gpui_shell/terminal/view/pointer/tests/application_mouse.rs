//! Exercise real GPUI hit testing and the bytes delivered to the session.
use super::*;

const FULLSCREEN: &[u8] = b"\x1b[?1049h\x1b[?1002h\x1b[?1006hhello world";

fn input(receiver: &std::sync::mpsc::Receiver<Msg>) -> Vec<Vec<u8>> {
    receiver
        .try_iter()
        .filter_map(|message| match message {
            Msg::Input(bytes) => Some(bytes.into_owned()),
            _ => None,
        })
        .collect()
}

#[gpui::test]
fn forwarded_wheel_waits_for_output_but_local_history_redraws_immediately(cx: &mut TestAppContext) {
    use super::super::super::startup_tests::feed;

    let (view, mut window, receiver) = link_fixture(cx, FULLSCREEN);
    let position = cell(&view, &window, 2);
    let height = view.read_with(&window, |view, _| view.line_height);
    window.simulate_mouse_move(position, None, Modifiers::default());
    window.run_until_parked();
    let notifications = Rc::new(Cell::new(0));
    let _subscription = window.update(|_, cx| {
        let count = notifications.clone();
        cx.observe(&view, move |_, _| count.set(count.get() + 1))
    });
    let wheel = || ScrollWheelEvent {
        position,
        delta: gpui::ScrollDelta::Pixels(point(px(0.0), height)),
        touch_phase: gpui::TouchPhase::Moved,
        ..Default::default()
    };

    window.simulate_event(wheel());
    assert_eq!(input_bytes(&receiver), b"\x1b[<64;3;1M");
    assert_eq!(notifications.get(), 0, "mouse reporting leaves the grid unchanged");

    view.update(&mut window, |view, _| feed(view, b"\x1b[?1002l\x1b[?1007h"));
    for (program, expected) in [("codex", b"\x1b[A".as_slice()), ("pi", b"\x1b[5~")] {
        view.update(&mut window, |view, _| {
            view.running_program = Some(program.into());
            view.command_running_disproved = false;
        });
        window.simulate_event(wheel());
        assert_eq!(input_bytes(&receiver), expected);
        assert_eq!(notifications.get(), 0, "sending a key must not redraw the old grid");
    }

    view.update(&mut window, |view, cx| {
        feed(view, b"updated");
        view.process_event(TermEvent::Wakeup, cx);
    });
    assert_eq!(notifications.replace(0), 1, "PTY output still invalidates the view");

    view.update(&mut window, |view, _| {
        feed(view, b"\x1b[?1049l");
        feed(view, &b"line\r\n".repeat(100));
    });
    window.simulate_event(wheel());
    assert_eq!(view.read_with(&window, |view, _| view.scroll_state().0), 1);
    assert_eq!(notifications.replace(0), 1, "local scrollback does not wait for PTY output");
    assert!(input(&receiver).is_empty());

    // Reporting on the main screen: the top row belongs to scrollback,
    // the row just below it maps to the application's first row.
    view.update(&mut window, |view, _| feed(view, b"\x1b[?1002h\x1b[?1006h"));
    window.simulate_event(wheel());
    assert!(input(&receiver).is_empty());
    let mut live = wheel();
    live.position.y += height;
    window.simulate_event(live);
    assert_eq!(input_bytes(&receiver), b"\x1b[<64;3;1M");
    assert_eq!(view.read_with(&window, |view, _| view.scroll_state().0), 1);
    assert_eq!(notifications.get(), 0);
}

#[gpui::test]
fn hover_rechecks_tracking_and_generation_before_enqueue(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = link_fixture(cx, b"\x1b[?1003h\x1b[?1006h");
    let position = cell(&view, &window, 2);
    for transition in [
        b"\x1b[?1003l".as_slice(),
        b"\x1b[?1002h", // Drag-only tracking keeps the generation but disallows hover.
        b"\x1b[?1003l\x1b[?1003h",
        b"\x1b[?1006l\x1b[?1006h",
    ] {
        view.update(&mut window, |view, _| {
            let generation = view.session.as_ref().unwrap().term.lock().mouse_input_generation();
            let (point, _) = view.grid_point(position);
            // Deterministically interleave PTY output with the in-flight move.
            super::super::super::startup_tests::feed(view, transition);
            view.send_hover_report(point, generation, &Modifiers::default());
            assert!(input(&receiver).is_empty(), "stale hover survived {transition:?}");
            super::super::super::startup_tests::feed(view, b"\x1b[?1003h");
        });
    }
    // Dropping a stale event must not consume the first real move in that cell.
    window.simulate_mouse_move(position, None, Modifiers::default());
    assert_eq!(input(&receiver), vec![b"\x1b[<35;3;1M".to_vec()]);
}

#[gpui::test]
fn application_drag_releases_outside_the_pane(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = link_fixture(cx, FULLSCREEN);
    let start = cell(&view, &window, 1);
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    draw(&mut window);
    // The input control above the terminal owns this hitbox.
    let outside = point(start.x, px(10.0));
    window.simulate_mouse_move(outside, Some(MouseButton::Left), Modifiers::default());
    window.simulate_mouse_up(outside, MouseButton::Left, Modifiers::default());
    let reports = input(&receiver);
    assert_eq!(reports.first().unwrap(), b"\x1b[<0;2;1M");
    assert_eq!(reports.last().unwrap(), b"\x1b[<0;2;1m");
    assert_eq!(reports.iter().filter(|r| r.ends_with(b"m")).count(), 1);
}

#[gpui::test]
fn application_drag_keeps_ownership_when_shift_changes(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = link_fixture(cx, FULLSCREEN);
    let start = cell(&view, &window, 1);
    let end = cell(&view, &window, 6);
    let shift = Modifiers { shift: true, ..Modifiers::default() };
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    window.simulate_mouse_move(end, Some(MouseButton::Left), shift);
    window.simulate_mouse_up(end, MouseButton::Left, shift);
    assert_eq!(
        input(&receiver),
        vec![b"\x1b[<0;2;1M".to_vec(), b"\x1b[<36;7;1M".to_vec(), b"\x1b[<4;7;1m".to_vec(),]
    );
    view.read_with(&window, |view, _| assert!(view.selection_is_empty()));
}

#[gpui::test]
fn foreign_drag_and_release_do_not_reach_application(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = link_fixture(cx, FULLSCREEN);
    let end = cell(&view, &window, 6);
    for button in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] {
        window.simulate_mouse_down(point(end.x, px(10.0)), button, Modifiers::default());
        window.simulate_mouse_move(end, Some(button), Modifiers::default());
        window.simulate_mouse_up(end, button, Modifiers::default());
        assert!(input(&receiver).is_empty(), "{button:?} needs a press in this application");
    }
}

#[gpui::test]
fn focus_loss_releases_application_once(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = link_fixture(cx, FULLSCREEN);
    let start = cell(&view, &window, 1);
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    window.deactivate_window();
    window.run_until_parked();
    assert_eq!(input(&receiver), vec![b"\x1b[<0;2;1M".to_vec(), b"\x1b[<0;2;1m".to_vec()]);
    window.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
    assert!(input(&receiver).is_empty(), "a late release must not be sent twice");
}

#[gpui::test]
fn native_shift_selection_does_not_turn_into_application_drag(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = link_fixture(cx, FULLSCREEN);
    let start = cell(&view, &window, 0);
    let end = cell(&view, &window, 5);
    window.simulate_mouse_down(
        start,
        MouseButton::Left,
        Modifiers { shift: true, ..Modifiers::default() },
    );
    window.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
    window.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    assert!(input(&receiver).is_empty());
    view.read_with(&window, |view, _| assert!(!view.selection_is_empty()));
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    window.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
    view.read_with(&window, |view, _| {
        assert!(view.selection_is_empty(), "the TUI owns the new selection")
    });
    assert_eq!(input(&receiver).len(), 2);
}

#[gpui::test]
fn application_mode_round_trip_expires_the_old_gesture(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = link_fixture(cx, FULLSCREEN);
    let start = cell(&view, &window, 1);
    for transition in [
        b"\x1b[?1002l\x1b[?1002h".as_slice(),
        b"\x1b[?1006l\x1b[?1006h",
        b"\x1b[?1049l\x1b[?1049h",
        b"\x1bc\x1b[?1002h\x1b[?1006h",
    ] {
        window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        assert_eq!(input(&receiver).len(), 1);
        view.update(&mut window, |view, _| {
            super::super::super::startup_tests::feed(view, transition)
        });
        window.simulate_mouse_move(
            cell(&view, &window, 4),
            Some(MouseButton::Left),
            Modifiers::default(),
        );
        window.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
        assert!(input(&receiver).is_empty(), "old gesture survived {transition:?}");
    }
}

#[gpui::test]
fn changed_session_does_not_receive_old_release(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = link_fixture(cx, FULLSCREEN);
    let start = cell(&view, &window, 1);
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    assert_eq!(input(&receiver).len(), 1);
    let replacement = view.update(&mut window, |view, _| {
        let receiver = view.install_completion_test_session();
        super::super::super::startup_tests::feed(view, FULLSCREEN);
        receiver
    });
    window.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
    assert!(input(&replacement).is_empty());
}

#[gpui::test]
fn resize_and_hidden_pane_release_before_changing_coordinates(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = link_fixture(cx, FULLSCREEN);
    let start = cell(&view, &window, 1);
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    window.simulate_resize(gpui::size(px(500.0), px(400.0)));
    draw(&mut window);
    assert_eq!(input(&receiver), vec![b"\x1b[<0;2;1M".to_vec(), b"\x1b[<0;2;1m".to_vec()]);
    window.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
    assert!(input(&receiver).is_empty());
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    view.update(&mut window, |view, cx| view.set_output_visible(false, cx));
    assert_eq!(input(&receiver).len(), 2);
    window.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
    assert!(input(&receiver).is_empty());
}

#[gpui::test]
fn legacy_mouse_encoding_and_click_only_tracking_are_preserved(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = link_fixture(cx, b"\x1b[?1049h\x1b[?1000hhello");
    let start = cell(&view, &window, 1);
    let end = cell(&view, &window, 6);
    for encoding in [b"\x1b[?1005l".as_slice(), b"\x1b[?1005h"] {
        view.update(&mut window, |view, _| {
            super::super::super::startup_tests::feed(view, encoding)
        });
        window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        window.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
        window.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        assert_eq!(
            input(&receiver),
            vec![b"\x1b[M\x20\x22\x21".to_vec(), b"\x1b[M\x23\x27\x21".to_vec()]
        );
    }
}

struct Pair(Vec<Entity<TerminalView>>);

#[gpui::test]
fn application_redraw_can_reassert_tracking_without_losing_release(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = link_fixture(cx, FULLSCREEN);
    let start = cell(&view, &window, 1);
    let end = cell(&view, &window, 6);
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    view.update(&mut window, |view, _| {
        super::super::super::startup_tests::feed(
            view,
            b"\x1b[?1000h\x1b[?1002h\x1b[?1003h\x1b[?1006h",
        )
    });
    window.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
    window.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    assert_eq!(
        input(&receiver),
        vec![b"\x1b[<0;2;1M".to_vec(), b"\x1b[<32;7;1M".to_vec(), b"\x1b[<0;7;1m".to_vec(),]
    );
}

impl Render for Pair {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().flex().children(
            self.0.iter().map(|view| div().flex_1().min_w_0().h_full().child(view.clone())),
        )
    }
}

#[gpui::test]
fn application_drag_stays_with_the_original_pane(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::gpui_shell::scientific_render::init(cx);
        cx.set_global(Settings::load(pebrel_settings::ThemeName::Nord));
    });
    let mut panes = Vec::new();
    let mut receivers = Vec::new();
    let (_, window) = cx.add_window_view(|window, cx| {
        for id in 1..=2 {
            let view = cx.new(|cx| {
                TerminalView::new(
                    id,
                    (40, 24),
                    super::super::super::TerminalLaunch::Local {
                        cwd: None,
                        shell: Some(pebrel_terminal::tty::Shell::new(
                            "pebrel-test-missing-shell-executable".into(),
                            vec![],
                        )),
                        shell_name: None,
                    },
                    window,
                    cx,
                )
            });
            receivers.push(view.update(cx, |view, _| {
                let receiver = view.install_completion_test_session();
                super::super::super::startup_tests::feed(view, FULLSCREEN);
                receiver
            }));
            panes.push(view);
        }
        let pair = cx.new(|_| Pair(panes.clone()));
        Root::new(pair, window, cx)
    });
    let mut window = window.clone();
    window.simulate_resize(gpui::size(px(800.0), px(400.0)));
    // The fixture creates a split immediately; settle its grid before testing
    // the press so the startup grace period cannot change the expected column.
    for pane in &panes {
        pane.update(&mut window, |view, _| view.mark_structural_resize());
    }
    window.update(|window, _| window.activate_window());
    draw(&mut window);
    for (source, target) in [(0, 1), (1, 0)] {
        for (button, code) in
            [(MouseButton::Left, 0), (MouseButton::Middle, 1), (MouseButton::Right, 2)]
        {
            let start = cell(&panes[source], &window, 2);
            window.simulate_mouse_down(start, button, Modifiers::default());
            draw(&mut window);
            let end = cell(&panes[target], &window, 5);
            let last_column =
                panes[source].read_with(&window, |view, _| if source == 0 { view.cols } else { 1 });
            window.simulate_mouse_move(end, Some(button), Modifiers::default());
            window.simulate_mouse_up(end, button, Modifiers::default());
            assert!(
                input(&receivers[target]).is_empty(),
                "the neighbouring app received a foreign {button:?} gesture"
            );
            assert_eq!(
                input(&receivers[source]),
                vec![
                    format!("\x1b[<{code};3;1M").into_bytes(),
                    format!("\x1b[<{};{last_column};1M", code + 32).into_bytes(),
                    format!("\x1b[<{code};{last_column};1m").into_bytes(),
                ]
            );
        }
    }
}

#[gpui::test]
fn missing_os_release_and_keyboard_focus_change_end_drag_once(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = link_fixture(cx, FULLSCREEN);
    let start = cell(&view, &window, 1);
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    window.simulate_mouse_move(cell(&view, &window, 5), None, Modifiers::default());
    assert_eq!(input(&receiver), vec![b"\x1b[<0;2;1M".to_vec(), b"\x1b[<0;2;1m".to_vec()]);
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    window.update(|window, cx| {
        // Opening another focus target while still holding the mouse ends the
        // terminal gesture without waiting for a later release in that control.
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
    });
    window.run_until_parked();
    assert_eq!(input(&receiver).len(), 2);
    window.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
    assert!(input(&receiver).is_empty());
}

#[gpui::test]
fn legacy_drag_releases_at_last_encodable_cell(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = link_fixture(cx, b"\x1b[?1049h\x1b[?1002hhello");
    view.update(&mut window, |view, _| view.mark_structural_resize());
    window.simulate_resize(gpui::size(px(2600.0), px(400.0)));
    draw(&mut window);
    view.read_with(&window, |view, _| assert!(view.cols > 240));
    // The standalone test session has no PTY event loop to apply resize messages.
    view.update(&mut window, |view, _| {
        view.session
            .as_ref()
            .unwrap()
            .term
            .lock()
            .resize(session::GridSize { columns: view.cols, screen_lines: view.rows });
    });
    let start = cell(&view, &window, 1);
    let last_valid = cell(&view, &window, 222);
    let outside_encoding = cell(&view, &window, 240);
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    window.simulate_mouse_move(last_valid, Some(MouseButton::Left), Modifiers::default());
    window.simulate_mouse_move(outside_encoding, Some(MouseButton::Left), Modifiers::default());
    window.simulate_mouse_up(outside_encoding, MouseButton::Left, Modifiers::default());
    assert_eq!(
        input(&receiver),
        vec![
            b"\x1b[M\x20\x22\x21".to_vec(),
            b"\x1b[M\x40\xff\x21".to_vec(),
            b"\x1b[M\x23\xff\x21".to_vec(),
        ],
        "the application must receive a release even beyond the legacy coordinate limit"
    );
    window.simulate_mouse_move(start, None, Modifiers::default());
    assert!(input(&receiver).is_empty());
}

#[gpui::test]
fn scrollback_during_application_drag_keeps_a_valid_release(cx: &mut TestAppContext) {
    let text = format!("{}\x1b[?1002h\x1b[?1006h", "line\r\n".repeat(80));
    let (view, mut window, receiver) = link_fixture(cx, text.as_bytes());
    let start = cell(&view, &window, 1);
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    view.update(&mut window, |view, _| {
        view.session.as_ref().unwrap().term.lock().scroll_display(Scroll::Delta(5));
    });
    draw(&mut window);
    window.simulate_mouse_move(
        cell(&view, &window, 5),
        Some(MouseButton::Left),
        Modifiers::default(),
    );
    window.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
    assert_eq!(
        input(&receiver),
        vec![b"\x1b[<0;2;1M".to_vec(), b"\x1b[<0;2;1m".to_vec()],
        "scrollback has no application coordinates, but the original press still needs its release"
    );
}

#[gpui::test]
fn secondary_button_gesture_keeps_release_across_modifiers_and_other_buttons(
    cx: &mut TestAppContext,
) {
    let (view, mut window, receiver) = link_fixture(cx, FULLSCREEN);
    let start = cell(&view, &window, 1);
    let end = cell(&view, &window, 6);
    let modifiers = Modifiers { shift: true, control: true, ..Modifiers::default() };
    for (button, code) in [(MouseButton::Middle, 1), (MouseButton::Right, 2)] {
        window.simulate_mouse_down(start, button, Modifiers::default());
        // A different button's release must not terminate the owning gesture.
        window.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
        window.simulate_mouse_move(end, Some(button), modifiers);
        window.simulate_mouse_up(end, button, modifiers);
        assert_eq!(
            input(&receiver),
            vec![
                format!("\x1b[<{code};2;1M").into_bytes(),
                format!("\x1b[<{};7;1M", code + 32 + 20).into_bytes(),
                format!("\x1b[<{};7;1m", code + 20).into_bytes(),
            ]
        );
        window.simulate_mouse_up(end, button, Modifiers::default());
        assert!(input(&receiver).is_empty(), "late release must not be duplicated");
    }
}

#[gpui::test]
fn context_menu_click_does_not_release_into_the_application(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = link_fixture(cx, FULLSCREEN);
    let start = cell(&view, &window, 1);
    window.simulate_mouse_down(
        start,
        MouseButton::Right,
        Modifiers { control: true, ..Modifiers::default() },
    );
    window.simulate_mouse_up(start, MouseButton::Right, Modifiers::default());
    assert!(input(&receiver).is_empty(), "the app did not receive the context-menu press");
}

#[gpui::test]
fn all_motion_hover_survives_secondary_button_capture(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = link_fixture(cx, b"\x1b[?1049h\x1b[?1003h\x1b[?1006hhello");
    let start = cell(&view, &window, 1);
    let end = cell(&view, &window, 6);
    window.simulate_mouse_move(start, None, Modifiers::default());
    window.simulate_mouse_move(start, None, Modifiers::default());
    assert_eq!(input(&receiver), vec![b"\x1b[<35;2;1M".to_vec()]);
    window.simulate_mouse_down(start, MouseButton::Right, Modifiers::default());
    window.simulate_mouse_move(end, Some(MouseButton::Right), Modifiers::default());
    window.simulate_mouse_up(end, MouseButton::Right, Modifiers::default());
    assert_eq!(
        input(&receiver),
        vec![b"\x1b[<2;2;1M".to_vec(), b"\x1b[<34;7;1M".to_vec(), b"\x1b[<2;7;1m".to_vec()]
    );
    window.simulate_mouse_move(start, None, Modifiers::default());
    assert_eq!(input(&receiver), vec![b"\x1b[<35;2;1M".to_vec()]);
}

#[gpui::test]
fn secondary_button_gestures_expire_on_mode_change_and_focus_loss(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = link_fixture(cx, FULLSCREEN);
    let start = cell(&view, &window, 1);
    for (button, code) in [(MouseButton::Middle, 1), (MouseButton::Right, 2)] {
        window.simulate_mouse_down(start, button, Modifiers::default());
        assert_eq!(input(&receiver).len(), 1);
        view.update(&mut window, |view, _| {
            super::super::super::startup_tests::feed(view, b"\x1b[?1002l\x1b[?1002h")
        });
        window.simulate_mouse_up(start, button, Modifiers::default());
        assert!(input(&receiver).is_empty(), "old {button:?} gesture crossed a mode reset");

        window.simulate_mouse_down(start, button, Modifiers::default());
        window.deactivate_window();
        window.run_until_parked();
        assert_eq!(
            input(&receiver),
            vec![
                format!("\x1b[<{code};2;1M").into_bytes(),
                format!("\x1b[<{code};2;1m").into_bytes(),
            ]
        );
        window.simulate_mouse_up(start, button, Modifiers::default());
        assert!(input(&receiver).is_empty());
        window.update(|window, _| window.activate_window());
    }
}

#[gpui::test]
fn secondary_application_click_preserves_shift_selection(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = link_fixture(cx, FULLSCREEN);
    let start = cell(&view, &window, 0);
    let end = cell(&view, &window, 5);
    let shift = Modifiers { shift: true, ..Modifiers::default() };
    window.simulate_mouse_down(start, MouseButton::Left, shift);
    window.simulate_mouse_move(end, Some(MouseButton::Left), shift);
    window.simulate_mouse_up(end, MouseButton::Left, shift);
    let selected = view.read_with(&window, |view, _| {
        view.session.as_ref().unwrap().term.lock().selection_to_string().unwrap()
    });
    assert!(!selected.is_empty());
    for button in [MouseButton::Middle, MouseButton::Right] {
        window.simulate_mouse_down(end, button, Modifiers::default());
        window.simulate_mouse_up(end, button, Modifiers::default());
        assert_eq!(input(&receiver).len(), 2);
        view.read_with(&window, |view, _| {
            assert_eq!(
                view.session.as_ref().unwrap().term.lock().selection_to_string(),
                Some(selected.clone())
            );
        });
    }
}

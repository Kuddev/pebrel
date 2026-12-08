use super::*;
use gpui::prelude::FluentBuilder as _;
use gpui::{Entity, Focusable as _, Modifiers, Render, TestAppContext, VisualTestContext};
use gpui_component::{
    Root,
    input::{Input, InputState},
};
use std::cell::Cell;
use std::rc::Rc;

mod application_mouse;
mod shell_pointer;

struct Probe {
    terminal: Entity<TerminalView>,
    input: Entity<InputState>,
    overlay: bool,
    requests: Rc<Cell<usize>>,
    _subscription: gpui::Subscription,
}

impl Render for Probe {
    fn render(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .child(div().h(px(40.0)).child(Input::new(&self.input)))
            .child(
                div()
                    .id("mouse-terminal")
                    .debug_selector(|| "mouse-terminal".to_owned())
                    .flex_1()
                    .child(self.terminal.clone()),
            )
            .when(self.overlay, |root| root.child(div().absolute().inset_0().occlude()))
            .children(Root::render_dialog_layer(window, cx))
    }
}

fn open(cx: &mut TestAppContext) -> (Entity<Probe>, VisualTestContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        let mut settings = Settings::load(nebula_settings::ThemeName::Nord);
        settings.focus_follows_mouse = false;
        cx.set_global(settings);
    });
    let mut output = None;
    let (_, window) = cx.add_window_view(|window, cx| {
        let terminal = cx.new(|cx| {
            TerminalView::new(
                1,
                (80, 24),
                super::super::TerminalLaunch::Local {
                    cwd: None,
                    // Exercise the real terminal element without creating a shell session.
                    shell: Some(nebula_terminal::tty::Shell::new(
                        "pebrel-test-missing-shell-executable".into(),
                        Vec::new(),
                    )),
                    shell_name: None,
                },
                window,
                cx,
            )
        });
        let input = cx.new(|cx| InputState::new(window, cx));
        input.read(cx).focus_handle(cx).focus(window, cx);
        let view = cx.new(|cx| {
            let requests = Rc::new(Cell::new(0));
            let count = requests.clone();
            let subscription = cx.subscribe(&terminal, move |_, _, event, _| {
                if matches!(event, TerminalViewEvent::FocusRequested) {
                    count.set(count.get() + 1);
                }
            });
            Probe { terminal, input, overlay: false, requests, _subscription: subscription }
        });
        output = Some(view.clone());
        Root::new(view, window, cx)
    });
    let mut window = window.clone();
    window.simulate_resize(gpui::size(px(700.0), px(500.0)));
    // TestPlatform creates inactive windows; real pointer focus requires the
    // OS activation event as well as an element focus handle.
    window.update(|window, _| window.activate_window());
    draw(&mut window);
    window.update(|window, _| assert!(window.is_window_active()));
    (output.unwrap(), window)
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
}

fn move_over(cx: &mut VisualTestContext, button: Option<MouseButton>) {
    let position = cx.debug_bounds("mouse-terminal").unwrap().center();
    cx.simulate_mouse_move(position, button, Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn character_art_drag_maps_visual_rows_back_to_exact_source_text(cx: &mut TestAppContext) {
    cx.update(crate::gpui_shell::scientific_render::init);
    let (probe, mut cx) = open(cx);
    let terminal = probe.read_with(&cx, |probe, _| probe.terminal.clone());
    let receiver = terminal.update(&mut cx, |view, cx| {
        let receiver = view.install_completion_test_session();
        view.copy_on_select = false;
        // 虚拟字体的自然格是 9×13；显式构造高行格，验证本次比例修正的鼠标路径。
        view.line_height_multiplier = Some(2.0);
        let mut wire = String::from("\x1b[2J\x1b[HBody stays on its original row");
        for row in 0..8 {
            let ch = if row == 0 { '⣿' } else { '⣷' };
            wire.push_str(&format!("\x1b[{};5H{}", row + 4, ch.to_string().repeat(12)));
        }
        wire.push_str("\x1b[13;1Hprompt>");
        super::super::startup_tests::feed(view, wire.as_bytes());
        cx.notify();
        receiver
    });
    draw(&mut cx);
    draw(&mut cx);
    // Complete startup layout before measuring geometry preserved by the drag.
    cx.executor().advance_clock(TerminalView::STARTUP_GRID_GRACE);
    draw(&mut cx);
    let (start, end, grid) = terminal.read_with(&cx, |view, _| {
        assert!(view.grid_synced, "the startup viewport must be committed before dragging");
        let (top, height) = view.character_art.frame.cell(3, 4, 3.0);
        assert!(height < 1.0, "the actual terminal element must mount character-art geometry");
        let (next, _) = view.character_art.frame.cell(4, 15, 4.0);
        (
            point(
                view.origin.x + view.cell_width * 4.1,
                view.origin.y + view.line_height * (top + height * 0.5),
            ),
            point(
                view.origin.x + view.cell_width * 15.9,
                view.origin.y + view.line_height * (next + height * 0.5),
            ),
            (view.cell_width, view.line_height, view.cols, view.rows),
        )
    });
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    draw(&mut cx);
    terminal.read_with(&cx, |view, _| {
        assert_eq!(
            view.session.as_ref().unwrap().term.lock().selection_to_string(),
            Some(format!("{}\n    {}", "⣿".repeat(12), "⣷".repeat(12)))
        );
        assert_eq!((view.cell_width, view.line_height, view.cols, view.rows), grid);
        assert_eq!(view.character_art.frame.cell(0, 0, 0.0), (0.0, 1.0));
    });
    assert!(!receiver.try_iter().any(|message| matches!(message, Msg::Input(_))));
}

#[gpui::test]
fn hover_focus_requires_opt_in_and_emits_once(cx: &mut TestAppContext) {
    let (probe, mut cx) = open(cx);
    move_over(&mut cx, None);
    assert_eq!(probe.read_with(&cx, |probe, _| probe.requests.get()), 0);
    cx.update(|_, cx| cx.global_mut::<Settings>().focus_follows_mouse = true);
    move_over(&mut cx, None);
    cx.update(|window, cx| {
        assert!(probe.read(cx).terminal.read(cx).focus_handle.is_focused(window))
    });
    move_over(&mut cx, None);
    assert_eq!(probe.read_with(&cx, |probe, _| probe.requests.get()), 1);
    cx.update(|window, cx| {
        cx.global_mut::<Settings>().focus_follows_mouse = false;
        probe.read(cx).input.read(cx).focus_handle(cx).focus(window, cx);
    });
    move_over(&mut cx, None);
    assert_eq!(probe.read_with(&cx, |probe, _| probe.requests.get()), 1);
}

#[gpui::test]
fn hover_does_not_steal_focus_during_drag_overlay_dialog_or_inactive_window(
    cx: &mut TestAppContext,
) {
    let (probe, mut cx) = open(cx);
    cx.update(|_, cx| cx.global_mut::<Settings>().focus_follows_mouse = true);
    for button in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
        move_over(&mut cx, Some(button));
    }
    probe.update(&mut cx, |probe, cx| {
        probe.overlay = true;
        cx.notify();
    });
    draw(&mut cx);
    move_over(&mut cx, None);
    probe.update(&mut cx, |probe, cx| {
        probe.overlay = false;
        cx.notify();
    });
    draw(&mut cx);
    cx.update(|window, cx| window.open_dialog(cx, |dialog, _, _| dialog.title("focus fixture")));
    draw(&mut cx);
    move_over(&mut cx, None);
    cx.update(|window, cx| window.close_dialog(cx));
    draw(&mut cx);
    cx.deactivate_window();
    cx.update(|window, _| assert!(!window.is_window_active()));
    move_over(&mut cx, None);
    assert_eq!(probe.read_with(&cx, |probe, _| probe.requests.get()), 0);
}

fn link_modifiers() -> Modifiers {
    match crate::platform::Platform::current() {
        crate::platform::Platform::MacOS => Modifiers { platform: true, ..Modifiers::default() },
        _ => Modifiers { control: true, ..Modifiers::default() },
    }
}

fn link_fixture(
    cx: &mut TestAppContext,
    text: &[u8],
) -> (Entity<TerminalView>, VisualTestContext, std::sync::mpsc::Receiver<Msg>) {
    cx.update(crate::gpui_shell::math_view::register);
    let (probe, mut cx) = open(cx);
    let terminal = probe.read_with(&cx, |probe, _| probe.terminal.clone());
    let receiver = terminal.update(&mut cx, |view, cx| {
        let (session, receiver) = session::test_session();
        view.session = Some(session);
        view.error = None;
        view.exited = None;
        view.copy_on_select = false;
        // Use the production matcher and dispatcher with a deterministic action;
        // tests must not launch a user's browser or editor.
        let mut config = UiConfig::default();
        Arc::make_mut(&mut config.hints.enabled[0]).action =
            crate::config::ui_config::HintAction::Action(
                crate::config::ui_config::HintInternalAction::Copy,
            );
        view.hint_config = Arc::new(config);
        super::super::startup_tests::feed(view, text);
        cx.notify();
        receiver
    });
    draw(&mut cx);
    cx.update(|_, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string("before".into())));
    (terminal, cx, receiver)
}

fn cell(view: &Entity<TerminalView>, cx: &VisualTestContext, col: usize) -> Point<Pixels> {
    view.read_with(cx, |view, _| {
        point(
            view.origin.x + view.cell_width * (col as f32 + 0.5),
            view.origin.y + view.line_height * 0.5,
        )
    })
}

fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()))
}

#[gpui::test]
fn control_right_click_opens_menu_and_plain_right_click_pastes(cx: &mut TestAppContext) {
    let (terminal, mut cx, receiver) = link_fixture(cx, b"prompt> ");
    let requests = Rc::new(Cell::new(0));
    let count = requests.clone();
    let _subscription = cx.update(|_, cx| {
        cx.subscribe(&terminal, move |_, event, _| {
            if matches!(event, TerminalViewEvent::SelectionContextMenuRequested { .. }) {
                count.set(count.get() + 1);
            }
        })
    });
    let point = cell(&terminal, &cx, 2);
    for (copy_on_select, expected_requests) in [(false, 1), (true, 2)] {
        terminal.update(&mut cx, |view, _| view.copy_on_select = copy_on_select);
        let modifiers = Modifiers { control: true, ..Modifiers::default() };
        cx.simulate_mouse_down(point, MouseButton::Right, modifiers);
        cx.simulate_mouse_up(point, MouseButton::Right, modifiers);
        draw(&mut cx);
        assert_eq!(requests.get(), expected_requests);
        assert!(!receiver.try_iter().any(|message| matches!(message, Msg::Input(_))));
        assert_eq!(clipboard(&mut cx).as_deref(), Some("before"));
        cx.simulate_mouse_down(point, MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(point, MouseButton::Right, Modifiers::default());
        draw(&mut cx);
        assert_eq!(requests.get(), expected_requests);
        assert_eq!(input_bytes(&receiver), b"before");
    }
}

fn input_bytes(receiver: &std::sync::mpsc::Receiver<Msg>) -> Vec<u8> {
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
fn right_click_copies_selection_then_pastes_with_both_copy_preferences(cx: &mut TestAppContext) {
    for copy_on_select in [false, true] {
        for mouse_mode in [false, true] {
            let (terminal, mut cx, receiver) = link_fixture(cx, b"selected text\r\nprompt> ");
            terminal.update(&mut cx, |view, _| {
                view.copy_on_select = copy_on_select;
                if mouse_mode {
                    super::super::startup_tests::feed(view, b"\x1b[?1000h\x1b[?1006h");
                }
            });
            // Shift 绕过应用鼠标上报后，仍使用同一套本地选择与复制语义。
            let modifiers = Modifiers { shift: mouse_mode, ..Modifiers::default() };
            let (start, end) = terminal.read_with(&cx, |view, _| {
                (
                    point(
                        view.origin.x + view.cell_width * 0.25,
                        view.origin.y + view.line_height * 0.5,
                    ),
                    point(
                        view.origin.x + view.cell_width * 7.75,
                        view.origin.y + view.line_height * 0.5,
                    ),
                )
            });
            cx.simulate_mouse_down(start, MouseButton::Left, modifiers);
            cx.simulate_mouse_move(end, Some(MouseButton::Left), modifiers);
            cx.simulate_mouse_up(end, MouseButton::Left, modifiers);
            draw(&mut cx);
            assert_eq!(
                clipboard(&mut cx).as_deref(),
                Some(if copy_on_select { "selected" } else { "before" })
            );
            assert!(terminal.read_with(&cx, |view, _| {
                view.session.as_ref().unwrap().term.lock().selection.is_some()
            }));
            assert!(input_bytes(&receiver).is_empty());

            cx.simulate_mouse_down(end, MouseButton::Right, modifiers);
            cx.simulate_mouse_up(end, MouseButton::Right, modifiers);
            draw(&mut cx);
            assert_eq!(clipboard(&mut cx).as_deref(), Some("selected"));
            assert!(terminal.read_with(&cx, |view, _| {
                view.session.as_ref().unwrap().term.lock().selection.is_none()
            }));
            assert!(
                input_bytes(&receiver).is_empty(),
                "copy must not also paste or report mouse input"
            );

            cx.simulate_mouse_down(end, MouseButton::Right, modifiers);
            cx.simulate_mouse_up(end, MouseButton::Right, modifiers);
            draw(&mut cx);
            assert_eq!(input_bytes(&receiver), b"selected");
        }
    }
}

#[gpui::test]
fn right_click_in_mouse_reporting_apps_still_reaches_the_application(cx: &mut TestAppContext) {
    let (terminal, mut cx, receiver) = link_fixture(cx, b"\x1b[?1000h\x1b[?1006h");
    let point = cell(&terminal, &cx, 2);
    cx.simulate_mouse_down(point, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(point, MouseButton::Right, Modifiers::default());
    draw(&mut cx);
    let bytes: Vec<u8> = receiver
        .try_iter()
        .filter_map(|message| match message {
            Msg::Input(bytes) => Some(bytes.into_owned()),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(bytes.starts_with(b"\x1b[<2;"));
    assert!(bytes.ends_with(b"m"), "mouse release is delivered as well");
    assert!(!bytes.windows(6).any(|slice| slice == b"before"));
}

#[gpui::test]
fn dragging_across_a_rendered_formula_keeps_hit_mapping_and_copies_source(cx: &mut TestAppContext) {
    let (terminal, mut cx, _) = link_fixture(cx, b"$x^2$ suffix\r\n\r\nprompt> ");
    let visual_suffix = |terminal: &Entity<TerminalView>, cx: &VisualTestContext| {
        terminal.read_with(cx, |view, _| {
            let origin = view.session.as_ref().unwrap().term.lock().viewport_origin_for(view.rows);
            (0..view.cols)
                .find(|column| {
                    view.math.source_point(
                        TermPoint::new(origin, Column(*column)),
                        Side::Left,
                        origin,
                    ) == (TermPoint::new(origin, Column(5)), Side::Left)
                })
                .unwrap()
        })
    };
    // Layout and rasterization run on the owned background executor. Advance
    // real frames until their cache results become paintable, without sleeping.
    let mut suffix = 5;
    for _ in 0..8 {
        draw(&mut cx);
        suffix = visual_suffix(&terminal, &cx);
        if suffix < 5 {
            break;
        }
    }
    assert!(suffix < 5, "the real rendered frame must compact the formula before selection");
    let (start, end) = terminal.read_with(&cx, |view, _| {
        (
            point(view.origin.x + view.cell_width * 0.25, view.origin.y + view.line_height * 0.5),
            point(
                view.origin.x + view.cell_width * (suffix as f32 + 3.75),
                view.origin.y + view.line_height * 0.5,
            ),
        )
    });
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
    draw(&mut cx);
    assert_eq!(visual_suffix(&terminal, &cx), suffix, "selection must not move the suffix");
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    draw(&mut cx);
    cx.update(|window, cx| {
        terminal.update(cx, |view, cx| {
            assert!(view.copy_selection(true, window, cx));
        });
    });
    assert_eq!(clipboard(&mut cx).as_deref(), Some("$x^2$ suf"));
}

#[gpui::test]
fn link_gesture_opens_regex_files_and_osc8_with_or_without_mouse_reporting(
    cx: &mut TestAppContext,
) {
    for (output, target) in [
        ("https://example.com", "https://example.com"),
        ("file:///tmp/pebrel-notes.md", "file:///tmp/pebrel-notes.md"),
        ("[notes](./notes.md)", "[notes](./notes.md)"),
        ("\x1b]8;;https://example.com/osc8\x1b\\site\x1b]8;;\x1b\\", "https://example.com/osc8"),
        (
            "\x1b]8;;file:///tmp/03_示例清单现\u{FFFD}\x1b\\条目_v2.xlsx/tmp/03_示例清单现有条目_v2.xlsx\x1b]8;;\x1b\\",
            "file:///tmp/03_示例清单现\u{FFFD}",
        ),
    ] {
        for mouse_mode in [false, true] {
            let output = if mouse_mode {
                format!("\x1b[?1003h\x1b[?1006h{output}")
            } else {
                output.to_owned()
            };
            let (view, mut window, receiver) = link_fixture(cx, output.as_bytes());
            let position = cell(&view, &window, 1);
            window.simulate_mouse_move(position, None, link_modifiers());
            assert!(view.read_with(&window, |view, _| view.link_hover.is_some()));
            window.simulate_mouse_down(position, MouseButton::Left, link_modifiers());
            assert_eq!(clipboard(&mut window).as_deref(), Some("before"));
            assert!(view.read_with(&window, |view, _| view.pending_link_open));
            // Releasing Command/Ctrl first must not send an orphan mouse-up to the TUI.
            window.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
            assert_eq!(clipboard(&mut window).as_deref(), Some(target));
            assert!(!receiver.try_iter().any(|event| matches!(event, Msg::Input(_))));
        }
    }
}

#[gpui::test]
fn plain_click_and_wrong_modifier_do_not_open_links(cx: &mut TestAppContext) {
    let (view, mut window, _) = link_fixture(cx, b"https://example.com");
    let position = cell(&view, &window, 1);
    let wrong = if link_modifiers().platform {
        Modifiers { control: true, ..Modifiers::default() }
    } else {
        Modifiers { platform: true, ..Modifiers::default() }
    };
    for modifiers in [Modifiers::default(), wrong] {
        window.simulate_mouse_move(position, None, modifiers);
        window.simulate_mouse_down(position, MouseButton::Left, modifiers);
        window.simulate_mouse_up(position, MouseButton::Left, modifiers);
        assert_eq!(clipboard(&mut window).as_deref(), Some("before"));
    }
}

#[gpui::test]
fn link_drag_cannot_retarget_or_leave_a_pending_open(cx: &mut TestAppContext) {
    let (view, mut window, _) = link_fixture(cx, b"https://one.test https://two.test");
    let start = cell(&view, &window, 1);
    for end in [cell(&view, &window, 20), point(px(10.0), px(10.0))] {
        window.simulate_mouse_down(start, MouseButton::Left, link_modifiers());
        window.simulate_mouse_move(end, Some(MouseButton::Left), link_modifiers());
        window.simulate_mouse_up(end, MouseButton::Left, link_modifiers());
        assert_eq!(clipboard(&mut window).as_deref(), Some("before"));
        assert!(!view.read_with(&window, |view, _| view.pending_link_open));
    }
}

#[gpui::test]
fn mouse_reporting_still_receives_ordinary_and_non_link_clicks(cx: &mut TestAppContext) {
    let (view, mut window, receiver) =
        link_fixture(cx, b"\x1b[?1000h\x1b[?1006hhttps://example.com plain");
    for (col, modifiers) in [(1, Modifiers::default()), (22, link_modifiers())] {
        let position = cell(&view, &window, col);
        window.simulate_mouse_down(position, MouseButton::Left, modifiers);
        window.simulate_mouse_up(position, MouseButton::Left, modifiers);
        let reports: Vec<_> = receiver
            .try_iter()
            .filter_map(|event| match event {
                Msg::Input(bytes) => Some(bytes.into_owned()),
                _ => None,
            })
            .collect();
        assert_eq!(reports.len(), 2);
        assert!(reports[0].ends_with(b"M"));
        assert!(reports[1].ends_with(b"m"));
        assert_eq!(clipboard(&mut window).as_deref(), Some("before"));
    }
}

#[gpui::test]
fn link_hover_uses_current_language_and_platform(cx: &mut TestAppContext) {
    use crate::i18n::UiLanguage;
    let (view, mut window, _) = link_fixture(cx, b"https://example.com");
    let position = cell(&view, &window, 1);
    let modifier = if link_modifiers().platform { "Command" } else { "Ctrl" };
    for (language, suffix) in [
        (UiLanguage::ZhCn, "+左键跳转"),
        (UiLanguage::EnUs, "+left click to open"),
        (UiLanguage::KoKr, "+왼쪽 클릭으로 열기"),
    ] {
        window.update(|_, cx| cx.global_mut::<Settings>().ui_language = language);
        window.simulate_mouse_move(position, None, Modifiers::default());
        let preview =
            view.read_with(&window, |view, _| view.link_hover.as_ref().unwrap().preview.clone());
        assert!(preview.ends_with(&format!(" · {modifier}{suffix}")), "{preview}");
        draw(&mut window);
    }
}

#[gpui::test]
fn explicit_link_gesture_respects_disabled_hints_and_required_modifiers(cx: &mut TestAppContext) {
    let (view, mut window, _) = link_fixture(cx, b"\x1b[?1000hhttps://example.com");
    let position = cell(&view, &window, 1);
    for enabled in [false, true] {
        view.update(&mut window, |view, _| {
            let config = Arc::make_mut(&mut view.hint_config);
            let hint = Arc::make_mut(&mut config.hints.enabled[0]);
            let mouse = hint.mouse.as_mut().unwrap();
            mouse.enabled = enabled;
            mouse.mods.0 = winit::keyboard::ModifiersState::SHIFT;
        });
        window.simulate_mouse_down(position, MouseButton::Left, link_modifiers());
        window.simulate_mouse_up(position, MouseButton::Left, link_modifiers());
        assert_eq!(clipboard(&mut window).as_deref(), Some("before"));
    }
    let modifiers = Modifiers { shift: true, ..link_modifiers() };
    window.simulate_mouse_down(position, MouseButton::Left, modifiers);
    window.simulate_mouse_up(position, MouseButton::Left, modifiers);
    assert_eq!(clipboard(&mut window).as_deref(), Some("https://example.com"));
}

/// 真实终端元素 + 可回滚的历史，滚轮手势才有可观察的落点。
fn terminal_with_history(cx: &mut TestAppContext) -> (Entity<TerminalView>, VisualTestContext) {
    cx.update(crate::gpui_shell::math_view::register);
    let (probe, mut cx) = open(cx);
    let terminal = probe.read_with(&cx, |probe, _| probe.terminal.clone());
    terminal.update(&mut cx, |view, cx| {
        let (session, _receiver) = session::test_session();
        view.session = Some(session);
        let mut history = Vec::new();
        for line in 0..200 {
            history.extend_from_slice(format!("history-{line}\r\n").as_bytes());
        }
        super::super::startup_tests::feed(view, &history);
        cx.notify();
    });
    draw(&mut cx);
    (terminal, cx)
}

/// 走真实命中区域派发滚轮：`control` 决定是否按 Ctrl+滚轮解释。
fn wheel_over_terminal(cx: &mut VisualTestContext, delta_y: f32, control: bool) {
    let position = cx.debug_bounds("mouse-terminal").unwrap().center();
    cx.simulate_mouse_move(position, None, Modifiers::default());
    cx.simulate_event(gpui::ScrollWheelEvent {
        position,
        delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(delta_y))),
        modifiers: Modifiers { control, ..Modifiers::default() },
        touch_phase: gpui::TouchPhase::Moved,
    });
    cx.run_until_parked();
}

#[gpui::test]
fn pi_wheel_pages_remote_fullscreen_without_mouse_reporting(cx: &mut TestAppContext) {
    cx.update(crate::gpui_shell::math_view::register);
    let (probe, mut cx) = open(cx);
    let terminal = probe.read_with(&cx, |probe, _| probe.terminal.clone());
    let (receiver, proxy) = terminal.update(&mut cx, |view, cx| {
        view.install_remote_files_test_session("fixture@remote", cx);
        let (session, receiver, _, proxy) = session::test_session_with_events();
        view.session = Some(session);
        super::super::startup_tests::feed(view, b"\x1b[?1049h");
        (receiver, proxy)
    });
    let mut stream = nebula_terminal::event_loop::StreamProcessor::default();
    draw(&mut cx);
    let height = terminal.update(&mut cx, |view, _| {
        view.running_program = Some("pi".into());
        view.command_running_disproved = false;
        view.line_height.as_f32()
    });
    receiver.try_iter().for_each(drop);
    for (delta, expected) in [(3.0, b"\x1b[5~"), (-3.0, b"\x1b[6~")] {
        wheel_over_terminal(&mut cx, delta * height, false);
        let inputs: Vec<_> = receiver
            .try_iter()
            .filter_map(|message| match message {
                Msg::Input(bytes) => Some(bytes.into_owned()),
                _ => None,
            })
            .collect();
        assert_eq!(inputs, vec![expected.to_vec()], "one page per wheel event");
    }
    terminal.read_with(&cx, |view, _| {
        assert_eq!(view.scroll_state(), (0, 0));
        assert!(view.scrollbar_thumb(0, 0).is_none(), "no inert local scrollbar over Pi");
    });

    wheel_over_terminal(&mut cx, height * 0.5, false);
    assert!(!receiver.try_iter().any(|message| matches!(message, Msg::Input(_))));
    wheel_over_terminal(&mut cx, height * 0.5, false);
    assert!(
        receiver.try_iter().any(|message| {
            matches!(message, Msg::Input(bytes) if bytes.as_ref() == b"\x1b[5~")
        })
    );

    // Paging uses the negotiated encoder, including complete CSI u key events.
    terminal.update(&mut cx, |view, _| {
        view.session.as_ref().unwrap().term.lock().set_options(nebula_terminal::term::Config {
            kitty_keyboard: true,
            ..Default::default()
        });
        super::super::startup_tests::feed(view, b"\x1b[>3u");
        assert!(
            view.term_mode()
                .contains(TermMode::DISAMBIGUATE_ESC_CODES | TermMode::REPORT_EVENT_TYPES)
        );
    });
    wheel_over_terminal(&mut cx, -height, false);
    let inputs: Vec<_> = receiver
        .try_iter()
        .filter_map(|message| match message {
            Msg::Input(bytes) => Some(bytes.into_owned()),
            _ => None,
        })
        .collect();
    // CSI u permits the default press type to be omitted, but requires release.
    assert_eq!(inputs, vec![b"\x1b[6~\x1b[6;1:3~".to_vec()]);
    terminal.update(&mut cx, |view, _| {
        super::super::startup_tests::feed(view, b"\x1b[<u");
    });

    // Negotiated application mouse reporting still wins over the fallback.
    terminal.update(&mut cx, |view, _| {
        super::super::startup_tests::feed(view, b"\x1b[?1000h\x1b[?1006h");
    });
    wheel_over_terminal(&mut cx, height, false);
    let bytes: Vec<_> = receiver
        .try_iter()
        .filter_map(|message| match message {
            Msg::Input(bytes) => Some(bytes.into_owned()),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(bytes.starts_with(b"\x1b[<64;"), "Pi still receives the SGR wheel report");
    assert!(bytes.ends_with(b"M"));

    // A retained conversation identity cannot page a different foreground TUI.
    terminal.update(&mut cx, |view, cx| {
        super::super::startup_tests::feed(view, b"\x1b[?1000l\x1b[?1006l");
        view.seed_ai_session("pi".into(), "saved-session".into(), cx);
        view.running_program = Some("less".into());
    });
    wheel_over_terminal(&mut cx, height, false);
    assert!(
        receiver
            .try_iter()
            .any(|message| { matches!(message, Msg::Input(bytes) if bytes.as_ref() == b"\x1b[A") })
    );
    terminal.update(&mut cx, |view, _| {
        view.running_program = Some("pi".into());
        view.command_running_disproved = true;
    });
    wheel_over_terminal(&mut cx, height, false);
    assert!(
        receiver
            .try_iter()
            .any(|message| { matches!(message, Msg::Input(bytes) if bytes.as_ref() == b"\x1b[A") })
    );

    // Explicit program reports override the last process observation.
    terminal.update(&mut cx, |view, cx| {
        view.command_running_disproved = false;
        stream.feed(
            &mut view.session.as_ref().unwrap().term.lock(),
            &proxy,
            b"\x1b]7501;state=working:app=less\x07",
        );
        view.refresh_program_status(cx);
    });
    wheel_over_terminal(&mut cx, height, false);
    assert!(
        receiver
            .try_iter()
            .any(|message| { matches!(message, Msg::Input(bytes) if bytes.as_ref() == b"\x1b[A") })
    );
    terminal.update(&mut cx, |view, cx| {
        view.running_program = Some("less".into());
        stream.feed(
            &mut view.session.as_ref().unwrap().term.lock(),
            &proxy,
            b"\x1b]7501;state=working:app=pi\x07",
        );
        view.refresh_program_status(cx);
    });
    wheel_over_terminal(&mut cx, height, false);
    assert!(
        receiver.try_iter().any(|message| {
            matches!(message, Msg::Input(bytes) if bytes.as_ref() == b"\x1b[5~")
        })
    );

    // Leaving the alternate screen restores terminal scrollback instead of paging Pi.
    terminal.update(&mut cx, |view, _| {
        super::super::startup_tests::feed(view, b"\x1b[?1049l");
        view.command_running_disproved = false;
    });
    wheel_over_terminal(&mut cx, height, false);
    assert!(!receiver.try_iter().any(|message| matches!(message, Msg::Input(_))));
}

#[gpui::test]
fn ctrl_wheel_font_zoom_toggle_gates_zoom_and_terminal_scroll(cx: &mut TestAppContext) {
    use crate::gpui_shell::settings_fixture::{SettingsBytesGuard, lock_theme_studio};

    // 缩放会写 `font_size=`：与 theme studio 夹具同一把锁，并原样恢复用户的设置文件。
    let _fixture_guard = lock_theme_studio();
    let _guard = SettingsBytesGuard::capture();
    let (terminal, mut cx) = terminal_with_history(cx);
    // 从中间字号起步，让 ±1 步远离 4–64 的钳位边界。
    cx.update(|_, cx| {
        let settings = cx.global_mut::<Settings>();
        settings.font_size_px = 15.0;
        settings.ctrl_wheel_font_zoom = true;
    });

    // 开启（默认）：Ctrl+滚轮仍然放大字号，且不移动终端回滚位置。
    terminal.update(&mut cx, |view, cx| view.apply_settings(cx));
    let notch = terminal.read_with(&cx, |view, _| view.line_height.as_f32() * 3.0);
    for _ in 0..11 {
        wheel_over_terminal(&mut cx, -notch * 0.01, true);
    }
    assert_eq!(terminal.read_with(&cx, |view, _| view.font_size), px(15.0));
    // Reverse direction starts a fresh gesture, independent of the small tail.
    terminal.update(&mut cx, |view, _| view.wheel_zoom = Default::default());
    wheel_over_terminal(&mut cx, notch, true);
    let zoomed = terminal.read_with(&cx, |view, _| view.font_size);
    assert!(zoomed > px(15.0), "Ctrl+滚轮应放大字号，实际 {zoomed:?}");
    assert_eq!(terminal.read_with(&cx, |view, _| view.scroll_state().0), 0);

    // 关闭：放大方向的手势既不改变字号，也不被当成普通滚动消费掉。
    cx.update(|_, cx| cx.global_mut::<Settings>().ctrl_wheel_font_zoom = false);
    wheel_over_terminal(&mut cx, 60.0, true);
    assert_eq!(terminal.read_with(&cx, |view, _| view.font_size), zoomed);
    assert_eq!(terminal.read_with(&cx, |view, _| view.scroll_state().0), 0);
    // 缩小方向同样被整体吞掉。
    wheel_over_terminal(&mut cx, -60.0, true);
    assert_eq!(terminal.read_with(&cx, |view, _| view.font_size), zoomed);
    assert_eq!(terminal.read_with(&cx, |view, _| view.scroll_state().0), 0);

    // 关闭开关只影响 Ctrl+滚轮：普通滚轮照旧滚动。
    wheel_over_terminal(&mut cx, 60.0, false);
    assert!(terminal.read_with(&cx, |view, _| view.scroll_state().0) > 0);
}

#[gpui::test]
fn scrollbar_modes_keep_live_drag_visible_and_preserve_hidden_selection(cx: &mut TestAppContext) {
    use nebula_settings::ScrollbarVisibility;

    let (terminal, mut window) = terminal_with_history(cx);
    window.update(|_, cx| {
        cx.global_mut::<Settings>().scrollbar_visibility = ScrollbarVisibility::Auto;
    });
    terminal.update(&mut window, |view, cx| {
        view.apply_settings(cx);
        view.error = None;
        view.spawn_at -= TerminalView::STARTUP_GRID_GRACE;
        view.copy_on_select = false;
        let history = (0..5000).map(|line| format!("row-{line}\r\n")).collect::<String>();
        super::super::startup_tests::feed(view, history.as_bytes());
        cx.notify();
    });
    draw(&mut window);
    let (edge, center, top, history) = terminal.read_with(&window, |view, _| {
        let (_, history) = view.scroll_state();
        let thumb = view.scrollbar_geometry(0, history).unwrap();
        assert_eq!(thumb.size.height, px(SCROLLBAR_MIN_THUMB));
        (thumb.center(), view.origin + gpui::point(px(50.0), px(50.0)), view.origin.y, history)
    });
    terminal.update(&mut window, |view, _| view.scroll_to_offset(0, view.scroll_state().0));
    window.simulate_mouse_move(edge, None, Modifiers::default());
    assert!(terminal.read_with(&window, |view, _| view.scrollbar_thumb(0, history).is_none()));
    window.simulate_mouse_down(edge, MouseButton::Left, Modifiers::default());
    assert!(terminal.read_with(&window, |view, _| view.selecting));
    assert!(!terminal.read_with(&window, |view, _| view.scrollbar_dragging()));
    window.simulate_mouse_up(edge, MouseButton::Left, Modifiers::default());
    terminal.update(&mut window, |view, _| {
        view.session.as_ref().unwrap().term.lock().selection = None;
    });

    for mode in [ScrollbarVisibility::Hover, ScrollbarVisibility::Always, ScrollbarVisibility::Auto]
    {
        window.update(|_, cx| cx.global_mut::<Settings>().scrollbar_visibility = mode);
        terminal.update(&mut window, |view, cx| {
            view.apply_settings(cx);
            view.scroll_to_offset(0, view.scroll_state().0);
        });
        window.simulate_mouse_move(center, None, Modifiers::default());
        assert_eq!(
            terminal.read_with(&window, |view, _| view.scrollbar_thumb(0, history).is_some()),
            mode == ScrollbarVisibility::Always,
        );
        if mode == ScrollbarVisibility::Auto {
            terminal.update(&mut window, |view, _| view.scroll_to_offset(20, 0));
        }
        window.simulate_mouse_move(edge, None, Modifiers::default());
        let grab_point = terminal.read_with(&window, |view, _| {
            view.scrollbar_thumb(view.scroll_state().0, history).unwrap().center()
        });
        let before = terminal.read_with(&window, |view, _| view.scroll_state().0);
        window.simulate_mouse_down(grab_point, MouseButton::Left, Modifiers::default());
        assert_eq!(terminal.read_with(&window, |view, _| view.scroll_state().0), before);
        assert!(terminal.read_with(&window, |view, _| view.scrollbar_dragging()));
        let grab = terminal.read_with(&window, |view, _| view.scrollbar_drag.unwrap());
        // Leaving the edge during a drag must retain feedback and ownership.
        window.simulate_mouse_move(
            gpui::point(edge.x - px(50.0), top + px(grab)),
            Some(MouseButton::Left),
            Modifiers::default(),
        );
        assert_eq!(terminal.read_with(&window, |view, _| view.scroll_state().0), history);
        window.simulate_mouse_move(
            gpui::point(edge.x - px(50.0), edge.y),
            Some(MouseButton::Left),
            Modifiers::default(),
        );
        assert_eq!(terminal.read_with(&window, |view, _| view.scroll_state().0), 0);
        assert!(terminal.read_with(&window, |view, _| view.scrollbar_thumb(0, history).is_some()));
        assert!(terminal.read_with(&window, |view, _| {
            view.session.as_ref().unwrap().term.lock().selection.is_none()
        }));
        window.simulate_mouse_up(
            gpui::point(px(1.0), px(1.0)),
            MouseButton::Left,
            Modifiers::default(),
        );
        draw(&mut window);
        assert!(!terminal.read_with(&window, |view, _| view.scrollbar_dragging()));
        assert_eq!(
            terminal.read_with(&window, |view, _| view.scrollbar_thumb(0, history).is_some()),
            mode == ScrollbarVisibility::Always,
        );
    }
}

#[gpui::test]
fn scrollbar_modes_never_capture_without_history_and_hover_clears_on_leave(
    cx: &mut TestAppContext,
) {
    use nebula_settings::ScrollbarVisibility;

    let (terminal, mut window, receiver) = link_fixture(cx, b"\x1b[?1000h");
    terminal.update(&mut window, |view, _| view.spawn_at -= TerminalView::STARTUP_GRID_GRACE);
    for mode in [ScrollbarVisibility::Auto, ScrollbarVisibility::Hover, ScrollbarVisibility::Always]
    {
        window.update(|_, cx| cx.global_mut::<Settings>().scrollbar_visibility = mode);
        terminal.update(&mut window, |view, cx| view.apply_settings(cx));
        draw(&mut window);
        let edge = terminal.read_with(&window, |view, _| view.scrollbar_hot_zone().center());
        window.simulate_mouse_move(edge, None, Modifiers::default());
        assert!(terminal.read_with(&window, |view, _| view.scrollbar_hovered));
        assert!(terminal.read_with(&window, |view, _| view.scrollbar_thumb(0, 0).is_none()));
        window.simulate_mouse_down(edge, MouseButton::Left, Modifiers::default());
        assert!(!terminal.read_with(&window, |view, _| view.scrollbar_dragging()));
        window.simulate_mouse_up(edge, MouseButton::Left, Modifiers::default());
        assert!(receiver.try_iter().any(|message| matches!(message, Msg::Input(_))));
        window.simulate_mouse_move(gpui::point(px(1.0), px(1.0)), None, Modifiers::default());
        draw(&mut window);
        assert!(!terminal.read_with(&window, |view, _| view.scrollbar_hovered));
    }
}

#[gpui::test]
fn compaction_gap_before_fixed_sidebar_does_not_hover_or_open_shifted_link(
    cx: &mut TestAppContext,
) {
    let wire = concat!(
        "\x1b[?1049h",
        r"\(x^2\) trailing prose link",
        "\x1b]8;;https://example.com/sidebar-edge\x1b\\X\x1b]8;;\x1b\\",
        "\x1b[44mSSSSSSSS\x1b[0m\r\n\r\nprompt> ",
    );
    let (view, mut window, _) = link_fixture(cx, wire.as_bytes());
    let mut shifted_col = 27;
    for _ in 0..8 {
        draw(&mut window);
        shifted_col = view.read_with(&window, |view, _| {
            let origin = view.session.as_ref().unwrap().term.lock().viewport_origin_for(view.rows);
            (0..view.cols)
                .find(|&column| {
                    view.math.source_cell(TermPoint::new(origin, Column(column)), origin)
                        == Some(TermPoint::new(origin, Column(27)))
                })
                .unwrap_or(27)
        });
        if shifted_col < 27 {
            break;
        }
    }
    assert!(shifted_col < 27, "rendered formula must compact the OSC 8 link left of column 27");

    for gap_col in (shifted_col + 1)..28 {
        let gap_pos = cell(&view, &window, gap_col);
        window.simulate_mouse_move(gap_pos, None, link_modifiers());
        assert!(
            view.read_with(&window, |view, _| view.link_hover.is_none()),
            "blank compaction gap column {gap_col} must not hover the shifted link"
        );
        window.simulate_mouse_down(gap_pos, MouseButton::Left, link_modifiers());
        window.simulate_mouse_up(gap_pos, MouseButton::Left, link_modifiers());
        assert_eq!(clipboard(&mut window).as_deref(), Some("before"));
    }

    let shifted_pos = cell(&view, &window, shifted_col);
    window.simulate_mouse_move(shifted_pos, None, link_modifiers());
    assert!(view.read_with(&window, |view, _| view.link_hover.is_some()));
    window.simulate_mouse_down(shifted_pos, MouseButton::Left, link_modifiers());
    window.simulate_mouse_up(shifted_pos, MouseButton::Left, Modifiers::default());
    assert_eq!(clipboard(&mut window).as_deref(), Some("https://example.com/sidebar-edge"));
}

#[gpui::test]
fn repeated_ctrl_letter_o_does_not_resize_local_or_ssh_terminal(cx: &mut TestAppContext) {
    use crate::gpui_shell::settings_fixture::{SettingsBytesGuard, lock_theme_studio};
    use nebula_terminal::event_loop::Msg;

    let _fixture_guard = lock_theme_studio();
    let _guard = SettingsBytesGuard::capture();
    let (terminal, mut window) = terminal_with_history(cx);
    let key = gpui::Keystroke::parse("ctrl-o").unwrap();
    for remote in [false, true] {
        let receiver = window.update(|window, cx| {
            {
                let settings = cx.global_mut::<Settings>();
                settings.font_size_px = 15.0;
                settings.ctrl_wheel_font_zoom = true;
            }
            terminal.update(cx, |view, cx| {
                view.apply_settings(cx);
                let receiver = if remote {
                    view.install_remote_files_test_session("fixture@remote", cx)
                } else {
                    view.install_completion_test_session()
                };
                if !remote
                    && crate::platform::Platform::current() == crate::platform::Platform::Windows
                {
                    super::super::startup_tests::feed(view, b"\x1b[?9001h");
                }
                view.focus_handle.focus(window, cx);
                receiver
            })
        });
        draw(&mut window);
        let before = terminal.read_with(&window, |view, _| (view.font_size, view.cols, view.rows));
        window.simulate_event(gpui::ModifiersChangedEvent {
            modifiers: Modifiers { control: true, ..Default::default() },
            capslock: Default::default(),
        });
        for _ in 0..2 {
            for held in [false, true] {
                window.simulate_event(gpui::KeyDownEvent {
                    keystroke: key.clone(),
                    is_held: held,
                    prefer_character_input: false,
                });
            }
            // Ctrl remains held when the letter is released.
            window.simulate_event(gpui::KeyUpEvent { keystroke: key.clone() });
        }
        let position = window.debug_bounds("mouse-terminal").unwrap().center();
        let notch = terminal.read_with(&window, |view, _| view.line_height * 3.0);
        for index in 0..11 {
            window.simulate_event(gpui::ScrollWheelEvent {
                position,
                delta: if index % 2 == 0 {
                    gpui::ScrollDelta::Lines(point(0.0, -3.0))
                } else {
                    gpui::ScrollDelta::Pixels(point(px(0.0), -notch))
                },
                modifiers: Modifiers { control: true, ..Default::default() },
                touch_phase: gpui::TouchPhase::Started,
            });
        }
        window.run_until_parked();
        assert_eq!(
            terminal.read_with(&window, |view, _| (view.font_size, view.cols, view.rows)),
            before,
            "Ctrl+O's Ctrl hold must not become wheel zoom: local/SSH={remote}"
        );
        window.simulate_event(gpui::ModifiersChangedEvent {
            modifiers: Default::default(),
            capslock: Default::default(),
        });
        window.run_until_parked();
        assert_eq!(
            terminal.read_with(&window, |view, _| (view.font_size, view.cols, view.rows)),
            before
        );
        let input: Vec<_> = receiver
            .try_iter()
            .filter_map(|msg| match msg {
                Msg::Input(bytes) => Some(bytes.into_owned()),
                _ => None,
            })
            .collect();
        assert_eq!(input.len(), 4, "local/SSH={remote}");
        if remote || crate::platform::Platform::current() != crate::platform::Platform::Windows {
            assert!(input.iter().all(|bytes| bytes == &[0x0f]));
        } else {
            assert!(input.iter().all(|bytes| {
                let records = String::from_utf8_lossy(bytes);
                records.starts_with("\x1b[79;")
                    && records.contains(";15;1;8;1_")
                    && records.contains(";15;0;8;1_")
            }));
        }
        window.simulate_event(gpui::ModifiersChangedEvent {
            modifiers: Modifiers { control: true, ..Default::default() },
            capslock: Default::default(),
        });
        wheel_over_terminal(&mut window, -notch.as_f32(), true);
        assert_eq!(terminal.read_with(&window, |view, _| view.font_size), px(14.0));
        window.simulate_event(gpui::KeyDownEvent {
            keystroke: key.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        window.simulate_event(gpui::KeyUpEvent { keystroke: key.clone() });
        let other_focus = window.update(|_, cx| cx.focus_handle());
        window.update(|window, cx| window.focus(&other_focus, cx));
        window.run_until_parked();
        window.update(|window, cx| {
            terminal.update(cx, |view, cx| view.focus_handle.focus(window, cx))
        });
        wheel_over_terminal(&mut window, -notch.as_f32(), true);
        assert_eq!(terminal.read_with(&window, |view, _| view.font_size), px(13.0));
        window.simulate_event(gpui::ModifiersChangedEvent {
            modifiers: Default::default(),
            capslock: Default::default(),
        });
    }
}

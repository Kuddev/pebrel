//! Clipboard intake must retain native editor ownership and avoid implicit Enter.

use super::*;
use gpui::TestAppContext;
use startup_tests::{feed, open};

mod acceptance;

const OWNER: &str = "pwsh:42:clipboard-fixture";
const TEXT: &str = "Write-Output \"alpha\"\r\nWrite-Output \"beta\"\r\n";

fn report(view: &mut TerminalView, name: &str, value: &str, cx: &mut Context<TerminalView>) {
    view.process_event(TermEvent::UserVar { name: name.into(), value: value.into() }, cx);
}

fn ready(view: &mut TerminalView, cx: &mut Context<TerminalView>) {
    view.suggest.suggest_env = crate::display::SuggestEnv::Local;
    report(view, "pebrel_shell", OWNER, cx);
    report(view, "pebrel_clipboard_ready", OWNER, cx);
    // OSC 133 belongs to StreamProcessor, not the test helper's VT-only parser.
    view.session.as_ref().unwrap().term.lock().nebula_add_prompt_mark();
    feed(view, b"\x1b[?9001hPS> ");
    view.session.as_ref().unwrap().term.lock().nebula_mark_prompt_input();
    cx.write_to_clipboard(ClipboardItem::new_string(TEXT.into()));
}

fn input(receiver: &std::sync::mpsc::Receiver<Msg>) -> Vec<u8> {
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
fn busy_text_clipboard_retries_only_the_original_paste(cx: &mut TestAppContext) {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    let (view, window, receiver) = open(cx);
    window.update(|window, _| window.activate_window());
    window.run_until_parked();
    let text = "语音输入 / voice ".repeat(128);
    for case in [
        "completed-command",
        "available",
        "busy",
        "late-release",
        "tracking-change",
        "bracketed",
        "alternate",
        "replaced",
        "changed-during-read",
        "typed",
        "superseded",
        "new-command",
        "cancelled-preedit",
        "replacement-session",
    ] {
        let mut replacement = None;
        let reads = Rc::new(Cell::new(0));
        let sequence = Rc::new(Cell::new(1));
        window.update(|window, cx| {
            view.update(cx, |view, cx| {
                let version = sequence.clone();
                let changed = sequence.clone();
                let count = reads.clone();
                let text = text.clone();
                view.paste_with(
                    window,
                    cx,
                    move || Some(version.get()),
                    move |_| {
                        count.set(count.get() + 1);
                        if count.get() == 1
                            || case == "busy"
                            || (case == "late-release" && count.get() < 5)
                        {
                            return None;
                        }
                        if case == "changed-during-read" {
                            changed.set(2);
                        }
                        Some(ClipboardItem::new_string(text.clone()))
                    },
                );
                match case {
                    "tracking-change" => feed(view, b"\x1b[?1003h"),
                    "bracketed" => feed(view, b"\x1b[?2004h"),
                    "alternate" => feed(view, b"\x1b[?1049h"),
                    "replaced" => sequence.set(2),
                    "completed-command" => {
                        assert!(view.command_started.is_none());
                        view.process_event(TermEvent::CommandStart, cx);
                        assert!(view.command_started.is_some());
                        view.process_event(
                            TermEvent::CommandDone { exit_code: Some(0), empty_prompt_zone: false },
                            cx,
                        );
                        assert!(view.command_started.is_none());
                    },
                    "new-command" => view.command_started = Some(std::time::Instant::now()),
                    "cancelled-preedit" => {
                        use gpui::EntityInputHandler as _;
                        view.replace_and_mark_text_in_range(None, "zh", None, window, cx);
                        view.unmark_text(window, cx);
                    },
                    "replacement-session" => {
                        replacement = Some(view.install_completion_test_session());
                    },
                    "typed" => view.write_input(b"x".to_vec(), cx),
                    "superseded" => view.paste_with(
                        window,
                        cx,
                        || None,
                        |_| Some(ClipboardItem::new_string("second".into())),
                    ),
                    _ => {},
                }
            });
        });
        window.run_until_parked();
        for delay in [10, 25, 55, 45, 100] {
            window.executor().advance_clock(Duration::from_millis(delay));
            window.run_until_parked();
        }
        let (expected, count) = match case {
            "available" | "tracking-change" => (text.as_str(), 2),
            "late-release" => (text.as_str(), 5),
            "changed-during-read" => ("", 2),
            "busy" => ("", 5),
            "typed" => ("x", 1),
            "superseded" => ("second", 1),
            _ => ("", 1),
        };
        assert_eq!(reads.get(), count, "{case}");
        assert_eq!(input(&receiver), expected.as_bytes(), "{case}");
        view.update(window, |view, _| feed(view, b"\x1b[?1049l\x1b[?2004l\x1b[?1003l"));
        if let Some(replacement) = replacement {
            assert!(input(&replacement).is_empty());
        }
    }
}

#[gpui::test]
fn late_clipboard_wakes_share_the_original_deadline_without_burst_reads(cx: &mut TestAppContext) {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    let (view, window, receiver) = open(cx);
    window.update(|window, _| window.activate_window());
    window.run_until_parked();
    let text = "语音识别 / sample 🧪 ".repeat(512);
    for (delay, available_at, expected_retries, deliver) in [
        // Dispatch after 30 ms: relative intervals used to put the final
        // attempt beyond the existing 150 ms deadline.
        (30_u64, 125_u64, 4, true),
        (110, 125, 2, true),
        (110, 151, 2, false),
        (151, 125, 0, false),
    ] {
        // GPUI services intermediate timers during advance_clock. Delay
        // dispatch itself instead of pretending an armed timer woke late.
        let started = window.update(|_, cx| cx.background_executor().now());
        window.executor().advance_clock(Duration::from_millis(delay));
        window.run_until_parked();
        let available = Rc::new(Cell::new(delay >= available_at));
        let reads = Rc::new(Cell::new(0));
        window.update(|window, cx| {
            view.update(cx, |view, cx| {
                let available = available.clone();
                let reads = reads.clone();
                let text = text.clone();
                view.retry_busy_text(
                    window,
                    cx,
                    started,
                    7,
                    || Some(7),
                    move |_| {
                        reads.set(reads.get() + 1);
                        available.get().then(|| ClipboardItem::new_string(text.clone()))
                    },
                );
            });
        });
        window.run_until_parked();
        if available_at > delay {
            window.executor().advance_clock(Duration::from_millis(available_at - delay));
            window.run_until_parked();
            assert!(input(&receiver).is_empty());
            available.set(true);
        }
        window.executor().advance_clock(Duration::from_millis(250));
        window.run_until_parked();
        assert_eq!(reads.get(), expected_retries, "delay {delay}, released {available_at}");
        assert_eq!(
            input(&receiver),
            if deliver { text.as_bytes() } else { &[] },
            "delay {delay}, released {available_at}"
        );
    }
}

#[gpui::test]
fn confirmed_text_is_not_written_or_broadcast_after_held_session_exit(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    let events = std::rc::Rc::new(std::cell::Cell::new(0));
    let _subscription = window.update(|_, cx| {
        let events = events.clone();
        cx.subscribe(&view, move |_, event, _| {
            if matches!(event, TerminalViewEvent::UserInput(_)) {
                events.set(events.get() + 1);
            }
        })
    });
    view.update(window, |view, cx| {
        view.hold_on_exit();
        feed(view, b"\x1b[?2004l");
        view.paste_now(TEXT, cx);
    });
    assert_eq!(input(&receiver), TEXT.replace("\r\n", "\r").as_bytes());
    assert_eq!(events.get(), 1);

    view.update(window, |view, cx| {
        view.process_event(TermEvent::Exit, cx);
        assert!(view.retain_on_exit());
        // The dialog holds a weak view, which still upgrades for a held pane.
        view.paste_now(TEXT, cx);
    });
    assert!(input(&receiver).is_empty());
    assert_eq!(events.get(), 1);
}

#[gpui::test]
fn repeated_image_pastes_deliver_readable_png_paths_to_one_pane(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    let mut encoded = std::io::Cursor::new(Vec::new());
    let pixels = image::RgbaImage::from_pixel(1, 1, image::Rgba([21, 47, 89, 255]));
    image::DynamicImage::ImageRgba8(pixels.clone())
        .write_to(&mut encoded, image::ImageFormat::Png)
        .unwrap();
    let clip = gpui::Image::from_bytes(gpui::ImageFormat::Png, encoded.into_inner());
    window.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_image(&clip)));
    view.update(window, |view, _| feed(view, b"\x1b[?2004l"));
    let mut paths = std::collections::HashSet::new();
    for paste in 1..=33 {
        window.update(|window, cx| view.update(cx, |view, cx| view.paste(window, cx)));
        window.run_until_parked();
        let path = String::from_utf8(input(&receiver)).unwrap();
        assert!(!path.is_empty(), "paste {paste} must reach the terminal");
        let data = std::fs::read(&path).unwrap();
        assert_eq!(image::load_from_memory(&data).unwrap().to_rgba8(), pixels);
        assert!(paths.insert(path), "each paste owns its temporary file");
    }
}

#[gpui::test]
fn expired_upload_cannot_discard_the_next_prompts_queued_image(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    let paste =
        |color, view: &mut TerminalView, window: &mut Window, cx: &mut Context<TerminalView>| {
            let mut encoded = std::io::Cursor::new(Vec::new());
            let pixels = image::RgbaImage::from_pixel(1, 1, image::Rgba(color));
            image::DynamicImage::ImageRgba8(pixels)
                .write_to(&mut encoded, image::ImageFormat::Png)
                .unwrap();
            let clip = gpui::Image::from_bytes(gpui::ImageFormat::Png, encoded.into_inner());
            cx.write_to_clipboard(ClipboardItem::new_image(&clip));
            view.paste(window, cx);
        };
    let current = [21, 47, 89, 255];
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            feed(view, b"\x1b[?2004l");
            paste([1, 2, 3, 255], view, window, cx);
            view.process_event(TermEvent::CommandStart, cx);
            paste([4, 5, 6, 255], view, window, cx);
            view.process_event(
                TermEvent::CommandDone { exit_code: Some(0), empty_prompt_zone: false },
                cx,
            );
            paste(current, view, window, cx);
            assert_eq!(view.image_paste.queued_count(), 2);
        });
    });
    window.run_until_parked();
    let path = String::from_utf8(input(&receiver)).unwrap();
    assert_eq!(image::open(path).unwrap().to_rgba8().get_pixel(0, 0).0, current);
    view.read_with(window, |view, _| assert_eq!(view.image_paste.queued_count(), 0));
}

#[gpui::test]
fn consecutive_image_pastes_queue_while_in_flight_and_separate_paths(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    let mut encoded = std::io::Cursor::new(Vec::new());
    let pixels = image::RgbaImage::from_pixel(1, 1, image::Rgba([21, 47, 89, 255]));
    image::DynamicImage::ImageRgba8(pixels)
        .write_to(&mut encoded, image::ImageFormat::Png)
        .unwrap();
    let clip = gpui::Image::from_bytes(gpui::ImageFormat::Png, encoded.into_inner());
    window.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_image(&clip)));
    view.update(window, |view, _| feed(view, b"\x1b[?2004l"));
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.paste(window, cx);
            view.paste(window, cx);
        });
        window.blur();
    });
    window.run_until_parked();
    let pasted = String::from_utf8(input(&receiver)).unwrap();
    let parts: Vec<&str> = pasted.split(' ').collect();
    assert_eq!(parts.len(), 2, "both queued pastes must land separated by a space: {pasted:?}");
    assert_ne!(parts[0], parts[1]);
    for path in parts {
        assert!(std::fs::metadata(path).is_ok(), "staged file missing: {path}");
    }
}

#[gpui::test]
fn native_clipboard_broadcast_keeps_multiline_input_unsubmitted(cx: &mut TestAppContext) {
    let supported = crate::platform::CAPABILITIES.native_shell_clipboard;
    for native_input in [true, false] {
        let (view, window, receiver) = open(cx);
        view.update(window, |view, cx| {
            ready(view, cx);
            if !native_input {
                feed(view, b"\x1b[?9001l");
            }
            for _ in 0..2 {
                assert_eq!(
                    view.native_clipboard_ready(),
                    supported,
                    "consecutive pastes retain editor admission"
                );
                assert_eq!(
                    cx.read_from_clipboard().and_then(|clip| clip.text()).as_deref(),
                    Some(TEXT)
                );
                view.apply_broadcast_text(TEXT, true, cx);
                let expected = if supported {
                    assert!(
                        !view.command_running,
                        "a native clipboard paste has not accepted the input"
                    );
                    assert!(view.suggest.last_committed.is_empty());
                    keymap::encode(
                        &gpui::Keystroke::parse("ctrl-shift-f11").unwrap(),
                        &view.term_mode(),
                    )
                    .unwrap()
                } else {
                    TEXT.replace("\r\n", "\r").into_bytes()
                };
                assert_eq!(input(&receiver), expected);
            }
        });
    }
}

#[gpui::test]
fn native_clipboard_does_not_retarget_stale_owner_or_remote_input(cx: &mut TestAppContext) {
    for remote in [false, true] {
        let (view, window, receiver) = open(cx);
        view.update(window, |view, cx| {
            ready(view, cx);
            if remote {
                view.suggest.suggest_env =
                    crate::display::SuggestEnv::Ssh { destination: "fixture.invalid".into() };
            } else {
                report(view, "pebrel_shell", "pwsh:99:replacement", cx);
            }
            view.apply_broadcast_text(TEXT, true, cx);
            assert_eq!(input(&receiver), TEXT.replace("\r\n", "\r").as_bytes());
        });
    }
}

#[gpui::test]
fn native_clipboard_action_is_admitted_only_on_supported_hosts(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            ready(view, cx);
            if crate::platform::CAPABILITIES.native_shell_clipboard {
                view.paste(window, cx);
                assert_eq!(
                    input(&receiver),
                    keymap::encode(
                        &gpui::Keystroke::parse("ctrl-shift-f11").unwrap(),
                        &view.term_mode()
                    )
                    .unwrap()
                );
            } else {
                assert!(!view.try_native_clipboard_paste(TEXT, true, cx));
                assert!(
                    input(&receiver).is_empty(),
                    "unsupported hosts never dispatch the native chord"
                );
            }
            assert!(!view.command_running);
        });
    });
}

#[gpui::test]
fn native_clipboard_revocation_and_changed_clipboard_keep_the_original_text(
    cx: &mut TestAppContext,
) {
    for case in ["revoked", "new-prompt", "command", "clipboard"] {
        let (view, window, receiver) = open(cx);
        view.update(window, |view, cx| {
            ready(view, cx);
            match case {
                "revoked" => report(view, "pebrel_clipboard_ready", "", cx),
                "new-prompt" => report(view, "pebrel_shell", OWNER, cx),
                "command" => view.process_event(TermEvent::CommandStart, cx),
                "clipboard" => cx.write_to_clipboard(ClipboardItem::new_string("new clip".into())),
                _ => unreachable!(),
            }
            view.apply_broadcast_text(TEXT, true, cx);
            assert_eq!(input(&receiver), TEXT.replace("\r\n", "\r").as_bytes(), "{case}");
        });
    }
}

#[gpui::test]
fn native_clipboard_yields_to_negotiated_paste_and_foreground_modes(cx: &mut TestAppContext) {
    for sequence in ["\x1b[?2004h", "\x1b[?1049h", "\x1b[>1u"] {
        let (view, window, receiver) = open(cx);
        view.update(window, |view, cx| {
            ready(view, cx);
            view.session.as_ref().unwrap().term.lock().set_options(pebrel_terminal::term::Config {
                kitty_keyboard: true,
                ..Default::default()
            });
            feed(view, sequence.as_bytes());
            view.apply_broadcast_text(TEXT, true, cx);
            let normalized = TEXT.replace("\r\n", "\r");
            let expected = if view.term_mode().contains(TermMode::BRACKETED_PASTE) {
                format!("\x1b[200~{normalized}\x1b[201~")
            } else {
                normalized
            };
            assert_eq!(input(&receiver), expected.as_bytes(), "{sequence:?}");
        });
    }
}

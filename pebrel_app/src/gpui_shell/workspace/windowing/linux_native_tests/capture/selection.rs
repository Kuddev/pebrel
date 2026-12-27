//! Manual hosted X11 acceptance. Real GPUI drag, isolated output and clipboard.
use super::*;

pub(super) async fn compare_selection(
    workspace: &Entity<NebulaWorkspace>,
    handle: AnyWindowHandle,
    output: &Path,
    args: impl Fn(&Path) -> Vec<String>,
    events: &Receiver<RuntimeCallback>,
    cx: &mut AsyncApp,
) {
    const SAMPLE: &str = "cargo test --lib";
    let command = r"printf '\033[2J\033[3J\033[H\n  \033[1;36mNIGHTLY\033[0m   /   local checks\n\n  \033[36m01\033[0m   cargo fmt --check\n  \033[36m02\033[0m   cargo check --all\n  \033[33m03\033[0m   cargo test --lib\n  \033[36m04\033[0m   cargo build --release\n\n  \033[32m%s%s\033[0m   4 steps   /   sample\n\n' RE ADY; read -r _";
    let (view, original) = handle
        .update(cx, |_, window, cx| {
            workspace.update(cx, |state, cx| {
                let original = state.active;
                state.add_terminal(window, cx);
                state.tab_meta[state.active].custom_name = Some("Checks".into());
                let view = state.tabs[state.active].focused_view().unwrap().clone();
                view.update(cx, |view, cx| view.run_command(command.into(), cx));
                cx.notify();
                (view, original)
            })
        })
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        let ready = handle
            .update(cx, |_, window, cx| {
                let read =
                    view.read(cx).runtime_read(workspace.read(cx).runtime_window_id, 64, None);
                window.refresh();
                window.draw(cx).clear(cx);
                read.is_ok_and(|r| r.text.contains("READY") && r.text.contains(SAMPLE))
            })
            .unwrap();
        if ready {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "selection example never reached READY");
        cx.background_executor().timer(Duration::from_millis(45)).await;
    }
    cx.background_executor().timer(Duration::from_millis(230)).await;
    let before = output.join("selection-before.png");
    shot(args(&before), events, cx).await;
    handle
        .update(cx, |_, window, cx| {
            let first = view.read(cx).qa_pointer_at(7.2, 5.5);
            let last = view.read(cx).qa_pointer_at(7.0 + SAMPLE.len() as f32 - 0.2, 5.5);
            for input in [
                PlatformInput::MouseMove(gpui::MouseMoveEvent {
                    position: first,
                    pressed_button: None,
                    modifiers: Default::default(),
                }),
                PlatformInput::MouseDown(MouseDownEvent {
                    position: first,
                    button: MouseButton::Left,
                    click_count: 1,
                    ..Default::default()
                }),
                PlatformInput::MouseMove(gpui::MouseMoveEvent {
                    position: last,
                    pressed_button: Some(MouseButton::Left),
                    modifiers: Default::default(),
                }),
                PlatformInput::MouseUp(MouseUpEvent {
                    position: last,
                    button: MouseButton::Left,
                    click_count: 1,
                    ..Default::default()
                }),
            ] {
                window.dispatch_event(input, cx);
                window.refresh();
                window.draw(cx).clear(cx);
            }
            assert_eq!(view.read(cx).qa_selection_text().as_deref(), Some(SAMPLE));
        })
        .unwrap();
    cx.background_executor().timer(Duration::from_millis(250)).await;
    shot(args(&output.join("selection-after.png")), events, cx).await;
    let mut plain = args(&output.join("selection-change.png"));
    plain.extend(["--before".into(), before.to_str().unwrap().to_owned()]);
    shot(plain, events, cx).await;
    let notes = crate::update_check::release_notes::current_version_section().unwrap();
    for (lang, header, keyword) in
        [("zh", "### 中文", "选区对比度"), ("en", "### English", "selection contrast")]
    {
        let index = notes
            .split(header)
            .nth(1)
            .unwrap()
            .lines()
            .filter(|line| line.starts_with("- "))
            .position(|line| line.contains(keyword))
            .unwrap()
            + 1;
        let mut promo = args(&output.join(format!("selection-{lang}.png")));
        promo.extend([
            "--before".into(),
            before.to_str().unwrap().to_owned(),
            "--highlight".into(),
            index.to_string(),
        ]);
        if lang == "en" {
            promo.push("--english".into());
        }
        shot(promo, events, cx).await;
    }
    handle
        .update(cx, |_, window, cx| {
            assert!(view.update(cx, |view, cx| view.copy_selection(false, window, cx)));
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()).as_deref(),
                Some(SAMPLE)
            );
            workspace.update(cx, |state, cx| {
                let fixture = state.active;
                assert_eq!(
                    state.tabs[fixture].focused_view().unwrap().entity_id(),
                    view.entity_id()
                );
                state.close_tab(fixture, window, cx);
                state.activate_tab(original, window, cx);
                assert_eq!(state.tabs.len(), 3);
            });
        })
        .unwrap();
    wait_for_panes(workspace, handle, ["forwardagent no", "forwardagent yes"], cx).await;
}

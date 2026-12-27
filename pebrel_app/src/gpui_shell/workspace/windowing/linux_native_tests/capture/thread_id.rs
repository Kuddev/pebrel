//! Manual hosted X11 proof for #1026. Use only a synthetic, non-user ID.
use super::*;

pub(super) async fn compare_id(
    workspace: &Entity<NebulaWorkspace>,
    handle: AnyWindowHandle,
    output: &Path,
    args: impl Fn(&Path) -> Vec<String>,
    events: &Receiver<RuntimeCallback>,
    cx: &mut AsyncApp,
) {
    const ID: &str = "0199a213-c2a4-7cf5-8f6b-d746fbb6e86c";
    let fixture = tempfile::tempdir().unwrap();
    let command = format!(
        r"printf '\033[?1049h\033[?1003h\033[?1006h\033[2J\033[H\n  \033[1;36mSESSION\033[0m   /   sample\n\n  {ID}   \033[33m%s%s\033[0m\n\n  local session history\n' ID LE; while [ ! -f refresh ]; do sleep 0.06; done; printf '\033[4;39H\033[K   \033[32m%s%s\033[0m\033[8;1H' RE ADY; read -r _"
    );
    let (view, original) = handle
        .update(cx, |_, window, cx| {
            workspace.update(cx, |state, cx| {
                let original = state.active;
                state.add_terminal_at(Some(fixture.path().to_owned()), None, window, cx);
                state.tab_meta[state.active].custom_name = Some("Session ID".into());
                let view = state.tabs[state.active].focused_view().unwrap().clone();
                view.update(cx, |view, cx| view.run_command(command, cx));
                cx.notify();
                (view, original)
            })
        })
        .unwrap();
    for (index, name) in
        ["id-before.png", "id-selected.png", "id-refreshed.png"].into_iter().enumerate()
    {
        if index == 1 {
            handle
                .update(cx, |_, window, cx| {
                    let first = view.read(cx).qa_pointer_at(2.2, 3.5);
                    let last = view.read(cx).qa_pointer_at(37.8, 3.5);
                    let modifiers = gpui::Modifiers { shift: true, ..Default::default() };
                    for event in [
                        PlatformInput::MouseMove(gpui::MouseMoveEvent {
                            position: first,
                            pressed_button: None,
                            modifiers,
                        }),
                        PlatformInput::MouseDown(MouseDownEvent {
                            position: first,
                            button: MouseButton::Left,
                            click_count: 1,
                            modifiers,
                            ..Default::default()
                        }),
                        PlatformInput::MouseMove(gpui::MouseMoveEvent {
                            position: last,
                            pressed_button: Some(MouseButton::Left),
                            modifiers,
                        }),
                        PlatformInput::MouseUp(MouseUpEvent {
                            position: last,
                            button: MouseButton::Left,
                            click_count: 1,
                            modifiers,
                            ..Default::default()
                        }),
                    ] {
                        window.dispatch_event(event, cx);
                        window.refresh();
                        window.draw(cx).clear(cx);
                    }
                })
                .unwrap();
        } else if index == 2 {
            std::fs::write(fixture.path().join("refresh"), b"ok").unwrap();
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            let ready = handle
                .update(cx, |_, window, cx| {
                    let state = workspace.read(cx);
                    let read = view.read(cx).runtime_read(state.runtime_window_id, 64, None);
                    window.refresh();
                    window.draw(cx).clear(cx);
                    read.is_ok_and(|r| {
                        r.text.contains(ID)
                            && r.text.contains(if index == 2 { "READY" } else { "IDLE" })
                    })
                })
                .unwrap();
            if ready {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "session fixture did not settle: {index}"
            );
            cx.background_executor().timer(Duration::from_millis(55)).await;
        }
        cx.background_executor().timer(Duration::from_millis(210)).await;
        if index > 0 {
            assert_eq!(cx.update(|cx| view.read(cx).qa_selection_text()).as_deref(), Some(ID));
        }
        shot(args(&output.join(name)), events, cx).await;
    }
    let mut pair = args(&output.join("id-pair.png"));
    pair.extend([
        "--before".into(),
        output.join("id-selected.png").to_str().unwrap().to_owned(),
        "--promo".into(),
    ]);
    shot(pair, events, cx).await;
    handle
        .update(cx, |_, window, cx| {
            window.dispatch_event(
                PlatformInput::KeyDown(gpui::KeyDownEvent {
                    keystroke: gpui::Keystroke::parse("ctrl-shift-c").unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                }),
                cx,
            );
            assert_eq!(cx.read_from_clipboard().and_then(|c| c.text()).as_deref(), Some(ID));
            assert!(view.read(cx).qa_selection_text().is_none());
            workspace.update(cx, |state, cx| {
                let fixture = state.active;
                assert_eq!(
                    state.tabs[fixture].focused_view().unwrap().entity_id(),
                    view.entity_id()
                );
                state.close_tab(fixture, window, cx);
                state.activate_tab(original, window, cx);
            });
        })
        .unwrap();
    wait_for_panes(workspace, handle, ["forwardagent no", "forwardagent yes"], cx).await;
}

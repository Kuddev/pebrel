//! Controlled, local search example. Real shell output, search worker,
//! selected spans, keyboard route, native X11 window, and local CLI.
use super::*;

pub(super) async fn compare_hits(
    workspace: &Entity<NebulaWorkspace>,
    handle: AnyWindowHandle,
    output: &Path,
    args: impl Fn(&Path) -> Vec<String>,
    events: &Receiver<RuntimeCallback>,
    cx: &mut AsyncApp,
) {
    // Split the literal in the launch command. Only the three formatted
    // messages can be counted, even if the terminal retained input echo.
    let command = r"printf '\033[2J\033[3J\033[H\n  \033[1;36mMETRO\033[0m   /   sync.log   /   demo\n\n  09:41:01   starting sync\n  09:41:02   connected\n  09:41:03   %s%s  cache miss\n  09:41:04   waiting 1s\n  09:41:05   %s%s  slow response\n  09:41:06   waiting 2s\n  09:41:08   %s%s  timeout\n  09:41:09   connected\n\n  \033[1;32m%s%s\033[0m   42 files synced\n\n' RE TRY RE TRY RE TRY DO NE; read -r _";
    let (view, original) = handle
        .update(cx, |_, window, cx| {
            workspace.update(cx, |state, cx| {
                let original = state.active;
                state.add_terminal(window, cx);
                state.tab_meta[state.active].custom_name = Some("Sync log".into());
                let view = state.tabs[state.active].focused_view().unwrap().clone();
                view.update(cx, |view, cx| view.run_command(command.into(), cx));
                cx.notify();
                (view, original)
            })
        })
        .unwrap();
    for (step, filename) in
        ["search-before.png", "search-first.png", "search-next.png"].into_iter().enumerate()
    {
        handle
            .update(cx, |_, window, cx| {
                if step == 1 {
                    view.update(cx, |view, cx| view.native_qa_find("RETRY", window, cx));
                } else if step == 2 {
                    window.dispatch_event(
                        PlatformInput::KeyDown(gpui::KeyDownEvent {
                            keystroke: gpui::Keystroke::parse("f3").unwrap(),
                            is_held: false,
                            prefer_character_input: false,
                        }),
                        cx,
                    );
                }
            })
            .unwrap();
        let start = std::time::Instant::now();
        loop {
            let ready = handle
                .update(cx, |_, window, cx| {
                    let id = workspace.read(cx).runtime_window_id;
                    let state = view.read(cx);
                    let ready = if step == 0 {
                        state.runtime_read(id, 64, None).is_ok_and(|r| {
                            r.text.contains("DONE") && r.text.matches("RETRY").count() == 3
                        })
                    } else {
                        state.native_qa_selected_hit() == Some((step - 1, 3))
                    };
                    window.refresh();
                    window.draw(cx).clear(cx);
                    ready
                })
                .unwrap();
            if ready {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "search fixture did not settle: {step}"
            );
            cx.background_executor().timer(Duration::from_millis(40)).await;
        }
        cx.background_executor().timer(Duration::from_millis(230)).await;
        shot(args(&output.join(filename)), events, cx).await;
    }
    let mut comparison = args(&output.join("search-change.png"));
    comparison
        .extend(["--before".into(), output.join("search-first.png").to_str().unwrap().to_owned()]);
    shot(comparison, events, cx).await;
    handle
        .update(cx, |_, window, cx| {
            workspace.update(cx, |state, cx| {
                let fixture = state.active;
                assert_eq!(
                    state.tabs[fixture].focused_view().unwrap().entity_id(),
                    view.entity_id()
                );
                state.close_tab(fixture, window, cx);
                state.activate_tab(original, window, cx);
                assert_eq!(state.tabs.len(), 3);
            })
        })
        .unwrap();
    wait_for_panes(workspace, handle, ["forwardagent no", "forwardagent yes"], cx).await;
}

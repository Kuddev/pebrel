//! Test-only X11 capture of delayed terminal details for two identically named tabs.
use super::*;
use crate::gpui_shell::workspace::tab_presentation::QA_HINTS;

fn point_to(handle: AnyWindowHandle, row: Option<usize>, cx: &mut AsyncApp) {
    handle
        .update(cx, |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            let position = row.map_or_else(
                || point(px(611.0), px(440.0)),
                |ix| {
                    window.debug_bounds_for_selector(&format!("sidebar-tab-{ix}")).unwrap().center()
                },
            );
            window.dispatch_event(
                PlatformInput::MouseMove(gpui::MouseMoveEvent {
                    position,
                    pressed_button: None,
                    modifiers: Default::default(),
                }),
                cx,
            );
            window.refresh();
            window.draw(cx).clear(cx);
        })
        .unwrap();
}

pub(super) async fn compare_details(
    workspace: &Entity<NebulaWorkspace>,
    handle: AnyWindowHandle,
    output: &Path,
    args: impl Fn(&Path) -> Vec<String>,
    events: &Receiver<RuntimeCallback>,
    cx: &mut AsyncApp,
) {
    let projects =
        tempfile::Builder::new().prefix("workshop").rand_bytes(0).tempdir_in("/tmp").unwrap();
    let original = cx.update(|cx| workspace.read(cx).active);
    let mut tabs = Vec::new();
    for project in ["storefront", "inventory"] {
        let dir = projects.path().join(project);
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("preview.sh"),r#"printf '\033[2J\033[3J\033[H\n  \033[1;36mPREVIEW\033[0m   /   local demo\n\n  $ pwd\n  %s\n\n  \033[1;32mREADY\033[0m   watching files\n\n' "$PWD"
read -r _
"#).unwrap();
        let (index, view) = handle
            .update(cx, |_, window, cx| {
                workspace.update(cx, |state, cx| {
                    state.add_terminal_at(Some(dir.clone()), None, window, cx);
                    let ix = state.active;
                    state.tab_meta[ix].custom_name = Some("Preview".into());
                    let view = state.tabs[ix].focused_view().unwrap().clone();
                    view.update(cx, |view, cx| view.run_command("sh preview.sh".into(), cx));
                    cx.notify();
                    (ix, view)
                })
            })
            .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(9);
        loop {
            let ready = handle
                .update(cx, |_, window, cx| {
                    let id = workspace.read(cx).runtime_window_id;
                    let ready = view.read(cx).runtime_read(id, 32, None).is_ok_and(|r| {
                        r.text.contains("READY") && r.text.contains(dir.to_str().unwrap())
                    });
                    window.refresh();
                    window.draw(cx).clear(cx);
                    ready
                })
                .unwrap();
            if ready {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "demo did not reach READY: {project}");
            cx.background_executor().timer(Duration::from_millis(60)).await;
        }
        tabs.push((index, view, dir));
    }
    point_to(handle, None, cx);
    cx.background_executor().timer(Duration::from_millis(330)).await;
    let base = output.join("hover-before.png");
    shot(args(&base), events, cx).await;
    for (ix, view, dir) in &tabs {
        let project = dir.file_name().unwrap().to_str().unwrap();
        QA_HINTS.with(|hints| hints.borrow_mut().clear());
        point_to(handle, Some(*ix), cx);
        cx.background_executor().timer(Duration::from_millis(820)).await;
        let expected = cx.update(|cx| view.read(cx).tab_tooltip("Preview"));
        assert!(expected.contains(dir.to_str().unwrap()), "missing observed directory");
        assert!(
            QA_HINTS.with(|hints| hints.borrow().iter().any(|text| text == &expected)),
            "missing native delayed tooltip: {project}"
        );
        assert_eq!(cx.update(|cx| workspace.read(cx).active), tabs[1].0);
        shot(args(&output.join(format!("hover-{project}.png"))), events, cx).await;
        if *ix == tabs[0].0 {
            let mut pair = args(&output.join("hover-change.png"));
            pair.extend(["--before".into(), base.to_str().unwrap().to_owned(), "--promo".into()]);
            shot(pair, events, cx).await;
        }
        point_to(handle, None, cx);
        cx.background_executor().timer(Duration::from_millis(300)).await;
    }
    handle
        .update(cx, |_, window, cx| {
            workspace.update(cx, |state, cx| {
                for (ix, view, _) in tabs.into_iter().rev() {
                    assert_eq!(
                        state.tabs[ix].focused_view().unwrap().entity_id(),
                        view.entity_id()
                    );
                    state.close_tab(ix, window, cx);
                }
                state.activate_tab(original, window, cx);
            });
        })
        .unwrap();
    wait_for_panes(workspace, handle, ["forwardagent no", "forwardagent yes"], cx).await;
}

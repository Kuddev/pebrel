//! Order entries through the real hit targets. Never run a saved command.
use super::*;
use crate::saved_commands::SavedCommands;

fn point_at(window: &mut Window, cx: &mut App, selector: &str) -> gpui::Point<gpui::Pixels> {
    window.refresh();
    window.draw(cx).clear(cx);
    let position = window.debug_bounds_for_selector(selector).expect(selector).center();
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
    position
}

fn click(window: &mut Window, cx: &mut App, selector: &str) {
    let position = point_at(window, cx, selector);
    window.dispatch_event(
        PlatformInput::MouseDown(MouseDownEvent {
            position,
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        }),
        cx,
    );
    window.dispatch_event(
        PlatformInput::MouseUp(MouseUpEvent {
            position,
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        }),
        cx,
    );
}

pub(super) async fn compare_order(
    workspace: &Entity<NebulaWorkspace>,
    handle: AnyWindowHandle,
    output: &Path,
    args: impl Fn(&Path) -> Vec<String>,
    events: &Receiver<RuntimeCallback>,
    cx: &mut AsyncApp,
) {
    let fixture = tempfile::tempdir().unwrap();
    let path = fixture.path().join("commands.json");
    let mut saved = SavedCommands::load_from(&path).unwrap();
    let tests = saved.insert("Run tests", "npm test", false).unwrap();
    let server = saved.insert("Start dev server", "npm run dev", false).unwrap();
    let build = saved.insert("Build for release", "npm run build", false).unwrap();
    saved.create_group("Frontend").unwrap();
    saved.create_group("Backend").unwrap();
    let frontend = saved.groups()[0].id.clone();
    let backend = saved.groups()[1].id.clone();
    let original = handle
        .update(cx, |_, window, cx| {
            workspace.update(cx, |state, cx| {
                let previous = std::mem::replace(&mut state.saved_commands, saved);
                state.toggle_command_manager(window, cx);
                previous
            })
        })
        .unwrap();
    cx.background_executor().timer(Duration::from_millis(300)).await;
    let first = output.join("commands-before.png");
    let selector = format!("command-move-up-{}", server.id);
    handle
        .update(cx, |_, window, cx| {
            point_at(window, cx, "saved-command-row-1");
            point_at(window, cx, &selector);
        })
        .unwrap();
    cx.background_executor().timer(Duration::from_millis(100)).await;
    shot(args(&first), events, cx).await;
    handle.update(cx, |_, window, cx| click(window, cx, &selector)).unwrap();
    cx.background_executor().timer(Duration::from_millis(110)).await;
    let reload = SavedCommands::load_from(&path).unwrap();
    assert_eq!(reload.commands(), &[server.clone(), tests.clone(), build.clone()]);
    handle
        .update(cx, |_, window, cx| {
            assert!(workspace.read(cx).command_manager_open);
            point_at(window, cx, "saved-command-row-0");
        })
        .unwrap();
    cx.background_executor().timer(Duration::from_millis(80)).await;
    shot(args(&output.join("commands-after.png")), events, cx).await;
    let section = crate::update_check::release_notes::current_version_section().unwrap();
    let rows = section.split("### 中文").nth(1).unwrap();
    let index = rows
        .lines()
        .filter(|s| s.starts_with("- "))
        .position(|line| line.contains("手动排序"))
        .unwrap()
        + 1;
    let mut comparison = args(&output.join("commands-change.png"));
    comparison.extend([
        "--before".into(),
        first.to_str().unwrap().to_owned(),
        "--highlight".into(),
        index.to_string(),
    ]);
    shot(comparison, events, cx).await;
    // Folders follow the commands in a virtualized list. Reveal both rows
    // before resolving their hit targets; an offscreen row has no element.
    handle
        .update(cx, |_, window, cx| {
            workspace.update(cx, |state, cx| {
                state.command_manager_scroll.scroll_to_item_strict(3, gpui::ScrollStrategy::Top);
                cx.notify();
            });
            window.refresh();
            window.draw(cx).clear(cx);
        })
        .unwrap();
    cx.background_executor().timer(Duration::from_millis(160)).await;
    handle
        .update(cx, |_, window, cx| {
            point_at(window, cx, &format!("command-group-{backend}"));
        })
        .unwrap();
    cx.background_executor().timer(Duration::from_millis(90)).await;
    shot(args(&output.join("folders-before.png")), events, cx).await;
    handle
        .update(cx, |_, window, cx| click(window, cx, &format!("group-move-up-{backend}")))
        .unwrap();
    cx.background_executor().timer(Duration::from_millis(150)).await;
    handle
        .update(cx, |_, window, cx| {
            workspace.update(cx, |state, cx| {
                assert!(state.command_manager_open);
                state.toggle_command_manager(window, cx);
                state.toggle_command_manager(window, cx);
                assert_eq!(state.saved_commands.commands(), &[server, tests, build]);
                assert_eq!(state.saved_commands.groups()[0].id, backend);
                assert_eq!(state.saved_commands.groups()[1].id, frontend);
                assert_eq!(state.tabs.len(), 3);
            });
        })
        .unwrap();
    // A previous hover can still have a pending tooltip when a virtualized
    // row is reused. Park outside the manager before the reload screenshots.
    handle
        .update(cx, |_, window, cx| {
            window.dispatch_event(
                PlatformInput::MouseMove(gpui::MouseMoveEvent {
                    position: point(px(315.0), px(495.0)),
                    pressed_button: None,
                    modifiers: Default::default(),
                }),
                cx,
            );
            window.refresh();
            window.draw(cx).clear(cx);
        })
        .unwrap();
    cx.background_executor().timer(Duration::from_millis(400)).await;
    shot(args(&output.join("commands-reloaded.png")), events, cx).await;
    handle
        .update(cx, |_, window, cx| {
            workspace.update(cx, |state, cx| {
                state.command_manager_scroll.scroll_to_item_strict(3, gpui::ScrollStrategy::Top);
                cx.notify();
            });
            window.refresh();
            window.draw(cx).clear(cx);
        })
        .unwrap();
    cx.background_executor().timer(Duration::from_millis(150)).await;
    handle
        .update(cx, |_, window, cx| {
            assert!(
                window.debug_bounds_for_selector(&format!("command-group-{backend}")).is_some()
            );
            window.refresh();
            window.draw(cx).clear(cx);
        })
        .unwrap();
    cx.background_executor().timer(Duration::from_millis(80)).await;
    shot(args(&output.join("folders-reloaded.png")), events, cx).await;
    handle
        .update(cx, |_, window, cx| {
            workspace.update(cx, |state, cx| {
                state.toggle_command_manager(window, cx);
                state.saved_commands = original;
            });
        })
        .unwrap();
    wait_for_panes(workspace, handle, ["forwardagent no", "forwardagent yes"], cx).await;
}

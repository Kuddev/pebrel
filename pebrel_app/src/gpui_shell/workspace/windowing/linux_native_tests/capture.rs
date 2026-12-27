//! Exercise the production CLI and local transport on the isolated native X11 test app.
use super::*;
use crate::cli::{Options, Subcommands};
use crate::runtime_api::{RuntimeCallback, RuntimeServer, run_cli};
use clap::Parser;
use gpui::AsyncApp;
use pebrel_split::{SplitDirection, SplitNav};
use std::path::Path;
use std::sync::mpsc::{self, Receiver};

mod commands;
mod hover;
mod search;
mod selection;
mod thread_id;

async fn shot(args: Vec<String>, events: &Receiver<RuntimeCallback>, cx: &mut AsyncApp) {
    let task = cx.background_executor().spawn(async move {
        match Options::try_parse_from(args).unwrap().subcommands {
            Some(Subcommands::Ctl(options)) => run_cli(options),
            Some(Subcommands::Tab(options)) => crate::runtime_api::shortcuts::tab(options),
            _ => panic!("expected a capture or tab command"),
        }
        .map_err(|e| e.to_string())
    });
    // Do not block GPUI while the CLI waits for the native dispatcher.
    let start = std::time::Instant::now();
    loop {
        if let Ok(RuntimeCallback::Control(message)) = events.try_recv() {
            assert!(matches!(
                &message.command,
                RuntimeCommand::CaptureWindow(_) | RuntimeCommand::SetTabColor { .. }
            ));
            cx.update(|cx| dispatch_runtime(message, cx));
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "no CLI request received");
        cx.background_executor().timer(Duration::from_millis(10)).await;
    }
    task.await.unwrap();
}

// Isolated, fixed demonstration output, not real checkout paths or machine logs.
// Use the two real shell PTYs so the swap has to carry both screens with it.
const SOURCE: &str = r"printf '\033[2J\033[H\n  \033[1;36m%s%s\033[0m   /   demo\n\n  $ git diff --stat\n\n  src/main.rs      \033[36m+ 24\033[0m\n  src/session.rs   \033[36m+ 12\033[0m\n  src/terminal.rs  \033[36m+ 18\033[0m\n\n  \033[36m━━━━━━━━━━━━━━━━━━━━━━━━━━━━\033[0m\n\n  3 files changed\n  54 insertions\n\n' SO URCE; read -r _";
const TESTS: &str = r"printf '\033[2J\033[H\n  \033[1;33m%s%s\033[0m    /   demo\n\n  $ cargo test\n\n  \033[33mPASS\033[0m   split_left\n  \033[33mPASS\033[0m   swap_panes\n  \033[33mPASS\033[0m   keep_focus\n  \033[33mPASS\033[0m   keep_history\n\n  \033[33m━━━━━━━━━━━━━━━━━━━━━━━━━━━━\033[0m\n\n  4 passed   0 failed\n\n' TE STS; read -r _";

async fn wait_for_panes(
    workspace: &Entity<NebulaWorkspace>,
    handle: AnyWindowHandle,
    expected: [&str; 2],
    cx: &mut AsyncApp,
) {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        let ready = handle
            .update(cx, |_, window, cx| {
                let state = workspace.read(cx);
                let WorkspaceTab::Terminal { panes, tree, .. } = &state.tabs[state.active] else {
                    panic!("expected the split tab");
                };
                let leaves = tree.leaves();
                assert_eq!(leaves.len(), 2);
                let ready = leaves.iter().zip(expected).all(|(id, marker)| {
                    let pane = panes.iter().find(|pane| pane.id == *id).unwrap();
                    pane.view
                        .read(cx)
                        .runtime_read(state.runtime_window_id, 32, None)
                        .is_ok_and(|read| read.text.contains(marker))
                });
                if ready {
                    window.refresh();
                    window.draw(cx).clear(cx);
                }
                ready
            })
            .unwrap();
        if ready {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "expected {expected:?} in pane order");
        cx.background_executor().timer(Duration::from_millis(50)).await;
    }
    // The native X server still has to present the submitted frame.
    cx.background_executor().timer(Duration::from_millis(200)).await;
}

pub(super) async fn compare_swap(
    workspace: &Entity<NebulaWorkspace>,
    handle: AnyWindowHandle,
    output: &Path,
    cx: &mut AsyncApp,
) {
    let (sender, events) = mpsc::channel();
    let hub = cx.update(|cx| cx.global::<WindowRegistry>().runtime_hub.clone());
    let _server = RuntimeServer::spawn_callback(move |event| sender.send(event).unwrap(), hub)
        .expect("isolated runtime");
    let id = handle
        .update(cx, |_, window, cx| {
            workspace.update(cx, |state, cx| {
                state.split_focused(SplitDirection::LeftRight, window, cx).unwrap();
                let Some(WorkspaceTab::Terminal { panes, .. }) = state.tabs.get_mut(state.active)
                else {
                    panic!("expected a terminal")
                };
                assert_eq!(panes.len(), 2);
                panes[0].custom_name = Some("Source".into());
                panes[1].custom_name = Some("Tests".into());
                for (pane, demo) in panes.iter().zip([SOURCE, TESTS]) {
                    pane.view.update(cx, |view, cx| view.run_command(demo.into(), cx));
                }
                cx.notify();
                state.runtime_window_id.to_string()
            })
        })
        .unwrap();
    wait_for_panes(workspace, handle, ["SOURCE", "TESTS"], cx).await;
    let before = output.join("split-before.png");
    let after = output.join("split-change.png");
    let args = |path: &Path| {
        vec![
            "pebrel".into(),
            "ctl".into(),
            "shot".into(),
            "--window".into(),
            id.clone(),
            "-o".into(),
            path.to_str().unwrap().to_owned(),
        ]
    };
    shot(args(&before), &events, cx).await;
    handle
        .update(cx, |_, window, cx| {
            workspace.update(cx, |state, cx| {
                state.swap_pane(SplitNav::Left, window, cx);
            });
        })
        .unwrap();
    wait_for_panes(workspace, handle, ["TESTS", "SOURCE"], cx).await;
    let mut command = args(&after);
    command.extend(["--before".into(), before.to_str().unwrap().to_owned(), "--promo".into()]);
    let section = crate::update_check::release_notes::current_version_section().unwrap();
    if let Some(line) = section.split("### 中文").nth(1).and_then(|text| {
        text.lines().filter(|s| s.starts_with("- ")).position(|s| s.contains("交换位置"))
    }) {
        command.extend(["--highlight".into(), (line + 1).to_string()]);
    }
    shot(command, &events, cx).await;
    let original = image::open(&before).unwrap();
    let comparison = image::open(&after).unwrap();
    assert!(comparison.width() > original.width());
    assert!(comparison.height() > original.height());
    // Same-size windows in the two comparison slots. Ignore the title bar,
    // cursor and tab strip: an unchanged body isn't evidence of a swap.
    let original = original.to_rgba8();
    let comparison = comparison.to_rgba8();
    let pad = (comparison.width() - 2 * original.width()) / 3;
    let top = comparison.height() - original.height() - pad;
    let mut changed = 0;
    for (x, y, pixel) in original.enumerate_pixels() {
        assert_eq!(pixel, comparison.get_pixel(pad + x, top + y));
        if y > 125 && comparison.get_pixel(pad * 2 + original.width() + x, top + y) != pixel {
            changed += 1;
        }
    }
    assert!(changed > 1000, "only {changed} changed body pixels after swapping");

    // Independent check of a very small update. A visible 2.5px strip must
    // survive even when the overall fraction of changed pixels is tiny.
    handle
        .update(cx, |_, window, cx| {
            workspace.update(cx, |state, cx| {
                assert_eq!(state.tabs.len(), 1);
                state.add_terminal(window, cx);
                state.add_terminal(window, cx);
                for (meta, title) in state.tab_meta.iter_mut().zip(["Source", "Tests", "Deploy"]) {
                    meta.custom_name = Some(title.into());
                }
                state.activate_tab(0, window, cx);
                cx.notify();
            });
        })
        .unwrap();
    wait_for_panes(workspace, handle, ["TESTS", "SOURCE"], cx).await;
    let base = output.join("tabs-before.png");
    shot(args(&base), &events, cx).await;
    let colors = ["#70d5ff", "#8eebb9", "#ff8966"];
    for (index, color) in colors.iter().enumerate() {
        let command = vec![
            "pebrel".into(),
            "tab".into(),
            "color".into(),
            index.to_string(),
            color.to_string(),
            "--window".into(),
            id.clone(),
        ];
        shot(command, &events, cx).await;
    }
    cx.update(|cx| {
        let state = workspace.read(cx);
        assert_eq!(state.active, 0);
        for (meta, color) in state.tab_meta.iter().zip(colors) {
            assert_eq!(crate::runtime_api::format_tab_color(meta.color.unwrap()), color);
        }
    });
    wait_for_panes(workspace, handle, ["TESTS", "SOURCE"], cx).await;
    let mut comparison = args(&output.join("tabs-change.png"));
    comparison.extend(["--before".into(), base.to_str().unwrap().to_owned()]);
    shot(comparison, &events, cx).await;

    // Capture an actual local config expansion for the SSH changelog entry.
    // Both panes use the same isolated file. -G exits without connecting to a
    // server; neither a running agent nor a real identity is required.
    let fixture = tempfile::tempdir().unwrap();
    let directory = fixture.path().to_str().unwrap();
    assert!(!directory.contains(['\'', '\n', '\r']));
    std::fs::write(
        fixture.path().join("demo.conf"),
        "Host preview\n    HostName preview.invalid\n\nHost build\n    HostName build.invalid\n    ForwardAgent yes\n",
    )
    .unwrap();
    handle
        .update(cx, |_, window, cx| {
            workspace.update(cx, |state, cx| {
                state.activate_tab(2, window, cx);
                state.tab_meta[2].custom_name = Some("SSH".into());
                state.split_focused(SplitDirection::LeftRight, window, cx).unwrap();
                let WorkspaceTab::Terminal { panes, .. } = &mut state.tabs[2] else {
                    panic!("expected a terminal");
                };
                assert_eq!(panes.len(), 2);
                for (pane, (host, color)) in panes.iter_mut().zip([("preview", 36), ("build", 33)]) {
                    pane.custom_name = Some(host.into());
                    let command = format!(
                        r#"cd '{directory}' && printf '\033[2J\033[H\n  \033[1;{color}m%s\033[0m  /  demo.conf\n\n' '{host}' && awk '/^Host / {{print_host = $2 == "{host}"}} print_host && NF {{print "  " $0}}' demo.conf && printf '\033[9;1H  $ ssh -G -F demo.conf {host}\n\n' && ssh -G -F demo.conf {host} 2>/dev/null | awk '/^hostname / {{print "  " $0}} /^forwardagent / {{printf "  \033[1;{color}m%s\033[0m\n\n",$0}}'; read -r _"#
                    );
                    pane.view.update(cx, |view, cx| view.run_command(command, cx));
                }
                cx.notify();
            });
        })
        .unwrap();
    wait_for_panes(workspace, handle, ["forwardagent no", "forwardagent yes"], cx).await;
    shot(args(&output.join("ssh-config.png")), &events, cx).await;
    for (lang, heading) in [("en", "### English"), ("zh", "### 中文")] {
        let line = section
            .split(heading)
            .nth(1)
            .unwrap()
            .lines()
            .filter(|s| s.starts_with("- "))
            .position(|s| s.contains("ForwardAgent yes"))
            .unwrap();
        let mut command = args(&output.join(format!("caption-{lang}.png")));
        command.extend(["--highlight".into(), (line + 1).to_string()]);
        if lang == "en" {
            command.push("--english".into());
        }
        shot(command, &events, cx).await;
    }

    if std::env::var("GITHUB_EVENT_NAME").as_deref() == Ok("workflow_dispatch")
        && std::env::var("RUNNER_ENVIRONMENT").as_deref() == Ok("github-hosted")
    {
        // Capture the log before moving the pointer across picker/manager
        // actions: a delayed hover hint must not appear in an unrelated frame.
        selection::compare_selection(workspace, handle, output, &args, &events, cx).await;
        search::compare_hits(workspace, handle, output, &args, &events, cx).await;
        hover::compare_details(workspace, handle, output, &args, &events, cx).await;
        history(workspace, handle, output, &args, &events, cx).await;
        commands::compare_order(workspace, handle, output, &args, &events, cx).await;
        thread_id::compare_id(workspace, handle, output, &args, &events, cx).await;
    }
}

/// Exercise the production scanner, picker and screenshot command on synthetic
/// history, not a user's live sessions. Never execute any of the resume commands.
async fn history(
    workspace: &Entity<NebulaWorkspace>,
    handle: AnyWindowHandle,
    output: &Path,
    args: impl Fn(&Path) -> Vec<String>,
    events: &Receiver<RuntimeCallback>,
    cx: &mut AsyncApp,
) {
    use crate::gpui_shell::workspace::{
        QuickJumpFilter, WorkspacePaletteAction, WorkspacePaletteFilter,
    };
    let home = output.join("sample-codex");
    assert_eq!(crate::platform::dirs::codex_home(), Some(home.clone()));
    let sessions = home.join("sessions/2026/12/01");
    std::fs::create_dir_all(&sessions).unwrap();
    let samples = [
        ("Review the release checklist", "desktop", 3),
        ("Trace a flaky test", "engine", 18),
        ("Write release notes", "docs", 56),
        ("Improve keyboard navigation", "editor", 135),
        ("Compare startup traces", "desktop", 212),
        ("Explain the sync worker", "cloud", 420),
        ("Excluded guardian", "other", 1),
        ("Excluded foreign identity", "other", 2),
    ];
    let thread = |n: usize| format!("0199a213-c2a4-7cf5-8f6b-{n:012}");
    for (n, (title, project, minutes)) in samples.into_iter().enumerate() {
        let cwd = home.join("work").join(project);
        std::fs::create_dir_all(&cwd).unwrap();
        let meta = json!({"type":"session_meta","payload":{
            "source":"vscode", "originator":"codex-tui",
            "session_id":thread(if n == 7 { 200 } else { n }),
            "thread_source":if n == 6 { "guardian" } else { "user" }, "cwd":cwd,
        }});
        let item = json!({"type":"response_item","payload":{"role":"user", "content":[{"type":"input_text", "text":title}]}});
        let path = sessions.join(format!("rollout-demo-{}.jsonl", thread(n)));
        std::fs::write(&path, format!("{meta}\n{item}\n")).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - Duration::from_secs(minutes * 60))
            .unwrap();
    }
    handle
        .update(cx, |_, window, cx| {
            workspace.update(cx, |state, cx| {
                state.open_quick_jump_palette(window, cx);
                state.set_workspace_palette_filter(
                    WorkspacePaletteFilter::QuickJump(QuickJumpFilter::Agents),
                    window,
                    cx,
                );
                cx.notify();
            });
        })
        .unwrap();
    let before = output.join("history-all.png");
    for (index, filename) in
        ["history-all.png", "history-search.png", "history-hover.png"].into_iter().enumerate()
    {
        if index == 1 {
            handle
                .update(cx, |_, window, cx| {
                    workspace.update(cx, |state, cx| {
                        state
                            .command_palette_input
                            .update(cx, |input, cx| input.set_value("release", window, cx));
                        cx.notify();
                    });
                })
                .unwrap();
        }
        cx.background_executor().timer(Duration::from_millis(300)).await;
        handle
            .update(cx, |_, window, cx| {
                let rows = workspace.read(cx).filtered_palette_rows(cx);
                let expected: &[usize] = if index == 0 { &[0, 1, 2, 3, 4, 5] } else { &[0, 2] };
                assert_eq!(rows.len(), expected.len());
                for (row, &n) in rows.iter().zip(expected) {
                    let (title, project, _) = samples[n];
                    assert_eq!(row.label, title);
                    assert_eq!(row.hover_actions.len(), 2);
                    for (item, action) in row.hover_actions.iter().zip(["resume", "fork"]) {
                        let WorkspacePaletteAction::RunAiSession { command, cwd } = &item.action
                        else {
                            panic!("wrong action")
                        };
                        assert_eq!(command, &format!("codex {action} {}", thread(n)));
                        assert_eq!(*cwd, Some(home.join("work").join(project)));
                    }
                }
                window.refresh();
                window.draw(cx).clear(cx);
                if index == 2 {
                    let row = window.debug_bounds_for_selector("command-palette-row-0").unwrap();
                    window.dispatch_event(
                        PlatformInput::MouseMove(gpui::MouseMoveEvent {
                            position: row.center(),
                            pressed_button: None,
                            modifiers: Default::default(),
                        }),
                        cx,
                    );
                    window.refresh();
                    window.draw(cx).clear(cx);
                }
            })
            .unwrap();
        cx.background_executor().timer(Duration::from_millis(125)).await;
        shot(args(&output.join(filename)), events, cx).await;
    }
    let mut compare = args(&output.join("history-change.png"));
    compare.extend(["--before".into(), before.to_str().unwrap().to_owned()]);
    shot(compare, events, cx).await;
    handle
        .update(cx, |_, window, cx| {
            workspace.update(cx, |state, cx| state.close_command_palette(window, cx));
        })
        .unwrap();
    wait_for_panes(workspace, handle, ["forwardagent no", "forwardagent yes"], cx).await;
}

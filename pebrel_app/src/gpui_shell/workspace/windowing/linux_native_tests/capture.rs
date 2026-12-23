//! Exercise the production CLI and local transport on the isolated native X11 test app.
use super::*;
use crate::cli::{Options, Subcommands};
use crate::runtime_api::{RuntimeCallback, RuntimeServer, run_cli};
use clap::Parser;
use gpui::AsyncApp;
use pebrel_split::{SplitDirection, SplitNav};
use std::path::Path;
use std::sync::mpsc::{self, Receiver};

async fn shot(args: Vec<String>, events: &Receiver<RuntimeCallback>, cx: &mut AsyncApp) {
    let task = cx.background_executor().spawn(async move {
        let Some(Subcommands::Ctl(options)) = Options::try_parse_from(args).unwrap().subcommands
        else {
            panic!("expected a ctl command")
        };
        run_cli(options).map_err(|e| e.to_string())
    });
    // Do not block GPUI while the CLI waits for the native dispatcher.
    let start = std::time::Instant::now();
    loop {
        if let Ok(RuntimeCallback::Control(message)) = events.try_recv() {
            assert!(matches!(&message.command, RuntimeCommand::CaptureWindow(_)));
            cx.update(|cx| dispatch_runtime(message, cx));
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "CLI did not send window.capture");
        cx.background_executor().timer(Duration::from_millis(10)).await;
    }
    task.await.unwrap();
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
                panes[1].custom_name = Some("History".into());
                cx.notify();
                state.runtime_window_id.to_string()
            })
        })
        .unwrap();
    cx.background_executor().timer(Duration::from_millis(450)).await;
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
    cx.background_executor().timer(Duration::from_millis(450)).await;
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
}

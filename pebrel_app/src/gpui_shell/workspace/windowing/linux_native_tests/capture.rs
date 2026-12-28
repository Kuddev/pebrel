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

// Isolated, fixed demonstration output, not real checkout paths or machine logs.
// Use the two real shell PTYs so the swap has to carry both screens with it.
const SOURCE: &str = r"printf '\033[2J\033[H\n  \033[1;36m%s%s\033[0m   /   demo\n\n  $ git diff --stat\n\n  src/main.rs      \033[36m+ 24\033[0m\n  src/session.rs   \033[36m+ 12\033[0m\n  src/terminal.rs  \033[36m+ 18\033[0m\n\n  \033[36m━━━━━━━━━━━━━━━━━━━━━━━━━━━━\033[0m\n\n  3 files changed\n  54 insertions\n\n' SO URCE; read -r _";
const TESTS: &str = r"printf '\033[2J\033[H\n  \033[1;33m%s%s\033[0m    /   demo\n\n  $ cargo test\n\n  \033[33mPASS\033[0m   split_left\n  \033[33mPASS\033[0m   swap_panes\n  \033[33mPASS\033[0m   keep_focus\n  \033[33mPASS\033[0m   keep_history\n\n  \033[33m━━━━━━━━━━━━━━━━━━━━━━━━━━━━\033[0m\n\n  4 passed   0 failed\n\n' TE STS; read -r _";

// The swap demo is deliberately unrelated. Clear that fixture's scrollback
// as well as its viewport so folding can't bring its shell input back on screen.
const HIVE: &str = r"printf '\033[2J\033[3J\033[H\nHive Session ID = e055c180-1ce2-4f89-8f45-15438971b656\n\nhive (default)> show tables;\n\n'; for i in 01 02 03 04 05 06 07 08 09 10 11 12; do printf '2026-12-23 20:38:35,3%s \033[33mWARN\033[0m DataNucleus.MetaData: Metadata has jdbc-type of null. Ignored\n' $i; done; printf '\nOK\norders\ncustomers\n\nTime taken: 0.214 seconds\n\nhive (default)> '; read -r _";
const HBASE: &str = r"printf '\033[2J\033[3J\033[H\nHBase Shell\n\nhbase(main):001:0> list\n\nTABLE\norders\ncustomers\n\n2 row(s)\nTook 0.0034 seconds\n\nhbase(main):002:0> '; read -r _";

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
                for (pane, demo) in
                    panes.iter().zip([format!("{SOURCE}; {HBASE}"), format!("{TESTS}; {HIVE}")])
                {
                    pane.view.update(cx, |view, cx| view.run_command(demo, cx));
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

    // Exercise the same production capture path with VT output, not a mock UI.
    handle
        .update(cx, |_, _, cx| {
            workspace.update(cx, |state, cx| {
                let WorkspaceTab::Terminal { panes, .. } = &mut state.tabs[state.active] else {
                    unreachable!()
                };
                panes[0].custom_name = Some("HBase".into());
                panes[1].custom_name = Some("Hive".into());
                for pane in panes {
                    pane.view.update(cx, |view, cx| {
                        view.runtime_send_key(
                            crate::runtime_api::RuntimeKey::Enter,
                            Default::default(),
                            1,
                            cx,
                        )
                        .unwrap();
                    });
                }
            });
        })
        .unwrap();
    wait_for_panes(workspace, handle, ["Time taken: 0.214", "hbase(main):002:0>"], cx).await;
    let path = output.join("terminal-log-prompts.png");
    shot(args(&path), &events, cx).await;
    let frame = image::open(path).unwrap().to_rgb8();
    // The PTYs provide text, not these fills. Check the presented image as
    // well as the raw terminal: skipping paint must not pass this fixture.
    let mut chips = [0usize; 2];
    let mut badge = 0;
    for (x, y, pixel) in frame.enumerate_pixels() {
        if y < 55 {
            continue;
        }
        let near = |rgb: [u8; 3]| pixel.0.iter().zip(rgb).all(|(&a, b)| a.abs_diff(b) <= 6);
        // The right pane is inactive: pane_header::layout blends 20% of
        // the Nord surface over both its background and foreground.
        let side = usize::from(x >= frame.width() / 2);
        let fill = [[0x21, 0x4d, 0x78], [0x23, 0x48, 0x6d]][side];
        if near(fill) {
            chips[side] += 1;
        }
        if near([0x28, 0x48, 0x66]) {
            badge += 1;
        }
    }
    assert!(chips.iter().all(|n| *n > 100), "missing prompt fills: {chips:?}");
    assert!(badge > 50, "missing repeat count fill: {badge}");
}

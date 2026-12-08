use super::*;
use std::path::PathBuf;

#[test]
#[ignore = "requires a native desktop and fresh PEBREL_SPINNER_QA_DIR/config"]
fn native_spinner_cadence() {
    let output = PathBuf::from(std::env::var_os("PEBREL_SPINNER_QA_DIR").expect("QA directory"));
    assert!(output.is_absolute());
    assert_eq!(
        std::env::var_os("PEBREL_CONFIG_DIR").map(PathBuf::from),
        Some(output.join("config"))
    );
    assert!(!output.join("ready.json").exists(), "use a fresh fixture");
    std::fs::create_dir_all(output.join("config")).unwrap();
    std::fs::write(
        output.join("config/pebrel_settings.txt"),
        "theme=Nord\nfollow_system_theme=0\n",
    )
    .unwrap();
    gpui_platform::application().with_assets(crate::gpui_shell::assets::NebulaAssets).run(
        move |cx| {
            crate::gpui_shell::init(cx, Default::default());
            let hub = crate::runtime_api::RuntimeHub::new();
            windowing::initialize(cx, hub.clone());
            let mut fixture = None;
            let handle = cx
                .open_window(
                    gpui::WindowOptions {
                        window_bounds: Some(gpui::WindowBounds::Windowed(Bounds::new(
                            point(px(30.0), px(30.0)),
                            size(px(1000.0), px(700.0)),
                        ))),
                        focus: true,
                        show: true,
                        ..Default::default()
                    },
                    |window, cx| {
                        let workspace = cx.new(|cx| {
                            NebulaWorkspace::new(
                                window,
                                None,
                                None,
                                1,
                                hub,
                                windowing::WorkspaceStartup::Empty,
                                windowing::WindowRole::Regular,
                                cx,
                            )
                        });
                        let receiver = workspace.update(cx, |workspace, cx| {
                            seed_running_tab(workspace, &output, window, cx)
                        });
                        fixture = Some((workspace.clone(), receiver));
                        cx.new(|cx| Root::new(workspace, window, cx))
                    },
                )
                .unwrap();
            handle.update(cx, |_, window, _| window.activate_window()).unwrap();
            let (workspace, receiver) = fixture.unwrap();
            cx.spawn(async move |cx| {
                let _receiver = receiver;
                cx.background_executor().timer(Duration::from_millis(1200)).await;
                let gpu = cx
                    .update_window(handle.into(), |_, window, _| {
                        assert!(
                            window.is_window_active(),
                            "60 Hz acceptance needs a focused desktop window"
                        );
                        window.gpu_specs().expect("native acceptance needs renderer identity")
                    })
                    .unwrap();
                workspace
                    .read_with(cx, |workspace, _| {
                        assert!(workspace.spinner.visible.get(), "native badge must be painted");
                    })
                    .unwrap();
                let frames_before = workspace
                    .read_with(cx, |workspace, _| workspace.spinner.painted_frames.get())
                    .unwrap();
                let content_before = workspace
                    .read_with(cx, |workspace, _| workspace.spinner.content_renders)
                    .unwrap();
                let start = std::time::Instant::now();
                std::fs::write(
                    output.join("ready.tmp"),
                    serde_json::json!({"pid": std::process::id(), "gpu": gpu}).to_string(),
                )
                .unwrap();
                std::fs::rename(output.join("ready.tmp"), output.join("ready.json")).unwrap();
                while !output.join("capture-complete").exists()
                    && start.elapsed() < Duration::from_secs(30)
                {
                    cx.background_executor().timer(Duration::from_millis(100)).await;
                }
                let elapsed = start.elapsed().as_secs_f64();
                let updates = workspace
                    .read_with(cx, |workspace, _| workspace.spinner.painted_frames.get())
                    .unwrap()
                    - frames_before;
                let fps = updates as f64 / elapsed;
                let content_renders = workspace
                    .read_with(cx, |workspace, _| workspace.spinner.content_renders)
                    .unwrap()
                    - content_before;
                let metrics = serde_json::json!({
                    "sample_seconds": elapsed,
                    "phase_updates": updates,
                    "updates_per_second": fps,
                    "target_updates_per_second": 60,
                    "content_renders": content_renders,
                    "gpu": gpu,
                });
                std::fs::write(output.join("metrics.json"), metrics.to_string()).unwrap();
                assert!(output.join("capture-complete").exists(), "capture timed out");
                assert!(elapsed >= 4.0 && updates >= 10, "measure a running native spinner");
                assert!(
                    (55.0..=60.5).contains(&fps),
                    "native spinner missed its 60 Hz target: {fps}"
                );
                assert!(
                    content_renders < updates as usize / 4,
                    "spinner rebuilt content {content_renders} times in {updates} frames"
                );
                cx.update_window(handle.into(), |_, window, _| window.remove_window()).unwrap();
                cx.update(|cx| cx.quit());
            })
            .detach();
        },
    );
}

fn seed_running_tab(
    workspace: &mut NebulaWorkspace,
    output: &std::path::Path,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) -> Receiver<Msg> {
    workspace.tabs_position = nebula_settings::TabsPositionName::Sidebar;
    let pane = workspace.new_pane(
        (80, 24),
        TerminalLaunch::Local {
            cwd: Some(output.to_owned()),
            shell: Some(nebula_terminal::tty::Shell::new(
                "pebrel-test-missing-shell-executable".into(),
                vec![],
            )),
            shell_name: None,
        },
        None,
        window,
        cx,
    );
    let receiver = pane.view.update(cx, |view, _| {
        let receiver = view.install_completion_test_session();
        feed(view, b"\x1b[?25lSpinner cadence fixture\r\nStable terminal output.");
        view.running_program = Some("spinner-fixture-command".into());
        receiver
    });
    let focused = pane.id;
    workspace.insert_tab_at(
        0,
        WorkspaceTab::Terminal {
            panes: vec![pane],
            tree: SplitTree::Leaf(focused),
            focused,
            zoomed: false,
            broadcast: false,
        },
        TabMeta { custom_name: Some("Running task".into()), ..Default::default() },
    );
    cx.notify();
    receiver
}

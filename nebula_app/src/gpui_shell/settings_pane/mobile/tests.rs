use super::*;
use crate::gpui_shell::copy_feedback::COPY_FEEDBACK_TTL;
use crate::mobile_connection::{ConnectionSnapshot, DeviceSummary};

fn fixture(enabled: bool, paired: bool) -> Snapshot {
    let invitation = serde_json::json!({
        "fixture": "complete invitation", "secure": { "expiresAt": now() + 600 }
    })
    .to_string();
    Snapshot {
        preferences: Preferences { enabled, ..Default::default() },
        lan: enabled.then_some(ConnectionSnapshot {
            status: Status::Waiting,
            invitation: Some(invitation),
            address: "wss://192.0.2.1:4567".into(),
            pairing_code: Some("48271936".into()),
            discoverable: true,
        }),
        relay: None,
        devices: if paired {
            vec![DeviceSummary {
                id: "fixture-phone".into(),
                name: "Fixture phone".into(),
                allow_input: false,
                connected: true,
                route: Some(Mode::Lan),
            }]
        } else {
            Vec::new()
        },
        requests: Vec::new(),
    }
}

#[gpui::test]
fn mobile_three_states_and_manual_copy_use_the_rendered_controls(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_global(crate::gpui_shell::config::Settings::load(ThemeName::Nord));
    });
    let mut owner = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let pane = cx.new(|cx| SettingsPane::new(window, cx));
        pane.update(cx, |pane, _| {
            pane.active_section = 11;
            // 布局夹具不启动真实监听，也不读取或修改用户的手机授权。
            pane.mobile.initialized = true;
            pane.mobile.display_snapshot(fixture(false, false));
        });
        owner = Some(pane.clone());
        gpui_component::Root::new(pane, window, cx)
    });
    let pane = owner.unwrap();
    cx.simulate_resize(gpui::size(px(1280.0), px(1000.0)));
    cx.run_until_parked();
    cx.update(|window, cx| {
        let _ = window.draw(cx);
    });
    let off = cx.debug_bounds("mobile-off").expect("off state has actual layout");
    let enable = cx.debug_bounds("mobile-enable").expect("enable action is rendered");
    assert!(enable.size.width < off.size.width / 2.0, "enable action keeps its content width");
    assert!(cx.debug_bounds("mobile-pairing").is_none());

    cx.update(|_, cx| {
        pane.update(cx, |pane, cx| {
            pane.mobile.display_snapshot(fixture(true, false));
            cx.notify();
        })
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        let _ = window.draw(cx);
    });
    assert!(cx.debug_bounds("mobile-off").is_none());
    assert!(cx.debug_bounds("mobile-pairing").is_some());
    assert!(cx.debug_bounds("mobile-short-code").is_some());
    let qr = cx.debug_bounds("mobile-qr").expect("QR has actual layout");
    let copy =
        cx.debug_bounds("mobile-copy-invitation").expect("manual pairing action is rendered");
    assert!(copy.size.height >= px(28.0));
    cx.simulate_click(copy.center(), gpui::Modifiers::default());
    let expected = pane.read_with(cx, |pane, _| pane.mobile.qr_payload.clone().unwrap());
    assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), expected);
    assert!(pane.read_with(cx, |pane, cx| pane.mobile.copy_feedback.read(cx).is_copied()));
    cx.run_until_parked();
    cx.executor().advance_clock(COPY_FEEDBACK_TTL / 2);
    cx.simulate_click(copy.center(), gpui::Modifiers::default());
    cx.run_until_parked();
    cx.executor().advance_clock(COPY_FEEDBACK_TTL / 2);
    cx.run_until_parked();
    assert!(pane.read_with(cx, |pane, cx| pane.mobile.copy_feedback.read(cx).is_copied()));
    cx.executor().advance_clock(COPY_FEEDBACK_TTL);
    cx.run_until_parked();
    assert!(!pane.read_with(cx, |pane, cx| pane.mobile.copy_feedback.read(cx).is_copied()));
    cx.update(|window, cx| {
        let _ = window.draw(cx);
    });
    assert_eq!(cx.debug_bounds("mobile-qr").unwrap(), qr, "copy feedback must not move the QR");

    cx.simulate_resize(gpui::size(px(820.0), px(1200.0)));
    cx.run_until_parked();
    cx.update(|window, cx| {
        let _ = window.draw(cx);
    });
    let narrow_qr = cx.debug_bounds("mobile-qr").unwrap();
    assert!(narrow_qr.origin.x >= px(0.0) && narrow_qr.right() <= px(820.0));
    assert_eq!(narrow_qr.size, qr.size, "narrow layouts stack instead of shrinking the QR");

    cx.update(|_, cx| {
        pane.update(cx, |pane, cx| {
            pane.mobile.display_snapshot(fixture(true, true));
            cx.notify();
        })
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        let _ = window.draw(cx);
    });
    assert_eq!(pane.read_with(cx, |pane, _| pane.mobile.phase()), Phase::Paired);
    assert!(cx.debug_bounds("mobile-pairing").is_none());
    assert!(cx.debug_bounds("mobile-add-phone").is_some());
}

#[test]
#[ignore = "requires a native Windows desktop and PEBREL_MOBILE_QA_DIR"]
fn native_mobile_three_state_preview() {
    use gpui::{Bounds, WindowBounds, WindowOptions, point};
    use std::{
        path::PathBuf,
        sync::{Arc, Mutex},
        time::Duration,
    };

    let output = PathBuf::from(std::env::var_os("PEBREL_MOBILE_QA_DIR").expect("QA directory"));
    std::fs::create_dir_all(&output).unwrap();
    assert!(!output.join("off-ready.json").exists(), "use a fresh QA directory");
    let result = Arc::new(Mutex::new(0));
    let completed = result.clone();
    gpui_platform::application().with_assets(crate::gpui_shell::assets::NebulaAssets).run(
        move |cx| {
            gpui_component::init(cx);
            let mut settings = crate::gpui_shell::config::Settings::load(ThemeName::Nord);
            settings.ui_language = crate::display::UiLanguage::ZhCn;
            cx.set_global(settings);
            crate::gpui_shell::theme::apply_chrome_theme(cx);
            let mut owner = None;
            let handle = cx
                .open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                            point(px(60.0), px(60.0)),
                            gpui::size(px(1080.0), px(860.0)),
                        ))),
                        focus: false,
                        show: true,
                        ..Default::default()
                    },
                    |window, cx| {
                        let pane = cx.new(|cx| SettingsPane::new(window, cx));
                        pane.update(cx, |pane, _| {
                            pane.active_section = 11;
                            // Snapshot-only preview: no listeners, credentials or pairing records.
                            pane.mobile.initialized = true;
                            pane.mobile.display_snapshot(fixture(false, false));
                        });
                        owner = Some(pane.clone());
                        cx.new(|cx| gpui_component::Root::new(pane, window, cx))
                    },
                )
                .unwrap();
            let pane = owner.unwrap();
            cx.spawn(async move |cx| {
                for (name, enabled, paired) in
                    [("off", false, false), ("pairing", true, false), ("paired", true, true)]
                {
                    cx.update_window(handle.into(), |_, window, cx| {
                        pane.update(cx, |pane, cx| {
                            pane.mobile.display_snapshot(fixture(enabled, paired));
                            cx.notify();
                        });
                        window.refresh();
                    })
                    .unwrap();
                    cx.background_executor().timer(Duration::from_millis(700)).await;
                    std::fs::write(
                        output.join(format!("{name}-ready.json")),
                        serde_json::to_vec(
                            &serde_json::json!({"pid": std::process::id(), "state": name}),
                        )
                        .unwrap(),
                    )
                    .unwrap();
                    for _ in 0..100 {
                        if output.join(format!("{name}-captured")).exists() {
                            *result.lock().unwrap() += 1;
                            break;
                        }
                        cx.background_executor().timer(Duration::from_millis(200)).await;
                    }
                }
                cx.update_window(handle.into(), |_, window, _| window.remove_window()).unwrap();
                drop(pane);
                cx.update(|cx| cx.quit());
            })
            .detach();
        },
    );
    assert_eq!(*completed.lock().unwrap(), 3, "all three native states were captured");
}

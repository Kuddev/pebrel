//! Exercise the production toolbar adapter through real AppKit transitions.

use super::*;
use gpui::{
    AppContext as _, Bounds, Context, IntoElement, ParentElement as _, Render, Styled as _,
    TitlebarOptions, WindowBounds, WindowOptions, div, point, px, size,
};
use objc2::DefinedClass;
use std::{cell::RefCell, path::PathBuf, sync::Arc, sync::atomic::AtomicBool, time::Duration};

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = RefCell<Vec<String>>]
    struct ChromeTransitionObserver;

    impl ChromeTransitionObserver {
        #[unsafe(method(pebrelChromeTransitionCompleted:))]
        fn completed(&self, notification: &NSNotification) {
            self.ivars().borrow_mut().push(notification.name().to_string());
        }
    }
);

impl ChromeTransitionObserver {
    fn observe(window: &NSWindow) -> Retained<Self> {
        let allocated = Self::alloc(window.mtm()).set_ivars(RefCell::new(Vec::new()));
        // SAFETY: NSObject initializes the observer after its Rust ivars are set.
        let observer: Retained<Self> = unsafe { msg_send![super(allocated), init] };
        let center = NSNotificationCenter::defaultCenter();
        for name in unsafe {
            [NSWindowDidEnterFullScreenNotification, NSWindowDidExitFullScreenNotification]
        } {
            // SAFETY: the selector receives notifications for this main-thread window.
            unsafe {
                center.addObserver_selector_name_object(
                    &observer,
                    sel!(pebrelChromeTransitionCompleted:),
                    Some(name),
                    Some(window),
                );
            }
        }
        observer
    }
}

struct ChromeSurface;

impl Render for ChromeSurface {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(gpui::rgb(0x2e3440))
            .text_color(gpui::white())
            .child(div().h(px(52.0)).px(px(110.0)).child("Pebrel native window chrome acceptance"))
    }
}

pub(crate) fn native_macos_fullscreen_restores_toolbar_and_transparency() {
    let output = PathBuf::from(std::env::var_os("PEBREL_CHROME_QA_DIR").expect("QA output"));
    assert!(output.is_absolute());
    assert_eq!(
        std::env::var_os("PEBREL_CONFIG_DIR").map(PathBuf::from),
        Some(output.join("config"))
    );
    assert!(!output.join("acceptance.json").exists(), "use a fresh fixture");
    std::fs::create_dir_all(output.join("config")).unwrap();
    let passed = Arc::new(AtomicBool::new(false));
    let after_run = passed.clone();
    gpui_platform::application().with_quit_mode(gpui::QuitMode::Explicit).run(move |cx| {
        cx.activate(true);
        // MainThreadOnly AppKit objects stay on this application's UI thread.
        let handle = cx.open_window(
            super::super::configure_options(WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    point(px(60.0), px(80.0)), size(px(900.0), px(600.0)),
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Pebrel native chrome acceptance".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                ..Default::default()
            }),
            |window, cx| {
                configure(window);
                cx.new(|_| ChromeSurface)
            },
        ).unwrap();
        // Register before the first toggle; styleMask changes before AppKit completes
        // its animation and cannot authorize the next transition on its own.
        let transitions = cx.update_window(handle.into(), |_, window, _| {
            ChromeTransitionObserver::observe(&native_window(window).unwrap())
        }).unwrap();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(Duration::from_millis(500)).await;
            let mut reports = Vec::new();
            for cycle in 0..2 {
                // The two system appearances produce white and grey native overlays.
                let appearance_name = if cycle == 0 { ns_string!("NSAppearanceNameAqua") }
                    else { ns_string!("NSAppearanceNameDarkAqua") };
                cx.update_window(handle.into(), |_, window, _| {
                    let native = native_window(window).unwrap();
                    // SAFETY: NSAppearance's class method returns an appearance retained by
                    // NSWindow; both calls use their documented AppKit signatures.
                    unsafe {
                        let appearance: *mut objc2::runtime::AnyObject =
                            msg_send![objc2::class!(NSAppearance), appearanceNamed: appearance_name];
                        let _: () = msg_send![&*native, setAppearance: appearance];
                    }
                    assert!(native.toolbar().unwrap().isVisible());
                    assert!(native.titlebarAppearsTransparent());
                    window.toggle_fullscreen();
                }).unwrap();
                for fullscreen in [true, false] {
                    let expected_completions = cycle * 2 + if fullscreen { 1 } else { 2 };
                    let expected_notification = unsafe {
                        if fullscreen { NSWindowDidEnterFullScreenNotification }
                        else { NSWindowDidExitFullScreenNotification }
                    }.to_string();
                    let mut settled = false;
                    let mut observations = Vec::new();
                    for _ in 0..300 {
                        cx.background_executor().timer(Duration::from_millis(100)).await;
                        settled = cx.update_window(handle.into(), |_, window, _| {
                            let native = native_window(window).unwrap();
                            let completed = transitions.ivars().borrow();
                            let transition_complete = completed.len() == expected_completions
                                && completed.last() == Some(&expected_notification);
                            observations.push(serde_json::json!({
                                "completed_notifications": &*completed,
                                "transition_complete": transition_complete,
                                "fullscreen": window.is_fullscreen(),
                                "toolbar_visible": native.toolbar().unwrap().isVisible(),
                                "transparent_titlebar": native.titlebarAppearsTransparent(),
                                "active": window.is_window_active(),
                            }));
                            transition_complete && window.is_fullscreen() == fullscreen
                                && native.toolbar().unwrap().isVisible() != fullscreen
                                && native.titlebarAppearsTransparent()
                        }).unwrap();
                        if settled { break; }
                    }
                    std::fs::write(output.join(format!("transition-{cycle}-{fullscreen}.json")),
                        serde_json::to_vec_pretty(&observations).unwrap()).unwrap();
                    assert!(settled, "AppKit transition did not settle: cycle {cycle}, fullscreen {fullscreen}: {:?}", observations.last());
                    cx.background_executor().timer(Duration::from_millis(700)).await;
                    let report = cx.update_window(handle.into(), |_, window, cx| {
                        window.refresh();
                        let _ = window.draw(cx);
                        let native = native_window(window).unwrap();
                        let layout = layout(window);
                        let frame = native.frame();
                        serde_json::json!({
                            "completed_notifications": &*transitions.ivars().borrow(),
                            "cycle": cycle, "fullscreen": window.is_fullscreen(),
                            "toolbar_visible": native.toolbar().unwrap().isVisible(),
                            "transparent_titlebar": native.titlebarAppearsTransparent(),
                            "native_controls_visible": layout.native_controls_visible,
                            "app_titlebar_height": layout.height,
                            "window_number": native.windowNumber(),
                            "frame": [frame.origin.x, frame.origin.y, frame.size.width, frame.size.height],
                        })
                    }).unwrap();
                    assert_eq!(report["fullscreen"], fullscreen);
                    assert_eq!(report["toolbar_visible"], !fullscreen);
                    assert_eq!(report["transparent_titlebar"], true);
                    assert_eq!(report["native_controls_visible"], !fullscreen);
                    let image = output.join(format!("cycle-{cycle}-fullscreen-{fullscreen}.png"));
                    let status = std::process::Command::new("/usr/sbin/screencapture")
                        .args(["-x", "-o", "-l", &report["window_number"].to_string()])
                        .arg(&image).status().unwrap();
                    assert!(status.success() && image.metadata().unwrap().len() > 1000);
                    reports.push(report);
                    if fullscreen {
                        cx.update_window(handle.into(), |_, window, _| window.toggle_fullscreen()).unwrap();
                    }
                }
            }
            std::fs::write(output.join("acceptance.json"), serde_json::to_vec_pretty(&reports).unwrap()).unwrap();
            // SAFETY: keep the observer alive until all transitions have finished.
            unsafe { NSNotificationCenter::defaultCenter().removeObserver(&transitions) };
            passed.store(true, std::sync::atomic::Ordering::SeqCst);
            cx.update_window(handle.into(), |_, window, _| window.remove_window()).unwrap();
            cx.update(|cx| cx.quit());
        }).detach();
    });
    assert!(after_run.load(std::sync::atomic::Ordering::SeqCst));
}

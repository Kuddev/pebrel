//! Mirror the macOS accessibility preference into GPUI before the first window opens.

use futures::StreamExt as _;
use futures::channel::mpsc;
use gpui::{App, Global, Task};
use objc2::{AnyThread, DefinedClass, define_class, msg_send, rc::Retained, sel};
use objc2_app_kit::{NSWorkspace, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSObject};
use std::sync::Mutex;

type Wake = Mutex<mpsc::Sender<()>>;

define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = Wake]
    struct PebrelMotionObserver;

    impl PebrelMotionObserver {
        #[unsafe(method(pebrelDisplayOptionsChanged:))]
        fn changed(&self, _notification: &NSNotification) {
            // AppKit can deliver on the posting thread. The GPUI receiver reads the
            // current preference, so a pending wake covers subsequent notifications.
            let _ = self.ivars().lock().unwrap_or_else(|e| e.into_inner()).try_send(());
        }
    }
);

struct Registration {
    center: Retained<NSNotificationCenter>,
    observer: Retained<PebrelMotionObserver>,
    _updates: Task<()>,
}

impl Global for Registration {}

impl Drop for Registration {
    fn drop(&mut self) {
        // SAFETY: the registration owns the observer until after it is removed.
        unsafe { self.center.removeObserver(&self.observer) };
    }
}

pub(crate) fn observe(cx: &mut App) {
    let workspace = NSWorkspace::sharedWorkspace();
    let center = workspace.notificationCenter();
    let (sender, mut updates) = mpsc::channel(1);
    let allocated = PebrelMotionObserver::alloc().set_ivars(Mutex::new(sender));
    // SAFETY: NSObject's initializer completes the observer with its Rust ivar set.
    let observer: Retained<PebrelMotionObserver> = unsafe { msg_send![super(allocated), init] };
    // SAFETY: the selector above accepts an NSNotification. Registration retains
    // the observer and removes it from this center when the application closes.
    unsafe {
        center.addObserver_selector_name_object(
            &observer,
            sel!(pebrelDisplayOptionsChanged:),
            Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
            None,
        );
    }
    cx.set_reduce_motion(workspace.accessibilityDisplayShouldReduceMotion());
    let task = cx.spawn(async move |cx| {
        while updates.next().await.is_some() {
            cx.update(|app| {
                app.set_reduce_motion(workspace.accessibilityDisplayShouldReduceMotion())
            });
        }
    });
    cx.set_global(Registration { center, observer, _updates: task });
}

#[cfg(all(test, feature = "gpui-test-support"))]
#[gpui::test]
fn startup_and_display_notifications_follow_the_system_preference(cx: &mut gpui::TestAppContext) {
    let workspace = NSWorkspace::sharedWorkspace();
    let expected = workspace.accessibilityDisplayShouldReduceMotion();
    cx.update(|cx| {
        cx.set_reduce_motion(!expected);
        observe(cx);
        assert_eq!(cx.reduce_motion(), expected);
        cx.set_reduce_motion(!expected);
    });
    let notify = || {
        // SAFETY: this is the documented display-options name in the process-local center.
        unsafe {
            workspace.notificationCenter().postNotificationName_object(
                NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification,
                None,
            );
        }
    };
    notify();
    notify();
    cx.run_until_parked();
    cx.update(|cx| {
        assert_eq!(cx.reduce_motion(), expected);
        cx.remove_global::<Registration>();
        cx.set_reduce_motion(!expected);
    });
    notify();
    cx.run_until_parked();
    cx.update(|cx| assert_eq!(cx.reduce_motion(), !expected));
}

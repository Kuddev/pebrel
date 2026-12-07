//! Explicit desktop acceptance on the macOS main thread.

#[cfg(target_os = "macos")]
#[path = "../src/platform/window_chrome.rs"]
mod window_chrome;

fn main() {
    #[cfg(target_os = "macos")]
    window_chrome::native_macos_fullscreen_restores_toolbar_and_transparency();
    #[cfg(not(target_os = "macos"))]
    panic!("native_macos_chrome requires macOS");
}

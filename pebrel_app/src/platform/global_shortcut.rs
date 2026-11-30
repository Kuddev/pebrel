//! Global-shortcut backend selection stays at the platform boundary.

// Windows registers MOD_NOREPEAT. Its asynchronously polled key-up may arrive
// after the next genuine WM_HOTKEY, so that key-up must not gate another press.
pub(crate) const NATIVE_PRESSES_ARE_DISTINCT: bool = cfg!(windows);
#[cfg(target_os = "linux")]
mod portal;
#[cfg(target_os = "linux")]
pub(crate) use portal::Portal;

pub(crate) fn uses_portal(window: &gpui::Window) -> bool {
    #[cfg(target_os = "linux")]
    {
        super::window_visibility::is_wayland(window)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = window;
        false
    }
}

// Native platforms never construct a portal. Keep the unavailable contract explicit
// so the application can own both backends without repeating OS branches.
#[cfg(not(target_os = "linux"))]
pub(crate) struct Portal;
#[cfg(not(target_os = "linux"))]
impl Portal {
    pub(crate) fn start(
        _combo: String,
        _id: &'static str,
        _description: &'static str,
    ) -> std::io::Result<Self> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "Desktop shortcut portals are unavailable on this platform",
        ))
    }
    pub(crate) fn take_pressed(&self) -> Option<Option<String>> {
        None
    }
    pub(crate) fn take_registration(&self) -> Option<(String, Result<Option<String>, String>)> {
        None
    }
}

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

pub(crate) fn parse(combo: &str) -> Result<Option<global_hotkey::hotkey::HotKey>, String> {
    if combo.trim().is_empty() {
        return Ok(None);
    }
    // The shared recorder persists Command/Windows as `win`; the native crate
    // calls that modifier `super` on every platform.
    let native = combo
        .split('+')
        .map(|token| if token.trim().eq_ignore_ascii_case("win") { "super" } else { token.trim() })
        .collect::<Vec<_>>()
        .join("+");
    native
        .parse()
        .map(Some)
        .map_err(|error: global_hotkey::hotkey::HotKeyParseError| error.to_string())
}

#[cfg(test)]
mod parse_tests {
    use super::parse;
    #[test]
    fn recorded_command_and_windows_modifiers_reach_the_native_binding() {
        assert_eq!(parse("win+alt+p").unwrap(), parse("super+alt+p").unwrap());
        assert_eq!(parse("Ctrl+WIN+Digit7").unwrap(), parse("ctrl+super+digit7").unwrap());
        assert!(parse("win+not-a-key").is_err());
        assert_eq!(parse(" ").unwrap(), None);
    }
}

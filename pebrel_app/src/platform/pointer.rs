//! Source of the primary pointer during synchronous dispatch. A remote client
//! may not preserve this identity; its mouse fallback is a separate pane choice.

/// MI_WP_SIGNATURE occupies bits 8..31. Bit 7 distinguishes touch from pen.
#[cfg(any(windows, test))]
fn touch_signature(extra: u32) -> bool {
    extra & 0xffff_ff80 == 0xff51_5780
}

#[cfg(windows)]
pub(crate) fn promoted_touch() -> bool {
    use windows_sys::Win32::UI::Input::{
        GetCurrentInputMessageSource, IMDT_MOUSE, IMDT_TOUCH, IMDT_UNAVAILABLE,
        INPUT_MESSAGE_SOURCE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetMessageExtraInfo;

    let mut source = INPUT_MESSAGE_SOURCE { deviceType: IMDT_UNAVAILABLE, originId: 0 };
    // SAFETY: source is writable for this synchronous user32 call. Both APIs
    // inspect the message being dispatched on the current UI thread.
    unsafe {
        if GetCurrentInputMessageSource(&mut source) != 0 {
            match source.deviceType {
                IMDT_TOUCH => return true,
                IMDT_UNAVAILABLE | IMDT_MOUSE => {},
                _ => return false,
            }
        }
        touch_signature(GetMessageExtraInfo() as u32)
    }
}

#[cfg(not(windows))]
pub(crate) fn promoted_touch() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_excludes_pen_and_unrelated_messages() {
        for id in 0..128 {
            assert!(touch_signature(0xff51_5780 | id));
            assert!(!touch_signature(0xff51_5700 | id));
        }
        assert!(!touch_signature(0));
        assert!(!touch_signature(0xff51_5680));
        assert!(!touch_signature(0x80));
    }
}

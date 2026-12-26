//! Print only our own disposable client, never the test desktop or a foreign HWND.
use super::Target;
use std::cell::Cell;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{CreateSolidBrush, DeleteObject, FillRect, HDC};
use windows_sys::Win32::System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

thread_local! {
    static RESIZE: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "system" fn paint(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if !matches!(msg, WM_PRINT | WM_PRINTCLIENT) {
        return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
    }
    // SAFETY: Windows supplies the print DC for this synchronous message;
    // brushes are owned for the duration of each FillRect call.
    unsafe {
        let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if GetClientRect(hwnd, &mut rect) == 0 {
            return 0;
        }
        let middle = rect.bottom / 2;
        for (top, bottom, color) in [(0, middle, 0x003A21E9), (middle, rect.bottom, 0x00ABCD12)] {
            let brush = CreateSolidBrush(color);
            if !brush.is_null() {
                FillRect(wp as HDC, &RECT { top, bottom, ..rect }, brush);
                DeleteObject(brush);
            }
        }
        if RESIZE.replace(false) {
            SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                224,
                112,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER,
            );
        }
    }
    0
}

struct Client {
    hwnd: HWND,
    class: Vec<u16>,
}
impl Drop for Client {
    fn drop(&mut self) {
        // SAFETY: the window and class were created on this thread.
        unsafe {
            DestroyWindow(self.hwnd);
            UnregisterClassW(self.class.as_ptr(), GetModuleHandleW(null()));
        }
        RESIZE.set(false);
    }
}

#[test]
fn native_windows_capture_rechecks_geometry_and_never_reveals_hidden_targets() {
    // SAFETY: register an isolated class and keep the name and procedure live
    // until the fixture drops. No other client is looked up or activated.
    let client = unsafe {
        let class: Vec<_> =
            format!("PebrelCaptureTest-{}\0", GetCurrentThreadId()).encode_utf16().collect();
        let module = GetModuleHandleW(null());
        let style = WNDCLASSW {
            lpfnWndProc: Some(paint),
            hInstance: module,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        assert_ne!(RegisterClassW(&style), 0);
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP,
            -1000,
            -1000,
            192,
            96,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        assert!(!hwnd.is_null());
        Client { hwnd, class }
    };
    let target = Target(client.hwnd as isize);
    assert!(target.read().is_err());
    assert_eq!(unsafe { IsWindowVisible(client.hwnd) }, 0);
    unsafe {
        ShowWindow(client.hwnd, SW_SHOWNOACTIVATE);
    }
    let frame = target.read().unwrap();
    assert_eq!((frame.width, frame.height), (192, 96));
    assert!(frame.bgra[..192 * 48 * 4].chunks_exact(4).all(|p| p == [0x3a, 0x21, 0xe9, 255]));
    assert!(frame.bgra[192 * 48 * 4..].chunks_exact(4).all(|p| p == [0xab, 0xcd, 0x12, 255]));
    RESIZE.set(true);
    assert!(target.read().is_err(), "a partially resized frame must be discarded");
    assert!(!RESIZE.get());
    let frame = target.read().unwrap();
    assert_eq!((frame.width, frame.height), (224, 112));
    unsafe {
        ShowWindow(client.hwnd, SW_HIDE);
    }
    assert!(target.read().is_err());
    assert_eq!(unsafe { IsWindowVisible(client.hwnd) }, 0);
    drop(client);
    assert!(target.read().is_err());
}

//! Print only our own disposable client, never the test desktop or a foreign HWND.
use super::{Target, capture_hwnd_with};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, HDC, RDW_INVALIDATE,
    RDW_UPDATENOW, RedrawWindow,
};
use windows_sys::Win32::System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

unsafe extern "system" fn paint(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // PW_RENDERFULLCONTENT can use the existing backing store instead of
    // asking for WM_PRINT. Paint that store as well as explicit print DCs.
    if msg == WM_PAINT {
        unsafe {
            let mut ps = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            if !dc.is_null() {
                bands(hwnd, dc);
            }
            EndPaint(hwnd, &ps);
        }
        return 0;
    }
    if msg == WM_PRINTCLIENT && unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } != 0 {
        return 0; // Test the client declining to repaint after an empty print.
    }
    if matches!(msg, WM_PRINT | WM_PRINTCLIENT) {
        unsafe { bands(hwnd, wp as HDC) };
        return 0;
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

unsafe fn bands(hwnd: HWND, dc: HDC) {
    // SAFETY: a live paint/print DC is borrowed for the current message.
    unsafe {
        let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if GetClientRect(hwnd, &mut rect) == 0 {
            return;
        }
        let middle = rect.bottom / 2;
        for (top, bottom, color) in [(0, middle, 0x003A21E9), (middle, rect.bottom, 0x00ABCD12)] {
            let brush = CreateSolidBrush(color);
            if !brush.is_null() {
                FillRect(dc, &RECT { top, bottom, ..rect }, brush);
                DeleteObject(brush);
            }
        }
    }
}

fn repaint(hwnd: HWND) {
    assert_ne!(
        unsafe { RedrawWindow(hwnd, null(), null_mut(), RDW_INVALIDATE | RDW_UPDATENOW) },
        0
    );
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
            16,
            16,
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
    repaint(client.hwnd);
    let frame = target.read().unwrap();
    assert_eq!((frame.width, frame.height), (192, 96));
    assert!(frame.bgra[..192 * 48 * 4].chunks_exact(4).all(|p| p == [0x3a, 0x21, 0xe9, 255]));
    assert!(frame.bgra[192 * 48 * 4..].chunks_exact(4).all(|p| p == [0xab, 0xcd, 0x12, 255]));
    // Force both native failure modes independent of the host's compositor.
    // Only a real WM_PRINTCLIENT into the cleared DIB can recover the bands.
    for reported_success in [false, true] {
        let retry = capture_hwnd_with(client.hwnd as isize, |_, _| reported_success).unwrap();
        assert_eq!(retry.bgra, frame.bgra);
    }
    unsafe { SetWindowLongPtrW(client.hwnd, GWLP_USERDATA, 1) };
    assert!(capture_hwnd_with(client.hwnd as isize, |_, _| true).is_err());
    unsafe { SetWindowLongPtrW(client.hwnd, GWLP_USERDATA, 0) };
    // Resize before returning from the native print, regardless of whether
    // the compositor dispatches WM_PRINT to this client.
    let stale = capture_hwnd_with(client.hwnd as isize, |hwnd, dc| {
        let printed = unsafe {
            use windows_sys::Win32::Storage::Xps::{PW_CLIENTONLY, PrintWindow};
            PrintWindow(hwnd, dc, PW_CLIENTONLY | PW_RENDERFULLCONTENT) != 0
        };
        assert_ne!(
            unsafe {
                SetWindowPos(
                    client.hwnd,
                    null_mut(),
                    0,
                    0,
                    224,
                    112,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER,
                )
            },
            0
        );
        printed
    });
    assert!(stale.is_err(), "a partially resized frame must be discarded");
    repaint(client.hwnd);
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

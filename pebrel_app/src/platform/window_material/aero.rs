//! Aero 的 DWM 区域必须随真实 HWND 尺寸更新，不能保留最大化时的旧区域。
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Dwm::{
    DWM_BB_BLURREGION, DWM_BB_ENABLE, DWM_BLURBEHIND, DwmEnableBlurBehindWindow,
};
use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject};
use windows_sys::Win32::UI::Shell::{
    DefSubclassProc, GetWindowSubclass, RemoveWindowSubclass, SetWindowSubclass,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, SIZE_MINIMIZED, WM_NCDESTROY, WM_SIZE,
};

const SUBCLASS_ID: usize = 0x5042_4145;

pub(super) fn configure(hwnd: HWND, enabled: bool) {
    unsafe {
        if !enabled {
            RemoveWindowSubclass(hwnd, Some(window_proc), SUBCLASS_ID);
            return;
        }
        if SetWindowSubclass(hwnd, Some(window_proc), SUBCLASS_ID, 1) == 0 {
            log::warn!(
                "Could not attach Aero resize tracking: {}",
                std::io::Error::last_os_error()
            );
        }
    }
    refresh_region(hwnd);
}

fn refresh_region(hwnd: HWND) {
    unsafe {
        let mut rect = std::mem::zeroed();
        if GetClientRect(hwnd, &mut rect) == 0 || rect.right <= 0 || rect.bottom <= 0 {
            return;
        }
        let region = CreateRectRgn(0, 0, rect.right, rect.bottom);
        if region.is_null() {
            return;
        }
        let mut blur: DWM_BLURBEHIND = std::mem::zeroed();
        blur.dwFlags = DWM_BB_ENABLE;
        super::apply_native_accent(
            hwnd,
            super::AccentPolicy { state: 0, flags: 2, gradient_color: 0, animation_id: 0 },
            "aero-clear-before-resize",
        );
        // 先撤销旧范围，再提交客户端矩形，让还原后的窗口不继承最大化表面。
        let cleared = DwmEnableBlurBehindWindow(hwnd, &blur);
        blur.dwFlags |= DWM_BB_BLURREGION;
        blur.fEnable = 1;
        blur.hRgnBlur = region;
        let applied = DwmEnableBlurBehindWindow(hwnd, &blur);
        DeleteObject(region);
        super::apply_native_accent(
            hwnd,
            super::AccentPolicy {
                state: 3,
                flags: 0,
                gradient_color: 0x982B_2B2B,
                animation_id: 0,
            },
            "aero-resize",
        );
        if cleared < 0 || applied < 0 {
            log::warn!("Aero region refresh failed: clear={cleared:#x}, apply={applied:#x}");
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    id: usize,
    _data: usize,
) -> isize {
    if message == WM_NCDESTROY {
        unsafe {
            RemoveWindowSubclass(hwnd, Some(window_proc), id);
        }
    }
    let result = unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
    if message == WM_SIZE && wparam != SIZE_MINIMIZED as usize {
        let mut state = 0;
        unsafe {
            // 原生调用会重入；subclass 仍存在且空闲才刷新，关闭/切换材质后不再写回。
            if GetWindowSubclass(hwnd, Some(window_proc), id, &mut state) != 0 && state == 1 {
                SetWindowSubclass(hwnd, Some(window_proc), id, 2);
                refresh_region(hwnd);
                if GetWindowSubclass(hwnd, Some(window_proc), id, &mut state) != 0 && state == 2 {
                    SetWindowSubclass(hwnd, Some(window_proc), id, 1);
                }
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, SIZE_RESTORED, SendMessageW, WS_OVERLAPPEDWINDOW,
    };

    #[test]
    fn native_aero_resize_hook_tracks_only_its_live_material() {
        unsafe {
            let hwnd = CreateWindowExW(
                0,
                windows_core::w!("STATIC").as_ptr(),
                windows_core::w!("Aero region fixture").as_ptr(),
                WS_OVERLAPPEDWINDOW,
                -10000,
                -10000,
                320,
                240,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            );
            assert!(!hwnd.is_null());
            configure(hwnd, true);
            let mut state = 0;
            assert_ne!(GetWindowSubclass(hwnd, Some(window_proc), SUBCLASS_ID, &mut state), 0);
            SendMessageW(hwnd, WM_SIZE, SIZE_RESTORED as usize, 0);
            assert_ne!(GetWindowSubclass(hwnd, Some(window_proc), SUBCLASS_ID, &mut state), 0);
            assert_eq!(state, 1);
            configure(hwnd, false);
            assert_eq!(GetWindowSubclass(hwnd, Some(window_proc), SUBCLASS_ID, &mut state), 0);
            configure(hwnd, true);
            assert_ne!(DestroyWindow(hwnd), 0);
        }
    }
}

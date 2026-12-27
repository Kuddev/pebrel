//! Bounded client-area snapshots for theme transitions and explicit local Runtime requests.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(all(test, windows))]
mod windows_tests;

use gpui::Window;
use std::io;

pub(crate) struct ClientFrame {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) bgra: Vec<u8>,
}

/// Never deserialize a native window handle. Resolve and recheck it on the UI thread.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Target(isize);

fn checked_len(width: u32, height: u32) -> io::Result<usize> {
    if !(1..=4096).contains(&width)
        || !(1..=4096).contains(&height)
        || width * height > 8 * 1024 * 1024
    {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid native capture size"));
    }
    Ok((width * height * 4) as usize)
}

pub(crate) fn target(window: &Window) -> io::Result<Target> {
    #[cfg(windows)]
    {
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let handle = HasWindowHandle::window_handle(window).map_err(io::Error::other)?;
        let RawWindowHandle::Win32(handle) = handle.as_raw() else {
            return Err(io::ErrorKind::Unsupported.into());
        };
        Ok(Target(handle.hwnd.get()))
    }
    #[cfg(target_os = "linux")]
    {
        linux::target(window).map(|id| Target(id as isize))
    }
    #[cfg(target_os = "macos")]
    {
        macos::target(window).map(|id| Target(id as isize))
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        let _ = window;
        Err(io::ErrorKind::Unsupported.into())
    }
}

impl Target {
    pub(crate) fn read(self) -> io::Result<ClientFrame> {
        #[cfg(windows)]
        {
            capture_hwnd(self.0)
        }
        #[cfg(target_os = "linux")]
        {
            linux::capture(self.0 as u32)
        }
        #[cfg(target_os = "macos")]
        {
            macos::capture(self.0 as u32)
        }
        #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
        {
            Err(io::ErrorKind::Unsupported.into())
        }
    }
}

pub(crate) fn supported() -> bool {
    cfg!(windows)
}

#[cfg(not(windows))]
pub(crate) fn capture(_window: &Window) -> io::Result<ClientFrame> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Client-area theme snapshots are not supported on this platform",
    ))
}

#[cfg(windows)]
pub(crate) fn capture(window: &Window) -> io::Result<ClientFrame> {
    target(window)?.read()
}

#[cfg(windows)]
fn drawable_size(hwnd: windows_sys::Win32::Foundation::HWND) -> io::Result<(u32, u32)> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClientRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    };
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut pid = 0;
    // SAFETY: Win32 validates the handle; both output pointers are writable.
    if unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid) == 0
            || pid != std::process::id()
            || IsIconic(hwnd) != 0
            || IsWindowVisible(hwnd) == 0
            || GetClientRect(hwnd, &mut rect) == 0
    } {
        return Err(io::Error::other("The client window is not drawable"));
    }
    let extent = |value| u32::try_from(value).map_err(|_| io::ErrorKind::InvalidData);
    Ok((extent(rect.right - rect.left)?, extent(rect.bottom - rect.top)?))
}

#[cfg(windows)]
fn capture_hwnd(raw: isize) -> io::Result<ClientFrame> {
    use windows_sys::Win32::Storage::Xps::{PW_CLIENTONLY, PrintWindow};
    use windows_sys::Win32::UI::WindowsAndMessaging::PW_RENDERFULLCONTENT;
    capture_hwnd_with(raw, |hwnd, memory| {
        // SAFETY: the validated handle and owned memory DC live for this call.
        unsafe { PrintWindow(hwnd, memory, PW_CLIENTONLY | PW_RENDERFULLCONTENT) != 0 }
    })
}

#[cfg(windows)]
fn capture_hwnd_with(
    raw: isize,
    print: impl FnOnce(
        windows_sys::Win32::Foundation::HWND,
        windows_sys::Win32::Graphics::Gdi::HDC,
    ) -> bool,
) -> io::Result<ClientFrame> {
    use std::ptr;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
        DeleteDC, DeleteObject, GdiFlush, GetDC, HBITMAP, HDC, HGDIOBJ, RGBQUAD, ReleaseDC,
        SelectObject,
    };
    struct Capture {
        window: HWND,
        source: HDC,
        memory: HDC,
        bitmap: HBITMAP,
        previous: HGDIOBJ,
    }

    impl Drop for Capture {
        fn drop(&mut self) {
            // SAFETY: every non-null handle is owned here; restore before deletion.
            unsafe {
                if !self.previous.is_null() {
                    SelectObject(self.memory, self.previous);
                }
                if !self.bitmap.is_null() {
                    DeleteObject(self.bitmap);
                }
                if !self.memory.is_null() {
                    DeleteDC(self.memory);
                }
                if !self.source.is_null() {
                    ReleaseDC(self.window, self.source);
                }
            }
        }
    }

    let hwnd = raw as HWND;
    let (width, height) = drawable_size(hwnd)?;
    let bytes = checked_len(width, height)?;
    let mut capture = Capture {
        window: hwnd,
        source: ptr::null_mut(),
        memory: ptr::null_mut(),
        bitmap: ptr::null_mut(),
        previous: ptr::null_mut(),
    };
    let mut pixels = ptr::null_mut();
    let bitmap_info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: bytes as u32,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [RGBQUAD { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbReserved: 0 }],
    };
    // SAFETY: handles and the top-down 32-bit DIB are owned by Capture; the
    // checked size describes the accessible pixel buffer until bitmap deletion.
    unsafe {
        capture.source = GetDC(hwnd);
        if capture.source.is_null() {
            return Err(io::Error::other("Could not obtain the client device context"));
        }
        capture.memory = CreateCompatibleDC(capture.source);
        if capture.memory.is_null() {
            return Err(io::Error::other("Could not create the snapshot device context"));
        }
        capture.bitmap = CreateDIBSection(
            capture.source,
            &bitmap_info,
            DIB_RGB_COLORS,
            &mut pixels,
            ptr::null_mut(),
            0,
        );
        if capture.bitmap.is_null() || pixels.is_null() {
            return Err(io::Error::other("Could not allocate the snapshot bitmap"));
        }
        capture.previous = SelectObject(capture.memory, capture.bitmap);
        if capture.previous.is_null() || capture.previous as isize == -1 {
            capture.previous = ptr::null_mut();
            return Err(io::Error::other("Could not select the snapshot bitmap"));
        }
        // GPU 合成内容不在窗口 DC 中；请求自有窗口的完整客户端画面，
        // 不改用桌面截图，避免把遮挡窗口或其他应用的像素带入主题过渡。
        // A successful print need not touch every pixel (for example while
        // resizing). Do not expose uninitialized DIB storage as a frame.
        ptr::write_bytes(pixels.cast::<u8>(), 0, bytes);
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            PRF_CLIENT, SendMessageW, WM_PRINTCLIENT,
        };
        let printed = print(hwnd, capture.memory);
        let require_unchanged = || -> io::Result<()> {
            // Both operations may dispatch messages. Never start a second
            // read or publish pixels for a changed or hidden window.
            if drawable_size(hwnd)? != (width, height) {
                return Err(io::Error::other("The client size changed during capture"));
            }
            Ok(())
        };
        let validate = || -> io::Result<()> {
            if GdiFlush() == 0 {
                return Err(io::Error::other("Could not finish the client snapshot"));
            }
            require_unchanged()
        };
        let blank = || {
            std::slice::from_raw_parts(pixels.cast::<u8>(), bytes)
                .chunks_exact(4)
                .all(|pixel| pixel[..3] == [0, 0, 0])
        };
        validate()?;
        if !printed || blank() {
            // Some Windows hosts return a blank redirected surface even for
            // a painted GDI client. Ask only this same owned window to paint
            // its client into the DIB. No desktop DC, child or owned windows.
            // Synchronous dispatch keeps the selected bitmap alive throughout.
            ptr::write_bytes(pixels.cast::<u8>(), 0, bytes);
            // Recheck immediately before dispatch too: blank() may scan 32 MiB.
            require_unchanged()?;
            SendMessageW(hwnd, WM_PRINTCLIENT, capture.memory as usize, PRF_CLIENT as isize);
            validate()?;
            if blank() {
                return Err(io::Error::other("Client capture returned an empty frame"));
            }
        }
        let mut bgra = Vec::new();
        bgra.try_reserve_exact(bytes).map_err(|_| io::ErrorKind::OutOfMemory)?;
        bgra.extend_from_slice(std::slice::from_raw_parts(pixels.cast::<u8>(), bytes));
        for pixel in bgra.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        Ok(ClientFrame { width, height, bgra })
    }
}

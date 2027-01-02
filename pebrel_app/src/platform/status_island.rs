//! 状态岛只在 Windows 创建；原生坐标、工作区和圆角命中区域留在平台边界。

use std::io;

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{
    CreateRoundRectRgn, DeleteObject, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromWindow, SetWindowRgn,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IsIconic, IsWindow, IsWindowVisible, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetWindowPos,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WorkArea {
    pub(crate) monitor: u64,
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) scale: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Geometry {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
    radius: i32,
}

pub(crate) fn is_minimized(hwnd: isize) -> bool {
    let hwnd = hwnd as *mut core::ffi::c_void;
    // 仅最小化的可见普通窗参与；托盘隐藏不能被误当成用户要求显示状态岛。
    unsafe { IsWindow(hwnd) != 0 && IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) != 0 }
}

pub(crate) fn work_area(anchor: isize) -> Option<WorkArea> {
    let anchor = anchor as *mut core::ffi::c_void;
    // 最小化窗口仍保留原显示器归属，不跟随鼠标跳到另一块屏幕。
    let monitor = unsafe { MonitorFromWindow(anchor, MONITOR_DEFAULTTONEAREST) };
    if monitor.is_null() {
        return None;
    }
    let zero = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        rcMonitor: zero,
        rcWork: zero,
        dwFlags: 0,
    };
    if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
        return None;
    }
    let dpi = unsafe { GetDpiForWindow(anchor) };
    if dpi == 0 {
        return None;
    }
    // rcWork 排除顶部/侧边任务栏；有符号坐标保留左侧和上方显示器的位置。
    Some(WorkArea {
        monitor: monitor as u64,
        left: info.rcWork.left,
        top: info.rcWork.top,
        width: (info.rcWork.right - info.rcWork.left).max(1),
        height: (info.rcWork.bottom - info.rcWork.top).max(1),
        scale: dpi as f32 / 96.0,
    })
}

impl WorkArea {
    pub(crate) fn fit(self, size: [f32; 2]) -> [f32; 2] {
        let available_width = (self.width as f32 / self.scale - 24.0).max(1.0);
        let available_height = (self.height as f32 / self.scale - 24.0).max(1.0);
        [size[0].min(available_width), size[1].min(available_height)]
    }

    pub(crate) fn geometry(self, size: [f32; 2], reveal: f32) -> Geometry {
        let size = self.fit(size);
        let width = (size[0] * self.scale).round().max(1.0) as i32;
        let height = (size[1] * self.scale).round().max(1.0) as i32;
        let radius = (corner_radius(size[1]) * self.scale).round() as i32;
        Geometry {
            x: self.left + (self.width - width) / 2,
            y: self.top + ((4.0 + 8.0 * reveal.clamp(0.0, 1.0)) * self.scale).round() as i32,
            width,
            height,
            radius,
        }
    }
}

pub(crate) fn corner_radius(height: f32) -> f32 {
    (30.0 - 8.0 * ((height - 60.0) / 100.0).clamp(0.0, 1.0)).min(height / 2.0)
}

pub(crate) fn place(hwnd: isize, geometry: Geometry) -> io::Result<()> {
    let hwnd = hwnd as *mut core::ffi::c_void;
    if hwnd.is_null() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "status island has no HWND"));
    }
    // 先同步真实 HWND 边界，再限制命中区；透明像素本身不会把鼠标交给下方窗口。
    let positioned = unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            geometry.x,
            geometry.y,
            geometry.width,
            geometry.height,
            SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER,
        )
    };
    if positioned == 0 {
        return Err(io::Error::last_os_error());
    }
    let region = unsafe {
        CreateRoundRectRgn(
            0,
            0,
            geometry.width + 1,
            geometry.height + 1,
            geometry.radius * 2,
            geometry.radius * 2,
        )
    };
    if region.is_null() {
        return Err(io::Error::last_os_error());
    }
    if unsafe { SetWindowRgn(hwnd, region, 1) } == 0 {
        let error = io::Error::last_os_error();
        // 成功后 region 归系统所有；只有失败分支仍由调用者释放。
        unsafe { DeleteObject(region) };
        return Err(error);
    }
    Ok(())
}

pub(crate) fn set_visible(hwnd: isize, visible: bool) -> io::Result<()> {
    // 隐藏真实窗口才能把点击交给其他进程；恢复时保持前台键盘归属。
    let flags = SWP_NOACTIVATE
        | SWP_NOZORDER
        | SWP_NOOWNERZORDER
        | SWP_NOMOVE
        | SWP_NOSIZE
        | if visible { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
    if unsafe { SetWindowPos(hwnd as _, std::ptr::null_mut(), 0, 0, 0, 0, flags) } == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::WorkArea;

    #[test]
    fn island_uses_work_area_and_physical_dpi_on_negative_monitor() {
        // 上方任务栏已从 work area 扣除；负坐标不能被钳到主屏幕。
        let area =
            WorkArea { monitor: 1, left: -2560, top: -960, width: 2560, height: 1400, scale: 1.5 };
        let geometry = area.geometry([330.0, 60.0], 1.0);
        assert_eq!(geometry.width, 495);
        assert_eq!(geometry.height, 90);
        assert_eq!(geometry.x, -1528);
        assert_eq!(geometry.y, -942);
    }

    #[test]
    fn expanded_island_fits_a_small_work_area_without_losing_top_inset() {
        let area = WorkArea { monitor: 2, left: 200, top: 48, width: 600, height: 400, scale: 2.0 };
        let geometry = area.geometry([430.0, 464.0], 1.0);
        assert!(geometry.x >= area.left);
        assert!(geometry.x + geometry.width <= area.left + area.width);
        assert_eq!(geometry.y, area.top + 24);
        assert!(geometry.y + geometry.height <= area.top + area.height);
    }
}

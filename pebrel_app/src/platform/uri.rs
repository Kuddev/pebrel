//! Default URI opening without passing terminal text through a command shell.

use std::io;

#[cfg(test)]
#[path = "uri/test_support.rs"]
pub(crate) mod test_support;

/// Association lookup can block; callers run this operation on their opener worker.
pub(crate) fn open(uri: &str) -> io::Result<()> {
    if uri.is_empty() || uri.chars().any(char::is_control) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    open_native(uri)
}

#[cfg(not(windows))]
fn open_native(uri: &str) -> io::Result<()> {
    #[cfg(test)]
    if test_support::record(uri) {
        return Ok(());
    }
    let program = match super::Platform::current() {
        super::Platform::MacOS => "open",
        _ => "xdg-open",
    };
    crate::daemon::spawn_detached(program, &[uri])
}

#[cfg(windows)]
fn open_native(uri: &str) -> io::Result<()> {
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
    };
    use windows_sys::Win32::UI::Shell::{
        SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW,
    };

    let wide: Vec<u16> = uri.encode_utf16().chain(Some(0)).collect();
    // SAFETY: the UTF-16 string and initialized structure outlive the call.
    // lpFile carries the URI itself; no command-line parser sees its '&' bytes.
    unsafe {
        let initialized = CoInitializeEx(
            std::ptr::null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        );
        const RPC_E_CHANGED_MODE: i32 = 0x80010106_u32 as i32;
        if initialized < 0 && initialized != RPC_E_CHANGED_MODE {
            return Err(io::Error::from_raw_os_error(initialized));
        }
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
        info.lpFile = wide.as_ptr();
        info.nShow = 1;
        #[cfg(test)]
        test_support::select_private_association(&mut info);
        let result =
            if ShellExecuteExW(&mut info) == 0 { Err(io::Error::last_os_error()) } else { Ok(()) };
        if initialized >= 0 {
            CoUninitialize();
        }
        result
    }
}

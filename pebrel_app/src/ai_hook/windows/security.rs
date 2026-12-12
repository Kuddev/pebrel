//! Same-user DACL + Low Mandatory Integrity Label for the Windows hook pipe.
//!
//! Sandboxed AI-CLI hook runners (for example Codex's Windows sandbox) can
//! inherit a Low integrity token (`S-1-16-4096`) while still running under the
//! same user account. A default named-pipe security descriptor inherits the
//! server's Medium integrity level with `NO_WRITE_UP`, causing every Low-IL
//! client open to fail with `ERROR_ACCESS_DENIED` (`EPERM`).
//!
//! We keep access strictly scoped to the current user (+ SYSTEM/Administrators)
//! in the DACL and attach `S:(ML;;NW;;;LW)` so same-user Low-IL hook helpers
//! can write events while other local users and Untrusted-IL callers remain
//! blocked.

use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

pub(super) struct PipeSecurityDescriptor(PSECURITY_DESCRIPTOR);

impl PipeSecurityDescriptor {
    pub(super) fn as_attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0,
            bInheritHandle: 0,
        }
    }
}

impl Drop for PipeSecurityDescriptor {
    fn drop(&mut self) {
        // SAFETY: `self.0` was allocated by `ConvertStringSecurityDescriptorToSecurityDescriptorW`.
        unsafe {
            LocalFree(self.0);
        }
    }
}

pub(super) fn pipe_security_descriptor() -> Option<PipeSecurityDescriptor> {
    let sddl = cached_pipe_sddl()?;
    let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: `sddl` is NUL-terminated UTF-16; `descriptor` is freed in `Drop`.
    let ok = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 || descriptor.is_null() {
        log::warn!(
            "ai_hook: ConvertStringSecurityDescriptorToSecurityDescriptorW failed; error={}",
            std::io::Error::last_os_error()
        );
        return None;
    }
    Some(PipeSecurityDescriptor(descriptor))
}

fn cached_pipe_sddl() -> Option<&'static [u16]> {
    static SDDL: OnceLock<Option<Vec<u16>>> = OnceLock::new();
    SDDL.get_or_init(|| {
        let user_sid = current_user_sid()?;
        let sddl = format!("D:P(A;;GA;;;{user_sid})(A;;GA;;;SY)(A;;GA;;;BA)S:(ML;;NW;;;LW)\0");
        Some(sddl.encode_utf16().collect())
    })
    .as_deref()
}

fn current_user_sid() -> Option<String> {
    // SAFETY: Win32 handles are wrapped in `OwnedHandle` immediately; `text` is freed via `LocalFree`.
    unsafe {
        let mut raw_token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw_token) == 0 {
            log::warn!(
                "ai_hook: OpenProcessToken failed; error={}",
                std::io::Error::last_os_error()
            );
            return None;
        }
        let token = OwnedHandle::from_raw_handle(raw_token);
        let mut length = 0u32;
        GetTokenInformation(token.as_raw_handle(), TokenUser, std::ptr::null_mut(), 0, &mut length);
        if length < std::mem::size_of::<TOKEN_USER>() as u32 {
            log::warn!(
                "ai_hook: GetTokenInformation(TokenUser) size query failed; error={}",
                std::io::Error::last_os_error()
            );
            return None;
        }
        let mut buffer = vec![0usize; (length as usize).div_ceil(std::mem::size_of::<usize>())];
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            length,
            &mut length,
        ) == 0
        {
            log::warn!(
                "ai_hook: GetTokenInformation(TokenUser) failed; error={}",
                std::io::Error::last_os_error()
            );
            return None;
        }
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        let mut text = std::ptr::null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut text) == 0 || text.is_null() {
            log::warn!(
                "ai_hook: ConvertSidToStringSidW failed; error={}",
                std::io::Error::last_os_error()
            );
            return None;
        }
        let mut count = 0usize;
        while *text.add(count) != 0 {
            count += 1;
        }
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, count));
        LocalFree(text.cast());
        Some(sid)
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::sync::mpsc;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, INVALID_HANDLE_VALUE, LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::ConvertStringSidToSidW;
    use windows_sys::Win32::Security::{
        DuplicateTokenEx, ImpersonateLoggedOnUser, RevertToSelf, SID_AND_ATTRIBUTES,
        SecurityImpersonation, SetTokenInformation, TOKEN_ADJUST_DEFAULT, TOKEN_DUPLICATE,
        TOKEN_IMPERSONATE, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenImpersonation,
        TokenIntegrityLevel,
    };
    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_OVERLAPPED, PIPE_ACCESS_INBOUND};
    use windows_sys::Win32::System::Pipes::{
        CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };
    use windows_sys::Win32::System::SystemServices::SE_GROUP_INTEGRITY;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    use super::super::{
        start_server_with_resolver,
        tests::{connect_and_write, unique_pipe_name},
    };

    struct ImpersonationGuard;

    impl Drop for ImpersonationGuard {
        fn drop(&mut self) {
            // SAFETY: balances the `ImpersonateLoggedOnUser` call on the same thread.
            unsafe {
                RevertToSelf();
            }
        }
    }

    fn run_as_low_integrity<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> R {
        std::thread::spawn(move || {
            // SAFETY: all handles and SIDs are explicitly owned and freed before returning.
            unsafe {
                let mut raw_token = std::ptr::null_mut();
                assert_ne!(
                    OpenProcessToken(
                        GetCurrentProcess(),
                        TOKEN_DUPLICATE | TOKEN_QUERY,
                        &mut raw_token,
                    ),
                    0,
                    "OpenProcessToken failed: {}",
                    io::Error::last_os_error()
                );
                let proc_token = OwnedHandle::from_raw_handle(raw_token);

                let mut raw_low = std::ptr::null_mut();
                assert_ne!(
                    DuplicateTokenEx(
                        proc_token.as_raw_handle(),
                        TOKEN_IMPERSONATE | TOKEN_ADJUST_DEFAULT | TOKEN_QUERY,
                        std::ptr::null(),
                        SecurityImpersonation,
                        TokenImpersonation,
                        &mut raw_low,
                    ),
                    0,
                    "DuplicateTokenEx failed: {}",
                    io::Error::last_os_error()
                );
                let low_token = OwnedHandle::from_raw_handle(raw_low);

                let low_sid_str: Vec<u16> = "S-1-16-4096\0".encode_utf16().collect();
                let mut low_sid = std::ptr::null_mut();
                assert_ne!(
                    ConvertStringSidToSidW(low_sid_str.as_ptr(), &mut low_sid),
                    0,
                    "ConvertStringSidToSidW(Low) failed: {}",
                    io::Error::last_os_error()
                );

                let label = TOKEN_MANDATORY_LABEL {
                    Label: SID_AND_ATTRIBUTES {
                        Sid: low_sid,
                        Attributes: SE_GROUP_INTEGRITY as u32,
                    },
                };
                let ok = SetTokenInformation(
                    low_token.as_raw_handle(),
                    TokenIntegrityLevel,
                    (&label as *const TOKEN_MANDATORY_LABEL).cast(),
                    std::mem::size_of::<TOKEN_MANDATORY_LABEL>() as u32,
                );
                LocalFree(low_sid.cast());
                assert_ne!(
                    ok,
                    0,
                    "SetTokenInformation(TokenIntegrityLevel=Low) failed: {}",
                    io::Error::last_os_error()
                );

                assert_ne!(
                    ImpersonateLoggedOnUser(low_token.as_raw_handle()),
                    0,
                    "ImpersonateLoggedOnUser(Low) failed: {}",
                    io::Error::last_os_error()
                );
                let _guard = ImpersonationGuard;
                f()
            }
        })
        .join()
        .expect("low-integrity worker thread panicked")
    }

    #[test]
    fn default_security_pipe_rejects_low_integrity_client_with_access_denied() {
        let pipe = unique_pipe_name("default-mic");
        let wide: Vec<u16> = pipe.encode_utf16().chain(Some(0)).collect();
        // SAFETY: NUL-terminated pipe name; handle is closed before returning.
        let handle = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                PIPE_ACCESS_INBOUND | FILE_FLAG_OVERLAPPED,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                PIPE_UNLIMITED_INSTANCES,
                0,
                4096,
                0,
                std::ptr::null(),
            )
        };
        assert_ne!(handle, INVALID_HANDLE_VALUE, "baseline CreateNamedPipeW failed");

        let pipe_for_client = pipe.clone();
        let err = run_as_low_integrity(move || {
            std::fs::OpenOptions::new().write(true).open(&pipe_for_client).err()
        });
        unsafe {
            CloseHandle(handle);
        }
        let err = err.expect("default Medium-IL pipe must deny a Low-IL writer");
        assert_eq!(
            err.raw_os_error(),
            Some(ERROR_ACCESS_DENIED as i32),
            "expected ERROR_ACCESS_DENIED (5), got: {err}"
        );
    }

    #[test]
    fn low_integrity_same_user_client_can_deliver_hook() {
        let pipe = unique_pipe_name("low-il");
        let (tx, rx) = mpsc::channel();
        let server = start_server_with_resolver(
            &pipe,
            |_| None,
            move |message| tx.send((message.bytes, message.owner.client_pid)).is_ok(),
        )
        .expect("pipe server should start with Low-IL SACL");

        let pipe_for_client = pipe.clone();
        let payload = "nebula-hook/1 source=codex pane=7\n{\"hook_event_name\":\"Stop\",\"session_id\":\"low-il-test\"}";
        run_as_low_integrity(move || {
            connect_and_write(&pipe_for_client, payload.as_bytes())
                .expect("Low-IL same-user client must be able to write to hook pipe");
        });

        let (bytes, client_pid) =
            rx.recv_timeout(Duration::from_secs(5)).expect("Low-IL hook message delivered");
        assert_eq!(client_pid, Some(std::process::id()));
        assert_eq!(String::from_utf8(bytes).unwrap(), payload);
        drop(server);
    }
}

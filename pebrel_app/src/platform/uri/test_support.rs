//! Private URI handlers: no browser launch or global HTTP association changes.

#[cfg(not(windows))]
thread_local! {
    static CAPTURE: std::cell::RefCell<Option<Vec<String>>> = const { std::cell::RefCell::new(None) };
}

#[cfg(not(windows))]
pub(super) fn record(uri: &str) -> bool {
    CAPTURE.with(|capture| {
        if let Some(values) = capture.borrow_mut().as_mut() {
            values.push(uri.to_owned());
            true
        } else {
            false
        }
    })
}

#[cfg(not(windows))]
pub(crate) fn capture(action: impl FnOnce()) -> Vec<String> {
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            CAPTURE.with(|capture| *capture.borrow_mut() = None);
        }
    }
    CAPTURE.with(|capture| *capture.borrow_mut() = Some(Vec::new()));
    let _guard = Guard;
    action();
    CAPTURE.with(|capture| capture.borrow_mut().take().unwrap())
}

#[cfg(windows)]
thread_local! {
    static ASSOCIATION: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
}

#[cfg(windows)]
pub(super) fn select_private_association(
    info: &mut windows_sys::Win32::UI::Shell::SHELLEXECUTEINFOW,
) {
    use windows_sys::Win32::UI::Shell::SEE_MASK_CLASSKEY;
    ASSOCIATION.with(|key| {
        if key.get() != 0 {
            info.fMask |= SEE_MASK_CLASSKEY;
            info.hkeyClass = key.get() as _;
        }
    });
}

#[cfg(windows)]
pub(crate) fn capture(action: impl FnOnce()) -> Vec<String> {
    capture_protocol(|_| action())
}

#[cfg(windows)]
fn capture_protocol(action: impl FnOnce(&str)) -> Vec<String> {
    use std::time::{Duration, Instant};
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_ALL_ACCESS, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
        RegCreateKeyExW, RegDeleteTreeW, RegSetKeyValueW,
    };
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }
    struct Guard {
        key: HKEY,
        path: Vec<u16>,
    }
    impl Drop for Guard {
        fn drop(&mut self) {
            ASSOCIATION.with(|key| key.set(0));
            unsafe {
                RegCloseKey(self.key);
                RegDeleteTreeW(HKEY_CURRENT_USER, self.path.as_ptr());
            }
        }
    }
    let temp = tempfile::tempdir().unwrap();
    let output = temp.path().join("captured-uri.json");
    let protocol = format!(
        "pebrel-uri-fixture-{}-{}",
        std::process::id(),
        temp.path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .trim_start_matches('.')
            .to_ascii_lowercase()
    );
    let path = wide(&format!("Software\\Classes\\{protocol}"));
    let mut key = std::ptr::null_mut();
    assert_eq!(
        unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                path.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_ALL_ACCESS,
                std::ptr::null(),
                &mut key,
                std::ptr::null_mut(),
            )
        },
        0
    );
    let guard = Guard { key, path };
    let protocol_marker = wide("URL Protocol");
    let empty = wide("");
    assert_eq!(
        unsafe {
            RegSetKeyValueW(
                key,
                std::ptr::null(),
                protocol_marker.as_ptr(),
                REG_SZ,
                empty.as_ptr().cast(),
                (empty.len() * 2) as u32,
            )
        },
        0
    );
    let executable = std::env::current_exe().unwrap();
    let command = wide(&format!(
        "\"{}\" --ignored --exact platform::uri::test_support::record_uri_handler --test-threads=1 \"uri-output={}\" \"%1\"",
        executable.display(),
        output.display(),
    ));
    let subkey = wide("shell\\open\\command");
    assert_eq!(
        unsafe {
            RegSetKeyValueW(
                key,
                subkey.as_ptr(),
                std::ptr::null(),
                REG_SZ,
                command.as_ptr().cast(),
                (command.len() * 2) as u32,
            )
        },
        0
    );
    ASSOCIATION.with(|slot| slot.set(key as isize));
    action(&protocol);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(bytes) = std::fs::read(&output) {
            let values = serde_json::from_slice(&bytes).unwrap();
            drop(guard);
            return values;
        }
        assert!(Instant::now() < deadline, "native URI handler did not write its arguments");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(windows)]
#[test]
#[ignore = "subprocess fixture selected by the private ShellExecute association"]
fn record_uri_handler() {
    let arguments: Vec<_> = std::env::args().collect();
    let output = arguments.iter().find_map(|arg| arg.strip_prefix("uri-output=")).unwrap();
    let uris: Vec<_> = arguments
        .iter()
        .filter(|arg| arg.starts_with("https://") || arg.starts_with("pebrel-uri-fixture-"))
        .collect();
    let pending = std::path::Path::new(output).with_extension("pending");
    std::fs::write(&pending, serde_json::to_vec(&uris).unwrap()).unwrap();
    std::fs::rename(pending, output).unwrap();
}

#[cfg(windows)]
#[test]
fn normal_query_old_default_truncates_while_native_handler_receives_all_parameters() {
    let mut uri = String::new();
    let old = capture_protocol(|protocol| {
        uri = format!("{protocol}://example.invalid/a?x=1&y=2");
        // Historical v2.6.6 Windows default, independent of future opener defaults.
        let args = vec!["/c".into(), "start".into(), String::new(), uri.clone()];
        crate::daemon::spawn_detached("cmd", &args).unwrap();
    });
    assert_eq!(old, [uri.strip_suffix("&y=2").unwrap()]);
    let new = capture(|| super::open(&uri).unwrap());
    assert_eq!(new, [uri]);
}

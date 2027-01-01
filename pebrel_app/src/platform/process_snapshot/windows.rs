//! Read process identifiers and creation times together without opening protected
//! processes. Parent PID reuse is resolved by the shared process-tree rules.

use super::ProcessRow;
use std::{mem, ptr};

use windows_sys::Wdk::System::SystemInformation::{
    NtQuerySystemInformation, SystemProcessInformation,
};
use windows_sys::Win32::Foundation::{
    HANDLE, STATUS_BUFFER_TOO_SMALL, STATUS_INFO_LENGTH_MISMATCH, UNICODE_STRING,
};

// The SystemProcessInformation prefix through InheritedFromUniqueProcessId on
// Vista and later. Windows' SDK presents CreateTime and the parent as reserved
// fields; the native layout used by this information class keeps them here.
// Limit the adapter to the prefix, validate every variable-size record, and
// compare CreateTime with the independent Win32 API in a native regression.
#[repr(C)]
#[derive(Clone, Copy)]
struct ProcessHeader {
    next_offset: u32,
    threads: u32,
    private_working_set: i64,
    hard_faults: u32,
    thread_high_watermark: u32,
    cycle_time: u64,
    created: i64,
    user_time: i64,
    kernel_time: i64,
    name: UNICODE_STRING,
    base_priority: i32,
    pid: HANDLE,
    parent: HANDLE,
}

const QUERY_SLACK: usize = 64 * 1024;
const MAX_SNAPSHOT_BYTES: usize = 16 * 1024 * 1024;

fn allocation_error(_: std::collections::TryReserveError) -> String {
    // Reporting a rejected reservation should not require an infallible one.
    let mut message = String::new();
    let text = "insufficient memory for process snapshot";
    if message.try_reserve_exact(text.len()).is_ok() {
        message.push_str(text);
    }
    message
}

pub(super) fn snapshot() -> Result<Vec<ProcessRow>, String> {
    snapshot_with(QUERY_SLACK, Vec::try_reserve_exact)
}

fn snapshot_with(
    mut requested: usize,
    mut reserve: impl FnMut(&mut Vec<usize>, usize) -> Result<(), std::collections::TryReserveError>,
) -> Result<Vec<ProcessRow>, String> {
    loop {
        if requested > MAX_SNAPSHOT_BYTES {
            return Err("process snapshot exceeds the 16 MiB inspection limit".to_owned());
        }
        // Failed queries contain no reusable rows. Drop their buffer before
        // retrying rather than carrying both allocations across a resize.
        let words = requested.div_ceil(mem::size_of::<usize>());
        let mut storage = Vec::new();
        reserve(&mut storage, words).map_err(allocation_error)?;
        storage.resize(words, 0);
        let capacity = mem::size_of_val(storage.as_slice());
        let mut needed = 0;
        let status = unsafe {
            NtQuerySystemInformation(
                SystemProcessInformation,
                storage.as_mut_ptr().cast(),
                capacity as u32,
                &mut needed,
            )
        };
        if matches!(status, STATUS_INFO_LENGTH_MISMATCH | STATUS_BUFFER_TOO_SMALL) {
            requested = (needed as usize).saturating_add(QUERY_SLACK).max(capacity * 2);
            continue;
        }
        if status < 0 {
            return Err(format!("NtQuerySystemInformation failed: NTSTATUS {status:#x}"));
        }
        if needed == 0 || needed as usize > capacity {
            return Err("invalid process snapshot length".to_owned());
        }
        // Native string pointers refer to this allocation, which remains live
        // until the parser has copied each name into its owning ProcessRow.
        let bytes =
            unsafe { std::slice::from_raw_parts(storage.as_ptr().cast::<u8>(), needed as usize) };
        return parse_processes(bytes);
    }
}

fn parse_processes(bytes: &[u8]) -> Result<Vec<ProcessRow>, String> {
    let mut rows = Vec::new();
    let mut offset = 0usize;
    loop {
        let remaining = bytes.get(offset..).ok_or("invalid process record offset")?;
        if remaining.len() < mem::size_of::<ProcessHeader>() {
            return Err("truncated process record".to_owned());
        }
        let header = unsafe { ptr::read_unaligned(remaining.as_ptr().cast::<ProcessHeader>()) };
        let pid = u32::try_from(header.pid as usize).map_err(|_| "invalid process id")?;
        let parent = u32::try_from(header.parent as usize).map_err(|_| "invalid parent id")?;
        let created = u64::try_from(header.created).map_err(|_| "invalid process creation time")?;
        let executable = read_name(bytes, header.name)?;
        rows.try_reserve(1).map_err(allocation_error)?;
        rows.push(ProcessRow { pid, parent, executable, created });
        let step = header.next_offset as usize;
        if step == 0 {
            return Ok(rows);
        }
        if step < mem::size_of::<ProcessHeader>() || step > remaining.len() {
            return Err("invalid next process record offset".to_owned());
        }
        offset += step;
    }
}

fn read_name(bytes: &[u8], name: UNICODE_STRING) -> Result<String, String> {
    let length = name.Length as usize;
    if length == 0 {
        return Ok(String::new());
    }
    let start = (name.Buffer as usize)
        .checked_sub(bytes.as_ptr() as usize)
        .ok_or("process name lies outside the snapshot")?;
    if !length.is_multiple_of(2) || length > name.MaximumLength as usize {
        return Err("invalid process name length".to_owned());
    }
    let end = start.checked_add(length).ok_or("process name range overflow")?;
    let encoded = bytes.get(start..end).ok_or("truncated process name")?;
    // Reading pairs of bytes avoids imposing alignment on a kernel pointer.
    let units = encoded.chunks_exact(2).map(|pair| u16::from_ne_bytes([pair[0], pair[1]]));
    let mut executable = String::new();
    executable.try_reserve_exact(units.len()).map_err(allocation_error)?;
    for value in char::decode_utf16(units) {
        let ch = value.unwrap_or(char::REPLACEMENT_CHARACTER);
        executable.try_reserve(ch.len_utf8()).map_err(allocation_error)?;
        executable.push(ch);
    }
    Ok(executable)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_initial_or_growing_process_snapshot_can_be_retried() {
        for refusal in [1, 2] {
            let mut attempts = 0;
            // A single word cannot hold even one header. The second attempt
            // exercises the real NT size response without stressing the host.
            let result = snapshot_with(mem::size_of::<usize>(), |storage, words| {
                attempts += 1;
                storage.try_reserve_exact(if attempts == refusal { usize::MAX } else { words })
            });
            assert_eq!(attempts, refusal);
            assert_eq!(result.err().unwrap(), "insufficient memory for process snapshot");
        }
        assert!(snapshot_with(MAX_SNAPSHOT_BYTES + 1, |_, _| panic!("over budget")).is_err());
        assert!(snapshot().unwrap().iter().any(|row| row.pid == std::process::id()));
    }

    #[test]
    fn process_name_keeps_multibyte_and_replacement_characters() {
        let mut units: Vec<_> = "测试😀".encode_utf16().chain([0xd800]).collect();
        let length = (units.len() * 2) as u16;
        let name =
            UNICODE_STRING { Length: length, MaximumLength: length, Buffer: units.as_mut_ptr() };
        // SAFETY: units is initialized and remains live throughout read_name.
        let bytes =
            unsafe { std::slice::from_raw_parts(units.as_ptr().cast::<u8>(), length as usize) };
        assert_eq!(read_name(bytes, name).unwrap(), "测试😀\u{fffd}");
    }

    #[test]
    fn malformed_native_records_are_rejected() {
        assert!(parse_processes(&[0u8; 8]).is_err());
        let mut data = vec![0u8; mem::size_of::<ProcessHeader>()];
        let mut header: ProcessHeader = unsafe { mem::zeroed() };
        header.next_offset = 1;
        unsafe { ptr::write_unaligned(data.as_mut_ptr().cast::<ProcessHeader>(), header) };
        assert!(parse_processes(&data).is_err());
        header.next_offset = 0;
        header.name.Length = 2;
        header.name.MaximumLength = 2;
        header.name.Buffer = ptr::null_mut();
        unsafe { ptr::write_unaligned(data.as_mut_ptr().cast::<ProcessHeader>(), header) };
        assert!(parse_processes(&data).is_err());
    }

    #[test]
    fn native_creation_time_matches_the_win32_process_clock() {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

        let rows = snapshot().unwrap();
        let current = rows.iter().find(|row| row.pid == std::process::id()).unwrap();
        assert!(!current.executable.is_empty());
        let mut times = [unsafe { mem::zeroed() }; 4];
        let [created, exited, kernel, user] = &mut times;
        assert_ne!(
            unsafe { GetProcessTimes(GetCurrentProcess(), created, exited, kernel, user) },
            0
        );
        let expected = u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime);
        assert_eq!(current.created, expected);
    }

    #[test]
    fn native_snapshot_preserves_a_live_childs_parent() {
        use std::process::{Child, Command, Stdio};

        struct OwnedChild(Child);
        impl Drop for OwnedChild {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }

        // The shell waits for input from our pipe, so the snapshot cannot race
        // its normal exit. The guard also reaps it if an assertion fails.
        let child = OwnedChild(
            Command::new("cmd.exe")
                .args(["/d", "/q", "/c", "set /p _PEBREL_PARENT_TEST="])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        );
        let rows = snapshot().unwrap();
        let entry = rows.iter().find(|row| row.pid == child.0.id()).unwrap();
        assert_eq!(entry.parent, std::process::id());
        assert!(entry.executable.eq_ignore_ascii_case("cmd.exe"));

        let root = entry.parent;
        let mut created = rows.iter().map(|row| (row.pid, row.created)).collect();
        let tree = crate::process_tree::descendants_from_rows(root, rows).unwrap();
        let job = tree.iter().find(|row| row.pid == child.0.id()).unwrap();
        let accepts = crate::platform::ai_session_identity::attached_agent_filter;
        assert!(!accepts(root, None, &created)(job));
        assert!(accepts(root, Some(job.pid), &created)(job));
        assert!(accepts(job.pid, None, &created)(job));
        created.insert(job.pid, 1);
        assert!(!accepts(root, Some(job.pid), &created)(job));
    }
}

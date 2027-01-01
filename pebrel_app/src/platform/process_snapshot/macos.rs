//! Darwin process identity, independent of spawning a second command from a
//! cold application bundle. Only the shared tree code determines ancestry.
use std::mem::size_of;

use super::ProcessRow;

const MAX_PIDS: usize = 1 << 18;

pub(in crate::platform) fn process_info(pid: u32) -> Option<libc::proc_bsdinfo> {
    let raw_pid = i32::try_from(pid).ok().filter(|p| *p > 0)?;
    // SAFETY: proc_bsdinfo contains only integers and arrays of integers. Zero
    // the complete record including any unused suffix of a process name.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let bytes = size_of::<libc::proc_bsdinfo>() as i32;
    // SAFETY: info has the documented ABI and capacity. Never use a short read
    // or the attributes of another PID as evidence for this one.
    let read = unsafe {
        libc::proc_pidinfo(
            raw_pid,
            libc::PROC_PIDTBSDINFO,
            0,
            (&mut info as *mut libc::proc_bsdinfo).cast(),
            bytes,
        )
    };
    (read == bytes && info.pbi_pid == pid).then_some(info)
}

fn list(mut query: impl FnMut(&mut [i32]) -> i32) -> Result<Vec<i32>, String> {
    let count = query(&mut []);
    if count <= 0 || count as usize >= MAX_PIDS {
        return Err("invalid Darwin process count".into());
    }
    let mut capacity = (count as usize + 128).min(MAX_PIDS);
    loop {
        let mut pids = vec![0; capacity];
        let read = query(&mut pids);
        if read <= 0 || read as usize > capacity {
            return Err("failed to enumerate Darwin processes".into());
        }
        if (read as usize) < capacity {
            pids.truncate(read as usize);
            return Ok(pids);
        }
        // A full buffer can mean the list grew after the sizing call. A
        // truncated tree is not evidence of an idle shell.
        if capacity == MAX_PIDS {
            return Err("incomplete Darwin process list".into());
        }
        capacity = (capacity * 2).min(MAX_PIDS);
    }
}

/// Keep full BSD data mandatory for foreground checks. The login program
/// may expose only a short identity during credential or executable changes;
/// that is sufficient for tree membership, never for authorizing input.
fn short_row(pid: i32) -> Option<ProcessRow> {
    // SAFETY: proc_bsdshortinfo contains only integers and byte arrays.
    let mut info: libc::proc_bsdshortinfo = unsafe { std::mem::zeroed() };
    let bytes = size_of::<libc::proc_bsdshortinfo>() as i32;
    // SAFETY: check both record length and PID before using any attributes.
    let read = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDT_SHORTBSDINFO,
            0,
            (&mut info as *mut libc::proc_bsdshortinfo).cast(),
            bytes,
        )
    };
    if read != bytes || info.pbsi_pid != pid as u32 || info.pbsi_status == libc::SZOMB {
        return None;
    }
    let name = info.pbsi_comm.map(|v| v as u8);
    let name = name.split(|&v| v == 0).next()?;
    if name.is_empty() {
        return None;
    }
    Some(ProcessRow {
        pid: info.pbsi_pid,
        parent: info.pbsi_ppid,
        executable: String::from_utf8_lossy(name).into_owned(),
        created: 0,
    })
}

fn row(pid: i32) -> Option<ProcessRow> {
    if pid <= 0 {
        return None;
    }
    let Some(info) = process_info(pid as u32) else { return short_row(pid) };
    if info.pbi_status == libc::SZOMB {
        return None;
    }
    // Preserve full executable paths (including spaces) when the system can
    // provide them. A transient exec or an unlinked host may have only a name.
    let mut path = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: path is writable for the full size passed to proc_pidpath.
    let len = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
    let name = info.pbi_name.map(|byte| byte as u8);
    let comm = info.pbi_comm.map(|byte| byte as u8);
    let executable = if len > 0 && (len as usize) < path.len() && path[0] != 0 {
        path.as_slice()
    } else if name[0] != 0 {
        name.as_slice()
    } else {
        comm.as_slice()
    };
    let executable = executable.split(|&b| b == 0).next()?;
    if executable.is_empty() {
        return short_row(pid);
    }
    Some(ProcessRow {
        pid: info.pbi_pid,
        parent: info.pbi_ppid,
        executable: String::from_utf8_lossy(executable).into_owned(),
        created: info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec,
    })
}

/// During login/exec a process can temporarily lack a readable executable.
/// Only an explicit query for an absent root retries. Use a whole snapshot
/// per attempt, never splice unrelated generations or substitute a descendant.
pub(super) fn resample_login_root(
    root: u32,
    mut native: impl FnMut() -> Result<Vec<ProcessRow>, String>,
    bsd: impl FnOnce() -> Result<Vec<ProcessRow>, String>,
    mut pause: impl FnMut(std::time::Duration),
) -> Result<Vec<ProcessRow>, String> {
    for ms in [20, 80, 200] {
        pause(std::time::Duration::from_millis(ms));
        let rows = native()?;
        if rows.iter().any(|row| row.pid == root) {
            return Ok(rows);
        }
    }
    bsd()
}

pub(super) fn snapshot() -> Result<Vec<ProcessRow>, String> {
    let pids = list(|buffer| {
        let ptr = if buffer.is_empty() { std::ptr::null_mut() } else { buffer.as_mut_ptr().cast() };
        // SAFETY: the input capacity is in bytes, the return value is a PID
        // count. The bounded allocation cannot overflow the signed size field.
        unsafe { libc::proc_listallpids(ptr, std::mem::size_of_val(buffer) as i32) }
    })?;
    // Unrelated processes may exit or be inaccessible. The tree builder
    // separately requires an actual, readable root record for each request.
    let rows: Vec<_> = pids.into_iter().filter_map(row).collect();
    if rows.is_empty() { Err("empty Darwin process snapshot".into()) } else { Ok(rows) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_root_resampling_cannot_manufacture_or_mix_processes() {
        let row = |pid| ProcessRow { pid, parent: 1, executable: "shell".into(), created: 1 };
        let mut samples = [vec![row(10)], vec![row(7)]].into_iter();
        let rows = resample_login_root(
            7,
            || Ok(samples.next().unwrap()),
            || panic!("unnecessary fallback"),
            |_| {},
        )
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].pid, 7);
        let mut waited = std::time::Duration::ZERO;
        let rows = resample_login_root(
            7,
            || Ok(vec![row(10)]),
            || Ok(vec![row(11)]),
            |delay| waited += delay,
        )
        .unwrap();
        assert_eq!(waited.as_millis(), 300);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].pid, 11);
        assert!(crate::process_tree::descendants_from_rows(7, rows).is_err());
    }

    #[test]
    fn short_records_preserve_kernel_parentage_but_never_invent_a_birth_time() {
        let pid = std::process::id();
        let info = process_info(pid).unwrap();
        let short = short_row(pid as i32).unwrap();
        assert_eq!((short.pid, short.parent), (pid, info.pbi_ppid));
        assert!(!short.executable.is_empty());
        assert_eq!(short.created, 0);
        assert!(row(-1).is_none());
    }

    #[test]
    fn a_growing_pid_list_is_retried_and_incomplete_counts_fail_closed() {
        let mut calls = 0;
        let pids = list(|buffer| {
            calls += 1;
            match calls {
                1 => 2,
                2 => buffer.len() as i32,
                _ => {
                    buffer[..2].copy_from_slice(&[42, 73]);
                    2
                },
            }
        })
        .unwrap();
        assert_eq!(pids, [42, 73]);
        assert_eq!(calls, 3);
        assert!(list(|_| 0).is_err());
        assert!(list(|_| i32::MAX).is_err());
        assert!(list(|buf| if buf.is_empty() { 1 } else { buf.len() as i32 }).is_err());
        assert!(process_info(u32::MAX).is_none());
    }

    /// Drive a private controlling terminal in a separate process. Bound the
    /// entire probe, not just the pauses between samples: a stalled native
    /// call or fixture teardown must not hold an entire test worker forever.
    #[test]
    fn darwin_snapshot_tracks_a_live_pty_root_and_its_child() {
        use std::io::{BufRead as _, BufReader, Write as _};
        use std::process::{Child, Command, Stdio};
        use std::time::{Duration, Instant};

        struct Driver(Child);
        impl Drop for Driver {
            fn drop(&mut self) {
                // Closing the control pipe instructs the PTY owner to reap both
                // jobs. If the fixture itself fails, stop only our own child.
                drop(self.0.stdin.take());
                let deadline = Instant::now() + Duration::from_secs(5);
                while matches!(self.0.try_wait(), Ok(None)) && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(20));
                }
                if !matches!(self.0.try_wait(), Ok(Some(_))) {
                    let _ = self.0.kill();
                    let _ = self.0.wait();
                }
            }
        }

        let mut driver = Driver(
            Command::new("python3")
                .args(["-c", include_str!("../ai_session_identity/macos/test_job_control.py")])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let parent = driver.0.id();
        let pipe = driver.0.stdout.take().unwrap();
        writeln!(driver.0.stdin.as_mut().unwrap(), "0").unwrap();
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let check = std::thread::spawn(move || {
            let mut line = String::new();
            BufReader::new(pipe).read_line(&mut line).unwrap();
            let ids: Vec<u32> = line.split_whitespace().map(|id| id.parse().unwrap()).collect();
            let [root, first, second] = ids[..] else { panic!("missing PTY fixture processes") };
            let rows = snapshot().unwrap();
            let shell = rows.iter().find(|r| r.pid == root).expect("missing PTY root");
            assert_eq!(shell.parent, parent);
            assert_ne!(shell.created, 0);
            let tree = crate::process_tree::descendants_from_rows(root, rows).unwrap();
            for child in [first, second] {
                assert!(tree.iter().any(|p| p.pid == child
                    && p.parent_pid == root
                    && p.executable.ends_with("sleep")));
            }
            tx.send(()).unwrap();
        });
        rx.recv_timeout(Duration::from_secs(10)).expect("Darwin PTY process probe did not finish");
        check.join().unwrap();
        drop(driver.0.stdin.take());
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(status) = driver.0.try_wait().unwrap() {
                assert!(status.success());
                break;
            }
            assert!(Instant::now() < deadline, "Darwin PTY fixture failed to retire");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

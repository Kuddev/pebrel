//! 非交互子进程的平台适配：抑制控制台窗口，隔离并回收一次性进程树。
//!
//! Pebrel 是 `windows_subsystem = "windows"` 的 GUI 进程（见 `main.rs`），
//! **自己没有控制台可以给子进程继承**；`cargo test --bin pebrel` 的测试二进制
//! 从同一个 crate root 编出来，同样没有。于是任何没带 `CREATE_NO_WINDOW` 的
//! 控制台子进程（`git`、`ssh -G`、`wsl.exe`…）都会被 Windows 分配一个新控制台
//! ——在默认终端应用使用独立宿主的机器上，那就是**用户屏幕上弹一整扇
//! 窗口**。2026-09-14 实测：整跑一次测试弹出 86 个窗口。
//!
//! 用法：构造完参数、`spawn()` 之前过一道。
//!
//! ```ignore
//! let mut command = Command::new("git");
//! command.args(["status"]);
//! crate::platform::process::hidden_command(&mut command).output()?;
//! ```
//!
//! **不要**给需要与用户交互的子进程加这个（`pebrel ssh <host>` 的交互会话就
//! 靠继承父控制台工作，见 `ssh::run`）；同理，`notepad` / `explorer` / `open`
//! 那几处是**故意**要给用户看见窗口的。

use std::io;
#[cfg(windows)]
use std::os::windows::io::{
    AsHandle as _, AsRawHandle as _, BorrowedHandle, FromRawHandle as _, OwnedHandle,
};
use std::process::{Child, Command};

/// Use the native command shell for process-boundary fixtures.
#[cfg(test)]
pub(crate) fn test_shell_command(windows: &str, unix: &str) -> Command {
    let mut command = Command::new(if cfg!(windows) { "cmd.exe" } else { "/bin/sh" });
    if cfg!(windows) {
        command.args(["/D", "/C", windows]);
    } else {
        command.args(["-c", unix]);
    }
    command
}

/// Remove one native line ending from captured text without trimming its content.
pub(crate) fn strip_output_newline(text: &str) -> &str {
    let Some(line) = text.strip_suffix('\n') else { return text };
    if cfg!(windows) { line.strip_suffix('\r').unwrap_or(line) } else { line }
}

/// Native status encoding belongs to the process adapter, including event fixtures.
#[cfg(test)]
pub(crate) fn test_exit_status(code: u32) -> std::process::ExitStatus {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt as _;
        std::process::ExitStatus::from_raw((code as i32) << 8)
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::ExitStatusExt as _;
        std::process::ExitStatus::from_raw(code)
    }
}

/// `CREATE_NO_WINDOW` 的**唯一定义处**。
///
/// 需要它的地方几乎都该直接调 [`hidden_command`]；把这个常量单独导出，是为了
/// 那些 `std::process::Command` 之外的类型——`tokio::process::Command`
/// （`ssh_proxy.rs` 的代理命令）不是同一个类型，只能自己 `creation_flags`，
/// 但至少取值仍然只有这一个来源。别再写 `0x0800_0000`。
#[cfg(windows)]
pub(crate) const CREATE_NO_WINDOW: u32 = windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

/// 抑制子进程的控制台窗口；非 Windows 上是空操作。
pub(crate) fn hidden_command(command: &mut Command) -> &mut Command {
    hidden_command_with(command, 0)
}

/// 同 [`hidden_command`]，但额外叠加调用方自己的创建标志。
///
/// `creation_flags` 是**整体替换**而不是按位或，所以调用方给的 `extra_flags`
/// 必须自己带全（例如 daemon 需要的 `CREATE_NEW_PROCESS_GROUP`）；本函数负责
/// 保证 `CREATE_NO_WINDOW` 一定在里面。
pub(crate) fn hidden_command_with(command: &mut Command, extra_flags: u32) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;

        command.creation_flags(CREATE_NO_WINDOW | extra_flags);
    }
    #[cfg(not(windows))]
    let _ = extra_flags;
    command
}

#[cfg(unix)]
pub(crate) fn configure_process_group(command: &mut Command) {
    use std::os::unix::process::CommandExt as _;
    command.process_group(0);
}

/// Windows：`pane.exec` 的子进程绝不允许弹出控制台窗口。
///
/// Pebrel 自己是 `windows_subsystem = "windows"` 的 GUI 进程（见 `main.rs`），
/// **没有控制台**可给子进程继承；不抑制的话 Windows 会给每条 exec 命令分配一个
/// 新控制台，而默认终端应用会托管新控制台的机器上那就是**弹一整扇窗口**
/// （同 [`crate::ssh_session`] 里 `ssh.exe -G` 那条注释说的现象）。
///
/// exec 的 stdin 是 null、stdout/stderr 走管道，从头到尾没有交互，也就不需要
/// 控制台——和 wsl/git 那些 spawn 用 `CREATE_NO_WINDOW` 是同一条规矩。
#[cfg(windows)]
pub(crate) fn configure_process_group(command: &mut Command) {
    // Attach the owned job before the child can execute or create descendants.
    hidden_command_with(command, windows_sys::Win32::System::Threading::CREATE_SUSPENDED);
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn configure_process_group(_: &mut Command) {}

pub(crate) struct ProcessGroup {
    #[cfg(windows)]
    job: OwnedHandle,
    #[cfg(unix)]
    process_group: i32,
}

impl ProcessGroup {
    /// Attach ownership while a native caller still holds the suspended initial thread.
    /// The caller must resume that thread only after this succeeds.
    #[cfg(windows)]
    pub(super) fn attach_suspended(process: BorrowedHandle<'_>) -> io::Result<Self> {
        use std::mem::{size_of, zeroed};
        use std::ptr;
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        };

        // SAFETY: the process is borrowed for this call; the newly created job is
        // immediately owned and closed on every failed setup path.
        unsafe {
            let job = CreateJobObjectW(ptr::null(), ptr::null());
            if job.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = OwnedHandle::from_raw_handle(job);
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            ) == 0
                || AssignProcessToJobObject(job.as_raw_handle(), process.as_raw_handle()) == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(Self { job })
        }
    }

    pub(crate) fn attach(child: &Child) -> io::Result<Self> {
        #[cfg(windows)]
        {
            let group = Self::attach_suspended(child.as_handle())?;
            resume_owned_child(child.id())?;
            return Ok(group);
        }
        #[cfg(unix)]
        {
            Ok(Self { process_group: child.id() as i32 })
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = child;
            Ok(Self {})
        }
    }

    pub(crate) fn terminate(&self, child: &mut Child) {
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::System::JobObjects::TerminateJobObject;
            let _ = TerminateJobObject(self.job.as_raw_handle(), 1);
        }
        #[cfg(unix)]
        unsafe {
            let _ = libc::kill(-self.process_group, libc::SIGKILL);
        }
        let _ = child.kill();
    }

    pub(crate) fn finish(self) {
        #[cfg(unix)]
        unsafe {
            let _ = libc::kill(-self.process_group, libc::SIGKILL);
        }
        // Windows uses JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE in Drop.
    }
}

#[cfg(windows)]
fn resume_owned_child(process_id: u32) -> io::Result<()> {
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};

    // CREATE_SUSPENDED leaves only the initial thread executable by this owner.
    // The snapshot is used solely to find that thread in our new child process.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let mut entry: THREADENTRY32 = zeroed();
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let mut found = Thread32First(snapshot, &mut entry);
        let mut result =
            Err(io::Error::new(io::ErrorKind::NotFound, "owned child thread not found"));
        while found != 0 {
            if entry.th32OwnerProcessID == process_id {
                let thread = OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID);
                if thread.is_null() {
                    result = Err(io::Error::last_os_error());
                } else {
                    let resumed = ResumeThread(thread);
                    result =
                        if resumed == u32::MAX { Err(io::Error::last_os_error()) } else { Ok(()) };
                    CloseHandle(thread);
                }
                break;
            }
            found = Thread32Next(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
        result
    }
}

impl Drop for ProcessGroup {
    fn drop(&mut self) {
        // Windows OwnedHandle closes the kill-on-close job after this body.
        #[cfg(unix)]
        {
            // A reader-thread creation failure must not leave the child tree
            // alive with one inherited pipe still open.
            unsafe {
                let _ = libc::kill(-self.process_group, libc::SIGKILL);
            }
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::io::Write as _;
    use std::process::Stdio;

    #[test]
    fn owned_fast_child_waits_for_job_attachment_before_executing() {
        use std::io::{Read as _, Seek as _};
        let mut output = tempfile::tempfile().unwrap();
        let mut command = Command::new("cmd.exe");
        command
            .args(["/d", "/c", "echo owned-probe"])
            .stdout(output.try_clone().unwrap())
            .stderr(Stdio::null());
        configure_process_group(&mut command);
        let mut child = command.spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(child.try_wait().unwrap().is_none(), "the child must wait for its job owner");
        assert_eq!(output.metadata().unwrap().len(), 0, "no output before attachment");
        let group = ProcessGroup::attach(&child).unwrap();
        assert!(child.wait().unwrap().success());
        group.finish();
        output.rewind().unwrap();
        let mut bytes = String::new();
        output.read_to_string(&mut bytes).unwrap();
        assert_eq!(bytes, "owned-probe\r\n");
    }

    #[test]
    fn hidden_console_children_keep_pipes_and_exit_status() {
        // Query the console from a real console-subsystem executable. The GPUI
        // test executable itself is a GUI process and cannot expose this bug.
        let script = r#"
Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices;
public static class ConsoleProbe {
    [DllImport("kernel32.dll")] public static extern IntPtr GetConsoleWindow();
}'
if ([ConsoleProbe]::GetConsoleWindow() -ne [IntPtr]::Zero) { exit 91 }
[Console]::Out.Write([Console]::In.ReadLine())
[Console]::Error.Write('probe-stderr')
exit 7
"#;
        let system = std::env::var_os("SystemRoot").expect("Windows system directory");
        let powershell =
            std::path::Path::new(&system).join("System32/WindowsPowerShell/v1.0/powershell.exe");
        for extra_flags in [0, windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP] {
            let mut command = Command::new(&powershell);
            command
                .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", script])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            if extra_flags == 0 {
                hidden_command(&mut command);
            } else {
                hidden_command_with(&mut command, extra_flags);
            }
            let mut child = command.spawn().expect("start console probe");
            child.stdin.take().unwrap().write_all(b"probe-stdin\n").unwrap();
            let output = child.wait_with_output().expect("wait for console probe");
            assert_eq!(output.status.code(), Some(7), "{output:?}");
            assert_eq!(output.stdout, b"probe-stdin");
            assert_eq!(output.stderr, b"probe-stderr");
        }
    }
}

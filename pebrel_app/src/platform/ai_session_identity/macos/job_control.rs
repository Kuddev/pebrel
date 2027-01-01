//! Darwin job control for a pane with multiple live CLI children.

use crate::platform::process_snapshot::macos::process_info;

pub(super) struct Foreground {
    device: u32,
    group: u32,
}

impl Foreground {
    pub(super) fn of_shell(pid: u32) -> Option<Self> {
        let info = process_info(pid)?;
        (info.e_tdev != u32::MAX && info.e_tpgid > 0 && info.e_tpgid != u32::MAX)
            .then_some(Self { device: info.e_tdev, group: info.e_tpgid })
    }

    pub(super) fn contains(&self, pid: u32) -> bool {
        self.member(pid).is_some()
    }

    pub(super) fn contains_executable(&self, pid: u32, path: &str) -> bool {
        self.member(pid).is_some_and(|info| {
            let name = info.pbi_name.map(|byte| byte as u8);
            let comm = info.pbi_comm.map(|byte| byte as u8);
            let name = if name[0] == 0 { &comm[..] } else { &name[..] };
            let basename = path.rsplit('/').next().unwrap_or(path);
            !matches!(info.pbi_status, libc::SZOMB | libc::SSTOP)
                && name.split(|&b| b == 0).next() == Some(basename.as_bytes())
        })
    }

    fn member(&self, pid: u32) -> Option<libc::proc_bsdinfo> {
        process_info(pid).filter(|info| {
            info.e_tdev == self.device && info.e_tpgid == self.group && info.pbi_pgid == self.group
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Foreground;
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::process::{Command, Stdio};

    #[test]
    fn selects_only_the_current_foreground_job_on_a_private_darwin_terminal() {
        let mut driver = Command::new("python3")
            .args(["-c", include_str!("test_job_control.py")])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = driver.stdin.take().unwrap();
        let mut output = BufReader::new(driver.stdout.take().unwrap());
        for index in [0, 1] {
            writeln!(input, "{index}").unwrap();
            let mut line = String::new();
            assert_ne!(output.read_line(&mut line).unwrap(), 0);
            let ids: Vec<u32> = line.split_whitespace().map(|id| id.parse().unwrap()).collect();
            let [shell, a, b] = ids[..] else { panic!("expected shell and two job PIDs") };
            let group = Foreground::of_shell(shell).expect("private controlling terminal");
            assert_eq!([group.contains(a), group.contains(b)], [index == 0, index == 1]);
            assert_eq!(group.contains_executable(a, "/bin/sleep"), index == 0);
            assert_eq!(group.contains_executable(b, "/bin/sleep"), index == 1);
            assert!(!group.contains_executable(a, "codex"));
        }
        drop(input);
        assert!(driver.wait().unwrap().success());
    }
}

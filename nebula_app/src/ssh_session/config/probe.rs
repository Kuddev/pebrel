//! OpenSSH configuration expansion can execute Match commands; bound its process tree.
use std::io;
use std::process::Command;
use std::time::Duration;

pub(in crate::ssh_session) fn read(command: Command) -> io::Result<Vec<u8>> {
    read_with_budget(command, Duration::from_secs(5), 1024 * 1024)
}

fn read_with_budget(command: Command, timeout: Duration, limit: usize) -> io::Result<Vec<u8>> {
    crate::platform::process_output::read_cancellable(command, timeout, limit, &|| false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell(script: &str) -> Command {
        let mut command = Command::new(if cfg!(windows) { "cmd.exe" } else { "/bin/sh" });
        command.args(if cfg!(windows) { vec!["/D", "/C", script] } else { vec!["-c", script] });
        command
    }

    #[test]
    fn oversized_config_probe_output_is_rejected() {
        let command = shell(if cfg!(windows) { "echo too-long" } else { "printf too-long" });
        assert!(read_with_budget(command, Duration::from_secs(5), 2).is_err());
    }

    #[test]
    fn stalled_config_commands_are_reaped_and_successful_output_is_kept() {
        let command = shell(if cfg!(windows) { "ping -n 30 127.0.0.1 >nul" } else { "sleep 30" });
        let start = std::time::Instant::now();
        assert!(read_with_budget(command, Duration::from_millis(100), 1024).is_err());
        assert!(start.elapsed() < Duration::from_secs(5));
        let command = shell(if cfg!(windows) {
            "echo hostname example.test"
        } else {
            "printf 'hostname example.test'"
        });
        let output = read(command).unwrap();
        assert_eq!(String::from_utf8(output).unwrap().trim(), "hostname example.test");
    }
}

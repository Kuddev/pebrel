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

    use crate::platform::process::test_shell_command as shell;

    #[test]
    fn oversized_config_probe_output_is_rejected() {
        let command = shell("echo too-long", "printf too-long");
        assert!(read_with_budget(command, Duration::from_secs(5), 2).is_err());
    }

    #[test]
    fn stalled_config_commands_are_reaped_and_successful_output_is_kept() {
        let command = shell("ping -n 30 127.0.0.1 >nul", "sleep 30");
        let start = std::time::Instant::now();
        assert!(read_with_budget(command, Duration::from_millis(100), 1024).is_err());
        assert!(start.elapsed() < Duration::from_secs(5));
        let command = shell("echo hostname example.test", "printf 'hostname example.test'");
        let output = read(command).unwrap();
        assert_eq!(String::from_utf8(output).unwrap().trim(), "hostname example.test");
    }
}

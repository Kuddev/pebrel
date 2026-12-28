//! Reproduce unread mouse reports using a private ConPTY, before PSReadLine starts.
#![cfg(windows)]

use std::io::{Read, Write};
use std::time::{Duration, Instant};

use pebrel_terminal::event::WindowSize;
use pebrel_terminal::tty::{self, EventedReadWrite, Options, Shell};

#[test]
fn powershell_handoff_discards_only_complete_pending_vt_mouse_reports() {
    let script = include_str!("../src/tty/windows/mouse_return.ps1");
    for executable in ["powershell.exe", "pwsh.exe"] {
        let command = format!(
            r#"$ErrorActionPreference='Stop'
{script}
            Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class MouseInputFixture {{
    [DllImport("kernel32.dll")] public static extern IntPtr GetStdHandle(int i);
    [DllImport("kernel32.dll")] public static extern bool SetConsoleMode(IntPtr h, uint mode);
    [DllImport("kernel32.dll")] public static extern bool GetNumberOfConsoleInputEvents(IntPtr h, out uint n);
}}
'@
            $h = [MouseInputFixture]::GetStdHandle(-10)
            if (-not [MouseInputFixture]::SetConsoleMode($h, 0x200)) {{ throw 'VT input' }}
            [Console]::Write("$([char]27)[?1003h$([char]27)[?1006hMOUSE_INPUT_READY")
            $n = [uint32]0
            while ($n -lt {length}) {{
                if (-not [MouseInputFixture]::GetNumberOfConsoleInputEvents($h,[ref]$n)) {{ throw 'count' }}
                Start-Sleep -Milliseconds 10
            }}
            Remove-PebrelPendingMouseReports
            $rest = ''
            while ([Console]::KeyAvailable) {{ $rest += [Console]::ReadKey($true).KeyChar }}
            if ($rest -cne '[555;11;12Mkeep') {{
                [Console]::Write('MOUSE_INPUT_FAILED length='+$rest.Length)
                throw 'lost type-ahead or stale mouse'
            }}
            [Console]::Write('MOUSE_INPUT_PRESERVED')"#,
            length = input().len(),
        );
        let options = Options {
            shell: Some(Shell::new(
                executable.into(),
                vec!["-NoProfile".into(), "-NonInteractive".into(), "-Command".into(), command],
            )),
            escape_args: true,
            ..Options::default()
        };
        let size = WindowSize { num_lines: 24, num_cols: 100, cell_width: 8, cell_height: 16 };
        let mut pty = tty::new(&options, size, 0).expect("isolated Windows test console");
        let mut wire = Vec::new();
        let mut sent = false;
        let mut cursor_replied = false;
        let deadline = Instant::now() + Duration::from_secs(25);
        while Instant::now() < deadline && wire.len() < 64 * 1024 {
            let mut buf = [0; 4096];
            match pty.reader().read(&mut buf) {
                Ok(n) if n > 0 => {
                    wire.extend_from_slice(&buf[..n]);
                    let output = String::from_utf8_lossy(&wire);
                    if !cursor_replied && output.contains("\x1b[6n") {
                        cursor_replied = true;
                        write_before(pty.writer(), b"\x1b[1;1R", deadline).unwrap();
                    }
                    if !sent && output.contains("MOUSE_INPUT_READY") {
                        sent = true;
                        write_before(pty.writer(), &input(), deadline).unwrap();
                    }
                    if output.contains("MOUSE_INPUT_PRESERVED")
                        || output.contains("MOUSE_INPUT_FAILED")
                    {
                        break;
                    }
                },
                Err(e) if e.kind() != std::io::ErrorKind::WouldBlock => panic!("{e}"),
                _ => std::thread::sleep(Duration::from_millis(10)),
            }
        }
        let output = String::from_utf8_lossy(&wire);
        assert!(
            sent && output.contains("MOUSE_INPUT_PRESERVED")
                && !output.contains("MOUSE_INPUT_FAILED"),
            "{executable}: {output:?}"
        );
    }
}

// ConPTY's UnblockedWriter reports a pending write as Ok(0). Like the
// production event loop, keep only the unwritten suffix and bound the wait.
fn write_before(
    writer: &mut impl Write,
    mut bytes: &[u8],
    deadline: Instant,
) -> std::io::Result<()> {
    use std::io::ErrorKind;
    while !bytes.is_empty() {
        if Instant::now() >= deadline {
            return Err(ErrorKind::TimedOut.into());
        }
        match writer.write(bytes) {
            Ok(0) => std::thread::sleep(Duration::from_millis(1)),
            Ok(n) => bytes = &bytes[n..],
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(1))
            },
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[test]
fn partial_conpty_input_is_not_replayed_after_a_pending_write() {
    #[derive(Default)]
    struct Partial(Vec<u8>, usize);
    impl Write for Partial {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.1 += 1;
            match self.1 {
                1 => self.0.write(&bytes[..3]),
                2 => Ok(0),
                3 => Err(std::io::ErrorKind::WouldBlock.into()),
                _ => self.0.write(bytes),
            }
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut writer = Partial::default();
    write_before(&mut writer, &input(), Instant::now() + Duration::from_secs(2)).unwrap();
    assert_eq!(writer.0, input());
    let error = write_before(&mut writer, b"x", Instant::now()).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    assert_eq!(writer.0, input());
}

fn input() -> Vec<u8> {
    let mut buf = b"\x1b[<35;11;12M".repeat(48);
    buf.extend_from_slice(b"\x1b[<0;3;9M\x1b[<32;4;9M\x1b[<0;4;9m[555;11;12Mkeep");
    buf
}

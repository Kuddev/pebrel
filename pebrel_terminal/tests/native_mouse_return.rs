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
            [Console]::Write(' input='+$n+' pending='+[Console]::KeyAvailable+' redirected='+[Console]::IsInputRedirected)
            Remove-PebrelPendingMouseReports
            [Console]::Write(' loaded='+[bool]('Pebrel.ConsoleMouseReturn' -as [type]))
            $rest = ''
            while ([Console]::KeyAvailable) {{ $rest += [Console]::ReadKey($true).KeyChar }}
            if ($rest -cne '[555;11;12Mkeep') {{
                $codes = ($rest.ToCharArray() | Select-Object -First 18 | ForEach-Object {{ [int]$_ }}) -join ','
                [Console]::Write(' failure length='+$rest.Length+' first='+$codes+' MOUSE_INPUT_FAILED')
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
                        pty.writer().write_all(b"\x1b[1;1R").unwrap();
                    }
                    if !sent && output.contains("MOUSE_INPUT_READY") {
                        sent = true;
                        pty.writer().write_all(&input()).unwrap();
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
        assert!(sent && output.contains("MOUSE_INPUT_PRESERVED"), "{executable}: {output:?}");
    }
}

fn input() -> Vec<u8> {
    let mut buf = b"\x1b[<35;11;12M".repeat(48);
    buf.extend_from_slice(b"\x1b[<0;3;9M\x1b[<32;4;9M\x1b[<0;4;9m[555;11;12Mkeep");
    buf
}

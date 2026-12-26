//! Exercise the same Windows PTY and shell bootstrap used by the product.
#![cfg(windows)]

use std::io::{Read, Write};
use std::time::{Duration, Instant};

use pebrel_terminal::event::WindowSize;
use pebrel_terminal::osc_cwd::{CwdSniffer, OscEvent};
use pebrel_terminal::tty::{self, EventedReadWrite, Options, Shell};

#[test]
fn connection_reports_survive_native_conpty_in_execution_order() {
    let shell = tty::powershell_with_nebula_integration(
        "powershell.exe".into(),
        vec!["-NoLogo".into(), "-NoProfile".into()],
    );
    let mut args = shell.args().to_vec();
    // No network or stored credentials: this checks the real transport boundary.
    args.last_mut().unwrap().push_str(
        "; Invoke-PebrelConnection 'cmd.exe' @('/d', '/c', 'exit 7'); \
         [Console]::Write('PEBREL_TRANSPORT_DONE'); exit",
    );
    let options =
        Options { shell: Some(Shell::new(shell.program().into(), args)), ..Options::default() };
    let size = WindowSize { num_lines: 24, num_cols: 100, cell_width: 8, cell_height: 16 };
    let mut pty = tty::new(&options, size, 0).expect("create actual Windows PTY");
    let mut bytes = Vec::new();
    let mut sniffer = CwdSniffer::default();
    let mut reports = Vec::new();
    let mut cursor_replied = false;
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        let mut chunk = [0; 8192];
        match pty.reader().read(&mut chunk) {
            Ok(count) if count > 0 => {
                bytes.extend_from_slice(&chunk[..count]);
                reports.extend(sniffer.feed(&chunk[..count]).into_iter().filter_map(
                    |(_, event)| match event {
                        OscEvent::UserVar { name, value } => Some((name, value)),
                        _ => None,
                    },
                ));
                if !cursor_replied && bytes.windows(4).any(|s| s == b"\x1b[6n") {
                    cursor_replied = true;
                    let _ = pty.writer().write_all(b"\x1b[1;1R");
                }
                if bytes.windows(21).any(|s| s == b"PEBREL_TRANSPORT_DONE") {
                    break;
                }
            },
            Ok(_) => std::thread::sleep(Duration::from_millis(10)),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(10));
            },
            Err(error) => panic!("PTY read failed: {error}"),
        }
    }
    drop(pty);
    assert!(
        bytes.windows(21).any(|s| s == b"PEBREL_TRANSPORT_DONE"),
        "shell did not finish: {}",
        String::from_utf8_lossy(&bytes)
    );
    assert_eq!(reports.len(), 3, "unexpected native PTY reports: {reports:?}");
    assert_eq!(reports[0].0, "pebrel_shell");
    assert_eq!(reports[1].0, "pebrel_connection");
    assert_eq!(reports[2], reports[0], "return must restore the same owner");
    let (owner, argv) = reports[1].1.split_once('\n').unwrap();
    assert_eq!(owner, reports[0].1);
    assert_eq!(argv, "cmd.exe\0/d\0/c\0exit 7");
}

/// #156: compare the bytes from a console program, the actual ConPTY wire and
/// the grid. No network, login, global locale change or device logs are needed.
#[test]
fn console_code_page_conversion_precedes_the_utf8_terminal_parser() {
    use pebrel_terminal::Term;
    use pebrel_terminal::event::VoidListener;
    use pebrel_terminal::event_loop::StreamProcessor;
    use pebrel_terminal::index::{Column, Line, Point};

    let utf8 = "屏幕闲置".as_bytes();
    let gbk = [0xc6, 0xc1, 0xc4, 0xbb, 0xcf, 0xd0, 0xd6, 0xc3];
    for (code_page, input, expected) in
        [(65001, utf8, "屏幕闲置"), (936, gbk.as_slice(), "屏幕闲置"), (936, utf8, "灞忓箷闂茬疆")]
    {
        // Pass ASCII-only arguments. Write the bytes directly, not through
        // PowerShell's text writer, into an isolated fresh pseudoconsole.
        let script = format!(
            "$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.Encoding]::GetEncoding({code_page}); \
             $b=[byte[]]@({}); $s=[Console]::OpenStandardOutput(); \
             $s.Write($b,0,$b.Length); $s.Flush(); [Console]::Write('!END!')",
            input.iter().map(u8::to_string).collect::<Vec<_>>().join(",")
        );
        let options = Options {
            shell: Some(Shell::new(
                "powershell.exe".into(),
                vec!["-NoProfile".into(), "-NonInteractive".into(), "-Command".into(), script],
            )),
            escape_args: true,
            ..Options::default()
        };
        let size = WindowSize { num_lines: 24, num_cols: 80, cell_width: 8, cell_height: 16 };
        let mut pty = tty::new(&options, size, 0).unwrap();
        let mut wire = Vec::new();
        let mut chunk = [0; 2048];
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut replied = false;
        while Instant::now() < deadline && wire.len() < 64 * 1024 {
            match pty.reader().read(&mut chunk) {
                Ok(n) if n > 0 => {
                    wire.extend_from_slice(&chunk[..n]);
                    if !replied && wire.windows(4).any(|s| s == b"\x1b[6n") {
                        pty.writer().write_all(b"\x1b[1;1R").unwrap();
                        replied = true;
                    }
                    if wire.windows(5).any(|s| s == b"!END!") {
                        break;
                    }
                },
                Ok(_) => std::thread::sleep(Duration::from_millis(5)),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(5));
                },
                Err(e) => panic!("read code page {code_page}: {e}"),
            }
        }
        drop(pty);
        let raw = String::from_utf8_lossy(&wire);
        assert!(raw.contains(expected) && raw.contains("!END!"), "CP{code_page}: {raw:?}");
        let mut term = Term::new(Default::default(), &size, VoidListener);
        let mut parser = StreamProcessor::default();
        for byte in wire.chunks(1) {
            parser.feed(&mut term, &VoidListener, byte);
        }
        let text =
            term.bounds_to_string(Point::new(Line(0), Column(0)), Point::new(Line(23), Column(79)));
        assert_eq!(text.matches(expected).count(), 1, "CP{code_page}: {text:?}");
        assert!(text.contains("!END!"));
    }
}

#[test]
fn nested_wsl_prepares_before_the_first_guest_command() {
    let fixture =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/nested_wsl_hooks.ps1");
    let output = std::process::Command::new("powershell.exe")
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(fixture)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
}

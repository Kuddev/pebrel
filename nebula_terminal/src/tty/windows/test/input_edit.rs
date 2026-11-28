//! Exercise the production editor bridge in a real Windows PowerShell ConPTY.
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::{fs, thread};

use crate::Term;
use crate::event::{Event, EventListener, WindowSize};
use crate::event_loop::StreamProcessor;
use crate::shell_input::{EDIT_VAR, command_keys};
use crate::term::{Config, test::TermSize};
use crate::tty::{self, EventedReadWrite};

#[derive(Clone, Default)]
struct Events(Arc<Mutex<VecDeque<Event>>>);
impl EventListener for Events {
    fn send_event(&self, event: Event) {
        self.0.lock().unwrap().push_back(event);
    }
}

struct Session {
    pty: tty::Pty,
    term: Term<Events>,
    stream: StreamProcessor,
    events: Events,
}

impl Session {
    fn send(&mut self, mut bytes: &[u8]) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !bytes.is_empty() {
            match self.pty.writer().write(bytes) {
                Ok(count) => bytes = &bytes[count..],
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => thread::yield_now(),
                other => panic!("PTY write: {other:?}"),
            }
            assert!(Instant::now() < deadline, "PTY write timed out");
        }
    }

    fn command(&mut self, value: u32, operation: u32) {
        let mut bytes = String::new();
        for function in command_keys(value, operation).unwrap() {
            let vk = 111 + function as u32;
            bytes.push_str(&format!("\x1b[{vk};0;0;1;24;1_\x1b[{vk};0;0;0;24;1_"));
        }
        self.send(bytes.as_bytes());
    }

    fn reply(&mut self, prefix: &str) -> String {
        self.reply_named(EDIT_VAR, prefix)
    }

    fn reply_named(&mut self, variable: &str, prefix: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut buffer = [0; 8192];
        loop {
            match self.pty.reader().read(&mut buffer) {
                Ok(count) if count > 0 => {
                    self.stream.feed(&mut self.term, &self.events, &buffer[..count])
                },
                Ok(_) => {},
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {},
                other => panic!("PTY read: {other:?}"),
            }
            loop {
                let event = self.events.0.lock().unwrap().pop_front();
                let Some(event) = event else { break };
                match event {
                    Event::PtyWrite(reply) => self.send(reply.as_bytes()),
                    Event::UserVar { name, value }
                        if name == variable && value.starts_with(prefix) =>
                    {
                        return value;
                    },
                    _ => {},
                }
            }
            assert!(
                Instant::now() < deadline,
                "no reply {prefix}; cursor {:?}",
                self.term.grid().cursor.point
            );
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn snapshot(&mut self, request: u32) -> String {
        self.command(request, 1);
        let result = self.reply(&format!("snapshot;{request};"));
        result
    }
}

/// Explicit local A/B experiment; it requires the packaged ConPTY pair next to
/// this test executable. GC is confined to this probe, never production input.
#[test]
#[ignore = "local process-memory and latency baseline; requires bundled OpenConsole"]
fn powershell_input_edit_memory_profile() {
    let length = std::env::var("PEBREL_PROFILE_BYTES")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(1024);
    assert!((32..=4096).contains(&length));
    let host_pid = std::process::id();
    for pair in 0..3 {
        for enabled in if pair % 2 == 0 { [false, true] } else { [true, false] } {
            let directory = std::env::temp_dir()
                .join(format!("pebrel-edit-profile-{}-{pair}-{enabled}", std::process::id()));
            fs::create_dir_all(&directory).unwrap();
            let script = directory.join("profile.ps1");
            let bridge = if enabled { include_str!("../input_edit.ps1") } else { "" };
            let start_bridge = if enabled { "Start-PebrelInputEdit" } else { "" };
            let code = format!(
                r#"
Import-Module PSReadLine
Set-PSReadLineOption -EditMode Windows -HistorySaveStyle SaveNothing -HistorySavePath (Join-Path $PSScriptRoot 'empty-history.txt')
if ((Get-PSReadLineOption).PSObject.Properties['PredictionSource']) {{ Set-PSReadLineOption -PredictionSource None }}
{bridge}
function global:Write-ProfileValue([string]$value) {{
    $encoded = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($value))
    [Console]::Write("$([char]27)]1337;SetUserVar=pebrel_profile=$encoded$([char]7)")
}}
$profileAction = [Action[Nullable[ConsoleKeyInfo], object]] {{
    $allocated = [GC]::GetAllocatedBytesForCurrentThread()
    $errorCount = $global:Error.Count
    $line = ''; $cursor = 0
    [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$line, [ref]$cursor)
    $length = $line.Length; $line = $null
    [GC]::Collect(); [GC]::WaitForPendingFinalizers()
    $managed = [GC]::GetTotalMemory($true)
    $process = [Diagnostics.Process]::GetCurrentProcess()
    $hostProcess = [Diagnostics.Process]::GetProcessById({host_pid})
    try {{
        Write-ProfileValue ("sample;" + $managed + ';' + $process.PrivateMemorySize64 + ';' +
            $process.WorkingSet64 + ';' + $process.PeakPagedMemorySize64 + ';' + $process.PeakWorkingSet64 + ';' + $length + ';' +
            $hostProcess.PrivateMemorySize64 + ';' + $hostProcess.WorkingSet64 + ';' + $hostProcess.PeakPagedMemorySize64 + ';' +
            $allocated + ';' + $errorCount + ';' + $process.TotalProcessorTime.Ticks + ';' + [Threading.Thread]::CurrentThread.ManagedThreadId)
    }} finally {{ $process.Dispose(); $hostProcess.Dispose() }}
}}
[Microsoft.PowerShell.PSConsoleReadLine]::SetKeyHandler(@('Ctrl+Shift+F12'), $profileAction, 'MemoryProfile', '')
function global:prompt {{ '> ' }}
function global:PSConsoleHostReadLine {{
    {start_bridge}
    Write-ProfileValue 'ready'
    [Microsoft.PowerShell.PSConsoleReadLine]::ReadLine($host.Runspace, $ExecutionContext)
}}
Clear-Host
"#
            );
            let mut contents = vec![0xef, 0xbb, 0xbf];
            contents.extend_from_slice(code.as_bytes());
            fs::write(&script, contents).unwrap();
            let options = tty::Options {
                shell: Some(tty::Shell::new(
                    "powershell.exe".into(),
                    vec![
                        "-NoLogo".into(),
                        "-NoProfile".into(),
                        "-NoExit".into(),
                        "-ExecutionPolicy".into(),
                        "Bypass".into(),
                        "-File".into(),
                        script.to_string_lossy().into_owned(),
                    ],
                )),
                working_directory: Some(directory.clone()),
                ..Default::default()
            };
            let events = Events::default();
            let mut session = Session {
                pty: tty::new(
                    &options,
                    WindowSize { num_lines: 24, num_cols: 80, cell_width: 8, cell_height: 16 },
                    0,
                )
                .unwrap(),
                term: Term::new(
                    Config {
                        suppress_bringup_da1: true,
                        conpty_resize: true,
                        ..Default::default()
                    },
                    &TermSize::new(80, 24),
                    events.clone(),
                ),
                stream: StreamProcessor::default(),
                events,
            };
            assert!(
                session.pty.uses_bundled_conpty(),
                "profile must run beside packaged OpenConsole"
            );
            session.reply_named("pebrel_profile", "ready");
            let sample = |session: &mut Session| -> Vec<u64> {
                session.send(b"\x1b[123;0;0;1;24;1_\x1b[123;0;0;0;24;1_");
                session
                    .reply_named("pebrel_profile", "sample;")
                    .split(';')
                    .skip(1)
                    .map(|field| field.parse().unwrap())
                    .collect()
            };
            let idle = sample(&mut session);
            session.send(&vec![b'x'; length]);
            let mut query_us = Vec::new();
            let mut apply_us = Vec::new();
            let exercise = |session: &mut Session,
                            first: u32,
                            count: u32,
                            query_us: &mut Vec<u128>,
                            apply_us: &mut Vec<u128>| {
                for request in first..first + count {
                    let target = if request % 2 == 0 { 0 } else { length as u32 };
                    if enabled {
                        let began = Instant::now();
                        assert_eq!(
                            session.snapshot(request).split_once('\n').unwrap().1.len(),
                            length
                        );
                        query_us.push(began.elapsed().as_micros());
                        let began = Instant::now();
                        session.command(target, 2);
                        session.command(target, 3);
                        assert_eq!(session.reply("applied;"), format!("applied;{request}"));
                        apply_us.push(began.elapsed().as_micros());
                    } else {
                        let vk = if target == 0 { 36 } else { 35 };
                        session
                            .send(format!("\x1b[{vk};0;0;1;0;1_\x1b[{vk};0;0;0;0;1_").as_bytes());
                    }
                }
            };
            exercise(&mut session, 1, 10, &mut query_us, &mut apply_us);
            let warm = sample(&mut session);
            query_us.clear();
            apply_us.clear();
            exercise(&mut session, 11, 200, &mut query_us, &mut apply_us);
            let after = sample(&mut session);
            assert_eq!(warm[5], length as u64);
            assert_eq!(after[5], length as u64);
            eprintln!(
                "PROFILE {}",
                serde_json::json!({
                    "pair": pair, "enabled": enabled, "bytes": length,
                    "fields": ["managed_live", "private_commit", "working_set", "peak_private_commit", "peak_working_set", "input_utf16", "core_private", "core_working_set", "core_peak_private", "allocated_thread", "error_count", "cpu_ticks", "thread_id"],
                    "idle": idle, "warm": warm, "after_200": after,
                    "query_us": query_us, "apply_us": apply_us,
                })
            );
            drop(session);
            let _ = fs::remove_dir_all(directory);
        }
    }
}

#[test]
fn powershell_mouse_edit_native_selection_delete_insert_undo_and_stale_request() {
    let directory = std::env::temp_dir().join(format!("pebrel-input-edit-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    let script = directory.join("editor.ps1");
    let code = format!(
        r#"
Import-Module PSReadLine
Set-PSReadLineOption -EditMode Windows -HistorySaveStyle SaveNothing
if ((Get-PSReadLineOption).PSObject.Properties['PredictionSource']) {{ Set-PSReadLineOption -PredictionSource None }}
{}
function global:prompt {{ "$([char]27)]133;A$([char]7)> $([char]27)]133;B$([char]7)" }}
function global:PSConsoleHostReadLine {{
    Start-PebrelInputEdit
    [Microsoft.PowerShell.PSConsoleReadLine]::ReadLine($host.Runspace, $ExecutionContext)
}}
Clear-Host
"#,
        include_str!("../input_edit.ps1")
    );
    let mut contents = vec![0xef, 0xbb, 0xbf];
    contents.extend_from_slice(code.as_bytes());
    fs::write(&script, contents).unwrap();
    let options = tty::Options {
        shell: Some(tty::Shell::new(
            "powershell.exe".into(),
            vec![
                "-NoLogo".into(),
                "-NoProfile".into(),
                "-NoExit".into(),
                "-ExecutionPolicy".into(),
                "Bypass".into(),
                "-File".into(),
                script.to_string_lossy().into_owned(),
            ],
        )),
        working_directory: Some(directory.clone()),
        ..Default::default()
    };
    let events = Events::default();
    let config = Config {
        suppress_bringup_da1: tty::conpty_sideload_enabled(),
        conpty_resize: true,
        ..Default::default()
    };
    let mut session = Session {
        pty: tty::new(
            &options,
            WindowSize { num_lines: 24, num_cols: 80, cell_width: 8, cell_height: 16 },
            0,
        )
        .unwrap(),
        term: Term::new(config, &TermSize::new(80, 24), events.clone()),
        stream: StreamProcessor::default(),
        events,
    };
    if !session.pty.uses_bundled_conpty() {
        eprintln!(
            "The editor is disabled for in-box ConPTY; run this test beside the packaged OpenConsole pair."
        );
        return;
    }
    assert_eq!(session.reply("ready;"), "ready;1");
    session.send(b"echo abcd");
    assert!(session.snapshot(1).ends_with("\necho abcd"));
    assert!(session.term.mode().contains(crate::term::TermMode::WIN32_INPUT_MODE));
    let start = session.term.nebula_prompt_input_point().unwrap();
    let at = |column| {
        (
            crate::index::Point::new(start.line, crate::index::Column(column)),
            crate::index::Side::Left,
        )
    };
    assert_eq!(
        crate::shell_input::hit_test(
            &session.term,
            "echo abcd",
            9,
            ">> ",
            at(start.column.0 + 5),
            at(start.column.0 + 7)
        ),
        Some(crate::shell_input::InputRange { anchor: 5, active: 7 })
    );
    session.command(5, 2);
    session.command(7, 3);
    assert_eq!(session.reply("applied;"), "applied;1");
    session.send(b"\x1b[46;0;0;1;0;1_\x1b[46;0;0;0;0;1_");
    assert!(session.snapshot(2).ends_with("\necho cd"));
    session.command(5, 2);
    session.command(5, 3);
    assert_eq!(session.reply("applied;"), "applied;2");
    session.send(b"Z");
    assert!(session.snapshot(3).ends_with("\necho Zcd"));
    session.send(b"\x1b[90;0;26;1;8;1_\x1b[90;0;26;0;8;1_");
    assert!(session.snapshot(4).ends_with("\necho cd"));
    session.send(b"X");
    session.command(0, 2);
    session.command(2, 3);
    assert_eq!(session.reply("reject;"), "reject;4");
    assert!(session.snapshot(5).ends_with("\necho Xcd"));
    session.command(0, 2);
    session.command(0, 3);
    session.command(5, 4);
    assert_eq!(session.reply("applied;"), "applied;5");
    assert_eq!(
        session.reply("applied;"),
        "applied;5",
        "cancel fence acknowledges an already-applied edit"
    );

    session.send(b"\x1b[65;0;1;1;8;1_\x1b[65;0;1;0;8;1_");
    session.send("ab中e\u{301}😀z".as_bytes());
    assert!(session.snapshot(6).ends_with("\nab中e\u{301}😀z"));
    session.command(2, 2);
    session.command(7, 3);
    assert_eq!(session.reply("applied;"), "applied;6");
    session.send(b"\x1b[8;0;8;1;0;1_\x1b[8;0;8;0;0;1_");
    assert!(session.snapshot(7).ends_with("\nabz"));

    // 仅测原生桥往返，包含测试器 1ms 轮询；不是 GPUI 帧延迟或进程 RSS。
    for length in [32, 1024, 4096] {
        session.send(b"\x1b[65;0;1;1;8;1_\x1b[65;0;1;0;8;1_");
        session.send("x".repeat(length).as_bytes());
        assert_eq!(session.snapshot(9).split_once('\n').unwrap().1.len(), length);
        let mut samples = Vec::new();
        for iteration in 0..12 {
            let request = 10 + iteration;
            let began = Instant::now();
            let snapshot = session.snapshot(request);
            assert_eq!(snapshot.split_once('\n').unwrap().1.len(), length);
            session.command((length / 2) as u32, 2);
            session.command((length / 2) as u32, 3);
            assert_eq!(session.reply("applied;"), format!("applied;{request}"));
            samples.push(began.elapsed().as_micros());
        }
        samples.sort_unstable();
        eprintln!(
            "native edit {length} UTF-8 bytes, n=12: p50={}us max={}us",
            samples[6], samples[11]
        );
    }
    drop(session);
    let _ = fs::remove_dir_all(directory);
}

//! QA branch only: measure the real event-loop boundary on two isolated console hosts.
#![cfg(windows)]

use std::borrow::Cow;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
use std::{env, fs, process::Command};

use pebrel_terminal::Term;
use pebrel_terminal::event::{Event, EventListener, WindowSize};
use pebrel_terminal::event_loop::{EventLoop, Msg};
use pebrel_terminal::index::{Column, Line, Point};
use pebrel_terminal::sync::FairMutex;
use pebrel_terminal::tty::{self, EventedPty, Options, Shell};
use windows_sys::Win32::System::Console::*;

const SIZE: WindowSize =
    WindowSize { num_lines: 24, num_cols: 100, cell_width: 8, cell_height: 16 };
const KEY: &str = "PEBREL_PRIVATE_CONSOLE_BENCH";
const SAMPLE: usize = 48;

#[derive(Clone)]
struct Events(mpsc::Sender<Event>);
impl EventListener for Events {
    fn send_event(&self, e: Event) {
        if matches!(e, Event::PtyWrite(_) | Event::Wakeup | Event::PtyFailure(_) | Event::Exit) {
            let _ = self.0.send(e);
        }
    }
}

fn echo_child() {
    let input = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
    let output = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    assert_ne!(unsafe { SetConsoleMode(input, ENABLE_VIRTUAL_TERMINAL_INPUT) }, 0);
    let mode = ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING;
    assert_ne!(unsafe { SetConsoleMode(output, mode) }, 0);
    assert_ne!(unsafe { SetConsoleOutputCP(936) }, 0);
    let mut out = std::io::stdout().lock();
    write!(out, "\x1b[2J\x1b[H").unwrap();
    out.flush().unwrap();
    let gbk = [0xc6, 0xc1, 0xc4, 0xbb, 0xcf, 0xd0, 0xd6, 0xc3];
    for (index, bytes) in [gbk.as_slice(), "屏幕闲置".as_bytes()].into_iter().enumerate() {
        let mut count = 0;
        let first = COORD { X: 0, Y: 3 + index as i16 };
        // Synchronous calls on this child's private console only. Each source is one full row.
        assert_ne!(
            unsafe {
                WriteConsoleOutputCharacterA(
                    output,
                    bytes.as_ptr(),
                    bytes.len() as u32,
                    first,
                    &mut count,
                )
            },
            0
        );
        let row: Vec<_> = bytes
            .iter()
            .map(|b| CHAR_INFO { Char: CHAR_INFO_0 { AsciiChar: *b as i8 }, Attributes: 7 })
            .collect();
        let width = row.len() as i16;
        let mut region =
            SMALL_RECT { Left: 0, Top: first.Y + 3, Right: width - 1, Bottom: first.Y + 3 };
        assert_ne!(
            unsafe {
                WriteConsoleOutputA(
                    output,
                    row.as_ptr(),
                    COORD { X: width, Y: 1 },
                    COORD { X: 0, Y: 0 },
                    &mut region,
                )
            },
            0
        );
    }
    write!(out, "\x1b[HQA_READY!").unwrap();
    out.flush().unwrap();
    let mut reader = std::io::stdin().lock();
    let mut input_byte = [0];
    // Discard startup device replies before the first explicitly framed sample.
    while input_byte[0] != b'~' {
        reader.read_exact(&mut input_byte).unwrap();
    }
    let block =
        (2..=23).map(|y| format!("\x1b[{y};1H{}", "sample log ".repeat(8))).collect::<String>();
    for index in 0..(SAMPLE * 2) {
        loop {
            reader.read_exact(&mut input_byte).unwrap();
            if input_byte[0].is_ascii_lowercase() {
                break;
            }
        }
        if index >= SAMPLE {
            write!(out, "\x1b[?2026h{block}\x1b[?2026l").unwrap();
        }
        write!(out, "\x1b[HACK_{index:03}_{}!", char::from(input_byte[0])).unwrap();
        out.flush().unwrap();
    }
    reader.read_exact(&mut input_byte).unwrap();
}

fn measure(bundled: bool, result: &Path) {
    let mut options = Options {
        shell: Some(Shell::new(
            env::current_exe().unwrap().to_str().unwrap().into(),
            vec![
                "--exact".into(),
                "console_response_samples".into(),
                "--nocapture".into(),
                "--quiet".into(),
            ],
        )),
        escape_args: true,
        ..Options::default()
    };
    options.env.insert(KEY.into(), "child".into());
    let pty = tty::new(&options, SIZE, 0).unwrap();
    assert_eq!(pty.bringup_da1_primed(), bundled);
    let (tx, rx) = mpsc::channel();
    let events = Events(tx);
    let grid = Arc::new(FairMutex::new(Term::new(Default::default(), &SIZE, events.clone())));
    let controller = EventLoop::new(grid.clone(), events, pty, true, false).unwrap();
    let sender = controller.channel();
    let worker = controller.try_spawn().unwrap();
    let row = |n| {
        grid.lock()
            .bounds_to_string(Point::new(Line(n), Column(0)), Point::new(Line(n), Column(99)))
    };
    let wait = |value: &str| {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())).unwrap() {
                Event::PtyWrite(msg) => {
                    sender.send(Msg::Input(Cow::Owned(msg.into_bytes()))).unwrap()
                },
                Event::Wakeup if row(0).contains(value) => break,
                Event::PtyFailure(reason) => panic!("PTY: {reason}"),
                Event::Exit => panic!("client exited early"),
                _ => (),
            }
        }
    };
    wait("QA_READY!");
    let lines = [3, 4, 6, 7].map(|y| row(y).trim().to_string());
    sender.send(Msg::Input(Cow::Borrowed(b"~"))).unwrap();
    let mut times = Vec::new();
    for index in 0..(SAMPLE * 2) {
        let key = b'a' + (index % 26) as u8;
        let expected = format!("ACK_{index:03}_{}!", char::from(key));
        let start = Instant::now();
        sender.send(Msg::Input(Cow::Owned(vec![key]))).unwrap();
        wait(&expected);
        times.push(start.elapsed().as_micros() as u64);
    }
    sender.send(Msg::Input(Cow::Borrowed(b"!"))).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !worker.is_finished() {
        assert!(Instant::now() < deadline, "child exit timeout");
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(worker.join().unwrap());
    let metrics = serde_json::json!({"bundled":bundled,"cp936_rows":lines,"echo_us":&times[..SAMPLE],"redraw_us":&times[SAMPLE..]});
    fs::write(result, serde_json::to_vec_pretty(&metrics).unwrap()).unwrap();
}

#[test]
fn console_response_samples() {
    match env::var(KEY).as_deref() {
        Ok("child") => return echo_child(),
        Ok(backend @ ("on" | "off")) => return measure(backend == "on", Path::new("samples.json")),
        _ => (),
    }
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let artifacts = base.join("target/cargo-timings");
    fs::create_dir_all(&artifacts).unwrap();
    let tmp = env::temp_dir().join(format!("pebrel-console-latency-{}", std::process::id()));
    fs::create_dir(&tmp).unwrap();
    let exe = tmp.join("measure.exe");
    fs::copy(env::current_exe().unwrap(), &exe).unwrap();
    for name in ["conpty.dll", "OpenConsole.exe"] {
        fs::copy(base.join("assets/windows/conhost").join(name), tmp.join(name)).unwrap();
    }
    for backend in ["off", "on"] {
        fs::write(tmp.join("pebrel_settings.txt"), format!("openconsole={backend}\n")).unwrap();
        let done = Command::new(&exe)
            .current_dir(&tmp)
            .env(KEY, backend)
            .env("PEBREL_CONFIG_DIR", &tmp)
            .env("NEBULA_CONFIG_DIR", &tmp)
            .args(["--exact", "console_response_samples", "--nocapture"])
            .status()
            .unwrap();
        assert!(done.success(), "backend {backend} failed");
        fs::copy(tmp.join("samples.json"), artifacts.join(format!("conpty-{backend}.json")))
            .unwrap();
        fs::remove_file(tmp.join("samples.json")).unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while let Err(e) = fs::remove_dir_all(&tmp) {
        assert!(Instant::now() < deadline, "fixture cleanup: {e}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

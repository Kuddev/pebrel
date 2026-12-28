//! Native half of the Inline shell-Tab contract. The GPUI dispatch tests cover
//! acceptance and preedit; here the actual editor, not a fake, cycles the files.
use std::io::Read;
use std::time::{Duration, Instant};

use pebrel_terminal::event::WindowSize;
use pebrel_terminal::tty::{self, EventedReadWrite, Options, Shell};
use pebrel_terminal::vte::ansi::Processor;

use super::*;
use crate::platform::keyboard::write_conpty_test_input;

#[test]
fn cmd_cycles_matching_filenames_with_the_terminal_tab_encoder() {
    cycle("cmd.exe", &["/D", "/Q", "/K", "prompt PEBRELFILE$G"]);
}

#[test]
fn powershell_cycles_matching_filenames_with_the_terminal_tab_encoder() {
    cycle(
        "pwsh.exe",
        &[
            "-NoLogo",
            "-NoProfile",
            "-NoExit",
            "-Command",
            "Import-Module PSReadLine; \
             Set-PSReadLineOption -HistorySaveStyle SaveNothing -PredictionSource None; \
             Set-PSReadLineKeyHandler -Key Tab -Function TabCompleteNext; \
             function global:prompt { 'PEBRELFILE>' }",
        ],
    );
}

fn cycle(shell: &str, arguments: &[&str]) {
    let directory = tempfile::tempdir().unwrap();
    let names = ["tool_1.0.0_windows_x64.exe", "tool_1.1.0_windows_x64.exe"];
    for name in names {
        std::fs::write(directory.path().join(name), []).unwrap();
    }
    let options = Options {
        shell: Some(Shell::new(
            shell.to_owned(),
            arguments.iter().map(|s| s.to_string()).collect(),
        )),
        working_directory: Some(directory.path().to_owned()),
        escape_args: true,
        ..Default::default()
    };
    let size = crate::gpui_shell::terminal::session::GridSize { columns: 100, screen_lines: 24 };
    let window_size = WindowSize { num_lines: 24, num_cols: 100, cell_width: 8, cell_height: 16 };
    let mut pty = tty::new(&options, window_size, 0).unwrap();
    let replies = KeyboardReplyRecorder::default();
    let mut term =
        pebrel_terminal::Term::new(local_terminal_configs()[1].clone(), &size, replies.clone());
    let mut parser: Processor = Processor::new();
    let deadline = Instant::now() + Duration::from_secs(25);
    let mut typed = false;
    let mut tabs = 0;
    let mut first = None;
    let mut screen = String::new();
    while Instant::now() < deadline {
        let mut buf = [0; 8192];
        let n = pty.reader().read(&mut buf).unwrap();
        if n == 0 {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        }
        parser.advance(&mut term, &buf[..n]);
        let mut write = |bytes: &[u8]| {
            write_conpty_test_input(
                pty.writer(),
                bytes,
                deadline.saturating_duration_since(Instant::now()),
            )
            .unwrap();
        };
        for reply in replies.0.borrow_mut().drain(..) {
            write(reply.as_bytes());
        }
        screen = term.grid().display_iter().map(|cell| cell.cell.c).collect();
        if !typed && screen.contains("PEBRELFILE>") {
            write(b"echo .\\tool_");
            typed = true;
            continue;
        }
        let Some(line) = screen.rsplit_once("PEBRELFILE>").map(|(_, line)| line.trim_start())
        else {
            continue;
        };
        if !line.starts_with("echo ") {
            continue;
        }
        let found = names.iter().position(|name| line.contains(*name));
        match (tabs, found) {
            (0, None) if line.starts_with("echo .\\tool_") => {},
            (1, Some(index)) => first = Some(index),
            (2, Some(index)) if Some(index) != first => return,
            _ => continue,
        }
        // Deliberately never send Enter: this fixture only exercises line editing.
        write(&encode(&keystroke("tab"), term.mode()).unwrap());
        tabs += 1;
    }
    panic!("{shell}: filename completion did not cycle after {tabs} Tabs: {screen:?}");
}

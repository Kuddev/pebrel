use std::fmt::Write as _;
use std::time::Instant;

use super::*;
use crate::event::{Event, VoidListener};
use crate::event_loop::StreamProcessor;
use crate::term::{Config, TermDamage, test::TermSize};

fn wire(term: &Term<VoidListener>) -> Vec<u8> {
    serde_json::to_vec(&term.checkpoint()).unwrap()
}

fn mirror(host: &Term<VoidListener>) -> Term<VoidListener> {
    let mut client = Term::new(Config::default(), &TermSize::new(2, 1), VoidListener);
    client.reset_damage();
    client.restore_checkpoint(serde_json::from_slice(&wire(host)).unwrap()).unwrap();
    assert!(matches!(client.damage(), TermDamage::Full));
    assert_eq!(wire(host), wire(&client));
    client
}

#[test]
fn shared_mirror_installs_one_validated_state_and_rejects_invalid_replacements() {
    let mut host = Term::new(Config::default(), &TermSize::new(60, 9), VoidListener);
    StreamProcessor::default().feed(&mut host, &VoidListener, "旧命令\r\n\x1b[?1049h界".as_bytes());
    let target = crate::sync::FairMutex::new(Term::new(
        Config::default(),
        &TermSize::new(2, 1),
        VoidListener,
    ));
    Term::restore_shared_checkpoint(&target, host.checkpoint()).unwrap();
    let mut invalid = host.checkpoint();
    invalid.inactive.rows.clear();
    assert!(Term::restore_shared_checkpoint(&target, invalid).is_err());
    assert_eq!(wire(&target.lock()), wire(&host));
}

#[test]
fn alternate_resume_preserves_both_screens_history_and_cursor_templates() {
    let config = Config { scrolling_history: 4, kitty_keyboard: true, ..Default::default() };
    let mut host = Term::new(config, &TermSize::new(8, 3), VoidListener);
    let mut stream = StreamProcessor::default();
    stream.feed(&mut host, &VoidListener, "界e\u{301}\r\n".repeat(9).as_bytes());
    host.scroll_display(Scroll::Delta(2));
    let prefix = concat!(
        "\x1b]2;primary\x07\x1b[22t\x1b[=5u\x1b[?2004h\x1b[2;3r\x1b[?6h\x1b[1;3H",
        "\x1bH\x1b]4;1;#010203\x07\x1b[1;31m\x1b)0\x0e\x1b[?1049h\x1b]2;editor\x07",
        "\x1b[>3u\x1b[?6l\x1b[6 q\x1b[?12h\x1b7\x0f\x1b]8;id=doc;https://example.org\x07",
        "\x1b[0;3;38;2;1;2;3m123456界"
    );
    stream.feed(&mut host, &VoidListener, prefix.as_bytes());
    let mut client = mirror(&host);
    assert!(client.mode.contains(TermMode::ALT_SCREEN | TermMode::BRACKETED_PASTE));
    assert_eq!(client.title.as_deref(), Some("editor"));
    assert!(client.tabs[Column(2)]);
    assert_eq!(client.colors()[1], Some(Rgb { r: 1, g: 2, b: 3 }));
    assert_eq!(client.cursor_style(), CursorStyle { shape: CursorShape::Beam, blinking: true });
    assert!(client.grid.cursor.input_needs_wrap);
    let mut live = StreamProcessor::default();
    for bytes in ["Z", "\x1b8q", "\x1b[?1049l\x1b[23tq"] {
        stream.feed(&mut host, &VoidListener, bytes.as_bytes());
        for byte in bytes.as_bytes().chunks(1) {
            live.feed(&mut client, &VoidListener, byte);
        }
        assert_eq!(wire(&host), wire(&client));
    }
    let wrapped = &client.inactive_grid[Line(1)][Column(0)];
    assert_eq!(wrapped.c, 'Z');
    assert_eq!(wrapped.fg, Color::Spec(Rgb { r: 1, g: 2, b: 3 }));
    assert!(wrapped.flags.contains(Flags::ITALIC));
    assert_eq!(wrapped.hyperlink().unwrap().id(), "doc");
    assert_eq!(client.inactive_grid[Line(0)][Column(0)].c, '─');
    assert!(client.mode.contains(TermMode::ORIGIN));
    assert_eq!(KeyboardModes::from(client.mode).bits(), 5);
    assert_eq!(client.title.as_deref(), Some("primary"));
    assert_eq!(client.grid[Line(1)][Column(2)].c, '─');
    assert!(client.grid[Line(1)][Column(2)].flags.contains(Flags::BOLD));
    assert_eq!(client.grid.display_offset(), 2);
    assert_eq!(client.grid.scrolled_out(), 3);
    assert_eq!(client.history_size(), 4);
    assert_eq!(client.line_to_string(Line(-4), Column(0)..Column(7), true), "界e\u{301}\n");
}

#[test]
fn open_unicode_cluster_continues_across_attach() {
    for (prefix, suffix) in [
        ("👨\u{200d}", "👩‍👧"),
        ("👨\u{200d}", "\x1b[31mX界"),
        ("❤", "\u{fe0f}"),
        ("e", "\u{301}"),
        ("\x1b[31me\u{301}", "\u{308}\x1b[0m界"),
        ("e\u{301}a\u{308}e\u{301}", "\u{327}界"),
        ("123456界", "\u{301}Z"),
        ("1234567", "界\u{301}"),
        ("1234567界\u{301}", "\u{327}Z"),
        ("\u{301}", "界"),
    ] {
        let mut host = Term::new(Config::default(), &TermSize::new(8, 2), VoidListener);
        let mut stream = StreamProcessor::default();
        stream.feed(&mut host, &VoidListener, prefix.as_bytes());
        let mut client = mirror(&host);
        stream.feed(&mut host, &VoidListener, suffix.as_bytes());
        let mut live = StreamProcessor::default();
        for byte in suffix.as_bytes().chunks(1) {
            live.feed(&mut client, &VoidListener, byte);
        }
        assert_eq!(client.grid[Line(0)], host.grid[Line(0)]);
        assert_eq!(client.grid[Line(1)], host.grid[Line(1)]);
        assert_eq!(client.grid.cursor, host.grid.cursor);
        assert_eq!(wire(&client), wire(&host));
    }
}

#[test]
fn stale_grapheme_hint_keeps_text_and_ends_consecutive_input() {
    for prefix in ["e\u{301}", "界\u{301}", "a\u{200d}"] {
        let mut host = Term::new(Config::default(), &TermSize::new(8, 2), VoidListener);
        let mut stream = StreamProcessor::default();
        stream.feed(&mut host, &VoidListener, prefix.as_bytes());
        let mut cp: Checkpoint = serde_json::from_slice(&wire(&host)).unwrap();
        cp.consecutive = true;
        let mut client = Term::new(Config::default(), &TermSize::new(2, 1), VoidListener);
        client.restore_checkpoint(cp).unwrap();
        assert_eq!(wire(&client), wire(&host));
        let suffix = b"\x1b[1;32m\xf0\x9fX\x1b[0m";
        stream.feed(&mut host, &VoidListener, suffix);
        let mut live = StreamProcessor::default();
        for byte in suffix.chunks(1) {
            live.feed(&mut client, &VoidListener, byte);
        }
        assert_eq!(wire(&client), wire(&host));
    }
}

#[test]
fn negotiated_mouse_reports_keep_the_hosts_generation() {
    let mut host = Term::new(Config::default(), &TermSize::new(8, 2), VoidListener);
    let mut stream = StreamProcessor::default();
    stream.feed(&mut host, &VoidListener, b"\x1b[?1002h\x1b[?1006h\x1b[?1002l\x1b[?1002h");
    let mut client = mirror(&host);
    let held = client.mouse_input_generation();
    assert_eq!(held, 4);
    assert_eq!(held, host.mouse_input_generation());
    assert!(client.mode.contains(TermMode::MOUSE_DRAG | TermMode::SGR_MOUSE));
    let reset = b"\x1b[?1002l\x1b[?1002h";
    stream.feed(&mut host, &VoidListener, reset);
    let mut live = StreamProcessor::default();
    for byte in reset.chunks(1) {
        live.feed(&mut client, &VoidListener, byte);
    }
    assert_ne!(held, host.mouse_input_generation());
    assert_eq!(client.mouse_input_generation(), host.mouse_input_generation());
}

#[test]
fn short_colored_rows_omit_padding_and_share_styles() {
    let mut host = Term::new(Config::default(), &TermSize::new(120, 5), VoidListener);
    let mut stream = StreamProcessor::default();
    stream.feed(&mut host, &VoidListener, b"\x1b[31m");
    stream.feed(&mut host, &VoidListener, "test界\r\n".repeat(1000).as_bytes());
    let mut offset = Some(0);
    while let Some(start) = offset {
        offset = host.compact_scrollback_batch(start);
    }
    assert!(wire(&host).len() < 24 * 1024);
    let client = mirror(&host);
    assert_eq!(client.history_size(), 996);
    assert_eq!(client.grid[Line(-996)], host.grid[Line(-996)]);
}

#[test]
fn competing_combining_styles_share_the_same_long_osc8_target() {
    let mut host = Term::new(Config::default(), &TermSize::new(120, 4), VoidListener);
    let mut stream = StreamProcessor::default();
    let url = format!("https://example.org/{}", "x".repeat(4096));
    let open = format!("\x1b]8;id=shared;{url}\x07");
    stream.feed(&mut host, &VoidListener, open.as_bytes());
    let line = format!("{}\r\n", "e\u{301}e\u{300}".repeat(50));
    for _ in 0..400 {
        stream.feed(&mut host, &VoidListener, line.as_bytes());
    }
    // With 40,000 copies, the URI alone exceeds the transport's 128 MiB.
    let snapshot = host.checkpoint();
    assert_eq!(snapshot.active.styles.len(), 2);
    assert!(serde_json::to_vec(&snapshot).unwrap().len() < 1024 * 1024);
    let restored = mirror(&host);
    for col in [0, 1, 98, 99] {
        let cell = &restored.grid[Line(-1)][Column(col)];
        assert_eq!(cell.hyperlink().unwrap().uri(), url);
        assert_eq!(cell.zerowidth(), Some(&[if col % 2 == 0 { '\u{301}' } else { '\u{300}' }][..]));
    }
}

#[test]
fn dense_ansi_history_json_budget() {
    let mut host = Term::new(Config::default(), &TermSize::new(200, 2), VoidListener);
    let mut stream = StreamProcessor::default();
    let mut line = String::new();
    // Twenty 10-column latency fields, four SGR styles per field.
    for n in 0..10_001 {
        line.clear();
        for key in [
            "dns", "tcp", "tls", "req", "api", "rpc", "sql", "get", "set", "map", "log", "net",
            "cpu", "mem", "rtt", "p50", "p90", "p95", "p99", "max",
        ] {
            write!(
                line,
                "\x1b[36m {key}\x1b[0m=\x1b[38;2;64;192;96m{:03}\x1b[38;5;245mms",
                n % 1000
            )
            .unwrap();
        }
        line.push_str("\r\n");
        stream.feed(&mut host, &VoidListener, line.as_bytes());
    }
    assert_eq!(host.history_size(), 10_000);
    let start = Instant::now();
    let cp = host.checkpoint();
    let captured = Instant::now();
    let bytes = serde_json::to_vec(&cp).unwrap();
    let encoded = Instant::now();
    assert!(cp.active.rows[..10_001].iter().all(|row| row.len() == 200));
    assert_eq!(cp.active.runs.len(), 80 * 10_001);
    assert_eq!(cp.active.styles.len(), 4);
    assert!(bytes.len() < 7 * 1024 * 1024, "{} bytes", bytes.len());
    drop(cp);
    let mut client = Term::new(Config::default(), &TermSize::new(2, 1), VoidListener);
    let start_decode = Instant::now();
    let cp = serde_json::from_slice(&bytes).unwrap();
    let decoded = Instant::now();
    client.restore_checkpoint(cp).unwrap();
    eprintln!(
        "10000x200 {}-{} debug_assertions={} bytes={} capture={:?} encode={:?} decode={:?} restore={:?}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        cfg!(debug_assertions),
        bytes.len(),
        captured - start,
        encoded - captured,
        decoded - start_decode,
        decoded.elapsed(),
    );
    assert_eq!(client.history_size(), 10_000);
    for line in -10_000..2 {
        assert_eq!(client.grid[Line(line)], host.grid[Line(line)]);
    }
}

#[test]
fn repeated_style_charges_combining_marks_for_every_cell() {
    let mut term = Term::new(Config::default(), &TermSize::new(4096, 1), VoidListener);
    let mut cp = term.checkpoint();
    cp.active.rows[0] = "e".repeat(4096);
    cp.active.runs.push((4096, 0));
    let mut style = Cell::default();
    for _ in 0..=MAX_CELLS / 4096 {
        style.push_zerowidth('\u{301}');
    }
    cp.active.styles.push(style);
    assert_eq!(term.restore_checkpoint(cp).unwrap_err().kind(), ErrorKind::InvalidData);
}

#[test]
fn restore_is_silent_and_invalid_state_is_atomic() {
    struct Silent;
    impl EventListener for Silent {
        fn send_event(&self, _: Event) {
            panic!("checkpoint emitted an event");
        }
    }
    let mut host = Term::new(Config::default(), &TermSize::new(8, 3), VoidListener);
    let mut stream = StreamProcessor::default();
    stream.feed(&mut host, &VoidListener, b"\x1b]2;title\x07\x1b[31mready");
    let mut client = Term::new(Config::default(), &TermSize::new(2, 1), Silent);
    let cp: Checkpoint = serde_json::from_slice(&wire(&host)).unwrap();
    client.restore_checkpoint(cp.clone()).unwrap();
    let corrupt: &[fn(&mut Checkpoint)] = &[
        |c| c.columns = 0,
        |c| c.lines = usize::MAX,
        |c| c.history = MAX_HISTORY + 1,
        |c| c.region.end = Line(4),
        |c| c.tabs.clear(),
        |c| c.style = Some((SHAPES.len(), false)),
        |c| c.colors.push((color::COUNT, Rgb::default())),
        |c| c.active.cursor.active = CHARSETS.len(),
        |c| c.active.offset = 1,
        |c| c.active.cursor.point.line = Line(-1),
        |c| c.inactive.saved.point.column = Column(8),
        |c| c.inactive.rows.push(String::new()),
        |c| {
            c.active.rows[0] = "too many columns".into();
            c.active.runs[0].0 = 16;
        },
        |c| c.active.runs[0].0 = 0,
        |c| c.active.runs[0].0 -= 1,
        |c| c.active.runs[0].0 += 1,
        |c| c.active.runs[0].0 = u32::MAX,
        |c| c.active.runs[0].1 = u32::MAX,
        |c| c.active.styles[0].c = 'x',
        |c| c.active.styles[0].flags.insert(Flags::WIDE_CHAR),
        |c| c.active.styles[0].push_zerowidth('\x1b'),
        |c| c.active.rows[0] = "\x1b[31m".into(),
        |c| c.active.rows[0] = "\0abcd".into(),
        |c| c.active.rows[0] = "a\0\0bc".into(),
        |c| c.inactive.runs.push((1, 0)),
    ];
    for mutate in corrupt {
        let mut bad = cp.clone();
        bad.title = None;
        bad.mouse_input_generation = 99;
        bad.active.rows[0] = "other".into();
        mutate(&mut bad);
        assert_eq!(client.restore_checkpoint(bad).unwrap_err().kind(), ErrorKind::InvalidData);
        assert_eq!(serde_json::to_vec(&client.checkpoint()).unwrap(), wire(&host));
    }
}

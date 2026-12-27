use super::*;
use pebrel_terminal::event::VoidListener;
use pebrel_terminal::event_loop::StreamProcessor;
use pebrel_terminal::term::{Config, test::TermSize};

fn scan(text: &str, cols: usize, rows: usize) -> (Term<VoidListener>, Repeats) {
    let mut term = Term::new(Config::default(), &TermSize::new(cols, rows), VoidListener);
    StreamProcessor::default().feed(&mut term, &VoidListener, text.as_bytes());
    let mut repeats = Repeats::default();
    repeats.update(&term, (term.grid().scrolled_out() + term.history_size()) as i64, cols - 8);
    (term, repeats)
}

#[test]
fn wrapped_log_crossing_history_keeps_the_original_first_record() {
    let text = (0..12).map(|n| format!("2026-12-23 20:38:35,{n:03} WARN DataNucleus.MetaData: Metadata has jdbc-type of null. Ignored\r\n")).collect::<String>();
    let (mut term, mut repeats) = scan(&text, 60, 8);
    let run = repeats.groups[0];
    assert_eq!((run.start, run.stride, run.count, run.end()), (0, 2, 12, 24));
    repeats.toggle(run.start);
    StreamProcessor::default().feed(&mut term, &VoidListener, text.as_bytes());
    repeats.update(&term, term.history_size() as i64, 52);
    assert_eq!(repeats.groups[0].count, 24);
    assert!(repeats.expanded(0));
    repeats.update(&term, term.history_size() as i64, 5);
    assert!(repeats.groups.is_empty(), "never cover the message");
}

#[test]
fn no_merging_across_structural_differences() {
    let original = "2026-12-23 20:38:35,391 WARN /path: job=7\r\n";
    for other in [
        "2026-12-23 20:38:35,391 WARN /path: job=8\r\n",
        "2026-12-23 20:38:35,391 INFO /path: job=7\r\n",
        "2026-12-23 20:38:35,391 WARN /path:  job=7\r\n",
        "2026-12-23 20:38:35,391 WARN /path: \x1b[31mjob=7\x1b[0m\r\n",
        "2026-12-23 20:38:35,391 WARN \x1b]8;;https://example.org\x07/path\x1b]8;;\x07: job=7\r\n",
        "\r\n",
    ] {
        let (_, repeats) =
            scan(&format!("{}{other}{}", original.repeat(3), original.repeat(3)), 80, 12);
        assert!(repeats.groups.is_empty(), "{other:?}");
    }
    for line in
        ["echo", "  at stack", "ERROR critical", "2026-12-23 27:11:01,000 WARN invalid", "INFO "]
    {
        assert!(scan(&format!("{line}\r\n").repeat(12), 80, 8).1.groups.is_empty());
    }
}

#[test]
fn live_replacement_and_incomplete_input_do_not_hide_a_changed_record() {
    let (mut term, mut repeats) = scan(&"WARN abc\r\n".repeat(4), 80, 10);
    assert_eq!(repeats.groups[0].count, 4);
    StreamProcessor::default().feed(&mut term, &VoidListener, b"\x1b[2;6HZ\x1b[5;1H");
    repeats.update(&term, 0, 72);
    assert!(repeats.groups.is_empty());
    let (_, repeats) = scan("WARN a\r\nWARN a\r\nWARN a\r\nWARN a", 80, 10);
    assert!(repeats.groups.is_empty());
}

#[test]
fn eviction_keeps_the_retained_part_of_a_run() {
    let mut term = Term::new(
        Config { scrolling_history: 5, ..Default::default() },
        &TermSize::new(80, 6),
        VoidListener,
    );
    let mut stream = StreamProcessor::default();
    let mut repeats = Repeats::default();
    stream.feed(&mut term, &VoidListener, &b"WARN x\r\n".repeat(10));
    repeats.update(&term, 5, 72);
    assert_eq!(repeats.groups[0].count, 10);
    repeats.toggle(0);
    stream.feed(&mut term, &VoidListener, b"WARN x\r\n");
    let floor = (term.grid().scrolled_out() + term.history_size()) as i64;
    assert_eq!(floor, 6);
    repeats.update(&term, floor, 72);
    assert_eq!((repeats.groups[0].start, repeats.groups[0].count), (1, 10));
    assert!(repeats.expanded(1));
}

#[test]
fn bursts_bound_the_size_of_the_retained_index_and_projected_span() {
    let wrapped = format!("WARN {}\r\n", "x".repeat(160)).repeat(100);
    assert!(scan(&wrapped, 80, 10).1.groups.is_empty());
    let (_, long) = scan(&"WARN same\r\n".repeat(1000), 80, 40);
    assert!(long.groups.is_empty(), "a truncated suffix is not the total");
    let text = (0..300).map(|n| format!("[INFO] job {n}\r\n").repeat(5)).collect::<String>();
    let (_, repeats) = scan(&text, 100, 40);
    assert!(!repeats.groups.is_empty());
    assert!(repeats.groups.len() <= MAX_GROUPS);
    assert!(
        repeats.groups.iter().map(|run| run.end() - run.start - run.stride).sum::<i64>() <= 256
    );
}

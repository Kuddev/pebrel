use crate::event::VoidListener;
use crate::event_loop::StreamProcessor;
use crate::grid::{Dimensions, Row};
use crate::index::Line;
use crate::term::{Config, Term, test::TermSize};

fn assert_parity(dense: &Term<VoidListener>, hosted: &Term<VoidListener>, case: &str) {
    let expected = dense.grid();
    let actual = hosted.grid();
    assert_eq!(actual.cursor, expected.cursor, "{case}");
    assert_eq!(actual.history_size(), expected.history_size(), "{case}");
    assert_eq!(actual.scrolled_out(), expected.scrolled_out(), "{case}");

    // Indexed cell reads would thaw the very history the next scroll should recycle.
    let mut scratch = Row::default();
    for line in expected.topmost_line().0..=expected.bottommost_line().0 {
        let row = actual[Line(line)].for_text(&mut scratch);
        assert_eq!(row, &expected[Line(line)], "{case}, line {line}");
    }
    #[cfg(feature = "serde")]
    assert_eq!(
        serde_json::to_string(&hosted.checkpoint()).unwrap(),
        serde_json::to_string(&dense.checkpoint()).unwrap(),
        "{case}"
    );
}

fn burst(seed: u32, columns: usize, lines: usize) -> String {
    let bg = 16 + seed % 216;
    let end = lines - 1;
    let count = 1 + (seed >> 8) as usize % end;
    let job = (seed >> 16) % 100;
    match seed >> 29 {
        0..=2 => format!("\x1b[r\x1b[{lines};1H\x1b[48;5;{bg}mjob {job}\r\nok\r\n\x1b[0m"),
        3 => format!("\x1b[r\x1b[{lines};{columns}H界e\u{301}\r\n"),
        // Scroll above a fixed status line, sometimes by more than the history limit.
        4 => format!("\x1b[{lines};1H\x1b[44m\x1b[2K{job}%\x1b[1;{end}r\x1b[{count}S"),
        5 => format!("\x1b[2;{end}r\x1b[{end};1H\x1b[42m编译\r\n\x1b[0m"),
        6 => format!("\x1b[2;{lines}r\x1b[0m\x1b[{count}T\x1b[2;1Hlog {job}"),
        _ => format!("\x1b[r\x1b[48;5;{bg}m\x1b[{count}S\x1b[0m"),
    }
}

#[test]
fn hosted_scrollback_matches_dense_through_seeded_vt_bursts_and_reflow() {
    for history in [1, 2, 5] {
        let config = Config { scrolling_history: history, ..Default::default() };
        let size = TermSize::new(48, 6);
        let mut dense = Term::new(config.clone(), &size, VoidListener);
        let mut hosted = Term::new(config, &size, VoidListener);
        hosted.enable_scrollback_compaction();
        let mut ordinary = StreamProcessor::default();
        let mut compact = StreamProcessor::default();
        let mut seed = 0x5eed_1234_u32;

        for (width, height) in [(9, 4), (36, 7), (5, 5), (64, 6), (17, 4)] {
            for step in 0..48 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let input = burst(seed, dense.columns(), dense.screen_lines());
                for chunk in input.as_bytes().chunks(1 + (seed as usize % 11)) {
                    ordinary.feed(&mut dense, &VoidListener, chunk);
                    compact.feed(&mut hosted, &VoidListener, chunk);
                }
                let case = format!("history {history}, step {step}, seed {seed:#x}, {input:?}");
                assert_parity(&dense, &hosted, &case);
            }
            assert_eq!(dense.history_size(), history);
            dense.resize(TermSize::new(width, height));
            hosted.resize(TermSize::new(width, height));
            let case = format!("history {history}, resize to {width}x{height}");
            assert_parity(&dense, &hosted, &case);
        }
    }
}

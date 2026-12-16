//! Replay the terminal features required by Codex message surfaces and stars.
//! Fixture colors follow codex rust-v0.154.0 tui/src/style.rs and
//! bottom_pane/chat_composer/sparkle.rs; this does not emulate a live Codex session.

use pebrel_terminal::event::VoidListener;
use pebrel_terminal::render::{RenderSnapshot, SnapshotConfig};
use pebrel_terminal::term::color::Colors;
use pebrel_terminal::term::test::TermSize;
use pebrel_terminal::term::{Config, Term};
use pebrel_terminal::vte::ansi::{self, Color, NamedColor, Rgb};

use super::{Palette, resolve_app_colors_into, rgb_from_rgba};
use crate::display::terminal_color::TerminalColorResolver;
use crate::gpui_shell::terminal::colors::from_ansi_rgb;
use crate::gpui_shell::theme::ResolvedTheme;

fn palette(name: pebrel_settings::ThemeName) -> Palette {
    let resolved = ResolvedTheme::builtin(name, None);
    let color = |[r, g, b]: [u8; 3]| from_ansi_rgb(Rgb { r, g, b });
    Palette {
        background: color(resolved.terminal_background()),
        foreground: color(resolved.terminal_foreground()),
        ..Palette::default()
    }
}

#[test]
fn application_cursor_remains_visible_on_dark_light_and_custom_surfaces() {
    use crate::display::color::Rgb;
    use crate::display::content::application_cursor_color;

    let anchor = Rgb::new(124, 90, 196);
    for name in pebrel_settings::ThemeName::BUILTIN {
        let theme = palette(name);
        let background = rgb_from_rgba(theme.background);
        let foreground = rgb_from_rgba(theme.foreground);
        let cursor = application_cursor_color(anchor, foreground, background, !theme.is_dark());
        assert!(cursor.contrast(*background) >= 3.0, "{name:?}: {cursor:?}");
    }
    // The report's grey surface and an intentionally low-contrast custom theme.
    for background in [Rgb::new(78, 83, 92), Rgb::new(128, 128, 128)] {
        let cursor = application_cursor_color(anchor, background, background, false);
        assert!(cursor.contrast(*background) >= 3.0, "{background:?}: {cursor:?}");
    }
}

#[test]
fn application_cursor_corrects_a_faint_blend_and_keeps_visible_colors() {
    use crate::display::color::Rgb;
    use crate::display::content::{application_cursor_color, composite_overlay};
    use crate::display::terminal_color::ensure_contrast;
    use crate::display::ui::tokens::terminal_feedback::{
        APPLICATION_CURSOR_MIN_CONTRAST, BLOCK_CURSOR_ALPHA_DARK,
    };

    let anchor = Rgb::new(255, 255, 255);
    let background = Rgb::new(0, 0, 0);
    let (faint, _) = composite_overlay(anchor, BLOCK_CURSOR_ALPHA_DARK, background, 1.0);
    assert!(faint.contrast(*background) < APPLICATION_CURSOR_MIN_CONTRAST);
    let corrected = application_cursor_color(anchor, anchor, background, false);
    assert!(corrected.contrast(*background) >= APPLICATION_CURSOR_MIN_CONTRAST);
    assert_ne!(corrected, anchor);

    let (visible, _) = composite_overlay(anchor, 0.5, background, 1.0);
    assert!(visible.contrast(*background) >= APPLICATION_CURSOR_MIN_CONTRAST);
    assert_eq!(
        ensure_contrast(visible, background, anchor, background, APPLICATION_CURSOR_MIN_CONTRAST),
        visible
    );
}

fn capture(palette: &Palette) -> (RenderSnapshot, Rgb) {
    let bg = palette.query_reply(NamedColor::Background as usize, &Colors::default());
    let fg = palette.query_reply(NamedColor::Foreground as usize, &Colors::default());
    let (top, alpha) = if palette.is_dark() { (255.0, 0.12) } else { (0.0, 0.04) };
    let blend = |channel: u8| (channel as f32 * (1.0 - alpha) + top * alpha).round() as u8;
    let user = Rgb { r: blend(bg.r), g: blend(bg.g), b: blend(bg.b) };
    let bytes = format!(
        "\x1b[48;2;{};{};{}m\x1b[38;2;{};{};{}m用户 message\x1b[K\r\n⠁⠂⠄⠈⠐⠠⡀⢀\x1b[K\r\n\x1b[0mAI reply",
        user.r, user.g, user.b, fg.r, fg.g, fg.b,
    );
    let mut term = Term::new(Config::default(), &TermSize::new(40, 4), VoidListener);
    let mut parser: ansi::Processor = ansi::Processor::new();
    parser.advance(&mut term, bytes.as_bytes());
    (RenderSnapshot::capture(&term, &SnapshotConfig { rows: 4, cols: 40 }), user)
}

#[test]
fn every_builtin_theme_keeps_message_surfaces_and_braille_stars() {
    for name in pebrel_settings::ThemeName::BUILTIN {
        let palette = palette(name);
        let (mut snapshot, user) = capture(&palette);
        assert_ne!(from_ansi_rgb(user), palette.background, "{name:?}");
        let star_colors: Vec<_> = snapshot
            .box_glyphs
            .iter()
            .filter(|glyph| glyph.row == 1)
            .map(|glyph| glyph.fg)
            .collect();
        let mut resolver = TerminalColorResolver::default();
        resolve_app_colors_into(&mut snapshot, &palette, &Colors::default(), &mut resolver);
        for row in [0, 1] {
            let run = snapshot.bg_runs.iter().find(|run| run.row == row).unwrap();
            assert_eq!((run.start, run.end, run.color), (0, 40, Color::Spec(user)), "{name:?}");
        }
        assert!(
            snapshot.bg_runs.iter().all(|run| run.row != 2),
            "{name:?}: AI reply acquired a message background"
        );
        let stars: String = snapshot
            .box_glyphs
            .iter()
            .filter(|glyph| glyph.row == 1)
            .map(|glyph| glyph.ch)
            .collect();
        assert_eq!(stars, "⠁⠂⠄⠈⠐⠠⡀⢀");
        let after: Vec<_> = snapshot
            .box_glyphs
            .iter()
            .filter(|glyph| glyph.row == 1)
            .map(|glyph| glyph.fg)
            .collect();
        assert_eq!(star_colors, after, "{name:?}: star colors were changed");
    }
}

#[test]
fn message_background_remains_distinct_after_every_builtin_theme_switch() {
    for from in pebrel_settings::ThemeName::BUILTIN {
        for to in pebrel_settings::ThemeName::BUILTIN {
            let original = palette(from);
            let next = palette(to);
            let (mut snapshot, _) = capture(&original);
            let mut resolver = TerminalColorResolver::default();
            resolver
                .theme_changed(rgb_from_rgba(original.background), rgb_from_rgba(next.background));
            resolve_app_colors_into(&mut snapshot, &next, &Colors::default(), &mut resolver);
            let user = snapshot.bg_runs.iter().find(|run| run.row == 0).unwrap();
            let background = next.resolve(user.color, &Colors::default(), false);
            assert_ne!(background, next.background, "{from:?} -> {to:?}");
            assert!(snapshot.bg_runs.iter().all(|run| run.row != 2));
        }
    }
}

#[test]
fn sgr_dim_uses_the_palette_dim_slots() {
    let palette = Palette::default();
    let none = Colors::default();
    let dim = |color| palette.resolve_styled(color, &none, false, true);
    assert_eq!(dim(Color::Named(NamedColor::Foreground)), palette.dim_foreground);
    assert_eq!(dim(Color::Named(NamedColor::Red)), palette.dim[1]);
    assert_eq!(dim(Color::Named(NamedColor::BrightRed)), palette.ansi[1]);
    assert_eq!(dim(Color::Indexed(3)), palette.dim[3]);
    assert_eq!(dim(Color::Indexed(11)), palette.ansi[3]);
    let spec = Rgb { r: 200, g: 100, b: 50 };
    assert_eq!(dim(Color::Spec(spec)), Palette::dim_of(from_ansi_rgb(spec)));
    assert_eq!(
        dim(Color::Indexed(196)),
        Palette::dim_of(palette.resolve(Color::Indexed(196), &none, false))
    );
    assert_eq!(
        palette.resolve_styled(Color::Named(NamedColor::Foreground), &none, true, true),
        palette.dim_foreground
    );
    assert_eq!(palette.resolve_styled(Color::Indexed(1), &none, true, true), palette.dim[1]);
    for color in [Color::Named(NamedColor::Red), Color::Indexed(3), Color::Spec(spec)] {
        assert_eq!(
            palette.resolve_styled(color, &none, true, false),
            palette.resolve(color, &none, true)
        );
    }

    let mut overrides = Colors::default();
    let red = Rgb { r: 250, g: 0, b: 0 };
    overrides[NamedColor::Red] = Some(red);
    for color in [Color::Named(NamedColor::Red), Color::Indexed(1)] {
        assert_eq!(
            palette.resolve_styled(color, &overrides, false, true),
            Palette::dim_of(from_ansi_rgb(red))
        );
    }
    let dim_red = Rgb { r: 90, g: 0, b: 0 };
    overrides[NamedColor::DimRed] = Some(dim_red);
    for color in [Color::Named(NamedColor::Red), Color::Indexed(1)] {
        assert_eq!(palette.resolve_styled(color, &overrides, false, true), from_ansi_rgb(dim_red));
    }
}

#[test]
fn dim_follows_the_original_foreground_under_inverse() {
    let palette = Palette::default();
    let none = Colors::default();
    let mut term = Term::new(Config::default(), &TermSize::new(8, 1), VoidListener);
    let mut parser: ansi::Processor = ansi::Processor::new();
    parser.advance(&mut term, b"\x1b[38;2;255;255;255;48;2;30;40;50;2;7mX");
    let mut snapshot = RenderSnapshot::capture(&term, &SnapshotConfig { rows: 1, cols: 8 });
    let mut resolver = TerminalColorResolver::default();
    resolve_app_colors_into(&mut snapshot, &palette, &none, &mut resolver);

    let cell = &snapshot.segments[0].cells[0];
    let fg = rgb_from_rgba(palette.resolve_styled(cell.fg, &none, cell.bold, cell.dim));
    let run = snapshot.bg_runs.iter().find(|run| run.row == 0 && run.start == 0).unwrap();
    let bg = rgb_from_rgba(palette.resolve_styled(run.color, &none, false, run.dim));
    let rgb = crate::display::color::Rgb::new;
    assert_eq!((fg, bg), (rgb(30, 40, 50), rgb(168, 168, 168)));
}

#[test]
fn dim_text_stays_distinct_after_contrast_adjustment_without_dimming_twice() {
    let nord = palette(pebrel_settings::ThemeName::Nord);
    let nord = Palette { dim_foreground: Palette::dim_of(nord.foreground), ..nord };
    let none = Colors::default();
    let mut term = Term::new(Config::default(), &TermSize::new(40, 2), VoidListener);
    let mut parser: ansi::Processor = ansi::Processor::new();
    parser.advance(&mut term, b"typed \x1b[2mthinking\x1b[0m");
    let mut snapshot = RenderSnapshot::capture(&term, &SnapshotConfig { rows: 2, cols: 40 });
    let mut resolver = TerminalColorResolver::default();
    resolve_app_colors_into(&mut snapshot, &nord, &none, &mut resolver);

    let painted = |col: u16| {
        let cell = snapshot
            .segments
            .iter()
            .flat_map(|segment| segment.cells.iter())
            .find(|cell| cell.col == col)
            .unwrap();
        rgb_from_rgba(nord.resolve_styled(cell.fg, &none, cell.bold, cell.dim))
    };
    let expected = TerminalColorResolver::default().resolve_foreground(
        rgb_from_rgba(nord.dim_foreground),
        rgb_from_rgba(nord.background),
        true,
        rgb_from_rgba(nord.foreground),
        rgb_from_rgba(nord.background),
    );
    let (typed, thinking) = (painted(0), painted(6));
    assert_eq!(thinking, expected);
    assert_eq!(typed, rgb_from_rgba(nord.foreground));
    let sum =
        |rgb: crate::display::color::Rgb| u16::from(rgb.r) + u16::from(rgb.g) + u16::from(rgb.b);
    assert!(sum(thinking) < sum(typed), "dim text must stay darker than typed text");
}

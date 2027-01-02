//! GPUI 壳的 OSC 8 / 正则 hint 接线：虚线下划线、悬停预览、平台修饰键+点击打开。
//!
//! 匹配和本地路径复用 `display::hint` + `file_uri`；默认 URI 交给平台打开器，
//! 自定义命令交给 `daemon`。这里负责视口坐标、GPUI 修饰键和打开入口。

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{App, ClipboardItem, Window};
use pebrel_terminal::event::EventListener;
use pebrel_terminal::grid::Dimensions as _;
use pebrel_terminal::index::Point;
use pebrel_terminal::term::cell::Flags;
use pebrel_terminal::term::{Term, point_to_viewport_from};
use pebrel_terminal::vte::ansi::Color;
use unicode_width::UnicodeWidthChar;
use winit::keyboard::ModifiersState;

use crate::config::UiConfig;
use crate::config::ui_config::{HintAction, HintInternalAction, Program, default_hint_command};
use crate::display::hint::{self, HintMatch};
use crate::i18n::{Message, UiLanguage};
use crate::platform::Platform;

pub(super) fn link_modifier(mods: &gpui::Modifiers) -> bool {
    match Platform::current() {
        Platform::MacOS => mods.platform,
        Platform::Windows | Platform::Linux => mods.control,
    }
}

/// 悬停目标：旧壳 `highlighted_hint` + 已经解码好的预览文案。
#[derive(Clone)]
pub(super) struct LinkHover {
    pub hint: HintMatch,
    pub preview: String,
    pub local_candidate: Option<(String, usize)>,
    pub anchor_row: u16,
    pub anchor_col: u16,
}

pub(super) fn hint_config() -> Arc<UiConfig> {
    Arc::new(UiConfig::default())
}

pub(super) fn winit_mouse_mods(mods: &gpui::Modifiers) -> ModifiersState {
    let mut state = ModifiersState::empty();
    if mods.shift {
        state |= ModifiersState::SHIFT;
    }
    if mods.control {
        state |= ModifiersState::CONTROL;
    }
    if mods.alt {
        state |= ModifiersState::ALT;
    }
    if mods.platform {
        state |= ModifiersState::SUPER;
    }
    state
}

/// 可见可点范围（OSC 8 + 正则 URL）映射到当前视口格子，供虚线下划线使用。
pub(super) struct LinkCell {
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
    pub dim: bool,
    pub bg_dim: bool,
}

pub(super) type LinkCells = HashMap<(u16, u16), LinkCell>;

pub(super) fn dashed_cells<T: EventListener>(
    term: &Term<T>,
    config: &UiConfig,
    rows: usize,
    cols: usize,
) -> LinkCells {
    dashed_cells_where(term, config, rows, cols, |_| true)
}

pub(super) fn dashed_cells_where<T: EventListener>(
    term: &Term<T>,
    config: &UiConfig,
    rows: usize,
    cols: usize,
    include_row: impl Fn(usize) -> bool,
) -> LinkCells {
    let matches = hint::visible_clickable_matches(term, config);
    let hyperlinks = config.hints.enabled.iter().any(|hint| {
        hint.content.hyperlinks && hint.mouse.as_ref().is_some_and(|mouse| mouse.enabled)
    });
    if matches.is_empty() && !hyperlinks || rows == 0 || cols == 0 {
        return HashMap::new();
    }
    let origin = term.viewport_origin_for(rows);
    let mut cells = HashMap::new();
    let mut next_match = 0;
    // 先跳过被富文本遮住的整行，避免 hover 重绘逐格过滤；链接匹配仍保留完整原文上下文。
    let visible_rows = (0..rows)
        .take_while(|&row| origin + row <= term.bottommost_line())
        .filter(|&row| include_row(row));
    for indexed in visible_rows.flat_map(|row| term.grid().display_iter_from(origin + row, 1, cols))
    {
        let Some(vp) = point_to_viewport_from(origin, indexed.point) else { continue };
        if indexed.flags.intersects(Flags::HIDDEN | Flags::LEADING_WIDE_CHAR_SPACER) {
            continue;
        }
        // 匹配范围已排序合并，单向推进，避免每个格子再遍历全部文件链接。
        while matches.get(next_match).is_some_and(|bounds| *bounds.end() < indexed.point) {
            next_match += 1;
        }
        if !(hyperlinks && indexed.hyperlink().is_some())
            && !matches.get(next_match).is_some_and(|bounds| bounds.contains(&indexed.point))
        {
            continue;
        }
        if vp.line < rows && vp.column.0 < cols {
            let (mut fg, mut bg) = (indexed.fg, indexed.bg);
            let (mut dim, mut bg_dim) = (indexed.flags.contains(Flags::DIM), false);
            if indexed.flags.contains(Flags::INVERSE) {
                std::mem::swap(&mut fg, &mut bg);
                std::mem::swap(&mut dim, &mut bg_dim);
            }
            cells.insert(
                (vp.line as u16, vp.column.0 as u16),
                LinkCell { fg, bg, bold: indexed.flags.contains(Flags::BOLD), dim, bg_dim },
            );
        }
    }
    cells
}

pub(super) fn highlighted_at<T: EventListener>(
    term: &Term<T>,
    config: &UiConfig,
    point: Point,
    mods: &gpui::Modifiers,
) -> Option<HintMatch> {
    hint::highlighted_at_with_mouse_override(
        term,
        config,
        point,
        winit_mouse_mods(mods),
        link_modifier(mods),
    )
}

pub(super) fn hover_from_hint<T: EventListener>(
    term: &Term<T>,
    hint: HintMatch,
    rows: usize,
    cols: usize,
    language: UiLanguage,
) -> Option<LinkHover> {
    let raw = hint
        .effective_hyperlink_uri()
        .map(str::to_owned)
        .or_else(|| hint.text(term).map(|text| text.into_owned()))?;
    let uri = crate::file_uri::extract_link_target(&raw);
    let origin = term.viewport_origin_for(rows);
    let start = *hint.bounds().start();
    let vp =
        point_to_viewport_from(origin, start).filter(|vp| vp.line < rows && vp.column.0 < cols);
    let (anchor_row, anchor_col) =
        vp.map(|vp| (vp.line as u16, vp.column.0 as u16)).unwrap_or((0, 0));
    let local_candidate = (hint.hyperlink().is_none()
        && hint.action() == &HintAction::Command(default_hint_command()))
        .then(|| crate::file_uri::local_annotation_start(&raw))
        .flatten()
        .map(|start| (raw.clone(), start));
    let preview = link_preview(uri, cols, language);
    Some(LinkHover { hint, preview, anchor_row, anchor_col, local_candidate })
}

pub(super) fn link_preview(uri: &str, cols: usize, language: UiLanguage) -> String {
    let gesture = language.text(match Platform::current() {
        Platform::MacOS => Message::CommonLinkCommandClick,
        Platform::Windows | Platform::Linux => Message::CommonLinkCtrlClick,
    });
    let width = |s: &str| -> usize { s.chars().map(|c| c.width().unwrap_or(0)).sum() };
    let target = crate::display::strip_file_scheme(uri);
    let budget = cols.saturating_sub(width(gesture) + width(" · ") + 1);
    let target = crate::display::fit_tail(&target, budget);
    format!("{target} · {gesture}")
}

pub(super) fn open_hint_match(
    hint: &HintMatch,
    text: &str,
    repaired_uri: Option<&str>,
    cwd: Option<&std::path::Path>,
    wsl_distro: Option<&str>,
    window: &mut Window,
    cx: &mut App,
) {
    let target = (hint.hyperlink().is_none()
        && hint.action() == &HintAction::Command(default_hint_command()))
        .then(|| wsl_absolute_target(text, wsl_distro))
        .flatten();
    let text = target.as_deref().unwrap_or(text);
    dispatch_hint_action(
        hint.action(),
        hint.hyperlink().is_some(),
        text,
        repaired_uri,
        cwd,
        window,
        cx,
    );
}

/// `wsl_distro` is the pane's spawn-time snapshot, so bare `wsl` and a WSL
/// default shell resolve prompt paths in the distribution they actually run.
fn wsl_absolute_target(text: &str, wsl_distro: Option<&str>) -> Option<String> {
    if !text.starts_with('/') || text.starts_with("//") {
        return None;
    }
    let distro = wsl_distro?;
    Some(crate::shell_detect::wsl_unc_path(distro, text).to_string_lossy().into_owned())
}

/// Base for relative link targets. A WSL pane's guest cwd maps into its
/// distribution like an absolute prompt path; the opener resolves it off the UI
/// thread. Only other panes fall back to the host-visible cwd, since Windows
/// would resolve a guest `/home/x` against the current drive.
pub(super) fn link_base_directory(
    cwd: &str,
    wsl_distro: Option<&str>,
    host_cwd: impl FnOnce() -> Option<std::path::PathBuf>,
) -> Option<std::path::PathBuf> {
    match (wsl_distro, crate::shell_detect::wsl_guest_cwd(cwd)) {
        (Some(distro), Some(guest)) => Some(crate::shell_detect::wsl_unc_path(distro, guest)),
        _ => host_cwd(),
    }
}

#[cfg(test)]
mod path_tests {
    use super::*;

    #[test]
    fn absolute_prompt_paths_use_the_owning_wsl_distribution() {
        let distro = Some("Debian");
        assert_eq!(
            wsl_absolute_target("/mnt/d/project", distro).as_deref(),
            Some(r"\\wsl.localhost\Debian\mnt\d\project")
        );
        assert!(wsl_absolute_target("//example.com/file", distro).is_none());
        assert!(wsl_absolute_target("https://example.com", distro).is_none());
        // SSH and host panes have no WSL snapshot.
        assert!(wsl_absolute_target("/home/user", None).is_none());
    }

    #[test]
    fn relative_prompt_paths_resolve_in_the_guest_cwd() {
        let host = || Some(std::path::PathBuf::from(r"D:\host"));
        assert_eq!(
            link_base_directory("/home/dev/app", Some("Debian"), || panic!("no host probe")),
            Some(std::path::PathBuf::from(r"\\wsl.localhost\Debian\home\dev\app"))
        );
        // A host-form cwd (before the first guest report) and host panes keep the host path.
        assert_eq!(link_base_directory(r"D:\host", Some("Debian"), host), host());
        assert_eq!(link_base_directory("/home/dev", None, host), host());
    }

    #[test]
    fn only_bare_default_file_hints_request_annotation_lookup() {
        use pebrel_terminal::event::VoidListener;
        use pebrel_terminal::index::{Column, Line};
        use pebrel_terminal::term::{Config, test::TermSize};
        use pebrel_terminal::vte::ansi::{Processor, StdSyncHandler};

        let base = "file:///D:/目录/清单.md";
        for (stream, expected) in [
            (format!("{base}（121 行）"), Some(base.len())),
            (format!("{base}【说明】"), Some(base.len())),
            (format!("\x1b]8;;{base}【说明】\x1b\\file\x1b]8;;\x1b\\"), None),
            ("https://example.org/a【说明】".into(), None),
        ] {
            let mut term = Term::new(Config::default(), &TermSize::new(120, 4), VoidListener);
            Processor::<StdSyncHandler>::default().advance(&mut term, stream.as_bytes());
            let mods = gpui::Modifiers { control: true, ..Default::default() };
            let hint =
                highlighted_at(&term, &UiConfig::default(), Point::new(Line(0), Column(2)), &mods)
                    .unwrap();
            let hover = hover_from_hint(&term, hint, 4, 120, UiLanguage::ZhCn).unwrap();
            assert_eq!(hover.local_candidate.map(|(_, start)| start), expected, "{stream}");
        }
    }

    #[test]
    fn hover_preview_repairs_c1_truncated_local_osc8_hyperlink() {
        use pebrel_terminal::event::VoidListener;
        use pebrel_terminal::index::Column;
        use pebrel_terminal::index::Line;
        use pebrel_terminal::term::{Config, test::TermSize};
        use pebrel_terminal::vte::ansi::{Processor, StdSyncHandler};

        let mut term = Term::new(Config::default(), &TermSize::new(120, 4), VoidListener);
        let stream = concat!(
            "\x1b]8;;file:///D:/workspace/demo/output/03_示例清单现\u{FFFD}\x1b\\",
            "条目_42行_测试样本_v2.xlsx.cache/output/03_示例清单现有条目_42行_测试样本_v2.xlsx",
            "\x1b]8;;\x1b\\"
        );
        Processor::<StdSyncHandler>::default().advance(&mut term, stream.as_bytes());
        let mods = gpui::Modifiers { control: true, ..Default::default() };
        let hint =
            highlighted_at(&term, &UiConfig::default(), Point::new(Line(0), Column(2)), &mods)
                .unwrap();
        let hover = hover_from_hint(&term, hint, 4, 120, UiLanguage::ZhCn).unwrap();
        assert!(
            hover.preview.starts_with(
                "D:/workspace/demo/output/03_示例清单现有条目_42行_测试样本_v2.xlsx · "
            ),
            "unexpected preview: {}",
            hover.preview
        );
        assert!(!hover.preview.contains('\u{FFFD}'));
    }

    #[test]
    fn default_web_hint_reaches_the_native_handler_with_its_complete_query() {
        use pebrel_terminal::event::VoidListener;
        use pebrel_terminal::index::{Column, Line};
        use pebrel_terminal::term::{Config, test::TermSize};
        use pebrel_terminal::vte::ansi::{Processor, StdSyncHandler};

        let uri = "https://example.invalid/a?x=1&y=2";
        for hyperlink in [false, true] {
            let stream = if hyperlink {
                format!("\x1b]8;;{uri}\x1b\\sign in\x1b]8;;\x1b\\")
            } else {
                uri.to_owned()
            };
            let mut term = Term::new(Config::default(), &TermSize::new(120, 4), VoidListener);
            Processor::<StdSyncHandler>::default().advance(&mut term, stream.as_bytes());
            let mods = match Platform::current() {
                Platform::MacOS => gpui::Modifiers { platform: true, ..Default::default() },
                _ => gpui::Modifiers { control: true, ..Default::default() },
            };
            let hint =
                highlighted_at(&term, &UiConfig::default(), Point::new(Line(0), Column(2)), &mods)
                    .unwrap();
            let text = hint.text(&term).unwrap();
            let opened = crate::platform::uri::test_support::capture(|| {
                assert_eq!(
                    resolve_hint_command(
                        &default_hint_command(),
                        hyperlink,
                        &text,
                        None,
                        None,
                        UiLanguage::EnUs
                    ),
                    Ok(None)
                );
            });
            assert_eq!(opened, [uri], "hyperlink={hyperlink}");
        }
    }

    #[test]
    fn custom_web_hint_commands_keep_the_url_as_one_original_argument() {
        let uri = "https://example.invalid/a?x=1&y=2";
        let command =
            Program::WithArgs { program: "custom-browser".into(), args: vec!["--private".into()] };
        assert_eq!(
            resolve_hint_command(&command, false, uri, None, None, UiLanguage::EnUs),
            Ok(Some(vec!["--private".into(), uri.into()]))
        );
    }

    #[test]
    fn custom_hint_commands_receive_original_corrupted_osc8_uri() {
        let custom =
            Program::WithArgs { program: "custom-link-handler".into(), args: vec!["--raw".into()] };
        let raw = "file:///D:/workspace/demo/output/03_示例清单现\u{FFFD}";
        let repaired = "file:///D:/workspace/demo/output/03_示例清单现有条目_42行_测试样本_v2.xlsx";
        assert_eq!(
            resolve_hint_command(&custom, true, raw, Some(repaired), None, UiLanguage::ZhCn),
            Ok(Some(vec!["--raw".to_owned(), raw.to_owned()]))
        );
    }
}

fn resolve_hint_command(
    command: &Program,
    hyperlink: bool,
    text: &str,
    repaired_uri: Option<&str>,
    cwd: Option<&std::path::Path>,
    language: UiLanguage,
) -> Result<Option<Vec<String>>, String> {
    let target = if *command == default_hint_command() {
        let local_result = if hyperlink {
            crate::file_uri::try_open_osc8_local_link_with_cwd(text, repaired_uri, cwd)
        } else {
            crate::file_uri::try_open_local_link_with_cwd(text, cwd)
        };
        if let Some(result) = local_result {
            return result.map(|()| None).map_err(|error| error.localized_message(language));
        }
        let target = crate::file_uri::extract_link_target(text);
        if !hyperlink && !crate::file_uri::is_web_or_protocol_uri(target) {
            return Err(language
                .format(crate::i18n::Message::CommonLinkUnrecognized, &[("target", target)]));
        }
        crate::platform::uri::open(target).map_err(|error| {
            language.format(Message::CommonLinkOpenUrlFailed, &[("error", &error.to_string())])
        })?;
        return Ok(None);
    } else {
        text
    };
    let mut args = command.args().to_vec();
    args.push(target.to_owned());
    Ok(Some(args))
}

fn dispatch_hint_action(
    action: &HintAction,
    hyperlink: bool,
    text: &str,
    repaired_uri: Option<&str>,
    cwd: Option<&std::path::Path>,
    window: &mut Window,
    cx: &mut App,
) {
    // Internal actions operate on the original match, without filesystem work.
    let command = match action {
        HintAction::Action(HintInternalAction::Copy) => {
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
            return;
        },
        HintAction::Action(_) => return,
        HintAction::Command(command) => command.clone(),
    };
    let text = text.to_owned();
    let repaired_uri = (command == default_hint_command() && hyperlink)
        .then(|| repaired_uri.map(str::to_owned))
        .flatten();
    let cwd = cwd.map(std::path::Path::to_path_buf);
    let language = crate::gpui_shell::config::ui_language(cx);
    let task = cx.background_executor().spawn(async move {
        let Some(args) = resolve_hint_command(
            &command,
            hyperlink,
            &text,
            repaired_uri.as_deref(),
            cwd.as_deref(),
            language,
        )?
        else {
            return Ok(());
        };
        crate::daemon::spawn_detached(command.program(), &args).map_err(|error| {
            language.format(
                crate::i18n::Message::CommonLinkOpenUrlFailed,
                &[("error", &error.to_string())],
            )
        })
    });
    window
        .spawn(cx, async move |cx| {
            if let Err(message) = task.await {
                let _ = cx.update(|window, cx| {
                    crate::gpui_shell::toast::toast(
                        window,
                        cx,
                        crate::display::ToastKind::Warning,
                        message,
                    );
                });
            }
        })
        .detach();
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests {
    use super::*;
    use gpui::{Context, IntoElement, Render, TestAppContext};

    struct Surface;
    impl Render for Surface {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            gpui::div()
        }
    }

    #[gpui::test]
    fn copying_local_markdown_and_custom_matches_never_opens_them(cx: &mut TestAppContext) {
        let (_, window) = cx.add_window_view(|_, _| Surface);
        for text in [
            "[notes](./missing notes.md)",
            "file:///C:/missing-copy-test.md",
            r"\\server\share\copy-only.md",
            "custom match without a URL",
            "[site](https://example.com)",
        ] {
            window.update(|window, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string("before".into()));
                dispatch_hint_action(
                    &HintAction::Action(HintInternalAction::Copy),
                    false,
                    text,
                    None,
                    None,
                    window,
                    cx,
                );
                assert_eq!(
                    cx.read_from_clipboard().and_then(|item| item.text()).as_deref(),
                    Some(text)
                );
            });
        }
        cx.run_until_parked();
    }

    #[gpui::test]
    fn copying_corrupted_osc8_hyperlink_preserves_original_raw_uri(cx: &mut TestAppContext) {
        use pebrel_terminal::event::VoidListener;
        use pebrel_terminal::index::{Column, Line};
        use pebrel_terminal::term::{Config, test::TermSize};
        use pebrel_terminal::vte::ansi::{Processor, StdSyncHandler};

        let mut term = Term::new(Config::default(), &TermSize::new(120, 4), VoidListener);
        let raw_uri = "file:///D:/workspace/demo/output/03_示例清单现\u{FFFD}";
        let stream = format!(
            "\x1b]8;;{raw_uri}\x1b\\条目_42行_测试样本_v2.xlsx.cache/output/03_示例清单现有条目_42行_测试样本_v2.xlsx\x1b]8;;\x1b\\"
        );
        Processor::<StdSyncHandler>::default().advance(&mut term, stream.as_bytes());

        let mut config = UiConfig::default();
        Arc::make_mut(&mut config.hints.enabled[0]).action =
            HintAction::Action(HintInternalAction::Copy);
        let mods = match Platform::current() {
            Platform::MacOS => gpui::Modifiers { platform: true, ..Default::default() },
            Platform::Windows | Platform::Linux => {
                gpui::Modifiers { control: true, ..Default::default() }
            },
        };
        let hint = highlighted_at(&term, &config, Point::new(Line(0), Column(2)), &mods).unwrap();
        let text = hint.text(&term).unwrap().into_owned();
        let repaired = hint.repaired_hyperlink_uri(&term);
        assert_eq!(text, raw_uri);
        assert_eq!(
            repaired.as_deref(),
            Some("file:///D:/workspace/demo/output/03_示例清单现有条目_42行_测试样本_v2.xlsx")
        );

        let (_, window) = cx.add_window_view(|_, _| Surface);
        window.update(|window, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string("before".into()));
            open_hint_match(&hint, &text, repaired.as_deref(), None, None, window, cx);
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()).as_deref(),
                Some(raw_uri)
            );
        });
        cx.run_until_parked();
    }
}

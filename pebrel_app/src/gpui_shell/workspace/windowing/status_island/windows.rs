use gpui::{
    AnyWindowHandle, App, AppContext as _, Bounds, Entity, Global, SharedString, Styled as _,
    WindowBounds, WindowKind, WindowOptions, point, px, size,
};
use gpui_component::Root;
use std::time::{Duration, Instant};

use super::super::{WindowRegistry, WindowRole, WorkspaceTab, native_hwnd};
use crate::gpui_shell::terminal::confirmation::{Confirmation, ConfirmationDelivery};
use crate::gpui_shell::terminal::view::SidebarActivity;
use crate::i18n::Message;
use crate::platform::status_island::{self as native, WorkArea};
use crate::taskbar::TaskProgress;

#[path = "view.rs"]
mod view;
use view::IslandView;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Task {
    window_id: u64,
    pane_id: u64,
    title: SharedString,
    detail: SharedString,
    activity: SidebarActivity,
    progress: TaskProgress,
    question: Option<Confirmation>,
    text_answer: bool,
    text_delivery: Option<(u64, ConfirmationDelivery)>,
}

impl Task {
    fn priority(&self) -> u8 {
        match self.activity {
            SidebarActivity::Attention => 0,
            SidebarActivity::Failed | SidebarActivity::CommandFailed => 1,
            SidebarActivity::WaitingInput => 2,
            SidebarActivity::Paused => 3,
            SidebarActivity::Running => 4,
            SidebarActivity::Done | SidebarActivity::Completed => 5,
            SidebarActivity::Idle => 6,
        }
    }
}

struct IslandWindow {
    handle: AnyWindowHandle,
    view: Entity<IslandView>,
}

#[derive(Default)]
struct StatusIsland {
    window: Option<IslandWindow>,
    retry_after: Option<Instant>,
    hidden_until: Option<Instant>,
}

impl Global for StatusIsland {}

pub(super) fn initialize(cx: &mut App) {
    cx.set_global(StatusIsland::default());
    cx.on_window_closed(|cx, id| {
        let island_closed = cx
            .global::<StatusIsland>()
            .window
            .as_ref()
            .is_some_and(|island| island.handle.window_id() == id);
        if island_closed {
            // 自身关窗只归还所有权；立即 sync 会在持续原生错误时形成重建循环。
            cx.global_mut::<StatusIsland>().window = None;
        } else {
            cx.defer(sync);
        }
    })
    .detach();
}

fn retry_later(cx: &mut App) {
    let retry_after = cx.background_executor().now() + Duration::from_secs(5);
    cx.global_mut::<StatusIsland>().retry_after = Some(retry_after);
}

fn snapshot(cx: &mut App) -> (Vec<Task>, Option<WorkArea>, bool) {
    let registry = cx.global::<WindowRegistry>();
    let mut entries = registry
        .entries
        .iter()
        .filter(|entry| entry.role == WindowRole::Regular)
        .collect::<Vec<_>>();
    let has_regular = entries.iter().any(|entry| entry.workspace.upgrade().is_some());
    entries.sort_by_key(|entry| std::cmp::Reverse(entry.last_activated));
    let language = crate::gpui_shell::config::ui_language(cx);
    let mut tasks = Vec::new();
    let mut questions = Vec::new();
    let mut area = None;
    for entry in entries {
        if !native::is_minimized(entry.native_hwnd) {
            continue;
        }
        let Some(workspace) = entry.workspace.upgrade() else { continue };
        let workspace = workspace.read(cx);
        let before = tasks.len();
        for (tab_ix, tab) in workspace.tabs.iter().enumerate() {
            let WorkspaceTab::Terminal { panes, .. } = tab else { continue };
            for pane in panes {
                let terminal = pane.view.read(cx);
                let activity = terminal.sidebar_activity();
                if activity == SidebarActivity::Idle && terminal.runtime_chat_agent().is_none() {
                    continue;
                }
                let title = pane
                    .custom_name
                    .as_ref()
                    .or_else(|| workspace.tab_meta.get(tab_ix)?.custom_name.as_ref())
                    .cloned()
                    .unwrap_or_else(|| terminal.tab_label(cx));
                // 历史 ai_session 只用于恢复，不能把已退出的 Agent 当成当前 CLI。
                let program = terminal
                    .runtime_chat_agent()
                    .map(|agent| agent.display_name)
                    .or_else(|| terminal.running_program.clone())
                    .unwrap_or_else(|| language.text(Message::CliIslandTerminal).into());
                let directory = terminal
                    .cwd
                    .trim_end_matches(['/', '\\'])
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or_default();
                let detail = if directory.is_empty() {
                    program
                } else {
                    format!("{program} · {directory}")
                };
                if terminal.confirmation_waiting() {
                    questions.push((tasks.len(), pane.view.clone()));
                }
                tasks.push(Task {
                    window_id: entry.runtime_window_id,
                    pane_id: pane.id,
                    title: title.into(),
                    detail: detail.into(),
                    activity,
                    progress: terminal.progress,
                    question: None,
                    text_answer: false,
                    text_delivery: terminal.confirmation_text_delivery(),
                });
            }
        }
        if tasks.len() > before && area.is_none() {
            area = native::work_area(entry.native_hwnd);
        }
    }
    // 收集完只读窗口快照再更新终端；请求身份仍由终端持有，动画帧不解析屏幕。
    for (index, terminal) in questions {
        let (question, text_answer) = terminal.update(cx, |terminal, _| {
            let question = terminal.capture_confirmation();
            let text_answer = question
                .as_ref()
                .is_some_and(|question| terminal.can_answer_confirmation_text(question.id));
            (question, text_answer)
        });
        tasks[index].question = question;
        tasks[index].text_answer = text_answer;
    }
    // 稳定排序保留同优先级的窗口 MRU 和 pane 顺序，不随每秒巡检跳动。
    tasks.sort_by_key(Task::priority);
    (tasks, area, has_regular)
}

pub(super) fn sync(cx: &mut App) {
    if !cx.has_global::<WindowRegistry>() || !cx.has_global::<StatusIsland>() {
        return;
    }
    super::super::prune_entries(cx);
    let (tasks, area, has_regular) = snapshot(cx);
    let existing = cx
        .global::<StatusIsland>()
        .window
        .as_ref()
        .map(|island| (island.handle, island.view.clone()));
    if tasks.is_empty() || area.is_none() || cx.global::<WindowRegistry>().quit_pending {
        if let Some((handle, view)) = existing {
            let closed = handle.update(cx, |_, window, cx| {
                if has_regular {
                    // 退出期间仍登记 HWND，重新最小化可反向动画，最后关窗可立即清理。
                    view.update(cx, |view, cx| view.close(window, cx));
                } else {
                    // 辅助窗不能延长最后一个普通窗口的进程/session 生命周期。
                    window.remove_window();
                }
            });
            if closed.is_err() {
                cx.global_mut::<StatusIsland>().window = None;
            }
        }
        return;
    }
    let Some(area) = area else { return };
    if let Some((handle, view)) = existing {
        if handle
            .update(cx, |_, window, cx| {
                view.update(cx, |view, cx| view.update_tasks(tasks.clone(), area, window, cx));
            })
            .is_ok()
        {
            return;
        }
        cx.global_mut::<StatusIsland>().window = None;
    }
    if cx.global::<StatusIsland>().retry_after.is_some_and(|at| cx.background_executor().now() < at)
        || cx
            .global::<StatusIsland>()
            .hidden_until
            .is_some_and(|at| cx.background_executor().now() < at)
    {
        return;
    }
    open(tasks, area, cx);
}

fn open(tasks: Vec<Task>, area: WorkArea, cx: &mut App) {
    let initial = area.geometry([330.0, 60.0], 0.0);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(initial.x as f32 / area.scale), px(initial.y as f32 / area.scale)),
            size(px(initial.width as f32 / area.scale), px(initial.height as f32 / area.scale)),
        ))),
        display_id: Some(gpui::DisplayId::new(area.monitor)),
        titlebar: None,
        kind: WindowKind::PopUp,
        focus: false,
        activate_on_click: false,
        animate_when_inactive: true,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: gpui::WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };
    let view = cx.new(|cx| IslandView::new(tasks, area, cx));
    let content = view.clone();
    let opened = cx.open_window(options, move |window, cx| {
        window.set_window_title(
            crate::gpui_shell::config::ui_language(cx).text(Message::CliIslandWindowTitle),
        );
        content.update(cx, |view, cx| {
            view.mount(native_hwnd(window).unwrap_or_default(), window, cx);
        });
        cx.new(|cx| Root::new(content, window, cx).bg(gpui::transparent_black()))
    });
    match opened {
        Ok(handle) => {
            if !view.read(cx).failed() {
                let state = cx.global_mut::<StatusIsland>();
                state.retry_after = None;
                state.window = Some(IslandWindow { handle: handle.into(), view });
            }
        },
        Err(error) => {
            log::warn!("status island could not open: {error}");
            retry_later(cx);
        },
    }
}

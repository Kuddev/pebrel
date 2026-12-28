//! GPUI 托盘与关窗驻留：旧壳 `tray::` / `keep_session` detach 的对应物。
//!
//! 旧壳关窗是 `detach_panes`（PTY 仍在进程里）再销毁 HWND；ATTACH 时再
//! `open_window` 把 pane 接回去。GPUI 用 **hide + mux ATTACH reveal** 对齐
//! 用户可见行为：关窗不杀 PTY，第二次启动回到同一套会话。

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use gpui::{App, Context, Window};
use pebrel_split::{SplitDirection, SplitTree};
use serde_json::{Value, json};

use super::{NebulaWorkspace, WorkspaceTab};
use crate::gpui_shell::GpuiShellEvent;
use crate::gpui_shell::terminal::view::InputOrigin;
use crate::runtime_api::{
    ApiError, RuntimeCommand, RuntimeDispatch, RuntimeLayout, RuntimePane, RuntimeSnapshot,
    RuntimeSplitDirection, RuntimeTab, RuntimeTaskState, RuntimeWindow,
};

/// 关窗处置。`tray` 故意不参与：旧壳无托盘也会 detach，GPUI 一律 hide，
/// 禁止「没托盘就 minimize」。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ResidencyCloseAction {
    Hide,
    Close,
}

fn runtime_close_confirmation(process: String, details: Value) -> ApiError {
    ApiError::new(
        "confirmation_required",
        format!("{process} is still running; refusing to close it without user confirmation"),
    )
    .details(details)
}

pub(super) fn residency_close_action(
    keep_session: bool,
    has_live_panes: bool,
    empty_workspace: bool,
    tray: bool,
) -> ResidencyCloseAction {
    let _ = tray;
    if keep_session && (has_live_panes || empty_workspace) {
        ResidencyCloseAction::Hide
    } else {
        ResidencyCloseAction::Close
    }
}

impl NebulaWorkspace {
    pub(super) fn start_shell_event_pump(
        rx: std::sync::mpsc::Receiver<GpuiShellEvent>,
        cx: &mut Context<Self>,
    ) {
        use futures::StreamExt as _;
        use futures::future::{Either, select};

        // Runtime 请求在这里排队等 UI 线程处理。只按固定节拍取件时，手机和 CLI
        // 的每个串行请求都要等满一拍（约 120 ms）；转发线程收到事件就唤醒，
        // 空闲时仍按原节拍 dispatch，运行时快照照旧周期发布。
        let (forward, mut queued) = futures::channel::mpsc::unbounded();
        std::thread::Builder::new()
            .name("pebrel-shell-events".into())
            .spawn(move || {
                while let Ok(event) = rx.recv() {
                    if forward.unbounded_send(event).is_err() {
                        break;
                    }
                }
            })
            .expect("spawn shell event forwarder");
        let executor = cx.background_executor().clone();
        cx.spawn(async move |_this, cx| {
            let mut open = true;
            loop {
                let tick = executor.timer(Duration::from_millis(120));
                let mut events = Vec::new();
                if open {
                    match select(tick, queued.next()).await {
                        Either::Left(_) => {},
                        Either::Right((Some(event), _)) => events.push(event),
                        // 所有发送端都已释放：退回纯节拍，避免已关闭的通道空转。
                        Either::Right((None, _)) => open = false,
                    }
                } else {
                    tick.await;
                }
                while let Ok(event) = queued.try_recv() {
                    events.push(event);
                }

                // 空批不进主线程：空闲时这个 120ms 泵是纯空转（同 ai_hook
                // 泵的短路，见 agents.rs），cx.update 本身就占用一次主线程
                // 调度与 GPUI 实体锁。
                if events.is_empty() {
                    continue;
                }
                cx.update(|cx| {
                    crate::gpui_shell::workspace::windowing::dispatch_shell_events(events, cx)
                });
            }
        })
        .detach();
    }

    fn dispatch_shell_events(&mut self, events: &[GpuiShellEvent], cx: &mut Context<Self>) {
        for event in events {
            match event {
                GpuiShellEvent::TrayFocus(pane) => self.handle_tray_focus(*pane, cx),
                GpuiShellEvent::NotificationFocus(pane) => {
                    let pane = *pane;
                    cx.defer(move |cx| super::windowing::focus_notification(pane, cx));
                },
                GpuiShellEvent::NotificationChoice { pane_id, request_id, choice } => {
                    let (pane_id, request_id, choice) = (*pane_id, *request_id, *choice);
                    cx.defer(move |cx| {
                        super::windowing::dispatch_shell_events(
                            vec![GpuiShellEvent::NotificationChoice {
                                pane_id,
                                request_id,
                                choice,
                            }],
                            cx,
                        )
                    });
                },
                GpuiShellEvent::TrayQuit => {
                    self.quit_from_tray(cx);
                    return;
                },
                GpuiShellEvent::MuxAttach => self.reveal_session(cx),
                GpuiShellEvent::RuntimeControl(dispatch) => {
                    self.queue_or_answer_runtime(dispatch.clone(), cx);
                },
                GpuiShellEvent::ElevatedLaunch(request) => {
                    let request = request.clone();
                    cx.defer(move |cx| {
                        super::windowing::dispatch_shell_events(
                            vec![GpuiShellEvent::ElevatedLaunch(request)],
                            cx,
                        )
                    });
                },
                // 更新通知由进程级 windowing dispatcher 选择 MRU 窗口；这个
                // 旧的 workspace-local 分发器没有 Window，不能在此打开 Dialog。
                GpuiShellEvent::UpdateAvailable(_)
                | GpuiShellEvent::SshPrompt(_)
                | GpuiShellEvent::OpenDirectories(_) => {},
            }
        }
    }

    fn queue_or_answer_runtime(&mut self, dispatch: Arc<RuntimeDispatch>, cx: &mut Context<Self>) {
        if super::runtime_tabs::dispatch_read(&dispatch, &cx.entity().downgrade(), cx) {
            return;
        }
        match &dispatch.command {
            RuntimeCommand::CaptureWindow(_) => dispatch.respond(Err(ApiError::new(
                "capture_unavailable",
                "window.capture needs the native window registry",
            ))),
            RuntimeCommand::NewWindow { .. } => {
                dispatch.respond(Err(ApiError::new(
                    "runtime_unavailable",
                    "window.create is handled by the process-level window dispatcher",
                )));
            },
            RuntimeCommand::Exec { window_id, pane_id, .. }
            | RuntimeCommand::Git { window_id, pane_id, .. } => {
                match self
                    .runtime_window_requested(*window_id)
                    .and_then(|()| self.runtime_exec_context(*pane_id, cx))
                {
                    Ok((context, cwd)) => {
                        crate::runtime_exec::spawn(dispatch.clone(), context, cwd)
                    },
                    Err(error) => dispatch.respond(Err(error)),
                }
            },
            RuntimeCommand::Focus { .. }
            | RuntimeCommand::NewTab { .. }
            | RuntimeCommand::Split { .. }
            | RuntimeCommand::Prompt { .. }
            | RuntimeCommand::Paste { .. }
            | RuntimeCommand::SendKey { .. }
            | RuntimeCommand::Run { .. }
            | RuntimeCommand::AgentStart { .. }
            | RuntimeCommand::AgentPrompt { .. }
            | RuntimeCommand::DelegationPrompt { .. }
            | RuntimeCommand::AgentPaste { .. } => {
                self.reveal_session(cx);
                self.runtime_pending.push(dispatch);
            },
            RuntimeCommand::Snapshot
            | RuntimeCommand::Conversation { .. }
            | RuntimeCommand::Tab { .. }
            | RuntimeCommand::CloseWindow { .. }
            | RuntimeCommand::CloseTab { .. }
            | RuntimeCommand::RenameTab { .. }
            | RuntimeCommand::SetTabColor { .. }
            | RuntimeCommand::MoveTab { .. }
            | RuntimeCommand::ClosePane { .. }
            | RuntimeCommand::ZoomPane { .. }
            | RuntimeCommand::ResizePane { .. }
            | RuntimeCommand::Notify { .. }
            | RuntimeCommand::ReadPane { .. }
            | RuntimeCommand::ScrollPane { .. }
            | RuntimeCommand::Procs { .. }
            | RuntimeCommand::AgentRead { .. }
            | RuntimeCommand::AgentFork { .. } => {
                self.runtime_pending.push(dispatch);
            },
        }
    }

    fn drain_runtime_commands(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pending = std::mem::take(&mut self.runtime_pending);
        for dispatch in pending {
            let response = self.execute_runtime_command(&dispatch.command, window, cx);
            dispatch.respond(response);
        }
    }

    pub(crate) fn execute_runtime_command(
        &mut self,
        command: &RuntimeCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<serde_json::Value, ApiError> {
        match command {
            RuntimeCommand::Conversation { window_id, pane_id, request } => self
                .conversation_view(*window_id, *pane_id, cx)?
                .update(cx, |view, cx| view.runtime_conversation_apply(request, cx)),
            RuntimeCommand::Tab { window_id, request } => {
                self.execute_tab_request(*window_id, request, window, cx)
            },
            RuntimeCommand::Snapshot => {
                serde_json::to_value(self.publish_runtime_snapshot(window, cx))
                    .map_err(|error| ApiError::new("serialization_failed", error.to_string()))
            },
            RuntimeCommand::CaptureWindow(_) => Err(ApiError::new(
                "capture_unavailable",
                "window.capture needs the native window registry",
            )),
            RuntimeCommand::NewWindow { .. } => Err(ApiError::new(
                "runtime_unavailable",
                "window.create is handled by the process-level window dispatcher",
            )),
            RuntimeCommand::CloseWindow { window_id } => {
                self.runtime_window_requested(*window_id)?;
                if let Some(process) = self.busy_process_in_window(cx) {
                    return Err(runtime_close_confirmation(
                        process,
                        json!({ "target": "window", "window_id": self.runtime_window_id }),
                    ));
                }
                let tab_count = self.tabs.len();
                if self.tabs.is_empty() {
                    super::windowing::close_empty_workspace_window(
                        self.runtime_window_id,
                        window,
                        cx,
                    );
                } else {
                    super::windowing::close_saved_workspace_window(
                        self.runtime_window_id,
                        self.snapshot_session(cx),
                        window,
                        cx,
                    );
                }
                let snapshot = super::windowing::publish_runtime_snapshot(cx);
                Ok(json!({
                    "action": {
                        "window_id": self.runtime_window_id,
                        "closed": true,
                        "tabs_closed": tab_count
                    },
                    "snapshot": snapshot
                }))
            },
            RuntimeCommand::Focus { window_id, pane_id } => {
                self.runtime_window_requested(*window_id)?;
                if let Some(pane_id) = pane_id {
                    let Some(tab_ix) = self.tab_of_pane(*pane_id) else {
                        return Err(ApiError::new(
                            "target_not_found",
                            format!("pane {pane_id} does not exist"),
                        ));
                    };
                    self.active = tab_ix;
                    if let Some(WorkspaceTab::Terminal { focused, zoomed, .. }) =
                        self.tabs.get_mut(tab_ix)
                    {
                        *focused = *pane_id;
                        *zoomed = false;
                    }
                }
                self.focus_active(window, cx);
                self.runtime_result(
                    json!({ "window_id": self.runtime_window_id, "pane_id": pane_id }),
                    window,
                    cx,
                )
            },
            RuntimeCommand::NewTab { window_id, cwd, host_cwd, shell_id, command, env, .. } => {
                self.runtime_window_requested(*window_id)?;
                // 带 shell 的请求（右键「在 Pebrel 中打开（Ubuntu）」并入驻留实例）
                // 必须走 add_terminal_with：add_terminal_at 只认目录，会把 shell
                // 悄悄丢掉，用户拿到一个自己没要过的 PowerShell 标签。
                let (launch, directory) = super::shell_launch::runtime_tab_launch(
                    cwd.clone(),
                    host_cwd.clone(),
                    shell_id.as_deref(),
                    command.as_ref(),
                    cx,
                )?;
                let pane_id = self.add_terminal_with_env(launch, directory, None, env, window, cx);
                self.runtime_result(
                    json!({ "window_id": self.runtime_window_id, "pane_id": pane_id }),
                    window,
                    cx,
                )
            },
            RuntimeCommand::CloseTab { window_id, tab_index } => {
                self.runtime_window_requested(*window_id)?;
                self.close_runtime_tab(*tab_index, window, cx)
            },
            RuntimeCommand::RenameTab { window_id, tab_index, name } => {
                self.runtime_window_requested(*window_id)?;
                if *tab_index >= self.tabs.len() {
                    return Err(ApiError::new(
                        "target_not_found",
                        format!(
                            "tab {tab_index} does not exist in window {}",
                            self.runtime_window_id
                        ),
                    ));
                }
                let Some(meta) = self.tab_meta.get_mut(*tab_index) else {
                    return Err(ApiError::new("invalid_state", "tab metadata is unavailable"));
                };
                super::apply_commit_rename(meta, name);
                let applied_name = meta.custom_name.clone();
                cx.notify();
                self.runtime_result(
                    json!({
                        "window_id": self.runtime_window_id,
                        "tab_index": tab_index,
                        "name": applied_name
                    }),
                    window,
                    cx,
                )
            },
            RuntimeCommand::SetTabColor { window_id, tab_index, color } => {
                self.runtime_window_requested(*window_id)?;
                if *tab_index >= self.tabs.len() {
                    return Err(ApiError::new(
                        "target_not_found",
                        format!(
                            "tab {tab_index} does not exist in window {}",
                            self.runtime_window_id
                        ),
                    ));
                }
                if self.tab_meta.get(*tab_index).is_none() {
                    return Err(ApiError::new("invalid_state", "tab metadata is unavailable"));
                }
                self.set_tab_color(*tab_index, *color, cx);
                let applied_color = self
                    .tab_meta
                    .get(*tab_index)
                    .and_then(|meta| meta.color)
                    .map(crate::runtime_api::format_tab_color);
                self.runtime_result(
                    json!({
                        "window_id": self.runtime_window_id,
                        "tab_index": tab_index,
                        "color": applied_color
                    }),
                    window,
                    cx,
                )
            },
            RuntimeCommand::MoveTab { window_id, tab_index, to_index } => {
                self.runtime_window_requested(*window_id)?;
                let len = self.tabs.len();
                if *tab_index >= len || *to_index >= len {
                    return Err(ApiError::new(
                        "target_not_found",
                        format!(
                            "tab move {tab_index} -> {to_index} is outside window {} with {len} tabs",
                            self.runtime_window_id
                        ),
                    ));
                }
                self.move_tab(*tab_index, *to_index, window, cx);
                self.runtime_result(
                    json!({
                        "window_id": self.runtime_window_id,
                        "tab_index": tab_index,
                        "to_index": to_index
                    }),
                    window,
                    cx,
                )
            },
            RuntimeCommand::Split { window_id, pane_id, direction } => {
                self.runtime_window_requested(*window_id)?;
                let source_pane_id = match pane_id {
                    Some(pane_id) => {
                        let Some(tab_ix) = self.tab_of_pane(*pane_id) else {
                            return Err(ApiError::new(
                                "target_not_found",
                                format!("pane {pane_id} does not exist"),
                            ));
                        };
                        self.active = tab_ix;
                        let Some(WorkspaceTab::Terminal { focused, zoomed, .. }) =
                            self.tabs.get_mut(tab_ix)
                        else {
                            return Err(ApiError::new(
                                "invalid_state",
                                "only terminal panes can be split",
                            ));
                        };
                        *focused = *pane_id;
                        *zoomed = false;
                        *pane_id
                    },
                    None => match self.tabs.get(self.active) {
                        Some(WorkspaceTab::Terminal { focused, .. }) => *focused,
                        _ => {
                            return Err(ApiError::new(
                                "invalid_state",
                                "the active tab is not a terminal tab",
                            ));
                        },
                    },
                };
                let direction = match direction {
                    RuntimeSplitDirection::LeftRight => SplitDirection::LeftRight,
                    RuntimeSplitDirection::TopBottom => SplitDirection::TopBottom,
                };
                let pane_id = self.split_focused(direction, window, cx)?;
                self.runtime_result(
                    json!({
                        "window_id": self.runtime_window_id,
                        "source_pane_id": source_pane_id,
                        "pane_id": pane_id
                    }),
                    window,
                    cx,
                )
            },
            RuntimeCommand::ClosePane { window_id, pane_id } => {
                self.runtime_window_requested(*window_id)?;
                let Some(tab_ix) = self.tab_of_pane(*pane_id) else {
                    return Err(ApiError::new(
                        "target_not_found",
                        format!("pane {pane_id} does not exist"),
                    ));
                };
                if let Some(process) = self.busy_process_in_tab(tab_ix, Some(*pane_id), cx) {
                    return Err(runtime_close_confirmation(
                        process,
                        json!({
                            "target": "pane",
                            "window_id": self.runtime_window_id,
                            "pane_id": pane_id
                        }),
                    ));
                }
                self.close_pane(tab_ix, *pane_id, window, cx);
                let action = json!({
                    "window_id": self.runtime_window_id,
                    "pane_id": pane_id,
                    "closed": true
                });
                if self.tabs.is_empty() {
                    let snapshot = super::windowing::publish_runtime_snapshot(cx);
                    Ok(json!({ "action": action, "snapshot": snapshot }))
                } else {
                    self.runtime_result(action, window, cx)
                }
            },
            RuntimeCommand::ZoomPane { window_id, pane_id, zoomed } => {
                self.runtime_window_requested(*window_id)?;
                let Some(tab_ix) = self.tab_of_pane(*pane_id) else {
                    return Err(ApiError::new(
                        "target_not_found",
                        format!("pane {pane_id} does not exist"),
                    ));
                };
                let changed = {
                    let Some(WorkspaceTab::Terminal { panes, focused, zoomed: current, .. }) =
                        self.tabs.get_mut(tab_ix)
                    else {
                        return Err(ApiError::new("invalid_state", "only terminal panes can zoom"));
                    };
                    if *zoomed && panes.len() < 2 {
                        return Err(ApiError::new(
                            "invalid_state",
                            "a single-pane tab is already full size and cannot be zoomed",
                        ));
                    }
                    *focused = *pane_id;
                    let changed = *current != *zoomed;
                    *current = *zoomed;
                    changed
                };
                self.active = tab_ix;
                if changed {
                    self.mark_structural_resize(tab_ix, cx);
                }
                self.focus_active(window, cx);
                self.sync_side_panel_to_active(true, cx);
                cx.notify();
                self.runtime_result(
                    json!({
                        "window_id": self.runtime_window_id,
                        "pane_id": pane_id,
                        "zoomed": zoomed
                    }),
                    window,
                    cx,
                )
            },
            RuntimeCommand::ResizePane { window_id, pane_id, ratio } => {
                self.runtime_window_requested(*window_id)?;
                let Some(tab_ix) = self.tab_of_pane(*pane_id) else {
                    return Err(ApiError::new(
                        "target_not_found",
                        format!("pane {pane_id} does not exist"),
                    ));
                };
                let resized = match self.tabs.get_mut(tab_ix) {
                    Some(WorkspaceTab::Terminal { tree, .. }) => {
                        tree.set_leaf_parent_ratio(*pane_id, *ratio)
                    },
                    _ => false,
                };
                if !resized {
                    return Err(ApiError::new(
                        "invalid_state",
                        "pane.resize requires a pane with a direct parent split",
                    ));
                }
                self.mark_structural_resize(tab_ix, cx);
                cx.notify();
                self.runtime_result(
                    json!({
                        "window_id": self.runtime_window_id,
                        "pane_id": pane_id,
                        "ratio": ratio
                    }),
                    window,
                    cx,
                )
            },
            RuntimeCommand::Notify { window_id, pane_id, title, message } => {
                self.runtime_window_requested(*window_id)?;
                if self.tab_of_pane(*pane_id).is_none() {
                    return Err(ApiError::new(
                        "target_not_found",
                        format!("pane {pane_id} does not exist"),
                    ));
                }
                self.deliver_pane_notification(
                    *pane_id,
                    crate::notify::Notification::Runtime {
                        title: title.clone(),
                        message: message.clone(),
                    },
                    window,
                    cx,
                );
                self.runtime_result(
                    json!({ "window_id": self.runtime_window_id, "pane_id": pane_id }),
                    window,
                    cx,
                )
            },
            RuntimeCommand::Prompt { window_id, pane_id, text, submit } => {
                self.runtime_window_requested(*window_id)?;
                let Some(tab_ix) = self.tab_of_pane(*pane_id) else {
                    return Err(ApiError::new(
                        "target_not_found",
                        format!("pane {pane_id} does not exist"),
                    ));
                };
                let view = match self.tabs.get(tab_ix) {
                    Some(WorkspaceTab::Terminal { panes, .. }) => {
                        panes.iter().find(|pane| pane.id == *pane_id).map(|pane| pane.view.clone())
                    },
                    _ => None,
                }
                .expect("tab_of_pane resolved a terminal pane");
                view.update(cx, |view, cx| view.runtime_prompt(text.clone(), *submit, cx))?;
                self.runtime_result(
                    json!({
                        "window_id": self.runtime_window_id,
                        "pane_id": pane_id,
                        "submitted": submit
                    }),
                    window,
                    cx,
                )
            },
            RuntimeCommand::Paste { window_id, pane_id, text, submit } => {
                self.runtime_window_requested(*window_id)?;
                let Some(tab_ix) = self.tab_of_pane(*pane_id) else {
                    return Err(ApiError::new(
                        "target_not_found",
                        format!("pane {pane_id} does not exist"),
                    ));
                };
                let view = match self.tabs.get(tab_ix) {
                    Some(WorkspaceTab::Terminal { panes, .. }) => {
                        panes.iter().find(|pane| pane.id == *pane_id).map(|pane| pane.view.clone())
                    },
                    _ => None,
                }
                .expect("tab_of_pane resolved a terminal pane");
                view.update(cx, |view, cx| {
                    view.runtime_paste(text.clone(), *submit, InputOrigin::Program, cx)
                })?;
                self.runtime_result(
                    json!({
                        "window_id": self.runtime_window_id,
                        "pane_id": pane_id,
                        "submitted": submit,
                        "input": "paste"
                    }),
                    window,
                    cx,
                )
            },
            RuntimeCommand::ReadPane { window_id, pane_id, lines, screen } => {
                self.runtime_window_requested(*window_id)?;
                let Some(tab_ix) = self.tab_of_pane(*pane_id) else {
                    return Err(ApiError::new(
                        "target_not_found",
                        format!("pane {pane_id} does not exist"),
                    ));
                };
                let read = match self.tabs.get(tab_ix) {
                    Some(WorkspaceTab::Terminal { panes, .. }) => panes
                        .iter()
                        .find(|pane| pane.id == *pane_id)
                        .expect("tab_of_pane resolved a terminal pane")
                        .view
                        .read(cx)
                        .runtime_read(self.runtime_window_id, *lines, *screen),
                    _ => unreachable!("tab_of_pane only resolves terminal tabs"),
                }?;
                serde_json::to_value(read)
                    .map_err(|error| ApiError::new("serialization_failed", error.to_string()))
            },
            RuntimeCommand::ScrollPane {
                window_id,
                pane_id,
                lines,
                column,
                row,
                application_only,
            } => {
                self.runtime_window_requested(*window_id)?;
                let tab_ix = self.tab_of_pane(*pane_id).ok_or_else(|| {
                    ApiError::new("target_not_found", "scroll pane does not exist")
                })?;
                let view = match &self.tabs[tab_ix] {
                    WorkspaceTab::Terminal { panes, .. } => panes
                        .iter()
                        .find(|pane| pane.id == *pane_id)
                        .expect("resolved pane")
                        .view
                        .clone(),
                    _ => unreachable!("tab_of_pane only resolves terminal tabs"),
                };
                view.update(cx, |view, cx| {
                    view.runtime_scroll(*lines, *column, *row, *application_only, window, cx)
                })?;
                // 连续手势不改变窗口清单；不为每个滚轮回执重建整窗状态快照。
                Ok(json!({"action": {"window_id": self.runtime_window_id,
                    "pane_id": pane_id, "lines": lines}}))
            },
            RuntimeCommand::Procs { window_id, pane_id } => {
                self.runtime_window_requested(*window_id)?;
                let Some(tab_ix) = self.tab_of_pane(*pane_id) else {
                    return Err(ApiError::new(
                        "target_not_found",
                        format!("pane {pane_id} does not exist"),
                    ));
                };
                let processes = match self.tabs.get(tab_ix) {
                    Some(WorkspaceTab::Terminal { panes, .. }) => panes
                        .iter()
                        .find(|pane| pane.id == *pane_id)
                        .expect("tab_of_pane resolved a terminal pane")
                        .view
                        .read(cx)
                        .runtime_procs(self.runtime_window_id),
                    _ => unreachable!("tab_of_pane only resolves terminal tabs"),
                }?;
                serde_json::to_value(processes)
                    .map_err(|error| ApiError::new("serialization_failed", error.to_string()))
            },
            RuntimeCommand::SendKey { window_id, pane_id, key, modifiers, repeat } => {
                self.runtime_window_requested(*window_id)?;
                let Some(tab_ix) = self.tab_of_pane(*pane_id) else {
                    return Err(ApiError::new(
                        "target_not_found",
                        format!("pane {pane_id} does not exist"),
                    ));
                };
                let view = match self.tabs.get(tab_ix) {
                    Some(WorkspaceTab::Terminal { panes, .. }) => panes
                        .iter()
                        .find(|pane| pane.id == *pane_id)
                        .expect("tab_of_pane resolved a terminal pane")
                        .view
                        .clone(),
                    _ => unreachable!("tab_of_pane only resolves terminal tabs"),
                };
                let bytes_sent = view
                    .update(cx, |view, cx| view.runtime_send_key(*key, *modifiers, *repeat, cx))?;
                self.runtime_result(
                    json!({
                        "window_id": self.runtime_window_id,
                        "pane_id": pane_id,
                        "key": key.as_str(),
                        "repeat": repeat,
                        "bytes_sent": bytes_sent
                    }),
                    window,
                    cx,
                )
            },
            RuntimeCommand::Run { window_id, pane_id, command, .. } => {
                self.runtime_window_requested(*window_id)?;
                let Some(tab_ix) = self.tab_of_pane(*pane_id) else {
                    return Err(ApiError::new(
                        "target_not_found",
                        format!("pane {pane_id} does not exist"),
                    ));
                };
                let view = match self.tabs.get(tab_ix) {
                    Some(WorkspaceTab::Terminal { panes, .. }) => panes
                        .iter()
                        .find(|pane| pane.id == *pane_id)
                        .expect("tab_of_pane resolved a terminal pane")
                        .view
                        .clone(),
                    _ => unreachable!("tab_of_pane only resolves terminal tabs"),
                };
                let run_id = view.update(cx, |view, cx| view.runtime_run(command.clone(), cx))?;
                self.runtime_result(
                    json!({
                        "window_id": self.runtime_window_id,
                        "pane_id": pane_id,
                        "run_id": run_id
                    }),
                    window,
                    cx,
                )
            },
            RuntimeCommand::Exec { .. } | RuntimeCommand::Git { .. } => Err(ApiError::new(
                "invalid_runtime_command",
                "pane.exec must be prepared before entering the synchronous GPUI dispatcher",
            )),
            RuntimeCommand::AgentStart {
                window_id,
                pane_id,
                name,
                kind,
                cwd,
                session_id,
                command,
                worktree,
            } => {
                self.runtime_window_requested(*window_id)?;
                self.runtime_hub.ensure_agent_name_available(name)?;
                let created_tab = pane_id.is_none();
                let pane_id = match pane_id {
                    Some(pane_id) => {
                        if self.tab_of_pane(*pane_id).is_none() {
                            return Err(ApiError::new(
                                "target_not_found",
                                format!("pane {pane_id} does not exist"),
                            ));
                        }
                        *pane_id
                    },
                    None => self.add_terminal_at(cwd.clone(), None, window, cx),
                };
                let agent = match self.runtime_hub.register_agent(
                    name.clone(),
                    *kind,
                    self.runtime_window_id,
                    pane_id,
                    session_id.clone(),
                    worktree.clone(),
                ) {
                    Ok(agent) => agent,
                    Err(error) => {
                        if created_tab {
                            self.discard_runtime_agent_tab(pane_id, window, cx);
                        }
                        return Err(error);
                    },
                };
                if created_tab && let Some(meta) = self.tab_meta.get_mut(self.active) {
                    meta.custom_name = Some(name.clone());
                }
                let Some(tab_ix) = self.tab_of_pane(pane_id) else {
                    self.runtime_hub.close_agent(&agent.agent_id, "launch_failed");
                    if created_tab {
                        self.discard_runtime_agent_tab(pane_id, window, cx);
                    }
                    return Err(ApiError::new(
                        "action_failed",
                        "the new agent pane was not registered in the workspace",
                    ));
                };
                let view = match self.tabs.get(tab_ix) {
                    Some(WorkspaceTab::Terminal { panes, .. }) => panes
                        .iter()
                        .find(|pane| pane.id == pane_id)
                        .expect("tab_of_pane resolved a terminal pane")
                        .view
                        .clone(),
                    _ => unreachable!("tab_of_pane only resolves terminal tabs"),
                };
                if let Err(error) =
                    view.update(cx, |view, cx| view.runtime_prompt(command.clone(), true, cx))
                {
                    self.runtime_hub.close_agent(&agent.agent_id, "launch_failed");
                    if created_tab {
                        self.discard_runtime_agent_tab(pane_id, window, cx);
                    }
                    return Err(error);
                }
                self.runtime_result(
                    json!({
                        "agent": agent,
                        "window_id": self.runtime_window_id,
                        "pane_id": pane_id
                    }),
                    window,
                    cx,
                )
            },
            RuntimeCommand::AgentFork { .. } => Err(ApiError::new(
                "invalid_runtime_command",
                "agent.fork reached the UI before its Git worktree was prepared",
            )),
            RuntimeCommand::AgentPrompt { agent, generation, text, .. }
            | RuntimeCommand::DelegationPrompt { agent, generation, text, .. } => {
                let managed = self.runtime_hub.active_agent(agent, *generation)?;
                self.runtime_window_requested(Some(managed.window_id))?;
                let Some(tab_ix) = self.tab_of_pane(managed.pane_id) else {
                    return Err(ApiError::new(
                        "agent_closed",
                        format!("agent {:?} no longer has a live pane", managed.name),
                    ));
                };
                let view = match self.tabs.get(tab_ix) {
                    Some(WorkspaceTab::Terminal { panes, .. }) => panes
                        .iter()
                        .find(|pane| pane.id == managed.pane_id)
                        .expect("tab_of_pane resolved a terminal pane")
                        .view
                        .clone(),
                    _ => unreachable!("tab_of_pane only resolves terminal tabs"),
                };
                view.update(cx, |view, cx| match command {
                    RuntimeCommand::DelegationPrompt { task_id, .. } => {
                        self.runtime_hub.submit_delegation(
                            task_id,
                            &managed,
                            view.runtime_chat_agent().as_ref(),
                            view.runtime_task_state(),
                            || view.runtime_prompt(text.clone(), true, cx),
                        )
                    },
                    RuntimeCommand::AgentPrompt { submit, .. } => {
                        view.runtime_prompt(text.clone(), *submit, cx)
                    },
                    _ => unreachable!(),
                })?;
                self.runtime_result(json!({ "agent": managed }), window, cx)
            },
            RuntimeCommand::AgentPaste { agent, generation, text, submit } => {
                let managed = self.runtime_hub.active_agent(agent, *generation)?;
                self.runtime_window_requested(Some(managed.window_id))?;
                let Some(tab_ix) = self.tab_of_pane(managed.pane_id) else {
                    return Err(ApiError::new(
                        "agent_closed",
                        format!("agent {:?} no longer has a live pane", managed.name),
                    ));
                };
                let view = match self.tabs.get(tab_ix) {
                    Some(WorkspaceTab::Terminal { panes, .. }) => panes
                        .iter()
                        .find(|pane| pane.id == managed.pane_id)
                        .expect("tab_of_pane resolved a terminal pane")
                        .view
                        .clone(),
                    _ => unreachable!("tab_of_pane only resolves terminal tabs"),
                };
                view.update(cx, |view, cx| {
                    view.runtime_agent_paste(text.clone(), *submit, InputOrigin::Program, cx)
                })?;
                self.runtime_result(json!({ "agent": managed, "input": "paste" }), window, cx)
            },
            RuntimeCommand::AgentRead { agent, generation, lines } => {
                let managed = self.runtime_hub.active_agent(agent, *generation)?;
                self.runtime_window_requested(Some(managed.window_id))?;
                let Some(tab_ix) = self.tab_of_pane(managed.pane_id) else {
                    return Err(ApiError::new(
                        "agent_closed",
                        format!("agent {:?} no longer has a live pane", managed.name),
                    ));
                };
                let read = match self.tabs.get(tab_ix) {
                    Some(WorkspaceTab::Terminal { panes, .. }) => panes
                        .iter()
                        .find(|pane| pane.id == managed.pane_id)
                        .expect("tab_of_pane resolved a terminal pane")
                        .view
                        .read(cx)
                        .runtime_read(self.runtime_window_id, *lines, None),
                    _ => unreachable!("tab_of_pane only resolves terminal tabs"),
                }?;
                Ok(json!({ "agent": managed, "read": read }))
            },
        }
    }

    fn discard_runtime_agent_tab(
        &mut self,
        pane_id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab_ix) = self.tab_of_pane(pane_id) else { return };
        let owned = matches!(
            self.tabs.get(tab_ix),
            Some(WorkspaceTab::Terminal { panes, tree, .. })
                if panes.len() == 1 && panes[0].id == pane_id && tree.leaves() == vec![pane_id]
        );
        if owned {
            self.close_tab(tab_ix, window, cx);
        }
    }

    pub(super) fn runtime_window_requested(&self, requested: Option<u64>) -> Result<(), ApiError> {
        if requested.is_none_or(|id| id == self.runtime_window_id) {
            Ok(())
        } else {
            Err(ApiError::new(
                "target_not_found",
                format!("window {} does not exist", requested.expect("checked Some")),
            ))
        }
    }

    pub(super) fn runtime_result(
        &self,
        action: serde_json::Value,
        window: &Window,
        cx: &mut App,
    ) -> Result<serde_json::Value, ApiError> {
        let snapshot = self.publish_runtime_snapshot(window, cx);
        Ok(json!({ "action": action, "snapshot": snapshot }))
    }

    pub(crate) fn runtime_window_snapshot(
        &self,
        window: &Window,
        cx: &App,
    ) -> (bool, RuntimeWindow) {
        let tabs = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                let (kind, focused_pane_id, zoomed_pane_id, layout, panes) = match tab {
                    WorkspaceTab::Terminal { panes, tree, focused, zoomed, .. } => {
                        let runtime_panes = panes
                            .iter()
                            .map(|pane| {
                                let view = pane.view.read(cx);
                                RuntimePane {
                                    id: pane.id,
                                    active: pane.id == *focused,
                                    title: view.title.clone(),
                                    cwd: view.cwd.clone(),
                                    branch: view.branch.clone(),
                                    ssh_destination: view.ssh_destination.clone(),
                                    running_program: view.running_program.clone(),
                                    agent: view.runtime_agent(),
                                    task_state: view.runtime_task_state(),
                                    state_change_seq: 0,
                                    active_run: view.runtime_active_run(),
                                    last_run: view.runtime_last_run(),
                                }
                            })
                            .collect();
                        (
                            if panes.iter().any(|pane| pane.view.read(cx).ssh_destination.is_some())
                            {
                                "ssh"
                            } else {
                                "shell"
                            },
                            Some(*focused),
                            (*zoomed).then_some(*focused),
                            Some(runtime_layout(tree)),
                            runtime_panes,
                        )
                    },
                    WorkspaceTab::Sleeping(_) => ("sleeping", None, None, None, Vec::new()),
                    WorkspaceTab::Settings { .. } => ("settings", None, None, None, Vec::new()),
                    WorkspaceTab::Image { .. } => ("image", None, None, None, Vec::new()),
                    WorkspaceTab::Document { .. } => ("document", None, None, None, Vec::new()),
                    WorkspaceTab::Code { .. } => ("code", None, None, None, Vec::new()),
                };
                RuntimeTab {
                    tab_id: self.tab_meta.get(index).map(|meta| meta.runtime_id.0.clone()),
                    file: tab.runtime_file_info(cx),
                    index,
                    active: index == self.active,
                    label: self.tab_title(index, cx).to_string(),
                    color: self
                        .tab_meta
                        .get(index)
                        .and_then(|meta| meta.color)
                        .map(crate::runtime_api::format_tab_color),
                    kind: kind.to_owned(),
                    bell: self.tab_meta.get(index).is_some_and(|meta| meta.has_bell),
                    focused_pane_id,
                    zoomed_pane_id,
                    layout,
                    panes,
                }
            })
            .collect();
        let focused_pane_id = self.tabs.get(self.active).and_then(|tab| match tab {
            WorkspaceTab::Terminal { focused, .. } => Some(*focused),
            _ => None,
        });
        (
            self.window_hidden,
            RuntimeWindow {
                id: self.runtime_window_id,
                focused: !self.window_hidden && window.is_window_active(),
                session_exempt: false,
                active_tab: self.active,
                focused_pane_id,
                tabs,
            },
        )
    }

    pub(super) fn publish_runtime_snapshot(
        &self,
        window: &Window,
        cx: &mut App,
    ) -> RuntimeSnapshot {
        let (hidden, current) = self.runtime_window_snapshot(window, cx);
        crate::gpui_shell::workspace::windowing::publish_runtime_snapshot_with_current(
            hidden, current, cx,
        )
    }

    fn handle_tray_focus(&mut self, pane: Option<u64>, cx: &mut Context<Self>) {
        self.reveal_session(cx);
        if let Some(pane_id) = pane
            && let Some(tab_ix) = self.tab_of_pane(pane_id)
        {
            self.active = tab_ix;
            if let Some(WorkspaceTab::Terminal { focused, .. }) = self.tabs.get_mut(tab_ix) {
                *focused = pane_id;
            }
        }
        cx.notify();
    }

    fn reveal_session(&mut self, cx: &mut Context<Self>) {
        crate::gpui_shell::reveal_all_windows(cx);
        self.window_hidden = false;
    }

    fn quit_from_tray(&mut self, cx: &mut Context<Self>) {
        cx.defer(super::windowing::quit_all);
    }

    pub(crate) fn tab_of_pane(&self, pane_id: u64) -> Option<usize> {
        self.tabs.iter().position(|tab| match tab {
            WorkspaceTab::Terminal { panes, .. } => panes.iter().any(|pane| pane.id == pane_id),
            _ => false,
        })
    }

    pub(crate) fn runtime_exec_context(
        &self,
        pane_id: u64,
        cx: &App,
    ) -> Result<(crate::runtime_exec::PaneExecContext, String), ApiError> {
        let tab_ix = self.tab_of_pane(pane_id).ok_or_else(|| {
            ApiError::new("target_not_found", format!("pane {pane_id} does not exist"))
        })?;
        let WorkspaceTab::Terminal { panes, .. } = &self.tabs[tab_ix] else {
            return Err(ApiError::new(
                "exec_context_unavailable",
                "pane.exec requires a terminal pane",
            ));
        };
        let pane = panes.iter().find(|pane| pane.id == pane_id).expect("tab owns pane");
        let view = pane.view.read(cx);
        if view.ssh_destination.is_some() {
            return Err(ApiError::new(
                "remote_exec_unsupported",
                "pane.exec is local-only and cannot execute on an SSH pane",
            )
            .details(json!({
                "pane_id": pane_id,
                "ssh_destination": &view.ssh_destination
            })));
        }
        let context = view.exec_context.clone().ok_or_else(|| {
            ApiError::new(
                "exec_context_unavailable",
                "the target pane has no local process execution context",
            )
        })?;
        Ok((context, view.cwd.clone()))
    }

    pub(super) fn reveal_if_tray_disabled(&mut self, cx: &mut Context<Self>) {
        if self.window_hidden && !pebrel_settings::RuntimeSettings::load().tray {
            self.reveal_session(cx);
        }
    }

    pub(super) fn close_empty_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.keep_session_on_close(window, cx) {
            super::windowing::close_empty_workspace_window(self.runtime_window_id, window, cx);
        }
        cx.notify();
    }

    /// 旧壳 detach：关窗不杀 PTY、不弹忙进程确认。GPUI 用 hide 代替拆 pane。
    pub(super) fn keep_session_on_close(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // 管理员拥有同用户、同登录会话的专用交接通道；独立实例仍随窗口退出。
        if self.window_role != super::windowing::WindowRole::Regular
            || crate::platform::startup::instance::explicitly_requested()
            || (crate::platform::startup::instance::is_private()
                && !crate::platform::elevation::is_elevated().is_ok_and(|value| value))
        {
            return false;
        }
        let runtime = pebrel_settings::RuntimeSettings::load();
        // 平台藏不了窗口就没有「驻留」可言：不拦关闭，否则 Unix 上会变成
        // 既不关也不藏（设置页那一行也按同一能力位隐藏）。
        let can_hide = crate::platform::CAPABILITIES.hide_window_on_close;
        if residency_close_action(
            runtime.keep_session && can_hide,
            self.has_live_terminal_panes(),
            self.tabs.is_empty(),
            runtime.tray,
        ) != ResidencyCloseAction::Hide
        {
            return false;
        }
        if let Err(error) = super::windowing::save_current_window_session(
            self.runtime_window_id,
            self.snapshot_session(cx),
            if self.tabs.is_empty() {
                super::session_persistence::SaveReason::TabsClosed
            } else {
                super::session_persistence::SaveReason::Checkpoint
            },
            window,
            cx,
        ) {
            log::warn!("Could not checkpoint before hiding window: {error}");
            let language = crate::gpui_shell::config::ui_language(cx);
            crate::gpui_shell::toast::banner(
                window,
                cx,
                crate::display::ToastKind::Warning,
                language.text(crate::i18n::Message::SessionSaveFailed),
            );
            return true;
        }
        self.set_window_hidden(crate::gpui_shell::hide_native_window(window), cx);
        self.window_hidden
    }

    fn has_live_terminal_panes(&self) -> bool {
        self.tabs
            .iter()
            .any(|tab| matches!(tab, WorkspaceTab::Terminal { panes, .. } if !panes.is_empty()))
    }

    pub(super) fn publish_tray_agents(&self, cx: &App) {
        crate::tray::update(self.tray_agents(cx));
    }

    fn tray_agents(&self, cx: &App) -> Vec<crate::tray::TrayAgent> {
        let window = winit::window::WindowId::dummy();
        let mut agents = Vec::new();
        for tab in &self.tabs {
            let WorkspaceTab::Terminal { panes, .. } = tab else { continue };
            for pane in panes {
                let view = pane.view.read(cx);
                let Some(agent) = view.runtime_agent() else {
                    continue;
                };
                let place = Path::new(view.cwd.trim())
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let label = if place.is_empty() {
                    agent.display_name
                } else {
                    format!("{} · {place}", agent.display_name)
                };
                agents.push(crate::tray::TrayAgent {
                    window,
                    pane: pane.id,
                    label,
                    needs_attention: view.runtime_task_state() == RuntimeTaskState::Attention,
                });
            }
        }
        agents
    }
}

fn runtime_layout(tree: &SplitTree<u64>) -> RuntimeLayout {
    match tree {
        SplitTree::Leaf(pane_id) => RuntimeLayout::Pane { pane_id: *pane_id },
        SplitTree::Split { direction, ratio, first, second, .. } => RuntimeLayout::Split {
            direction: match direction {
                SplitDirection::LeftRight => RuntimeSplitDirection::LeftRight,
                SplitDirection::TopBottom => RuntimeSplitDirection::TopBottom,
            },
            ratio: *ratio,
            first: Box::new(runtime_layout(first)),
            second: Box::new(runtime_layout(second)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{ResidencyCloseAction, residency_close_action};

    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn remote_scroll_returns_compact_reply_without_switching_tabs(cx: &mut gpui::TestAppContext) {
        use super::*;
        use crate::gpui_shell::workspace::windowing;
        use gpui::AppContext as _;
        use gpui_component::Root;
        cx.update(|cx| {
            gpui_component::init(cx);
            crate::gpui_shell::scientific_render::init(cx);
            crate::gpui_shell::workspace::init(cx);
            windowing::initialize(cx, crate::runtime_api::RuntimeHub::new());
        });
        let (_, window) = cx.add_window_view(|window, cx| {
            let workspace = cx.new(|cx| {
                NebulaWorkspace::new(
                    window,
                    None,
                    None,
                    1,
                    crate::runtime_api::RuntimeHub::new(),
                    windowing::WorkspaceStartup::Empty,
                    windowing::WindowRole::Regular,
                    cx,
                )
            });
            workspace.update(cx, |workspace, cx| {
                for _ in 0..2 {
                    workspace.add_terminal_with(
                        crate::session::LaunchSession::Shell {
                            name: "scroll fixture".into(),
                            program: "pebrel-test-missing-shell-executable".into(),
                            args: vec![],
                        },
                        None,
                        None,
                        window,
                        cx,
                    );
                    workspace.tabs[workspace.active].focused_view().unwrap().update(
                        cx,
                        |view, _| {
                            view.install_completion_test_session();
                        },
                    );
                }
                let active = workspace.active;
                let target = workspace.tabs[0].focused_view().unwrap().read(cx).pane_id;
                let command = RuntimeCommand::ScrollPane {
                    window_id: Some(1),
                    pane_id: target,
                    lines: 1,
                    column: 0,
                    row: 0,
                    application_only: false,
                };
                let reply = workspace.execute_runtime_command(&command, window, cx).unwrap();
                assert!(reply.get("snapshot").is_none());
                assert_eq!(reply["action"]["pane_id"], target);
                assert_eq!(workspace.active, active);
            });
            Root::new(workspace, window, cx)
        });
        window.run_until_parked();
    }

    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn runtime_tab_color_updates_live_session_and_clears_without_switching_tabs(
        cx: &mut gpui::TestAppContext,
    ) {
        use super::*;
        use crate::gpui_shell::workspace::windowing;
        use gpui::AppContext as _;
        use gpui_component::Root;

        cx.update(|cx| {
            gpui_component::init(cx);
            crate::gpui_shell::scientific_render::init(cx);
            crate::gpui_shell::workspace::init(cx);
            windowing::initialize(cx, crate::runtime_api::RuntimeHub::new());
        });
        let (_, window) = cx.add_window_view(|window, cx| {
            let workspace = cx.new(|cx| {
                NebulaWorkspace::new(
                    window,
                    None,
                    None,
                    1,
                    crate::runtime_api::RuntimeHub::new(),
                    windowing::WorkspaceStartup::Empty,
                    windowing::WindowRole::Regular,
                    cx,
                )
            });
            workspace.update(cx, |workspace, cx| {
                for _ in 0..2 {
                    workspace.add_terminal_with(
                        crate::session::LaunchSession::Shell {
                            name: "color fixture".into(),
                            program: "pebrel-test-missing-shell-executable".into(),
                            args: vec![],
                        },
                        None,
                        None,
                        window,
                        cx,
                    );
                }
                let active = workspace.active;
                let rgb = crate::display::color::Rgb::new(0xff, 0x55, 0x00);
                let reply = workspace
                    .execute_runtime_command(
                        &RuntimeCommand::SetTabColor {
                            window_id: Some(1),
                            tab_index: 0,
                            color: Some(rgb),
                        },
                        window,
                        cx,
                    )
                    .unwrap();
                assert_eq!(reply["action"]["window_id"], 1);
                assert_eq!(reply["action"]["tab_index"], 0);
                assert_eq!(reply["action"]["color"], "#ff5500");
                assert_eq!(reply["snapshot"]["windows"][0]["tabs"][0]["color"], "#ff5500");
                assert_eq!(workspace.tab_meta[0].color, Some(rgb));
                assert_eq!(workspace.snapshot_session(cx).tabs[0].color, Some(rgb));
                assert_eq!(workspace.active, active);

                let cleared = workspace
                    .execute_runtime_command(
                        &RuntimeCommand::SetTabColor {
                            window_id: Some(1),
                            tab_index: 0,
                            color: None,
                        },
                        window,
                        cx,
                    )
                    .unwrap();
                assert!(cleared["action"]["color"].is_null());
                assert!(cleared["snapshot"]["windows"][0]["tabs"][0].get("color").is_none());
                assert_eq!(workspace.tab_meta[0].color, None);
                assert_eq!(workspace.snapshot_session(cx).tabs[0].color, None);
                assert_eq!(workspace.active, active);

                let missing = workspace
                    .execute_runtime_command(
                        &RuntimeCommand::SetTabColor {
                            window_id: Some(1),
                            tab_index: 99,
                            color: None,
                        },
                        window,
                        cx,
                    )
                    .unwrap_err();
                assert_eq!(missing.code, "target_not_found");
            });
            Root::new(workspace, window, cx)
        });
        window.run_until_parked();
    }

    #[test]
    fn closing_last_tab_can_reside_without_preserving_a_terminal_process() {
        for tray in [false, true] {
            assert_eq!(residency_close_action(true, false, true, tray), ResidencyCloseAction::Hide);
            assert_eq!(
                residency_close_action(false, false, true, tray),
                ResidencyCloseAction::Close
            );
        }
    }

    #[test]
    fn keep_session_hides_even_when_tray_is_off() {
        assert_eq!(
            residency_close_action(true, true, false, false),
            ResidencyCloseAction::Hide,
            "tray=false must still hide, never minimize"
        );
        assert_eq!(residency_close_action(true, true, false, true), ResidencyCloseAction::Hide);
        assert_eq!(residency_close_action(false, true, false, false), ResidencyCloseAction::Close);
        assert_eq!(residency_close_action(true, false, false, true), ResidencyCloseAction::Close);
    }
}

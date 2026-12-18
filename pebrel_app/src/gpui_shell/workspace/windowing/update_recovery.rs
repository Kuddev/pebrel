//! Update recovery owns its target-window identities and partial creation retries.
use super::*;

pub(super) fn ready_update_windows(cx: &App) -> Option<usize> {
    let registry = cx.global::<WindowRegistry>();
    let windows = registry.update_restore_windows.as_ref()?;
    // 保存后的普通快照已经包含未确认的恢复目标。等待 provider 确认会使旧更新
    // 快照一直拥有启动优先权，用户关闭的 tab 也会在下次启动时被重新创建。
    // 这里只确认每个窗口槽位已创建；尚未创建的窗口仍保留原票据重试。
    windows.iter().all(Option::is_some).then_some(windows.len())
}

pub(super) fn acknowledge_saved_update(cx: &mut App) {
    if let Some(count) = ready_update_windows(cx)
        && crate::update_download::handoff::acknowledge_restore(count)
    {
        cx.global_mut::<WindowRegistry>().update_restore_windows = None;
    }
}

pub(super) fn open_update_windows(
    sessions: Vec<crate::session::Session>,
    mut ai_events: Option<std::sync::mpsc::Receiver<crate::ai_hook::AiHookEvent>>,
    mut shell_events: Option<std::sync::mpsc::Receiver<GpuiShellEvent>>,
    cx: &mut App,
) -> Result<(u64, u64), ApiError> {
    if sessions.is_empty() {
        return Err(ApiError::new("invalid_update_ticket", "Empty update workspace"));
    }
    let windows = cx
        .global_mut::<WindowRegistry>()
        .update_restore_windows
        .get_or_insert_with(|| vec![None; sessions.len()])
        .clone();
    if windows.len() != sessions.len() {
        return Err(ApiError::new(
            "invalid_update_ticket",
            "Update workspace changed during recovery",
        ));
    }
    let mut first = None;
    let mut failure = None;
    for (index, session) in sessions.into_iter().enumerate() {
        if let Some(id) = windows[index] {
            first.get_or_insert((id, 0));
            continue;
        }
        match open_workspace_window(
            cx,
            WorkspaceStartup::RestoreUpdate(session),
            ai_events.take(),
            shell_events.take(),
            true,
            WindowRole::Regular,
        ) {
            Ok((id, workspace)) => {
                cx.global_mut::<WindowRegistry>().update_restore_windows.as_mut().unwrap()[index] =
                    Some(id);
                first.get_or_insert((
                    id,
                    workspace.read(cx).active_terminal_pane_id().unwrap_or_default(),
                ));
            },
            Err(error) => {
                log::warn!("Could not reopen an updated window: {error}");
                failure = Some(ApiError::new("window_create_failed", error.to_string()));
                if first.is_none() {
                    break;
                }
            },
        }
    }
    if let Some(error) = failure {
        return Err(error);
    }
    first.ok_or_else(|| ApiError::new("window_create_failed", "No update window was restored"))
}

//! Fair delivery of terminal and connection events to their owning view.
use super::{session::SshPresentation, view::TerminalView};
use futures::StreamExt as _;
use gpui::Context;
use pebrel_terminal::event::Event as TermEvent;

#[cfg(all(test, feature = "gpui-test-support"))]
pub(super) mod native_fixture;

pub(super) fn attach(
    mut rx: super::event_mailbox::EventReceiver,
    mut stage_rx: futures::channel::mpsc::UnboundedReceiver<SshPresentation>,
    is_ssh: bool,
    cx: &mut Context<TerminalView>,
) {
    #[cfg(all(test, feature = "gpui-test-support"))]
    let mut rx = match native_fixture::LocalPtyPump::attach(rx, is_ssh, cx) {
        Ok(()) => return,
        Err(rx) => rx,
    };
    cx.spawn(async move |this, cx| {
        while let Some(event) = rx.next().await {
            // 合并同一批到达的事件，避免每个 Wakeup 都独立触发一帧。
            let mut batch = vec![event];
            while batch.len() < 128 {
                match rx.try_recv() {
                    Ok(event) => batch.push(event),
                    _ => break,
                }
            }
            let full_batch = batch.len() == 128;
            let done = batch.iter().any(|e| matches!(e, TermEvent::Exit));
            if this
                .update(cx, |view: &mut TerminalView, cx| {
                    for event in batch {
                        view.process_event(event, cx);
                    }
                })
                .is_err()
                || done
            {
                break;
            }
            if full_batch {
                cx.background_executor().timer(std::time::Duration::from_millis(1)).await;
            }
        }
    })
    .detach();
    if is_ssh {
        // SSH 连接阶段泵：横幅数据源（与旧壳连接卡片同一
        // 上报流，350ms 门槛之类的视觉策略交给渲染端）。
        cx.spawn(async move |this, cx| {
            while let Some(presentation) = stage_rx.next().await {
                if this
                    .update(cx, |view: &mut TerminalView, cx| match presentation {
                        SshPresentation::Stage(stage) => view.apply_ssh_stage(stage, cx),
                        SshPresentation::HostIcon(icon) => {
                            view.apply_ssh_host_icon(icon.as_deref(), cx)
                        },
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }
}

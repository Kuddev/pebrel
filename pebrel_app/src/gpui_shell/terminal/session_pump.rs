//! Fair delivery of terminal and connection events to their owning view.
use super::{event_mailbox::EventReceiver, session::SshPresentation, view::TerminalView};
use futures::StreamExt as _;
use gpui::Context;
use pebrel_terminal::event::Event as TermEvent;

#[cfg(all(test, feature = "gpui-test-support"))]
pub(super) mod native_fixture;

const BATCH_LIMIT: usize = 128;

// The awaited event already occupies the first slot. Snapshot the remainder
// before processing so events triggered by the view stay in the next batch.
fn batch_tail(rx: &mut EventReceiver) -> Vec<TermEvent> {
    std::iter::from_fn(|| rx.try_recv().ok()).take(BATCH_LIMIT - 1).collect()
}

pub(super) fn attach(
    mut rx: EventReceiver,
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
        while let Some(first) = rx.next().await {
            let tail = batch_tail(&mut rx);
            let full_batch = tail.len() + 1 == BATCH_LIMIT;
            let mut done = false;
            if this
                .update(cx, |view: &mut TerminalView, cx| {
                    for event in std::iter::once(first).chain(tail) {
                        done |= matches!(event, TermEvent::Exit);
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

#[test]
fn single_event_needs_no_buffer_and_full_batches_leave_the_next_event_queued() {
    let (sender, mut rx) = super::event_mailbox::channel();
    sender.send(TermEvent::Wakeup);
    assert!(matches!(rx.try_recv(), Ok(TermEvent::Wakeup)));
    assert_eq!(batch_tail(&mut rx).capacity(), 0);

    sender.send(TermEvent::CommandStart);
    for index in 1..BATCH_LIMIT {
        sender.send(TermEvent::PtyWrite(index.to_string()));
    }
    sender.send(TermEvent::Exit);
    assert!(matches!(rx.try_recv(), Ok(TermEvent::CommandStart)));
    let tail = batch_tail(&mut rx);
    assert_eq!(tail.len(), BATCH_LIMIT - 1);
    for (index, event) in tail.into_iter().enumerate() {
        assert!(matches!(event, TermEvent::PtyWrite(text) if text == (index + 1).to_string()));
    }
    assert!(matches!(rx.try_recv(), Ok(TermEvent::Exit)));
}

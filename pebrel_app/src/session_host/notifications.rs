//! Agent endpoints belong to the PTY owner, not to one incarnation of the UI.
//! The controlling UI still owns the normal pane routing and lifecycle gate.
use std::collections::VecDeque;
use std::sync::Mutex;

use crate::ai_hook::AiHookEvent;

static INCOMING: Mutex<VecDeque<AiHookEvent>> = Mutex::new(VecDeque::new());

pub(super) fn enqueue(event: AiHookEvent) {
    let mut queue = INCOMING.lock().unwrap();
    if queue.len() < 256 {
        queue.push_back(event);
    } else {
        log::warn!("session host: hook backlog full");
    }
}

pub(crate) fn drain_hooks(events: &mut Vec<AiHookEvent>) {
    let mut queue = INCOMING.lock().unwrap();
    // Leave room for events from non-hosted panes in the same pump turn.
    let count = queue.len().min(32);
    events.extend(queue.drain(..count));
}

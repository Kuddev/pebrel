# Bound pending cursor invalidations per terminal

## Status
Accepted.

## Context
The [session pump](../../../../../pebrel_app/src/gpui_shell/terminal/session_pump.rs)
drains at most 128 events before yielding. Mouse cursor and blink notifications
carry no values. Their consumers request a refresh or restart the phase against
the current terminal state. Repeating either notification while one is queued
can delay command and hook delivery even on a hidden pane.

## Evidence
On an x86_64 Linux InstaBox VM, Rust 1.97.1 release, two senders queued
10,000 rounds of blink, mouse, wake and program status notifications before
draining. A command start, one hook halfway through, a completion and an exit
were interleaved. The original mailbox held 20,006 events, requiring 157
batches at the current limit. The new mailbox held eight, fitting one batch.
The hook moved from position 10,006 to six. The allocator counted 1,760,532
versus 708 live bytes added during enqueue, excluding channel construction.
These are burst queue sizes, not a measurement of end-to-end latency.

## Decision
Keep one independent atomic flag per invalidation kind in the same shared
allocation. The [mailbox](../../../../../pebrel_app/src/gpui_shell/terminal/event_mailbox.rs)
uses the same mapping when sending and acknowledging events. Both receive
paths release the corresponding slot before delivery, so a later update can
queue another notification while processing is in progress.

## Rejected alternatives
Dropping arbitrary events from a full channel can lose terminal replies,
hooks or exits. One shared flag for different notification kinds can mask
a change that the first consumer does not handle.

## Consequences
Only simultaneous pending invalidations coalesce. The channel still preserves
every ordered event and does not bound their total count. No change to cursor
style, blink interval, PTY input or the pump's batch limit is required.

## Validation
Mailbox tests cover both receive paths, independent rearming, sender clones,
ordered PTY writes, hook delivery, program status, command boundaries and exit.

## Supersedes
None.

## Revisit when
A cursor notification carries transition-specific data or a consumer needs
to observe every intermediate state.

# A completion receipt belongs to the viewed pane

## Status

Proposed for #1347, integrating #1377.

## Context

A completed task is a durable Runtime fact. A completion dot is a notification
that a result has not been viewed yet. Hiding it for the selected tab alone
allowed the same result to reappear every time the user switched tabs.

## Evidence

[The shared tab presentation](../../../../../pebrel_app/src/gpui_shell/workspace/tab_presentation.rs)
uses both the pane state and a separate notification bell. A turn may start and
finish before the watchdog runs. OSC 7501 changes can even share a single read
and a coalesced invalidation, leaving the projected task state unchanged.

## Decision

Use one receipt per terminal pane for the brief check and settled dot. Consume
it only during an active window render of visible terminal output, not during
hidden-window bookkeeping, and not behind an answer reader. A visible unread
result is a separate reason to update a pane; ordinary spinner frames still
skip panes whose visibility is unchanged.

The [OSC store](../../../../../pebrel_terminal/src/program_status.rs) tracks
transitions into done within its existing bounded set of records. A replacement
that only updates metadata keeps its generation. Reports for a new turn rearm
the receipt even if intermediate states were coalesced. Do not synthesize input
or acknowledge protocol results to dismiss a visual badge.

Avoid creating a second tab-wide bell for the focused pane's own completion.
Other notifications, including independent bells from siblings, keep their
existing lifetime. The two layouts use the same projection.

## Rejected alternatives

Clearing every bell on paint would consume unrelated notifications. Clearing
agent state on selection would change programmatic waits and conversation
status. Comparing only watchdog snapshots would miss fast turns.

## Consequences

No persisted badge state, new timers, protocol fields or changes to cancellation,
failure or unproven-stop classification. State remains local to each pane.

## Validation

[Mounted workspace tests](../../../../../pebrel_app/src/gpui_shell/workspace/terminal_activity.rs)
exercise real tab switches, background completion, window reactivation and bell
retention. [OSC tests](../../../../../pebrel_app/src/gpui_shell/terminal/view/program_status/tests.rs)
cover duplicate reports and new completions within a single read.

## Supersedes

None.

## Revisit when

Revisit if the Runtime gains explicit read receipts or tab badges are changed
to summarize all split panes, including invisible ones.

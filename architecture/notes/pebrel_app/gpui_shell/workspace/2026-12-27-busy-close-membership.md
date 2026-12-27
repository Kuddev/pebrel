# A busy close cannot acquire targets while waiting for confirmation

## Status
Proposed in the investigation of #1005.

## Context
A runtime command can add a split while a desktop confirmation is open. The
same window and the same tab can now own different terminal views. Even at a
constant pane count a naturally exited pane can have been replaced.

## Evidence
The [previous guard](2026-12-22-close-target-lifetime.md) correctly followed a
reordered tab and guarded the later session-ID wait. However the tab acceptance
handler closed every current member of that tab. The window handler first
collected its approved terminals and drafts **after** the user clicked OK, so
a new member was treated as approved throughout the subsequent wait.

## Decision
[Close handling](../../../../../pebrel_app/src/gpui_shell/workspace/closing.rs)
records membership before opening the existing busy dialog and checks it before
issuing any shutdown, before session preparation, and again after the window's
asynchronous wait. Only the target tab's members matter for a tab close. A
window close also checks the dirty drafts that survived the document prompts.
Remember entity IDs rather than holding additional PTYs open for the dialog.

## Rejected alternatives
A count check misses replacements. Exact order rejects a harmless reorder or a
natural exit. Closing only some members would silently change the request and
could still destroy work. Blocking all runtime commands is unnecessary.

## Consequences
A stale confirmation dismisses without closing anything; a fresh request can
run the usual checks. Single-pane requests retain their specific pane ID. No
new dialogs, visible controls, storage keys or protocol changes. The guard does
not identify a new command started inside an unchanged terminal, or establish
that a dialog caused the original fourteen closures.

## Validation
[Mounted workspace tests](../../../../../pebrel_app/src/gpui_shell/workspace/terminal_activity/tests/session_failure.rs)
exercise an added split before OK, actual shutdown messages on a second close,
a same-count replacement before window OK, and the existing controls for
session-ID waits, reordered tabs and natural exits.

## Supersedes
None. Extends the earlier guard to the time spent in the confirmation itself.

## Revisit when
A session can be replaced without changing its view identity, or closing becomes
a transaction shared with the runtime dispatcher.

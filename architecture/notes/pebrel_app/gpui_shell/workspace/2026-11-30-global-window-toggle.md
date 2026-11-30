# Global shortcut ownership and ordinary-window recall

## Status

Implemented for native validation.

## Context

The existing global shortcut recalls a dedicated quick terminal. Users also need
a configurable shortcut that hides and recalls the same ordinary workspace while
its terminals and tasks continue running.

## Evidence

`GlobalHotKeyEvent::receiver()` is process-wide. The former quick-terminal pump
consumed every event and matched only one id; adding a second consumer would lose
events. Wayland uses application-authorized portal sessions and activation tokens.

An isolated D-Bus comparison compiled the production portal adapter unchanged.
Separate activation/release streams lost one of eight distinct presses when their
queues were backlogged. A single ordered signal stream passed 30 eight-press bursts,
held-repeat suppression, action/session isolation and cancellation cleanup.

The pinned Windows backend registers `MOD_NOREPEAT`; each pressed event is already
a distinct native activation. Its release event comes from a separate 50 ms key-state
poller, so a release-dependent application latch can suppress the next real press.

## Decision

One GPUI application global owns both native bindings and drains the channel once.
The existing quick-terminal key keeps its setting and default. The new
`window_toggle_hotkey` is empty by default and uses the existing keymap recorder.
Native replacement registers the new key, saves the setting, then releases the
old key. A failed save leaves the previous registration untouched; a failed old-key
release restores the saved selection and reports any rollback error. Duplicate global
keys and configured workspace shortcuts are rejected before persistence. Windows
accepts each native nonrepeating press; other native backends retain held-state
filtering.

A settings recorder also receives already-registered keys from this one service.
The service keeps a weak callback whose owner verifies its row, keyboard focus and
active window before accepting input. Native registered keys use that route once,
so they do not hide the settings window or race a second GPUI key capture. Cancelled,
blurred or closed recorders let later shortcuts resume their normal action.

Wayland reuses the same portal adapter with distinct action ids and sessions.
Each session has one bounded input mailbox and an owned worker. Its single D-Bus
signal stream preserves activation/release order. Settings show a pending state
until the desktop acknowledges registration; the previous accepted session remains
active until replacement succeeds. Failure keeps that session and reports the error
without saving the rejected key. The response must contain the requested action id;
the settings feedback includes the desktop-assigned trigger description. Session ids
and activation tokens remain tied to the action that produced them.

The normal-window action selects the most recently used regular window. A visible
foreground window hides; all other states recall and foreground the same window.
No tab, PTY, window or process is created by this action. Changing or disabling a
shortcut restores any windows hidden through it. Private instances do not compete
for global shortcuts. Mac visibility restoration deminiaturizes before orderFront.

## Rejected alternatives

- A second native receiver: it would consume events belonging to the first action.
- Routing to the quick-terminal window: its independent window and lifetime are
  different from ordinary workspace recall.
- Persisting before desktop registration: the UI could display a saved key that
  never became available.

## Consequences

Settings and the global shortcut service have one asynchronous completion contract.
The service belongs to the application, so closing the initial window does not
remove the shortcuts of other live workspaces. Empty values explicitly disable
bindings; restart reads the same settings keys.

## Validation

Native transaction regressions cover occupied keys and persistence failure during
replacement and disabling. Settings cover opt-in defaults and round trips. Native
window, settings-control, and portal acceptance are required before release.

## Supersedes

The single-action dispatch assumption in `workspace/quick_terminal.rs`.

## Revisit when

GPUI supplies an application-wide global-shortcut abstraction for all backends.

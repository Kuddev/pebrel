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

An independent X11 run observed `FocusOut(NotifyGrab)` followed by ungrab focus
events while `_NET_ACTIVE_WINDOW` stayed on the same Pebrel window. Treating this
as ordinary loss of focus made the shortcut recall an already foreground window.

A native two-window negative control found that hiding workspace B automatically
activated workspace A. Re-selecting MRU on the next shortcut hid A as well. Both
HWNDs survived and all injected modifiers were released. The shortcut therefore
retains its hidden target and recalls that entry without another notification
target selection.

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

The normal-window action selects the most recently used regular window when it
does not own a hidden window. A visible foreground window hides; the next action
recalls that exact window even if the OS activated a different workspace after
hiding it. A closed or externally revealed target releases this ownership. Other
states recall and foreground the selected window directly.
No tab, PTY, window or process is created by this action. Changing or disabling a
shortcut restores any windows hidden through it. Private instances do not compete
for global shortcuts. Mac visibility restoration deminiaturizes before orderFront.

GPUI's X11 adapter at `8088bac944afedf2fc3056bf968fbbcea3cdc87d` ignores temporary grab/ungrab
focus events and still applies normal or while-grabbed logical focus changes. The
component at `54bc901d682800682b039ba8d21cb0345b20ddb2` aligns its five framework references.
This keeps window focus and IME ownership in the platform adapter; the application
does not query the X server synchronously or infer focus from elapsed time.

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
Remove the X11 fork patch when the upstream adapter preserves logical focus across
passive keyboard grabs with equivalent normal/while-grabbed regression coverage.

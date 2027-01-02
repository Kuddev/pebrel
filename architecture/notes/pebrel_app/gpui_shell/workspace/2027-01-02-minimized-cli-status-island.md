# Minimized CLI status island ownership

Superseded in part by [display-paced hover animation](windowing/status_island/2027-01-02-display-paced-hover-animation.md)
and [island question replies](../terminal/confirmation/2027-01-02-island-question-replies.md).

## Status

Implemented and built on Windows; native interaction and visual acceptance remain
required before merging.

## Context

Windows users need CLI activity to remain visible after minimizing Pebrel. The
surface must accept a task click without diverting ordinary keyboard input from
another application, and it must not keep the process alive after workspaces close.

## Evidence

- [TerminalView::sidebar_activity](../../../../../pebrel_app/src/gpui_shell/terminal/view/runtime.rs)
  already combines Agent lifecycle, program state, command failure and OSC progress.
- [The workspace watchdog](../../../../../pebrel_app/src/gpui_shell/workspace/agents.rs)
  keeps those states current while minimized, but deliberately stops its own spinner frames.
- [WindowRegistry](../../../../../pebrel_app/src/gpui_shell/workspace/windowing.rs)
  owns session windows and the existing pane-specific notification restore route.
- Win32 [WM_MOUSEACTIVATE](https://learn.microsoft.com/en-us/windows/win32/inputdev/wm-mouseactivate)
  distinguishes `MA_NOACTIVATE`, which delivers the click, from variants that discard it.
- Transparent pixels do not define the HWND hit region. [SetWindowRgn](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowrgn)
  transfers region ownership to Windows only on success.

## Decision

- Maintain one process-owned GPUI Popup, outside WindowRegistry, runtime window IDs
  and persisted sessions. Only minimized, visible Regular windows contribute tasks.
- Project TerminalView state during the existing one-second process tick. Do not
  add process discovery, Agent lifecycle inference or completion latching.
- Reuse the windowing module's Windows/Unix selection for native capabilities.
  Quick-terminal ownership remains separate; session autosave and island updates
  each use the existing process tick without adding scattered platform branches.
- Order confirmation, failure and input requests before running/completed tasks.
  Keep equal-priority order stable. Anchor to the most recently active eligible
  window's monitor and use its work area and DPI, including negative coordinates.
- The GPUI fork exposes the Windows-only effect of `activate_on_click=false`.
  It preserves first-click delivery and explicit activation; ordinary windows keep
  the default behavior. Popup positioning uses non-activating native coordinates.
- Defer native positioning outside App/Window update borrows: `SetWindowPos`
  synchronously sends move/size callbacks, which must update the GPUI viewport.
  Check the owning window and current geometry before applying a queued request.
- Keep ownership through exit animation. A new eligible task can reverse the exit;
  closing the last Regular window removes the auxiliary window immediately.
- Native failures close the failed surface and delay retry for five seconds.
  An island's own close event must not immediately recreate it.
- Reuse retained SVG assets and motion timing. Stop fallback frames when the
  compositor takes over. Reduced motion paints an ordinary static arc so that
  native compositor animations also stop.
- Use the existing `focus_notification(Some(pane_id))` route for explicit task
  clicks. The island does not submit approvals, answers or terminal commands.

## Rejected alternatives

- A separate web/Tauri/WPF overlay would require a second state and process bridge.
- Reusing the minimized workspace's animation clock cannot keep the visible island
  moving, because the workspace correctly suspends its offscreen frame chain.
- General Windows show/hide and maximized-window activation changes exceed the
  popup requirement. A native probe confirmed that `SW_MAXIMIZE` can change the
  thread's active window even with `WS_EX_NOACTIVATE`.
- A large transparent fixed HWND would intercept clicks outside the compact pill.
  Resize the actual HWND and set a matching rounded region instead.

## Consequences

Status changes and ordinary minimize/restore polling are bounded by the existing
one-second tick. The island does not appear for idle shells, tray-hidden windows
or QuickTerminal windows. Other platforms retain their existing behavior. Live
progress percentages are displayed only when reported by the terminal.

## Validation

The GPUI activation chain, retained rotation ownership, process lifecycle and
region ownership were inspected independently. The Windows product, CLI and hook
built successfully against the pinned forks. The two production-module geometry
tests and the existing i18n contract suite passed.

An isolated Windows instance at 144 DPI verified the top-centered 495 by 90 pixel
compact window, work-area inset, rounded native hit region, tool-window/topmost/
no-activate styles and `MA_NOACTIVATE` response. Restoring the workspace or reporting
all tasks idle removes the island; reporting completion makes it return. Rapid
minimize/restore cycles kept at most one island. The runtime registry kept only the
regular window. Closing that final regular window while an island was present
removed all native windows and exited the process successfully.

The test desktop was locked. Real pointer hover, pin/collapse, scrolling, first
task-click restore and keyboard-focus preservation, and native dark/light visuals
remain unverified. Negative monitor positions and small work areas have geometry
test coverage, not physical mixed-monitor acceptance. Native reduced-motion
switching and non-Windows builds were not exercised.

## Supersedes

None.

## Revisit when

The product requires other platforms, keyboard-focused island controls, or native
minimize notifications with a tighter latency requirement than the current tick.
Remove the activation portion of the fork when upstream GPUI provides equivalent
opt-in first-click delivery and non-activating resize on Windows.

# Limit cursor timer work to visible terminals

## Status
Accepted.

## Context
Hidden terminals continue processing PTY traffic. Avoiding output frames
alone does not prevent a cursor mode change from scheduling a blink timer
and notifying observers, or a scroll from invalidating the mouse cursor.

## Evidence
The old restart path detached a 750 ms timer on each restart and checked
its generation only after the wait. For 32 cursor mode events handled
separately before the first deadline, that path spawned 32 delayed tasks.
A hidden terminal that had already paused blinking could also restart it
from an ordinary output wakeup. Mailbox coalescing does not cover events
delivered in successive batches.

## Decision
The [terminal view](../../../../../../pebrel_app/src/gpui_shell/terminal/view.rs)
owns one replaceable blink task. Hiding drops it and the pending trailing
output frame. Hidden cursor notifications cannot schedule another task or
invalidate observers. The deferred reveal invalidation starts a fresh phase
from the current terminal state, after the workspace has declared visibility.

## Rejected alternatives
Relying on keyboard focus would treat a visible split like a hidden tab.
Suspending the event pump would delay shell commands, agent completion
and process exit. Generation checks alone do not cancel waiting tasks.

## Consequences
The active pane retains its blink interval and idle timeout. Replacing a task
requests cancellation; a stale callback also checks visibility and generation.
Title, status, bell, shell and PTY events keep their existing delivery paths.

## Validation
The simulated clock case in [output tests](../../../../../../pebrel_app/src/gpui_shell/terminal/view/output_tests.rs)
covers pending timer cancellation, 32 hidden wake and cursor event batches,
one reveal notification and the next visible tick. Other cases exercise
hidden command submission, status delivery and session reuse.

## Supersedes
None.

## Revisit when
Blink scheduling moves out of the view or a hidden cursor state change
acquires consumers that require immediate notification.

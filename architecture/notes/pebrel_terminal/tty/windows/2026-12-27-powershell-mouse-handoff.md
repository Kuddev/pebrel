# Return mouse input to the Windows PowerShell editor

## Status

Proposed for the Windows command-return path in #1005. Does not explain a
separate report of multiple panes closing.

## Context

Generation checks can discard unsent mouse events in the PTY writer. They
cannot retract a report already translated into console records. PowerShell
also previously reset tracking only on a small set of exit codes. A normal
exit does not prove that the client drained input or restored its modes.

## Evidence

In a [private Windows console](https://github.com/Kuddev/pebrel/actions/runs/52095390870)
a VT input fixture requested all-motion tracking and SGR encoding. Two moves
produced two `ESC [ < 35 ; x ; y M` reports: key-down records with zero key,
scan and modifier fields, one Unicode unit per record. Even after an explicit
tracking reset, the next editable line displayed `[555;11;12M[555;14;12M`.
Without a reset, subsequent moves after exit 0 or 1 also reached the editor.
A literal `[555;11;12M` looked identical but had no framed report in the queue.
The inbox console on build 20348 also [split a burst](https://github.com/Kuddev/pebrel/actions/runs/52099195021)
after 256 input bytes. After 21 complete motion reports the tail of the next
report contained key-up records and a balanced Shift around `M`. The character
downs still had zero virtual key, scan and modifier fields. Windows 11 ARM64
passed the original contiguous case without that fallback.

## Decision

Use the same nonblank ReadLine acceptance that emits the command start marker.
At the next outermost prompt, turn off application mouse tracking before the
profile can re-enable its own modes. Preserve the existing abnormal-exit fallback.
Do not reset on initial render, a successful redraw or a blank submission.

[The Windows-only adapter](../../../../../pebrel_terminal/src/tty/windows/mouse_return.ps1)
checks for queued keys before PSReadLine resumes. Only the sole attached console
client may consume a complete prefix of synthetic SGR press, motion, wheel or
release records. Accept the inbox host's matching key-ups and paired Shift
wrappers only within a complete report; retain lookahead across peek windows.
Stop at a physical character down, malformed or partial record, different
protocol or ordinary text. Pending input is neither logged nor reinserted.
This does not interpret the editor buffer or history. No application process
can reliably retract a report once the shell has already edited it as text.

## Rejected alternatives

- Flushing input loses real type-ahead. Matching `[555` in a command corrupts
  valid input and cannot distinguish an old report from literal text.
- Resetting on every OSC command boundary also changes programs that use
  shell markers inside their own active UI and misses records already queued.
- Launching a helper on each prompt creates a process on the hot path, changes
  console membership and risks perturbing the last native command status.

## Consequences

The check is local to the managed Windows PowerShell bootstrap. It uses only
PowerShell and Windows console APIs. The common path emits the four existing
mode resets and checks for input. Pending keys can incur a one-time Add-Type
compilation cost per shell. Hosts without this capability retain the mode reset
but skip queue cleanup. Peek and consume assume that the foreground command has
returned and the line editor has not started. The scan stops after 16 windows of
512 records. It cannot distinguish a deliberately injected byte-identical VT
mouse frame from a report. It does not search past user input or wait for a tail.

## Validation

Run the [prompt contract](../../../../../pebrel_terminal/src/tty/windows/test/mouse_return.ps1)
and [private ConPTY test](../../../../../pebrel_terminal/tests/native_mouse_return.rs).
[Independent replay](https://github.com/Kuddev/pebrel/actions/runs/52095876125)
loads the changed bootstrap into the same packaged runtime. Windows PowerShell
and PowerShell 7 both preserve literal and trailing text and reject stale motion
through clean, unclean, error, signal and burst cases. No live user input or
third-party account is needed.

## Supersedes

None. The pre-write generation check still protects unsent events.

## Revisit when

ConPTY can identify and discard a departed client's reports atomically, or
PSReadLine natively consumes these frames without editing them as input.

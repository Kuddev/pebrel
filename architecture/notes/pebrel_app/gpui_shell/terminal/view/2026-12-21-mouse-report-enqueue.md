# Order mouse report submission with PTY mode changes

## Status

Implemented in the GPUI terminal. Windows incident reproduction is outstanding.

## Context

[Issue #1005](https://github.com/Kuddev/pebrel/issues/1005) reports mouse text
in shell history and multiple pane closures. Shell cleanup resets tracking, but
an event can already have passed the view's routing check when the reset arrives.

## Evidence

On `c751788a4`, hover checked all-motion tracking, mapped the point, then mapped
it again and used the latest mode only to choose an encoding. With `1003l`
between those steps, `1006h` still selected SGR even though tracking had stopped.
A full disable/enable cycle can also leave identical bits but different coordinates.
Button gestures checked generation but released the terminal lock before enqueue.
None of these paths requests a pane close.

## Decision

Sample the existing mouse generation before mapping a hover. Check both generation
and all-motion tracking under the terminal lock through input enqueue. Do not mark
a rejected cell as reported. Keep press, drag and release enqueue inside their
existing critical sections, as for wheel reports. The notifier queues bytes; it
does not wait for a PTY write.

## Rejected alternatives

Mode bits alone miss a reset followed by re-enabling. Generation alone misses a
change to drag-only tracking. Filtering text that looks like mouse input would
also discard legitimate typed or pasted text.

## Consequences

A changed-cell hover now maps the point once rather than twice. No new locks,
workers or persistent state. This orders admission, not delivery: it cannot
recall bytes already queued or detect a consumer change with no mode transition.

## Validation

`hover_rechecks_tracking_and_generation_before_enqueue` injects tracking
shutdown, downgrade, tracking restart and encoding restart between mapping and
dispatch. It checks for no stale input followed by a real move in the same cell.
This does not establish the cause of the reported Windows bulk closures.

## Supersedes

None. Extends [application gesture lifetime](2026-10-28-application-mouse-gesture-lifetime.md).

## Revisit when

If input submission starts waiting for transport I/O, move the generation check
to a bounded queue boundary instead of waiting while holding the terminal lock.

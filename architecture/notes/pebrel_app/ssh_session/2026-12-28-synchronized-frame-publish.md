# Publish only committed SSH output and drain a ready frame at its deadline

## Status

Proposed.

## Context

An interactive remote application can send a DEC 2026 synchronized redraw across many SSH packets. The terminal parser holds its bytes until an end marker, a size limit, shutdown or a watchdog. A transport packet is not a displayed frame.

## Evidence

[The local PTY](../../../../pebrel_terminal/src/event_loop.rs) checks how much parser input remains buffered before waking the display. The [SSH pump](../../../../pebrel_app/src/ssh_session/lifecycle.rs) woke it after every batch, even when all of the batch was buffered. Separately, a ready timer could win the receive race and publish partial output just before processing an already queued end marker. These mechanisms can cause unnecessary paint requests and intermediate frames. They do not establish the frequency of either condition on a user's machine.

## Decision

Keep the 64 KiB / 128 message transport limit. Count the actual parser input returned by `feed` across normal and extended data, including generated image markers and excluding stripped startup identity. As for local PTYs, request a redraw only if the buffered tail is shorter than this input. A visible prefix remains publishable in the same batch that begins a synchronized frame.

At an expired deadline, attempt one bounded, nonblocking receive batch before deciding to flush. Do not consume a pending control event out of order. Re-check whether any parser input was committed: the batch may have completed the old frame and started a new one. An additional begin marker alone renews the parser timer without committing the expired frame, so comparing deadlines alone is insufficient. Check expiry before entering the next select so a perpetually ready stream cannot indefinitely postpone recovery. A silent or broken peer still cannot hold the display forever.

## Rejected alternatives

* Suppressing all wakeups while synchronization is active loses a committed prefix or a completed frame preceding a second synchronized update.
* Comparing wire bytes ignores filtering and injected image data.
* Increasing the watchdog or draining until the queue is empty delays recovery and can starve input. A global biased select would also change unrelated input and shutdown scheduling.

## Consequences

No protocol, timeout, thread model or input queue changes. Unmarked output continues using the usual batch boundaries. A timeout is still allowed to publish a partial frame when a matching end marker is not present within the bounded drain.

## Validation

[SSH regression tests](../../../../pebrel_app/src/ssh_session/lifecycle/tests.rs) cover normal and extended data, identity filtering, mixed image frames, a delayed synchronized echo, timeout and exit recovery, queued split end markers, replacement frames, control ordering and the batch cap. The timer-first test invokes the expiry handler directly to avoid relying on random select ordering.

## Supersedes

None.

## Revisit when

Revisit if VTE exposes an explicit commit generation, or if profiling points to a transport without synchronized output markers.

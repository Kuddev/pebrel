# Keep live sessions while compacting hidden scrollback

## Status

Implemented behind the existing opt-in `tab_sleep_minutes` timeout.

## Context

Restarting an idle shell cannot restore process-local variables, partial input or
a live SSH connection. Suppressing hidden paints alone retains a full cell grid.

## Evidence

On an x86_64 Linux InstaBox VM with Rust 1.97.1, a 120-column, 34-row terminal
retaining 10,000 numbered mixed Chinese/English log lines with colored status
text used 31,738,491 live allocation bytes above the input fixture. After
compaction it retained 8,581,291 bytes, including the timing buffer. Five runs
using the test-profile terminal library took 4.2–4.6 ms of total batch work;
a grid scan of the preserved viewport took 18–22 microseconds. This excludes
timer delays, GPU work, shell processes and allocator fragmentation.

## Decision

The view owns one cancellable task per hidden pane. It waits for the selected
delay, then tries the terminal lock once per batch off the UI thread. Output
continues to update the same PTY, grid, selection and scroll position. A busy
terminal ends the pass; later hidden output can schedule another. Revealing the
pane or changing settings cancels the task.

The core skips both the live screen and the current viewport. A cold row stores
characters, attribute transitions and the original width, omitting only the
exact default suffix. Rows without a twofold saving stay dense. The first read
restores one row through a lazy initializer; writes return it to ordinary owned
storage. The serialized row format is unchanged.

## Rejected alternatives

Suspending a process stops background work. Saving a bounded snapshot for a
replacement PTY can discard history and process state. Rebuilding the whole
grid on focus puts recovery cost on the first frame.

## Consequences

Accessing history through search, resize or export can materialize it again.
Decorated or image-heavy rows may remain dense. Storage swaps must not assume
a fixed number of machine words in a row.

## Validation

The row and terminal regressions exercise the displayed region, lazy expansion,
serialization, wrap flags, alternate-screen output, combining text and resize.
The GPUI fixture uses a simulated clock to check cancellation and session reuse.

## Supersedes

None. Cold rows do not participate in replacement PTY startup.

## Revisit when

Trace data shows frequent expansion during background activity, or the dense
row access cost outweighs the retained-memory reduction.

# Bound the work before queued PTY input on a busy output stream

## Status

Implemented for review while investigating #113.

## Context

The local PTY uses level-triggered readiness. On Windows, the reader reposts
readiness after successful reads so a quiet tail cannot be stranded. A poll
can therefore contain several readable records for the same pipe. Resize also
requires parsing old coordinates before reflow and before notifying the child.

## Evidence

A scripted reader returning 4 KiB at a time and eight readiness records per
batch processed 144 reads (576 KiB) before writing already queued input.
Separately, a resize drained all available output without returning to the
message channel. In the production event-loop regression a reader injected two
input messages and a newer grid size after one full batch. The old loop reached
the resize without writing either message.

## Decision

Try the nonblocking writer before parsing if input is fresh. After a short or
blocked write, retain the ordered queue and wait for writable readiness, not
another copy of the same notification. Service one normal read budget per poll.
Keep a pending resize across full batches; poll without sleeping until a short
read allows the commit. Newer grid sizes retain an outstanding PTY notification,
and newer cell metrics are not rolled back by the deferred commit.

A queued child exit has no follow-up poll. Preserve preceding read opportunities
and let explicit final draining continue across full batches until at least a
read buffer's worth has been consumed, or the source goes quiet first. This
avoids an unbounded final drain when another process retains the output handle.

## Rejected alternatives

Increasing buffer sizes does not bound the number of reads before a write.
Resizing immediately on the first full batch would interpret old absolute
cursor addresses in the new grid. Waiting for another readable event after a
full batch can leave a quiet child waiting forever for the resize.

## Consequences

An extra nonblocking poll between full pre-resize batches lets input and
shutdown progress. No timer, new thread or new queue. This retains the existing
requirement to reach a short read before committing the size; continuous output
can still postpone the size change itself.

## Validation

The [event-loop test](../../../../pebrel_terminal/src/event_loop.rs) uses the
production controller with a scripted transport, actual VT parser, a quiet
boundary and absolute cursor addressing. The repeated readiness probe wrote
before the first read after the change. This measures order on synthetic
input, not an end-to-end Windows latency improvement.

## Supersedes

None.

## Revisit when

A transport uses edge-triggered readiness, a blocking input writer, or an
explicit geometry boundary in its output stream.

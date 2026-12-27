# Enforce the local PTY read budget at the transport boundary

## Status
Implemented for review while investigating #113. No measurement of the reporter's
hardware or of overall terminal latency.

## Context
The event loop normally services pending input between output batches. ConPTY's
asynchronous pipe can hold 1 MiB. A reader can return any amount up to the
provided slice, including the whole backlog immediately after a short read.

## Evidence
With 1 MiB of synthetic input the earlier reader consumed the entire backlog
before yielding when the first read returned 1, 4096 or 65534 bytes. The budget
was tested only after parsing. A small read while waiting for the renderer could
also leave a thread repeatedly reading an already empty source.

## Decision
Constrain each read to the remainder of the existing 65,535-byte budget, including
bytes buffered before acquiring the grid. Park on a drained source or a full
slice if the lock is unavailable. Use one budget-sized stack buffer per worker.
Keep ConPTY's independent transport capacity and the child-exit drain target at
1 MiB. The reader's existing level-triggered wake contract services the suffix.

## Rejected alternatives
Checking only after parsing cannot limit one large read. Shrinking only the
scratch buffer still allows an almost-full batch followed by a second full read.
Shrinking the pipe itself could impose backpressure on the child during redraws.

## Consequences
A fully buffered MiB requires 17 parser turns rather than one large locked turn.
This permits input, resize and shutdown service between turns. It is a fairness
tradeoff, not a claim that total parsing time or throughput improved. There is
no new allocation, timer, synchronization primitive or protocol state.

## Validation
[Reader tests](../../../../pebrel_terminal/src/event_loop.rs) check queued input,
resize order, a short read followed by a large one, UTF-8 split at the budget,
recorded bytes and EOF. [Real Unix PTY coverage](../../../../pebrel_terminal/src/event_loop/sync_tests.rs)
checks behavior under grid contention. Windows tests also cover the quiet tail
of a ConPTY pipe.

## Supersedes
Extends [input during output](2026-12-22-input-during-output.md) to oversized reads.

## Revisit when
The local PTY reader adopts edge-triggered readiness or the input/output
scheduler has a different explicit budget.

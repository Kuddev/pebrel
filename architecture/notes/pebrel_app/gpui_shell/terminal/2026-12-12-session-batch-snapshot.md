# Session event batch ownership

## Status
Accepted.

## Context
The [session pump](../../../../../pebrel_app/src/gpui_shell/terminal/session_pump.rs)
awaits the first event, collects ready events and updates the view once.
An isolated wake used to allocate a one-element vector for that update.

## Evidence
On InstaBox x86_64 Linux, Rust 1.97.1 release, the production mailbox and
80-byte event type delivered 100,000 isolated wakes. Counting only batch
collection and consumption, the old loop requested 8,000,000 bytes in
100,000 allocations. The new loop requested none. For 10,000 batches of five
events the totals were 10,400,000 and 3,200,000 bytes. These are cumulative
allocation requests, excluding enqueue, payload construction and GPUI work.

## Decision
Keep the awaited event by value. Collect at most 127 additional events before
entering the view update. Chain the first event and the owned tail in order,
recording exit while delivering the whole snapshot.

## Rejected alternatives
Receiving from the mailbox inside the view update could include newly generated
events in the current batch and change when pending notification slots reopen.
A reusable vector per terminal would retain a burst's capacity while idle.

## Consequences
The single-event case requires no batch buffer. The 128-event fairness limit,
yield delay and exit handling remain unchanged.

## Validation
The pump regression checks empty-tail capacity, ordered writes and the next
queued exit. A separate comparison covered 48 combinations of batch length
and exit position, including both sides of the 128-event limit.

## Supersedes
None.

## Revisit when
The mailbox gains a native batch API or view updates no longer need a fixed snapshot.

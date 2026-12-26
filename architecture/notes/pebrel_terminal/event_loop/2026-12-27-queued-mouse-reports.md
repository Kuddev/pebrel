# Carry pointer report ownership through local PTY backpressure

## Status
Implemented for the GPUI local PTY path. Not a diagnosis of pane shutdown in #1005.

## Context
The pointer event samples mouse negotiation before enqueue. A full writer can
hold the queued bytes across a program exit or tracking reset. When writable
again, the bytes could reach an ordinary shell or a different TUI.

## Evidence
The local event loop originally stored only input bytes and the partial write
offset. After one WouldBlock, turning mode 1003 off then on was indistinguishable
from leaving the same application active. The terminal already tracks that exact
transition in its mouse input generation.

## Decision
Tag only encoded mouse events from GPUI. The private local PTY queue carries the
generation alongside its existing message. Before starting or resuming a write,
compare it with the existing terminal generation and tracking level. A switch
from all-motion (1003) to drag-only (1002) or clicks (1000) deliberately keeps
a press alive. It must still stop queued hover or drag that is no longer
requested. Record the required mode alongside a checked 32-bit report width,
not by examining arbitrary input. Use one
snapshot per write batch because that worker also parses changes of mode. No grid
lock spans a write. If part of a sequence already went out, finish that sequence.
A wheel event can carry several identical reports. Keep the encoded unit length
so that completing a partial report does not forward the next stale wheel tick.
Public messages and standalone transports retain their existing interface.

## Rejected alternatives
Parsing arbitrary input for escape-like patterns would discard literal text and
pastes. Changing the sender's queue order could reorder keys. Cancelling the
suffix of a partial write leaves an unterminated sequence at the receiver.

## Consequences
Queues have additional inline metadata; no extra allocation per tagged event.
Normal key-only batches take no new grid lock. This cannot recall bytes already
accepted by an OS or ConPTY pipe. Standalone SSH and serial adapters have their
own transport lifetimes and are not changed here.

## Validation
[PTY tests](../../../../pebrel_terminal/src/event_loop/sync_tests.rs) retain an
unwritten report through a tracking reset and verify the receiving side gets
normal keys, untagged literal bytes and fresh reports in order. A downgrade test
preserves releases and allows only the still-requested motion. A separate test
exercises writes ending both within and between wheel reports. Windows
application acceptance is distinct.

## Supersedes
None; extends generation checks beyond enqueue.

## Revisit when
A transport exposes atomic per-report writes or a shared negotiated input queue.

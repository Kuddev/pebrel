# Reuse the ConPTY reader during close

## Status

Implemented; Windows native verification outstanding.

## Context

`ClosePseudoConsole` can wait for the host to flush output after the event loop
has stopped consuming it. If the bounded forwarding pipe fills, the native
reader parks and the host cannot flush. Both [PTY drop](../../../../../pebrel_terminal/src/tty/windows/mod.rs)
and [failed shell startup](../../../../../pebrel_terminal/src/tty/windows/conpty.rs)
need a consumer before backend destruction.

## Evidence

The old handoff created a second pipe and a drain thread. [spawn_named](../../../../../pebrel_terminal/src/thread.rs)
expects thread creation to succeed, so resource exhaustion could panic during
cleanup. This is a concrete failure path, not a diagnosis of #1198: the report
does not identify the failing call site.

In [piper 0.2.4](https://docs.rs/crate/piper/0.2.4/source/src/lib.rs), `Reader::drop`
stores `closed` with SeqCst and wakes the writer. On a full pipe `fill_inner`
registers the waker and rechecks closure before returning Pending. An unpark
before park leaves a token. A native read already in progress is **not**
cancelled: it can finish on output or EOF. Its poll may still return a positive
count, but the next fill observes closure. A zero count alone does not identify
which side ended.

## Decision

[UnblockedReader](../../../../../pebrel_terminal/src/tty/windows/blocking.rs) publishes
explicit teardown before taking and dropping the consumer. On zero, the original
worker checks `Writer::is_closed` (acquiring the close store) and the teardown
flag. Only then does it release the forwarding buffer and copy native output to
`io::sink()` until EOF or a terminal error. `Read::chain(io::empty())` remembers
native EOF even if it arrived during close or after earlier bytes in one fill;
a zero-length destination at the ring boundary does not latch EOF. Interrupted
reads retry; Windows broken pipe ends normally.

## Rejected alternatives

- Ignoring thread creation failure can leave the host without a drain.
- Draining or joining synchronously can wait for EOF that requires the caller
  to enter console close first.
- Draining on every consumer drop would retain arbitrary sources unnecessarily.

## Consequences

One shared flag per reader at construction; no extra thread, replacement pipe,
join or native read in the teardown request. Normal reads still fill piper
in place. The existing native close may itself block; this does not add a
close timeout or change worker creation at PTY startup. Native EOF still
requires releasing the parent's copy of the host output writer.

## Validation

The controlled-source tests in `blocking.rs` cover full and idle pipes, worker
identity, interruption, EOF racing close, terminal errors, ordinary drop and
buffered delivery. A Linux arm64 rustc probe using the locked piper source and
an IOCP substitute counted one `spawn_named` at reader creation and zero at
teardown (previously one at teardown). With a 1 MiB pipe, 8 MiB + 13 bytes
matched byte-for-byte normally and were consumed through EOF on teardown.
This is not a Windows host test. The [native lifecycle test](../../../../../pebrel_terminal/tests/windows_pty_lifecycle.rs)
remains necessary for host shutdown and handle recovery.

## Supersedes

None.

## Revisit when

Recheck the wake, closure ordering and zero-count contracts on piper changes,
or remove this handoff if native output no longer uses a blocking reader.

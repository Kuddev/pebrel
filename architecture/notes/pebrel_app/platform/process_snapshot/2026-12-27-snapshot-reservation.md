# Recoverable Windows process snapshot allocation

## Status
Proposed during the #1198 investigation. Does not identify the user’s original caller.

## Context
The process table is queried during agent activity checks, native identity
inspection and close checks. The reported system was under commit pressure.
A maximum inspection size bounds individual requests but does not make them
infallible. The kernel can legitimately require a larger buffer on a retry.

## Evidence
Both verified x64 release ZIPs (2.6.3 and 2.6.6) place the reported offsets at
`+0x31` in a PE unwind range, at a fatal application exit with code 7. That
identifies the termination mechanism, not its caller. Both revisions contain
the infallible query allocation and resize. In an isolated replay with a
synthetic 1,024-row response, refusing just the initial allocation, growth or
first result-vector allocation ended the old process rather than returning an
inspection error. No real machine-wide memory pressure was induced.

## Decision
The [Windows adapter](../../../../pebrel_app/src/platform/process_snapshot/windows.rs)
reserves the aligned native buffer, result rows and decoded names fallibly.
It releases an undersized buffer before requesting the next, retains the 16 MiB
limit, discards partial results and returns an error through the existing interface.

A failed enumeration must not be interpreted as a successful observation of an
idle process tree. For [close checks](../../../../pebrel_app/src/process_tree.rs)
only, retain the existing non-shell foreground warning when no table is available.
A successful table still wins locally. Never create an ancestor or session
identity from a foreground label.

## Rejected alternatives
Returning partial rows could hide a busy process or mislead ancestry checks.
Retrying forever under pressure could stall close and shutdown. A stale shared
snapshot would extend process identity beyond its existing lifetime.

## Consequences
No new dependencies, caches, threads, settings or recovery files. A later poll
can succeed independently. This makes specific allocation failures recoverable,
not arbitrary allocation failure elsewhere in the application or GPU device loss.

## Validation
Native tests refuse both initial and second reservations, check the hard limit,
retry a real enumeration, and preserve names with surrogate pairs and invalid
UTF-16. Shared tests distinguish failed inspection, an idle shell, an observed
busy child and a known running program. An independent allocator replay checks
that a rejected reservation does not abort the adapter and a later call succeeds.

## Supersedes
None.

## Revisit when
The platform provides a different process source or the application adopts a
shared low-memory policy.

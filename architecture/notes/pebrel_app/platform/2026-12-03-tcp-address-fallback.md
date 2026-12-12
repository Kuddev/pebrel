# Try another TCP address while the preferred address is stalled

## Status

Implemented; all four native loopback and controlled-time tests passed on Linux ARM64.

## Context

SSH aliases and proxy servers can resolve to multiple addresses. The existing
single `TcpStream::connect((host, port))` tried them sequentially inside one
20-second operation budget. An unanswered first address could consume the whole
budget before a reachable alternative was attempted. This is one reproducible
connection failure in the network path implicated by #185.

## Evidence

The regression supplies an indefinitely pending preferred address and a working
second address. Sequential attempts exhaust the one-second test budget.
[RFC 8305, section 5](https://www.rfc-editor.org/rfc/rfc8305#section-5)
recommends a 250-millisecond connection attempt delay and overlapping attempts.

## Decision

Resolve once, preserve the resolver's first-family preference, interleave address
families, and start another attempt after 250 milliseconds while one is pending.
An immediately failed attempt permits immediate fallback. An owned Tokio JoinSet
cancels unfinished attempts when a connection wins or the caller cancels.

Direct SSH and network-proxy TCP connections use the same adapter. Their existing
outer deadlines still cover lookup and all connection attempts. SSH handshake,
authentication and user-confirmation budgets remain in the SSH lifecycle.

## Rejected alternatives

- Increase the overall timeout: the alternate address still waits for a stalled
  operating-system attempt.
- Retry only after failure: unanswered packets may not produce a timely failure.
- Detach connection tasks: closed panes would leave background connection attempts.

## Consequences

A connection can briefly own several attempts. Successful completion and
cancellation release the losing sockets. No new dependency, background service,
stored preference or public API is introduced.

## Validation

The controlled-time regression fails with sequential attempts. It checks fallback
at 250 milliseconds and cancellation of the losing future. Additional tests cover
immediate errors, empty results, family ordering and a real localhost connection.

## Supersedes

None.

## Revisit when

Tokio provides an equivalent owned address-racing connector, or DNS discovery
needs asynchronous per-family results instead of the current system lookup.

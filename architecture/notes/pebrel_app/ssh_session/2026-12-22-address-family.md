# Keep AddressFamily on the local SSH TCP hop

## Status

Implemented; verified with synthetic inputs only.

## Context

Issue #185 describes an alias timing out before authentication. Its actual route
is unknown. A local configuration comparison found a narrower discrepancy.

## Evidence

With the same alias, user and host, expanded `addressfamily inet` and `inet6`
produced identical destinations and route key inputs. The fallback parser rejected
both settings. The TCP connector raced both families regardless of that choice.

## Decision

Keep the first matching family in the transient destination. Filter resolved
addresses before scheduling local direct TCP attempts and distinguish that hop
in the pool key, including when it is the first connection to a jump host.
`any` retains the original interleaving and pool identity.

## Rejected alternatives

Preferring one family but retrying the other violates an explicit restriction.
Applying the target's family to a proxy or jump server would constrain a different
host. Extending the timeout cannot correct either problem.

## Consequences

No eligible address follows the existing empty-result error path. No changes to
stored profiles, proxy-side name resolution, or connection deadlines.

## Validation

[Alias parsing](../../../../pebrel_app/src/ssh_session/tests.rs),
[address selection](../../../../pebrel_app/src/platform/tcp.rs) and
[route identity](../../../../pebrel_app/src/ssh_session/route/tests.rs) have
regressions. Isolated Rust tests used synthetic addresses and recorded pool key
inputs rather than opening connections. This does not reproduce the Windows
network environment.

## Supersedes

None.

## Revisit when

A transport can explicitly request a remote address family or the resolver gains
family-specific queries.

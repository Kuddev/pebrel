# Preserve the source address of a direct SSH hop

## Status
Implemented; the original virtual network in #185 is not available locally.

## Context
An OpenSSH alias works in a shell but times out before authentication in the
built-in client. Matching the remote address family alone cannot select a local
source IP on a multi-homed machine.

## Evidence
`ssh -G` preserves `BindAddress`. The expanded parser discarded that line, the
fallback rejected it, and the socket was connected without binding. A local Linux
loopback test using a target at 127.0.0.1 observed 127.0.0.1 by default and
127.0.0.2 when bound to that configured source.

## Decision
Keep the first matching `BindAddress` on the transient SSH destination. The local
[connector](../../../../pebrel_app/src/platform/tcp.rs) resolves it once inside the
existing deadline. Filter incompatible endpoint families and bind a fresh socket
for each attempt. Keep existing address staggering and cancellation. Include the
source in [pool identity](../../../../pebrel_app/src/ssh_session/route.rs) only
for the direct hop, including a directly connected jump host.

## Rejected alternatives
A longer timeout does not select a source. Retrying without binding silently
changes routing. A target's source address cannot be imposed on a proxy or a
socket opened by a different machine.

## Consequences
No configuration migration. Unconfigured connections retain the prior socket and
pool path. `BindInterface` is a separate option and is not emulated by looking up
an interface name as a hostname.

## Validation
Regression cases cover expanded and fallback configuration, first-match precedence,
pool separation, a real local listener and incompatible families. The reported
Windows overlay network still needs a same-machine comparison.

## Supersedes
None. Complements [the address-family decision](2026-12-22-address-family.md).

## Revisit when
A portable interface selector or a separate proxy-source preference is required.

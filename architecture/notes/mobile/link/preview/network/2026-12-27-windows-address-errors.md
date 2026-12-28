# Report Windows pairing address lookup failures instead of aborting

## Status
Proposed. Addresses the specific allocation panic in #610's diagnostic log,
not the speech input report or an attribution of the fast-fail in #1198.

## Context
The desktop checks local addresses when the mobile connection settings open
and when a saved LAN connection needs recovery. The caller already handles
`io::Result`, but the Windows path of if-addrs 0.14 panics on a null result from
HeapAlloc while allocating a temporary adapter list.

## Evidence
The reported panic names `get_if_addrs()`. The locked 0.14.0 implementation,
the transitive 0.15.0 and 0.16.0 all panic at that allocation. The selector
needs only preferred unicast addresses and friendly names, not adapter prefixes.

## Decision
Use [IP Helper](../../../../../mobile/link/src/preview/network/windows.rs) for the
Windows selector. The preview feature enables the already locked windows-sys
0.59 SDK bindings on Windows only. Propagate table or alias failures, free the
native table via RAII, and reserve conversion memory fallibly. Sort in place
without allocating name copies. Choose a preferred alias before deduplicating
an address, then restore the previous Tailscale, route, family and name order.

## Rejected alternatives
Catching an unwind still invokes the panic hook and does not work for aborting
builds. Returning an empty or partial list on failure could switch an automatic
selection or suggest an adapter is absent. Upgrading if-addrs alone does not
address the allocation failure.

## Consequences
The existing address failure path can retry on a subsequent refresh. No changes
to listeners, discovery announcements, credentials or stored preferences. The
independent mdns-sd dependency still has its own interface implementation. This
is not an application-wide guarantee against exhaustion.

## Validation
Windows tests inject two memory error statuses, then
read and release a real IP Helper table. Synthetic rows exercise IPv4 and IPv6
byte order and non-preferred states. [Shared tests](../../../../../mobile/link/src/preview/network.rs)
exercise conflicting aliases, VPN ordering, and preferred routes.

## Supersedes
None.

## Revisit when
A supported portable API can expose the same data with fallible allocation.

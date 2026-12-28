# Recover a cached automatic LAN port

## Status

Proposed.

## Context

The phone remembers the desktop endpoint. Reusing its last port helps reconnects,
but the OS can reserve that port or another process can take it. This can also
happen between stopping a listener for a settings change and rolling it back.

## Evidence

The [LAN endpoint](../../../../mobile/link/src/endpoint/lan.rs) learns the
assigned port from the bound socket. The [connection manager](../../../../pebrel_app/src/mobile_connection.rs)
previously restored a displaced listener using a temporary configuration and
discarded the updated credentials. A replacement port could therefore differ
from both the manager's cached port and the saved endpoint. The endpoint also
started discovery and accepted connections before the configuration write.

## Decision

Only a current port preference of zero permits fallback. Try the cached port
first, retaining the release grace period for a busy socket. On `AddrInUse`
or `PermissionDenied` for a nonzero automatic candidate, bind port zero once
on the same address. Keep fixed ports and unavailable addresses explicit.
Classify permission denial during LAN startup as a port failure.

Prepare the socket and invitation together. Hold the socket through the write
so another process cannot claim its port. Defer discovery and the accept loop
until the manager publishes the saved configuration and handle under one lock.
Rollback prepares only displaced routes. Save the restored configuration if the
forward write succeeded or the restored LAN credentials changed.

## Rejected alternatives

Always choosing a new port makes saved endpoints needlessly unstable. Falling
back for fixed ports breaks firewall expectations. Mapping permission errors
globally would misclassify authentication failures. Saving the old configuration
before rebinding cannot account for a newly assigned port.

## Consequences

The [credentials](../../../../mobile/link/src/preview/lan.rs) retain the actual
port and existing identity. The automatic preference stays zero. A phone using
an old port may need to rediscover the endpoint.

If saving a replacement fails, drop the prepared listener. After cancellation
of a completed write, try to restore the original configuration if the changed
endpoint could not be saved. If compensation fails, keep the last successful
write in memory and stop incompatible routes. Recovery can retry a missing LAN
listener using the saved preferences.

## Validation

The [endpoint tests](../../../../mobile/link/src/endpoint/tests.rs) exercise
occupied fixed and automatic ports, invitation addresses, identity preservation
and restart reuse. The [recovery tests](../../../../pebrel_app/src/mobile_connection/recovery.rs)
check the active and saved endpoints after displacement, failed writes,
cancellation and selected-interface recovery.

## Supersedes

None.

## Revisit when

The desktop changes how it advertises or persists LAN endpoints.

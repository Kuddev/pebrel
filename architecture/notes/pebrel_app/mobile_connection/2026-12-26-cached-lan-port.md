# Recover a cached automatic LAN port

## Status

Proposed.

## Context

The phone remembers the desktop endpoint. Reusing its last port helps reconnects,
but the OS can exclude that port between launches. A denied bind on Windows
surfaced as a credential-store warning while Phone Remote was off and the port
editor was hidden.

## Evidence

Windows returned WSAEACCES (10013) for a port in an excluded TCP range. Binding
port zero on the same interface succeeded. An occupied loopback port reproduced
the failed automatic restart with AddrInUse in the endpoint tests.

## Decision

The current port preference controls fallback. The stored endpoint only supplies
the first candidate. Keep the existing release grace period for a busy port,
then try port zero once on the same interface if an automatic candidate is busy
or denied. Report LAN startup permission failures as unavailable ports and allow
editing a fixed port before enabling Phone Remote.

## Rejected alternatives

Always choosing a new port makes saved endpoints needlessly unstable. Falling
back for fixed ports breaks firewall expectations. Mapping permission errors
globally would change unrelated authentication feedback.

## Consequences

The runtime port policy is excluded from serialization. The existing settings
transaction persists the bound endpoint alongside the unchanged automatic
preference. A phone using an old address may need to rediscover the endpoint.

## Validation

The [endpoint tests](../../../../mobile/link/src/endpoint/tests.rs) cover busy
ports and identity stability. The [settings tests](../../../../pebrel_app/src/gpui_shell/settings_pane/mobile/tests.rs)
cover editing after a failed start. A Windows loopback check confirmed that a
denied fixed port stays fixed and the replacement automatic port survives restart.

## Supersedes

None.

## Revisit when

The desktop changes how it advertises or persists LAN endpoints.

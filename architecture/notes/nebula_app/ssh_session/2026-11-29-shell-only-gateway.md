# Reserve a gateway session for the interactive shell

## Status

Adopted for native SSH host-list sessions.

## Context

Some gateways accept authentication and an interactive PTY, then restrict
additional session channels or end the entire connection on an exec request.
The former startup order spent the first channel on an optional capability
probe. A later shell channel could be refused even though OpenSSH's ordinary
interactive login worked. [Windows host-list report](https://github.com/Kuddev/pebrel/issues/634).

## Evidence

A loopback SSH gateway granting only one session per connection rejected
the second channel with SSH OPEN_CONNECT_FAILED. A second policy disconnected
on exec. Stock OpenSSH logged in with `ssh -tt` and ran `pwd` with both policies.
The probe-first sequence failed with both.

## Decision

Reserve the user's PTY before checking POSIX startup support on a separate
channel. A gateway rejecting that extra channel receives an ordinary shell
request on the already accepted PTY. If the optional probe closes the transport,
reauthenticate once on the same resolved route and request only the PTY and
ordinary shell. Keep this compatibility connection out of the shared pool.
Run the background OS probe only after integrated startup succeeded.
[Shell lifecycle](../../../../nebula_app/src/ssh_session/lifecycle.rs).

## Rejected alternatives

Repeating the same exec on a new connection repeats the gateway's rejection.
Extending a channel timeout cannot recover a session slot or an ended transport.
A vendor banner does not identify which of these policies a server enforces.

## Consequences

A transport ended by the optional probe can require a second authentication.
A shell using the fallback has no integrated startup identity. Normal POSIX
sessions keep their hook and tmux startup paths.

## Validation

A Linux SSH protocol fixture compared the probe-first and reserved-PTY sequences
against the two gateway policies. The reserved PTY returned the `pwd` result
with the single-session policy. A fresh ordinary PTY returned it with the
disconnect-on-exec policy. The product regression exercises both policies through
the native client, verifies terminal input and verifies the fallback pool lifetime.
[Gateway tests](../../../../nebula_app/src/ssh_session/lifecycle/tests.rs).

## Supersedes

None. The [asset PTY check](2026-11-21-asset-pty-before-startup-exec.md)
continues to decide whether integrated startup works beyond a gateway.

## Revisit when

A gateway accepts its interactive shell request and then closes the shell
before sending or receiving any usable terminal data.

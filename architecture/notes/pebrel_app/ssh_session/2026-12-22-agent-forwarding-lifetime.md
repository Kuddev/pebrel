# Agent forwarding is a shell capability, not a pool setting

## Status

Implemented for review for #1301.

## Context

Using a system agent for SSH login does not make the agent available to an
interactive shell on the destination. Users can explicitly request that separate
capability for trusted aliases. The native client can otherwise share one SSH
transport among tabs, file operations and jump channels.

## Evidence

The previous alias resolver discarded the expanded forwarding flag, and the
fallback resolver rejected the directive. Neither shell startup path requested
agent forwarding. The incoming SSH agent channel carries no originating shell
identifier. Keying a pool entry just by the flag would still let another shell
share the grant or outlive its original owner.

## Decision

Honor explicit `ForwardAgent yes` for the system endpoint. Unsupported socket
paths and incompatible agent overrides do not select the default endpoint.
The [shell owner](../../../../pebrel_app/src/ssh_session/lifecycle.rs) skips
both reuse and publication for such connections. Only the final interactive
exec or shell requests forwarding after PTY, host and login checks. An exec
fallback needs a new request. Only the interactive path creates the gate;
initial and reused auxiliary connections, jumps and probes get none.

The [handler](../../../../pebrel_app/src/ssh_session/agent_forward.rs) admits
channels only while that shell retains its lease. Closing it cancels in-flight
relays even if the transport is still referenced. A transport-owned task set
bounds concurrency independently of TCP forwarding. Native connection and frame timeouts
keep approval waits off the packet loop. The relay passes identity queries and
sign requests to the system agent without parsing keys or deciding approval.
Agent administration and extensions are not supported. Waiting for the next
frame and processing it have separate deadlines, so idle time never consumes
an approval budget. Windows does not treat an environment override as the
platform pipe. On Unix the two environment spellings refer to the same socket.
No new credential storage, key export, persistence or background thread is
introduced.

Dedicated panes with identical routing, destination and forwarding options
share only a fixed remote listener's lifetime. A weak registry holds no shell
or agent capability. A successful bind keeps that transport and its jumps
alive until the last listener owner leaves. Dynamic port allocations remain
per-connection. The listener is unregistered before cancellation; a new bind
waits for bounded cleanup without holding the registry lock. Auxiliary handles
must not claim those listeners. Pane-owned completion is tracked separately
in [#1329](https://github.com/Kuddev/pebrel/pull/1329).

## Rejected alternatives

A global forwarding switch would affect unrelated hosts. Forwarding on the
pooled login transport or granting the capability on connection tests could
expose it outside the requested pane. An unrestricted byte tunnel would also
allow remote modifications of local agent state.

## Consequences

Each opted-in shell authenticates independently. The user must trust the
remote host with the ability to request signatures. No server support or
particular vendor prompt is assumed. Software requiring custom sockets or
agent extensions should use its native client.

## Validation

Parser tests cover opt-in, defaults, first match, and unsupported overrides.
Loopback SSH fixtures cover pool isolation, probes, integrated exec and fallback.
In-memory streams cover split frames, ordering, revocation and request filtering.
No real credentials are needed for these tests.

## Supersedes

None. This is separate from [local login authentication](2026-09-19-system-agent-authentication.md).

## Revisit when

The SSH library supplies a channel binding that identifies the remote shell,
or a native agent adapter gains tested support for additional constraints.

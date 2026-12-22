# Bind SSH completion to the live pane and its channel capabilities

## Status

Implemented for review independently of the agent-forwarding feature in #1301.

## Context

Git and project metadata can use an exec channel. File completion uses SFTP.
Activating a direct SSH shell does not guarantee either capability: a gateway
may allow just the interactive channel. A destination name also does not
identify a connection if a pane owns an unpooled transport or another tab has
reconnected using the same alias.

## Evidence

The previous path discarded the pane's transport. Metadata selected a pooled
connection by name. Uncached directory reads called the destination-based SFTP
opener, which can authenticate again. The existing disconnect-on-exec fixture
also shows why an apparently live handle is not sufficient for capability
admission. These are separate from the login and forwarding policies.

## Decision

Capture the already authenticated pane scope and its auxiliary-channel flag.
Pin the request and returned listings to a generation rather than to the alias.
Reject metadata, transcript and SFTP opens after closure or on shell-only
transports. Cancel pending reads with pane or suggestion lifetime, bound the
whole remote query, and recheck the view's current generation before publishing.
Never acquire a replacement connection from the pane-bound path. Preserve the
existing WSL directory sharing and the destination-based API for non-pane callers.

## Rejected alternatives

Publishing dedicated transports in the pool would expose them to other panes.
Selecting the only cached transport with the same name is still ambiguous after
reconnection. An application-wide directory cache keyed only by host and path
could offer stale results before any new read was attempted.

## Consequences

The [pane](../../../../pebrel_app/src/ssh_session/pane_connection.rs) retains
a weak transport reference. No new long-lived transport, daemon or worker is
added. Cached listings expire at the existing TTL, are invalidated at command
boundaries and disappear with the owning completion session.

## Validation

The [completion tests](../../../../pebrel_app/src/completion.rs) cover missing
and replaced owners, cancellation and ordinary non-metadata commands. The
[SSH fixtures](../../../../pebrel_app/src/ssh_session/lifecycle/tests.rs) cover
shell-only hosts and retained SFTP access on permitted transports.

## Supersedes

None.

## Revisit when

The transport exposes a first-class per-channel scope or a server can signal a
capability change after startup.

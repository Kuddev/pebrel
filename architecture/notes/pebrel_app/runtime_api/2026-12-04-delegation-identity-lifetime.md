# Delegations belong to a live provider conversation

## Status

Implemented; focused identity and retirement regressions passed.

## Context

Issue #83 requires results to return to the original calling Agent. A named Agent
keeps its managed identifier and generation across a provider's `/new` operation.
Matching only that managed identity could accept initial-task submission after the
calling conversation changed. The existing UI delivery check would then reject its
result. Pending tasks also occupied their worker slot indefinitely when either
endpoint closed without a completion hook.

## Evidence

The previous managed-identity match accepted different provider session IDs.
Pending registrations were removed on failed submission or matching completion,
but snapshot publication did not remove closed or replaced endpoints.

## Decision

Share one endpoint match across initial-task submission, callback delivery and
pending-task retirement. Match managed identifier, generation and provider kind;
when registration captured a provider session ID, require it to remain the same.
An initially unknown provider ID may become known within the same managed identity.

After publishing the managed identities into an incoming snapshot, retire pending
tasks whose origin or target is absent or replaced. Resolve by pane identity so
moving a live pane between windows preserves its task. This only releases task
bookkeeping; it does not interrupt the worker's running command.

## Rejected alternatives

- Use managed generation alone: `/new` need not restart the managed process.
- Keep abandoned tasks until a timer expires: a replacement conversation remains
  blocked, and closed endpoints cannot produce the required completion.
- Cancel the worker process: the owner closing a pane is not authority to stop
  unrelated work still running in another pane.

## Consequences

Initial tasks reject a replaced caller before submission, and callback preparation
uses the same conversation identity as the final UI delivery check. Missing
completion hooks from closed or replaced endpoints no longer permanently consume
delegation capacity. The scan is bounded by the existing 128-task limit and borrows
snapshot identities.

## Validation

The old identity rule accepted a replaced conversation; its regression now passes
for same/replaced session, changed generation, late provider identity and changed
provider kind. The retirement regression failed before the new pass and now covers
closed caller, closed worker, replaced conversation and unchanged endpoints.
These checks compile the production identity module; full Runtime/GPUI integration
validation remains pending on a host able to build the application.

## Supersedes

Refines the endpoint identity in the existing pane delegation contract and
[initial-task return](2026-12-03-orchestrated-task-return.md).

## Revisit when

Providers expose durable task identifiers that permit completion after a
conversation or process has been replaced.

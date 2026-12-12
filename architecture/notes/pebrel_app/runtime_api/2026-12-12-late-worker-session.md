# Conflicting worker identities after a cold launch

## Status

Accepted.

## Context

A delegated launch can submit its first prompt before the worker reports a
provider session. The receipt permanently records the identity at registration,
while the pane snapshot can subsequently acquire a provider ID.

## Evidence

With the same pane, generation, provider and eligible ingress sequence, the
[completion selector](../../../../pebrel_app/src/runtime_api.rs) accepted an
event for session B when the receipt had no session and the live worker had
acquired session A. Consuming the pending entry prevents A from returning its
own result. A receipt already naming A correctly rejected B.

## Decision

Keep a known registration ID mandatory. If registration had no ID, reject an
explicit conflict between the current worker and the incoming event before
consuming the pending entry. The comparison uses the snapshot and pending
task under the same hub lock.

## Rejected alternatives

Requiring session IDs on every hook could strand a first task on a provider
that omits them. Accepting generation alone ignores an observable conflict.

## Consequences

A conflicting result leaves the task available to the original worker.
No new identity is persisted and the registration receipt remains unchanged.
Hooks without a session still rely on the original pane, generation, provider
and submission sequence when registration did not have a session.

## Validation

The [hub regression](../../../../pebrel_app/src/runtime_api/tests/delegation_submission.rs)
publishes an initially unidentified worker, submits a task, then publishes the
worker's session. It rejects an unrelated answer and checks single delivery
of a later matching or sessionless answer.

## Supersedes

None. Complements [delegation identity lifetime](2026-12-04-delegation-identity-lifetime.md).

## Revisit when

Provider completion events include an authenticated task identifier.

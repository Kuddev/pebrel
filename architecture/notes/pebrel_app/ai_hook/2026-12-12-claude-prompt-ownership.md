# Claude prompt ownership

## Status
Accepted.

## Context
Claude can deliver a tool or stop event after another prompt has started in
the same process and session. Its prompt identifier is distinct from a turn ID.

## Evidence
Session matching alone accepts a late Stop for the preceding prompt.
Without prompt identity two separate identical completions can also collide
in the short deduplication window.

## Decision
Keep up to 64 recent Claude prompt IDs per activity. Bind the first observed
ID and advance on provider-confirmed submissions. Reject known superseded
prompts before ordering. Preserve identity during compaction and include it
in the event fingerprint and reduced remote frame.

## Rejected alternatives
Treating Enter as a new prompt breaks confirmations. Rejecting every unfamiliar
ID breaks clients that miss a submit event. Unbounded history grows with uptime.

## Consequences
Unknown, missing and evicted identifiers follow the existing ordering rules.
Session lifecycle events do not depend on prompt identity.

## Validation
See pebrel_app/src/ai_hook/lifecycle/tests.rs, pebrel_app/src/ai_hook/tests.rs
and scripts/tests/test_remote_hooks.py.

## Supersedes
None.

## Revisit when
Claude provides a monotonic submission sequence across all hook types.

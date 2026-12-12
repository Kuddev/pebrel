# Delegated results across the remote hook frame limit

## Status
Accepted.

## Context
The provider can finish before the next pane snapshot. Remote hook frames also
have a smaller byte budget than the answers a worker can produce.

## Evidence
A finished pane plus StopFailure generated a completed callback. An oversized
answer left the receiver with the completion edge but no worker output.

## Decision
Use explicit failure, cancellation and incomplete outcomes ahead of the snapshot.
Preserve the original completion field when it fits. Otherwise the bridge can
send a separate prefix of at most 4,000 characters, checking encoded bytes again.
Only remote completion events without full output can supply that prefix to the
delegation callback. Label it as truncated inside the escaped JSON string.

## Rejected alternatives
Overwriting the original answer field would present an excerpt as a complete
answer. Raising the frame limit would change the terminal transport contract.

## Consequences
Old receivers ignore the optional field. If even a prefix cannot fit, delivery
of the completion edge still takes precedence.

## Validation
See scripts/tests/test_remote_hooks.py, pebrel_app/src/ai_hook/tests.rs and
pebrel_app/src/runtime_api/tests/delegation_submission.rs.

## Supersedes
None.

## Revisit when
The remote transport can carry complete results independently of hook frames.

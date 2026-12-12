# Built-in commands without a model turn

## Status
Accepted.

## Context
Activity tracks a submitted prompt until a provider hook confirms progress.
Delegation also reserves the worker until that prompt has a result.

## Evidence
Local model selection and conversation resets can finish without a completion
hook. Registering them as tasks can keep the worker busy and let a later,
unrelated answer satisfy the outstanding request.

## Decision
Share the single-line, provider-specific local command check between activity
and runtime validation. Reject these commands before reserving a worker or
launching one for a caller. Direct non-delegated prompts remain available.

## Rejected alternatives
Ignoring all slash commands loses real work such as compaction and custom
tasks. A timeout cannot safely correlate a later completion to the caller.

## Consequences
Local commands do not manufacture a running state or finish existing work.
Only the provider's session facts change conversation ownership.

## Validation
See pebrel_app/src/ai_hook/lifecycle/tests.rs and
pebrel_app/src/runtime_api/tests/delegation_submission.rs for dispatch,
launch preflight, multiline input and model-producing commands.

## Supersedes
None.

## Revisit when
Provider commands change or expose a structured turn-start contract.

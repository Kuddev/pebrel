# Return the first task of a newly launched Agent

## Status

Implemented and covered by Runtime and GPUI regressions.

## Context

Issue #83 reports tasks requiring manual submission and results requiring a second
manual request to reach the calling Agent. Current input handling already submits
Codex through its ordered paste-flush/Enter boundary. Existing named-Agent
delegation also returns results, but orchestration's initial prompt did not
register a delegation and therefore had no completion return path.

## Evidence

- Orchestration waited for an observed idle generation, then dispatched AgentPrompt.
- agent.delegate registered the origin and worker identities, dispatched
  DelegationPrompt, and consumed only completion events received after input
  acceptance.
- Provider and managed identities can change while a new worker is starting.

## Decision

Allow agent_launch to specify origin_pane_id. Capture the calling Agent identity
before starting the worker. After readiness, register the task through the same
helper as agent.delegate and compare the captured identity with the registered
origin before submission. Cancel an unsubmitted registration on identity changes
or dispatch failure.

The successful step receipt includes the delegation receipt. Existing completion
ordering, one in-flight task per worker, deferred delivery while the caller is
busy, and replacement-session rejection remain shared.

Omitting origin_pane_id retains the existing submit-only behavior, including
workflows invoked from an ordinary shell.

## Rejected alternatives

- Infer the origin from the currently focused pane: focus changes during launch.
- Submit once, then call agent.delegate: the second call would repeat the task.
- Poll terminal text for an answer: structured completion already has an owner.

## Consequences

No new transport, worker, persistent state or completion queue is introduced.
Callers request return delivery explicitly using their verified origin pane.

## Validation

Seventeen delegation tests passed, including first-task return, caller replacement
during startup, failed input cleanup, deferred callbacks and duplicate completion.
Thirteen input-submission, five orchestration and one blocking-readiness tests
passed. These checks exercise the actual Runtime and GPUI input contracts with
fixture transports; they do not claim a live hosted-model turn was performed.

## Supersedes

None; extends the existing pane delegation completion contract.

## Revisit when

Providers expose native task correlation that changes delegation ordering or when
orchestration adds another operation that intentionally needs a return callback.

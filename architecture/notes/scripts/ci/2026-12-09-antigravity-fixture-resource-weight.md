# Reserve runner resources for Antigravity session admission

## Status

Implemented for review; complete native CI validates the scheduling change.

## Context

The in-process subagent fixture verifies real transcript and parent-record files
before asserting foreground ownership. Unknown local conversations require a
successful disk verdict within the production 200 ms probe deadline. A timeout
intentionally rejects the event, so successful admission is a fixture precondition.

## Evidence

Windows x64 [job 147964685309](https://github.com/Kuddev/pebrel/actions/runs/48204363059/job/147964685309)
ran 4154 tests: 4153 passed and this fixture failed at its first root session-start
admission. Its transcript contains a non-system first step and its trusted fixture
root contains only four conversations. No subagent marker applies to that root.
The remaining rejection paths are disk acquisition failure or the bounded probe
deadline. The job did not capture the worker's precise rejection stage.

The identical source tree passed the full Windows x64 suite in
[job 147539469438](https://github.com/Kuddev/pebrel/actions/runs/48083912290/job/147539469438),
where this fixture took 3.993 seconds. The main failure took 0.709 seconds.
Nextest launches this test in its own process, excluding another test's paused
probe worker as the cause. These observations support contention during cold disk
admission rather than a deterministic foreground routing regression.

## Decision

Give only the full name of this successful-admission fixture
`threads-required = "num-test-threads"`, following the existing bounded Git and
native hook fixture policy. Keep the production deadline, filesystem validation,
subagent rejection, queue capacity, and foreground assertions unchanged.

The configuration contract enumerates the exact override and checks that the
timeout/queue-full/incomplete-scan fixture retains ordinary scheduling. The suite
still runs without test exclusions or retries.

## Rejected alternatives

- Increase the production deadline: changes listener latency for a CI precondition.
- Retry admission or accept a missing root event: weakens the ownership fixture.
- Reserve the entire native-events module: unnecessarily serializes failure paths.
- Use pathless admission: removes the real transcript-verification precondition.

## Consequences

The semantic fixture occupies the runner's test slots while it executes. Deliberate
worker blocking, queue-full rejection, incomplete scans and ordinary parser tests
continue running under the existing schedule. The resource reservation reduces
test-runner contention; it does not change production admission availability.

## Validation

The native CI contract checks exact scheduling membership and preserves unfiltered
workspace execution, zero retries and doctests. Fresh complete native CI must pass
the ownership fixture and the deliberate timeout/queue-full protection fixture.

## Supersedes

None.

## Revisit when

Successful disk acquisition can be tested independently of wall-clock scheduling,
or native-runner measurements demonstrate safe concurrency within the deadline.

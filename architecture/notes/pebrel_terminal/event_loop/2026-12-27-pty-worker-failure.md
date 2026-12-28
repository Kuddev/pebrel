# Keep PTY thread refusal local to a pane

## Status
Implemented; not a diagnosis of every failure in #1198.

## Context
Windows reports fatal exits under resource pressure. An OS refusal to create a
thread is recoverable, unlike arbitrary allocation failure. The application had
an I/O error path for a failed PTY, but worker startup called `expect` instead.

## Evidence
Both Windows pipe workers and the per-pane poller called an infallible spawn
helper. Failure to register with the poller returned silently. Failure to change
write interest unwrapped the error. A sleeping pane surrendered its saved output
before the last thread had been created.

## Decision
The existing PTY workers use fallible creation. Start both anonymous-pipe workers
before creating ConPTY or the shell so dropping the endpoints unwinds a partial
start. Both application adapters propagate reader creation errors. The GPUI wake
path holds the fresh grid while seeding, and takes the saved history only after
successful spawn. Poll registration failures report the normal failure and exit
events and deregister. Preserve the existing public infallible entry point for
other callers. No new worker, retry loop or persistence change.

## Rejected alternatives
Retrying thread creation without a bound can stall the application. Starting the
Windows writer after the child would require another partial-spawn teardown path.
Consuming a snapshot before the last fallible step would make retry lossy.

## Consequences
A single failed startup need not terminate unrelated terminals. General process
OOM, graphics device resets and the original crash site remain unconfirmed.

## Validation
[Failure fixtures](../../../../pebrel_terminal/src/event_loop/startup_failure_tests.rs)
exercise refused worker creation and initial or subsequent registration errors.
The Windows fixture rejects each pipe thread in turn without starting a user shell.
The [thread test](../../../../pebrel_terminal/src/thread.rs) checks release and retry.

## Supersedes
None.

## Revisit when
Native PTY workers are replaced by a different transport or a captured stack
identifies another resource failure site.

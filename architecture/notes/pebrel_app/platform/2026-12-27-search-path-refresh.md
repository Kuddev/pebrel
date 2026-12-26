# Preserve the Windows search path across refresh and pane setup

## Status
Proposed for the tool lookup investigation in #135. The reported DSH build and
plugin combination have not been reproduced.

## Context
The PTY reads registry data before pane setup. An ordinary user PATH is appended
to the machine path, but a value starting with `%PATH%;` has already included
that previous value. After refresh, the agent launcher also needs to distinguish
an absent key in a complete snapshot from an inherited value in a partial one.

## Evidence
With three synthetic layers (`machine`, `%PATH%;%NODE_HOME%\bin`, `%Path%`)
the old merge emitted four copies of the machine path. After all layers removed
a key, fallback in the local PATH and WSLENV setup could reintroduce the parent
process's stale value. Splitting a deliberately empty path produced one empty
component after the CLI directory. A second application of the pane settings
also changed the process compatibility alias on both Windows CI architectures:
it had been derived from the previous process ID rather than the new one.

## Decision
Recognize only an entire initial self-reference in the [hive merge](../../../../pebrel_terminal/src/tty/windows/environment.rs).
Keep appending ordinary user entries in order. At the [Windows launch boundary](../../../../pebrel_app/src/platform/environment.rs)
make a deliberately missing PATH or WSLENV explicit only after complete refresh.
[Pane setup](../../../../pebrel_app/src/agent_env.rs) prepends the CLI without
creating an implicit empty search directory. Set the current process identity
before generating its compatibility alias, so it cannot lag by one launch.

## Rejected alternatives
Global deduplication would change explicitly repeated entries or reorder tools.
Disabling parent fallback for all launches would break inherited environments
and the existing refresh-failure path.

## Consequences
No schema or registry writes. Existing explicit values and other variables keep
their precedence. The same pane setup contract applies to both desktop shells.

## Validation
Tests cover casing, forward references, all three path variables, absence,
partial path components, unrelated equal values, and applying pane setup twice.

## Supersedes
None.

## Revisit when
The terminal launch API directly carries a complete/delta environment through
all pane preparation stages.

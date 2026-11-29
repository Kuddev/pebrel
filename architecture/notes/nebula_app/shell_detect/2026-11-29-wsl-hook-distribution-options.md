# Keep WSL hook installation on the selected guest

## Status

Implemented for review.

## Context

A Windows pane can run a WSL management command, enter the WSL system guest,
or select a user distribution by name or GUID. Only the user guest owns the
agent configuration that automatic setup may edit.

## Evidence

In v2.6.2, opening a pane for `wsl --shutdown` queued a second
`wsl.exe --exec sh -lc "exec python3 -"`. That helper entered the default
distribution. Selecting a distribution by GUID lost the selector in the same
way. WSL consumes management options on the host, reads a leading legacy GUID
before `~`, and handles `--system` independently of the user distribution
selector. [Microsoft WSL client](https://github.com/microsoft/WSL/blob/f753835d546473f75c813c99093c6afd398cb7e4/src/windows/common/WslClient.cpp)

## Decision

Parse the WSL option region once per query. Management commands have no guest.
Retain the system flag independently of selector order. The hook worker snapshots
a default distribution name before queueing and forwards an explicit GUID and
user to both the snapshot and the apply calls. Directory rewriting uses the
same parser's directory spans, preserving any legacy GUID at the start.

## Rejected alternatives

Dropping a GUID would disable hooks for valid user-distribution launches.
Looking up the default when the queued worker runs could redirect both its
snapshot and its writes after a default change.

## Consequences

System and management launches start no automatic hook installer.
Guest command arguments can contain management flags without changing
the installation target. Features needing a distribution name still require
a named or resolved default distribution.

## Validation

The shell-detection tests exercise management argv, GUIDs, directory
replacement and the guest-command boundary. The Windows hook tests check
the actual helper argv, including the user and distribution ID.

## Supersedes

Extends the [spawn snapshot](2026-09-28-wsl-spawn-distro-snapshot.md) to the
WSL hook worker's distribution selector.

## Revisit when

WSL changes the options that select or start a user distribution.

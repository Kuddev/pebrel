# Restore shell command boundaries in macOS Bash

## Status
Implemented; desktop acceptance is tracked separately from shell tests.

## Context
The default Darwin terminal can launch Bash through `login`. The Linux `--rcfile`
adapter is not a replacement for a login shell and its profile startup.

## Evidence
In the macOS profile restore comparison, both the input mirror and the echoed
line contained the complete synthetic launch. Enter classified it as input to
the preceding command, so neither hook nor native thread identification had a
launch profile to save. The same input was captured on Linux and Windows.

## Decision
For an uncustomized macOS Bash launch, install the existing shell lifecycle
reports from the first prompt. Keep the login invocation, let profiles run, and
do not source the user's rc file a second time. An inherited prompt command or
a profile that replaces it retains ownership.

## Rejected alternatives
Accepting a command-shaped line from a foreground process could persist input
that was never a shell launch. Forcing a different shell would change startup.

## Consequences
An owner-supplied prompt hook can still leave the shell without lifecycle
reports. Foreground input remains subject to the existing capture boundary.

## Validation
`scripts/tests/test_shell_integration.py` checks login status, consecutive command
boundaries, foreground `read`, exit status, and custom prompt ownership over a PTY.

## Supersedes
None.

## Revisit when
Bash provides a login-safe startup hook that can coexist with arbitrary prompt
commands without rewriting user startup files.

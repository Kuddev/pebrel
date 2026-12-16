# Detached Codex command delivery

## Status
Accepted.

## Context
A Linux hook can start a new session and lose its controlling terminal even
while the original CLI is still in the foreground. Codex has no Claude-style
terminalSequence response path.

## Evidence
A detached hook gets ENXIO opening /dev/tty. Without another verified route
the provider can finish while the runtime never receives Stop.

## Decision
Reuse the foreground stdin device checks for detached Codex on Linux. Also
require a same-user ancestor with the original process epoch and executable
matching the native installation at ~/.local/bin/codex. Reconfirm ancestry
and executable before returning the descriptor. Preserve the authenticated
frame, existing write deadline, controlling-terminal and tmux routes.

## Rejected alternatives
An argv match alone cannot verify a native executable. Guessing a terminal
from a PID in the payload, accepting redirected input or scanning unrelated
terminals could route results to the wrong pane.

## Consequences
Other installation paths and wrappers retain their normal transport. A failed
verification does not write to stdout or to another terminal.

## Validation
See scripts/tests/test_detached_codex_hook.py for detached execution on a
private PTY and rejected executable, redirection and background cases.

## Supersedes
None. Extends the verified terminal recovery used for Claude SessionEnd.

## Revisit when
Codex provides a native terminal response for detached hook commands.

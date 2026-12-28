# Runtime tab selection and one-shot PTY environments

## Status

Proposed for Runtime v1.

## Context

An external launcher needs to open an interactive program in the active regular
window. Selecting a window from a snapshot races a focus change. Typing a
command into the resulting shell adds a second race with shell readiness and
requires the launcher to guess quoting rules. Credentials must stay out of both
process arguments and the durable command identity.

## Evidence

- [Window registration and routing](../../../../pebrel_app/src/gpui_shell/workspace/windowing.rs)
  register one handle per window. GPUI exposes one active handle. The activation
  sequence orders historical candidates, including inactive windows.
- [Terminal startup](../../../../pebrel_app/src/gpui_shell/terminal/view/startup.rs)
  freezes a launch identity. [Pane execution](../../../../pebrel_app/src/runtime_exec.rs)
  separately captures a copy of the PTY environment for independent commands.
  Excluding the overlay from the session alone would still expose it to those commands.
- The [administrator handover](../../../../pebrel_app/src/platform/elevation/handover.rs)
  accepts a closed launch request and has no field for an environment overlay.

## Decision

Extend [the strict tab.new contract](../../../../docs/runtime-control-api.md) and
advertise the optional fields on the GPUI Runtime. Match the active handle at
UI dispatch. Only untargeted requests can follow preferences or create a window.
Use the same tab insertion and pane subscription paths for ordinary and Runtime
launches. The overlay travels separately from the session to
[local PTY preparation](../../../../pebrel_app/src/gpui_shell/terminal/session.rs).
For a nonempty overlay, capture independent execution from the base environment
before merging the overlay and injecting protected child identity. The
administrator handover continues to reject unknown fields.

## Rejected alternatives

- A new launch method would duplicate the existing tab creation and receipt rules.
- An MRU fallback could place credentials in a background window the caller did
  not choose. The caller can explicitly handle `no_window`.
- CLI environment flags expose credentials in process listings. The
  [request adapter](../../../../pebrel_app/src/runtime_api/cli.rs) accepts a
  bounded JSON body on stdin or from a file and never echoes malformed values.
- CRT escaping corrupts nested quotes in the single command string after
  `cmd.exe /d /s /c`. The [Windows encoder](../../../../pebrel_terminal/src/tty/windows/command_line.rs)
  preserves that exact form. Rewriting all percent signs would also break
  intentional cmd expansion. Passing the quoted command via a single environment
  reference avoids a second expansion of paired percent signs in a filename.

## Consequences

The receipt acknowledges tab creation. It gives no process readiness or exit
status. Launchers should negotiate support with a resident before sending
credentials. Environment values remain available to the program, its descendants
and authorized process inspection. Programs can print them. Explicit shell command
text remains shell syntax. Restoring or duplicating a tab reuses its saved argv
without replaying the one-shot environment.

## Validation

- [Parser and authenticated loopback tests](../../../../pebrel_app/src/runtime_api/tests/tab_launch.rs)
  check bounds, redaction, feature/schema agreement and validation before dispatch.
- [Executable CLI tests](../../../../pebrel_app/tests/runtime_request_cli.rs)
  check stdin, file input, arguments, output and rejection against an isolated peer.
- [Window and native child fixtures](../../../../pebrel_app/src/gpui_shell/workspace/windowing/tab_launch_tests.rs)
  exercise focused and new windows, disk restore, duplication and independent children.
  On Windows the ConPTY fixture checks both the intended file and decoys, including
  Unicode, spaces, a single percent sign, a defined `%NAME%` path component and
  quoted command arguments. Windows filenames themselves cannot contain quotes.

## Supersedes

None.

## Revisit when

Callers need confirmed process startup, remote environments, or a different
privilege boundary for the launched child.

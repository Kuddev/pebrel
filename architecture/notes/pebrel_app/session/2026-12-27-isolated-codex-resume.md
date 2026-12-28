# Keep an explicitly isolated Codex launch isolated during recovery

## Status
Proposed while investigating #633.

## Context
An interactive client can explicitly opt out of a shared daemon. The choice
belongs to the launch, not to the thread ID. A selector like `resume --last`
is not the identity of the thread selected by that client.

## Evidence
The [0.162.1 client](https://github.com/openai/codex/blob/rust-v0.162.1/codex-rs/cli/src/main.rs#L3931-L3944)
accepts the isolation flag on either side of `resume`. The previous literal
parser returned an unreconstructable launch even when Pebrel had independently
verified the pane's exact thread. With no ID, the native chooser could not open
for that invocation either. The original report used an explicit isolated
command to recover after conversations were misattributed by a shared server.

## Decision
The [launch grammar](../../../../pebrel_app/src/session/launch_options.rs)
retains one literal `--no-daemon` only for Codex. Like an earlier thread ID,
`--last` on a resume without a specified thread is consumed, never persisted
or emitted. Revalidate options on disk. [Recovery](../../../../pebrel_app/src/session.rs)
uses the confirmed identity, or the existing native chooser if isolation and
an optional profile are the only options. Restrictions still require an exact
thread. Unsupported command lines stay unreconstructable.

## Rejected alternatives
Do not impose a client flag on all invocations: shared-server features and old
clients can require different behavior. Do not infer identity from a recent file,
current directory, or a daemon's inherited environment. Do not replay `--last`
when multiple panes can be restoring simultaneously.

## Consequences
No schema migration. New snapshots use the existing canonical arguments. Old
snapshots with no options retain their existing behavior, and opaque launches
remain opaque. No shared-daemon event is retargeted and no permission option is
added. This does not recover IDs lost before capture or establish a binding for
arbitrary detached clients.

## Validation
Tests cover mixed flag positions, direct launchers, invalid or duplicate flags,
forged options, profile and sandbox scoping, nine reordered tabs across two
saves, and the [shell submission boundary](../../../../pebrel_app/src/gpui_shell/terminal/view/startup_command.rs)
with and without an ID. The released 0.162.1 CLI help was checked in isolation;
no user credentials or conversations are required.

## Supersedes
None. Extends [launch options](2026-12-01-agent-launch-options.md).

## Revisit when
A shared client provides verified per-terminal thread metadata or the CLI
changes its launch flags.

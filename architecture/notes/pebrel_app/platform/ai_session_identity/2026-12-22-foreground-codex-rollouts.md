# A background job cannot supply the foreground Codex rollout

## Status

Implemented for the Linux and WSL fallback probe while investigating #633.

## Context

An attached but backgrounded job can retain the same pane environment, terminal
and session as the foreground client while holding a different rollout open.

## Evidence

In an isolated two-project fixture with matching pane and instance IDs, both
rollouts were returned when only one process group was foreground. With a
background holder alone, its rollout was accepted even when neither job was
in the foreground.

## Decision

Require the existing Linux process snapshot's foreground designation as well
as the terminal/session match. In the guest shell, compare positive process
group and terminal foreground group IDs before inspecting open files. Keep the
metadata, filename and ambiguity checks. This is not a hook-routing change.

## Rejected alternatives

Choosing the newest file or matching only the working directory cannot prove
ownership. A process leader's PID is not necessarily its job's group ID.

## Consequences

A background client can no longer supply a new conversation ID. An unattached
shared daemon remains unassigned without a verified client-to-thread link.
There is no new process scan or persistent mapping.

## Validation

`guest_probe_follows_the_foreground_job_across_projects` uses synthetic proc
records, two valid TUI rollouts, foreground changes and absent foreground groups.
The existing native PTY and detached-daemon tests protect other boundaries.

## Supersedes

None. Extends [detached ownership](2026-11-12-detached-codex-session-ownership.md).

## Revisit when

The provider exposes an authoritative client-to-thread link or foreground
ownership is not available for an otherwise verified interactive session.

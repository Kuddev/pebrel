# Restore the launch mode of the exact foreground conversation

## Status

Candidate for desktop cold restore.

## Context

A provider's resume verb selects a conversation. It does not necessarily select
the model, sandbox, tool restrictions, or print mode used by the original process.

## Evidence

`claude -p` selects print mode; `codex -p work` selects a named profile. A single
interpretation of `-p` cannot restore both. A Claude hook may report a permission
mode different from the one requested when its process started.

## Decision

Capture a direct CLI's recognized literal options on shell submission. Bind them
to the foreground provider and discard them at command end. Restore them only
with the saved identity. Prefer the most recent same-session Claude hook mode to
a startup mode; a missing mode is not a revocation. A bare Codex profile can still
open the native chooser. Sandbox and approval options require the exact thread.

A Claude print session needs fresh input. Stage its resume command at the restored
prompt without sending Enter. This avoids replaying an old request or resuming a
deferred tool without new input. Editing the line into a different command releases
the staged session identity.

## Rejected alternatives

Saving the entire command could replay a prompt or a second command. Dropping
an unknown restriction could restart with more permission than the user chose.
An unrecognized option on a supported direct invocation makes automatic replay
unavailable instead. The application does not modify OS privileges.

## Consequences

The optional snapshot field is separate from the previous Codex profile field.
Older snapshots still use the existing recovery path. The current option grammar
applies to Claude, Codex, Gemini, and OpenCode; other clients retain their native
session-specific resume adapters. Explicit executable tabs retain their literal argv.

## Validation

The launch option tests check the two meanings of `-p`, mode changes, tool filters,
unsupported input, and isolation by provider. The GPUI regression serializes a
Claude pane, reloads it, and checks the bytes sent to the new shell.

## Supersedes

None. Extends the [Codex profile decision](2026-12-01-codex-profile-restore.md).

## Revisit when

A provider can report its effective launch state and exact session identity directly,
or supports resuming a mode that is not represented in the literal grammar.

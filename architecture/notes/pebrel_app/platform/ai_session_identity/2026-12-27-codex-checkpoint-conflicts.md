# A stale Codex handle cannot overrule the live thread footer

## Status
Implemented for GPUI checkpoint delivery and hook indexing. Not a solution to
attributing arbitrary threads of a detached app-server.

## Context
A foreground Codex process can change conversations without changing its PID,
command epoch or pane. A probe started before the switch may return afterwards.
A lifecycle event can separately identify a runtime group, not a rollout.

## Evidence
Replaying a result containing only rollout A with a supported empty composer
showing thread B returned A. The two-file case already rejected an unrelated
footer. Separately, when a probe had supplied the identity, the pane kept its
native ID but the history index still received an unconfirmed lifecycle ID.

## Decision
At successful [probe delivery](../../../../../pebrel_app/src/gpui_shell/terminal/view/runtime/codex_checkpoint.rs),
compare any unambiguous UUID in the existing native footer with the owned
candidates, including singletons. A mismatch can invalidate a probe-derived
checkpoint; it cannot introduce a new ID. Keep pending cold recovery and hook
ownership intact. Ordinary model status text and drafts are not UUID evidence.
Use the same eligible [hook identity](../../../../../pebrel_app/src/gpui_shell/terminal/view/agent_activity.rs)
for the history index, recovery and live state. A lifecycle-only event still
updates activity, not the list of resumable threads, after a native probe.

## Rejected alternatives
Trusting a footer alone or assigning files by cwd can mix panes. Discarding
singletons without any footer would break default clients that hide the ID.
Clearing entries from old indexes cannot reliably distinguish legitimate
cross-project resumes from previous misattributions.

## Consequences
One existing visible-grid snapshot is now also taken on successful singleton
probe delivery, not on each frame. No additional process scans, index formats
or background workers. No recovery of unowned conversations is attempted.

## Validation
The mounted terminal regression returns the pre-switch handle while the new
ID is visible, checks the durable and runtime identities, then returns both
owned handles. It also preserves a pending cold resume. Separate tests cover
legacy singleton fallback, invalid status lines and group-only hooks.

## Supersedes
Extends [in-pane thread switches](2026-11-20-codex-thread-switch.md) to
conflicting singleton evidence.

## Revisit when
A provider exposes an authoritative foreground-thread change event.

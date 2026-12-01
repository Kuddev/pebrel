# Separate automatic administrator workspaces

## Status

Implemented for review on 2026-12-01. The stable implementation passed actual
Windows x64 and ARM64 product round trips; main integration validation is pending.

## Context

Issue #1134 reports that an administrator launch on Windows 2.6.3 never restores
its tabs after exit, restart or power loss even with session restoration enabled.
The ordinary-session isolation rule also prevented any automatic administrator
checkpoint. The update transaction was the only persistent privileged snapshot.

## Evidence

The stable startup passes elevation as a request for one fresh terminal. Startup
geometry returns before loading a privileged window, and SessionPersistence skips
its normal writer whenever elevation is detected. PR #1083 removes these guards
but would make ordinary and administrator windows replace the same session.json.
Its review requests separate ownership and preservation of update handoff.

## Decision

Keep ordinary automatic workspaces in the existing profile session.json. Resolve
administrator automatic storage from the real process token into a separate
PebrelAdminWorkspaces root under the native ProgramData known folder. The existing
administrator update adapter and this new consumer share one protected-directory
implementation with separate namespace roots. Keep the update namespace, scope hash
and permission policy intact.

The native scope includes token SID and canonical executable/configuration paths.
Administrator/SYSTEM ownership, protected DACL, high integrity label, persistent
ACL filesystem and reparse-point/ancestor checks remain authoritative. Ordinary
writable snapshots are never imported into administrator startup. Cache only a
successfully prepared path for the process; checkpointing does not repeat native
ACL validation. Temporary files inherit the protected directory's permissions and
are atomically replaced using the existing state writer.

Route automatic load, checkpoint, final save, boot-attempt recording and crash-loop
quarantine through the selected store. Plain startup restores that store; explicit
command/directory, hold and elevated handover launches keep their fresh-window
semantics. Explicit independent instances on main remain unsaved in both
privilege scopes and never load either automatic store. Geometry is read from the same selected snapshot. An armed administrator
update receives its existing transaction checkpoint in addition to the automatic
workspace; ordinary update reads retain their ordinary-file contract. Both writes
are attempted even if one fails. Track which sink saved the current snapshot and
retry only the unsuccessful sink, including unchanged or empty-checkpoint retries.
Bind update acknowledgement to a monotonic snapshot revision: returning from B to
an already saved A still rewrites an update that accepted B. An unarmed check
also acknowledges its current revision and keeps unchanged checkpoints free of I/O.
Report both failures when both stores fail; a failed final save never latches quit.

## Rejected alternatives

- Removing elevation checks while retaining one profile snapshot: two privilege
  scopes overwrite each other's tabs and ordinary bytes become startup authority.
- Using a new filename in the ordinary settings folder: ordinary processes could
  still replace the privileged startup commands.
- Reimplementing Windows ACL creation for sessions: duplicates the already audited
  update policy and its native error handling.
- Using scheduled-workspace.json for every checkpoint: conflates user startup state
  with the lifetime and authorization of a particular update transaction.

## Consequences

Ordinary and administrator windows restore their own layouts. Administrator
snapshots from previous versions do not exist to migrate. Changing executable or
configuration scope chooses another protected store. A permission or token-query
failure is logged and returned to the save caller; it never selects ordinary
storage as a fallback. Other administrators and SYSTEM remain trusted, matching
the existing update directory policy.

## Validation

Focused tests exercise token-selection failures, separate persistence in both close
orders, checkpoint recovery before final exit, and preserved scheduled-update
snapshots. Existing protected-directory tests retain actual Windows creation,
owner/DACL/integrity rejection and inherited labels. Release acceptance must run
these tests on Windows x64 and ARM64 and exercise ordinary and elevated product
save/restart and forced-termination recovery with independent synthetic profiles.

## Supersedes

Extends the ordinary-session isolation decision in
[the elevated residency note](../../gpui_shell/workspace/windowing/2026-11-27-elevated-residency.md)
by adding a distinct protected automatic workspace. Control-plane and resident
handover isolation remain with their existing owners.

## Revisit when

Profile identity, explicit independent-instance policy or Windows privilege
boundaries change, or session persistence adopts a shared process owner.

# Acknowledge update recovery after persisting its current layout

## Status

Implemented for validation.

## Context

Closed tabs reappeared after restarting 2.6.6. The ordinary session contained
current edits, but an unacknowledged update ticket retained startup precedence.

## Evidence

`ready_update_windows` waited for every provider identity to be confirmed.
`SessionRecovery` deliberately keeps an unconfirmed target in workspace snapshots
while withholding its live identity. These two contracts left an update ticket
pending indefinitely when a CLI supplied no usable identity. `restore_ticket`
then replayed its original layout instead of the newer automatic session.

## Decision

After all target window slots have been created and the current combined session
has been saved successfully, acknowledge the update ticket. Pending provider
targets and failed launches remain durable in the ordinary or privileged session
store and retry through normal startup. Window creation failure retains the
missing slot and its existing bounded update retry.

All successful checkpoint, explicit tab close, last-window close and quit saves
share this acknowledgement boundary. A failed save never acknowledges a ticket.
Live agent identity still requires its existing hook or native probe evidence.

## Rejected alternatives

- Deleting the user's old update files treats only one occurrence.
- Treating a submitted resume command as confirmed identity weakens ownership.
- Updating an old installation snapshot introduces a second mutable session store.
- Waiting for provider confirmation lets an unrelated unidentified agent undo
  deliberate tab closures.

## Consequences

The latest successfully saved workspace owns subsequent startup. The original
update snapshot remains available as installation evidence. No persisted format,
provider identity rule or cross-privilege boundary changes.

## Validation

The existing recovery tests retain missing-slot and duplicate-window checks.
A regression closes one restored tab while another agent remains unconfirmed,
saves on quit, and checks both the remaining recovery identity and eligibility
to acknowledge the obsolete ticket. Existing ticket tests cover replay rejection
after acknowledgement.

## Supersedes

The requirement that surviving provider sessions be ready before acknowledging
an already durable layout in the 2026-10-21 privileged-recovery decision.

## Revisit when

Workspace snapshots stop preserving pending recovery targets or window creation
becomes asynchronous after its registry slot is marked created.

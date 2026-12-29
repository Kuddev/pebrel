# Native hooks follow the local Session Host

## Status

Proposed for hosted local PTYs.

## Context

An Agent inherits its hook address when its shell starts. The PTY can outlive
the UI that supplied that address. Reattaching a window cannot update the
environment of a running Agent.

## Evidence

The [helper](../../../../pebrel_hook/src/main.rs) retries the inherited address.
The [Unix listener](../../../../pebrel_app/src/ai_hook/unix.rs) allocates a private
directory and the [Windows listener](../../../../pebrel_app/src/ai_hook/windows.rs)
uses the process ID. Both addresses change on UI restart. The
[Windows host image](../../../../pebrel_app/src/platform/session_host.rs) runs
outside the installation directory containing the helper.

## Decision

Start the existing native listener once in the Host before other workers.
The [adapter](../../../../pebrel_app/src/session_host/hooks.rs) replaces both pipe
aliases per PTY and keeps a usable installed helper. Discard ambient remote
hook tokens before starting the listener. A refreshed Windows environment
can supply the outer token again, so keep its digest to reject that value
while preserving the new pane's WSL token.
The Host owns listener shutdown. Direct launches retain their UI listener.

Only the authenticated controller may receive a normalized event. Check the
event and nested attention pane against the attached pane. Preserve kernel
PIDs, provider identity and the original receipt time for duplicate detection.
Allocate the UI's next local sequence on decode, sharing the
[parser counter](../../../../pebrel_app/src/ai_hook/protocol.rs). Remote process
and context claims and remote-only partial output stay outside this format.

## Rejected alternatives

Rebinding a previous UI's pipe risks cross-instance delivery. Passing raw
provider input would repeat normalization and lose the live peer's kernel
identity. Reusing a Host sequence can put a new answer behind a UI inbox's
last accepted event.

## Consequences

Each Host has one native listener. The event can include an answer or redacted
attention context. Keep it out of logs, inventory and observer frames.
Future changes to normalized fields need compatibility review for older Hosts.

## Validation

The [adapter tests](../../../../pebrel_app/src/session_host/hooks.rs) cover pane
mismatch, redaction, local sequencing, process metadata and helper precedence
under Unix and Windows environment rules.

## Supersedes

None.

## Revisit when

The provider helper supports authenticated per-pane endpoint discovery or the
controller protocol changes its compatibility boundary.

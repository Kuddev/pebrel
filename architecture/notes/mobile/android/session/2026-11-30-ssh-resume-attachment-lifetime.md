# SSH resume and attachment ownership

## Status

Implemented; independently reviewed and verified with Android native acceptance.

## Context

A mobile report described reconnecting after opening an attachment picker or
briefly leaving the app, with the first selected file lost. The report did not
identify a platform. This change addresses the Android code path demonstrated by
the repository regression; it does not infer the reporter's device.

## Evidence

`SessionRepository.foregroundChanged` ran `query("exit")` with a five-second
outer deadline. Native discovery uses a single bounded queue. Opening and reading
one exec channel can each take four seconds; background multiplexer checkpoints
and foreground discovery share this queue. A responsive connection can therefore
miss the outer deadline without any failed network round trip.

The production-repository regression at `72f9ac3d`, run `46362769864`, failed
only the healthy-session/blocked-discovery case. The other 15 lifecycle and
transfer tests passed. The failed assertion observed the existing terminal being
closed when the app returned to the foreground.

The attachment picker, transfer state, cancellation effect and completed-path
insertion were all tied to a `TerminalSession`. Reconnecting intentionally
replaces that object. `SessionRepository.openSsh` already retains the same
`SftpClient` and routes it to the current connection, so cancelling the view's
upload on that replacement defeats the transfer's existing recovery contract.

## Decision

Use a separate bounded native probe lane and an acknowledged SSH global
keepalive request. It runs alongside terminal IO, discovery and SFTP. Its native
deadline and session cancellation remain bounded. A disconnected protocol worker
cannot report a successful ping merely because its reply sender was dropped.
The repository retains its foreground/connection-generation guards before
reconnecting.

Own a pending picker and upload by tab id plus its stable SFTP owner; a local tab
continues to use its terminal identity. A picker result received during recovery
waits for that same owner's ready state. An upload keeps its existing SFTP resume
identity across a terminal replacement. Closing or switching the tab rejects old
picker results and cancels old work. A completed path belongs to the tab's draft,
including if a later connection transition is already underway.

## Rejected alternatives

- Increasing the outer query timeout retains dependence on unrelated commands
  and delays detection of an actual broken route.
- Skipping all resume checks preserves dead sockets after a network change.
- Reopening the picker on reconnect discards the user's first selection.
- Recreating a transfer client per terminal would lose confirmed upload offsets
  and permit ambiguous acknowledgement handling to diverge from normal SFTP.

## Consequences

JNI gains one probe method. No new dependency, credential access, SSH login or
interactive shell input is added. The pending document remains bounded by the
existing upload limit and a five-minute readiness wait. Cancellation continues
to close only the owned upload handle, not the SSH terminal.

## Validation

`SshResumeLivenessTest` covers a blocked discovery worker, a network failure signal
and cancellation when leaving the foreground. Native ownership tests exercise a
full discovery queue and error/cancellation propagation. `TerminalAttachmentFlowTest`
delivers an OpenDocument result through the real Compose action and covers
reconnection before selection returns, upload recovery, picker/upload cancellation,
closing a tab and switching to another tab. Native Android execution is recorded
in `ad74eac8` run `46383100226`: 22 Android cases, two exact old-flow
failures and 14 Rust cases passed their required outcomes. The latter includes a
real SSH loopback with blocked discovery and a blackholed route. Optimized Preview
run `46413894179` passed four real Activity/DocumentsUI/OpenSSH cases; its final
artifact retrieval failed after APK cleanup removed the private screenshot path.
The follow-up passed all four native cases and stored images in a public test
directory. Run `46433361860` then reused the stable APK and waited for the picker
and upload dialog to close and the visible draft to settle. Its first-upload and
reconnect-upload images were independently opened and showed the attachment path
and success message. The conversation screen's outer ownership was reviewed;
native UI cases exercise the terminal and Files entry points sharing the action.

## Supersedes

None.

## Revisit when

The SSH engine supplies a shared cancellation-aware liveness API or attachment
ownership moves to an application-level transfer service.

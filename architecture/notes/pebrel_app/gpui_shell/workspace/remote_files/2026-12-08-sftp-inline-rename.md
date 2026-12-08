# SFTP inline rename ownership

## Status

Implemented for the GPUI remote files drawer.

## Context

Issue #970 adds file and directory rename to the SFTP drawer. The drawer has its
own `SftpBrowseSession` and path based per-pane snapshots, while the older
`SftpController` owns bulk transfer state. A rename must update the visible
listing without allowing a late network result from another pane or directory
to replace current UI state.

## Evidence

- `RemoteBrowser` validates pane, destination and navigation generation before
  applying directory listing results.
- `SftpBrowseSession` already serializes directory reads and retires a session
  when a cancelled read cannot safely finish its directory handle.
- `SftpSession::rename` is a server-side metadata operation. The pinned client
  exposes the primitive directly; downloading and re-uploading would violate
  the SFTP drawer's large-file workflow.
- The issue maintainer requested that same-name behavior initially preserve the
  original entry and report an error until overwrite behavior is verified across
  servers.

## Decision

Keep inline rename state and its task in `RemoteBrowser`, with a request id in
addition to the existing pane, destination, path and generation checks. The
request uses the browsing SFTP session to check the current directory, reject a
same-name sibling, call server-side `rename`, and read the directory again.

The UI exposes rename through the remote list's `RemoteFiles` key context and
row context menu. The filename body is selected for ordinary files while the
extension remains outside the selection; directories and extensionless names
select the full name. A successful result replaces the current entries and
maps the selected/focused old path to the new path. Failures leave the prior
entries and selection in place.

## Rejected alternatives

- Reusing `SftpController::rename` from the GPUI drawer: that controller has a
  separate snapshot and wake lifecycle for bulk transfers, so it cannot safely
  publish into `RemoteBrowser`.
- Copying the entry to a new remote path and deleting the old one: it moves data,
  breaks large-file expectations, and has different failure semantics.
- Allowing the SFTP server to decide overwrite behavior by default: server
  implementations differ, and accidental replacement is not acceptable for
  the first UI integration.
- Storing an editor by row index: listings can be replaced or sorted while a
  request is pending, so the editor and result use stable remote paths.

## Consequences

Rename is available for files and directories, but not the synthetic parent
row. F2 is consumed by the remote list context before the global tab rename
handler. The existing upload conflict dialog remains unchanged; overwrite and
keep-both rename policies require separate cross-server validation.

Changing directory, pane, destination or view invalidates the rename request.
The current list stays visible during errors, and the bottom status line carries
localized validation, conflict or server error feedback.

## Validation

The SFTP test peer covers successful metadata rename plus refreshed listing,
same-name rejection before server write, and permission failure with the old
entry intact. Selection and filename initial-selection helpers have unit tests.
The GPUI product and test targets compile with `gpui-shell`; focused protocol
rename tests pass.

## Supersedes

None.

## Revisit when

Overwrite and keep-both semantics have been tested against the supported SFTP
server implementations and a reviewed conflict interaction is ready.

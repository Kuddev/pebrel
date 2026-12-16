# Open the current release notes once after an upgrade

## Status

Implemented; persistence and update rollback regressions passed. Native startup
acceptance is in progress.

## Context

After an update, the user needs the installed version's Markdown release notes
inside the application. Reopening an update recovery ticket on each launch would
repeat old workspace recovery and resurrect closed tabs.

## Evidence

The update handoff already distinguishes a successful installation from recovery
of the original executable. Workspace construction restores its tabs before
publishing the initial window. The Markdown document route deduplicates local
paths and supports the existing reader.

## Decision

Embed the repository changelog in the executable and extract the heading matching
the running package version. Prepare that section in the profile's release-notes
directory on a background executor, then open it through the ordinary document
route after initial windows have been created.

Use a separate per-profile version receipt and OS lifetime lock. A successful
update can open notes on the first run of this feature. Later version increases
also cover updates performed outside the in-app installer. A fresh installation
records a baseline; an unchanged version or downgrade does not reopen notes.

Write the receipt only after a live workspace accepts the tab. Missing release
content, failed writes or a closed target window leave the prior receipt intact.
The ordinary update-restoration acknowledgement remains independent.

## Rejected alternatives

- Download notes during startup: offline installations already have release text.
- Use update-recovery acknowledgement as the read receipt: rollback uses the same
  recovery mechanism and workspace recovery has a different lifetime.
- Open the whole changelog: the requested document is the version just installed.

## Consequences

Adds a small version receipt and one extracted Markdown file per opened version.
No network call, new preference or document-rendering implementation is introduced.
Explicit temporary instances and CLI hold windows do not acknowledge notes.

## Validation

Two release-note regressions passed: upgrade versus first install, unchanged and
downgraded versions, concurrent claims, retry before tab acceptance, missing text,
UTF-8, version extraction and headings inside fenced code. The existing successful
update/rollback/acknowledgement fixture passed with explicit upgrade assertions.
Native startup and platform CI remain separate checks.

## Supersedes

None.

## Revisit when

Release notes are packaged independently of the changelog or a new startup mode
needs a different document activation policy.

# Android release checks

## Status

Implemented at the maintainer's request; publishing remains a separate action.

## Context

Android had no automatic update discovery. Official GitHub releases currently
publish a universal preview APK, and release/development package names differ.

## Evidence

The GitHub release API exposes draft/prerelease status, semantic release tags and
asset names. Android supplies the installed package name and version. The
published Android filename includes the release tag and the preview suffix.

## Decision

Check the fixed public GitHub latest-release endpoint when the application starts.
One mutex prevents concurrent requests. A successful check is cached for six
hours in application-private preferences; failures remain retryable. The About
page can check explicitly. Cache release metadata so an offered update survives
process restart, then re-evaluate it against the installed version.

Compare numeric version components; never offer a downgrade or a same-version
build. Select only a complete universal APK for the installed package channel,
with an exact official GitHub download URL. Drafts, prereleases, unknown version
formats and incompatible assets produce no update offer. Requests have a 20 s
bound and a 512 KiB response limit, and are cancelled with the owning coroutine.

Display the new version and a download action; opening that action delegates the
HTTPS download to Android. The application does not auto-download or install.

## Rejected alternatives

- Lexical version comparison orders 2.6.10 before 2.6.9.
- Choosing any APK risks sending preview users to another package channel.
- Scheduling a permanent worker adds background activity to a foreground check.

## Consequences

GitHub outages leave current sessions usable. Update metadata contains no account
or session data. The installer still owns signature and version-code checks.

## Validation

`AppUpdatesTest` covers numeric ordering, channels, draft/prerelease filtering,
missing assets, empty uploads and untrusted download URLs. Native acceptance
checks the About action and its visible completion state.

## Supersedes

None.

## Revisit when

A signed Android-specific update manifest or a non-GitHub release channel becomes
the approved distribution authority.

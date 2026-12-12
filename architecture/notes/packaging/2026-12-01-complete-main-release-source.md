# Publish all changes through a pinned main commit

## Status

Requested by the maintainer on 2026-12-01; implementation submitted for review.

## Context

The previous batch process started from the last public tag and selectively
backported fixes. That separated the set of accepted main changes from the set
users received. Ten verified defects remain the automatic release threshold.

## Evidence

PR #1129 merged the compact upper-right tray notification dot in main at
`d761726ab5716668f72ee9efd9fe96cccdd2b584`. Published v2.6.4 points to
`ae59ff50c71f6f302916d68c1003e129d1aa73cd`, whose Windows tray still draws a
bottom-right dot with radius 0.30 times the icon width. The next stable branch
at `aac825341b5085e37c54debdee36cff1f60cacb6` also lacks the merged renderer.
The maintainer explicitly requires releases to contain all merged main changes.

## Decision

The batch manifest records `base` (previous public tag), `main` (full pinned main
commit), and `fixes` (distinct verified defects and their main commits). The list
triggers publication; it never filters which product changes are included.

Before a new build, require the pin to equal the fetched main tip. Verify that
main contains the pin and the release candidate contains the pin. Compare source
trees as well: all product, dependency, workflow and policy content must match
that pin. An ancestry-only check would miss an incorrect merge resolution.

Only the batch manifest, Changelog, semantic-version release notes and package
version edits may differ. Cargo metadata is parsed to distinguish local package
version changes from dependency changes; Android accepts only versionName and
versionCode edits. Added/deleted source, mode changes, external dependency edits
and unrelated documentation are rejected. Version values must keep their types
and use valid SemVer, including the Android Preview suffix. Local dependency
version updates preserve the default/caret/tilde/exact operator; ranges and
wildcards remain unchanged. Lock references are matched by local name and version,
so a registry package with the same name cannot be substituted. Fix commits must
belong to the pinned main range after the public baseline.

The Windows build embeds `pebrel_app/windows/nebula.rc` directly, not a resource
version inferred from Cargo. Rejecting a version-only update there would keep
the old version in the executable. The source gate compares that exact RC file
and `scripts/installer.iss` after validating only their literal version fields:
file/product version numbers and strings, and the installer's two defaults.
Numeric versions consist of four unsigned 16-bit components; display strings
use package SemVer. Icon and manifest paths, installer directives, and even
line endings remain part of the source comparison. This comparison does not
replace the package checks that verify which version the build actually used.

An eligible main commit can also be a port of a shipped fix: the v2.6.4 ledger
records `issue-1134` at `5b27da71`, while its main port is `8257f95d`. At nine
new IDs the port incorrectly satisfied the tenth slot. Compare exact stable IDs
against immutable tagged ledgers, following each `base` back to v2.6.0 (before
ledgers). Missing history blocks the gate. Different IDs may share an issue or
commit; review still establishes whether they represent independent defects.

The automatic batch passes the validated pin into the build. Manual/tag builds
resolve current main during preparation. Publication validates the same frozen
pin again, so new merges while packages build belong to the following batch and
do not invalidate a verified candidate. All existing native and asset gates run
on the exact candidate commit.

After publication, create the empty next batch from fetched main. Preserve an
existing valid branch on retry and never force-push it. A legacy stable branch
requires an explicit forward-only integration that retains its history and adopts
the complete main source; the source comparison verifies the result. Existing
public tags and assets remain immutable.

## Rejected alternatives

More careful cherry-pick lists still allow accepted changes to disappear from a
release. Checking only commit ancestry can accept a merge that retained stale
files. Requiring the latest main tip again at publication would force rebuilding
whenever unrelated work merges during package validation.

## Consequences

Already merged UI, feature and maintenance changes ship together with main even
though they do not count toward the ten-defect threshold. A branch cannot retain
unmerged product fixes or an older workflow by calling them release metadata.
Release versions and notes must describe the full main difference from the public
baseline, including features that do not appear in the defect count.

## Validation

Git-backed tests reject selected old branches, reverted main content, unknown
pins, external dependency/build edits and missing evidence. Positive cases cover
version-only updates, old-snapshot compatibility, main advancing during builds,
and the next batch picking up changes merged during publication. Workflow tests
bind preparation and publication to the same pin. Existing asset and native gate
tests continue to apply.

## Supersedes

The source-selection and next-batch rules in
[verified stable batches](2026-11-19-verified-release-batches.md). Its distinct
verified defect counting, threshold and publication verification remain in force.

## Revisit when

The maintainer adopts a different supported release branch or publication model.

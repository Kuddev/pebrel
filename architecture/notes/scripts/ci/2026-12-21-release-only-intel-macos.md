# Reserve Intel Mac runners for releases

## Status

Requested by the maintainer on 2026-12-21. No GitHub ruleset or required check
name change is needed.

## Context

Development should retain the existing path-based checks on Linux, Windows
x64/ARM64 and Apple Silicon without depending on an Intel Mac runner. Stable
releases and complete Preview builds still ship Intel applications.

## Evidence

At `949db6c2f`, `plan_matrices('pull_request', {'pull_request': {'draft': False}},
['pebrel_app/src/platform/macos/notifications.rs'])` selects both Macs. A
`push` with an empty payload also selects both Macs. Even after changing those
plans, a package-input push would allocate an Intel Mac independently from the
static Preview matrix. Simply dropping its job breaks the exact manifest and
launch-evidence checks. The repository still requires two Intel-named status
contexts, which are Ubuntu policy reports, not Mac jobs.

## Decision

The platform catalog in `scripts/ci_plan.py` marks Intel macOS release-only.
Draft and ready PRs, merge groups, main pushes, scheduled tests and standalone
manual validation all use development runners. Keep both required Intel report
names with `scheduled=false`, explicit non-execution summaries and the same
failure propagation for every selected native job.

The stable release workflow requests the full native matrix through a required
boolean reusable-workflow input. A reusable workflow sees the caller's event,
so testing `event_name == 'workflow_call'` would miss tag and batch pushes.
The stable build still requires the Intel DMG and both Intel evidence reports.

Preview uses the same catalog. Automatic main pushes verify a development-only
set without Intel, with a separate artifact name and no release notes. This
mode requires native evidence and rejects release verification, reviewed notes
and publication inputs. Manual Preview builds keep both Macs and the complete
manifest, even when not publishing.

## Rejected alternatives

- Deleting the runner from the catalog would also lose required status contexts.
- Skipping steps after allocating the runner would still incur queue time.
- Making the Intel DMG optional everywhere would allow incomplete releases.

## Consequences

Intel-specific failures may first surface during a release rehearsal. Use a
non-publishing stable run for pre-release Intel validation. No other development
platform or native suite is removed. No release is created by this policy.

## Validation

Planner, workflow and Preview tests cover broad and platform-specific changes,
merged and scheduled work, inherited release triggers, required status reporting,
missing Intel release assets, missing Apple Silicon development evidence and
rejected development publication. Check the hosted runner list separately from
the report names. Local simulations are not evidence of a published package.

## Supersedes

Only the Intel scheduling rules in [path-based validation](2026-09-29-path-based-native-validation.md).

## Revisit when

The release architecture list, GitHub required contexts or native runner
availability changes, or late Intel-only regressions justify earlier validation.

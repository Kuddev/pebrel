# Native Linux arm64 distribution

## Status

Implemented; native ARM package execution remains to be run in GitHub Actions.

## Context

Issue [#1434](https://github.com/Kuddev/pebrel/issues/1434) requests Linux arm64
AppImage, Debian and portable packages. An architecture label alone cannot
establish that the executable, hook helper and installed package run on ARM.

## Evidence

- GitHub's [runner catalog](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)
  provides `ubuntu-22.04-arm` and `ubuntu-24.04-arm`.
- The existing [linuxdeploy pin](https://github.com/linuxdeploy/linuxdeploy/releases/tag/1-alpha-20251107-1)
  supplies both x86_64 and aarch64 AppImages. Its ARM asset SHA256 is
  `620095110d693282b8ebeb244a95b5e911cf8f65f76c88b4b47d16ae6346fcff`.
- Published 2.7.3 contains the x64 RPM but no Linux ARM assets.

## Decision

Share the two native package runner descriptions through `scripts/ci_plan.py`.
Both packaging pipelines stay on Ubuntu 22.04 and retain the GLIBC 2.35 limit.
The packager checks the ELF64 machine of both executables before invoking them,
selects the matching linuxdeploy architecture and writes `arm64` Debian metadata.
Stable filenames use `arm64`; Preview filenames retain the native `aarch64`
convention already used for macOS. The existing RPM capability remains x64 only.

Stable preparation derives whether to allocate ARM from `expected_asset_names`.
Linux ARM assets become mandatory starting at 2.7.4, without changing the Cargo
version or retroactively changing 2.7.3. Current Preview builds require all three
ARM packages and same-commit AppImage X11, AppImage Wayland and installed Debian
reports. Architecture-specific report and artifact paths prevent collisions
when the aggregation job merges downloads.

Native source CI adds Ubuntu 24.04 ARM for shared terminal/platform, dependency,
packaging and Linux-specific changes. Ordinary platform-independent local edits
retain the existing x64 default. ARM keeps the runner's Ubuntu ports APT sources.

## Rejected alternatives

- Rename x64 files or use cross compilation as native acceptance: neither proves
  execution of the ARM package or its hook helper.
- Raise the packaging baseline to Ubuntu 24.04: unnecessarily raises the GLIBC
  contract for existing supported systems.
- Require new assets for an already published release: invalidates historical
  manifest checks and cannot create missing release assets.
- Publish an unvalidated release to obtain native evidence: package validation
  is already independent of the workflow's explicit publication input.

## Consequences

Relevant CI changes allocate another native host. A future release cannot omit
the ARM artifacts or substitute x64 reports. This change does not enable server
branch protection and does not publish packages.

## Validation

The existing stable, Preview, CI-plan and native-command Python suites pass on
Windows. The POSIX package/publication argument check was also executed with
Git Bash. Package Bash syntax and Linux workflow blocks parse successfully.
Native ARM installation, graphics conformance and GLIBC checks still require
the actual runner jobs; local script checks do not substitute for those results.

## Supersedes

None. Extends the existing stable and Preview asset contracts.

## Revisit when

The Linux support baseline changes, ARM RPM becomes a requirement, or pinned
linuxdeploy/runners cease to supply the required native environment.

# Restore versioned PowerShell bootstraps after temporary-root changes

## Status

Implemented. The launch regression and command-line tests pass on Windows;
the generated script also loads in Windows PowerShell 5.1.22621.4391.

## Context

A restored PowerShell tab retained a generated 2.5.0 script below a previous
build's temporary directory. That generation had been removed. The current
launch refresh required its former root to equal one of the current process's
temporary or configuration roots, so a root change preserved the stale command
and PowerShell reported `CommandNotFoundException`.

## Evidence

The user's persisted `LaunchSession::Shell` contained the exact generated
argument suffix and `pebrel-shell/2.5.0-<sha256>/pebrel_prompt.ps1` hierarchy.
Its DOS short root still resolved to the old build directory; the script itself
was absent. The regression through `resolve_launch_shell` failed before the fix
because it returned the old suffix when that root was no longer managed.

[PowerShell dot sourcing](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.core/about/about_scripts?view=powershell-5.1)
requires a valid script path. The observed short-name spelling was a valid
directory alias, so changing quoting or requiring the previous directory to
remain on disk would not repair the stale launch identity.

## Decision

Recognize the reserved version-and-SHA-256 hierarchy independently of its old
root. Keep the existing restrictions on local absolute paths, PowerShell
executables, the exact generated suffix, and supported flag-only prefixes.
Prepare the current embedded script in the current process's selected root and
replace only this launch's generated suffix.

Flat legacy script references have no version identity and still require a
canonical known root. Custom commands, malformed generation names, other
directory names, UNC paths, and literal command argv keep their existing behavior.

## Rejected alternatives

- Restore or overwrite the obsolete file: gives saved paths write authority
  and leaves the next launch dependent on temporary-directory retention.
- Match only `pebrel_prompt.ps1`: would take over unrelated user scripts.
- Add the particular build directory to a global allowlist: fails for the next
  relocated or removed root.
- Change persistent session formats: unnecessary for this reserved generated
  hierarchy and would widen a local launch repair.

## Consequences

The versioned path and generated arguments act together as the bootstrap
identity. The launch neither probes nor writes the previous root, so deleted
directories and obsolete short aliases do not block preparation. No session
file, user profile, or already-running shell is rewritten.

## Validation

Six bootstrap tests pass, including changed and removed roots, untouched
same-named custom scripts, preserved original flags, and literal argv. Five
Windows command-line tests also pass. A separate hidden Windows PowerShell 5.1
process loads the generated UTF-8 BOM script, confirms prompt installation and
the shell token, and exits successfully with empty stderr. That noninteractive
probe stubs only console clearing because its output is captured; it does not
claim a physical-input or complete GPUI session-restoration test.

A separate Windows 11 product-level probe then seeded an isolated version-4
session with the reported missing 2.5.0 bootstrap. Installed build `72b4dcb`
reproduced `CommandNotFoundException`. Build `4dc63e43` restored the same launch
on two successive cold starts, loaded the current generated prompt, and executed
a marker assembled from separate strings so command echo could not pass the
assertion. Runtime `pane.run` observed command start and supported exit code 0
on both launches. The existing conformance harness owned each isolated process
tree; the resident application and the obsolete script path were untouched.

## Supersedes

The root-membership requirement for versioned scripts in
[the earlier bootstrap refresh decision](2026-10-07-restored-powershell-bootstrap.md).
Its flat-path ownership, current-script generation and live-shell boundaries
remain in force.

## Revisit when

Persisted launches gain explicit bootstrap provenance, or managed scripts stop
using the reserved version-and-content-fingerprint hierarchy.

# Native icon selection across live instances

## Status

Proposed; native regression verification in progress.

## Context

Each process cached its selected app icon on first use. The settings picker updated
that cache and refreshed native window/tray icons only in the process containing
the picker. Other resident instances shared the saved preference but never read its
new value. Their taskbar and tray entries could retain different palettes.

## Evidence

Windows x64 native run 46344596693 used two live product processes and the real
settings picker. PID 7696 saved Titanium; its native icon changed while PID 2984
retained Cobalt. Both tray registrations remained valid. Single-process palette
changes and the return to the original palette succeeded on the same binary.

## Decision

The application owns one asynchronous icon-preference observer. Once per second,
it reads through the settings crate on the background executor. It applies a new
palette through the existing `apply_app_icon` path, which updates the process cache,
tray, native windows and owned taskbar links. The observer does not write settings.

A version is stored alongside the selected palette. A background result is accepted
only if the local selection version has not changed since the read began. Switching
away and back invalidates the pending result as well. Read errors preserve the
current palette. The app-global task is cancelled when its owner is dropped and
continues while windows are hidden.

## Rejected alternatives

- Replacing the tray DELETE/ADD sequence: the reproduced mismatch occurred before
  any refresh request reached the other process; local replacements succeeded.
- Reading settings while drawing the tray: disk work would enter native rendering
  and still leave window/taskbar icons out of sync.
- Polling from each window: duplicates work and ties propagation to visible-window
  lifetime. One app-owned task serves all windows.
- A new cross-process message service: unnecessary protocol, endpoint and lifetime
  ownership for an already shared persisted preference.

## Consequences

Each live app adds at most one settings read per second, with one read in flight.
External changes converge on the next completed observation. The existing settings
loader remains authoritative for configured defaults and path compatibility.

## Validation

The selection regression tests cover a new local edit, an away-and-back edit and a
same-value update during a pending observation. Native acceptance must repeat the
same two-process settings-picker scenario and compare both registered tray and
native window icons; the old run remains the negative control.

## Supersedes

None.

## Revisit when

A shared app-level settings change stream exists, or native measurements show the
periodic read has a material cost. Reuse that stream instead of adding a second
persistence authority.

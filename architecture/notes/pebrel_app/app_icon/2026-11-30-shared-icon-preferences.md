# Native icon selection across live instances

## Status

Accepted; native process propagation verified on Windows x64 and ARM64.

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
same-value update during a pending observation. Both Windows architectures passed
all 18 app-icon tests for product revision `45c29f91` in
[run 46875713886](https://github.com/Kuddev/pebrel/actions/runs/46875713886).

[Run 46879340578](https://github.com/Kuddev/pebrel/actions/runs/46879340578)
used two distinct ordinary product processes on each architecture. Five real
settings selections, Cobalt/Titanium/Cobalt/Titanium/Cobalt, updated both native
window icons and the pinned taskbar group. Window identity, geometry,
visibility, foreground and surviving taskbar-group order stayed unchanged.
The hosted Explorer was elevated, so these ordinary processes could not register
tray icons in that Shell context.

In the separate ordinary-account
[run 46879340729](https://github.com/Kuddev/pebrel/actions/runs/46879340729),
x64 processes 1240 and 5036 retained two registered tray icons and matching native
window icons through all five selections. That new account's Shell exposed no
product taskbar group; its ARM64 Shell exited before product startup. Those
environment failures are not counted as complete desktop passes. The installed
shortcut run [46879340737](https://github.com/Kuddev/pebrel/actions/runs/46879340737)
separately verified real tray images for Cobalt/Titanium/Graphite/Cobalt on both
architectures, with successful native tray-rectangle queries throughout.

## Supersedes

None.

## Revisit when

A shared app-level settings change stream exists, or native measurements show the
periodic read has a material cost. Reuse that stream instead of adding a second
persistence authority.

# Live taskbar palette through an owned shortcut

## Status

Proposed; product native verification pending.

## Context

Window icon handles and cross-process preferences changed correctly, while Windows
Explorer retained the first icon for the application group. Window-level relaunch
properties supplied that cached group image independently of WM_SETICON.

## Evidence

Windows x64 and ARM64 run 46467617170 retained Cobalt after selected-file and
association notifications and after re-registering one window. Removing and adding
the whole group refreshed it. Run 46473177395 showed that this also moved the
application behind a later Notepad button on x64. HWNDs, processes, visibility,
geometry and focus were unchanged; the taskbar order changed.

Run 46526216258 used two native processes with one explicit AppUserModelID and an
owned Start menu shortcut. Updating the shortcut icon and notifying its exact path
allowed Cobalt → Titanium → Cobalt on both Windows architectures without removing
entries. This isolates the Shell identity mechanism; product acceptance remains
separate.

## Decision

Before showing a default-profile product window, prepare a per-user Pebrel shortcut
with the stable AppUserModelID and selected icon. If a shortcut already exists,
update it only when its canonical target is this executable; preserve its launch
arguments and metadata. Create a missing shortcut with no-clobber publication.
Configure the process identity before the first window. Registered windows use the
shortcut for relaunch information instead of overriding its icon with window
relaunch properties.

The existing icon-change worker updates this owned shortcut and owned pinned links.
Isolated configuration overrides retain their existing standalone path and do not
rewrite the installed application's shortcuts. Registration failure preserves the
existing window-property fallback. File work stays before the event loop or in the
existing worker; rendering does not scan shortcuts.

## Rejected alternatives

- Group DeleteTab/AddTab: changes taskbar ordering and may reset progress.
- Setting WM_SETICON or class icons alone: native window icons update, but the
  Windows 11 group remains cached.
- Global association broadcasts or a mutable ICO: did not reliably round-trip on
  both tested platforms and would affect unrelated Shell consumers.

## Consequences

Default-profile portable runs can create one normal per-user Start menu entry.
A pre-existing entry for a different executable is preserved and keeps the fallback.
Explicit private profiles remain isolated. Existing shortcut arguments remain the
relaunch authority; the new default entry uses --gpui.

## Validation

Windows shortcut tests cover initial AppUserModelID registration, repeated palette
updates, preserved custom arguments and rejection of another executable's link.
Product acceptance must use real settings, two processes, Shell group snapshots,
pinned links, and unchanged window/taskbar state before this candidate is accepted.

## Supersedes

None; extends the shared icon-preference observer without changing its versioning.

## Revisit when

Windows provides a reliable per-group icon invalidation API or packaging owns the
same shortcut registration early enough to remove application startup preparation.

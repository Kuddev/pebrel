# Refresh the grouped Windows taskbar icon through a stable shortcut resource

## Status

Accepted; product taskbar images verified on Windows x64 and ARM64.

## Context

The window HICON and saved preference can change while Explorer keeps the first
image for the application group. Windows relaunch properties and a shortcut whose
icon location changes on every selection did not reliably refresh that image.
The 2.6.4 build retains this behavior; the preference observer alone cannot fix it.

## Evidence

- Product run 46531898590 compiled the prior shortcut candidate on both Windows
  architectures. ARM64 still displayed the previous taskbar palette after a
  Cobalt → Titanium → Cobalt round trip, despite matching HWND icon data.
- Native run 46626650632 kept one shortcut and one ICO path. Updating the ICO and
  sending `SHCNE_ASSOCCHANGED` produced the correct three taskbar colors on x64 and
  ARM64. File-only notifications retained Cobalt on both architectures.
- Run 46638381544 repeated five steps on x64 with persistent unrelated windows.
  Their HWNDs, PIDs, geometry, foreground and taskbar order stayed unchanged.
  ARM64 stopped on an unrelated foreground-window change before reaching this
  mode; that run does not supply its five-step acceptance evidence.
- The product still failed after adopting the stable resource. Its shortcut path
  contained mixed `/` and `\` separators. In the controlled same-binary
  [run 46873359292](https://github.com/Kuddev/pebrel/actions/runs/46873359292),
  both groups sent identical ICO and association notifications at the same time.
  Changing only the final shortcut notification to native backslashes made the
  real ARM64 taskbar follow Titanium/Graphite/Cobalt; mixed separators retained
  Cobalt even after 30 seconds. This establishes the observed parameter defect,
  without assuming Explorer's internal cache-key implementation.
- [SHChangeNotify](https://learn.microsoft.com/en-us/windows/win32/api/shlobj_core/nf-shlobj_core-shchangenotify)
  documents `SHCNE_ASSOCCHANGED` as invalidating the Shell icon and thumbnail cache.
  `SHCNF_IDLIST` and null item pointers are required for this event.

## Decision

Before the first default-profile window, register a per-user Pebrel Start menu
shortcut with the stable AppUserModelID. An existing shortcut is eligible only
when its canonical executable target matches this process. Preserve its arguments
and other properties; create a missing link with no-clobber publication. Private
configuration overrides retain their existing standalone behavior.

The shortcut points to `app-icons/current.ico`. Replace this resource atomically;
its path remains unchanged when the selected palette changes. Serialize writers
with the existing OS-owned lifetime lock and reread the authoritative saved
preference under that lock, so a late resident instance cannot publish an older
selection after a newer refresh has finished. Lock acquisition is bounded to two
seconds and reports failure instead of reclaiming another process's live lock.

After updating native window handles, the existing worker refreshes shortcuts
owned by the current executable. Unchanged links are not rewritten. Changed icon
bytes or links trigger one icon/thumbnail cache notification, followed by an update
notification for each owned link. An unchanged peer does not repeat the broadcast.
File work and notifications happen in the existing worker, or before the first
window during registration, outside rendering callbacks.

Normalize filesystem paths at the Shell boundary by collecting Windows path
components and converting the resulting `OsStr` directly to UTF-16. This includes
shortcut loading, saving, icon locations and change notifications. Compare icon
locations using the same spelling used to save them, preserving unchanged-write
suppression. Do not use filesystem canonicalization for notification spelling:
it can introduce a verbatim `\\?\` prefix. Shell identifiers and launch arguments
are not filesystem paths and retain their original representation.

## Rejected alternatives

- Removing/readding the entire taskbar group refreshed its image but moved the
  button relative to another application in run 46473177395.
- Changing WM_SETICON, class icons, window properties or one group member's
  registration did not consistently refresh the grouped button.
- Changing the shortcut's icon filename alone failed the product ARM64 round trip.
- Fixed-path file notifications and targeted `SHUpdateImageW` calls retained the
  old taskbar color in the controlled experiments.
- Adding an exact AppsFolder PIDL notification still retained Cobalt in product
  run 46869300680 and was removed. Earlier external notification screenshots had
  already turned Titanium before that PIDL operation; it did not explain the
  successful frame.

## Consequences

The cache notification affects Shell icon and thumbnail consumers globally, so it
is emitted only after an actual resource/link change. Native product acceptance
must check unrelated windows, foreground and taskbar order as well as the icon.
A default-profile portable run can create one per-user Start menu shortcut. A
shortcut targeting another installation is preserved and keeps the window-property
fallback. Existing user launch arguments remain the relaunch authority.

## Validation

Product revision `45c29f91` passed all 18 app-icon tests on each architecture in
[run 46875713886](https://github.com/Kuddev/pebrel/actions/runs/46875713886).
They cover fixed-path round trips, unchanged-byte suppression, writer exclusion,
filesystem failure, shortcut arguments, foreign targets, native UTF-16 paths
(including Chinese and UNC paths), repeated shortcut updates and stale reads.

[Run 46879340737](https://github.com/Kuddev/pebrel/actions/runs/46879340737)
launched that binary through `ShellExecuteExW` on the installed `.lnk`. Both
architectures displayed Cobalt/Titanium/Graphite/Cobalt in the actual taskbar and
tray, then passed five Cobalt/Titanium steps with two windows and a real taskbar
pin. [Run 46879340578](https://github.com/Kuddev/pebrel/actions/runs/46879340578)
repeated five pinned steps with two independent ordinary processes per platform.
Each of the 28 taskbar samples, identified by the exact product AppUserModelID,
contained 172 pixels of its requested palette. Window identity, geometry,
visibility, foreground and surviving taskbar-group order remained stable.
The ordinary-process run used the hosted elevated Explorer; separate ordinary
Shell limitations are recorded in the shared-preference note.

## Supersedes

The unmerged `c1d23cee` shortcut proposal. The shared-preference observer remains
necessary to update tray and native window icons in every resident process.

## Revisit when

Windows exposes reliable per-group cache invalidation, or native acceptance shows
this notification affects unrelated window state. Keep the observer and shortcut
ownership rules separate from the choice of cache notification.

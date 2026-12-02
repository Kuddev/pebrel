# Refresh the grouped Windows taskbar icon through a stable shortcut resource

## Status

Proposed; product verification on Windows x64 and ARM64 is pending.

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

## Rejected alternatives

- Removing/readding the entire taskbar group refreshed its image but moved the
  button relative to another application in run 46473177395.
- Changing WM_SETICON, class icons, window properties or one group member's
  registration did not consistently refresh the grouped button.
- Changing the shortcut's icon filename alone failed the product ARM64 round trip.
- Fixed-path file notifications and targeted `SHUpdateImageW` calls retained the
  old taskbar color in the controlled experiments.

## Consequences

The cache notification affects Shell icon and thumbnail consumers globally, so it
is emitted only after an actual resource/link change. Native product acceptance
must check unrelated windows, foreground and taskbar order as well as the icon.
A default-profile portable run can create one per-user Start menu shortcut. A
shortcut targeting another installation is preserved and keeps the window-property
fallback. Existing user launch arguments remain the relaunch authority.

## Validation

Production regressions cover fixed-path round trips, unchanged-byte suppression,
writer exclusion, filesystem failure, shortcut argument preservation and foreign
shortcut rejection. The settings-selection tests cover stale background reads.
The new resource and Windows tests still require execution. Rust formatting and
architecture checks are separate from native product and image acceptance.

## Supersedes

The unmerged `c1d23cee` shortcut proposal. The shared-preference observer remains
necessary to update tray and native window icons in every resident process.

## Revisit when

Windows exposes reliable per-group cache invalidation, or native acceptance shows
this notification affects unrelated window state. Keep the observer and shortcut
ownership rules separate from the choice of cache notification.

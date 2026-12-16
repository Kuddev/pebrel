# Refresh Aero composition after a window resize

## Status

Implemented for native validation.

## Context

Issue #934 shows a blurred rectangle outside the restored window on Windows 10
22H2 at zero opacity. The existing Windows 11 Acrylic controller transition fix
does not own the Aero AccentPolicy path.

## Evidence

The old Aero path enables a whole-window DWM region and AccentPolicy once per
material change. The visual-effects cache skips native calls when only window
geometry changes. The issue screenshot retains the previous larger rectangle.
Microsoft documents that DwmEnableBlurBehindWindow alone no longer produces
blur after Windows 8; the effective Windows 10 blur comes from AccentPolicy.
The two channels therefore need distinct cleanup, not the WinRT brush workaround.

## Decision

Track WM_SIZE for Aero on the HWND's thread. After the default window procedure
updates its client rectangle, clear the old Accent and DWM region, assign the
current bounded client region, then reapply the existing Aero recipe. Ignore
minimized zero-size surfaces. Material changes remove the subclass before
installing their new policy; HWND destruction removes it as well. A per-subclass
busy state prevents nested native calls from repeating the refresh.

## Rejected alternatives

- Reusing the Acrylic controller callback: Aero has no WinRT backdrop brush.
- Polling every frame: the relevant boundary is native geometry change.
- Turning off Aero at zero opacity: removes the requested material.

## Consequences

The Aero recipe stays unchanged. Other materials keep their existing ownership
and animation handling. Native resize work is limited to actual WM_SIZE events.

## Validation

The native HWND fixture covers attachment, resize reentry state, switching off
and destruction. Windows 10 22H2 visual acceptance remains a separate platform
check; a Windows 11 lifecycle pass does not establish that screenshot result.

## Supersedes

None; extends the material lifecycle beyond the Windows 11 Acrylic controller.

## Revisit when

The platform supplies a supported Aero composition API with geometry ownership.

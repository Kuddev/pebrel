# Windows render adapter selection and refresh timing

## Status

Candidate. Portable policy regressions pass; native Windows validation is pending.

## Context

Issue [#1180](https://github.com/Kuddev/pebrel/issues/1180) reports high CPU on
Windows LTSC and displaced text on LTSC and Server 2019. The reported Server build
is 17763. The CPU screenshot belongs to the LTSC report: 41.5% for Pebrel and
15.7% for a Python child. No render-adapter log or CPU profile was supplied.

The requested foreground animation rate remains 60 Hz. A platform-specific
performance investigation must identify the actual rendering device and session.

## Evidence

- The pinned GPUI Windows backend accepted the first DXGI adapter on which device
  creation succeeded. It did not prioritize hardware over software.
- Microsoft's [Remote Desktop rendering policy](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-admx-terminalserver#ts_dx_use_full_hwgpu)
  documents the Microsoft Basic Render Driver default for an unconfigured RD
  Session Host. The report does not establish that this policy applied there.
- [WARP](https://learn.microsoft.com/en-us/windows/win32/direct3darticles/directx-warp)
  executes Direct3D rendering in software. Calling Direct3D alone does not establish
  that a physical GPU rendered a frame.
- The [DXGI adapter documentation](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/d3d10-graphics-programming-guide-dxgi#enumerating-adapters)
  identifies Microsoft Basic Render Driver as vendor `0x1414`, device `0x008c`.
  Its primary-display form can omit `DXGI_ADAPTER_FLAG_SOFTWARE` when the display
  driver is missing or disabled.
- The DWM refresh fallback divided a rational refresh frequency by one million
  before using it as a divisor. A `60/1` rate therefore divided by zero. A
  3,579,545 Hz QPC frequency was also truncated, producing an incorrect interval.

## Decision

Keep selection and timing policy in the Windows GPUI backend. Try compatible
hardware adapters in their existing enumeration order before trying software.
Retain software fallback for systems with no usable hardware. Classify the Basic
Render Driver using its device identity as well as the DXGI software flag; use
that same classification in `GpuSpecs` and the fallback warning.

Convert DWM time ratios without truncating their denominators. Accept intervals
between 1 ms and 1 s, try the rational refresh rate when QPC timing is invalid,
and use the existing 60 Hz fallback when both values are invalid.

Allow the `gpui_windows` logging target through the application's normal level
filter so software fallback warnings reach its log. Native spinner acceptance
records the selected device, driver, software classification, OS build, remote
session flag, rendering policy and installed display controllers alongside CPU
and actual painted-frame counts. Installed controllers and the selected device
remain distinct fields.

## Rejected alternatives

- Lowering the foreground frame target: does not identify a platform difference
  and conflicts with the requested 60 Hz behavior.
- Rejecting every software adapter: prevents startup on machines without usable
  GPU drivers or exposed virtual hardware.
- Treating a listed physical GPU as proof of hardware rendering: a different
  adapter can service the actual window.
- Attributing the font baseline and CPU symptoms to one cause without native
  evidence: software rendering does not itself establish a text-layout defect.

## Consequences

An exposed, compatible GPU is preferred even when a remote software adapter is
enumerated first. Software-only machines continue to render on the CPU, and their
performance still needs native measurement. This candidate does not change font
layout or establish the reported machine's root cause.

## Validation

Seven adapter-selection regressions pass; three ordering cases failed before the
policy change. Seven timing regressions pass after reproducing the divide-by-zero
and precision failures. These tests execute the production policy modules.

Windows device creation, Server 2019 versus Windows 11 CPU comparison, foreground
frame rate and the reported font alignment still require native evidence.

## Supersedes

None.

## Revisit when

Native measurements identify a different CPU hotspot, an administrator-enforced
remote policy rejects explicit hardware selection, or upstream GPUI provides
equivalent adapter classification and validated refresh timing.

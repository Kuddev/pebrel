# Reject invalidated native frames; retry a blank Windows client in isolation

## Status
Proposed for explicit Windows capture on the review branch.

## Context
A window can keep its HWND and selected tab while changing geometry during a
synchronous native print. A newly shown client can also have a blank redirected
surface even though its own paint handler can draw into a supplied DC.

## Evidence
[The first fixture](https://github.com/Kuddev/pebrel/actions/runs/52020986508/job/160845253922)
only serviced print messages and returned an empty frame. Painting the backing
store first allowed x64 to capture both color bands, but [the Windows ARM64
job](https://github.com/Kuddev/pebrel/actions/runs/52022893053/job/160851574215)
still received empty pixels after a successful native call.

## Decision
The [Windows adapter](../../../../pebrel_app/src/platform/window_capture.rs)
initializes the DIB, requests the complete client, flushes GDI and rechecks
process ownership, visibility and client size. Only if the native call failed or
returned entirely black RGB, clear the same DIB and allow the same owned window
to respond to WM_PRINTCLIENT. Recheck again. Never return a blank second frame.
Use a synchronous message so the receiver never outlives the selected DIB.

## Rejected alternatives
A desktop capture or a copy from a screen DC may include other windows. Sleeping
for a fixed time is not evidence of a painted frame. Passing a borrowed HDC to
a receiver which could continue painting after an asynchronous timeout would
make its lifetime ambiguous. Do not disable the empty-frame check in tests.

## Consequences
At most one extra client paint on the failed or blank path. This is not a GPU
readback API: a renderer that cannot provide pixels still reports failure.
Other platforms retain their capture policies. No new persistent state.

## Validation
[Native tests](../../../../pebrel_app/src/platform/window_capture/windows_tests.rs)
check exact BGRA rows, a resize between print and validation, a fresh capture,
hidden clients and destroyed handles, without sampling a desktop or other app.

## Supersedes
None.

## Revisit when
A supported per-window GPUI readback supersedes PrintWindow.

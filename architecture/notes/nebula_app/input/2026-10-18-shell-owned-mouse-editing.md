# Shell-owned mouse editing

## Status

Implemented for local PowerShell with PSReadLine and the loaded bundled
OpenConsole backend. Native bridge acceptance has passed; UI validation is
recorded separately. Other shell editors and in-box ConPTY are not enabled.

## Context

The terminal's selection includes prompts, output and history. It cannot be used
as an editor's deletion range. Reconstructing a second editable buffer on every
frame also adds copies and competing state without establishing editing authority.

## Evidence

- [Input hit testing](../../../../nebula_terminal/src/shell_input.rs) verifies
  the authoritative editor text against existing grid cells and returns UTF-16
  insertion offsets at grapheme boundaries.
- [The bridge](../../../../nebula_terminal/src/tty/windows/input_edit.ps1) uses
  PSReadLine's public GetBufferState, SetCursorPosition and native selection APIs.
- PSReadLine 2.0.0's public Action overload of SetKeyHandler stores a null
  ScriptBlock. Its dispatcher therefore avoids the temporary console-mode
  restoration used for arbitrary ScriptBlock handlers. See upstream
  [Options.cs](https://github.com/PowerShell/PSReadLine/blob/v2.0.0/PSReadLine/Options.cs#L227)
  and [ReadLine.cs](https://github.com/PowerShell/PSReadLine/blob/v2.0.0/PSReadLine/ReadLine.cs#L609).
- The same native test executable passed with bundled OpenConsole 1.22.2502.04002
  but inserted a literal Win32 key-up record with the Windows 11 22631 in-box
  backend. Changing the handler overload alone did not remove that difference.
  The exact in-box parser defect is not established by these observations.

## Decision

1. PSReadLine owns text, selection, deletion, replacement and undo. The view owns
   mouse coordinates and one pending request. No persistent editor mirror is added.
2. Dragging updates the existing terminal selection. Release requests one input
   snapshot, checks the whole input and cursor against the grid, then submits
   anchor and active offsets. No query, text copy or shell repaint is added to
   mousemove or the frame loop.
3. The private integer protocol uses Ctrl+Shift+F13 through F24 via existing
   Win32 key encoding, including releases. Three shared Action delegates avoid
   per-digit closures and DigitArgument's per-digit status redraws. Existing
   user bindings prevent installation. Dispatch and reply encoding stay inside
   the Action; invoking nested PowerShell functions here added substantial
   transient allocations in the measured bridge.
4. The snapshot carries at most 4096 UTF-8 input bytes. Unsupported layouts,
   tabs, stale input and missing prompt boundaries preserve ordinary terminal
   selection semantics. Shift explicitly retains copy selection.
5. Input received during a request moves into the pending queue without copying
   its byte buffer. A 1500 ms deadline sends an ordered cancellation fence;
   queued input is released only after the editor reports applied or rejected.
   A late apply is acknowledged as applied, not falsely described as cancelled.
   A waiting indicator offers Ctrl+C to cancel the command if the editor stops
   replying. Explicit cancellation releases the pending buffers.
6. Actual backend identity, shell capability, prompt state and input mode jointly
   gate the feature. A configuration preference is not proof that conpty.dll
   loaded. Application mouse reporting, alternate screen, SSH and other shells
   keep their current behavior.

## Rejected alternatives

- Sending one arrow/delete per cell confuses display width, UTF-16 units and
  graphemes, and adds work proportional to travel distance.
- Copying a complete composer into the terminal creates a second editor owner.
- Calling private PSReadLine coordinate methods couples the feature to internal
  fields and versions rather than its public editing API.
- Removing key releases or adding sleeps does not establish a correct transport.
- A local timeout cannot retract an apply already present in the PTY FIFO.
- Dropping queued input at an arbitrary byte limit loses paste and typing.
- A compiled .NET expression decoder increased managed retention and private
  memory in the paired probe; it was reverted. Compilation alone did not make
  that candidate cheaper than the shared script delegates.

## Consequences

The normal frame and drag paths gain scalar state only. Hit testing scans the
current input once and builds no per-cell map. unicode-segmentation becomes a
direct core dependency; this already-resolved maintained crate supplies grapheme
boundaries rather than a new hand-written Unicode algorithm.

The public GetBufferState API still copies the entire PSReadLine buffer before
the length check. The protocol limit is not a peak-allocation or process-RSS
limit. User input queued during a stalled editor also retains its original
buffers; this is not a constant-memory claim. Long input and delayed rendering
remain observable costs, not hidden by a microbenchmark.

The timeout task is owned by the pending view state and dropped on completion.
Rapid successful clicks therefore do not leave detached tasks waiting for their
full deadline before reclamation.

## Validation

The native ConPTY test checks actual buffer contents after selection deletion,
insertion, undo and stale-request rejection. Core tests cover wide characters,
combining sequences, UTF-16 offsets, wrapping, continuation prompts, prediction
text and invalid boundaries. GPUI tests exercise real mouse layouts, preserving
copy-on-select, no requests during drag, ordered large paste and cancellation
acknowledgements. Results apply to the tested build and backend; PowerShell 7,
other platforms and real desktop visual acceptance require separate evidence.

The explicit ignored native probe compares three fresh process pairs at each of
32/1024/4096 input bytes, after 10 warmup and 200 alternating beginning/end moves.
Inlining the Action reduced the measured 32-byte managed allocation per move
from 193510 to 64889 bytes; paired PowerShell private-commit delta fell from
27189248 to 12816384 bytes. These are probe-specific observations, not global
limits. The remaining managed-live delta is about 1.1 MiB, and 4096-byte p95
round-trip latency remains about 69 ms. Performance acceptance is not complete.
The probe excludes full GPUI and OpenConsole-process memory; forced GC occurs
only in the probe. Private commit is not the same as live managed objects.

## Supersedes

None.

## Revisit when

PSReadLine exposes a bounded public state/coordinate API, a verified in-box
ConPTY version passes the transport acceptance, or another editor provides an
equally authoritative input protocol. Extend support from real runtime evidence,
not from shell names or matching screen text alone.

# Retain workspace content during 60 Hz activity motion

## Status

Candidate implementation; native Windows performance acceptance pending.

## Context

The requested activity animation must remain smooth at 60 Hz. Limiting the
workspace to 30 phase updates per second reduces redraw demand but fails that
motion requirement. Drawing the arc with the GPU still leaves CPU work to build
the workspace's element tree, calculate layout and submit its scene.

## Evidence

The previous spinner timer notified `NebulaWorkspace` on every frame. Its
`render` rebuilt workspace chrome, synchronized presentation state and laid out
the content. Existing terminal view caches avoided unchanged grid captures but
did not avoid rebuilding the containing workspace.

In the pinned GPUI revision `4f2c269fd288d29b58b641da56a0dd5608fb22df`,
`Window::mark_view_dirty` propagates entity invalidation to its ancestors.
Putting an animated child inside a cached workspace would therefore invalidate
that cache. `Entity::cached` can reuse prepaint and paint ranges for a sibling
whose entity, bounds, content mask and inherited style are unchanged.

GPUI's cached-view rebuild temporarily sets `window.refreshing`, which also
rebuilds nested caches. A terminal update still invalidates the content subtree;
the benefit here applies to frames where only the activity phase changes.

That revision omits `window_control_hitboxes` and debug selector bounds from
cached paint replay. Caching title bars would lose native control hit testing;
real-layout fixtures would also lose their control coordinates. The GPUI patch
`e55d6c36ffe3e1b054b582c6012f08f185438fd4` records and replays these entries by
paint range. Debug selector history preserves paint order and does not restore
removed sibling entries. Two GPUI regressions exercise repeated reuse, removal
and selector collisions. Component revision
`e871a139fea9058b17b0cc77f62710d1ddb367e5` aligns all five renderer references.

## Decision

Keep `NebulaWorkspace` as the public workspace entity and event owner. Its small
composition contains two siblings: cached `WorkspaceContent` and `SpinnerLayer`.
The content adapter holds a weak workspace reference and observes semantic
workspace notifications. Animation ticks notify only the spinner layer.
When accessibility is active, content renders normally so each frame contains
the complete accessibility tree and action listeners.

Content paint registers the bounds, clipping mask and color of each actually
painted badge. The retained content contains the static SVG track. The sibling
layer paints the rotating SVG arcs with those bounds and masks, below deferred
menus and dialogs. Hidden hover lanes and clipped badges do not register.
During a tab drag, arcs remain in their original deferred stacking context;
content is invalidated until that interaction ends.

Each window owns one cancellable timer and one pending screen-frame callback.
A fixed 60 Hz deadline advances independently of paint time; requests lead the
deadline by 2 ms to avoid missing every other 60 Hz vsync. Late callbacks skip
expired deadlines and derive phase from elapsed time. The callback re-arms the
clock because retained content does not repaint its badge anchors each frame.
Both timer and callback check painted visibility and hidden/minimized state.
The existing GPUI policy caps unfocused windows at approximately 30 Hz; the
60 Hz requirement and native acceptance apply to the focused window.

## Rejected alternatives

- Keep the 30 Hz limit: does not satisfy the requested motion cadence.
- Notify a badge nested inside cached content: ancestor invalidation still
  rebuilds that content.
- Wait a full 16.7 ms after each frame: paint and timer overhead can miss the
  next screen refresh and halve the effective cadence.
- Request every refresh of a 144/240 Hz display: unnecessary frame demand for
  a 60 Hz status indicator.
- Introduce a custom renderer or a permanent offscreen window texture: adds
  renderer ownership and memory cost before native measurements justify it.

## Consequences

Animation-only frames reuse the workspace's retained scene and update the arc
transform. GPU scene submission and presentation still occur. Terminal output,
input, settings, hover, resize and other semantic changes rebuild their content
through existing notifications or GPUI invalidation. Changes to nested terminal
views can invalidate the entire content cache; output-heavy split panes need
native measurement alongside the static-output spinner workload.

## Validation

The production cadence module's five tests pass directly under Rust 1.97.1:
600 consecutive 60 Hz refreshes, timer/paint jitter, stalled frames, shared
deadlines, and 90/120/144/165/240 Hz display simulations.

GPUI regressions exercise 60 animation frames with unchanged content-render
and terminal-capture counts, terminal output between frames, shared deadlines,
hide/resume and delayed phase progression. Existing real-layout regressions
cover hover, scrolling, settings, split/zoom, keyboard routing and terminal input.
Execution of these application tests and native Windows capture is pending.
The two dependency regressions are also pending execution. Local compilation
was rejected before startup by the resource guard: a 3 GiB build budget exceeded
the shared pool's available 0.45 GiB. Dependency patches are local WIP commits.
The 92 CI planning/native-suite and architecture checker tests, workspace
formatting, architecture baseline, platform-cfg check and PowerShell syntax
validation pass. Manifest parsing and exact source consistency checks pass.

The native fixture counts changed phases consumed by actual arc paint and records
content rebuilds and process CPU time.
Its 60 Hz desktop acceptance requires 55–60.5 updates per second and fewer than
one content rebuild per four updates, so a 30 Hz animation cannot pass it.

## Supersedes

[30 Hz frame budget](2026-12-08-spinner-frame-budget.md) and the workspace-phase
invalidation portion of [spinner render scope](2026-10-21-spinner-render-scope.md).
The latter's visibility and SVG mask cache contracts remain applicable.

## Revisit when

Native traces show scene submission/presentation or output-driven cache rebuilds
dominating; new badge placements use different opacity or stacking contexts;
or GPUI gains per-primitive retained animation or changes cache invalidation.
Remove the fork delta when the maintained GPUI baseline replays native control
hitboxes and diagnostic selector bounds with equivalent regression coverage.

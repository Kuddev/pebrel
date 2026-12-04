# Markdown tab split ownership

## Status

Implemented for same-window Markdown document tabs.

## Context

Issue #1090 asks for a note/document tab to be dragged to a window edge,
previewed as a split, and placed beside another note without losing edits. The
GPUI workspace already has a terminal-only `SplitTree<u64>` and a mature tab
drag release path. Markdown tabs are backed by live `TextFileView` entities that
own drafts, undo history, dirty state, cursor restoration and preview caches.

## Evidence

- `WorkspaceTab::Terminal` owns terminal panes and PTY resize behavior; mixing a
  document entity into that tree would make terminal lifecycle rules conditional.
- `TextFileView::set_render_active` drops render-only caches while retaining the
  draft and edit state, so a moved document can remain a live entity.
- `pebrel_split::SplitTree<T>` stores only copyable leaf IDs and already provides
  join, dock, remove and geometry operations.
- Existing native cross-window drag payloads carry a terminal pane identity and
  detach a terminal tab transactionally. They do not carry a document save or
  close contract.

## Decision

Use a workspace-owned `DocumentGroup` for Markdown splits. Each
`DocumentPane` owns the existing `DocTabView` entity, subscription, stable leaf
ID and leaf-level title/color metadata. `SplitTree<u64>` stores only the leaf
IDs. A standalone document tab and a document group are separate
`WorkspaceTab` variants.

Same-window tab docking converts the source and target document tabs/groups into
in-memory groups, joins the source tree into the target tree, and stores the
existing entities in the target group. Extracting a leaf removes it from the
tree, collapses the parent, and creates a standalone document tab with the same
entity and metadata. The existing capture/threshold/release path is reused for
top and sidebar tab drags. Terminal split and cross-window transfer remain
terminal-only.

Document activity is derived per visible leaf. The focused document leaf is the
source for focus, details, file-tree path, runtime file information and close
protection; all leaves are included in window close and shutdown draft checks.
Document groups are live-window state only in this slice and are not added to the
terminal session persistence schema.

## Rejected alternatives

- Reusing `WorkspaceTab::Terminal` for documents: this would couple editor
  entities to PTY resize, terminal focus, broadcast and pane shutdown rules.
- Copying document text into a new editor when docking: this would lose the live
  entity's undo history, cursor and in-flight draft state.
- Putting GPUI entities directly in `pebrel_split`: the shared split crate must
  remain UI-independent and own only geometry and tree rules.
- Extending native cross-window transfer in this issue: documents need explicit
  dirty/save behavior across windows, while issue #1090 only requires the
  same-window split interaction.
- Adding document cold-restore data to the terminal session schema: the current
  schema intentionally restores terminal sessions; a document format needs its
  own versioned decision and round-trip tests.

## Consequences

- Markdown documents can be viewed side by side while retaining their original
  editor entities and drafts.
- A document group is represented as one top-level tab; leaf names and colors
  survive extraction, while the group's top-level metadata remains attached to
  the group.
- Inactive document leaves release render-only state but remain alive. Closing a
  group checks every leaf for saving or dirty state.
- Cross-window drag and terminal pane behavior remain unchanged.
- A process restart does not restore document groups in this slice; the open
  documents remain subject to the existing document-tab lifecycle.

## Validation

- `cargo check -p pebrel --features gpui-test-support`
- `cargo test -p pebrel --features gpui-test-support gpui_shell::workspace::tab_drag::tests`
- `cargo test -p pebrel --features gpui-test-support gpui_shell::workspace::document_groups::tests`
- `cargo test -p pebrel --features gpui-test-support gpui_shell::workspace::tests`
- `cargo test -p pebrel --features gpui-test-support gpui_shell::workspace::windowing::transfer_tests`
- The document-group tests cover tree joining/removal and hovered-leaf dock
  direction; existing transfer tests cover terminal Alt, outside-window and
  cross-window release behavior.

## Supersedes

None.

## Revisit when

A product requirement asks for document groups to survive restart, or when
cross-window document transfer gains a reviewed save/discard and window
ownership contract.

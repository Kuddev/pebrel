# A local session host owns PTY lifetimes

## Status

Proposed for the primary desktop runtime. This does not identify the cause of #1198.

## Context

An in-process PTY event loop cannot survive the loss of its UI. Hiding a window
only changes visibility; cold-launching the original command can repeat side
effects and cannot resume the same child or an alternate screen.

## Evidence

The previous local [startup path](../../../../pebrel_app/src/gpui_shell/terminal/session.rs)
created the PTY directly. A Linux ARM64 process probe using the real terminal,
service and client modules killed the controlling process with four interactive
shells. All four completed a file handshake without a client and retained their
PIDs when attached. An observer also read the screen while the owner was gone.
This probe did not run GPUI, a Windows installer or a macOS application bundle.

## Decision

One helper per UI generation owns all *new* local PTYs. Existing hosts keep their
children and serve older sessions after an update. The process starts via a
private mode of the product executable, before GUI, logging or runtime setup.
On Unix it creates its own session; on Windows it uses a private temporary image
and the accompanying ConPTY pair so the installer can replace its own files.
An empty host retires after an idle grace interval. No daemon starts at login.

The [platform adapter](../../../../pebrel_app/src/platform/session_host.rs) owns
private discovery records, native file locks, mutual authentication and process
isolation. The loopback handshake binds both nonces, role and socket pair to the
per-host key. Discovery is within the runtime owner's storage boundary. Authentication
excludes other users, not hostile processes already running as the same user.
A public random pane incarnation in a workspace is not a credential. No terminal
output, command line, environment or PTY input is saved in the discovery file.

[Protocol v1](../../../../pebrel_app/src/session_host/protocol.rs) sends length-bounded
control frames and binary payloads. Never retry a create after sending it.
There is one keyboard/resize owner and multiple read-only consumers. An explicit
Close requests shutdown. EOF, detach and connection failures release ownership
without ending the PTY. Only the publisher answers terminal-generated PTY writes
and size requests; UI-dependent events still require the controlling UI.

The PTY worker publishes ordered changes under the same lock used to capture a
[checkpoint](../../pebrel_terminal/term/2026-12-30-terminal-mirror-checkpoint.md).
A slow subscriber loses its bounded queue and rejoins at a new checkpoint; no
socket writes occur on the PTY worker. Client-side parsing maintains an ordinary
rendering Term. A bounded byte suffix warms the parser in a disposable terminal
with no listener. Never replay historical commands or dispatch old OSC callbacks.

## Rejected alternatives

Do not ship a second VT implementation or depend on tmux/WSL. A raw transcript
alone is unbounded and can re-trigger side effects. A per-pane GUI helper wastes
resources; a common host is the isolation boundary for this iteration.

## Consequences

Additional cost includes an authoritative Term, attached mirrors, a short parser
tail, bounded subscriber queues, per-connection workers and one reaper per PTY.
Decoding/encoding work is off the UI thread. Snapshot capture still holds the
terminal lock; the checkpoint test measures this separately. The transport is
local only, not a mobile or network credential. SSH, serial, isolated instances
and explicit recordings keep their existing lifetime. A host crash, session
logout that terminates processes, or OS reboot can still lose tasks. The bounded
suffix is not arbitrary parser serialization: very large partially transmitted
images and frontend-only decorations are not guaranteed across attachment.

## Validation

Run the transport authentication, lock and bounds tests, the terminal checkpoint
suite and the desktop crash test. Check attached and absent clients, old-grid
output before resize, alternate-screen return, explicit close, stale callbacks,
concurrent read-only clients and a real installer handoff separately on each OS.

## Supersedes

None. The existing runtime API still belongs to the GUI process.

## Revisit when

Change the endpoint version before an incompatible wire change. Consider a
separate packaged host when runtime copying is measurable, or a render-delta
transport when duplicate parsing dominates observed interactive workloads.

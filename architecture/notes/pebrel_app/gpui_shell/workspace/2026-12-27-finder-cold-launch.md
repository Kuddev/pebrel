# Opening Finder directories at cold launch

## Status
Implemented; native Finder acceptance pending.

## Context
#1352 reports that opening a folder from Finder while the app is not running
creates a default or restored window in addition to the requested folder.

## Evidence
The native delegate delivers folder URLs separately from command-line arguments.
Previously the initial startup consumed no such event and the warm dispatcher
opened every folder as an additional window.

## Decision
Only a plain macOS launch collects URL batches through the first foreground
dispatch. Consume the launch batch once, validate host directories off-thread,
and pass the first valid directory to the existing startup selection. Open the
remaining directories as regular windows. If update recovery supplied its own
windows, preserve them and open all the requested directories. Later callbacks
continue to the ordinary shell-event queue. Explicit launches retain precedence.

## Rejected alternatives
A fixed sleep adds startup latency and can swallow warm events. Closing a restored
window after receiving a folder would start and discard real processes and could
modify saved session state. Draining the general event channel risks losing
unrelated control requests.

## Consequences
No new runtime method or persistent state. Once the launch batch has been taken,
subsequent opens are warm even when directory validation is still pending.

## Validation
[Launch queue tests](../../../../../pebrel_app/src/gpui_shell/desktop_open.rs)
cover timing, invalid events and explicit launches. A [workspace regression](../../../../../pebrel_app/src/gpui_shell/workspace/windowing/startup.rs)
checks real window counts and initial pane directories. Neither substitutes for
launching an installed bundle through Finder.

## Supersedes
None.

## Revisit when
The native platform exposes a single initial app-open intent or changes the
ordering of application launch and URL callbacks.

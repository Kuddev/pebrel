# Local agent hooks across AppImage mounts

## Status

Implemented for Linux AppImages that provide APPIMAGE and APPDIR.

## Context

A provider keeps its configured command after Pebrel exits. Each AppImage
mount gives the application and its bundled bridge a temporary pathname.
The same provider configuration is also used outside Pebrel, where Codex's
previous notifier must continue to receive its payload.

## Evidence

A Fedora report recorded eight changed Codex hooks after a remount. In the
released 2.6.3 AppImage two separate extractions on Linux x64 with Codex
0.162.1 produced different notify and native hook commands. Removing each
extraction left those commands pointing at a missing executable. The original
report includes a separate shared-daemon session-recovery issue.
[Report](https://github.com/Kuddev/pebrel/issues/633) ·
[Packaged reproduction](https://github.com/Kuddev/pebrel/actions/runs/46242698187)

## Decision

Use the same AppImage identity check as the login launcher. An AppImage puts
its standalone bridge under the user's XDG data directory, at
`pebrel/appimage-hooks/<SHA256>/pebrel-hook`. Packaged bytes determine the
path. A remount reuses the file, and a changed bridge gets a distinct command
that the provider can review. The provider's existing merge owns its entries
and handles migration from an old mount path.

The private directory and executable belong to the current user. Publish a
complete executable atomically without replacing another creator's file.
Check existing bytes and refuse edited or redirected targets. Reuse a verified
inode within one Pebrel process until its identity or change time differs.

## Rejected alternatives

A symlink into the mount would break at unmount. Running the whole AppImage
for every callback would remount a desktop application to forward one event.
Replacing a single helper in place would change the program under an existing
trusted command when switching builds.

## Consequences

Identical bridge binaries share a pathname, including concurrent launches.
Provider configuration stores Unicode strings. If the requested XDG data path
or its canonical path cannot be represented, the installer tries
`$HOME/.local/share`. If both roots are unsuitable, installation returns an
error before changing the provider's commands.
Older sessions retain a working executable across an upgrade. The small bridge
copies stay in the application data directory because another provider profile
can still refer to an earlier build. Debian and extracted portable installations
use the executable shipped in their persistent installation directory.

## Validation

The Linux installer tests cover two helper revisions, six concurrent creators,
existing files or symlinks, and non-UTF-8 data roots. On Ubuntu 22.04 the packaged
candidate migrated the 2.6.3 commands. All eight groups retained the same hook
command across two extractions. After each extraction was removed, that command
and the chained notifier ran. A loose AppDir used its own shipped helper, and
removing the integration restored the original notifier.
[Published and candidate AppImages](https://github.com/Kuddev/pebrel/actions/runs/46247119097)

## Supersedes

None.

## Revisit when

The AppImage supplies a persistent standalone helper installation, or a provider
can invoke a stable package entry point without a per-event mount.

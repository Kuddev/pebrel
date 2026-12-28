# Installing Pebrel

Pebrel 1.6 uses the `pebrel` command, `pebrel.exe`, and Pebrel package names.
Older releases keep their original filenames. Use the new installer to migrate
an existing Nebula installation; configuration migration is handled by the
application at startup.

## Linux Preview

Choose a Linux x86_64 Preview package from the release assets. The available
formats depend on the release version.

- Debian/Ubuntu: install
  `Pebrel-v<version>-linux-x64-preview.deb` with
  `sudo apt install ./Pebrel-v<version>-linux-x64-preview.deb`.
  Remove it with `sudo apt remove pebrel`.
- Fedora: when the release includes `Pebrel-v<version>-linux-x64-preview.rpm`,
  verify the downloaded file against `SHA256SUMS`, then run
  `sudo dnf install ./Pebrel-v<version>-linux-x64-preview.rpm` from the download
  directory. Replace `<version>` with the release number. Install a newer local
  RPM the same way. This is a download, not a DNF repository subscription.
  Remove it with `sudo dnf remove pebrel`.
- AppImage: make
  `Pebrel-v<version>-linux-x64-preview.AppImage` executable and
  run it directly. It does not register itself with the system package manager.
- Portable archive: extract the `tar.gz` and run its `AppRun` launcher. Keep
  the AppDir layout intact so bundled libraries are found correctly.

The Linux target is x86_64 with glibc 2.35 or newer. The
release workflow builds on Ubuntu 22.04 and runs the same
Runtime API conformance suite against the final AppImage under X11 and
Wayland, and against the installed Debian package under X11.

Video wallpapers play local MP4/H.264 files up to 32 MiB, 1280 × 720 and 60 fps.
The Debian package installs the GStreamer base, good and libav plugins.
For the AppImage or tarball on Ubuntu or Debian, install them with
`sudo apt install gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-libav`.
GIF wallpapers use the built-in decoder.

SSH password login works without a keyring. Saving SSH passwords or encrypted-key
passphrases requires `libsecret-tools` and an unlocked Secret Service keyring
(for example GNOME Keyring or a compatible KWallet setup). The Debian package
recommends these dependencies. If storage is unavailable, enter the secret for
the current connection instead; Pebrel does not silently claim to save it.

## NixOS

On x86_64 Linux with Nix flakes enabled, install the application and its hook helper:

```sh
nix profile add github:Kuddev/pebrel#pebrel
```

## macOS Preview

Download the DMG matching the Mac architecture:

- `Pebrel-v<version>-macos-arm64-preview.dmg` for Apple Silicon Macs.
- `Pebrel-v<version>-macos-x64-preview.dmg` for Intel Macs.

Open the DMG and drag **Pebrel** into Applications. The 1.6.0
packages use ad-hoc signing, without Apple notarization. For a
download you have verified and trust, macOS may require **System Settings →
Privacy & Security → Open Anyway** after an initial launch is blocked. Do not
disable Gatekeeper globally. Developer ID/notarized builds are explicitly
identified in their release notes; that mode requires the maintainer's Apple
credentials and fails rather than falling back to ad-hoc signing.

The workflow builds both architectures on native macOS 15 runners. It checks
the final mounted DMG and launches a private installed copy through
LaunchServices with a minimal PATH and unset locale. The package deployment
target is macOS 14, but macOS 14 itself still needs separate runtime validation;
a deployment target is not a tested-OS guarantee.

SSH secrets are stored in macOS Keychain only when requested. A GUI launch uses
a UTF-8 locale and starts from the home directory when launched from `/`, while
an explicit working directory is preserved. Both platforms use the embedded
Maple Mono terminal font without requiring a system font installation.

Pebrel 2.1 connects macOS and Linux tray actions, quick-terminal windows,
login startup, terminal sounds, folder-opening entry points, and local AI-hook
configuration. Linux tray integration requires a desktop status notifier;
Wayland global shortcuts use the desktop portal and its permission flow.
Linux upgrades use the package manager or a new downloaded package, while macOS
can install updates through its native bundle replacement flow.
The release procedure and acceptance checklist are in
[`docs/preview-release-checklist.md`](docs/preview-release-checklist.md).

Earlier CI Preview archives may contain `-preview.<id>` and use `x86_64` /
`aarch64` filenames; those older builds use the Debian package name
`pebrel-preview` and the macOS bundle name **Pebrel Preview**. The 1.6.0 platform
Preview packages use `pebrel` and **Pebrel**, as described above.

## Optional SSH agent forwarding

The built-in SSH client can forward the desktop's system agent for a trusted
host. In the OpenSSH configuration read by **the desktop application**, set
`ForwardAgent yes` in that host's `Host` block and open a new pane. A config
inside WSL is separate from the Windows desktop configuration. Put specific
host rules before wildcard defaults. Omit this option or set it to `no` to
keep forwarding off. Using an agent to log in does not turn forwarding on.

Only enable this for hosts you trust: while the shell is open the remote host
can request public identities and signatures. Private keys stay with the local
agent, whose own policy determines whether approval is required. Forwarding
uses the OpenSSH pipe on Windows or `SSH_AUTH_SOCK` on Unix. On Unix both
`IdentityAgent SSH_AUTH_SOCK` and `IdentityAgent $SSH_AUTH_SOCK` name the system
endpoint. On Windows omit `IdentityAgent`: the named pipe is not selected by
that environment variable. Custom paths, Pageant, agent management and extensions
are not forwarded.
The server must allow agent forwarding. Forwarded shells use dedicated
connections; other saved hosts, jumps and standalone file transfers do not
inherit the grant.

## Windows installer (recommended)

1. Download `Pebrel-v<version>-windows-x64-setup.exe` from the
   [Releases](https://github.com/Kuddev/pebrel/releases/latest) page.
2. Follow the wizard to choose the installation directory and optional desktop
   or Windows sign-in shortcuts. The default per-user installation does not
   require administrator rights.
3. The installer offers system installation of the bundled Maple Mono font and
   can launch Pebrel on the final page. The application also embeds the font.

### Upgrade an existing Nebula installation

The installer keeps the existing application identity so Windows treats Pebrel
as an upgrade. A registered installation ending in `Nebula Terminal` moves to
the sibling `Pebrel` directory. For the old default installation, this changes
`%LOCALAPPDATA%\Programs\Nebula Terminal` to
`%LOCALAPPDATA%\Programs\Pebrel`. Other custom directory names are preserved,
and an explicitly chosen installer directory takes precedence.

Close the old application normally before installing. The installer updates its
managed shortcuts and PATH entry, installs `pebrel.exe` and
`runtime/pebrel-hook.exe`, and removes recognized old program files. Unknown
files and user configuration remain in place. If cleanup fails after the new
program is installed, the installer reports the failure and retains retry state.

On startup, Pebrel copies old application data into `%APPDATA%\Pebrel` without
overwriting newer files. The old data directory remains available for recovery
and existing absolute configuration imports. See
[Lua configuration and migration](docs/lua-configuration.md#existing-nebula-data)
for discovery order and the `PEBREL_*` environment variables.

Uninstalling closes Pebrel, runs `pebrel setup-ai --remove` before deleting the
program files, and removes Pebrel's Claude, Codex, opencode, and Pi integration.
Other user-owned hook and notifier entries are preserved.

## Portable archive

1. Download `Pebrel-v<version>-windows-x64.zip` from the Releases page.
2. Unzip it anywhere.
3. Run `pebrel.exe`. The portable application includes its terminal font, so
   no separate font installation is required. The installer offers optional
   system font installation for use in other applications.

Keep the extracted directory structure intact:

| Path | Purpose |
| --- | --- |
| `pebrel.exe` | the terminal |
| `README.md` | overview and usage |
| `runtime/pebrel-hook.exe` | AI turn-notification bridge (Claude Code / Codex) |
| `runtime/conpty.dll` + `runtime/OpenConsole.exe` | modern ConPTY host (correct resize, fast tab spawn) |
| `docs/CHANGELOG.md` + `docs/INSTALL.md` + `docs/lua-configuration.md` | release changes, installation, and Lua configuration |
| `skills/pebrel-runtime/` | instructions for controlling Pebrel through its Runtime API |
| `licenses/` | Pebrel and third-party license notices |

## Build from source

Install [rustup](https://rustup.rs) and the build dependencies for your platform.
The repository pins Rust 1.97.1 in `rust-toolchain.toml`. Linux dependency packages
are listed in `.github/workflows/release.yml`; macOS requires Xcode command-line
tools with macOS SDK 26 or newer (`xcrun --sdk macosx --show-sdk-version`) for
the native Liquid Glass window controls. This build requirement does not raise
the macOS 14 minimum runtime version. Windows requires Windows 10 1809+ / 11
and a supported Rust linker toolchain.

The matching server compatibility target is **Windows Server 2019 Desktop
Experience (build 17763)**. The desktop renderer requires Direct3D feature level
10.1 or later. Server Core and releases before Server 2019 are outside this target.
The installer retains the 17763 minimum; newer window effects are optional and
the console transport can fall back to the older ConPTY input mode. Hosted CI
runs on newer Windows versions, so it does not replace runtime acceptance on a
Server 2019 desktop or the intended Remote Desktop/graphics configuration.

```powershell
git clone https://github.com/Kuddev/pebrel
cd pebrel
cargo build --release --locked -p pebrel --bin pebrel --features gpui-shell
```

Build and assemble the portable archive with:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/package-release.ps1 `
  -Version unreleased -Force
```

The script builds the release workspace, verifies every required input, stages
the directory layout above, creates the ZIP, and prints its file count, packed
and unpacked sizes, and SHA-256. Final releases must use a fresh build;
`-SkipBuild` and `-AllowStale` are reserved for packaging-script tests.

Build the wizard-based installer with Inno Setup 6.7.3:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/build-installer.ps1 -Force
```

The installer build validates the same runtime inputs, pins and verifies the
UTF-8 Simplified Chinese wizard translation, and prints the setup executable's
size and SHA-256. Pass `-InnoCompiler` when `ISCC.exe` is installed in a custom
directory.

## First run

- Toast notifications register under the `Pebrel` app identity automatically.
- Claude Code / Codex turn notifications are wired on first boot
  (`pebrel setup-ai --remove` to undo; `pebrel notify-test` to verify the
  toast pipeline).
- New configuration uses `%APPDATA%\Pebrel\pebrel.lua`. Run
  `pebrel config init --language system` to create an annotated template and
  `pebrel config check` to validate it. Legacy Nebula configuration is supported
  when no Pebrel configuration is present; see the discovery order in the
  [Lua guide](docs/lua-configuration.md#discovery-order).
- Linux uses `$XDG_CONFIG_HOME/pebrel/pebrel.lua` (normally
  `~/.config/pebrel/pebrel.lua`); macOS uses
  `~/Library/Application Support/Pebrel/pebrel.lua`. Native package and runtime
  acceptance requirements are described in the Preview sections above.
- Visual settings remain available in the in-app settings panel.

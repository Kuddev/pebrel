<p align="center">
  <img src="extra/logo/nebula.png" alt="Pebrel icon" width="128" height="128" />
</p>

<h1 align="center">Pebrel</h1>

<p align="center">
  <strong>A fast, GPU-accelerated cross-platform terminal, SSH workspace, and native home for AI CLI workflows.</strong>
</p>

<p align="center">
  Built with Rust and GPUI for Windows, macOS, Linux, and Android.
</p>

<p align="center">
  <a href="https://github.com/Kuddev/pebrel/releases/latest"><img src="https://img.shields.io/github/v/release/Kuddev/pebrel?style=flat-square&color=2f81f7&logo=github" alt="Latest Release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/Kuddev/pebrel?style=flat-square&color=3fb950" alt="License" /></a>
  <a href="https://github.com/Kuddev/pebrel/stargazers"><img src="https://img.shields.io/github/stars/Kuddev/pebrel?style=flat-square&color=ffd33d&logo=github" alt="Stars" /></a>
  <a href="https://pebrel.com/docs/"><img src="https://img.shields.io/badge/Docs-pebrel.com-0969da?style=flat-square&logo=readthedocs&logoColor=white" alt="Documentation" /></a>
  <a href="https://discord.gg/VFn4rcxmhn"><img src="https://img.shields.io/badge/Discord-Join-5865F2?style=flat-square&logo=discord&logoColor=white" alt="Discord" /></a>
  <a href="https://linux.do"><img src="https://img.shields.io/badge/%E5%8F%8B%E9%93%BE-linux.do-ffb003?style=flat-square&logo=discourse&logoColor=white" alt="linux.do" /></a>
</p>

<p align="center">
  <a href="#download"><strong>Download</strong></a> ·
  <a href="https://pebrel.com/docs/"><strong>Documentation</strong></a> ·
  <a href="CHANGELOG.md"><strong>Changelog</strong></a> ·
  <a href="CONTRIBUTING.md"><strong>Contributing</strong></a>
</p>

<p align="center">
  <strong>English</strong> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.ja.md">日本語</a>
</p>

<p align="center">
  <img src="docs/screenshots/nebula-top-tabs.png" alt="Terminal tabs in Pebrel" width="1040" />
</p>

## 💖 Sponsors

<table>
  <tr>
    <td align="center" width="240">
      <a href="https://cn.aiapi.bot/invite?code=MCYLZ5H6FR"><img src="extra/logo/sponsor_aiapi.png" alt="AIAPI" width="200" /></a><br />
      <a href="https://cn.aiapi.bot/invite?code=MCYLZ5H6FR"><strong>AIAPI</strong></a>
    </td>
    <td>
      <p><strong>Special thanks to AIAPI for sponsoring this project!</strong></p>
      <p>AIAPI is dedicated to building the most stable AI model relay on the web, providing a unified API for solo developers, tech teams, and enterprises. We deliver full-power, unthrottled Claude and GPT models—zero lobotomization, zero dilution, and 100% pure native performance. Backed by dynamic multi-route scheduling for high availability, complete transparency in latency and billing, and top-tier after-sales support that always has your back, AIAPI cuts API costs by 40%–98% compared to official rates.</p>
      <p><a href="https://cn.aiapi.bot/invite?code=MCYLZ5H6FR">Visit AIAPI</a></p>
    </td>
  </tr>
</table>

For business cooperation or sponsorship, contact: [fickleheartedkeys@163.com](mailto:fickleheartedkeys@163.com)

<p align="center">
  <strong>Pebrel WeChat Community</strong>
</p>

<p align="center">
  <a href="extra/community/wechat-group-2026-12-16.jpg"><img src="extra/community/wechat-group-2026-12-16.jpg" alt="QR code for the Pebrel WeChat group, valid before December 16, 2026" width="300" /></a>
</p>

<p align="center">
  Scan with WeChat to join. Valid before December 16, 2026. Click the image to view full size.
</p>

## Highlights

Pebrel (formerly Nebula) unifies local shells, remote SSH/SFTP hosts, project files, and AI coding CLIs in a native GPU-accelerated workspace across desktop and Android.

- **Native GPU Workspace** — Rust & GPUI interface with sidebar or top tabs, draggable split panes, saved layouts, frosted/translucent themes, Windows background residency, and 11 UI languages ([Workspace](https://pebrel.com/docs/workspace/), [Themes](https://pebrel.com/docs/themes/)).
- **First-Class AI CLI Hub** — Dedicated icons, activity states, hook-driven progress/attention signals, pane-scoped notifications, clipboard image pasting, and a native Markdown/LaTeX answer reader with no WebView ([AI Workflows](https://pebrel.com/docs/agents/), [Documents](https://pebrel.com/docs/documents/)).
- **Zero-Plugin Intelligent Completion** — Built-in engine that discovers Git branches, project scripts, SSH aliases, WSL distributions, and current-directory files with Inline, List, and Hybrid modes ([Completions](https://pebrel.com/docs/completions/)).
- **Built-in SSH, SFTP & Version Control** — Multi-field SSH host search, SSH config aliases, jump hosts & proxies, SFTP browsing/transfers, local file tree, and integrated Git/SVN workflows ([SSH](https://pebrel.com/docs/ssh/), [SFTP](https://pebrel.com/docs/sftp/), [VCS](https://pebrel.com/docs/vcs/)).
- **Desktop + Android Companion** — Native Android preview app with OpenSSH/SFTP, tmux support, and QR pairing over a self-hosted relay ([Mobile](https://pebrel.com/docs/mobile/)).
- **Scriptable & Automation-Ready** — Validated live-reloading Lua configuration (with TOML compatibility) and CLI runtime controls ([Configuration](https://pebrel.com/docs/configuration/), [Runtime](https://pebrel.com/docs/runtime/)).

## Download

Download the matching package from the **[latest release](https://github.com/Kuddev/pebrel/releases/latest)**.

| Platform | Architecture | Packages | Channel |
| --- | --- | --- | --- |
| Windows 10 1809+ / 11 | `x64`, `ARM64` | Installer (`-setup.exe`), portable `.zip` | Stable |
| macOS 14+ *(CI verified on macOS 15)* | Apple Silicon (`arm64`), Intel (`x64`) | `.dmg` | Preview |
| Linux (`glibc 2.35+`) | `x64` | `.AppImage`, `.deb`, portable `.tar.gz` | Preview |
| Android | Universal (`arm64-v8a`, `x86_64`) | `.apk` | Preview |
| Self-hosted Relay | Linux (`x86_64`, `aarch64`) | `Pebrel-v<version>-relay-manual.tar.gz` | Preview |

- **Windows**: Run `-setup.exe`, or extract the `.zip` and launch `pebrel.exe` while keeping the bundled directories together.
- **macOS**: Open the `.dmg` and drag Pebrel into Applications. Ad-hoc-signed preview builds may require **Open Anyway** in **System Settings → Privacy & Security** on first launch.
- **Linux**: Install the `.deb`, make the `.AppImage` executable, or extract the `.tar.gz`.
- **Android & Relay**: Install the `.apk` on your phone. To pair desktop sessions through a self-hosted relay, configure an SSH host in the mobile app, install the relay, then select the host under desktop **Settings → Phone connection → Relay** to scan the pairing QR code. See the [Mobile Guide](https://pebrel.com/docs/mobile/) and [Offline Relay Installation](mobile/relay-native/INSTALL.md).

See [INSTALL.md](INSTALL.md) and the [Installation Docs](https://pebrel.com/docs/installation/) for full platform requirements, native tray/shortcut setup, and upgrading from Nebula.

## Feature Tour

### AI CLI Workflows & Split Panes

Run Claude Code, Codex, OpenCode, and local shells side by side with per-pane working directories, hook-backed activity indicators, pane-linked notifications, optional session restoration, and clipboard PNG image pasting across local, WSL, and SSH sessions.

<p align="center">
  <img src="docs/screenshots/split-ai-workflows.png" alt="OpenCode, Claude Code, and Codex running in split panes" width="1040" />
</p>

<details>
<summary>AI activity sidebar preview</summary>

<p align="center">
  <img src="docs/screenshots/ai-sidebar.png" alt="AI activity sidebar" width="300" />
</p>

</details>

### Zero-Plugin Intelligent Completion

Get live candidates from your Git repository, npm/project scripts, SSH config, WSL distributions, and current directory—even on first use, without a shell plugin or AI call. Choose **Inline**, **List**, or **Hybrid** completion in Settings.

<p align="center">
  <img src="docs/screenshots/intelligent-completion.gif" alt="First-use completion for Git, npm, SSH, WSL, and cat in Pebrel" width="960" />
</p>

<details>
<summary>How history completion differs</summary>

History completion recalls commands you have already executed (`echo dep` → `echo deployment finished`), while intelligent completion above discovers candidates directly from your environment.

<p align="center">
  <img src="docs/screenshots/history-completion.gif" alt="Recalling a previously executed command with history completion" width="960" />
</p>

</details>

### Native SSH, SFTP & Document Rendering

Connect with saved hosts, SSH config aliases, jump hosts, proxies, key/interactive authentication, and host-key verification. Browse remote SFTP directories, open captured AI answers or Markdown files with native mathematical typesetting, and switch between light, dark, and translucent themes.

<p align="center">
  <img src="docs/screenshots/ssh.gif" alt="Native SSH session in Pebrel" width="1040" />
</p>

<p align="center">
  <img src="docs/screenshots/native-math-rendering.png" alt="Native Markdown and formula rendering without a WebView" width="1040" />
</p>

<p align="center">
  <img src="docs/screenshots/themes.png" alt="Application themes in Pebrel" width="1040" />
</p>

## Configuration & Building

### Configure with Lua

```sh
pebrel config init --language en-US
pebrel config check
```

Lua configuration uses `require 'pebrel'` and `pebrel.config_builder()` with live reload and automatic fallback to the last valid config. Existing TOML configurations remain supported. See [docs/lua-configuration.md](docs/lua-configuration.md) and the [Configuration Docs](https://pebrel.com/docs/configuration/).

### Build from Source

With the pinned Rust toolchain and platform dependencies installed (see [INSTALL.md](INSTALL.md)):

```sh
cargo build --release --locked -p pebrel --bin pebrel --features gpui-shell
```

`gpui-shell` is the default product interface; the legacy renderer is only compiled behind the explicit `legacy-shell` feature.

## Documentation

Full guides are published at **[pebrel.com/docs](https://pebrel.com/docs/)**:

| Topic | Guide |
| --- | --- |
| Getting Started | [Quickstart](https://pebrel.com/docs/quickstart/) · [Installation](https://pebrel.com/docs/installation/) |
| Terminal & AI | [Workspace](https://pebrel.com/docs/workspace/) · [AI Workflows](https://pebrel.com/docs/agents/) · [Completions](https://pebrel.com/docs/completions/) · [Runtime](https://pebrel.com/docs/runtime/) |
| Remote & Mobile | [SSH](https://pebrel.com/docs/ssh/) · [SFTP](https://pebrel.com/docs/sftp/) · [Android & Relay](https://pebrel.com/docs/mobile/) |
| Customization & Help | [Configuration](https://pebrel.com/docs/configuration/) · [Themes](https://pebrel.com/docs/themes/) · [Troubleshooting](https://pebrel.com/docs/troubleshooting/) |
| Engineering | [Architecture](docs/architecture.md) · [Internationalization](docs/internationalization.md) |

## Contact & Links

<p>
  <a href="https://discord.gg/VFn4rcxmhn"><img src="https://img.shields.io/badge/Discord-Join%20Community-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Join Pebrel Discord" /></a>
  <a href="https://github.com/Kuddev/pebrel/issues"><img src="https://img.shields.io/badge/GitHub-Issues-24292f?style=for-the-badge&logo=github&logoColor=white" alt="GitHub Issues" /></a>
  <a href="https://pebrel.com"><img src="https://img.shields.io/badge/Website-pebrel.com-2f81f7?style=for-the-badge&logo=googlechrome&logoColor=white" alt="pebrel.com" /></a>
</p>

<p>
  <a href="https://trendshift.io/repositories/127463?utm_source=trendshift-badge&amp;utm_medium=badge&amp;utm_campaign=badge-trendshift-127463" target="_blank" rel="noopener noreferrer"><img src="https://trendshift.io/api/badge/trendshift/repositories/127463/daily?language=Rust" alt="Kuddev/pebrel | Trendshift" width="220" /></a>
</p>

<p>
  <a href="https://atomgit.com/kettys/pebrel"><img src="https://atomgit.com/kettys/pebrel/star/badge.svg" alt="AtomGit Stars" /></a>
  <a href="https://hub.xerj.org/contributors/Kuddev"><img src="https://hub.xerj.org/contributors/Kuddev/badge.svg" alt="XERJ Corpus Hub contributor" /></a>
</p>

## Community

- **[linux.do](https://linux.do)** - A thriving developer community.

## Contributing & Security

- Contributions are welcome—please read [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/architecture.md](docs/architecture.md) before opening a pull request.
- To report a vulnerability privately, see [SECURITY.md](SECURITY.md).

<a href="https://github.com/Kuddev/pebrel/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=Kuddev/pebrel" alt="Pebrel contributors" />
</a>

## Acknowledgements

Pebrel builds on open-source terminal, UI, and font components. Provenance, copyright, and license notices are preserved in [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES) and [licenses/](licenses/).

<p>Thanks to <a href="https://molchuan.com/"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="extra/logo/acknowledgement_1molchuan_dark.png">
  <img alt="1molchuan" src="extra/logo/acknowledgement_1molchuan_light.png" width="120">
</picture></a> for providing extra support for Pebrel's development.</p>

## License

Pebrel is licensed under the **[GNU General Public License v3.0](LICENSE)** (`GPL-3.0-or-later`).

## ⭐ Star History

<a href="https://star-history.com/#Kuddev/pebrel&Date">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=Kuddev/pebrel&type=Date&theme=dark" />
    <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=Kuddev/pebrel&type=Date" />
    <img alt="Star History Chart" src="https://api.star-history.com/svg?repos=Kuddev/pebrel&type=Date" />
  </picture>
</a>

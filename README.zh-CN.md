<p align="center">
  <img src="extra/logo/nebula.png" alt="Pebrel 图标" width="128" height="128" />
</p>

<h1 align="center">Pebrel</h1>

<p align="center">
  <strong>快速、GPU 加速的跨平台终端、SSH 工作区与原生 AI CLI 会话空间。</strong>
</p>

<p align="center">
  基于 Rust 与 GPUI 构建，覆盖 Windows、macOS、Linux 与 Android。
</p>

<p align="center">
  <a href="https://github.com/Kuddev/pebrel/releases/latest"><img src="https://img.shields.io/github/v/release/Kuddev/pebrel?style=flat-square&color=2f81f7&logo=github" alt="最新版本" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/Kuddev/pebrel?style=flat-square&color=3fb950" alt="许可协议" /></a>
  <a href="https://github.com/Kuddev/pebrel/stargazers"><img src="https://img.shields.io/github/stars/Kuddev/pebrel?style=flat-square&color=ffd33d&logo=github" alt="Stars" /></a>
  <a href="https://pebrel.com/docs/"><img src="https://img.shields.io/badge/%E6%96%87%E6%A1%A3-pebrel.com-0969da?style=flat-square&logo=readthedocs&logoColor=white" alt="官方文档" /></a>
  <a href="https://discord.gg/VFn4rcxmhn"><img src="https://img.shields.io/badge/Discord-Join-5865F2?style=flat-square&logo=discord&logoColor=white" alt="Discord" /></a>
  <a href="https://linux.do"><img src="https://img.shields.io/badge/%E5%8F%8B%E9%93%BE-linux.do-ffb003?style=flat-square&logo=discourse&logoColor=white" alt="linux.do" /></a>
</p>

<p align="center">
  <a href="#下载"><strong>立即下载</strong></a> ·
  <a href="https://pebrel.com/docs/"><strong>使用文档</strong></a> ·
  <a href="CHANGELOG.md"><strong>更新日志</strong></a> ·
  <a href="CONTRIBUTING.md"><strong>参与贡献</strong></a>
</p>

<p align="center">
  <a href="README.md">English</a> · <strong>简体中文</strong> · <a href="README.ja.md">日本語</a>
</p>

<p align="center">
  <img src="docs/screenshots/nebula-top-tabs.png" alt="Pebrel 终端标签" width="1040" />
</p>

## 💖 赞助商

<table>
  <tr>
    <td align="center" width="240">
      <a href="https://cn.aiapi.bot/invite?code=MCYLZ5H6FR"><img src="extra/logo/sponsor_aiapi.png" alt="AIAPI" width="200" /></a><br />
      <a href="https://cn.aiapi.bot/invite?code=MCYLZ5H6FR"><strong>AIAPI</strong></a>
    </td>
    <td>
      <p><strong>感谢 AIAPI 对本项目的强力支持！</strong></p>
      <p>AIAPI 致力于打造全网最稳定的 AI 模型中转站，面向个人开发者、技术团队与企业提供一站式统一接口。我们主打满血 Claude、满血 GPT 等顶尖模型，坚持原汁原味、绝不降智、不掺一滴水。依托动态多路调度保障高可用，性能、响应耗时与账单全程透明；配备顶级售后团队，问题极速响应、全程保驾护航。根据模型与路由策略，调用成本比官方基准价直降 40%–98%。</p>
      <p><a href="https://cn.aiapi.bot/invite?code=MCYLZ5H6FR">访问 AIAPI</a></p>
    </td>
  </tr>
</table>

商业合作或赞助，请联系：[fickleheartedkeys@163.com](mailto:fickleheartedkeys@163.com)

<p align="center">
  <strong>Pebrel 微信交流群</strong>
</p>

<p align="center">
  <a href="extra/community/wechat-group-2026-12-16.jpg"><img src="extra/community/wechat-group-2026-12-16.jpg" alt="Pebrel 微信交流群二维码，2026 年 12 月 16 日前有效" width="300" /></a>
</p>

<p align="center">
  微信扫码加入，2026 年 12 月 16 日前有效。点击图片可查看原图。
</p>

## 核心特性

Pebrel（原名 Nebula）将本地 Shell、远程 SSH/SFTP 主机、项目文件与 AI 命令行工具整合进同一个 GPU 加速的原生工作区，覆盖桌面端与 Android。

- **原生 GPU 工作区** — 基于 Rust 与 GPUI 渲染，支持侧栏/顶部标签、拖拽分屏、布局持久化、雾面/透明主题、Windows 后台驻留与 11 种界面语言（[工作区](https://pebrel.com/docs/workspace/)、[主题](https://pebrel.com/docs/themes/)）。
- **原生 AI CLI 中心** — 专属图标与运行态、基于 Hook 的进度与待处理提醒、窗格级通知跳转、剪贴板图片粘贴，以及不依赖 WebView 的原生 Markdown/LaTeX 回答阅读器（[AI 工作流](https://pebrel.com/docs/agents/)、[文档阅读](https://pebrel.com/docs/documents/)）。
- **零插件智能补齐** — 内置补齐引擎，无需 Shell 插件或 AI 请求即可发现 Git 分支、项目脚本、SSH 别名、WSL 发行版与当前目录文件，支持行内、列表与混合模式（[智能补齐](https://pebrel.com/docs/completions/)）。
- **内置 SSH、SFTP 与版本控制** — 多字段主机检索、SSH 配置别名、跳板机与代理、SFTP 浏览与传输、本地文件树及集成 Git/SVN 操作（[SSH](https://pebrel.com/docs/ssh/)、[SFTP](https://pebrel.com/docs/sftp/)、[版本控制](https://pebrel.com/docs/vcs/)）。
- **桌面端 + Android 伴侣端** — 原生 Android 预览版应用，支持 OpenSSH/SFTP、tmux 与基于自建中转的扫码配对（[移动端](https://pebrel.com/docs/mobile/)）。
- **Lua 配置与自动化控制** — 支持校验与热重载的 Lua 配置（兼容既有 TOML 配置）及命令行 Runtime 控制能力（[配置指南](https://pebrel.com/docs/configuration/)、[Runtime](https://pebrel.com/docs/runtime/)）。

## 下载

前往 **[GitHub Releases 最新发布](https://github.com/Kuddev/pebrel/releases/latest)** 下载对应平台安装包。

| 平台 | 架构 | 安装包 | 渠道 |
| --- | --- | --- | --- |
| Windows 10 1809+ / 11 | `x64`、`ARM64` | 安装器（`-setup.exe`）、便携版 `.zip` | Stable |
| macOS 14+ *（CI 实测于 macOS 15）* | Apple Silicon (`arm64`)、Intel (`x64`) | `.dmg` | Preview |
| Linux（`glibc 2.35+`） | `x64` | `.AppImage`、`.deb`、便携版 `.tar.gz` | Preview |
| Android | 通用版（`arm64-v8a`、`x86_64`） | `.apk` | Preview |
| 自建中转套件 | Linux（`x86_64`、`aarch64`） | `Pebrel-v<版本>-relay-manual.tar.gz` | Preview |

- **Windows**：运行 `-setup.exe` 安装，或解压 `.zip` 后直接启动 `pebrel.exe`（保留随包目录结构）。
- **macOS**：打开 `.dmg` 并将 Pebrel 拖入“应用程序”。临时签名的预览版首次启动可能需要在 **系统设置 → 隐私与安全性** 中点击 **仍要打开**。
- **Linux**：安装 `.deb`，为 `.AppImage` 赋予执行权限，或解压 `.tar.gz` 运行。
- **Android 与自建中转**：在手机安装 `.apk`。如需通过自建中转配对桌面会话，请先在手机端添加 SSH 主机并完成中转安装，随后在桌面端 **设置 → 手机连接 → 中转服务器** 选择同一主机生成二维码扫码配对。详见 [移动端指南](https://pebrel.com/docs/mobile/) 与 [离线中转安装说明](mobile/relay-native/INSTALL.md)。

完整平台要求、系统托盘/快捷终端集成与旧版 Nebula 升级步骤，请参阅 [INSTALL.md](INSTALL.md) 与 [安装文档](https://pebrel.com/docs/installation/)。

## 功能一览

### AI CLI 工作流与分屏

在同一个窗口内并行运行 Claude Code、Codex、OpenCode 与本地 Shell，支持窗格独立工作目录、Hook 驱动的活动状态、定位到来源窗格的通知、可选会话恢复，以及在本地、WSL 与 SSH 中直接粘贴剪贴板图片。

<p align="center">
  <img src="docs/screenshots/split-ai-workflows.png" alt="OpenCode、Claude Code 与 Codex 分屏工作流" width="1040" />
</p>

<details>
<summary>查看 AI 活动侧栏截图</summary>

<p align="center">
  <img src="docs/screenshots/ai-sidebar.png" alt="AI 活动侧栏" width="300" />
</p>

</details>

### 零插件智能补齐

直接从当前 Git 仓库、npm/项目脚本、SSH 配置、WSL 发行版与当前目录发现候选，首次输入即可补齐，无需额外 Shell 插件或 AI 请求。设置中可自由切换**行内**、**列表**或**混合**模式。

<p align="center">
  <img src="docs/screenshots/intelligent-completion.gif" alt="Pebrel 首次输入 Git、npm、SSH、WSL 和 cat 时的智能补齐" width="960" />
</p>

<details>
<summary>历史补齐与智能补齐的区别</summary>

历史补齐用于回填曾经执行过的命令（例如 `echo dep` → `echo deployment finished`）；而上方演示的智能补齐直接从当前环境实时发现候选。

<p align="center">
  <img src="docs/screenshots/history-completion.gif" alt="从历史记录补齐已执行过的命令" width="960" />
</p>

</details>

### 原生 SSH、SFTP 与文档排版

内置主机管理、SSH 配置别名、跳板与代理、密钥/交互认证与主机密钥校验；支持 SFTP 文件传输、无 WebView 的原生 Markdown 与数学公式排版，以及丰富的浅色、深色与毛玻璃主题。

<p align="center">
  <img src="docs/screenshots/ssh.gif" alt="原生 SSH 会话" width="1040" />
</p>

<p align="center">
  <img src="docs/screenshots/native-math-rendering.png" alt="无 WebView 的原生公式排版" width="1040" />
</p>

<p align="center">
  <img src="docs/screenshots/themes.png" alt="Pebrel 应用主题" width="1040" />
</p>

## 配置与构建

### Lua 配置

```sh
pebrel config init --language zh-CN
pebrel config check
```

Lua 配置通过 `require 'pebrel'` 与 `pebrel.config_builder()` 编写，支持实时热重载，校验失败时自动回退至上一份有效配置，同时兼容既有 TOML 配置。详见 [docs/lua-configuration.md](docs/lua-configuration.md) 与 [配置文档](https://pebrel.com/docs/configuration/)。

### 从源码构建

安装项目固定的 Rust 工具链及平台依赖（见 [INSTALL.md](INSTALL.md)）后运行：

```sh
cargo build --release --locked -p pebrel --bin pebrel --features gpui-shell
```

`gpui-shell` 为默认产品界面；旧渲染器仅在显式启用 `legacy-shell` 特性时编译。

## 文档索引

完整文档托管在 **[pebrel.com/docs](https://pebrel.com/docs/)**：

| 主题 | 文档入口 |
| --- | --- |
| 快速上手 | [快速开始](https://pebrel.com/docs/quickstart/) · [安装说明](https://pebrel.com/docs/installation/) |
| 终端与 AI | [工作区](https://pebrel.com/docs/workspace/) · [AI 工作流](https://pebrel.com/docs/agents/) · [智能补齐](https://pebrel.com/docs/completions/) · [Runtime 控制](https://pebrel.com/docs/runtime/) |
| 远程与移动端 | [SSH](https://pebrel.com/docs/ssh/) · [SFTP](https://pebrel.com/docs/sftp/) · [Android 与中转](https://pebrel.com/docs/mobile/) |
| 个性化与排障 | [配置指南](https://pebrel.com/docs/configuration/) · [主题外观](https://pebrel.com/docs/themes/) · [故障排除](https://pebrel.com/docs/troubleshooting/) |
| 工程与架构 | [架构设计](docs/architecture.md) · [多语言规范](docs/internationalization.md) |

## 联系方式

<p>
  <a href="https://discord.gg/VFn4rcxmhn"><img src="https://img.shields.io/badge/Discord-Join%20Community-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="加入 Pebrel Discord" /></a>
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

## 友情链接

- **[linux.do](https://linux.do)** - 新的理想型社区。

## 参与贡献与安全

- 欢迎提交 Issue 与 Pull Request，提交前请先阅读 [CONTRIBUTING.md](CONTRIBUTING.md) 与 [docs/architecture.md](docs/architecture.md)。
- 如需私密报告安全漏洞，请参阅 [SECURITY.md](SECURITY.md)。

<a href="https://github.com/Kuddev/pebrel/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=Kuddev/pebrel" alt="Pebrel 贡献者" />
</a>

## 致谢

Pebrel 使用了第三方终端、界面和字体组件，组件来源、版权与许可证声明统一保留在 [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES) 和 [licenses/](licenses/) 中。

<p>感谢 <a href="https://molchuan.com/"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="extra/logo/acknowledgement_1molchuan_dark.png">
  <img alt="1molchuan" src="extra/logo/acknowledgement_1molchuan_light.png" width="120">
</picture></a> 为 Pebrel 的开发提供额外支持。</p>

## 开源许可

本项目采用 **[GNU General Public License v3.0](LICENSE)**（`GPL-3.0-or-later`）开源许可协议。

## ⭐ Star History

<a href="https://star-history.com/#Kuddev/pebrel&Date">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=Kuddev/pebrel&type=Date&theme=dark" />
    <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=Kuddev/pebrel&type=Date" />
    <img alt="Star History Chart" src="https://api.star-history.com/svg?repos=Kuddev/pebrel&type=Date" />
  </picture>
</a>

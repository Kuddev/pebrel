# 支持的 AI 命令行工具

<figure><img src="/images/v27-settings-agents.webp" alt="Pebrel 2.7.3 编程智能体管理设置页面" loading="lazy" width="1440" height="900" decoding="async"><figcaption>在「设置 → Agents」中自动检测本机已安装的 Claude Code、Codex、OpenCode、Cursor Agent、Kimi Code 等智能体 CLI。</figcaption></figure>

## Pebrel 如何对待 AI 命令行工具

Claude Code、Codex 等工具本质上是运行在终端里的程序，任何 CLI 或 TUI 都可以直接在 Pebrel 中运行。在此之上，Pebrel 会识别正在运行的工具，提供专属图标、任务状态、系统通知、回答阅读和对话接续。

支持深度分为三层：

| 层级 | 你会得到什么 | 需要你做什么 |
| --- | --- | --- |
| **识别** | Pebrel 认出工具名称，显示专属或通用图标 | 不需要，直接运行即可 |
| **屏幕识别** | 根据终端画面判断工具正在工作，还是在等待确认 | 不需要 |
| **Agent 集成** | 工具主动上报开始、完成、等待权限或报错等事件，触发精准通知，并支持会话恢复与分叉 | Claude Code 和 Codex 默认开启；其他工具在 **设置 → Agents** 里打开一次 |

如果客户端支持 **OSC 7501** 协议并发送了有效状态报告，桌面三端的本地终端和内置 SSH 会直接解析该协议，表达空闲、进行、完成、阻塞、报错及细分请求类型。状态优先级顺序为：窗格或连接故障优先，其次有效 OSC 7501 报告，再次 Agent Hook 事件，最后屏幕与进程识别。

## 支持 Agent 集成的工具

**设置 → Agents**（页面标题为“编程智能体”）中列出了以下 15 个支持本地 Hook 集成的工具（另含 Hermes 用于发现与启动）。Claude Code 和 Codex 默认开启，其余工具默认关闭；打开开关后重启对应工具即可生效，详见[配置 Agent 集成](/docs/hooks/)。

在通过 Pebrel 建立的内置 SSH 连接中，会自动为服务器上的 Claude Code、Codex、OpenCode 和 Pi 配置集成；WSL 中支持 Claude Code 和 Codex。

| 工具 | 启动命令 | 专属图标 | 恢复对话 | 分叉对话 |
| --- | --- | :---: | :---: | :---: |
| Claude Code | `claude` | ✓ | ✓ | ✓ |
| Codex | `codex` | ✓ | ✓ | ✓ |
| OpenCode | `opencode` | ✓ | ✓ | ✓ |
| Cursor Agent | `agent`、`cursor-agent` | — | ✓ | — |
| Kimi Code | `kimi` | ✓ | ✓ | ✓ |
| Pi | `pi` | ✓ | ✓ | ✓ |
| Oh My Pi | `omp`（亦支持 `bunx @oh-my-pi/pi-coding-agent` 等包名启动） | ✓ | ✓ | ✓ |
| GitHub Copilot | `copilot` | — | ✓ | — |
| Grok | `grok` | ✓ | ✓ | ✓ |
| Qoder | `qodercli` | — | — | — |
| CodeBuddy Code | `codebuddy`、`cbc` | ✓ | ✓ | — |
| Qwen Code | `qwen` | — | — | — |
| Droid | `droid` | — | — | — |
| Antigravity | `agy`、`antigravity` | ✓ | ✓ | — |
| DSH（DeepSeek） | `dsh` | ✓ | — | — |
| Command Code | `command-code`、`commandcode`、`cmdc` | — | — | — |

几点说明：

- Cursor Agent 的命令是 `agent`，不是 Cursor 桌面编辑器的 `cursor`。只安装桌面编辑器时，设置中不会把 Cursor Agent 显示为已安装。
- Qoder、CodeBuddy Code、Qwen Code、Droid、Antigravity 和 DSH 的 Hook 集成目前仅支持本地安装。
- 没有专属图标的工具会使用字体图标或通用图案，不影响状态提示和通知。
- “恢复”指重启 Pebrel 后接回原对话，或在[AI 会话历史](/docs/ai-history/)中重新打开；“分叉”指基于已有上下文开出新对话而保留原对话。

## 支持识别与恢复的其他工具

以下工具同样会被 Pebrel 识别并展示状态或图标：

| 工具 | 启动命令 | 能力说明 |
| --- | --- | --- |
| Command Code | `command-code` | 识别 CLI，支持对话恢复与分叉 |
| Hermes | `hermes` | 出现在 **设置 → Agents** 中，支持 CLI 发现、进程识别与交互启动；暂未提供生命周期 Hook |
| Gemini CLI | `gemini` | 屏幕识别状态 |
| Amp | `amp` | 屏幕识别状态 |
| Cline | `cline` | 屏幕识别状态 |
| Devin | `devin` | 屏幕识别状态 |
| Kiro | `kiro`、`kiro-cli` | 屏幕识别状态 |
| Kilo Code | `kilo` | 屏幕识别状态 |
| Maki | `maki` | 屏幕识别状态 |
| Aider | `aider` | 基础识别 |
| Goose | `goose` | 基础识别 |
| Auggie | `auggie` | 基础识别 |
| Vibe | `vibe` | 基础识别 |
| Trae CLI | `trae-cli` | 基础识别与专属图标 |

没有接入 Pebrel 自动恢复的工具，可以直接使用工具自带的恢复命令，例如 `gemini --resume`。

## 通过 `npx` 等启动器运行也能识别

Pebrel 不仅检查命令的第一个词。通过 `node`、`npx`、`bunx`、`uvx`、`pipx` 等启动器运行的工具，以及在 WSL 中运行的工具，同样会被识别。

不在上述名单中的 CLI 或 TUI 依然可以在 Pebrel 里正常使用，终端本身的所有功能不受影响。

## 常见问题

### 状态没有更新，或图标没有出现

先确认命令在同一个终端里可以直接运行，再点击 **设置 → Agents** 右上角的 **刷新**。已启用集成的工具需要退出并重新启动一次才会生效。工具刚升级过时，重启 Pebrel 和该工具可以清除旧的识别状态。

### 在标签上怎么看状态

运行中的标签在图标旁显示旋转进度标记；等待权限审批或用户输入时显示手掌提示；任务明确完成后先显示对勾，再变为未读小圆点（当前正在查看的标签不显示未读小圆点）。标签同时会展示识别到的任务名称。详见[使用 AI 命令行工具](/docs/ai-start/)。

### 恢复或分叉没有出现

先确认工具支持恢复或分叉，且集成已启用并重启过工具。SSH 标签和自定义 Profile 中不会显示分叉入口，详情见[恢复与分叉 AI 对话](/docs/ai-history/)。

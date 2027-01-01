# 配置 Agent 集成

## 先了解默认行为

Agent 集成（在设置界面中称为 Hook）让 AI 命令行工具在开始、完成、出错或需要你授权时主动通知 Pebrel，从而驱动标签状态、桌面通知和会话恢复。它在 Windows、macOS 和 Linux 上均可使用。

- **Claude Code 和 Codex 默认开启。** 只要本机已安装这两个工具，Pebrel 会自动写入集成入口。
- **其他工具默认关闭。** 需要在 **设置 → Agents** 中手动开启，包括 OpenCode、Cursor Agent、Kimi Code、Pi、Oh My Pi、GitHub Copilot、Grok、Qoder、CodeBuddy Code、Qwen Code、Droid、Antigravity 和 DSH。
- **集成只在 Pebrel 中生效。** 在其他终端运行同一个工具时，不会受到影响。

## 在设置里查看和开关

打开 **设置 → Agents**（页面标题为“编程智能体”）。每个工具占一行，依次显示工具图标和名称、检测到的可执行文件路径、当前状态和开关：

1. 先在终端中运行一次目标工具，让它完成初始化并生成配置目录。如果工具尚未初始化，该行会提示“请先运行一次此工具以创建配置，然后刷新”。
2. 点击右上角的 **刷新** 重新检测。
3. 打开对应工具的开关（点击整行即可切换）。
4. 看到“Hooks 已安装，请重启 agent 使其生效”后，退出并重新启动该工具。
5. 提交一个简短任务，确认标签上的状态随任务进度变化。

Hermes 也会列在页面中，用于展示 CLI 发现、进程识别和启动状态，目前尚未提供生命周期 Hook 开关。

### 状态的含义

| 状态 | 含义 | 处理方式 |
| --- | --- | --- |
| **Hook 已安装** | 集成已就绪 | 重启工具后使用 |
| **Hook 未安装** | 已找到工具，集成未开启 | 需要时打开开关 |
| **Hook 已安装 · 需修复** | 入口存在，但内容与当前版本不一致（例如工具升级改写过配置） | 关闭再重新打开开关 |
| **需要检查** | 读取或写入配置文件出错 | 按行内提示检查文件权限后点击刷新 |
| **处理中…** | 正在写入或移除 | 稍候片刻 |

如果提示“缺少 hook 辅助程序，请修复 Pebrel 安装后再启用”，说明 Pebrel 随包的辅助程序缺失，请重新安装或修复 Pebrel。

## 开启后会改动什么

Pebrel 只写入属于自己的条目，不会改动你原有的其他配置：

| 工具 | 修改位置（均在用户目录下） |
| --- | --- |
| Claude Code | `.claude/settings.json`（设置了 `CLAUDE_CONFIG_DIR` 时使用该目录） |
| Codex | `.codex/` 下的 `config.toml` 和 `hooks.json` |
| OpenCode | `.config/opencode/plugins/pebrel.js` |
| Pi | `.pi/agent/extensions/pebrel.ts` |
| Oh My Pi | `.omp/agent/extensions/pebrel.ts` |
| Kimi Code | `.kimi-code/config.toml` |
| Cursor Agent | `.cursor/hooks.json` |
| GitHub Copilot | `.copilot/hooks/pebrel.json` |
| Grok | `.grok/hooks/pebrel.json` |
| Qoder | `.qoder/settings.json` |
| CodeBuddy Code | `.codebuddy/settings.json` |
| Qwen Code | `.qwen/settings.json` |
| Droid | `.factory/` 下的配置文件 |
| Antigravity | Antigravity 全局 `hooks.json` 中的专属分组 |

开关处于开启状态时，如果工具升级或外部程序改写了配置，Pebrel 会检测到并自动补回自身条目；你主动关闭的工具不会被补回。

对于 Claude Code 和 Codex，Pebrel 还会安装 `pebrel-runtime` 技能，允许它们在对话中直接操作 Pebrel（例如分屏、打开文件或委派任务给其他窗格），详见[命令行控制与自动化](/docs/runtime/)。你手动修改过的技能文件不会被覆盖。

## 关闭集成

在 **设置 → Agents** 关闭对应工具的开关，再重启该工具。提示“Hooks 已移除，请重启 agent 使其生效”即表示移除完成。关闭后工具仍可正常运行，活动提示会退回到屏幕识别或 OSC 7501 协议报告。

如需一次移除所有工具的集成，在终端运行：

```sh
pebrel setup-ai --remove
```

该命令只清除 Pebrel 写入的条目，不影响你自己的其他 Hook。不带 `--remove` 再次运行，会重新为 Claude Code、Codex 以及你在设置中开启过的工具写入集成。

## WSL 与 SSH

**设置 → Agents** 管理的是本机工具。WSL 和远端服务器的工具由以下方式配置：

- **内置 SSH 连接**：连接时会自动检查远端主机，为已安装的 Claude Code、Codex、OpenCode 和 Pi 配置集成。在支持 Python 环境的 POSIX 主机上，SSH 持久会话重新挂接后也会自动恢复 Hook 的连接路由。如需手动配置或移除，可运行 `pebrel setup-ai --ssh <主机别名或user@host>`（加 `--remove` 移除并记住不再为该主机自动配置）。
- **WSL**：在 Windows 上打开 WSL 终端时，会自动为发行版中的 Claude Code 和 Codex 配置集成。手动运行 `pebrel setup-ai --wsl <发行版名称>`，指定用户时加 `--wsl-user <用户名>`。

## 常见问题

### 工具没有被检测到

先在准备使用它的终端中直接运行工具命令。如果提示命令找不到，先修复安装与 `PATH`；确认能运行后回到 **设置 → Agents** 点击 **刷新**。

### 收不到任务通知

确认工具在开启集成后已经重启，再检查 **设置 → 终端 → 提醒** 中的通知开关与停留时长，详见[通知与提醒](/docs/notifications/)。

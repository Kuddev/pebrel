# Nebula application rules

- 本目录是应用编排和适配层；依赖方向保持为 UI/组合 → 应用能力 → 共享领域规则，不在视图里复制设置、持久化、终端状态或协议状态机。
- 原生结果的块级呈现和目录折叠遵循 [`native_results`](../architecture/notes/nebula_app/gpui_shell/terminal/native_results/)；文字、链接和命中共享终端的滚动投影。
- GLSL/WGSL 源码转换、Luau shader 参数与帧 ABI 边界见 [`shader_source`](../architecture/notes/nebula_app/gpui_shell/shader_source/)。
- `src/gpui_shell` 负责 GPUI 呈现、命令和订阅。交互改动必须覆盖默认、hover、pressed、键盘焦点、disabled/loading 以及成功/失败中实际需要的状态。
- 首帧窗口尺寸、非阻塞 logo 准备与原生呈现顺序的因果记录见 [`workspace`](../architecture/notes/nebula_app/gpui_shell/workspace/)。
- Windows 指定目录启动时的窗口尺寸恢复见 [`startup geometry`](../architecture/notes/nebula_app/gpui_shell/workspace/windowing/2026-11-11-directory-launch-window-size.md)。
- 本地启动失败的诊断保留与显式 Shell 选择见 [`terminal/view`](../architecture/notes/nebula_app/gpui_shell/terminal/view/2026-10-24-failed-local-session-retention.md)。
- 独立本地草稿写入的 canonical target 并发合同见 [`file_editor writers`](../architecture/notes/nebula_app/gpui_shell/file_editor/2026-10-11-canonical-target-writers.md)。
- GPUI 图片解码帧与 zoom/pan 几何一致性见 [`doc_tabs`](../architecture/notes/nebula_app/gpui_shell/doc_tabs/)。
- SFTP 图片/文本的分段预览、取消、来源身份与可写快照边界见 [`streamed previews`](../architecture/notes/nebula_app/ssh_sftp/2026-11-02-streamed-file-previews.md)。
- Linux 静默启动、关窗守卫、桌面身份与 portal 激活令牌见 [`原生生命周期`](../architecture/notes/nebula_app/platform/2026-10-14-linux-desktop-lifecycle.md)。
- 操作形成“触发 → 执行 → 可感知结果”的闭环。成功只能在操作真实完成或底层接口明确接受后显示，不能把回调触发当成平台级成功。
- 异步工作必须有所有者、取消/过期策略和视图销毁清理；旧结果不得覆盖新状态。渲染回调不得同步等待磁盘、网络、子进程或长锁。
- 新 UI 文案使用现有 typed message ID、命名占位符和回退合同，遵循 [`../docs/internationalization.md`](../docs/internationalization.md)。
- 回答原文与阅读器呈现语言的所有权依据见 [`assistant_answer`](../architecture/notes/nebula_app/assistant_answer/)。
- 测试真实控件和布局路径；编译或状态单测不能代替 hover、命中区域、键盘路径和视觉验收。
- 只有跨层所有权、持久化、协议、线程/生命周期或重要性能取舍才写 note，路径镜像到 `architecture/notes/nebula_app/<capability>/`。
- Agent 集成、改键输入与 SSH 认证的因果记录分别位于 [`ai_hook`](../architecture/notes/nebula_app/ai_hook/)、[`input`](../architecture/notes/nebula_app/input/) 和 [`ssh_session`](../architecture/notes/nebula_app/ssh_session/)。
- AI hook 会话索引的写入节流（身份未变时 60 秒内不重复落盘）见 [`ai_sessions`](../architecture/notes/nebula_app/ai_sessions/)。
- Windows PowerShell 剪贴板粘贴与当前编辑器能力的边界见 [`terminal/view`](../architecture/notes/nebula_app/gpui_shell/terminal/view/)。
- Windows 回收站调用的消息重入与后台 COM 生命周期见 [`file_operations`](../architecture/notes/nebula_app/display/file_operations/2026-11-11-recycle-bin-reentrancy.md)。
- Runtime 地址发现与隔离实例的生命周期边界见 [`runtime_api`](../architecture/notes/nebula_app/runtime_api/)。
- 补齐数据源选择和请求快照归 `completion.rs`，界面仅拥有任务与交互；边界依据见 [`completion`](../architecture/notes/nebula_app/completion/)。
- 目录历史的内存 frecency 更新保持同步，磁盘合并/写入归单个后台 worker；边界与去抖取舍见 [`directory_history`](../architecture/notes/nebula_app/directory_history/)。
- 旧渲染入口的窗口动画状态归 `display/animations.rs`；迁移及显式 legacy 验证依据见 [`display`](../architecture/notes/nebula_app/display/)。
- 旧壳逐步退役时，保留共享规则的单一实现；首个滚动条边界切片见 [`scrollbar`](../architecture/notes/nebula_app/scrollbar/)。
- 新终端代理保持选定协议，不把 SOCKS 改写成 HTTP。见 [`terminal proxy scheme`](../architecture/notes/nebula_app/ssh_proxy/2026-09-29-terminal-proxy-scheme.md)。
- 新终端的绕过列表写成 curl 的 `no_proxy`，`socks5h` 按原样保存。见 [`terminal proxy bypass`](../architecture/notes/nebula_app/ssh_proxy/2026-09-30-terminal-proxy-bypass.md)。
- WSL pane 的发行版快照与分屏/新标签继承见 [`shell_detect`](../architecture/notes/nebula_app/shell_detect/)；WSL zsh 启动注入见 [`platform`](../architecture/notes/nebula_app/platform/2026-09-28-wsl-zsh-startup-integration.md)。
- OMP 本机恢复时的标题记录、会话文件校验与旧 ID 回退见 [原生文件恢复](../architecture/notes/nebula_app/platform/pi_session/)。消息重绘对前台身份的影响见 [OMP 提示区](../architecture/notes/nebula_app/gpui_shell/terminal/view/2026-11-19-omp-prompt-zones.md)。
- Windows Codex 身份探测复用进程级辅助进程；光标提示、私有管道、请求期限和退出回收见 [`探测进程生命周期`](../architecture/notes/nebula_app/platform/ai_session_identity/windows/2026-10-23-reusable-probe-process.md)。
- SSH Files 的 pane cwd 跟随、手动浏览快照与取消归属见 [`remote_files`](../architecture/notes/nebula_app/gpui_shell/workspace/remote_files/)。
- 管理员更新的受保护目录与会话恢复分别见 [`update_installation`](../architecture/notes/nebula_app/platform/update_installation/) 和 [`update_download`](../architecture/notes/nebula_app/update_download/)，普通会话与管理员更新状态保持独立。
- Windows Acrylic 的运行库回退与窗口生命周期见 [`platform`](../architecture/notes/nebula_app/platform/2026-09-22-acrylic-controller.md)。
- Windows Acrylic 的动画期间透明回退与计时边界见 [`窗口状态切换`](../architecture/notes/nebula_app/platform/2026-09-22-acrylic-window-transitions.md)。
- macOS 系统减少动态效果与 GPUI 的同步归平台适配器。见[动态效果偏好](../architecture/notes/nebula_app/platform/2026-11-29-macos-reduced-motion.md)。
- 登录项的启动意图与首窗静默边界见 [`登录启动`](../architecture/notes/nebula_app/platform/startup/2026-10-10-login-launch-intent.md)。
- OSC 8 本地 `file:` 链接遭 UTF-8 C1（`0x9C`）截断或替换损坏时的纯内存预览修复与后台唯一匹配兜底边界见 [`file_uri`](../architecture/notes/nebula_app/file_uri/2026-11-11-c1-corrupted-osc8-file-links.md)。

- Files 抽屉的后台 ignore 标注、快照代次与增量展开见 [`side_panel`](../architecture/notes/nebula_app/display/side_panel/2026-11-30-background-ignore-annotations.md)。

- Windows 管理员自动会话使用独立受保护目录，普通/管理员存储选择及更新快照边界见 [`管理员会话`](../architecture/notes/nebula_app/platform/session_storage/2026-12-01-administrator-workspace-store.md)。

- 应用图标的跨实例同步与 Windows Shell 刷新依据见 [`app_icon`](../architecture/notes/nebula_app/app_icon/)。
- Codex 冷恢复保存 profile 名的边界见[会话快照](../architecture/notes/nebula_app/session/2026-12-01-codex-profile-restore.md)。
- 显式 `-e` 参数与旧 Shell 片段的持久化边界见[程序启动身份](../architecture/notes/nebula_app/session/2026-12-02-command-argv.md)。

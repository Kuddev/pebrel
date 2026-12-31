# Changelog / 更新日志

Every release entry is provided in English and Simplified Chinese.

每个版本条目均同时提供英文和简体中文说明。


## 2.7.3 - 2026-12-31

```text
b48b6976c889c6146dafc880ad4de54a43ea529e364dd6f53d3f7b06d1fdde73  Pebrel-v2.7.3-android-universal-preview.apk
a94b840364e9be023565649849eb6d7cecc77500796405417d53fe18c0d2c149  Pebrel-v2.7.3-linux-x64-preview.AppImage
d7fc50ae29b5f174a82437e17cd84a5447303314c694e671cd0802006501e384  Pebrel-v2.7.3-linux-x64-preview.deb
59da17dc6302aa695a30bd1bac9c78dda5ad6391146a73fed1c6257ba7ab1c63  Pebrel-v2.7.3-linux-x64-preview.rpm
bdcd7a3d19400232e5b515b7422e3a0c132a74402cdcefb5feffdb915d37d611  Pebrel-v2.7.3-linux-x64-preview.tar.gz
506beece06aafd0caf799b43cc218b565db931803a422b69faac0749c703df32  Pebrel-v2.7.3-macos-arm64-preview.dmg
108895ea3af3285657e548dea89ccda2241bf6435404903f7a22d7a0f49be55a  Pebrel-v2.7.3-macos-x64-preview.dmg
3fa353f3d39f7241ecd71e1b40d8890ca9f2c09777b4f1cd59511433bcb6596b  Pebrel-v2.7.3-relay-manual.tar.gz
bbecb230e3203c9f246515ba85bf0c520c50406d5f240ed8ac3389a697721fc9  Pebrel-v2.7.3-windows-arm64-setup.exe
e036ec3c7f95d6679dd4a64e5310fe788ef6de9f1b2aa23056145bd97371bd48  Pebrel-v2.7.3-windows-arm64.zip
cee63f66b9fc15dcd7959a7d2c165b9df746158c38929b7214f1c5245ddecb74  Pebrel-v2.7.3-windows-x64-setup.exe
33d6dfcf434b9e7afd6ab4969ab5adc920fbada90caf8bd462b6db1a9aa2079c  Pebrel-v2.7.3-windows-x64.zip
```

### English

macOS, Linux, and Android downloads are Preview builds.

#### Added

- Added an x86_64 RPM to the Linux downloads for Fedora users. Addresses [#1351](https://github.com/Kuddev/nebula/issues/1351).
- Added one-finger terminal scrolling and long-press text selection on Windows touchscreens. If a remote desktop sends touch as mouse input, you can enable drag scrolling for that pane. Addresses [#829](https://github.com/Kuddev/nebula/issues/829).
- Added support for compressed inline images and multipart OSC 1337 transfers. Programs such as `presenterm` can detect the terminal’s image capabilities at startup. Addresses [#214](https://github.com/Kuddev/nebula/issues/214).
- Added a local Runtime API option to open a tab in the active window with a program and environment variables that apply only to that launch.

#### Fixed

- Fixed links in terminal output opening only the first part when an application wraps a path or URL across padded rows. Ctrl-click either part to open the full target, or Command-click on macOS.
- Fixed surrounding quotes and punctuation being included in links such as `disk_usage('E:/').free`. Only `E:/` is underlined and opened.
- Fixed a scroll gesture starting in the terminal moving the left tab list when the pointer crossed into it.
- Fixed a completion dot reappearing after you read a response and switched tabs without typing. A new background completion still gets its own notification. Addresses [#1347](https://github.com/Kuddev/nebula/issues/1347).
- Fixed editing a draft in Pi making a finished task look as if it were running again. A submitted request stays active while the terminal echoes the input.
- Fixed Windows `cmd.exe /d /s /c` commands losing the quotes around paths containing spaces.
- Fixed automatic LAN pairing failing to restart when another program took the previously assigned port. Fixed ports still require the exact port you chose.
- Fixed the Android desktop mirror jumping while scrolling when a full-screen program briefly hides its cursor. Phone-side line wrapping also keeps the cursor’s place.
- Fixed a failed split in the optional legacy shell sending a saved conversation to the wrong pane or moving focus to the wrong tab.
- Fixed Git Bash on Windows showing the Unix Bash icon.

#### Improved

- Improved CPU usage when a server or agent stays running without printing output. The running indicator keeps moving without repeatedly redrawing the workspace. Addresses [#1342](https://github.com/Kuddev/nebula/issues/1342).
- Improved scrolling in the left tab list. Small trackpad movements accumulate instead of moving a full row, and repeated wheel turns scroll more slowly.

### 中文

macOS、Linux 和 Android 下载包均为预览版。

#### 新增

- Linux 下载列表新增 x86_64 RPM，Fedora 用户可直接安装。对应 [#1351](https://github.com/Kuddev/nebula/issues/1351)。
- Windows 触屏支持单指滑动滚屏、长按选字。如果远程桌面把触摸转换为鼠标输入，可为当前窗格单独开启拖动滚屏。对应 [#829](https://github.com/Kuddev/nebula/issues/829)。
- 新增压缩图片直传和 OSC 1337 图片分片支持。`presenterm` 等程序可在启动时识别终端的图片显示能力。对应 [#214](https://github.com/Kuddev/nebula/issues/214)。
- 本地 Runtime API 支持在当前活动窗口打开新标签，并指定只对本次启动生效的程序和环境变量。

#### 修复

- 修复部分程序在行末折行并给续行留白时，路径或网址只能打开第一段的问题。按住 Ctrl 点击任一段即可打开完整目标，macOS 使用 Command。
- 修复链接误含外围引号和标点的问题。例如 `disk_usage('E:/').free` 现在只给 `E:/` 画下划线，点击也只打开该路径。
- 修复从终端开始滚动后，指针移到左侧时标签列表跟着滚动的问题。
- 修复看完回复后不敲键盘就切换标签，完成圆点又出现的问题。后台完成的新一轮任务仍会单独提醒。对应 [#1347](https://github.com/Kuddev/nebula/issues/1347)。
- 修复在 Pi 中编辑草稿时，已完成的任务又显示为运行中的问题。新请求提交后，即使终端仍在回显输入，也会保持运行状态。
- 修复 Windows `cmd.exe /d /s /c` 命令中，含空格路径的引号被错误转义的问题。
- 修复局域网自动配对端口被其他程序占用后，重新启动服务失败的问题。手动指定的端口仍不会自动更换。
- 修复 Android 连接电脑后，全屏程序短暂隐藏光标导致滚动画面跳动的问题。开启手机端自动换行时也会保留光标所在的位置。
- 修复使用可选的旧版终端界面恢复分屏时，某个窗格启动失败导致对话被发往其他窗格或焦点落到错误标签的问题。
- 修复 Windows 上的 Git Bash 显示为 Unix Bash 图标的问题。

#### 改进

- 降低服务或 Agent 长时间运行但没有输出时的 CPU 开销。运行标记保持旋转，不再带动整个工作区反复重绘。对应 [#1342](https://github.com/Kuddev/nebula/issues/1342)。
- 降低左侧标签列表连续滚动时的灵敏度。触控板的微小位移会累积，不再轻碰一下就跳过一整行。

### Contributors

<p>
  <a href="https://github.com/khoipn21"><img src="https://avatars.githubusercontent.com/u/129938185?v=4&amp;s=96" width="48" height="48" alt="khoipn21" title="khoipn21" /></a>
  <a href="https://github.com/thynomex"><img src="https://avatars.githubusercontent.com/u/125388433?v=4&amp;s=96" width="48" height="48" alt="thynomex" title="thynomex" /></a>
</p>

- [@khoipn21](https://github.com/khoipn21)
- [@thynomex](https://github.com/thynomex)

## 2.7.2 - 2026-12-28

```text
e4c3b5eeaccf14a211722629ecede5d3fdfda862899f884a6d6c1c0e511da710  Pebrel-v2.7.2-android-universal-preview.apk
9b4a1c0055d6ea04cdd37880a3e76edfcb82ca0bbdcfbace7ec29b3ad6b30ef0  Pebrel-v2.7.2-linux-x64-preview.AppImage
b23add4f4bdf5d4726facdd96298984ebafc29e1a07f39010668fd0b3ee4d2fc  Pebrel-v2.7.2-linux-x64-preview.deb
cec8b64b0dba754733b83b6b1e6de7a49d883468f379bcd34fe2169c3d59df3f  Pebrel-v2.7.2-linux-x64-preview.tar.gz
e87ef639407aa9275e4a72263a8641ce663dc0cd6edf5c401d121e34b6b74940  Pebrel-v2.7.2-macos-arm64-preview.dmg
42e5642ac5293d961f8af7bfd6ff3bfda84227185e95d81b048ee9cc3398062d  Pebrel-v2.7.2-macos-x64-preview.dmg
fdcc5caef8fb3cf35d32e56ef5b306a6cdfb720c6e32b67382b48f4e089f559b  Pebrel-v2.7.2-relay-manual.tar.gz
52b4c658e2cb66eed31f53b90be9a62ecaea173d1b85a65cf8df3e62e3e35f99  Pebrel-v2.7.2-windows-arm64-setup.exe
e9acb2ea79d89176b21875482075dfb2a7a34d56dbdc7eb7357621c52115de70  Pebrel-v2.7.2-windows-arm64.zip
f73c99a50fbd57046c425e0481bff7dfb94d33f96c0e6dab2cce355b6540049c  Pebrel-v2.7.2-windows-x64-setup.exe
f44abd86e33577cf2652476b59c403615e498317fb61cb5af5914667b27dae37  Pebrel-v2.7.2-windows-x64.zip
```

### English

macOS, Linux, and Android downloads are Preview builds.

#### Added

- Added a blue background to recognized Hive and HBase prompts, leaving commands and the cursor in their original positions.
- Added a right-aligned count for four or more consecutive matching `WARN` or `INFO` entries. Click `×12` to expand or collapse all twelve records. Search and copy still use the original text, including timestamps. Turn off automatic command views to keep plain output.

#### Fixed

- Fixed SSH briefly showing an incomplete redraw when a synchronized frame timed out with its ending already queued.
- Fixed tmux status rows and scroll margins being misplaced when a full-screen program starts during a split resize. Addresses [#109](https://github.com/Kuddev/nebula/issues/109).
- Fixed a temporary grid preview overwriting the terminal size sent to a local program during rapid resizing.
- Fixed Windows system proxy exclusions treating an IP address as a domain suffix or missing an equivalent IPv6 spelling. Addresses [#185](https://github.com/Kuddev/nebula/issues/185).
- Fixed a stale pane identifier allowing two Linux or WSL panes to claim the same foreground Codex conversation. Addresses [#633](https://github.com/Kuddev/nebula/issues/633).
- Fixed a delayed clipboard retry or multiline paste confirmation sending text to the next prompt after a short command finished.
- Fixed an expired image upload discarding images pasted at a newer prompt. Each queued image stays tied to the command and session that received it.

#### Improved

- Improved remote scrolling by skipping redundant redraws while SSH output is buffered or an application is handling the mouse wheel. Local scrollback still responds immediately.
- Improved idle behavior for long-running commands by updating panes only when their visibility changes. Addresses [#1342](https://github.com/Kuddev/nebula/issues/1342).
- Improved terminal scrolling by preparing fallback text only for rows with visible formulas. Checking nearby lines and saving a sleeping terminal no longer leave compressed history expanded.

### 中文

macOS、Linux 和 Android 下载包均为预览版。

#### 新增

- 新增 Hive 和 HBase 提示符蓝底高亮，只标出提示符，不改变命令和光标的位置。
- 新增重复日志折叠。连续出现 4 条及以上相同的 `WARN` 或 `INFO` 记录时，右侧显示总数。点击 `×12` 可展开或收起全部 12 条记录。搜索和复制仍保留原文及每条时间戳。关闭自动命令视图可直接查看原始输出。

#### 修复

- 修复 SSH 同步重绘超时时，结束标记已到达却仍短暂显示半帧的问题。
- 修复拖动分屏时启动 tmux 等全屏程序，首帧状态栏和滚动区域可能错位的问题。对应 [#109](https://github.com/Kuddev/nebula/issues/109)。
- 修复快速调整窗口大小时，临时预览尺寸可能覆盖发给本地程序的实际终端尺寸的问题。
- 修复 Windows 系统代理绕过列表将 IP 地址误当成域名后缀，或漏掉同一 IPv6 地址不同写法的问题。对应 [#185](https://github.com/Kuddev/nebula/issues/185)。
- 修复 Linux 和 WSL 下旧窗格标识残留时，两个窗格可能认领同一前台 Codex 对话的问题。对应 [#633](https://github.com/Kuddev/nebula/issues/633)。
- 修复等待剪贴板重试或多行粘贴确认期间，短命令开始并结束后，旧文本可能发到下一条提示符的问题。
- 修复旧图片上传结束时，误丢弃新提示符中排队图片的问题。每张图片只会粘贴到发起操作的命令和会话。

#### 改进

- 改进远程滚动体验。SSH 仍在缓冲同步输出、或滚轮事件已转交应用时，减少对旧画面的重复绘制。本地回看历史仍立即响应。
- 改进长时间运行命令时的空闲开销，仅在可见性变化时更新对应窗格。对应 [#1342](https://github.com/Kuddev/nebula/issues/1342)。
- 改进终端滚动性能，仅为含可见公式的行准备回退文本。检查相邻行及保存休眠快照时，不再让已压缩的历史记录常驻展开。

## 2.7.1 - 2026-12-27

```text
dffadf5c751c2e5557ec623403ba5c459e64b60c0edb1e5dde52b58594b8ab62  Pebrel-v2.7.1-android-universal-preview.apk
481a195fe48f6ae8614dc1e5ac31f308a608b50918e951ece2e1911faa572505  Pebrel-v2.7.1-linux-x64-preview.AppImage
d687bc9f94c47f9bb96afff96df8d744086b4b4885a662363b7960b3500f1591  Pebrel-v2.7.1-linux-x64-preview.deb
a62e170b18470ca867cc23352769793c0d1d314db29c1bd1a1e69b7818a1cff7  Pebrel-v2.7.1-linux-x64-preview.tar.gz
16c10cd69d2106c4ce073a636d4584c554866c3d95177c53cc8ed473ba9ec76e  Pebrel-v2.7.1-macos-arm64-preview.dmg
fd9a9d601f916b27d7d4971d748e70ef48da0d6584e27466266e9b3e4461e9a2  Pebrel-v2.7.1-macos-x64-preview.dmg
d62f2cdc6f969a42142da9d3447509b8fd66cebcded83a85b8b39c1a97c8e994  Pebrel-v2.7.1-relay-manual.tar.gz
2715353255a90ef9e7d749841efe1d369ca6e34b9c8520377b0f49bc343eaf16  Pebrel-v2.7.1-windows-arm64-setup.exe
27ca0093973d26ce6458e12c056ecad7b08a2fb7a5b797c4e52bc204750e9dcf  Pebrel-v2.7.1-windows-arm64.zip
24e5665b0efb4bb0e1c6653dd1a9f8dd2884435e72714c78d4b8dd23da9dc571  Pebrel-v2.7.1-windows-x64-setup.exe
34e7d1fc1e98d7bf1973bda1780ff4de7e0cec2071b911f9614dec2b00d8c368  Pebrel-v2.7.1-windows-x64.zip
```

### English

macOS, Linux, and Android downloads are Preview builds.

#### Added

- Added `pebrel ctl shot` to capture a Pebrel window on Windows, macOS and Linux X11. Use `--before` for a side-by-side comparison or `--highlight` for a release entry. Review visible text before sharing: screenshots are not redacted.
- Added live tab colors via `pebrel tab color` and the Runtime API.

#### Fixed

- Fixed unchanged SSH hosts asking for a saved password again after CSV import. Accounts and ports stay separate. One-time codes still require manual entry. Addresses [#1285](https://github.com/Kuddev/nebula/issues/1285).
- Fixed large remote hook messages spilling into the terminal during tmux redraws. Addresses [#1335](https://github.com/Kuddev/nebula/issues/1335).
- Fixed an extra window appearing when opening a folder from Finder while Pebrel was not running. Addresses [#1352](https://github.com/Kuddev/nebula/issues/1352).
- Fixed a selection disappearing when a terminal program erased only the status text to its right. Hold Shift before dragging to select a session ID in a mouse-enabled TUI. Addresses [#1026](https://github.com/Kuddev/nebula/issues/1026).
- Fixed Windows dropping an explicit paste when another program briefly held the text clipboard. A delayed paste stops if the clipboard, input or target changes.
- Fixed stale input method composition blocking Escape after switching windows or moving focus to another editor.
- Fixed a pending close including terminals added or replaced while the confirmation was open. Request the close again to include new panes.
- Fixed queued mouse reports reaching a later command after tracking or pane geometry changed. On Windows, unread mouse reports could also appear as `555` fragments in PowerShell. Addresses [#1005](https://github.com/Kuddev/nebula/issues/1005).
- Fixed releasing the close button on a disappearing tab closing the neighboring tab and its split panes.
- Fixed Pi prompt delivery when autocomplete could consume Enter instead of submitting the message. `--no-submit` still leaves a draft.
- Fixed spaces, apostrophes and `#` being misread in network adapter names and key paths returned by OpenSSH.
- Fixed Windows shells losing or duplicating search paths when tool directories refer to other environment variables.
- Fixed Codex hook checks rewriting unchanged settings or moving unrelated user hooks during a command upgrade. Changed commands may still require approval.
- Fixed restoring isolated Codex sessions with `--no-daemon` before or after `resume`. Pebrel resumes the verified thread instead of running `--last` again.
- Fixed Linux and macOS retaining an old Codex conversation when the combined headers of multiple open threads were too large.
- Fixed a stall on Windows when the terminal input worker stopped. Process and network interface queries also handle failures to allocate their temporary buffers.

#### Improved

- Improved direct SSH connections by honoring the configured `BindAddress` or `BindInterface`. Consecutive SSH paste uploads stay queued when switching apps.
- Improved responsiveness during sustained output and reduced repeated process scans and status work for long-running commands.
- Improved session search with project details and resume or fork actions. Local Codex history uses the project from session metadata and filters conflicting thread records.

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 新增

- 新增 `pebrel ctl shot`，可在 Windows、macOS 和 Linux X11 上截取 Pebrel 窗口。用 `--before` 生成并排对照图，或用 `--highlight` 标注更新条目。截图不会自动脱敏，分享前请检查窗口内容。
- 新增通过 `pebrel tab color` 和 Runtime API 即时设置标签颜色的功能。

#### 修复

- 修复通过 CSV 重新导入未变更的 SSH 主机后，仍需再次输入已保存密码的问题。不同账号和端口各自独立，一次性验证码仍需手动输入。对应 [#1285](https://github.com/Kuddev/nebula/issues/1285)。
- 修复 tmux 重绘时，大段远端 Hook 消息可能混入终端正文的问题。对应 [#1335](https://github.com/Kuddev/nebula/issues/1335)。
- 修复 Pebrel 未运行时从 Finder 打开文件夹会额外打开一个窗口的问题。对应 [#1352](https://github.com/Kuddev/nebula/issues/1352)。
- 修复终端程序仅清除选区右侧的状态文字时，选区也跟着消失的问题。在接管鼠标的终端程序里，先按住 Shift 再拖选即可选中会话 ID。对应 [#1026](https://github.com/Kuddev/nebula/issues/1026)。
- 修复 Windows 上其他程序短暂占用文本剪贴板时，首次粘贴可能丢失的问题。剪贴板、输入或目标发生变化时，停止延迟粘贴。
- 修复切换窗口或将焦点移到其他输入框后，输入法残留的组字状态可能持续拦截 Esc 的问题。
- 修复关闭确认框打开期间，新增或被替换的终端可能被一起关闭的问题。若要一并关闭新窗格，请重新发起关闭操作。
- 修复鼠标追踪模式或窗格尺寸改变后，排队的旧鼠标事件可能传给后续命令的问题。Windows 上未读的鼠标报告也可能在 PowerShell 输入行中变成 `555` 片段。对应 [#1005](https://github.com/Kuddev/nebula/issues/1005)。
- 修复按住关闭按钮时原标签消失，松手后误关相邻标签及其分屏的问题。
- 修复向 Pi 发送任务时，回车可能选中补全项而没有提交消息的问题。使用 `--no-submit` 仍只保留草稿。
- 修复误读 OpenSSH 返回的网卡名称和密钥路径中空格、单引号及 `#` 的问题。
- 修复 Windows 工具目录引用其他环境变量时，Shell 搜索路径可能丢失或重复的问题。
- 修复 Codex Hook 检查重复改写未变化的配置、升级命令时移动其他用户 Hook 的问题。命令本身发生变化时仍可能需要重新确认。
- 修复以独立模式启动的 Codex 会话无法接续的问题。`--no-daemon` 放在 `resume` 前后均可，恢复时使用已核实的对话 ID，不会再次执行 `--last`。
- 修复 Linux 和 macOS 上切换 Codex 对话时，多个会话文件头合计过大可能导致保留旧对话的问题。
- 修复 Windows 终端输入线程退出后，后续输入可能一直等待的问题。查询进程和网卡时，临时缓冲区分配失败也能返回错误。

#### 改进

- 改进 SSH 直连，按配置使用 `BindAddress` 指定的源地址或 `BindInterface` 指定的网卡。连续粘贴上传到 SSH 时，切换应用不再打断队列。
- 改进终端持续输出时的输入响应，减少长时间运行命令期间重复的进程检查和状态更新。
- 改进会话搜索，显示项目详情并提供接续或分叉操作。本地 Codex 历史按会话元数据识别项目，过滤身份冲突的记录。

### Contributors

<p>
  <a href="https://github.com/RamiNoodle733"><img src="https://avatars.githubusercontent.com/u/117773986?v=4&amp;s=96" width="48" height="48" alt="RamiNoodle733" title="RamiNoodle733" /></a>
  <a href="https://github.com/Costany"><img src="https://avatars.githubusercontent.com/u/55871472?v=4&amp;s=96" width="48" height="48" alt="Costany" title="Costany" /></a>
</p>

- [@RamiNoodle733](https://github.com/RamiNoodle733)
- [@Costany](https://github.com/Costany)

## 2.7.0 - 2026-12-23

```text
ce64757f6276f3841fd84101030a4cbed3f3a7e3b9dbb765bd3014b2b87fc5a0  Pebrel-v2.7.0-android-universal-preview.apk
b2bdfadd056cdb83bcba72513c955204a67a5e7c622c44c4f85d1e5d340a82fe  Pebrel-v2.7.0-linux-x64-preview.AppImage
c76b5ca2c655b2050fabde1cdaefbe2aee94e4a60a1eef71ffb1c62c31e30dfc  Pebrel-v2.7.0-linux-x64-preview.deb
dc4280fdce71bd844e16e5ea65ae6d1baaea0622717b4b8bc1f2d6f953aeea41  Pebrel-v2.7.0-linux-x64-preview.tar.gz
75190ab1dc579d51c291d3a94c86f60b271c907220843a7845cc4a0f0ccdfcfa  Pebrel-v2.7.0-macos-arm64-preview.dmg
d71b1379450ce3e6efccb0193590fc166fdeadd3850020462c5ef41ec21eee43  Pebrel-v2.7.0-macos-x64-preview.dmg
e4c8c18e9b5cdd81859ee4ae5fe7901cceff7aa7d1ca5c0605d1030e13440bda  Pebrel-v2.7.0-relay-manual.tar.gz
b98c7d9595fce5e127f4a45c369a6a5b83d3e076755b4bc95b6d9520f8a022bf  Pebrel-v2.7.0-windows-arm64-setup.exe
8e8a2150dbe1978f096e50fd5c95a5cebd95f979c7bd8cc5015ee9b7d90ec405  Pebrel-v2.7.0-windows-arm64.zip
bc0adc0d41a7f1e31284ead09ac08c15506b0cf687a95c820c031b535abc1f6f  Pebrel-v2.7.0-windows-x64-setup.exe
ec3637430c39138c5a737d207b757611881d8eabfa1e194e101131297048caad  Pebrel-v2.7.0-windows-x64.zip
```

### English

macOS, Linux, and Android downloads are Preview builds.

#### Added

- Added optional SSH agent forwarding for trusted hosts in the built-in client. Set `ForwardAgent yes` for the host in the desktop app’s OpenSSH configuration. Forwarding is off by default. While the shell is open, the remote host can request signatures from your system agent.
- Added support for TCP `RemoteForward` rules in SSH configuration and a proxy bypass list under Network settings.
- Added an option to save a new SSH host and connect when the launcher finds no match for an address. Local tabs can also show the destination of an interactive `ssh` command until you return to the local shell.
- Added in-place rename for SFTP files and folders. Press `F2` or choose Rename from the context menu.
- Added `Ctrl+Alt+Shift+Arrow` to swap the focused pane with a neighbor. The session, scrollback and keyboard focus move together.
- Added `inline_shell_tab` for Inline completion. Enable it to cycle filenames with the shell’s Tab and Shift+Tab keys while using Right Arrow to accept a history suggestion.
- Added a switch to keep new command history in memory instead of saving it to disk. Suggestions stay available until you quit.
- Added manual ordering for custom command groups and the commands inside them. Your order survives a restart.

#### Fixed

- Fixed a scroll gesture turning into a large font zoom when you press Ctrl while the wheel or trackpad is still coasting.
- Fixed clicks on a tab’s Close command targeting another tab after the tab order changed. A pending window close also stops if new panes appear while Pebrel is saving the session.
- Fixed stale mouse reports reaching the shell after a terminal program changed or stopped mouse tracking. Shell integration also resets mouse reporting after an unexpected program exit.
- Fixed Escape getting stuck after an input method finished composing in a pane that had lost focus. A delayed paste confirmation no longer sends text after its original session ends.
- Fixed cursor placement when wide characters wrap during a resize, when restoring the cursor after changing the scrolling region, and when a full line is followed by an explicit line feed.
- Fixed status rows disappearing in full-screen terminal programs when a local or SSH pane was resized and returned to its original size before the program was notified.
- Fixed a stalled synchronized screen update that could stay hidden even after the timeout if the terminal kept receiving other events.
- Fixed repeated `HISTTIMEFORMAT: readonly variable` errors at remote Bash prompts. Addresses [#1284](https://github.com/Kuddev/nebula/issues/1284).
- Fixed SSH authentication trying the same key more than once. The client respects the configured authentication methods and shows the correct stage even when a connection fails immediately.
- Fixed SSH directory completion reconnecting by host name or reusing another pane’s listing. Shell-only gateways keep history suggestions without extra directory or command queries.
- Fixed relative filename completion in SSH and WSL when the working directory is `/`.
- Fixed Windows shells missing tools when a PATH entry referred to another environment variable loaded later. Fixed a WSL 1 launch path that could leave `/init` using a full CPU core after duplicating a tab.
- Fixed an early Windows child exit being missed if the program ended before the terminal started watching for notifications.
- Fixed exited AI sessions remaining eligible for automatic restore. On Linux and WSL, background Codex jobs no longer qualify as the foreground conversation merely because they still hold a session file open.
- Fixed automatic Codex hook checks rewriting an already configured file just to change its line endings.
- Fixed the Android command bar covering the bottom of the terminal. The last line now stays above the bar.

#### Improved

- Improved SSH splits by opening the new pane on the same host and inheriting the remote directory when available. Multiple tabs distribute shell connections and limit concurrent status checks to avoid exhausting server channels.
- Improved direct SSH connections by honoring `AddressFamily` when an alias requires IPv4 or IPv6.
- Improved input responsiveness during continuous terminal output and when editing long commands. Searching compressed scrollback no longer keeps every scanned line expanded.
- Improved memory use by releasing expired command output in hidden tabs without waiting for a redraw. Windows terminals also reuse the existing output reader during shutdown instead of starting another thread.
- Improved selection contrast in terminal themes, and corrected the layering of backup cards and close confirmations.

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 新增

- 新增内置 SSH 客户端的可选代理转发。在桌面应用读取的 OpenSSH 配置中，为信任的主机设置 `ForwardAgent yes` 即可启用。默认关闭。启用后，远端主机可在 Shell 打开期间向本机系统代理请求签名。
- 新增 SSH 配置中的 TCP `RemoteForward` 规则支持，可在网络设置中填写代理绕过名单。
- 新增搜索不到 SSH 地址时直接保存主机并连接的入口。在本地标签里手动执行交互式 `ssh` 后，标签可显示远端主机名，返回本地 Shell 时恢复。
- 新增 SFTP 文件和文件夹原地重命名。按 `F2` 或在右键菜单中选择重命名即可。
- 新增 `Ctrl+Alt+Shift+方向键`，可将当前窗格与相邻窗格交换位置，会话、滚动记录和键盘焦点一起移动。
- 新增行内补全选项 `inline_shell_tab`。开启后，Tab 和 Shift+Tab 交给 Shell 循环补全文件名，右方向键接受历史命令预测。
- 新增命令历史落盘开关。关闭后，新记录只保留在内存中，退出前仍可用于命令预测。
- 新增自定义命令分组和组内命令的手动排序，重启后保留顺序。

#### 修复

- 修复滚轮或触控板仍在惯性滚动时按下 Ctrl，导致终端字体突然大幅缩放的问题。
- 修复标签顺序变化后，点击关闭命令可能误关其他标签的问题。保存会话期间如果新增窗格，之前的关窗操作也会停止。
- 修复终端程序切换或关闭鼠标追踪后，过期鼠标报告仍可能进入 Shell 的问题。程序异常退出后，Shell 集成也会重置鼠标报告模式。
- 修复窗格失焦后输入法才结束组字，导致 Esc 持续失效的问题。原会话已结束时，迟到的粘贴确认也不会再发送文本。
- 修复调整窗口大小时宽字符折行、改变滚动区后恢复光标，以及写满一行后显式换行时的光标定位问题。
- 修复调整本地或 SSH 分屏大小时，在全屏终端程序收到尺寸通知前拖回原尺寸，可能丢失状态行的问题。
- 修复同步画面更新中断后，如果终端持续收到其他事件，超过等待期限仍不显示内容的问题。
- 修复远端 Bash 提示符反复出现 `HISTTIMEFORMAT: readonly variable` 报错的问题。对应 [#1284](https://github.com/Kuddev/nebula/issues/1284)。
- 修复 SSH 认证重复尝试同一把密钥的问题。客户端会遵循配置的认证方式，连接立即失败也能显示正确的失败阶段。
- 修复 SSH 目录补全按主机名重新连接或复用其他窗格目录列表的问题。仅允许 Shell 的网关仍可使用历史预测，不会额外查询目录或执行命令。
- 修复 SSH 和 WSL 的工作目录为 `/` 时，无法按相对路径补全文件名的问题。
- 修复 Windows 的 PATH 引用了稍后加载的环境变量时，Shell 找不到工具的问题。修复复制 WSL 1 标签后 `/init` 可能在空闲时占满一个 CPU 核心的问题。
- 修复 Windows 子进程在终端开始监听通知前就已结束，导致退出事件未被处理的问题。
- 修复已退出的 AI 会话仍可能在重启后自动接续的问题。在 Linux 和 WSL 上，后台 Codex 任务不再仅因仍打开会话文件而被识别为前台对话。
- 修复自动检查 Codex Hook 时，仅因换行符不同就重写已正确配置的文件的问题。
- 修复 Android 命令栏遮挡终端底部的问题。最后一行内容现在保留在命令栏上方。

#### 改进

- 改进内置 SSH 分屏，新窗格连接同一主机，并在可用时继承远端目录。多个标签会分摊 Shell 连接并限制并发状态查询，避免耗尽服务器通道。
- 改进 SSH 直连，别名通过 `AddressFamily` 指定 IPv4 或 IPv6 时按指定地址族连接。
- 改进终端持续输出时的输入响应和长命令编辑性能。搜索压缩历史时，不再长期保留每一行的展开副本。
- 改进隐藏标签的内存回收，不用等下次绘制就能释放过期的命令输出。Windows 终端关闭时复用已有读取线程，不再为排空输出另建线程。
- 改进终端主题的选区对比度，修正备份卡片和关闭确认框的显示层次。

### Contributors

<p>
  <a href="https://github.com/Aschenbath"><img src="https://avatars.githubusercontent.com/u/184111764?v=4&amp;s=96" width="48" height="48" alt="Aschenbath" title="Aschenbath" /></a>
  <a href="https://github.com/WilliamWang1721"><img src="https://avatars.githubusercontent.com/u/140129782?v=4&amp;s=96" width="48" height="48" alt="WilliamWang1721" title="WilliamWang1721" /></a>
  <a href="https://github.com/drchiodo"><img src="https://avatars.githubusercontent.com/u/30090207?v=4&amp;s=96" width="48" height="48" alt="drchiodo" title="drchiodo" /></a>
  <a href="https://github.com/luxiaoyu070"><img src="https://avatars.githubusercontent.com/u/284884424?v=4&amp;s=96" width="48" height="48" alt="luxiaoyu070" title="luxiaoyu070" /></a>
  <a href="https://github.com/not-exist"><img src="https://avatars.githubusercontent.com/u/121529946?v=4&amp;s=96" width="48" height="48" alt="not-exist" title="not-exist" /></a>
  <a href="https://github.com/zher52"><img src="https://avatars.githubusercontent.com/u/1214922?v=4&amp;s=96" width="48" height="48" alt="zher52" title="zher52" /></a>
</p>

- [@Aschenbath](https://github.com/Aschenbath)
- [@WilliamWang1721](https://github.com/WilliamWang1721)
- [@drchiodo](https://github.com/drchiodo)
- [@luxiaoyu070](https://github.com/luxiaoyu070)
- [@not-exist](https://github.com/not-exist)
- [@zher52](https://github.com/zher52)

## 2.6.81 - 2026-12-14

```text
e0d0aa9489176484bc0d4dc41cc57aa6c0966cc9bb658c4383b1ab900d0b2b54  Pebrel-v2.6.81-android-universal-preview.apk
8daaab08cefbdea765f2587a8f4a94b2757d92625576d00b9cf06ee433342c52  Pebrel-v2.6.81-linux-x64-preview.AppImage
8f45c94a52c0fc657c2a0d622b9a260e28248698fee9f20d79726d0a5777dee2  Pebrel-v2.6.81-linux-x64-preview.deb
470ce736d0b44e7a4b27ad8f2169cf52bbd8d9b829dc75e0463e31e53fc9d8b0  Pebrel-v2.6.81-linux-x64-preview.tar.gz
25c56dd674067b5edc7f3166f8e6d7059525790003318ccb190826cf3fca103e  Pebrel-v2.6.81-macos-arm64-preview.dmg
d635185569bc1570de3bcc7d64971371a4f51541bbb5ac3dd1fad7e7d43e1a64  Pebrel-v2.6.81-macos-x64-preview.dmg
6659cd0b2bb3e038629d3784bc75b412e34abd9a0ac124648b5fb4dd4a40fe0a  Pebrel-v2.6.81-relay-manual.tar.gz
c5ab0756122beb997f45e53301ad4c5579fcea85608abe6d481bbaafbeb3b161  Pebrel-v2.6.81-windows-arm64-setup.exe
2418fc9561093017af568d4936f5b280748cdc611fe4e86d931746afd54dc99d  Pebrel-v2.6.81-windows-arm64.zip
379ea4e8e8b5e523289304dfae45d3fa073a31fae48153c0391a0a95d1157c9a  Pebrel-v2.6.81-windows-x64-setup.exe
e9de5391d0c56691d7d1e234aca7b758622ef5a4bfe765113da0c8e13570372e  Pebrel-v2.6.81-windows-x64.zip
```

### English

macOS, Linux, and Android downloads are Preview builds.

#### Added

- Added manual sleep and an optional idle timer for eligible single-pane local tabs. Sleep closes the shell. Waking starts a fresh shell in the same directory with recent scrollback, so shell variables and processes do not carry over. Busy tabs, unfinished input, SSH and WSL prevent sleep.
- Added Reconnect and Close buttons to disconnected SSH terminals. The previous output stays visible while you decide.
- Added a shortcut editor on Android. Combine modifiers with common keys or F1–F12, then reorder or remove saved shortcuts.

#### Fixed

- Fixed missing project and shell groups in the sidebar. Hover over the heading to choose grouping and sort by creation time, recent use or manual order. Collapse individual groups without hiding the whole tab list. Dividers are available when grouping is off. Addresses [#1236](https://github.com/Kuddev/pebrel/issues/1236).
- Fixed missing settings navigation. Workspace, Connections and System sections are back, with direct links to subsections under Appearance, Terminal and Interaction.
- Fixed the selection highlight and navigation background staying visible in light themes when Settings follows window opacity. Restored frosted selections and overlays in dark themes.
- Fixed top tabs crowding window controls on macOS. The tab strip now reserves the right margin even in narrow windows.
- Fixed shell launches using a cached executable that has moved or been removed. Pebrel checks again if it cannot find the requested shell.
- Fixed the terminal staying transparent after removing a theme’s background image. The opacity controls now follow the selected theme and include a reset button for window opacity. Addresses [#1229](https://github.com/Kuddev/pebrel/issues/1229).
- Fixed backup failures that left the wrong passphrase cached. Pebrel checks the latest snapshot and lets you retry or explicitly choose a new passphrase for future backups. Addresses [#1230](https://github.com/Kuddev/pebrel/issues/1230).
- Fixed WebDAV sync trimming local command history to the 2,000-record transfer limit. Sync now compares settings by modification time and stops before overwriting unreadable files or edits made during sync.
- Fixed old duplicate settings overriding saved values on restart. Saving shortcuts now preserves the original file if it cannot be read.
- Fixed a damaged history record hiding other commands and a missing final newline causing two commands to merge.
- Fixed state saves deleting unrelated temporary files on a name collision or reporting a failure after writing to the current directory.
- Fixed partial scrolling and reverse scrolling moving the reading position or selection to the wrong lines. Making a Windows ConPTY window taller also preserves a full scrollback buffer.
- Fixed garbled Chinese Git branch names in Windows PowerShell 5.1. Addresses [#1213](https://github.com/Kuddev/pebrel/issues/1213).
- Fixed Windows Bash reporting the wrong working directory and Git Bash prompts showing fragments of color codes in some locales.
- Fixed stale completion suggestions after running a command and missing Git targets when a tag points to another tag.
- Fixed missing command aliases on Unix. A slow or failed PowerShell scan now times out and leaves commands from PATH available.
- Fixed the tray icon disappearing after Windows Explorer restarts when Pebrel is running as administrator.
- Fixed macOS overriding the shell’s language settings, including those forwarded to SSH sessions.
- Fixed damaged terminal file links opening an unrelated file. Pebrel only repairs a link when the target is unambiguous.
- Fixed SSH host key checks for hashed hostnames, indented entries, revoked keys and non-UTF-8 comments in `known_hosts`. Pebrel rechecks saved keys after you confirm a new host.
- Fixed SSH startup checking agent settings on hosts that disabled integration. A conflicting hook setting no longer prevents reuse of a verified shell integration.
- Fixed local commands such as switching models or resetting a conversation leaving an Agent marked as busy or letting the next answer go to the wrong task.
- Fixed callers waiting indefinitely when a delegated Agent exits or a remote task fails with a long diagnostic. Results from a different conversation are discarded.
- Fixed delayed Claude events ending a newer request and missed Codex callbacks from sandboxed processes on Windows or detached hooks on Linux.
- Fixed detection of Oh My Pi when launched by package name, including `bunx @oh-my-pi/pi-coding-agent`.

#### Improved

- Improved sidebar selection with dark text on a neutral highlight in light themes. The grouping menu supports keyboard selection and marks the current choice. Tabs show vector icons for shells, WSL distributions and SSH hosts.
- Improved small-window layouts down to 440 × 360. The sidebar adapts to the available space and top tabs scroll horizontally. The title stays centered between controls as the sidebar opens and closes, respecting reduced motion.
- Improved split panes with live divider dragging, a preview before swapping panes and a tab thumbnail that follows keyboard focus. The close dialog identifies busy processes and shows keyboard shortcuts.
- Improved file tree indentation, Git change and conflict markers, and drop targets for SFTP transfers.
- Improved Settings with more compact menus and segmented controls, searchable fonts and easier-to-click reset buttons. Backup storage, keys and archives have separate cards. Plugins can be installed from the empty list and refreshed individually. About now shows platform details.
- Improved community themes with previews for installed themes, download progress and a limit on simultaneous downloads.
- Improved memory use by compressing older output in hidden tabs when the sleep timer is enabled. Compression itself keeps live sessions connected and preserves the reading position.
- Improved redraws during bursts of terminal output. Hidden tabs and windows now do less background work.
- Improved command history search and completion by loading history on demand, keeping only the best matches and letting you use existing suggestions while the command list refreshes.
- Improved startup when handing a request to a running window. Retries now reuse the same window settings.

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 新增

- 新增本地单窗格标签的手动休眠和可选的自动休眠。休眠会结束 Shell 进程。唤醒时在原目录启动新 Shell，恢复近期滚动记录，原进程和临时变量不会保留。正在运行任务、有未提交输入的标签以及 SSH、WSL 会话不会休眠。
- 新增 SSH 断开后的重连和关闭按钮，选择操作前仍可查看终端输出。
- 新增 Android 快捷键编辑器。可以组合修饰键与常用键或 F1–F12，并调整已保存快捷键的顺序或删除快捷键。

#### 修复

- 修复侧栏按项目目录或 Shell 分组的入口消失问题。将鼠标移到标题上即可选择分组方式，按创建时间、最近使用或手动排序。可单独折叠分组，点击标题不会收起整个标签列表。关闭分组后可插入分隔线。对应 [#1236](https://github.com/Kuddev/pebrel/issues/1236)。
- 修复设置页分区和子导航丢失的问题。恢复工作区、连接和系统分区，可直接进入外观、终端和交互下的子页面。
- 修复浅色主题下设置页跟随窗口透明度时，选中光圈和导航底色仍然可见的问题。恢复深色主题的毛玻璃选中效果和浮层样式。
- 修复 macOS 顶部标签挤占窗口控件空间的问题。窄窗口也会预留右侧边距。
- 修复 Shell 移动或卸载后仍按缓存的旧路径启动的问题。找不到指定 Shell 时会重新检测。
- 修复移除主题背景图后终端仍然透明的问题。透明度控件会随主题同步更新，窗口不透明度也可一键重置。对应 [#1229](https://github.com/Kuddev/pebrel/issues/1229)。
- 修复备份失败后错误主密码一直留在缓存中的问题。Pebrel 会用最新快照校验主密码，验证失败后可以重新输入，也可以明确选择用新主密码创建后续备份。对应 [#1230](https://github.com/Kuddev/pebrel/issues/1230)。
- 修复 WebDAV 同步把本地命令历史截断到 2,000 条的问题。同步时按实际修改时间比较设置，遇到文件无法读取或同步期间本地内容已变更时会停止写回。
- 修复重启后重复配置中的旧值覆盖新设置的问题。保存快捷键时若无法读取原文件，会保留文件原文。
- 修复单条历史记录损坏导致其他命令无法显示，以及历史文件末尾缺少换行时两条命令被拼在一起的问题。
- 修复保存状态时误清理同名临时文件，以及写入当前目录后误报失败的问题。
- 修复局部滚动或反向滚动导致阅读位置、选区错位的问题。Windows ConPTY 窗口增高时，即便滚动历史已满也能保留原有内容。
- 修复 Windows PowerShell 5.1 中中文 Git 分支名乱码的问题。对应 [#1213](https://github.com/Kuddev/pebrel/issues/1213)。
- 修复 Windows Bash 工作目录显示错误，以及部分语言环境下 Git Bash 提示符残留颜色控制码的问题。
- 修复执行命令后仍显示旧补全建议，以及 Git 标签指向另一标签时遗漏补全目标的问题。
- 修复 Unix 命令补全遗漏可执行文件别名的问题。PowerShell 探测超时或失败时仍可补全 PATH 中的命令。
- 修复 Windows 资源管理器重启后，管理员模式下的托盘图标消失的问题。
- 修复 macOS 覆盖 Shell 语言设置的问题，包括转发给 SSH 会话的语言设置。
- 修复终端文件链接损坏后可能打开错误文件的问题。只有能唯一确定目标时才会修复链接。
- 修复 SSH 无法正确识别 `known_hosts` 中的哈希主机名、缩进条目、已撤销密钥和非 UTF-8 注释的问题。确认新主机后会再次核对已保存的密钥。
- 修复 SSH 连接到已禁用集成的主机时仍检查 Agent 配置的问题。钩子配置冲突时，仍可复用已验证的 Shell 集成。
- 修复切换模型、重置会话等本地命令导致 Agent 一直显示忙碌，或下一条回答被误发给其他任务的问题。
- 修复受委派的 Agent 提前退出或远端任务返回过长报错时，调用方一直等待的问题。来自其他会话的结果会被丢弃。
- 修复 Claude 旧事件延迟到达时误结束新请求，以及 Windows 沙箱进程或 Linux 脱离终端的钩子无法回传 Codex 事件的问题。
- 修复通过包名启动 Oh My Pi 时无法识别的问题，支持 `bunx @oh-my-pi/pi-coding-agent` 等启动方式。

#### 改进

- 改进浅色侧栏的选中状态，使用中性底色和深色文字。分组菜单支持键盘选择，并标出当前选项。标签使用 Shell、WSL 发行版和 SSH 主机的矢量图标。
- 改进小窗口布局，最小可缩至 440 × 360。侧栏宽度自适应，顶部标签可横向滚动。展开或收起侧栏时，窗口标题在控件之间居中，并遵循减少动态效果设置。
- 改进分屏操作。拖动分隔条时实时调整大小，交换窗格前可预览位置，标签缩略图会标出当前焦点。关闭窗口时可查看忙碌进程和操作快捷键。
- 改进文件树缩进、Git 工作区变更与冲突标记，以及拖放文件到 SFTP 时的目标提示。
- 改进设置页的下拉菜单和分段控件，支持搜索字体，扩大重置按钮的点击范围。备份存储、密钥和归档分卡展示。插件列表为空时可直接安装，也能单独刷新插件。关于页新增平台信息。
- 改进社区主题页，可预览已安装的主题、查看下载进度，并限制同时下载的数量。
- 改进隐藏标签页的内存占用。启用休眠计时后，较早的终端输出可被压缩。压缩操作本身保留连接和阅读位置。
- 改进终端集中输出时的重绘，减少隐藏标签和窗口的后台刷新。
- 改进命令历史搜索和补全。按需加载历史记录，只保留排名靠前的结果，刷新命令列表时仍可使用已有候选项。
- 改进启动时向已有窗口转交请求的行为，多次重试沿用同一份窗口设置。

### Contributors

<p>
  <a href="https://github.com/khoipn21"><img src="https://avatars.githubusercontent.com/u/129938185?v=4&amp;s=96" width="48" height="48" alt="khoipn21" title="khoipn21" /></a>
  <a href="https://github.com/VauntlekV"><img src="https://avatars.githubusercontent.com/u/259119597?v=4&amp;s=96" width="48" height="48" alt="VauntlekV" title="VauntlekV" /></a>
</p>

- [@khoipn21](https://github.com/khoipn21)
- [@VauntlekV](https://github.com/VauntlekV)

## 2.6.8 - 2026-12-13

```text
40a6984f717ef57cfb2ecf542f3b18b0dfebdce36d832fb1ba58d2dc5c0943c8  Pebrel-v2.6.8-android-universal-preview.apk
98a0f0570dda10a848bb3bc88bca5ad11a264496b68afaff21f826e7eb065c66  Pebrel-v2.6.8-linux-x64-preview.AppImage
1b8e1c956ede8492b774ddc1237ad2062df20c0e36ef5ac640089d408218bbbd  Pebrel-v2.6.8-linux-x64-preview.deb
db1f374f184ddd8b6e188afe5193ddeab067f40f296fc44163098b2f10d9cee0  Pebrel-v2.6.8-linux-x64-preview.tar.gz
f9e1a382c9a4355be2d4fed9edbb4876f6e06030a4f5a4f8a851ec6da89a907f  Pebrel-v2.6.8-macos-arm64-preview.dmg
16ef482e965d03211cecd9f0555aa1d35fb4d42f83afc830888de068502ec55e  Pebrel-v2.6.8-macos-x64-preview.dmg
bc77a03ba5b357934d582d1543db111823f307dc7991666eaa351e6d2086dcd8  Pebrel-v2.6.8-relay-manual.tar.gz
17e701cbbae2f00388e0f53f80bafd9e090c6ec91461656c353b6d6dd021fd43  Pebrel-v2.6.8-windows-arm64-setup.exe
488e6c06bf3a4d2b4133aed637b538c72218581293beabb3501861175fa4b8bd  Pebrel-v2.6.8-windows-arm64.zip
d970e6f1507310c05fa2b50486d910d7e14a481798bd75a6d25683a3e95b9c8d  Pebrel-v2.6.8-windows-x64-setup.exe
5c6035cf9eb499474ce37bfab8cd27fa87c7532dbc806127fa9c24aca8b40a79  Pebrel-v2.6.8-windows-x64.zip
```

### English

macOS, Linux, and Android downloads are Preview builds.

#### Fixed

- Fixed the missing sidebar grouping menu in 2.6.7. Hover over the sidebar heading to group tabs by project directory or Shell, collapse groups, or choose between creation order, recent use and manual sorting. Ungrouped tabs support dividers again. Addresses [#1236](https://github.com/Kuddev/pebrel/issues/1236).
- Fixed the terminal staying transparent after removing a theme’s background image. The opacity controls now follow the selected theme and include a reset button for window opacity. Addresses [#1229](https://github.com/Kuddev/pebrel/issues/1229).
- Fixed backup failures that left the wrong passphrase cached. Pebrel checks the latest snapshot and lets you retry or explicitly choose a new passphrase for future backups. Addresses [#1230](https://github.com/Kuddev/pebrel/issues/1230).
- Fixed WebDAV sync trimming local command history to the 2,000-record transfer limit. Sync now compares settings by modification time and stops before overwriting unreadable files or edits made during sync.
- Fixed old duplicate settings overriding saved values on restart. Saving shortcuts now preserves the original file if it cannot be read.
- Fixed a corrupt command history entry hiding valid commands in the same file.
- Fixed partial scrolling and reverse scrolling moving the reading position or selection to the wrong lines. Making a Windows ConPTY window taller also preserves a full scrollback buffer.
- Fixed garbled Chinese Git branch names in Windows PowerShell 5.1. Addresses [#1213](https://github.com/Kuddev/pebrel/issues/1213).
- Fixed Windows Bash reporting the wrong working directory and Git Bash prompts showing fragments of color codes in some locales.
- Fixed stale completion suggestions after running a command and missing Git targets when a tag points to another tag.
- Fixed SSH host key checks for hashed hostnames, indented entries, revoked keys and non-UTF-8 comments in `known_hosts`. Pebrel rechecks saved keys after you confirm a new host.
- Fixed callers waiting indefinitely when a delegated Agent exits or a remote task fails with a long diagnostic. Results from a different conversation are discarded.
- Fixed delayed Claude events ending a newer request and missed Codex callbacks from sandboxed processes on Windows or detached hooks on Linux.
- Fixed detection of Oh My Pi when launched by package name, including `bunx @oh-my-pi/pi-coding-agent`.

#### Improved

- Improved memory use for hidden tabs when the tab sleep timer is enabled. Pebrel compresses older output while keeping the shell, SSH connection, unfinished input and reading position intact.
- Improved terminal redraws during bursts of output and reduced background work for hidden tabs.
- Improved command history search and completion by loading history on demand and ranking only as many matches as needed.
- Improved startup when handing a request to a running window. Retries now reuse the same window settings.

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 修复

- 修复 2.6.7 中侧栏标签分组入口消失的问题。将鼠标移到侧栏标题上，即可按项目目录或 Shell 分组、折叠分组，或在创建顺序、最近使用和手动排序之间切换。不分组时也能再次插入分隔线。对应 [#1236](https://github.com/Kuddev/pebrel/issues/1236)。
- 修复移除主题背景图后终端仍然透明的问题。透明度控件会随主题同步更新，窗口不透明度也可一键重置。对应 [#1229](https://github.com/Kuddev/pebrel/issues/1229)。
- 修复备份失败后错误主密码一直留在缓存中的问题。Pebrel 会用最新快照校验主密码，验证失败后可以重新输入，也可以明确选择用新主密码创建后续备份。对应 [#1230](https://github.com/Kuddev/pebrel/issues/1230)。
- 修复 WebDAV 同步把本地命令历史截断到 2,000 条的问题。同步时按实际修改时间比较设置，遇到文件无法读取或同步期间本地内容已变更时会停止写回。
- 修复重启后重复配置中的旧值覆盖新设置的问题。保存快捷键时若无法读取原文件，会保留文件原文。
- 修复单条命令历史损坏导致同一文件中其他有效命令无法显示的问题。
- 修复局部滚动或反向滚动导致阅读位置、选区错位的问题。Windows ConPTY 窗口增高时，即便滚动历史已满也能保留原有内容。
- 修复 Windows PowerShell 5.1 中中文 Git 分支名乱码的问题。对应 [#1213](https://github.com/Kuddev/pebrel/issues/1213)。
- 修复 Windows Bash 工作目录显示错误，以及部分语言环境下 Git Bash 提示符残留颜色控制码的问题。
- 修复执行命令后仍显示旧补全建议，以及 Git 标签指向另一标签时遗漏补全目标的问题。
- 修复 SSH 无法正确识别 `known_hosts` 中的哈希主机名、缩进条目、已撤销密钥和非 UTF-8 注释的问题。确认新主机后会再次核对已保存的密钥。
- 修复受委派的 Agent 提前退出或远端任务返回过长报错时，调用方一直等待的问题。来自其他会话的结果会被丢弃。
- 修复 Claude 旧事件延迟到达时误结束新请求，以及 Windows 沙箱进程或 Linux 脱离终端的钩子无法回传 Codex 事件的问题。
- 修复通过包名启动 Oh My Pi 时无法识别的问题，支持 `bunx @oh-my-pi/pi-coding-agent` 等启动方式。

#### 改进

- 改进隐藏标签页的内存占用。启用标签页休眠计时后，Pebrel 会压缩较早的终端输出，同时保留 Shell 进程、SSH 连接、未提交的输入和阅读位置。
- 改进终端集中输出时的重绘，减少隐藏标签页的后台刷新。
- 改进命令历史搜索与补全，按需加载历史记录，按所需结果数量保留排名靠前的候选项。
- 改进启动时向已有窗口转交请求的行为，多次重试沿用同一份窗口设置。

### Contributors

<p>
  <a href="https://github.com/khoipn21"><img src="https://avatars.githubusercontent.com/u/129938185?v=4&amp;s=96" width="48" height="48" alt="khoipn21" title="khoipn21" /></a>
  <a href="https://github.com/VauntlekV"><img src="https://avatars.githubusercontent.com/u/259119597?v=4&amp;s=96" width="48" height="48" alt="VauntlekV" title="VauntlekV" /></a>
</p>

- [@khoipn21](https://github.com/khoipn21)
- [@VauntlekV](https://github.com/VauntlekV)

## 2.6.7 - 2026-12-10

```text
573f99e13e9f74dda95b1df045fb95e7866c0ba3f762b4b7827c859bfa39dab9  Pebrel-v2.6.7-android-universal-preview.apk
c42f0a6fce55f5e3716c693b6c4338b79c97cf46a2513cfced7af0a890de359f  Pebrel-v2.6.7-linux-x64-preview.AppImage
2b00e5473096654411b649e5d238f0a576181b6083776d2048d281d9bc509619  Pebrel-v2.6.7-linux-x64-preview.deb
4a74adb3cb64f78afe96bf655d10646ddb63b7427292a9ddd4fc84d117276ea2  Pebrel-v2.6.7-linux-x64-preview.tar.gz
ec52e8c37e6c298d619b570f84dd99762eaf2ac7225b42b3e4fc2bb760447474  Pebrel-v2.6.7-macos-arm64-preview.dmg
f4cbbdfc942600d8962ed8317f0d9df5c649693250a4ab0e17ade5a24ca07553  Pebrel-v2.6.7-macos-x64-preview.dmg
7070ec7d45d387debedb23dff3cc8a757d14d504dcd7b4155e29fd13956d5149  Pebrel-v2.6.7-relay-manual.tar.gz
29bbceba8b0774f65f7e912302e6b1c7e3d5dbc6146c8297e1eb0286ed7685d0  Pebrel-v2.6.7-windows-arm64-setup.exe
d55095cbb12e87c3cc176a67517690c7abc0bbd2c7fc9b03ef6f1f56b6e7b588  Pebrel-v2.6.7-windows-arm64.zip
7368a0a3e38577fabf878c12e42160b21a60933a2fab4ba22328b4097184dbbf  Pebrel-v2.6.7-windows-x64-setup.exe
32fa0c604290e68e2e4ab3f5b12f7211ab9ddc87aeb4d505480a767fa75ca68a  Pebrel-v2.6.7-windows-x64.zip
```

### English

macOS, Linux, and Android downloads are Preview builds.

#### Added

- Added automatic display of installed release notes once on the first startup after an upgrade.
- Added a configurable global shortcut in Settings → Key Bindings to hide and recall a Pebrel window from anywhere while keeping terminal sessions running (unbound by default).
- Added bounded animated GIF wallpaper playback on Linux and macOS, plus local H.264 video wallpaper playback on Linux via system GStreamer codecs while respecting system reduced-motion preferences.
- Added macOS Command+Left and Command+Right line-start and line-end navigation in primary-screen terminal editing under legacy keyboard mode, leaving alternate-screen apps and negotiated keyboard modes unchanged.
- Added explicit `SendString` keybindings in preferences so shortcuts can send fixed text or exact control sequences while respecting IME and input fields.
- Added `--new-instance` to launch an independent Pebrel window process instead of focusing an existing instance. Addresses [#348](https://github.com/Kuddev/pebrel/issues/348).
- Added `pebrel tab new` and `pebrel ctl new-tab` commands to launch a program with literal arguments and a chosen working directory inside a resident or newly created tab.
- Added structured `agent.attention_kind` details and `pane.notify` to the Runtime Control API so integrations can distinguish permission requests, plan confirmations, choice menus, and explicit pane alerts.
- Added built-in recognition for Command Code CLI (`command-code`, `commandcode`, `cmdc`) launches and sessions while keeping Windows Command Prompt separate. Addresses [#531](https://github.com/Kuddev/pebrel/issues/531).
- Added per-profile environment variable storage and launch application for local terminal profiles, preserving launch overlays and reloading saved environments on cold restore.
- Added Niu (`niu.exe`) to the terminal directory importer so imported Niu profiles appear in the default shell picker and launch with `--login -i`.
- Added native macOS Notification Center delivery for foreground pane notifications so selecting a notification returns focus to the originating pane.
- Added automatic Android release update checks on startup and manual checks in About, with 6-hour caching, retryable errors, channel matching, and user-initiated downloads.
- Added an Android floating liquid-glass capsule navigation dock with lens refraction and RGB dispersion (plus progressive soft fallback on older Android versions and reduced-effects mode), paired with a grouped session switcher sheet.
- Added horizontal swipe navigation across Android main pages and Git views while keeping inactive pages isolated from back navigation and accessibility focus.

#### Fixed

- Fixed Geist interface text sitting too low on Windows 1809, including Windows Server 2019 and LTSC installations using that text engine. Addresses [#1180](https://github.com/Kuddev/pebrel/issues/1180).
- Fixed the settings sidebar scrollbar appearing only when pointing at its narrow track; it now appears anywhere over the sidebar and stays visible while dragging.
- Fixed terminal links on Windows losing all query parameters after the first ampersand when opened with the default handler. Addresses [#1187](https://github.com/Kuddev/pebrel/issues/1187).
- Fixed Shift+Enter submitting an unfinished message in local Antigravity CLI sessions on Windows; it now inserts a newline in the input editor. Addresses [#1189](https://github.com/Kuddev/pebrel/issues/1189).
- Fixed turning off Powerline in Windows PowerShell and pwsh so the shell displays its own prompt at the next command, including prompts defined in a user profile. Addresses [#1181](https://github.com/Kuddev/pebrel/issues/1181).
- Fixed low-contrast application-drawn cursors on dark, light, and custom terminal backgrounds. Addresses [#574](https://github.com/Kuddev/pebrel/issues/574).
- Fixed inconsistent inner shadows at the top of settings cards with different heights. Addresses [#1178](https://github.com/Kuddev/pebrel/issues/1178).
- Fixed an empty toolbar covering the top of native macOS fullscreen windows. Addresses [#1179](https://github.com/Kuddev/pebrel/issues/1179).
- Fixed macOS window controls aligning differently between normal windows and Quick Terminal, and updated the macOS Dock icon with matching color and padding. Addresses [#905](https://github.com/Kuddev/pebrel/issues/905).
- Fixed Windows Aero backdrop composition keeping stale bounds outside the window after maximize and restore. Addresses [#934](https://github.com/Kuddev/pebrel/issues/934).
- Fixed Neon Vortex, Aurora Ribbons, and Liquid Silk failing to start over image backgrounds. Addresses [#1143](https://github.com/Kuddev/pebrel/issues/1143).
- Fixed green horizontal bands when decoding non-interleaved multi-scan JPEG backgrounds. Addresses [#993](https://github.com/Kuddev/pebrel/issues/993).
- Fixed the subpixel text preference remaining grayscale in fully opaque Windows windows without wallpaper or transparent tab surfaces. Addresses [#985](https://github.com/Kuddev/pebrel/issues/985).
- Fixed Kitty graphics protocol image transfers from terminal readers by accepting bounded PNG uploads, resolving image numbers cleanly, and deleting placements at their current cells.
- Fixed desktop session restoration dropping CLI launch flags and permission modes (such as `claude -p --permission-mode`) when reopening a saved conversation.
- Fixed newly orchestrated Agent tasks missing the return path to the calling conversation, rejected callers whose provider conversation changed during startup, and retired closed or replaced delegation endpoints instead of leaving worker slots occupied. Addresses [#83](https://github.com/Kuddev/pebrel/issues/83).
- Fixed WSL Bash command-start reporting and delivery of OSC 1337 directory and text-notification reports through the shared terminal path.
- Fixed closed tabs reappearing after restart when an update recovery ticket was waiting for an AI session to become ready; the latest saved layout now owns the next startup while pending conversations remain recoverable.
- Fixed Codex asynchronous questions missing attention notifications and being cleared by immediate tool return, and recognized Codex startup update prompts as requiring input.
- Fixed Antigravity tabs missing a task title when the CLI does not send an OSC title, falling back to a bounded recent user prompt while keeping native, static, and manual titles prioritized. Addresses [#1101](https://github.com/Kuddev/pebrel/issues/1101).
- Fixed ConEmu working-directory reports misreading root directories and quoted paths, and prevented invalid OSC 7 path encodings from changing the working directory.
- Fixed ordinary Node and Python scripts being mistaken for Agents from their arguments, recognized quoted Agent executable paths containing spaces while preserving empty arguments, kept unchanged bridge scripts from being rewritten during ownership repair, serialized concurrent bridge updates across profiles, and preserved existing Codex notifier arguments when configuration types are unexpected.
- Fixed built-in SSH connections ignoring OpenSSH `ProxyCommand` rules, failing before trying reachable alternate DNS addresses, ignoring IPv4/IPv6 CIDR ranges and trailing-dot hostnames in proxy bypass lists, misreporting informational HTTP CONNECT responses, leaving stalled SSH config probes running, accepting malformed proxy hosts/zero ports or ambiguous credentials, dropping explicit IPv6 ports, merging distinct Unix key paths by case folding, and mis-combining CSV login columns with `ssh://` URIs.

#### Improved

- Improved the Android command composer and shortcut toolbar with transparent liquid-glass capsules that fade scrolling shortcuts naturally without opaque strips, while keeping terminal cursor and selection coordinates aligned beneath the overlay.
- Improved the Android SFTP file browser and preview screens with full-width rows, path breadcrumbs, preserved file sizes and timestamps, swipe multi-select gestures, and enlarged-text-safe selection counts.
- Improved Android SSH host forms with grouped server and session sections, password visibility toggles, a categorized scrollable icon picker, and a fixed save bar; device lists now clearly separate SSH hosts and paired computers.
- Improved Android conversation timelines, Git status groups, floating dock sizing, and Settings layouts so labels and controls stay legible on narrow screens and at 2× font scale.
- Improved the tab context menu by replacing “Copy Working Directory” with “Open Folder”, opening local paths and resolved WSL paths in the system file manager in the background. Addresses [#931](https://github.com/Kuddev/pebrel/issues/931).
- Improved local Antigravity tabs to preserve conversation names across short follow-ups and follow renames, while keeping Windows shell and MCP process titles from overriding the conversation name. Addresses [#1176](https://github.com/Kuddev/pebrel/issues/1176).
- Improved Runtime skill orientation output with `pebrel env --brief`, retaining pane identity and Runtime reachability while omitting the full protocol manifest and recent command logs. Addresses [#85](https://github.com/Kuddev/pebrel/issues/85).

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 新增

- 新增升级后首次启动时自动展示当前版本更新说明，且每个版本仅提示一次。
- 新增系统级全局显示/隐藏快捷键设置（位于“设置 → 快捷键”，默认未绑定），隐藏窗口时保留终端会话与运行状态。
- 新增 Linux 和 macOS 下的有界 GIF 动态壁纸播放，以及 Linux 下基于系统 GStreamer 解码器的本地 H.264 视频壁纸播放，并遵循系统减少动态效果偏好。
- 新增 macOS 主屏幕终端下的 `Command+Left` / `Command+Right` 行首与行尾导航（传统键盘模式下生效），不影响备用屏幕应用与已协商键盘协议。
- 新增配置文件中的 `SendString` 显式终端字符串键位绑定，可将固定文本或控制序列绑定到快捷键，同时保留输入法与输入框边界。
- 新增 `--new-instance` 命令行参数，支持启动独立的 Pebrel 窗口进程而不唤醒现有实例。对应 [#348](https://github.com/Kuddev/pebrel/issues/348)。
- 新增 `pebrel tab new` 与 `pebrel ctl new-tab` 命令，支持在常驻或新建标签页中按原样参数与指定目录启动程序。
- 新增 Runtime 控制接口中的结构化 `agent.attention_kind` 状态字段与 `pane.notify` 通知能力，可区分权限确认、方案确认、选项菜单与显式窗格通知。
- 新增内置 Command Code CLI（`command-code`、`commandcode`、`cmdc`）启动与会话识别，同时避免与 Windows `cmd` 混淆。对应 [#531](https://github.com/Kuddev/pebrel/issues/531)。
- 新增本地终端配置项的环境变量存储与启动注入支持，保留启动期覆盖并在冷重启恢复时重新应用已保存的配置环境。
- 新增对 Niu（`niu.exe`）的终端目录导入支持，导入后的配置会出现在默认 Shell 下拉中并以 `--login -i` 启动。
- 新增 macOS 前台运行时的系统通知中心派发支持，点击通知可回到对应窗格。
- 新增 Android 启动自动更新检查与“关于”页手动检查更新，支持 6 小时缓存、失败重试、渠道匹配及用户主动触发下载。
- 新增 Android 悬浮液态玻璃胶囊底栏与光学折射/色散效果（旧版系统与降级模式自动柔化渐隐），并新增分组会话切换抽屉。
- 新增 Android 主导航页面与 Git 页面的左右滑动切换，并隔离非活动页面的返回事件与无障碍焦点。

#### 修复

- 修复 Windows 1809（含使用该文本引擎的 Windows Server 2019 与 LTSC）上 Geist 界面文字整体下沉的问题。对应 [#1180](https://github.com/Kuddev/pebrel/issues/1180)。
- 修复设置页左侧栏滚动条仅在指针停到极窄滑道时才出现的问题，现在悬停侧栏任意位置即显示并在拖动期间保持可见。
- 修复 Windows 下点击打开终端链接时，第一个 `&` 之后的查询参数全部丢失的问题。对应 [#1187](https://github.com/Kuddev/pebrel/issues/1187)。
- 修复 Windows 本地 Antigravity CLI 会话中按 Shift+Enter 直接提交未完成消息的问题，现在可在输入框内正确换行。对应 [#1189](https://github.com/Kuddev/pebrel/issues/1189)。
- 修复 Windows PowerShell 与 pwsh 中关闭 Powerline 后未恢复原提示符的问题，下次命令即可恢复 Shell 自身及用户配置文件定义的提示符。对应 [#1181](https://github.com/Kuddev/pebrel/issues/1181)。
- 修复应用绘制的光标在深色、浅色及自定义终端背景上对比度过低的问题。对应 [#574](https://github.com/Kuddev/pebrel/issues/574)。
- 修复不同高度的设置卡片顶部内阴影不一致的问题。对应 [#1178](https://github.com/Kuddev/pebrel/issues/1178)。
- 修复 macOS 窗口进入原生全屏后顶部被空白工具栏遮挡的问题。对应 [#1179](https://github.com/Kuddev/pebrel/issues/1179)。
- 修复 macOS 普通窗口与快捷终端窗口的左上角系统按钮位置不一致的问题，并同步更新 macOS Dock 图标配色与边距。对应 [#905](https://github.com/Kuddev/pebrel/issues/905)。
- 修复 Windows Aero 背景合成区域在窗口最大化并还原后仍残留旧边界的问题。对应 [#934](https://github.com/Kuddev/pebrel/issues/934)。
- 修复图片背景下 Neon Vortex、Aurora Ribbons 与 Liquid Silk 动态效果无法启动的问题。对应 [#1143](https://github.com/Kuddev/pebrel/issues/1143)。
- 修复非交错多扫描 JPEG 背景图解码出现绿色横条的问题。对应 [#993](https://github.com/Kuddev/pebrel/issues/993)。
- 修复无壁纸、无透明标签区域的完全不透明 Windows 窗口中，子像素（ClearType）文字设置仍回退为灰度抗锯齿的问题。对应 [#985](https://github.com/Kuddev/pebrel/issues/985)。
- 修复终端阅读器通过 Kitty 图形协议传输图片时的兼容问题，支持有界 PNG 上传、按图像编号解析并在当前单元格位置正确删除贴图。
- 修复桌面会话恢复时丢失原 CLI 启动模式与权限参数（如 `claude -p --permission-mode`）的问题。
- 修复新编排启动的 Agent 首任务缺少向原发起会话回传结果路径的问题，工作方启动期间若发起方已切换对话不再误派发，且端点关闭或替换后及时释放工作方任务槽位。对应 [#83](https://github.com/Kuddev/pebrel/issues/83)。
- 修复 WSL Bash 命令开始事件及 OSC 1337 工作目录、文字通知通过共享终端通路传递的问题。
- 修复更新恢复票据等待 AI 会话就绪时已关闭标签在重启后重现的问题；后续启动以最新保存布局为准，待确认对话仍可恢复。
- 修复 Codex 异步提问漏发待回复通知或被工具立即返回误清除的问题，并将 Codex 启动更新提示识别为需要输入。
- 修复 Antigravity 未发送 OSC 标题时标签缺少任务标题的问题，以有长度限制的最近提问作为回退，同时保留原生标题、静态标题与手动命名的优先级。对应 [#1101](https://github.com/Kuddev/pebrel/issues/1101)。
- 修复 ConEmu 工作目录回报误裁根目录与带引号路径的问题，并阻止无效 OSC 7 路径编码错误替换当前工作目录。
- 修复普通 Node/Python 脚本因参数含 Agent 名称被误识别的问题，支持含空格的带引号可执行路径并保留空参数，修复补齐归属记录时重复改写未变桥接脚本、多配置并发更新桥接文件未共用事务锁及 Codex 通知配置异常时丢失原有参数的问题。
- 修复内置 SSH 连接忽略 OpenSSH `ProxyCommand`、首个 DNS 地址无响应时未在截止前尝试其他可达地址、代理绕过列表忽略 CIDR 网段与末尾带点域名、HTTP 代理临时响应误报失败、SSH 配置探测卡住未回收、非法代理主机/零端口/有歧义凭据未拦截、记忆 IPv6 登录丢失端口、Unix 密钥路径按大小写误合并及 CSV 用户名/端口列与 `ssh://` 地址拼接错误的问题。

#### 改进

- 改进 Android 命令输入框与快捷工具条的液态玻璃视觉，快捷按键滚动边缘自然透明渐隐而不叠加不透明底条，并修正浮层下方的终端光标与选区坐标对齐。
- 改进 Android SFTP 文件列表与预览页，采用全宽条目与路径面包屑导航，保留文件大小、修改时间与侧滑多选操作，并确保大字体下已选数量完整显示。
- 改进 Android SSH 主机表单，采用分组字段、密码显示切换、可滚动分类图标选择器与底部固定保存栏；设备页清晰区分 SSH 主机与已配对电脑。
- 改进 Android 对话气泡时间线、Git 分组视图、悬浮底栏与设置页排版，在窄屏及 2 倍字体缩放下保持标签与控件清晰可读。
- 改进标签页右键菜单，将“复制工作目录”升级为“打开文件夹”，在后台调用系统默认文件管理器打开本地路径及已解析的 WSL 路径。对应 [#931](https://github.com/Kuddev/pebrel/issues/931)。
- 改进本地 Antigravity 标签页标题，短追问后保留会话名称并在重命名后同步更新，同时避免 Windows Shell 与 MCP 进程标题覆盖会话名称。对应 [#1176](https://github.com/Kuddev/pebrel/issues/1176)。
- 改进 Runtime Skill 日常输出，通过 `pebrel env --brief` 保留窗格身份与 Runtime 可达性，省略完整协议清单及近期命令记录。对应 [#85](https://github.com/Kuddev/pebrel/issues/85)。

### Contributors

<p>
  <a href="https://github.com/Kuddev"><img src="https://avatars.githubusercontent.com/u/292709043?v=4&amp;s=96" width="48" height="48" alt="Kuddev" title="Kuddev" /></a>
  <a href="https://github.com/Aschenbath"><img src="https://avatars.githubusercontent.com/u/184111764?v=4&amp;s=96" width="48" height="48" alt="Aschenbath" title="Aschenbath" /></a>
  <a href="https://github.com/WilliamWang1721"><img src="https://avatars.githubusercontent.com/u/140129782?v=4&amp;s=96" width="48" height="48" alt="WilliamWang1721" title="WilliamWang1721" /></a>
  <a href="https://github.com/Life-go-on"><img src="https://avatars.githubusercontent.com/u/79183434?v=4&amp;s=96" width="48" height="48" alt="Life-go-on" title="Life-go-on" /></a>
  <a href="https://github.com/YinBuLiao"><img src="https://avatars.githubusercontent.com/u/35324248?v=4&amp;s=96" width="48" height="48" alt="YinBuLiao" title="YinBuLiao" /></a>
  <a href="https://github.com/glitch-cmyk658"><img src="https://avatars.githubusercontent.com/u/278580960?v=4&amp;s=96" width="48" height="48" alt="glitch-cmyk658" title="glitch-cmyk658" /></a>
  <a href="https://github.com/poorjackman"><img src="https://avatars.githubusercontent.com/u/59805382?v=4&amp;s=96" width="48" height="48" alt="poorjackman" title="poorjackman" /></a>
  <a href="https://github.com/galact-byte"><img src="https://avatars.githubusercontent.com/u/94279960?v=4&amp;s=96" width="48" height="48" alt="galact-byte" title="galact-byte" /></a>
  <a href="https://github.com/baishiyaya-cmd"><img src="https://avatars.githubusercontent.com/u/229562946?v=4&amp;s=96" width="48" height="48" alt="baishiyaya-cmd" title="baishiyaya-cmd" /></a>
</p>

- [@Kuddev](https://github.com/Kuddev)
- [@Aschenbath](https://github.com/Aschenbath)
- [@WilliamWang1721](https://github.com/WilliamWang1721)
- [@Life-go-on](https://github.com/Life-go-on)
- [@YinBuLiao](https://github.com/YinBuLiao)
- [@glitch-cmyk658](https://github.com/glitch-cmyk658)
- [@poorjackman](https://github.com/poorjackman)
- [@galact-byte](https://github.com/galact-byte)
- [@baishiyaya-cmd](https://github.com/baishiyaya-cmd)

## 2.6.6 - 2026-12-03

```text
eb3d9db8c2252af7dc4ce1bf88148a0da78e4748045e09c981b56524cf90d046  Pebrel-v2.6.6-android-universal-preview.apk
c74c48fcf89865ee200d9a57c421f840efc5945879cf1523efb8df3c650c3758  Pebrel-v2.6.6-linux-x64-preview.AppImage
c23e351cb0123efad6f6446ae52d82ca2569c4e028387b07ec5729249e887d01  Pebrel-v2.6.6-linux-x64-preview.deb
c3e4327a1e403b292941d1177f81971b08e95d63a8bc87e947f10fac81c2f61e  Pebrel-v2.6.6-linux-x64-preview.tar.gz
51552ff84808e134994d2b02c076e84e903b7e64b9034f670ff607418aff9636  Pebrel-v2.6.6-macos-arm64-preview.dmg
446d5dde2da1ddaf85e36995ca4a666d32dde96ce892de0744ae862cba84fc06  Pebrel-v2.6.6-macos-x64-preview.dmg
74af25f68eeb853db0b54873c8da93a67058e48049b5501d6d331b88a3be75a6  Pebrel-v2.6.6-relay-manual.tar.gz
5e062d8394ba75074c8a758c6a8e0b6cc68d00b2e763354c0737cfeb33db107a  Pebrel-v2.6.6-windows-arm64-setup.exe
67fb26e4f70c62c550fa15973ce422eb7b0fadb61956bd16eef650f4e5b02046  Pebrel-v2.6.6-windows-arm64.zip
5865b0b65f14a7200fbc049e0a6d2b041f79eaf46fc76c2d49ffc811c92c94cf  Pebrel-v2.6.6-windows-x64-setup.exe
e567d7cc6da8f3111a94f2d42cde3752b181c0244dfa444d6150129737022a5d  Pebrel-v2.6.6-windows-x64.zip
```

### English

macOS, Linux, and Android downloads are Preview builds.

#### Fixed

- Fixed Windows taskbar icons keeping the old palette after an automatic update restarted Pebrel with its normal configuration directory.
- Fixed the lower parts of letters such as `g`, `p`, `q`, and `y` being clipped while renaming a terminal. Addresses [#1032](https://github.com/Kuddev/pebrel/issues/1032).
- Fixed Git clone progress rows overlapping at large terminal font sizes; long phase names and details now stay within their row. Addresses [#1150](https://github.com/Kuddev/pebrel/issues/1150).
- Fixed settings backgrounds remaining visible at 0% window opacity when the new, optional “Settings follows window opacity” switch is enabled. The switch is off by default, and text and controls stay visible. Addresses [#1077](https://github.com/Kuddev/pebrel/issues/1077).
- Fixed the light settings page showing the desktop through the divider between navigation and content.

#### Improved

- Improved app-icon preview clarity at fractional display scales.
- Improved settings scrollbars with a 4 px thumb that appears over the edge or while dragging, while retaining a wider pointer target.
- Improved spacing between settings navigation children and their vertical guide.

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 修复

- 修复自动更新使用正常配置目录重启 Pebrel 后，Windows 任务栏图标仍保持旧配色的问题。
- 修复重命名终端时，`g`、`p`、`q`、`y` 等字母下缘被裁切的问题。对应 [#1032](https://github.com/Kuddev/pebrel/issues/1032)。
- 修复大字号下 Git clone 进度行重叠的问题；较长的阶段名称和详情保持在各自一行内。对应 [#1150](https://github.com/Kuddev/pebrel/issues/1150)。
- 新增可选的“设置页跟随窗口背景不透明度”开关，修复开启后窗口不透明度为 0% 时设置背景仍残留的问题。开关默认关闭，文字与控件保持可见。对应 [#1077](https://github.com/Kuddev/pebrel/issues/1077)。
- 修复浅色设置页导航与正文之间的分隔线露出桌面的问题。

#### 改进

- 改进非整数显示缩放下的应用图标预览清晰度。
- 设置页改用 4 px 细滚动条，仅在指针进入边缘或拖动时显示，并保留较宽的鼠标命中区域。
- 增大设置导航子项与左侧竖向引导线之间的间距。

### Contributors

<p>
  <a href="https://github.com/Kuddev"><img src="https://avatars.githubusercontent.com/u/292709043?v=4&amp;s=96" width="48" height="48" alt="Kuddev" title="Kuddev" /></a>
  <a href="https://github.com/Aschenbath"><img src="https://avatars.githubusercontent.com/u/184111764?v=4&amp;s=96" width="48" height="48" alt="Aschenbath" title="Aschenbath" /></a>
</p>

- [@Kuddev](https://github.com/Kuddev)
- [@Aschenbath](https://github.com/Aschenbath)

## 2.6.5 - Unreleased

- `Pebrel-v2.6.5-linux-x64-preview.AppImage`: `PENDING FINAL BUILD`
- `Pebrel-v2.6.5-linux-x64-preview.deb`: `PENDING FINAL BUILD`
- `Pebrel-v2.6.5-linux-x64-preview.tar.gz`: `PENDING FINAL BUILD`
- `Pebrel-v2.6.5-macos-arm64-preview.dmg`: `PENDING FINAL BUILD`
- `Pebrel-v2.6.5-macos-x64-preview.dmg`: `PENDING FINAL BUILD`
- `Pebrel-v2.6.5-windows-x64.zip`: `PENDING FINAL BUILD`
- `Pebrel-v2.6.5-windows-x64-setup.exe`: `PENDING FINAL BUILD`
- `Pebrel-v2.6.5-windows-arm64.zip`: `PENDING FINAL BUILD`
- `Pebrel-v2.6.5-windows-arm64-setup.exe`: `PENDING FINAL BUILD`
- `Pebrel-v2.6.5-android-universal-preview.apk`: `PENDING FINAL BUILD`
- `Pebrel-v2.6.5-relay-manual.tar.gz`: `PENDING FINAL BUILD`

### English

macOS, Linux, and Android downloads are Preview builds.

#### Fixed

- Fixed app icon changes leaving Windows taskbar buttons or other running instances on the previous palette.
- Fixed reopened Codex sessions using the default profile instead of the one selected with `-p`. Addresses [#1146](https://github.com/Kuddev/pebrel/issues/1146).
- Fixed CodeBuddy panes returning to a shell prompt instead of reopening their saved conversations after a restart.
- Fixed backward tab leaving the cursor in place when no earlier tab stop exists; it now returns to column one.
- Fixed middle- and right-button drags sending input to a neighboring pane and button releases reaching applications that never received the press.
- Fixed invalid terminal margins disabling scrolling in the previously selected region.
- Fixed cursor moves and position reports using the wrong row when an application uses a scroll region as its coordinate origin.
- Fixed programs launched with `pebrel -e` on Windows receiving split arguments with spaces or losing empty arguments, including after a tab is duplicated or restored.
- Fixed line-drawing characters appearing as letters after an application restored a saved cursor.
- Fixed the terminal reporting color-scheme change notifications as unsupported when an application queried whether it was subscribed.

#### Improved

- Improved tray notification badges with a smaller dot in the upper-right corner, keeping the app icon recognizable.

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 修复

- 修复切换应用图标后，Windows 任务栏或其他运行实例仍保留旧配色的问题。
- 修复重新打开 Codex 会话后使用默认配置、丢失 `-p` 所选配置的问题。对应 [#1146](https://github.com/Kuddev/pebrel/issues/1146)。
- 修复重启后 CodeBuddy 窗格停在 Shell 提示符、没有恢复各自原对话的问题。
- 修复没有更早的制表位时，向后制表会停在原处而不回到第一列的问题。
- 修复中键和右键跨窗格拖动时输入误入相邻窗格，以及未收到按下事件的应用仍收到松键报告的问题。
- 修复设置无效终端边距后，原有区域不再滚动的问题。
- 修复应用以滚动区为坐标原点时，光标移动或位置回报使用错误行号的问题。
- 修复 Windows 下 `pebrel -e` 启动程序时拆开含空格参数、丢失空参数的问题；复制或恢复标签页后也会保留参数边界。
- 修复应用恢复已保存的光标后，终端线条字符可能显示为字母的问题。
- 修复应用查询配色变化通知的订阅状态时，终端误报不支持的问题。

#### 改进

- 缩小托盘通知圆点并移到右上角，让应用图标主体保持清晰。

### Contributors

<p>
  <a href="https://github.com/Kuddev"><img src="https://avatars.githubusercontent.com/u/292709043?v=4&amp;s=96" width="48" height="48" alt="Kuddev" title="Kuddev" /></a>
</p>

- [@Kuddev](https://github.com/Kuddev)

## 2.6.4 - 2026-12-01

- `Pebrel-v2.6.4-linux-x64-preview.AppImage`: `PENDING FINAL BUILD`
- `Pebrel-v2.6.4-linux-x64-preview.deb`: `PENDING FINAL BUILD`
- `Pebrel-v2.6.4-linux-x64-preview.tar.gz`: `PENDING FINAL BUILD`
- `Pebrel-v2.6.4-macos-arm64-preview.dmg`: `PENDING FINAL BUILD`
- `Pebrel-v2.6.4-macos-x64-preview.dmg`: `PENDING FINAL BUILD`
- `Pebrel-v2.6.4-windows-x64.zip`: `PENDING FINAL BUILD`
- `Pebrel-v2.6.4-windows-x64-setup.exe`: `PENDING FINAL BUILD`
- `Pebrel-v2.6.4-windows-arm64.zip`: `PENDING FINAL BUILD`
- `Pebrel-v2.6.4-windows-arm64-setup.exe`: `PENDING FINAL BUILD`
- `Pebrel-v2.6.4-android-universal-preview.apk`: `PENDING FINAL BUILD`
- `Pebrel-v2.6.4-relay-manual.tar.gz`: `PENDING FINAL BUILD`

### English

macOS, Linux, and Android downloads are Preview builds.

#### Improved

- Improved Linux and macOS directory launches to reuse the saved size of the first workspace window.

#### Fixed

- Fixed a macOS locale override that could display Chinese text as byte escapes in SSH terminal menus even when the remote shell set a valid UTF-8 `LANG`. Addresses [#1111](https://github.com/Kuddev/nebula/issues/1111).
- Fixed Codex hooks and chained notifications breaking when the Linux AppImage closed. Reopening the same AppImage at a new mount path now keeps the configured hook commands. Addresses [#633](https://github.com/Kuddev/nebula/issues/633).
- Fixed macOS video backgrounds ignoring the system Reduce Motion preference, including changes made while Pebrel is running.
- Fixed macOS video backgrounds continuing to play after focus moved to another window. Playback now pauses and resumes when focus returns.
- Fixed the Files drawer waiting for Git ignore checks when expanding or collapsing a directory. Ignore marks now arrive in the background.
- Fixed Android SSH reconnecting a healthy session after returning from a document picker or the background. Selected attachments and active uploads now stay with the same tab during transport recovery.
- Fixed the Quick Terminal shortcut on macOS leaving another app in front. The shortcut now brings the existing terminal window forward and keeps its shell running.
- Fixed agent sessions getting stuck at a shell prompt when reopening a workspace with several tabs. The active tab resumes first, and Windows keeps track of sessions that start together.
- Fixed losing the selected Antigravity conversation when restarting Pebrel before sending a message. Pebrel now saves the idle conversation so the same tab can resume it.
- Fixed Windows losing the administrator workspace on restart. After a normal exit or forced termination, Pebrel restores the last saved tabs, layout and working directories separately from the ordinary workspace. Addresses [#1134](https://github.com/Kuddev/nebula/issues/1134).

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 改进

- Linux 和 macOS 从指定目录启动时，首个工作区窗口会沿用已保存的大小。

#### 修复

- 修复 macOS 自动选择的区域设置覆盖 SSH 远端 `LANG` 的问题。远端 Shell 指定了可用的 UTF-8 区域设置时，终端菜单里的中文能正常显示。对应 [#1111](https://github.com/Kuddev/nebula/issues/1111)。
- 修复关闭 Linux AppImage 后 Codex 钩子和串联通知失效的问题。再次打开同一份 AppImage 时，即使挂载路径改变，已配置的钩子命令也会保留。对应 [#633](https://github.com/Kuddev/nebula/issues/633)。
- 修复 macOS 视频背景忽略系统“减少动态效果”设置的问题，运行期间切换该设置也会暂停或恢复视频。
- 修复 macOS 视频背景在焦点切换到其他窗口后继续播放的问题，切走时暂停，焦点返回后恢复播放。
- 修复文件侧栏展开或折叠目录时同步等待 Git 忽略规则检查的问题，忽略标记改为在后台更新。
- 修复 Android 从附件选择器或后台返回时误断开健康 SSH 连接的问题。重连期间，已选附件和正在上传的任务会保留在同一标签中。
- 修复 macOS 上使用快速终端快捷键后焦点仍停在其他应用的问题。快捷键现在会将原终端窗口带到前台，原有 Shell 继续运行。
- 修复重新打开多标签工作区时，部分智能体会话停在 Shell 提示符的问题。当前标签优先恢复；在 Windows 上，同时启动的会话也能正确识别。
- 修复选中 Antigravity 对话后、尚未发送消息就重启 Pebrel 时丢失对话的问题。重开后，原标签可接续选中的对话。
- 修复 Windows 管理员工作区在重启后丢失的问题。正常退出或进程被强制终止后，重新打开 Pebrel 可恢复上次保存的标签、布局和工作目录，普通工作区与管理员工作区互不覆盖。对应 [#1134](https://github.com/Kuddev/nebula/issues/1134)。

### Contributors

<p>
  <a href="https://github.com/Kuddev"><img src="https://avatars.githubusercontent.com/u/292709043?v=4&amp;s=96" width="48" height="48" alt="Kuddev" title="Kuddev" /></a>
  <a href="https://github.com/not-exist"><img src="https://avatars.githubusercontent.com/u/121529946?v=4&amp;s=96" width="48" height="48" alt="not-exist" title="not-exist" /></a>
  <a href="https://github.com/Cec1c"><img src="https://avatars.githubusercontent.com/u/170788854?v=4&amp;s=96" width="48" height="48" alt="Cec1c" title="Cec1c" /></a>
</p>

- [@Kuddev](https://github.com/Kuddev)
- [@not-exist](https://github.com/not-exist)
- [@Cec1c](https://github.com/Cec1c)

## 2.6.3 - 2026-11-29

- `Pebrel-v2.6.3-linux-x64-preview.AppImage`: `0da1774829fb7b2c0ec76cfece37f6435e751339318718ff9eac3612483f732a`
- `Pebrel-v2.6.3-linux-x64-preview.deb`: `102798053dbbba2d779210391c5790b802eefbdbb1563e51db6004e195d96d4a`
- `Pebrel-v2.6.3-linux-x64-preview.tar.gz`: `e3b0b254a1e6f59d71b6547cab386c56758a5808622ca70718f0dfe5e8a08945`
- `Pebrel-v2.6.3-macos-arm64-preview.dmg`: `0fcb393ded13e9fc146ab0ccbdb3cb4fb6dc81e538361c8e5b252f1d89e1b212`
- `Pebrel-v2.6.3-macos-x64-preview.dmg`: `d8c77ac0b57e35c47ec93f1189039b71e0a2aa6a66bef37dd5b1a502272ea6ce`
- `Pebrel-v2.6.3-windows-x64.zip`: `bd483730d3b7529649d328d4b05c0e972c510a75a3f712ec40c3a7bc5d2e061b`
- `Pebrel-v2.6.3-windows-x64-setup.exe`: `33b8d07cdca9a005b37660089f7ccb4baa98822c400c806f6965e66a40f6a1ad`
- `Pebrel-v2.6.3-windows-arm64.zip`: `591f43ace91e45909623dab112e685cda452f21fc66abf393a51dd0a3954a8ae`
- `Pebrel-v2.6.3-windows-arm64-setup.exe`: `b8796c7cb60116d565604545c41c4796fee76fecd88f2e97674ef58f762ba25e`
- `Pebrel-v2.6.3-android-universal-preview.apk`: `147d67b61be1beab3d1d766dba6df07297a1f339b0fc13169db6de2521b69d03`
- `Pebrel-v2.6.3-relay-manual.tar.gz`: `8aba9693e9b2347c0580f687f918c9b88ed227e4abc791f74b5aea2846da0a31`

### English

macOS, Linux, and Android downloads are Preview builds.

#### Fixed

- Fixed shell initialization under PowerShell strict mode so the profile prompt renders and the native editor accepts the next command. Addresses [#1118](https://github.com/Kuddev/nebula/issues/1118).
- Fixed cursor displacement and jumps in scrollback after repeatedly changing the terminal width. Addresses [#1091](https://github.com/Kuddev/nebula/issues/1091).
- Fixed copying a selection from the source view of terminal results, preserving its line endings, blank lines and indentation. Addresses [#1036](https://github.com/Kuddev/nebula/issues/1036).
- Fixed interactive SSH commands waiting behind SFTP uploads on slow connections. Addresses [#1088](https://github.com/Kuddev/nebula/issues/1088).
- Fixed native SSH login to gateways that grant a single session channel or disconnect during a startup probe. Addresses [#634](https://github.com/Kuddev/nebula/issues/634).
- Fixed notification hooks being configured too late when first launching Codex in WSL from a PowerShell pane. Addresses [#550](https://github.com/Kuddev/nebula/issues/550).
- Fixed automatic WSL hook setup selecting the wrong distribution when launched by ID or running a management command.
- Fixed SFTP folder downloads and cross-host copies treating separate links to the same directory as a cycle.
- Fixed erasing from the top of the terminal to the cursor leaving the first row intact when the cursor was on the second row.
- Fixed an oversized delete-character request clearing text to the left of the cursor near the terminal's right edge.
- Fixed the Windows tray menu and tooltip using text outside Pebrel's display language. Addresses [#1104](https://github.com/Kuddev/nebula/issues/1104).

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 修复

- 修复 PowerShell 启用严格模式时初始化失败的问题。启动后会显示配置文件的提示符，原生编辑器可以接收下一条命令。 对应 [#1118](https://github.com/Kuddev/nebula/issues/1118)。
- 修复反复调整终端宽度时光标错行和回看位置跳动的问题。 对应 [#1091](https://github.com/Kuddev/nebula/issues/1091)。
- 修复终端结果原文视图的选中复制。复制的片段保留原换行、空行和缩进。 对应 [#1036](https://github.com/Kuddev/nebula/issues/1036)。
- 修复慢速连接上进行 SFTP 上传时，SSH 终端输入长时间等待的问题。 对应 [#1088](https://github.com/Kuddev/nebula/issues/1088)。
- 修复原生 SSH 登录到仅允许一个会话通道、或探测时会断开连接的网关时失败的问题。 对应 [#634](https://github.com/Kuddev/nebula/issues/634)。
- 修复在 PowerShell 窗格中首次运行 WSL 里的 Codex 时，完成通知钩子可能尚未配置的问题。 对应 [#550](https://github.com/Kuddev/nebula/issues/550)。
- 修复按 ID 启动 WSL 或执行管理命令时，自动 Hook 配置写入错误发行版的问题。
- 修复 SFTP 下载目录和跨主机复制时，把分别指向同一目录的链接误判为循环的问题。
- 修复光标在第二行时，从屏幕开头擦除到光标却保留第一行的问题。
- 修复靠近终端右侧时，删除过多字符会误删光标左侧内容的问题。
- 修复 Windows 托盘菜单和提示文字未使用 Pebrel 界面语言的问题。 对应 [#1104](https://github.com/Kuddev/nebula/issues/1104)。

### Contributors

<p>
  <a href="https://github.com/Kuddev"><img src="https://avatars.githubusercontent.com/u/292709043?v=4&amp;s=96" width="48" height="48" alt="Kuddev" title="Kuddev" /></a>
  <a href="https://github.com/not-exist"><img src="https://avatars.githubusercontent.com/u/121529946?v=4&amp;s=96" width="48" height="48" alt="not-exist" title="not-exist" /></a>
  <a href="https://github.com/GuangminJu"><img src="https://avatars.githubusercontent.com/u/51586231?v=4&amp;s=96" width="48" height="48" alt="GuangminJu" title="GuangminJu" /></a>
</p>

- [@Kuddev](https://github.com/Kuddev)
- [@not-exist](https://github.com/not-exist)
- [@GuangminJu](https://github.com/GuangminJu)

## 2.6.2 - 2026-11-29

- `Pebrel-v2.6.2-android-universal-preview.apk`: `89e6a1764bf03b1c4fa3824e1ffc0899bea6255a173701a3c9de5ff2b29dbf41`
- `Pebrel-v2.6.2-linux-x64-preview.AppImage`: `2465517d0373f7f55e63c842596f68b25390b2cacf9de4625b292e527c2e292a`
- `Pebrel-v2.6.2-linux-x64-preview.deb`: `0510c1f9b88ef63b907b42c341b55b40cc64aae7fc95a5e578901136e4086202`
- `Pebrel-v2.6.2-linux-x64-preview.tar.gz`: `d2b69e02a10f4fa32b2ef985fe01f28081f64a49143f44d770ebaa95bf23f0c2`
- `Pebrel-v2.6.2-macos-arm64-preview.dmg`: `5ca66eed062294d6a244f4c380067d555caa1aad108b5b266d13c918df210433`
- `Pebrel-v2.6.2-macos-x64-preview.dmg`: `6caf06208bbdad6ec6487ced08a4c30e0a22140ad598221b9fdd1f6438ad64bd`
- `Pebrel-v2.6.2-relay-manual.tar.gz`: `551debc08ce7b99114724e5d8de1d8da9666d71fd593eb00af4a474ecc887c52`
- `Pebrel-v2.6.2-windows-arm64-setup.exe`: `e6ad8db5d379e32ddbcf4d16dd6a7732bd3366968f30bf57415ab1c51374e760`
- `Pebrel-v2.6.2-windows-arm64.zip`: `1d8e3dd4a5799742ad341a02f0e4f0814c5851ea5e8534520c611e8d22900923`
- `Pebrel-v2.6.2-windows-x64-setup.exe`: `5086d741d17f52ec1331ef8c1597ade46d2f5d4c3149a7ed92ff3fcc11638fe4`
- `Pebrel-v2.6.2-windows-x64.zip`: `078813006655f6146617e5468dfd80d8dda7b506ae9733da14c0f5ed93764082`

### English

macOS, Linux, and Android downloads are Preview builds.

#### Added

- Added opt-in support for externally installed DSH lifecycle hooks and complete assistant answers in the existing reader. Enable `ai_hooks_dsh=1` and have the plugin invoke `pebrel-hook dsh` with a Claude-style JSON payload on stdin. Addresses [#1105](https://github.com/Kuddev/nebula/issues/1105).

#### Fixed

- Fixed Shift+Home and Shift+End so they select text at a local PowerShell prompt. Addresses [#1052](https://github.com/Kuddev/nebula/issues/1052).
- Fixed `ls Env:` raising timestamp errors. Environment and other non-file provider objects retain their native properties and pipeline behavior. Addresses [#1063](https://github.com/Kuddev/nebula/issues/1063).
- Fixed splits falling back to the engine default shell when an imported terminal profile is configured as the default. Consecutive splits preserve the profile executable and arguments. Addresses [#1074](https://github.com/Kuddev/nebula/issues/1074).
- Fixed SSH direct login hanging when a gateway accepts a PTY but executes the startup probe through pipes on the target host. Pebrel opens the interactive shell when the target has no terminal. Verified with JumpServer/KoKo 4.10.19. Addresses [#1078](https://github.com/Kuddev/nebula/issues/1078).
- Fixed Windows tray registration after Explorer recreates the taskbar. Addresses [#980](https://github.com/Kuddev/nebula/issues/980).
- Fixed newly installed Windows sessions inheriting the installer's Redirection Guard and rejecting ordinary-user junctions or symbolic links. Addresses [#551](https://github.com/Kuddev/nebula/issues/551).
- Fixed native identity discovery rejecting an owned Codex TUI user session marked as `source=vscode`. The separate shared-daemon hook delivery reports remain under investigation. Addresses [#633](https://github.com/Kuddev/nebula/issues/633).
- Fixed restoring Claude Code sessions with the permission mode reported by their hooks, including bypass mode. Addresses [#1108](https://github.com/Kuddev/nebula/issues/1108).
- Fixed `--hold` closing a terminal after its command exits; the option also preserves the configured startup directory. Addresses [#1098](https://github.com/Kuddev/nebula/issues/1098).
- Fixed PowerShell environment assignments rewriting commands and expressions as literal strings. Addresses [#1092](https://github.com/Kuddev/nebula/issues/1092).
- Fixed elevated Windows workspaces discarding background sessions on close and opening an extra pane when waking a hidden workspace. Addresses [#1082](https://github.com/Kuddev/nebula/issues/1082).
- Fixed the first terminal ignoring the configured startup directory in an isolated elevated launch. Addresses [#1081](https://github.com/Kuddev/nebula/issues/1081).
- Fixed Escape and Ctrl+C after enhanced keyboard requests in local Windows ConPTY sessions; direct SSH and non-Windows terminals retain their negotiated keyboard protocol. Addresses [#1080](https://github.com/Kuddev/nebula/issues/1080).
- Fixed losing the OMP task title after the first reply triggers a message redraw with hooks disabled. Addresses [#1029](https://github.com/Kuddev/nebula/issues/1029).
- Fixed transparent wallpaper blur edges and inconsistent light/dark window backgrounds; selected command and folder rows keep their icons aligned.
- Fixed a delegated prompt remaining in the terminal editor when the agent changed keyboard mode before Enter was sent.
- Fixed delegated Claude Code tasks reporting that no final message was available even when Claude supplied an answer.
- Fixed a reply from a worker’s previous turn being returned for a newly delegated task.
- Fixed WSL worker replies failing to reach the pane that delegated the task.
- Fixed SSH panes retaining the Codex identity after exit when the remote Bash prompt displayed a changing clock. Addresses [#1059](https://github.com/Kuddev/nebula/issues/1059).
- Fixed restoring the previous conversation after `/new` in a standalone Codex client. When the pane holds both threads, Pebrel matches the full thread ID beneath the empty prompt. If it cannot identify the current thread, it offers the Codex picker on restart.

#### Improved

- Improved Windows hook commands to prefer PowerShell 7 from PATH or known installation locations, with Windows PowerShell as fallback; existing owned hook commands remain recognized. Addresses [#1112](https://github.com/Kuddev/nebula/issues/1112).
- Improved light and dark wallpaper composition with a shared window background, bounded cached blur, and a dedicated Settings Mica texture.
- Improved the Settings background by blurring the configured wallpaper behind the sidebar and content and fading it at the top of the window.

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 新增

- 新增外部安装的 DSH 生命周期 Hook 支持，并把完整回答接入现有阅读器。开启 `ai_hooks_dsh=1` 后，由插件调用 `pebrel-hook dsh`，通过标准输入传入 Claude 风格 JSON 载荷。对应 [#1105](https://github.com/Kuddev/nebula/issues/1105)。

#### 修复

- 修复本地 PowerShell 提示符下 Shift+Home、Shift+End 无法选择行内文字的问题。对应 [#1052](https://github.com/Kuddev/nebula/issues/1052)。
- 修复 `ls Env:` 因读取文件时间而报错的问题。环境变量等非文件 provider 对象保留原生属性和管道行为。对应 [#1063](https://github.com/Kuddev/nebula/issues/1063)。
- 修复已将导入终端配置设为默认 Shell，分屏却回退到引擎默认 Shell 的问题。连续分屏保留导入配置的程序和参数。对应 [#1074](https://github.com/Kuddev/nebula/issues/1074)。
- 修复 SSH 网关接受 PTY、却在目标主机通过管道执行启动探测时直连登录卡住的问题。目标端没有终端时改用交互 Shell，已在 JumpServer/KoKo 4.10.19 验证。对应 [#1078](https://github.com/Kuddev/nebula/issues/1078)。
- 修复 Explorer 重建任务栏后 Windows 托盘图标未重新注册的问题。对应 [#980](https://github.com/Kuddev/nebula/issues/980)。
- 修复 Windows 安装后启动的会话继承安装器 Redirection Guard，导致普通用户 junction 或符号链接访问失败的问题。对应 [#551](https://github.com/Kuddev/nebula/issues/551)。
- 修复原生身份探测拒绝已确认归属、但标记为 `source=vscode` 的 Codex TUI 用户会话的问题；共享后台 Hook 投递的独立报告仍在排查。对应 [#633](https://github.com/Kuddev/nebula/issues/633)。
- 修复 Claude Code 恢复时丢失 Hook 已报告权限模式的问题，包括 bypass 模式。对应 [#1108](https://github.com/Kuddev/nebula/issues/1108)。
- 修复 `--hold` 在命令退出后仍关闭终端的问题，并保留配置的启动目录。对应 [#1098](https://github.com/Kuddev/nebula/issues/1098)。
- 修复 PowerShell 环境变量赋值把命令和表达式改写为字面字符串的问题。对应 [#1092](https://github.com/Kuddev/nebula/issues/1092)。
- 修复 Windows 管理员窗口关闭时丢失后台会话，以及唤醒隐藏工作区时额外创建窗格的问题。对应 [#1082](https://github.com/Kuddev/nebula/issues/1082)。
- 修复管理员隔离启动时首个终端忽略配置启动目录的问题。对应 [#1081](https://github.com/Kuddev/nebula/issues/1081)。
- 修复 Windows 本地 ConPTY 会话在增强键盘请求后 Escape、Ctrl+C 失效的问题；直接 SSH 和其他桌面系统继续使用各自协商的键盘协议。对应 [#1080](https://github.com/Kuddev/nebula/issues/1080)。
- 修复关闭 Hook 时 OMP 收到第一条回复后因消息重绘丢失任务标题的问题。对应 [#1029](https://github.com/Kuddev/nebula/issues/1029)。
- 修复壁纸模糊边缘漏底及浅色、深色窗口背景层次不一致的问题，并保持选中命令行与文件夹行的图标对齐。
- 修复 Agent 在接收委派内容后切换键盘模式，导致回车未提交、指令留在输入框的问题。
- 修复 Claude Code 已经给出最终答复，发起委派的窗格却显示没有最终消息的问题。
- 修复新任务刚被委派时，调用方可能收到上一轮答复的问题。
- 修复 WSL 中的 Agent 完成任务后，发起委派的窗格收不到答复的问题。
- 修复远端 Bash 提示符的时钟变化后，退出 Codex 的 SSH 窗格仍显示 Codex 身份的问题。对应 [#1059](https://github.com/Kuddev/nebula/issues/1059)。
- 修复独立运行的 Codex 在 `/new` 后恢复旧对话的问题。窗格同时持有新旧两份记录时，Pebrel 会核对空输入框下方显示的完整对话 ID。无法确认时，重启后可在 Codex 中选择对话。

#### 改进

- 改进 Windows Hook 命令：优先使用 PATH 或常见安装位置中的 PowerShell 7，缺失时回退 Windows PowerShell，并继续识别已有的托管 Hook 命令。对应 [#1112](https://github.com/Kuddev/nebula/issues/1112)。
- 改进浅色和深色壁纸合成，统一整窗背景，复用有界模糊缓存，并为设置页提供独立 Mica 纹理。
- 改进设置页背景。设置壁纸后，侧栏和正文会显示同一张模糊壁纸，顶部平滑渐隐。

### Contributors

<p>
  <a href="https://github.com/Kuddev"><img src="https://avatars.githubusercontent.com/u/292709043?v=4&amp;s=96" width="48" height="48" alt="Kuddev" title="Kuddev" /></a>
  <a href="https://github.com/yjjheizhu"><img src="https://avatars.githubusercontent.com/u/86939240?v=4&amp;s=96" width="48" height="48" alt="yjjheizhu" title="yjjheizhu" /></a>
</p>

- [@Kuddev](https://github.com/Kuddev)
- [@yjjheizhu](https://github.com/yjjheizhu)
- [@Aschenbath](https://github.com/Aschenbath)

## 2.6.1 - 2026-11-20

```text
35e690d01788fc26eb9175c7c3027bfc7834d783bd3ebb9f6fd99dc86dea2628  Pebrel-v2.6.1-android-universal-preview.apk
210ad32e62a4f74f7d9c1ca8dcd47062fa7cd3b4d6df0de1a37f29ab627ec670  Pebrel-v2.6.1-linux-x64-preview.AppImage
ea011973273a954468c74fa793010223d86d1b7243ce874ba25515aa445d2a09  Pebrel-v2.6.1-linux-x64-preview.deb
1190f22c007ded15594476bc62730e7945c6ac05b45386d8de49906e098e5678  Pebrel-v2.6.1-linux-x64-preview.tar.gz
0683b79912c422337128c254ad2a7449cc9bc25fdeb06ee23d7f9b54fa2512c2  Pebrel-v2.6.1-macos-arm64-preview.dmg
eab33a95700630c0660159b0875ab0a7f3fc057c6a967860cf8c94b80400764d  Pebrel-v2.6.1-macos-x64-preview.dmg
9656ae6d6a6ace94aa00032e008610cb3355666916af7ae95b63cbacada66c72  Pebrel-v2.6.1-relay-manual.tar.gz
d1137609b60f9739de791487eef1dd6d09c653d03ca9e52c23a0b5bd5056d75b  Pebrel-v2.6.1-windows-arm64-setup.exe
54be1d08514f2d3fecee8705f1bd12625a2b2c1df20437fb98356bbbcdddfdbf  Pebrel-v2.6.1-windows-arm64.zip
f3812c572f912d419b205eee7bab943b587dcdd94c1eee4f72a3c93b2d3650ef  Pebrel-v2.6.1-windows-x64-setup.exe
55191de815fad98fa72c7db222f20416292d8e499f33e6e2b4def020a5997417  Pebrel-v2.6.1-windows-x64.zip
```

### English

macOS, Linux, and Android downloads are Preview builds.

#### Fixed

- Fixed enabling launch at login on Windows when the user’s Startup folder is missing. Addresses [#1028](https://github.com/Kuddev/pebrel/issues/1028).
- Fixed pasting TIFF screenshots into terminal panes. Addresses [#1016](https://github.com/Kuddev/pebrel/issues/1016).
- Fixed Windows upgrades and uninstalls removing user-edited WSL context menu registry entries.
- Fixed opening a directory in an existing elevated Windows window ignoring the configured default shell profile. Addresses [#1042](https://github.com/Kuddev/pebrel/issues/1042).
- Fixed SSH agent hooks dropping a complete answer that fits the message limit when unrelated tool output makes the event too large.
- Fixed local OMP conversations losing their session on restart. On Windows with PowerShell 7, reopening Pebrel restores the same conversation after a normal close or forced exit. Addresses [#1027](https://github.com/Kuddev/pebrel/issues/1027).
- Fixed terminal tabs on Windows losing their previous output when waking from sleep. Addresses [#992](https://github.com/Kuddev/pebrel/issues/992).
- Fixed Windows ignoring the `esc` alias when configured as the shortcut to minimize the window.
- Fixed Windows upgrades leaving the WSL context menu pointed at the previous installation directory.
- Fixed SFTP browsing after a cached channel closes. SSH image paste now retries a temporary channel refusal once before starting the upload.
- Fixed reopening Pebrel to an idle shell when automatic Codex recovery is enabled and a saved tab has no thread ID. The tab now opens the Codex conversation picker.
- Fixed a close confirmation acting on the wrong tab or split when its position changed while the dialog was open.

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 修复

- 修复 Windows 用户的启动文件夹缺失时无法启用登录自启动的问题。对应 [#1028](https://github.com/Kuddev/pebrel/issues/1028)。
- 修复 TIFF 截图无法粘贴到终端窗格的问题。对应 [#1016](https://github.com/Kuddev/pebrel/issues/1016)。
- 修复 Windows 升级或卸载时误删用户改过的 WSL 右键菜单注册表项的问题。
- 修复在已打开的 Windows 管理员窗口中打开目录时忽略默认 Shell 配置的问题。对应 [#1042](https://github.com/Kuddev/pebrel/issues/1042)。
- 修复 SSH 上的 Agent 因工具输出过长而丢失完整答复的问题。答复本身未超出消息上限时会完整送达。
- 修复本地 OMP 对话在重启后丢失会话的问题。在 Windows 的 PowerShell 7 中，正常关窗或强制退出后重新打开 Pebrel 均可恢复原对话。对应 [#1027](https://github.com/Kuddev/pebrel/issues/1027)。
- 修复 Windows 终端标签休眠唤醒后丢失原有滚动历史的问题。对应 [#992](https://github.com/Kuddev/pebrel/issues/992)。
- 修复 Windows 在配置文件中使用 `esc` 绑定最小化窗口时，按 Esc 键无效的问题。
- 修复 Windows 更改安装目录升级后，WSL 右键菜单仍指向旧目录的问题。
- 修复缓存通道关闭后 SFTP 目录无法浏览的问题。向 SSH 标签粘贴图片时，若服务器临时拒绝打开通道，会在开始上传前重试一次。
- 修复已开启 Codex 自动恢复、但标签缺少对话 ID 时，重开 Pebrel 只看到空闲 Shell 的问题。现在会在原标签打开 Codex 对话选择器。
- 修复关闭确认框打开期间标签或分屏位置变化后，确认操作会关错目标的问题。

### Contributors

<p>
  <a href="https://github.com/Kuddev"><img src="https://avatars.githubusercontent.com/u/292709043?v=4&amp;s=96" width="48" height="48" alt="Kuddev" title="Kuddev" /></a>
  <a href="https://github.com/WilliamWang1721"><img src="https://avatars.githubusercontent.com/u/140129782?v=4&amp;s=96" width="48" height="48" alt="WilliamWang1721" title="WilliamWang1721" /></a>
  <a href="https://github.com/yjjheizhu"><img src="https://avatars.githubusercontent.com/u/86939240?v=4&amp;s=96" width="48" height="48" alt="yjjheizhu" title="yjjheizhu" /></a>
</p>

- [@Kuddev](https://github.com/Kuddev)
- [@WilliamWang1721](https://github.com/WilliamWang1721)
- [@yjjheizhu](https://github.com/yjjheizhu)

## 2.6.0 - 2026-11-19

```text
ddab0834fe11765ab743596574a0e97d5d1f6621601b775102aec33af4393d1c  Pebrel-v2.6.0-android-universal-preview.apk
ff968dc63cc5d0726884c44120cb6010cf84a41b5ee71b379b95b852dceaf4db  Pebrel-v2.6.0-linux-x64-preview.AppImage
4ffe708184416f7e4a25f41c55ec3bba74625b3a7a9fbeba2fc7f2d5e52ca903  Pebrel-v2.6.0-linux-x64-preview.deb
11988446d425471e528b070bb2c9987b800d1b14ca3e90964cdeb38bc9dcf662  Pebrel-v2.6.0-linux-x64-preview.tar.gz
bbf1df83ef12777ed86a88fe890c2cab01f583dfe33d0c55f35fe42914376fa9  Pebrel-v2.6.0-macos-arm64-preview.dmg
6f5ef424aca1047dd358ab442c8499fa104c111ae2684fad76636addc5d85c46  Pebrel-v2.6.0-macos-x64-preview.dmg
988a125c24b719efc230e076929fe24708f4dd8f6ba4dc187b25a731fa679bbe  Pebrel-v2.6.0-relay-manual.tar.gz
728e0c2b16d788adde94ebd096a0d117e84e1125d70c360f4ace6fa28d7e4976  Pebrel-v2.6.0-windows-arm64-setup.exe
256c9ec2f66b57bac0c3e140cd4259987b4c00b005bdec5ab2d2cce2158db12e  Pebrel-v2.6.0-windows-arm64.zip
4d5164a4c37f3df8d0f9753d8ca5a4446936be0343f5a94247d17f22408c507e  Pebrel-v2.6.0-windows-x64-setup.exe
a3ff96b876f508a889119e21dada94a2ff57d07070f065c274f2bbf623139186  Pebrel-v2.6.0-windows-x64.zip
```

### English

macOS, Linux, and Android downloads are Preview builds.

#### Fixed

- Fixed Runtime discovery files on Linux and macOS so that only the owner can read them. Runtime access tokens now use the operating system's secure random source.
- Fixed commands typed with a leading space appearing in Pebrel's command history.
- Fixed command history always saving new entries to disk. Set `command_history_persist=0` in `pebrel_settings.txt` and restart to keep new entries only in memory.
- Fixed command history records being lost when multiple Pebrel instances save at the same time.
- Fixed SSH fallback applying a later jump host even when an earlier `ProxyCommand none` disables the proxy.
- Fixed redundant shell discovery at startup and when opening a pane. A cached shell is checked before launch.
- Fixed the updater selecting an empty installer upload. It now uses a usable matching package when available.
- Fixed mouse-wheel coordinates appearing at the Bash prompt after a foreground program is killed.
- Fixed the Agent session index ignoring `PEBREL_CONFIG_DIR`. Each profile now saves and reads its own hook session index.
- Fixed Git worktree creation and cleanup for repositories whose directory names end with a space or newline.

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 修复

- 修复 Linux 和 macOS 的 Runtime 发现文件权限，仅允许文件所有者读取。Runtime 访问令牌改用系统的安全随机源生成。
- 修复以空格开头的命令被写入 Pebrel 命令历史的问题。
- 修复命令历史总是将新记录写入磁盘的问题。在 `pebrel_settings.txt` 中设置 `command_history_persist=0` 并重启，新记录仅保留在内存中。
- 修复多个 Pebrel 实例同时保存命令历史时记录丢失的问题。
- 修复 SSH 回退解析在前面的 `ProxyCommand none` 已关闭代理时，仍套用后续跳板机的问题。
- 修复启动和打开窗格时重复扫描 Shell 的问题。启动前会检查缓存中的 Shell 是否仍可用。
- 修复更新器误选空安装包的问题。有可用的匹配安装包时，会选用可用包。
- 修复 Bash 前台程序被强制结束后，滚动滚轮会向提示符输入鼠标坐标的问题。
- 修复 Agent 会话索引忽略 `PEBREL_CONFIG_DIR` 的问题。各配置目录分别保存和读取自己的 Hook 会话索引。
- 修复仓库目录名以空格或换行结尾时，Git 工作树无法创建和清理的问题。

### Contributors

<p>
  <a href="https://github.com/Kuddev"><img src="https://avatars.githubusercontent.com/u/292709043?v=4&amp;s=96" width="48" height="48" alt="Kuddev" title="Kuddev" /></a>
  <a href="https://github.com/drchiodo"><img src="https://avatars.githubusercontent.com/u/30090207?v=4&amp;s=96" width="48" height="48" alt="drchiodo" title="drchiodo" /></a>
  <a href="https://github.com/not-exist"><img src="https://avatars.githubusercontent.com/u/121529946?v=4&amp;s=96" width="48" height="48" alt="not-exist" title="not-exist" /></a>
</p>

- [@Kuddev](https://github.com/Kuddev)
- [@drchiodo](https://github.com/drchiodo)
- [@not-exist](https://github.com/not-exist)

## 2.5.9 - 2026-11-16

```text
ceb9ee8f469e0c3a0114ddad6d3430d580482b9939fbbca87d4d61860d0a2370  Pebrel-v2.5.9-android-universal-preview.apk
dd72086b7af9aa9998e912f87d0faf593c800a2e9fbe5b40fec26d9e51a5e0eb  Pebrel-v2.5.9-linux-x64-preview.AppImage
4f7c5fd6d4873f89565f51431f2bc432676ac3d0351438716a98770d6ed5cac1  Pebrel-v2.5.9-linux-x64-preview.deb
ce14c50b9033e917ac2e4c829ba46e9eddb1a7db195cdefa48cdd9a8b9c25085  Pebrel-v2.5.9-linux-x64-preview.tar.gz
8c4a72156f5aad2682c8cfb21964d1393be36d9aa29ac5ecb150b3560e68d56f  Pebrel-v2.5.9-macos-arm64-preview.dmg
ca6221af6e2866359d5849a03198d270fc96de7ca78ba757f5d97291716d6967  Pebrel-v2.5.9-macos-x64-preview.dmg
b2ec02fe16a917082e4ff8e8951af81c17c98bc4c64b315c1a0ed58663584658  Pebrel-v2.5.9-relay-manual.tar.gz
72824426933ad1e8f8628f663e65a09a78e514823eef938848faf958e16075ca  Pebrel-v2.5.9-windows-arm64-setup.exe
d83c8e904cadb72f6c9fdd86f4008722c890422232dcb179776abbdb047562d8  Pebrel-v2.5.9-windows-arm64.zip
2907bd6b11cdf427b90573dce128b5fa7fbe82d9776def4ba673cedd552a3da9  Pebrel-v2.5.9-windows-x64-setup.exe
140514042062641feb09484cf00f5e9fcc6344b84d949ca2e67fbb8025926cd5  Pebrel-v2.5.9-windows-x64.zip
```

### English

macOS, Linux, and Android downloads are Preview builds.

#### Added

- Added an option to keep the local directory or SSH host in tab titles. The current AI task remains visible on hover.
- Added the option to delete selected files, symbolic links, or empty folders from the SFTP file drawer after confirmation.
- Added manual sleep and optional automatic sleep for idle local tabs. Waking a tab starts a fresh shell in its previous directory and restores recent terminal output.

#### Fixed

- Fixed macOS agent hook connections closing before a delayed message arrived.
- Fixed tab groups filling the entire row on hover. The title and guide line now highlight.
- Fixed low contrast in the Linux Settings navigation when the window background is translucent.
- Fixed image paste staying blocked after a Linux pane reached its 32-image quota and the earlier work had finished.
- Fixed the About page showing Windows on other desktop platforms.
- Fixed wrapped formulas losing alignment when partly scrolled out of view and the terminal still has their source lines. Columns stay in place, and gaps no longer activate nearby links.
- Fixed local file links broken by UTF-8 truncation when the original path can be recovered from the link.
- Fixed terminal stalls when saving directory history. Recent directories remain available in memory if the history file cannot be locked.
- Fixed Antigravity subagents taking over the foreground session or marking its turn complete.
- Fixed wide terminal glyphs overlapping the next cell.

#### Improved

- Improved desktop text rendering with grayscale antialiasing by default. Use `pebrel.luau` to choose system or subpixel antialiasing. Subpixel mode requires an opaque window and platform support.

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 新增

- 新增标签标题选项，可保留本地目录名或 SSH 主机名。悬停标签仍可查看当前 AI 任务。
- 新增 SFTP 文件抽屉的删除操作，确认后可删除所选文件、符号链接和空目录。
- 新增空闲本地标签的手动休眠和可选的自动休眠。唤醒时在原目录启动新的 Shell，并恢复近期终端输出。

#### 修复

- 修复 macOS 上助手 Hook 连接在延迟消息到达前就被关闭的问题。
- 修复鼠标悬停时标签分组整行被填色的问题，现在只高亮标题和引导线。
- 修复 Linux 窗口背景半透明时设置导航文字对比度过低的问题。
- 修复 Linux 同一窗格粘贴 32 张图片后，即使之前的任务已结束也无法继续粘贴的问题。
- 修复其他桌面平台的关于页误显示 Windows 的问题。
- 修复终端仍保留公式源行时，换行公式部分滚出视区后的错位。固定列保持原位，点击空白不会误开邻近链接。
- 修复因 UTF-8 截断而失效的本地文件链接，可在路径能够从链接中恢复时打开原文件。
- 修复保存目录历史时终端卡顿的问题。无法锁定历史文件时，仍可使用内存中的近期目录。
- 修复 Antigravity 子会话接管前台会话或将前台任务误标为完成的问题。
- 修复终端宽字形覆盖相邻单元格的问题。

#### 改进

- 改进桌面文字的抗锯齿，默认使用灰度模式，可在 `pebrel.luau` 中选择系统或子像素模式。子像素模式需要平台支持，且窗口须为不透明。

### Contributors

<p>
  <a href="https://github.com/Kuddev"><img src="https://avatars.githubusercontent.com/u/292709043?v=4&amp;s=96" width="48" height="48" alt="Kuddev" title="Kuddev" /></a>
  <a href="https://github.com/whitoud"><img src="https://avatars.githubusercontent.com/u/54259693?v=4&amp;s=96" width="48" height="48" alt="whitoud" title="whitoud" /></a>
  <a href="https://github.com/Cec1c"><img src="https://avatars.githubusercontent.com/u/170788854?v=4&amp;s=96" width="48" height="48" alt="Cec1c" title="Cec1c" /></a>
  <a href="https://github.com/not-exist"><img src="https://avatars.githubusercontent.com/u/121529946?v=4&amp;s=96" width="48" height="48" alt="not-exist" title="not-exist" /></a>
  <a href="https://github.com/onlynet"><img src="https://avatars.githubusercontent.com/u/21923781?v=4&amp;s=96" width="48" height="48" alt="onlynet" title="onlynet" /></a>
  <a href="https://github.com/Sakyvo"><img src="https://avatars.githubusercontent.com/u/169263722?v=4&amp;s=96" width="48" height="48" alt="Sakyvo" title="Sakyvo" /></a>
</p>

- [@Kuddev](https://github.com/Kuddev)
- [@whitoud](https://github.com/whitoud)
- [@Cec1c](https://github.com/Cec1c)
- [@not-exist](https://github.com/not-exist)
- [@onlynet](https://github.com/onlynet)
- [@Sakyvo](https://github.com/Sakyvo)

## 2.5.8 - 2026-11-14

```text
547389aa667e09dd2bca05ce28f775f2094feb9c26710d772b477934a4460603  Pebrel-v2.5.8-android-universal-preview.apk
ef562584dc6d305d7eddbbcede98c9d1e93819e3f7a4e7495640ba60b371f039  Pebrel-v2.5.8-linux-x64-preview.AppImage
ea2f40da780daa1e2163a7b1c70953c166ddfff7873a5b5de0a6e564cb808c32  Pebrel-v2.5.8-linux-x64-preview.deb
9cea897873640953a4617369433ffcd839bd633109cdc23da8f7cea6a3f40c33  Pebrel-v2.5.8-linux-x64-preview.tar.gz
43e386f17c7cf5b56af478ea0bd93491ac3d5c77482c92636d1456f8385932f2  Pebrel-v2.5.8-macos-arm64-preview.dmg
b1f5b4aa3b7d23b54969c5f499b9a2850a4f2fd5f6a328b3ae04b21f927ce5d8  Pebrel-v2.5.8-macos-x64-preview.dmg
4e0f22a190012fe3c13b7bde1d03890a977f2f68d21f5ad6c39724bb0ba63cb8  Pebrel-v2.5.8-relay-manual.tar.gz
be8227525e65a8e7b9fc7115972970cff8cce4fe64796f1a50b003e9608efa30  Pebrel-v2.5.8-windows-arm64-setup.exe
babff4e96dfff7ccbc2021b2e49464574ed046d72c878f6ff75acd34ce2d6e30  Pebrel-v2.5.8-windows-arm64.zip
20f67a7d3e51504228903bd74d24a52dc6079dfd72631788fae8f55f6742eb16  Pebrel-v2.5.8-windows-x64-setup.exe
6df0f0203357de4403d013c802446326f0938bc29d575fc869d295b1c7ff806e  Pebrel-v2.5.8-windows-x64.zip
```

### English

macOS, Linux, and Android downloads are Preview builds.

#### Added

- Added renaming for saved command groups. Addresses [#660](https://github.com/Kuddev/nebula/issues/660).
- Added an Android conversation view for supported agents in SSH terminals, with sent messages, agent status, and edited files in the timeline.
- Added editable Android shortcuts and grouped the fields in the SSH connection form.

#### Fixed

- Fixed vertical dragging in the tab sidebar so tabs can be reordered again.
- Fixed uneven sizes and alignment of shell and host icons in tab rows and pickers.
- Fixed split tabs showing a generic icon instead of the focused shell's icon.
- Fixed the sidebar activity indicator so it shares the close button's center.
- Fixed SFTP refresh and parent navigation when the current directory has been deleted. Addresses [#974](https://github.com/Kuddev/nebula/issues/974).
- Fixed Android SSH tabs dropping after a network change or when the device goes to sleep.
- Fixed the white plate behind the Android launcher icon on launchers that support adaptive icons.
- Fixed automatic Android host icons overwriting role icons such as Docker or server.
- Fixed Android SFTP uploads rejecting batches when the JSON encoder escapes Base64 characters.
- Fixed built-in command palette labels displaying Chinese when English is selected.
- Fixed repeated disk writes during frequent agent events when the session details have not changed.

#### Improved

- Improved Android SFTP uploads by preparing the next batch while the current batch is sent.

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 新增

- 新增已保存命令分组的重命名。对应 [#660](https://github.com/Kuddev/nebula/issues/660)。
- 新增 Android SSH 终端内受支持助手的对话视图，时间线可显示已发送消息、助手状态和改动文件。
- 新增 Android 自定义快捷键编辑，并将 SSH 连接表单按用途分组。

#### 修复

- 修复侧栏标签不能上下拖动排序的问题。
- 修复标签行和选择器中 Shell 与主机图标大小不一、对齐不齐的问题。
- 修复分屏标签只显示通用图标的问题，现在显示聚焦窗格的 Shell 图标。
- 修复侧栏运行状态图标偏移的问题，使它与关闭按钮共用同一中心。
- 修复 SFTP 当前目录被删除后，刷新和返回上一级失效的问题。对应 [#974](https://github.com/Kuddev/nebula/issues/974)。
- 修复 Android 在切换网络或设备休眠时 SSH 标签页掉线的问题。
- 修复支持自适应图标的 Android 启动器给应用图标加白底的问题。
- 修复 Android 自动识别主机系统图标时覆盖 Docker、服务器等用途图标的问题。
- 修复 Android 对 Base64 字符进行 JSON 转义时，SFTP 上传批次被拒绝的问题。
- 修复选用英文时，命令面板的内置命令仍显示中文的问题。
- 修复助手频繁报告状态、但会话信息未变时反复写盘的问题。

#### 改进

- 改进 Android SFTP 上传，在传输当前批次时准备下一批数据。

### Contributors

<p>
  <a href="https://github.com/Kuddev"><img src="https://avatars.githubusercontent.com/u/292709043?v=4&amp;s=96" width="48" height="48" alt="Kuddev" title="Kuddev" /></a>
  <a href="https://github.com/Aschenbath"><img src="https://avatars.githubusercontent.com/u/184111764?v=4&amp;s=96" width="48" height="48" alt="Aschenbath" title="Aschenbath" /></a>
  <a href="https://github.com/Celestial-0"><img src="https://avatars.githubusercontent.com/u/156834902?v=4&amp;s=96" width="48" height="48" alt="Celestial-0" title="Celestial-0" /></a>
  <a href="https://github.com/not-exist"><img src="https://avatars.githubusercontent.com/u/121529946?v=4&amp;s=96" width="48" height="48" alt="not-exist" title="not-exist" /></a>
</p>

- [@Kuddev](https://github.com/Kuddev)
- [@Aschenbath](https://github.com/Aschenbath)
- [@Celestial-0](https://github.com/Celestial-0)
- [@not-exist](https://github.com/not-exist)

## 2.5.7 - 2026-11-13

```text
c1e61e4ed207ccbb6212ccecbffb6a06ebe242e961814a16b2d5ec0c00ab2b74  Pebrel-v2.5.7-linux-x64-preview.AppImage
5e4f836f09a472f22d5ec96467b9227887933367f66810a127465b848728ef66  Pebrel-v2.5.7-linux-x64-preview.deb
19175364d4dadd0e1745af48c87ab5f6c282616033a3b73c8c52a621385bc75c  Pebrel-v2.5.7-linux-x64-preview.tar.gz
b0f3a72f9d702e902b6f6973cfd86534ebf809ab3b512dc056ed17d0f3b3a308  Pebrel-v2.5.7-macos-arm64-preview.dmg
e99de07a91d299ad3982292bdea025b1325ee0d9b50d1fd39b0d40a4e67c9410  Pebrel-v2.5.7-macos-x64-preview.dmg
fc39e94fcc1eed82c33f718ba7349ae012da806e5fd223bfc7197c785e13793f  Pebrel-v2.5.7-windows-x64.zip
f5d6c7684565cda9ec4159592e43a02d96cb10f437a075060c4248f8dde21290  Pebrel-v2.5.7-windows-x64-setup.exe
9bb812a6a8c8cc0f68449810281a317d8a3fc3711a13d77f62a9d5f578fa81ed  Pebrel-v2.5.7-windows-arm64.zip
31937d63d192cad33d7a343ccabcf165d6c3d42fd2b32b95e0bc9e4771db72ed  Pebrel-v2.5.7-windows-arm64-setup.exe
6343c1e52d09dfcbd3f9293c053bf20e5bd068b8cec812ec9d10a23ca89a3fb7  Pebrel-v2.5.7-android-universal-preview.apk
5f2f9917b13ed4a5477d099a0ac7bbfcb133742613a7f4e0be6ecf58fb4b944c  Pebrel-v2.5.7-relay-manual.tar.gz
```

### English

macOS, Linux, and Android downloads are Preview builds.

#### Improved

- Improved tab recognition with a fixed icon before each title. Shell and tab type icons fill that spot by default, with activity still shown at the trailing edge. Addresses [#871](https://github.com/Kuddev/nebula/issues/871).

#### Fixed

- Fixed display formulas reverting to source when scrolled partly out of view and their source rows are still retained by the terminal. Addresses [#909](https://github.com/Kuddev/nebula/issues/909).
- Fixed LaTeX underbraces so they span the expression above them.
- Fixed annotated LaTeX arrows so their shafts extend to fit the labels.
- Fixed inline formulas ending at the right edge of a terminal row being rejected because of text on the next line. Addresses [#772](https://github.com/Kuddev/nebula/issues/772).
- Fixed empty command output streams so the stream switcher stays visible and copying leaves the clipboard intact. Addresses [#900](https://github.com/Kuddev/nebula/issues/900).
- Fixed directional pane shortcuts skipping the nearest pane when exiting zoom.
- Fixed shared Codex backends on Linux assigning a conversation to the wrong terminal pane. Addresses [#633](https://github.com/Kuddev/nebula/issues/633).
- Fixed Windows portable copies downloading a setup executable they cannot use. The update dialog offers the matching ZIP instead. Addresses [#533](https://github.com/Kuddev/nebula/issues/533).
- Fixed Android SSH reconnection opening a new workspace when the previous one has stopped. A running workspace still reconnects to the same shell. Addresses [#794](https://github.com/Kuddev/nebula/issues/794).
- Fixed the background color of opaque Sixel images when reverse video is active.

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 改进

- 改进标签识别：标题前默认显示 Shell 或标签类型图标，占位宽度固定，运行状态仍在右侧。对应 [#871](https://github.com/Kuddev/nebula/issues/871)。

#### 修复

- 修复块级公式部分滚出屏幕后退回源码的问题。终端仍保留公式源行时，会继续显示可见部分。对应 [#909](https://github.com/Kuddev/nebula/issues/909)。
- 修复 LaTeX 下括号过短的问题，使它覆盖上方表达式。
- 修复带标注的 LaTeX 箭头过短的问题，使箭杆按标注宽度伸展。
- 修复行内公式刚好在终端行末闭合时，被下一行文字误判而不渲染的问题。对应 [#772](https://github.com/Kuddev/nebula/issues/772)。
- 修复切到空命令输出流时视图消失的问题。仍可切回其他输出流，复制空流不会覆盖剪贴板。对应 [#900](https://github.com/Kuddev/nebula/issues/900)。
- 修复退出分屏放大时，方向快捷键跳过相邻窗格的问题。
- 修复 Linux 上共享 Codex 后台将对话关联到错误窗格的问题。对应 [#633](https://github.com/Kuddev/nebula/issues/633)。
- 修复 Windows 便携版误下无法使用的安装程序的问题。更新弹窗会提供对应架构的 ZIP。对应 [#533](https://github.com/Kuddev/nebula/issues/533)。
- 修复 Android SSH 重连时，原工作区停止后另起工作区的问题。仍在运行的工作区可重连到原 Shell。对应 [#794](https://github.com/Kuddev/nebula/issues/794)。
- 修复反色模式下不透明 Sixel 图像的背景颜色错误。

### Contributors

<p>
  <a href="https://github.com/Kuddev"><img src="https://avatars.githubusercontent.com/u/292709043?v=4&amp;s=96" width="48" height="48" alt="Kuddev" title="Kuddev" /></a>
</p>

- [@Kuddev](https://github.com/Kuddev)

## 2.5.6 - 2026-11-13

```text
fc48b87619bee08e4a1f6af266bb69d968276ed5fbf0043df4001bd12e7201ce  Pebrel-v2.5.6-android-universal-preview.apk
dcce7fdab70119d7b1216089a0370b02501f47f04c9911dbd001beae503ee80b  Pebrel-v2.5.6-linux-x64-preview.AppImage
dc27eee18ae3771e816c58cb344156509452598036a0d83acef42a2cbbadf3d2  Pebrel-v2.5.6-linux-x64-preview.deb
072ae0467dba53f2c32b6ee1985e2a535b0431ba675429a24e2beac009e28533  Pebrel-v2.5.6-linux-x64-preview.tar.gz
c969278251b0bb0d80b885fb3e4c68220b34119a9ba58ffa5f99adf3ae309ed5  Pebrel-v2.5.6-macos-arm64-preview.dmg
dfc2b0d667333732c8780616892f0c0c769d1b877df22cc78c300a646951b7b3  Pebrel-v2.5.6-macos-x64-preview.dmg
13fc7f9cef7997f7f9161c55d81b5993f635f68178ccc1adcf7ff6177ec96126  Pebrel-v2.5.6-relay-manual.tar.gz
e6559dd70ea7f8cb65766102da52c31c83f4593ef3a08639faab5620c6794235  Pebrel-v2.5.6-windows-arm64-setup.exe
2d95e4641f9554cb8f8fd3df9ff32c6e72a2199d5a67c8f4242a2d1fdd1efc43  Pebrel-v2.5.6-windows-arm64.zip
8454f8e2c8de64a2b4fb159a8d712cda3f148cb7e14e7c194a1ca76811958d86  Pebrel-v2.5.6-windows-x64-setup.exe
079c6409cd5fcf8bc173deb482e5a916bf99d8aedbd2a4c928babf1e768187cd  Pebrel-v2.5.6-windows-x64.zip
```

### English

macOS, Linux, and Android downloads are Preview builds.

#### Added

- Added Sixel inline images to desktop terminal panes. Programs that emit Sixel can display images in place. Addresses [#214](https://github.com/Kuddev/nebula/issues/214).

#### Fixed

- Fixed terminal cell size queries at startup so graphics tools can receive a reply without writing more output.

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 新增

- 桌面终端新增 Sixel 行内图片支持。程序输出 Sixel 图像时，图片会直接显示在终端里。对应 [#214](https://github.com/Kuddev/nebula/issues/214)。

#### 修复

- 修复终端启动时单元格尺寸查询的回复延后问题。图形工具无需继续输出就能收到尺寸。

### Contributors

<p>
  <a href="https://github.com/JoyElliot"><img src="https://avatars.githubusercontent.com/u/72300219?v=4&amp;s=96" width="48" height="48" alt="JoyElliot" title="JoyElliot" /></a>
</p>

- [@JoyElliot](https://github.com/JoyElliot) ([#827](https://github.com/Kuddev/pebrel/pull/827))

## 2.5.5 - 2026-11-13

```text
a6849bd0ec2e194332ed14ec4e8720a35f283383cce128b8a8d0bc59170ebf74  Pebrel-v2.5.5-android-universal-preview.apk
21e80270202d6e8e383858e481a997e42c0408ffe41f1a6329150ef110efbeec  Pebrel-v2.5.5-linux-x64-preview.AppImage
2a681838080877b8e1ad8d9bb632b67c8de2e9b29174972b257e4d48ae05a84c  Pebrel-v2.5.5-linux-x64-preview.deb
7cd3de5ea8ab7f230126d5ce5637607c77312a2ef8c6fd1a784039da54ec9e69  Pebrel-v2.5.5-linux-x64-preview.tar.gz
9b44d25396ccd2594d2215e1fba25312f831af9d2fc4019763f5750fbd510c55  Pebrel-v2.5.5-macos-arm64-preview.dmg
d0693b28b5856d16ac533a3a896dd903618765c4e28c216bfce139ac2eb889e7  Pebrel-v2.5.5-macos-x64-preview.dmg
9246284ed20415669889d241ba212eaff3a6ab9302f6ab35f4c6d6bb4d5b66d8  Pebrel-v2.5.5-relay-manual.tar.gz
d62f699e457c8a56c302ca186d86ffbe748e8d52b6e4ede601a68a7706e28a41  Pebrel-v2.5.5-windows-arm64-setup.exe
81706559b651169f51bb4b18d52ac0793b4fb64dd0025c96ca52ebd433812a5d  Pebrel-v2.5.5-windows-arm64.zip
af448fb366500475e0fc95ca4e78953cdf4efebde54fbe96d447d54017a4b9cc  Pebrel-v2.5.5-windows-x64-setup.exe
4edcde3b246c848004bd4dba9eb60b8c1b857697846e4fbda5e3c1987545dcec  Pebrel-v2.5.5-windows-x64.zip
```

### English

macOS, Linux, and Android downloads are Preview builds.

#### Fixed

- Fixed zsh click positioning after pressing Left, Right, or Option+Left/Right. Addresses [#963](https://github.com/Kuddev/nebula/issues/963).
- Fixed a crash when a Markdown or terminal formula contains an unsupported Unicode control symbol. The original formula text stays visible. Addresses [#911](https://github.com/Kuddev/nebula/issues/911).

#### Improved

- Improved how quickly agent activity updates on Linux and macOS by waking the listener as soon as a connection arrives.

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 修复

- 修复 zsh 中按左右方向键或 Option+左右方向键后，鼠标点击无法定位光标的问题。对应 [#963](https://github.com/Kuddev/nebula/issues/963)。
- 修复 Markdown 和终端公式遇到不支持的 Unicode 控制符号时的崩溃，保留公式原文。对应 [#911](https://github.com/Kuddev/nebula/issues/911)。

#### 改进

- 改进 Linux 和 macOS 的 Agent 状态更新速度，连接到达时立即唤醒监听线程。

### Contributors

<p>
  <a href="https://github.com/not-exist"><img src="https://avatars.githubusercontent.com/u/121529946?v=4&amp;s=96" width="48" height="48" alt="not-exist" title="not-exist" /></a>
</p>

- [@not-exist](https://github.com/not-exist) ([#915](https://github.com/Kuddev/pebrel/pull/915))

## 2.5.4 - 2026-11-13

```text
4b869df3194fd0e4a1ead1eaad79833674d88419841859b4c133cfaf82436655  Pebrel-v2.5.4-android-universal-preview.apk
46acb47b5fd2a9c2acdd01230a84de1ee7430e08e1dfb8a5be8438a65bd92b37  Pebrel-v2.5.4-linux-x64-preview.AppImage
29be33b4aabe4320502d72dba95f8664df2e118f5f122905200fb36acd3f6604  Pebrel-v2.5.4-linux-x64-preview.deb
f5ba273f9ed89aaa1e8ed296aaf1df1a997eeb472bb1bc1ba42d36fd9476a6d0  Pebrel-v2.5.4-linux-x64-preview.tar.gz
16cc518428122ef8a6207e51e7146b2ba14ac5b9e8df8864d1318f9b7c9d54e3  Pebrel-v2.5.4-macos-arm64-preview.dmg
73b91d408ae32bea974e4a768f1231cbe18ba0b5afa3ea8a93ff868f34daf27d  Pebrel-v2.5.4-macos-x64-preview.dmg
c0657bdf231774732e523fd63c28beb87e35afc0beb0763cb4efa578e73fb07c  Pebrel-v2.5.4-relay-manual.tar.gz
98330460a78ff3366bdc279dbde280c409e6c5b5d40157513c519bc764f920b1  Pebrel-v2.5.4-windows-arm64-setup.exe
9ad323aafedf387c9c397ec5a8cb916ce90573b4833783151651f47e565905ae  Pebrel-v2.5.4-windows-arm64.zip
b1e33bf7d2a51d4d471eab25725574345d30cca0ba7a685b72a7900f324a5297  Pebrel-v2.5.4-windows-x64-setup.exe
39153a6b8587ae8bed34455cc146317df9b58e4e1d868fb230177ce4cd7ce39a  Pebrel-v2.5.4-windows-x64.zip
```

### English

macOS, Linux, and Android downloads are Preview builds.

#### Added

- Added expandable settings subgroups for Appearance, Terminal, and Interaction.
- Added a sidebar tab menu for grouping by project or shell, choosing an order, and adding dividers. Click a group heading to collapse or expand it.
- Added indentation guides and Git status badges to the file tree.
- Added automatic SSH host icons. The tab updates when the system is identified, and the last recognized icon is reused on reconnect.

#### Fixed

- Fixed the terminal title in sidebar mode to center between the sidebar and the right toolbar.
- Fixed SFTP folder icons that were hard to see in some themes.
- Fixed the SFTP drop preview disappearing while files are dragged over a destination folder.
- Fixed the font picker so the list leaves its search field visible.
- Fixed sidebar tab spacing, with readable titles, larger close buttons, and shell or SSH labels aligned at the right edge.
- Fixed split indicators to highlight the focused pane and keep the thumbnail near the title.
- Fixed split dividers to follow the pointer while resizing. Panes move with the pointer and slide into place when dragged by their header grips.
- Fixed community theme switching so a color-only theme clears the old wallpaper and a theme with a wallpaper applies its own.
- Fixed the first desktop session staying unavailable to the phone until a manual snapshot request. Addresses [#960](https://github.com/Kuddev/nebula/issues/960).
- Fixed the sidebar getting stuck partway through collapse when reduced motion is enabled.
- Fixed Option+Left/Right word movement in zsh's Emacs keymap on macOS while preserving custom bindings. Addresses [#963](https://github.com/Kuddev/nebula/issues/963).

#### Improved

- Improved settings navigation in short windows by scrolling the category list between the fixed search and restore controls.
- Improved tab menus with consistent spacing and clear keyboard selection, and removed the move entries while keeping their shortcuts.
- Improved community theme previews so an installed theme can be previewed by clicking its card.
- Improved the fit of settings options with more compact segmented controls and drop-downs.
- Improved tab text contrast so titles and shell labels are easier to distinguish.
- Improved saved command actions by using the terminal icon for both run and insert.
- Improved both sidebar toggles with matching filled and outline icons for open and closed states.
- Improved icon clarity with vector shell and broadcast artwork and aligned SSH host icons.
- Improved the confirmation for closing a window with a running process by highlighting the process and showing the keyboard shortcuts.
- Improved the Plugins empty state with a folder install button and a separate refresh action.
- Improved Backup and restore with compact storage and encryption cards and direct access to local archives.
- Improved Windows 10 22H2 compatibility by using the system console host when opening Windows PowerShell 5.1 directly in automatic mode. Addresses [#958](https://github.com/Kuddev/nebula/issues/958).

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 新增

- 新增外观、终端和交互设置的可展开子分组。
- 新增侧栏标签分组菜单，可按项目或 Shell 分组、调整顺序和插入分隔线。点击分组标题即可折叠或展开。
- 新增文件树缩进引导线和 Git 状态标记。
- 新增 SSH 主机自动图标。识别成功后刷新当前标签，下次连接先用上次识别到的图标。

#### 修复

- 修复侧栏模式下终端标题的位置，使其在侧栏和右侧工具栏之间居中。
- 修复部分主题下 SFTP 文件夹图标难以看清的问题。
- 修复将文件拖到 SFTP 目标文件夹上时，拖放预览消失的问题。
- 修复字体选择器打开后列表遮挡搜索框的问题。
- 修复侧栏标签的排布：标题更易读、关闭按钮更大，Shell 和 SSH 短标靠右对齐。
- 修复分屏缩略图的位置，使它靠近标题并突出当前分屏。
- 修复分屏分隔线拖动时不跟手的问题。拖动分屏手柄时，分屏跟随指针移动并滑入目标位置。
- 修复切换社区主题时的壁纸处理：纯配色主题清除旧壁纸，自带壁纸的主题应用自己的壁纸。
- 修复手机连接后要等桌面手动请求快照才能看到首个会话的问题。对应 [#960](https://github.com/Kuddev/nebula/issues/960)。
- 修复开启减少动态效果时，侧栏收起到一半卡住的问题。
- 修复 macOS 上 zsh 的 Emacs 键位，使 Option+左右方向键按词移动，保留自定义绑定。对应 [#963](https://github.com/Kuddev/nebula/issues/963)。

#### 改进

- 改进矮窗口的设置导航，分类列表可滚动，搜索和恢复默认控件保持可用。
- 改进标签菜单的间距和键盘选择提示，移除右键菜单里的移动项，保留移动快捷键。
- 改进社区主题预览，点击已安装主题的卡片即可预览。
- 改进设置选项，降低分段控件和下拉框的高度。
- 改进标签文字对比度，使标题和 Shell 短标更易区分。
- 改进保存命令的图标，运行与插入都使用方框终端图标。
- 改进两侧栏的折叠按钮：展开实心，收起空心。
- 改进图标清晰度，使用矢量 Shell 和广播图标，并对齐 SSH 主机图标。
- 改进关闭窗口确认，突出正在运行的进程，并显示取消和强制关闭的快捷键。
- 改进插件空状态，提供居中的安装入口和单独的刷新按钮。
- 改进备份与恢复页面，使用紧凑的存储和加密卡片，支持直接访问本地备份。
- 改进 Windows 10 22H2 的兼容性：自动模式下直接打开 Windows PowerShell 5.1 时使用系统控制台宿主。对应 [#958](https://github.com/Kuddev/nebula/issues/958)。

## 2.5.3 - 2026-11-12

```text
b14c7ffc852a656862ab54a80b315ccc6a4d7baf71327e7863062d056671351e  Pebrel-v2.5.3-android-universal-preview.apk
e1fb700aa7e151d32f3b00006a611e811b324b38ee4bf6f74e26398746d8dde3  Pebrel-v2.5.3-linux-x64-preview.AppImage
5866f2ff9226bdc9b41d2a7f7325933a95fc04797697c5c5dfd33f46656e0e49  Pebrel-v2.5.3-linux-x64-preview.deb
7971ee243fae32116e55bc271b8983ff00d1e2dfb37e9f363a589b513a0fdac7  Pebrel-v2.5.3-linux-x64-preview.tar.gz
17945e8a8e89e05a772bb3a3ee24b4517fcd1c98fbd0a9178140d6f29ffdaa94  Pebrel-v2.5.3-macos-arm64-preview.dmg
f229fed4b858016281f8afa430bbe229586f07449d6d945767949238554d3e8e  Pebrel-v2.5.3-macos-x64-preview.dmg
8fb996c6f94b8a76ac2ddcc5b47099895859a6d945cdce210cb9066298adb77e  Pebrel-v2.5.3-relay-manual.tar.gz
3f137b66f9a8c293ac0a352a6bf094571d525bb069b64ab813fe82d267efe0b5  Pebrel-v2.5.3-windows-arm64-setup.exe
a0eebce5bfd82b4e6832c5e6b235c1f6e3aa568143587718dbc9b4a7c0d9d91e  Pebrel-v2.5.3-windows-arm64.zip
33d89e8ca4952caacee33962e85f042a48f634dab99024d9872fb58471c86321  Pebrel-v2.5.3-windows-x64-setup.exe
c6d7faf53defa32fc43e596d5b8a34963ef6241e95d858762bea450d5f127141  Pebrel-v2.5.3-windows-x64.zip
```

### English

macOS, Linux, and Android downloads are Preview builds.

#### Added

- Added an option to keep existing PowerShell commands and aliases for `ls`, `ll`, and `dir` on Windows. Set `builtin_ls=0` in `pebrel_settings.txt` and open a new PowerShell tab. Addresses [#549](https://github.com/Kuddev/nebula/issues/549).

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 新增

- 新增选项，在 Windows 上保留 PowerShell 中已有的 `ls`、`ll` 和 `dir` 命令及别名。在 `pebrel_settings.txt` 中设置 `builtin_ls=0`，再打开新的 PowerShell 标签页。对应 [#549](https://github.com/Kuddev/nebula/issues/549)。

### Contributors

<p>
  <a href="https://github.com/WilliamWang1721"><img src="https://avatars.githubusercontent.com/u/140129782?v=4&amp;s=96" width="48" height="48" alt="WilliamWang1721" title="WilliamWang1721" /></a>
</p>

Thanks to [WilliamWang1721](https://github.com/WilliamWang1721).

感谢 [WilliamWang1721](https://github.com/WilliamWang1721)。

## 2.5.2 - 2026-11-12

```text
808228d261b4bcf5026a207a177abe3e0cf72de145b4dc1c5b07d391749869d8  Pebrel-v2.5.2-android-universal-preview.apk
b692309420b5d568aecad81ed466d6b5005143d0ac9c89544c9f6d93d3da58ed  Pebrel-v2.5.2-linux-x64-preview.AppImage
be1a5143eaf2e600a6f12fa722d09ce82370ad88aa2a315aaac0195eaf705655  Pebrel-v2.5.2-linux-x64-preview.deb
3fa0a5d82f00c5383d780398837e72d8f763589df220ec5f603e85ecf4a6ab3c  Pebrel-v2.5.2-linux-x64-preview.tar.gz
f38b96fa53f9ef2fb412114d43d8f23d5328dc0f2b8f67a9c8964b8d3f04f938  Pebrel-v2.5.2-macos-arm64-preview.dmg
2dd280700fce518609e21844478ea5525437e9194ce46394998afc8748307f2e  Pebrel-v2.5.2-macos-x64-preview.dmg
6e17d68151b2a42bf03a6ae3bcaed892f07fa04af68d85dc6ea65747917a4dd1  Pebrel-v2.5.2-relay-manual.tar.gz
5dd5d1318cb0d4b1e2aaf3f434d27ed1e25b801232c2b3d3c56c75437a5a50f6  Pebrel-v2.5.2-windows-arm64-setup.exe
2b1e862006fa1585c4becd17c8de121bd08c89db4419adb075ae5abc99f4abec  Pebrel-v2.5.2-windows-arm64.zip
d9d4f3116d2d006709f442d9d85eea018dcfcb5b093edf887184b8002dc36baf  Pebrel-v2.5.2-windows-x64-setup.exe
db1f3091bd9d21d717251999bd0992575966bbdd5901a79b191788527d60dc12  Pebrel-v2.5.2-windows-x64.zip
```

### English

macOS, Linux, and Android downloads are Preview builds.

#### Improved

- Improved file and folder completion in large directories so suggestions appear sooner. ([#914](https://github.com/Kuddev/pebrel/pull/914))

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 改进

- 改进大目录中的文件和文件夹补全，减少等待建议的时间。 ([#914](https://github.com/Kuddev/pebrel/pull/914))

### Contributors

<p>
  <a href="https://github.com/not-exist"><img src="https://avatars.githubusercontent.com/u/121529946?v=4&amp;s=96" width="48" height="48" alt="not-exist" title="not-exist" /></a>
</p>

Thanks to [not-exist](https://github.com/not-exist).

感谢 [not-exist](https://github.com/not-exist)。

## 2.5.1 - 2026-11-12

```text
f2408729588ff766c2f3fd18775a46754b63ae93cc07ce1ec999a442f1d1226a  Pebrel-v2.5.1-android-universal-preview.apk
bb7e2437d209f0b7fe0e1a44ec7ade4f358e59760511c1f99501ce832d807c0d  Pebrel-v2.5.1-linux-x64-preview.AppImage
32f5af60360b247103bf7b28aaabcdfec27e244023d22066cb3a4c28ff960252  Pebrel-v2.5.1-linux-x64-preview.deb
0582bfe7d1ccda7d8adf49f87285e9a1094804bbc19a88e9010bf6339c214891  Pebrel-v2.5.1-linux-x64-preview.tar.gz
250d4ce30842696d88bb06bd2ebad8ec227245f1cc7b04698133f7de12c0f4c2  Pebrel-v2.5.1-macos-arm64-preview.dmg
0b2b50cd7a4eac12653e062ccc23bc0d494734302d7d9efa8e852113a20afb8f  Pebrel-v2.5.1-macos-x64-preview.dmg
6ce94a3eba4fa3b92cf5d587fc6ba07d12dc1ee9279b3882c512657dc0a72ee6  Pebrel-v2.5.1-relay-manual.tar.gz
446af533d29e4fcdf7111b73ac9265cc4c20f5abab6a252f62d9da6183d3657b  Pebrel-v2.5.1-windows-arm64-setup.exe
7311ed7c46bf0d160d11794a7f71927515c33680a80464256ef45f7bc04e577b  Pebrel-v2.5.1-windows-arm64.zip
2a0b209e3f63942fe1f60ebf9b2e5d7be7ec87b63b2fc147b370b650d207a51f  Pebrel-v2.5.1-windows-x64-setup.exe
aeabe89f422c6b23ce10b79d873dc42386699fb921cba7f653f00094b1ce85cd  Pebrel-v2.5.1-windows-x64.zip
```

### English

macOS, Linux, and Android downloads are Preview builds.

#### Fixed

- Fixed keymap errors when clicking the prompt in remote Bash 5.0 and 5.1 sessions by disabling click-to-position on those versions. Native completion remains available. Addresses [#897](https://github.com/Kuddev/nebula/issues/897).

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 修复

- 修复在远端 Bash 5.0 和 5.1 的提示符中点击时报按键映射错误的问题：这些版本停用点击定位，原生补全仍可用。对应 [#897](https://github.com/Kuddev/nebula/issues/897)。

### Contributors

<p>
  <a href="https://github.com/Kuddev"><img src="https://avatars.githubusercontent.com/u/292709043?v=4&amp;s=96" width="48" height="48" alt="Kuddev" title="Kuddev" /></a>
</p>

Thanks to [Kuddev](https://github.com/Kuddev).

感谢 [Kuddev](https://github.com/Kuddev)。

## 2.5.0 - 2026-11-12

```text
647a8b7ae2756522102fa61b3b96b5f0de1bfb13980b79df7c593db947731abd  Pebrel-v2.5.0-android-universal-preview.apk
5556a585679e1c5a3704b032b48ffea3492cdafbbbd98201962b61b21c386846  Pebrel-v2.5.0-linux-x64-preview.AppImage
0471c7e7e7590b4b65ddd448811084c9cf5d6ee8b99fc1fa03dff4efe5eea48e  Pebrel-v2.5.0-linux-x64-preview.deb
8011c4fd175588aea5c3ee5562c37ef0defe870ea5f062a7108671033e74a523  Pebrel-v2.5.0-linux-x64-preview.tar.gz
0e2a952d494967ba1f29db0f99065c5e0d2e864a21ab9001a73b34f6163e869f  Pebrel-v2.5.0-macos-arm64-preview.dmg
bf26dfe5d2dd27b6244e88a728e528a2cd7387d7e2d0c705a954e020d3f042bd  Pebrel-v2.5.0-macos-x64-preview.dmg
7f5aff8b0daa8bb85473caa09d5a44e1027f93f399e46aad40e8ea8d1301f978  Pebrel-v2.5.0-relay-manual.tar.gz
449354b0c70a6710220b534f6722b02e5eb5f933a0e47372186ae0ff4c257b9a  Pebrel-v2.5.0-windows-arm64-setup.exe
42d87a8de467adc86a5ee8a6a96e098971b05936f162bf0e7810c65dba98bbca  Pebrel-v2.5.0-windows-arm64.zip
afc16099d82cc3e5cdc76dc7d98d0c65e26b6a06daa44cdeefed7bec9da25a5c  Pebrel-v2.5.0-windows-x64-setup.exe
8c7c87d245a60efa9ebd71e26ae3f40a06c3f4ee8c4c69b665f9b2e50e6a1431  Pebrel-v2.5.0-windows-x64.zip
```

### English

macOS, Linux, and Android downloads are Preview builds.

#### Added

- Added a Community page to the theme picker for browsing, previewing, and installing community themes.
- Added `pebrel theme catalog` and `pebrel theme install` for community themes.
- Added a Plugins page in Settings to install plugins from a folder, enable, disable, and uninstall them.
- Added `pebrel plugin install`, `list`, `enable`, `disable`, and `uninstall`.
- Added plugins that bundle or generate themes, with theme library access granted at install and nothing applied automatically.
- Added Shift+Insert paste on Windows and Linux. ([#814](https://github.com/Kuddev/pebrel/pull/814))
- Added a Japanese README. ([#872](https://github.com/Kuddev/pebrel/pull/872))

#### Fixed

- Fixed saved AI sessions failing to resume when no session ID was captured. Addresses [#651](https://github.com/Kuddev/nebula/issues/651).
- Fixed resuming saved AI conversations from their stored launch information. ([#852](https://github.com/Kuddev/pebrel/pull/852))
- Fixed duplicate AI completion notices and false progress from unreported permission replies.
- Fixed Agent recognition inside multiplexers whose panes cannot be observed.
- Fixed tabs spinning while an interactive SSH login waits for input.
- Fixed idle built-in SSH sessions ending after about a minute of silence. Addresses [#816](https://github.com/Kuddev/nebula/issues/816).
- Fixed direct SSH gateway logins printing internal `PEBREL_PTY` output. Addresses [#856](https://github.com/Kuddev/nebula/issues/856).
- Fixed panes hanging on remote `rz` and `sz` by cancelling the unsupported ZMODEM session and suggesting scp or SFTP. Addresses [#806](https://github.com/Kuddev/nebula/issues/806).
- Fixed the mouse pointer flickering on every keystroke on Windows. Addresses [#868](https://github.com/Kuddev/nebula/issues/868).
- Fixed wrong CJK glyphs in bold and italic text on Windows. Addresses [#744](https://github.com/Kuddev/nebula/issues/744).
- Fixed file-tree icons showing as missing glyph boxes on macOS. Addresses [#870](https://github.com/Kuddev/nebula/issues/870).
- Fixed Cmd+M not minimizing the window on macOS. ([#814](https://github.com/Kuddev/pebrel/pull/814))
- Fixed application mouse drags being lost when the pointer crosses a pane boundary or leaves the reportable area.
- Fixed mouse-wheel paging in full-screen AI sessions that handle their own scrolling. ([#854](https://github.com/Kuddev/pebrel/pull/854))
- Fixed editor commands suggesting stale command history instead of files in the current directory. ([#847](https://github.com/Kuddev/pebrel/pull/847))
- Fixed undeclared plugin Runtime calls reporting success when wrapped in `pcall`.
- Fixed paired LAN and relay connections not being retained on Android. ([#855](https://github.com/Kuddev/pebrel/pull/855))
- Fixed Android terminal input stopping when IME composition starts while viewing tmux history.
- Fixed Android conversation refreshes resetting the reader.
- Fixed closing a detached AI session leaving its terminal status running.
- Fixed Windows launches from a directory ignoring the saved window size.
- Fixed Windows PowerShell reporting the old working directory until the next command.
- Fixed the Windows file tree becoming unresponsive while moving items to the Recycle Bin.
- Fixed stale highlights after reloading a Markdown document.
- Fixed top tabs sitting out of line with the native macOS window controls.
- Fixed accent placement, uppercase subscripts, and matrix rows in rendered formulas.

#### Improved

- Improved sidebar mode with a centered hover grip for moving panes and the active pane name centered in the title area.
- Improved fresh Android installs by defaulting to MintLight while keeping saved themes.
- Improved the Android SSH overflow menu icon with solid dots.
- Improved Settings with grouped cards, visible reset actions, and controls that wrap in narrow windows.
- Improved Git history by showing full branch names on hover.

### 中文

macOS、Linux 和 Android 下载为预览版。

#### 新增

- 主题选择器新增「社区」页，可浏览、预览并安装社区主题。
- 新增 `pebrel theme catalog` 和 `pebrel theme install`，用于社区主题。
- 设置新增「插件」页，可从文件夹安装插件，并启用、停用和卸载。
- 新增 `pebrel plugin install`、`list`、`enable`、`disable` 和 `uninstall`。
- 插件可自带或生成主题；写入主题库需在安装时授权，且不会自动应用。
- Windows 和 Linux 新增 Shift+Insert 粘贴。 ([#814](https://github.com/Kuddev/pebrel/pull/814))
- 新增日文 README。 ([#872](https://github.com/Kuddev/pebrel/pull/872))

#### 修复

- 修复未捕获会话 ID 时无法恢复已保存 AI 会话的问题。 对应 [#651](https://github.com/Kuddev/nebula/issues/651)。
- 修复使用保存的启动信息恢复 AI 对话失败的问题。 ([#852](https://github.com/Kuddev/pebrel/pull/852))
- 修复 AI 重复报告完成，以及未上报的权限回复造成虚假进度的问题。
- 修复无法观察窗格的终端复用器内 Agent 识别失败的问题。
- 修复交互式 SSH 登录等待输入时标签一直转圈的问题。
- 修复内置 SSH 会话空闲约一分钟无响应后被断开的问题。 对应 [#816](https://github.com/Kuddev/nebula/issues/816)。
- 修复直连 SSH 网关登录时显示内部 `PEBREL_PTY` 输出的问题。 对应 [#856](https://github.com/Kuddev/nebula/issues/856)。
- 修复远程 `rz`、`sz` 导致窗格卡死的问题：现在会取消不支持的 ZMODEM 会话，并提示改用 scp 或 SFTP。 对应 [#806](https://github.com/Kuddev/nebula/issues/806)。
- 修复 Windows 上每次按键鼠标指针都闪烁的问题。 对应 [#868](https://github.com/Kuddev/nebula/issues/868)。
- 修复 Windows 上中日韩粗体和斜体文字显示成错误字形的问题。 对应 [#744](https://github.com/Kuddev/nebula/issues/744)。
- 修复 macOS 上文件树图标显示为缺字方框的问题。 对应 [#870](https://github.com/Kuddev/nebula/issues/870)。
- 修复 macOS 上 Cmd+M 无法最小化窗口的问题。 ([#814](https://github.com/Kuddev/pebrel/pull/814))
- 修复指针越过窗格边界或离开可上报区域时，应用内鼠标拖动丢失的问题。
- 修复自行处理滚动的全屏 AI 会话无法用鼠标滚轮翻页的问题。 ([#854](https://github.com/Kuddev/pebrel/pull/854))
- 修复编辑器命令补全显示过期历史而非当前目录文件的问题。 ([#847](https://github.com/Kuddev/pebrel/pull/847))
- 修复插件用 `pcall` 包裹未声明的 Runtime 调用时仍报告成功的问题。
- 修复 Android 未保留已配对的局域网和中转连接的问题。 ([#855](https://github.com/Kuddev/pebrel/pull/855))
- 修复 Android 在查看 tmux 历史时开始输入法组字后终端输入中断的问题。
- 修复 Android 刷新对话时阅读状态被重置的问题。
- 修复关闭已分离的 AI 会话后，终端仍显示运行中的问题。
- 修复在 Windows 上从目录启动时未使用已保存窗口尺寸的问题。
- 修复 Windows PowerShell 切换目录后，直到下一条命令才上报新目录的问题。
- 修复 Windows 文件树将项目移到回收站时界面无响应的问题。
- 修复重新加载 Markdown 文档后仍显示旧高亮的问题。
- 修复顶部标签与 macOS 原生窗口按钮对不齐的问题。
- 修复公式渲染中的重音位置、大写变量下标和矩阵行。

#### 改进

- 改进侧栏模式：用居中的悬停手柄拖动窗格，活动窗格名称居中显示在标题区。
- 改进 Android 全新安装：默认使用 MintLight，已保存的主题保持不变。
- 改进 Android SSH 溢出菜单图标，改用实心圆点。
- 改进设置页的分组卡片，直接显示恢复按钮，并让控件在窄窗口中自动换行。
- 改进 Git 历史分支标签，悬停时显示完整分支名。

### Contributors

<p>
  <a href="https://github.com/Kuddev"><img src="https://avatars.githubusercontent.com/u/292709043?v=4&amp;s=96" width="48" height="48" alt="Kuddev" title="Kuddev" /></a>
  <a href="https://github.com/Aschenbath"><img src="https://avatars.githubusercontent.com/u/184111764?v=4&amp;s=96" width="48" height="48" alt="Aschenbath" title="Aschenbath" /></a>
  <a href="https://github.com/YinBuLiao"><img src="https://avatars.githubusercontent.com/u/35324248?v=4&amp;s=96" width="48" height="48" alt="YinBuLiao" title="YinBuLiao" /></a>
  <a href="https://github.com/onlynet"><img src="https://avatars.githubusercontent.com/u/21923781?v=4&amp;s=96" width="48" height="48" alt="onlynet" title="onlynet" /></a>
  <a href="https://github.com/eltociear"><img src="https://avatars.githubusercontent.com/u/22633385?v=4&amp;s=96" width="48" height="48" alt="eltociear" title="eltociear" /></a>
  <a href="https://github.com/qingtianjun"><img src="https://avatars.githubusercontent.com/u/56997414?v=4&amp;s=96" width="48" height="48" alt="qingtianjun" title="qingtianjun" /></a>
</p>

Thanks to [Kuddev](https://github.com/Kuddev), [Aschenbath](https://github.com/Aschenbath), [YinBuLiao](https://github.com/YinBuLiao), [onlynet](https://github.com/onlynet), [eltociear](https://github.com/eltociear), and [qingtianjun](https://github.com/qingtianjun).

感谢 [Kuddev](https://github.com/Kuddev)、[Aschenbath](https://github.com/Aschenbath)、[YinBuLiao](https://github.com/YinBuLiao)、[onlynet](https://github.com/onlynet)、[eltociear](https://github.com/eltociear)、[qingtianjun](https://github.com/qingtianjun)。

## 2.4.0 - 2026-11-03

### English

macOS, Linux, and Android downloads are Preview builds.

#### Added

- Add streaming SFTP previews for remote UTF-8 files.
- Add SFTP editing and conflict checks for UTF-8 files up to 8 MiB.
- Add progressive image previews with progress, cancel, and retry.
- Add Luau configuration and plugin commands, with legacy filenames still recognized.
- Add font, opacity, tab, and pane defaults in `pebrel.luau`.
- Add GLSL background and terminal effects alongside WGSL.
- Add shader controls for animation speed, frame rate, and parameters.
- Add opt-in next-message suggestions for supported local Claude Code, Pi, and OpenCode sessions.
- Add a separate provider and model for next-message suggestions.
- Add native click-to-place and drag selection in supported Bash, Zsh, and PowerShell input.
- Add directly transmitted, uncompressed RGB/RGBA images via the Kitty graphics protocol. ([#767](https://github.com/Kuddev/pebrel/pull/767))
- Add SFTP Name and Size columns, a full-height file list, and a status bar.
- Add copy and download actions on SFTP file rows.
- Add file and folder uploads plus remote copy and paste in SFTP.
- Add Ctrl/Shift selection and batch downloads in SFTP.
- Add drag-out downloads from the SFTP list.
- Add Japanese translations for settings help and option labels. ([#793](https://github.com/Kuddev/pebrel/pull/793))

#### Fixed

- Fix SFTP preview opening for PNG, JPEG, WebP, BMP, and GIF first frames. Addresses [#861](https://github.com/Kuddev/nebula/issues/861).
- Fix Codex permission requests showing a busy spinner.
- Fix misaligned activity icons in the sidebar and top tabs.
- Fix explicit agent states being overwritten when full Hooks are available.
- Fix generic notifications incorrectly showing the input-request indicator.
- Fix OpenCode permission and question replies, and busy and retry indicators.
- Fix OpenCode idle events being mistaken for success.
- Fix agent Hook routing after reattaching supported SSH sessions.
- Fix SSH task titles falling out of sync with the active pane after reattaching.
- Fix duplicate CLI spinners and progress symbols in AI task titles.
- Fix native pointer editing with remapped PSReadLine chords in Windows PowerShell.
- Fix duplicate tabs when the running process receives a launch but its reply is lost. Addresses [#797](https://github.com/Kuddev/nebula/issues/797).
- Fix localhost proxying with an empty bypass list, including OpenCode startup. Addresses [#807](https://github.com/Kuddev/nebula/issues/807).
- Fix a stale cursor crash during terminal resize or selection. Addresses [#788](https://github.com/Kuddev/nebula/issues/788).
- Fix the welcome command in fish with or without Fastfetch. Addresses [#803](https://github.com/Kuddev/nebula/issues/803).
- Fix workspace shortcuts while an image tab has focus. Addresses [#774](https://github.com/Kuddev/nebula/issues/774).
- Fix search for Japanese settings and localized shortcut actions. Addresses [#821](https://github.com/Kuddev/nebula/issues/821).
- Fix nested paths being cut off after native Tab completion. Addresses [#676](https://github.com/Kuddev/nebula/issues/676).
- Fix workspace and agent session restoration after Windows shutdown. Addresses [#792](https://github.com/Kuddev/nebula/issues/792).
- Fix MSYS2 Zsh discovery and shell detection for imported executables. Addresses [#812](https://github.com/Kuddev/nebula/issues/812).
- Fix false busy indicators for ordinary full-screen terminal tools. Addresses [#805](https://github.com/Kuddev/nebula/issues/805).
- Fix immediate disconnects on Windows SSH hosts that cannot run POSIX startup integration. Addresses [#810](https://github.com/Kuddev/nebula/issues/810).
- Fix Shift+Enter so it inserts a newline in recognized CodeBuddy sessions. Addresses [#839](https://github.com/Kuddev/nebula/issues/839).
- Fix shell and profile ID instructions in CLI help, completions, and docs. Addresses [#665](https://github.com/Kuddev/nebula/issues/665).
- Fix unbounded X11 input method property names in long Linux sessions. ([#668](https://github.com/Kuddev/pebrel/pull/668))
- Fix missing Hermes artwork and incorrect agent icon colors. ([#832](https://github.com/Kuddev/pebrel/pull/832))
- Fix cramped hover spacing on the Project and Support entries. Addresses [#859](https://github.com/Kuddev/nebula/issues/859).
- Fix small click targets for the Clear and Restore keymap buttons. ([#644](https://github.com/Kuddev/pebrel/pull/644))

### 中文

macOS、Linux 和 Android 下载包为预览版。

#### 新增

- 新增 SFTP 远端 UTF-8 文件的分块预览。
- 新增 8 MiB 以内 UTF-8 文件的远端编辑和保存冲突检查。
- 新增 SFTP 图片渐进预览，支持查看进度、取消和重试。
- 新增 Luau 配置和插件命令，仍识别旧配置文件名。
- 新增 `pebrel.luau` 字体、透明度、标签和窗格默认设置。
- 新增 GLSL 背景与终端效果，兼容原有 WGSL。
- 新增着色器的动画速度、帧率和参数设置。
- 新增受支持的本地 Claude Code、Pi 和 OpenCode 会话的下一句建议，默认关闭。
- 新增下一句建议专用的服务商和模型设置。
- 新增受支持的 Bash、Zsh 和 PowerShell 原生输入点击定位和拖选。
- 新增 Kitty 图形协议直接传输未压缩 RGB/RGBA 图片的支持。 ([#767](https://github.com/Kuddev/pebrel/pull/767))
- 新增 SFTP 名称和大小列、全高文件列表及底部状态栏。
- 新增 SFTP 文件行的复制和下载按钮。
- 新增 SFTP 文件和文件夹上传，以及远端复制粘贴。
- 新增 SFTP Ctrl/Shift 多选和批量下载。
- 新增从 SFTP 列表拖出文件下载。
- 新增设置帮助和选项标签的日语翻译。 ([#793](https://github.com/Kuddev/pebrel/pull/793))

#### 修复

- 修复 SFTP 无法打开 PNG、JPEG、WebP、BMP 和 GIF 首帧预览的问题。对应 [#861](https://github.com/Kuddev/nebula/issues/861)。
- 修复 Codex 申请权限时错误显示转圈的问题。
- 修复侧栏和顶部标签的活动图标偏移。
- 修复完整 Hook 上报的 Agent 状态被推断覆盖的问题。
- 修复普通通知错误显示等待输入手掌的问题。
- 修复 OpenCode 权限和问答回复，以及忙碌和重试状态。
- 修复将 OpenCode 空闲事件误判为成功的问题。
- 修复重新挂接受支持的 SSH 会话后 Agent Hook 路由失效的问题。
- 修复 SSH 会话重新挂接后任务标题没有跟随活动窗格的问题。
- 修复 AI 任务标题重复显示 CLI 转圈和进度符号的问题。
- 修复 Windows PowerShell 更换 PSReadLine 组合键后原生鼠标编辑失效的问题。
- 修复驻留进程收到启动请求但响应丢失时重复开标签的问题。对应 [#797](https://github.com/Kuddev/nebula/issues/797)。
- 修复绕过列表为空时本地请求走代理的问题，包括 OpenCode 启动。对应 [#807](https://github.com/Kuddev/nebula/issues/807)。
- 修复终端缩放或选区操作时因光标过期引发的崩溃。对应 [#788](https://github.com/Kuddev/nebula/issues/788)。
- 修复 fish 中的欢迎命令，兼容有无 Fastfetch 的情况。对应 [#803](https://github.com/Kuddev/nebula/issues/803)。
- 修复图片标签获得焦点时工作区快捷键失效的问题。对应 [#774](https://github.com/Kuddev/nebula/issues/774)。
- 修复日语设置和本地化快捷键动作的搜索。对应 [#821](https://github.com/Kuddev/nebula/issues/821)。
- 修复原生 Tab 补全后嵌套路径被截断的问题。对应 [#676](https://github.com/Kuddev/nebula/issues/676)。
- 修复 Windows 关机后工作区和 Agent 会话无法完整恢复的问题。对应 [#792](https://github.com/Kuddev/nebula/issues/792)。
- 修复 MSYS2 Zsh 自动发现及手动导入时的 Shell 识别。对应 [#812](https://github.com/Kuddev/nebula/issues/812)。
- 修复普通全屏终端工具错误显示忙碌转圈的问题。对应 [#805](https://github.com/Kuddev/nebula/issues/805)。
- 修复不支持 POSIX 启动集成的 Windows SSH 主机连接后立即断开的问题。对应 [#810](https://github.com/Kuddev/nebula/issues/810)。
- 修复已识别的 CodeBuddy 会话中 Shift+Enter 无法换行的问题。对应 [#839](https://github.com/Kuddev/nebula/issues/839)。
- 修复 CLI 帮助、补全和文档中的 Shell 与配置 ID 说明。对应 [#665](https://github.com/Kuddev/nebula/issues/665)。
- 修复 Linux 长时间运行时 X11 输入法属性名称持续累积的问题。 ([#668](https://github.com/Kuddev/pebrel/pull/668))
- 修复 Hermes 图标缺失和部分 Agent 图标颜色错误的问题。 ([#832](https://github.com/Kuddev/pebrel/pull/832))
- 修复“项目与支持”入口悬停背景左右留白不足的问题。对应 [#859](https://github.com/Kuddev/nebula/issues/859)。
- 修复按键映射页“清除”和“恢复默认”按钮的点击区域过小的问题。 ([#644](https://github.com/Kuddev/pebrel/pull/644))

### Contributors

<p>
  <a href="https://github.com/Kuddev"><img src="https://avatars.githubusercontent.com/u/292709043?v=4&amp;s=96" width="48" height="48" alt="Kuddev" title="Kuddev" /></a>
  <a href="https://github.com/Aschenbath"><img src="https://avatars.githubusercontent.com/u/184111764?v=4&amp;s=96" width="48" height="48" alt="Aschenbath" title="Aschenbath" /></a>
  <a href="https://github.com/M1nt-Ch0c0"><img src="https://avatars.githubusercontent.com/u/232783406?v=4&amp;s=96" width="48" height="48" alt="M1nt-Ch0c0" title="M1nt-Ch0c0" /></a>
  <a href="https://github.com/galact-byte"><img src="https://avatars.githubusercontent.com/u/94279960?v=4&amp;s=96" width="48" height="48" alt="galact-byte" title="galact-byte" /></a>
  <a href="https://github.com/glitch-cmyk658"><img src="https://avatars.githubusercontent.com/u/278580960?v=4&amp;s=96" width="48" height="48" alt="glitch-cmyk658" title="glitch-cmyk658" /></a>
  <a href="https://github.com/Tettu0530"><img src="https://avatars.githubusercontent.com/u/89886910?v=4&amp;s=96" width="48" height="48" alt="Tettu0530" title="Tettu0530" /></a>
  <a href="https://github.com/MeshedPoto"><img src="https://avatars.githubusercontent.com/u/123916728?v=4&amp;s=96" width="48" height="48" alt="MeshedPoto" title="MeshedPoto" /></a>
  <a href="https://github.com/WilliamWang1721"><img src="https://avatars.githubusercontent.com/u/140129782?v=4&amp;s=96" width="48" height="48" alt="GeekMr" title="GeekMr" /></a>
</p>

Thanks to [Kuddev](https://github.com/Kuddev), [Aschenbath](https://github.com/Aschenbath), [M1nt-Ch0c0](https://github.com/M1nt-Ch0c0), [galact-byte](https://github.com/galact-byte), [glitch-cmyk658](https://github.com/glitch-cmyk658), [Tettu0530](https://github.com/Tettu0530), [MeshedPoto](https://github.com/MeshedPoto) and [GeekMr](https://github.com/WilliamWang1721) for the features, fixes, translations and release integration included since 2.3.1.

感谢 [Kuddev](https://github.com/Kuddev)、[Aschenbath](https://github.com/Aschenbath)、[M1nt-Ch0c0](https://github.com/M1nt-Ch0c0)、[galact-byte](https://github.com/galact-byte)、[glitch-cmyk658](https://github.com/glitch-cmyk658)、[Tettu0530](https://github.com/Tettu0530)、[MeshedPoto](https://github.com/MeshedPoto) 和 [GeekMr](https://github.com/WilliamWang1721) 参与 2.3.1 之后纳入本版的功能、修复、翻译与发布整合。

### SHA256

```text
cbe20caf54c1a4afc24ddd2b104ac58852ea6d77f8d78357032820c490bcd606  Pebrel-v2.4.0-android-universal-preview.apk
f8e6d5e1cb600b9a11773f77675c1fae6af5c9e906444675d35dc4681e299dfe  Pebrel-v2.4.0-linux-x64-preview.AppImage
a46302426ec8bce9f50215cb2c27c18afdc768d0c71c41652a5125ac26609666  Pebrel-v2.4.0-linux-x64-preview.deb
45306ba9fa5487421a4ca9662e0650f1e7863376ecc6377bbe98a85d779c5c3c  Pebrel-v2.4.0-linux-x64-preview.tar.gz
0c8a423d14db87851a8f9ffb38b05b576a941d02bb9ce3d90a42344663ef02eb  Pebrel-v2.4.0-macos-arm64-preview.dmg
35ddd24b24767875d3ee272b221eb8c4d0216018fd4e09be5a835d3bbb391dac  Pebrel-v2.4.0-macos-x64-preview.dmg
70719726207b8328c20277bd30aa24ae58b7cc718cbc98826d39e414e765609c  Pebrel-v2.4.0-relay-manual.tar.gz
ef65aee0f03f9fe60fecf495fdbe4ef1b7603800262ef41708286b5cee5cf49e  Pebrel-v2.4.0-windows-arm64-setup.exe
14e22a37b1cfab797c964468d336508745c1a16ca4853e6e540e42ec5c7ec01d  Pebrel-v2.4.0-windows-arm64.zip
95f967e2a6e3d6f5fcfcc89abe248ce81e6c260a2ec66fc52f67b894d1626736  Pebrel-v2.4.0-windows-x64-setup.exe
c3d88a428db402aff27af3a45e2550c8e3b8a5a77a079e580687ed56445c3dc7  Pebrel-v2.4.0-windows-x64.zip
```

## 2.3.1 - 2026-10-27

```text
b40bcd922e7340b51893c247695b4b286d330b4e7b27238694a4aee3c345f94b  Pebrel-v2.3.1-android-universal-preview.apk
516045e26444aa161e4abef7a74cf7e4dbcbe4eecd059c5bfb923da98e33f786  Pebrel-v2.3.1-linux-x64-preview.AppImage
59bff08d2f07f044029b15c50bb37c2e6b0dca1bb9f82611a80ad03c221f4d85  Pebrel-v2.3.1-linux-x64-preview.deb
de7586f1afc0d7abea1a4ba20805a7c030f9d281570d2fb25e01a44146ee0808  Pebrel-v2.3.1-linux-x64-preview.tar.gz
0260651ee08fdb384a5441bb3db836690f4296dd6b45ba4a45e360831f3d8a2f  Pebrel-v2.3.1-macos-arm64-preview.dmg
2043effa1328dcd5d7926a4139668fb85a416a69654308ea816de67e8c564a6d  Pebrel-v2.3.1-macos-x64-preview.dmg
a86bc7d886c388089be3208f51d619c47bef29014b9688171f553eb9f20a30fd  Pebrel-v2.3.1-relay-manual.tar.gz
0b64c4d5cf4c60c7fa40d3f340105b97889cf08d25bd7f9c66079490950c4ee6  Pebrel-v2.3.1-windows-arm64-setup.exe
583aa3a42b78ed43df732c0d17894482807a6ec5911264e902b5009f7e876605  Pebrel-v2.3.1-windows-arm64.zip
9e21164f493a1b05fcdc3102baf316371e099e5d0532f5f8a26b2bfae9f0472b  Pebrel-v2.3.1-windows-x64-setup.exe
e12dcfb573ac5d20e06b234202f1065af12b04979311a2ca10a97969a92f70e5  Pebrel-v2.3.1-windows-x64.zip
```

### English

This maintenance release restores comfortable terminal text spacing while keeping supported character-art logos in proportion. It also makes the default interface font explicit and updates the approved sponsor presentation.

Packages include Windows x64/ARM64 installers and portable ZIPs, macOS Apple Silicon/Intel builds, Linux x64 packages, an Android universal APK and the offline relay package. macOS, Linux and Android retain their Preview distribution labels.

#### Fixed

- Fix overly tight terminal text and list spacing by restoring the font height, baseline and default row padding from 2.2.2. Custom terminal fonts and explicit line-height settings remain available. ([#783](https://github.com/Kuddev/pebrel/pull/783))
- Fix stretched supported character-art logos, including the dense Braille/block and repeated-slash patterns used by Codex and Fastfetch, without compressing surrounding text or changing the terminal grid. Keep partially scrolled artwork complete and align selection, search highlights and link hit testing with its displayed position. ([#787](https://github.com/Kuddev/pebrel/pull/787))
- Fix the interface-font input to display the actual default, Geist, including after clearing a custom value. Interface and terminal font preferences remain independent. ([#783](https://github.com/Kuddev/pebrel/pull/783))

#### Improved

- Improve the Sponsors page and both READMEs with the approved AIAPI logo, bilingual introduction and visit action. Existing provider settings and credentials are unchanged. ([#789](https://github.com/Kuddev/pebrel/pull/789))
- Improve the README badge layout with the official Trendshift badge and the XERJ contributor badge, removing redundant technology badges. ([#782](https://github.com/Kuddev/pebrel/pull/782))
- Improve Linux CI dependency downloads by using Ubuntu's official archive while retaining package signature checks and the existing native test matrix. ([#787](https://github.com/Kuddev/pebrel/pull/787))

### 中文

本维护版本恢复舒适的终端正文行距，同时保持受支持字符画标志的正确比例，并让界面默认字体显示更明确、同步已批准的赞助商展示。

提供 Windows x64/ARM64 安装器与便携 ZIP、macOS Apple Silicon/Intel 包、Linux x64 包、Android universal APK 及离线中继包。macOS、Linux 和 Android 继续保留 Preview 分发标记。

#### 修复

- 修复终端正文与列表行距过紧，恢复 2.2.2 的字体高度、基线和默认行间留白；保留自定义终端字体与显式行高设置。 ([#783](https://github.com/Kuddev/pebrel/pull/783))
- 修复受支持字符画标志被拉伸的问题，包括 Codex、Fastfetch 使用的密集盲文、块字符及连续斜线图案；不压缩周围正文，也不改变终端网格。滚动时保留仍应可见的图案，并让选区、搜索高亮与链接命中跟随实际显示位置。 ([#787](https://github.com/Kuddev/pebrel/pull/787))
- 修复界面字体输入框的默认值显示，未设置或清空自定义值后均显示真实默认字体 Geist；界面字体与终端字体仍独立设置。 ([#783](https://github.com/Kuddev/pebrel/pull/783))

#### 改进

- 改进应用赞助页与中英文 README，展示已批准的 AIAPI 标志、双语介绍及访问入口；不改变已有服务商设置与凭据。 ([#789](https://github.com/Kuddev/pebrel/pull/789))
- 改进 README 徽章布局，加入官方 Trendshift 徽章与 XERJ 贡献者徽章，移除重复的技术徽章。 ([#782](https://github.com/Kuddev/pebrel/pull/782))
- 改进 Linux CI 依赖下载，使用 Ubuntu 官方软件源，保留软件包签名校验与现有原生测试矩阵。 ([#787](https://github.com/Kuddev/pebrel/pull/787))

### Contributors

<p>
  <a href="https://github.com/Kuddev"><img src="https://avatars.githubusercontent.com/u/292709043?v=4&amp;s=96" width="48" height="48" alt="Kuddev" title="Kuddev" /></a>
</p>

Thanks to [Kuddev](https://github.com/Kuddev) for the fixes, documentation and release integration.

感谢 [Kuddev](https://github.com/Kuddev) 对本版修复、文档与发布整合的贡献。

## 2.3.0 - 2026-10-26

- `Pebrel-v2.3.0-linux-x64-preview.AppImage`: `65ba287a3510cfeffc5909260899100297ef3ffdabe711b70086c138c490419d`
- `Pebrel-v2.3.0-linux-x64-preview.deb`: `dc49f2b3a97e4b75c1320422d3c2bbfedb8a76cbd735c9b3206e9ded2933630e`
- `Pebrel-v2.3.0-linux-x64-preview.tar.gz`: `e5e75fef36b0f088b71ece242973fb0786143bcb48659467947b63a83d8d4847`
- `Pebrel-v2.3.0-macos-arm64-preview.dmg`: `52c25b9fa86a7d0fbd87ccea00525453f8616c11c4469f6fad00ba85736ba8e9`
- `Pebrel-v2.3.0-macos-x64-preview.dmg`: `bfc8f49771a3bb2b2241c5fb61c0b6e31aee752d009eb1da7b3dc782f20f2282`
- `Pebrel-v2.3.0-windows-x64.zip`: `31d2da2b6a1f17ed3bcdfcb2bd649e8e44cfe7a9bb3876beeff3171112e5211a`
- `Pebrel-v2.3.0-windows-x64-setup.exe`: `cba45517c42342e1d4c8e3669e85c7ea8563e4a31e7803b2fa0549409c6f0328`
- `Pebrel-v2.3.0-windows-arm64.zip`: `c23863f710a657c0b6eeacd5aa78901e66d5e439ed3d1257d2136806f053c117`
- `Pebrel-v2.3.0-windows-arm64-setup.exe`: `fe143d67613a4c1992e2716e716bbd078d2ceac96d5d03f81f31921a5765f021`
- `Pebrel-v2.3.0-android-universal-preview.apk`: `eeb2dd013de125ef2314723ed3c635569cba6d220022433b0b57a8fb0aa59c9f`
- `Pebrel-v2.3.0-relay-manual.tar.gz`: `1ca7f06378d1f2c83ee9f5fb8eba45873e2dd43a0347a496ebde224d52eec21c`

### English

This release focuses on improving terminal responsiveness, SSH reliability, AI Agent integration, native content reading and the Android experience. The changes below cover 2.2.2 to 2.3.0.

Packages include Windows x64/ARM64 packages, macOS Apple Silicon/Intel builds, Linux x64 packages, an Android universal APK and the offline relay package. All packages are version 2.3.0; macOS, Linux and Android retain their Preview distribution labels.

If 2.2.2 reports an update preparation failure, save your work, fully exit Pebrel (including the tray), then run the Windows installer manually. The installed 2.2.2 updater performs its process check before the new installer can run.

#### Added

- Add serial-port terminal panes through saved addresses such as `serial:COM3,115200,8N1`. Saving, pinning, restoring and duplicating sessions retain the port parameters; closing a pane interrupts pending reads and writes. ([#630](https://github.com/Kuddev/pebrel/pull/630))
- Add OSC 7501 revision 0.4 program status reports for idle, working, done, blocked, errors, interaction requests and progress. Valid program reports take priority over hook and screen-derived activity; connection failures remain authoritative. ([#691](https://github.com/Kuddev/pebrel/pull/691))
- Add muted, looping video backgrounds on macOS. Playback pauses when the window is hidden, minimized or fully occluded, and when reduced motion is enabled. ([#562](https://github.com/Kuddev/pebrel/pull/562))

#### Fixed

- Fix Windows update preparation by stopping the application-owned session-detection worker before checking other running instances. Cancelling preparation restores detection; other application instances still need to exit. ([#775](https://github.com/Kuddev/pebrel/pull/775))
- Fix stale Windows executable metadata: File version and Product version now report 2.3.0, matching the installer and application version. ([8adcacfa](https://github.com/Kuddev/pebrel/commit/8adcacfa))
- Fix lost startup diagnostics when a local shell fails or a WSL distribution is unavailable. Keep the pane, error output and shell-selection recovery controls visible instead of immediately closing the last window. ([#742](https://github.com/Kuddev/pebrel/pull/742))
- Fix manual launches being hidden by the silent-login-startup preference. Opening Pebrel manually displays its first window. ([#583](https://github.com/Kuddev/pebrel/pull/583))
- Fix Monaco fi/fl ligatures leaving empty terminal cells. Programming ligatures that cover their original columns remain joined. ([#638](https://github.com/Kuddev/pebrel/pull/638))
- Fix ordinary shell directory listings being interpreted as multiline formulas. ([#701](https://github.com/Kuddev/pebrel/pull/701))
- Fix a resize crash when table-link detection encounters a previous hover position outside the new terminal grid. ([#682](https://github.com/Kuddev/pebrel/pull/682))
- Fix independent local drafts overwriting one another when saving to the same file concurrently. A competing save reports that the file is busy and retains the unsaved draft. ([#585](https://github.com/Kuddev/pebrel/pull/585))
- Fix SFTP downloads reporting success when the source ends before its advertised range. Incomplete downloads now report failure. ([#732](https://github.com/Kuddev/pebrel/pull/732))
- Fix extra blank lines before the default PowerShell prompt after completed output, while retaining the needed separation after output without a final newline and preserving custom prompts. ([#705](https://github.com/Kuddev/pebrel/pull/705))
- Update TLS verification and bundled roots to reject certificate chains through distrusted emSign intermediate keys. ([#717](https://github.com/Kuddev/pebrel/pull/717))

#### Improved

##### Responsiveness and resource use

- Improve continuous-output rendering by coalescing redraws within an 8 ms interval, reducing repeated work during bursts of terminal output. ([#675](https://github.com/Kuddev/pebrel/pull/675))
- Improve idle cursor behavior: a blinking cursor stays visibly solid after 8 seconds of silence and resumes blinking when activity returns. ([#675](https://github.com/Kuddev/pebrel/pull/675))
- Improve Agent detection responsiveness by moving process enumeration off the UI thread and caching bounded detection results. Stale process results cannot erase a newer hook owner. ([#675](https://github.com/Kuddev/pebrel/pull/675))
- Optimize activity-indicator rendering by reusing unchanged terminal content. Hidden status icons stop requesting animation frames. ([#694](https://github.com/Kuddev/pebrel/pull/694))
- Improve phone-mirroring and Runtime command response by waking UI event handling as soon as queued work arrives. ([#760](https://github.com/Kuddev/pebrel/pull/760))
- Optimize Runtime screen reads and JSON responses by sending each complete response from one buffer, reducing repeated small socket writes. ([#759](https://github.com/Kuddev/pebrel/pull/759))
- Improve scrolling in terminal applications across desktop platforms by batching each wheel gesture while preserving its direction and distance. ([#719](https://github.com/Kuddev/pebrel/pull/719))

##### SSH and file transfer

- Improve clipboard-image uploads in built-in SSH by reusing the original pane’s authenticated connection. SFTP rejection is reported promptly, and cancelling negotiation closes only its channel. Uploads require server-side SFTP support. ([#768](https://github.com/Kuddev/pebrel/pull/768))
- Improve SSH file input: dragging local files or directories, or pasting copied-file entries, uploads them before inserting quoted remote paths into the same pane. Progress and cancellation are available, and paths are inserted only after success. ([#748](https://github.com/Kuddev/pebrel/pull/748))
- Improve upload destination handling with a separate remote directory for each batch, preserving existing same-name files and supporting empty directories. Pasted paths do not execute automatically or broadcast to other panes. ([#748](https://github.com/Kuddev/pebrel/pull/748))
- Improve disconnected SSH panes by retaining existing output and showing the failure reason as terminal text. Press R to reconnect or Enter to close the disconnected pane. ([#730](https://github.com/Kuddev/pebrel/pull/730), [#747](https://github.com/Kuddev/pebrel/pull/747))
- Improve desktop SSH reconnection by restoring the original remote session, window and pane, including a selected executable and named socket. Unavailable targets fall back to the login shell without creating replacement sessions. ([#761](https://github.com/Kuddev/pebrel/pull/761))
- Improve SSH display stability across network gaps by retaining the last complete synchronized frame and batching ready output during large redraws. ([#725](https://github.com/Kuddev/pebrel/pull/725))
- Improve large-input handling over SSH by continuing to receive output while waiting for remote send capacity, avoiding a stalled connection during a long paste. ([#728](https://github.com/Kuddev/pebrel/pull/728))
- Optimize desktop SFTP file transfers by batching local disk reads and writes while preserving per-chunk cancellation. ([#732](https://github.com/Kuddev/pebrel/pull/732))
- Improve SSH destination completion inside WSL by reading Host aliases and nested Includes from the selected distribution, user and configuration, including paths with spaces or Chinese characters. ([#707](https://github.com/Kuddev/pebrel/pull/707))

##### AI Agents and hooks

- Expand Agent hook support with optional local integrations for Qoder, CodeBuddy, Qwen Code, Droid and Antigravity, disabled by default. Events share the existing activity and notification rules; these additions do not install hooks over SSH or WSL. ([#518](https://github.com/Kuddev/pebrel/pull/518))
- Improve Hermes integration with an Agent settings entry showing CLI discovery and process-detection status, plus an interactive launch command. Hermes lifecycle hooks remain unavailable. ([#734](https://github.com/Kuddev/pebrel/pull/734))
- Improve Agent status recovery when remote hook events are lost, reconciling stalled turns without treating ordinary prompt-like output as proof of completion. ([#674](https://github.com/Kuddev/pebrel/pull/674))
- Improve waiting-for-input status recovery when a screen-detected input form disappears. Consecutive unmatched snapshots clear stale attention instead of leaving a running turn permanently blocked. ([#765](https://github.com/Kuddev/pebrel/pull/765))
- Improve permission and failure notifications for supported Claude clients when an interactive hook has no controlling terminal, using the client’s terminal-sequence fallback. ([#764](https://github.com/Kuddev/pebrel/pull/764))
- Improve Windows Codex session detection by reusing a background helper, avoiding repeated app-starting cursor feedback while still refreshing the current session identity. ([#729](https://github.com/Kuddev/pebrel/pull/729))

##### Terminal reading and images

- Improve native Markdown reading for supported completed commands, including plain `cat file.md`. Text can be selected across lines and copied, with code blocks and tables retained. ([#704](https://github.com/Kuddev/pebrel/pull/704), [#705](https://github.com/Kuddev/pebrel/pull/705), [#770](https://github.com/Kuddev/pebrel/pull/770))
- Improve JSON reading with selectable text, click-to-collapse objects and arrays, filtering, inline short arrays and useful collapsed previews. ([#705](https://github.com/Kuddev/pebrel/pull/705), [#770](https://github.com/Kuddev/pebrel/pull/770))
- Improve Git diff reading with file headers, addition/deletion counts, paired old/new line numbers and per-file collapse. Keep selection, horizontal scrolling and original-patch copying; unsupported formats retain raw output. ([#706](https://github.com/Kuddev/pebrel/pull/706))
- Improve long directory listings by folding the middle of output longer than 20 rows while keeping the first and last ten visible. Expansion retains the original colors, links and text selection. ([#705](https://github.com/Kuddev/pebrel/pull/705))
- Improve explicit native viewing through `pebrel view` and pipeline use. The Windows console entry `pebrel.com` preserves pipeline, wait and exit-code behavior; redirected output remains plain text. ([#705](https://github.com/Kuddev/pebrel/pull/705))
- Improve scrolling and selection alignment by keeping native results, images, formulas and the following prompt on a shared vertical layout. Links and search highlights follow their displayed content. ([#705](https://github.com/Kuddev/pebrel/pull/705), [#750](https://github.com/Kuddev/pebrel/pull/750))
- Improve formula reading by keeping each horizontal scrollbar within its own formula instead of overlapping neighboring content. ([#770](https://github.com/Kuddev/pebrel/pull/770))
- Improve OSC 1337 inline-image placement and ordering through scrolling, overwrites, erasure and screen switches. Late image decoding cannot restore an image that has already been cleared. ([#749](https://github.com/Kuddev/pebrel/pull/749), [#316](https://github.com/Kuddev/pebrel/pull/316))
- Improve macOS image previews by using decoded image dimensions for pointer-centered zoom and dragging. ([#585](https://github.com/Kuddev/pebrel/pull/585))

##### Fonts and appearance

- Improve terminal character-art proportions at fractional display scales while preserving the selected glyph size. Braille uses a continuous dot grid, and explicit line-height and spacing settings remain effective. ([#752](https://github.com/Kuddev/pebrel/pull/752), [#770](https://github.com/Kuddev/pebrel/pull/770))
- Improve font customization with an independent interface-font picker in Appearance settings. ([#770](https://github.com/Kuddev/pebrel/pull/770))
- Optimize icon font loading with a separately bundled symbol face. Choosing another text font no longer requires loading the full Maple face solely for icons; Maple remains available when selected. ([#770](https://github.com/Kuddev/pebrel/pull/770))
- Improve background-opacity consistency between the terminal and Settings while keeping text and dialogs opaque. ([#698](https://github.com/Kuddev/pebrel/pull/698))
- Expand tab-bar appearance controls with file-only `tab_bar_opacity` and `tab_bar_blur` overrides for both sidebar and top-tab layouts. Defaults inherit the window appearance. ([#751](https://github.com/Kuddev/pebrel/pull/751))
- Improve sidebar icon feedback by restoring original colors on hover or selection and using a rounded terminal outline for SSH icons. Bundled icons are compressed losslessly. ([#731](https://github.com/Kuddev/pebrel/pull/731), [#726](https://github.com/Kuddev/pebrel/pull/726), [#733](https://github.com/Kuddev/pebrel/pull/733))
- Improve segmented-control transitions so rapid reversals continue from the currently displayed position and respect reduced-motion preferences. ([#684](https://github.com/Kuddev/pebrel/pull/684))

##### Workspace and interaction

- Improve split-pane organization by dragging a pane’s header grip onto another pane to exchange positions, retaining sessions, focus, history and layout ratios. Escape or switching tabs cancels the gesture. ([#458](https://github.com/Kuddev/pebrel/pull/458))
- Improve tab movement between windows: Alt-drag tears a tab into a new window even on a maximized single-screen desktop; dropping onto another Pebrel window merges it there with a docking preview. ([#575](https://github.com/Kuddev/pebrel/pull/575))
- Improve split-layout visibility with outline thumbnails in the sidebar, top tabs and collapsed-sidebar title. Clicking a sidebar or top-tab thumbnail cycles pane focus. ([#746](https://github.com/Kuddev/pebrel/pull/746))
- Improve top-tab scrolling with both horizontal and vertical wheel gestures, and keep the selected tab visible during keyboard navigation. ([#694](https://github.com/Kuddev/pebrel/pull/694))
- Improve window restoration after a full exit, retaining ordinary window size and restoring Windows positions on attached displays. Explicit grid and position settings take priority. ([#460](https://github.com/Kuddev/pebrel/pull/460))
- Improve sidebar resizing so releasing the pointer outside the window completes the resize or close operation. Escape and window deactivation still cancel. ([#762](https://github.com/Kuddev/pebrel/pull/762))
- Improve toolbar feedback with a hand cursor for enabled buttons, and make the whole notification card a click-to-dismiss target. ([#502](https://github.com/Kuddev/pebrel/pull/502))
- Improve macOS title-bar spacing by keeping the right-side controls inset from the window edge. ([#502](https://github.com/Kuddev/pebrel/pull/502))

##### Input, completion and history

- Improve multiline clipboard paste at supported local Windows PowerShell prompts by using the active PSReadLine editor. Input stays editable until Enter and can be undone as one paste, while user key bindings remain intact. ([#738](https://github.com/Kuddev/pebrel/pull/738))
- Improve right-click copy and paste when copy-on-select is disabled: copy and clear an existing selection, otherwise paste. Ctrl-right-click opens the context menu. ([#703](https://github.com/Kuddev/pebrel/pull/703))
- Improve hybrid Tab completion so the history popup remains available when the native shell displays prediction text. ([#444](https://github.com/Kuddev/pebrel/pull/444))
- Improve command suggestions on desktop and Android by ranking usage frequency before recency. Desktop suggestion surfaces share this order, and one PowerShell submission is not counted twice. ([#754](https://github.com/Kuddev/pebrel/pull/754))
- Expand history management with a confirmed Clear history action for Pebrel’s local, WSL and SSH command records. It clears stale suggestions across application windows, preserves saved commands and shell-owned history, and reports partial removal failures. ([#736](https://github.com/Kuddev/pebrel/pull/736))
- Improve WSL startup-directory selection so sessions start in the appropriate guest directory. ([#735](https://github.com/Kuddev/pebrel/pull/735))

##### Android Preview

- Expand mobile terminal-key customization with editable key combinations and an order that survives application restarts. ([#713](https://github.com/Kuddev/pebrel/pull/713))
- Improve mobile display-preference restoration, retaining terminal zoom and wrapping when reopening a pane and keeping restored zoom consistent with the displayed surface. ([#713](https://github.com/Kuddev/pebrel/pull/713), [#700](https://github.com/Kuddev/pebrel/pull/700))
- Expand mobile multitasking through the top session switcher, opening independent local or SSH tabs while existing sessions continue in the background. ([#715](https://github.com/Kuddev/pebrel/pull/715))
- Improve mobile SSH recovery by retrying transient failures while the app is running and probing stalled connections on return to the foreground. Reconnection preserves the current tab and draft input. ([#715](https://github.com/Kuddev/pebrel/pull/715))
- Improve mobile remote-session restoration by retaining the original session, window, pane, executable and named socket. Missing targets open the login shell without substituting another same-name session. ([#757](https://github.com/Kuddev/pebrel/pull/757))
- Improve mobile scrolling by using the current terminal connection and coalescing adjacent gestures without losing distance. Remote-history browsing preserves the live input position; focusing input returns to the live pane. ([#719](https://github.com/Kuddev/pebrel/pull/719), [#715](https://github.com/Kuddev/pebrel/pull/715))
- Improve mobile display stability during keyboard and tab-layout changes by retaining the last complete synchronized frame and sending the final terminal size after the layout settles. ([#723](https://github.com/Kuddev/pebrel/pull/723))
- Improve mobile attachment uploads by reusing authenticated SFTP without a second password prompt and keeping the operation bound to its originating terminal. ([#711](https://github.com/Kuddev/pebrel/pull/711))
- Optimize mobile SFTP uploads and downloads with concurrent requests. Interrupted transfers retain visible progress, wait for connection recovery and continue from confirmed progress, with cancellation available. ([#720](https://github.com/Kuddev/pebrel/pull/720))
- Improve mobile character-art proportions and continuous Braille spacing. Compact rows preserve accents and descenders instead of clipping or painting over them. ([#756](https://github.com/Kuddev/pebrel/pull/756))

##### Networking, updates and automation

- Improve update connectivity by applying the configured network proxy to both update checks and downloads. ([#579](https://github.com/Kuddev/pebrel/pull/579))
- Improve proxy editing by retaining partially typed schemes and preserving `socks5h://`. Pass the bypass list as `no_proxy` to new local shells and supported WSL environments; an empty list clears unrelated inherited values. ([#384](https://github.com/Kuddev/pebrel/pull/384))
- Improve Windows administrator updates by scheduling the installer and restoring the workspace at its original privilege level. Process-exit handling no longer sends an empty path to path queries. ([#699](https://github.com/Kuddev/pebrel/pull/699))
- Improve Runtime split, zoom and pane-ratio commands by committing the visible terminal layout before replying, so immediately following input uses the new PTY size. ([#769](https://github.com/Kuddev/pebrel/pull/769))
- Improve Runtime client recovery by rediscovering the resident endpoint after a restart. ([#721](https://github.com/Kuddev/pebrel/pull/721))

##### Language, settings and project documentation

- Improve English localization across workspace dialogs, saved-command feedback, version-control actions, session recovery/export and notifications. Changing language preserves the command-search query and selection. ([#544](https://github.com/Kuddev/pebrel/pull/544))
- Improve Japanese localization for Appearance, app icons, fonts, keymaps and About, including scrollbar visibility and bare-key confirmation text. ([#639](https://github.com/Kuddev/pebrel/pull/639))
- Refine Settings navigation by hiding API-provider entries from the sidebar and search while preserving saved configurations, Agent settings and notification controls. ([#745](https://github.com/Kuddev/pebrel/pull/745))
- Improve the project README in both languages with an AtomGit Stars badge linking to the project mirror. ([#776](https://github.com/Kuddev/pebrel/pull/776), [#777](https://github.com/Kuddev/pebrel/pull/777))

### 中文

2.3.0 重点改进终端响应、SSH 稳定性、AI Agent 协作、原生内容阅读与 Android 使用体验。以下逐项整理从 2.2.2 到 2.3.0 的更新。

本版提供 Windows x64/ARM64 安装包、macOS Apple Silicon/Intel 构建、Linux x64 软件包、Android 通用 APK 和离线中转包。所有包均为 2.3.0，macOS、Linux 与 Android 延续 Preview 分发标记。

如果 2.2.2 提示更新准备失败，请保存工作，从托盘完整退出 Pebrel 后手动运行 Windows 安装包。已安装的 2.2.2 会先执行自身的进程检查，新安装包在此之前尚未运行。

#### 新增

- 新增串口终端支持，可通过主机编辑器保存 `serial:COM3,115200,8N1` 等地址；保存、置顶、恢复和复制会话均保留串口参数，关闭窗格会中断待处理的读写。 ([#630](https://github.com/Kuddev/pebrel/pull/630))
- 新增 OSC 7501 revision 0.4 程序状态支持，可上报空闲、运行、完成、阻塞、错误、交互请求及进度；有效程序状态优先于 hook 和屏幕推断，连接故障仍优先显示。 ([#691](https://github.com/Kuddev/pebrel/pull/691))
- 新增 macOS 视频背景支持，可在终端后方静音循环播放；窗口隐藏、最小化、完全被遮挡或启用减少动态效果时暂停。 ([#562](https://github.com/Kuddev/pebrel/pull/562))

#### 修复

- 修复 Windows 更新准备被自身后台会话检测进程阻挡的问题，检查其他运行实例前先停止该进程，取消准备后恢复检测；其他应用实例仍需完整退出。 ([#775](https://github.com/Kuddev/pebrel/pull/775))
- 修复 Windows 可执行文件的版本信息残留问题，文件版本和产品版本统一为 2.3.0，与安装器及应用版本一致。 ([8adcacfa](https://github.com/Kuddev/pebrel/commit/8adcacfa))
- 修复本地 Shell 启动失败或 WSL 发行版不可用时诊断信息丢失的问题，保留窗格、错误输出和重新选择 Shell 的恢复入口，避免最后一个窗口随即关闭。 ([#742](https://github.com/Kuddev/pebrel/pull/742))
- 修复“登录时静默启动”影响手动打开应用的问题，手动启动 Pebrel 时正常显示首个窗口。 ([#583](https://github.com/Kuddev/pebrel/pull/583))
- 修复 Monaco 的 fi/fl 连字产生空白字符格的问题，同时保留正常编程连字的连接效果。 ([#638](https://github.com/Kuddev/pebrel/pull/638))
- 修复普通 Shell 目录列表被误识别为多行公式的问题。 ([#701](https://github.com/Kuddev/pebrel/pull/701))
- 修复调整窗口大小后，旧鼠标悬停位置落在终端网格外时，表格链接检测可能导致崩溃的问题。 ([#682](https://github.com/Kuddev/pebrel/pull/682))
- 修复多个本地草稿并发保存到同一文件时互相覆盖的问题，发生竞争时提示文件忙，并保留未保存草稿。 ([#585](https://github.com/Kuddev/pebrel/pull/585))
- 修复 SFTP 源文件提前结束时仍可能将不完整下载当作成功的问题，检测到长度异常后明确报告失败。 ([#732](https://github.com/Kuddev/pebrel/pull/732))
- 修复默认 PowerShell 提示符在完整输出后多出空行的问题；没有末尾换行的输出仍保留必要间隔，自定义提示符继续遵循自身布局。 ([#705](https://github.com/Kuddev/pebrel/pull/705))
- 修复 TLS 证书信任风险，更新验证逻辑与内置根证书，拒绝经过已撤销信任的 emSign 中间密钥的证书链。 ([#717](https://github.com/Kuddev/pebrel/pull/717))

#### 改进

##### 响应与资源占用

- 优化连续输出时的重绘，在 8 毫秒窗口内合并刷新，减少大量终端输出产生的重复绘制。 ([#675](https://github.com/Kuddev/pebrel/pull/675))
- 优化空闲光标行为，静默 8 秒后保持可见常亮，恢复活动后继续闪烁，减少待机时的持续刷新。 ([#675](https://github.com/Kuddev/pebrel/pull/675))
- 改进 Agent 检测响应，将进程枚举移到界面线程之外，并缓存有界检测结果；过期的进程结果不会清除新到达的 hook 状态。 ([#675](https://github.com/Kuddev/pebrel/pull/675))
- 优化活动指示器绘制，复用未变化的终端内容；隐藏的状态图标停止请求动画帧。 ([#694](https://github.com/Kuddev/pebrel/pull/694))
- 改进手机镜像和 Runtime 命令响应，事件到达后立即唤醒界面处理。 ([#760](https://github.com/Kuddev/pebrel/pull/760))
- 优化 Runtime 读屏与 JSON 响应，将每条完整响应集中发送，减少反复小块写入连接的开销。 ([#759](https://github.com/Kuddev/pebrel/pull/759))
- 改进桌面终端应用的滚轮响应，合并同一次滚动手势的传输通知，并保留方向和滚动距离。 ([#719](https://github.com/Kuddev/pebrel/pull/719))

##### SSH 与文件传输

- 完善内置 SSH 剪贴板图片上传，复用原窗格已认证的连接；及时报告 SFTP 拒绝，取消协商仅关闭所属通道。上传需要服务器支持 SFTP。 ([#768](https://github.com/Kuddev/pebrel/pull/768))
- 完善 SSH 文件输入，拖入本地文件或目录、粘贴系统复制的文件条目时，先上传再向原窗格插入带引号的远端路径；支持进度与取消，仅成功后插入路径。 ([#748](https://github.com/Kuddev/pebrel/pull/748))
- 完善上传目标处理，每批文件使用独立远端目录，保留已有同名文件并支持空目录；插入路径不会自动执行，也不会广播到其他窗格。 ([#748](https://github.com/Kuddev/pebrel/pull/748))
- 完善 SSH 断线反馈，保留已有终端输出，以终端文字显示故障原因；断线后可按 R 重连、按 Enter 关闭当前窗格。 ([#730](https://github.com/Kuddev/pebrel/pull/730), [#747](https://github.com/Kuddev/pebrel/pull/747))
- 完善桌面 SSH 会话恢复，重连时回到原远端会话、窗口和窗格，保留所选可执行文件与命名 socket；原目标失效时回到登录 Shell，不创建替代会话。 ([#761](https://github.com/Kuddev/pebrel/pull/761))
- 改进 SSH 网络间歇下的画面稳定性，同步重绘未完成时保留上一完整画面，并合并已就绪输出，减少大段重绘中的画面跳动。 ([#725](https://github.com/Kuddev/pebrel/pull/725))
- 改进 SSH 大段输入处理，等待远端接收能力时仍持续读取输出，避免长文本粘贴过程中连接停滞。 ([#728](https://github.com/Kuddev/pebrel/pull/728))
- 优化桌面 SFTP 文件传输，批量处理本地磁盘读写，同时保留逐块取消能力。 ([#732](https://github.com/Kuddev/pebrel/pull/732))
- 完善 WSL 内的 SSH 目标补全，读取对应发行版、用户及配置中的 Host 别名与嵌套 Include，支持含空格和中文的配置路径。 ([#707](https://github.com/Kuddev/pebrel/pull/707))

##### AI Agent 与 hook

- 完善 Agent hook 支持，增加 Qoder、CodeBuddy、Qwen Code、Droid 和 Antigravity 的可选本地集成，默认关闭，沿用统一活动状态与通知规则；这批集成仅支持本地安装。 ([#518](https://github.com/Kuddev/pebrel/pull/518))
- 完善 Hermes 接入，在 Agent 设置中展示 CLI 发现与进程检测状态，并提供交互启动入口；Hermes 生命周期 hook 尚不可用。 ([#734](https://github.com/Kuddev/pebrel/pull/734))
- 完善 Agent 状态恢复，在远端 hook 事件丢失时重新核对停滞任务，避免仅凭类似提示符的输出误判任务完成。 ([#674](https://github.com/Kuddev/pebrel/pull/674))
- 改进“等待输入”状态恢复，屏幕中的输入表单消失且连续快照不再匹配后，清除过期提示，避免运行中的任务一直显示为阻塞。 ([#765](https://github.com/Kuddev/pebrel/pull/765))
- 完善受支持 Claude 客户端的权限与失败通知，交互 hook 脱离控制终端时，可通过客户端的 terminal-sequence 回退机制交付事件。 ([#764](https://github.com/Kuddev/pebrel/pull/764))
- 改进 Windows Codex 会话检测，复用后台辅助进程，避免反复出现程序启动指针，同时继续刷新当前会话身份。 ([#729](https://github.com/Kuddev/pebrel/pull/729))

##### 终端阅读与图片

- 完善终端内 Markdown 阅读，支持的命令（包括普通 `cat file.md`）完成后可显示原生结果；文本可跨行选择、复制，并保留代码块与表格。 ([#704](https://github.com/Kuddev/pebrel/pull/704), [#705](https://github.com/Kuddev/pebrel/pull/705), [#770](https://github.com/Kuddev/pebrel/pull/770))
- 完善 JSON 阅读，支持选择文本、点击折叠和展开对象或数组、筛选内容，并为短数组和已折叠节点提供紧凑预览。 ([#705](https://github.com/Kuddev/pebrel/pull/705), [#770](https://github.com/Kuddev/pebrel/pull/770))
- 完善 Git 差异阅读，显示文件头、增删计数、双列新旧行号并支持逐文件折叠；保留文本选择、横向滚动和完整 patch 复制，不支持的格式回退到原文。 ([#706](https://github.com/Kuddev/pebrel/pull/706))
- 完善长目录列表阅读，超过 20 行时折叠中间内容，前后各保留十行；展开后继续保留原始颜色、链接和文本选择。 ([#705](https://github.com/Kuddev/pebrel/pull/705))
- 完善 `pebrel view` 显式查看与管道使用，Windows 提供 `pebrel.com` 控制台入口，正确保留管道、等待和退出码行为；重定向时输出普通文本。 ([#705](https://github.com/Kuddev/pebrel/pull/705))
- 改进内容滚动与选择对齐，原生结果、图片、公式及后续提示符使用一致的纵向布局，链接与搜索高亮跟随实际显示内容。 ([#705](https://github.com/Kuddev/pebrel/pull/705), [#750](https://github.com/Kuddev/pebrel/pull/750))
- 完善公式阅读，将每条横向滚动条保持在对应公式内，避免与相邻内容错位。 ([#770](https://github.com/Kuddev/pebrel/pull/770))
- 完善 OSC 1337 内联图片显示，在滚动、覆盖、擦除及屏幕切换时保持正确位置和顺序，已清除图片不会因延迟解码重新出现。 ([#749](https://github.com/Kuddev/pebrel/pull/749), [#316](https://github.com/Kuddev/pebrel/pull/316))
- 改进 macOS 图片预览，依据解码后的实际尺寸处理指针缩放与拖拽。 ([#585](https://github.com/Kuddev/pebrel/pull/585))

##### 字体与外观

- 改进终端字符图形比例，在非整数显示缩放下保持所选字号；盲文图形使用连续点阵，并继续遵循显式行高与间距设置。 ([#752](https://github.com/Kuddev/pebrel/pull/752), [#770](https://github.com/Kuddev/pebrel/pull/770))
- 完善字体自定义，在外观设置中提供独立的界面字体选择。 ([#770](https://github.com/Kuddev/pebrel/pull/770))
- 优化图标字体加载，使用独立打包的符号字体；选择其他文字字体时，无需仅为图标加载完整 Maple 字体，仍可按需选择 Maple。 ([#770](https://github.com/Kuddev/pebrel/pull/770))
- 改进背景透明度表现，终端与设置页一致应用不透明度，文字及对话框保持不透明。 ([#698](https://github.com/Kuddev/pebrel/pull/698))
- 完善标签栏外观配置，可在配置文件中使用 `tab_bar_opacity` 和 `tab_bar_blur`，单独设置侧栏及顶部标签的透明度与模糊效果；默认继承窗口外观。 ([#751](https://github.com/Kuddev/pebrel/pull/751))
- 改进侧栏图标反馈，悬停或选中时恢复原色，SSH 图标统一采用圆角终端轮廓；内置图标经无损压缩。 ([#731](https://github.com/Kuddev/pebrel/pull/731), [#726](https://github.com/Kuddev/pebrel/pull/726), [#733](https://github.com/Kuddev/pebrel/pull/733))
- 改进分段控件动画，快速反向切换时从当前显示位置继续过渡，并遵循减少动态效果设置。 ([#684](https://github.com/Kuddev/pebrel/pull/684))

##### 工作区与交互

- 完善分屏整理，可拖动标题栏拖拽柄交换窗格位置，保留会话、焦点、历史及布局比例；按 Escape 或切换标签可取消拖动。 ([#458](https://github.com/Kuddev/pebrel/pull/458))
- 完善标签跨窗口移动，即使在单屏最大化窗口中，也可按住 Alt 拖动标签拆成新窗口；拖入另一 Pebrel 窗口时显示停靠预览并合入目标窗口。 ([#575](https://github.com/Kuddev/pebrel/pull/575))
- 完善分屏布局提示，在侧栏、顶部标签及折叠侧栏标题中显示实际布局的轮廓缩略图；点击侧栏或顶部标签的缩略图可循环切换窗格焦点。 ([#746](https://github.com/Kuddev/pebrel/pull/746))
- 改进顶部标签滚动，支持横向与纵向滚轮，键盘切换时自动将所选标签滚动到可见位置。 ([#694](https://github.com/Kuddev/pebrel/pull/694))
- 完善窗口恢复，完整退出后保留普通窗口尺寸，在 Windows 上恢复到仍连接的显示器；显式网格和位置设置优先。 ([#460](https://github.com/Kuddev/pebrel/pull/460))
- 完善侧栏宽度调整，在窗口外释放鼠标也能结束调整或关闭操作；Escape 和窗口失去活动状态仍可取消拖动。 ([#762](https://github.com/Kuddev/pebrel/pull/762))
- 改进工具栏操作反馈，可用按钮显示手型指针；完善通知关闭操作，点击整张通知卡片即可关闭。 ([#502](https://github.com/Kuddev/pebrel/pull/502))
- 改进 macOS 标题栏间距，让右侧工具控件与窗口边缘保持留白。 ([#502](https://github.com/Kuddev/pebrel/pull/502))

##### 输入、补全与历史

- 完善本地 Windows PowerShell 多行粘贴，在受支持的 PSReadLine 提示符中交给当前编辑器处理；按 Enter 前保持可编辑，支持整体撤销，并保留用户按键绑定。 ([#738](https://github.com/Kuddev/pebrel/pull/738))
- 完善关闭“选中自动复制”后的右键操作：有选区时复制并清除选区，无选区时粘贴；Ctrl+右键打开菜单。 ([#703](https://github.com/Kuddev/pebrel/pull/703))
- 完善混合模式 Tab 补全，原生 Shell 显示预测文字时仍可打开历史列表。 ([#444](https://github.com/Kuddev/pebrel/pull/444))
- 改进桌面与 Android 命令建议，优先按使用频率、再按最近使用时间排序；桌面各建议入口保持一致，PowerShell 同一次提交不会重复计数。 ([#754](https://github.com/Kuddev/pebrel/pull/754))
- 完善历史管理，提供需要确认的“清空历史”，清理 Pebrel 的本地、WSL 和 SSH 命令记录并使应用各窗口的旧建议失效；保留保存命令与 Shell 自身历史，部分清理失败会明确报告。 ([#736](https://github.com/Kuddev/pebrel/pull/736))
- 改进 WSL 启动目录选择，让会话进入正确的来宾目录。 ([#735](https://github.com/Kuddev/pebrel/pull/735))

##### Android Preview

- 完善移动端终端按键自定义，支持编辑组合键，并在应用重启后保留排列顺序。 ([#713](https://github.com/Kuddev/pebrel/pull/713))
- 完善移动端显示偏好恢复，重新进入窗格时保留终端缩放与自动换行设置，并让恢复后的缩放与实际画面保持一致。 ([#713](https://github.com/Kuddev/pebrel/pull/713), [#700](https://github.com/Kuddev/pebrel/pull/700))
- 完善移动端多会话操作，可通过顶部切换器打开独立的本地或 SSH 标签，已有会话继续在后台运行。 ([#715](https://github.com/Kuddev/pebrel/pull/715))
- 完善移动端 SSH 故障恢复，应用运行期间重试暂时性故障，回到前台时探测停滞连接；重连保留当前标签与输入草稿。 ([#715](https://github.com/Kuddev/pebrel/pull/715))
- 完善移动端远端会话恢复，保留原会话、窗口、窗格、可执行文件和命名 socket；原目标失效时进入登录 Shell，不替换成其他同名会话。 ([#757](https://github.com/Kuddev/pebrel/pull/757))
- 改进移动端滚动，直接使用当前终端连接，合并相邻手势并保留滚动距离；浏览远端历史时保留实时输入位置，聚焦输入后返回实时窗格。 ([#719](https://github.com/Kuddev/pebrel/pull/719), [#715](https://github.com/Kuddev/pebrel/pull/715))
- 改进移动端键盘及标签布局变化时的画面稳定性，保留上一完整同步画面，尺寸稳定后再提交最终终端大小，减少反复全屏重绘。 ([#723](https://github.com/Kuddev/pebrel/pull/723))
- 完善移动端附件上传，复用已认证的 SFTP，避免再次询问密码，并将上传操作绑定到发起它的终端。 ([#711](https://github.com/Kuddev/pebrel/pull/711))
- 优化移动端 SFTP 上传与下载，使用并发请求；传输中断后保留可见进度，等待连接恢复并从已确认进度继续，支持取消。 ([#720](https://github.com/Kuddev/pebrel/pull/720))
- 改进移动端字符图形比例与盲文连续点阵，完善紧凑行高下的文字绘制，避免重音符号和下伸笔画被裁切或覆盖。 ([#756](https://github.com/Kuddev/pebrel/pull/756))

##### 网络、更新与自动化

- 完善更新联网行为，自定义网络代理同时覆盖更新检查与下载安装包。 ([#579](https://github.com/Kuddev/pebrel/pull/579))
- 完善代理编辑，保留尚未输入完整的协议草稿，原样保存 `socks5h://`；将绕过列表以 `no_proxy` 传入新本地 Shell 和受支持的 WSL 环境，空列表会清除无关的继承值。 ([#384](https://github.com/Kuddev/pebrel/pull/384))
- 完善 Windows 管理员窗口更新，可安排安装器执行并按原权限级别恢复工作区；同时修复进程退出期间对空路径发起查询的问题。 ([#699](https://github.com/Kuddev/pebrel/pull/699))
- 完善 Runtime 分屏、缩放与窗格比例命令，在回复前提交可见终端布局，让紧接着到达的输入使用新的 PTY 尺寸。 ([#769](https://github.com/Kuddev/pebrel/pull/769))
- 完善 Runtime 客户端恢复，重启后重新发现常驻端点。 ([#721](https://github.com/Kuddev/pebrel/pull/721))

##### 语言、设置与项目文档

- 完善英文界面，覆盖工作区对话框、保存命令反馈、版本控制操作、会话恢复与导出及通知；切换语言时保留命令搜索内容和选区。 ([#544](https://github.com/Kuddev/pebrel/pull/544))
- 完善日语翻译，覆盖外观、应用图标、字体、快捷键与关于页面，并补齐滚动条可见性和裸键确认文案。 ([#639](https://github.com/Kuddev/pebrel/pull/639))
- 完善设置导航，在侧栏和搜索中隐藏 API 服务商入口，保留已有配置、Agent 设置及通知控制。 ([#745](https://github.com/Kuddev/pebrel/pull/745))
- 完善中英文项目 README，加入链接到项目镜像的 AtomGit Stars 徽章。 ([#776](https://github.com/Kuddev/pebrel/pull/776), [#777](https://github.com/Kuddev/pebrel/pull/777))

### Contributors

<p>
  <a href="https://github.com/Aschenbath"><img src="https://avatars.githubusercontent.com/u/184111764?u=62162f4e7b3f129daba0f79108bdab1b0f35d1bc&amp;v=4&amp;s=96" width="48" height="48" alt="Aschenbath" title="Aschenbath" /></a>
  <a href="https://github.com/gac0812"><img src="https://avatars.githubusercontent.com/u/176676871?u=e462db4b41f89412201fa2819af7c3671254efd1&amp;v=4&amp;s=96" width="48" height="48" alt="gac0812" title="gac0812" /></a>
  <a href="https://github.com/JoyElliot"><img src="https://avatars.githubusercontent.com/u/72300219?v=4&amp;s=96" width="48" height="48" alt="JoyElliot" title="JoyElliot" /></a>
  <a href="https://github.com/Kuddev"><img src="https://avatars.githubusercontent.com/u/292709043?v=4&amp;s=96" width="48" height="48" alt="Kuddev" title="Kuddev" /></a>
  <a href="https://github.com/onlynet"><img src="https://avatars.githubusercontent.com/u/21923781?v=4&amp;s=96" width="48" height="48" alt="onlynet" title="onlynet" /></a>
  <a href="https://github.com/SAY-5"><img src="https://avatars.githubusercontent.com/u/240962040?u=ea3a784f3da9513ba857d9c2ea922f82f9162234&amp;v=4&amp;s=96" width="48" height="48" alt="SAY-5" title="SAY-5" /></a>
  <a href="https://github.com/Sch2048"><img src="https://avatars.githubusercontent.com/u/54873406?u=039def9ef7410b58e5e4c763bf80d376d8ada4be&amp;v=4&amp;s=96" width="48" height="48" alt="Sch2048" title="Sch2048" /></a>
  <a href="https://github.com/Tettu0530"><img src="https://avatars.githubusercontent.com/u/89886910?u=185e3e2bc51772d93886f9af83cfa525e725f0a8&amp;v=4&amp;s=96" width="48" height="48" alt="Tettu0530" title="Tettu0530" /></a>
  <a href="https://github.com/ventupx"><img src="https://avatars.githubusercontent.com/u/279300415?u=dc1a5fe3a011a23dd4737e04880b40895f3b0d39&amp;v=4&amp;s=96" width="48" height="48" alt="ventupx" title="ventupx" /></a>
  <a href="https://github.com/WilliamWang1721"><img src="https://avatars.githubusercontent.com/u/140129782?u=febdc34cca0b41f2d017adfbe7e59b92505bcfe6&amp;v=4&amp;s=96" width="48" height="48" alt="WilliamWang1721" title="WilliamWang1721" /></a>
  <a href="https://github.com/wyr-zal"><img src="https://avatars.githubusercontent.com/u/178097553?v=4&amp;s=96" width="48" height="48" alt="wyr-zal" title="wyr-zal" /></a>
  <a href="https://github.com/xxiaoyuu625"><img src="https://avatars.githubusercontent.com/u/116065395?v=4&amp;s=96" width="48" height="48" alt="xxiaoyuu625" title="xxiaoyuu625" /></a>
  <a href="https://github.com/yellatiamo"><img src="https://avatars.githubusercontent.com/u/245780149?u=220f609ea3fb0a60cfbfd2c1d69748815a5d687d&amp;v=4&amp;s=96" width="48" height="48" alt="yellatiamo" title="yellatiamo" /></a>
  <a href="https://github.com/YinBuLiao"><img src="https://avatars.githubusercontent.com/u/35324248?u=fc85b1d3b4e57bc16b65bd34afee1ac4652f5e95&amp;v=4&amp;s=96" width="48" height="48" alt="YinBuLiao" title="YinBuLiao" /></a>
  <a href="https://github.com/zuiho-kai"><img src="https://avatars.githubusercontent.com/u/31877877?u=3e7105b52f51b17f93c06353dc446badee36bbce&amp;v=4&amp;s=96" width="48" height="48" alt="zuiho-kai" title="zuiho-kai" /></a>
</p>

Thanks to [Aschenbath](https://github.com/Aschenbath), [gac0812](https://github.com/gac0812), [JoyElliot](https://github.com/JoyElliot), [Kuddev](https://github.com/Kuddev), [onlynet](https://github.com/onlynet), [SAY-5](https://github.com/SAY-5), [Sch2048](https://github.com/Sch2048), [Tettu0530](https://github.com/Tettu0530), [ventupx](https://github.com/ventupx), [WilliamWang1721](https://github.com/WilliamWang1721), [wyr-zal](https://github.com/wyr-zal), [xxiaoyuu625](https://github.com/xxiaoyuu625), [yellatiamo](https://github.com/yellatiamo), [YinBuLiao](https://github.com/YinBuLiao), [zuiho-kai](https://github.com/zuiho-kai) for the changes and release integration.

感谢以上贡献者对本版功能、修复、翻译与发布整合的贡献。

## 2.2.2 - 2026-10-16

- `Pebrel-v2.2.2-linux-x64-preview.AppImage`: `7ea76a93d49724eba09c5ba1a59b88e52047d937bca1107caa48b13b64248781`
- `Pebrel-v2.2.2-linux-x64-preview.deb`: `47fbd6e31657dfab0621f4f48e3faee10488f3c5b9964382fcfda8b205bed765`
- `Pebrel-v2.2.2-linux-x64-preview.tar.gz`: `39a8582a2830ac06737192ca37ad9ac5285567ea6076ad74ace59545d06d19dd`
- `Pebrel-v2.2.2-macos-arm64-preview.dmg`: `2658e970643de72258cc483f0d2f0cda0f125298fe3b2871ced1b0f36542c84b`
- `Pebrel-v2.2.2-macos-x64-preview.dmg`: `783ef14e8454c67d94c0231166e18270bf22711139db05456efc4e828d6dc48e`
- `Pebrel-v2.2.2-windows-x64.zip`: `78ce7464b73b63ae2b8f6629bf7774dd2fe4738f4d2bb6c7f4cbb44aba4e79f5`
- `Pebrel-v2.2.2-windows-x64-setup.exe`: `d2a48efc43c96a19de1661817bfbf598a0e05fe053c0bf7bad27030d97d4afe8`
- `Pebrel-v2.2.2-windows-arm64.zip`: `2cb8987325a99f0adecf112daa9b32f37a51fe2e2416173ea04be256d77946aa`
- `Pebrel-v2.2.2-windows-arm64-setup.exe`: `1bbf7c945c179bb2e2a647af3ca22ee2f5eb20e686160dd9d70740827eca640d`

### English

This release updates Windows, macOS and Linux. Android Preview remains at [2.2.1](https://github.com/Kuddev/pebrel/releases/tag/v2.2.1).

#### Added

- Added: The file tree keeps the active ancestor folder visible while scrolling. Its clickable breadcrumb shows the last three path levels and provides a menu for earlier ancestors.
- Added: Git history shows author avatars when available, with initials while an image is unavailable or cannot load.

#### Improved

- Improved: The interface bundles the compact Geist variable font for English text. Chinese uses installed font fallbacks without adding a bundled Chinese font; terminal font preferences remain independent, and paths and other metadata retain their monospace styling.
- Improved: File filtering uses a softer search field, a clearer Filter files placeholder and quieter case, whole-word and regular-expression controls. Breadcrumbs and terminal actions provide stronger text or icon color feedback on hover with transparent backgrounds.
- Improved: Adjacent choices share a smooth sliding indicator across Settings, SSH controls, Shell and Quick Jump filters, Git views, theme previews and import/export choices. The indicator follows actual option sizes, continues from its visible position when reversed and respects reduced-motion preferences.
- Improved: The Shell and SSH picker uses a shorter search header and more space above its filter choices.
- Improved: Command Manager shows Copy, Edit and Delete on row hover or keyboard focus. The three-dot button is removed; moving commands between folders remains available from the row context menu.
- Improved: Git added and deleted line totals of 1,000 or more use one-decimal k units while retaining their signs and colors.
- Improved: Tab titles, filenames and settings labels use more consistent text weights and spacing. Tab text follows the existing interface-size preference, iconless rows avoid an empty icon gutter, and shell types use plain text labels.
- Improved: Captured-answer reader controls, notices, image selection and image errors follow the interface language. Switching languages preserves the original answer and author-provided image descriptions, and Copy source retains the exact original content. ([#545](https://github.com/Kuddev/pebrel/pull/545))

#### Fixed

- Fixed: Git history lines join across adjacent rows and use smoother branch curves.
- Fixed: Git-ignored file and folder names retain their italic styling, and ordinary interface labels avoid unintended bold Chinese text.
- Fixed: A tab's custom color strip stays separate from its icon at small interface sizes.
- Fixed: Windows recreates a missing temporary welcome script when opening a new tab or split, and retries failed writes instead of keeping a stale cached path. Addresses [#622](https://github.com/Kuddev/pebrel/issues/622).
- Fixed: On macOS, default GPUI shortcuts release plain Control character combinations such as Control+K to the terminal while Command shortcuts perform the corresponding interface actions. Explicit user bindings and navigation combinations retain their established behavior. Addresses [#656](https://github.com/Kuddev/pebrel/issues/656). ([#658](https://github.com/Kuddev/pebrel/pull/658))
- Fixed: Local file links with trailing line-count annotations, including terminal-truncated annotations, resolve to an existing base file. Existing filenames containing parentheses still take precedence; this does not add line-number navigation. Addresses [#619](https://github.com/Kuddev/pebrel/issues/619). ([#663](https://github.com/Kuddev/pebrel/pull/663))

### 中文

本版更新 Windows、macOS 和 Linux；Android Preview 保持为已发布的 [2.2.1](https://github.com/Kuddev/pebrel/releases/tag/v2.2.1)。

#### 新增

- 新增：文件树滚动时将当前祖先目录保持在顶部；可点击的面包屑显示末尾三级路径，更早的祖先目录通过列表菜单访问。
- 新增：Git 历史在可用时显示作者头像，图片暂不可用或加载失败时显示姓名首字母。

#### 改进

- 改进：内置体积较小的 Geist 可变字体用于英文界面；中文使用本机字体回退，不增加内置中文字库。终端字体偏好保持独立，路径等辅助信息继续使用等宽字体。
- 改进：文件过滤框采用更柔和的颜色和清晰的“过滤文件...”占位提示，大小写、全词及正则选项的默认颜色更克制；路径和终端操作按钮在悬停时通过更明显的文字或图标颜色反馈，背景保持透明。
- 改进：设置、SSH、Shell 与 Quick Jump 筛选、Git 视图、主题预览及导入导出的紧邻选项共用平滑滑动指示器；浮块跟随真实选项尺寸，快速反向时从当前位置继续，并遵循减少动态效果设置。
- 改进：Shell 和 SSH 选择器调矮搜索栏，并增加筛选选项上方的留白。
- 改进：命令管理器中的复制、编辑、删除操作在整行悬停或键盘聚焦时显示；移除三个点按钮，命令分组移动继续通过行右键菜单访问。
- 改进：Git 增删行数达到 1,000 时使用保留一位小数的 k 单位，并保留正负号及原有颜色。
- 改进：统一 Tab 标题、文件名及设置标签的字重和间距；Tab 文字继续读取原有界面字号偏好，无图标行不保留空白图标槽，Shell 类型使用纯文字标签。
- 改进：完整回答阅读器的控件、提示、图片选择和图片错误跟随界面语言；切换语言保留回答原文及作者提供的图片说明，“复制原文”保留完整原始内容。 ([#545](https://github.com/Kuddev/pebrel/pull/545))

#### 修复

- 修复：Git 历史线路在相邻行之间连续连接，并采用更平滑的分支曲线。
- 修复：Git 忽略的文件和文件夹名称保留斜体，普通界面标签避免出现意外加粗的中文。
- 修复：较小界面字号下，Tab 的自定义色条与图标保持间距。
- 修复：Windows 新建标签或分屏时会重建丢失的临时欢迎脚本，写入失败后可重试，避免持续使用失效的缓存路径。对应 [#622](https://github.com/Kuddev/pebrel/issues/622)。
- 修复：macOS 的默认 GPUI 快捷键将 Control+K 等纯 Control 字符组合交给终端，使用 Command 快捷键执行对应界面操作；显式用户绑定及导航组合保留原有行为。对应 [#656](https://github.com/Kuddev/pebrel/issues/656)。 ([#658](https://github.com/Kuddev/pebrel/pull/658))
- 修复：带有尾随行数说明的本地文件链接可回退到实际存在的基础文件，也兼容终端截断后的说明；真实带括号的文件名仍优先匹配，本次不增加行号导航。对应 [#619](https://github.com/Kuddev/pebrel/issues/619)。 ([#663](https://github.com/Kuddev/pebrel/pull/663))

### Contributors

<p>
  <a href="https://github.com/Aschenbath"><img src="https://avatars.githubusercontent.com/u/184111764?v=4&amp;s=96" width="48" height="48" alt="Aschenbath" title="Aschenbath" /></a>
  <a href="https://github.com/YinBuLiao"><img src="https://avatars.githubusercontent.com/u/35324248?v=4&amp;s=96" width="48" height="48" alt="YinBuLiao" title="YinBuLiao" /></a>
  <a href="https://github.com/galact-byte"><img src="https://avatars.githubusercontent.com/u/94279960?v=4&amp;s=96" width="48" height="48" alt="galact-byte" title="galact-byte" /></a>
  <a href="https://github.com/Kuddev"><img src="https://avatars.githubusercontent.com/u/292709043?v=4&amp;s=96" width="48" height="48" alt="Kuddev" title="Kuddev" /></a>
</p>

Thanks to Aschenbath ([#545](https://github.com/Kuddev/pebrel/pull/545)), YinBuLiao ([#658](https://github.com/Kuddev/pebrel/pull/658)), galact-byte ([#663](https://github.com/Kuddev/pebrel/pull/663)) and Kuddev for the fixes, interface improvements and release integration.

感谢 Aschenbath（[#545](https://github.com/Kuddev/pebrel/pull/545)）、YinBuLiao（[#658](https://github.com/Kuddev/pebrel/pull/658)）、galact-byte（[#663](https://github.com/Kuddev/pebrel/pull/663)）和 Kuddev 对修复、界面改进及发布整合的贡献。

## 2.2.1 - 2026-10-15

### English

#### Added

- Added: Saved commands support selection and batch deletion, clearing all or built-in commands, and restoring deleted built-ins. Batch deletion, clearing commands and removing custom folders ask for confirmation; removing a folder keeps its commands in Ungrouped. Changing the search or folder clears the selection. Addresses [#511](https://github.com/Kuddev/pebrel/issues/511). ([#530](https://github.com/Kuddev/pebrel/pull/530))
- Added: Terminal scrollbars offer Auto-hide, On hover and Always modes, applied to open terminals. Minimum-size thumbs keep their position when grabbed at the live bottom. Addresses [#425](https://github.com/Kuddev/pebrel/issues/425). ([#447](https://github.com/Kuddev/pebrel/pull/447))
- Added: New WSL Zsh panes report their directory and command boundaries after guest verification, allowing directory-dependent features to follow them. Existing Zsh configuration and explicit startup choices are preserved; panes opened before verification keep their original startup environment. ([#409](https://github.com/Kuddev/pebrel/pull/409))
- Added: Editable Markdown previews offer centered floating drafts for formulas and images, with live formula previews, image thumbnails and dimensions, and a local image picker. Cancel discards the draft; Done applies a document edit that can be undone or redone. Saving the file remains a separate action. ([#649](https://github.com/Kuddev/pebrel/pull/649), [#652](https://github.com/Kuddev/pebrel/pull/652))
- Added: Find literal text in retained terminal output, with match counts, previous/next navigation and case matching. Open search with Ctrl+Shift+H, with Command+F also available on macOS. Search input stays out of the shell and the terminal grid keeps its size. ([#650](https://github.com/Kuddev/pebrel/pull/650), [#652](https://github.com/Kuddev/pebrel/pull/652))
- Added: Choose a completed shell command to search its retained output, jump to its start or end, or copy it. Supported command results also offer a copy control on hover with feedback. Command scopes require shell integration; copies are limited to 8 MiB, and expired or oversized output leaves the clipboard unchanged. ([#650](https://github.com/Kuddev/pebrel/pull/650))
- Added: Hovering a Markdown link shows Edit, Open and Copy actions and a stronger underline. Open and Copy keep the full destination; Edit changes only the selected occurrence, preserves its label and supports cancel and undo. Files are saved separately, and documents without edit permission keep Edit disabled.

#### Improved

- Improved: Inline code in Markdown uses rounded backgrounds and horizontal padding while preserving original source text, copied content, links and selection offsets. ([#649](https://github.com/Kuddev/pebrel/pull/649))
- Improved: Reader/source switching sits before the upper-right toolbar divider and uses the same sliding indicator transition as Settings, including continuous retargeting and reduced-motion behavior. The file menu brings together path/name copying and applicable local-file actions. ([#652](https://github.com/Kuddev/pebrel/pull/652))
- Improved: Code-block language and copy controls appear along the top on hover or keyboard focus without reserving extra layout space. ([#652](https://github.com/Kuddev/pebrel/pull/652))
- Improved: Terminal search appears before Command Manager in both tab layouts. Search and the command palette use compact controls with clearer spacing, search scope and match feedback. ([#652](https://github.com/Kuddev/pebrel/pull/652))
- Improved: Add 351 Japanese translations from the 2.2.0 catalog for backup, phone remote, backgrounds, terminal effects, SSH forwarding and theme management. Newer untranslated entries continue to use the existing English fallback. ([#568](https://github.com/Kuddev/pebrel/pull/568))
- Improved: Focus rings retain keyboard and pointer styling without repeatedly triggering theme updates when their color is unchanged. ([#648](https://github.com/Kuddev/pebrel/pull/648))

#### Fixed

- Fixed: macOS remote-backup setup saves WebDAV passwords and S3 secrets through the existing system credential store instead of rejecting the final step as Windows-only. Linux uses the existing Secret Service adapter; environment-variable precedence and storage failures retain their established behavior. Addresses [#561](https://github.com/Kuddev/pebrel/issues/561). ([#581](https://github.com/Kuddev/pebrel/pull/581))
- Fixed: Copy and Cut in saved-command name and multiline command fields provide feedback; empty selections remain quiet and Undo is preserved. Identical notifications in different windows no longer suppress each other. Addresses [#510](https://github.com/Kuddev/pebrel/issues/510). ([#584](https://github.com/Kuddev/pebrel/pull/584))
- Fixed: Command-dialog inputs retain native paste shortcuts after terminal Paste is disabled or remapped. Restoring defaults takes effect in existing windows without restarting. Addresses [#509](https://github.com/Kuddev/pebrel/issues/509). ([#534](https://github.com/Kuddev/pebrel/pull/534))
- Fixed: Assigning bare input or editing keys such as Enter, Space or letters to an action requires confirmation before the binding can intercept normal typing. ([#350](https://github.com/Kuddev/pebrel/pull/350))
- Fixed: Chinese punctuation and following prose are excluded from bare URL targets, while custom hint expressions retain their existing behavior. ([#635](https://github.com/Kuddev/pebrel/pull/635))
- Fixed: The sidebar Tab scrollbar no longer flickers when its decorative thumb is hovered; drawing, hit testing and dragging keep consistent geometry. ([#636](https://github.com/Kuddev/pebrel/pull/636))
- Fixed: SGR 2 dim text is rendered correctly, distinguishing thinking text and suggestions in tools such as Claude Code from normal input. Inverse, palette and OSC colors retain their correct roles without dimming twice. Addresses [#617](https://github.com/Kuddev/pebrel/issues/617). ([#564](https://github.com/Kuddev/pebrel/pull/564))
- Fixed: Overflowing single-cell glyphs such as circled numbers fit their terminal cell instead of overlapping neighboring text. Private-use icon glyphs retain their existing treatment. Addresses [#570](https://github.com/Kuddev/pebrel/issues/570). ([#611](https://github.com/Kuddev/pebrel/pull/611))
- Fixed: Windows MSVC source builds reserve an 8 MiB main-thread stack, preventing the Git-panel stack overflow reported in debug builds. Addresses [#569](https://github.com/Kuddev/pebrel/issues/569). ([#612](https://github.com/Kuddev/pebrel/pull/612))
- Fixed: SSH destinations accept compound JumpServer usernames and preserve the literal identity in history, authentication and native command arguments. Native Unicode acceptance remains governed by the installed SSH client. ([#588](https://github.com/Kuddev/pebrel/pull/588))
- Fixed: Pending local SSH port-forward operations finish on the surviving terminal after it moves to another window and the original window closes, releasing the pending state so further operations remain available. ([#586](https://github.com/Kuddev/pebrel/pull/586))
- Fixed: Remote Files follows each SSH pane's reported directory while preserving manual browsing when the directory has not changed. Canceled or outdated listings release their owned work and cannot replace the current pane's results. Addresses [#557](https://github.com/Kuddev/pebrel/issues/557). ([#582](https://github.com/Kuddev/pebrel/pull/582))
- Fixed: SSH launcher, command-palette and Quick Jump searches include groups, tags and notes, with multiple keywords and Unicode-aware case handling. Connection identity, pin order and hidden state are preserved. Addresses [#482](https://github.com/Kuddev/pebrel/issues/482). ([#525](https://github.com/Kuddev/pebrel/pull/525))
- Fixed: Native PowerShell launched from a WSL UNC path starts in the Windows home directory so CMD-based child launchers receive a valid working directory. Ordinary network shares and WSL shells keep their directories. ([#462](https://github.com/Kuddev/pebrel/pull/462))
- Fixed: Repeated Windows administrator launches follow the configured window-reuse policy while preserving the selected program, literal arguments and working directory. Elevated launches remain separate from ordinary windows. ([#573](https://github.com/Kuddev/pebrel/pull/573))
- Fixed: Starting Pebrel at the end of installation clears the inherited DPI compatibility override for that launch and then restores the installer's original environment, preventing the installer's override from affecting application scaling. ([#555](https://github.com/Kuddev/pebrel/pull/555))
- Fixed: New relay installations on systemd 247–250, including Debian 11 and Ubuntu 22.04, select a compatible service definition. The Android Preview APK's bundled relay and matching offline relay kit include this fix. Servers that already recorded the broken definition require an uninstall before reinstalling. ([#537](https://github.com/Kuddev/pebrel/pull/537))
- Fixed: The Markdown reader scrolls when the pointer is over either side margin or the top whitespace, instead of responding only over the text. ([#652](https://github.com/Kuddev/pebrel/pull/652))
- Fixed: Long display formulas keep their text size and scroll horizontally without widening the page or shifting surrounding content. ([#652](https://github.com/Kuddev/pebrel/pull/652))
- Fixed: Ctrl-click resolves HTTP(S) URLs split across aligned continuation rows in bordered terminal table cells, without including padding or neighboring columns. Normal terminal soft wraps and OSC 8 targets keep their complete destination; artificial search limits no longer produce clickable URL prefixes. Addresses [#620](https://github.com/Kuddev/pebrel/issues/620).
- Fixed: Android forwards alternate-screen gestures through negotiated mouse or arrow input in direct SSH sessions and desktop mirroring, including phone-only line reflow. Primary-screen history stays independent even when a program enables mouse tracking; a queued application gesture arriving after fullscreen exit does not move PC history. Fullscreen program changes remain shared between devices.
- Fixed: Linux silent startup respects initial window visibility; closing through the client titlebar follows the workspace's keep-session guard, and normal and quick-terminal windows use the installed desktop identity. Global-shortcut activation retains portal tokens and reports unavailable registration. Portal and compositor support still govern activation. Addresses [#629](https://github.com/Kuddev/pebrel/issues/629) and [#624](https://github.com/Kuddev/pebrel/issues/624). ([#642](https://github.com/Kuddev/pebrel/pull/642))
- Fixed: Plugin manifests cannot grant themselves Runtime methods that the host has not opened to plugins. Package checks and native/Lua command dispatch enforce the same capability boundary. ([#647](https://github.com/Kuddev/pebrel/pull/647))
- Fixed: Markdown reference links keep their resolved destinations through parsing and rendering, so hovering, opening and copying them receive the complete target instead of an empty URL.

### 中文

#### 新增

- 新增：保存命令支持勾选与批量删除、清空全部或内置命令，以及恢复已删除的内置命令。批量删除、清空及删除自定义文件夹前先确认；文件夹中的命令保留在“未分组”，切换搜索条件或文件夹时清除当前选择。对应 [#511](https://github.com/Kuddev/pebrel/issues/511)。 ([#530](https://github.com/Kuddev/pebrel/pull/530))
- 新增：终端滚动条提供自动隐藏、悬停显示、始终显示三种模式，并立即应用到已打开的终端；最小滚动块在实时底部被抓取时保持位置。对应 [#425](https://github.com/Kuddev/pebrel/issues/425)。 ([#447](https://github.com/Kuddev/pebrel/pull/447))
- 新增：WSL 的 Zsh 来宾环境核验完成后，新打开的窗格可上报当前目录和命令边界，供目录相关功能跟随。保留用户原有 Zsh 配置及显式启动选择；核验完成前打开的窗格继续使用原启动环境。 ([#409](https://github.com/Kuddev/pebrel/pull/409))
- 新增：可编辑 Markdown 文档的阅读预览支持点击公式或图片，打开居中的悬浮编辑草稿，提供公式原位预览、图片缩略图与尺寸、本地图片选择。取消会丢弃草稿，完成后应用到文档并支持撤销、重做；文件仍通过原有保存操作写入磁盘。 ([#649](https://github.com/Kuddev/pebrel/pull/649), [#652](https://github.com/Kuddev/pebrel/pull/652))
- 新增：终端支持字面文本查找，可搜索当前保留的输出，显示匹配计数并前后跳转，支持大小写匹配。通过 Ctrl+Shift+H 打开，macOS 也可使用 Command+F；搜索输入不会发送到 Shell，也不会改变终端网格尺寸。 ([#650](https://github.com/Kuddev/pebrel/pull/650), [#652](https://github.com/Kuddev/pebrel/pull/652))
- 新增：可选择已完成的 Shell 命令，搜索其保留输出、跳转到起止位置或复制整段输出；适用的命令结果还提供悬停复制与反馈。按命令限定范围依赖 Shell 集成；复制上限为 8 MiB，输出过期或过大时保留原剪贴板内容。 ([#650](https://github.com/Kuddev/pebrel/pull/650))
- 新增：Markdown 链接悬停显示 Edit、Open、Copy，并加粗链接下划线。打开和复制保留完整目标；编辑只修改选中的链接，保留标签文字，支持取消与撤销。文件仍单独保存，无编辑权限的文档禁用 Edit。

#### 改进

- 改进：Markdown 行内代码采用圆角底色及水平留白，同时保留原始源码、复制内容、链接和选区位置。 ([#649](https://github.com/Kuddev/pebrel/pull/649))
- 改进：阅读与源码切换放到右上工具栏竖线前，采用与设置相同的滑动指示器，快速反向切换可连续过渡，并遵循减少动态效果设置；文件菜单集中提供复制路径、复制文件名及适用的本地文件操作。 ([#652](https://github.com/Kuddev/pebrel/pull/652))
- 改进：代码块的语言与复制控件在悬停或键盘焦点进入时显示于顶部，不额外占用正文布局空间。 ([#652](https://github.com/Kuddev/pebrel/pull/652))
- 改进：两种标签布局都将终端搜索放到命令管理器前；终端查找与命令面板采用更紧凑的控件，并改善留白、搜索范围和匹配反馈的呈现。 ([#652](https://github.com/Kuddev/pebrel/pull/652))
- 改进：补齐 2.2.0 文案目录中的 351 条日语翻译，覆盖备份、手机远程、背景、终端效果、SSH 转发及主题管理；后续尚未翻译的条目继续使用既有英文回退。 ([#568](https://github.com/Kuddev/pebrel/pull/568))
- 改进：焦点环颜色未变化时不再反复触发主题更新，键盘与鼠标操作切换仍能更新正确的焦点样式。 ([#648](https://github.com/Kuddev/pebrel/pull/648))

#### 修复

- 修复：macOS 远端备份向导通过既有系统凭据存储保存 WebDAV 密码和 S3 secret，避免最后一步被仅限 Windows 的分支拒绝；Linux 使用既有 Secret Service 适配器，保留环境变量优先级及存储失败语义。对应 [#561](https://github.com/Kuddev/pebrel/issues/561)。 ([#581](https://github.com/Kuddev/pebrel/pull/581))
- 修复：保存命令的名称和多行命令输入框在复制、剪切后提供反馈，空选区保持安静并保留撤销能力；不同窗口中的相同通知不会互相吞掉。对应 [#510](https://github.com/Kuddev/pebrel/issues/510)。 ([#584](https://github.com/Kuddev/pebrel/pull/584))
- 修复：禁用或重映射终端粘贴后，命令对话框输入框仍保留原生粘贴快捷键；恢复默认无需重启即可在已有窗口生效。对应 [#509](https://github.com/Kuddev/pebrel/issues/509)。 ([#534](https://github.com/Kuddev/pebrel/pull/534))
- 修复：将 Enter、空格或字母等无修饰键的输入、编辑按键绑定为动作前，先确认其会影响正常输入。 ([#350](https://github.com/Kuddev/pebrel/pull/350))
- 修复：裸 URL 后的中文标点及正文不再被误识别为链接目标的一部分，自定义链接识别表达式保留原行为。 ([#635](https://github.com/Kuddev/pebrel/pull/635))
- 修复：侧栏 Tab 滚动条悬停时不再出现滑块闪烁，绘制、命中与拖动保持一致的几何规则。 ([#636](https://github.com/Kuddev/pebrel/pull/636))
- 修复：终端正确显示 SGR 2 淡化文字，使 Claude Code 等工具的思考内容、自动建议与普通输入可区分；反色、调色板及 OSC 颜色保持正确归属，并避免二次变暗。对应 [#617](https://github.com/Kuddev/pebrel/issues/617)。 ([#564](https://github.com/Kuddev/pebrel/pull/564))
- 修复：带圈数字等溢出的单列字形适配其终端格，避免覆盖相邻文字；私用区图标字形保留原有处理方式。对应 [#570](https://github.com/Kuddev/pebrel/issues/570)。 ([#611](https://github.com/Kuddev/pebrel/pull/611))
- 修复：Windows MSVC 源码构建为主线程预留 8 MiB 栈空间，修复调试构建打开 Git 面板时报告的栈溢出。对应 [#569](https://github.com/Kuddev/pebrel/issues/569)。 ([#612](https://github.com/Kuddev/pebrel/pull/612))
- 修复：SSH 连接支持 JumpServer 复合用户名，并在历史记录、认证和原生命令参数中保留字面身份；原生 Unicode 用户名支持仍取决于所安装的 SSH 客户端。 ([#588](https://github.com/Kuddev/pebrel/pull/588))
- 修复：终端移至其他窗口并关闭原窗口后，等待中的本地 SSH 端口转发操作仍由存活终端处理结果并释放等待状态，后续操作可继续使用。 ([#586](https://github.com/Kuddev/pebrel/pull/586))
- 修复：远端 Files 跟随各 SSH 窗格上报的目录，目录未变化时保留手动浏览；取消或过期的列表请求释放所属工作，不能覆盖当前窗格的结果。对应 [#557](https://github.com/Kuddev/pebrel/issues/557)。 ([#582](https://github.com/Kuddev/pebrel/pull/582))
- 修复：SSH 启动器、命令面板和 Quick Jump 搜索包含分组、标签及备注，支持多关键词和 Unicode 大小写处理，保留连接身份、固定顺序及隐藏状态。对应 [#482](https://github.com/Kuddev/pebrel/issues/482)。 ([#525](https://github.com/Kuddev/pebrel/pull/525))
- 修复：从 WSL UNC 路径启动原生 PowerShell 时使用 Windows 主目录，使 CMD 类子程序得到有效工作目录；普通网络共享和 WSL Shell 保留原目录。 ([#462](https://github.com/Kuddev/pebrel/pull/462))
- 修复：重复以管理员启动 Windows 终端时遵循配置的窗口复用策略，并保留所选程序、字面参数和工作目录；提权启动与普通窗口保持隔离。 ([#573](https://github.com/Kuddev/pebrel/pull/573))
- 修复：安装结束启动 Pebrel 时，为本次启动清除继承的 DPI 兼容标记，随后恢复安装器原有环境，避免安装器的兼容设置影响应用缩放。 ([#555](https://github.com/Kuddev/pebrel/pull/555))
- 修复：在 systemd 247～250（如 Debian 11、Ubuntu 22.04）上新安装中继时选择兼容的服务定义；Android Preview APK 内嵌中继及配套离线中继包均包含此修复。已经记录旧错误定义的服务器仍需先卸载中继再重新安装。 ([#537](https://github.com/Kuddev/pebrel/pull/537))
- 修复：Markdown 阅读页在指针位于两侧或顶部留白时也能滚动，不再仅对正文区域的滚轮输入响应。 ([#652](https://github.com/Kuddev/pebrel/pull/652))
- 修复：长显示公式保持字号并支持横向滚动，不再撑宽页面或挤动周围正文。 ([#652](https://github.com/Kuddev/pebrel/pull/652))
- 修复：Ctrl 点击终端有边框表格内对齐续行的 HTTP(S) 链接时，拼接同一单元格的完整地址，不夹入留白或相邻列；普通终端自动折行与 OSC 8 链接保留完整目标，搜索人为限额不再生成可点击的 URL 前缀。对应 [#620](https://github.com/Kuddev/pebrel/issues/620)。
- 修复：Android 直接 SSH 和桌面镜像中的备用屏手势按协商后的鼠标或方向键协议发送，也支持手机独立换行显示。主屏即使启用鼠标追踪仍保留手机独立历史；全屏退出后才到达的排队手势不会滚动 PC 历史。全屏程序内容的变化仍由两端共享。
- 修复：Linux 静默启动遵循初始窗口可见性；通过客户端标题栏关闭时沿用工作区的会话驻留守卫，普通窗口与快速终端使用已安装的桌面身份。全局快捷键保留 portal 激活令牌，并反馈注册不可用的情况；唤起能力仍取决于 portal 和合成器支持。对应 [#629](https://github.com/Kuddev/pebrel/issues/629)、[#624](https://github.com/Kuddev/pebrel/issues/624)。 ([#642](https://github.com/Kuddev/pebrel/pull/642))
- 修复：插件清单自行声明权限时，不能调用宿主尚未开放给插件的 Runtime 方法；包检查和 native/Lua 命令执行遵循同一能力边界。 ([#647](https://github.com/Kuddev/pebrel/pull/647))
- 修复：Markdown 引用式链接在解析和渲染之间保留已解析地址，悬停、打开和复制可取得完整目标，不再得到空 URL。

### Contributors

<p>
  <a href="https://github.com/Aschenbath"><img src="https://avatars.githubusercontent.com/u/184111764?v=4&amp;s=96" width="48" height="48" alt="Aschenbath" title="Aschenbath" /></a>
  <a href="https://github.com/M1nt-Ch0c0"><img src="https://avatars.githubusercontent.com/u/232783406?v=4&amp;s=96" width="48" height="48" alt="M1nt-Ch0c0" title="M1nt-Ch0c0" /></a>
  <a href="https://github.com/MomentDerek"><img src="https://avatars.githubusercontent.com/u/40252940?v=4&amp;s=96" width="48" height="48" alt="MomentDerek" title="MomentDerek" /></a>
  <a href="https://github.com/Sakyvo"><img src="https://avatars.githubusercontent.com/u/169263722?v=4&amp;s=96" width="48" height="48" alt="Sakyvo" title="Sakyvo" /></a>
  <a href="https://github.com/Tettu0530"><img src="https://avatars.githubusercontent.com/u/89886910?v=4&amp;s=96" width="48" height="48" alt="Tettu0530" title="Tettu0530" /></a>
  <a href="https://github.com/WilliamWang1721"><img src="https://avatars.githubusercontent.com/u/140129782?v=4&amp;s=96" width="48" height="48" alt="WilliamWang1721" title="WilliamWang1721" /></a>
  <a href="https://github.com/YinBuLiao"><img src="https://avatars.githubusercontent.com/u/35324248?v=4&amp;s=96" width="48" height="48" alt="YinBuLiao" title="YinBuLiao" /></a>
  <a href="https://github.com/azzliang6"><img src="https://avatars.githubusercontent.com/u/112920194?v=4&amp;s=96" width="48" height="48" alt="azzliang6" title="azzliang6" /></a>
  <a href="https://github.com/drchiodo"><img src="https://avatars.githubusercontent.com/u/30090207?v=4&amp;s=96" width="48" height="48" alt="drchiodo" title="drchiodo" /></a>
</p>

- [@Aschenbath](https://github.com/Aschenbath) — [#525](https://github.com/Kuddev/pebrel/pull/525), [#530](https://github.com/Kuddev/pebrel/pull/530), [#534](https://github.com/Kuddev/pebrel/pull/534)
- [@azzliang6](https://github.com/azzliang6) — [#537](https://github.com/Kuddev/pebrel/pull/537)
- [@drchiodo](https://github.com/drchiodo) — [#564](https://github.com/Kuddev/pebrel/pull/564)
- [@Kuddev](https://github.com/Kuddev) — [#506](https://github.com/Kuddev/pebrel/pull/506), [#528](https://github.com/Kuddev/pebrel/pull/528), [#529](https://github.com/Kuddev/pebrel/pull/529), [#532](https://github.com/Kuddev/pebrel/pull/532), [#573](https://github.com/Kuddev/pebrel/pull/573), [#577](https://github.com/Kuddev/pebrel/pull/577), [#613](https://github.com/Kuddev/pebrel/pull/613), [#635](https://github.com/Kuddev/pebrel/pull/635), [#636](https://github.com/Kuddev/pebrel/pull/636), [#641](https://github.com/Kuddev/pebrel/pull/641), [#642](https://github.com/Kuddev/pebrel/pull/642), [#647](https://github.com/Kuddev/pebrel/pull/647), [#648](https://github.com/Kuddev/pebrel/pull/648), [#649](https://github.com/Kuddev/pebrel/pull/649), [#650](https://github.com/Kuddev/pebrel/pull/650), [#652](https://github.com/Kuddev/pebrel/pull/652), [#657](https://github.com/Kuddev/pebrel/pull/657)
- [@M1nt-Ch0c0](https://github.com/M1nt-Ch0c0) — [#555](https://github.com/Kuddev/pebrel/pull/555)
- [@MomentDerek](https://github.com/MomentDerek) — [#409](https://github.com/Kuddev/pebrel/pull/409)
- [@Sakyvo](https://github.com/Sakyvo) — [#350](https://github.com/Kuddev/pebrel/pull/350)
- [@Tettu0530](https://github.com/Tettu0530) — [#568](https://github.com/Kuddev/pebrel/pull/568)
- [@WilliamWang1721](https://github.com/WilliamWang1721) — [#447](https://github.com/Kuddev/pebrel/pull/447), [#462](https://github.com/Kuddev/pebrel/pull/462), [#611](https://github.com/Kuddev/pebrel/pull/611), [#612](https://github.com/Kuddev/pebrel/pull/612)
- [@YinBuLiao](https://github.com/YinBuLiao) — [#581](https://github.com/Kuddev/pebrel/pull/581), [#582](https://github.com/Kuddev/pebrel/pull/582), [#584](https://github.com/Kuddev/pebrel/pull/584), [#586](https://github.com/Kuddev/pebrel/pull/586), [#588](https://github.com/Kuddev/pebrel/pull/588)

Thank you to the authors of the linked changes and to everyone who reported and verified these issues.
感谢上述改动的作者，以及报告和核验这些问题的贡献者。

[Full comparison since v2.2.0 / 自 v2.2.0 起的完整提交对比](https://github.com/Kuddev/pebrel/compare/v2.2.0...v2.2.1) also includes build, test and release-maintenance changes. / 同时包含构建、测试与发行维护改动。

---

**SHA256**

- `Pebrel-v2.2.1-linux-x64-preview.AppImage`: `ddfb0737f2129b02ccfa07745c7412d2d872ce37705a30f760fecab1788f35a2`
- `Pebrel-v2.2.1-linux-x64-preview.deb`: `669c80eb10358f83cece77ffb30cf44267c96fcea3f39b66caf0d5759695fda1`
- `Pebrel-v2.2.1-linux-x64-preview.tar.gz`: `1d2d611065ffcf2d943acf3b3d58fa690a975f7b474cb8ce8c3205457c3ba2d8`
- `Pebrel-v2.2.1-macos-arm64-preview.dmg`: `33aa6fd44e3c9184f5d321e8800e378d686ffefcd846f21943c646dfc272bfeb`
- `Pebrel-v2.2.1-macos-x64-preview.dmg`: `884606ba07eb61884c3f781dbd702b51437a556f174db777e490c8a5a38f70e3`
- `Pebrel-v2.2.1-windows-x64.zip`: `4b0344cbad616b6b8e108277775d7bb2e349e76106adab6c526825a5cdc2787d`
- `Pebrel-v2.2.1-windows-x64-setup.exe`: `a9ca01b351de041e573b508d4524a1021da7768c791a438cc0e44316dad61928`
- `Pebrel-v2.2.1-windows-arm64.zip`: `4cba3026abe7a91fc6558b33323f0ad1da04df5eec31a2f32b8bdcaf72624ce8`
- `Pebrel-v2.2.1-windows-arm64-setup.exe`: `22f234b0d54bb6de56e54f6b8d99c2cc0d3b940c017f6ee182d21f02b526b6ca`
- `Pebrel-v2.2.1-android-universal-preview.apk`: `e7961a10bf1558b7f2a25a3a926609240647f935139818edba2a065ad42160ac`
- `Pebrel-v2.2.1-relay-manual.tar.gz`: `d39104cf1d0c584a9ac6ae2f6f8b8dc50b227c8bf462d7e01e27f0632dda433a`

## 2.2.0 - 2026-10-08

### English

#### Added

- Added: Pane-scoped SSH local port forwarding with a Ports control and editable local/remote port dialog. Listeners bind to local loopback, bound concurrent connections, retry accept errors and stop their work when the owning session exits. ([#280](https://github.com/Kuddev/pebrel/pull/280))
- Added: A static administrator shield for confirmed elevated local Windows sessions, before the program or Agent icon and tab name, with matching icon size and hover text. SSH and WSL sessions retain their own identity. Addresses [#436](https://github.com/Kuddev/pebrel/issues/436). ([#449](https://github.com/Kuddev/pebrel/pull/449))
- Added: Custom-theme background controls for image selection, opacity, fit, alignment and window blur, with a live preview owned by the current editor draft. ([#437](https://github.com/Kuddev/pebrel/pull/437))
- Added: Portable theme ZIP archives containing native theme JSON, static background images, an optional preview, author, license and version metadata. Import adds a theme to the local library; applying it remains a separate action. ([#438](https://github.com/Kuddev/pebrel/pull/438))
- Added: `pebrel theme pack`, `check`, `import` and `limits`, with JSON results, meaningful exit codes and Bash/Zsh/Fish command completion. Relative image paths resolve from the theme JSON directory. ([#440](https://github.com/Kuddev/pebrel/pull/440))
- Added: Theme-editor ZIP import/export dialogs with archive inspection, package metadata, explicit confirmation and an entry to edit the installed theme. ([#441](https://github.com/Kuddev/pebrel/pull/441))
- Added: Windows video and streaming GIF backgrounds with an explicit image/video/GIF source selector. Playback uses bounded decoding, frame and GPU resources, and follows window visibility and activity. ([#501](https://github.com/Kuddev/pebrel/pull/501))
- Added: Grain, Neon Vortex, Aurora Ribbons and Liquid Silk background presets, plus local WGSL background files. Effects require explicit activation; retaining a file path alone does not start execution. ([#501](https://github.com/Kuddev/pebrel/pull/501))
- Added: Ordered WGSL terminal postprocessing on supported native Windows, Linux Vulkan and macOS Metal windows. The chain supports up to eight files/eight fragment passes, explicit reload, independent activation and off/focused/always animation policies. ([#513](https://github.com/Kuddev/pebrel/pull/513))
- Added: Terminal-effect inputs for the visible terminal texture, viewport, monotonic time, focus, current/previous cursor and resolved 256-color palette, with cursor-trail and scanline/vignette examples. Text remains at native pixel resolution; completion and IME overlays render afterwards. ([#513](https://github.com/Kuddev/pebrel/pull/513))
- Added: A short circular reveal for day/night theme changes on Windows and center-expanding settings-search focus feedback. Reduced-motion preferences keep immediate changes; unavailable capture leaves theme switching functional. ([#506](https://github.com/Kuddev/pebrel/pull/506))
- Added: Completion from the native editor buffer and actual caret through PSReadLine, Bash Readline and Zsh ZLE, including advertised WSL/SSH startup support. Queries preserve user key bindings and distinguish typed text from shell prediction text. ([#469](https://github.com/Kuddev/pebrel/pull/469), [#473](https://github.com/Kuddev/pebrel/pull/473))
- Added: Caret-aware Git argument completion for explicit tracking options, configured remotes, branches, references and push/pull/fetch argument roles, using metadata from the selected local, WSL or authenticated SSH environment. ([#465](https://github.com/Kuddev/pebrel/pull/465), [#466](https://github.com/Kuddev/pebrel/pull/466), [#467](https://github.com/Kuddev/pebrel/pull/467))
- Added: npm, pnpm and Yarn workspace/script completion from the selected packages, with workspace names/paths, supported filters, dependency selection and package-manager-specific script sets. Local and remote projects share the same selection rules. ([#468](https://github.com/Kuddev/pebrel/pull/468))
- Added: A matching offline relay installer archive and installation guide alongside the Android APK, with Linux x64/ARM64 binaries, download entry points, product and dependency licenses, source identity and checksum verification. ([#489](https://github.com/Kuddev/pebrel/pull/489))
- Added: Bounded `pane.scroll` input and paged `screen_history` reads in the runtime/mobile bridge, with screen-cell validation, history identity and matching schema updates for the phone terminal viewport. ([#498](https://github.com/Kuddev/pebrel/pull/498), [#519](https://github.com/Kuddev/pebrel/pull/519))

#### Improved

- Improved: Theme previews reuse prepared images, discard outdated loads and release owned resources when the editor closes. File-picker and package results remain bound to the originating draft; import/export work stays off the UI thread. ([#437](https://github.com/Kuddev/pebrel/pull/437), [#441](https://github.com/Kuddev/pebrel/pull/441))
- Improved: Theme-package validation checks real byte limits, declared entries, resource hashes and portable paths before installation. Static image import/export shares one implementation; animated media, video and shaders are not activated or installed by this package format. ([#438](https://github.com/Kuddev/pebrel/pull/438), [#440](https://github.com/Kuddev/pebrel/pull/440), [#441](https://github.com/Kuddev/pebrel/pull/441))
- Improved: Background decoding, material application and terminal-effect controllers have explicit owners and shared resource budgets. The intermediate duplicate native-visual abstraction was reverted; the retained native adapters follow the existing UI lifecycle. ([#501](https://github.com/Kuddev/pebrel/pull/501), [#513](https://github.com/Kuddev/pebrel/pull/513))
- Improved: Effect availability follows the current window backend. Unsupported windows retain editable saved sources and allow disabling; animation scheduling follows focus/visibility and explicit playback policy. ([#513](https://github.com/Kuddev/pebrel/pull/513))
- Improved: Terminal-effect file ordering, reload and playback settings are grouped under Advanced effects. Custom-background controls appear when needed, preserving saved activation and playback choices. ([#505](https://github.com/Kuddev/pebrel/pull/505))
- Improved: Mobile network address, port and refresh action share one row. Dropdown hover remains local, the port uses a thin center-expanding focus line, automatic ports display their real value without becoming fixed settings, and relay/pause buttons match backup-page spacing. ([#521](https://github.com/Kuddev/pebrel/pull/521))
- Improved: Phone wheel acknowledgements avoid serializing a full workspace snapshot, while continuous scrolling retains momentum and stops when input ownership, attachment or the active target changes. ([#498](https://github.com/Kuddev/pebrel/pull/498), [#519](https://github.com/Kuddev/pebrel/pull/519))
- Improved: Streaming emoji continuation state stays inline and is initialized only when needed; ordinary BMP text retains its original input path. Focused correctness and cost checks accompany the implementation. ([#451](https://github.com/Kuddev/pebrel/pull/451))
- Improved: Git and project metadata queries run in owned background processes or SSH channels with time/output limits, cancellation and connection-scoped caches. They do not inject discovery commands into the interactive terminal or reuse results from another connection. ([#467](https://github.com/Kuddev/pebrel/pull/467), [#468](https://github.com/Kuddev/pebrel/pull/468), [#470](https://github.com/Kuddev/pebrel/pull/470))
- Improved: WSL launch parsing, guest identity and directory inheritance now use shared rules. The proposed Zsh startup takeover and guest-shell probes were withdrawn from this release, preserving the guest default shell and existing startup ownership. ([#351](https://github.com/Kuddev/pebrel/pull/351))
- Improved: SSH forwarding review and regression coverage now includes native shortcut selection, dialog input hit targets and edited port values. Screenshot/probe adjustments were used for review and are not additional shipped UI features. ([#280](https://github.com/Kuddev/pebrel/pull/280))
- Improved: Native regression fixtures reveal controls before pointer input, retain their windows and rendering assets, use shared prompt/viewport helpers, preserve acquisition diagnostics, and isolate shared settings/Git resources. Coverage includes split duplication, startup directories, keyboard-layout switching, settings event routing and mobile scrolling. ([#476](https://github.com/Kuddev/pebrel/pull/476), [#495](https://github.com/Kuddev/pebrel/pull/495), [#496](https://github.com/Kuddev/pebrel/pull/496), [#508](https://github.com/Kuddev/pebrel/pull/508))
- Improved: PowerShell prompt regressions exercise Conda and real Python virtual environments, repeated wrapping and ordinary-function status behavior. The contributor-only diagnostic workflow was removed from the final release tree. ([#453](https://github.com/Kuddev/pebrel/pull/453))
- Improved: Theme-package, terminal-effect, completion, WSL and media documentation records the retained interfaces and verification boundaries. Theme-format diagnostics and test names are clearer; associated import/format corrections preserve behavior. ([#523](https://github.com/Kuddev/pebrel/pull/523))
- Improved: Release metadata follows the full history from v2.1.1 through the unpublished 2.1.2 installation candidate to v2.2.0, including the prior release checksum backfill, product/Android versions and bilingual notes. [Full commit comparison](https://github.com/Kuddev/pebrel/compare/v2.1.1...v2.2.0) covers 133 non-merge commits and 124 integration merges; related iterations are consolidated here. ([#432](https://github.com/Kuddev/pebrel/pull/432), [#500](https://github.com/Kuddev/pebrel/pull/500))
- Improved: Tagged publication requires the complete five-platform native suite, package/runtime evidence and the complete verified asset set before exposing a public stable release.

#### Fixed

- Fixed: SSH port inputs render inside the dialog content area, accept pointer/keyboard editing and use the edited values; listener accept failures no longer permanently terminate forwarding. ([#280](https://github.com/Kuddev/pebrel/pull/280))
- Fixed: WSL-related splits, duplicated tabs, file/Git helpers and runtime execution retain the pane's actual distribution, explicit user and guest directory, including bare `wsl` launches after the system default changes. Parsing stops at guest-command boundaries and preserves the command's own arguments. ([#351](https://github.com/Kuddev/pebrel/pull/351))
- Fixed: WSL helpers use direct `--exec` argument boundaries, preserving quoted arguments and trailing backslashes. Unsupported quoted startup directories return a specific error instead of being rewritten or interpreted as shell commands. ([#351](https://github.com/Kuddev/pebrel/pull/351))
- Fixed: Theme-package fields have clear labels and a compact mode selector; editor actions remain reachable in narrow windows. ([#441](https://github.com/Kuddev/pebrel/pull/441))
- Fixed: Theme previews remain visible when scrolling theme choices and restore the selected appearance when transient preview ends. ([#443](https://github.com/Kuddev/pebrel/pull/443))
- Fixed: Backup-provider rows and wizard steps allow long titles and wrapped descriptions to remain visible in narrow layouts. ([#442](https://github.com/Kuddev/pebrel/pull/442))
- Fixed: Encrypted command backups include saved commands, and an open command manager refreshes after restoration or undo. The scope description is updated across the existing language catalogs. ([#448](https://github.com/Kuddev/pebrel/pull/448))
- Fixed: Closing the final tab preserves an enabled background-resident workspace and its consistent empty-window/session state. ([#446](https://github.com/Kuddev/pebrel/pull/446))
- Fixed: Streamed emoji components such as variation selectors, skin tones, regional indicators and joined sequences update the same terminal cluster with the correct cell width, wrapping and continuation behavior. ([#451](https://github.com/Kuddev/pebrel/pull/451))
- Fixed: Each PowerShell prompt wrapper keeps its original prompt owner, including virtual-environment activation/deactivation and repeated initialization. Only the outer wrapper publishes completion/status protocol markers, preserving original prompt effects and exit status. ([#453](https://github.com/Kuddev/pebrel/pull/453))
- Fixed: Duplicating a terminal tab reconstructs the complete nested split tree, split ratios and focused pane, preserving each pane's launch identity and directory while allocating independent pane/session identities. ([#455](https://github.com/Kuddev/pebrel/pull/455))
- Fixed: Configured startup directories apply both on cold start and when opening another window in a resident application, while explicit launch directory choices retain precedence. ([#485](https://github.com/Kuddev/pebrel/pull/485), [#492](https://github.com/Kuddev/pebrel/pull/492))
- Fixed: Owned Windows helper processes are attached to their cleanup job before they can run or spawn descendants, closing the fast-child race in cancellation and resource cleanup. ([#470](https://github.com/Kuddev/pebrel/pull/470))
- Fixed: The terminal paste menu displays its intended icon. ([#487](https://github.com/Kuddev/pebrel/pull/487))
- Fixed: Relay deployment reuses the shared SSH private-key reader and passphrase rules, and can add a saved key-authenticated host directly from the setup flow. ([#488](https://github.com/Kuddev/pebrel/pull/488), [#490](https://github.com/Kuddev/pebrel/pull/490))
- Fixed: Offline relay kits contain the installer and required packaging inputs; notices are collected only from resolved dependencies, and kit/APK evidence verifies matching native binaries, source identity and license content. ([#489](https://github.com/Kuddev/pebrel/pull/489))
- Fixed: Unchanged managed hook reconciliation preserves configuration bytes and hook positions, avoiding unnecessary rewrites while retaining edited-entry ownership checks and duplicate repair. ([#491](https://github.com/Kuddev/pebrel/pull/491))
- Fixed: Active-session probing resolves symbolic-link rollout directories before matching session paths. ([#497](https://github.com/Kuddev/pebrel/pull/497))
- Fixed: Phone terminal swipes reach the native wheel/input routing path. Momentum, gesture cancellation and target ownership behave consistently when detaching or switching terminals. ([#498](https://github.com/Kuddev/pebrel/pull/498))
- Fixed: Ordinary phone terminal history scrolls independently of the desktop viewport, with bounded paging, preserved anchors through reflow and stale-frame cancellation. Alternate-screen applications retain their native input behavior. ([#519](https://github.com/Kuddev/pebrel/pull/519))
- Fixed: Offline relay state no longer interferes with LAN pairing; refreshing or changing LAN addresses does not restart a healthy relay route. ([#522](https://github.com/Kuddev/pebrel/pull/522))
- Fixed: WSL native editor queries survive Win32 input mode, and valid visible completion candidates remain available during asynchronous directory refresh. ([#504](https://github.com/Kuddev/pebrel/pull/504))
- Fixed: Translated short-choice settings retain readable segmented capsules instead of falling back to dropdowns because of fixed widths; groups wrap together when needed. ([#505](https://github.com/Kuddev/pebrel/pull/505))
- Fixed: Restored PowerShell sessions refresh obsolete managed bootstrap references before launch. Managed scripts are identified by release and content while user-supplied launch commands retain their own settings. ([#514](https://github.com/Kuddev/pebrel/pull/514))
- Fixed: Windows day/night transitions capture composited client pixels; rapid reversal, resize, scale changes, focus loss and capture failure clear or replace temporary images within the existing resource limits. ([#506](https://github.com/Kuddev/pebrel/pull/506))
- Fixed: The background shader compiler resolves from its own source directory, avoiding the incorrect module path in the integrated build. ([#501](https://github.com/Kuddev/pebrel/pull/501))
- Fixed: Native CI applies the intended optimization profile to the media acceptance package, preserving media verification without the incorrect package override. ([#501](https://github.com/Kuddev/pebrel/pull/501))
- Fixed: Conformance launches isolate their runtime identity from the parent application and normalize temporary Windows paths so tests reach the intended instance. ([#507](https://github.com/Kuddev/pebrel/pull/507), [#508](https://github.com/Kuddev/pebrel/pull/508))
- Fixed: The source-name checker decodes added UTF-8 source independently of potentially truncated Git diff hunk headers, while still rejecting invalid added text and retaining its positive/negative fixtures.
- Fixed: Release-pipeline follow-up: the Android archive builder is isolated from the enclosing application Git tag. The v2.2.0 APK and matching relay kit were rebuilt from the unchanged release source and passed 184 unit tests and 24 instrumented tests, with no skipped tests; the tag and desktop packages remain unchanged.

### 中文

#### 新增

- 新增：与窗格会话绑定的 SSH 本地端口转发，提供 Ports 入口和本地/远端端口编辑对话框；仅监听本地回环地址，限制并发连接，接收连接出错后重试，并在所属会话退出时清理。 ([#280](https://github.com/Kuddev/pebrel/pull/280))
- 新增：已确认的本地 Windows 管理员会话显示静态盾牌，位于程序或 Agent 图标及标签名之前，尺寸与任务图标一致并带悬停说明；SSH 和 WSL 保持各自会话身份。对应 [#436](https://github.com/Kuddev/pebrel/issues/436)。 ([#449](https://github.com/Kuddev/pebrel/pull/449))
- 新增：自定义主题的背景图片选择、不透明度、适配方式、对齐和窗口模糊控件，并提供跟随当前编辑草稿的实时预览。 ([#437](https://github.com/Kuddev/pebrel/pull/437))
- 新增：可携带原生主题 JSON、静态背景图、可选预览图、作者、许可证和版本信息的主题 ZIP；导入后添加到本地主题库，应用主题仍由用户单独操作。 ([#438](https://github.com/Kuddev/pebrel/pull/438))
- 新增：`pebrel theme pack`、`check`、`import`、`limits` 命令，提供 JSON 结果、对应退出码及 Bash/Zsh/Fish 补全；相对图片路径以主题 JSON 所在目录解析。 ([#440](https://github.com/Kuddev/pebrel/pull/440))
- 新增：主题编辑器内的 ZIP 导入、导出对话框，支持预先检查压缩包、填写包信息、确认操作，以及继续编辑已安装主题。 ([#441](https://github.com/Kuddev/pebrel/pull/441))
- 新增：Windows 视频及流式 GIF 背景，明确区分图片、视频和 GIF 来源；播放限制解码、帧和 GPU 资源，并随窗口可见性及活动状态调度。 ([#501](https://github.com/Kuddev/pebrel/pull/501))
- 新增：颗粒、霓虹漩涡、极光飘带、流动丝绸背景预设及本地 WGSL 背景文件；效果需要显式开启，仅保存文件路径不会启动执行。 ([#501](https://github.com/Kuddev/pebrel/pull/501))
- 新增：在具备对应原生能力的 Windows、Linux Vulkan 和 macOS Metal 窗口中运行有序 WGSL 终端后处理；支持最多八个文件、八个片段处理阶段，显式重新加载、独立启用及关闭/仅聚焦/始终动画策略。 ([#513](https://github.com/Kuddev/pebrel/pull/513))
- 新增：终端效果可读取可见终端纹理、视口、单调时间、焦点、当前/前一光标及解析后的 256 色调色板，并提供光标拖尾和扫描线/暗角示例；文字保持原生像素分辨率，补全和输入法预编辑层随后绘制。 ([#513](https://github.com/Kuddev/pebrel/pull/513))
- 新增：Windows 日夜主题切换的短时圆形揭示过渡，以及设置搜索框从中心展开的焦点反馈；减少动效时即时切换，客户区捕获未就绪时仍保持正常主题切换。 ([#506](https://github.com/Kuddev/pebrel/pull/506))
- 新增：依据 PSReadLine、Bash Readline、Zsh ZLE 的原生编辑缓冲和真实光标生成补全，并接入已声明能力的 WSL/SSH 启动环境；查询保留用户按键绑定，区分实际输入与 Shell 预测文字。 ([#469](https://github.com/Kuddev/pebrel/pull/469), [#473](https://github.com/Kuddev/pebrel/pull/473))
- 新增：按光标位置提供 Git 显式跟踪选项、已配置远端、分支、引用及 push/pull/fetch 参数角色补全，元数据来自当前选定的本地、WSL 或已认证 SSH 环境。 ([#465](https://github.com/Kuddev/pebrel/pull/465), [#466](https://github.com/Kuddev/pebrel/pull/466), [#467](https://github.com/Kuddev/pebrel/pull/467))
- 新增：按所选包提供 npm、pnpm、Yarn 工作区及脚本补全，支持工作区名称/路径、已支持的筛选器、依赖选择和对应包管理器的脚本集合；本地与远端工程共用选择规则。 ([#468](https://github.com/Kuddev/pebrel/pull/468))
- 新增：随 Android APK 提供同版本离线中转安装包与安装指引，包含 Linux x64/ARM64 程序、下载入口、产品及依赖许可证、源码身份和校验值验证。 ([#489](https://github.com/Kuddev/pebrel/pull/489))
- 新增：运行时与手机桥接的有界 `pane.scroll` 输入和分页 `screen_history` 读取，校验屏幕格坐标、携带历史身份，并同步更新协议 schema，支撑手机终端视口。 ([#498](https://github.com/Kuddev/pebrel/pull/498), [#519](https://github.com/Kuddev/pebrel/pull/519))

#### 改进

- 改进：主题预览复用已准备图片，丢弃过期加载，并在编辑器关闭时释放所属资源；文件选择和主题包结果绑定原草稿，导入导出在界面线程之外执行。 ([#437](https://github.com/Kuddev/pebrel/pull/437), [#441](https://github.com/Kuddev/pebrel/pull/441))
- 改进：主题包安装前校验实际字节限制、声明文件、资源哈希和可携带路径；静态图片导入导出共用规则，该包格式不激活或安装动画、视频及着色器。 ([#438](https://github.com/Kuddev/pebrel/pull/438), [#440](https://github.com/Kuddev/pebrel/pull/440), [#441](https://github.com/Kuddev/pebrel/pull/441))
- 改进：背景解码、窗口材质与终端效果控制器明确资源归属并共享资源预算；中途引入的重复原生视觉抽象已回退，最终保留的原生适配器沿用现有界面生命周期。 ([#501](https://github.com/Kuddev/pebrel/pull/501), [#513](https://github.com/Kuddev/pebrel/pull/513))
- 改进：效果可用性跟随当前窗口后端；不支持的窗口保留已保存来源的编辑与关闭操作，动画调度遵循焦点、可见性及显式播放策略。 ([#513](https://github.com/Kuddev/pebrel/pull/513))
- 改进：终端效果的文件顺序、重新加载和播放设置集中到“高级效果”；自定义背景控件按需显示，保留已保存的启用状态及播放选择。 ([#505](https://github.com/Kuddev/pebrel/pull/505))
- 改进：手机远程设置将网卡地址、端口和刷新操作放在同一行；下拉框单独响应悬停，端口聚焦时细线从中心展开，自动端口显示实际值但不保存成固定端口，配置中转和暂停按钮与备份页保持一致留白。 ([#521](https://github.com/Kuddev/pebrel/pull/521))
- 改进：手机滚轮回执避免序列化完整工作区快照；连续滚动保留惯性，并在输入归属、附着状态或活动目标改变时停止。 ([#498](https://github.com/Kuddev/pebrel/pull/498), [#519](https://github.com/Kuddev/pebrel/pull/519))
- 改进：流式 emoji 续写状态保持内联并按需初始化，普通 BMP 文本沿用原输入路径；实现配有针对性的正确性及成本核验。 ([#451](https://github.com/Kuddev/pebrel/pull/451))
- 改进：Git 和工程元数据查询通过所属后台进程或 SSH 通道执行，限制时间及输出，支持取消并按连接区分缓存；发现命令不注入交互终端，也不复用其他连接的结果。 ([#467](https://github.com/Kuddev/pebrel/pull/467), [#468](https://github.com/Kuddev/pebrel/pull/468), [#470](https://github.com/Kuddev/pebrel/pull/470))
- 改进：WSL 启动参数解析、来宾身份及目录继承统一使用共享规则；本轮曾加入的 Zsh 启动接管与来宾 Shell 探测已移出发行内容，保留来宾默认 Shell 和既有启动归属。 ([#351](https://github.com/Kuddev/pebrel/pull/351))
- 改进：SSH 转发的审阅与回归覆盖原生快捷键、对话框输入命中区域和修改后的端口值；截图及探针调整用于审阅，不另列为已交付界面功能。 ([#280](https://github.com/Kuddev/pebrel/pull/280))
- 改进：原生回归在指针操作前显示真实控件，保留测试窗口与绘制资源，复用提示符及视口工具，保留元数据获取诊断，并隔离共享设置/Git 资源；覆盖分屏复制、启动目录、键盘布局切换、设置事件路由及手机滚动。 ([#476](https://github.com/Kuddev/pebrel/pull/476), [#495](https://github.com/Kuddev/pebrel/pull/495), [#496](https://github.com/Kuddev/pebrel/pull/496), [#508](https://github.com/Kuddev/pebrel/pull/508))
- 改进：PowerShell 提示符回归覆盖 Conda、真实 Python 虚拟环境、重复包装及普通函数的状态语义；仅用于贡献者排查的诊断工作流已从最终发行树移除。 ([#453](https://github.com/Kuddev/pebrel/pull/453))
- 改进：主题包、终端效果、补全、WSL 和媒体文档记录最终保留的接口及验证边界；主题格式诊断和测试命名更明确，配套导入顺序及格式修正保留原行为。 ([#523](https://github.com/Kuddev/pebrel/pull/523))
- 改进：发布元数据覆盖 v2.1.1 经未公开的 2.1.2 安装候选到 v2.2.0 的完整历史，包括上一版校验值回填、产品/Android 版本及双语说明；[完整提交对比](https://github.com/Kuddev/pebrel/compare/v2.1.1...v2.2.0) 包含 133 个非合并提交与 124 个整合提交，相关迭代在本说明中合并表述。 ([#432](https://github.com/Kuddev/pebrel/pull/432), [#500](https://github.com/Kuddev/pebrel/pull/500))
- 改进：标签发布在公开稳定版之前要求五平台完整原生测试、打包与运行证据，以及完整资产集合校验全部通过。

#### 修复

- 修复：SSH 端口输入框正确绘制在对话框内容区，支持鼠标和键盘编辑并使用修改后的值；监听器接收连接失败后不再永久停止转发。 ([#280](https://github.com/Kuddev/pebrel/pull/280))
- 修复：WSL 分屏、标签复制、文件/Git 辅助命令及运行时执行保留窗格实际使用的发行版、显式用户和来宾目录，包括系统默认发行版改变后的裸 `wsl` 启动；参数解析在来宾命令边界停止，保留命令自己的参数。 ([#351](https://github.com/Kuddev/pebrel/pull/351))
- 修复：WSL 辅助命令使用直接 `--exec` 参数边界，保留参数内部引号和末尾反斜杠；不支持的含引号启动目录返回明确错误，避免改写目录或将其解释为 Shell 命令。 ([#351](https://github.com/Kuddev/pebrel/pull/351))
- 修复：主题包字段补齐清晰标签并保持紧凑模式选择器，主题编辑操作在窄窗口中仍可访问。 ([#441](https://github.com/Kuddev/pebrel/pull/441))
- 修复：滚动主题选项时预览保持可见，临时预览结束后恢复选定外观。 ([#443](https://github.com/Kuddev/pebrel/pull/443))
- 修复：备份服务行和向导步骤在窄布局下保留长标题及换行说明，避免内容被压缩或遮挡。 ([#442](https://github.com/Kuddev/pebrel/pull/442))
- 修复：加密命令备份包含已保存命令，恢复或撤销后已打开的命令管理器同步刷新，并更新现有语言目录中的备份范围说明。 ([#448](https://github.com/Kuddev/pebrel/pull/448))
- 修复：关闭最后一个标签后保留已启用的后台驻留工作区，并保持空窗口及会话状态一致。 ([#446](https://github.com/Kuddev/pebrel/pull/446))
- 修复：流式输入中的变体选择符、肤色、区域指示符及连接序列更新同一 emoji 字素簇，正确处理终端格宽、换行和续写。 ([#451](https://github.com/Kuddev/pebrel/pull/451))
- 修复：每层 PowerShell 提示符包装保留自己的原始提示符归属，覆盖虚拟环境激活/退出和重复初始化；仅最外层发送补全及状态协议标记，保留原提示符副作用和退出状态。 ([#453](https://github.com/Kuddev/pebrel/pull/453))
- 修复：复制终端标签时重建完整嵌套分屏树、分屏比例和焦点窗格，保留各窗格启动身份及目录，并为副本分配独立窗格和会话身份。 ([#455](https://github.com/Kuddev/pebrel/pull/455))
- 修复：配置的启动目录同时用于冷启动和驻留应用再次开窗，显式指定的启动目录仍保持优先级。 ([#485](https://github.com/Kuddev/pebrel/pull/485), [#492](https://github.com/Kuddev/pebrel/pull/492))
- 修复：Windows 辅助子进程在运行或创建后代前先加入所属清理作业，修复快速子进程导致取消和资源清理失去归属的竞态。 ([#470](https://github.com/Kuddev/pebrel/pull/470))
- 修复：终端粘贴菜单缺少图标的问题。 ([#487](https://github.com/Kuddev/pebrel/pull/487))
- 修复：中转部署复用共享 SSH 私钥读取器及口令规则，并支持在配置流程中直接添加使用密钥认证的已保存主机。 ([#488](https://github.com/Kuddev/pebrel/pull/488), [#490](https://github.com/Kuddev/pebrel/pull/490))
- 修复：离线中转包补齐安装器及必需打包输入，仅收集实际解析依赖的许可证，并通过安装包/APK 证据核对原生程序、源码身份和许可证内容。 ([#489](https://github.com/Kuddev/pebrel/pull/489))
- 修复：托管 hook 内容未变化时保留配置原始字节及 hook 位置，避免无谓改写，同时保留被编辑条目的归属检查和重复条目修复。 ([#491](https://github.com/Kuddev/pebrel/pull/491))
- 修复：活动会话探测在匹配会话路径前解析符号链接形式的 rollout 目录。 ([#497](https://github.com/Kuddev/pebrel/pull/497))
- 修复：手机终端滑动接入原生滚轮及输入路由，脱离或切换终端时一致处理惯性、手势取消和目标归属。 ([#498](https://github.com/Kuddev/pebrel/pull/498))
- 修复：手机普通终端历史独立于桌面视口滚动，采用有界分页，在重排后保留阅读锚点并取消过期帧；备用屏幕应用保留原生输入行为。 ([#519](https://github.com/Kuddev/pebrel/pull/519))
- 修复：中转离线状态不再干扰局域网配对，刷新或更改局域网地址不会重启健康的中转连接。 ([#522](https://github.com/Kuddev/pebrel/pull/522))
- 修复：WSL 原生编辑器查询在 Win32 输入模式下不再丢失，异步目录刷新期间保留有效的可见补全候选。 ([#504](https://github.com/Kuddev/pebrel/pull/504))
- 修复：翻译后的短选项不再因固定宽度退回下拉框，分段胶囊保持可读，并在空间不足时整组换行。 ([#505](https://github.com/Kuddev/pebrel/pull/505))
- 修复：恢复的 PowerShell 会话在启动前刷新过期托管脚本引用；托管脚本按发行版本及内容标识，用户自定义启动命令保留自身设置。 ([#514](https://github.com/Kuddev/pebrel/pull/514))
- 修复：Windows 日夜切换捕获已合成的客户区像素；快速反向切换、缩放、比例变化、失焦或捕获失败时，在现有资源限制内清理或替换临时画面。 ([#506](https://github.com/Kuddev/pebrel/pull/506))
- 修复：背景着色器编译模块从自身源码目录解析，修复整合构建中的模块路径错误。 ([#501](https://github.com/Kuddev/pebrel/pull/501))
- 修复：原生 CI 为媒体验收包应用正确的优化配置，修复错误包级覆盖并保留媒体验证。 ([#501](https://github.com/Kuddev/pebrel/pull/501))
- 修复：运行验收启动隔离父应用的运行时身份，并规范化 Windows 临时路径，使测试指向预期实例。 ([#507](https://github.com/Kuddev/pebrel/pull/507), [#508](https://github.com/Kuddev/pebrel/pull/508))
- 修复：源码名称检查独立解码新增 UTF-8 内容，避免 Git diff hunk 标题在多字节边界截断导致误报，同时保留非法新增文本检查及正反用例。
- 修复：发布流程后续修正：Android 解压源码构建与外层应用 Git 标签隔离；v2.2.0 APK 和配套中转包仍从原发布源码构建，184 项单测、24 项模拟器测试通过且无跳过，版本标签及桌面包保持不变。

### Contributors

<p>
  <a href="https://github.com/WilliamWang1721"><img src="https://github.com/WilliamWang1721.png?size=96" width="48" height="48" alt="WilliamWang1721" title="WilliamWang1721" /></a>
  <a href="https://github.com/MomentDerek"><img src="https://github.com/MomentDerek.png?size=96" width="48" height="48" alt="MomentDerek" title="MomentDerek" /></a>
  <a href="https://github.com/azzliang6"><img src="https://github.com/azzliang6.png?size=96" width="48" height="48" alt="azzliang6" title="azzliang6" /></a>
  <a href="https://github.com/Kuddev"><img src="https://github.com/Kuddev.png?size=96" width="48" height="48" alt="Kuddev" title="Kuddev" /></a>
</p>

[@WilliamWang1721](https://github.com/WilliamWang1721) · [@MomentDerek](https://github.com/MomentDerek) · [@azzliang6](https://github.com/azzliang6) · [@Kuddev](https://github.com/Kuddev)

Thank you for the 47 PRs included in this release. PR links appear beside the corresponding changes above.
感谢以上贡献者参与本次发行纳入的 47 个 PR，完整 PR 链接已标在上方对应改动后。

---

**SHA256**

- `Pebrel-v2.2.0-linux-x64-preview.AppImage`: `2b32cf9d4409bc70d843b6408348aaded2c2ec9deff6f69f6987575331771523`
- `Pebrel-v2.2.0-linux-x64-preview.deb`: `f311062bc18c95f9386f92a8781f8724fbb062ed8f0f26793be47d640bfc11f3`
- `Pebrel-v2.2.0-linux-x64-preview.tar.gz`: `fdcfec88cc917bfa74cba453815112eb82a1bbd150a596570ed0953d8b7d1c9d`
- `Pebrel-v2.2.0-macos-arm64-preview.dmg`: `29dcdafb761d742e25221dd9589377e8646bc2511923da1ffde9ef47aceef224`
- `Pebrel-v2.2.0-macos-x64-preview.dmg`: `01e1af358ed38f840fd72a253e12be82f0f25fbeb20e52b2a6c64488b36e83c2`
- `Pebrel-v2.2.0-windows-x64.zip`: `20023c035d7aa28680345c0049781b03a0c6a430cfdf5ebf8b3bd3d04ebf4c62`
- `Pebrel-v2.2.0-windows-x64-setup.exe`: `6d9becba6a171bcf405f93c05dd73336a2a88079e5baaf643071646966a726bf`
- `Pebrel-v2.2.0-windows-arm64.zip`: `780fa61cd4260b6e8a1be9ac4e6e030bcc5df90ebcb4dc9f429551c0255c5a8b`
- `Pebrel-v2.2.0-windows-arm64-setup.exe`: `2468bbad526938d9e0060a37dd81756107e4ed0c3d96056164fe455e0711f92f`
- `Pebrel-v2.2.0-android-universal-preview.apk`: `9468f97673f9cb9c853e10841740ec04fa228e90bba3ce19ba72b65fe7c94f5e`
- `Pebrel-v2.2.0-relay-manual.tar.gz`: `cb4b5cb08fd35054c1be2ade7afe236d612924f2bcb4f24bb94ca3abd899b06a`

## 2.1.2 - 2026-10-07

Installation candidate. Packages are built from one recorded source commit; publication as a GitHub Release is a separate step.

安装候选版本。配套安装包固定从同一源码提交构建；发布 GitHub Release 是独立步骤。

### English

#### Added

- Added pane-scoped local SSH port forwarding, with bounded connections and cleanup when the owning session exits.
- Added a static Windows administrator shield before the program/AI icon and tab name. The shield matches the task icon size and includes a hover description; SSH and WSL panes are not marked as local Windows administrator sessions. Addresses [#436](https://github.com/Kuddev/pebrel/issues/436).
- Added wallpaper controls and live preview for custom themes, plus portable ZIP import/export for image themes from the theme editor and command line.
- Added Windows video/GIF backgrounds and explicitly enabled WGSL background and terminal effects, with user-controlled effect ordering and activation.
- Added a matching offline relay installer archive and installation instructions alongside the Android package.

#### Fixed

- Fixed short-choice settings, including completion mode, reverting to dropdowns when translated labels exceeded a fixed width. Capsules keep readable choices and wrap as a group when needed.
- Fixed WSL editor queries being lost in Win32 input mode and completion menus disappearing during background directory refresh; valid candidates remain selectable while the same input is refreshed.
- Fixed Android remote-terminal swipes stopping at the current picture instead of reaching the desktop terminal. Authorized scrolling now follows the desktop's mouse, alternate-screen and scrollback behavior, and the phone reads the resulting viewport. Both phone and desktop require this version; phone-only reflow remains a local reading mode.
- Fixed relay deployment omitting the private-key reader used by ordinary SSH connections. Key passphrases and unencrypted keys use the appropriate input rules, and a key-authenticated host can be added directly from relay installation.
- Fixed configured startup directories being ignored on cold starts and when opening another window in a resident application.
- Fixed tab duplication losing nested split layouts. Preserved each WSL pane's distribution, user, arguments and guest directory when creating related panes or tabs.
- Fixed saved commands being omitted from encrypted backups and stale command lists remaining after restoration.
- Fixed leaving a Python virtual environment failing to restore the original PowerShell prompt.
- Fixed streamed emoji sequences allocating inconsistent terminal cells while keeping composition state bounded.
- Fixed closing the last tab terminating a workspace that should remain resident in the background.
- Fixed the theme preview disappearing when scrolling theme choices, backup-provider content clipping in narrow layouts, and the terminal paste menu's missing icon.
- Fixed unchanged managed hook configuration being rewritten, and improved native session identification when the active conversation directory is reached through symbolic links.

#### Improved

- Grouped custom terminal effect files, reloading and playback policy under Advanced effects. Custom background files appear on demand, without changing saved activation or playback settings.
- Improved completion at the actual editor caret for Git arguments, remotes, branches and workspace scripts, using the selected local, WSL or SSH execution environment rather than unrelated host metadata.
- Kept mobile scroll acknowledgements compact instead of rebuilding a full window/tab snapshot for every wheel event. Existing frame-size, input-queue and no-replay limits remain in effect.

### 中文

#### 新增

- 新增：与窗格会话绑定的 SSH 本地端口转发，限制并发连接，并在所属会话退出时清理。
- 新增：Windows 管理员盾牌置于程序／AI 图标与标签名之前，与任务图标同尺寸，并提供悬停说明；SSH 与 WSL 窗格不标记为本机 Windows 管理员会话。对应 [#436](https://github.com/Kuddev/pebrel/issues/436)。
- 新增：自定义主题的壁纸设置与即时预览，以及主题编辑器和命令行中的图片主题 ZIP 导入、导出。
- 新增：Windows 视频／GIF 背景，以及需要显式开启的 WGSL 背景与终端效果；效果顺序及是否启用均由用户控制。
- 新增：随 Android 安装包提供同版本离线中转安装压缩包与安装指引。

#### 修复

- 修复：补齐模式等短选项因翻译文案超出固定宽度而退回下拉框的问题；胶囊保留完整选项，空间不足时整组换行。
- 修复：WSL 在 Win32 输入模式下丢失编辑器查询，以及后台目录刷新导致补齐菜单消失的问题；同一输入刷新期间，已有效的候选仍可选择。
- 修复：Android 远程终端滑动停留在当前画面，没有传到桌面终端的问题。授权后的滚动沿用桌面的鼠标接管、备用屏与历史回滚行为，手机显示滚动后的视口。手机和桌面均需更新至本版本；手机重排阅读模式仍使用本地滚动。
- 修复：中转部署遗漏普通 SSH 连接使用的私钥读取器。密钥口令和未加密私钥采用对应的输入规则，并可直接在中转安装页面添加密钥认证主机。
- 修复：冷启动以及应用驻留后再次开窗时忽略指定启动目录的问题。
- 修复：复制标签丢失嵌套分屏布局的问题；创建相关窗格或标签时保留各 WSL 窗格的发行版、用户、参数与来宾目录。
- 修复：加密备份遗漏保存命令，以及恢复后命令列表未及时更新的问题。
- 修复：退出 Python 虚拟环境后未恢复原 PowerShell 提示符的问题。
- 修复：流式组合 emoji 的终端格分配不一致问题，同时保持组合状态的内存边界。
- 修复：关闭最后一个标签时，原本应后台驻留的工作区被结束的问题。
- 修复：滚动主题列表时预览消失、窄布局中的备份服务内容裁切，以及终端粘贴菜单缺少图标的问题。
- 修复：未变化的托管 hook 配置被重复改写；改进通过符号链接访问活动会话目录时的原生会话识别。

#### 改进

- 改进：自定义终端效果文件、重新加载和播放策略收进“高级效果”；自定义背景文件按需展示，保留已保存的启用状态和播放设置。
- 改进：依据实际编辑缓冲与光标位置补全 Git 参数、远端、分支及工作区脚本，使用选定的本地、WSL 或 SSH 执行环境，而非无关的宿主元数据。
- 改进：手机滚轮回执保持精简，不再为每次滑动重建整窗和标签状态快照；保留既有画面大小、输入队列及不重放限制。

### Contributors

| Contributor | Contributions |
| --- | --- |
| [<img src="https://avatars.githubusercontent.com/u/140129782?u=febdc34cca0b41f2d017adfbe7e59b92505bcfe6&v=4" width="48" height="48" alt="WilliamWang1721" /><br />WilliamWang1721](https://github.com/WilliamWang1721) | SSH forwarding, administrator indicators, terminal and workspace fixes ([#280](https://github.com/Kuddev/pebrel/pull/280), [#449](https://github.com/Kuddev/pebrel/pull/449), [#451](https://github.com/Kuddev/pebrel/pull/451), [#453](https://github.com/Kuddev/pebrel/pull/453), [#455](https://github.com/Kuddev/pebrel/pull/455), [#448](https://github.com/Kuddev/pebrel/pull/448), [#446](https://github.com/Kuddev/pebrel/pull/446), [#443](https://github.com/Kuddev/pebrel/pull/443)) |
| [<img src="https://avatars.githubusercontent.com/u/40252940?v=4" width="48" height="48" alt="MomentDerek" /><br />MomentDerek](https://github.com/MomentDerek) | WSL pane launch identity and guest-directory preservation ([#351](https://github.com/Kuddev/pebrel/pull/351)) |
| [<img src="https://avatars.githubusercontent.com/u/112920194?v=4" width="48" height="48" alt="azzliang6" /><br />azzliang6](https://github.com/azzliang6) | Configured cold-start directory ([#485](https://github.com/Kuddev/pebrel/pull/485)) |
| [<img src="https://avatars.githubusercontent.com/u/292709043?v=4" width="48" height="48" alt="Kuddev" /><br />Kuddev](https://github.com/Kuddev) | Mobile scrolling, relay deployment, completion, theme packages and release integration ([#504](https://github.com/Kuddev/pebrel/pull/504), [#498](https://github.com/Kuddev/pebrel/pull/498), [#488](https://github.com/Kuddev/pebrel/pull/488), [#490](https://github.com/Kuddev/pebrel/pull/490), [#489](https://github.com/Kuddev/pebrel/pull/489), [#497](https://github.com/Kuddev/pebrel/pull/497), [#492](https://github.com/Kuddev/pebrel/pull/492), [#491](https://github.com/Kuddev/pebrel/pull/491), [#465](https://github.com/Kuddev/pebrel/pull/465), [#466](https://github.com/Kuddev/pebrel/pull/466), [#467](https://github.com/Kuddev/pebrel/pull/467), [#468](https://github.com/Kuddev/pebrel/pull/468), [#469](https://github.com/Kuddev/pebrel/pull/469), [#473](https://github.com/Kuddev/pebrel/pull/473), [#437](https://github.com/Kuddev/pebrel/pull/437), [#438](https://github.com/Kuddev/pebrel/pull/438), [#440](https://github.com/Kuddev/pebrel/pull/440), [#441](https://github.com/Kuddev/pebrel/pull/441)) |

---

**SHA256**

- `Pebrel-v2.1.2-linux-x64-preview.AppImage`: `PENDING FINAL BUILD`
- `Pebrel-v2.1.2-linux-x64-preview.deb`: `PENDING FINAL BUILD`
- `Pebrel-v2.1.2-linux-x64-preview.tar.gz`: `PENDING FINAL BUILD`
- `Pebrel-v2.1.2-macos-arm64-preview.dmg`: `PENDING FINAL BUILD`
- `Pebrel-v2.1.2-macos-x64-preview.dmg`: `PENDING FINAL BUILD`
- `Pebrel-v2.1.2-windows-x64.zip`: `PENDING FINAL BUILD`
- `Pebrel-v2.1.2-windows-x64-setup.exe`: `PENDING FINAL BUILD`
- `Pebrel-v2.1.2-windows-arm64.zip`: `PENDING FINAL BUILD`
- `Pebrel-v2.1.2-windows-arm64-setup.exe`: `PENDING FINAL BUILD`
- `Pebrel-v2.1.2-android-universal-preview.apk`: `PENDING FINAL BUILD`
- `Pebrel-v2.1.2-relay-manual.tar.gz`: `PENDING FINAL BUILD`

## 2.1.1 - 2026-10-01

### English

#### Added

- Added a searchable dropdown for Chinese terminal fonts, with independent font-family and fallback choices from the English terminal font.
- Added direct entry for terminal and interface font sizes: click the size, type a value, and press Enter or leave the field to apply; Escape cancels.

#### Improved

- Refined settings layout with clearer group headings, consistent control alignment, tighter density options and compact segmented selectors. Ghost and outline buttons retain comfortable click areas, and dropdown triggers and menu items provide hover feedback. The title bar keeps its standard height in both density modes.
- Made Nord Light the default light theme. Paper is now presented as Warm Sand and Glass Light as Slate Light; existing saved theme names remain compatible. Nord retains solid primary buttons, while other themes use softer primary fills.
- Simplified backup sections with spacing between headings and content, without heading underlines or enclosing cards.

#### Fixed

- Fixed SSH host form choices on Android not aligning to the right edge. Terminal mode, authentication method, and group selectors now share the form's trailing alignment while labels remain on the left.
- Fixed settings segmented selectors losing their capsule shape and making the selected option hard to distinguish. An inset thumb follows the current theme's surface and text colors and slides smoothly between choices, including rapid switching. A subtle edge distinguishes selection without internal divider lines. Settings rows keep their normal background on hover, while individual controls retain interaction feedback.
- Fixed the Android local terminal showing only a dollar prompt without its working directory. The default prompt now follows directory changes, while a custom prompt in the user's `.mkshrc` still takes precedence.
- Fixed backup connection errors being clipped by the storage card and password help competing with controls for space. Error details remain fully visible, and password help has its own line below the action row.
- Centered the theme name, appearance label and text-color swatches beneath the theme preview.
- Fixed terminal inline formulas such as `$0$`, `$E$`, and polynomial expressions remaining as source text or consuming neighboring formulas. Mathematical line breaks in dollar-delimited formulas are recognized within bounded scans, while shell variables and ordinary prose remain literal. Addresses [#420](https://github.com/Kuddev/pebrel/issues/420).

### 中文

#### 新增

- 新增：中文终端字体支持可搜索的下拉列表，字体及回退字体选择与英文终端字体独立保存。
- 新增：终端与界面字号支持点击数值直接输入，按 Enter 或移开焦点应用，按 Escape 取消。

#### 改进

- 改进：设置页采用更清晰的分组标题与统一控件对齐，收紧密度档位及分段选择器；幽灵按钮和描边按钮保留完整点击区域，下拉触发器及菜单项提供悬停反馈。两档密度均保留标准顶部栏高度。
- 改进：默认浅色主题改为 Nord Light，Paper 显示为 Warm Sand，Glass Light 显示为 Slate Light，兼容已有配置中的主题名称。Nord 保留实心主按钮，其他主题采用柔和的浅色主按钮。
- 改进：备份区块通过标题与内容间的留白分组，去除标题下横线及区块外框。

#### 修复

- 修复：Android SSH 主机表单的选项组未靠右对齐的问题，终端模式、认证方式和分组选择器统一对齐表单右侧，标签保持在左侧。
- 修复：设置页分段选择器丢失胶囊外观且选中项难以辨认的问题。选中滑块与轨道之间保留间距，使用当前主题的表面色和文字色，以轻微边缘区分状态并平滑移动；快速切换也从当前位置衔接，不显示内部直线分隔。设置项整行悬停保持页面底色，具体控件保留操作反馈。
- 修复：Android 本地终端提示符只显示美元符号、不显示当前路径的问题。默认提示符随目录切换更新，用户在 `.mkshrc` 中自定义的提示符仍优先生效。
- 修复：备份存储卡片裁切连接错误，以及密码说明与操作控件挤在同一行的问题。错误详情完整显示，密码说明独立排列在操作行下方。
- 修复：主题预览下方的名称、明暗标签和文字颜色色块未居中的问题。
- 修复：终端内 `$0$`、`$E$` 和多项式等行内公式保留为源码或吞并相邻公式的问题。在有界扫描内识别美元定界符中的数学折行，同时保留 Shell 变量及普通正文。对应 [#420](https://github.com/Kuddev/pebrel/issues/420)。

### Contributors

| Contributor | Contributions |
| --- | --- |
| [<img src="https://github.com/Kuddev.png?size=64" width="48" height="48" alt="Kuddev" /><br />Kuddev](https://github.com/Kuddev) | Release fixes, settings controls and editable font sizes ([#426](https://github.com/Kuddev/pebrel/pull/426), [#427](https://github.com/Kuddev/pebrel/pull/427), [#429](https://github.com/Kuddev/pebrel/pull/429)) |

---

**SHA256**

- `Pebrel-v2.1.1-linux-x64-preview.AppImage`: `e89bbf69f5c1589fbe95b98c4efbea20e2005616f455ed0fc94485504df6d008`
- `Pebrel-v2.1.1-linux-x64-preview.deb`: `e9d3cd67b55d230b4d3451b2a437420ed2f03d27690b01f86f5e97d82a568f94`
- `Pebrel-v2.1.1-linux-x64-preview.tar.gz`: `a14150dc7df431f328ce4c9c42c9a76c9f26d927dfaf98d7aad36fb156a2604a`
- `Pebrel-v2.1.1-macos-arm64-preview.dmg`: `a6cc829c9fff29fb66a3b8f1004af955caebe107c03d5db656e1f607c21f056e`
- `Pebrel-v2.1.1-macos-x64-preview.dmg`: `89af0b3cfe32993f397321db9cf8abdfae8a0e2583c040e5082c44dc280dec66`
- `Pebrel-v2.1.1-windows-x64.zip`: `2e95f1e49dd73668015a568ee6b6f22f7cf7b70101c9e5ec5b12d882fbe0f22d`
- `Pebrel-v2.1.1-windows-x64-setup.exe`: `473c8bed0593f518f1cf8796f2c8b462f1b01710360a84399e98172ca0294109`
- `Pebrel-v2.1.1-windows-arm64.zip`: `253fb898b818957fb2308723b70ddc26368817b87e8d2a2d35a038f3fbbdad4a`
- `Pebrel-v2.1.1-windows-arm64-setup.exe`: `cd9320b76ec89495098adab4f2921b8c6823b1dae1f3300ae93c3061e654402e`
- `Pebrel-v2.1.1-android-universal-preview.apk`: `91ab48c2655a02fac906f2fd29772d89c6e96d6bc9912da4dc0a439cbed45165`

## 2.1.0 - 2026-09-30

### English

#### Added

- Added SSH key-file login on Android, including passphrase-protected private keys selected when saving a host. Reconnection retains the selected key and existing host-fingerprint checks; rejected keys do not silently fall back to password login.
- Added configurable history limits and a viewport scrollbar for Android local and SSH terminals. New terminals default to 1,000 history rows with device-aware limits; dragging the scrollbar browses history without selecting text or sending terminal input.
- Added built-in intelligent completion for Git repositories, project scripts, SSH config aliases, registered WSL distributions on Windows, and local files and directories. Common commands such as `ssh`, `wsl`, `cat`, `cd`, and `ls` receive argument-specific suggestions without requiring matching command history or a shell completion plugin. Addresses [#353](https://github.com/Kuddev/pebrel/issues/353).
- Added Inline, List, and Hybrid completion modes in Settings, applied to open terminals immediately. Inline uses Tab to accept a suggestion; List uses arrow keys to select and Tab to insert; Hybrid uses Right arrow to accept inline text and Tab to open the list.
- Added an optional smooth terminal cursor with Off and Smooth (90 ms) choices in Appearance settings. The setting applies to existing panes, persists across restarts, and smooths cursor movement while typing and navigating.
- Added a Windows launch-environment choice for new terminals: refresh environment variables from the registry or inherit the launching process, including its PATH. Addresses [#103](https://github.com/Kuddev/pebrel/issues/103).
- Added Zellij launcher discovery in common Unix installation paths, including Homebrew locations. Addresses [#356](https://github.com/Kuddev/pebrel/issues/356).
- Added an SSH persistent-session picker on Android to list and refresh a connected host's sessions and windows, then open the selected target through the existing login and host-trust flow. Discovery uses a separate query channel alongside the terminal and supports Unix and Windows OpenSSH hosts.
- Added host operating-system icons to Android saved hosts and computers, using system information obtained through SSH discovery and desktop connections.
- Added file-type icons to Android desktop and SFTP file browsers, Git file lists, file tabs, and preview headers, distinguishing source code, Markdown, configuration, images, archives, and other common types.
- Added Shift+Tab to the Android terminal shortcut bar and narrow-screen overflow menu for local terminals, SSH sessions, and connected desktop panes.

#### Fixed

- Fixed Theme and App Icon settings using typography inconsistent with the interface font size. Titles, descriptions, and current values now follow the other settings rows.
- Fixed resetting one theme color overwriting other draft edits. Resetting also clears invalid HEX input for that field; edits remain local until saved or applied.
- Fixed delayed Android terminal taps reopening the keyboard over SFTP after leaving the terminal. Back cancels file selection before returning to the terminal.
- Fixed completion using an outdated working directory on macOS and Linux. History refreshes after commands, directory candidates follow the current terminal, and nested shells retain scoped history when a directory channel is unavailable.
- Fixed completion applying outdated edits or inserting at the wrong position before input echo finishes. Insertion waits for complete terminal input and discards results from an older input line, directory, or session.
- Fixed quoting in path completions and PowerShell SSH arguments. Existing quotes and spaces are preserved, and attached SSH config paths and jump-host values are quoted when PowerShell would otherwise split them.
- Fixed configured startup dimensions not taking effect. `config.window.dimensions` from Lua, TOML, or YAML, including an explicit `--config-file`, is applied using the selected font metrics and available display bounds. Addresses [#312](https://github.com/Kuddev/pebrel/issues/312).
- Fixed removed custom shortcuts continuing to swallow keys such as Enter. Deleting a binding restores ordinary terminal input immediately without restarting.
- Fixed terminal right-click behavior to follow the selected interaction mode. With copy-on-select off, right-click opens Copy, Paste, working-directory, split, close, and Send to Chat actions; Ctrl+right-click opens the menu in either mode while preserving terminal mouse reporting. Addresses [#372](https://github.com/Kuddev/pebrel/issues/372).
- Fixed new Windows terminals ignoring a saved custom proxy when the system-proxy switch is off. HTTP/SOCKS schemes and credentials are retained, pasting a complete proxy URL updates the scheme selector, and PowerShell 5 and 7 HTTP requests use the configured HTTP proxy. Addresses [#330](https://github.com/Kuddev/pebrel/issues/330).
- Fixed missing macOS directory colors by supplying BSD `ls` defaults for zsh while respecting user-defined values, aliases, functions, `NO_COLOR`, and `TERM=dumb`. Addresses [#363](https://github.com/Kuddev/pebrel/issues/363).
- Fixed the backup storage menu appearing behind the drawer and preventing location changes. The menu now accepts mouse and keyboard selection above the drawer. Addresses [#354](https://github.com/Kuddev/pebrel/issues/354).
- Fixed WebDAV backup listing and directory creation to send the required extension request methods while retaining authentication-error reporting.
- Fixed Aliyun OSS S3-compatible backup listing, upload, download, and deletion to use bucket-qualified hosts for recognized endpoints. Endpoints that already contain the bucket name are handled without duplicating it. Addresses [#361](https://github.com/Kuddev/pebrel/issues/361).
- Fixed selecting text across formulas changing the document layout. Ordinary drag selection preserves rendered formulas and adjacent text positions, outlines selected formulas, and copies their original LaTeX source. Addresses [#119](https://github.com/Kuddev/pebrel/issues/119).
- Fixed a debug-build stack overflow when opening the icon selector in languages other than English or Chinese. Addresses [#315](https://github.com/Kuddev/pebrel/issues/315).
- Fixed Linux startup from read-only installation locations trying to create an installer lock when no installation transaction needs recovery.
- Fixed Android desktop connections failing to recover after a phone network change. Reconnection releases the old connection and uses the current network while retaining drafts and the paired computer identity; desktop LAN recovery preserves the selected network interface.
- Fixed Android task-notification tracking across reconnects. The last observed state and sequence are saved to recognize the latest available transition without repeat notifications; opening a notification restores the computer connection and checks the desktop process before navigating to the pane.
- Fixed Android desktop mirroring changing terminal geometry. The desktop grid is retained by default to keep TUI borders and cursor positions aligned, with optional line reflow for reading.
- Fixed phone terminal fallback glyphs extending beyond their cells or being clipped. Oversized glyphs are scaled to their cells, and TUI play/pause symbols are drawn without relying on font coverage.
- Fixed copying phone-reflowed output introducing display-only line breaks. Copying joins soft wraps, retains real line breaks and spaces, and handles wide and combining characters according to the visible cell selection.
- Fixed Android desktop terminal content disappearing after page recreation. The last mirror frame is retained when leaving or recreating a page and released when the corresponding computer is closed.

#### Improved

- Improved theme selection and custom editing with terminal-text previews in theme cards, grouped color and typography controls beside a live preview, and smooth color gradients with HEX entry. The custom-theme entry remains at the lower left, and narrow windows retain scrolling and accessible save controls.
- Improved Android SFTP browsing with pull-to-refresh, per-file action menus, and swipe-range selection with touch feedback. Refreshing or changing directories releases the previous listing cursor.
- Improved Android local directory listings with distinct colors for directories, links, and executables, while preserving user shell overrides and plain redirected output.
- Improved Git completion using the current repository's local branches, tags, remote references, and automatic tracking branches. Repository metadata is queried offline in the background.
- Improved completion responsiveness during continuous typing by cancelling obsolete work, moving file scans outside history locks, and reusing short-lived source caches. Inline and list suggestions share command and path rules.
- Improved native Agent integration on macOS and Linux, connecting local Hook installation, removal, event delivery, and settings inspection through the shared integration policy. Unix packages include the matching helper, and macOS discovers Codex sessions from running terminal processes.
- Improved native desktop integration on macOS and Linux for tray actions, quick-terminal windows, login startup, folder-opening entry points, and terminal sounds. Wayland global shortcuts use the desktop portal.
- Improved provider credential entry on Windows, macOS, and Linux with a shared masked-key dialog supporting input, paste, confirmation, and cancellation.
- Improved OpenCode integration with v2 plugin lifecycle support for execution, permission, and task notifications, retaining the v1 plugin entry point for OpenCode 1.18.29 and later. Addresses [#297](https://github.com/Kuddev/pebrel/issues/297).
- Improved compact display density across the custom title bar, sidebar rows, section headers, and top tabs, with matching spacing and immediate switching between compact and standard layouts. Addresses [#327](https://github.com/Kuddev/pebrel/issues/327).
- Improved sidebar, details, and side-panel transitions to follow the immediate-display setting. Closed panels no longer reserve space because of stale animation state.
- Improved desktop control spacing and clickable padding at small interface font sizes. Confirmation dialogs show Enter/Escape hints, and shortcut labels use Cmd/Option, Win/Alt, or Super/Alt for the current platform.
- Improved the Windows console runtime by updating Microsoft OpenConsole/ConPTY to 1.24 for both x64 and ARM64. Addresses [#347](https://github.com/Kuddev/pebrel/issues/347).
- Improved direct terminal selection on Android with shared cell-based selection, draggable handles, and native copy/paste actions across local, SSH, and mirrored desktop terminals. The selected frame remains stable during new output; paste remains available with input permission even when direct keyboard input is off.
- Improved Android task notifications to include the computer and terminal title and distinguish completion, failure, and waiting for input.

### 中文

#### 新增

- 新增：Android SSH 密钥文件登录，保存主机时可选择私钥文档，支持需要口令的加密密钥；重连沿用所选密钥及已有主机指纹校验，密钥被拒绝时不静默改用密码登录。
- 新增：Android 终端历史行数设置与滚动条，新建本地和 SSH 终端默认保留 1,000 行，并按设备情况限制上限；拖动滚动条可浏览已有历史，不触发文字选择或向终端发送按键。
- 新增：内置智能补齐，根据命令及参数，从 Git 仓库、项目脚本、SSH 配置别名、Windows 已注册的 WSL 发行版和本地文件目录中获取候选。覆盖 `ssh`、`wsl`、`cat`、`cd`、`ls` 等常用命令，无需对应历史记录或 Shell 补齐插件。对应 [#353](https://github.com/Kuddev/pebrel/issues/353)。
- 新增：行内、列表和混合三种补齐模式，在设置中切换后立即应用到已打开的终端。行内用 Tab 接受灰字；列表用方向键选择、Tab 插入；混合用右方向键接受灰字、Tab 打开列表。
- 新增：可选的终端平滑光标，外观设置提供关闭和平滑（90 毫秒）选项，输入和方向键移动时可平滑移动光标；立即应用到现有窗格，并在重启后保留。
- 新增：Windows 启动环境选择，新终端可从注册表刷新环境变量，或继承启动 Pebrel 的进程环境及其 PATH。对应 [#103](https://github.com/Kuddev/pebrel/issues/103)。
- 新增：Zellij 启动器发现，支持 Unix 常见安装路径及 Homebrew 安装位置。对应 [#356](https://github.com/Kuddev/pebrel/issues/356)。
- 新增：Android SSH 持久会话选择，可浏览和刷新已连接主机中的会话及窗口，并通过已有登录与主机信任流程打开所选目标。发现使用独立查询通道，支持 Unix 和 Windows OpenSSH 主机。
- 新增：Android 主机系统图标，通过 SSH 发现和桌面连接取得操作系统信息，为已保存的主机和电脑显示对应图标。
- 新增：Android 文件类型图标，在桌面文件浏览器、SFTP、Git 文件列表、文件标签和预览标题中区分源码、Markdown、配置、图片、压缩包等常见类型。
- 新增：Android 终端快捷栏及窄屏更多菜单支持 Shift+Tab，可发送到本地终端、SSH 会话和已连接的桌面窗格。

#### 修复

- 修复：主题和应用图标设置未跟随界面字号的问题，标题、说明和当前值采用与其他设置行一致的字号与字重。
- 修复：重置单个主题颜色时覆盖其他草稿编辑的问题，同时清除该字段的无效 HEX 输入；保存或应用前仍保持为本地草稿。
- 修复：离开 Android 终端后，延迟单击将键盘重新弹到 SFTP 页面的问题；返回键先取消文件多选，再返回终端。
- 修复：macOS 与 Linux 补齐使用过期工作目录的问题。命令执行后刷新历史，目录候选跟随当前终端；嵌套 Shell 没有目录通道时保留当前作用域的历史补齐。
- 修复：过期结果或不完整回显导致补齐位置错误的问题。等待终端完整回显当前输入，插入候选前丢弃旧输入、旧目录或旧会话产生的结果。
- 修复：路径补齐和 PowerShell SSH 参数的引号处理，保留空格与已有引号，并对 PowerShell 可能拆分的紧贴 SSH 配置路径和跳板选项值补上引号。
- 修复：启动窗口尺寸配置未生效的问题。从 Lua、TOML 或 YAML 读取 `config.window.dimensions`，支持显式 `--config-file`，并根据实际字体尺寸和显示区域设置窗口大小。对应 [#312](https://github.com/Kuddev/pebrel/issues/312)。
- 修复：移除自定义快捷键后仍拦截 Enter 等按键的问题；删除绑定后立即恢复普通终端输入，无需重启。
- 修复：终端右键未遵循所选交互模式的问题。关闭选中即复制时，右键显示复制、粘贴、工作目录、分屏、关闭和发送到聊天等菜单项；两种模式均支持 Ctrl+右键打开菜单，并保留终端程序的鼠标上报。对应 [#372](https://github.com/Kuddev/pebrel/issues/372)。
- 修复：关闭系统代理开关后，Windows 新终端忽略已保存自定义代理的问题。保留 HTTP/SOCKS 协议与认证信息，粘贴完整代理 URL 时同步协议选项，PowerShell 5 和 7 的 HTTP 请求使用配置的 HTTP 代理。对应 [#330](https://github.com/Kuddev/pebrel/issues/330)。
- 修复：macOS 目录颜色缺失的问题，为 zsh 补充 BSD `ls` 默认颜色，同时尊重用户已有值、别名、函数、`NO_COLOR` 和 `TERM=dumb`。对应 [#363](https://github.com/Kuddev/pebrel/issues/363)。
- 修复：备份存储位置菜单被抽屉遮挡、影响切换的问题；菜单显示在抽屉上方，支持鼠标和键盘选择。对应 [#354](https://github.com/Kuddev/pebrel/issues/354)。
- 修复：WebDAV 备份列表与目录创建的请求方法处理，正确发送所需的扩展请求，并保留认证失败提示。
- 修复：阿里云 OSS S3 兼容备份的地址处理，识别 OSS S3 端点，以包含存储桶的主机名完成列举、上传、下载和删除；地址已包含桶名时不重复拼接。对应 [#361](https://github.com/Kuddev/pebrel/issues/361)。
- 修复：跨公式拖动选择文本时布局变化的问题，保留公式渲染及相邻文字位置，为选中公式显示轮廓，并复制原始 LaTeX 源码。对应 [#119](https://github.com/Kuddev/pebrel/issues/119)。
- 修复：调试构建中使用中英文以外的语言打开图标选择器时，翻译加载导致主线程栈溢出的问题。对应 [#315](https://github.com/Kuddev/pebrel/issues/315)。
- 修复：Linux 从只读安装位置启动时尝试创建安装器锁文件的问题；没有待恢复的安装事务时不创建锁文件。
- 修复：手机切换网络后 Android 桌面连接未恢复的问题。释放旧连接并通过当前网络重试，保留输入草稿和已配对电脑身份；桌面局域网恢复保留选定网卡。
- 修复：Android 重连后的任务通知跟踪，保存最后观察到的状态和序号，识别最新可见变化并避免重复通知；点击通知时恢复电脑连接，核对桌面进程后定位窗格。
- 修复：Android 桌面镜像改变终端网格的问题，默认保持电脑端网格，使 TUI 边框和光标位置对齐；仍可主动开启换行重排以便阅读。
- 修复：手机终端回补字形超出单元格或被裁切的问题，将过宽字形缩放到对应单元格，并直接绘制 TUI 播放、暂停符号，避免依赖字体覆盖。
- 修复：复制手机重排内容时混入显示换行的问题，合并软换行并保留真实换行和空格，按可见单元格选区处理宽字符与组合字符。
- 修复：Android 页面重建后丢失桌面终端画面的问题，离开或重建页面时保留最后一帧镜像，关闭对应电脑时释放该画面。

#### 改进

- 改进：主题选择与自定义编辑，主题卡直接预览终端文字，颜色与字体控件分组排列并配合实时预览；调色器使用平滑渐变和 HEX 输入。“自定义主题”入口仍在左下角，窄窗口保留滚动和可操作的保存按钮。
- 改进：Android SFTP 浏览，支持下拉刷新、逐文件操作菜单及带触感反馈的滑动范围选择；刷新或切换目录时释放旧列表游标。
- 改进：Android 本地目录彩色显示，区分目录、链接和可执行文件，同时尊重用户 Shell 覆盖设置，重定向输出保持纯文本。
- 改进：Git 补齐按当前仓库配置提供本地分支、标签、远端引用与自动跟踪分支候选；信息查询在后台进行，无需联网。
- 改进：连续输入时的补齐响应，及时取消过期任务，将文件扫描移出历史锁，并通过短时缓存减少重复查询；行内与列表候选共用命令和路径规则。
- 改进：macOS 与 Linux 原生 Agent 集成，接通本地 Hook 安装、移除、事件传递和设置检查，复用统一策略。Unix 安装包附带对应辅助程序，macOS 可从运行中的终端进程发现 Codex 会话。
- 改进：macOS 与 Linux 原生桌面集成，接通托盘操作、快速终端窗口、登录自启、打开目录入口和终端提示音；Wayland 全局快捷键使用桌面 Portal。
- 改进：Windows、macOS 和 Linux 服务商凭据输入，共用密钥遮罩对话框，支持输入、粘贴、确认和取消。
- 改进：OpenCode v2 集成，支持插件生命周期中的执行、权限与任务通知，同时兼容 OpenCode 1.18.29 及之后版本的 v1 插件入口。对应 [#297](https://github.com/Kuddev/pebrel/issues/297)。
- 改进：紧凑显示密度覆盖自绘标题栏、侧边栏条目、分区标题和顶部标签，同步收紧高度与间距，标准和紧凑布局可立即切换。对应 [#327](https://github.com/Kuddev/pebrel/issues/327)。
- 改进：侧边栏、详情面板和侧面板遵循立即显示设置，关闭后不再因残留动画状态继续占位。
- 改进：小界面字号下的桌面控件间距和可点击留白，确认弹窗显示 Enter/Escape 提示，并按平台使用 Cmd/Option、Win/Alt 或 Super/Alt 快捷键标识。
- 改进：Windows x64 与 ARM64 控制台宿主更新至 Microsoft OpenConsole/ConPTY 1.24。对应 [#347](https://github.com/Kuddev/pebrel/issues/347)。
- 改进：Android 本地、SSH 和桌面镜像终端共用按单元格选取、拖动手柄及原生复制粘贴操作。新输出到来时保持选中画面稳定；关闭直接键盘输入时，拥有输入权限仍可粘贴。
- 改进：Android 任务通知同时显示电脑和终端标题，并区分任务完成、失败与等待输入。

### Contributors

<a href="https://github.com/WilliamWang1721"><img src="https://github.com/WilliamWang1721.png?size=96" width="64" height="64" alt="@WilliamWang1721 avatar"></a><a href="https://github.com/Cec1c"><img src="https://github.com/Cec1c.png?size=96" width="64" height="64" alt="@Cec1c avatar"></a><a href="https://github.com/Sakyvo"><img src="https://github.com/Sakyvo.png?size=96" width="64" height="64" alt="@Sakyvo avatar"></a><a href="https://github.com/yellatiamo"><img src="https://github.com/yellatiamo.png?size=96" width="64" height="64" alt="@yellatiamo avatar"></a><a href="https://github.com/YinBuLiao"><img src="https://github.com/YinBuLiao.png?size=96" width="64" height="64" alt="@YinBuLiao avatar"></a><a href="https://github.com/Kuddev"><img src="https://github.com/Kuddev.png?size=96" width="64" height="64" alt="@Kuddev avatar"></a>

- **[@WilliamWang1721](https://github.com/WilliamWang1721)** — Startup dimensions, compact layout, desktop controls and shortcut hints, and OpenCode v2 integration. / 启动尺寸、紧凑布局、桌面控件与快捷键提示，以及 OpenCode v2 集成。 ([#194](https://github.com/Kuddev/pebrel/pull/194), [#285](https://github.com/Kuddev/pebrel/pull/285), [#286](https://github.com/Kuddev/pebrel/pull/286), [#287](https://github.com/Kuddev/pebrel/pull/287), [#298](https://github.com/Kuddev/pebrel/pull/298), [#313](https://github.com/Kuddev/pebrel/pull/313))
- **[@Cec1c](https://github.com/Cec1c)** — Optional smooth terminal cursor motion. / 可选的终端平滑光标。 ([#307](https://github.com/Kuddev/pebrel/pull/307))
- **[@Sakyvo](https://github.com/Sakyvo)** — Custom-key unbinding and immediate panel transitions. / 自定义快捷键解绑与面板立即显示。 ([#320](https://github.com/Kuddev/pebrel/pull/320), [#339](https://github.com/Kuddev/pebrel/pull/339))
- **[@yellatiamo](https://github.com/yellatiamo)** — Custom proxy propagation to new local terminals. / 向新本地终端传递自定义代理。 ([#334](https://github.com/Kuddev/pebrel/pull/334))
- **[@YinBuLiao](https://github.com/YinBuLiao)** — macOS terminal color defaults and input-path regression coverage. / macOS 终端默认颜色与输入路径回归覆盖。 ([#371](https://github.com/Kuddev/pebrel/pull/371))
- **[@Kuddev](https://github.com/Kuddev)** — Intelligent completion, Android improvements, cross-platform integrations, backup and terminal fixes, review, and release integration. / 智能补齐、Android 改进、跨平台集成、备份和终端修复、审核与发布整合。 ([#365](https://github.com/Kuddev/pebrel/pull/365), [#367](https://github.com/Kuddev/pebrel/pull/367), [#368](https://github.com/Kuddev/pebrel/pull/368), [#381](https://github.com/Kuddev/pebrel/pull/381), [#388](https://github.com/Kuddev/pebrel/pull/388), [#392](https://github.com/Kuddev/pebrel/pull/392), [#393](https://github.com/Kuddev/pebrel/pull/393), [#405](https://github.com/Kuddev/pebrel/pull/405), [#406](https://github.com/Kuddev/pebrel/pull/406), [#408](https://github.com/Kuddev/pebrel/pull/408))

---

**SHA256**

- `Pebrel-v2.1.0-linux-x64-preview.AppImage`: `0e5aaa388f6271587a832c0083ae48457af654b56fba304e071a7739affaa91a`
- `Pebrel-v2.1.0-linux-x64-preview.deb`: `4913e357b4546fb861ad3c500809bcbc819650f87c1a418b20ea2b0fa15589b9`
- `Pebrel-v2.1.0-linux-x64-preview.tar.gz`: `e49e2fdc054b9e9bf11e6fc6087e922327806e367c6c04f8cab04de005931dae`
- `Pebrel-v2.1.0-macos-arm64-preview.dmg`: `1431acfe4d676a9a37293547e0239aee0657499ded49d880fd784e37a1066725`
- `Pebrel-v2.1.0-macos-x64-preview.dmg`: `2ad07185b4c04782110a75cb6d01b43598ec0da1ce4aba86e2c55a9ead016c33`
- `Pebrel-v2.1.0-windows-x64.zip`: `55e5c99c4a634f11658d7a7eb0d32a657a937455958f95e03a73f17d520fb3a2`
- `Pebrel-v2.1.0-windows-x64-setup.exe`: `18339bc7600e3411eb01ae3cdd781c09dddf0e9a5e3b103e532db76376889489`
- `Pebrel-v2.1.0-windows-arm64.zip`: `d72f6af2e857e81632b96f879e891f864ea257a7a21fdce6526b66415576d71e`
- `Pebrel-v2.1.0-windows-arm64-setup.exe`: `50eaa181792a5078d00089c7ff340acf039ec713dfa0e7e9790c17877a7da429`
- `Pebrel-v2.1.0-android-universal-preview.apk`: `0759cdc819726eeab98d04a948f8dd4b7e32f2de31aa452d959d57bbe310b2f9`

## 2.0.0 - 2026-09-28

### English

Pebrel 2.0 adds phone access to desktop terminals, Agent conversations, files and Git, with tasks continuing on the computer. The Android companion also offers local and direct-SSH terminals. Desktop updates include guided encrypted backup and restore, new automation commands, and improvements to input, rendering, startup and localization.

#### Added

##### Phone connections and desktop access

- **Android companion Preview and connection onboarding.** Start by connecting a computer, adding an SSH host or opening a local terminal. The introduction can be skipped; cancelling a connection form returns to the choices, while completing or skipping the introduction is remembered across launches.
- **Pair by QR code, short code or complete invitation.** Desktop Settings generates a one-use invitation valid for ten minutes. On a discoverable local network, an eight-digit code offers another way to retrieve the invitation; scanning and pasting remain available when discovery is restricted.
- **Desktop-approved pairing.** Compare the verification code on both devices and approve the connection on the computer. Each paired phone receives an independent credential for subsequent connections.
- **LAN and self-hosted relay connection choices.** Connect directly to a reachable LAN or Tailscale address, or configure a self-hosted relay for use across networks. Phone-to-computer application traffic is end-to-end encrypted; a relay forwards that encrypted traffic rather than processing terminal content.
- **Per-phone access management.** See paired devices and their connection state, choose view-only or input access, and revoke an individual device. Pausing Phone Remote disconnects sessions while retaining enrolled devices for later use; closing Settings leaves active phone connections running.
- **Self-hosted relay management from the phone.** Use SSH to install, inspect, start, stop or uninstall the native relay on supported Linux systemd/OpenRC hosts. Setup reports actual stages and readiness. The desktop can import relay connection details from a file or clipboard, or read them from a saved SSH host.
- **Desktop workspace navigation.** Browse the computer's windows, tabs and panes from the phone. With the corresponding permission, switch or close tabs, create terminals and open files directly in the existing desktop workspace.
- **Online task notifications.** Receive system notifications for desktop task completion and requests for attention while connected. Android also offers an explicit foreground-service option for keeping active connections in the background, with a persistent notification and an entry to system notification settings.

##### Android terminals and command input

- **On-device local terminals.** Open an Android shell with an application-owned home directory, independently of a desktop connection. Available commands follow the device environment.
- **Direct SSH terminal sessions.** Save hosts, connect with password or server-approved passwordless authentication, confirm new host fingerprints and see the actual connection stage. Available session modes also support attaching to compatible session tools already installed on the server.
- **Compose and direct-input modes.** Compose a multiline draft locally before sending it, or switch to direct terminal input. Drafts belong to their session and are cleared only after an acknowledged submission, so switching views does not silently submit or discard unfinished text.
- **Touch-accessible terminal keys.** The command toolbar provides Ctrl+C, Escape, Tab, arrow keys and keyboard controls. Keys sent to the computer use the target terminal's input mode.
- **Session command history.** Reuse previous submissions from the composer and filter suggestions as you type. Selecting a suggestion fills the draft; execution still requires an explicit send action. Suggestions can be disabled in Settings.
- **File attachments for local and direct-SSH terminals.** Select a file through Android's document picker, import or upload it, and insert its quoted path into the composer. The path is added to a draft rather than executed as a shell command; this attachment path accepts files up to 16 MiB.
- **Optional on-device voice input.** Download the speech model, then hold to record and transcribe into an editable draft on the device. Sending remains a separate action. The model can be removed, and leaving the recording view stops recording.

##### Conversations, documents and remote files

- **A conversation view for an existing Agent session.** Read supported Codex and Claude native messages from the desktop session, including user messages, replies and tool results. Switching between terminal and conversation views keeps the same running CLI and context rather than launching another Agent.
- **Interactive confirmation choices.** Answer the current session's recognized questions and expand or collapse tool results. Buttons correspond to that specific question, keeping ordinary numbered text separate from actionable choices.
- **Color terminal output on the phone.** Desktop screen snapshots preserve text colors, background colors, styles, wide and combining characters, and cursor placement. The phone reads the live screen even when the desktop user is looking at an older scrollback position.
- **Phone-width terminal reflow.** Rewrap supported desktop screen rows to fit the phone without resizing the computer's PTY or changing its layout. A switch retains the original grid presentation for fixed-layout terminal applications.
- **Desktop file tabs on the phone.** Read supported text, Markdown and image files in dedicated tabs. If a file changes during loading, the reader reports the change instead of mixing content from different revisions.
- **SFTP browsing and transfers in direct SSH sessions.** Browse paged directories, create folders, rename or delete entries, upload files and download through Android's file picker. The SFTP browser shares the authenticated SSH connection while using a separate file channel; closing a file tab leaves the terminal session open.
- **A shared offline document reader.** Desktop files, SFTP files and Agent messages use the same reading components. Markdown includes tables, task lists, strikethrough, syntax-highlighted code, inline/display math and Mermaid diagrams, with rendering libraries and fonts bundled locally rather than fetched from a CDN when opening a document.
- **Document navigation, copying and image inspection.** Follow supported relative links into file tabs, open external links through the system, copy original code without line numbers or fences, and zoom or reset an image in its own viewer. Copy actions provide visible feedback without inserting extra space into the document.

##### Git from the connected workspace

- **Repository browsing on the phone.** View changed files, staged and unstaged differences, branch information and paged commit history for the selected desktop pane's working directory. Open file and commit diffs directly in the Git view.
- **Git operations.** Stage or unstage changes, commit, fetch, pull and push. Sync runs fetch, fast-forward-only pull and push in order, retaining the record of completed steps if a later step fails. Writes require input permission and a current repository snapshot; uncertain results are not automatically retried.

##### Encrypted backup and restore

- **A guided Backup and Restore page.** The desktop setup flow walks through storage selection, connection checking, a backup password and content selection. Configure an existing folder, WebDAV location, S3-compatible bucket or a remote directory on a saved SSH host.
- **Per-backup content selection.** Choose appearance, terminal and assistant settings, SSH host profiles, workspace layout, imported fonts and history categories. The interface shows the selected content size and remembers the selection after a successful backup.
- **Encrypt before storing or uploading.** Backup archives are encrypted on the computer. SSH private keys and secrets from the system credential store are excluded; command history is a separate selectable category. The backup password is retained only for the current application run, not written into the saved configuration.
- **Portable archive import and export.** Export selected contents as a `.pebrel-backup` file for copying to another computer, or import and unlock an archive with its backup password. Remote storage is optional for this file-based workflow.
- **Selective restore with undo.** Authenticate and inspect an archive before choosing what to restore. Unselected items remain unchanged. A local encrypted recovery copy preserves the previous files, including whether a file existed, so the restore can be undone from the current Settings session.

##### Automation and desktop options

- **Name individual split panes.** Double-click a pane title to name it; Enter or focus loss saves, Escape cancels, and clearing the name restores the automatic title. Names follow panes across moves and session restoration.

- **Expanded Runtime API.** Automation clients can target tabs by stable identifiers, open and read supported file tabs, retrieve terminal screen snapshots, read supported Agent conversations and perform scoped Git operations. Existing plain-text terminal reads remain available.
- **Native and Lua plugin commands.** `pebrel plugin check` validates a local command package; `pebrel plugin run` executes one declared Runtime request or Lua handler and returns a structured result. Commands run on demand: native requests skip Lua initialization, and Lua invocations release their VM on completion. This release covers command plugins, not resident plugin panels.
- **A switch for Ctrl+wheel font zoom.** Settings → Appearance → Terminal appearance can disable the gesture completely: it changes neither font size nor scroll position. It remains enabled by default, and ordinary scrolling plus the font-size keyboard shortcuts keep their existing behavior. Addresses [#329](https://github.com/Kuddev/pebrel/issues/329).
- **Native Windows ARM64 installer support.** Installer builds and in-app updates now select the matching ARM64 package, alongside portable distribution. x64 support is unchanged; historical 1.9.0/1.9.1 ARM64 releases remain ZIP-only.

#### Fixed

##### Desktop input, rendering and window behavior

- **Windows color emoji rendered as black shapes.** Corrected color-layer enumeration and transparent compositing initialization, restoring the colored glyphs and their transparent edges. Addresses [#317](https://github.com/Kuddev/pebrel/issues/317).
- **Ctrl+C lost its control character in Windows input mode.** The missing character is restored so applications such as `adb shell` receive the interrupt, with key-down, key-up and modifier information preserved. Addresses [#213](https://github.com/Kuddev/pebrel/issues/213).
- **Ctrl+/ lost its slash-key identity through ConPTY.** Windows input records now use the current keyboard layout's slash mapping, allowing native console applications to distinguish the shortcut correctly. The existing legacy byte encoding and ordinary slash text input are retained.
- **macOS Command shortcuts stayed active after being cleared.** Clearing an action now also clears its built-in Command alias; restoring defaults reinstates both. For older saved configurations, clear the affected row once more after upgrading. Command+K unbinding removes the picker shortcut without assigning a clear-screen action. Addresses [#238](https://github.com/Kuddev/pebrel/issues/238).
- **Command+Q did not quit the GPUI application.** The shortcut now uses the normal quit path, saving workspace state and drafts before ending terminal sessions.
- **Color-report escape sequences appeared at shell prompts.** Changing the color-notification subscription no longer sends an immediate report, addressing the reported Fish/SSH prompt noise. Explicit queries and actual light/dark changes retain their responses. Addresses [#283](https://github.com/Kuddev/pebrel/issues/283).
- **SFTP conflict dialogs remained open after an action.** Skip, Keep Both and Overwrite now close the dialog after submitting the choice. Cancel closes it without starting a transfer. Enter or Space activates the focused button; Enter without a focused button leaves the dialog open. Addresses [#230](https://github.com/Kuddev/pebrel/issues/230).
- **Advanced theme colors were displayed but not saved.** Selection background, selection foreground and cursor text color now apply to the terminal and remain saved when reopening the editor. The cursor text preview also reflects the effective color.
- **The update dialog became transparent with the terminal.** Its background remains opaque when terminal opacity is lowered, keeping update details and actions readable.
- **Windows startup briefly showed an empty, incorrectly sized window.** Normal foreground startup prepares the initial terminal geometry before showing the window and presents its first frame before activation, avoiding the visible resize jump. Background and Quick Terminal startup keep their separate behavior.
- **WSL received a Windows-form Hook executable path.** The path is translated when passed into WSL, allowing guest-side integration to locate the Hook executable.
- **Windows packages depended on build-machine shader files.** ZIP and installer packaging now requires release-mode binaries with embedded shaders, removing the debug renderer's dependency on source files from the build machine.

##### Agent state and reading position

- **A completed Pi tool turn was marked as a failure.** A host-finished `toolUse` turn now produces the completion outcome and notification instead of an erroneous failed badge. Truncated, aborted and error outcomes retain their distinct meanings.
- **Pi redraws displaced the text being read.** In supported Pi Hook sessions, synchronized redraws preserve the reading position when the previous content has a unique match. Scrolling, input, resizing and screen changes take priority over restoring the old position.
- **Codex `/plan` left the mobile conversation stuck in a running state.** Sending `/plan` by itself now allows continued input after the mode switch. Normal prompts and commands that start tasks retain their existing running/completion behavior.
- **Injected context appeared as conversation messages.** Supported Codex records now distinguish actual user messages from injected context and deduplicate repeated assistant/tool records. User-authored Markdown, XML and repeated questions remain intact.

##### Mobile connections and session switching

- **Changing a LAN address invalidated an already paired phone.** Address relocation now retains the computer's trusted key and phone grants while renewing the certificate for the new address. The phone can update the saved endpoint through an explicit address editor without scanning and approving the same computer again.
- **Stale requests after switching mobile sessions.** Late reads and confirmation actions are rejected when their original connection, pane or conversation has changed. Reconnecting does not resend a command that may already have been delivered.

#### Improved

##### Desktop usability and localization

- **A cleaner tray menu when no Agent is running.** The empty Agent message and its extra separator are hidden; Show and Quit remain available. Running Agent entries keep their existing status display. Addresses [#324](https://github.com/Kuddev/pebrel/issues/324).

- **Independent SSH host copies.** Copy immediately saves a separate host with the same connection settings. Editing the copy's address, credentials, proxy/jump settings or organization leaves the source unchanged; profile exchange preserves its connection target.
- **Local startup directories are remembered.** After a local terminal starts successfully, its initial directory enters the existing history and can be selected to open another terminal there. This addition does not record SSH or WSL guest paths as host-local directories. Addresses [#237](https://github.com/Kuddev/pebrel/issues/237).
- **Sidebar resizing is available by default.** Drag the existing divider to adjust the sidebar without first enabling the option. An explicitly disabled resize setting is still respected.
- **More workspace controls follow the selected language.** Toolbars, pane actions, local/remote file panels and close confirmations use the shared translation catalog rather than fixed Chinese labels. macOS shortcut hints identify Command as `Cmd` instead of `Win`.
- **Expanded Japanese and Traditional Chinese translations.** Japanese adds missing desktop catalog entries; Traditional Chinese uses Taiwan terminology for tabs, customization and file management. Text awaiting translation continues to use the existing fallback.
- **Acrylic blur at screen edges and when inactive.** On Windows 11 22H2+ with a matching Windows App Runtime 1.8 installed, Acrylic better preserves blur near screen edges and when focus is lost. Aero and older configurations retain their existing behavior. Addresses [#236](https://github.com/Kuddev/pebrel/issues/236).

##### Mobile interaction and continuity

- **Clearer pairing layout.** The pairing card groups controls in order: connection type, network interface and port, then instructions. The old QR code is hidden during an address change and replaced when the new invitation is ready.
- **Pairing stays on one page.** The camera preview is embedded beside the scan/code/paste choices. Changing methods, leaving the page or backgrounding the app releases camera use; code and paste remain usable when camera permission is declined.
- **LAN recovery no longer depends on keeping Settings open.** An enabled desktop LAN route retries a missing listener and preserves an automatically chosen port across restarts. The phone can look for a previously trusted computer while its disconnected workspace is in the foreground; manual address editing remains available when multicast discovery is restricted.
- **Long conversations remain readable during updates.** Incoming messages preserve the visible message anchor and tool-folding state when reading earlier content. Automatic following applies when already at the bottom, rather than pulling the reader away from an older reply.
- **Mobile display and input preferences are explicit.** Choose terminal themes and fonts, adjust font size, select cursor shape/blinking and enable or disable pinch zoom. The composer, history list and terminal viewport account for keyboard space, and terminal font selection is independent of system UI text scaling.
- **More predictable file transfers.** Directory loading, previews and transfers support cancellation. Downloads stream to the selected destination, uploads preserve existing targets, and file-channel timeouts leave a still-usable shell open.

##### Performance and installation ownership

- **Less embedded font data.** The desktop embeds only the default Maple Mono Normal NF CN font. Font rasterization and loading of system or imported fonts retain their existing behavior.

- **Fewer settings reads during redraws.** Theme, language and sidebar-resize queries in the affected GPUI views use in-memory settings instead of repeatedly reading and parsing files. Saved settings and system appearance changes still refresh the views.
- **Startup does less blocking preparation.** Icon decoding/scaling and local directory-history recording are performed off the UI thread. The first visible window does not wait for all icon work, and cancelled or replaced icon requests do not overwrite the current workspace.
- **Bounded background reading.** Conversation reads and document processing run in the background, with size limits on screen snapshots, row updates, image previews and reader caches. Phone-width reflow reuses unchanged frames instead of repeating the work on every paint.
- **Channel-aware Windows updates.** Scoop-marked and Windows-packaged installations leave updates to their owning channel and show that channel in Settings. Regular installations retain the standalone updater. MSIX packaging and Scoop manifest generation are also supported.

##### Compatibility and Preview scope

- Android, desktop and relay packages retain separate version identities. The native relay uses protocol v2 and requires a matching phone client; older v1 combinations remain separate.
- Short-code lookup and automatic LAN rediscovery require local-network discovery. QR/full invitations and manual address editing remain available. Tailscale requires a reachable address between the two devices.
- Desktop-owned SSH conversation reading requires Python 3 on the remote host and a reported native transcript path.
- Task notifications are delivered while online, without offline replay. Android background sessions remain subject to system process management.
- MSIX and Scoop packaging support does not indicate Store publication or completed channel-installation acceptance. Final assets and checksums follow the release build.

### 中文

Pebrel 2.0 支持从手机访问桌面终端、Agent 对话、文件与 Git，任务继续在电脑上执行。Android 配套端同时提供本地终端与直连 SSH 终端。桌面端新增引导式加密备份与恢复、扩展自动化命令，并改进输入、渲染、启动和多语言体验。

#### 新增

##### 手机连接与桌面访问

- **Android 配套端 Preview 与首次连接引导。** 首次进入时，可以选择连接电脑、添加 SSH 主机或打开本地终端，也可以跳过。取消连接表单后回到选择页；完成或跳过引导的状态会保存，后续启动不必重复选择。
- **扫码、短码与完整邀请三种配对入口。** 桌面设置页生成十分钟有效的一次性邀请；在支持局域网发现的网络中，也可以输入八位数字取得邀请。网络限制设备发现时，仍可扫描二维码或粘贴完整邀请。
- **电脑端确认配对。** 对照两端验证码，再在电脑上批准连接。每台已配对手机获得独立凭据，用于后续连接。
- **局域网与自建中继两种连接方式。** 可以直连手机可达的局域网或 Tailscale 地址，也可以配置自建中继跨网络访问。手机与电脑之间的应用数据采用端到端加密，中继转发的是加密流量，不处理终端正文。
- **按手机管理访问权限。** 查看已配对设备及在线状态，分别设置“仅查看”或“允许输入”，也可以撤销某一台手机的授权。暂停手机连接会断开会话但保留配对记录；关闭设置页则保留已经运行的连接。
- **从手机管理自建中继。** 通过 SSH 在支持的 Linux systemd／OpenRC 主机上安装、查看、启动、停止或卸载原生中继，安装过程显示实际阶段与就绪状态。桌面端支持从文件、剪贴板导入连接信息，或从已保存的 SSH 主机读取配置。
- **桌面工作区导航。** 从手机查看电脑的窗口、标签和分屏，并在权限允许时切换或关闭标签、新建终端、打开文件，直接操作现有桌面工作区。
- **在线任务通知。** 连接期间通过系统通知接收桌面任务完成和需要处理的状态。Android 还提供显式的前台服务开关，用常驻通知维持后台活动连接，并可直接进入系统通知设置。

##### Android 终端与命令输入

- **设备本地终端。** 使用 Android Shell 和应用自己的主目录，独立于电脑连接运行；可用命令由设备环境决定。
- **直连 SSH 终端。** 保存主机，使用密码或服务端认可的免密方式连接，确认首次遇到的主机指纹，并查看实际连接阶段。可选的会话模式也支持接入服务器上已经安装的兼容会话保持工具。
- **编辑后发送与直接输入两种模式。** 可以先在手机本地编辑多行草稿，再显式发送；也可以切换到直接终端输入。草稿按会话保存，收到提交确认后才清除，切换视图不会悄悄提交或丢弃尚未完成的内容。
- **触屏终端按键。** 工具栏提供 Ctrl+C、Esc、Tab、方向键及键盘控制。发送到电脑的按键遵循目标终端的输入模式。
- **按会话使用命令历史。** 在编辑区复用先前提交的内容，并随输入过滤候选。选择历史记录只填入草稿，执行仍需显式发送；历史建议可以在设置中关闭。
- **本地与直连 SSH 终端的文件附件。** 使用 Android 文件选择器导入或上传文件，再把带引号的路径放入编辑区。添加附件只修改草稿，不自动执行 Shell 命令；该附件入口接受最大 16 MiB 的文件。
- **可选的端侧语音输入。** 下载语音模型后，长按录音，在设备上识别为可编辑草稿，发送仍由用户确认。模型支持删除，离开录音视图时停止录音。

##### 对话、文档与远程文件

- **已有 Agent 会话的对话视图。** 从桌面会话读取受支持的 Codex、Claude 原生消息，展示用户输入、助手回复和工具结果。终端视图与对话视图共用同一个正在运行的 CLI 及其上下文，不额外启动另一位 Agent。
- **可操作的确认选项。** 回答当前会话中识别出的问题，并展开或收起工具结果。按钮对应具体问题，普通编号正文与可操作选项保持区分。
- **手机端彩色终端画面。** 桌面屏幕快照保留文字与背景颜色、样式、宽字符、组合字符和光标位置。即使电脑端正在查看较早的滚动历史，手机仍读取当前活动屏幕。
- **按手机宽度重排终端内容。** 将支持的桌面屏幕行重新排到手机可用宽度，不改变电脑 PTY 尺寸或桌面布局。对于依赖固定网格的终端程序，也可以切回原始网格显示。
- **手机端桌面文件标签。** 在独立标签中阅读受支持的文本、Markdown 和图片文件；加载期间文件发生变化时提示更新，不混用不同版本的内容。
- **直连 SSH 会话中的 SFTP 浏览与传输。** 分页浏览目录、新建文件夹、重命名或删除条目、上传文件，并通过 Android 文件选择器下载。文件浏览器复用已有 SSH 认证，但使用独立文件通道；关闭文件标签后，终端会话继续保留。
- **共用的离线文档阅读器。** 桌面文件、SFTP 文件和 Agent 消息使用同一套阅读组件，支持 Markdown 表格、任务列表、删除线、代码高亮、行内／块级公式与 Mermaid 图表。渲染库及字体随应用携带，打开文档时无需临时从 CDN 获取。
- **文档导航、代码复制与图片查看。** 支持将适用的相对链接打开为文件标签、通过系统打开外部链接、复制不含行号及围栏的原始代码，以及在独立视图中缩放或重置图片。复制后有可见反馈，不额外撑开正文布局。

##### 在连接的工作区中操作 Git

- **手机端仓库浏览。** 针对选定桌面分屏的工作目录，查看变更文件、暂存与未暂存差异、分支信息及分页提交历史，在 Git 视图中直接打开文件和提交差异。
- **Git 操作。** 支持暂存、取消暂存、提交、fetch、pull 和 push。同步按“fetch → 仅快进 pull → push”执行，后续步骤失败时保留已完成步骤的记录。写操作要求输入权限与最新仓库快照，结果不确定时不自动重发。

##### 加密备份与恢复

- **引导式“备份与恢复”设置页。** 按存储位置、连接检查、备份密码和内容选择逐步完成配置。支持已有文件夹、WebDAV、S3 兼容存储，以及已保存 SSH 主机上的远程目录。
- **按次选择备份内容。** 按需选择外观、终端与助手设置、SSH 主机配置、工作区布局、导入字体及历史类别。界面显示所选内容大小，并在备份成功后记住选择。
- **先在电脑加密，再保存或上传。** SSH 私钥和系统凭据库中的秘密不纳入归档；命令历史作为独立类别选择。备份密码只在本次应用运行期间保留，不写入保存的配置文件。
- **便于跨电脑迁移的归档导入与导出。** 将所选内容导出为 `.pebrel-backup` 文件，或选择归档并用备份密码解锁。通过文件交换时，无需先配置远程存储。
- **分项恢复，并可撤回本次恢复。** 先验证、解锁并查看归档，再勾选需要恢复的内容，未勾选项保持不变。覆盖前保存本机加密恢复副本，并记录原文件是否存在，可在当前设置会话中撤回此次恢复。

##### 自动化与桌面选项

- **为分屏窗格单独命名。** 双击窗格标题编辑名称，Enter 或失焦保存、Esc 取消，清空后恢复自动标题。名称随窗格移动，并随会话保存和恢复。

- **扩展 Runtime API。** 自动化客户端可通过稳定标识定位标签、打开和读取受支持的文件标签、获取终端屏幕快照、读取受支持的 Agent 对话，以及执行限定范围的 Git 操作。原有纯文本终端读取继续保留。
- **原生与 Lua 插件命令。** `pebrel plugin check` 检查本地命令包，`pebrel plugin run` 执行一个已声明的 Runtime 请求或 Lua 处理器，并返回结构化结果。命令按需运行，原生请求跳过 Lua 初始化，Lua 调用结束后释放虚拟机；本版支持命令插件，不包含常驻插件面板。
- **Ctrl+滚轮字号缩放开关。** 在“设置 → 外观 → 终端外观”中关闭后，该手势既不改变字号，也不滚动终端。默认继续开启，普通滚轮和字号快捷键保持原有行为。对应 [#329](https://github.com/Kuddev/pebrel/issues/329)。
- **原生 Windows ARM64 安装器支持。** 安装器构建与应用内更新支持匹配的 ARM64 包，与便携版配套。x64 支持保持不变；历史 1.9.0／1.9.1 的 ARM64 资产仍仅包含 ZIP。

#### 修复

##### 桌面输入、渲染与窗口行为

- **Windows 彩色 emoji 显示成黑色轮廓。** 修正彩色字形图层的枚举与透明合成初始化，恢复表情颜色及透明边缘。对应 [#317](https://github.com/Kuddev/pebrel/issues/317)。
- **Windows 输入模式丢失 Ctrl+C 控制字符。** 补回遗漏的控制字符，让 `adb shell` 等程序正确接收中断，同时保留按下、抬起及修饰键信息。对应 [#213](https://github.com/Kuddev/pebrel/issues/213)。
- **Ctrl+/ 经过 ConPTY 后丢失斜杠按键身份。** Windows 输入记录按当前键盘布局解析斜杠，让原生控制台程序正确区分快捷键；原有传统字节编码与普通斜杠文本输入继续保留。
- **macOS 清除快捷键后，Command 绑定仍生效。** 清除动作时同步清除内置 Command 别名，恢复默认时一并恢复。使用旧配置的用户需在升级后重新清除一次对应设置行；解绑 Command+K 仅移除选择器快捷键，不另行指定清屏动作。对应 [#238](https://github.com/Kuddev/pebrel/issues/238)。
- **Command+Q 没有退出 GPUI 应用。** 现在走正常退出流程，先保存工作区状态与草稿，再结束终端会话。
- **Shell 提示符出现配色报告转义序列。** 调整配色通知订阅时不再立即发送报告，修正 Fish／SSH 提示符乱码涉及的订阅行为；显式查询和实际明暗变化继续得到响应。对应 [#283](https://github.com/Kuddev/pebrel/issues/283)。
- **SFTP 同名冲突弹窗在选择后残留。** “跳过”“保留两者”和“覆盖”在提交选择后关闭弹窗，“取消”只关闭弹窗、不启动传输。Enter 或空格激活当前聚焦按钮；未聚焦按钮时，Enter 保留弹窗。对应 [#230](https://github.com/Kuddev/pebrel/issues/230)。
- **高级主题颜色修改后未保存。** 选区背景色、选区前景色与光标文字色正确应用到终端，并在重新打开编辑器时保留；光标文字预览同步显示生效颜色。
- **更新弹窗随终端一起变透明。** 降低终端不透明度后，更新弹窗仍保持不透明底色，让版本信息与操作按钮保持可读。
- **Windows 启动时先出现空窗口，再跳变尺寸。** 正常前台启动会在显示窗口前准备首屏终端几何，并在激活前呈现首帧，避免可见的尺寸跳变；后台启动与 Quick Terminal 保留各自的行为。
- **WSL 收到 Windows 形式的 Hook 程序路径。** 路径传入 WSL 时转换为对应形式，供来宾侧集成定位 Hook 程序。
- **Windows 分发包依赖构建机上的着色器文件。** ZIP 与安装器打包要求使用嵌入着色器的 release 二进制，消除 debug 渲染器对构建机源文件的依赖。

##### Agent 状态与阅读位置

- **Pi 已结束的工具调用轮次被标成失败。** 由宿主结束的 `toolUse` 轮次现在产生完成结果与通知，不再显示错误的失败标记；截断、中止和报错仍保持各自含义。
- **Pi 重绘打断阅读位置。** 在受支持的 Pi Hook 会话中，同步重绘后若能唯一匹配原内容，便保留阅读位置。用户滚动、输入、调整尺寸和切换屏幕优先于旧位置恢复。
- **Codex `/plan` 让手机对话停在“运行中”。** 单独发送 `/plan` 后，模式切换完成即可继续输入；普通提问及启动任务的命令保留原有运行与完成状态。
- **注入上下文被显示为对话消息。** 受支持的 Codex 记录区分真实用户消息与注入上下文，并去重助手／工具的重复记录；用户编写的 Markdown、XML 和重复提问保持完整。

##### 手机连接与会话切换

- **更换局域网地址后，已配对手机失去连接凭据。** 地址变更时保留电脑的可信密钥与手机授权，为新地址更新证书。手机可通过显式地址编辑入口更新已保存端点，无需重新扫描并再次批准同一台电脑。
- **手机会话切换后仍有过期请求。** 原连接、分屏或对话发生变化后，丢弃迟到的读取结果与确认操作；重连不重发可能已经送达的命令。

#### 改进

##### 桌面使用与多语言

- **无 Agent 时精简托盘菜单。** 隐藏空 Agent 提示及多余分隔线，保留显示和退出命令；有 Agent 时继续显示原有条目与状态。对应 [#324](https://github.com/Kuddev/pebrel/issues/324)。

- **独立的 SSH 主机副本。** “复制”立即保存具有相同连接设置的独立主机。编辑副本的地址、凭据、代理／跳板或组织信息不影响原主机，配置交换保留其连接目标。
- **记住本地终端的初始目录。** 本地终端成功启动后，将初始目录加入既有历史，后续可以从中选择并在该目录打开新终端；这项补充不会把 SSH 或 WSL 来宾路径记录为本机目录。对应 [#237](https://github.com/Kuddev/pebrel/issues/237)。
- **默认可以拖动侧栏宽度。** 无需先启用设置即可拖动既有分隔线调整侧栏；已经显式关闭拖宽的配置继续生效。
- **更多工作区控件跟随所选语言。** 工具栏、分屏操作、本地／远程文件面板与关闭确认使用共享翻译目录，减少固定中文文案；macOS 快捷键提示使用 `Cmd`，不再把 Command 显示为 `Win`。
- **扩充日语与繁体中文翻译。** 日语补充缺失的桌面消息目录条目，繁体中文按台湾用语修订标签、自定义与文件管理等措辞。待翻译文字继续使用既有回退。
- **改善 Acrylic 边缘与失焦模糊。** Windows 11 22H2+ 安装架构匹配的 Windows App Runtime 1.8 后，Acrylic 更好地保持屏幕边缘及失焦时的模糊效果。Aero 与较旧配置保留原有行为。对应 [#236](https://github.com/Kuddev/pebrel/issues/236)。

##### 手机交互与连续使用

- **更清晰的配对布局。** 配对卡片内依次排列连接类型、网卡与端口、操作步骤。地址变更期间隐藏旧二维码，新邀请准备完成后再显示。
- **在同一页完成配对方式切换。** 相机预览内嵌在扫码／短码／粘贴入口旁；切换方式、离开页面或应用进入后台时释放相机。未授予相机权限时，仍可使用短码和粘贴。
- **局域网恢复不再依赖设置页常开。** 已启用的桌面局域网连接会重试缺失监听，并在重启时保留自动选定的端口。手机可在断开的工作区处于前台时查找此前信任的电脑；多播发现受限时仍可手动编辑地址。
- **长对话更新时保留阅读位置。** 查看较早消息时，新增回复保留可见消息锚点与工具折叠状态；只有原本位于底部时才继续跟随，不把正在阅读旧回复的用户拉回最新消息。
- **明确的移动端显示与输入偏好。** 可选择终端主题和字体、调整字号、设置光标形状与闪烁，并启用或关闭双指缩放。编辑区、历史列表和终端视口按键盘可用空间排列，终端字体与系统界面文字缩放各自生效。
- **更可控的文件传输。** 目录加载、预览与传输支持取消；下载流式写入选定目标，上传保留已有目标文件，文件通道超时不关闭仍可用的 Shell。

##### 性能与安装来源

- **减少内嵌字体数据。** 桌面端仅内嵌默认的 Maple Mono Normal NF CN 字体，保持原有字体光栅化，以及系统和导入字体的加载行为。

- **减少重绘期间的设置读取。** 相关 GPUI 视图的主题、语言与侧栏拖宽查询读取内存设置，避免反复读盘和解析文件；保存设置及系统外观变化仍正常刷新界面。
- **减少启动阶段的阻塞准备。** 图标解码、缩放及本地目录历史记录移到 UI 线程之外；首次显示不必等全部图标准备完成，取消或被替换的图标请求也不会覆盖当前工作区。
- **有界的后台阅读处理。** 对话读取与文档处理在后台进行，屏幕快照、行更新、图片预览及阅读缓存设有大小上限。手机宽度重排复用未变化的画面，避免每次绘制重复计算。
- **按 Windows 安装渠道更新。** 带有 Scoop 标记或 Windows 包身份的安装由对应渠道管理更新，并在设置中显示来源；普通安装继续使用独立更新器。同时支持 MSIX 打包与 Scoop 清单生成。

##### 兼容性与 Preview 范围

- Android、桌面应用与中继分别维护版本。原生中继使用 v2 协议，需搭配相应手机客户端；旧版 v1 组合单独使用。
- 短码查询与局域网自动重新发现依赖本地网络发现；扫码、完整邀请及手动编辑地址仍可使用。Tailscale 需要两端地址实际可达。
- 读取桌面 SSH 会话的对话，要求远端安装 Python 3，并上报原生会话记录路径。
- 任务通知在联网期间送达，不含离线补发；Android 后台会话仍受系统进程管理约束。
- MSIX 与 Scoop 打包支持不等同于商店上架或渠道安装验收完成。最终资产与校验值随发布构建确定。

### Contributors

Thanks to everyone who contributed to this update. / 感谢参与本次更新的贡献者。

<p>
<a href="https://github.com/WilliamWang1721"><img src="https://github.com/WilliamWang1721.png?size=96" width="64" height="64" alt="@WilliamWang1721 avatar"></a>
<a href="https://github.com/JoyElliot"><img src="https://github.com/JoyElliot.png?size=96" width="64" height="64" alt="@JoyElliot avatar"></a>
<a href="https://github.com/thynomex"><img src="https://github.com/thynomex.png?size=96" width="64" height="64" alt="@thynomex avatar"></a>
<a href="https://github.com/Cec1c"><img src="https://github.com/Cec1c.png?size=96" width="64" height="64" alt="@Cec1c avatar"></a>
<a href="https://github.com/AnxForever"><img src="https://github.com/AnxForever.png?size=96" width="64" height="64" alt="@AnxForever avatar"></a>
<a href="https://github.com/galact-byte"><img src="https://github.com/galact-byte.png?size=96" width="64" height="64" alt="@galact-byte avatar"></a>
<a href="https://github.com/zhbjerry"><img src="https://github.com/zhbjerry.png?size=96" width="64" height="64" alt="@zhbjerry avatar"></a>
<a href="https://github.com/keys-cherish"><img src="https://github.com/keys-cherish.png?size=96" width="64" height="64" alt="@keys-cherish avatar"></a>
<a href="https://github.com/tavricccc"><img src="https://github.com/tavricccc.png?size=96" width="64" height="64" alt="@tavricccc avatar"></a>
<a href="https://github.com/Tettu0530"><img src="https://github.com/Tettu0530.png?size=96" width="64" height="64" alt="@Tettu0530 avatar"></a>
<a href="https://github.com/Sakyvo"><img src="https://github.com/Sakyvo.png?size=96" width="64" height="64" alt="@Sakyvo avatar"></a>
<a href="https://github.com/wyr-zal"><img src="https://github.com/wyr-zal.png?size=96" width="64" height="64" alt="@wyr-zal avatar"></a>
<a href="https://github.com/Kuddev"><img src="https://github.com/Kuddev.png?size=96" width="64" height="64" alt="@Kuddev avatar"></a>
</p>

- **[@WilliamWang1721](https://github.com/WilliamWang1721)** — Rendering settings reads, startup-directory history, SSH host duplication, default sidebar resizing, Windows ARM64 installation, advanced theme colors, Ctrl+/ and color emoji; Pi helper regression coverage. / 渲染设置读取、启动目录历史、SSH 主机复制、默认侧栏拖宽、Windows ARM64 安装、高级主题颜色、Ctrl+/ 与彩色 emoji，以及 Pi 辅助进程回归覆盖。([#140](https://github.com/Kuddev/pebrel/pull/140), [#243](https://github.com/Kuddev/pebrel/pull/243), [#267](https://github.com/Kuddev/pebrel/pull/267), [#282](https://github.com/Kuddev/pebrel/pull/282), [#284](https://github.com/Kuddev/pebrel/pull/284), [#299](https://github.com/Kuddev/pebrel/pull/299), [#300](https://github.com/Kuddev/pebrel/pull/300), [#304](https://github.com/Kuddev/pebrel/pull/304), [#318](https://github.com/Kuddev/pebrel/pull/318))
- **[@JoyElliot](https://github.com/JoyElliot)** — Windows Acrylic and first-frame behavior, Win32 control characters, SFTP conflict dialogs and pane titles. / Windows Acrylic 与首帧呈现、Win32 控制字符、SFTP 冲突弹窗及窗格标题。([#250](https://github.com/Kuddev/pebrel/pull/250), [#251](https://github.com/Kuddev/pebrel/pull/251), [#310](https://github.com/Kuddev/pebrel/pull/310), [#311](https://github.com/Kuddev/pebrel/pull/311), [#333](https://github.com/Kuddev/pebrel/pull/333))
- **[@thynomex](https://github.com/thynomex)** — Workspace controls and confirmation localization. / 工作区控件与确认文案本地化。([#133](https://github.com/Kuddev/pebrel/pull/133))
- **[@Cec1c](https://github.com/Cec1c)** — Cursor-motion foundations: preference handling, trajectory logic and tests. / 光标运动基础：设置处理、轨迹逻辑与测试。([#293](https://github.com/Kuddev/pebrel/pull/293))
- **[@AnxForever](https://github.com/AnxForever)** — Hook executable path translation across WSL. / 跨 WSL 的 Hook 程序路径转换。([#290](https://github.com/Kuddev/pebrel/pull/290))
- **[@galact-byte](https://github.com/galact-byte)** — Pi reading-position preservation during synchronized redraws. / Pi 同步重绘期间的阅读位置保持。([#234](https://github.com/Kuddev/pebrel/pull/234))
- **[@zhbjerry](https://github.com/zhbjerry)** — macOS configurable Command shortcuts and normal quit. / macOS Command 快捷键配置与正常退出。([#248](https://github.com/Kuddev/pebrel/pull/248))
- **[@keys-cherish](https://github.com/keys-cherish)** — Readable update dialogs at low terminal opacity. / 低终端不透明度下更新弹窗的可读性。([#305](https://github.com/Kuddev/pebrel/pull/305))
- **[@tavricccc](https://github.com/tavricccc)** — Traditional Chinese catalog and Taiwan terminology. / 繁体中文消息目录与台湾用语。([#301](https://github.com/Kuddev/pebrel/pull/301))
- **[@Tettu0530](https://github.com/Tettu0530)** — Japanese message-catalog expansion. / 日语消息目录扩充。([#314](https://github.com/Kuddev/pebrel/pull/314))
- **[@Sakyvo](https://github.com/Sakyvo)** — Completed Pi tool-turn outcomes and notifications. / Pi 已结束工具轮次的结果与通知。([#321](https://github.com/Kuddev/pebrel/pull/321))
- **[@wyr-zal](https://github.com/wyr-zal)** — Configurable Ctrl+wheel font zoom. / 可配置的 Ctrl+滚轮字号缩放。([#331](https://github.com/Kuddev/pebrel/pull/331))
- **[@Kuddev](https://github.com/Kuddev)** — Desktop/mobile integration, backup and restore, automation, review and release preparation; color-report correction and reviewed integration batches. / 桌面与移动端整合、备份恢复、自动化、审查与发布准备，以及配色报告修正和审核后的批次整合。([#302](https://github.com/Kuddev/pebrel/pull/302), [#337](https://github.com/Kuddev/pebrel/pull/337), [#338](https://github.com/Kuddev/pebrel/pull/338))

---

**SHA256**

- `Pebrel-v2.0.0-linux-x64-preview.AppImage`: `52941463b7b558c63fc1717d88a2d758bb67f9f1bd468c2a489be9cd7fab25d9`
- `Pebrel-v2.0.0-linux-x64-preview.deb`: `d2c8dcea66e2106f01e590730a18133c16fca08b2cdb9eab4d5cb922f80b914c`
- `Pebrel-v2.0.0-linux-x64-preview.tar.gz`: `0318dcafdb79de1a2c11bdfa61b03e12f0c227ffa55960e7fa6fc486aa5a6501`
- `Pebrel-v2.0.0-macos-arm64-preview.dmg`: `eb3a4f758f53e2571bcd9c0cbbb2560c8d43c2e4446cadac65487594a5ccc778`
- `Pebrel-v2.0.0-macos-x64-preview.dmg`: `6698b0e04b395ca99a1e33fbb3382d9c95886f07e80c85c6fb9ac794150e3e3e`
- `Pebrel-v2.0.0-windows-x64.zip`: `1bac7a1caa37b9c414667c0ce60cc132e2fde8a7d9a1ced5eecf7b5dda53419a`
- `Pebrel-v2.0.0-windows-x64-setup.exe`: `4c3ff71c6924a022717e97316acc32dd10db6972d91f33427ca502fbb7d79316`
- `Pebrel-v2.0.0-windows-arm64.zip`: `9127fa9891560a47a9d4d0458d0b6094e95ccd0fbc73623aa077618323456334`
- `Pebrel-v2.0.0-windows-arm64-setup.exe`: `234cf07fd4b9c25caebd6b55138c6d97087cccf0a7152c79882d4c35cb2bdb52`
- `Pebrel-v2.0.0-android-universal-preview.apk`: `dcef9e724e1500663613a367b41acccf84d45bf55c46e28a9ad5b1508662828c`

## 1.9.1 - 2026-09-24

### English

#### Added

- Added in-app updates for packaged macOS applications on Apple Silicon and Intel. Verified updates can install after restart or on the next launch, then restore the saved workspace. Immediate relaunch failure rolls back to the original application. Installation requires a writable application location; copies running from a disk image or App Translocation must first be moved.
- Added SSH display names to the Shell picker, Quick Jump and command palette. Named hosts show their configured name alongside the original connection target; unnamed hosts keep the previous display. Search matches both the name and target, and selecting a row still connects to the original destination.
- Added a configurable tab-rename shortcut in Settings → Key Bindings → Tabs. The default remains F2; changing or clearing the shortcut lets F2 reach terminal applications such as Codex CLI. Changes apply without restarting, and menu shortcut hints follow the effective binding.

#### Fixed

- Fixed update checks failing when GitHub returns HTTP 403 or 429. The updater falls back to the official latest-release page and checksum manifest; if verified package metadata is unavailable, manual download remains available.
- Fixed macOS terminal links not opening with Command+left click. Link gestures also work when an application enables mouse reporting, while ordinary clicks still reach the application. Hover hints show the correct platform modifier in the selected language. Addresses [#196](https://github.com/Kuddev/pebrel/issues/196).
- Fixed Windows Codex Hook commands failing during PowerShell parsing, including executable paths with spaces or special characters. Existing Pebrel-managed commands are migrated while preserving user and third-party hooks. Addresses [#254](https://github.com/Kuddev/pebrel/issues/254) and [#255](https://github.com/Kuddev/pebrel/issues/255).
- Bounded Hook event forwarding when input remains open or the receiving application stops reading, so forwarding cannot wait indefinitely and keep the helper executable locked. Already running helpers from older versions do not acquire this timeout.
- Fixed successful same-version repair installations being reported as failures when the main executable remains byte-identical. Before setup starts, the updater briefly waits for installed Hook files to become writable; a persistent lock stops the update before setup can partially replace the installation. Installer success, package verification and the expected application version remain required. Addresses [#258](https://github.com/Kuddev/pebrel/issues/258).
- Fixed dashed link underlines covering only part of Chinese and other wide characters, and restarting their pattern at spaces or font boundaries. Underlines now follow terminal columns and display scaling.
- Fixed quoted Windows, UNC and home-directory paths containing spaces being recognized only up to the first space. Link highlighting and opening use the complete quoted path.
- Fixed WSL shell-prompt links including the trailing `$` or `#`, and absolute prompt paths losing their underline. Opening an absolute WSL prompt path uses the originating distribution; copying keeps the original path text.
- Fixed missing truecolor declarations in fresh Windows and WSL panes. Applications can retain their intended message-background colors across terminal themes, including Codex user-message backgrounds. Animation output remains controlled by the CLI; Pebrel does not add or filter stars according to reasoning level.
- Fixed tab context menus mixing hardcoded Chinese with the selected interface language. Menu labels now follow the active language across all 11 supported locales, including Korean, in both sidebar and top tabs.

#### Improved

- Organized Windows Explorer integration into one normal Pebrel open command and one WSL submenu containing the installed distributions. Installation migrates Pebrel-owned flat entries while preserving unrelated or user-edited commands.
- Expanded issue forms with operating-system, shell, pane-program and connection details, and clearer reproduction and evidence fields to make problem reports easier to investigate.

Windows x64 provides an installer and portable ZIP; Windows ARM64 provides a native portable ZIP. On Windows, the installer and automatic installation remain x64-only; packaged macOS applications support in-app installation. Linux x64 packages and macOS Apple Silicon / Intel DMGs remain Preview releases.

### 中文

#### 新增

- 为 Apple Silicon 和 Intel 上的 macOS 打包应用加入应用内更新：校验通过后，可选择重启安装或下次启动时安装，并恢复已保存的工作区；新应用立即重启失败时回滚到原应用。安装位置必须可写，从磁盘映像或 App Translocation 路径运行的副本需先移动到正常安装位置。
- 在 Shell 选择器、快速跳转和命令面板中显示 SSH 主机名称：已命名的主机显示名称与原始连接目标，未命名的主机保持原来的显示。搜索同时匹配名称和目标，选择后仍连接原始地址。
- 在“设置 → 按键映射 → 标签页”中新增可修改的“重命名标签”快捷键，默认仍为 F2。修改或清除后，F2 可传递给 Codex CLI 等终端程序；设置无需重启即可生效，菜单提示同步显示实际快捷键。

#### 修复

- 修复 GitHub 返回 HTTP 403 或 429 时检查更新失败的问题；改用官方最新版本页面与校验清单恢复查询，无法取得已验证安装包信息时仍可手动下载。
- 修复 macOS 终端链接无法通过 Command+左键打开的问题；终端应用启用鼠标上报后，链接手势仍可使用，普通点击继续传给应用。悬停提示按当前语言显示对应平台的修饰键。对应 [#196](https://github.com/Kuddev/pebrel/issues/196)。
- 修复 Windows Codex Hook 命令在 PowerShell 解析阶段失败的问题，正确处理程序路径中的空格和特殊字符；迁移 Pebrel 管理的旧命令，同时保留用户及第三方 Hook。对应 [#254](https://github.com/Kuddev/pebrel/issues/254)、[#255](https://github.com/Kuddev/pebrel/issues/255)。
- 为 Hook 事件转发增加等待期限，避免输入一直未关闭或接收端停止读取时无限等待并持续占用辅助程序文件。已经运行的旧版本 Hook 不会自动获得此超时机制。
- 修复同版本修复安装成功后，仅因主程序字节未改变而误报失败的问题。启动安装器前，会短暂等待已安装的 Hook 文件恢复可写；持续占用时提前停止，避免安装器只替换部分文件。仍要求安装器成功、安装包校验通过且最终应用版本正确。对应 [#258](https://github.com/Kuddev/pebrel/issues/258)。
- 修复中文及其他宽字符的链接虚线只覆盖半个字符，以及虚线在空格或字体边界处重新起算的问题；下划线按终端列和显示缩放连续绘制。
- 修复带引号的 Windows、UNC 和主目录路径包含空格时，只识别到第一个空格的问题；链接高亮与打开操作使用完整的引号内路径。
- 修复 WSL 提示符路径把末尾 `$`、`#` 包含进链接，以及绝对路径提示符缺少下划线的问题；打开 WSL 绝对提示符路径时使用所属发行版，复制时保留原始路径文本。
- 修复新建 Windows 和 WSL 面板缺少真彩色声明的问题，使应用能在不同终端主题下保留其指定的消息背景色，包括 Codex 用户消息背景。动画仍由 CLI 决定，Pebrel 不根据思考等级添加或过滤星点。
- 修复标签右键菜单在非中文界面中混用硬编码中文的问题；侧栏和顶部标签的菜单均跟随当前界面语言，覆盖包括韩语在内的全部 11 种支持语言。

#### 改进

- 整理 Windows 资源管理器右键菜单，保留一个普通 Pebrel 打开入口，并将已安装的 WSL 发行版集中到一个子菜单中；安装时迁移 Pebrel 自有的旧平铺入口，保留无关或经过用户编辑的命令。
- 完善问题反馈表单，补充操作系统、Shell、面板程序和连接方式等信息，并明确复现步骤与日志、截图要求，便于定位问题。

Windows x64 提供安装器和 ZIP 便携包，Windows ARM64 提供原生便携 ZIP；Windows 安装器和自动安装仍仅支持 x64；macOS 打包应用支持应用内安装。Linux x64 包及 macOS Apple Silicon／Intel DMG 继续标记为 Preview。

### Contributors

<a href="https://github.com/ZiChuanLan"><img src="https://github.com/ZiChuanLan.png?size=96" width="64" height="64" alt="@ZiChuanLan avatar"></a><a href="https://github.com/YinBuLiao"><img src="https://github.com/YinBuLiao.png?size=96" width="64" height="64" alt="@YinBuLiao avatar"></a><a href="https://github.com/Kuddev"><img src="https://github.com/Kuddev.png?size=96" width="64" height="64" alt="@Kuddev avatar"></a>

- **[@ZiChuanLan](https://github.com/ZiChuanLan)** — SSH host names in the Shell picker, Quick Jump and command palette. / Shell 选择器、快速跳转及命令面板中的 SSH 主机名称。([#274](https://github.com/Kuddev/pebrel/pull/274))
- **[@YinBuLiao](https://github.com/YinBuLiao)** — Tab-menu localization, macOS Command-click links, rate-limited update recovery and macOS installation. / 标签菜单多语言、macOS Command+点击链接、更新限流恢复及 macOS 安装。([#265](https://github.com/Kuddev/pebrel/pull/265), [#266](https://github.com/Kuddev/pebrel/pull/266), [#269](https://github.com/Kuddev/pebrel/pull/269))
- **[@Kuddev](https://github.com/Kuddev)** — Hook execution and lifetime, repair installation, terminal links and colors, Explorer integration, configurable tab renaming and issue reporting. / Hook 执行与生命周期、修复安装、终端链接和颜色、资源管理器集成、可配置的标签重命名及问题反馈。([#257](https://github.com/Kuddev/pebrel/pull/257), [#260](https://github.com/Kuddev/pebrel/pull/260), [#261](https://github.com/Kuddev/pebrel/pull/261), [#262](https://github.com/Kuddev/pebrel/pull/262), [#263](https://github.com/Kuddev/pebrel/pull/263), [#264](https://github.com/Kuddev/pebrel/pull/264), [#272](https://github.com/Kuddev/pebrel/pull/272))

---

**SHA256**

Checksums will be filled from the final release artifacts. / 校验值将在最终发布产物生成后填写。

- `Pebrel-v1.9.1-linux-x64-preview.AppImage`: `PENDING FINAL BUILD`
- `Pebrel-v1.9.1-linux-x64-preview.deb`: `PENDING FINAL BUILD`
- `Pebrel-v1.9.1-linux-x64-preview.tar.gz`: `PENDING FINAL BUILD`
- `Pebrel-v1.9.1-macos-arm64-preview.dmg`: `PENDING FINAL BUILD`
- `Pebrel-v1.9.1-macos-x64-preview.dmg`: `PENDING FINAL BUILD`
- `Pebrel-v1.9.1-windows-x64.zip`: `PENDING FINAL BUILD`
- `Pebrel-v1.9.1-windows-x64-setup.exe`: `PENDING FINAL BUILD`
- `Pebrel-v1.9.1-windows-arm64.zip`: `PENDING FINAL BUILD`

## 1.9.0 - 2026-09-22

### English

#### Added

- Added a native Windows ARM64 portable ZIP, alongside the Windows x64 installer and portable ZIP. ARM64 builds use a native runner and include matching ARM64 Hook and console runtime binaries.
- Added Kimi Code recognition, native session commands and managed lifecycle hooks, including its icon and terminal activity states.
- Added a dedicated Agents settings page for Claude Code, Codex, OpenCode, Cursor Agent, Kimi Code, Pi, Oh My Pi, GitHub Copilot and Grok. It shows detected CLI paths and actual Hook installation status beside each integration switch. Automatic Hook management is available on Windows.
- Added configurable notification duration: keep the existing defaults, choose 5, 10, 30 or 90 seconds, or keep notifications visible until dismissed. The selected duration takes precedence over an Agent's default banner lifetime.
- Added a persistent terminal font-ligature setting, enabled by default and applied to open sessions without restarting them. Addresses [#220](https://github.com/Kuddev/pebrel/issues/220).
- Added a Sponsors page under Settings → Home → Project and support, introducing Fluxion AI with its sign-up link.

#### Fixed

- Fixed Codex cold restoration using a Hook group identifier instead of the native conversation identity. Saved sessions with an older or unrecognized transcript filename retain their existing valid conversation ID.
- Fixed missing Windows local Codex identities by recovering the native conversation ID and file path from the running process. Later lifecycle-only events retain the verified identity.
- Fixed dead-end Codex restoration when a saved conversation no longer exists: recovery opens the native conversation chooser, including from CMD, and the tab menu offers an explicit conversation choice.
- Fixed the session crash-loop breaker counting a launch as failed while a restored AI conversation was still unconfirmed. Normal exits with a Codex conversation waiting at its startup prompts no longer quarantine the whole workspace after three launches, and the saved conversation target is retained for the next launch.
- Fixed shutdown getting stuck when some AI identities cannot be collected. Users can save the known state and exit; save errors and subsequently changed editor drafts still keep the application open.
- Fixed AI failures and cancellations appearing as successful completion. Claude failure events and Pi retry-aware outcomes now use the shared result handling.
- Fixed notification replacements retaining an old result or expiry deadline. A refreshed pane result uses the selected duration, and an older timer cannot dismiss its replacement.
- Fixed supported AI confirmation actions by checking that the request is still current and completing the required key-down/key-up sequence. Windows notification activation restores the corresponding application window.
- Fixed WSL Hook installation and event delivery to use the distribution's own user configuration. Command completions include the distribution and user options.
- Fixed inherited Ctrl+C suppression preventing interruption of CMD child commands, while preserving selection copying.
- Fixed native CMD command activity detection, multiline input and echoed text at pending-wrap boundaries.
- Fixed application 256-color blocks being overwritten by terminal prompt colors, while retaining explicit custom color overrides.
- Fixed saved SSH hosts ignoring the available system SSH agent in automatic authentication mode.
- Fixed terminal working-directory copying to use the path reported by the shell, including guest paths, while normal selection copying retains the original text.
- Fixed terminal and answer-reader opening of supported local Markdown links, file URIs and relative paths. Paths containing spaces, Chinese text or parentheses resolve against the originating pane's directory; missing paths produce visible feedback. Addresses [#203](https://github.com/Kuddev/pebrel/issues/203).
- Fixed file-editor selections and search matches blending into light and dark backgrounds. Plain-text and code editors reveal the configured workspace background, and the active line follows the theme.
- Fixed long Markdown outline headings overlapping adjacent rows. Full titles remain available through tooltips and copying. Addresses [#184](https://github.com/Kuddev/pebrel/issues/184).
- Fixed interrupted Markdown drags leaving a selection that continues to grow when the pointer moves without a pressed button.
- Fixed code-language menus extending beyond narrow windows and kept their search field and keyboard activation usable.
- Fixed SSH host icons appearing off-center because a font glyph's visible outline differs from its text advance.
- Removed the duplicate title preview shown while dragging a tab.

#### Improved

- Markdown opens in read-only rendered mode. Text selection, copying, code copying and formula actions remain available; editing requires an explicit switch to source mode.
- Code-block language selection remains available in the reader. It changes syntax highlighting without rewriting the Markdown, survives scrolling away and back, and leaves copied code unchanged.
- Kept source-mode drafts when returning to the reader, while preventing undo/redo shortcuts from editing the document in read-only mode.
- Bounded Markdown presentation work with virtual rows, visible-block image ownership and release of inactive document layouts. These changes reduce repeated work without imposing a machine-specific memory or speed promise.
- Reused repository snapshots and rendered visible Git/SVN drawer rows to reduce repeated work in large repositories.
- Centered the Agents page, enlarged all nine Agent marks using SVG assets, and separated CLI discovery from Hook installation status. Long paths remain accessible through tooltips.
- Improved settings search, SSH connection cards and filters, file-panel control alignment, and command-group navigation, ordering and add actions.
- Preserved other integrations and user-owned configuration when installing or removing a managed Agent Hook.
- Temporarily hid the backup entry from the settings sidebar and search; cloud-backup controls are not exposed in this release.

Windows x64 includes an installer and portable ZIP; Windows ARM64 includes a native portable ZIP. The installer and in-app automatic installation remain x64-only. Linux x64 packages and macOS Apple Silicon/Intel DMGs retain their Preview designation. macOS requires version 14 or later. Molecular structure rendering remains disabled.

### 中文

#### 新增

- 新增：Windows ARM64 原生便携 ZIP，与 Windows x64 安装器及便携 ZIP 一同提供。ARM64 使用原生运行器构建，并配套 ARM64 Hook 辅助程序与控制台运行时。
- 新增：Kimi Code 识别、原生会话命令和受管理的生命周期 Hook，包含品牌图标及终端活动状态。
- 新增：独立 Agents 设置页，覆盖 Claude Code、Codex、OpenCode、Cursor Agent、Kimi Code、Pi、Oh My Pi、GitHub Copilot 和 Grok。每项显示检测到的 CLI 路径，并在开关旁显示实际 Hook 安装状态；自动 Hook 管理适用于 Windows。
- 新增：通知停留时长设置：保持既有默认值，或选择 5、10、30、90 秒以及手动关闭。用户选择的时长优先于 Agent 自带的横幅默认时长。
- 新增：可持久保存的终端字体连字开关，默认开启，并可应用于已打开的会话，无需重启终端。对应 [#220](https://github.com/Kuddev/pebrel/issues/220)。
- 新增：设置首页「项目与支持」中的赞助商页面，介绍赞助商 Fluxion AI 并提供注册链接。

#### 修复

- 修复：Codex 冷恢复误用 Hook 分组标识而非原生对话身份的问题。旧快照中的会话文件名无法识别时，保留原有有效对话 ID。
- 修复：Windows 本地 Codex 身份缺失的问题，可从运行中的进程找回原生对话 ID 和文件路径；后续仅包含生命周期信息的事件会保留已核验身份。
- 修复：保存的 Codex 对话不存在时恢复流程无法继续的问题：包括 CMD 在内，可打开原生会话选择器，标签菜单也提供主动选择对话的入口。
- 修复：已恢复的 AI 对话尚未确认时，本次启动被会话断路器误计为失败的问题。Codex 对话停在启动提示上、正常退出三次后，不再把整个工作区隔离到 `session.crashed.json`；已保存的对话目标保留至下次启动。
- 修复：部分 AI 身份无法取得时关闭流程卡住的问题。用户可以保存已知状态并退出；保存失败或编辑器草稿随后发生变化时仍保持应用打开。
- 修复：AI 失败和取消事件被显示为成功完成的问题，Claude 失败事件及 Pi 重试后的结果统一进入通知结果处理。
- 修复：通知替换后残留旧结果或旧到期时间的问题。新的窗格结果遵循选定时长，旧计时器不能关闭替换后的通知。
- 修复：受支持 AI 确认动作：发送前检查请求仍然有效，并完成必要的按下、释放按键序列；Windows 通知激活时恢复对应应用窗口。
- 修复：WSL Hook 安装与事件传递，使用发行版自身的用户配置；命令补全同步包含发行版和用户选项。
- 修复：继承的 Ctrl+C 忽略状态导致 CMD 子命令无法中断的问题，同时保留选区复制。
- 修复：原生 CMD 命令活动检测、多行输入以及等待折行边界的回显文本跟踪。
- 修复：应用的 256 色块被终端提示符颜色覆盖的问题，保留明确配置的自定义颜色覆盖。
- 修复：已保存 SSH 主机在自动认证时忽略可用系统 SSH 代理的问题。
- 修复：终端工作目录复制，改为复制 Shell 上报的路径，包括访客环境路径；普通选区复制保留原始文字。
- 修复：终端和回答阅读页打开受支持的本地 Markdown 链接、文件 URI 及相对路径的行为。含空格、中文或括号的路径按原窗格目录解析，路径缺失时提供可见反馈。对应 [#203](https://github.com/Kuddev/pebrel/issues/203)。
- 修复：文件编辑器选区与查找命中融入浅色、深色背景的问题；普通文本和代码编辑器可透出已配置的工作区背景图，光标所在行跟随主题。
- 修复：Markdown 目录长标题压住相邻行的问题，完整标题仍可通过悬停提示和复制取得。对应 [#184](https://github.com/Kuddev/pebrel/issues/184)。
- 修复：Markdown 拖选被中断后，未按住鼠标移动仍继续扩大选区的问题。
- 修复：代码语言菜单在窄窗口中越界的问题，并保持搜索框和键盘操作可用。
- 修复：SSH 主机图标因字体可见轮廓与排版宽度不同而偏离中心的问题。
- 修复：移除拖动标签时重复出现的标题预览。

#### 改进

- 改进：Markdown 默认以只读方式渲染，保留文字选择、复制、代码复制及公式操作；编辑需要显式切换到源码模式。
- 改进：阅读模式仍可选择代码块语言，只改变语法高亮，不改写 Markdown；滚动离开再返回后保留选择，复制得到的代码内容不变。
- 改进：从源码模式返回阅读页时保留草稿，同时阻止只读模式下的撤销、重做快捷键修改文档。
- 改进：Markdown 使用虚拟列表、可见代码块和图片资源管理，并释放非活动文档的布局缓存，减少重复工作；不把单机结果写成固定的内存或速度承诺。
- 改进：Git／SVN 抽屉复用仓库快照，仅渲染可见条目，减少大型仓库中的重复工作。
- 改进：Agents 页面整体居中，九种 Agent 图标使用放大的 SVG 资源；CLI 是否存在与 Hook 是否安装分别展示，长路径可通过悬停提示查看。
- 改进：设置搜索、SSH 连接卡片和筛选、文件面板控件对齐，以及命令分组的导航、排序和新增操作。
- 改进：安装或移除受管理的 Agent Hook 时，保留其他集成及用户已有配置。
- 改进：暂时隐藏设置侧栏和搜索中的备份入口，本版不开放云备份控件。

Windows x64 提供安装器和 ZIP 便携包，Windows ARM64 提供原生便携 ZIP；安装器和应用内自动安装仍仅支持 x64。Linux x64 包及 macOS Apple Silicon／Intel DMG 继续标记为 Preview。macOS 最低版本为 14。分子结构渲染仍处于禁用状态。

### Contributors

<a href="https://github.com/Traveritas"><img src="https://github.com/Traveritas.png?size=96" width="64" height="64" alt="@Traveritas avatar"></a><a href="https://github.com/galact-byte"><img src="https://github.com/galact-byte.png?size=96" width="64" height="64" alt="@galact-byte avatar"></a><a href="https://github.com/821869798"><img src="https://github.com/821869798.png?size=96" width="64" height="64" alt="@821869798 avatar"></a><a href="https://github.com/tataraDM"><img src="https://github.com/tataraDM.png?size=96" width="64" height="64" alt="@tataraDM avatar"></a><a href="https://github.com/Aschenbath"><img src="https://github.com/Aschenbath.png?size=96" width="64" height="64" alt="@Aschenbath avatar"></a><a href="https://github.com/Kuddev"><img src="https://github.com/Kuddev.png?size=96" width="64" height="64" alt="@Kuddev avatar"></a>

- **[@Traveritas](https://github.com/Traveritas)** — Kimi Code hooks, recognition and branding. / Kimi Code Hook、识别和品牌图标。([#197](https://github.com/Kuddev/pebrel/pull/197))
- **[@galact-byte](https://github.com/galact-byte)** — CMD interrupts and activity, terminal application colors and Pi notification outcomes. / CMD 中断与活动、终端应用配色及 Pi 通知结果。([#206](https://github.com/Kuddev/pebrel/pull/206), [#207](https://github.com/Kuddev/pebrel/pull/207), [#208](https://github.com/Kuddev/pebrel/pull/208), [#215](https://github.com/Kuddev/pebrel/pull/215), [#216](https://github.com/Kuddev/pebrel/pull/216))
- **[@821869798](https://github.com/821869798)** — Markdown links and local file opening from terminals and the answer reader. / 终端及回答阅读页的 Markdown 链接和本地文件打开。([#204](https://github.com/Kuddev/pebrel/pull/204))
- **[@tataraDM](https://github.com/tataraDM)** — Readable single-line Markdown outline headings. / 修复 Markdown 目录长标题挤压。([#191](https://github.com/Kuddev/pebrel/pull/191))
- **[@Aschenbath](https://github.com/Aschenbath)** — Configurable notification duration and persistent notifications. / 可配置的通知停留时长和常驻通知。([#131](https://github.com/Kuddev/pebrel/pull/131))
- **[@Kuddev](https://github.com/Kuddev)** — Desktop integration, actionable notifications, session restoration, Markdown reader, Agents UI, review and release integration. / 桌面整合、可操作通知、会话恢复、Markdown 阅读、Agents 界面、审核及发布整合。([#210](https://github.com/Kuddev/pebrel/pull/210), [#217](https://github.com/Kuddev/pebrel/pull/217), [#221](https://github.com/Kuddev/pebrel/pull/221), [#222](https://github.com/Kuddev/pebrel/pull/222), [#225](https://github.com/Kuddev/pebrel/pull/225), [#227](https://github.com/Kuddev/pebrel/pull/227), [#231](https://github.com/Kuddev/pebrel/pull/231), [#232](https://github.com/Kuddev/pebrel/pull/232))

---

**SHA256**

- `Pebrel-v1.9.0-linux-x64-preview.AppImage`: `4da5ea590a82ab4f89dca14df1399e7c2cd27fa4fe308da6f0e95b8aa9ae7d22`
- `Pebrel-v1.9.0-linux-x64-preview.deb`: `bb6fff964942b750a794f2ea148e851719430dfffd9bb086a13e2f1e67d87722`
- `Pebrel-v1.9.0-linux-x64-preview.tar.gz`: `6526ed5f2f883bb5ca9600d2685c929056fbae9f2450259f34d65093a18deda6`
- `Pebrel-v1.9.0-macos-arm64-preview.dmg`: `daf2c6c381fbdf84c33c132e9c6c247e9f9dc6e86292cc5be855e635e6cfa6f3`
- `Pebrel-v1.9.0-macos-x64-preview.dmg`: `9f3f1465be9e1f3489be09ccf336d5bdc0a6ae40185062f677a6e857d47e1fe0`
- `Pebrel-v1.9.0-windows-x64.zip`: `1c219946450c7d93993394fd6d40c6e234d77547c9b4a98106c0d33ada9c27f9`
- `Pebrel-v1.9.0-windows-x64-setup.exe`: `52cefcdae9cd98035bcdd45944c020fc9acf9c2c497147ba337ed15069a07fe6`
- `Pebrel-v1.9.0-windows-arm64.zip`: `e2d062089afb19ddb9e3d078cc7f460a1d67cb36d95400cebab837f9fabda092`

## 1.8.2 - 2026-09-17

### English

#### Added

- Added Windows Explorer entries for opening a folder in a registered WSL distribution. Both a folder's context menu and the folder-background menu offer the distribution choices installed with Pebrel.
- Added `--shell <id>` to select a Shell or saved terminal profile for a new terminal. The choice reaches both a fresh launch and an already-running instance; an explicitly supplied directory overrides the profile's saved directory without changing the saved profile.
- Added persistent command groups, with drag-and-drop assignment and context-menu actions to move commands between groups or return them to Ungrouped. Deleting a group keeps its commands. This covers the grouping portion of the request; default-collapsed groups and automatic grouping by tool remain pending. Addresses [#149](https://github.com/Kuddev/nebula/issues/149).
- Added persistent deletion of built-in command recipes. Removed recipes stay hidden after reopening the command manager, including after changes from another window; saved user commands are retained.

#### Fixed

- Fixed WSL repeatedly printing `PROMPT_COMMAND` syntax errors at `__pebrel_connection() {` when Windows line endings entered embedded Shell scripts. Shared scripts are normalized before injection, preserving command exit codes and existing user SSH functions. Addresses [#188](https://github.com/Kuddev/nebula/issues/188).
- Fixed Git Bash leaving leading characters behind when editing or clearing wrapped input in byte-oriented locales. The managed prompt uses an ASCII marker when required and retains the Unicode marker in UTF-8 locales.
- Fixed premature completion notifications when the integration reports active background commands or monitors, which were previously missed by the background-work counter.
- Fixed hook-enabled AI sessions showing a completion toast when the screen was inferred to be idle while work was still running. Completion notifications now follow the integration’s turn events. Addresses [#162](https://github.com/Kuddev/nebula/issues/162).
- Fixed background operations briefly opening console windows on Windows, including process probes, Git operations and SSH helper commands.
- Fixed SSH terminals retaining their initial grid size after resizing a window or pane; the visible grid and remote terminal now receive the updated dimensions.
- Fixed "Reveal in file manager" opening the wrong folder when a Windows path contains spaces. The containing folder opens with the requested file selected. Addresses [#167](https://github.com/Kuddev/nebula/issues/167).
- Fixed moving the final tab to another window triggering a conflicting workspace update when the original window closes. Addresses [#150](https://github.com/Kuddev/nebula/issues/150).
- Fixed saved SSH connection names being replaced by remote directory or program titles. Both the sidebar and top-tab layouts retain the configured connection name. Addresses [#164](https://github.com/Kuddev/nebula/issues/164).
- Fixed Windows SSH configuration and identity-file paths containing spaces or quotes. Host discovery and connection resolution use the same user configuration file.
- Fixed SSH connection tests mishandling host-key confirmation and cancellation. Closing or editing the connection cancels the owned test, and an old result cannot overwrite the edited connection's status.
- Fixed the multiline command editor collapsing instead of retaining a usable editing height.
- Fixed Windows taskbar and relaunch icon properties and refreshed matching pinned shortcuts while preserving their launch arguments.

#### Improved

- Integrated keyboard-binding search into the global settings search, including action names and key combinations. Searching for the keyboard-settings section still shows the complete page.
- Made short, fixed settings choices directly visible as segmented buttons, including tab placement, new-tab position, display density and completion style.
- Expanded terminal-tab hover details to show the connection, working directory and current program or AI task without replacing the tab's stable name.
- Improved fallback handling for simple SSH configurations when the system SSH client cannot expand them. Advanced directives that require OpenSSH report a clear error instead of silently resolving an incomplete connection.
- Simplified the built-in recipes to selected Docker/Conda operations and Python/Git installation commands, while preserving saved user commands and persistent deletion choices.

Windows packages include a Pebrel installer and portable ZIP. Linux x64 packages and macOS Apple Silicon/Intel DMGs retain their Preview designation. macOS requires version 14 or later. Molecular structure rendering remains disabled.

### 中文

#### 新增

- 新增：Windows 资源管理器可选择已注册的 WSL 发行版打开目录；文件夹及文件夹空白处的右键菜单均提供随 Pebrel 安装注册的发行版选项。
- 新增：`--shell <id>` 可为新终端指定 Shell 或已保存的终端配置；首次启动和已运行实例都能接收该选择。本次明确指定的目录覆盖配置保存的目录，保存的配置本身保持不变。
- 新增：可持久保存的命令分组，支持拖动分配、右键移入其他分组或移回“未分组”；删除分组会保留其中的命令。本次完成分组部分，默认折叠及按工具自动分类仍待实现。对应 [#149](https://github.com/Kuddev/nebula/issues/149)。
- 新增：内置命令配方支持持久删除；重新打开命令管理器或从另一窗口修改后，被删除的配方仍保持隐藏，用户保存的命令予以保留。

#### 修复

- 修复：Windows 换行符混入内置 Shell 脚本后，WSL 在 `__pebrel_connection() {` 处反复输出 `PROMPT_COMMAND` 语法错误的问题。共享脚本在注入前统一换行，保留命令退出码及用户已有的 SSH 函数。对应 [#188](https://github.com/Kuddev/nebula/issues/188)。
- 修复：Git Bash 在按字节处理字符的语言环境中，编辑或清空折行输入后残留行首字符的问题；受管理的提示符在需要时使用 ASCII 标记，在 UTF-8 环境中保留 Unicode 标记。
- 修复：集成已上报正在运行的后台命令或监控任务，却因后台任务统计遗漏而提前弹出完成通知的问题。
- 修复：已启用 Hook 的 AI 会话仍在工作时，因屏幕被推断为空闲而弹出完成提示的问题；完成通知改为依据集成上报的回合事件。对应 [#162](https://github.com/Kuddev/nebula/issues/162)。
- 修复：Windows 后台操作短暂弹出控制台窗口的问题，覆盖进程探测、Git 操作及 SSH 辅助命令等路径。
- 修复：调整窗口或窗格尺寸后，SSH 终端仍保持初始网格大小的问题；可见网格与远端终端同步接收新的尺寸。
- 修复：Windows 路径含空格时，“在文件管理器中显示”打开错误目录的问题；现在会打开所在目录并选中目标文件。对应 [#167](https://github.com/Kuddev/nebula/issues/167)。
- 修复：将最后一个标签移动到另一窗口、原窗口随之关闭时触发工作区更新冲突的问题。对应 [#150](https://github.com/Kuddev/nebula/issues/150)。
- 修复：已保存的 SSH 连接名称被远端目录或程序标题替换的问题；侧栏和顶部标签布局均保留配置中的连接名称。对应 [#164](https://github.com/Kuddev/nebula/issues/164)。
- 修复：Windows SSH 配置及密钥文件路径含空格或引号时的处理问题；主机发现与连接解析使用同一份用户配置文件。
- 修复：SSH 连接测试中的主机密钥确认和取消处理；关闭或编辑连接会取消该测试，旧测试结果不能覆盖修改后连接的状态。
- 修复：多行命令编辑器收缩、无法保持可用编辑高度的问题。
- 修复：Windows 任务栏和重新启动入口的图标属性，并在保留启动参数的同时刷新匹配的已固定快捷方式。

#### 改进

- 改进：快捷键搜索统一接入设置页全局搜索，支持动作名称和按键组合；搜索快捷键设置分类时仍展示完整页面。
- 改进：选项较少且固定的设置直接显示为分段按钮，覆盖标签布局、新标签位置、显示密度和补全样式等选项。
- 改进：终端标签悬停提示展示连接、工作目录及当前程序或 AI 任务，同时保留稳定的标签名称。
- 改进：系统 SSH 客户端无法展开配置时，对简单 SSH 配置提供回退处理；需要 OpenSSH 的高级指令会明确报错，避免静默使用不完整的连接配置。
- 改进：将内置命令配方精简为选定的 Docker／Conda 操作及 Python／Git 安装命令，保留用户保存的命令和已持久保存的删除选择。

Windows 提供 Pebrel 安装器和 ZIP 便携包；Linux x64 包以及 macOS Apple Silicon／Intel DMG 继续标记为 Preview。macOS 最低运行版本为 14。分子结构渲染仍处于禁用状态。

### Contributors

<a href="https://github.com/AnxForever"><img src="https://github.com/AnxForever.png?size=96" width="64" height="64" alt="@AnxForever avatar"></a><a href="https://github.com/AlanWanco"><img src="https://github.com/AlanWanco.png?size=96" width="64" height="64" alt="@AlanWanco avatar"></a><a href="https://github.com/Traveritas"><img src="https://github.com/Traveritas.png?size=96" width="64" height="64" alt="@Traveritas avatar"></a><a href="https://github.com/Kuddev"><img src="https://github.com/Kuddev.png?size=96" width="64" height="64" alt="@Kuddev avatar"></a>

- **[@AnxForever](https://github.com/AnxForever)** — Fixed premature notifications and background console popups; added Shell selection and WSL Explorer entries. / 修复通知提前触发与后台控制台弹窗，新增 Shell 选择及 WSL 资源管理器入口。([#142](https://github.com/Kuddev/pebrel/pull/142), [#143](https://github.com/Kuddev/pebrel/pull/143), [#145](https://github.com/Kuddev/pebrel/pull/145))
- **[@AlanWanco](https://github.com/AlanWanco)** — Kept the SSH terminal grid and remote PTY synchronized on resize. / 修复调整尺寸后 SSH 终端网格与远端 PTY 不同步的问题。([#166](https://github.com/Kuddev/pebrel/pull/166))
- **[@Traveritas](https://github.com/Traveritas)** — Fixed revealing files whose Windows paths contain spaces. / 修复 Windows 路径含空格时无法正确定位文件的问题。([#168](https://github.com/Kuddev/pebrel/pull/168))
- **[@Kuddev](https://github.com/Kuddev)** — Fixed tab, SSH, Git Bash and WSL issues; improved command management and settings, and completed review and release integration. / 修复标签、SSH、Git Bash 与 WSL 问题，改进命令管理和设置，并完成审核与发布整合。([#171](https://github.com/Kuddev/pebrel/pull/171), [#173](https://github.com/Kuddev/pebrel/pull/173), [#175](https://github.com/Kuddev/pebrel/pull/175), [#183](https://github.com/Kuddev/pebrel/pull/183), [#189](https://github.com/Kuddev/pebrel/pull/189))

---

**SHA256**

- `Pebrel-v1.8.2-windows-x64.zip`: `9a1957a337b7747ba9a47ddf7be40d159e5fd33ab6b57efc6e1643bab5360ade`
- `Pebrel-v1.8.2-windows-x64-setup.exe`: `8c72f4921e663a70b2e9c2aa142388301396263f77b3ff4841ce096b75ad74d4`
- `Pebrel-v1.8.2-linux-x64-preview.AppImage`: `44da90755aa94734c434e00232f8ad17b5d7ebca1fe6ef898702629742272e61`
- `Pebrel-v1.8.2-linux-x64-preview.deb`: `3506a149ed0893ebb25e9a56b327f33187e3321f617594beda9a9fea4839af65`
- `Pebrel-v1.8.2-linux-x64-preview.tar.gz`: `304dcd53067493a7a82b34731ecdd2afc376e936a81b4671b9078ab465f334ae`
- `Pebrel-v1.8.2-macos-arm64-preview.dmg`: `e54bea2d9b30ec2f46dfd3dbf798ab45de6c4bab3f15a880da16c91758a6f3b4`
- `Pebrel-v1.8.2-macos-x64-preview.dmg`: `ca7e90b6c3dee0b9d3f844e2e2f1eb517dbaa6b5b5ef5ac9ea0b1fd598b8d14a`

## 1.8.1 - 2026-09-15

### English

#### Added

- Added seven scrollback limits: 1,000 / 2,000 / 5,000 / 10,000 / 20,000 / 50,000 / 100,000 lines. The default remains 10,000; changes apply to new terminals without truncating open sessions.
- Added a wheel-speed control from 0.25× to 4.00×, defaulting to 1.00×. Dragging previews the speed and releasing saves it; trackpad pixel scrolling, font zoom and completion-list scrolling keep their existing behavior.
- Added a custom theme library with saved snapshots, a preview editor, and theme import/export. Saved themes can retain terminal colors, typography and window appearance alongside the built-in themes.
- Added optional background update downloads and an option to install a verified download on the next application launch on Windows.

#### Fixed

- Fixed command history and completion candidates leaking between the parent shell and typed SSH/WSL connections. Integrated shell reports switch the active context and restore it on return; native PowerShell predictions retain the user's configuration.
- Restored the default terminal font to the exact Maple Mono Normal NF CN font bundled with 1.7.0 after the default changed in 1.8.0. Explicitly selected custom fonts remain available. Addresses [#148](https://github.com/Kuddev/nebula/issues/148).
- Fixed update checks and installer downloads ignoring the application's proxy configuration, including proxy exclusions and SOCKS connections.
- Fixed scheduled updates merging saved windows into one window. Update recovery retains each window's tabs and active tab; this does not change desktop position or window-size restoration.
- Fixed the Windows installer failing to reuse its registered installation directory when updating an existing installation.
- Restored the 1.7 tab-status alignment and prevented status glyphs from being clipped.

#### Improved

- Reduced unused scrollback allocations and reclaimed oversized row capacity when narrowing terminals, while preserving retained history and content. Large width reductions can take longer during synchronous reclamation; savings depend on the workload.
- Improved Pi conversation recovery by retaining the native session ID and session file together with each pane's shell and working directory. Failed restoration keeps the original target available for retry instead of treating command submission as successful recovery. Addresses [#146](https://github.com/Kuddev/nebula/issues/146).
- Improved Windows update handoff: save workspace state before exit, wait for the old process to stop before installing, verify the installer, and retain failure details when installation or restart does not complete.
- Improved cleanup of terminals on Windows when panes close, including console resources and process-monitoring handles; retained font ownership while text rendering still needs it.

Windows packages include a Pebrel installer and portable ZIP. Linux x64 packages and macOS Apple Silicon/Intel DMGs retain their Preview designation. macOS requires version 14 or later. Molecular structure rendering remains disabled.

### 中文

#### 新增

- 新增：七档回滚行数：1,000 / 2,000 / 5,000 / 10,000 / 20,000 / 50,000 / 100,000。默认仍为 10,000，仅影响新建终端，不截断已打开会话的历史。
- 新增：0.25×～4.00× 滚轮速度控制，默认 1.00×；拖动即时预览，松手保存。触控板像素滚动、字体缩放和补全列表滚动保持原有行为。
- 新增：自定义主题库，支持保存主题快照、预览编辑和主题导入导出；可在内置主题之外保存终端配色、字体排版及窗口外观。
- 新增：Windows 可选的后台更新下载，以及在下次启动应用时安装已校验下载包的选项。

#### 修复

- 修复：父 Shell 与手动进入的 SSH／WSL 连接之间混用命令历史和补全候选的问题；根据集成 Shell 的回执切换当前环境，返回后恢复父环境，并保留用户配置的 PowerShell 原生预测。
- 修复：将 1.8.0 更换后的默认终端字体恢复为与 1.7.0 完全相同的内置 Maple Mono Normal NF CN；用户明确选择的自定义字体仍可使用。对应 [#148](https://github.com/Kuddev/nebula/issues/148)。
- 修复：检查更新和下载安装器时忽略应用代理配置的问题，包括代理排除规则与 SOCKS 连接。
- 修复：计划更新将已保存的多个窗口合并成一个窗口的问题；更新恢复时保留各窗口的标签及活动标签，不改变桌面位置或窗口尺寸的恢复行为。
- 修复：Windows 安装器更新已有安装时未复用已注册安装目录的问题。
- 修复：恢复 1.7 的标签状态对齐方式，避免状态符号被裁切。

#### 改进

- 改进：减少闲置回滚行的预分配，并在缩窄终端时回收过大的行容量，保留历史行数及内容；大幅缩列时同步回收可能增加耗时，节省量取决于实际负载。
- 改进：Pi 会话恢复同时保留原生会话 ID、会话文件，以及各窗格的 Shell 和工作目录。恢复失败时保留原目标以便重试，不再仅凭恢复命令已提交就视为恢复成功。对应 [#146](https://github.com/Kuddev/nebula/issues/146)。
- 改进：Windows 更新交接在退出前保存工作区，等待旧进程退出后再安装，校验安装包，并在安装或重启未完成时保留失败详情。
- 改进：Windows 关闭窗格时释放控制台资源及进程监测句柄，并在文字渲染仍需使用字体时保持其有效。

Windows 提供 Pebrel 安装器和 ZIP 便携包；Linux x64 包以及 macOS Apple Silicon／Intel DMG 继续标记为 Preview。macOS 最低运行版本为 14。分子结构渲染仍处于禁用状态。

---

**SHA256**

- `Pebrel-v1.8.1-windows-x64.zip`: `4e6315d47c4b8d1db612a7ada0231c88b570dfd7dd1faec56bd498a8a2face18`
- `Pebrel-v1.8.1-windows-x64-setup.exe`: `1b94feebd50d135fa6e7330830659dc38457b4f5b4f6216eeabd64a1e415eccf`
- `Pebrel-v1.8.1-linux-x64-preview.AppImage`: `7b098a1806e20c22c6d34a848be26207108e9ceae9d15522b8ae0b2319c15aca`
- `Pebrel-v1.8.1-linux-x64-preview.deb`: `0b218ceda32e96f92eadec33e166211222b71faf4661cf54a4b8824789f7a18d`
- `Pebrel-v1.8.1-linux-x64-preview.tar.gz`: `26b5e01f543a014cf6250fc7dbfc8db9d19c38e5549f0c433b03637dc6550ea0`
- `Pebrel-v1.8.1-macos-arm64-preview.dmg`: `e1f0858bb507185fd4903ce2ca8308cf88d7e07172357c3f33b1f246a3d35c7f`
- `Pebrel-v1.8.1-macos-x64-preview.dmg`: `5b2dcd220a958646b04c8a6425f314ed58505ec4a015d141454cf23f75617de4`

## 1.8.0 - 2026-09-14

### English

#### Added

- Added confirmation before restoring default settings, with Cancel, Escape and backdrop dismissal available before any preferences change. Contributed by [@WilliamWang1721](https://github.com/WilliamWang1721) in [#115](https://github.com/Kuddev/pebrel/pull/115).
- Added Windows login-startup and silent-start switches in Settings → Advanced → Session lifecycle. Silent startup enables the tray so the window can be reopened; an explicit directory launch still opens a visible window. Contributed by [@WilliamWang1721](https://github.com/WilliamWang1721) in [#117](https://github.com/Kuddev/pebrel/pull/117).
- Added an independent interface text-size control, adjustable from 10 to 24 px without changing terminal text size. Contributed by [@WilliamWang1721](https://github.com/WilliamWang1721) in [#127](https://github.com/Kuddev/pebrel/pull/127).
- Added a separate terminal font fallback list for Chinese and other full-width characters. Font choices apply on Enter or leaving the field; the English and Chinese fields both default to bundled Maple Mono NF CN. Contributed by [@WilliamWang1721](https://github.com/WilliamWang1721) in [#127](https://github.com/Kuddev/pebrel/pull/127).
- Added “Focus follows mouse” in Settings → Interaction, off by default, and “Dim inactive panes” in Settings → Appearance, on by default. Both preferences take effect immediately.
- Added right-click actions to the Shell launcher for choosing the default Shell and, on Windows, opening the selected Shell inside a new administrator Pebrel window.
- Added Connect, Edit, and Delete to SSH launcher context menus. Delete uses the existing confirmation and undo flow.
- Added Trae CLI recognition and its tab icon, plus a dedicated Oh My Pi icon.
- Added CodeBuddy CLI recognition and its color tab icon, including the `codebuddy`, `cbc`, `codebuddy-code` and `codebuddy-lowmem` commands. Prewarm commands and old welcome text alone do not establish a foreground AI session.

#### Fixed

- Fixed font candidates being clipped near the window edge or covering their input after settings-page scrolling. The list opens above the field when needed, and both terminal-font fields align and display the current font.
- Fixed a bare `pebrel` launch opening a new terminal in the wrong directory. The inherited launch directory is preserved, including when handing the request to an existing Windows instance.
- Fixed restored WSL panes losing their saved guest directory during startup.
- Fixed queued AI resume commands and session identities being lost during Shell initialization. Compact Codex resume screens are recognized without another AI message, and exiting the CLI clears the foreground identity.
- Fixed long WSL directory titles overlapping distribution labels in the sidebar and top tabs.
- Fixed quiet terminals retaining an intermediate startup size. The final viewport size reaches the terminal even when no more output arrives.
- Fixed the focused terminal on Windows consuming `Alt+F4` and `Alt+Space`. `Alt+F4` now uses the normal window-close flow, and `Alt+Space`, followed by `N`, uses the system menu to minimize the window.
- Fixed the top Settings tab disappearing when switching to another tab. It now remains available until explicitly closed, including when tabs overflow or the tab layout changes.
- Fixed `Alt+1–9` and `Ctrl+1–9` tab shortcuts losing priority to terminal input. They now work while a terminal or CLI has focus and respect custom shortcut changes without restarting.
- Fixed WSL filename search failing when the directory path contains spaces or shell punctuation. Cancelling a search stops its own directory scan.
- Aligned macOS native window controls with the sidebar and Settings buttons, and preserved their reserved space in the top tab layout. Window controls follow the system appearance. Contributed by [@WilliamWang1721](https://github.com/WilliamWang1721) in [#114](https://github.com/Kuddev/pebrel/pull/114).
- Fixed the Git drawer retaining Chinese labels when the application resolves to English. Controls, history timestamps and application notices follow the selected language; switching languages preserves the commit draft and text selection. Contributed by [@gao-jian-bin](https://github.com/gao-jian-bin) in [#118](https://github.com/Kuddev/pebrel/pull/118).
- Fixed explicitly configured terminal selection text colors being ignored. Themes without their own selection foreground preserve that setting; themes with an explicit foreground retain their precedence. Contributed by [@Aschenbath](https://github.com/Aschenbath) in [#125](https://github.com/Kuddev/pebrel/pull/125).
- Fixed selected text disappearing behind opaque highlights in the answer reader and other selectable text views. Text remains visible while list and sidebar selection backgrounds retain their existing appearance. Contributed by [@Aschenbath](https://github.com/Aschenbath) in [#126](https://github.com/Kuddev/pebrel/pull/126).

#### Improved

- Reduced file browsing and filename-search memory use by starting recursive searches only when a query is entered, reusing a bounded cache and streaming paths beyond that cache. Repeated panel use releases obsolete results and cancels superseded searches. Case, whole-word and regular-expression options remain available, with visible feedback for incomplete searches and errors.
- Reduced background-image memory use with bounded image loading and reuse while resizing the window. Replacing an image releases the previous resources; extended backgrounds retain their fit, alignment and text readability.
- Replaced the low-resolution Claude Code icon with artwork exported from SVG at 1024 pixels, and prepared Agent icons at their display size for smoother tab edges.
- Restored monospace lettering for terminal directory labels, sidebar headers, tabs and split-pane titles while retaining the independent interface text-size setting.

Windows packages include a Pebrel installer and portable ZIP. Linux x64 packages and macOS Apple Silicon/Intel DMGs retain their Preview designation. macOS requires version 14 or later. Molecular structure rendering remains disabled.

### 中文

#### 新增

- 新增：恢复默认设置前的确认弹窗，可通过“取消”、Esc 或点击遮罩退出，确认前不会修改偏好。由 [@WilliamWang1721](https://github.com/WilliamWang1721) 在 [#115](https://github.com/Kuddev/pebrel/pull/115) 中贡献。
- 新增：Windows“设置 → 高级 → 会话生命周期”中的登录自启动和静默启动开关。静默启动会启用托盘以便重新打开窗口；显式打开目录时仍显示窗口。由 [@WilliamWang1721](https://github.com/WilliamWang1721) 在 [#117](https://github.com/Kuddev/pebrel/pull/117) 中贡献。
- 新增：独立界面字号设置，可在 10–24 px 间调整，不影响终端文字字号。由 [@WilliamWang1721](https://github.com/WilliamWang1721) 在 [#127](https://github.com/Kuddev/pebrel/pull/127) 中贡献。
- 新增：中文及其他全宽字符的独立终端字体回退列表。按回车或离开输入框后生效，中英文两项默认均采用内置 Maple Mono NF CN。由 [@WilliamWang1721](https://github.com/WilliamWang1721) 在 [#127](https://github.com/Kuddev/pebrel/pull/127) 中贡献。
- 新增：在“设置 → 交互”中加入“焦点跟随鼠标”，默认关闭；在“设置 → 外观”中加入“调暗非活动窗格”，默认开启。两项设置均即时生效。
- 新增：Shell 启动菜单新增右键操作，可设为默认 Shell；Windows 下还可在新的管理员 Pebrel 窗口内打开所选 Shell。
- 新增：SSH 启动菜单新增“连接、编辑、删除”右键操作；删除沿用已有的确认与撤销流程。
- 新增：Trae CLI 识别与标签图标，并为 Oh My Pi 加入独立图标。
- 新增：CodeBuddy CLI 识别与彩色标签图标，支持 `codebuddy`、`cbc`、`codebuddy-code`、`codebuddy-lowmem` 命令；预热命令和单独的历史欢迎文字不会被认定为前台 AI 会话。

#### 修复

- 修复：字体候选列表在窗口边缘被裁切、或设置页滚动后遮住输入框的问题。空间不足时向上展开，中英文终端字体输入框保持对齐并显示当前字体。
- 修复：不带目录参数运行 `pebrel` 时，新终端未继承实际启动目录的问题；交接给已有 Windows 实例时也会保留目录。
- 修复：WSL 窗格恢复时，在启动过程中丢失已保存的来宾目录的问题。
- 修复：Shell 初始化期间丢失排队的 AI 恢复命令和会话身份的问题。可识别 Codex 精简恢复界面，无需再发送 AI 消息；CLI 退出后清除前台身份。
- 修复：WSL 长目录标题与发行版名称在侧栏、顶部标签中互相覆盖的问题。
- 修复：安静终端停留在启动中间尺寸的问题；即使没有新的输出，也会收到布局稳定后的最终视口尺寸。
- 修复：Windows 终端获得焦点时吞掉 `Alt+F4` 和 `Alt+Space` 的问题。`Alt+F4` 现在进入正常窗口关闭流程，`Alt+Space` 后按 `N` 可通过系统菜单最小化窗口。
- 修复：顶部设置标签在切换到其他标签后消失的问题。现在只有主动关闭才会移除，标签溢出或切换标签布局时也会保留。
- 修复：`Alt+1–9` 和 `Ctrl+1–9` 标签快捷键优先级低于终端输入的问题。终端或 CLI 获得焦点时仍可切换标签，自定义快捷键的修改也无需重启即可生效。
- 修复：目录路径含空格或 Shell 特殊符号时 WSL 文件名搜索失败的问题；取消搜索会停止该次目录扫描。
- 修复：对齐 macOS 原生窗口按钮与侧栏、设置按钮，并在顶部标签布局中保留窗口按钮所需空间；窗口按钮外观跟随系统。由 [@WilliamWang1721](https://github.com/WilliamWang1721) 在 [#114](https://github.com/Kuddev/pebrel/pull/114) 中贡献。
- 修复：应用解析为英文时 Git 面板仍保留中文标签的问题。控件、历史时间和应用提示跟随所选语言，切换语言时保留提交草稿和文字选区。由 [@gao-jian-bin](https://github.com/gao-jian-bin) 在 [#118](https://github.com/Kuddev/pebrel/pull/118) 中贡献。
- 修复：终端忽略用户明确设置的选中文字颜色的问题。未指定选中文字颜色的主题会保留该设置；已明确指定的主题仍保持自身优先级。由 [@Aschenbath](https://github.com/Aschenbath) 在 [#125](https://github.com/Kuddev/pebrel/pull/125) 中贡献。
- 修复：回答阅读器等文本视图中，选中文字被不透明高亮遮住的问题。文字保持可读，列表与侧栏的选中背景保留原有外观。由 [@Aschenbath](https://github.com/Aschenbath) 在 [#126](https://github.com/Kuddev/pebrel/pull/126) 中贡献。

#### 改进

- 改进：降低文件浏览与文件名搜索的内存占用：输入关键词后才开始递归搜索，复用有容量上限的缓存，并流式查找缓存之外的路径。重复使用文件面板时释放过期结果、取消已被替代的搜索；保留大小写、整词和正则选项，并明确提示搜索未覆盖全部文件或发生错误。
- 改进：降低背景图内存占用，限制图片加载成本，并在调整窗口大小时复用图像资源；替换背景图会释放旧资源，扩展背景仍保持原有的适配、对齐和文字可读性。
- 改进：将 Claude Code 的低分辨率图标替换为从 SVG 导出的 1024 像素图像，并按显示尺寸处理 Agent 图标，使标签图标边缘更平滑。
- 改进：终端目录标签、侧栏标题、标签页及分屏标题恢复等宽字体，同时继续使用独立的界面字号设置。

Windows 提供 Pebrel 安装器和 ZIP 便携包；Linux x64 包以及 macOS Apple Silicon／Intel DMG 继续标记为 Preview。macOS 最低运行版本为 14。分子结构渲染仍处于禁用状态。

### Contributors

<a href="https://github.com/WilliamWang1721"><img src="https://github.com/WilliamWang1721.png?size=96" width="64" height="64" alt="@WilliamWang1721 avatar"></a><a href="https://github.com/gao-jian-bin"><img src="https://github.com/gao-jian-bin.png?size=96" width="64" height="64" alt="@gao-jian-bin avatar"></a><a href="https://github.com/Aschenbath"><img src="https://github.com/Aschenbath.png?size=96" width="64" height="64" alt="@Aschenbath avatar"></a>

**[@WilliamWang1721](https://github.com/WilliamWang1721)** - Improved macOS window controls, reset confirmation, Windows startup settings and independent interface/terminal font controls. / 改进 macOS 窗口按钮、恢复默认确认、Windows 启动设置，以及界面字号和终端字体设置。（[#114](https://github.com/Kuddev/pebrel/pull/114)、[#115](https://github.com/Kuddev/pebrel/pull/115)、[#117](https://github.com/Kuddev/pebrel/pull/117)、[#127](https://github.com/Kuddev/pebrel/pull/127)）

**[@gao-jian-bin](https://github.com/gao-jian-bin)** - Made Git drawer language follow application preferences while preserving editing state. / 让 Git 面板语言跟随应用设置，同时保留编辑状态。（[#118](https://github.com/Kuddev/pebrel/pull/118)）

**[@Aschenbath](https://github.com/Aschenbath)** - Preserved terminal selection foreground colors and readable text selections in the answer reader. / 修正终端选中文字颜色，并让回答阅读器的文字选区保持可读。（[#125](https://github.com/Kuddev/pebrel/pull/125)、[#126](https://github.com/Kuddev/pebrel/pull/126)）


---

**SHA256**

- `Pebrel-v1.8.0-windows-x64.zip`: `PENDING FINAL BUILD`
- `Pebrel-v1.8.0-windows-x64-setup.exe`: `PENDING FINAL BUILD`
- `Pebrel-v1.8.0-linux-x64-preview.AppImage`: `PENDING FINAL BUILD`
- `Pebrel-v1.8.0-linux-x64-preview.deb`: `PENDING FINAL BUILD`
- `Pebrel-v1.8.0-linux-x64-preview.tar.gz`: `PENDING FINAL BUILD`
- `Pebrel-v1.8.0-macos-arm64-preview.dmg`: `PENDING FINAL BUILD`
- `Pebrel-v1.8.0-macos-x64-preview.dmg`: `PENDING FINAL BUILD`

## 1.7.0 - 2026-09-12

### English

#### Added

- Added an AI message toast switch in Settings → Terminal → Alerts. Turning it off dismisses in-app AI cards and suppresses new ones, while retaining system notifications and tab status indicators. Addresses [#107](https://github.com/Kuddev/nebula/issues/107).
- Added editable local and SSH text documents with save operations, changed-file checks, and preservation of unsaved text when a save fails.
- Added reusable terminal layouts that open in a separate window and retain terminal launch settings without replaying command history.
- Added dragging files from the system file manager into local and WSL terminals to insert quoted paths without executing them. Local files for SSH sessions can be uploaded through Remote Files. Addresses [#106](https://github.com/Kuddev/nebula/issues/106).
- Expanded the built-in theme picker to 15 palettes. New Catppuccin Frappé and Macchiato join Latte and Mocha to complete all four flavors, alongside Breeze, Mint, and Glass light/dark variants. Glass uses static colors and does not automatically enable background blur.

#### Fixed

- Fixed rounded terminal box corners joining straight strokes one physical pixel off at some character sizes and display scales.
- Prevented Grok's Windows legacy-console fallback from hiding its dotted welcome logo in newly opened local terminals, while respecting explicit legacy-console overrides.
- Fixed the Default Shell setting and the new-terminal menu recommending PowerShell on macOS when no shell is configured. Both now use the same host-default resolver as the terminal backend. Contributed by [@YinBuLiao](https://github.com/YinBuLiao) in [#110](https://github.com/Kuddev/pebrel/pull/110).
- Fixed mixed shell icons giving settings-menu rows different heights. Shells without a brand image also receive an icon in the new-terminal menu. Contributed by [@YinBuLiao](https://github.com/YinBuLiao) in [#111](https://github.com/Kuddev/pebrel/pull/111).
- Shortened long and multi-line notification previews while retaining the original notification text in logs. Plain persistent notifications can be dismissed by clicking the card. Contributed in part by [@YinBuLiao](https://github.com/YinBuLiao) in [#112](https://github.com/Kuddev/pebrel/pull/112).
- Improved foreground contrast for terminal text on light backgrounds while preserving color pairs that are already readable. Addresses [#104](https://github.com/Kuddev/nebula/issues/104).
- Fixed the System language setting falling back to English when macOS applications launched from Finder have no locale environment variables.
- Corrected Antigravity status detection so ordinary replies do not look like pending confirmations, while active question and file-review prompts are recognized as waiting for input. Addresses [#100](https://github.com/Kuddev/nebula/issues/100). Contributed by [@821869798](https://github.com/821869798) in [#101](https://github.com/Kuddev/pebrel/pull/101).

#### Improved

- Changed the default appearance to 100% opacity with background blur off, so themes use solid backgrounds. Explicit opacity and blur choices are preserved.
- Made default sidebar and file-pane separators stay one physical pixel wide at high display scaling, retaining each theme's divider color.
- Improved Markdown reading with bounded preview work and shared background formula rendering; unsupported or oversized expressions retain their source.
- Added in-place feedback to code and formula copy controls, and kept document focus mode separate from operating-system fullscreen.
- Made Git-ignored files and directories distinguishable with italic text in the file tree.

Windows packages include a Pebrel installer and portable ZIP. The old-name installer alias is no longer published; older clients that require it can update by downloading the Pebrel installer from the Release page. Linux x64 packages and macOS Apple Silicon/Intel DMGs retain their Preview designation. Molecular structure rendering remains disabled.

### 中文

#### 新增

- 在“设置 → 终端 → 提醒”中新增“AI 消息弹窗”开关。关闭后收起已有的应用内 AI 卡片并停止显示新的卡片，同时保留系统通知和标签状态提示。对应 [#107](https://github.com/Kuddev/nebula/issues/107)。
- 新增本地和 SSH 文本文档编辑，支持保存、文件外部变更检查，并在保存失败时保留未保存的内容。
- 新增可复用的终端布局，在独立窗口中打开并保留终端启动设置，不重放命令历史。
- 新增从系统文件管理器向本地和 WSL 终端拖入文件，插入加引号的路径而不执行；SSH 会话所需的本地文件可通过“远程文件”上传。对应 [#106](https://github.com/Kuddev/nebula/issues/106)。
- 将内置主题选择器扩展为 15 套配色。新增 Catppuccin Frappé 和 Macchiato，与已有的 Latte、Mocha 补齐四款配色，同时包含 Breeze、Mint 及 Glass 浅色／深色主题。Glass 使用静态配色，不会自动开启背景模糊。

#### 修复

- 修复终端圆角框线在部分字符尺寸和显示缩放下，与相邻直线错开一个物理像素的问题。
- 避免 Grok 在新开的 Windows 本地终端中因错误启用旧控制台模式而隐藏点阵欢迎图案，同时保留用户显式设置的旧控制台覆盖值。
- 修复 macOS 未配置 Shell 时，“默认 Shell”设置和新建终端菜单推荐 PowerShell 的问题。两处现在与终端后端共用宿主默认 Shell 解析。由 [@YinBuLiao](https://github.com/YinBuLiao) 在 [#110](https://github.com/Kuddev/pebrel/pull/110) 中贡献。
- 修复不同 Shell 图标使设置菜单行高不一致的问题；没有品牌图片的 Shell 在新建终端菜单中也会显示图标。由 [@YinBuLiao](https://github.com/YinBuLiao) 在 [#111](https://github.com/Kuddev/pebrel/pull/111) 中贡献。
- 缩短长通知和多行通知的预览，同时在日志中保留通知原文。普通驻留通知可点击卡片关闭。部分修复由 [@YinBuLiao](https://github.com/YinBuLiao) 在 [#112](https://github.com/Kuddev/pebrel/pull/112) 中贡献。
- 改进浅色终端背景上的文字对比度，同时保留原本可读的配色。对应 [#104](https://github.com/Kuddev/nebula/issues/104)。
- 修复 macOS 从 Finder 启动、缺少语言环境变量时，“跟随系统”回退到英文的问题。
- 修正 Antigravity 状态识别：普通回答不再误报为等待确认，实际的问题选择框和文件审核框能识别为等待输入。对应 [#100](https://github.com/Kuddev/nebula/issues/100)。由 [@821869798](https://github.com/821869798) 在 [#101](https://github.com/Kuddev/pebrel/pull/101) 中贡献。

#### 改进

- 默认关闭背景模糊，并使用 100% 不透明度，让主题按实色显示；保留用户已明确设置的模糊和不透明度。
- 侧栏和文件区的默认分隔线在高缩放下保持单个物理像素宽度，并沿用主题分隔线颜色，让边界更轻。
- 改进 Markdown 阅读，限制预览处理量，并共享后台公式渲染；不支持或超限的表达式保留源码。
- 为代码和公式复制控件加入就地反馈，并将文档专注模式与系统全屏分开。
- 文件树中被 Git 忽略的文件和目录使用斜体显示，便于区分。

Windows 提供 Pebrel 安装器和 ZIP 便携包，不再提供旧名兼容安装器；依赖旧文件名的客户端可从 Release 页面下载 Pebrel 安装器完成更新。Linux x64 包以及 macOS Apple Silicon／Intel DMG 继续标记为 Preview。分子结构渲染仍处于禁用状态。

### Contributors

<a href="https://github.com/YinBuLiao"><img src="https://github.com/YinBuLiao.png?size=96" width="64" height="64" alt="@YinBuLiao avatar"></a><a href="https://github.com/821869798"><img src="https://github.com/821869798.png?size=96" width="64" height="64" alt="@821869798 avatar"></a><a href="https://github.com/Kuddev"><img src="https://github.com/Kuddev.png?size=96" width="64" height="64" alt="@Kuddev avatar"></a>

**[@YinBuLiao](https://github.com/YinBuLiao)** - Contributed host-default shell selection, consistent shell icons and spacing, and bounded notification previews. / 贡献宿主默认 Shell 选择、统一的 Shell 图标与间距，以及通知预览限幅。（[#110](https://github.com/Kuddev/pebrel/pull/110)、[#111](https://github.com/Kuddev/pebrel/pull/111)、[#112](https://github.com/Kuddev/pebrel/pull/112)）

**[@821869798](https://github.com/821869798)** - Corrected Antigravity confirmation and question-state detection. / 修正 Antigravity 确认与问题选择状态识别。（[#101](https://github.com/Kuddev/pebrel/pull/101)）

**[@Kuddev](https://github.com/Kuddev)** - Added document and layout workflows, the AI message toast preference, and release integration fixes. / 完成文档与布局工作流、AI 消息弹窗设置及发布整合修复。

---

**SHA256**

- `Pebrel-v1.7.0-windows-x64.zip`: `412c192b7d64754f5e4fa4ee930e89bb3d229e5e53b40cf6b26cd802640d4c49`
- `Pebrel-v1.7.0-windows-x64-setup.exe`: `b8787c1f7dd0232f09f20e09c9e20ad7160ed8a7613e7bc96edaf9d02811cd13`
- `Pebrel-v1.7.0-linux-x64-preview.AppImage`: `a69ef9bb334bfe78447e13487db63802922f56338fcc0fcffe04128dbd630b04`
- `Pebrel-v1.7.0-linux-x64-preview.deb`: `6d4d2712849697bb765d07d6bd79d6245b166cf3ee26d6d50622d7dbf819d1ec`
- `Pebrel-v1.7.0-linux-x64-preview.tar.gz`: `ef06460beb6b7d4cec8a7e74849dc0f1667439081f13e81f1f61f0b0a8263f3f`
- `Pebrel-v1.7.0-macos-arm64-preview.dmg`: `1380d39971d38fe652146c3e2b28de3e0c58b35ad40358ca88a308bab5844a9e`
- `Pebrel-v1.7.0-macos-x64-preview.dmg`: `2ed9962966420b45205674a7efdf32a278bc3e008f9258b128789388cc946361`

## 1.6.0 - 2026-09-07

### English

#### Added

- Added Linux x64 Preview packages in AppImage, DEB, and portable tar.gz formats, plus separate macOS Preview DMGs for Apple Silicon and Intel, alongside the stable Windows installer and ZIP. RPM packages are not included. macOS packages use ad-hoc signing and may require Open Anyway in System Settings > Privacy & Security on first launch. Addresses [#87](https://github.com/Kuddev/nebula/issues/87).
- Added clipboard image paste for local, WSL, and SSH terminals. Pebrel saves the image as a PNG and inserts a path that the session can access; SSH images are uploaded first. Attachment thumbnails and images in a CLI's conversation still depend on that CLI.
- Added a reader for captured Claude Code and Codex answers, with Markdown, formulas, original text, and local image previews.
- Added separate SOCKS5/HTTP proxy and jump-host settings for each SSH host, with saved proxy credentials and a connection-route preview. Addresses [#90](https://github.com/Kuddev/nebula/issues/90).
- Added an optional Windows system-proxy setting for newly opened local terminals. It is off by default and does not change existing sessions. Contributed by [@Sakyvo](https://github.com/Sakyvo) in [#94](https://github.com/Kuddev/pebrel/pull/94).
- Added nine UI language choices alongside English and Simplified Chinese: Traditional Chinese, French, German, Spanish, Brazilian Portuguese, Italian, Russian, Japanese, and Korean. Untranslated text falls back to English.
- Added 25 application icon palettes with light and dark previews. Titanium is now the default icon.
- Added settings search and a confirmed Restore defaults action. Preferences are backed up before resetting, and saved hosts and other user data are retained.
- Added Allow and Deny actions to notifications for recognized terminal confirmation prompts. Actions stop being available when the prompt or session changes, and each request can be handled only once.

#### Fixed

- Fixed reopening the workspace restoring only the tab for Codex sessions without a hook-reported conversation ID. On WSL and Linux, Pebrel can now identify the current conversation and save it before window close or the application's Quit action. Native Windows and macOS sessions continue to rely on hook-reported IDs.
- Fixed quitting after closing the last regular window replacing saved tabs with an empty workspace. Deliberately closing every tab still starts an empty workspace next time.
- Fixed `Ctrl+C` ignoring selected terminal text. It now copies and clears the selection; without a selection, it still interrupts the running command. Contributed by [@Sakyvo](https://github.com/Sakyvo) in [#93](https://github.com/Kuddev/pebrel/pull/93).
- Fixed `Ctrl+Backspace` deleting only one character in supported terminal input modes and the managed PowerShell prompt. It now deletes a word. Contributed by [@Sakyvo](https://github.com/Sakyvo) in [#92](https://github.com/Kuddev/pebrel/pull/92).
- Fixed `Shift+Enter` being treated as plain Enter in negotiated multiline input modes, and Antigravity continuing to show a busy indicator after an answer finished. `Ctrl+Enter`, `Alt+V`, and other modified keys also retain their negotiated modifiers. Addresses [#95](https://github.com/Kuddev/nebula/issues/95). Contributed in part by [@821869798](https://github.com/821869798) in [#96](https://github.com/Kuddev/pebrel/pull/96).
- Fixed Windows SSH sessions losing an application's first terminal-capability response during startup, which could leave a full-screen command-line application waiting on a blank screen.
- Fixed duplicated WSL and SSH tabs losing their known working directory. WSL tabs also retain the selected distribution and launch settings.
- Fixed file search showing results from a previously opened directory or missing newly created, renamed, and deleted files.
- Fixed long confirmation messages being clipped by the dialog instead of wrapping to fit.
- Fixed the Runtime CLI showing an error dialog when the program receiving its output closed the pipe. It now finishes cleanly in that case.

#### Improved

- Improved the upgrade from Nebula to Pebrel: the application, commands, installer, and managed shortcuts use the new name. The installer migrates the standard old installation directory while preserving custom locations; configuration migration keeps old data and does not overwrite newer files.
- Improved continuity after the repository rename. Old `Kuddev/nebula` repository and Git links redirect to `Kuddev/pebrel`, and historical download filenames remain available.
- Improved package naming to use `Pebrel-v<version>-<system>-<architecture>` consistently. A byte-identical Windows installer with the old Nebula filename remains available for existing automatic-update clients.
- Improved SSH connection feedback: startup can be cancelled, stalled connection stages time out, and an unexpected disconnect leaves the terminal and error visible. This improves the disappearing-window and stuck-connection behavior. Addresses [#89](https://github.com/Kuddev/nebula/issues/89).
- Improved streamed formula recognition and layout, while preserving the original text when a formula cannot be displayed. KaTeX syntax support remains partial. Addresses [#84](https://github.com/Kuddev/nebula/issues/84).
- Improved notifications so clicking one focuses the terminal that raised it, even after moving its tab to another window. Activity in a different terminal no longer suppresses that notification.
- Improved activity indicators so they continue animating when another application has focus; hidden and minimized windows stop requesting animation frames.
- Improved settings with clearer groups, compact navigation, and a normal closable Settings tab. Light-theme selection and hover colors are less intense, and SSH editing makes common usernames and host controls easier to find.
- Improved completion lists with wheel scrolling, visible keyboard selections, and hover feedback. Changing the query clears the old list position.

### 中文

#### 新增

- 新增 Linux x64 Preview 的 AppImage、DEB 和 tar.gz 便携包，以及分别适用于 Apple Silicon 和 Intel 的 macOS Preview DMG；Windows 提供正式版安装器与 ZIP 便携包。本次不包含 RPM。macOS 包采用临时签名，首次启动可能需要在“系统设置 > 隐私与安全性”中选择“仍要打开”。对应 [#87](https://github.com/Kuddev/nebula/issues/87)。
- 新增本地、WSL 和 SSH 终端的剪贴板图片粘贴：将图片保存成 PNG，再插入当前会话可以访问的路径，SSH 会先上传图片。输入框缩略图和发送后的图片显示仍取决于所用 CLI。
- 新增 Claude Code 和 Codex 回答阅读器，支持阅读已捕获回答的 Markdown、公式、原文和本地图片。
- 新增每台 SSH 主机独立的 SOCKS5/HTTP 代理与跳板设置，可保存代理凭据并预览连接路线。对应 [#90](https://github.com/Kuddev/nebula/issues/90)。
- 新增让新建本地终端使用 Windows 系统代理的选项，默认关闭，不影响已经打开的会话。由 [@Sakyvo](https://github.com/Sakyvo) 在 [#94](https://github.com/Kuddev/pebrel/pull/94) 中贡献。
- 新增繁体中文、法语、德语、西班牙语、巴西葡萄牙语、意大利语、俄语、日语和韩语界面选项，加上原有英语和简体中文共十一种语言；尚未翻译的内容显示英文。
- 新增 25 款应用图标配色，提供浅色和深色预览，并将钛银设为默认图标。
- 新增设置搜索和需要确认的“恢复默认”操作；重置前备份偏好设置，保留已保存主机等用户数据。
- 新增可识别终端确认提示的通知操作，可直接选择允许或拒绝；提示或会话变化后操作失效，同一请求只能处理一次。

#### 修复

- 修复部分 Codex 会话重开应用后只恢复标签、没有接续对话的问题。在 WSL 和 Linux 中，即使 hook 未上报 ID，也能识别当前对话，并在关闭窗口或通过应用内“退出”操作结束前保存；原生 Windows 和 macOS 会话仍依赖 hook 上报的 ID。
- 修复关闭最后一个普通窗口后再退出，已保存的标签被空工作区覆盖的问题；主动关闭全部标签时，下次仍从空工作区开始。
- 修复选中终端文字后按 `Ctrl+C` 没有复制的问题：现在会复制并清除选区，没有选区时仍中断当前命令。由 [@Sakyvo](https://github.com/Sakyvo) 在 [#93](https://github.com/Kuddev/pebrel/pull/93) 中贡献。
- 修复受支持的终端输入模式和受管理 PowerShell 提示符中，`Ctrl+Backspace` 只删除一个字符的问题，现在可按词删除。由 [@Sakyvo](https://github.com/Sakyvo) 在 [#92](https://github.com/Kuddev/pebrel/pull/92) 中贡献。
- 修复已协商多行输入模式下 `Shift+Enter` 被当成普通回车，以及 Antigravity 回答结束后仍一直转圈的问题；`Ctrl+Enter`、`Alt+V` 等按键也会保留协商协议要求的修饰信息。对应 [#95](https://github.com/Kuddev/nebula/issues/95)。其中部分修复由 [@821869798](https://github.com/821869798) 在 [#96](https://github.com/Kuddev/pebrel/pull/96) 中贡献。
- 修复 Windows SSH 会话启动时丢失应用首个终端能力应答，可能使全屏命令行程序一直停在空白画面的问题。
- 修复复制 WSL 和 SSH 标签后丢失已知工作目录的问题；WSL 同时保留所选发行版与启动设置。
- 修复文件搜索残留上一个目录的结果，以及新建、重命名或删除文件后结果未及时更新的问题。
- 修复较长确认消息被对话框截断的问题，现在会换行并适应内容高度。
- 修复接收输出的程序关闭管道后，Runtime CLI 弹出错误窗口的问题；这种情况现在会正常结束。

#### 改进

- 改进 Nebula 到 Pebrel 的升级体验：应用、命令、安装器和受管理的快捷方式统一使用新名称。安装器会迁移标准旧安装目录并保留自定义位置；配置迁移保留旧数据，不覆盖较新的文件。
- 改进仓库改名后的访问衔接：旧 `Kuddev/nebula` 仓库与 Git 链接会跳转到 `Kuddev/pebrel`，历史下载文件名继续保留。
- 改进安装包命名，统一采用 `Pebrel-v<版本>-<系统>-<架构>`；同时提供与正式安装器字节一致的旧 Nebula 文件名资产，保证旧版自动更新客户端仍能找到安装包。
- 改进 SSH 连接反馈：连接准备期间可以取消，停滞阶段会超时结束，意外断连后保留终端并显示错误。本次处理了窗口消失和连接一直卡住的相关表现。对应 [#89](https://github.com/Kuddev/nebula/issues/89)。
- 改进连续输出时的公式识别与排版，无法显示的公式保留原文；KaTeX 语法支持仍有范围限制。对应 [#84](https://github.com/Kuddev/nebula/issues/84)。
- 改进通知定位：点击通知会回到发出通知的终端，即使其标签已移动到另一个窗口；其他终端的活动不再抑制这条通知。
- 改进运行状态指示器，切到其他应用后仍继续播放动画，窗口隐藏或最小化时停止请求动画帧。
- 改进设置的分组、导航和标签体验，设置页可像普通标签一样关闭；降低浅色主题的选中与悬停颜色强度，SSH 编辑器中的常用用户名和主机控件也更容易找到。
- 改进补全列表，支持滚轮浏览、自动显示键盘选中项和悬停反馈；查询变化后清除旧列表位置。

### Contributors

<a href="https://github.com/Sakyvo"><img src="https://github.com/Sakyvo.png?size=96" width="64" height="64" alt="@Sakyvo avatar"></a><a href="https://github.com/821869798"><img src="https://github.com/821869798.png?size=96" width="64" height="64" alt="@821869798 avatar"></a>

**[@Sakyvo](https://github.com/Sakyvo)** - Added the optional proxy for terminals on Windows, selection-aware `Ctrl+C`, and word deletion with `Ctrl+Backspace`. / 新增可选的 Windows 终端代理、按选区处理的 `Ctrl+C`，以及 `Ctrl+Backspace` 按词删除。（[#94](https://github.com/Kuddev/pebrel/pull/94)、[#93](https://github.com/Kuddev/pebrel/pull/93)、[#92](https://github.com/Kuddev/pebrel/pull/92)）

**[@821869798](https://github.com/821869798)** - Contributed `Shift+Enter` multiline input and Antigravity completion and permission-state detection. / 贡献 `Shift+Enter` 多行输入，以及 Antigravity 回答结束与权限状态识别。（[#96](https://github.com/Kuddev/pebrel/pull/96)）

---

**SHA256**

- `Pebrel-v1.6.0-windows-x64.zip`: `d57f9c61988ca950da1088415717137b85e022475e046d611f3595b48e66ce2d`
- `Pebrel-v1.6.0-windows-x64-setup.exe`: `369d5f93f34d7f90bde91b51a4f66259d1f277619f7e2b618fb6e03d449f605f`
- `NebulaTerminal-1.6.0-windows-x64-setup.exe`: `369d5f93f34d7f90bde91b51a4f66259d1f277619f7e2b618fb6e03d449f605f`
- `Pebrel-v1.6.0-linux-x64-preview.AppImage`: `91e44fef5f56b3bc5f840a603cbcbf1a8186c4fa042ea012a47b11855cc305cd`
- `Pebrel-v1.6.0-linux-x64-preview.deb`: `f3f4f6292f5460dd7ed626d9a5d8279ae89f7cce1bd21c90db7acd4164eef57a`
- `Pebrel-v1.6.0-linux-x64-preview.tar.gz`: `0e56fb2a01d8cce71e4cda8290f8edde1868d37e588cdbf443bc42dee18dd22b`
- `Pebrel-v1.6.0-macos-arm64-preview.dmg`: `1b747113b2d6f868f2547a365d72a0ec4a2d045900708f2f7c18315d2691cf74`
- `Pebrel-v1.6.0-macos-x64-preview.dmg`: `1bf53ef3dc957a8e3bac89b5a516f4c1153651c48eb58e912180f3ab48a46548`

## 1.5.0 - 2026-09-01

### English

#### Added
- Added separate username and host fields for SSH connections.
- Added recent-connection and OpenSSH configuration suggestions for SSH usernames.
- Added a Remote Files workspace that opens after SSH authentication.
- Remote Files can follow the interactive remote shell's working directory.
- Remote Files provides parent navigation, refresh, and file, directory, and symlink details.
- Added multi-file SFTP uploads.
- Added recursive directory uploads.
- Added recursive file and directory downloads to a chosen local destination.
- Added remote directory creation, rename, and recursive delete.
- Added copy and paste between remote directories and SSH destinations.
- Added overwrite, skip, and keep-both choices for transfer conflicts.
- Added type-mismatch protection and symlink warnings for transfers.
- Added an option to skip unchanged remote files.
- Added byte-level SFTP progress with preparation and error states.
- Added transfer cancellation while keeping remote navigation available.
- Added a compact saved-command manager for searching, running, editing, and removing reusable commands.
- Added a repository-aware `Add to .gitignore` action that finds the correct repository root and writes the selected path.
- Added a Git history view with smooth semantic tracks for commit topology.
- Added distinct branch, tag, merge, and conflict icons with matching meanings.
- Local and remote refs are now classified correctly in Git history.
- Added a three-column conflict-resolution tab for comparing ours, the result, and theirs.
- Saving a resolved conflict writes the file and stages it in Git.
- Added indexed filename search to the Files drawer with case, whole-word, and regex controls. Addresses [#88](https://github.com/Kuddev/nebula/issues/88) for the search-box portion; the requested `Ctrl+F` shortcut remains open.
- Added a persistent option to skip risky multi-line paste confirmation. Contributed by [@Sakyvo](https://github.com/Sakyvo) in [#76](https://github.com/Kuddev/nebula/pull/76).
- Added an option to hide tab close buttons in both tab layouts while keeping middle-click close. Contributed by [@Sakyvo](https://github.com/Sakyvo) in [#77](https://github.com/Kuddev/nebula/pull/77).

#### Fixed
- Fixed GPUI text inputs sending `Ctrl+V` to the terminal behind them.
- Fixed the saved-command manager expanding to an oversized empty area when it contains only a few rows.
- Fixed switching between SSH tabs reloading Remote Files; each pane now retains its confirmed directory contents, selection, and scroll position.
- Fixed Remote Files starting SFTP requests before SSH authentication completes.
- Stale directory results are discarded after the user changes pane or path.
- Fixed duplicate SSH password prompts.
- Failed pooled SSH transports are no longer reused; the affected channel retries once on a fresh connection. Addresses [#50](https://github.com/Kuddev/nebula/issues/50) for post-failure reconnect only; the intermittent disconnect and rendering reports remain open.
- A failed SSH channel no longer terminates unrelated panes.
- Fixed TortoiseSVN dialogs failing to open with `ERROR_INVALID_HANDLE` (`os error 6`) when Nebula has no inheritable console handles.
- Direct WSL Agent commands are now recognized from the complete committed command.
- WSL Agent launches through `npx`, `node`, and `uvx` are recognized under the Agent name.
- Broadcast Enter now reaches command tracking in every receiving WSL pane.
- WSL Agent and runtime activity is cleared when the command completes.
- Stale WSL Agent state is cleared when the original guest-shell prompt returns.

#### Improved
- Improved SFTP throughput with bounded file concurrency and bounded memory use.
- Uploads now pipeline remote writes.
- Large downloads now use parallel segmented reads.
- SFTP publication now uses sibling staging files and atomic replacement.
- Interrupted replacements retain a recoverable backup.
- Transfers preserve timestamps and permissions where supported.
- Cancellation safely cleans up temporary transfer state.
- Improved remote-directory following across modern and legacy SSH servers.
- Foreground shells entered through `su` or `sudo` can report their remote directory.
- Ambiguous remote sessions fall back safely instead of guessing a path.
- WSL shell integration now reports command completion and exit status.
- WSL shell integration now reports cwd and the next prompt boundary.
- WSL integration keeps the guest's configured login shell.
- Existing `WSLENV` entries are preserved instead of overwritten.
- Added Linux GPUI platform wiring for both Wayland and X11 as groundwork for the native Linux port.
- Isolated the GPUI product shell from legacy window, input, rendering, and event adapters so Linux can use the same product architecture.
- Made GPUI the default product shell and kept the legacy shell behind an explicit feature, so ordinary release builds follow the same product path used by the packaged application.

### 简体中文

#### 新增
- SSH 连接新增分离的用户名与主机字段。
- SSH 用户名新增最近连接与 OpenSSH 配置建议。
- 新增 SSH 认证完成后打开的 Remote Files 远程文件工作区。
- Remote Files 可跟随交互式远端 shell 的工作目录。
- Remote Files 提供上一级、刷新以及文件、目录和符号链接详情。
- SFTP 新增多文件上传。
- SFTP 新增递归目录上传。
- 新增把远端文件和目录递归下载到指定本地位置。
- 新增远端目录创建、重命名和递归删除。
- 新增跨远端目录和 SSH 目标的复制粘贴。
- 传输冲突新增覆盖、跳过和保留两者三种选择。
- 传输新增类型不匹配保护和符号链接警告。
- 新增跳过未变化远端文件的选项。
- 新增按字节显示的 SFTP 进度以及准备和错误状态。
- 新增传输取消；取消期间仍可继续浏览远端目录。
- 新增紧凑的保存命令管理器，支持搜索、运行、编辑和删除可复用命令。
- 新增仓库感知的“加入 `.gitignore`”操作，会定位正确的仓库根并写入所选路径。
- 新增 Git 历史视图，使用丝滑的语义轨道展示提交拓扑。
- 分支、标签、合并和冲突使用含义匹配的独立图标。
- Git 历史现在会正确分类本地与远端引用。
- 新增三栏冲突解决 Tab，可并排比较 ours、结果与 theirs。
- 保存冲突结果后会写回文件并在 Git 中暂存。
- 文件抽屉新增带索引的文件名搜索，以及区分大小写、全词和正则选项。此项对应 [#88](https://github.com/Kuddev/nebula/issues/88) 的搜索框部分；需求中的 `Ctrl+F` 快捷键仍未完成。
- 新增永久跳过高风险多行粘贴确认的选项。由 [@Sakyvo](https://github.com/Sakyvo) 在 [#76](https://github.com/Kuddev/nebula/pull/76) 中贡献。
- 新增在两种标签布局中隐藏关闭按钮的选项，同时保留中键关闭。由 [@Sakyvo](https://github.com/Sakyvo) 在 [#77](https://github.com/Kuddev/nebula/pull/77) 中贡献。

#### 修复
- 修复 GPUI 文本输入框把 `Ctrl+V` 发送到背后终端的问题。
- 修复保存命令管理器只有少量结果时仍展开出大块空白区域的问题。
- 修复切换 SSH 标签时重新加载 Remote Files；每个 pane 现在会保留已经确认的目录内容、选中项和滚动位置。
- 修复 SSH 认证完成前 Remote Files 就发起 SFTP 请求的问题。
- 用户切换 pane 或路径后返回的过期目录结果会被丢弃。
- 修复 SSH 重复密码提示。
- 不再复用已经失效的 SSH 连接；受影响的 channel 会在全新连接上重试一次。此项对应 [#50](https://github.com/Kuddev/nebula/issues/50) 的失败后重连部分；间歇断连和渲染报告仍保持开放。
- 单个 SSH channel 失败不再终止无关 pane。
- 修复 Nebula 没有可继承控制台句柄时，TortoiseSVN 对话框因 `ERROR_INVALID_HANDLE`（`os error 6`）无法打开。
- 现在会从完整的已提交命令识别直接启动的 WSL Agent。
- 通过 `npx`、`node` 和 `uvx` 启动的 WSL Agent 会显示正确的 Agent 名称。
- 广播 Enter 现在会进入每个接收方 WSL pane 的命令跟踪。
- 命令完成后会清除 WSL Agent 与 Runtime 活动态。
- 原始 guest shell 提示符恢复后会清除过期的 WSL Agent 状态。

#### 改进
- SFTP 通过有界文件并发提升吞吐，同时限制内存占用。
- 上传现在使用流水线式远端写入。
- 大文件下载现在使用并行分段读取。
- SFTP 发布改用同目录暂存文件和原子替换。
- 替换中断时会保留可恢复备份。
- 远端支持时会保留时间戳与权限。
- 取消操作会安全清理临时传输状态。
- 改进现代与旧版 SSH 服务上的远端目录跟随。
- 可定位经 `su` 或 `sudo` 进入的前台 shell 工作目录。
- 远端会话存在歧义时会安全回退，不猜测路径。
- WSL shell 集成现在会上报命令完成和退出状态。
- WSL shell 集成现在会上报 cwd 和下一提示符边界。
- WSL 集成会保留 guest 已配置的登录 shell。
- 现有 `WSLENV` 项会被保留，不再覆盖。
- 新增 Wayland 与 X11 的 Linux GPUI 平台接线，作为原生 Linux 移植地基。
- GPUI 产品壳已与旧版窗口、输入、渲染和事件适配器隔离，让 Linux 可沿用同一套产品架构。
- 将 GPUI 设为默认产品壳，旧壳保留在显式 feature 后，普通 Release 构建与打包应用使用同一条产品路径。

## 1.4.1 - 2026-08-30

### English

#### Added
- Added `agent.delegate` to the Runtime control API, allowing a managed Agent to delegate work to a verified target and receive the bounded result back in the originating session.

#### Fixed
- Fixed Claude hooks failing under PowerShell on Windows by installing them in exec form and repairing older shell-form entries in place.
- Fixed user-defined PowerShell and Git Bash prompts being overwritten while preserving Nebula's shell-integration markers.
- Fixed Windows environment expansion leaving literal `%USERPROFILE%` paths that could create a `%USERPROFILE%` folder in the launch directory. Contributed by [@Mikachu2333](https://github.com/Mikachu2333) in [#86](https://github.com/Kuddev/nebula/pull/86).
- Fixed GPUI confirmation and cancellation buttons not responding to mouse clicks, and stopped terminal right-click paste from propagating into overlapping UI layers.
- Fixed `Ctrl+V` in a focused tab-rename field also pasting the clipboard into the terminal behind it.

#### Improved
- Improved tab and sidebar activity badges with OSC 9;4 running, paused, and error states without overriding managed-Agent hook state.
- Improved running activity spinners by scheduling them on GPUI display frames instead of an approximately 12.5 FPS timer, while retaining visibility and window-activity gating.

### 简体中文

#### 新增
- Runtime 控制 API 新增 `agent.delegate`，托管 Agent 可以把任务委派给经过核实的目标，并在原会话中收到长度受限的执行结果。

#### 修复
- 修复 Windows PowerShell 下 Claude hook 执行失败；hook 改用 exec 形式安装，并会就地修复旧的 shell 形式配置。
- 修复用户自定义 PowerShell 与 Git Bash 提示符被覆盖，同时继续保留 Nebula 的 shell 集成标记。
- 修复 Windows 环境展开留下字面量 `%USERPROFILE%` 路径、进而可能在启动目录创建 `%USERPROFILE%` 文件夹。由 [@Mikachu2333](https://github.com/Mikachu2333) 在 [#86](https://github.com/Kuddev/nebula/pull/86) 中贡献。
- 修复 GPUI 确认框的确认与取消按钮无法响应鼠标点击，并阻止终端右键粘贴继续传播到重叠的界面层。
- 修复标签重命名输入框聚焦时按 `Ctrl+V` 还会把剪贴板内容粘贴到背后终端的问题。

#### 改进
- 改进标签与侧栏活动徽章，支持 OSC 9;4 的运行、暂停和错误状态，同时不覆盖托管 Agent hook 的权威状态。
- 改进运行态转圈动画，改由 GPUI 显示帧调度，不再使用约 12.5 FPS 的定时器，同时保留可见性与窗口激活门控。

## 1.4.0 - 2026-08-29

### English

#### Added
- **The terminal card's geometry is now one configurable group — corner radius, gutter, shadow, and the divider between the tab sidebar and the terminal — and it travels with the theme.** "A rounded card floating on the shell" and "the terminal filling the entire right-hand area, separated by a single hairline" are no longer two layouts or two code paths; they are two sets of values on one path. `Nord` is the first theme to take the second form: radius and gutter both drop to zero and a 1px divider carries the structural boundary, because once the gutter is gone the sidebar and the terminal read as one undivided slab. Every other theme keeps the floating card and deliberately draws *no* divider — with a gutter present, a line would be a second boundary saying the same thing. Explicit `pane_card_radius` / `pane_card_gutter` / `pane_card_shadow` / `pane_card_divider` keys in `nebula_settings.txt` override whatever the theme asks for, so switching themes changes the shape while anyone who has tuned it keeps control. The radius default also became a single source of truth: the old shell's `UI_SHELL_RADIUS_LOGICAL` and the new shell's card now reference the same constant instead of each carrying its own literal — two copies of one number is exactly what produced the white seam around the card.
- **GPUI settings now ship with embedded English and Simplified Chinese catalogs.** The language preference can follow the system or explicitly select either catalog, persists across launches, and updates the settings navigation, controls, placeholders, provider tests, network tests, SSH status, and other migrated settings messages without reading translation files at runtime. English is the fallback for missing localized messages, configuration values remain separate from display text, and the build rejects catalogs whose message-ID sets drift apart. Addresses [#71](https://github.com/Kuddev/nebula/issues/71) for the GPUI Settings portion only; other untranslated surfaces remain outside this release.
- **Windows now has a dedicated GPUI quick terminal window.** The configured global shortcut opens a process-wide singleton across the full width and 40% height of the display containing the most recently active regular workspace, slides it from the top edge, and preserves its PTY, scrollback, and terminal state while hidden. Changing the shortcut re-registers it with Windows, and repeated key events are coalesced into one show or hide action.
- **A versioned Runtime control API and resource-style CLI now give automation one discoverable interface to Nebula.** `nebula env` reports the current pane identity, control executable, supported commands, and runtime reachability; `nebula window`, `nebula tab`, `nebula pane`, and `nebula agent` expose read, send, wait, close, rename, move, split, zoom, resize, run, paste, and execution operations through the same JSON protocol. Bash, Fish, and Zsh completions describe the expanded command surface.
- **Typed multi-step orchestration can build an Agent workspace in one request.** A workflow may create tabs, split panes, start verified AI providers in parallel, wait for the requested generation to become ready, and submit initial prompts. Backward step references, bounded templates, explicit partial-failure receipts, and no implicit rollback keep completed actions visible and resumable when a later step fails.
- **Managed Agents now have stable names, generation identities, and transactional Git worktree forks.** Cold-start, resume, and fork syntax is limited to verified `claude`, `codex`, `opencode`, `cursor`, `pi`, `omp`, and `kimi` commands; fork results retain branch, path, source, and base-commit provenance, reject dirty or conflicting sources, and clean up failed transactions. Native SSH panes report worktree forking as unsupported instead of pretending to create a remote checkout.
- **Local terminal panes expose a stable automation environment contract.** `TERM_PROGRAM`, `TERM_PROGRAM_VERSION`, `NEBULA_PANE_ID`, `NEBULA_CLI`, and `NEBULA_BIN_DIR` identify the pane and control plane; WSL receives idempotent `PATH` / `WSLENV` forwarding with translated paths, while native SSH receives only a remote marker and never advertises a host-local control executable.
- **`pane.exec` runs a direct argv as an independent non-TTY child in the pane's local or WSL working context.** It leaves shell history, the interactive terminal, cwd, and pane environment untouched; captures stdout and stderr concurrently; reports exit status, encoding, truncation, and timeout metadata; and bounds retained output. Timeouts and early parent exits clean up descendants through a Windows Job Object or Unix process group. Native SSH returns `remote_exec_unsupported` rather than silently running elsewhere.
- **Panes and live managed Agents support bounded bracketed paste from literal text, stdin, or a file.** Prompt, paste, control-key, argv, and multiline validation prevent arbitrary terminal bytes from bypassing the public API, and generation-aware targeting keeps delayed input from reaching a restarted Agent with the same display name.
- **Quick Jump searches tabs, panes, frequent directories, configured SSH hosts, and recoverable AI sessions in one palette.** Results retain tab and pane location, cwd, remote destination, provider, and session metadata, then expose direct focus, open, launch, or resume actions. File and Recipe scopes remain hidden because those backends are not yet end-to-end.
- **Selected terminal or document text can be sent to an explicitly chosen live Agent.** The searchable Send to Chat dialog previews the selection as a quote, preserves blank lines, accepts an optional comment, can copy the composed message, labels remote SSH targets, and reports the destination after sending. If no live Agent exists, the action is disabled instead of guessing a pane.
- **Terminal tabs on Windows can be dragged between Nebula windows.** A tab may become a new tab in the target or dock its complete split tree to the left, right, top, or bottom; terminal panes, runtime ownership, subscriptions, focus, and session metadata move together. Moving the last tab closes the empty source window, while a target that disappears before commit leaves the source tab attached.
- **Windows taskbar progress reflects OSC 9;4 emitted by terminal applications.** Normal, indeterminate, error, paused, and cleared states map to the native taskbar indicator; unsupported or unknown states clear stale progress instead of leaving the taskbar stuck.
- **The GPUI file tree now offers complete context actions for local and WSL entries.** Users can open files or directories, reveal them in Explorer, copy host or Linux paths, launch a terminal in a directory, and send deletions to the recycle bin after confirmation. WSL routes retain their distribution and guest path instead of being flattened into an invalid host path.

#### Fixed
- **Output no longer stops mid-frame with the CLI's input box missing.** The 1.2.0 fix for the lost `piper` wakeup only closed half the race. It re-posted the readable event when the pipe still held bytes *at the moment the read returned* — but `drain_inner` takes the read waker **before** it copies any data, so "this read got something" already means "no waker is registered", regardless of whether the pipe happens to look empty now. An AI CLI's trailing bytes land in exactly that window: a screenful of diff pushes `pty_read` past its 64 KB `MAX_LOCKED_READ` break just as the pipe drains, and the few hundred bytes of input box and status bar printed right after find an empty waker, so their `wake()` is a no-op. Those bytes then sit in the pipe until a keystroke (which flips write interest, re-registers, and re-posts) or a resize (which force-drains) lets them out; dragging a tab does neither and never recovered. Live evidence from a stuck pane: one no-op arrow key released 527 stranded lines at once. The repost now keys only on "this read got data", which is self-converging — the following read finds the pipe empty and piper registers the waker again.
- **Common formulas such as `$E=mc^2$` and `$n!$` are recognized without reinterpreting shell variables, prompts, prices, or `sed`/`grep` BRE groups as mathematics.** Inline delimiters may cross terminal soft wraps but no longer join unrelated hard lines.
- **Resetting a settings drop-down immediately restores its displayed default value** instead of updating the saved setting while leaving the old selection visible.
- **Rounded terminal panes no longer expose an outline or a gap along their top edge** in either light or dark themes; the shell paint now follows the pane's actual left, right, bottom, and zero-width top gutters.
- **New terminal panes on Windows no longer inherit stale environment variables from the long-running Nebula process.** Each pane rebuilds its environment from the current machine and user registry values, merges `PATH` in Windows order, treats variable names case-insensitively, expands registry values against the refreshed snapshot, preserves process-private values when a registry entry disappears, and applies pane-specific overrides last. The same refreshed environment reaches GPUI panes, legacy panes, and WSL launches. Addresses [#68](https://github.com/Kuddev/nebula/issues/68).
- **The GPUI quick-terminal shortcut now works outside Nebula.** The configured combination is registered with Windows when the first workspace opens, follows later settings changes without discarding a still-valid old registration if the replacement fails, and targets the most recently active regular workspace instead of requiring Nebula to be focused.
- **The quick terminal no longer opens with a blank strip or settles at ordinary-window dimensions.** Its native size and terminal surface are synchronized once while the window is still above the screen, and its full-width, 40%-height geometry is confirmed after entry without repeatedly resizing the PTY or swapchain. It is also excluded from regular-window MRU routing, runtime command targeting, session restoration, reveal-all behavior, and ordinary workspace persistence, so hiding or closing it cannot rewrite the normal workspace session.
- **Display-math delimiters no longer consume unrelated prose or later formulas.** Multiline `$$...$$` and `\[...\]` pairing now requires a real block-opening context and stops at blank-line presentation boundaries, so a delimiter mentioned in prose or an orphaned closer at the top of scrollback cannot pair with a later block.
- **Presentation-only `\boxed{...}` and `\tag{...}` commands no longer make an otherwise valid formula fall back to raw TeX.** Boxed content remains renderable even when the current math backend cannot draw the frame, and equation tags are retained as inline numbers.
- **Spaces and other valid ink-free glyphs inside `\text{...}` no longer make an entire formula disappear.** Glyphs with advance width but no outline produce an empty bitmap instead of a missing-glyph error; if a formula still cannot be composed, its original terminal cells remain visible rather than leaving a blank hole.
- **Sidebar resizing follows the theme's actual boundary.** Nord's flush terminal layout centers the resize cursor and width calculation on its 1px divider, while floating-card themes continue to use their gutter, so the visible line no longer lags behind the pointer.
- **Tab badges no longer let fallback signals overwrite authoritative state.** Agent authorization and interactive prompts use the hand indicator, a non-zero command exit keeps a warning triangle until the next command begins, and a successful background completion briefly shows a check before settling into the unread-completion mark. A trailing BEL can request attention only when no agent rule has already decided the pane state, so a completed agent turn is not mislabeled as waiting for input.
- **Runtime completion edges no longer leak into a command that is still being submitted, and an unselected completion popup no longer captures shell history keys.** `Up` and `Down` remain available to the shell until `Tab` or a mouse action selects a candidate; once selected, the same keys navigate the popup as expected.
- **GPUI cursor blinking now agrees with its setting and with the existing shell.** An unset `cursor_blink` value enables blinking consistently in both Settings and the terminal; blinking pauses while the window or pane is unfocused and during IME preedit, then restarts from a visible cursor when focus or composition changes. The interval is aligned at 750ms, and stale timer generations cannot hide the cursor after blinking is no longer allowed.
- **Entering non-ASCII proxy text, including full-width punctuation, no longer crashes Settings.** Case-insensitive `socks5://`, `socks5h://`, `socks://`, and `http://` matching now respects UTF-8 character boundaries while preserving bare `host:port` compatibility. Addresses [#67](https://github.com/Kuddev/nebula/issues/67).
- **GPUI title-bar File Tree and Git controls no longer arm a window drag.** Their left mouse-down events stop before reaching the draggable title bar, while the real button click still opens the requested panel. Addresses [#62](https://github.com/Kuddev/nebula/issues/62).
- **GPUI diagnostics and Windows panic reporting no longer turn a recoverable diagnostic failure into a second panic.** GUI logging uses a fallible stderr sink and direct `println!` / `eprintln!` calls are rejected inside GPUI modules. On Windows, panic text is persisted to `nebula-panic.log` before a dedicated thread shows the error dialog, preventing its modal message loop from re-entering GPUI during the original panic. Addresses [#70](https://github.com/Kuddev/nebula/issues/70).
- **Selecting a wide terminal character highlights its complete two-column footprint.** Whether the pointer lands on the leading cell or spacer, CJK characters, full-width punctuation, and emoji produce one non-overlapping selection run; simple, block, semantic, and line selections copy the complete character instead of showing or copying half a glyph.
- **Runtime commands no longer show or activate their routed window as a side effect.** Snapshot, read, prompt, paste, run, exec, layout, and Agent operations preserve the current foreground window; runtime-created windows use non-activating show semantics, and only an explicit `focus` command activates a hidden or background workspace.
- **Top-tab and sidebar actions are clickable without leaking into parent drag or collapse handlers.** Terminal tabs, the top-bar new-tab and overflow controls, and the sidebar new-tab control stop their mouse-down event at the action boundary, retain a shared 34px alignment, and no longer start a title-bar drag or toggle the `TABS` group at the same time.
- **The sidebar divider is now one pixel-aligned segment from the top of the window to the pane card bottom.** It no longer stops below the title bar or forms a seam from two independently painted pieces, and it is omitted when the layout has no real sidebar boundary.
- **Runtime Agent notifications are associated with the correct pane and process.** On Windows, process-ancestry evidence can find hook helpers through intermediate shells, distinguish nested Agents by PID, and reject another pane's event instead of trusting a short-lived session id; unavailable remote process evidence is reported as such rather than fabricated.
- **Runtime waits no longer treat a pane that was already idle as completion of a command that has just been submitted.** Submission creates a fresh running/state-change edge before waiting, Agent waits stay bound to the requested generation, and a command without reliable OSC exit evidence is not reported as a verified success.
- **Runtime layout mutations no longer guess when a target is ambiguous or unavailable.** Explicit ambiguity, busy-pane, stale lifecycle, unsupported-remote, and invalid-target errors replace silent fallback to whichever window or pane happened to be current.
- **Local selection content is not silently forwarded to an SSH Agent by programmatic routing.** Automated sends return `remote_target_refused`; a user may still deliberately choose a labeled remote target in the Send to Chat dialog.
- **The GPUI file tree keeps long lists and status messages inside the rounded drawer.** Row density, clipping, scrolling, and bottom padding no longer fight each other, and empty states distinguish loading, enumeration failure, missing cwd, and a genuinely empty directory with an appropriate retry or navigation action.
- **WSL file-tree entries preserve their guest paths and distribution.** Files open through the corresponding `\\wsl.localhost` route, directories launch a terminal at the Linux cwd without forcing Bash over the distribution's configured default shell, and Explorer actions use the matching host-visible path.
- **Applications using DECSET 2031 receive consistent terminal color-scheme notifications.** The subscription uses the same light/dark predicate as OSC 11, reports the current scheme immediately, avoids duplicate notifications, and updates after a live theme change.
- **ConPTY cursor realignment now handles resize drift in both directions.** Nebula corrects content whether conhost collapsed rows above the local cursor or wrapped farther below it, and resize bursts are coalesced without dropping the final geometry or a required full-PTY notification.

#### Improved
- **Terminal TeX rendering now detects formulas from terminal content instead of a recognized AI process name**, so block formulas remain available through WSL, SSH, and full-screen agent interfaces. Standard `$...$`, `$$...$$`, `\(...\)`, and `\[...\]` forms, Markdown-damaged bare delimiters, compact fraction arguments such as `\frac13`, dimmed reasoning output, cell backgrounds, and overlapping persisted formulas are handled more reliably. Includes the terminal-math work contributed by [@liu-ws](https://github.com/liu-ws) in [#55](https://github.com/Kuddev/nebula/pull/55).
- **GPUI now uses the legacy compact projection contract for inline terminal math.** A rendered formula occupies its measured visual width and following text closes the unused source-cell gap; ANSI backgrounds, selections, box-drawing glyphs, cursor shapes, ghost text, completion popups, IME anchors, and link previews all use the same projected columns. Mouse selection and link hit-testing map back to unchanged terminal source coordinates, including non-zero scrollback origins. Active selections and VI mode reveal the original TeX, alternate-screen applications keep fixed TUI columns, overlapping streamed formulas share one survivor set, and font or bitmap failures fall back to source text without stale shifts or hidden cells.
- **Quick-terminal motion now matches the established slide behavior.** Entry uses a 120ms swift-out transition, exit uses a 90ms ease-in transition, and reversing direction mid-animation continues from the current position instead of jumping. Frame callbacks move only the native window's Y coordinate with no activation, resize, or z-order churn; user-triggered recall focuses once before entry, and the native window is hidden only after the exit finishes.
- **Nord is now the factory-default dark theme, paired with Paper when the system uses a light appearance.** Fresh installs and missing or invalid theme values use the same default in the legacy and GPUI shells, while an explicit user-selected theme remains untouched.
- **Runtime snapshots are now suitable for automation and auditing.** They expose revisions, semantic pane lifecycle and task state, zoom state, process evidence, stable Agent identity, generation, and worktree provenance; provider actions use verified cold-start, resume, and fork syntax instead of inferring commands from display names.
- **GPUI Settings navigation is now a flat list with stable routes.** Group headings are removed and the visible order is Application, Appearance, Profiles, Interaction, Key Bindings, SSH, Network, Advanced. AI Providers and Backup retain their implementations and route indices but are temporarily absent from the default sidebar.
- **GPUI session residency and tray actions now respect live-pane ownership.** When configured, closing a regular workspace hides it without killing PTYs; tray actions can reveal the correct workspace and focus a selected Agent pane, while an explicit tray quit saves session state before shutdown. Quick-terminal windows remain outside this ordinary-session lifecycle.
- **GPUI terminal rendering shares the existing terminal color resolver.** Application-owned truecolor and background values follow theme and terminal overrides consistently, while fixed ANSI and graphic colors retain their intended ownership.

### 简体中文

#### 新增
- **终端卡的几何收成了一组可配的键——圆角、卡缝、投影，以及左侧 Tab 栏与终端之间的竖线——并且跟随主题走。** 「浮在壳上的圆角卡」与「终端铺满整个右侧区域、靠一条细线分界」不再是两套布局、也不是两条渲染路径，而是同一条路径上的两组取值。`Nord` 是第一个采用后者的主题：圆角与卡缝双双归零，由一条 1px 竖线承担结构分界——卡缝一旦消失，侧栏与终端就会糊成一整块。其余主题保持浮起的卡片，并且刻意**不画**竖线：已经有卡缝了，再加一条线是在重复同一件事。`nebula_settings.txt` 里的 `pane_card_radius` / `pane_card_gutter` / `pane_card_shadow` / `pane_card_divider` 会覆盖主题的要求，于是切主题能换形态，而手调过的人不会被主题夺回控制权。圆角默认值同时收敛为单一真源：旧壳的 `UI_SHELL_RADIUS_LOGICAL` 与新壳的卡现在引用同一个常量，不再各自持有一份字面量——同一个数字存两份，正是那圈白边的来源。
- **GPUI 设置现已内置 English 与简体中文语言 catalog。** 语言偏好可以跟随系统，也可以显式选择任一语言；选择会跨启动保留，并在运行时更新设置导航、控件、占位文案、Provider 测试、网络测试、SSH 状态及其他已迁移的设置消息，无需从磁盘读取翻译文件。缺少本地化消息时回退 English，配置值与显示文案保持分离，构建阶段会拒绝消息 ID 集合不一致的 catalog。此项对应 [#71](https://github.com/Kuddev/nebula/issues/71) 的 GPUI 设置页范围；其他尚未翻译的界面不在本次发布范围内。
- **Windows 新增 GPUI 独立快速终端窗口。** 已配置的全局快捷键会打开一个进程级单例窗口，定位到最近活跃普通工作区所在的显示器，使用显示器全宽和 40% 高度从顶部滑入；窗口隐藏期间继续保留 PTY、滚屏和终端状态。修改快捷键后会向 Windows 重新注册，同一轮重复按键会合并成一次显示或隐藏操作。
- **新增版本化 Runtime 控制 API 与资源式 CLI，为自动化提供统一、可发现的 Nebula 操作入口。** `nebula env` 会报告当前 pane 身份、控制面可执行文件、支持的命令和运行时连通性；`nebula window`、`nebula tab`、`nebula pane`、`nebula agent` 通过同一 JSON 协议提供读取、发送、等待、关闭、重命名、移动、分屏、缩放、调整比例、运行、粘贴和执行操作。Bash、Fish、Zsh 补全同步覆盖新的命令面。
- **新增强类型多步编排，可在一次请求中建立 Agent 工作区。** 工作流可以创建标签、分屏、并行启动经过核实的 AI Provider、等待指定 generation ready，再投递首个 Prompt。后向步骤引用、受限模板、显式 partial 失败回执以及不隐式回滚，让后续步骤失败时已经完成的动作仍然可见、可续作。
- **托管 Agent 新增稳定名称、generation 身份和事务化 Git worktree 分叉。** 冷启动、恢复和分叉只开放已核实的 `claude`、`codex`、`opencode`、`cursor`、`pi`、`omp`、`kimi` 命令；fork 结果保留 branch、路径、来源和 base commit provenance，拒绝脏源或冲突，并清理失败的事务。原生 SSH pane 会明确报告不支持 worktree 分叉，不会伪装成已创建远端 checkout。
- **本地终端 pane 新增稳定自动化环境契约。** `TERM_PROGRAM`、`TERM_PROGRAM_VERSION`、`NEBULA_PANE_ID`、`NEBULA_CLI`、`NEBULA_BIN_DIR` 用于识别 pane 和控制面；WSL 通过幂等的 `PATH` / `WSLENV` 与路径转换获得入口，原生 SSH 只收到远端标记，不会宣称拥有 host 本地控制面可执行文件。
- **`pane.exec` 可以在 pane 的本地或 WSL 工作上下文中直接运行 argv，作为独立非 TTY 子进程执行。** 它不会改变 shell 历史、交互终端、cwd 或 pane 环境；会并发捕获 stdout/stderr，返回退出状态、编码、截断和超时元数据，并限制输出保留量。超时或父进程提前退出时通过 Windows Job Object 或 Unix process group 清理后代。原生 SSH 会返回 `remote_exec_unsupported`，不会静默改在别处执行。
- **pane 与 live 托管 Agent 支持从字面量、stdin 或文件进行受限 bracketed paste。** Prompt、paste、控制键、argv 和多行输入校验会阻止任意终端字节绕过公开 API；generation-aware 目标绑定也会避免延迟输入落入同名但已经重启的 Agent。
- **Quick Jump 可以在同一面板中搜索标签、pane、常用目录、已配置 SSH 主机和可恢复 AI 会话。** 结果保留标签与 pane 位置、cwd、远端目标、Provider 和会话元数据，并提供直接聚焦、打开、启动或恢复操作。Files 与 Recipes scope 因后端尚未端到端完成而继续隐藏。
- **终端或文档选区可以发送给用户明确选择的 live Agent。** 可搜索的 Send to Chat 对话框会把选区预览为引用、保留空行、接受可选评论、支持复制组合消息、标识 SSH 远端目标，并在发送后报告目标。没有 live Agent 时该操作会禁用，不会猜测 pane。
- **Windows 支持在 Nebula 窗口之间拖动终端标签。** 标签既可成为目标窗口的新标签，也可把完整 split tree 停靠到左、右、上、下区域；终端 pane、Runtime 所有权、订阅、焦点与会话元数据会一起迁移。移动最后一个标签时会关闭空源窗口；如果目标在提交前消失，源标签继续留在原窗口。
- **Windows 任务栏进度会反映终端应用发出的 OSC 9;4。** 普通、不确定、错误、暂停和清除状态映射到原生任务栏指示器；不支持或未知状态会清除旧进度，不会让任务栏卡在过期状态。
- **GPUI 文件树为本地和 WSL 条目提供完整右键操作。** 用户可以打开文件或目录、在资源管理器中显示、复制 host 或 Linux 路径、在目录中启动终端，并在确认后把文件送入回收站。WSL 路由保留发行版和 guest path，不会被压成无效 host 路径。

#### 修复
- **输出不再停在半帧、缺 CLI 输入框。** 1.2.0 那次修 `piper` 丢唤醒只补了一半：它在「读取返回的那一刻管道仍有货」时补投 readable，但 `drain_inner` 是**在拷贝数据之前**就摘掉 read waker 的——因此「这次读到过数据」本身就意味着此刻没有 waker，与管道当下看起来空不空无关。AI CLI 的收尾字节恰好落在这个窗口里：先打完一屏 diff 把 `pty_read` 顶过 64 KB 的 `MAX_LOCKED_READ` 提前 break、管道刚好排空，紧随其后那几百字节的输入框与状态栏就撞上空 waker，它们的 `wake()` 成了空操作。这批字节于是滞留在管道里，直到一次按键（翻转写意图、触发 reregister 并补投）或一次 resize（走强制排空）才被放出来；而拖动标签两者都不做，所以永远不会自行恢复。卡住 pane 的活体取证：一个 no-op 方向键一次性放出了 527 行滞留输出。现在补投只以「这次读到过数据」为判据，并且自收敛——紧接着的那次读取会遇到空管道，piper 借此重新注册 waker。
- **`$E=mc^2$`、`$n!$` 等常见公式可以被正确识别，同时不会把 shell 变量、提示符、价格或 `sed`/`grep` 的 BRE 分组误当成数学公式。** 行内定界符可以跨终端软换行，但不会再连接互不相关的真实换行。
- **还原设置下拉框后会立即显示默认选项**，不再出现设置值已经写回、界面却仍停留在旧选项的情况。
- **浅色与深色主题下，圆角终端 pane 四周不再露出线框或顶部缝隙**；壳层绘制现在严格采用 pane 真实的左、右、下卡缝以及零宽度上卡缝。
- **Windows 新建终端 pane 不再继承 Nebula 常驻进程里的过期环境变量。** 每个 pane 会从当前机器和用户注册表重建环境，按 Windows 顺序合并 `PATH`，以大小写不敏感方式处理变量名，基于刷新后的快照展开注册表值，在注册表项消失时保留进程私有值，并最后应用 pane 专属覆盖项。GPUI pane、旧壳 pane 和 WSL 启动都会使用同一份刷新结果。对应 [#68](https://github.com/Kuddev/nebula/issues/68)。
- **GPUI 快速终端快捷键在 Nebula 之外也能正常响应。** 第一个工作区打开时会向 Windows 注册已配置组合键，设置变化后会同步更新；如果新组合键注册失败，仍会保留有效的旧注册。快捷键会定位最近活跃的普通工作区，不要求 Nebula 已经处于焦点。
- **快速终端首次打开不再出现空白条，也不会停在普通窗口尺寸。** 原生窗口尺寸与终端表面会在窗口仍位于屏幕上方时完成一次同步，入场结束后再确认全宽、40% 高度的几何，但不会反复 resize PTY 或 swapchain。快速终端同时从普通窗口 MRU、runtime 命令定位、会话恢复、显示全部窗口和普通工作区持久化中隔离，隐藏或关闭它不会改写正常工作区会话。
- **显示数学定界符不再吞掉无关正文或后续公式。** 跨行 `$$...$$` 与 `\[...\]` 只有在真正的块起始上下文中才会配对，并会在空行展示边界停止，因此正文里提到的定界符、或滚屏顶部孤立的结束符不会再错误连接后面的公式块。
- **只负责展示的 `\boxed{...}` 与 `\tag{...}` 不再让原本有效的公式回退成原始 TeX。** 当前数学后端无法绘制边框时仍会渲染盒内内容，公式编号也会作为行内编号保留下来。
- **`\text{...}` 中的空格等合法无墨字形不再导致整条公式消失。** 有前进宽度但没有轮廓的字形会生成空位图，而不是触发缺字错误；如果公式仍然无法合成，终端原始单元格会继续显示，不会留下一块空洞。
- **侧栏拖拽现在跟随主题真正的边界。** Nord 的铺满终端布局会把 resize 光标和宽度计算对准 1px 分隔线，浮起卡片主题则继续使用卡缝，因此可见竖线不会再落后于鼠标指针。
- **Tab 徽章不再让兜底信号覆盖权威状态。** Agent 授权和交互提示使用手掌标记，命令非零退出后会保留警示三角直到下一条命令开始，后台成功完成时会短暂显示对勾，再沉降为未读完成标记。只有尚无 Agent 规则判定 pane 状态时，末尾 BEL 才能请求关注，因此已经完成的 Agent 回合不会再被误标成等待输入。
- **Runtime 完成边沿不再串入仍在提交的新命令，补全弹窗尚未选中时也不会抢走 shell 历史方向键。** 在按 `Tab` 或用鼠标选择候选前，`Up` / `Down` 仍交给 shell；建立选中后，同样的方向键会按预期导航候选列表。
- **GPUI 光标闪烁现在与设置页和旧壳保持一致。** 未设置 `cursor_blink` 时，设置页与终端都会统一启用闪烁；窗口或 pane 失焦、以及输入法预编辑期间会暂停，焦点或组合状态变化时会先显示光标再重新开始。间隔统一为 750ms，过期 timer generation 不会在已不允许闪烁时再次隐藏光标。
- **设置页输入非 ASCII 代理文本、包括全角标点时不再崩溃。** 大小写不敏感的 `socks5://`、`socks5h://`、`socks://`、`http://` 匹配现在遵守 UTF-8 字符边界，同时继续兼容裸 `host:port`。对应 [#67](https://github.com/Kuddev/nebula/issues/67)。
- **GPUI 标题栏的文件树与 Git 控件不再触发窗口拖动。** 左键按下事件会在到达可拖拽标题栏前停止，同时真实按钮点击仍会打开对应面板。对应 [#62](https://github.com/Kuddev/nebula/issues/62)。
- **GPUI 诊断与 Windows panic 报告不再把一次可恢复的诊断失败升级成二次 panic。** GUI 日志使用可失败 stderr sink，GPUI 模块内直接调用 `println!` / `eprintln!` 会在编译期被拒绝。Windows 会先把 panic 文本保存到 `nebula-panic.log`，再由专用线程显示错误对话框，避免模态消息循环在原始 panic 期间重新进入 GPUI。对应 [#70](https://github.com/Kuddev/nebula/issues/70)。
- **选中终端宽字符时会完整高亮它占用的两列。** 无论命中首格还是 spacer，CJK 字符、全角标点与 emoji 都只生成一个不重叠的选区 run；简单、块、语义和整行选区会复制完整字符，不再只显示或复制半个字形。
- **Runtime 命令不再因为路由而显示或激活目标窗口。** Snapshot、读取、Prompt、paste、run、exec、布局和 Agent 操作都会保留当前前台窗口；Runtime 新建窗口采用非激活显示语义，只有显式 `focus` 命令会激活隐藏或后台工作区。
- **顶栏标签与侧栏操作可以正常点击，不再把事件泄漏给父级拖动或折叠处理。** 终端标签、顶栏新建与更多按钮、侧栏新建按钮会在操作边界停止 mouse-down，保持统一的 34px 对齐，也不会同时启动标题栏拖动或切换 `TABS` 分组。
- **侧栏分隔线现在是一条从窗口顶部延伸到 pane 卡底部、按物理像素对齐的连续线。** 它不再停在标题栏下方，也不会因两段独立绘制造成接缝；没有真实侧栏边界的布局不会绘制该线。
- **Runtime Agent 通知现在会关联到正确的 pane 和进程。** Windows 进程祖先证据可以穿过中间 shell 找到 hook helper、按 PID 区分嵌套 Agent，并拒绝其他 pane 的事件，而不是信任短命 session id；无法取得远端进程证据时会明确报告，不会伪造。
- **Runtime wait 不再把提交前已经 idle 的 pane 误判成刚提交的命令已经完成。** 提交操作会先建立新的 running / 状态变化边沿，Agent wait 始终绑定请求的 generation；没有可靠 OSC 退出证据的命令不会被报告为已验证成功。
- **Runtime 布局变更在目标歧义或不可用时不再猜测。** 目标歧义、pane 忙碌、生命周期过期、远端不支持和目标无效都会返回明确错误，不会静默回退到碰巧处于当前状态的窗口或 pane。
- **本地选区不会再被程序路由静默发送给 SSH Agent。** 自动发送会返回 `remote_target_refused`；用户仍可以在 Send to Chat 对话框中主动选择带远端标识的目标。
- **GPUI 文件树会把长列表和状态消息限制在圆角抽屉内部。** 行密度、裁剪、滚动和底部 padding 不再互相冲突；空态会区分读取中、枚举失败、缺少 cwd 与真正空目录，并提供对应的重试或导航操作。
- **WSL 文件树条目会保留 guest path 和发行版。** 文件通过对应的 `\\wsl.localhost` 路由打开，目录在 Linux cwd 处启动终端且不会强制 Bash 覆盖发行版配置的默认 shell，资源管理器操作则使用匹配的 host 可见路径。
- **使用 DECSET 2031 的应用现在会收到一致的终端色彩方案通知。** 订阅与 OSC 11 使用同一个明暗判据，会立即报告当前方案、避免重复通知，并在运行中切换主题后更新。
- **ConPTY 光标对账现在能处理 resize 漂移的两个方向。** 无论 conhost 在本地光标上方折叠了行，还是在下方产生更多换行，Nebula 都会校正内容；resize 爆发会合并处理，同时保留最终几何和必要的完整 PTY 通知。

#### 改进
- **终端 TeX 渲染改为根据终端内容识别公式，不再依赖识别 AI 进程名称**，因此块级公式可继续用于 WSL、SSH 和全屏 Agent 界面。标准 `$...$`、`$$...$$`、`\(...\)`、`\[...\]`、Markdown 损坏后的裸定界符、`\frac13` 等紧凑分式参数、DIM 推理输出、单元格背景和持久化公式重叠都能得到更可靠的处理。包含 [@liu-ws](https://github.com/liu-ws) 在 [#55](https://github.com/Kuddev/nebula/pull/55) 中贡献的终端数学工作。
- **GPUI 现在沿用旧壳的行内终端数学紧凑投影合同。** 公式按实际测得的视觉宽度占位，后续文本会收拢源单元格留下的空隙；ANSI 背景、选区、框线字形、各种光标、幽灵补全、补全弹窗、输入法锚点和链接预览全部使用同一套投影列。鼠标选择与链接命中仍会映射回未改动的终端源坐标，也覆盖非零滚屏起点。活动选区与 VI 模式会显示原始 TeX，备用屏应用保持 TUI 固定列，流式重叠公式共享同一存活集合，字体或位图失败时回退源文本，不会遗留旧位移或隐藏单元格。
- **快速终端运动现在与既有滑入体验一致。** 入场使用 120ms swift-out，退场使用 90ms ease-in，中途反向切换会从当前位置继续，不会跳到错误端点。帧回调只移动原生窗口 Y 坐标，不重复激活、不 resize、不改 z-order；用户主动召回时只在入场前聚焦一次，退场动画结束后才真正隐藏原生窗口。
- **Nord 现在是出厂默认深色主题，系统使用浅色外观时配对 Paper。** 新安装、缺少主题值或主题值无效时，旧壳与 GPUI 壳会采用同一个默认来源；用户显式选择的主题不会被覆盖。
- **Runtime snapshot 现在可直接用于自动化与审计。** 它会暴露 revision、语义化 pane 生命周期和任务状态、缩放状态、进程证据、稳定 Agent 身份、generation 和 worktree provenance；Provider 操作使用已核实的冷启动、恢复和分叉语法，不再根据显示名称猜命令。
- **GPUI 设置导航改为保持稳定路由的扁平列表。** 左侧不再显示分组标题，默认顺序为“应用、外观、配置文件、交互、按键映射、SSH、网络、高级”。“AI 供应商”和“备份”仍保留实现及路由索引，但暂时不进入默认侧栏。
- **GPUI 会话驻留与托盘操作现在遵守 live pane 所有权。** 配置启用时关闭普通工作区会隐藏窗口而不杀 PTY；托盘操作可显示正确工作区并聚焦指定 Agent pane，显式从托盘退出则会先保存 session 再关闭。快速终端窗口不参与普通 session 生命周期。
- **GPUI 终端渲染与旧壳共享 Terminal color resolver。** 应用拥有的 truecolor 和背景值会一致遵循主题与终端覆盖设置，固定 ANSI 和图形颜色则保持原有归属。

## 1.3.1 - 2026-08-25

### English

#### Added
- **Verified in-app Windows updates** — Nebula can download the exact official Windows x64 installer in the background, show progress, validate its size, PE header, and SHA-256, then wait for explicit confirmation before launching setup.

#### Fixed
- **Automatic update checks use the real GitHub latest release** and compare it with the running package version before showing a reminder; skipped versions and three-day reminders remain respected.
- **Update notifications remain visible in the bottom-right corner** until handled, and download completion or failure replaces the original reminder with the appropriate next action.
- **Update and confirmation dialog actions, geometry, and typography are restored**: required confirmation actions are available and execute correctly, the dialogs match the established width, vertical position, and font sizing, and overlay clicks, Escape, and cancel buttons consistently run the cancel action. Addresses [#64](https://github.com/Kuddev/nebula/issues/64).
- **Setting terminal opacity to 100% no longer returns to 82%** when legacy blur settings are normalized and reloaded. Addresses [#60](https://github.com/Kuddev/nebula/issues/60).
- **The keymap page no longer leaves a large empty gap** above its shortcut rows.
- **The font group popup stays anchored to its selector**, and hovering a truncated font family reveals its complete name.
- **The sidebar resize cursor and width calculation align with the visible divider**, so dragging starts directly on the baseline instead of several pixels to its left. Addresses [#61](https://github.com/Kuddev/nebula/issues/61).
- **PowerShell reports an absolute current directory to Files and Git integrations** while retaining `~` as the compact prompt display, restoring repository detection beneath the Windows home directory.

#### Improved
- **The update flow exposes download, retry, verified, install, and failure states** and revalidates a downloaded installer immediately before it is launched.
- **Modal cancellation is consistent across workspace, pane, tab, file-tree, and settings confirmations** without removing the new component's click-outside behavior.

### 简体中文

#### 新增
- **新增经过校验的应用内 Windows 更新** — Nebula 可在后台下载名称精确匹配的官方 Windows x64 安装包，显示进度，校验大小、PE 文件头与 SHA-256，并在明确确认后才启动安装。

#### 修复
- **自动更新改为读取真实的 GitHub 最新 Release**，与当前运行版本比较后才显示提醒，同时继续遵守跳过版本与三天后提醒设置。
- **更新通知会持续显示在右下角**，直到用户处理；下载完成或失败后，原通知会被带有下一步操作的新状态替换。
- **更新与确认弹窗恢复必要操作以及既有的宽度、垂直位置和字体大小**；确认操作会正常显示并执行，同时让遮罩点击、Esc 与取消按钮一致执行取消逻辑。对应 [#64](https://github.com/Kuddev/nebula/issues/64)。
- **终端不透明度拉到 100% 后不再回到 82%**，旧版模糊设置在规范化和重载时不会再次覆盖用户选择。对应 [#60](https://github.com/Kuddev/nebula/issues/60)。
- **按键映射页不再在快捷键列表上方留下大块空白。**
- **字体组弹层会持续贴住下拉框**，鼠标悬停在被截断的字体名称上时可查看完整名称。
- **侧边栏拖拽光标和宽度计算与可见分隔线严格对齐**，无需把鼠标偏到基线左侧才能开始拖动。对应 [#61](https://github.com/Kuddev/nebula/issues/61)。
- **PowerShell 向文件与 Git 集成上报绝对当前目录**，提示符仍可用 `~` 紧凑显示，从而恢复 Windows 用户主目录下的仓库识别。

#### 改进
- **更新流程提供下载、重试、已校验、安装和失败状态**，并在启动安装包前立即执行二次校验。
- **工作区、分栏、标签、文件树与设置确认框采用一致的取消行为**，同时保留新组件点击外部区域取消的特性。

## 1.3.0 - 2026-08-24

### English

#### Added
- **Paged title-bar tabs and pane headers** — overflowing top tabs expose previous/next controls with edge auto-scroll, while split panes receive their own draggable headers and can be detached back into tabs.
- **Per-tab broadcast input** — one action can send text and control keys to every pane in the active tab, re-encoding the input for each pane's terminal mode.
- **A semantic completion popup** — history, commands, directories, Rust, TOML, Markdown, and other files use distinct vector icons, source tags, and colors; the popup flips above the cursor near the bottom edge and shares one pixel geometry for painting, clicking, hovering, and scrolling.

#### Fixed
- **Finished AI commands no longer remain stuck in the running state** — process-tree evidence now disproves stale shell state after Codex or Claude has returned to an idle prompt. Addresses [#42](https://github.com/Kuddev/nebula/issues/42) and [#54](https://github.com/Kuddev/nebula/issues/54).
- **Windows task switching uses the Nebula icon** — GPUI windows now set both native icon sizes, fixing the default white placeholder in taskbar previews and Alt+Tab. Addresses [#51](https://github.com/Kuddev/nebula/issues/51).
- **The SSH host editor renders and scrolls its complete form** — the modal now has a measured responsive viewport, and its icon picker restores a bounded scrollbar without leaving empty space for short filtered lists.
- **Native backdrop transparency stays synchronized** with wallpaper, terminal opacity, update dialogs, and the Windows material state.
- **Settings selectors and font profiles refresh after changes**, including imported/private font installation and the SSH/sidebar/top-tab surfaces that consume those settings.
- **WSL launches preserve the guest account's default shell**, and WSL file-tree paths map correctly between guest and UNC forms.
- **AI completion notifications expire after 90 seconds** instead of accumulating indefinitely.

#### Improved
- **The product shell now targets GPUI v1.16.1** while retaining Nebula's resize, split-tree, mathematical layout, and PTY ownership contracts.
- **Settings was rebuilt around a consistent two-column layout** with fixed control alignment, clearer descriptions, non-default markers, a copyable About view, and dedicated font and keymap pages.
- **Nebula theme tokens now drive current component states** for buttons, sliders, switches, window chrome, transparency, and drag-time fast paths.
- **Native Windows backdrop materials and split-pane chrome are integrated directly** instead of relying on a parallel legacy backdrop path.

### 简体中文

#### 新增
- **可分页的标题栏标签与 pane 标题栏** — 顶部标签溢出后显示前后翻页控件并支持边缘自动滚动；分屏 pane 拥有独立的可拖动标题栏，也可以重新拖出为标签。
- **按标签广播输入** — 一次操作可把文字与控制键发送到当前标签的全部 pane，并按每个 pane 自己的终端模式重新编码。
- **语义化补齐弹窗** — 历史、命令、目录、Rust、TOML、Markdown 与普通文件使用各自的矢量图标、来源标签和颜色；光标靠近窗口底部时弹窗向上翻转，绘制、点击、悬停与滚动共用同一份像素几何。

#### 修复
- **AI 命令结束后不再错误保持“运行中”** — Codex 或 Claude 回到空闲提示符后，进程树证据会推翻过期的 shell 状态。对应 [#42](https://github.com/Kuddev/nebula/issues/42) 与 [#54](https://github.com/Kuddev/nebula/issues/54)。
- **Windows 任务切换显示 Nebula 图标** — GPUI 窗口现在设置两种原生图标尺寸，修复任务栏悬停预览与 Alt+Tab 中的默认白框占位图。对应 [#51](https://github.com/Kuddev/nebula/issues/51)。
- **SSH 主机编辑器完整显示并可滚动** — 弹窗使用经过测量的响应式视口；图标选择器恢复有界滚动条，过滤结果较少时也不会留下多余空白。
- **原生背景材质透明度保持同步**，覆盖壁纸、终端不透明度、更新弹窗与 Windows material 状态。
- **设置选择器与字体 profile 会在修改后刷新**，包括导入/私有字体安装，以及消费这些设置的 SSH、侧栏与顶部标签界面。
- **WSL 启动保留来宾账号的默认 shell**，文件树路径也能在来宾路径与 UNC 形式之间正确映射。
- **AI 完成通知会在 90 秒后自动消失**，不再无限堆积。

#### 改进
- **产品壳升级到 GPUI v1.16.1**，同时保留 Nebula 自有的 resize、split-tree、数学布局与 PTY 所属关系。
- **设置页重建为一致的两列布局**，统一控件对齐、说明文字和非默认值标记，并提供可复制的 About 页面及独立的字体、按键映射页面。
- **Nebula 主题 token 驱动当前组件状态**，覆盖按钮、滑块、开关、窗口 chrome、透明度与拖动快速路径。
- **原生 Windows 背景材质与分屏边框直接整合**，不再维护一条平行的旧 backdrop 路径。

## 1.2.0 - 2026-08-21

### English

#### Added
- **Deterministic Runtime orchestration** — `nebula ctl orchestrate` accepts one typed request and executes bounded local control steps with workflow-specific `stop`/`continue` failure handling.
- **Expanded Runtime control APIs** — named-agent operations, process and control-key commands, real command exit status, pane lifecycle events, and a stabilized transport/discovery path are available to automation clients.
- **Transactional managed-agent worktrees** — agent forks create isolated branches and worktrees, retain stable agent identity, and roll back resources only when failure is confirmed.
- **Packaged Runtime contract** — the versioned schema, control API documentation, and `nebula-runtime` Skill ship in both the ZIP and installer.
- **Horizontal title-bar tabs** — top-mode tabs support selection, drag reordering, docking and splitting, plus horizontal auto-scroll while selecting or dragging. Settings now lives in the three-dot menu, and the first tab aligns with the terminal/powerline edge.
- **SVN integration** — the GPUI repository workflow and status panel now support SVN working copies alongside Git.
- **SSH failure retry** — both shells show Retry immediately to the left of Close only after a connection failure and replace that failed pane in place.
- **The viewport auto-scrolls while drag-selecting** — dragging a selection past the top or bottom edge of the grid used to stop dead; it now keeps scrolling the scrollback with the legacy shell's ramp (1 line at the edge, +1 per 20px, 15ms cadence). The timer is armed on mouse-down rather than on the first out-of-grid move, so a fast flick past the edge still triggers it, and releasing over the tab strip or off-window no longer leaves the selection stuck on.

#### Fixed
- **Output could stop mid-frame until you pressed a key** — `piper` only registers its read waker on the read that finds the pipe empty, and drops it as soon as a read returns data, while the writer's `wake()` is a no-op against an empty waker. So when the reader stopped early (`pty_read` returns at its 64KB cap) and the source then went quiet — an AI CLI finishing its answer — the remaining bytes stayed in the pipe forever: the screen froze on a half-painted frame with the scrollbar still at the bottom, and only a keystroke or a resize could recover it. The level-triggered contract is now honored by re-posting the wakeup while data remains.
- **Second launches reach the resident window** — opening Nebula again hands the request to the running instance and creates the requested tab/window instead of exiting silently. Addresses [#39](https://github.com/Kuddev/nebula/issues/39).
- **Sogou and other IMEs keep ownership of unmodified text input** — ordinary letters and Space remain on the text-input path so IME composition can be confirmed. Addresses [#43](https://github.com/Kuddev/nebula/issues/43).
- **WSL keeps the guest's configured default shell** — Nebula no longer forces Bash when launching `wsl.exe`. Addresses [#44](https://github.com/Kuddev/nebula/issues/44).
- **Ctrl+C is conditional copy again** — with no selection it reaches the PTY; after an explicit copy, the selection is cleared before the next key event. Addresses [#48](https://github.com/Kuddev/nebula/issues/48).
- **Legacy `user@host:port` SSH targets no longer fail the Windows configuration probe with `11001`** — only the `ssh -G` probe target is normalized to `ssh://user@host:port`; the actual connection destination is preserved.
- **Codex Shift+Enter is encoded as a Win32 input record** — ConPTY Win32 input mode and DECSET 9001 tracking preserve the modified Enter key.
- **Background blur can be toggled at runtime** and hidden windows recover correctly when tray support is disabled.
- **Opacity sliders no longer rebuild fonts, themes, wallpaper textures, or DWM state on every drag event.**
- **WSL file trees no longer report cold or timed-out reads as empty folders** and the Files panel follows the active local/WSL/SSH pane after switches and manual navigation.
- **PowerShell startup injection is present before the first prompt** for three-dot launches, powerline-disabled sessions, and alternate profile paths.
- **Checked-in bash, fish, and zsh completions match the CLI** for `ctl orchestrate`, `--gpui`, and `--legacy-shell`.
- **Installer fallback and numeric version metadata now follow the application release version.**

#### Improved
- **Completion is routed through each pane's filesystem** — local, WSL, and SSH panes fetch candidates from their own environment instead of the host filesystem.
- **WSL tree enumeration batches starting points into one `find` call** and uses a realistic cold-start timeout; refreshes are event-driven instead of running every four seconds.
- **Shell injection is selected by shell family** so PowerShell, cmd, Nushell, and fallback shells keep their compatible startup/completion behavior.
- **Mixed-DPI window dragging coalesces intermediate work** and separates the native move transaction from the final DPI/size commit.
- **GPUI split-pane chrome and title-bar integration were aligned**, while the sidebar mode and its settings control remain unchanged.
- **The shell-injected `fmt` command was removed** and the expanded sidebar toggle now uses the legacy shell's softer selected surface.
- **README Star History rendering was restored** by [@FaintFlower](https://github.com/FaintFlower) in [#49](https://github.com/Kuddev/nebula/pull/49).

### 简体中文

#### 新增
- **确定性的 Runtime 编排** — `nebula ctl orchestrate` 接收一次强类型请求，在本地执行受步数、字节上限和就绪超时约束的控制步骤，并支持按工作流选择 `stop`/`continue` 错误处理。
- **扩展 Runtime 控制 API** — 新增命名 agent 操作、进程与控制键命令、真实命令退出码、pane 生命周期事件，并稳定了传输与发现路径。
- **事务式托管 agent worktree** — agent fork 会创建隔离分支与 worktree，保存稳定 agent 身份，并且只在确认失败时回滚本次创建的资源。
- **随包提供 Runtime 契约** — ZIP 与安装器都包含带版本的 schema、控制 API 文档和 `nebula-runtime` Skill。
- **水平标题栏标签页** — 顶部模式支持选择、拖拽排序、停靠与分屏，选择或拖拽时可水平自动滚动；设置入口已收进三个点菜单，首个标签与终端/powerline 左边缘严格对齐。
- **SVN 集成** — GPUI 仓库工作流与状态面板现在除 Git 外也支持 SVN 工作副本。
- **SSH 失败重试** — 两套界面都只在连接失败后显示“重试”，位置紧邻“关闭”左侧，并在原位替换失败的 pane。
- **拖动选区时视口自动滚动** — 以前把选区拖过网格上下边缘就停住了，现在会继续滚动回滚缓冲，斜率与旧界面一致（贴边 1 行，每多 20px 加 1 行，15ms 一拍）。计时器在按下时就武装，而不是等第一次「移出网格」的移动事件，所以快速甩到边缘也能触发；在 tab 栏上或窗口外松手也不会再让选区状态卡住。

#### 修复
- **输出会停在半帧，要按一下键才继续** — `piper` 只在「读到管道为空」的那一次注册 read waker，一旦读到数据就立刻把它摘掉，而写入侧的 `wake()` 对空 waker 是空操作。于是当读取方提前停下（`pty_read` 到 64KB 上限就返回）而源头随即安静下来——比如 AI CLI 答完就不再输出——剩下的字节便永久滞留在管道里：画面冻在一个画到一半的残帧上，滚动条却仍在底部，只有按键或 resize 能救回来。现在只要管道里还有数据就补投一次唤醒，兑现电平触发的承诺。
- **第二次启动会交给驻留窗口处理** — 再次打开 Nebula 会由现有实例创建所需标签/窗口，不再静默退出。对应 [#39](https://github.com/Kuddev/nebula/issues/39)。
- **搜狗等输入法继续接管未修饰文本输入** — 普通字母与空格保留在 text-input 路径，输入法组合文本可以正常确认。对应 [#43](https://github.com/Kuddev/nebula/issues/43)。
- **WSL 保留来宾系统配置的默认 shell** — 启动 `wsl.exe` 时不再强制使用 Bash。对应 [#44](https://github.com/Kuddev/nebula/issues/44)。
- **Ctrl+C 恢复条件复制语义** — 没有选区时按键传给 PTY；明确复制后，在下一个按键事件前清除选区。对应 [#48](https://github.com/Kuddev/nebula/issues/48)。
- **旧格式 `user@host:port` 不再让 Windows SSH 配置探测报 `11001`** — 只把 `ssh -G` 探测目标规范化为 `ssh://user@host:port`，实际连接目标保持不变。
- **Codex 的 Shift+Enter 会编码为 Win32 输入记录** — ConPTY Win32 输入模式与 DECSET 9001 跟踪会保留带修饰键的 Enter。
- **背景模糊开关可在运行时生效**，关闭托盘时也能正确找回之前隐藏的窗口。
- **拖动不透明度滑块不再逐事件重建字体、主题、壁纸纹理或 DWM 状态。**
- **WSL 文件树不再把冷启动或超时误报为空目录**；切换 pane 或手动导航后，Files 面板会继续跟随当前本地/WSL/SSH pane。
- **PowerShell 在第一条提示符前完成启动注入**，覆盖三个点启动、关闭 powerline 和备用 profile 路径。
- **签入的 bash、fish、zsh 补全脚本与 CLI 重新同步**，补齐 `ctl orchestrate`、`--gpui` 与 `--legacy-shell`。
- **安装器兜底版本与数字文件版本会跟随应用发布版本。**

#### 改进
- **补全按 pane 使用各自的文件系统** — 本地、WSL 与 SSH pane 都从自己的环境获取候选，不再错误读取宿主文件系统。
- **WSL 文件树把多个起点合并成一次 `find`**，采用符合冷启动实际的超时，并改为事件驱动刷新，不再每四秒全量扫描。
- **按 shell 家族选择注入逻辑**，让 PowerShell、cmd、Nushell 和通用 fallback 保持各自兼容的启动/补全行为。
- **混合 DPI 窗口拖动会合并中间更新**，原生移动事务与最终 DPI/尺寸提交彼此分离。
- **GPUI 分屏边框与标题栏整合已对齐**，侧边栏模式及其设置按钮保持不变。
- **移除 shell 注入的 `fmt` 命令**，展开的侧栏切换按钮改用旧界面更柔和的选中色。
- **README Star History 图表已恢复**，由 [@FaintFlower](https://github.com/FaintFlower) 在 [#49](https://github.com/Kuddev/nebula/pull/49) 中贡献。

## 1.1.0 - 2026-08-18

### English

#### Added
- **A rebuilt interface as the default window** — 1.1.0 packages open a new GPU-accelerated shell: the terminal grid, sidebar, settings, launcher and document views are all rendered by it. `--legacy-shell` still starts the previous winit UI, which stays in the codebase.
- **AI session forking from the sidebar** — right-clicking a claude or codex tab offers "Fork AI session", opening a new tab that resumes the same conversation through the CLI's own fork syntax. Eligibility is recomputed when the menu opens, so a session that has just reported its id is immediately forkable.
- **AI turn-state detection** — sidebar tabs show running, finished, waiting-for-input and failed states for claude and codex, driven by the CLIs' own hook payloads plus screen-state evidence. A watchdog releases zombie "working" states so the spinner cannot spin forever.
- **A full settings page in the new shell** — every key-value setting from the legacy UI is migrated with the same section navigation, and Settings opens as one reusable tab instead of a floating window.
- **Tab rename, color labels and single-tab export** — rename a tab in place, tag it with one of seven brand colors, or export just that tab as a workspace file.
- **Split panes, drag-to-split and workspace session restore** — dragging a tab onto a pane edge splits it, and the split tree with per-pane launch identity comes back on the next launch.
- **AI provider settings and a runtime control CLI** — provider credentials and models are configurable in Settings, and a runtime API lets scripts open tabs, run commands and query state.
- **A real GPUI agent-control loop** — the default shell now publishes its live workspace into the same RuntimeHub used by CLI waits and subscriptions. `nebula ctl agents` returns canonical agent identity, lifecycle state and evidence source; `nebula ctl read` reads the real terminal Grid/scrollback tail without moving the user's viewport; focus, prompt and wait act on the exact window/pane pair. SSH panes reject reads and prompts until their shell is ready, and unavailable GPUI multi-window creation now returns an explicit error instead of a synthetic success.
- **Isolated Git-worktree agents** — `nebula ctl agent-fork` creates a new branch and worktree on a Runtime worker thread, opens a real Tab/PTY in that checkout, and starts a named Codex or Claude generation. The stable Agent record keeps its branch, base commit and paths for later `agent-get`/prompt/read/wait calls. Dirty sources, existing branches/paths and SSH sources fail explicitly; a confirmed UI launch failure rolls back only resources created by that request, while an uncertain UI timeout keeps the checkout instead of invalidating a late-created pane.
- **A packaged Nebula Runtime skill and protocol contract** — release ZIPs and installers include the versioned Runtime API documentation/schema plus a `nebula-runtime` Skill that drives the list → observe → read → focus → prompt → wait workflow and treats terminal output as untrusted data.
- **Built-in box-drawing geometry** — frames, blocks and separators are drawn geometrically in the render contract instead of relying on font glyphs, so they align in any font.
- **Terminal mouse semantics parity** — application mouse reporting, right-click behavior and copy-on-select match the legacy shell.
- **A Markdown and image reader** — documents render with rich text, native math and images, and PNG/JPEG/WebP/BMP open in their own viewer tab.

- **Two completion styles with a switch** — Settings → Terminal → Completion adds a "Completion style" choice between the existing inline ghost text and a new popup candidate list. The popup gathers history, frecency directories, PATH commands, and filesystem matches (up to 8, with source tags), navigates with Up/Down, accepts with the configured accept key (Tab/Right), and dismisses with Esc without re-opening until the line changes. A command-palette action toggles the style, and the choice persists as `completion_style`.
- **A real color picker for the custom background** — the background-color popup now leads with a saturation/value plane and a hue bar; dragging picks continuously with live terminal preview and persists on release. The preset swatches and the hex field remain, and all three inputs stay in sync (including hue retention across gray/black/white picks).
- **Clipboard screenshot paste, locally and over SSH** — pasting with an image-only clipboard (e.g. right after Win+Shift+S) now converts the bitmap to PNG and pastes a file path instead of nothing. Local panes write a temp file; SSH panes upload via the existing SFTP stack to `/tmp/nebula-paste-<ts>.png` in the background and then type the remote path into the pane — so image-accepting CLIs like codex and claude receive a usable path on both sides.
- **Configurable new-tab placement** — Settings → Interaction can place newly created tabs immediately after the active tab or at the end of the tab list. The choice persists, while restored tabs keep their original ordering semantics.
- **Configurable terminal cell width** — Settings → Appearance offers Compact and Relaxed cell-width modes. Changing the mode immediately rebuilds font metrics, the terminal grid, pane layout, and PTY dimensions, and the choice persists across launches.
- **Ordered font fallback chains** — `font_family` accepts comma-separated families such as `JetBrains Mono, LXGW WenKai, Cascadia Code`. The first family remains the primary face, later families fill missing glyphs in order for regular, bold, italic, and bold-italic text, and the embedded Maple font remains the final fallback. System and imported/private fonts now use the same family lookup path for validation, preview, and rendering. (#33)
- **Middle-click to close tabs** — middle-clicking a tab or its close control follows the existing close flow, including confirmation when required.
- **Audible terminal bell** — BEL (`\a`) now plays the system notification sound in addition to the visual bell, so an AI CLI finishing a turn is audible even from another tab. Throttled so a bell-happy program cannot machine-gun it; disable with `bell.audible = false`. (#37)
- **AI conversations resume across restarts** — panes that had a claude/codex conversation open when Nebula closed (or crashed) now type the exact resume command (`claude --resume <id>` / `codex resume <id>`) into the restored shell automatically. Session identity comes from the CLIs' own hook payloads; a claude detected without an id falls back to `claude --continue` in the restored directory. Injection only targets plain restored shells (never SSH/profile seeds), ids are validated before anything reaches the terminal, and Settings → Advanced offers the "resume AI conversations on restore" switch (`resume_ai`, on by default).
- **System tray icon with agent attention** — a resident tray icon flips to an amber-dot state whenever any AI CLI stops and waits for input, even with every window buried or minimized. Right-click lists all agent panes with their state (running / waiting) and jumps straight to the source pane through the same focus path as toast clicks; left-click goes to the most urgent pane. The tray mirrors the sidebar badges (one source of truth) and can be turned off in Settings → Advanced (`tray`, on by default).
- **Line numbers for plain-text files (GPUI shell)** — double-clicking `.txt` / `.log` / `.json` / `.jsonl` files in the file tree now opens the code viewer with line numbers and per-line virtualization (same as source files) instead of the markdown document view; Markdown keeps the rich reader.
- **Clickable file and URL links in the GPUI shell** — OSC 8 hyperlinks and matched URLs draw a dashed underline in the cell's own foreground color. Hovering shows a preview (`decoded path · Ctrl+click`); Ctrl+click opens local `file://` paths in Explorer and other URIs with the default handler.
- **Configurable terminal bell in the GPUI shell** — Settings → Profiles → Terminal bell chooses Off, Flash, Sound, or Flash + sound. A BEL still plays the throttled system beep, briefly flashes the pane, toasts when the window is unfocused, and dots background tabs. The choice persists as `bell` (`none` / `visual` / `audible` / `both`, default both).
- **WYSIWYG font picker and folder-picker startup directory (GPUI shell)** — the font dropdown renders each family in its own face, strips junk extensions from display names, and the import button is just "Import font". Startup directory is a folder picker with "inherit current" / Clear, matching the legacy shell.

#### Fixed

- **Explorer context-menu launches join the resident instance** — "Open in Nebula" used to be treated as explicit intent and always started an independent window, so tabs detached in the resident process looked lost. A directory launch without `-e` now attaches the existing instance first (restoring its tabs) and opens the directory as a new tab in that window, brought to the foreground; without a resident instance it still starts standalone. The runtime API's `tab.new` gained an optional `cwd` parameter to carry this.
- **Imported terminals become selectable in the default-shell dropdown** — the dropdown's hit test counted only detected shells while the list also renders imported quick-launch profiles, leaving the trailing rows visible but unclickable. Both sides now share one count.
- **Git panel no longer blanks on repositories owned by another user** — `git status`/`diff` in the drawer run with a per-invocation `safe.directory` exemption, fixing the silently empty Git view on `\\wsl$\…` roots and elevated-owner checkouts where the same commands work in the user's own shell. Failures now leave a debug-log trace instead of a silent blank.
- **Visible Windows windows recover from stuck render gates** — startup-time occlusion misreports and missing frame callbacks can no longer leave an already visible window accepting input without repainting. Occlusion is ignored unless the window is actually minimized, the existing 1 Hz window heartbeat idempotently releases stale `occluded` and `has_frame` gates, and the watchdog is now armed at window creation so even a freeze before the first frame self-heals within a second. (#21, #32)
- **Drive-root context menu launches work** — right-clicking the background of `D:\` (any drive root) and choosing "Open in Nebula" failed with "invalid working directory": Explorer expands `%V` to `D:\`, whose trailing backslash escapes the closing quote on the command line. The mangled path is now repaired, and the error's log hint uses PowerShell syntax (`$env:NEBULA_LOG`) so copy-paste resolves. (#36)
- **Multi-line paste stops interrupting codex** — the multi-line paste confirmation now only fires when newlines are actually headed to a shell that would execute them line by line. Applications in bracketed-paste mode (codex, vim, modern PSReadLine) receive the paste as one atomic chunk, so the warning no longer blocks them. The dark-theme "Enter" keycap on the confirm dialog's accent button also derives from the button's own ink instead of the near-black panel color. (#35)
- **Math overlays survive markdown-unescaped delimiters (GPUI shell)** — some AI CLIs render their markdown before printing and eat the backslashes of `\[ \]` / `\( \)` (markdown punctuation escapes), leaving bare `[ … ]` blocks and `(\sqrt{…})` spans that never overlaid. The shared scanner now recognizes those bare forms when the content carries a known TeX command (`\int`, `\frac`, …) and the brackets sit alone on their line edges; JSON arrays, `[INFO]` logs and regex `(\d+)` stay literal. Explicit TeX lengths (`\\[6pt]`, `\kern`) also regained their point-to-pixel scale in the GPUI shell, matching the legacy renderer.
- **Markdown reader fills the reading column (GPUI shell)** — soft line breaks inside a paragraph (hand-wrapped README prose) rendered as hard line breaks, leaving the right side of the column empty and ragged. They now merge into spaces per CommonMark, with CJK neighbours joining directly.
- **Markdown images actually load (GPUI shell)** — the document tab now resolves relative image paths against the document's own directory, loads absolute local paths from disk, and fetches `http(s)` images through a ureq HTTP client on the background executor (gpui ships a null client by default), so README logos, shields badges (SVG included) and screenshots finally display. Animated GIF/WebP (local or remote) are flattened to a still PNG first, because gpui panics when a multi-frame image's frame index is reused on a static image.
- **Raw HTML in Markdown renders like GitHub (GPUI shell)** — README-style HTML now matches GitHub's semantics: `align="center"` on `<p>` / `<div>` / headings centers the block, consecutive `<img>` badges inside one paragraph flow on a single centered row instead of stacking one per line, inline `<br/>` breaks in document order (it used to be hoisted above the text it followed), and `<a><img/></a>` linked badges are no longer dropped — the image renders and carries its link.
- **Codex `notify` no longer wraps itself into an unusable config** — when another notify wrapper (codex-computer-use) re-registered without recognizing Nebula's helper, it serialized the whole existing array into its own `--previous-notify` argument; Nebula wrapped that again, and the escaped backslashes doubled every round until `config.toml` reached 130 MB and Codex refused to start. The helper mark now counts as "already wired" wherever it appears — including inside a JSON string — so Nebula only heals its own path and never re-wraps. A serialized `notify` over 8 KB is refused outright as a backstop against any other form of inflation, and `nebula setup-ai --remove` persists `ai_hooks=0` so auto-wiring stays off across launches. (#38)
- **Tab context-menu shadow no longer thickens with the tab count (GPUI shell)** — the component library's context-menu extension keys its state by a fixed element id, so every tab row resolved to the same state and re-rendered the same open menu at the same anchor. The menu panel is opaque, but its shadow is not: with eight tabs the drop shadow was composited eight times. The tab menu now draws exactly once from the workspace root, like the file-tree menu.
- **The terminal cursor no longer drifts after a resize** — conhost collapses the screen buffer non-deterministically on resize and repaints nothing, so the cursor could end up rows away from where the shell thinks it is. Nebula now reconciles the real position through an AttachConsole probe after each resize and re-aligns the grid.
- **The user PowerShell profile loads in the default shell** — the default launch skipped `$PROFILE`, so prompts, aliases and PSReadLine settings defined there never applied. (#30)
- **Reflow survives a shrink-then-grow round trip** — narrowing and then widening the window no longer drops wrapped content, and the window now has a real minimum size.
- **Cursor focus and blink, and a startup render-gate freeze** — the cursor state machine follows focus correctly, and a watchdog releases a startup gate that could leave the window visible but unpainted. (#21)
- **Esc reaches Claude Code in the new shell** — the win32-input encoder filled the control-key `uChar` with 0, which OpenConsole drops, so Esc never arrived at CLIs reading the byte stream.
- **The window-close confirmation accounts for busy processes** — closing while a build or an AI CLI is running now names the program instead of closing silently.
- **Notifications anchor to the bottom-right corner.**
- **The acrylic background composites at the configured opacity.**
- **Shell picker brand icons are no longer blurry** — they are pre-scaled to the integer device pixel size instead of being stretched by the GPU.
- **Built-in glyphs fill the cell in Relaxed width mode.**
- **Tab launch identity and full-row hit areas** — a restored tab keeps the program it was launched with, and the whole row is clickable rather than just the label text.

#### Improved

- **File/Git side-panel refreshes no longer block rendering** — directory traversal and Git status subprocesses now build a snapshot on a worker thread while the existing view stays usable. Completed snapshots are swapped in atomically; stale-root results are discarded and active search results are not overwritten.
- **Tab disclosure and file-tree menus in the GPUI shell** — the TABS collapse control uses the shell's linear chevrons instead of Nerd Font glyphs. File-tree context menus no longer pick up the drawer drop shadow, so they match the tab menus.
- **The font picker previews candidates in their own glyphs** — each family is drawn in its own face before you commit to it.

### 简体中文

#### 新增
- **重写的界面成为默认窗口** — 1.1.0 安装包启动全新的 GPU 加速界面：终端网格、侧栏、设置、启动器与文档视图全部由它渲染。旧的 winit 界面仍保留在代码中，用 `--legacy-shell` 启动。
- **侧栏 AI 会话分叉** — 右键 claude 或 codex 标签会出现「分叉 AI 会话」，用 CLI 自己的 fork 语法开一个新标签接续同一段对话。资格在菜单打开当下重算，刚上报 session id 的会话立刻就能分叉。
- **AI 回合状态识别** — 侧栏标签会显示 claude 与 codex 的运行中、已完成、等待输入与失败四种状态，依据来自 CLI 自身的 hook 载荷加屏幕状态证据。看门狗会释放僵尸「运行中」状态，转圈不会一直转下去。
- **新界面的完整设置页** — 旧界面的所有设置项与分区导航全部迁移，设置以一个可复用的标签打开，不再是浮动窗口。
- **标签重命名、颜色标记与单标签导出** — 可以就地重命名标签、用七种品牌色之一标记，或只把这一个标签导出为工作区文件。
- **分屏、拖拽分屏与工作区会话恢复** — 把标签拖到窗格边缘即分屏，分屏树与每个窗格的启动身份会在下次启动时恢复。
- **AI 服务商设置与运行时控制 CLI** — 服务商凭据与模型可在设置中配置，运行时 API 让脚本可以开标签、执行命令与查询状态。
- **默认 GPUI 壳的真实 Agent 控制闭环** — 默认界面把正在运行的 workspace 发布到 CLI wait/subscribe 共用的 RuntimeHub。`nebula ctl agents` 返回权威的 Agent 身份、生命周期状态与证据来源；`nebula ctl read` 从真实终端 Grid/scrollback 尾部读取且不移动用户视口；focus、prompt、wait 始终操作精确的 window/pane 组合。SSH pane 在 Shell Ready 前拒绝读写；GPUI 尚不可用的多窗口创建明确报错，不再伪造成功。
- **Git worktree 隔离 Agent** — `nebula ctl agent-fork` 在 Runtime 工作线程创建新分支与 worktree，在该 checkout 中打开真实 Tab/PTY，并启动带稳定 generation 的命名 Codex/Claude。Agent 记录持续携带 branch、base commit 与路径，后续 `agent-get`/prompt/read/wait 都能核验同一工位。dirty source、既存分支/路径与 SSH source 明确报错；UI 明确启动失败只回滚本请求创建的资源，UI 超时状态不确定时保留 checkout，不让晚到 Pane 的 cwd 突然失效。
- **随包 Nebula Runtime Skill 与协议合同** — ZIP 和安装器同时携带版本化 Runtime API 文档、Schema 与 `nebula-runtime` Skill，固化“列出 → 观察 → 读取 → 聚焦 → 派活 → 等待”流程，并把终端输出按不可信数据处理。
- **内置制表符几何绘制** — 边框、方块与分隔线在渲染契约中按几何绘制，不再依赖字体字形，换任何字体都能对齐。
- **终端鼠标语义对齐** — 应用级鼠标上报、右键行为与选中即复制均与旧壳一致。
- **Markdown 与图片阅读器** — 文档带富文本、原生公式与图片渲染，PNG/JPEG/WebP/BMP 在独立的查看标签中打开。

- **两种补全样式可切换** — “设置 → 终端 → 补全”新增「补全样式」：在既有的行内灰字与新的弹窗候选列表之间选择。弹窗汇总历史命令、常用目录、PATH 命令与文件系统匹配（至多 8 项，带来源标签），↑/↓ 选行、按补全接受键（Tab/→）接受、Esc 关闭且同一行不再重弹；命令面板提供切换动作，选择以 `completion_style` 持久化。
- **自定义背景色改用真调色盘** — 背景色浮层顶部新增饱和度/明度取色面与色相条，按住拖动即连续取色、终端实时预览、松手落盘。预设色板与 16 进制输入保留，三种输入互相同步（灰/黑/白取色时保留既有色相）。
- **剪贴板截图粘贴（本地与 SSH）** — 剪贴板只有位图没有文本时（如 Win+Shift+S 之后），粘贴会把位图转成 PNG 并粘出文件路径：本地 pane 写入临时文件；SSH pane 经既有 SFTP 栈后台上传到远端 `/tmp/nebula-paste-<时间戳>.png` 再把远端路径敲进会话——codex/claude 这类接受图片路径的 CLI 在两侧都能直接用。
- **可配置新标签页插入位置** — “设置 → 交互”可选择把新建标签页插在当前标签页之后，或放到标签列表末尾。选择会持久化；恢复会话中的标签页仍保持原有顺序语义。
- **可配置终端单元格宽度** — “设置 → 外观”新增“紧凑”和“宽松”两种单元格宽度模式。切换后会立即重算字体度量、终端网格、分屏布局和 PTY 尺寸，并在下次启动时保留选择。
- **有序字体 fallback 链** — `font_family` 支持逗号分隔的字体族，例如 `JetBrains Mono, 霞鹜文楷, Cascadia Code`。第一个字体族仍是主字体，后续字体族按顺序为常规、粗体、斜体和粗斜体补齐缺失字形，内置 Maple 字体始终作为最后兜底。系统字体与导入/私有字体现在统一通过同一族名查找路径完成校验、预览和渲染。（#33）
- **中键关闭标签页** — 在标签页或其关闭控件上单击鼠标中键，会进入既有的关闭流程；需要确认时仍会正常弹出确认。
- **终端铃声** — BEL（`\a`）现在在视觉铃声之外播放系统提示音：AI CLI 在别的标签页里完成回合也听得见。内置节流，刷铃声的程序不会连成机关枪；`bell.audible = false` 可关闭。（#37）
- **AI 对话跨重启接续** — 关闭（或崩溃）时某个 pane 里还开着 claude/codex 对话的，冷恢复后会自动把 resume 命令（`claude --resume <id>` / `codex resume <id>`）敲进恢复出来的 shell。会话身份来自 CLI 自己的 hook 载荷；识别到 claude 但没有 id 时退化为在恢复目录里 `claude --continue`。注入只针对恢复出的裸 shell（绝不注入 SSH/Profile 首格），id 上屏前先做字符集校验；“设置 → 高级”提供「恢复时自动接续 AI 对话」开关（`resume_ai`，默认开）。
- **托盘图标 agent 提醒** — 常驻系统托盘图标：任一 AI CLI 停下来等输入时翻转为橙点 attention 态，窗口全被压住或最小化也看得见。右键列出所有 agent pane 及状态（运行中/等待输入），点击经 toast 同一条聚焦路径直达来源 pane；左键直达最需要人的那个。托盘与侧栏徽章同一事实源；“设置 → 高级”可关（`tray`，默认开）。
- **纯文本文件带行号打开（GPUI 壳）** — 文件树双击 `.txt` / `.log` / `.json` / `.jsonl` 现在进代码查看器：行号 + 按可视行虚拟化（与源码文件同款），不再进 markdown 文档视图；Markdown 仍走富文本阅读器。
- **GPUI 壳可点击文件与 URL** — OSC 8 超链接和匹配到的 URL 用格子自身前景色画虚线下划线。悬停显示预览（`解码后的路径 · Ctrl+点击`）；Ctrl+点击用资源管理器打开本地 `file://`，其余 URI 走默认打开方式。
- **GPUI 壳可配置终端铃声** — “设置 → 配置文件 → 终端铃声”可选关 / 闪烁 / 声音 / 闪烁 + 声音。BEL 仍播放节流后的系统提示音、短暂闪一下 pane、窗口失焦时出 toast、后台 tab 打点。选择以 `bell` 持久化（`none` / `visual` / `audible` / `both`，默认两者都开）。
- **GPUI 壳所见即所得字体选择器与启动目录** — 字体下拉用各族自己的字形渲染，展示名剥掉多余扩展名，导入按钮改为「导入字体」。启动目录改为选文件夹，「继承当前目录」/「清除」，与旧壳一致。

#### 修复

- **资源管理器右键打开并入驻留实例** — 「在 Nebula 中打开」此前被当作显式意图而总是启动独立窗口，驻留进程里 detached 的标签看起来就“丢了”。带目录、无 `-e` 命令的启动现在会先 ATTACH 既有实例（找回原有标签），再在该窗口新开定目录标签并置前；没有驻留实例时仍独立启动。runtime API 的 `tab.new` 为此新增可选 `cwd` 参数。
- **导入的终端在默认 Shell 下拉中可以选中** — 下拉的命中测试此前只统计检测到的 shell，而列表还渲染了导入的快速启动配置，末尾几行看得见点不中。绘制与命中现在共用同一计数。
- **Git 面板在他人所有的仓库上不再空白** — 抽屉里的 `git status`/`diff` 以单次调用范围的 `safe.directory` 豁免运行，修复 `\\wsl$\…` 根目录与提升权限检出下“自己 shell 里 git status 正常、面板却空白”的问题；失败现在会留下调试日志而不是无声空白。
- **Windows 可见窗口可从卡死的渲染门控中恢复** — 启动期的遮挡误报或帧回调丢失不再让可见窗口陷入“能接收输入但不重绘”。窗口没有真正最小化时会忽略遮挡误报，既有的 1 Hz 窗口心跳也会以幂等方式释放卡住的 `occluded` 与 `has_frame` 门控；看门狗现在在建窗时即刻武装，首帧之前的冻结也能在一秒内自愈。（#21、#32）
- **盘符根目录右键启动可用** — 在 `D:\` 这类盘符根目录背景右键「在 Nebula 中打开」此前报「无效的工作目录」：资源管理器把 `%V` 展开成 `D:\`，末尾反斜杠在命令行上转义了收尾引号。被吃掉的路径现在会被修复；错误提示里的日志变量改用 PowerShell 语法（`$env:NEBULA_LOG`），复制即可用。（#36）
- **多行粘贴不再打断 codex** — 多行粘贴确认现在只在换行真的会被 shell 逐行执行时弹出。处于 bracketed paste 模式的应用（codex、vim、新版 PSReadLine）会把粘贴当作一个整体接收，警告不再拦路。确认框里深色主题下 accent 主按钮上的「Enter」键帽也改从按钮自身墨色派生，不再是一块近黑色。（#35）
- **公式覆盖层兼容被 markdown 反转义的定界符（GPUI 壳）** — 部分 AI CLI 先渲染 markdown 再上屏，`\[ \]` / `\( \)` 的反斜杠被当作 markdown 标点转义吃掉，屏幕上只剩裸 `[ … ]` 块与 `(\sqrt{…})`，公式从不渲染。共享扫描器现在识别这些裸形态：内容须携带已知 TeX 命令（`\int`、`\frac`……）且方括号独占行首/行尾；JSON 数组、`[INFO]` 日志、正则 `(\d+)` 保持原样。GPUI 壳里 TeX 显式长度（`\\[6pt]`、`\kern`）的 pt→px 换算也已对齐旧壳。
- **Markdown 阅读器铺满阅读列（GPUI 壳）** — 段落内的软换行（README 手工折行的正文）此前渲染成硬换行，右侧留出一大片参差空白。现按 CommonMark 合并为空格，中日韩相邻行直接相连不插空格。
- **Markdown 图片真正能加载（GPUI 壳）** — 文档 tab 现在把相对图片路径按文档所在目录解析、绝对路径直接读盘、`http(s)` 图源经后台 ureq 客户端拉取（gpui 默认装的是空客户端），README 的 logo、shields 徽章（含 SVG）与截图终于都能显示。本地和网络的 GIF / 动画 WebP 会先压成单帧 PNG：gpui 在多帧图的帧下标被静态图复用时会直接 panic。
- **Markdown 里的原生 HTML 按 GitHub 语义渲染（GPUI 壳）** — README 常用的 HTML 写法现在与 GitHub 渲染一致：`<p>` / `<div>` / 标题上的 `align="center"` 让整块居中；同一段落里连续的 `<img>` 徽章在同一行居中横排（此前一枚一行竖着摞）；行内 `<br/>` 按文档顺序断行（此前会被提到所跟文本之前）；`<a><img/></a>` 链接徽章不再整个丢失——图片正常显示且带链接。
- **Codex `notify` 不再自我包装成起不来的配置** — 另一个 notify 包装器（codex-computer-use）重新注册时若认不出 Nebula 的 helper，会把整个旧数组序列化进自己的 `--previous-notify` 参数；Nebula 再包一层，转义反斜杠每轮翻倍，最终把 `config.toml` 撑到 130 MB，Codex 直接起不来。现在只要 helper 标记出现在**任何位置**（含 JSON 字符串内部）就算已接线，Nebula 只自愈自己的路径、绝不再包。序列化后超过 8 KB 的 `notify` 一律拒写，兜住其他形态的膨胀；`nebula setup-ai --remove` 会持久化 `ai_hooks=0`，重启后也不再自动装回。（#38）
- **Tab 右键菜单阴影不再随标签数变厚（GPUI 壳）** — 组件库的右键菜单扩展用固定元素 id 存状态，于是每个标签行都解析到同一份状态、把同一个已打开的菜单重复画在同一锚点上。菜单面板不透明，阴影不是：8 个标签就叠 8 层投影。现在 Tab 菜单与文件树菜单一样，由 workspace 根只画一次。
- **窗口缩放后终端光标不再漂移** — conhost 在 resize 后会以非确定的方式塌缩屏幕缓冲区且零重绘，光标可能停在离 shell 认知好几行的位置。Nebula 现在在每次 resize 后通过 AttachConsole 探针对账真实光标位置并重新对齐网格。
- **默认 Shell 会加载用户 PowerShell 配置文件** — 默认启动此前跳过了 `$PROFILE`，其中定义的提示符、别名与 PSReadLine 设置从未生效。（#30）
- **先缩小再放大后 reflow 不再丢内容** — 窗口变窄再变宽不会丢掉折行内容，窗口也有了真正的最小尺寸。
- **光标焦点与闪烁，以及启动期渲染门控冻结** — 光标状态机正确跟随焦点，看门狗会释放可能让窗口可见却不重绘的启动门控。（#21）
- **新界面里 Esc 能送到 Claude Code** — win32-input 编码器把控制键的 `uChar` 硬填成 0，而 OpenConsole 会丢弃这种事件，读字节流的 CLI 因此收不到 Esc。
- **关闭窗口确认会把忙碌进程算进去** — 构建或 AI CLI 正在运行时关闭窗口，会指名是哪个程序而不是直接关掉。
- **通知贴到右下角。**
- **背景模糊按配置的不透明度合成。**
- **Shell 选择器品牌图标不再发虚** — 图标按整数物理像素预缩放，不再由 GPU 拉伸。
- **“宽松”宽度模式下内置字形填满单元格。**
- **标签启动身份与整行命中区** — 恢复出的标签保留它启动时的程序，整行都可点击而不只是标签文字。

#### 改进

- **文件/Git 侧栏刷新不再阻塞渲染** — 目录遍历与 Git 状态子进程改为在工作线程中生成快照，旧内容在刷新期间仍可正常使用。完成后的快照会整体替换；根目录已变化的过期结果会被丢弃，正在显示的搜索结果也不会被覆盖。
- **GPUI 壳 Tab 折叠箭头与文件树菜单** — TABS 折叠控件改用壳自带的线性 Chevron，不再用 Nerd Font 字形。文件树右键菜单不再叠上抽屉阴影，观感与 Tab 菜单一致。
- **字体选择器用候选字体自己的字形预览** — 每个字体族在确认前就以自己的字面呈现。

## 1.0.0 - 2026-08-10

### English

#### Updated

- **Updated network settings** — the page now has three clear choices: No proxy, Follow system, and Use proxy. The network test is at the top of the page, and changing the choice or address takes effect immediately without restarting Nebula.
- **Updated proxy routing** — Follow system reads the operating system proxy only; terminal variables such as `ALL_PROXY`, `HTTP_PROXY`, and `HTTPS_PROXY` no longer change SSH or SFTP routes. The old per-host proxy field is removed from `ssh_profiles.json`, while OpenSSH `ProxyJump` remains supported.

#### Fixed

- **Fixed inline formulas split by terminal wrapping** — a formula such as `$e^{i\\pi}+1=0$` still renders when the terminal wraps it onto the next screen row, while a real line break still ends the inline formula.
- **Fixed the network page showing an obsolete direct-host row** — all three modes now avoid displaying the unused bypass-host input.

#### Improved

- **Improved settings color feedback** — selected and hovered controls now use one softly tinted version of the active theme color in both light and dark themes, avoiding abrupt green-to-blue transitions.
- **Improved saved-host rows** — host cards use the same pale theme-tinted surface as the selected navigation item, so settings sections read as one consistent interface.

#### Added

- **Encrypted backup and restore** — Settings can export selected Nebula-owned data into an AES-256-GCM archive protected by an Argon2id-derived passphrase, then authenticate and restore it with path-traversal and symlink-parent checks. Appearance, configuration, sanitized SSH profiles, sync, assistant data, sessions, directory and command history, and imported fonts can be selected independently.
- **A dedicated image viewer tab** — double-clicking PNG, JPEG, WebP, or BMP files in the file tree opens an independent image tab that scales the decoded image to the content area. Markdown images reuse the same decoder and renderer instead of maintaining a second image path.
- **A dedicated SSH settings page** — the sidebar's ordered SSH hosts now have a two-line card view with connect, edit, hide, add-host, and immediate `~/.ssh/config` import actions under Settings → SSH. The global network mode and proxy address live on their own Network page; the existing sidebar remains a fast connection entry point.
- **Shared overlay scrollbars** — Markdown, tab lists, and SSH hosts now use the same unobtrusive scrollbar: a 3 px thumb appears only for overflowing hovered content, with a forgiving 12 px pointer target plus drag and track-click navigation.
- **A unified Files/Git drawer header** — Files and Git are two centered slots in one segmented control. The file tools row keeps the current root on one line and provides follow-current-terminal (`Alt+R`), new-terminal-here (`Alt+T`), and reveal-in-file-manager (`Alt+O`) actions with matching hover tips.
- **Input latency probes** — launching with `NEBULA_INPUT_LATENCY=1` logs per-segment timings (key event → PTY write, PTY wakeup → frame, key → frame) through the debug log, turning "typing feels slow" into a number that names the slow segment. Disabled probes cost one initialized-`OnceLock` read.
- **SSH connections can go through a jump host or the system proxy** — `ProxyJump` from `~/.ssh/config` remains supported, and SSH/SFTP connections use the shared global network setting. The system mode reads the Windows system proxy instead of terminal environment variables; multi-hop chains are rejected with an explanatory error.
- **The font picker lists installed system fonts** — the font selector merges Windows system font families with imported ones: monospaced families (as reported by DirectWrite, not guessed from glyph widths) are shown by default, the full list is one click away, and a real search box — caret, selection, and clipboard shortcuts included — filters by display name. Enumeration is lazy and stays off the startup path. Applying a font is transactional: validated first, rolled back on failure; proportional families are marked, and a startup fallback shows a notice. (Thanks to @Sakyvo.)
- **A compact appearance preset** — Settings → Appearance gains an interface density choice: Standard keeps the current look, while Compact trims padding, steps every corner radius one rung down the existing ladder, and forgoes decorative glows across the title bar, sidebar, settings, command palette, file drawer, and dialogs. No new visual values are introduced — compact takes the next smaller step of the existing spacing and radius ladders, expressed as relations (`radius::overlay(density)`, `control::row(density)`) rather than a parallel constant table. (Thanks to @Sakyvo.)

#### Fixed

- **Codex can distinguish Shift+Enter from Enter on Windows** — Nebula now enables ConPTY's Win32 input mode when creating a pseudo console, tracks the application's DECSET 9001 request, and emits the Win32 key records expected by console applications. Codex can therefore insert a newline with Shift+Enter instead of receiving an ordinary Enter submission.
- **Esc reaches Claude Code and other byte-stream readers under Win32 input mode** — the Win32 key records emitted for control keys carried `UnicodeChar=0`, while a real keyboard reports Esc=27, Enter=13, Tab=9 and Backspace=8; the bundled OpenConsole drops an Esc record without its character, so programs that consume the translated byte stream (node/Ink, hence Claude Code) never saw Esc at all, while VK-based readers (Codex) were unaffected. Control keys now carry their true `KEY_EVENT_RECORD` character (the OS text with modifiers applied when available, e.g. Ctrl+Enter→LF), and `scripts/win32_input_matrix.ps1` replays the key matrix against a recorded baseline to keep it that way. Root-cause walkthrough in `docs/hard_lessons.md`.
- **ConPTY sessions receive window focus reports** — focus in/out (`CSI I`/`CSI O`) was only sent when an application subscribed via DECSET 1004, so ConPTY could not synthesize the `FOCUS_EVENT_RECORD`s Win32 console programs read. Following the ConPTY keyboard spec, focus reports are now also sent whenever Win32 input mode is active; the host consumes them itself and still forwards the VT form only to 1004 subscribers, verified for both zero leakage and correct delivery.
- **Held modifiers no longer dangle across Alt+Tab** — switching windows mid-chord delivers the modifier's real key-up to the newly focused window, so any protocol stream that had reported the key-down (Win32 records or extended keyboard events) left the application believing the modifier was held forever; worst case, the first plain keystroke after returning was read as a Ctrl-chord and could kill a running task. Nebula now synthesizes protocol-correct key-ups for every held modifier at the moment focus is lost.
- **Live window drags no longer flood ConPTY with resizes** — every queued intermediate size used to reach `ResizePseudoConsole`, and the console host performs a full viewport reflow per call. The PTY event loop now applies only the newest size per channel drain: intermediate sizes are superseded, the final size always lands, and the slower the host reflows the harder the coalescing works.
- **Nebula starts even when the in-box ConPTY rejects Win32 input mode** — `CreatePseudoConsole` was called unconditionally with the Win32-input flag and a failure hit a process-killing assert. The call now retries without the flag and returns a real error instead of dying; a flagless host never requests DECSET 9001, so the input stack self-gates down to legacy VT end to end.
- **A crashed console host no longer leaves a zombie tab** — when the PTY transport died without the shell exiting (host crash, pipe or poller failure), the I/O thread quit silently and the tab kept accepting input into the void. The failure now surfaces its reason on the message bar, lands in the debug log, and runs the normal session teardown.
- **Occasional stalls while typing Chinese in PowerShell** — the renderer pushed the IME caret rectangle to the input method every frame, cursor blink and output scrolling included, and on Windows each push is a chain of synchronous cross-process IMM32 calls into the input-method host; whenever that host was busy, the render thread waited on it. The rectangle is now deduplicated and only pushed when it actually changes, and the cache is invalidated on focus changes, IME enabling, and IME re-association so the first composition after returning never lands at a stale position.
- **Missing AI hook warnings no longer repeat every frame** — the notice is emitted only when hook availability changes into the missing state, preventing an unavailable optional hook from producing an unbounded warning loop.
- **Installer version metadata matches the application** — the Inno Setup fallback version and numeric file version now match Nebula 0.9.0; release builds continue to inject the package version automatically.
- **A specified private key no longer triggers the system passphrase dialog** — the russh dependency had dropped its default `rsa` feature while switching to the ring backend, so every RSA private key — including the classic PKCS#1 `.pem` downloaded from cloud consoles — failed to parse locally; the failure was misclassified as "the key has a passphrase", popped the Windows credential dialog, and finally reported "the server rejected the key" although the server never saw it. The `rsa` feature is restored, a parse failure is reported as the local problem it is (only genuinely encrypted keys enter the passphrase flow), and the footer connection test never prompts — it reports "key is passphrase-protected" instead, honouring its no-interaction contract.
- **The terminal card's corners no longer show a pale fringe** — the rounded card and the shell's concave corner patches were two independently anti-aliased arcs blended in sequence, which mathematically leaks a sliver of the clear color along the arc (and the desktop behind the window once transparency is on). The corner patches now render underneath the card inside the backdrop pass, making the card's own arc the only visible seam, and the clear fallback uses the composited shell tone shared with the chrome strips.

#### Improved

- **The launcher palette now follows the grouped Shell/SSH design** — the three filters are reduced to All, SSH, and Shell; quiet chips remain text-only until hover or selection, while the selected state gets a restrained pill and hairline ring. Chip geometry uses real UI-font metrics so multi-column labels and double-digit counts stay inside the pill. Recommended shells, all shells, and SSH hosts use smaller section captions, full-width hairlines, equal-height rows, 28 px neutral icon tiles, stable panel height, a softer outer radius, and shared search/filter/list geometry. Opening it also dims the surrounding workspace so the active surface is unambiguous.
- **Settings navigation is compact, icon-led, and quieter** — the rail now matches the 196 px reference shell with 32 px rows, 2 px gaps, dedicated vector icons, wider internal label spacing, and a neutral low-contrast selected state. The backup surface has also been reorganized around an automatic-backup summary, an export/restore segmented action, and a grouped manifest with descriptions and sizes; its sidebar entry remains hidden until restore preview, conflict handling, and rollback are ready.
- **The Windows installer can register Nebula as a command** — "Add Nebula Terminal to the user PATH" is selected by default, `nebula.exe` is also registered through Windows App Paths for Win+R, and uninstall removes only the PATH entry that the installer added. Existing Explorer directory and directory-background context-menu registrations remain included in the installer.
- **File-tree status is quieter and stable** — directories use neutral theme colors, ignored paths detected through batched `git check-ignore` are dimmed without changing sorting or filtering, and hovering a row no longer shifts its contents.
- **Saved hosts in Settings → SSH show their OS icon** — each row now draws the same per-host icon as the sidebar (real ink width measured, then optically scaled to one target size), replacing the earlier neutral status ring; `auto` and unrecognized ids fall back to the generic terminal shape. The icon says which machine this is — it does not invent an online state.
- **Overlay panels draw from one component set** — the command palette, the Ctrl+K launcher, the Ctrl+Shift+O session picker, and combobox dropdowns now share one `overlay_list` module for option rows, icon tiles, identity chips, footer hints, and the query caret, and the SSH settings row actions share one outline-button widget. Selection and hover treatments are now identical everywhere; the migration also removed a hidden asymmetry where selected pills were 2 px taller than hover pills.
- **The Network page shows only what the selected mode needs** — the page keeps the mode selector, a manual proxy address when needed, and the network test. Obsolete local proxy scans, per-host overrides, and direct-host input are no longer presented; saved SSH hosts use the global network setting while OpenSSH `ProxyJump` remains a backend capability.
- **One selection tint everywhere** — the settings navigation, the sidebar's active tab, and the Network page's choice rows now share the design prototype's accent-soft selection wash (≈ rgb(52,71,99) composited on the dark theme); light themes stay neutral automatically because the token derives from each theme's accent.
- **The key-bindings page gains groups, search, and clash warnings** — actions are grouped under Global / Tabs / Panes / Side panels / Terminal with quiet section headers only (no frames), a search box filters actions and keys as you type and folds empty groups away, duplicate bindings paint both keycaps in the danger tint plus a warning naming which action stops firing, keycaps follow the prototype's tiering (surface base, thick bottom lip, dim ink lifted on hover), and hovering a row reveals the Rebind affordance.

### 简体中文

#### 更新

- **更新网络设置** — 网络页现在只保留三个直观选项：“不使用代理”“跟随系统”“使用代理”。“测试网络”放在页面最上方，切换选项或修改地址会立即生效，不需要重启 Nebula。
- **更新代理读取方式** — “跟随系统”只读取操作系统代理，不再受 `ALL_PROXY`、`HTTP_PROXY`、`HTTPS_PROXY` 等终端环境变量影响。`ssh_profiles.json` 中旧的主机代理字段已移除，但 OpenSSH 的 `ProxyJump` 仍然支持。

#### 修复

- **修复行内公式被终端换行拆开后不显示** — `$e^{i\\pi}+1=0$` 即使跨到下一屏幕行也会正常渲染；真正的换行仍会结束行内公式。
- **修复网络页残留“直连目标主机”输入行** — 三种模式都不再显示这条已经不用的设置。

#### 改进

- **改进设置页的颜色反馈** — 选中和悬停使用当前主题的同一套主题色，浅色与深色模式都保持柔和、干净的过渡，不再出现绿色跳成蓝色的突兀变化。
- **改进设置页主机行** — 已保存主机使用淡色主题底，和导航选中状态保持一致，减少不同区域之间的颜色跳变。

#### 新增

- **加密备份与恢复** — 设置页可将选中的 Nebula 数据导出为 AES-256-GCM 加密归档，密钥由 Argon2id 从口令派生；恢复前会完整认证，并防止路径穿越和符号链接父目录写入。外观、配置、已脱敏的 SSH 配置、同步、助手数据、会话、目录与命令历史以及导入字体均可独立选择。
- **独立图片查看器标签页** — 在文件树中双击 PNG、JPEG、WebP 或 BMP 会打开独立图片标签页，并按内容区域等比适配。Markdown 图片复用同一套解码与渲染路径，不再维护重复实现。
- **独立 SSH 设置页** — 侧栏同源、保持原顺序的 SSH 主机现在以双行卡片呈现，并提供连接、编辑、隐藏、添加主机和立即导入 `~/.ssh/config`；全局网络模式和代理地址集中在“设置 → 网络”。侧栏仍保留为快速连接入口。
- **共享 OverlayScrollbar** — Markdown、标签列表和 SSH 主机列表统一使用克制的浮层滚动条：内容溢出且鼠标进入时才显示 3px thumb，实际命中区为 12px，并支持拖动和点击轨道跳转。
- **文件/Git 一体化抽屉头部** — 文件与 Git 成为同一分段控件内居中的两个槽位；文件工具行单行显示当前根目录，并提供跟随当前终端（`Alt+R`）、在此新建终端（`Alt+T`）和在资源管理器中打开（`Alt+O`），hover 提示与快捷键保持一致。
- **输入延迟打点** — 以 `NEBULA_INPUT_LATENCY=1` 启动后，调试日志会记录分段耗时（按键事件→PTY 写入、PTY 唤醒→帧、按键→帧），把“打字感觉慢”变成能指出慢在哪一段的数字。探针关闭时的开销仅为一次已初始化 `OnceLock` 读取。
- **SSH 可经跳板机或系统代理连接** — `~/.ssh/config` 的 `ProxyJump` 仍然支持，SSH/SFTP 连接统一使用网络页的全局设置；“跟随系统”读取 Windows 系统代理，不读取终端环境变量。多级跳板链会得到明确报错。
- **字体选择器列出系统已安装字体** — 字体选择器把 Windows 系统字体族与导入字体合并去重：默认只显示等宽家族（由 DirectWrite 权威判定，不用字形宽度启发式），一键展开全部；弹层顶部是正经搜索框（光标、选区、剪贴板快捷键俱全），按显示名过滤。枚举惰性执行，不进启动路径。应用字体是事务性的：先验证再持久化，失败回滚到当前字体；非等宽家族有标记，启动回退时也会给出提示。（感谢 @Sakyvo。）
- **紧凑外观预设** — 设置 → 外观新增界面密度选项：标准保持现状；紧凑减少留白、把所有圆角在既有阶梯上整体下移一档，并去除顶栏、侧栏、设置、命令面板、文件抽屉与对话框的装饰性光晕。不引入任何新的视觉数值——紧凑取的是既有间距与圆角阶梯的更小一档，以关系函数（`radius::overlay(density)`、`control::row(density)` 等）表达，而非平行常量表。（感谢 @Sakyvo。）

#### 修复

- **Windows 下 Codex 现在能区分 Shift+Enter 与 Enter** — Nebula 创建伪控制台时启用 ConPTY Win32 输入模式，跟踪应用发出的 DECSET 9001 请求，并发送 Windows 控制台程序所需的 Win32 按键记录。因此 Codex 中 Shift+Enter 会插入换行，不再被当作普通 Enter 提交。
- **Win32 输入模式下 Esc 能到达 Claude Code 等字节流读取方** — 控制键的 Win32 按键记录此前带着 `UnicodeChar=0`，而真实键盘上 Esc=27、Enter=13、Tab=9、Backspace=8；随附的 OpenConsole 会丢弃不带字符的 Esc 记录，导致按翻译后字节流消费输入的程序（node/Ink，即 Claude Code）完全收不到 Esc，按虚拟键码识别的程序（Codex）则不受影响。现在控制键携带真实 `KEY_EVENT_RECORD` 字符值（可用时取操作系统带修饰的文本，如 Ctrl+Enter→LF），并新增 `scripts/win32_input_matrix.ps1` 按基线回放键位矩阵防止回归。完整根因见 `docs/hard_lessons.md`。
- **ConPTY 会话现在能收到窗口焦点报告** — 焦点进出（`CSI I`/`CSI O`）此前只在应用通过 DECSET 1004 订阅时发送，ConPTY 因此无法合成 Windows 控制台程序读取的 `FOCUS_EVENT_RECORD`。按 ConPTY 键盘规范，Win32 输入模式激活时也发送焦点报告；宿主自行消费并仅向 1004 订阅者透传 VT 形式，零泄漏与正确送达均已验证。
- **修饰键不再因 Alt+Tab 悬挂** — 按住修饰键切窗时，真实的 key-up 发给了新聚焦的窗口，导致所有上报过 key-down 的协议流（Win32 记录或扩展键盘事件）让应用永远认为修饰键仍被按住；最坏情况下，切回后按下的第一个普通键会被解读为 Ctrl 组合并可能误杀正在运行的任务。Nebula 现在在失焦瞬间为所有按住的修饰键合成符合协议的 key-up。
- **拖动窗口不再向 ConPTY 倾泻 resize** — 此前队列中每个中间尺寸都会到达 `ResizePseudoConsole`，而控制台宿主每次调用都做整个视口的 reflow。PTY 事件循环现在每轮排空只应用最新尺寸：中间尺寸被后来者取代、最终尺寸必达，且宿主 reflow 越慢合并力度越大。
- **内置 ConPTY 拒绝 Win32 输入模式时 Nebula 仍能启动** — `CreatePseudoConsole` 此前无条件携带 Win32 输入标志，失败即触发进程级 assert。现在会去掉标志重试并返回真实错误而非直接崩溃；未带标志创建的宿主不会请求 DECSET 9001，输入栈端到端自动降级到传统 VT。
- **控制台宿主崩溃不再留下僵尸标签页** — PTY 传输在 shell 未退出时死亡（宿主崩溃、管道或轮询器故障）此前会让 I/O 线程静默退出，标签页继续把输入吞进黑洞。现在故障原因会显示在消息栏、写入调试日志，并走正常的会话收尾流程。
- **PowerShell 中文输入偶发卡顿** — 渲染层此前每帧都把 IME 光标矩形推给输入法（光标闪烁、输出滚动都算帧），而 Windows 上每次推送是一串同步跨进程的 IMM32 调用，直达输入法宿主进程；宿主一忙，渲染线程就跟着等。现在推送前做值去重，矩形没变就不再打扰输入法；焦点切换、输入法启用与重新关联时作废缓存强制重推，回焦后的第一次组词不会落在陈旧位置。
- **AI hook 缺失警告不再逐帧重复** — 只有 hook 可用性切换到“缺失”状态时才提示一次，避免可选 hook 不存在时产生无上限的警告循环。
- **安装器版本信息与应用一致** — Inno Setup 的兜底版本和数字文件版本改为 Nebula 0.9.0；正式构建仍会自动注入包版本。
- **终端卡四角不再泛白边** — 圆角卡片与壳层凹角补片是两条各自抗锯齿的弧按先后顺序混合，弧线上必然漏出一丝清屏色（开启透明度后直接漏出窗口后面的桌面）。凹角补片改为在 backdrop 里画在卡片**之下**，卡片自己的圆弧成为唯一可见接缝；清屏兜底色也换成与 chrome 条带同源的壳层合成色。
- **指定私钥不再触发系统口令弹窗** — russh 依赖在切换 ring 后端时把默认的 `rsa` feature 一并关掉了，导致所有 RSA 私钥（包括云厂商控制台下载的经典 PKCS#1 `.pem`）本地解析失败；这个失败被误判成「密钥有口令」，弹出 Windows 凭据对话框，最终还报成「服务器拒绝了指定的私钥」——其实服务器根本没见过这把钥匙。现在补回 `rsa` feature，解析失败按本地问题如实报错（只有真正加密的密钥才进入口令流程），页脚的「测试连接」也绝不弹框——改为报告「私钥受口令保护」，兑现无人值守承诺。

#### 改进

- **启动器面板改为 Shell / SSH 分组设计** — 筛选项收敛为“全部、SSH、Shell”；未选中 chip 保持纯文字，悬停或选中才出现克制的胶囊底，选中态带很弱的发丝描边。chip 宽度按 UI 字体真实度量计算，双列文字和两位数计数都不会越出圆角底。推荐 Shell、所有 Shell 与 SSH 主机使用更小的分组标题、贯穿内容宽度的细分隔线、等高条目、28px 中性图标底块、更柔和的面板圆角和固定高度；搜索、筛选、列表继续共用同一套几何。打开面板时同时压暗周围工作区，当前操作层级更明确。
- **设置导航更紧凑、图标化且更安静** — 左侧栏对齐 196px 原型，使用 32px 条目、2px 间隔、独立矢量图标、更宽松的内部文字间距，以及低对比度的中性选中态。备份页也重排为自动备份摘要、导出/恢复分段操作和带描述/大小的分组清单；在恢复预览、冲突策略与回滚流程完成前，左侧入口暂时隐藏。
- **Windows 安装器可以把 Nebula 注册为命令** — “将 Nebula Terminal 添加到当前用户 PATH”默认勾选，同时通过 Windows App Paths 注册 `nebula.exe`，因此 Win+R 可以直接启动；卸载时只移除安装器自己加入的 PATH 条目。资源管理器目录及目录背景的右键菜单注册仍随安装包提供。
- **文件树状态更安静且不抖动** — 目录使用主题中性灰，批量 `git check-ignore` 识别出的忽略项只降低显示强度、不参与排序或过滤，鼠标悬浮也不再移动行内容。
- **设置 → SSH 的已保存主机显示各自的系统图标** — 每行左缘画与侧栏同源的 per-host 图标（按真实墨迹宽度光学缩放到统一尺寸），替代此前的中性状态环；`auto` 与未识别的 id 回落通用终端形状。图标只回答“这是哪台机器”，不发明在线状态。
- **浮层面板共用一套组件** — 命令面板、Ctrl+K 启动器、Ctrl+Shift+O 会话快跳与下拉框的选项行、图标底块、身份 chip、页脚提示和查询光标统一收进 `overlay_list` 组件，SSH 设置页的行内动作也共用一个 outline 按钮组件。各处的选中/悬停形态从此完全一致——迁移顺带消除了一个隐藏不对称（选中药丸此前比悬停药丸高 2px）。
- **网络页按所选模式显示内容** — 页面保留模式选择、需要时的代理地址和网络测试；旧的本机代理扫描、每主机覆盖和“直连目标主机”输入不再显示。已保存主机统一使用网络页的全局设置，OpenSSH `ProxyJump` 仍由后端支持。
- **选中色全局统一为一个 token** — 设置导航、侧栏活动标签与网络页单选行共用原型的 accent-soft 选中底（深色主题合成后 ≈ rgb(52,71,99)）；浅色主题的这个 token 本身就是中性灰，无需另设分支。
- **按键映射页新增分组、搜索与冲突提示** — 动作按 全局 / 标签页 / 窗格 / 侧栏面板 / 终端 分组，只用段标题与间距分隔（无框保持干净）；搜索框即输入即过滤动作名与按键，被滤空的组连标题一起收起；重复绑定会把两行键帽标成 danger 色，并配一条写明「谁不生效」的警告；键帽按原型分级（surface 底、厚底边、弱墨 hover 提亮）；悬停行浮现「改键」入口。

## 0.9.0 - 2026-08-02

### English

#### Added

- **Idle tabs show their shell** — a quiet tab row (no badge, not hovered) shows its shell as a small dim tag at the right edge: `pwsh`, `cmd`, `bash`, `ubuntu` (WSL distributions by name), and `ssh` for SSH tabs. Any badge (spinner, dot, attention…) outranks it, and the tag steps aside when a long name reaches the right edge.
- **Section headers count what is in them** — the sidebar's TABS and SSH HOSTS headers carry a small count chip, and the disclosure chevron moved to the front of the title so several sections line their chevrons into one column. The count stays visible while a section is collapsed: it is the only information left there, and "42 hosts" versus "3 hosts" is what decides whether you scroll or search.
- **WSL distributions in the folder picker** — "Browse folder" dialogs now pin every registered WSL distribution (`\\wsl.localhost\<distro>`) to the top of their sidebar, so picking a Linux directory no longer depends on the system's "Linux" navigation node being present. (#12)
- **Drag to resize the panels** — Settings → Interaction gains "Drag to resize panel widths". With it on, the sidebar's right edge and the file/git drawer's left edge become drag handles (the pointer turns into a resize cursor over the ±4 px grip), and dragging either panel all the way to its window edge closes it rather than stopping at a minimum width. Off by default, and turning it on asks for confirmation first, because a width drag reflows the terminal live. The drag itself is double-throttled — the panel edge tracks the pointer every frame, but the grid is only re-laid when the width has crossed a whole cell and at most once every 80 ms, so a fast drag cannot turn into a reflow storm. The SSH HOSTS divider is always draggable regardless of the switch — it only redistributes height inside the sidebar and never touches the grid, and the height you drag it to is honoured even when you have fewer hosts than fit. All three sizes persist.
- **Restore last tabs on launch is now a setting** — Settings → Advanced → Sessions gains "Restore last tabs on launch (also after a crash)", on by default. Turning it off always starts clean; the snapshot keeps being written either way, so workspace export and crash diagnostics still work.
- **Window background blur (Windows 11)** — Settings → Appearance gains "Background blur". With it on, whatever is behind the window is blurred through the terminal background (Acrylic), and the window-opacity slider becomes the strength of the tint laid over that blur, so one control still governs "how much shows through". Mica was tried and dropped: it samples the desktop wallpaper rather than the actual window behind, which reads as a flat colour wash instead of a blur. Note that a translucent background forces text anti-aliasing from subpixel to grayscale — that is a system-level constraint of transparent windows, not a rendering regression.
- **The command palette is grouped** — rows now sit under quiet section headers with a hairline rule running to the panel edge: Working directory, Tabs, Jump, View, Workspace, Appearance, Settings, and the shell/profile list. The **Working directory** group carries the focused pane's path on the header itself — written once instead of repeated on every row — and holds "Copy path" and "Reveal in file manager"; "New tab" joins it only when a new tab would actually open there (a configured startup directory takes precedence, and then the row stays under Tabs rather than sitting under a heading that lies). Toggle commands ("Show tab sidebar", "Drag to resize panels") carry a check mark for their current state, so a switch that is already on reads differently from an action that would turn it on. Grouping is applied after ranking, so a group's internal order is still most-recently-used first (or best fuzzy match while typing), and the headers track the scrolled window rather than the top of the list.
- **SSH connection progress** — connecting to a saved host now shows the four real stages (resolve, TCP, authenticate, open session) instead of a blank pane. The stages are call sites in Nebula's own SSH implementation rather than guesses parsed from a client's output, so the progress is truthful. The page waits 350 ms before appearing: connections that finish faster than that never flash a progress screen, and hovering a host in the sidebar shows the state inline instead of taking over the pane.

#### Fixed

- **A crash is now told apart from a clean exit** — the session snapshot records whether the process reached its teardown. After an unclean exit (crash, force-kill, power loss) the restored window says so in a transient success toast instead of restoring silently; and when the crash-loop breaker trips after three failed launches, the offending session is moved to `session.crashed.json` instead of being overwritten by the next autosave a second later — previously the only evidence of a restore-crash loop destroyed itself.
- **Recovery notices use the right layer** — a completed recovery is a short success toast, while a crash-loop breaker notice remains in the message bar with the quarantined session path available for follow-up.
- **The message-bar close button stays visible with CJK text** — wide characters are measured in terminal columns and the close control is drawn as a reusable UI widget, so long multilingual notices no longer push the button off-screen; its plate and hover state make the control visibly clickable.
- **Sharp text and icons in the SSH host editor** — the identity strip's name, the avatar shape and the icon list previously scaled up bitmaps rasterized at the terminal font size, visibly blurry next to the design; they now re-rasterize at their true size. Caret placement in the enlarged name field follows the true glyph advance, so clicking the tenth character no longer lands the caret a column off.
- **The icon picker no longer shows form text through its panel** — overlay backgrounds were submitted in the same batch as the form's fills, which all paint beneath text; overlays (the icon list, the test-status tooltip) now paint after the form's text, so nothing bleeds through.
- **Test-connection failures show the whole reason** — the status line used to flatten the error into one truncated line with the full text hidden behind a hover tooltip. Failures now wrap up to four lines right in the dialog; the tooltip remains only for over-long tails.
- **Spinner rings render as smooth rings** — the beaded look came from translucent dots doubling their alpha wherever they overlap, and the active tab's ring composited against the sidebar background instead of the light pill it actually sits on, which read as a dark circle. Ring colors now pre-compose against the row's real background.
- **The "needs your answer" badge shows up for codex** — codex's notify pipe only reports "turn complete", so interactive question prompts could only ever show the unread dot. On turn completion Nebula now checks the visible tail of the screen for prompt markers ("enter to submit", "(y/N)"…) and upgrades the badge to the attention marker.

#### Improved

- **The icon picker's search box is a real input field** — click to place the caret, drag to select, Shift+arrows / Home / End, Ctrl+A/C/V, with the same caret-blink rhythm as every other field; the hint still shows while it is empty.
- **New SSH hosts default to password authentication** — "Auto" needs a configured key to succeed, which made the old default a guaranteed first failure for most people. Existing hosts keep whatever they saved.
- **The raised-hand badge is withdrawn for now** — even with wider fingers and tighter gaps the shape did not read as a hand at badge size. "Needs your answer" is an amber dot until the icon is redrawn; it still outranks the blue unread dot, and the two are told apart by colour rather than by shape.
- **Sidebar rows breathe wider** — the row inset narrowed from 8 px to 4 px, giving the width to names, badges and shell tags; the sidebar's own width is unchanged.
- **Every text field shares one caret** — caret position, selection, click-to-place and the blink rhythm moved out of the individual dialogs and into the input component itself. Previously each field carried its own copy, which is why the SSH editor's enlarged name field and the icon search box each drifted from the others in small ways; they now behave identically, and new fields inherit the behaviour instead of re-implementing it.

### 简体中文

#### 新增

- **静默标签页显示 shell 类型** — 没有任何徽章、未悬浮的标签行，右侧以最淡的小字显示该标签的 shell 短标：`pwsh`、`cmd`、`bash`、`ubuntu`（WSL 按发行版名），SSH 标签显示 `ssh`。任何徽章（转圈、圆点、「等你批准」…）都比它优先；名字长到顶着右缘时短标自动让位。
- **分组标题显示数量** — 侧栏的 TABS 与 SSH HOSTS 标题带一颗数量 chip，折叠箭头移到标题前面，多个分组的箭头因此对齐成一条竖线。折叠之后数量仍然常驻：那时它是这一段仅剩的信息量，而「42 台」和「3 台」直接决定人是滚动找还是直接搜。
- **文件夹选择器可直达 WSL** — 「浏览文件夹」对话框把每个已注册的 WSL 发行版（`\\wsl.localhost\<发行版>`）钉进侧栏顶部，不再依赖系统资源管理器是否显示「Linux」节点。（#12）
- **侧栏可拖拽调节** — 设置→交互新增「拖拽调节侧栏宽度」。开启后左侧栏右缘与文件/Git 抽屉左缘成为拖拽把手（±4px 热区上光标变为调整宽度形态）；把左侧栏一路拖到最左、或把抽屉一路拖到最右，就直接收起该面板，而不是卡在最小宽度上。默认关闭，且开启前会先确认——宽度拖动会实时重排终端内容。拖动本身走双重节流：面板边缘每帧跟手，但网格只在宽度跨过一整个单元格时才重排，且最快 80ms 一次，快速拖动不会演变成 resize 风暴。SSH HOSTS 分界线不受该开关约束、始终可拖：它只在侧栏内部重新分配高度，碰不到终端网格；主机数量撑不满时，拖出来的高度也照样生效。三处尺寸都会保存。
- **启动恢复会话可开关** — 设置→高级→会话新增「启动时恢复上次的标签（异常退出后同样恢复）」，默认开启。关掉就永远干净启动；快照照写不误，工作区导出与崩溃诊断仍然可用。
- **窗口背景模糊（Windows 11）** — 设置→外观新增「背景模糊」。开启后窗口背后的内容透过终端底色被模糊（Acrylic），窗口不透明度滑杆随之变成盖在模糊层上的着色强度——「透出多少」仍然只由一个控件管。Mica 试过后放弃：它取的是桌面壁纸而不是窗口背后的真实内容，看起来是一层平涂色调而非模糊。另外，半透明背景会把文字抗锯齿从次像素降为灰度，这是透明窗口的系统级约束，不是渲染退化。
- **命令面板分组了** — 行归到安静的分组标题下，标题右侧一条发丝线拉到面板右缘：工作目录、标签页、跳转、视图、工作区、外观、设置，以及 shell / profile 列表。**工作目录**组把聚焦终端的路径挂在标题上——写一次，而不是每行重复一遍——组里是「复制路径」和「在资源管理器中显示」；「新建标签页」只在它确实会开在那个目录时才并入（配了启动目录时启动目录优先，那时这行留在标签页组，而不是挂在一个说谎的标题下）。开关类命令（「显示标签侧栏」「拖拽调节侧栏宽度」）带勾选态，已经开着的开关与「点了会开」的动作因此读起来不一样。分组是在排序**之后**做的稳定划分，组内仍然是最近用过的优先（打字时是模糊得分优先）；表头跟着滚动窗口走，而不是钉在列表开头。
- **SSH 连接进度** — 连接已保存的主机时不再是一片空白，而是显示四个真实阶段（解析、TCP、认证、建立会话）。这四个阶段是 Nebula 自己的 SSH 实现里的调用点，不是从某个客户端的输出里猜出来的，所以进度是可信的。连接页有 350ms 门槛：比这更快连上的连接不会闪一下进度屏；在侧栏悬浮某台主机时状态就地显示，不接管整个终端面板。

#### 修复

- **崩溃与正常退出现在分得清了** — 会话快照记录进程有没有走完收尾。上次是异常退出（崩溃、强杀、断电）时，恢复后会用自动消失的 success toast 明说，而不是悄悄恢复；连续三次启动失败触发断路器时，那份会话被挪到 `session.crashed.json` 而不是被一秒后的自动保存盖掉——此前「一恢复就崩」的唯一现场会自己销毁。
- **恢复提示分到正确的层** — 已完成的恢复成功提示走短暂的 success toast；断路器提示仍留在消息栏，并保留隔离会话路径供后续处理。
- **中文消息栏的关闭按钮始终可见** — 按终端显示列宽处理宽字符，关闭控件改为可复用 UI 组件自绘，中文长消息不会再把按钮挤出屏幕；常态底板与悬停反馈让它明显可点击。
- **SSH 主机编辑器的大字与图标不再发糊** — 身份条的名字、头像形状与图标列表此前是把按终端字号栅格化的位图硬放大，对着原型一眼可见的糊；现在按真实字号重新栅格化。放大后名字框的光标换算按真实字形步进，点第十个字不再偏一格。
- **图标选择器不再透出表单文字** — 浮层的底与表单同批提交时全部沉在文字之下；现在浮层（图标列表、测试状态提示）在表单文字之后单独提交，什么都透不上来。
- **「测试连接」失败显示完整原因** — 此前被压成单行截断，全文藏在悬浮层里；现在失败原因直接折行铺开（最多四行），只有超长的尾巴才收进悬浮层。
- **转圈指示器是平滑的圆环** — 珠链感来自半透明圆点在重叠处 alpha 翻倍；活动标签上的环还拿侧栏深底做合成，画在浅色药丸上就成了一圈黑。环的颜色现在按所在行的真实底色预合成。
- **codex 的「等你回答」徽章能亮了** — codex 的 notify 只报「回合完成」，交互式提问也只能落成未读圆点。现在回合结束时检查屏幕尾部的提问特征（"enter to submit"、"(y/N)"…），命中即把徽章升级为「等你批准」。

#### 改进

- **图标搜索框是一个正经输入框** — 点击定位光标、拖选、Shift+方向键 / Home / End、Ctrl+A/C/V，光标闪烁节律与其它输入框一致；空着时仍显示提示语。
- **新建 SSH 主机默认密码认证** — 「自动」要先配好私钥才走得通，拿它当默认等于让多数新手先撞一次失败。已保存的主机保持原样。
- **手掌徽章暂时下线** — 指再粗、缝再窄，徽章尺寸下还是读不成一只手。「等你批准」改用琥珀色圆点，等图标重画后再回来；它依然压过蓝色未读点，两者靠颜色而不是形状区分。
- **侧栏行更宽** — 行的左右内缩从 8px 收到 4px，宽度让给名字、徽章和 shell 短标；侧栏总宽不变。
- **所有输入框共用同一套光标** — 光标位置、选区、点击定位与闪烁节律从各个对话框里下沉到输入组件本身。此前每个输入框各存一份，SSH 编辑器放大后的名字框、图标搜索框于是各自在细节上跑偏；现在行为完全一致，新加的输入框直接继承，不必再实现一遍。

## 0.8.0 - 2026-07-29

### English

#### Added

- **Shell picker shortcut (Ctrl+K)** — opens the same shell/profile list the "+" chevron does, and closes it on a second press. The binding appears in Settings → Key bindings and can be rebound; by default it takes over the shell's `kill-line` (Ctrl+K → `\x0b`).
- **SSH connection testing** — the SSH host editor can now test its unsaved destination, password, authentication mode, and private keys before saving, with a 12-second timeout and inline connecting, success-time, or failure status.
- **Configurable quick-terminal shortcut** — Settings → Key bindings now exposes the global quick-terminal shortcut. Captured changes are applied immediately and remembered; if the operating system rejects a conflicting shortcut, Nebula keeps the previous working binding and shows the registration failure in the row.
- **Workspace export/import** — the command palette gains "Export workspace…" and "Open workspace…", and a tab's right-click menu gains "Export as workspace…". A workspace file (`.nebula-workspace.json`) records the tab list, each tab's full split layout (axis, ratio, per-pane working directory), tab names and colors, and each tab's launch identity: WSL/custom shells reopen with their shell, SSH tabs reconnect to their saved destination automatically. Files are portable across machines and platforms — a directory that does not exist on the importing machine falls back to the default one, and a shell program the machine lacks (e.g. `wsl.exe` on Linux) falls back to the default shell in the saved directory instead of dropping the tab.
- **Crash recovery now restores split layouts** — the continuously written session snapshot (1 Hz) uses the same schema as workspace files, so after a crash or force-kill Nebula reopens with every tab's split tree, ratios, per-pane directories and SSH/WSL launch identities — not just one pane per tab as before.
- **Grok is recognised as a running program** — a tab running `grok` or `grok-cli` shows the official xAI mark in its icon slot, the same way `claude` and `codex` already do. The light or dark mark is picked to match the chrome ink, and it is downsampled to the exact physical pixel size of the slot and optically centred on its ink, so it stays sharp at every DPI. (Thanks to @Sakyvo.)
- **Tab reveal motion is configurable** — Settings → Interaction gains a "Tab reveal" choice. `Slide` (default, unchanged behaviour) eases a tab into place when it becomes visible; `Instant` puts it there immediately. Drag-to-reorder keeps its spring in both modes. (Thanks to @Sakyvo.)

#### Fixed

- Nebula now always starts at its standard size — the configured `window.dimensions`, or the default 116×30 grid **priced at the config base font size**. Two regressions could previously blow the first window up to near-fullscreen: the launch replayed the saved window size from the session file (stale or wrong-unit values included), and the new font-size persistence fed the Ctrl+wheel zoom into the startup sizing formula, so 116 columns of an enlarged cell filled the screen. Startup now ignores both; a persisted zoom still renders after launch, it just shows fewer columns in the standard-sized window.
- Fixed the sidebar and other interface text zooming together with Ctrl+wheel, plus the hairline seams that appeared once the terminal font left its base size. Root cause was architectural: chrome shares the terminal's single font system, and several chrome paths (sidebar captions, tab/host labels, settings headings, the SSH editor, the message-queue entry) drew through the document-text path that follows the terminal zoom **by design**. All chrome typography now goes through a dedicated UI-anchored text path that rasterizes at the UI base size with its own baseline math, layout steps by the base font's actually-rasterized cell metrics, click targets read the same layout the pixels were drawn with, and the anchor state is correct from the very first frame of a restored session.
- Terminal font zoom is now clamped to a sane range (logical 4–64 px). Previously a stuck modifier key or trackpad burst could scroll the size past 180 px, where each wheel notch changes the size by under 1 % and zooming back out felt broken.
- Fixed the resize HUD ("80 × 24") drawing its label outside the centered box whenever the sidebar was open: the box was centered in window pixels while the text was centered on the terminal grid, whose origin carries the sidebar's asymmetric padding. Both now share one coordinate system, and the HUD no longer inflates with the terminal zoom it reports.
- Fixed the directory tree not following tab switches: an open SFTP panel no longer captures the drawer forever — the view routes by the focused pane (local tabs get the directory tree back, the SFTP connection stays warm), switching to a remote pane no longer blanks the tree, and WSL tabs launched as `wsl -d <distro>` now follow the shell's directory through `\\wsl$`.
- Fixed math rendering in WSL and remote SSH sessions: `$$ … $$` and `\[ … \]` display formulas printed by claude, codex, pi and similar tools running behind `wsl.exe` or `ssh.exe` now render natively — block detection no longer depends on spotting the AI CLI in the local process tree, which cannot see through WSL or SSH.
- Display blocks now accept physics-style implicit products such as `E = mc^2`; inline `$…$` keeps the stricter shape checks so shell text like `$foo^bar$` stays literal.
- The first rendered display formula in a pane now unlocks inline `$…$` rendering there, so remote AI sessions get inline math without local process detection.

#### Improved

- Reworked the SSH host editor into a compact content-sized dialog with consistent 32 px controls, helper text below the destination, a segmented authentication selector, deliberate label/control and section spacing, a lightweight private-key section, visibly blinking text carets, and clearly separated Test / Cancel / Save actions.
- Reworked the Shell / Profile picker into cards: content-sized height with a maximum ten-row viewport, a "Recommended" section carrying a taller hero card (name above, full program path below, Enter chip on the right) and an "All options" section, neutral initial selection, soft accent selection, a bordered default-shell badge, and a keyboard-hint footer. Paths keep their drive/root context and ellipsize at the tail. Hover and click hit-test against the layout's per-row rectangles, so section captions and the gaps between rows no longer highlight as if they were rows.
- Picker rows are no longer drawn as bordered cards. A row is transparent until you hover or select it, because the panel-to-row lightness difference already separates them — five ringed white rectangles in a column read as a form, not as a list. Selection uses a neutral wash rather than the accent: the accent budget is spent once per screen, on the current row.
- All option paths now start at one shared column, so they line up in a single vertical edge. Right-aligning them made every row's path *start* float with its own length (`cmd.exe` began nearly 300 px right of Nushell's), so scanning the list meant hunting left and right for each line.
- One keycap recipe everywhere — every place that shows a key combination (the picker's Ctrl+K badge, the command list's shortcut hints, Settings → Key bindings, confirm dialogs) draws the same chip: hairline ring, panel fill, chip radius. A combination is **one** chip carrying the whole string, matching the familiar Windows convention; the per-key split it replaces is a macOS form, where `⌘ ⇧ ⌥` are single-character glyphs that tile evenly — `Ctrl` `Shift` `Alt` do not.
- Chip backgrounds now mean "you can click this". The picker footer's ↑↓ / Enter / Esc hints are keyboard legends, not buttons, so they dropped their chips and separate the key from its description by ink weight instead.
- Text carets are visibly alive. The blink phase now starts from your last edit instead of running off the wall clock, so a caret is lit the instant a field takes focus (previously it had a 50 % chance of appearing up to half a second late, which read as "this field isn't focused"). The caret holds steady while you type and only breathes once you stop, and the cadence follows the system's `GetCaretBlinkTime`, including the accessibility setting that turns blinking off. The command palette was also missing from the fast-redraw list, so its caret froze once the open animation ended.
- The command palette's caret is a 1.5 px beam instead of a full-cell glyph, which lets the placeholder and your actual query start at the same x — typing the first character no longer shifts the line sideways.
- Confirm dialogs and the SSH host editor now cast a real drop shadow and share the app's corner radius. Both previously drew only a hairline and a fill, so a dialog that demands an answer floated lower than the command palette you can dismiss with Esc. The SSH editor's dim was also a hard-coded 67 % black that ignored the theme, veiling light themes more heavily than dark ones.
- Dropdown lists are fully opaque and cast a shadow instead of a glow. A glow spreads brightness outward without establishing height, which on light themes just grayed the area around the list.
- Light-theme overlays are white-based: the command palette, the SSH host editor and the settings surfaces no longer inherit a silver/slate fill from the theme family.
- The palette's right edge now lines up. The Ctrl+K badge, the hero card's Enter chip, the command list's shortcut chips and the footer's Esc hint previously measured from four different insets — the footer even measured from the panel instead of the card column — leaving a ragged right margin that drifted with font size.
- Aligned Settings with the new navigation-and-row system: equal-height hairline groups, consistent right-aligned controls, restrained section headings, theme previews, and editable keycaps share one layout and interaction model.

### 简体中文

#### 新增

- **Shell 选择器快捷键（Ctrl+K）** — 打开与 "+" 旁 chevron 相同的 shell/profile 列表，再按一次收起。该键位在“设置 → 按键映射”里列出、可改绑；默认占用了 shell 行编辑的 kill-line（Ctrl+K → `\x0b`）。
- **SSH 连接测试** — SSH 主机编辑器现在可以在保存前测试未保存的地址、密码、认证方式和私钥，带 12 秒超时，并在页脚显示连接中、成功耗时或失败状态。
- **快速终端快捷键可配置** — “设置 → 按键映射”新增快速终端全局快捷键行。捕获的新组合立即应用并持久化；若操作系统因冲突拒绝注册，Nebula 会保留原先可用的快捷键，并在该行显示注册失败。
- **工作区导出/导入** — 命令面板新增"导出工作区…"和"打开工作区…",标签页右键菜单新增"导出为工作区…"。工作区文件(`.nebula-workspace.json`)记录标签页列表、每个标签页的完整分屏布局(方向、比例、每个 pane 的工作目录)、标签名与颜色,以及每个标签页的启动身份:WSL/自定义 shell 按原 shell 重开,SSH 标签页自动重连保存的目标。文件跨机器、跨平台可移植——导入机器上不存在的目录回落默认目录;缺失的 shell 程序(如 Linux 上的 `wsl.exe`)回落为默认 shell 并保留目录,不会丢掉整个标签页。
- **崩溃恢复现在还原分屏布局** — 持续写入的会话快照(每秒)与工作区文件共用同一格式,崩溃或强杀后重开时,每个标签页的分屏树、比例、各 pane 目录以及 SSH/WSL 启动身份都会还原,不再是以前的"每个标签页只剩一个 pane"。
- **识别运行中的 Grok** — 跑 `grok` 或 `grok-cli` 的标签页会在图标位显示 xAI 官方标记,和现有的 `claude`、`codex` 一样。浅色/深色两版按 chrome 墨色自动选,并且是按图标槽的**物理像素尺寸**重采样、再按墨迹重心居中的,因此在任何 DPI 下都不发虚。(感谢 @Sakyvo。)
- **标签展开动效可配置** — 设置 → 交互新增"标签展开"选项。`滑动`(默认,与原行为一致)让标签页在变可见时缓动到位,`立即`则直接落位。两种模式下拖拽换序的弹簧手感都不变。(感谢 @Sakyvo。)

#### 修复

- Nebula 现在始终以标准尺寸启动——配置的 `window.dimensions`,或默认的 116×30 网格,且**按配置基准字号计算**。此前有两处回归会把首窗口撑到接近全屏:启动会重放会话文件里保存的窗口尺寸(包括过期或单位错误的值);新增的字号持久化又把 Ctrl+滚轮缩放喂进了启动尺寸公式,116 列放大后的 cell 本身就是一个全屏宽度。启动现在对两者都免疫;持久化的缩放字号启动后照常渲染,只是在标准尺寸的窗口里显示更少的列数。
- 修复界面文字随 Ctrl+滚轮一起缩放、以及终端字号离开基准后出现的发丝级脏线。根因是架构性的:chrome 与终端共用同一套字体系统,而侧栏标题、tab/主机标签、设置页大标题、SSH 编辑浮层、消息队列条目等多处 chrome 文字走的是**设计上就跟随终端缩放**的文档文字路径。现在全部 chrome 排版统一走专用的 UI 锚定文字路径(按 UI 基准字号栅格化、独立的基线数学),布局按基准字号真实栅格化的 cell 步进,点击目标与绘制读取同一布局,恢复持久化缩放的第一帧锚定即正确。
- 终端字号缩放现在有硬边界(逻辑 4–64 px)。此前卡住的修饰键或触控板会把字号滚过 180px,那里每档滚轮变化不足 1%,缩回去的手感如同失灵。
- 修复调整窗口大小的 HUD("80 × 24")在侧栏打开时文字画到居中框外:框按窗口像素居中,文字却按终端网格居中,而网格原点带着侧栏的非对称边距。两者现在共用同一坐标系,HUD 也不再随它所汇报的终端缩放一起变大。
- 修复目录树不跟随标签页切换:打开过的 SFTP 面板不再永久霸占抽屉——视图按聚焦 pane 路由(切回本地标签页恢复目录树,SFTP 连接保持热连接),切到远程 pane 不再把树清空;`wsl -d <发行版>` 启动的 WSL 标签页现在通过 `\\wsl$` 跟随 shell 目录。
- 修复 WSL 与远程 SSH 会话中的公式渲染:隔着 `wsl.exe` / `ssh.exe` 运行的 claude、codex、pi 等工具输出的 `$$ … $$`、`\[ … \]` 块级公式现在原生渲染——块级检测不再依赖本机进程树里能否找到 AI CLI(进程探测无法穿透 WSL 和 SSH)。
- 块级公式接受 `E = mc^2` 这类隐式乘积;行内 `$…$` 保持更严格的形状检查,`$foo^bar$` 之类的 shell 文本仍按字面显示。
- pane 内首个渲染成功的块级公式会解锁该 pane 的行内 `$…$` 渲染,远程 AI 会话无需本机进程探测即可获得行内公式。

#### 改进

- SSH 主机编辑器重排为紧凑的内容自适应弹窗：控件统一为 32px 高，地址提示移到输入框下方，认证方式改为分段选择，标签/控件与分组间距遵循统一节奏，私钥区降级为轻量小节，文本光标真实闪烁，并清晰分隔“测试连接 / 取消 / 保存”。
- Shell / Profile 选择器改为卡片式：按条目数量决定高度，最多显示十行；分为“推荐”区（一张更高的大卡片，名称在上、完整程序路径在下、右侧回车键帽）和“所有选项”区；初次打开保持中性，选中态使用柔和 accent，保留默认 Shell 发丝描边徽标和键盘提示页脚。路径保留盘符/根路径上下文、尾部省略。悬停与点击改为按布局的逐行矩形命中，分区标题和行之间的缝隙不再被当成行高亮。
- 选择器的行不再画成带框卡片。默认完全透明，只有悬停/选中才上底色——面板与行之间的明度差已经足够把它们分开，而五个带圈的白矩形排成一列读起来是表单，不是列表。选中态改用中性底色而不是 accent：强调色预算一屏只花一次，就花在“当前选中”上。
- 所有选项的路径改为从同一列起画，左缘对齐成一条竖线。此前是右对齐，每行路径的**起点**随它自身长度浮动（`cmd.exe` 的起点比 Nushell 靠右近 300px），眼睛沿列表往下扫时要不停地左右找落点。
- 键帽样式全局统一：所有展示键位的地方（选择器的 Ctrl+K 徽标、命令列表的快捷键提示、设置 → 按键映射、确认弹窗）画同一种 chip——发丝圈边、面板填充、统一圆角。一个组合键是**一颗**承载整串的 chip，符合 Windows 用户熟悉的输入习惯；被它替换掉的逐键拆分是 macOS 的形式，那里 `⌘ ⇧ ⌥` 是单字符图形、排起来宽度整齐，而 `Ctrl` `Shift` `Alt` 不是。
- chip 底色现在只表示“这里可以点”。选择器页脚的 ↑↓ / Enter / Esc 是键位说明而非按钮，因此去掉 chip 底，改用墨色深浅区分键名与释义。
- 文本光标有了活动感。闪烁相位改为从**最后一次编辑**起算，而不是跟着系统挂钟走：输入框一获得焦点光标立刻是亮的（此前有一半概率要等最多半秒才出现，读起来像“这个框没聚焦”）。打字期间光标保持常亮，停手后才开始呼吸，节律取自系统的 `GetCaretBlinkTime`，并尊重“关闭闪烁”这项无障碍设置。命令面板此前还漏在快速重绘名单外，入场动画一结束它的光标就不再翻转。
- 命令面板的光标改为 1.5px 细梁而不是占满一格的字形，于是提示文字与真实输入从同一个 x 起画——打下第一个字符时整行不再横向跳动。
- 确认弹窗与 SSH 主机编辑器现在有真正的外阴影，圆角也并入统一阶梯。此前两者只画发丝描边加填充，于是一个要求用户作答的弹窗，浮起高度还不如按 Esc 就能关掉的命令面板。SSH 编辑器的遮罩此前是写死的 67% 纯黑、不读主题，浅色主题下比深色主题罩得还重。
- 下拉列表改为完全不透明，并用阴影而不是辉光。辉光只是向外扩散亮度、不建立高度关系，在浅色主题下只会让列表四周发灰。
- 浅色主题的浮层统一白色打底：命令面板、SSH 主机编辑器与设置页表面不再从主题族继承银/岩灰底色。
- 命令面板右缘现在对齐成一条线。此前 Ctrl+K 徽标、大卡片的回车键帽、命令列表的快捷键 chip 与页脚的 Esc 提示各用一套内边距——页脚甚至是按面板而非卡片列计算的——右边缘参差，且会随字号漂移。
- 设置页统一到新的导航与等高行体系：hairline 分组、右对齐控件、克制的分节标题、主题预览和可编辑键帽共用一致的布局与交互模型。

## 0.7.0 - 2026-07-24

### English

#### Added

- **Background image** — Appearance settings can now set a wallpaper for the terminal, with stretch mode, position, and image opacity. The wallpaper stays inside the terminal area by default, and can optionally extend across the whole window.
- **Startup directory** — new terminal tabs can open in a directory of your choice, picked with the system folder dialog. The choice is remembered and can be cleared at any time.
- **Window size memory** — Nebula reopens with the same window size and maximized state as last time, and the size stays consistent across screens with different scaling.
- **Live appearance preview** — the Appearance page now starts with a preview card that immediately shows color, font, font size, and cursor changes as you make them.
- **Dropdown option lists** — every multi-choice setting (default shell, terminal font, wallpaper stretch and position, interface language, completion accept key, cursor shape) now opens a dropdown showing all options, instead of cycling through values on click.
- **Font size controls** — the terminal font size can be changed with a numeric control in settings or Ctrl + mouse wheel in the terminal, and is remembered. Interface text keeps its own size and is not affected by zooming.
- **Background color picker** — the background color row now opens a picker with preset colors and a hex color input, instead of cycling colors on click.
- **Cursor shape and blinking** — the default cursor shape (bar, underscore, filled box, hollow box) is selectable and cursor blinking is on by default. Programs like vim can still change the cursor themselves.
- **Copy on select** — a new Interaction section adds copy-on-select, on by default. With it off, right-click still copies the selection, or pastes when nothing is selected.
- **SSH keepalive** — remote sessions that sit idle for a long time no longer get disconnected by routers or firewalls.
- **Update check** — Nebula now checks GitHub Releases shortly after startup and shows a dismissible in-app banner when a newer version is available. It is a single anonymous version query; nothing else is sent.

#### Fixed

- Fixed wallpaper fading: lowering the image opacity now fades the picture into the theme background — lighter in light mode, darker in dark mode — instead of letting the desktop behind the window shine through as a harsh white.
- Fixed wallpaper formats: PNG, JPG, WebP, and BMP files chosen in the picker all display correctly now.
- Fixed the wallpaper covering the terminal's rounded corners, and made the appearance preview card show the actual wallpaper with its real stretch, position, and opacity.
- Fixed the opacity controls: both sliders now drag smoothly with live preview, and save when released.
- Fixed uneven window transparency: at any opacity the frame around the terminal now looks like one even surface, without patches that appear more solid than their neighbors.
- Fixed the maximize button not switching to the restore icon when the window is maximized, and hover highlights on the window buttons not reaching the top edge of the screen.
- Fixed background text showing through the command palette.
- Fixed math rendering while typing: formulas typed into Claude Code, Codex, and similar tools stay as editable text, and only finished output is displayed as math.
- Fixed rendered formulas reverting to raw source while scrolling, and long formulas losing their beginning after it scrolled out of view.
- Fixed matrices and multi-line formulas showing leftover text such as `&nbsp;`.
- Fixed the terminal and input boxes keeping colors from the previous theme after switching between light and dark.
- Fixed tab titles not following directory changes; tabs you renamed yourself keep their names.
- Fixed custom fonts causing hollow boxes and runs of broken symbols; icons and missing characters now fall back to the built-in font automatically.
- Fixed SSH warnings that could not be closed and spilled over the sidebar.
- Fixed the title-bar buttons: minimize, maximize, and close now form a seamless Windows-style group flush with the window edge, the close button shows the familiar red hover, and it stays clickable in the very corner when maximized.
- Fixed the sidebar "+" button and the three-dot menu changing size depending on window state.
- Fixed the working spinner pausing and jumping between rotations; it now spins smoothly.
- Fixed the opacity sliders showing a resize cursor and a gray hover box; they now look and feel like standard Windows sliders.
- Fixed icons sitting visibly off-center inside their hover highlights.
- Fixed command palette rows not highlighting under the mouse.
- Fixed the Ctrl+click link tooltip jumping around with the pointer and growing too long; it now stays in place and shortens long paths.
- Fixed cursor shape and blinking changes not taking effect until a restart.
- Fixed confirmation dialogs stretching into wide banners; long messages now wrap and the buttons are a simple Yes / No pair.
- Fixed harmless clipboard warnings that appeared when another program briefly held the clipboard.
- Fixed the cursor style chosen in Settings never applying when the shell had already touched cursor blinking (ConPTY does this on startup, so on Windows the setting effectively never worked): the choice now takes effect immediately, in every open tab and in new tabs.
- Fixed rendered formulas sitting on an opaque black (in light mode: white) slab that blocked the wallpaper and window transparency; formulas now draw directly over the real background.
- Fixed formula sizes depending on how many terminal rows the source text happened to occupy — a one-line `$$...$$` was squeezed tiny while multi-line sources rendered large. Formulas now borrow breathing room from surrounding blank lines and render at one consistent size, and tall inline fractions (`\dfrac`) become readable the same way.
- Fixed formulas flashing back to raw TeX while typing — including during Chinese IME composition — and sometimes never re-rendering after a TUI repaint; a formula whose closing `$$` is still visible now restores itself from scrollback.
- Fixed short inline formulas like `$\xi$` being centered inside the width of their source text, leaving them stranded between large gaps; narrow results now sit next to the preceding words.
- Fixed the background-color value in Settings overlapping the dropdown arrow.

#### Improved

- Improved long terminal sessions with many formulas: scrolling stays fast and memory use stays stable.
- Improved scrolling smoothness when a custom font is selected.
- Improved battery and CPU usage: animations only redraw while something is actually moving, and idle windows do almost no work.
- Improved consistency of settings controls: sliders, switches, dropdowns, and steppers now share one implementation, so they look and behave the same everywhere.

### 简体中文

#### 新增

- **背景图** — 外观设置现在可以为终端设置壁纸，支持拉伸方式、位置和图片不透明度调节。壁纸默认只显示在终端区域内，也可以选择铺满整个窗口。
- **启动目录** — 新建终端标签页可以在你指定的目录中打开，目录通过系统文件夹对话框选择，选择会被记住，也可以随时清除。
- **窗口大小记忆** — Nebula 会以上次关闭时的窗口大小和最大化状态重新打开，在不同缩放比例的屏幕之间大小也保持一致。
- **外观实时预览** — 外观页顶部新增预览卡片，颜色、字体、字号和光标的改动立刻能在预览中看到。
- **下拉选项列表** — 所有多选项设置（默认 Shell、终端字体、壁纸拉伸方式与位置、界面语言、补全接受键、光标形状）都改为打开下拉列表直接选择，不再是点一下换一个。
- **字号调节** — 终端字号可以在设置中用数字控件调整，也可以在终端里按住 Ctrl 滚动鼠标滚轮缩放，并会被记住。界面文字保持自己的大小，不受缩放影响。
- **背景色选择器** — 背景色一行改为打开选择器，提供预设颜色和十六进制色值输入，不再点击循环切换颜色。
- **光标形状与闪烁** — 默认光标形状可选（竖线、下划线、实心方块、空心方块），光标闪烁默认开启；vim 等程序仍然可以自己改变光标。
- **选中即复制** — 新增"交互"设置，提供选中即复制开关，默认开启；关闭后右键仍可复制选中内容，没有选中时则执行粘贴。
- **SSH 保活** — 长时间没有操作的远程会话不会再被路由器或防火墙断开。
- **检查更新** — Nebula 启动后会静默检查 GitHub Releases，有新版本时在应用内显示一条可关闭的横幅提示。整个过程只有一次匿名的版本查询，不上传任何数据。

#### 修复

- 修复壁纸变淡的方向：降低图片不透明度时，画面会淡入主题背景色——浅色模式越来越浅、深色模式越来越深，不再透出窗口后面的桌面形成刺眼的白色。
- 修复壁纸格式：选择器允许的 PNG、JPG、WebP 和 BMP 文件现在都能正常显示。
- 修复壁纸盖住终端圆角的问题，并让外观预览卡按真实的拉伸、位置和不透明度显示当前壁纸。
- 修复不透明度控件：两个滑块都可以流畅拖动、实时预览，松手后保存。
- 修复窗口透明度不均：任何透明度下，终端四周的边框看起来都是均匀的一整块，不再出现某一块比旁边更实的拼接感。
- 修复窗口最大化后按钮没有换成还原图标，以及窗口按钮的悬停高亮没有延伸到屏幕顶边的问题。
- 修复命令面板背后的文字透进面板形成重影的问题。
- 修复输入时的公式渲染：在 Claude Code、Codex 等工具里输入的公式保持为可编辑文字，只有已经输出完成的内容才会显示为数学公式。
- 修复滚动时已渲染的公式变回原始文字，以及长公式开头滚出屏幕后无法完整显示的问题。
- 修复矩阵和多行公式中出现 `&nbsp;` 之类残留文字的问题。
- 修复切换明暗主题后，终端和输入框残留上一个主题颜色的问题。
- 修复标签页标题不跟随目录变化的问题；你手动重命名过的标签页仍保持自定义名称。
- 修复自定义字体导致空心方框和成片乱码的问题；图标和缺失的字符会自动使用内置字体显示。
- 修复 SSH 警告无法关闭、背景延伸到侧边栏的问题。
- 修复标题栏按钮：最小化、最大化和关闭现在是连续无缝的 Windows 风格按钮组并完全贴齐窗口边缘，关闭按钮悬停显示熟悉的红色，最大化时屏幕最角落也能点到。
- 修复侧栏"+"按钮和三点菜单随窗口状态忽大忽小的问题。
- 修复工作状态转圈动画停顿、跳动的问题，现在旋转是连续平滑的。
- 修复不透明度滑块显示双向箭头光标和灰色悬停底块的问题，现在的外观和手感与标准 Windows 滑块一致。
- 修复图标在悬停高亮中明显偏离中心的问题。
- 修复命令面板候选行不跟随鼠标高亮的问题。
- 修复 Ctrl+点击 链接提示跟着指针乱跳、内容过长的问题，提示现在固定显示并会缩短过长的路径。
- 修复光标形状和闪烁设置需要重启才生效的问题。
- 修复确认对话框被拉成横幅的问题：长文字自动换行，按钮就是简单的"是 / 否"。
- 修复其他程序短暂占用剪贴板时弹出无意义警告的问题。
- 修复设置里选择的光标样式始终不生效的问题（Windows 上 shell 启动时会设置光标闪烁，旧逻辑会连形状一起"钉死"）：现在选择立即生效，对所有已打开和新建的标签页都有效。
- 修复公式渲染带一块不透明底色（深色模式黑块、浅色模式白块）、挡住壁纸和窗口透明效果的问题；公式现在直接绘制在真实背景上。
- 修复公式大小取决于源码占了几行终端的问题——单行 `$$...$$` 被压得极小、多行的又显得很大。公式现在会向上下空行借用空间，以统一大小渲染；行内的高分数（`\dfrac`）也因此变得可读。
- 修复输入时（包括中文输入法组词过程中）公式闪回原始文字、TUI 重绘后偶尔再也不渲染的问题；闭合 `$$` 仍在屏幕上的公式现在能从回滚缓冲区自动恢复。
- 修复 `$\xi$` 这类短公式在源码宽度内居中、两侧留出大片空隙的问题；渲染结果较窄时现在紧贴前面的文字。
- 修复设置中背景色的当前值文字与下拉箭头重叠的问题。

#### 改进

- 改进含大量公式的长时间终端会话：滚动保持流畅，内存占用保持稳定。
- 改进选择自定义字体后的滚动流畅度。
- 改进耗电和 CPU 占用：动画只在真正有东西变化时刷新，空闲窗口几乎不做工作。
- 改进设置控件的一致性：滑块、开关、下拉框和步进器共用同一套实现，各处外观和行为完全一致。
## 0.6.0 - 2026-07-19

### English

#### Added

- **Native math formula support** — Nebula can now display inline $...$ and display $$...$$ formulas directly in Markdown. Fractions, roots, scripts, limits, matrices, scalable brackets, Greek letters, common operators, and Unicode text are supported. Formulas are rendered locally in Rust with the bundled math font, without a web component, formula images, or an external TeX program.
- **Math formula test document** — the README now includes a verified screenshot, and `docs/math-rendering-test.md` provides a reusable test page covering common symbols, complex formulas, long formulas, blank rows, Unicode text, and dollar-fence boundaries.
- **Windows installer support** — Nebula now provides a guided per-user installer with English and Simplified Chinese interfaces, optional font installation, desktop and startup shortcuts, and structured cleanup during uninstall.
- **File-drawer directory actions** — the Files drawer can move to its parent directory, open a new terminal at the displayed directory, and drag a file or folder into the terminal to insert its safely quoted full path without executing it.
- **Frequent-directory workflows** — Nebula remembers directories that the shell actually entered. Frequently used locations are promoted in path completion and inline suggestions, and the command palette can open a new terminal directly in a visited directory.

#### Fixed

- **Markdown wrapping and formula containment fix** — paragraphs, Chinese text, long unbroken content, failed formula source, and oversized formulas now remain inside the reading column instead of overflowing or being cut off.
- **Multiline math and recognition boundary fix** — display formulas can contain blank rows and Unicode explanations, while only paired $...$ and $$...$$ ranges are treated as math. Bare TeX and quoted code remain ordinary Markdown.
- **Formula geometry and clarity fix** — arrows are converted only inside formulas, radical bars connect cleanly to the root symbol, Markdown headings use consistent weight, and small mathematical symbols have clearer edges.
- **Split-pane paste routing fix** — right-click paste and Ctrl+V always send text to the pane where the paste started, even after the pointer or focus moves across a split.
- **Enter penetration fix** — while multiline-paste confirmation is visible, Enter handles that confirmation only and never reaches the terminal behind it or a neighboring split. Approved text remains bound to the pane that opened the confirmation.
- **Split Markdown input penetration fix** — keyboard, pointer, and scrolling input used by a Markdown document no longer reaches a neighboring or background terminal in a split window.
- **Numpad Enter routing fix** — the numeric keypad Enter key now submits commands in the same way as the main Enter key instead of triggering paste behavior.
- **SFTP split-session routing fix** — opening the file panel from a split SSH terminal now uses that pane's authenticated destination, so the panel does not connect to a different host after titles, commands, or focus change.
- **Shell prompt lifecycle fix** — Nebula now preserves existing PowerShell and Bash prompt hooks, command exit status, pipeline status, and prompt behavior while still reporting directory changes and command completion.
- **Default-shell picker fix** — confirming a shell in the default-shell picker now saves it as the default instead of opening it as a new terminal.
- **System appearance following fix** — enabling automatic appearance now reads the operating system theme directly instead of reusing a stale manual window theme, so switching from a light theme follows an already-dark system immediately and continues tracking later changes.
- **AI integration removal fix** — removing integrations now continues through every supported tool even when one user configuration is damaged, avoiding stale hooks that point to an uninstalled Nebula executable.

#### Improved

- **Large Markdown math document improvements** — Markdown files containing many formulas load quickly and remain responsive while scrolling. Nebula processes the visible area, reuses repeated formulas, and limits unusually complex input so memory use stays stable during long reading sessions.
- **SFTP workflow improvements** — the SFTP panel now supports parent-directory navigation, drag-and-drop upload, and a background context menu for refresh, uploading files or folders, and creating a directory. Multi-file drops are grouped into one transfer instead of cancelling one another.

### 简体中文

#### 新增

- **Markdown 数学公式支持** — Nebula 现在能够直接显示行内 $...$ 和块级 $$...$$ 公式，支持分数、根式、上下标、极限、矩阵、伸缩括号、希腊字母、常用运算符和 Unicode 文字。公式由 Rust 和内置数学字体在本地完成显示，不需要网页组件、公式图片或外部 TeX 程序。
- **数学公式测试文档** — README 已加入经过验证的效果截图，`docs/math-rendering-test.md` 提供可重复使用的测试页面，覆盖常用符号、复杂公式、长公式、空行、Unicode 文字和美元围栏边界。
- **Windows 安装程序支持** — Nebula 现在提供中英文安装向导，支持按当前用户安装、可选字体安装、桌面与开机启动快捷方式，并在卸载时完成应用配置清理。
- **文件目录快捷操作支持** — 文件抽屉可以返回上级目录、在当前显示目录中新建终端，也可以把文件或目录拖入终端，插入经过安全引用的完整路径而不会自动执行。
- **常用目录支持** — Nebula 会记录 Shell 实际进入过的目录，让常用位置优先出现在路径补全和行内建议中；也可以从命令面板直接在访问过的目录中新建终端。

#### 修复

- **Markdown 换行与公式越界修复** — 普通段落、中文、连续长文本、解析失败的公式源码和过宽公式都会留在阅读列内，不再越界或从右侧被裁掉。
- **多行公式与识别边界修复** — 块级公式可以包含空行和 Unicode 说明文字，同时只有成对的 $...$ 和 $$...$$ 才会识别为数学公式；裸露 TeX 和引用代码仍按普通 Markdown 显示。
- **公式几何与清晰度修复** — 箭头只在公式内部转换，根号横线能够与根号主体完整连接，Markdown 标题字重保持统一，小字号数学符号的边缘也更加清楚。
- **分屏粘贴路由修复** — 右键粘贴和 Ctrl+V 始终把内容发送到发起粘贴的分屏，即使鼠标或焦点随后移动到其他分屏也不会改错目标。
- **Enter 穿透修复** — 多行粘贴确认框显示时，Enter 只处理当前确认，不会再发送到后方终端或相邻分屏；确认后的内容仍然只进入发起粘贴的分屏。
- **分屏 Markdown 输入穿透修复** — 在分屏窗口中查看 Markdown 文档时，文档使用的键盘、鼠标和滚动操作不再发送到相邻或后方终端。
- **数字小键盘 Enter 修复** — 小键盘最右侧 Enter 现在与主 Enter 一样提交命令，不再触发粘贴行为。
- **SFTP 分屏连接修复** — 从 SSH 分屏打开文件面板时，会使用该分屏已经认证的连接目标，不再因标题、命令或焦点变化连接到其他主机。
- **Shell 提示符生命周期修复** — Nebula 在报告目录变化和命令完成状态时，会保留已有的 PowerShell、Bash 提示符 Hook、命令退出状态和管道状态，不再破坏用户原有提示符工具。
- **默认 Shell 选择修复** — 在默认 Shell 选择器中确认后会正确保存设置，不再把所选 Shell 当成新终端直接打开。
- **系统明暗模式跟随修复** — 开启自动跟随后会直接读取操作系统主题，不再沿用窗口中残留的手动浅色状态；即使系统已经处于深色，也能立即切换并继续响应之后的明暗变化。
- **AI 集成移除修复** — 移除集成时，即使某一项用户配置损坏，Nebula 也会继续清理其他工具，避免残留指向已卸载程序的 Hook。

#### 改进

- **大型 Markdown 数学文档加载改进** — 包含大量公式的 Markdown 文档能够快速打开并保持流畅滚动。Nebula 只处理当前可见区域、复用重复公式，并限制异常复杂的输入，让长时间阅读时的内存占用保持稳定。
- **SFTP 操作改进** — SFTP 面板新增返回上级目录、拖放上传，以及包含刷新、上传文件、上传目录和新建目录的空白区域右键菜单；一次拖入多个文件时会合并为同一批传输，不会互相取消。

## 0.4.0 - 2026-07-14

### Terminal Rendering And Interaction / 终端渲染与交互

- **No more missing rows at the bottom** — the terminal now makes proper room for both the top bar and the bottom edge. The last prompt, cursor, selection, and full-screen terminal content stay inside the visible card, including in split views.
  **中文：** 终端底部不再凭空少一截啦。顶部栏和底部边距现在各占各的空间，即使使用分屏，最后一行命令、光标、选区和全屏程序内容也都能完整显示在卡片内。
- **Selection stays clean in transparent windows** — selected text no longer shows ghosted content from apps behind Nebula or leaves visual residue behind.
  **中文：** 透明窗口里的选区不再透出后方应用，也不会留下残影，选中文字时看起来更干净。
- **Softer cursor and selection colors** — the cursor and selection now follow the current theme with lower-saturation colors, so they feel more balanced and are no longer harsh on the eyes. A color chosen by the user still takes priority.
  **中文：** 光标和选区现在会跟随主题色啦，并使用低饱和度的颜色，看起来更协调、不再刺眼；如果用户自己设置了光标颜色，仍会优先使用用户的选择。
- **Links are easier to recognize** — clickable file paths and terminal links now keep a dashed underline. The underline follows the original text color, so folders, executables, and multicolored filenames remain easy to tell apart.
  **中文：** 可点击的文件路径和终端链接现在会一直带有虚线下划线，而且下划线会跟随文字原本的颜色，目录、可执行文件和彩色文件名依然一眼就能分清。
- **Mouse selection feels like other desktop apps** — double- and triple-click selection now follows the system's timing and movement rules, while `Shift`+click extends the current selection. A normal click will no longer unexpectedly select a whole word or line.
  **中文：** 鼠标选中文字现在更符合系统习惯：双击、三击会遵循系统的速度和移动范围，`Shift`+点击可以继续扩展选区，普通单击也不会再莫名选中整词或整行。
- **Multiline shortcuts no longer look like pasted text** — key bindings that send an `Esc`-prefixed sequence, such as `Shift`+`Enter` for multiline input in Claude Code, now go straight to the terminal instead of opening the multiline paste confirmation.
  **中文：** `Shift`+`Enter` 这类发送 `Esc` 组合序列的多行输入快捷键，现在会直接交给终端，不会再被误认为粘贴内容并弹出多行粘贴确认。
- **Text sizing looks normal again** — headings and copy in the sidebar, SSH view, and document view no longer appear stretched, crowded, or stuck together when display scaling is enabled.
  **中文：** 开启系统缩放后，侧栏、SSH 页面和文档里的标题与说明文字不再被异常放大，也不会显得拉长、拥挤或粘在一起。

### SSH Safety And Feedback / SSH 安全与反馈

- **Right-click menus for SSH hosts and tabs** — SSH hosts can be connected, copied, edited, or removed from a right-click menu. Tabs can be duplicated, split, renamed, closed, or given a custom color. The menu closes naturally when clicking elsewhere, pressing `Esc`, typing, or switching away from the window.
  **中文：** SSH 主机和标签页都补上了顺手的右键菜单。SSH 主机可以连接、复制地址、编辑或删除；标签页可以复制、左右/上下分屏、重命名、关闭或设置颜色。点击其他地方、按 `Esc`、继续输入或切走窗口时，菜单都会自然收起。
- **Deleted hosts can be recovered** — removing a host now asks for confirmation and provides an eight-second Undo button plus `Ctrl+Z`. Hosts read from `~/.ssh/config` are only hidden in Nebula, never deleted from that file, and hidden hosts can be brought back from Settings. Saved order is restored on Undo, and credentials are not erased until the Undo period ends.
  **中文：** 删除 SSH 主机前现在会先确认，删除后还有 8 秒撤销时间，也可以直接按 `Ctrl+Z`。从 `~/.ssh/config` 读取的主机只会在 Nebula 里隐藏，不会改动原文件；之后也能从设置页的隐藏主机入口找回来。撤销时会恢复原来的顺序，保存的密码也会等撤销时间结束后再清理。
- **SSH errors are shown where you can see them** — an invalid address keeps the text you entered, returns focus to the address box, and explains what needs fixing. If a terminal pane cannot be created, Nebula now shows the host, the reason, and what to try next instead of leaving the details only in the log.
  **中文：** SSH 地址填错时不会再悄悄失败：已经输入的内容会保留，光标会回到地址框，并直接告诉你哪里需要修改。终端面板创建失败时，界面也会显示目标主机、失败原因和下一步建议，不用再去日志里猜。
- **SSH fields now use familiar editing shortcuts** — address and password boxes support `Ctrl+A`, `Ctrl+C`, `Ctrl+V`, replacing selected text, Chinese IME input, and visible selection. Hidden passwords can be selected and pasted, but can only be copied after being revealed.
  **中文：** SSH 地址和密码框现在可以正常使用 `Ctrl+A`、`Ctrl+C`、`Ctrl+V`，也支持中文输入法、全选后直接替换和清晰的选中效果。隐藏状态下的密码可以选择和粘贴，但只有点开显示后才能复制。

### UI Hierarchy And Control Consistency / UI 层级与控件一致性

- **A more consistent interface** — spacing now follows a 4px rhythm, while type sizes, row heights, icon buttons, corners, borders, shadows, animations, and control states share the same visual rules across the app.
  **中文：** 界面的间距现在统一按 4px 节奏排布，字号、行高、图标按钮、圆角、描边、阴影、动画和各种操作状态也都使用同一套视觉规则，页面之间看起来更整齐、更一致。
- **Themes can follow the system** — Appearance now includes “Follow system light/dark mode”. Nebula switches between the matching light and dark themes while preserving the selected theme family. Choosing a theme card manually turns automatic switching off, so an explicit choice is never overwritten.
  **中文：** 新增跟随系统明暗模式。在“外观”里开启后，Nebula 会切换到同系列的浅色或深色主题，同时保留用户选择的主题系列；手动点选主题卡会退出自动跟随，不会覆盖用户明确选择的主题。
- **Text boxes behave the same everywhere** — renaming tabs, filtering files, entering Git commit messages, editing SSH hosts, and searching commands now all support the same copy, paste, select-all, replacement, IME, and selection behavior.
  **中文：** 各处输入框终于用起来一致了：无论是重命名标签页、筛选文件、填写 Git 提交信息、编辑 SSH 主机还是搜索命令，都能用同样的复制、粘贴、全选、替换和中文输入法操作。
- **A calmer sidebar** — `TABS` and `SSH HOSTS` now have clearer heading sizes, weights, and shades. The two `+` buttons only appear when the pointer is over their section title, the tab menu uses a vertical three-dot icon, and the empty SSH message is easier to read.
  **中文：** 侧栏现在更清爽了：`TABS` 和 `SSH HOSTS` 的字号、字重与灰度层级更清楚；两个 `+` 只会在鼠标移到对应标题时出现，标签页菜单改成竖向三点，SSH 为空时的提示也更容易看清。
- **Tab colors are now optional** — tabs no longer show a color strip by default. The strip appears only after you choose a color, and custom tab names and colors are restored with the session.
  **中文：** 标签页默认不再显示色条，只有用户主动设置颜色后才会出现；自定义名称和颜色也会跟随会话保存，下次打开仍然保留。
- **The `+` buttons are properly centered** — the icon, hover background, and clickable area now share the same center, so the button looks and feels aligned. Menu icons are also limited to shapes that the bundled Maple Mono Nerd Font can display reliably.
  **中文：** `+` 图标、悬停背景和实际可点击区域现在共用同一个中心，看起来不会再歪，点起来也更准确；菜单图标也只使用内置 Maple Mono Nerd Font 能稳定显示的字形，避免出现方框或错位。
- **Shell and profile search is back** — the picker can once again search and filter shells or profiles, with Chinese IME and familiar editing shortcuts. Search boxes and results use a compact 38px height, while SSH hints are brighter and easier to read.
  **中文：** Shell 和 Profile 选择器的搜索回来了，支持中文输入法、常用编辑快捷键和模糊筛选。搜索框与结果行统一收紧到 38px，SSH 提示文字也调亮了一些，不再灰得看不清。
- **Right-click menus feel lighter** — menus now use a soft theme-aware shadow, a subtle border, and a short open/close animation. Tab color labels and swatches also have more natural spacing.
  **中文：** 右键菜单加上了跟随主题的柔和阴影、细边框和短促的开合动画，层次更自然；标签页颜色名称和色块之间也留出了更舒服的间距。

### Architecture, Reliability, And Verification / 架构、可靠性与验证

- **Cleaner internal structure** — context menus, text editing, SSH UI state, and shared visual values now live in separate modules, making later changes easier to understand and less likely to affect unrelated parts of the app.
  **中文：** 右键菜单、文本输入、SSH 界面状态和通用视觉配置已经拆到各自的模块里，后续修改更容易看懂，也更不容易误伤其他功能。
- **Product experience verification** — normal, empty, and error states were reviewed together with destructive-action recovery, focus behavior, and font and icon reliability, making common workflows easier to understand and recover.
  **中文：** 完成正常、空白和错误状态的产品体验检查，并覆盖误操作恢复、焦点行为、字体和图标可靠性，让常用流程更容易理解，也更容易从错误中恢复。
- **More regression tests** — new tests cover the terminal bottom edge, split views, link underlines, transparent cursor and selection colors, overlapping links, menu placement, SSH deletion recovery, text editing, theme-family switching, and control-state priority. Current result: **188 passed; 0 failed**.
  **中文：** 新增回归测试，覆盖终端底部显示、分屏、链接下划线、透明窗口中的光标与选区、重叠链接、菜单位置、SSH 删除恢复、文本输入、主题系列切换和操作状态优先级。当前结果：**188 项通过，0 项失败**。

### Still In Progress / 还在继续做

- **Not marked as complete yet** — the full SSH connecting/connected/failed experience, further cleanup of `display/mod.rs`, one shared animation timeline, tab close/reflow animations, and the OpenGL/wgpu direction are still being worked on or evaluated.
  **中文：** 完整的 SSH 连接中/已连接/失败状态、`display/mod.rs` 的进一步拆分、统一动画时间线、标签页关闭与回流动画，以及 OpenGL/wgpu 方案选择都还在继续开发或评估，本次没有把它们算作已经交付。

## 0.3.0 - 2026-07-12

### Highlights / 亮点

- **Complete UI redesign** — the top bar and left sidebar now form a continuous L-shaped chrome shell, with a unified visual language across settings, the command palette, confirmation dialogs, and drawers.
  **中文：** 全面重设计窗口 UI：顶部栏与左侧栏组成连续 L 形 chrome，并统一设置、命令面板、确认框和抽屉的视觉语言。
- **Flexible tab interaction** — tabs support animated reordering, dragging into the active terminal to create a split, edge docking previews, and matching pointer feedback.
  **中文：** 标签页支持动画排序、拖入当前终端形成分屏、边缘停靠预览和对应的鼠标反馈。
- **Files and Git drawer** — adds a right-side directory tree and Git workspace with filtering, expansion, path dragging, file status, commit/push actions, and new full-color file-type icons.
  **中文：** 新增右侧目录树与 Git 工作区，支持筛选、展开、路径拖拽、文件状态、提交/推送操作以及新的彩色文件类型图标。
- **Markdown/GFM viewer** — adds read-only rendering for headings, lists, tables, task lists, code blocks, block quotes, links, and scrollable documents.
  **中文：** 新增 Markdown/GFM 只读查看器，支持标题、列表、表格、任务列表、代码块、引用、链接和滚动浏览。
- **Detected shells with brand icons** — discovers PowerShell, CMD, Git Bash, Nushell, WSL, and common Linux distributions and renders their full-color icons.
  **中文：** 新增 Shell 探测和品牌彩色图标，覆盖 PowerShell、CMD、Git Bash、Nushell、WSL 及常见 Linux 发行版。

### Terminal And Profiles / 终端与配置

- **New-tab shell menu** — the chevron beside `+` launches a detected shell or configured profile directly.
  **中文：** 标签栏 `+` 旁新增 Shell 菜单，可直接使用检测到的执行器或配置 Profile 创建标签页。
- **Inline default-shell picker** — the settings row expands in place, displays every detected shell with its color icon, persists the selected item, and collapses after selection.
  **中文：** 设置页“默认 Shell”改为原地展开列表，显示全部检测到的 Shell 及彩色图标；选择后立即持久化并收起。
- **Rich shell identifiers** — default-shell persistence supports `cmd`, `pwsh`, `nu`, and `wsl:<distribution>` while retaining Nebula prompt bootstrap support for PowerShell and Git Bash.
  **中文：** 默认 Shell 持久化支持 `cmd`、`pwsh`、`nu` 和 `wsl:<distribution>`，同时继续兼容 PowerShell/Git Bash 的 Nebula prompt bootstrap。
- **Appearance controls** — adds runtime window opacity, background image, background-image opacity, and independently scrollable settings sections.
  **中文：** 新增窗口透明度、背景图片、背景图片透明度控制，以及可独立滚动的设置分区。

### SSH

- **Native Rust SSH transport** — saved hosts now connect directly to a remote PTY channel without a wrapper shell, injected command, or external `ssh.exe` console window.
  **中文：** 保存的 SSH host 现在通过 Rust SSH 传输直接连接远端 PTY，不再依赖包装 Shell、命令注入或外部 `ssh.exe` 黑窗口。
- **Complete authentication chain** — resolves aliases, users, ports and identity files from `~/.ssh/config`, then supports private keys, OpenSSH certificates, encrypted-key passphrases, Windows OpenSSH Agent, Pageant, saved or prompted passwords, and keyboard-interactive/MFA.
  **中文：** 从 `~/.ssh/config` 解析别名、用户、端口和 IdentityFile，并支持私钥、OpenSSH 证书、加密密钥口令、Windows OpenSSH Agent、Pageant、已保存/现场输入密码以及 keyboard-interactive/MFA。
- **Connection reuse** — authenticated sessions are pooled by `user@host:port`, so additional SSH tabs open a new shell channel without repeating transport setup and authentication.
  **中文：** 已认证连接按 `user@host:port` 复用；后续 SSH 标签页直接创建新 Shell channel，无需重复传输握手和认证。
- **Standard host-key verification** — verifies and learns host keys through the standard `known_hosts` store, prompts on first connection, and rejects changed keys with a security warning.
  **中文：** 使用标准 `known_hosts` 校验和保存主机密钥；首次连接会确认，密钥变化时会拒绝连接并显示安全警告。
- **Authenticated remote Hook bridge** — remote AI lifecycle envelopes can travel through a private OSC protected by a random per-channel token; pane identity is always assigned locally before notifications are dispatched.
  **中文：** 远端 AI 生命周期信封可通过每通道随机令牌保护的私有 OSC 返回；通知分发前始终由本地分配 Pane 身份。
- **Built-in host editor** — the `SSH HOSTS` header has an add button and an internal form for `user@host`, optional non-default ports, and passwords.
  **中文：** `SSH HOSTS` 标题新增添加按钮和内部编辑面板，可输入 `user@host`、非默认端口和密码。
- **Secure credential persistence** — passwords are saved only with explicit consent and are stored in Windows Credential Manager, never in Nebula settings, command arguments, shell history, or logs.
  **中文：** 密码仅在用户明确选择保存时写入 Windows Credential Manager，绝不会进入 Nebula 设置、命令参数、Shell 历史或日志。
- **Host deletion and cleaner right-click behavior** — SSH rows keep their tab-style delete button and credential cleanup, while right-click no longer silently pins or reorders a host.
  **中文：** SSH host 行保留标签页式删除按钮和凭据清理；右键不再静默置顶或改变主机顺序。

### Session And Rendering / 会话与渲染

- **Smoother workspace interaction** — improves split layout, navigation animations, independent sidebar scrolling, tab rename input, hover hit-testing, and the resize HUD.
  **中文：** 改进分屏布局、导航动画、侧栏独立滚动、标签重命名输入、hover 命中和 resize HUD。
- **Safe image staging** — full-color shell icons, AI brand marks, and OSC 1337 images are staged into a final texture pass so inline images cannot corrupt later glyph batches.
  **中文：** 彩色 Shell 图标、AI 品牌标识和 OSC 1337 图片统一进入帧末贴图阶段，避免内联图片破坏后续 glyph batch。
- **Richer pane state** — expands OSC, cwd, process-state, and pane event routing for the directory tree, SSH activity, and AI CLI status indicators.
  **中文：** 扩展 OSC、cwd、进程状态和 pane 事件链路，为目录树、SSH 活动和 AI CLI 状态提供实时数据。

### Notes / 说明

- **Major update** — this release spans UI chrome, tabs and splits, the file drawer, Markdown, shell profiles, SSH, and the rendering pipeline.
  **中文：** 这是自 0.2.1 以来的大版本更新，覆盖 UI chrome、标签与分屏、文件抽屉、Markdown、Shell Profile、SSH 和渲染管线。

## 0.2.1 - 2026-07-11

### Fixes / 修复

- **Per-pane event routing** — window event batches previously resolved to one target pane, allowing output from a background tab to misroute keyboard input or terminal query replies. Events now route to their source pane, user input always targets the focused pane, and events for closed panes are dropped.
  **中文：** 修复逐 pane 事件路由：过去窗口事件批次只解析到单一 pane，后台标签输出可能导致键盘输入或终端查询回复发往错误 PTY；现在事件按来源 pane 路由，用户输入始终进入焦点 pane，已关闭 pane 的事件直接丢弃。
- **CJK text in chrome rendering** — removed the phantom spacer consumed after every wide glyph, which previously swallowed alternating CJK characters in ghost hints, HUD text, and link previews.
  **中文：** 修复 chrome 中的 CJK 文本渲染：移除宽字符后的虚假 spacer，避免幽灵提示、HUD 和链接预览隔字丢失。
- **History capture for wrapped prompts** — prompt text is reconstructed across soft-wrapped rows and snapshotted from the grid on Enter, preventing desynchronized keystroke buffers from polluting history.
  **中文：** 修复换行 prompt 的历史捕获：命令会跨软换行重建，并在按下 Enter 时直接从网格快照，避免失同步的按键缓冲污染历史。
- **`git.exe` close-confirmation noise** — Nebula's short-lived prompt helper is treated as stateless plumbing and no longer blocks tab closure with a busy-process dialog.
  **中文：** 修复 `git.exe` 触发关闭确认的问题：Nebula prompt 的短生命周期 git 辅助进程现在视为无状态工具，不再阻止标签页关闭。
- **Process lingering after window close** — teardown now terminates the shell tree first and drains ConPTY output on a detached thread, preventing `ClosePseudoConsole` deadlocks.
  **中文：** 修复窗口关闭后进程残留：销毁流程先终止 Shell 进程树，再由独立线程排空 ConPTY 输出，避免 `ClosePseudoConsole` 死锁。
- **ConPTY sideload hygiene** — `conpty.dll` is loaded only by absolute path when its matching `OpenConsole.exe` is present; failed resize calls now log warnings instead of aborting.
  **中文：** 改进 ConPTY side-load：仅在配套 `OpenConsole.exe` 存在时通过绝对路径加载 `conpty.dll`；resize 失败改为记录警告而非终止进程。

### Housekeeping / 工程维护

- **License and fixtures** — consolidated third-party attribution into `THIRD-PARTY-NOTICES` and renamed reference fixtures after the behavior they cover.
  **中文：** 将第三方许可归集到 `THIRD-PARTY-NOTICES`，并按实际行为重新命名参考测试 fixture。

## 0.2.0 - 2026-07-10

### Shell Experience / Shell 体验

- **Ctrl+V paste** — Windows and Linux users can paste with the expected shortcut while preserving bracketed paste and multi-line confirmation.
  **中文：** Windows 和 Linux 支持使用预期的 `Ctrl+V` 粘贴，同时保留 bracketed paste 和多行粘贴确认。
- **Safer pane spawning** — new tabs and splits validate inherited cwd before spawning, avoiding `os error 267` for deleted or virtual directories.
  **中文：** 新建标签和分屏前验证继承的 cwd，避免目录已删除或为虚拟目录时出现 `os error 267`。
- **SSH passthrough** — `nebula ssh user@host` bootstraps Nebula integration on Linux bash/zsh remotes while preserving forwarding, query, and explicit-command forms.
  **中文：** `nebula ssh user@host` 可在 Linux bash/zsh 远端引导 Nebula 集成，同时保持转发、查询和显式远程命令模式原样透传。

### AI Workflow / AI 工作流

- **opencode integration** — adds an opencode plugin that routes turn state through the same sidebar and toast bridge as Claude Code and Codex.
  **中文：** 新增 opencode 插件，通过与 Claude Code、Codex 相同的侧栏和通知桥接传递回合状态。
- **Remote AI awareness** — OSC cwd and command-state signals from bootstrapped SSH sessions update the local sidebar.
  **中文：** 已引导的 SSH 会话可把 OSC cwd 和命令状态信号传回本地侧栏。

### UI And UX / UI 与交互

- **Right-side Files/Git drawer** — adds filtering, persistent selection, drag-to-paste, Git staging/commit/push actions, and geometry aligned with the left tabs panel.
  **中文：** 新增右侧 Files/Git 抽屉，支持筛选、持久选择、拖拽粘贴和 Git 暂存/提交/推送，并与左侧标签栏对齐。
- **Chrome refactor** — moves chrome and side-panel rendering into dedicated modules while keeping rendering and hit-testing geometry synchronized.
  **中文：** 将 chrome 和侧面板渲染拆分到独立模块，同时保持渲染与 hit-test 几何同步。
- **Default font** — changes the packaged Nerd Font to `MapleMonoNormal-NF-CN-Regular.ttf`.
  **中文：** 发布包默认 Nerd Font 更换为 `MapleMonoNormal-NF-CN-Regular.ttf`。
- **Release documentation** — updates README and INSTALL for the 0.2 package and GPL-3.0-only licensing.
  **中文：** 更新 README 与 INSTALL 中的 0.2 发布包和 GPL-3.0-only 许可说明。

## 0.1.0 - 2026-07-07

Nebula Terminal's first public release.

Nebula Terminal 的第一个公开版本。

### AI Integration / AI 集成

- **Real brand marks in the sidebar** — renders the Anthropic starburst for `claude`, the OpenAI blossom for `codex`, and Nerd Font icons for other common developer tools.
  **中文：** 侧栏为 `claude` 显示 Anthropic 星芒、为 `codex` 显示 OpenAI 花结，并为其他常见开发工具显示 Nerd Font 图标。
- **Live turn state** — Claude Code hooks and Codex notify call the dependency-free `nebula-hook.exe`, forwarding prompt, completion, and input-needed events over a named pipe.
  **中文：** Claude Code hooks 和 Codex notify 调用无依赖的 `nebula-hook.exe`，通过命名管道转发提交、完成和等待输入事件。
- **Click-to-focus notifications** — activating a toast raises the window, selects the originating tab, and focuses the originating split.
  **中文：** 点击通知会前置窗口、选择来源标签页并聚焦来源分屏。
- **Zero setup and self-healing** — hook entries install automatically, recover after external configuration rewrites, remain scoped to Nebula, and can be removed with `nebula setup-ai --remove`.
  **中文：** hook 条目自动安装，可在外部配置重写后自愈，仅作用于 Nebula，并可通过 `nebula setup-ai --remove` 移除。
- **Codex chain mode** — wraps an existing Codex notifier instead of replacing it.
  **中文：** Codex chain 模式会包装已有 notifier，而不是覆盖它。
- **Fallback signals** — OSC 133 and BEL cover other CLIs and report long-command completion with duration.
  **中文：** OSC 133 和 BEL 为其他 CLI 提供兜底，并在长命令结束时报告耗时。

### Persistent Sessions / 会话保活

- **Session residency** — closing a window detaches its tabs while PTYs continue running; relaunching reattaches to the same processes and scrollback.
  **中文：** 关闭窗口仅分离标签页，PTY 继续运行；再次启动可接回相同进程和滚屏内容。
- **Cold restore** — autosaved tab layout and working directories restore after reboot or crash, with crash-loop protection.
  **中文：** 重启或崩溃后可从自动快照恢复标签布局和工作目录，并带崩溃循环保护。
- **Single instance** — subsequent launches hand off to the resident process.
  **中文：** 后续启动会交给常驻进程处理，保持单实例。

### Interface / 界面

- **Seven-theme skin system** — one token system drives seven light/dark themes across chrome, prompts, and dialogs, with persistence and hot reload.
  **中文：** 一套设计 token 驱动七种明暗主题，覆盖 chrome、prompt 和对话框，并支持持久化与热重载。
- **Sidebar tabs and splits** — supports tab reordering, drag-to-dock splits, dimmed unfocused panes, zoom, and CJK-aware chrome text.
  **中文：** 支持标签排序、拖拽停靠分屏、非焦点 pane 变暗、pane 缩放和 CJK-aware chrome 文本。
- **Quick terminal** — opens a sliding terminal with a global shortcut.
  **中文：** 通过全局快捷键唤出滑入式终端。
- **In-app settings** — configures themes, backgrounds, opacity, shells, and completion behavior in grouped panels with true clipping.
  **中文：** 应用内设置支持主题、背景、透明度、Shell 和补全行为，并使用真正裁剪的分组面板。
- **Chrome utilities** — adds the command palette, resize HUD, auto-hiding scrollbar, and visual bell.
  **中文：** 新增命令面板、resize HUD、自动隐藏滚动条和 visual bell。
- **Inline images** — supports OSC 1337 images with lazy upload and scrollback anchoring.
  **中文：** 支持 OSC 1337 内联图片、延迟上传和滚屏锚定。
- **Welcome page** — can show system information in new tabs.
  **中文：** 新标签页可显示系统信息。

### Performance And Correctness / 性能与正确性

- **Modern ConPTY host** — bundles `conpty.dll` and `OpenConsole.exe`, pre-primes the DA1 handshake, improves resize behavior, and retains an in-box fallback.
  **中文：** 随包提供 `conpty.dll` 和 `OpenConsole.exe`，预热 DA1 握手、改善 resize，并保留系统内置 ConPTY 回退。
- **Coalesced resizing** — interactive resizing updates the PTY once after the drag settles, while rendering remains damage-tracked.
  **中文：** 交互式 resize 在拖动结束后一次性通知 PTY，同时继续使用 damage tracking 渲染。
- **Boot instrumentation** — `NEBULA_BOOT_TRACE=1` reports per-stage startup timing.
  **中文：** `NEBULA_BOOT_TRACE=1` 可输出逐阶段启动耗时。
- **Native notifications** — WinRT toasts use a registered Nebula identity, taskbar flashing, throttling, and a worker thread that cannot block rendering.
  **中文：** WinRT 通知使用注册的 Nebula 身份、任务栏闪烁和全局限流，并在独立线程运行以避免阻塞渲染。

### Shell Experience / Shell 体验

- **Inline completions** — suggests commands from saved command history and file paths. Press Right Arrow or Tab to accept a suggestion.
  **中文：** 根据已保存的命令历史和文件路径提供行内补全。按右方向键或 Tab 接受建议。
- **Built-in powerline prompt** — provides a themed Git branch and clock prompt for PowerShell and Git Bash without plugins.
  **中文：** 为 PowerShell 和 Git Bash 提供无需插件、包含 Git 分支和时钟的主题化 powerline prompt。
- **Input quality-of-life fixes** — supports unquoted paths with spaces, safely rewrites bare PowerShell environment assignments, and adds colored, clickable `ls` output.
  **中文：** 支持未加引号的空格路径、安全改写裸 PowerShell 环境变量赋值，并为 `ls` 增加彩色可点击输出。
- **OSC coverage** — supports OSC 7, 8, 9, 9;9, 133, and 1337 for cwd, hyperlinks, notifications, semantic prompts, and images.
  **中文：** 支持 OSC 7、8、9、9;9、133 和 1337，覆盖 cwd、超链接、通知、语义 prompt 和图片。

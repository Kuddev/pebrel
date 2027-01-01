# 安装与平台支持

## 选择安装包

打开 [Pebrel Releases 最新版](https://github.com/Kuddev/pebrel/releases/latest)，按系统与处理器架构选择安装包。文件名统一采用 `Pebrel-v<版本>-<系统>-<架构>` 格式：

| 电脑 | 选择的包 | 系统要求 |
| --- | --- | --- |
| Windows，Intel / AMD 64 位处理器 | `Pebrel-v<版本>-windows-x64-setup.exe` 或 `.zip` | Windows 10 1809+ / Windows 11 |
| Windows，ARM 处理器 | `Pebrel-v<版本>-windows-arm64-setup.exe` 或 `.zip` | Windows 10 1809+ / Windows 11，ARM64 |
| Mac，Apple 芯片 | `Pebrel-v<版本>-macos-arm64-preview.dmg` | macOS 14+ |
| Mac，Intel 处理器 | `Pebrel-v<版本>-macos-x64-preview.dmg` | macOS 14+ |
| Linux，Intel / AMD 64 位处理器 | `.deb`、`.rpm`、`.AppImage` 或 `.tar.gz` 便携包 | glibc 2.35+ |

在 Mac 的 **苹果菜单 → 关于本机** 中可以查看芯片类型。`x64` 指 64 位 Intel / AMD，不是 32 位 x86。Windows 提供正式版，macOS、Linux 和 Android 目前提供 Preview 包。下载目录中的 `SHA256SUMS` 可用于核对文件完整性。

## Windows

### 使用安装程序

1. 下载对应架构的 `-setup.exe` 安装程序（x64 或 arm64）。
2. 运行安装程序，按向导选择安装位置以及桌面或开机启动快捷方式。默认单用户安装不需要管理员权限。
3. 安装程序提供可选的系统级 Maple Mono 字体安装，应用自身也已内置终端字体。
4. 启动 Pebrel，看到终端提示符后输入 `echo Hello, Pebrel` 确认运行正常。

### 使用便携版

1. 下载对应架构的 `.zip` 便携包。
2. **完整解压**到一个可写目录。
3. 进入解压后的目录，运行 `pebrel.exe`。

保留与可执行文件同级的目录结构（包括 `runtime/` 等目录）；不要在压缩包预览窗口里直接运行，也不要只复制单个 EXE。

## macOS

1. 下载 Apple Silicon 的 `macos-arm64-preview.dmg` 或 Intel 的 `macos-x64-preview.dmg`。
2. 打开 DMG，将 **Pebrel** 拖入 **Applications / 应用程序**。
3. 弹出 DMG，从“应用程序”启动 Pebrel。

如果首次启动被系统拦截，先确认安装包来自官方 Release，再打开 **系统设置 → 隐私与安全性 → 仍要打开** 放行。无需为此全局关闭 Gatekeeper。

## Linux

### Debian / Ubuntu 安装包

在下载目录打开终端，执行：

```sh
sudo apt install ./Pebrel-v<版本>-linux-x64-preview.deb
```

### Fedora / RHEL 安装包（RPM）

在下载目录打开终端，执行：

```sh
sudo dnf install ./Pebrel-v<版本>-linux-x64-preview.rpm
```

卸载时执行 `sudo apt remove pebrel`。使用 `apt install` 安装本地 DEB 会自动处理所需系统依赖（包含视频背景所需的 GStreamer 插件）。

### AppImage

```sh
chmod +x Pebrel-v<版本>-linux-x64-preview.AppImage
./Pebrel-v<版本>-linux-x64-preview.AppImage
```

如果提示缺少 FUSE，请按发行版说明安装兼容组件，或改用 DEB / TAR.GZ 包。

### TAR.GZ 便携包

解压 `Pebrel-v<版本>-linux-x64-preview.tar.gz`，进入目录后运行 `./AppRun`。保留解压后的完整目录结构。

### NixOS

在启用了 Flakes 的 x86_64 Linux 上，可以直接安装 Pebrel 及其 Hook 辅助程序：

```sh
nix profile add github:Kuddev/pebrel#pebrel
```

### Linux 可选依赖说明

- **视频背景**：使用 AppImage 或 TAR.GZ 播放本地 MP4/H.264 视频背景时，需安装 GStreamer 插件（Debian/Ubuntu 可运行 `sudo apt install gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-libav`）。GIF 背景使用内置解码器，无需额外依赖。
- **保存 SSH 密码**：免保存的密码登录开箱即用；如需保存 SSH 密码或私钥口令，需要系统具备 `libsecret-tools` 与已解锁的 Secret Service 钥匙环（如 GNOME Keyring 或兼容的 KWallet）。

## 平台功能差异

| 功能 | Windows | macOS | Linux |
| --- | --- | --- | --- |
| 本地终端、标签页、分屏、SSH、SFTP、串口 | 支持 | 支持 | 支持 |
| 系统通知 | 支持 | 支持 | 支持，取决于桌面环境 |
| 系统托盘、关窗保留后台会话、登录时启动 | 支持 | 支持 | 支持，托盘需要桌面提供状态通知器 |
| 全局窗口唤起与快速终端热键 | 支持 | 支持 | 支持，Wayland 通过桌面门户注册并请求授权 |
| 本地 AI 集成自动设置 | 支持 | 支持 | 支持 |
| 视频与 GIF 动态背景 | 支持 | 支持 | 支持（视频需安装 GStreamer 插件） |
| 应用内更新安装 | 安装版支持；便携版提供匹配 ZIP 更新 | 支持，替换应用包 | 不提供，使用包管理器或下载新包 |

通过 Scoop 或 Microsoft Store 等渠道安装的 Windows 版本由原渠道负责更新，详见[更新 Pebrel](/docs/updates/)。

## 已经安装过 Nebula

Pebrel 是项目更名后的名称。安装程序会自动识别并升级旧版 Nebula 安装，首次启动时也会自动将旧数据迁移至新配置目录且不覆盖已有 Pebrel 文件。具体数据位置与迁移步骤见[备份与迁移](/docs/migration/)。

遇到无法启动、资源报错或 Shell 立即退出时，见[故障排查](/docs/troubleshooting/)。

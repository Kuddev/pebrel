# Shell 与启动目录

<figure><img src="/images/v27-shell-selector.webp" alt="Pebrel 2.7.3 Shell 选择器（Ctrl+K）" loading="lazy" width="1440" height="900" decoding="async"><figcaption>按 Ctrl+K（macOS 为 ⌘K）打开 Shell 选择器，快速按类别筛选并启动本机 Shell 或已保存的 SSH 主机。</figcaption></figure>

<figure><img src="/images/v27-settings-terminal.webp" alt="Pebrel 2.7.3 终端启动设置页面" loading="lazy" width="1440" height="900" decoding="async"><figcaption>在「设置 → 终端 → 启动」中配置默认 Shell 与新标签页的默认启动目录。</figcaption></figure>

## 为新终端选择 Shell

按 **Ctrl+K**（macOS 为 **⌘K**）打开 Shell 选择器，选择要启动的终端程序。列表取决于当前电脑已安装的 Shell 以及你添加的启动入口。

- **Windows**：支持 PowerShell、命令提示符（CMD）、Git Bash、Niu（niubash 的 `niu.exe`）以及已安装的 WSL 发行版。
- **macOS 与 Linux**：自动发现系统已安装的 Shell（如 Zsh、Bash、Fish 等）；安装了 Zellij 时也会自动出现在选择器中。

## 更改默认 Shell 与导入便携终端

1. 打开 **设置 → 终端**。
2. 在 **默认 Shell** 下拉列表中选择常用程序。
3. 新建终端，检查提示符是否切换为所选 Shell（已打开的终端不受影响）。

如果使用便携版终端（例如便携版 Git Bash 或 Niu 的 `niu.exe`），可以在设置中使用终端目录导入入口，选择包含可执行文件的目录或其上一级安装目录。导入后的配置会直接出现在默认 Shell 下拉列表中（Niu 会以 `--login -i` 启动）。

## 设定启动目录与环境变量

1. 打开 **设置 → 终端 → 启动**，找到 **启动目录**。
2. 点击路径或“继承当前目录”，选择固定项目目录；点击右侧 **清除** 可恢复“继承当前目录”。
3. **本地 Profile 环境变量**：可以为不同的本地 Shell Profile 单独配置环境变量，并在启动该 Profile 时自动注入。
4. **Windows 刷新系统环境变量**：开启 **新建终端时刷新系统环境变量** 后，新装程序或刚修改的 `PATH` 无需重启 Pebrel 即可在新终端中生效。

### Windows PowerShell 保留原生 `ls` / `dir`

如果希望 Windows PowerShell 保留原生的 `ls` / `dir` 命令行为，而不是使用内置目录列表，可在设置中将 `builtin_ls` 设为 `0`。

## 配置带参数的启动入口

在设置界面的 Profile 编辑器中，将可执行文件路径填入程序栏，每个参数分别填入参数列表，不要把整条命令和所有参数合并写进程序路径。

需要连接远端服务器时，可直接运行外部 `ssh`，或使用带主机管理、端口转发与 SFTP 的[内置 SSH 连接](/docs/ssh/)。

## Shell 打不开时

新建标签后立即退出时，先在系统自带终端中运行同一程序，核对路径和参数是否正确。WSL 发行版与 Windows 本地路径规则不同，具体见[使用 WSL](/docs/wsl/)。
